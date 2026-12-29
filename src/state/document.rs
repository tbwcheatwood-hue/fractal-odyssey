//! Serializable scene document contract and persisted document types.
//! Runtime-only values (pointer capture, hover state, GPU handles) live in
//! the app runtime, never here.

use super::camera::{Bookmark, CameraPose};
use super::fractal::{FormulaId, FractalParams, Material};
use super::render::{Lighting, QualityPreset, RenderSettings, SceneAnimation};
use super::timeline::{CameraKey, Journey};
use crate::ai::AiProvider;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// Current scene-document schema. Version 1 is the legacy bare `ScenePreset`
/// / `SceneFile` format handled by `storage` and `model::parse_scene_json`.
pub const SCENE_DOCUMENT_SCHEMA_VERSION: u32 = 2;
pub const SCENE_SCHEMA_VERSION: u32 = 1;
pub const PROJECT_SCHEMA_VERSION: u32 = 1;

/// A validated preset morph between two named worlds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PresetMorph {
    pub from: String,
    pub to: String,
    pub t: f32,
    pub playing: bool,
}

impl Default for PresetMorph {
    fn default() -> Self {
        Self {
            from: String::new(),
            to: String::new(),
            t: 0.0,
            playing: false,
        }
    }
}

/// Reference to a validated custom WGSL formula embedded in a document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomFormulaRef {
    pub id: String,
    pub name: String,
    /// Complete WGSL source (the wrapped module that passed naga validation).
    pub source: String,
    pub revision: u64,
}

impl Default for CustomFormulaRef {
    fn default() -> Self {
        Self {
            id: "custom".into(),
            name: "Custom formula".into(),
            source: String::new(),
            revision: 1,
        }
    }
}

/// Serializable scene document: the working scene plus optional preset-morph
/// and custom-formula metadata. All fields are plain data and survive JSON
/// round trips; nothing here holds GPU or input state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SceneDocument {
    pub schema_version: u32,
    pub scene: ScenePreset,
    pub preset_morph: Option<PresetMorph>,
    pub custom_formula: Option<CustomFormulaRef>,
}

impl Default for SceneDocument {
    fn default() -> Self {
        Self {
            schema_version: SCENE_DOCUMENT_SCHEMA_VERSION,
            scene: ScenePreset::default(),
            preset_morph: None,
            custom_formula: None,
        }
    }
}

impl SceneDocument {
    pub fn from_scene(scene: ScenePreset) -> Self {
        Self {
            schema_version: SCENE_DOCUMENT_SCHEMA_VERSION,
            scene,
            preset_morph: None,
            custom_formula: None,
        }
    }

    /// Clamp all values and record warnings. Returns human-readable fixes.
    pub fn validate(&mut self) -> Vec<String> {
        let mut fixes = Vec::new();
        if self.schema_version > SCENE_DOCUMENT_SCHEMA_VERSION {
            fixes.push(format!(
                "Scene document schema {} is newer than supported schema {}; loaded with best effort.",
                self.schema_version, SCENE_DOCUMENT_SCHEMA_VERSION
            ));
        }
        self.schema_version = SCENE_DOCUMENT_SCHEMA_VERSION;
        fixes.extend(self.scene.validate());
        if let Some(m) = &mut self.preset_morph {
            m.t = clamp_finite(m.t, 0.0, 1.0, 0.0);
            if m.from.is_empty() || m.to.is_empty() {
                self.preset_morph = None;
            }
        }
        if let Some(c) = &mut self.custom_formula {
            c.name = sanitize_text(&c.name, 64, "Custom formula");
            c.id = sanitize_id(&c.id, "custom");
            if c.source.trim().is_empty() {
                self.custom_formula = None;
            }
        }
        fixes
    }
}

// ---------------------------------------------------------------------------
// Scene preset
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScenePreset {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub description: String,
    pub formula: FormulaId,
    pub fractal: FractalParams,
    pub material: Material,
    /// Six palette control colors as RGB triples. Runtime palette rotation is not saved.
    pub palette: [[f32; 3]; 6],
    pub palette_name: String,
    pub palette_offset: f32,
    pub lighting: Lighting,
    pub camera: CameraPose,
    pub render: RenderSettings,
    pub animation: SceneAnimation,
    pub tags: Vec<String>,
    /// True for experimental combinations created by blending or random generation.
    pub experimental: bool,
    /// Optional AI Fractal Lab genome or custom WGSL specification.
    #[serde(default)]
    pub ai_fractal: Option<crate::ai_fractal::AiFractalSpec>,
}

