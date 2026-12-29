//! Genome packing and interpolation for the Turbo Fold-Stack interpreter.
//!
//! The folded structure is data, not generated WGSL: twelve fixed GPU slots
//! are filled from `FoldStackSpec` and interpreted by `ai_genome.wgsl`.

use crate::ai_fractal::schema::{
    BasePrimitive, FoldOpKind, FoldStackSpec, FoldStep, MAX_FOLD_STEPS,
};
use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct GpuFoldStep {
    /// x = op code, y = enabled (1/0), z/w reserved.
    pub header: [f32; 4],
    pub params: [f32; 4],
    pub vec_arg: [f32; 4],
}

impl Default for GpuFoldStep {
    fn default() -> Self {
        Self {
            header: [0.0; 4],
            params: [1.0, 1.0, 1.0, 1.0],
            vec_arg: [0.0; 4],
        }
    }
}

/// Fixed-size genome payload matching the tail of the shader's uniform block.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct GenomeUniforms {
    pub steps: [GpuFoldStep; MAX_FOLD_STEPS],
    /// primitive id, primitive params xyz.
    pub base: [f32; 4],
    /// primitive params w, bailout, reserved, reserved.
    pub base2: [f32; 4],
    /// time, max_iter, step_fudge, orbit_trap_mode.
    pub meta: [f32; 4],
}

impl Default for GenomeUniforms {
    fn default() -> Self {
        Self {
            steps: [GpuFoldStep::default(); MAX_FOLD_STEPS],
            base: [0.0; 4],
            base2: [0.0; 4],
            meta: [0.0, 12.0, 0.85, 0.0],
        }
    }
}

pub fn gpu_step(step: &FoldStep) -> GpuFoldStep {
    GpuFoldStep {
        header: [
            step.op.gpu_code() as f32,
            if step.enabled { 1.0 } else { 0.0 },
            0.0,
            0.0,
        ],
        params: step.params,
        vec_arg: step.vec_arg,
    }
}

/// Pack the active fold stack into 12 fixed GPU steps. Unused slots are
/// disabled. The result is 36 vec4 values for the shader's `ai_steps` array.
pub fn pack_fold_steps(spec: &FoldStackSpec) -> [[f32; 4]; 36] {
    let mut out = [[0.0f32; 4]; 36];
    for (i, slot) in out.chunks_exact_mut(3).enumerate().take(MAX_FOLD_STEPS) {
        let step = spec.steps.get(i);
        match step {
            Some(s) => {
                let g = gpu_step(s);
                slot[0] = g.header;
                slot[1] = g.params;
                slot[2] = g.vec_arg;
            }
            None => {
                slot[0] = [0.0, 0.0, 0.0, 0.0];
                slot[1] = [1.0, 1.0, 1.0, 1.0];
                slot[2] = [0.0; 4];
            }
        }
    }
    out
}

/// Pack primitive id/params and bailout.
pub fn pack_genome_base(spec: &FoldStackSpec) -> ([f32; 4], [f32; 4]) {
    let p = spec.primitive_params;
    (
        [spec.base_primitive.gpu_code() as f32, p[0], p[1], p[2]],
        [p[3], spec.bailout, 0.0, 0.0],
    )
}

