//! First-class AI world persistence.
//!
//! Saved AI fractals are ordinary `WorldPreset` JSON files named
//! `ai_<slug>.json` inside the user worlds folder. They load through the same
//! world catalog as built-in and user RON worlds, so Flight, Orbit, Capture
//! Studio and the timeline all work without special cases.

use super::schema::AiFractalSpec;
use crate::model::{ScenePreset, WorldPreset};
use crate::state::document::sanitize_id;
use std::path::{Path, PathBuf};

/// Filesystem-safe, short slug for an AI fractal file name.
pub fn ai_world_slug(spec: &AiFractalSpec) -> String {
    let source = if spec.name.trim().is_empty() {
        &spec.id
    } else {
        &spec.name
    };
    let mut out = String::new();
    let mut last_dash = false;
    for ch in source.chars().flat_map(char::to_lowercase) {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
        if out.len() >= 48 {
            break;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "ai-fractal".into()
    } else {
        out
    }
}

fn world_preset_from_spec(scene: &ScenePreset, spec: &AiFractalSpec) -> WorldPreset {
    let mut spec = spec.clone();
    spec.sanitize();
    let world_id = sanitize_id(&format!("ai-{}", spec.id), "ai-fractal");
    let mut scene = scene.clone();
    scene.id = world_id.clone();
    scene.name = spec.name.clone();
    scene.description = spec.description.clone();
    scene.tags.retain(|t| !t.eq_ignore_ascii_case("AI"));
    scene.tags.push("AI".into());
    for tag in &spec.tags {
        if !scene.tags.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
            scene.tags.push(tag.clone());
        }
    }
    scene.ai_fractal = Some(spec.clone());
    let mut tags = scene.tags.clone();
    if !tags.iter().any(|t| t.eq_ignore_ascii_case("AI")) {
        tags.push("AI".into());
    }
    WorldPreset {
        id: world_id,
        name: spec.name,
        blurb: spec.description,
        tags,
        scene,
        guided_path: Vec::new(),
        guided_duration: 24.0,
        guided_loop: true,
        custom: true,
        favorite: spec.favorite,
        thumbnail: None,
    }
}

fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = path.with_extension(format!("json.tmp-{}-{nanos}", std::process::id()));
    if let Err(e) = std::fs::write(&tmp, text) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Cannot write {}: {e}", tmp.display()));
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Cannot replace {}: {e}", path.display()));
    }
    Ok(())
}

/// Save one AI fractal as `ai_<slug>.json` under `dir`.
pub fn save_ai_world_to(
    dir: &Path,
    scene: &ScenePreset,
    spec: &AiFractalSpec,
) -> Result<PathBuf, String> {
    let world = world_preset_from_spec(scene, spec);
    let path = dir.join(format!("ai_{}.json", ai_world_slug(spec)));
    let json = serde_json::to_string_pretty(&world)
        .map_err(|e| format!("Cannot serialize AI world: {e}"))?;
    write_atomic(&path, &json)?;
    Ok(path)
}

/// Save one AI fractal into the app's user worlds folder.
pub fn save_ai_world(scene: &ScenePreset, spec: &AiFractalSpec) -> Result<PathBuf, String> {
    save_ai_world_to(&crate::worlds::user_worlds_dir(), scene, spec)
}

/// Export a shareable AI fractal file. The file is a sanitized `AiFractalSpec`
/// JSON object containing the prompt, genome or WGSL code, palette and camera.
pub fn export_ai_fractal_to(path: &Path, spec: &AiFractalSpec) -> Result<(), String> {
    let mut spec = spec.clone();
    spec.sanitize();
    let json = serde_json::to_string_pretty(&spec)
        .map_err(|e| format!("Cannot serialize AI fractal file: {e}"))?;
    write_atomic(path, &json)
}

