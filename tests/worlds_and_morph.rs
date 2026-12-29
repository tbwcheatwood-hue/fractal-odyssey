#![allow(clippy::field_reassign_with_default)]
//! Integration coverage for data-driven worlds, preset morphing and custom
//! WGSL formula validation.

mod common;

use fractal_odyssey::model::{FormulaId, ScenePreset};
use fractal_odyssey::state::CustomFormulaRef;
use fractal_odyssey::worlds;
use std::path::PathBuf;

const GOOD_SNIPPET: &str = "fn custom_de(p: vec3<f32>) -> Field {\n    let q = domain(p);\n    let d = (length(q) - 1.0) * 0.5;\n    return Field(max(d, 0.0), abs(length(q) - 1.0), length(q), 1.0, 0.0);\n}\n";

fn cleanup(dir: &PathBuf) {
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn builtin_worlds_load_from_versioned_ron_assets() {
    let curated = worlds::curated_worlds();
    assert_eq!(curated.len(), 9, "nine curated 3D worlds");
    let expected_ids = [
        "golden-cathedral",
        "emerald-labyrinth",
        "obsidian-citadel",
        "sapphire-abyss",
        "celestial-gardens",
        "infinite-machinery",
        "white-expanse",
        "dreamscape",
        "organic-tides",
    ];
    for id in expected_ids {
        assert!(
            curated.iter().any(|w| w.id == id),
            "missing built-in world {id}"
        );
    }
    for w in &curated {
        let mut copy = w.clone();
        let fixes = copy.validate();
        assert!(fixes.is_empty(), "{} needed fixes: {fixes:?}", w.id);
        assert!(!w.scene.name.is_empty());
        assert!(w.scene.camera.pitch_deg.abs() <= 90.0);
    }

    let scenes_2d = worlds::gallery_2d_scenes();
    assert_eq!(scenes_2d.len(), 4);
    let mut formulas: Vec<FormulaId> = scenes_2d.iter().map(|s| s.formula).collect();
    formulas.sort_by_key(|f| f.gpu_id());
    let mut expected = FormulaId::ALL_2D.to_vec();
    expected.sort_by_key(|f| f.gpu_id());
    assert_eq!(formulas, expected);
    assert!(scenes_2d.iter().all(|s| s.formula.is_2d()));

    // The RON files use a versioned envelope and parse through the public API.
    let golden_text = include_str!("../assets/worlds/golden-cathedral.ron");
    let golden = worlds::parse_world_preset_file(golden_text).expect("built-in RON parses");
    assert_eq!(golden.id, "golden-cathedral");
    assert_eq!(golden.scene.formula, FormulaId::Mandelbox);
    assert!(!golden.guided_path.is_empty());
    assert!(worlds::parse_world_preset_file("(schema_version: 1, world: (").is_err());
    let mandelbrot_text = include_str!("../assets/worlds/2d-mandelbrot.ron");
    let mandelbrot = worlds::parse_scene_preset_file(mandelbrot_text).expect("2D RON parses");
    assert_eq!(mandelbrot.formula, FormulaId::Mandelbrot2D);
    assert!(worlds::parse_scene_preset_file("not ron").is_err());
}

#[test]
fn preset_morph_interpolates_values_and_hits_exact_endpoints() {
    let curated = worlds::curated_worlds();
    let a = curated
        .iter()
        .find(|w| w.id == "golden-cathedral")
        .expect("golden-cathedral");
    let b = curated
        .iter()
        .find(|w| w.id == "sapphire-abyss")
        .expect("sapphire-abyss");
    assert_ne!(
        a.scene.formula, b.scene.formula,
        "test needs a cross-formula pair"
    );

    let start = worlds::interpolate_presets(a, b, 0.0);
    let end = worlds::interpolate_presets(a, b, 1.0);
    let mid = worlds::interpolate_presets(a, b, 0.5);

    // Endpoints reproduce the source look exactly (the morph id/name differ).
    assert_eq!(start.scene.formula, a.scene.formula);
    assert_eq!(start.scene.fractal, a.scene.fractal);
    assert_eq!(start.scene.material, a.scene.material);
    assert_eq!(start.scene.palette, a.scene.palette);
    assert_eq!(start.scene.lighting, a.scene.lighting);
    assert_eq!(start.scene.camera, a.scene.camera);
    assert_eq!(end.scene.formula, b.scene.formula);
    assert_eq!(end.scene.fractal, b.scene.fractal);
    assert_eq!(end.scene.material, b.scene.material);
    assert_eq!(end.scene.palette, b.scene.palette);
    assert_eq!(end.scene.lighting, b.scene.lighting);
    assert_eq!(end.scene.camera, b.scene.camera);

    // Interior values interpolate linearly for continuous fields.
    let p_a = a.scene.fractal.power;
    let p_b = b.scene.fractal.power;
    assert!((mid.scene.fractal.power - (p_a + p_b) * 0.5).abs() < 1.0e-4);
    for c in 0..3 {
        let expected = (a.scene.palette[0][c] + b.scene.palette[0][c]) * 0.5;
        assert!((mid.scene.palette[0][c] - expected).abs() < 1.0e-4);
    }
    let exposure_mid = (a.scene.lighting.exposure + b.scene.lighting.exposure) * 0.5;
    assert!((mid.scene.lighting.exposure - exposure_mid).abs() < 1.0e-4);
    for i in 0..3 {
        let expected = (a.scene.camera.position[i] + b.scene.camera.position[i]) * 0.5;
        assert!(
            (mid.scene.camera.position[i] - expected).abs() < 1.0e-4,
            "camera component {i}"
        );
    }
    // Cross-formula morph switches formula at the midpoint and is experimental.
    assert_eq!(
        worlds::interpolate_presets(a, b, 0.25).scene.formula,
        a.scene.formula
    );
    assert_eq!(
        worlds::interpolate_presets(a, b, 0.75).scene.formula,
        b.scene.formula
    );
    assert!(mid.scene.experimental);
    assert!(start.scene.experimental);
    assert!(end.scene.experimental);

    // Validation and robustness.
    let mut validated = mid.clone();
    let fixes = validated.validate();
    assert!(fixes.is_empty(), "morph should validate cleanly: {fixes:?}");
    assert!(mid.scene.camera.pitch_deg.abs() <= 90.0);
    assert!(mid.scene.fractal.power.is_finite());
    assert!(mid
        .guided_path
        .iter()
        .all(|k| k.t.is_finite() && k.t >= 0.0));
    let nan_t = worlds::interpolate_presets(a, b, f32::NAN);
    assert_eq!(nan_t.scene.formula, a.scene.formula);
    let high_t = worlds::interpolate_presets(a, b, 99.0);
    assert_eq!(high_t.scene.formula, b.scene.formula);

    // Same-formula morph is not forced experimental.
    let emerald = curated
        .iter()
        .find(|w| w.id == "emerald-labyrinth")
        .unwrap();
    let white = curated.iter().find(|w| w.id == "white-expanse").unwrap();
    assert_eq!(emerald.scene.formula, white.scene.formula);
    let same = worlds::interpolate_presets(emerald, white, 0.5);
    assert_eq!(
        same.scene.experimental,
        emerald.scene.experimental || white.scene.experimental
    );
}

#[test]
fn user_worlds_load_from_a_folder_and_bad_files_are_reported() {
    let dir = common::temp_dir("user-worlds");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("golden-cathedral.ron"),
        include_str!("../assets/worlds/golden-cathedral.ron"),
    )
    .unwrap();
    std::fs::write(dir.join("broken.ron"), "(schema_version: 1, world: (").unwrap();
    std::fs::write(dir.join("notes.txt"), "ignored").unwrap();

    let (loaded, errors) = worlds::load_user_worlds_from(&dir);
    assert_eq!(loaded.len(), 1, "one valid user world");
    assert_eq!(loaded[0].id, "golden-cathedral");
    assert!(loaded[0].custom, "user worlds are marked custom");
    assert!(!errors.is_empty(), "broken RON should report an error");
    assert!(
        errors.iter().any(|e| e.contains("broken.ron")),
        "error should name the bad file: {errors:?}"
    );
    cleanup(&dir);

    // Missing folder is not an error.
    let missing = common::temp_dir("missing-user-worlds");
    let (loaded, errors) = worlds::load_user_worlds_from(&missing);
    assert!(loaded.is_empty());
    assert!(errors.is_empty());
}

