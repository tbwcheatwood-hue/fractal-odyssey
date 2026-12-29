//! WGSL composition, validation and custom-formula wrapping.
//!
//! Module layout under `src/shaders/`:
//! - `common.wgsl`: uniform structs/bindings, `Field`, math, noise, domain,
//!   palettes, environment and procedural pattern helpers.
//! - `fractals_3d/*.wgsl`: one distance estimator per 3D formula.
//! - `fractals_2d/*.wgsl`: Mandelbrot, Julia, Burning Ship, Newton with
//!   emulated double-float (double-single) iteration in `common2d.wgsl`.
//! - `lighting.wgsl`: normals, material colour, shadows, AO, reflections, fog
//!   and the 3D raymarcher.
//! - `entry_3d.wgsl`, `entry_2d.wgsl`, `entry_full.wgsl`: accumulation entry
//!   points (`cs_main`).
//! - `post.wgsl`: separate fullscreen/compute post pass (`cs_post`, `vs_blit`,
//!   `fs_blit`) reading the HDR accumulation target (tone map, bloom, DoF,
//!   grain, vignette).
//!
//! Custom formula ABI: a user snippet must define
//! `fn custom_de(p: vec3<f32>) -> Field`. The returned `Field` carries the
//! distance estimate (`d`) and orbit/colour data (`trap`, `trap2`, `iter`,
//! `aux`) that drive the shared palette-shaded material. The snippet is
//! prepended to the standard template so compiler diagnostics point at the
//! user's own line and column numbers.

use crate::model::{FormulaId, QualityPreset};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WgslDiagnostic {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

pub const COMMON_WGSL: &str = include_str!("common.wgsl");
pub const LIGHTING_WGSL: &str = include_str!("lighting.wgsl");
pub const POST_WGSL: &str = include_str!("post.wgsl");
pub const ENTRY_3D_WGSL: &str = include_str!("entry_3d.wgsl");
pub const ENTRY_2D_WGSL: &str = include_str!("entry_2d.wgsl");
pub const ENTRY_FULL_WGSL: &str = include_str!("entry_full.wgsl");
pub const COMMON_2D_WGSL: &str = include_str!("fractals_2d/common2d.wgsl");

const F_BULB: &str = include_str!("fractals_3d/bulb.wgsl");
const F_BOX: &str = include_str!("fractals_3d/box.wgsl");
const F_MENGER: &str = include_str!("fractals_3d/menger.wgsl");
const F_SIERPINSKI: &str = include_str!("fractals_3d/sierpinski.wgsl");
const F_KIFS: &str = include_str!("fractals_3d/kifs.wgsl");
const F_APOLLONIAN: &str = include_str!("fractals_3d/apollonian.wgsl");
const F_ORGANIC: &str = include_str!("fractals_3d/organic.wgsl");
const F_HYBRID: &str = include_str!("fractals_3d/hybrid.wgsl");
const F_FIELD_FULL: &str = include_str!("fractals_3d/field_full.wgsl");

const F2_MANDELBROT: &str = include_str!("fractals_2d/mandelbrot.wgsl");
const F2_JULIA: &str = include_str!("fractals_2d/julia.wgsl");
const F2_BURNING_SHIP: &str = include_str!("fractals_2d/burning_ship.wgsl");
const F2_NEWTON: &str = include_str!("fractals_2d/newton.wgsl");
const F2_FULL: &str = include_str!("fractals_2d/full.wgsl");

/// Validate WGSL with naga (parse + full module validation). Returns structured
/// diagnostics with 1-based line and column numbers; it never panics.
pub fn validate_wgsl(source: &str) -> Result<(), Vec<WgslDiagnostic>> {
    let module = match naga::front::wgsl::parse_str(source) {
        Ok(m) => m,
        Err(e) => {
            let (line, column) = e
                .location(source)
                .map(|l| (l.line_number as usize, l.line_position as usize))
                .unwrap_or((1, 1));
            let mut diags = vec![WgslDiagnostic {
                line,
                column,
                message: e.message().to_string(),
            }];
            for (span, label) in e.labels().skip(1) {
                let loc = span.location(source);
                diags.push(WgslDiagnostic {
                    line: loc.line_number as usize,
                    column: loc.line_position as usize,
                    message: label.to_string(),
                });
            }
            return Err(diags);
        }
    };
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    );
    match validator.validate(&module) {
        Ok(_) => Ok(()),
        Err(e) => {
            let (line, column) = e
                .location(source)
                .map(|l| (l.line_number as usize, l.line_position as usize))
                .unwrap_or((1, 1));
            Err(vec![WgslDiagnostic {
                line,
                column,
                message: e.as_inner().to_string(),
            }])
        }
    }
}

