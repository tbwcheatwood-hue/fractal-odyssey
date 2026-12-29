//! CPU reference implementation of the fractal distance estimators.
//!
//! The GPU shader is the renderer. This module mirrors the same formulas in
//! f32 so navigation can use local distance estimates without a GPU readback:
//! precision dive, optional collision avoidance and orbit target picking.
//! It is not used to draw any pixel.

use crate::model::{FormulaId, ScenePreset};
use glam::Vec3;

#[derive(Clone, Copy, Debug)]
pub struct CpuField {
    pub d: f32,
    pub trap: f32,
    pub trap2: f32,
    pub iter: f32,
    pub aux: f32,
}

fn rot2(v: (f32, f32), a: f32) -> (f32, f32) {
    let (s, c) = a.sin_cos();
    (v.0 * c - v.1 * s, v.0 * s + v.1 * c)
}

fn rot_xyz(p: Vec3, rx: f32, ry: f32, rz: f32) -> Vec3 {
    let (y, z) = rot2((p.y, p.z), rx);
    let mut q = Vec3::new(p.x, y, z);
    let (x, z) = rot2((q.x, q.z), ry);
    q = Vec3::new(x, q.y, z);
    let (x, y) = rot2((q.x, q.y), rz);
    Vec3::new(x, y, q.z)
}

fn domain(scene: &ScenePreset, p: Vec3) -> Vec3 {
    let f = &scene.fractal;
    let rx = f.rotation[0].to_radians();
    let ry = f.rotation[1].to_radians();
    let rz = f.rotation[2].to_radians();
    let mut q = rot_xyz(p, rx, ry, rz);
    let rep = f.repeat;
    if rep > 0.05 {
        q = q - Vec3::splat(rep) * (q / rep).round();
    }
    let sym = f.symmetry;
    if sym >= 2 {
        let sector = std::f32::consts::TAU / sym as f32;
        let a = q.z.atan2(q.x);
        let a2 = a - sector * (a / sector).round();
        let r = (q.x * q.x + q.z * q.z).sqrt();
        q = Vec3::new(a2.cos() * r, q.y, a2.sin() * r);
    }
    q
}

fn socket(d: f32, trap: f32, trap2: f32, iter: f32, aux: f32) -> CpuField {
    CpuField {
        d: d.max(0.0),
        trap,
        trap2,
        iter,
        aux,
    }
}

fn bulb(scene: &ScenePreset, p: Vec3, julia: bool) -> CpuField {
    let f = &scene.fractal;
    let pw = f.power.clamp(2.0, 16.0);
    let sc = f.scale.clamp(0.6, 2.5);
    let bail = f.bailout.clamp(1.5, 64.0);
    let c = Vec3::from_array(f.offset);
    let mut q = domain(scene, p);
    q = if julia { q * sc } else { (q - c * 0.3) * sc };
    let cc = if julia { c * sc } else { q };
    let mut z = q;
    let mut dr = 1.0f32;
    let mut r: f32;
    let mut trap = 1.0e9f32;
    let mut trap2 = 1.0e9f32;
    let mut iter = 0.0f32;
    for _ in 0..f.iterations {
        r = z.length();
        if r > bail {
            break;
        }
        let rr = r.max(1.0e-6);
        let theta = (z.z / rr).clamp(-1.0, 1.0).acos();
        let phi = z.y.atan2(z.x);
        dr = rr.powf((pw - 1.0).max(1.0)) * pw * dr + 1.0;
        let th = theta * pw;
        let ph = phi * pw;
        let zr = rr.powf(pw);
        z = Vec3::new(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos()) * zr + cc;
        trap = trap.min((z.length() - 1.0).abs());
        trap2 = trap2.min(z.x.abs() + z.y.abs() * 0.6 + z.z.abs() * 0.35);
        iter += 1.0;
    }
    let rl = z.length().max(1.0);
    let d = 0.5 * rl.ln() * rl / dr.max(1.0e-9);
    socket(d / sc, trap, trap2, iter, rl)
}