#[test]
fn custom_formula_validation_is_structured_and_never_panics() {
    let good = worlds::validate_custom_formula("Sphere", GOOD_SNIPPET)
        .expect("valid custom snippet must pass");
    assert_eq!(good.name, "Sphere");
    assert!(good.wrapped_source.contains("fn custom_de"));
    assert!(good.wrapped_source.len() > GOOD_SNIPPET.len());
    let again = worlds::validate_custom_formula("Sphere", GOOD_SNIPPET).unwrap();
    assert_eq!(good.hash, again.hash, "hash must be deterministic");
    let changed = worlds::validate_custom_formula(
        "Sphere",
        "fn custom_de(p: vec3<f32>) -> Field {\n    return Field(length(p) - 1.0, 0.0, 0.0, 1.0, 0.0);\n}\n",
    )
    .unwrap();
    assert_ne!(good.hash, changed.hash);

    // Syntax error on line 2 of the user snippet is reported near line 2.
    let syntax = worlds::validate_custom_formula(
        "Broken",
        "fn custom_de(p: vec3<f32>) -> Field {\n    let q = domain(p)\n    return Field(1.0, 1.0, 1.0, 1.0, 0.0);\n}\n",
    )
    .expect_err("missing semicolon must fail");
    assert!(!syntax.is_empty());
    assert!(
        syntax.iter().any(|e| (1..=4).contains(&e.line)),
        "expected line near the snippet, got {syntax:?}"
    );

    // Name resolution error is a structured validation error, not a panic.
    let semantic = worlds::validate_custom_formula(
        "Broken",
        "fn custom_de(p: vec3<f32>) -> Field { return Field(not_a_symbol, 0.0, 0.0, 0.0, 0.0); }",
    )
    .expect_err("unknown symbol must fail");
    assert!(semantic
        .iter()
        .all(|e| e.line >= 1 && e.column >= 1 && !e.message.trim().is_empty()));

    // Type error is also reported cleanly.
    let type_error = worlds::validate_custom_formula(
        "TypeError",
        "fn custom_de(p: vec3<f32>) -> Field { return 42; }",
    )
    .expect_err("wrong return type must fail");
    assert!(type_error.iter().any(|e| !e.message.is_empty()));

    // Empty/whitespace snippets are rejected.
    let empty = worlds::validate_custom_formula("Empty", "  \n\t ").expect_err("empty fails");
    assert_eq!(empty[0].line, 1);
    assert!(!empty[0].message.is_empty());

    // Direct shader validation reports line/column for broken WGSL.
    let diags = fractal_odyssey::shaders::validate_wgsl("fn broken( {").expect_err("invalid WGSL");
    assert!(diags.iter().all(|d| d.line >= 1 && d.column >= 1));
    assert!(diags.iter().any(|d| !d.message.trim().is_empty()));
}

#[test]
fn scene_document_metadata_uses_the_shared_custom_formula_contract() {
    // Guard against accidental drift between fields used by UI and storage.
    let mut doc = fractal_odyssey::state::SceneDocument::from_scene(ScenePreset::default());
    doc.custom_formula = Some(CustomFormulaRef {
        id: "sphere".into(),
        name: "Sphere".into(),
        source: GOOD_SNIPPET.into(),
        revision: 1,
    });
    let fixes = doc.validate();
    assert!(fixes.is_empty());
    assert!(doc.custom_formula.is_some());
}
