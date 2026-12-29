//! Local project persistence. No network access, no telemetry.

use crate::model::{parse_scene_json, Project, SceneFile, ScenePreset};
use crate::state::document::{SceneDocument, SCENE_DOCUMENT_SCHEMA_VERSION, SCENE_SCHEMA_VERSION};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Write `text` to a unique temporary file in the same directory, flush and
/// sync it, then atomically rename it over `path`. Removes the temporary file
/// if any step fails.
fn atomic_write_text(path: &Path, text: &str) -> Result<(), String> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "file".to_string());
    let pid = std::process::id();
    let mut tmp = None;
    for _ in 0..1000u32 {
        let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = dir.join(format!(".{name}.{pid}.{n}.tmp"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => {
                tmp = Some((candidate, file));
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(format!("Could not create {}: {e}", candidate.display()));
            }
        }
    }
    let Some((tmp_path, mut file)) = tmp else {
        return Err(format!(
            "Could not find an unused temporary file name for {}",
            path.display()
        ));
    };
    let write_result = (|| -> Result<(), String> {
        file.write_all(text.as_bytes())
            .map_err(|e| format!("Could not write {}: {e}", tmp_path.display()))?;
        file.flush()
            .map_err(|e| format!("Could not flush {}: {e}", tmp_path.display()))?;
        file.sync_all()
            .map_err(|e| format!("Could not sync {}: {e}", tmp_path.display()))?;
        Ok(())
    })();
    drop(file);
    if let Err(e) = write_result {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("Could not replace {}: {e}", path.display()));
    }
    // Best-effort directory sync for crash durability; not all filesystems
    // support fsync on directories, so ignore errors here.
    if let Ok(dir_file) = std::fs::File::open(dir) {
        let _ = dir_file.sync_all();
    }
    Ok(())
}

/// True while the automated AI modal screenshot tour runs. During the tour
/// project saves and AI Lab drafts are disabled, and the tour uses a temporary
/// data folder and worlds folder.
pub fn ai_modal_tour_active() -> bool {
    std::env::var("FRACTAL_ODYSSEY_AI_MODAL_TOUR")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
}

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