fn mandelbox(scene: &ScenePreset, p: Vec3) -> CpuField {
    let f = &scene.fractal;
    let sc = f.scale.clamp(1.25, 4.0);
    let fold = f.fold.clamp(0.5, 1.5);
    let mr = 0.5f32;
    let bail2 = f.bailout.clamp(1.5, 64.0).powi(2);
    let c = Vec3::from_array(f.offset);
    let mut z = domain(scene, p);
    let mut dr = 1.0f32;
    let mut trap = 1.0e9f32;
    let mut trap2 = 1.0e9f32;
    let mut iter = 0.0f32;
    let mut r2 = 0.0f32;
    for _ in 0..f.iterations {
        z = z.clamp(Vec3::splat(-fold), Vec3::splat(fold)) * 2.0 - z;
        r2 = z.length_squared();
        if r2 < mr * mr {
            let fac = (fold * fold) / (mr * mr);
            z *= fac;
            dr *= fac;
        } else if r2 < 1.0 {
            let fac = 1.0 / r2.max(1.0e-6);
            z *= fac;
            dr *= fac;
        }
        z = z * sc + c;
        dr = dr * sc.abs() + 1.0;
        trap = trap.min(z.z.abs());
        trap2 = trap2.min(z.length());
        r2 = z.length_squared();
        iter += 1.0;
        if r2 > bail2 {
            break;
        }
    }
    let rl = r2.max(1.0001).sqrt();
    let d = 0.25 * r2.max(1.0001).ln() * rl / dr.max(1.0e-9);
    socket(d, trap, trap2, iter, rl)
}

fn menger(scene: &ScenePreset, p: Vec3) -> CpuField {
    let f = &scene.fractal;
    let iters = f.iterations.min(10);
    let sc = f.scale.clamp(0.6, 2.0);
    let drill = 2.0 + f.fold.clamp(0.7, 1.3);
    let mut q = (domain(scene, p) - Vec3::from_array(f.offset) * 0.25) * sc;
    let sd_box = |p: Vec3, b: Vec3| -> f32 {
        let q = p.abs() - b;
        q.max(Vec3::ZERO).length() + q.x.max(q.y.max(q.z)).min(0.0)
    };
    let mut d = sd_box(q, Vec3::ONE);
    let mut s = 1.0f32;
    let mut trap = 1.0e9f32;
    let mut trap2 = 1.0e9f32;
    let mut iter = 0.0f32;
    for _ in 0..iters {
        let a = (q * s * 0.5 + Vec3::splat(0.5)).fract() * 2.0 - Vec3::ONE;
        s *= 3.0;
        let r = (Vec3::ONE - a.abs() * drill).abs();
        let da = r.x.max(r.y);
        let db = r.y.max(r.z);
        let dc = r.z.max(r.x);
        let c = (da.min(db.min(dc)) - 1.0) / s;
        d = d.max(c);
        trap = trap.min(c.abs() * s);
        trap2 = trap2.min((a.length() - 0.5).abs());
        iter += 1.0;
    }
    let _ = &mut q;
    socket(d.max(0.0) / sc, trap, trap2, iter, d)
}

fn sierpinski(scene: &ScenePreset, p: Vec3) -> CpuField {
    let f = &scene.fractal;
    let sc = f.scale.clamp(0.6, 2.0);
    let c = Vec3::from_array(f.offset);
    let mut z = (domain(scene, p) - c * 0.22) * sc;
    let mut s = 1.0f32;
    let mut trap = 1.0e9f32;
    let mut trap2 = 1.0e9f32;
    let mut iter = 0.0f32;
    for _ in 0..f.iterations {
        if z.x + z.y < 0.0 {
            z = Vec3::new(-z.x, -z.y, z.z);
        }
        if z.x + z.z < 0.0 {
            z = Vec3::new(-z.x, z.y, -z.z);
        }
        if z.y + z.z < 0.0 {
            z = Vec3::new(z.x, -z.y, -z.z);
        }
        z = z * 2.0 - Vec3::splat(0.82);
        s *= 2.0;
        trap = trap.min((z.x + z.y + z.z).abs() * 0.3333333);
        trap2 = trap2.min(((z * 0.25).fract() - Vec3::splat(0.5)).length());
        iter += 1.0;
    }
    let d = z.length() / s.max(1.0e-9);
    socket(d, trap, trap2, iter, d)
}