/// Import a shareable AI fractal file. Accepts both a bare `AiFractalSpec`
/// export and a saved `ai_*.json` world file that holds an AI spec.
pub fn import_ai_fractal_from(path: &Path) -> Result<AiFractalSpec, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| format!("{}: invalid JSON: {e}", path.display()))?;
    let Some(obj) = value.as_object() else {
        return Err(format!(
            "{} is not a valid AI fractal file.",
            path.display()
        ));
    };
    let is_share_file =
        obj.contains_key("mode") && (obj.contains_key("id") || obj.contains_key("name"));
    let has_scene = obj.contains_key("scene");
    if is_share_file {
        if let Ok(mut spec) = serde_json::from_value::<AiFractalSpec>(value.clone()) {
            spec.sanitize();
            return Ok(spec);
        }
    }
    if has_scene {
        if let Ok(mut world) = serde_json::from_value::<WorldPreset>(value) {
            if let Some(mut spec) = world.scene.ai_fractal.take() {
                spec.sanitize();
                return Ok(spec);
            }
        }
    }
    Err(format!(
        "{} is not a valid AI fractal file.",
        path.display()
    ))
}

/// Load `ai_*.json` AI worlds from a folder. Missing folder is not an error.
pub fn load_ai_worlds_from(dir: &Path) -> (Vec<WorldPreset>, Vec<String>) {
    let mut worlds = Vec::new();
    let mut errors = Vec::new();
    let read = match std::fs::read_dir(dir) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (worlds, errors),
        Err(e) => {
            errors.push(format!("{}: {e}", dir.display()));
            return (worlds, errors);
        }
    };
    for entry in read.flatten() {
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if !name.starts_with("ai_")
            || path.extension().and_then(|e| e.to_str()) != Some("json")
            || !path.is_file()
        {
            continue;
        }
        match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<WorldPreset>(&text) {
                Ok(mut w) => {
                    w.custom = true;
                    if w.scene.ai_fractal.is_none() {
                        errors.push(format!(
                            "{}: AI world has no AI fractal spec",
                            path.display()
                        ));
                        continue;
                    }
                    if let Some(spec) = &mut w.scene.ai_fractal {
                        spec.favorite = w.favorite;
                        spec.sanitize();
                    }
                    if !w.tags.iter().any(|t| t.eq_ignore_ascii_case("AI")) {
                        w.tags.push("AI".into());
                    }
                    if !w.scene.tags.iter().any(|t| t.eq_ignore_ascii_case("AI")) {
                        w.scene.tags.push("AI".into());
                    }
                    worlds.push(w);
                }
                Err(e) => errors.push(format!("{}: invalid AI world JSON: {e}", path.display())),
            },
            Err(e) => errors.push(format!("{}: {e}", path.display())),
        }
    }
    worlds.sort_by(|a, b| a.id.cmp(&b.id));
    (worlds, errors)
}

