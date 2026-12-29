#![allow(clippy::field_reassign_with_default)]
//! Integration coverage for versioned SceneDocument persistence, legacy
//! migration, validation and bounded undo history.

mod common;

use fractal_odyssey::model::{FormulaId, SceneFile, ScenePreset, SCENE_DOCUMENT_SCHEMA_VERSION};
use fractal_odyssey::state::history::History;
use fractal_odyssey::state::{CustomFormulaRef, PresetMorph, SceneDocument};
use fractal_odyssey::storage;
use serde_json::json;

fn sample_scene() -> ScenePreset {
    let mut scene = ScenePreset::default();
    scene.id = "test-scene".into();
    scene.name = "Test Scene — Ünïcode".into();
    scene.description = "Integration test scene".into();
    scene.formula = FormulaId::Mandelbulb;
    scene.fractal.power = 7.25;
    scene.fractal.fold = 1.25;
    scene.palette_name = "Aurum".into();
    scene
}

#[test]
fn scene_document_round_trips_with_morph_and_custom_formula() {
    let mut doc = SceneDocument::from_scene(sample_scene());
    doc.preset_morph = Some(PresetMorph {
        from: "golden-cathedral".into(),
        to: "emerald-labyrinth".into(),
        t: 0.35,
        playing: true,
    });
    doc.custom_formula = Some(CustomFormulaRef {
        id: "sphere".into(),
        name: "Sphere".into(),
        source: "fn custom_de(p: vec3<f32>) -> Field { return Field(1.0, 0.0, 0.0, 1.0, 0.0); }"
            .into(),
        revision: 3,
    });
    assert!(doc.validate().is_empty());

    let json_text = storage::scene_document_to_json(&doc).expect("serialize document");
    let back = storage::parse_scene_document(&json_text).expect("parse document");
    assert_eq!(back.schema_version, SCENE_DOCUMENT_SCHEMA_VERSION);
    assert_eq!(back.scene.id, "test-scene");
    assert_eq!(back.scene.name, "Test Scene — Ünïcode");
    assert_eq!(back.scene.formula, FormulaId::Mandelbulb);
    assert!((back.scene.fractal.power - 7.25).abs() < 1.0e-6);
    assert_eq!(back.preset_morph, doc.preset_morph);
    assert_eq!(back.custom_formula, doc.custom_formula);

    // File round trip uses the same format.
    let dir = common::temp_dir("scene-doc");
    let path = dir.join("scene.json");
    storage::save_scene_document(&path, &doc).expect("save scene document");
    let loaded = storage::load_scene_document(&path).expect("load scene document");
    assert_eq!(loaded.scene.name, "Test Scene — Ünïcode");
    assert_eq!(loaded.custom_formula, doc.custom_formula);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn legacy_bare_scene_preset_is_migrated_forward() {
    let scene = sample_scene();
    let legacy = serde_json::to_string(&scene).unwrap();
    // A bare ScenePreset has no top-level `scene` object.
    let value: serde_json::Value = serde_json::from_str(&legacy).unwrap();
    assert!(value.get("scene").is_none());
    assert_eq!(value["schema_version"], 1);

    let doc = storage::parse_scene_document(&legacy).expect("legacy bare scene migrates");
    assert_eq!(doc.schema_version, SCENE_DOCUMENT_SCHEMA_VERSION);
    assert_eq!(doc.scene.id, "test-scene");
    assert_eq!(doc.scene.name, "Test Scene — Ünïcode");
    assert_eq!(doc.scene.formula, FormulaId::Mandelbulb);
    assert!((doc.scene.fractal.power - 7.25).abs() < 1.0e-6);
    assert!(doc.preset_morph.is_none());
    assert!(doc.custom_formula.is_none());
}

#[test]
fn legacy_scene_file_wrapper_is_migrated_forward() {
    let scene = sample_scene();
    let wrapper = SceneFile::new(&scene);
    let legacy = serde_json::to_string(&wrapper).unwrap();
    let doc = storage::parse_scene_document(&legacy).expect("legacy SceneFile migrates");
    assert_eq!(doc.schema_version, SCENE_DOCUMENT_SCHEMA_VERSION);
    assert_eq!(doc.scene.formula, FormulaId::Mandelbulb);
    assert!((doc.scene.fractal.power - 7.25).abs() < 1.0e-6);

    // Unwrapped `{ "scene": ... }` legacy object is also accepted.
    let unwrapped = json!({ "scene": scene }).to_string();
    let doc = storage::parse_scene_document(&unwrapped).expect("unwrapped scene migrates");
    assert_eq!(doc.schema_version, SCENE_DOCUMENT_SCHEMA_VERSION);
    assert_eq!(doc.scene.name, "Test Scene — Ünïcode");
}

#[test]
fn invalid_scene_json_is_rejected_with_readable_errors() {
    assert!(storage::parse_scene_document("not json").is_err());
    assert!(storage::parse_scene_document("[]").is_err());
    assert!(storage::parse_scene_document("{}").is_err());
    assert!(storage::parse_scene_document(r#"{"scene": 5}"#).is_err());
    let err = storage::parse_scene_document(r#"{"scene":{"fractal":"oops"}}"#).unwrap_err();
    assert!(!err.trim().is_empty());
    assert!(storage::parse_scene_document(
        r#"{"schema_version":2,"scene":{"formula":"no_such_formula"}}"#
    )
    .is_err());
}

#[test]
fn document_validation_clamps_values_and_clears_empty_metadata() {
    let mut doc = SceneDocument::from_scene(sample_scene());
    doc.schema_version = 999;
    doc.scene.fractal.power = 1.0e9;
    doc.scene.fractal.scale = -5.0;
    doc.scene.camera.pitch_deg = 250.0;
    doc.preset_morph = Some(PresetMorph {
        from: String::new(),
        to: "to".into(),
        t: 9.0,
        playing: false,
    });
    doc.custom_formula = Some(CustomFormulaRef {
        name: "   ".into(),
        source: "   ".into(),
        ..CustomFormulaRef::default()
    });
    let fixes = doc.validate();
    assert!(!fixes.is_empty());
    assert_eq!(doc.schema_version, SCENE_DOCUMENT_SCHEMA_VERSION);
    assert!(doc.scene.fractal.power.is_finite());
    assert!(doc.scene.fractal.power <= 32.0);
    assert!(doc.scene.fractal.scale >= 0.5);
    assert!(doc.scene.camera.pitch_deg.abs() <= 90.0);
    assert!(doc.preset_morph.is_none(), "empty morph pair is cleared");
    assert!(
        doc.custom_formula.is_none(),
        "empty custom source is cleared"
    );

    // A valid morph keeps its t clamped to 0..1.
    doc.preset_morph = Some(PresetMorph {
        from: "a".into(),
        to: "b".into(),
        t: 9.0,
        playing: true,
    });
    doc.validate();
    assert_eq!(doc.preset_morph.as_ref().unwrap().t, 1.0);
}

#[test]
fn history_is_bounded_coalesces_sliders_and_drops_redo_branches() {
    let mut history: History<i32> = History::new(4);
    let mut index = 0usize;
    assert!(!history.can_undo(index));
    assert!(!history.can_redo(index));

    for value in 0..7 {
        assert!(history.record(value, &mut index));
    }
    assert_eq!(history.len(), 4);
    assert_eq!(*history.get(index).unwrap(), 6);
    assert!(history.can_undo(index));
    assert!(!history.can_redo(index));

    // Coalescing a slider drag updates the top entry without growing the stack.
    assert!(history.coalesce_top(60));
    assert_eq!(history.len(), 4);
    assert_eq!(*history.get(index).unwrap(), 60);

    // Moving back and recording drops the redo branch.
    index = 1;
    assert!(history.can_redo(index));
    assert!(history.record(99, &mut index));
    assert_eq!(history.to_vec(), vec![3, 4, 99]);
    assert_eq!(index, 2);
    assert!(!history.record(99, &mut index), "duplicate top is ignored");

    // Recording a reset replaces the stack with one entry.
    history.reset(7, &mut index);
    assert_eq!(history.len(), 1);
    assert_eq!(index, 0);
    assert_eq!(*history.get(0).unwrap(), 7);
    assert_eq!(history.capacity_limit(), 4);
    assert!(!history.can_undo(0));
    assert!(!history.can_redo(0));

    // Default history limit matches the documented 80 snapshots.
    let default_history: History<i32> = History::default();
    assert_eq!(default_history.capacity_limit(), 80);
}