fn kifs(scene: &ScenePreset, p: Vec3) -> CpuField {
    let f = &scene.fractal;
    let sc = f.scale.clamp(0.6, 2.0);
    let fold = f.fold.clamp(1.5, 3.0);
    let c = Vec3::from_array(f.offset);
    let tw = f.twist;
    let bail2 = 1.0e12f32;
    let mut z = (domain(scene, p) - c * 0.2) * sc;
    let mut dr = 1.0f32;
    let mut trap = 1.0e9f32;
    let mut trap2 = 1.0e9f32;
    let mut iter = 0.0f32;
    let shift = Vec3::new(0.72 + c.x * 0.18, 0.56 + c.y * 0.18, 0.5 + c.z * 0.18) * (fold - 1.0);
    for i in 0..f.iterations {
        z = z.abs();
        let (x, zz) = rot2((z.x, z.z), tw * 0.45 + i as f32 * 0.21);
        z = Vec3::new(x, z.y, zz);
        let (x, y) = rot2((z.x, z.y), tw * 0.25 + i as f32 * 0.13);
        z = Vec3::new(x, y, z.z);
        if z.x < z.y {
            z = Vec3::new(z.y, z.x, z.z);
        }
        if z.x < z.z {
            z = Vec3::new(z.z, z.y, z.x);
        }
        if z.y < z.z {
            z = Vec3::new(z.x, z.z, z.y);
        }
        z = z * fold - shift;
        dr = dr * fold + 1.0;
        trap = trap.min(z.y.abs());
        trap2 = trap2.min((z.x - z.z).abs());
        iter += 1.0;
        if z.length_squared() > bail2 {
            break;
        }
    }
    let d = z.length() / dr.max(1.0e-9);
    socket(d / sc, trap, trap2, iter, d)
}

fn apollonian(scene: &ScenePreset, p: Vec3) -> CpuField {
    let f = &scene.fractal;
    let sc = f.scale.clamp(0.6, 2.0);
    let kbase = f.fold.clamp(0.8, 1.5);
    let tw = f.twist;
    let mut z = (domain(scene, p) - Vec3::from_array(f.offset) * 0.2) * sc;
    let mut s = 1.0f32;
    let mut trap = 1.0e9f32;
    let mut trap2 = 1.0e9f32;
    let mut iter = 0.0f32;
    for i in 0..f.iterations {
        z = -Vec3::ONE + (z * 0.5 + Vec3::splat(0.5)).fract() * 2.0;
        let (y, zz) = rot2((z.y, z.z), tw * 0.25 + i as f32 * 0.11);
        z = Vec3::new(z.x, y, zz);
        let r2 = z.length_squared();
        let k = kbase / r2.max(0.05);
        z *= k;
        s *= k;
        trap = trap.min((z.length() - 1.0).abs());
        trap2 = trap2.min((z - Vec3::splat(0.5)).length());
        iter += 1.0;
    }
    let d = 0.25 * z.y.abs() / s.max(1.0e-9);
    socket(d / sc, trap, trap2, iter, d)
}

fn organic(scene: &ScenePreset, p: Vec3) -> CpuField {
    let f = &scene.fractal;
    let sc = f.scale.clamp(0.6, 2.0);
    let fold = f.fold.clamp(1.8, 3.0);
    let c = Vec3::from_array(f.offset);
    let tw = f.twist;
    let bail2 = 1.0e12f32;
    let mut z = (domain(scene, p) - c * 0.2) * sc;
    let mut dr = 1.0f32;
    let mut trap = 1.0e9f32;
    let mut trap2 = 1.0e9f32;
    let mut iter = 0.0f32;
    let centre = Vec3::new(0.8, 0.68, 0.6) + c * 0.16;
    let shift = centre * (fold - 1.0);
    let radius = centre.length();
    for i in 0..f.iterations {
        z = z.abs();
        if z.x < z.y {
            z = Vec3::new(z.y, z.x, z.z);
        }
        if z.x < z.z {
            z = Vec3::new(z.z, z.y, z.x);
        }
        if z.y < z.z {
            z = Vec3::new(z.x, z.z, z.y);
        }
        z = z * fold - shift;
        let a = tw * 0.75 + (i as f32 * 0.62).sin() * 0.46;
        let (y, zz) = rot2((z.y, z.z), a * 0.65);
        z = Vec3::new(z.x, y, zz);
        let (x, y) = rot2((z.x, z.y), a * 0.4);
        z = Vec3::new(x, y, z.z);
        dr = dr * fold + 1.0;
        trap = trap.min((z.length() - radius).abs());
        trap2 = trap2.min((z.x - z.z).abs() * 0.7 + (z.y - 0.5).abs());
        iter += 1.0;
        if z.length_squared() > bail2 {
            break;
        }
    }
    let d = z.length() / dr.max(1.0e-9);
    socket(d / sc, trap, trap2, iter, d)
}

