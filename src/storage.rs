//! Local project persistence. No network access, no telemetry.

use crate::model::{parse_scene_json, Project, SceneFile, ScenePreset};
use crate::state::document::{SceneDocument, SCENE_DOCUMENT_SCHEMA_VERSION, SCENE_SCHEMA_VERSION};
use std::path::{Path, PathBuf};

/// Root data folder. Override with FRACTAL_ODYSSEY_HOME for portable installs.
pub fn data_dir() -> PathBuf {
    if let Ok(p) = std::env::var("FRACTAL_ODYSSEY_HOME") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    dirs_next::data_dir()
        .map(|d| d.join("fractal-odyssey"))
        .unwrap_or_else(|| PathBuf::from("fractal-odyssey-data"))
}

pub fn project_path() -> PathBuf {
    data_dir().join("project.json")
}

pub fn thumbs_dir() -> PathBuf {
    data_dir().join("thumbnails")
}

pub fn exports_dir() -> PathBuf {
    if let Some(p) = dirs_next::picture_dir() {
        p.join("Fractal Odyssey")
    } else {
        data_dir().join("exports")
    }
}

/// Locate the bundled gallery. It is read-only; user thumbnails go to data_dir.
pub fn gallery_dir() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("FRACTAL_GALLERY_DIR") {
        let path = PathBuf::from(p);
        if path.is_dir() {
            return Some(path);
        }
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("gallery"));
            candidates.push(dir.join("../gallery"));
            candidates.push(dir.join("../../gallery"));
            // Installed layout: PREFIX/bin/fractal-odyssey + PREFIX/share/fractal-odyssey/gallery
            candidates.push(dir.join("../share/fractal-odyssey/gallery"));
        }
    }
    candidates.push(data_dir().join("gallery"));
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("gallery"));
        candidates.push(cwd.join("../gallery"));
    }
    candidates
        .into_iter()
        .find(|p| p.is_dir())
        .map(|p| p.canonicalize().unwrap_or(p))
}

/// Thumbnail path for a world: cached user thumbnail first, then the bundle.
pub fn find_thumbnail(world_id: &str) -> Option<PathBuf> {
    let cached = thumbs_dir().join(format!("{world_id}.png"));
    if cached.is_file() {
        return Some(cached);
    }
    if let Some(g) = gallery_dir() {
        let bundled = g.join(format!("{world_id}.png"));
        if bundled.is_file() {
            return Some(bundled);
        }
    }
    None
}

pub fn load_project() -> (Project, Vec<String>, Option<String>) {
    let path = project_path();
    if !path.is_file() {
        return (Project::default(), Vec::new(), None);
    }
    match std::fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<Project>(&text) {
            Ok(mut project) => {
                let fixes = project.validate();
                (project, fixes, None)
            }
            Err(e) => {
                let err = format!("Project file could not be parsed ({e}). Started with a fresh project; the old file was left untouched.");
                (Project::default(), Vec::new(), Some(err))
            }
        },
        Err(e) => (
            Project::default(),
            Vec::new(),
            Some(format!("Could not read project file: {e}")),
        ),
    }
}