fn field_fn(call: &str) -> String {
    format!(
        "\nfn field(p: vec3<f32>) -> Field {{\n    var f = {call};\n    f.d = max(f.d * u.params3.w, 0.0);\n    return f;\n}}\n"
    )
}

/// Compose a lean 3D shader containing only the requested formula's distance
/// estimator, the shared lighting/raymarch code, the accumulation entry point
/// and the shared post pass. Quality is accepted for pipeline-key stability;
/// loop budgets are uniforms in this engine.
pub fn compose_3d_wgsl(formula: FormulaId, _quality: QualityPreset) -> String {
    let (modules, call): (&[&str], &str) = match formula {
        FormulaId::Mandelbulb => (&[F_BULB], "f_bulb(p, false)"),
        FormulaId::Mandelbox => (&[F_BOX], "f_box(p)"),
        FormulaId::MengerSponge => (&[F_MENGER], "f_menger(p)"),
        FormulaId::Sierpinski => (&[F_SIERPINSKI], "f_sierpinski(p)"),
        FormulaId::Kifs => (&[F_KIFS], "f_kifs(p)"),
        FormulaId::Julia3D => (&[F_BULB], "f_bulb(p, true)"),
        FormulaId::Apollonian => (&[F_APOLLONIAN], "f_apollonian(p)"),
        FormulaId::Hybrid => (&[F_BULB, F_BOX, F_HYBRID], "f_hybrid(p)"),
        FormulaId::Organic => (&[F_ORGANIC], "f_organic(p)"),
        _ => (&[F_BULB], "f_bulb(p, false)"),
    };
    let mut s = String::with_capacity(64 * 1024);
    s.push_str(COMMON_WGSL);
    for m in modules {
        s.push('\n');
        s.push_str(m);
    }
    s.push_str(&field_fn(call));
    s.push_str(LIGHTING_WGSL);
    s.push_str(ENTRY_3D_WGSL);
    s.push_str(POST_WGSL);
    s
}

/// Compose a lean 2D shader containing only the requested complex-plane
/// formula with double-float iteration, the accumulation entry and post pass.
pub fn compose_2d_wgsl(formula: FormulaId, _quality: QualityPreset) -> String {
    let (module, call) = match formula {
        FormulaId::Julia2D => (F2_JULIA, "render2d_julia"),
        FormulaId::BurningShip2D => (F2_BURNING_SHIP, "render2d_burning_ship"),
        FormulaId::Newton2D => (F2_NEWTON, "render2d_newton"),
        _ => (F2_MANDELBROT, "render2d_mandelbrot"),
    };
    let mut s = String::with_capacity(48 * 1024);
    s.push_str(COMMON_WGSL);
    s.push_str(COMMON_2D_WGSL);
    s.push('\n');
    s.push_str(module);
    s.push_str(&format!(
        "\nfn render2d(uv: vec2<f32>) -> vec4<f32> {{ return {call}(uv); }}\n"
    ));
    s.push_str(ENTRY_2D_WGSL);
    s.push_str(POST_WGSL);
    s
}