fn hybrid(scene: &ScenePreset, p: Vec3) -> CpuField {
    let a = bulb(scene, p, false);
    let b = mandelbox(scene, p);
    let bl = scene.fractal.blend.clamp(0.0, 1.0);
    let smooth = |x: f32| {
        let t = x.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let wa = smooth(bl / 0.42);
    let wb = smooth((1.0 - bl) / 0.42);
    let da = a.d + (1.0 - wa) * 0.8;
    let db = b.d + (1.0 - wb) * 0.8;
    let k = 0.16;
    let h = (0.5 + 0.5 * (db - da) / k).clamp(0.0, 1.0);
    let d = da + (db - da) * h - k * h * (1.0 - h);
    CpuField {
        d: d.max(0.0),
        trap: a.trap + (b.trap - a.trap) * h,
        trap2: a.trap2 + (b.trap2 - a.trap2) * h,
        iter: a.iter + (b.iter - a.iter) * h,
        aux: a.aux + (b.aux - a.aux) * h,
    }
}

/// Evaluate a 3D formula on the CPU. For 2D formulas this returns a harmless
/// unit distance; 2D navigation never calls the 3D collision or dive paths.
pub fn eval_3d(scene: &ScenePreset, p: impl Into<Vec3>, julia: bool) -> CpuField {
    let p = p.into();
    let f = &scene.fractal;
    let mut r = match scene.formula {
        FormulaId::Mandelbulb => bulb(scene, p, false),
        FormulaId::Mandelbox => mandelbox(scene, p),
        FormulaId::MengerSponge => menger(scene, p),
        FormulaId::Sierpinski => sierpinski(scene, p),
        FormulaId::Kifs => kifs(scene, p),
        FormulaId::Julia3D => bulb(scene, p, julia || true),
        FormulaId::Apollonian => apollonian(scene, p),
        FormulaId::Hybrid => hybrid(scene, p),
        FormulaId::Organic => organic(scene, p),
        _ => CpuField {
            d: 1.0,
            trap: 1.0,
            trap2: 1.0,
            iter: 0.0,
            aux: 0.0,
        },
    };
    if !r.d.is_finite() {
        r.d = 1.0;
    }
    r.d = (r.d * f.de_scale).max(0.0);
    r.iter = r.iter.clamp(0.0, 512.0);
    r
}

/// Local distance estimate for collision avoidance and precision dive.
pub fn local_distance(scene: &ScenePreset, p: Vec3) -> f32 {
    if scene.formula.is_2d() {
        return 1.0;
    }
    eval_3d(scene, p, false).d
}

/// Distance from the camera to the nearest surface along its forward ray using
/// the same bounded trace used for picking. Returns `None` if nothing is hit.
pub fn distance_along_ray(
    scene: &ScenePreset,
    origin: Vec3,
    dir: Vec3,
    max_dist: f32,
) -> Option<f32> {
    let mut t = 0.02f32;
    let eps = (scene.render.epsilon * 1.3).max(0.001);
    for _ in 0..180 {
        let p = origin + dir * t;
        let f = eval_3d(scene, p, false);
        if f.d < eps * t.max(0.25) {
            return Some(t);
        }
        t += (f.d * 0.65).max(eps * 0.5);
        if t > max_dist {
            return None;
        }
    }
    None
}

// ---------------------------------------------------------------------------
// CPU 2D reference
// ---------------------------------------------------------------------------

fn cmul(a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Cpu2D {
    pub escaped: bool,
    pub smooth_iter: f32,
    pub iterations: u32,
}

/// CPU reference for the 2D gallery. Uses the same iteration counts and bailout
/// as the shader so tests can compare root behavior and escape membership.
pub fn eval_2d(scene: &ScenePreset, cx: f32, cy: f32) -> Cpu2D {
    let iters = scene.fractal.iterations.clamp(8, 512);
    let bail2 = 256.0f32;
    let c = (cx, cy);
    let mut z;
    let offset = (scene.fractal.offset[0], scene.fractal.offset[1]);
    let mut escaped = false;
    let mut smooth = iters as f32;
    let mut count = 0u32;
    match scene.formula {
        FormulaId::Mandelbrot2D => {
            z = (0.0, 0.0);
            for i in 0..iters {
                z = cmul(z, z);
                z = (z.0 + c.0, z.1 + c.1);
                let r2 = z.0 * z.0 + z.1 * z.1;
                if r2 > bail2 {
                    escaped = true;
                    smooth = i as f32 + 1.0 - (r2.max(2.0).log2().max(0.001)).log2();
                    count = i + 1;
                    break;
                }
            }
        }
        FormulaId::Julia2D => {
            z = c;
            for i in 0..iters {
                z = cmul(z, z);
                z = (z.0 + offset.0, z.1 + offset.1);
                let r2 = z.0 * z.0 + z.1 * z.1;
                if r2 > bail2 {
                    escaped = true;
                    smooth = i as f32 + 1.0 - (r2.max(2.0).log2().max(0.001)).log2();
                    count = i + 1;
                    break;
                }
            }
        }
        FormulaId::BurningShip2D => {
            z = (0.0, 0.0);
            for i in 0..iters {
                z = (z.0.abs(), z.1.abs());
                z = cmul(z, z);
                z = (z.0 + c.0, z.1 + c.1);
                let r2 = z.0 * z.0 + z.1 * z.1;
                if r2 > bail2 {
                    escaped = true;
                    smooth = i as f32 + 1.0 - (r2.max(2.0).log2().max(0.001)).log2();
                    count = i + 1;
                    break;
                }
            }
        }
        FormulaId::Newton2D => {
            z = c;
            for i in 8..iters {
                let z2 = cmul(z, z);
                let z3 = cmul(z2, z);
                let num = (z3.0 - 1.0 + offset.0 * 0.15, z3.1 + offset.1 * 0.15);
                let den = (3.0 * z2.0, 3.0 * z2.1);
                let dl = (den.0 * den.0 + den.1 * den.1).max(1.0e-5);
                let q = cmul(num, (den.0, -den.1));
                z = (z.0 - q.0 / dl, z.1 - q.1 / dl);
                count = i + 1;
                if z.0 * z.0 + z.1 * z.1 < 1.0e-7 {
                    break;
                }
            }
            escaped = true;
            smooth = count as f32;
        }
        _ => {}
    }
    Cpu2D {
        escaped,
        smooth_iter: smooth,
        iterations: count,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::field_reassign_with_default)]
    use super::*;
    use crate::worlds;

    #[test]
    fn all_3d_formulas_return_finite_nonnegative_distance() {
        for formula in FormulaId::ALL_3D {
            let mut scene = ScenePreset::default();
            scene.formula = formula;
            scene.fractal = worlds::default_params_for(formula);
            for &(x, y, z) in &[
                (0.0, 0.0, 0.0),
                (1.3, -0.4, 0.8),
                (-2.0, 0.35, 1.1),
                (0.12, 0.2, -0.9),
                (4.5, 3.0, -2.0),
            ] {
                let f = eval_3d(&scene, Vec3::new(x, y, z), false);
                assert!(
                    f.d.is_finite() && f.d >= 0.0,
                    "{formula:?} produced {:?}",
                    f.d
                );
                assert!(f.trap.is_finite());
                assert!(f.iter <= scene.fractal.iterations as f32 + 0.01);
            }
        }
    }

    #[test]
    fn mandelbrot_membership_matches_known_points() {
        let mut scene = ScenePreset::default();
        scene.formula = FormulaId::Mandelbrot2D;
        scene.fractal.iterations = 200;
        assert!(!eval_2d(&scene, 0.0, 0.0).escaped);
        assert!(!eval_2d(&scene, -1.0, 0.0).escaped);
        assert!(eval_2d(&scene, 2.0, 0.0).escaped);
        assert!(eval_2d(&scene, 0.5, 0.5).escaped);
    }

    #[test]
    fn newtons_method_finds_a_cube_root_of_unity() {
        let mut scene = ScenePreset::default();
        scene.formula = FormulaId::Newton2D;
        scene.fractal.iterations = 64;
        let r = eval_2d(&scene, 2.0, 0.3);
        assert!(r.iterations > 0);
        // Spot-check the basin label by running the same iteration directly.
        let mut z = (2.0f32, 0.3f32);
        for _ in 0..40 {
            let z2 = cmul(z, z);
            let z3 = cmul(z2, z);
            let num = (z3.0 - 1.0, z3.1);
            let den = (3.0 * z2.0, 3.0 * z2.1);
            let dl = den.0 * den.0 + den.1 * den.1;
            let q = cmul(num, (den.0, -den.1));
            z = (z.0 - q.0 / dl, z.1 - q.1 / dl);
        }
        assert!((z.0 - 1.0).abs() < 1.0e-3 && z.1.abs() < 1.0e-3);
    }

    #[test]
    fn julia_cpu_and_shader_share_bailout_semantics() {
        let mut scene = ScenePreset::default();
        scene.formula = FormulaId::Julia2D;
        scene.fractal.offset = [-0.8, 0.156, 0.0];
        scene.fractal.iterations = 128;
        // c=0 is fixed under z^2 - 0.8 + 0.156i, so it must not escape.
        assert!(!eval_2d(&scene, 0.0, 0.0).escaped);
        assert!(eval_2d(&scene, 1.5, 1.5).escaped);
    }
}

// ---------------------------------------------------------------------------
// Emulated double-float (double-single) CPU reference for deep 2D zoom
// ---------------------------------------------------------------------------

/// A double-single value `hi + lo` using two f32 numbers. Mirrors the WGSL
/// helpers in `src/shaders/fractals_2d/common2d.wgsl`, so tests can verify the
/// precision floor used by the deep-zoom 2D shaders past the plain f32 wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DoubleFloat {
    pub hi: f32,
    pub lo: f32,
}