/// Path for a unique backup of an unparseable project file, for example
/// `project.corrupt-1767000000000.json.bak`.
fn corrupt_backup_path(path: &Path) -> Option<PathBuf> {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "project".to_string());
    let ext = path.extension().map(|s| s.to_string_lossy().into_owned());
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    for n in 0..1000u32 {
        let suffix = if n == 0 {
            format!("{millis}")
        } else {
            format!("{millis}-{n}")
        };
        let name = match &ext {
            Some(ext) if !ext.is_empty() => format!("{stem}.corrupt-{suffix}.{ext}.bak"),
            _ => format!("{stem}.corrupt-{suffix}.bak"),
        };
        let candidate = path.with_file_name(name);
        if !candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

/// Move (or copy) an unparseable project file out of the way before a save
/// can replace it. Returns the backup path. Never overwrites an existing file.
fn preserve_corrupt_project(path: &Path) -> Result<PathBuf, String> {
    let backup = corrupt_backup_path(path)
        .ok_or_else(|| "could not find an unused backup file name".to_string())?;
    match std::fs::rename(path, &backup) {
        Ok(()) => Ok(backup),
        Err(rename_err) => {
            std::fs::copy(path, &backup).map_err(|copy_err| {
                format!(
                    "could not move ({rename_err}) or copy ({copy_err}) to {}",
                    backup.display()
                )
            })?;
            let _ = std::fs::remove_file(path);
            Ok(backup)
        }
    }
}

fn load_project_at(path: &Path) -> (Project, Vec<String>, Option<String>) {
    if !path.is_file() {
        return (Project::default(), Vec::new(), None);
    }
    match std::fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<Project>(&text) {
            Ok(mut project) => {
                let fixes = project.validate();
                (project, fixes, None)
            }
            Err(e) => {
                let err = match preserve_corrupt_project(path) {
                    Ok(backup) => format!(
                        "Project file could not be parsed ({e}). Started with a fresh project. The corrupt file was backed up to {}.",
                        backup.display()
                    ),
                    Err(backup_err) => format!(
                        "Project file could not be parsed ({e}). Started with a fresh project. Could not back up the corrupt file ({backup_err}); autosave will not overwrite it until a backup can be made."
                    ),
                };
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

pub fn load_project() -> (Project, Vec<String>, Option<String>) {
    load_project_at(&project_path())
}

fn save_project_at(path: &Path, project: &Project) -> Result<PathBuf, String> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;

    if path.is_file() {
        let existing = std::fs::read(path)
            .map_err(|e| format!("Refusing to overwrite unreadable {}: {e}", path.display()))?;
        if serde_json::from_slice::<Project>(&existing).is_ok() {
            let backup = path.with_extension("json.bak");
            std::fs::copy(path, &backup).map_err(|e| {
                format!(
                    "Could not back up {} to {}: {e}",
                    path.display(),
                    backup.display()
                )
            })?;
        } else {
            preserve_corrupt_project(path)?;
        }
    }

    let text = serde_json::to_string_pretty(project)
        .map_err(|e| format!("Could not serialize project: {e}"))?;
    atomic_write_text(path, &text)?;
    Ok(path.to_path_buf())
}

pub fn save_project(project: &Project) -> Result<PathBuf, String> {
    save_project_at(&project_path(), project)
}

/// Atomically write text using a unique temporary file, fsync and rename.
pub fn write_text_atomic(path: &Path, text: &str) -> Result<(), String> {
    atomic_write_text(path, text)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::field_reassign_with_default)]
    use super::*;

    #[test]
    fn corrupt_project_is_backed_up_before_save_and_valid_saves_rotate_backup() {
        let dir = std::env::temp_dir().join(format!("fo-storage-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("project.json");
        std::fs::write(&path, "{ definitely not json").unwrap();

        let (_project, _fixes, err) = load_project_at(&path);
        assert!(err.as_deref().is_some_and(|e| e.contains("backed up")));
        assert!(!path.exists(), "corrupt file must be moved to its backup");
        let backups: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|p| {
                let name = p.file_name().unwrap_or_default().to_string_lossy();
                name.starts_with("project.corrupt-") && name.ends_with(".json.bak")
            })
            .collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(
            std::fs::read_to_string(&backups[0]).unwrap(),
            "{ definitely not json"
        );

        let project = Project::default();
        save_project_at(&path, &project).unwrap();
        save_project_at(&path, &project).unwrap();
        assert!(path.is_file());
        let rotating = path.with_extension("json.bak");
        assert!(rotating.is_file(), "valid saves must keep project.json.bak");
        assert!(
            serde_json::from_str::<Project>(&std::fs::read_to_string(rotating).unwrap()).is_ok()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_write_replaces_content_and_leaves_no_temp_files() {
        let dir = std::env::temp_dir().join(format!("fo-atomic-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("scene.json");
        write_text_atomic(&path, "first").unwrap();
        write_text_atomic(&path, "second").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
        let doc = SceneDocument::from_scene(ScenePreset::default());
        save_scene_document(&path, &doc).unwrap();
        assert!(parse_scene_document(&std::fs::read_to_string(&path).unwrap()).is_ok());
        let temps: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".tmp"))
            .collect();
        assert!(temps.is_empty(), "temporary files left behind: {temps:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn project_round_trips_through_json() {
        let mut p = Project::default();
        p.settings.base_speed = 2.5;
        p.settings.ai_base = "https://lan.example:8443/v1".into();
        p.settings.ai_model = "qwen2.5".into();
        p.settings.ai_allow_remote = true;
        p.settings.ai_ca_cert_path = "/tmp/lan-ca.pem".into();
        p.settings.ai_timeout_s = 45;
        p.bookmarks.push(crate::model::Bookmark::default());
        let text = serde_json::to_string_pretty(&p).unwrap();
        let mut back: Project = serde_json::from_str(&text).unwrap();
        let fixes = back.validate();
        assert!(fixes.is_empty());
        assert!((back.settings.base_speed - 2.5).abs() < 1e-6);
        assert_eq!(back.settings.ai_base, "https://lan.example:8443/v1");
        assert_eq!(back.settings.ai_model, "qwen2.5");
        assert!(back.settings.ai_allow_remote);
        assert_eq!(back.settings.ai_ca_cert_path, "/tmp/lan-ca.pem");
        assert_eq!(back.settings.ai_timeout_s, 45);
        assert_eq!(back.bookmarks.len(), 1);
        // Old projects without AI fields stay safe: loopback only, remote off.
        let old: Project = serde_json::from_str("{\"schema_version\":1}").unwrap();
        assert!(!old.settings.ai_allow_remote);
        assert!(old.settings.ai_base.starts_with("http://127.0.0.1"));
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
    atomic_write_text(path, &text)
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