/// All saved AI specs from the user worlds folder, deduped by id.
pub fn list_saved_ai_specs() -> Vec<AiFractalSpec> {
    let (worlds, _) = load_ai_worlds_from(&crate::worlds::user_worlds_dir());
    let mut specs: Vec<AiFractalSpec> = Vec::new();
    for w in worlds {
        if let Some(spec) = w.scene.ai_fractal {
            if !specs.iter().any(|s| s.id == spec.id) {
                specs.push(spec);
            }
        }
    }
    specs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_fractal::schema::{
        AiFractalMode, DynamicSliderSpec, FoldStackSpec, FoldStep, WgslDeSpec,
    };

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "fo-ai-persist-{tag}-{}-{}",
            std::process::id(),
            crate::model::now_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn genome_spec() -> AiFractalSpec {
        let mut spec = AiFractalSpec {
            id: "coral-cathedral".into(),
            name: "Coral Cathedral".into(),
            description: "A test genome".into(),
            ..Default::default()
        };
        let mut g = FoldStackSpec::default();
        g.steps[0] = FoldStep::default();
        spec.mode = AiFractalMode::Genome(g);
        spec
    }

    fn wgsl_spec() -> AiFractalSpec {
        AiFractalSpec {
            id: "glass-orchid".into(),
            name: "Glass Orchid".into(),
            description: "A test WGSL fractal".into(),
            mode: AiFractalMode::CustomWgsl(WgslDeSpec {
                wgsl_de: "fn ai_fractal_de(p_in: vec3<f32>, u: AiParams) -> vec2<f32> {\n    let d = length(p_in) - 1.2;\n    return vec2<f32>(d * 0.65, 0.5);\n}\n".into(),
                is_2d: false,
                max_iter: 12,
                step_fudge: 0.85,
                sliders: vec![DynamicSliderSpec {
                    slot: 0,
                    name: "Power".into(),
                    min: 2.0,
                    max: 12.0,
                    default: 4.0,
                    value: 4.0,
                }],
            }),
            ..Default::default()
        }
    }

    #[test]
    fn slug_is_safe_and_short() {
        let spec = AiFractalSpec {
            name: "  Brass Clockwork: Apollonian Vault!!!  ".into(),
            ..Default::default()
        };
        let slug = ai_world_slug(&spec);
        assert_eq!(slug, "brass-clockwork-apollonian-vault");
        assert!(slug.len() <= 48);
        assert_eq!(ai_world_slug(&AiFractalSpec::default()), "ai-fractal");
    }

    #[test]
    fn genome_and_wgsl_worlds_round_trip_atomically() {
        let dir = temp_dir("roundtrip");
        for spec in [genome_spec(), wgsl_spec()] {
            let scene = ScenePreset {
                ai_fractal: Some(spec.clone()),
                ..Default::default()
            };
            let path = save_ai_world_to(&dir, &scene, &spec).unwrap();
            let name = path.file_name().unwrap().to_str().unwrap();
            assert!(name.starts_with("ai_") && name.ends_with(".json"), "{name}");
            let (worlds, errors) = load_ai_worlds_from(&dir);
            assert!(errors.is_empty(), "{errors:?}");
            let world = worlds
                .iter()
                .find(|w| w.scene.ai_fractal.as_ref().is_some_and(|s| s.id == spec.id))
                .expect("saved world");
            assert!(world.custom);
            assert!(world.tags.iter().any(|t| t == "AI"));
            assert_eq!(world.scene.ai_fractal.as_ref().unwrap().mode, spec.mode);
        }
        let leftover_tmp = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().contains(".tmp-"));
        assert!(!leftover_tmp);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn share_file_round_trips_prompt_and_genome_and_accepts_world_files() {
        let dir = temp_dir("share");
        let mut spec = wgsl_spec();
        spec.prompt = "glass orchid prompt".into();
        let share_path = dir.join("orchid-share.json");
        export_ai_fractal_to(&share_path, &spec).unwrap();
        let text = std::fs::read_to_string(&share_path).unwrap();
        assert!(text.contains("glass orchid prompt"));
        assert!(text.contains("ai_fractal_de"));
        let imported = import_ai_fractal_from(&share_path).unwrap();
        assert_eq!(imported.id, spec.id);
        assert_eq!(imported.prompt, "glass orchid prompt");
        assert_eq!(imported.mode, spec.mode);

        // A saved world file is also accepted.
        let world_path = save_ai_world_to(&dir, &ScenePreset::default(), &genome_spec()).unwrap();
        let from_world = import_ai_fractal_from(&world_path).unwrap();
        assert!(
            from_world.id.contains("coral-cathedral"),
            "{}",
            from_world.id
        );
        assert_eq!(from_world.name, "Coral Cathedral");

        let bad = dir.join("bad.json");
        std::fs::write(&bad, "{}").unwrap();
        assert!(import_ai_fractal_from(&bad).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn malformed_and_spec_less_ai_files_report_errors() {
        let dir = temp_dir("errors");
        std::fs::write(dir.join("ai_broken.json"), "{not json").unwrap();
        std::fs::write(dir.join("notes.json"), "{}").unwrap();
        let plain = WorldPreset::default();
        std::fs::write(
            dir.join("ai_plain.json"),
            serde_json::to_string(&plain).unwrap(),
        )
        .unwrap();
        let (worlds, errors) = load_ai_worlds_from(&dir);
        assert!(worlds.is_empty());
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert!(errors.iter().any(|e| e.contains("ai_broken.json")));
        assert!(errors.iter().any(|e| e.contains("ai_plain.json")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