pub fn save_project(project: &Project) -> Result<PathBuf, String> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    let path = project_path();
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(project)
        .map_err(|e| format!("Could not serialize project: {e}"))?;
    std::fs::write(&tmp, text).map_err(|e| format!("Could not write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, &path)
        .map_err(|e| format!("Could not replace {}: {e}", path.display()))?;
    Ok(path)
}

pub fn write_text_atomic(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
        }
    }
    std::fs::write(path, text).map_err(|e| format!("Could not write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::field_reassign_with_default)]
    use super::*;

    #[test]
    fn project_round_trips_through_json() {
        let mut p = Project::default();
        p.settings.base_speed = 2.5;
        p.bookmarks.push(crate::model::Bookmark::default());
        let text = serde_json::to_string_pretty(&p).unwrap();
        let mut back: Project = serde_json::from_str(&text).unwrap();
        let fixes = back.validate();
        assert!(fixes.is_empty());
        assert!((back.settings.base_speed - 2.5).abs() < 1e-6);
        assert_eq!(back.bookmarks.len(), 1);
    }
}

/// Parse a scene document from JSON. Accepts, in order:
/// 1. the current versioned `SceneDocument` (schema version 2+),
/// 2. a legacy `SceneFile` wrapper (`kind: "fractal-odyssey.scene"`),
/// 3. a legacy bare `ScenePreset` (schema version 1).
///
/// Legacy inputs are migrated forward into a validated `SceneDocument`.
pub fn parse_scene_document(text: &str) -> Result<SceneDocument, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("Invalid JSON: {e}"))?;
    let Some(obj) = value.as_object() else {
        return Err("Scene document must be a JSON object.".into());
    };
    if obj.is_empty() {
        return Err("Scene document is empty.".into());
    }
    let version = value
        .get("schema_version")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let is_new_document = value.get("scene").is_some()
        && (version >= SCENE_DOCUMENT_SCHEMA_VERSION as u64
            || value.get("preset_morph").is_some()
            || value.get("custom_formula").is_some());
    if is_new_document {
        let mut doc: SceneDocument = serde_json::from_value(value)
            .map_err(|e| format!("Scene document does not match the schema: {e}"))?;
        let fixes = doc.validate();
        if !fixes.is_empty() {
            eprintln!("Scene document migration fixes: {}", fixes.join(" "));
        }
        return Ok(doc);
    }
    // Legacy formats: SceneFile wrapper or bare ScenePreset.
    let has_kind = value.get("kind").and_then(|k| k.as_str()) == Some("fractal-odyssey.scene")
        || (value.get("scene").is_some() && value.get("kind").is_some());
    if has_kind {
        let wrapper: SceneFile = serde_json::from_value(value)
            .map_err(|e| format!("Legacy scene file does not match the schema: {e}"))?;
        if wrapper.schema_version > SCENE_SCHEMA_VERSION {
            eprintln!(
                "Legacy scene file schema {} is newer than {}; loading with best effort.",
                wrapper.schema_version, SCENE_SCHEMA_VERSION
            );
        }
        let mut doc = SceneDocument::from_scene(wrapper.scene);
        doc.schema_version = SCENE_DOCUMENT_SCHEMA_VERSION;
        let fixes = doc.validate();
        if !fixes.is_empty() {
            eprintln!("Scene document migration fixes: {}", fixes.join(" "));
        }
        return Ok(doc);
    }
    // Wrapper without a kind/schema (older experimental saves): only a valid
    // scene object is accepted; `{"scene": 5}` is rejected.
    if let Some(scene_value) = value.get("scene") {
        if !scene_value.is_object() {
            return Err("Scene document has an invalid 'scene' field.".into());
        }
        let mut scene: ScenePreset = serde_json::from_value(scene_value.clone())
            .map_err(|e| format!("Scene does not match the schema: {e}"))?;
        let fixes = scene.validate();
        if !fixes.is_empty() {
            eprintln!("Scene document migration fixes: {}", fixes.join(" "));
        }
        let mut doc = SceneDocument::from_scene(scene);
        doc.schema_version = SCENE_DOCUMENT_SCHEMA_VERSION;
        return Ok(doc);
    }
    // Bare ScenePreset (legacy schema version 1). Require at least one
    // recognised scene field so arbitrary objects such as {"foo": 1} fail.
    const SCENE_KEYS: [&str; 14] = [
        "formula",
        "fractal",
        "material",
        "lighting",
        "camera",
        "render",
        "palette",
        "animation",
        "name",
        "description",
        "id",
        "tags",
        "experimental",
        "palette_offset",
    ];
    if !SCENE_KEYS.iter().any(|k| obj.contains_key(*k)) {
        return Err("Scene document has no recognised scene fields.".into());
    }
    let scene: ScenePreset = parse_scene_json(text)?;
    let mut doc = SceneDocument::from_scene(scene);
    doc.schema_version = SCENE_DOCUMENT_SCHEMA_VERSION;
    let fixes = doc.validate();
    if !fixes.is_empty() {
        eprintln!("Scene document migration fixes: {}", fixes.join(" "));
    }
    Ok(doc)
}

/// Serialize a scene document as pretty JSON.
pub fn scene_document_to_json(doc: &SceneDocument) -> Result<String, String> {
    serde_json::to_string_pretty(doc)
        .map_err(|e| format!("Could not serialize scene document: {e}"))
}

/// Load and validate a scene document file, migrating legacy JSON if needed.
pub fn load_scene_document(path: &Path) -> Result<SceneDocument, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    parse_scene_document(&text)
}

/// Save a scene document as JSON (atomic replace via a temporary file).
pub fn save_scene_document(path: &Path, doc: &SceneDocument) -> Result<(), String> {
    let text = scene_document_to_json(doc)?;
    let tmp = path.with_extension("json.tmp");
    if let Some(parent) = tmp.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
        }
    }
    std::fs::write(&tmp, text).map_err(|e| format!("Could not write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path)
        .map_err(|e| format!("Could not replace {}: {e}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod document_tests {
    #![allow(clippy::field_reassign_with_default)]
    use super::*;
    use crate::model::ScenePreset;

    #[test]
    fn scene_document_round_trips_and_validates() {
        let mut scene = ScenePreset::default();
        scene.name = "Round Trip".into();
        let mut doc = SceneDocument::from_scene(scene);
        doc.preset_morph = Some(crate::state::document::PresetMorph {
            from: "golden-cathedral".into(),
            to: "emerald-labyrinth".into(),
            t: 1.7,
            playing: true,
        });
        let text = scene_document_to_json(&doc).unwrap();
        let mut back = parse_scene_document(&text).unwrap();
        assert_eq!(back.schema_version, SCENE_DOCUMENT_SCHEMA_VERSION);
        assert_eq!(back.scene.name, "Round Trip");
        assert!((back.preset_morph.as_ref().unwrap().t - 1.0).abs() < 1e-6);
        back.validate();
        assert_eq!(back.scene.name, "Round Trip");
    }

    #[test]
    fn legacy_scene_file_and_bare_scene_migrate() {
        let scene = ScenePreset::default();
        let legacy_file = serde_json::to_string(&SceneFile::new(&scene)).unwrap();
        let doc = parse_scene_document(&legacy_file).unwrap();
        assert_eq!(doc.schema_version, SCENE_DOCUMENT_SCHEMA_VERSION);
        assert_eq!(doc.scene.formula, scene.formula);
        let bare = serde_json::to_string(&scene).unwrap();
        let doc2 = parse_scene_document(&bare).unwrap();
        assert_eq!(doc2.schema_version, SCENE_DOCUMENT_SCHEMA_VERSION);
        assert_eq!(doc2.scene.formula, scene.formula);
    }

    #[test]
    fn invalid_document_is_rejected_without_panicking() {
        assert!(parse_scene_document("{ not json").is_err());
        assert!(parse_scene_document("{\"scene\": 5}").is_err());
    }
}