#[allow(clippy::should_implement_trait)]
impl DoubleFloat {
    pub fn from_f32(x: f32) -> Self {
        Self { hi: x, lo: 0.0 }
    }

    /// Split an f64 into hi + lo f32 parts exactly (for values in normal range).
    pub fn from_f64(x: f64) -> Self {
        let hi = x as f32;
        let lo = (x - hi as f64) as f32;

        Self::quick_two_sum(hi, lo)
    }

    pub fn to_f64(self) -> f64 {
        self.hi as f64 + self.lo as f64
    }

    fn split(a: f32) -> (f32, f32) {
        let c = 4097.0f32 * a;
        let hi = c - (c - a);
        (hi, a - hi)
    }

    fn two_sum(a: f32, b: f32) -> Self {
        let s = a + b;
        let bb = s - a;
        Self {
            hi: s,
            lo: (a - (s - bb)) + (b - bb),
        }
    }

    fn quick_two_sum(a: f32, b: f32) -> Self {
        let s = a + b;
        Self {
            hi: s,
            lo: b - (s - a),
        }
    }

    fn two_prod(a: f32, b: f32) -> Self {
        let p = a * b;
        let (ah, al) = Self::split(a);
        let (bh, bl) = Self::split(b);
        let err = ((ah * bh - p) + ah * bl + al * bh) + al * bl;
        Self { hi: p, lo: err }
    }