pub fn pack_genome(spec: &FoldStackSpec) -> GenomeUniforms {
    let mut steps = [GpuFoldStep::default(); MAX_FOLD_STEPS];
    for (i, step) in spec.steps.iter().take(MAX_FOLD_STEPS).enumerate() {
        steps[i] = gpu_step(step);
    }
    let (base, base2) = pack_genome_base(spec);
    GenomeUniforms {
        steps,
        base,
        base2,
        meta: [
            0.0,
            spec.max_iter as f32,
            spec.step_fudge,
            spec.orbit_trap_mode as f32,
        ],
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp4(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [
        lerp(a[0], b[0], t),
        lerp(a[1], b[1], t),
        lerp(a[2], b[2], t),
        lerp(a[3], b[3], t),
    ]
}

/// Smoothly morph two genomes. Fold operators and the base primitive switch
/// at the midpoint because those are discrete choices; all numeric fields
/// interpolate continuously and the result is sanitized.
pub fn interpolate_genomes(a: &FoldStackSpec, b: &FoldStackSpec, t: f32) -> FoldStackSpec {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let count = a.steps.len().max(b.steps.len()).min(MAX_FOLD_STEPS);
    let default_step = FoldStep::default();
    let mut steps = Vec::with_capacity(count);
    for i in 0..count {
        let sa = a.steps.get(i).unwrap_or(&default_step);
        let sb = b.steps.get(i).unwrap_or(&default_step);
        steps.push(FoldStep {
            op: if t < 0.5 { sa.op } else { sb.op },
            params: lerp4(sa.params, sb.params, t),
            vec_arg: lerp4(sa.vec_arg, sb.vec_arg, t),
            enabled: if t < 0.5 { sa.enabled } else { sb.enabled },
        });
    }
    let mut out = FoldStackSpec {
        steps,
        base_primitive: if t < 0.5 {
            a.base_primitive
        } else {
            b.base_primitive
        },
        primitive_params: lerp4(a.primitive_params, b.primitive_params, t),
        max_iter: lerp(a.max_iter as f32, b.max_iter as f32, t)
            .round()
            .clamp(4.0, 32.0) as u32,
        bailout: lerp(a.bailout, b.bailout, t),
        step_fudge: lerp(a.step_fudge, b.step_fudge, t),
        orbit_trap_mode: if t < 0.5 {
            a.orbit_trap_mode
        } else {
            b.orbit_trap_mode
        },
    };
    out.sanitize();
    out
}

/// Stable GPU codes are part of the shader contract.
pub fn all_op_codes_are_in_shader_range() -> bool {
    FoldOpKind::ALL.iter().all(|op| op.gpu_code() <= 11)
        && BasePrimitive::ALL.iter().all(|p| p.gpu_code() <= 4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_layout_is_fixed_and_disabled_slots_are_clear() {
        let spec = FoldStackSpec {
            steps: vec![
                FoldStep {
                    op: FoldOpKind::Rotate,
                    params: [0.1, 0.2, 0.3, 0.4],
                    vec_arg: [1.0, 2.0, 3.0, 4.0],
                    enabled: true,
                },
                FoldStep {
                    op: FoldOpKind::Twist,
                    params: [5.0; 4],
                    vec_arg: [6.0; 4],
                    enabled: false,
                },
            ],
            ..Default::default()
        };
        let packed = pack_fold_steps(&spec);
        assert_eq!(packed.len(), 36);
        assert_eq!(packed[0][0], FoldOpKind::Rotate.gpu_code() as f32);
        assert_eq!(packed[0][1], 1.0);
        assert_eq!(packed[1], [0.1, 0.2, 0.3, 0.4]);
        assert_eq!(packed[2], [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(packed[3][0], FoldOpKind::Twist.gpu_code() as f32);
        assert_eq!(packed[3][1], 0.0);
        assert_eq!(packed[6][1], 0.0, "unused slot is disabled");
        let g = pack_genome(&spec);
        assert_eq!(g.base[0], spec.base_primitive.gpu_code() as f32);
        assert_eq!(g.base2[1], spec.bailout);
        assert_eq!(g.meta[1], spec.max_iter as f32);
        assert_eq!(std::mem::size_of::<GenomeUniforms>() % 16, 0);
        assert_eq!(std::mem::size_of::<GpuFoldStep>(), 48);
        assert!(all_op_codes_are_in_shader_range());
    }

    #[test]
    fn interpolation_hits_endpoints_and_switches_discrete_ops_at_half() {
        let mut a = FoldStackSpec {
            base_primitive: BasePrimitive::Sphere,
            ..Default::default()
        };
        a.steps[0].op = FoldOpKind::BoxFold;
        a.steps[0].params = [1.0; 4];
        a.max_iter = 8;
        let mut b = a.clone();
        b.base_primitive = BasePrimitive::Octahedron;
        b.steps[0].op = FoldOpKind::Rotate;
        b.steps[0].params = [3.0; 4];
        b.max_iter = 20;
        let start = interpolate_genomes(&a, &b, 0.0);
        let mid = interpolate_genomes(&a, &b, 0.5);
        let end = interpolate_genomes(&a, &b, 1.0);
        assert_eq!(start.steps[0].op, FoldOpKind::BoxFold);
        assert_eq!(start.base_primitive, BasePrimitive::Sphere);
        assert_eq!(end.steps[0].op, FoldOpKind::Rotate);
        assert_eq!(end.base_primitive, BasePrimitive::Octahedron);
        assert_eq!(mid.steps[0].op, FoldOpKind::Rotate);
        assert!((mid.steps[0].params[0] - 2.0).abs() < 1e-5);
        assert_eq!(mid.max_iter, 14);
        assert!((mid.bailout - a.bailout).abs() < 1e-5);
        // Bad t is clamped instead of producing NaN.
        let bad = interpolate_genomes(&a, &b, f32::NAN);
        assert!(bad
            .steps
            .iter()
            .all(|s| s.params.iter().all(|v| v.is_finite())));
        // Overlong inputs are truncated to the 12-slot contract.
        let mut many = a.clone();
        many.steps = vec![FoldStep::default(); 40];
        let packed = interpolate_genomes(&many, &many, 0.5);
        assert_eq!(packed.steps.len(), MAX_FOLD_STEPS);
    }
}