/// Full shader linking every built-in formula (used by exports and as the
/// live fallback). Built from the same modules as the lean compositions.
pub fn compose_full_wgsl() -> String {
    let mut s = String::with_capacity(80 * 1024);
    s.push_str(COMMON_WGSL);
    for m in [
        F_BULB,
        F_BOX,
        F_MENGER,
        F_SIERPINSKI,
        F_KIFS,
        F_APOLLONIAN,
        F_ORGANIC,
        F_HYBRID,
        F_FIELD_FULL,
    ] {
        s.push('\n');
        s.push_str(m);
    }
    s.push_str(LIGHTING_WGSL);
    s.push_str(COMMON_2D_WGSL);
    s.push('\n');
    s.push_str(F2_MANDELBROT);
    s.push('\n');
    s.push_str(F2_JULIA);
    s.push('\n');
    s.push_str(F2_BURNING_SHIP);
    s.push('\n');
    s.push_str(F2_NEWTON);
    s.push('\n');
    s.push_str(F2_FULL);
    s.push_str(ENTRY_FULL_WGSL);
    s.push_str(POST_WGSL);
    s
}

/// Wrap a user distance-estimator snippet in the standard 3D template.
/// The snippet must define `fn custom_de(p: vec3<f32>) -> Field`; the snippet
/// is placed first so naga diagnostics use the user's own line numbers.
pub fn wrap_custom_formula(snippet: &str) -> String {
    let mut s = String::with_capacity(64 * 1024);
    s.push_str(snippet);
    s.push_str("\n\n// ---- standard FRACTAL ODYSSEY custom formula template ----\n");
    s.push_str(COMMON_WGSL);
    s.push_str(&field_fn("custom_de(p)"));
    s.push_str(LIGHTING_WGSL);
    s.push_str(ENTRY_3D_WGSL);
    s.push_str(POST_WGSL);
    s
}

pub fn hash_source(source: &str) -> u64 {
    // FNV-1a 64-bit; stable across runs and platforms.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in source.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtin_3d_shader_validates_with_naga() {
        for formula in FormulaId::ALL_3D {
            let src = compose_3d_wgsl(formula, QualityPreset::Balanced);
            if let Err(d) = validate_wgsl(&src) {
                panic!("3D {formula:?} shader failed validation: {d:?}");
            }
        }
    }

    #[test]
    fn every_builtin_2d_shader_validates_with_naga() {
        for formula in FormulaId::ALL_2D {
            let src = compose_2d_wgsl(formula, QualityPreset::Balanced);
            if let Err(d) = validate_wgsl(&src) {
                panic!("2D {formula:?} shader failed validation: {d:?}");
            }
        }
    }

    #[test]
    fn full_shader_validates_with_naga() {
        let src = compose_full_wgsl();
        if let Err(d) = validate_wgsl(&src) {
            panic!("full shader failed validation: {d:?}");
        }
    }

    #[test]
    fn custom_formula_wrapper_accepts_valid_snippet() {
        let snippet = "fn custom_de(p: vec3<f32>) -> Field {\n    let q = domain(p);\n    let d = (length(q) - 1.0) * 0.5;\n    return Field(max(d, 0.0), abs(length(q) - 1.0), length(q), 1.0, 0.0);\n}\n";
        let wrapped = wrap_custom_formula(snippet);
        if let Err(d) = validate_wgsl(&wrapped) {
            panic!("custom wrapper failed validation: {d:?}");
        }
    }

    #[test]
    fn broken_custom_snippet_returns_structured_diagnostic() {
        let snippet = "fn custom_de(p: vec3<f32>) -> Field {\n    let q = domain(p)\n    return Field(1.0, 1.0, 1.0, 1.0, 0.0);\n}\n";
        let wrapped = wrap_custom_formula(snippet);
        let errs = validate_wgsl(&wrapped).expect_err("broken snippet must fail");
        assert!(!errs.is_empty());
        let first = &errs[0];
        assert!(
            first.line >= 2 && first.line <= 4,
            "line should point into snippet: {first:?}"
        );
        assert!(!first.message.is_empty());
        // The loop validation must not panic for arbitrary garbage either.
        assert!(validate_wgsl("this is not wgsl @@@").is_err());
    }

    #[test]
    fn hash_source_is_stable_and_sensitive() {
        assert_eq!(hash_source("abc"), hash_source("abc"));
        assert_ne!(hash_source("abc"), hash_source("abd"));
    }
}