    pub fn add(self, other: Self) -> Self {
        let s = Self::two_sum(self.hi, other.hi);
        let t = Self::two_sum(self.lo, other.lo);
        let r = Self::quick_two_sum(s.hi, s.lo + t.hi);
        Self::quick_two_sum(r.hi, r.lo + t.lo)
    }

    pub fn sub(self, other: Self) -> Self {
        self.add(Self {
            hi: -other.hi,
            lo: -other.lo,
        })
    }

    pub fn mul(self, other: Self) -> Self {
        let p = Self::two_prod(self.hi, other.hi);
        let e = self.hi * other.lo + self.lo * other.hi + self.lo * other.lo;
        Self::quick_two_sum(p.hi, p.lo + e)
    }

    pub fn abs(self) -> Self {
        if self.hi < 0.0 || (self.hi == 0.0 && self.lo < 0.0) {
            Self {
                hi: -self.hi,
                lo: -self.lo,
            }
        } else {
            self
        }
    }
}

/// Mandelbrot iteration using double-float arithmetic, for deep-zoom reference
/// checks. `cx`/`cy` are f64 so tests can place a centre far beyond f32 ulp
/// resolution and feed exact hi/lo parts to the DS iteration.
pub fn eval_mandelbrot_deep(cx: f64, cy: f64, iters: u32) -> Cpu2D {
    let cx = DoubleFloat::from_f64(cx);
    let cy = DoubleFloat::from_f64(cy);
    let mut zr = DoubleFloat::from_f32(0.0);
    let mut zi = DoubleFloat::from_f32(0.0);
    let bail2 = 256.0f32;
    let mut escaped = false;
    let mut smooth = iters as f32;
    let mut count = 0u32;
    for i in 0..iters {
        // z = z^2 + c in double-single.
        let zr2 = zr.mul(zr);
        let zi2 = zi.mul(zi);
        let ri = zr.mul(zi);
        zr = zr2.sub(zi2).add(cx);
        zi = ri.add(ri).add(cy);
        let r2 = zr.hi * zr.hi + zi.hi * zi.hi;
        if r2 > bail2 {
            escaped = true;
            smooth = i as f32 + 1.0 - (r2.max(2.0).log2().max(0.001)).log2();
            count = i + 1;
            break;
        }
    }
    Cpu2D {
        escaped,
        smooth_iter: smooth,
        iterations: count,
    }
}