impl Default for ScenePreset {
    fn default() -> Self {
        Self {
            schema_version: SCENE_SCHEMA_VERSION,
            id: "scene".into(),
            name: "Untitled World".into(),
            description: String::new(),
            formula: FormulaId::Mandelbulb,
            fractal: FractalParams::default(),
            material: Material::default(),
            palette: [
                [0.06, 0.09, 0.25],
                [0.22, 0.10, 0.55],
                [0.75, 0.25, 0.55],
                [1.0, 0.62, 0.25],
                [1.0, 0.93, 0.65],
                [0.35, 0.72, 1.0],
            ],
            palette_name: "Custom".into(),
            palette_offset: 0.0,
            lighting: Lighting::default(),
            camera: CameraPose::default(),
            render: RenderSettings::default(),
            animation: SceneAnimation::default(),
            tags: Vec::new(),
            experimental: false,
            ai_fractal: None,
        }
    }
}

impl ScenePreset {
    pub fn validate(&mut self) -> Vec<String> {
        let mut fixes = Vec::new();
        if self.schema_version > SCENE_SCHEMA_VERSION {
            fixes.push(format!(
                "Scene schema {} is newer than supported schema {}; loaded with best effort.",
                self.schema_version, SCENE_SCHEMA_VERSION
            ));
        }
        self.schema_version = SCENE_SCHEMA_VERSION;
        self.id = sanitize_id(&self.id, "scene");
        self.name = sanitize_text(&self.name, 80, "Untitled World");
        self.description = sanitize_text(&self.description, 600, "");
        self.palette_name = sanitize_text(&self.palette_name, 48, "Custom");
        if self.tags.len() > 12 {
            self.tags.truncate(12);
        }
        for tag in &mut self.tags {
            *tag = sanitize_text(tag, 24, "untagged");
        }

        let before = self.clone();
        self.fractal.validate(self.formula);
        self.material.validate();
        self.lighting.validate();
        self.camera.sanitize();
        self.render.validate();
        self.animation.validate();
        for c in &mut self.palette {
            for v in c.iter_mut() {
                *v = clamp_finite(*v, 0.0, 1.5, 0.5);
            }
        }
        self.palette_offset = clamp_finite(self.palette_offset, -64.0, 64.0, 0.0);
        let ai_before = self.ai_fractal.clone();
        if let Some(spec) = &mut self.ai_fractal {
            spec.sanitize();
        }

        let labels: [(&str, bool); 9] = [
            ("fractal parameters", self.fractal != before.fractal),
            ("material", self.material != before.material),
            ("lighting", self.lighting != before.lighting),
            ("camera", self.camera != before.camera),
            ("render settings", self.render != before.render),
            ("animation", self.animation != before.animation),
            ("palette", self.palette != before.palette),
            (
                "palette offset",
                self.palette_offset != before.palette_offset,
            ),
            ("AI fractal spec", self.ai_fractal != ai_before),
        ];
        for (label, changed) in labels {
            if changed {
                fixes.push(format!("Clamped {} to the supported range.", label));
            }
        }
        fixes
    }

