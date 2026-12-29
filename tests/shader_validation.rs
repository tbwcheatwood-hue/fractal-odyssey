#![allow(clippy::field_reassign_with_default)]
//! Headless WGSL validation for every built-in 2D/3D formula module, the full
//! shader, and the custom-formula template. Runs through naga only; no GPU.

use fractal_odyssey::gpu::SHADER_SRC;
use fractal_odyssey::model::{FormulaId, QualityPreset};
use fractal_odyssey::shaders::{
    compose_2d_wgsl, compose_3d_wgsl, compose_full_wgsl, hash_source, validate_wgsl,
    wrap_custom_formula,
};
use fractal_odyssey::worlds;

const GOOD_SNIPPET: &str = "fn custom_de(p: vec3<f32>) -> Field {\n    let q = domain(p);\n    let d = (length(q) - 1.0) * 0.5;\n    return Field(max(d, 0.0), abs(length(q) - 1.0), length(q), 1.0, 0.0);\n}\n";

const BROKEN_SNIPPET: &str = "fn custom_de(p: vec3<f32>) -> Field {\n    let q = domain(p)\n    return Field(1.0, 1.0, 1.0, 1.0, 0.0);\n}\n";

#[test]
fn every_builtin_3d_formula_shader_validates() {
    assert_eq!(FormulaId::ALL_3D.len(), 9);
    for formula in FormulaId::ALL_3D {
        assert!(!formula.is_2d());
        let src = compose_3d_wgsl(formula, QualityPreset::Balanced);
        assert!(src.len() > 10_000, "{formula:?} shader unexpectedly small");
        assert!(src.contains("fn cs_main"), "{formula:?} lacks cs_main");
        assert!(src.contains("fn cs_post"), "{formula:?} lacks cs_post");
        if let Err(diags) = validate_wgsl(&src) {
            panic!("3D shader for {formula:?} failed naga validation: {diags:?}");
        }
    }
}

#[test]
fn every_builtin_2d_formula_shader_validates() {
    assert_eq!(FormulaId::ALL_2D.len(), 4);
    for formula in FormulaId::ALL_2D {
        assert!(formula.is_2d());
        let src = compose_2d_wgsl(formula, QualityPreset::Balanced);
        assert!(src.len() > 10_000, "{formula:?} shader unexpectedly small");
        assert!(src.contains("fn cs_main"), "{formula:?} lacks cs_main");
        assert!(src.contains("fn cs_post"), "{formula:?} lacks cs_post");
        if let Err(diags) = validate_wgsl(&src) {
            panic!("2D shader for {formula:?} failed naga validation: {diags:?}");
        }
    }
}

#[test]
fn quality_tiers_and_full_shader_validate() {
    for quality in QualityPreset::ALL {
        for formula in [
            FormulaId::Mandelbulb,
            FormulaId::Mandelbox,
            FormulaId::Sierpinski,
        ] {
            let src = compose_3d_wgsl(formula, quality);
            if let Err(d) = validate_wgsl(&src) {
                panic!("3D {formula:?} at {quality:?} failed validation: {d:?}");
            }
        }
        for formula in [FormulaId::Mandelbrot2D, FormulaId::Newton2D] {
            let src = compose_2d_wgsl(formula, quality);
            if let Err(d) = validate_wgsl(&src) {
                panic!("2D {formula:?} at {quality:?} failed validation: {d:?}");
            }
        }
    }

    let full = compose_full_wgsl();
    if let Err(d) = validate_wgsl(&full) {
        panic!("full composed shader failed validation: {d:?}");
    }
    // Export/live fallback shader source is also a valid naga module.
    if let Err(d) = validate_wgsl(SHADER_SRC) {
        panic!("gpu::SHADER_SRC failed validation: {d:?}");
    }
}

#[test]
fn custom_formula_template_validates_and_errors_are_structured() {
    let wrapped = wrap_custom_formula(GOOD_SNIPPET);
    assert!(wrapped.contains("fn custom_de(p: vec3<f32>) -> Field"));
    assert!(wrapped.contains("custom_de(p)"));
    if let Err(d) = validate_wgsl(&wrapped) {
        panic!("wrapped valid custom formula failed validation: {d:?}");
    }

    // The World-facing validator accepts the same snippet and is deterministic.
    let valid = worlds::validate_custom_formula("Sphere", GOOD_SNIPPET).expect("valid custom");
    assert_eq!(valid.name, "Sphere");
    assert_eq!(valid.wrapped_source, wrapped);
    assert_eq!(valid.hash, hash_source(&wrapped));
    assert_eq!(
        valid.hash,
        worlds::validate_custom_formula("Other name", GOOD_SNIPPET)
            .unwrap()
            .hash
    );

    // Broken snippet: naga must return structured diagnostics, never panic.
    let broken_wrapped = wrap_custom_formula(BROKEN_SNIPPET);
    let diags = validate_wgsl(&broken_wrapped).expect_err("broken WGSL must fail validation");
    assert!(!diags.is_empty());
    assert!(
        diags
            .iter()
            .all(|d| d.line >= 1 && d.column >= 1 && !d.message.trim().is_empty()),
        "diagnostics need line, column and message: {diags:?}"
    );

    let errors = worlds::validate_custom_formula("Broken", BROKEN_SNIPPET)
        .expect_err("broken custom formula must return Err");
    assert!(!errors.is_empty());
    assert!(errors
        .iter()
        .all(|e| e.line >= 1 && e.column >= 1 && !e.message.is_empty()));
    // The error points near the missing semicolon on snippet line 2.
    assert!(
        errors.iter().any(|e| (1..=4).contains(&e.line)),
        "expected a snippet-relative line, got {errors:?}"
    );

    // Semantic error (unknown symbol) is structured too.
    let semantic = worlds::validate_custom_formula(
        "Semantic",
        "fn custom_de(p: vec3<f32>) -> Field { return Field(no_such_symbol, 0.0, 0.0, 0.0, 0.0); }",
    )
    .expect_err("unknown symbol must fail");
    assert!(semantic.iter().any(|e| !e.message.trim().is_empty()));

    // Empty source is rejected without invoking naga.
    let empty = worlds::validate_custom_formula("Empty", "  \n ").expect_err("empty source");
    assert_eq!(empty[0].line, 1);
    assert!(empty[0].message.contains("empty") || empty[0].message.contains("Empty"));

    // validate_wgsl on arbitrary broken text never panics.
    let raw = validate_wgsl("this is not wgsl at all !!!").expect_err("garbage input");
    assert!(!raw.is_empty());
    assert!(raw.iter().all(|d| d.line >= 1 && d.column >= 1));
}

#[test]
fn source_hashing_is_stable_and_sensitive() {
    let a = hash_source("fn custom_de() {}");
    let b = hash_source("fn custom_de() {}");
    let c = hash_source("fn custom_de() { }");
    assert_eq!(a, b);
    assert_ne!(a, c);
    assert_ne!(hash_source(""), hash_source(" "));
}