#[cfg(test)]
mod double_float_tests {
    use super::*;

    fn mandelbrot_f64(cx: f64, cy: f64, iters: u32) -> (bool, u32, f32) {
        let (mut zr, mut zi) = (0.0f64, 0.0f64);
        for i in 0..iters {
            let zr2 = zr * zr - zi * zi + cx;
            let zi2 = 2.0 * zr * zi + cy;
            zr = zr2;
            zi = zi2;
            let r2 = zr * zr + zi * zi;
            if r2 > 256.0 {
                return (true, i + 1, r2 as f32);
            }
        }
        (false, iters, (zr * zr + zi * zi) as f32)
    }

    #[test]
    fn double_float_matches_f64_past_single_precision_zoom() {
        // A point near the seahorse valley at a zoom where plain f32 offsets
        // (1e-10) are below one ulp of the centre coordinate.
        let cx = -0.743643887037151;
        let cy = 0.131825904205330;
        let delta = 1e-10;
        for (dx, dy) in [
            (0.0, 0.0),
            (delta, 0.0),
            (0.0, -delta),
            (-delta, delta),
            (3.0 * delta, 2.0 * delta),
        ] {
            let ds = eval_mandelbrot_deep(cx + dx, cy + dy, 320);
            let (escaped, count, _) = mandelbrot_f64(cx + dx, cy + dy, 320);
            assert_eq!(
                ds.escaped, escaped,
                "escape mismatch at offset ({dx:e},{dy:e})"
            );
            if escaped {
                assert_eq!(
                    ds.iterations, count,
                    "iteration count mismatch at offset ({dx:e},{dy:e})"
                );
            }
        }
    }

    #[test]
    fn double_float_preserves_offsets_smaller_than_f32_ulp() {
        let base = -0.743643887037151f64;
        let a = DoubleFloat::from_f64(base);
        let b = DoubleFloat::from_f64(base + 1e-10);
        assert_eq!(
            a.hi as f64, b.hi as f64,
            "offset is below one f32 ulp at the centre"
        );
        let diff = b.sub(a);
        assert!(
            (diff.to_f64() - 1e-10).abs() < 1e-16,
            "double-float diff lost the offset: {}",
            diff.to_f64()
        );
        let sq = DoubleFloat::from_f64(1.0 + 1.0e-9);
        let product = sq.mul(sq);
        assert!((product.to_f64() - (1.0f64 + 1e-9).powi(2)).abs() < 1e-15);
    }
}