    /// Blend two scenes. Camera and formula come from `a`; if formulas differ,
    /// the result is marked experimental.
    pub fn blend(a: &ScenePreset, b: &ScenePreset, t: f32) -> ScenePreset {
        let t = t.clamp(0.0, 1.0);
        let lerp = |x: f32, y: f32| x + (y - x) * t;
        let lerp3 =
            |x: [f32; 3], y: [f32; 3]| [lerp(x[0], y[0]), lerp(x[1], y[1]), lerp(x[2], y[2])];
        let mut out = a.clone();
        out.name = format!("{} ↔ {}", a.name, b.name);
        out.description = format!(
            "Blend of {} and {} at {:.0}%. {}",
            a.name,
            b.name,
            t * 100.0,
            if a.formula == b.formula {
                "Same formula: parameters interpolate directly."
            } else {
                "Different formulas: formula comes from the left scene; mark as experimental."
            }
        );
        out.experimental = a.formula != b.formula || a.experimental || b.experimental;
        out.fractal.power = lerp(a.fractal.power, b.fractal.power);
        out.fractal.scale = lerp(a.fractal.scale, b.fractal.scale);
        out.fractal.fold = lerp(a.fractal.fold, b.fractal.fold);
        out.fractal.bailout = lerp(a.fractal.bailout, b.fractal.bailout);
        out.fractal.offset = lerp3(a.fractal.offset, b.fractal.offset);
        out.fractal.rotation = lerp3(a.fractal.rotation, b.fractal.rotation);
        out.fractal.twist = lerp(a.fractal.twist, b.fractal.twist);
        out.fractal.repeat = lerp(a.fractal.repeat, b.fractal.repeat);
        out.fractal.blend = lerp(a.fractal.blend, b.fractal.blend);
        out.fractal.iterations = ((lerp(a.fractal.iterations as f32, b.fractal.iterations as f32))
            .round() as u32)
            .max(2);
        out.fractal.de_scale = lerp(a.fractal.de_scale, b.fractal.de_scale);
        out.fractal.zoom_2d = lerp(a.fractal.zoom_2d, b.fractal.zoom_2d);
        out.material.albedo = lerp3(a.material.albedo, b.material.albedo);
        out.material.metallic = lerp(a.material.metallic, b.material.metallic);
        out.material.roughness = lerp(a.material.roughness, b.material.roughness);
        out.material.reflectance = lerp(a.material.reflectance, b.material.reflectance);
        out.material.glass = lerp(a.material.glass, b.material.glass);
        out.material.emission = lerp3(a.material.emission, b.material.emission);
        out.material.emission_strength =
            lerp(a.material.emission_strength, b.material.emission_strength);
        out.material.iridescence = lerp(a.material.iridescence, b.material.iridescence);
        out.material.pattern_strength =
            lerp(a.material.pattern_strength, b.material.pattern_strength);
        if t > 0.5 {
            out.material.color_mode = b.material.color_mode;
            out.material.pattern = b.material.pattern;
        }
        for i in 0..6 {
            out.palette[i] = lerp3(a.palette[i], b.palette[i]);
        }
        out.palette_name = "Blended".into();
        out.lighting.key_azimuth = lerp_angle(a.lighting.key_azimuth, b.lighting.key_azimuth, t);
        out.lighting.key_elevation = lerp(a.lighting.key_elevation, b.lighting.key_elevation);
        out.lighting.key_intensity = lerp(a.lighting.key_intensity, b.lighting.key_intensity);
        out.lighting.key_color = lerp3(a.lighting.key_color, b.lighting.key_color);
        out.lighting.fill_intensity = lerp(a.lighting.fill_intensity, b.lighting.fill_intensity);
        out.lighting.fill_color = lerp3(a.lighting.fill_color, b.lighting.fill_color);
        out.lighting.rim_intensity = lerp(a.lighting.rim_intensity, b.lighting.rim_intensity);
        out.lighting.rim_color = lerp3(a.lighting.rim_color, b.lighting.rim_color);
        out.lighting.ambient_color = lerp3(a.lighting.ambient_color, b.lighting.ambient_color);
        out.lighting.ambient_intensity =
            lerp(a.lighting.ambient_intensity, b.lighting.ambient_intensity);
        out.lighting.fog_color = lerp3(a.lighting.fog_color, b.lighting.fog_color);
        out.lighting.fog_density = lerp(a.lighting.fog_density, b.lighting.fog_density);
        out.lighting.volumetric_strength = lerp(
            a.lighting.volumetric_strength,
            b.lighting.volumetric_strength,
        );
        out.lighting.exposure = lerp(a.lighting.exposure, b.lighting.exposure);
        out.lighting.saturation = lerp(a.lighting.saturation, b.lighting.saturation);
        out.lighting.contrast = lerp(a.lighting.contrast, b.lighting.contrast);
        out.lighting.bloom_strength = lerp(a.lighting.bloom_strength, b.lighting.bloom_strength);
        out.camera = a.camera.clone();
        out.ai_fractal = None;
        out.id = format!(
            "blend-{}",
            short_hash(&format!("{}-{}-{}", a.id, b.id, (t * 1000.0) as i32))
        );
        out.validate();
        out
    }
}

