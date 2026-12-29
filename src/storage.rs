//! Local project persistence. No network access, no telemetry.

use crate::model::Project;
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
    candidates.into_iter().find(|p| p.is_dir()).map(|p| p.canonicalize().unwrap_or(p))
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
        Err(e) => (Project::default(), Vec::new(), Some(format!("Could not read project file: {e}"))),
    }
}

pub fn save_project(project: &Project) -> Result<PathBuf, String> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    let path = project_path();
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(project).map_err(|e| format!("Could not serialize project: {e}"))?;
    std::fs::write(&tmp, text).map_err(|e| format!("Could not write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("Could not replace {}: {e}", path.display()))?;
    Ok(path)
}

pub fn write_text_atomic(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
        }
    }
    std::fs::write(path, text).map_err(|e| format!("Could not write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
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