// ---------------------------------------------------------------------------
// Worlds, journeys and bookmarks
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorldPreset {
    pub id: String,
    pub name: String,
    pub blurb: String,
    pub tags: Vec<String>,
    pub scene: ScenePreset,
    /// Guided Exploration path. Times are in seconds.
    pub guided_path: Vec<CameraKey>,
    pub guided_duration: f32,
    pub guided_loop: bool,
    /// Custom worlds appear in the user's gallery.
    pub custom: bool,
    pub favorite: bool,
    /// Cached thumbnail path. Not required for rendering.
    pub thumbnail: Option<String>,
}

impl Default for WorldPreset {
    fn default() -> Self {
        Self {
            id: "world".into(),
            name: "Untitled World".into(),
            blurb: String::new(),
            tags: Vec::new(),
            scene: ScenePreset::default(),
            guided_path: Vec::new(),
            guided_duration: 24.0,
            guided_loop: true,
            custom: false,
            favorite: false,
            thumbnail: None,
        }
    }
}

impl WorldPreset {
    pub fn validate(&mut self) -> Vec<String> {
        let mut fixes = Vec::new();
        self.id = sanitize_id(&self.id, "world");
        self.name = sanitize_text(&self.name, 80, "Untitled World");
        self.blurb = sanitize_text(&self.blurb, 800, "");
        self.guided_duration = clamp_finite(self.guided_duration, 2.0, 600.0, 24.0);
        for key in &mut self.guided_path {
            key.sanitize();
            key.t = key.t.clamp(0.0, self.guided_duration);
        }
        self.guided_path
            .sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
        fixes.extend(self.scene.validate());
        if self.scene.id.is_empty() || self.scene.id == "scene" {
            self.scene.id = self.id.clone();
        }
        fixes
    }
}

// ---------------------------------------------------------------------------
// App settings and key bindings
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyBindings {
    pub forward: String,
    pub back: String,
    pub left: String,
    pub right: String,
    pub up: String,
    pub down: String,
    pub roll_left: String,
    pub roll_right: String,
    pub boost: String,
    pub ghost: String,
    pub safe_return: String,
}

impl Default for KeyBindings {
    fn default() -> Self {
        Self {
            forward: "W".into(),
            back: "S".into(),
            left: "A".into(),
            right: "D".into(),
            up: "Space".into(),
            down: "Ctrl".into(),
            roll_left: "Q".into(),
            roll_right: "E".into(),
            boost: "Shift".into(),
            ghost: "G".into(),
            safe_return: "R".into(),
        }
    }
}

impl KeyBindings {
    pub const ACTIONS: [(&'static str, &'static str); 11] = [
        ("forward", "Fly forward"),
        ("back", "Fly back"),
        ("left", "Strafe left"),
        ("right", "Strafe right"),
        ("up", "Rise"),
        ("down", "Sink"),
        ("roll_left", "Roll left"),
        ("roll_right", "Roll right"),
        ("boost", "Boost"),
        ("ghost", "Toggle ghost flight"),
        ("safe_return", "Return to safe position"),
    ];

    pub fn get(&self, action: &str) -> &str {
        match action {
            "forward" => &self.forward,
            "back" => &self.back,
            "left" => &self.left,
            "right" => &self.right,
            "up" => &self.up,
            "down" => &self.down,
            "roll_left" => &self.roll_left,
            "roll_right" => &self.roll_right,
            "boost" => &self.boost,
            "ghost" => &self.ghost,
            "safe_return" => &self.safe_return,
            _ => "",
        }
    }

    pub fn set(&mut self, action: &str, key: &str) {
        match action {
            "forward" => self.forward = key.into(),
            "back" => self.back = key.into(),
            "left" => self.left = key.into(),
            "right" => self.right = key.into(),
            "up" => self.up = key.into(),
            "down" => self.down = key.into(),
            "roll_left" => self.roll_left = key.into(),
            "roll_right" => self.roll_right = key.into(),
            "boost" => self.boost = key.into(),
            "ghost" => self.ghost = key.into(),
            "safe_return" => self.safe_return = key.into(),
            _ => {}
        }
    }

    pub fn validate(&mut self) {
        let defaults = KeyBindings::default();
        for (action, _) in Self::ACTIONS {
            let current = self.get(action).trim().to_string();
            if current.is_empty() || current.len() > 16 {
                let fallback = defaults.get(action).to_string();
                self.set(action, &fallback);
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub schema_version: u32,
    pub mouse_sensitivity: f32,
    pub invert_y: bool,
    pub base_speed: f32,
    pub boost_multiplier: f32,
    pub inertia: f32,
    pub collision_avoidance: bool,
    pub ghost_flight: bool,
    pub show_fps: bool,
    pub show_hud: bool,
    pub high_contrast: bool,
    pub reduced_motion: bool,
    pub remove_flashes: bool,
    pub reduce_bloom: bool,
    pub camera_shake: bool,
    pub quality: QualityPreset,
    pub bindings: KeyBindings,
    pub tutorial_seen: bool,
    pub ambient_auto_rotate: bool,
    pub ambient_speed: f32,
    pub export_device: u32,
    pub last_export_dir: String,
    pub last_world_id: String,
    pub capture_resolution: [u32; 2],
    pub capture_fps: u32,
    pub capture_duration: f32,
    pub capture_samples: u32,
    pub capture_supersample: u32,
    pub ai_provider: AiProvider,
    pub ai_base: String,
    pub ai_model: String,
    pub ai_allow_remote: bool,
    pub ai_ca_cert_path: String,
    pub ai_timeout_s: u64,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            schema_version: PROJECT_SCHEMA_VERSION,
            mouse_sensitivity: 1.0,
            invert_y: false,
            base_speed: 1.2,
            boost_multiplier: 3.5,
            inertia: 0.32,
            collision_avoidance: true,
            ghost_flight: false,
            show_fps: true,
            show_hud: true,
            high_contrast: false,
            reduced_motion: false,
            remove_flashes: false,
            reduce_bloom: false,
            camera_shake: false,
            quality: QualityPreset::Balanced,
            bindings: KeyBindings::default(),
            tutorial_seen: false,
            ambient_auto_rotate: true,
            ambient_speed: 0.45,
            export_device: 0,
            last_export_dir: String::new(),
            last_world_id: String::new(),
            capture_resolution: [1920, 1080],
            capture_fps: 30,
            capture_duration: 8.0,
            capture_samples: 16,
            capture_supersample: 1,
            ai_provider: AiProvider::LmStudio,
            ai_base: AiProvider::LmStudio.default_base().into(),
            ai_model: AiProvider::LmStudio.default_model().into(),
            ai_allow_remote: false,
            ai_ca_cert_path: String::new(),
            ai_timeout_s: crate::ai::DEFAULT_TIMEOUT_S,
        }
    }
}

impl AppSettings {
    pub fn validate(&mut self) {
        self.schema_version = PROJECT_SCHEMA_VERSION;
        self.mouse_sensitivity = clamp_finite(self.mouse_sensitivity, 0.2, 4.0, 1.0);
        self.base_speed = clamp_finite(self.base_speed, 0.05, 30.0, 1.2);
        self.boost_multiplier = clamp_finite(self.boost_multiplier, 1.0, 10.0, 3.5);
        self.inertia = clamp_finite(self.inertia, 0.0, 0.95, 0.32);
        self.ambient_speed = clamp_finite(self.ambient_speed, 0.0, 2.0, 0.45);
        self.capture_resolution[0] = self.capture_resolution[0].clamp(64, 8192);
        self.capture_resolution[1] = self.capture_resolution[1].clamp(64, 8192);
        self.capture_fps = self.capture_fps.clamp(1, 60);
        self.capture_duration = clamp_finite(self.capture_duration, 1.0, 120.0, 8.0);
        self.capture_samples = self.capture_samples.clamp(1, 128);
        self.capture_supersample = self.capture_supersample.clamp(1, 3);
        self.ai_base = self.ai_base.trim().chars().take(512).collect();
        self.ai_model = self.ai_model.trim().chars().take(256).collect();
        self.ai_ca_cert_path = self.ai_ca_cert_path.trim().chars().take(512).collect();
        self.ai_timeout_s = self.ai_timeout_s.clamp(5, crate::ai::MAX_TIMEOUT_S);
        self.bindings.validate();
        if self.reduce_bloom {
            self.remove_flashes = true;
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub schema_version: u32,
    pub settings: AppSettings,
    pub custom_worlds: Vec<WorldPreset>,
    pub journeys: Vec<Journey>,
    pub bookmarks: Vec<Bookmark>,
    pub last_scene: Option<ScenePreset>,
    pub last_world_id: String,
}

impl Project {
    pub fn validate(&mut self) -> Vec<String> {
        let mut fixes = Vec::new();
        self.schema_version = PROJECT_SCHEMA_VERSION;
        self.settings.validate();
        if self.custom_worlds.len() > 256 {
            self.custom_worlds.truncate(256);
        }
        if self.journeys.len() > 256 {
            self.journeys.truncate(256);
        }
        if self.bookmarks.len() > 512 {
            self.bookmarks.truncate(512);
        }
        for w in &mut self.custom_worlds {
            fixes.extend(w.validate());
        }
        for j in &mut self.journeys {
            fixes.extend(j.validate());
        }
        for b in &mut self.bookmarks {
            b.pose.sanitize();
        }
        if let Some(scene) = &mut self.last_scene {
            fixes.extend(scene.validate());
        }
        fixes
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

pub fn clamp_finite(v: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        fallback.clamp(lo, hi)
    }
}

pub fn wrap_deg(v: f32, fallback: f32) -> f32 {
    let v = if v.is_finite() { v } else { fallback };
    let wrapped = ((v + 180.0).rem_euclid(360.0)) - 180.0;
    if wrapped == -180.0 {
        180.0
    } else {
        wrapped
    }
}

fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    let mut d = b - a;
    while d > 180.0 {
        d -= 360.0;
    }
    while d < -180.0 {
        d += 360.0;
    }
    wrap_deg(a + d * t, a)
}

pub fn sanitize_id(input: &str, fallback: &str) -> String {
    let mut out = String::new();
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if (ch == '-' || ch == '_' || ch == ' ') && !out.ends_with('-') {
            out.push('-');
        }
        if out.len() >= 64 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed
    }
}

pub fn sanitize_text(input: &str, max_chars: usize, fallback: &str) -> String {
    let cleaned: String = input
        .chars()
        .filter(|c| !c.is_control() || *c == ' ' || *c == '\n' || *c == '\t')
        .take(max_chars)
        .collect();
    let trimmed = cleaned.trim().to_string();
    if trimmed.is_empty() && !fallback.is_empty() {
        fallback.to_string()
    } else {
        trimmed
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Small deterministic FNV-1a hash, returned as 8 lowercase hex digits.
pub fn short_hash(text: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in text.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{:08x}", (hash ^ (hash >> 32)) as u32)
}

/// Versioned scene file wrapper used for import and export.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SceneFile {
    pub schema_version: u32,
    pub kind: String,
    pub scene: ScenePreset,
}

impl SceneFile {
    pub fn new(scene: &ScenePreset) -> Self {
        Self {
            schema_version: SCENE_SCHEMA_VERSION,
            kind: "fractal-odyssey.scene".into(),
            scene: scene.clone(),
        }
    }
}

/// Accept either a wrapped scene file or a bare scene preset.
pub fn parse_scene_json(text: &str) -> Result<ScenePreset, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("Invalid JSON: {e}"))?;
    let scene_value = if value.get("kind").and_then(|k| k.as_str()) == Some("fractal-odyssey.scene")
        || (value.get("scene").is_some() && value.get("kind").is_some())
    {
        value
            .get("scene")
            .cloned()
            .ok_or("Scene file has no 'scene' field.")?
    } else {
        value
    };
    let mut scene: ScenePreset = serde_json::from_value(scene_value)
        .map_err(|e| format!("Scene does not match the schema: {e}"))?;
    let fixes = scene.validate();
    if !fixes.is_empty() {
        eprintln!("Scene import fixes: {}", fixes.join(" "));
    }
    Ok(scene)
}
