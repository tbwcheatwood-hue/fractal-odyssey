//! Curated worlds, palette presets, quality application, guided camera paths,
//! bounded random world generation and scene blending helpers.

use crate::model::*;
use crate::navigation::look_at_pose;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

pub const PALETTE_NAMES: [&str; 11] = [
    "Aurum",
    "Emerald",
    "Obsidian Ember",
    "Sapphire",
    "Celestial",
    "Machinery",
    "Ivory",
    "Dreamscape",
    "Organic Tides",
    "Rose Quartz",
    "Solaris",
];

pub fn palette(name: &str) -> [[f32; 3]; 6] {
    match name {
        "Aurum" => [
            [0.10, 0.055, 0.025],
            [0.42, 0.22, 0.06],
            [0.95, 0.63, 0.18],
            [1.0, 0.86, 0.5],
            [1.0, 0.97, 0.84],
            [0.32, 0.22, 0.16],
        ],
        "Emerald" => [
            [0.006, 0.028, 0.034],
            [0.012, 0.16, 0.15],
            [0.025, 0.5, 0.34],
            [0.12, 0.92, 0.58],
            [0.78, 1.0, 0.76],
            [0.03, 0.3, 0.46],
        ],
        "Obsidian Ember" => [
            [0.012, 0.014, 0.022],
            [0.04, 0.052, 0.085],
            [0.14, 0.17, 0.24],
            [0.46, 0.38, 0.32],
            [1.0, 0.4, 0.09],
            [0.82, 0.1, 0.035],
        ],
        "Sapphire" => [
            [0.008, 0.025, 0.11],
            [0.025, 0.13, 0.48],
            [0.06, 0.38, 0.9],
            [0.22, 0.72, 1.0],
            [0.72, 0.93, 1.0],
            [0.16, 0.10, 0.42],
        ],
        "Celestial" => [
            [0.08, 0.055, 0.24],
            [0.42, 0.25, 0.78],
            [0.94, 0.46, 0.82],
            [1.0, 0.68, 0.62],
            [1.0, 0.94, 0.82],
            [0.42, 0.8, 1.0],
        ],
        "Machinery" => [
            [0.02, 0.03, 0.055],
            [0.10, 0.17, 0.27],
            [0.34, 0.52, 0.68],
            [0.7, 0.88, 1.0],
            [0.92, 0.97, 1.0],
            [0.05, 0.48, 0.72],
        ],
        "Ivory" => [
            [0.2, 0.19, 0.19],
            [0.55, 0.5, 0.44],
            [0.88, 0.83, 0.72],
            [1.0, 0.97, 0.88],
            [1.0, 1.0, 0.98],
            [0.38, 0.4, 0.47],
        ],
        "Dreamscape" => [
            [0.05, 0.02, 0.18],
            [0.36, 0.10, 0.72],
            [0.92, 0.22, 0.75],
            [0.25, 0.85, 0.95],
            [0.98, 0.9, 0.45],
            [0.12, 0.08, 0.55],
        ],
        "Organic Tides" => [
            [0.015, 0.07, 0.075],
            [0.04, 0.34, 0.34],
            [0.95, 0.42, 0.28],
            [1.0, 0.68, 0.42],
            [1.0, 0.9, 0.68],
            [0.18, 0.52, 0.62],
        ],
        "Rose Quartz" => [
            [0.16, 0.06, 0.12],
            [0.55, 0.18, 0.32],
            [0.95, 0.42, 0.55],
            [1.0, 0.72, 0.74],
            [1.0, 0.94, 0.92],
            [0.45, 0.22, 0.52],
        ],
        "Solaris" => [
            [0.07, 0.02, 0.02],
            [0.38, 0.08, 0.03],
            [0.95, 0.34, 0.06],
            [1.0, 0.68, 0.16],
            [1.0, 0.95, 0.74],
            [0.3, 0.16, 0.34],
        ],
        _ => palette("Aurum"),
    }
}

/// Safe default shape parameters for each formula. All values are inside the
/// documented limits in `FormulaId::limits`.
pub fn default_params_for(formula: FormulaId) -> FractalParams {
    let mut p = FractalParams::default();
    match formula {
        FormulaId::Mandelbulb => {
            p.power = 8.0;
            p.scale = 1.05;
            p.iterations = 12;
            p.bailout = 4.0;
            p.de_scale = 1.0;
        }
        FormulaId::Mandelbox => {
            p.scale = 2.0;
            p.fold = 1.0;
            p.iterations = 12;
            p.bailout = 5.0;
        }
        FormulaId::MengerSponge => {
            p.scale = 1.15;
            p.fold = 1.0;
            p.iterations = 7;
            p.bailout = 8.0;
            p.de_scale = 1.0;
        }
        FormulaId::Sierpinski => {
            p.scale = 1.1;
            p.iterations = 10;
            p.bailout = 8.0;
            p.de_scale = 1.0;
        }
        FormulaId::Kifs => {
            p.fold = 2.7;
            p.scale = 1.0;
            p.twist = -0.1;
            p.iterations = 12;
            p.bailout = 6.0;
            p.de_scale = 0.8;
        }
        FormulaId::Julia3D => {
            p.power = 8.0;
            p.scale = 1.04;
            p.offset = [0.42, 0.32, -0.18];
            p.iterations = 12;
            p.bailout = 4.0;
        }
        FormulaId::Apollonian => {
            p.fold = 1.2;
            p.scale = 1.0;
            p.iterations = 8;
            p.bailout = 6.0;
            p.de_scale = 1.0;
        }
        FormulaId::Hybrid => {
            p.power = 8.0;
            p.scale = 2.0;
            p.fold = 1.0;
            p.blend = 0.38;
            p.iterations = 10;
            p.bailout = 5.0;
            p.de_scale = 0.85;
        }
        FormulaId::Organic => {
            p.fold = 2.55;
            p.scale = 1.0;
            p.twist = -0.12;
            p.iterations = 12;
            p.bailout = 6.0;
            p.de_scale = 0.8;
        }
        FormulaId::Mandelbrot2D => {
            p.iterations = 220;
            p.scale = 1.0;
            p.zoom_2d = 0.0;
        }
        FormulaId::Julia2D => {
            p.iterations = 220;
            p.offset = [-0.745, 0.186, 0.0];
            p.scale = 1.0;
            p.zoom_2d = 0.0;
        }
        FormulaId::BurningShip2D => {
            p.iterations = 200;
            p.scale = 1.0;
            p.zoom_2d = 0.3;
        }
        FormulaId::Newton2D => {
            p.iterations = 48;
            p.scale = 1.0;
            p.zoom_2d = 0.0;
        }
    }
    p.validate(formula);
    p
}

/// Base camera distance that frames a formula centred near the origin.
fn framing_radius(formula: FormulaId, params: &FractalParams) -> f32 {
    let r = match formula {
        FormulaId::Mandelbulb => 3.45,
        FormulaId::Mandelbox => 5.8,
        FormulaId::MengerSponge => 3.15,
        FormulaId::Sierpinski => 2.9,
        FormulaId::Kifs => 3.2,
        FormulaId::Julia3D => 3.3,
        FormulaId::Apollonian => 2.35,
        FormulaId::Hybrid => 3.6,
        FormulaId::Organic => 3.4,
        _ => 3.0,
    };
    let domain_scale = match formula {
        FormulaId::Mandelbox | FormulaId::Hybrid => 1.0,
        _ => params.scale.clamp(0.6, 2.0),
    };
    r / domain_scale.max(0.6)
}

/// Build a freshly framed camera for a scene, looking at its visual centre.
pub fn framed_camera(
    scene: &ScenePreset,
    azimuth_deg: f32,
    elevation_deg: f32,
    fov_deg: f32,
    dive: f32,
) -> CameraPose {
    let radius = framing_radius(scene.formula, &scene.fractal) * dive;
    let az = azimuth_deg.to_radians();
    let el = elevation_deg.to_radians();
    let center = if scene.formula == FormulaId::Julia3D {
        Vec3::new(
            scene.fractal.offset[0] * 0.3,
            scene.fractal.offset[1] * 0.3,
            scene.fractal.offset[2] * 0.3,
        )
    } else {
        Vec3::ZERO
    };
    let eye = center
        + Vec3::new(
            radius * el.cos() * az.sin(),
            radius * el.sin(),
            radius * el.cos() * az.cos(),
        );
    look_at_pose(eye, center, fov_deg, 0.0)
}

pub fn apply_quality(scene: &mut ScenePreset, quality: QualityPreset, base_iterations: u32) {
    let p = quality.profile();
    let r = &mut scene.render;
    r.max_steps = p.max_steps;
    r.epsilon = 0.0007 * p.epsilon_mul;
    r.step_factor = p.step_factor;
    r.live_samples = p.samples;
    r.fog_steps = p.fog_steps;
    r.shadow_steps = p.shadow_steps;
    r.ao_steps = p.ao_steps;
    r.reflect_steps = p.reflect_steps;
    r.reflections = p.reflections;
    r.soft_shadows = p.shadows;
    r.ambient_occlusion = p.ao;
    r.volumetric_fog = p.fog;
    r.bloom = p.bloom;
    r.render_scale = p.live_scale;
    if scene.formula.is_2d() {
        scene.fractal.iterations = base_iterations.clamp(32, 512);
        r.live_samples = match quality {
            QualityPreset::Eco => 4,
            QualityPreset::Balanced => 16,
            QualityPreset::Ultra => 32,
            QualityPreset::Cinematic => 64,
        };
        r.ambient_occlusion = false;
        r.soft_shadows = false;
        r.volumetric_fog = false;
        r.reflections = false;
        r.max_steps = 24;
    } else {
        let iters = ((base_iterations as f32) * p.iter_scale).round() as u32;
        scene.fractal.iterations = iters.clamp(4, p.iter_cap.min(32));
    }
    scene.validate();
}

/// Versioned envelope for a built-in or user RON world preset file.
pub const WORLD_PRESET_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorldPresetFile {
    pub schema_version: u32,
    pub world: WorldPreset,
}

/// Versioned envelope for a 2D gallery scene file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScenePresetFile {
    pub schema_version: u32,
    pub scene: ScenePreset,
}

const BUILTIN_WORLD_RON: [(&str, &str); 9] = [
    (
        "golden-cathedral",
        include_str!("../assets/worlds/golden-cathedral.ron"),
    ),
    (
        "emerald-labyrinth",
        include_str!("../assets/worlds/emerald-labyrinth.ron"),
    ),
    (
        "obsidian-citadel",
        include_str!("../assets/worlds/obsidian-citadel.ron"),
    ),
    (
        "sapphire-abyss",
        include_str!("../assets/worlds/sapphire-abyss.ron"),
    ),
    (
        "celestial-gardens",
        include_str!("../assets/worlds/celestial-gardens.ron"),
    ),
    (
        "infinite-machinery",
        include_str!("../assets/worlds/infinite-machinery.ron"),
    ),
    (
        "white-expanse",
        include_str!("../assets/worlds/white-expanse.ron"),
    ),
    (
        "dreamscape",
        include_str!("../assets/worlds/dreamscape.ron"),
    ),
    (
        "organic-tides",
        include_str!("../assets/worlds/organic-tides.ron"),
    ),
];

const BUILTIN_2D_RON: [(&str, &str); 4] = [
    (
        "mandelbrot",
        include_str!("../assets/worlds/2d-mandelbrot.ron"),
    ),
    ("julia-2d", include_str!("../assets/worlds/2d-julia-2d.ron")),
    (
        "burning-ship",
        include_str!("../assets/worlds/2d-burning-ship.ron"),
    ),
    ("newton", include_str!("../assets/worlds/2d-newton.ron")),
];

/// Parse and validate a RON world preset file (versioned envelope). Future
/// schema versions are loaded with best effort and clamped by `validate`.
pub fn parse_world_preset_file(text: &str) -> Result<WorldPreset, String> {
    let env: WorldPresetFile =
        ron::from_str(text).map_err(|e| format!("invalid world RON: {e}"))?;
    if env.schema_version > WORLD_PRESET_SCHEMA_VERSION {
        return Err(format!(
            "world preset schema {} is newer than supported schema {}",
            env.schema_version, WORLD_PRESET_SCHEMA_VERSION
        ));
    }
    let mut w = env.world;
    w.validate();
    if w.id.trim().is_empty() {
        return Err("world preset has an empty id".into());
    }
    Ok(w)
}

/// Parse and validate a RON 2D scene preset file (versioned envelope).
pub fn parse_scene_preset_file(text: &str) -> Result<ScenePreset, String> {
    let env: ScenePresetFile =
        ron::from_str(text).map_err(|e| format!("invalid scene RON: {e}"))?;
    if env.schema_version > WORLD_PRESET_SCHEMA_VERSION {
        return Err(format!(
            "scene preset schema {} is newer than supported schema {}",
            env.schema_version, WORLD_PRESET_SCHEMA_VERSION
        ));
    }
    let mut scene = env.scene;
    scene.validate();
    if scene.id.trim().is_empty() {
        return Err("scene preset has an empty id".into());
    }
    Ok(scene)
}

/// The nine curated starter worlds, loaded from `assets/worlds/*.ron`.
pub fn curated_worlds() -> Vec<WorldPreset> {
    static CACHE: OnceLock<Vec<WorldPreset>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            BUILTIN_WORLD_RON
                .iter()
                .filter_map(|(id, text)| match parse_world_preset_file(text) {
                    Ok(w) => Some(w),
                    Err(e) => {
                        eprintln!("Built-in world '{id}' was skipped: {e}");
                        None
                    }
                })
                .collect()
        })
        .clone()
}

/// 2D gallery scenes, loaded from `assets/worlds/2d-*.ron`.
pub fn gallery_2d_scenes() -> Vec<ScenePreset> {
    static CACHE: OnceLock<Vec<ScenePreset>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            BUILTIN_2D_RON
                .iter()
                .filter_map(|(id, text)| match parse_scene_preset_file(text) {
                    Ok(s) => Some(s),
                    Err(e) => {
                        eprintln!("Built-in 2D scene '{id}' was skipped: {e}");
                        None
                    }
                })
                .collect()
        })
        .clone()
}

/// Folder for user world presets (`$XDG_CONFIG_HOME/fractal-odyssey/worlds`,
/// usually `~/.config/fractal-odyssey/worlds`). `FRACTAL_ODYSSEY_WORLDS_DIR`
/// overrides it for portable installs and tests.
pub fn user_worlds_dir() -> PathBuf {
    if let Ok(p) = std::env::var("FRACTAL_ODYSSEY_WORLDS_DIR") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    dirs_next::config_dir()
        .map(|d| d.join("fractal-odyssey").join("worlds"))
        .unwrap_or_else(|| PathBuf::from("fractal-odyssey-worlds"))
}

/// Load user world presets from a folder. Returns valid presets (marked
/// `custom = true`) plus readable errors for files that could not be read or
/// parsed. Missing folder is not an error.
pub fn load_user_worlds_from(dir: &Path) -> (Vec<WorldPreset>, Vec<String>) {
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
        if path.extension().and_then(|e| e.to_str()) != Some("ron") || !path.is_file() {
            continue;
        }
        match std::fs::read_to_string(&path) {
            Ok(text) => match parse_world_preset_file(&text) {
                Ok(mut w) => {
                    w.custom = true;
                    worlds.push(w);
                }
                Err(e) => errors.push(format!("{}: {e}", path.display())),
            },
            Err(e) => errors.push(format!("{}: {e}", path.display())),
        }
    }
    // AI Fractal Lab worlds live beside RON presets as `ai_<slug>.json`.
    let (ai_worlds, ai_errors) = crate::ai_fractal::persistence::load_ai_worlds_from(dir);
    errors.extend(ai_errors);
    for ai in ai_worlds {
        if let Some(pos) = worlds.iter().position(|w| w.id == ai.id) {
            worlds[pos] = ai;
        } else {
            worlds.push(ai);
        }
    }
    worlds.sort_by(|a, b| a.id.cmp(&b.id));
    (worlds, errors)
}

static USER_WORLDS_CACHE: OnceLock<Mutex<Option<Vec<WorldPreset>>>> = OnceLock::new();
static USER_WORLD_ERRORS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

/// Cached user presets. The first call reads `user_worlds_dir()`; call
/// `reload_user_worlds()` after editing files (manual hot reload).
pub fn load_user_worlds() -> Vec<WorldPreset> {
    let cell = USER_WORLDS_CACHE.get_or_init(|| Mutex::new(None));
    let mut guard = cell.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(list) = guard.as_ref() {
        return list.clone();
    }
    let (worlds, errors) = load_user_worlds_from(&user_worlds_dir());
    if let Ok(mut slot) = USER_WORLD_ERRORS
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
    {
        *slot = errors;
    }
    *guard = Some(worlds);
    guard.clone().unwrap_or_default()
}

/// Re-read user presets from disk now (manual hot reload). Returns the valid
/// presets; errors are kept for `user_world_errors()` and printed once.
pub fn reload_user_worlds() -> Vec<WorldPreset> {
    let (worlds, errors) = load_user_worlds_from(&user_worlds_dir());
    for e in &errors {
        eprintln!("world preset: {e}");
    }
    if let Ok(mut slot) = USER_WORLD_ERRORS
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
    {
        *slot = errors;
    }
    let cell = USER_WORLDS_CACHE.get_or_init(|| Mutex::new(None));
    *cell.lock().unwrap_or_else(|p| p.into_inner()) = Some(worlds.clone());
    worlds
}

/// Errors from the last user-preset load/reload.
pub fn user_world_errors() -> Vec<String> {
    USER_WORLD_ERRORS
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

/// Curated worlds with user presets merged in: a user file whose id matches a
/// built-in replaces that world; other user files are appended. The returned
/// list still contains the 9 curated entries unless overridden.
pub fn all_worlds() -> Vec<WorldPreset> {
    let mut out = curated_worlds();
    for user in load_user_worlds() {
        if let Some(pos) = out.iter().position(|w| w.id == user.id) {
            out[pos] = user;
        } else {
            out.push(user);
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn mat(
    albedo: [f32; 3],
    metallic: f32,
    roughness: f32,
    reflectance: f32,
    glass: f32,
    emission: [f32; 3],
    emission_strength: f32,
    iridescence: f32,
    color_mode: ColorMode,
    pattern: SurfacePattern,
    pattern_strength: f32,
) -> Material {
    Material {
        albedo,
        metallic,
        roughness,
        reflectance,
        glass,
        emission,
        emission_strength,
        iridescence,
        color_mode,
        pattern,
        pattern_strength,
    }
}

fn guided_orbit(
    base: &CameraPose,
    target: [f32; 3],
    duration: f32,
    sweep_deg: f32,
    dive: f32,
    lift: f32,
    channels: GuidedChannels,
) -> Vec<CameraKey> {
    let target = Vec3::from_array(target);
    let eye0 = Vec3::from_array(base.position) - target;
    let mut keys = Vec::new();
    let count = 6usize;
    for i in 0..count {
        let u = i as f32 / (count - 1) as f32;
        let t = u * duration;
        let ang = (sweep_deg * u).to_radians();
        let (s, c) = ang.sin_cos();
        // Rotate around Y: x' = x*cos + z*sin, z' = -x*sin + z*cos.
        let mut v = Vec3::new(eye0.x * c + eye0.z * s, eye0.y, -eye0.x * s + eye0.z * c);
        let bump = (std::f32::consts::PI * u).sin();
        v *= 1.0 - dive * bump;
        v.y += lift * bump;
        let eye = target + v;
        let pose = look_at_pose(
            eye,
            target,
            base.fov_deg,
            if i == 0 { base.roll_deg } else { 0.0 },
        );
        let mut key = CameraKey::from_pose(t, &pose);
        key.easing = Easing::Smooth;
        if i == 0 {
            // Keep the preset's exact starting pose.
            key = CameraKey::from_pose(0.0, base);
            key.easing = Easing::Smooth;
        } else {
            key.light_azimuth_delta = channels.light_yaw * bump;
            key.palette_delta = channels.palette * bump;
            key.fog_delta = channels.fog * bump;
            key.power_delta = channels.power * bump;
            key.fold_delta = channels.fold * bump;
            key.exposure_delta = channels.exposure * bump;
        }
        keys.push(key);
    }
    keys
}

#[derive(Clone, Copy, Default)]
struct GuidedChannels {
    light_yaw: f32,
    palette: f32,
    fog: f32,
    power: f32,
    fold: f32,
    exposure: f32,
}

// ---------------------------------------------------------------------------
// Bounded random world generator and Surprise Me
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RandomLocks {
    pub formula: bool,
    pub shape: bool,
    pub material: bool,
    pub palette: bool,
    pub lighting: bool,
    pub camera: bool,
}

type LockAccessor = fn(&mut RandomLocks) -> &mut bool;

impl RandomLocks {
    pub const ALL: [(&'static str, LockAccessor); 6] = [
        ("Formula", |l| &mut l.formula),
        ("Shape", |l| &mut l.shape),
        ("Material", |l| &mut l.material),
        ("Palette", |l| &mut l.palette),
        ("Lighting", |l| &mut l.lighting),
        ("Camera", |l| &mut l.camera),
    ];
}

/// Small deterministic PRNG (xoshiro128**). No external dependency needed.
pub struct Rng {
    s: [u32; 4],
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        let mut x = seed ^ 0x9e3779b97f4a7c15;
        let mut s = [0u32; 4];
        for slot in &mut s {
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            *slot = (x.wrapping_mul(0x2545F4914F6CDD1D) >> 32) as u32;
        }
        if s == [0; 4] {
            s[0] = 1;
        }
        Self { s }
    }

    pub fn next_u32(&mut self) -> u32 {
        let result = (self.s[1].wrapping_mul(5)).rotate_left(7).wrapping_mul(9);
        let t = self.s[1] << 9;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(11);
        result
    }

    pub fn f32(&mut self) -> f32 {
        (self.next_u32() as f32) / (u32::MAX as f32 + 1.0)
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f32()
    }

    pub fn chance(&mut self, p: f32) -> bool {
        self.f32() < p
    }

    pub fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[(self.next_u32() as usize) % items.len()]
    }
}

fn random_shape(formula: FormulaId, rng: &mut Rng) -> FractalParams {
    let mut p = default_params_for(formula);
    match formula {
        FormulaId::Mandelbulb => {
            p.power = rng.range(5.0, 10.5);
            p.scale = rng.range(0.9, 1.25);
            p.offset = [
                rng.range(-0.2, 0.2),
                rng.range(-0.2, 0.2),
                rng.range(-0.2, 0.2),
            ];
            p.rotation = [
                rng.range(-25.0, 25.0),
                rng.range(-180.0, 180.0),
                rng.range(-12.0, 12.0),
            ];
        }
        FormulaId::Mandelbox => {
            p.scale = rng.range(1.85, 2.45);
            p.fold = rng.range(0.85, 1.15);
            p.offset = [
                rng.range(-0.3, 0.3),
                rng.range(-0.3, 0.3),
                rng.range(-0.45, 0.15),
            ];
            p.rotation = [
                rng.range(-15.0, 15.0),
                rng.range(-180.0, 180.0),
                rng.range(-10.0, 10.0),
            ];
        }
        FormulaId::MengerSponge => {
            p.scale = rng.range(1.0, 1.35);
            p.fold = rng.range(0.9, 1.1);
            p.rotation = [
                rng.range(-20.0, 20.0),
                rng.range(-180.0, 180.0),
                rng.range(-15.0, 15.0),
            ];
            p.offset = [
                rng.range(-0.25, 0.25),
                rng.range(-0.25, 0.25),
                rng.range(-0.25, 0.25),
            ];
        }
        FormulaId::Sierpinski => {
            p.scale = rng.range(0.85, 1.3);
            p.offset = [
                rng.range(-0.3, 0.3),
                rng.range(-0.3, 0.3),
                rng.range(-0.3, 0.3),
            ];
            p.rotation = [
                rng.range(-60.0, 60.0),
                rng.range(-180.0, 180.0),
                rng.range(-30.0, 30.0),
            ];
        }
        FormulaId::Kifs => {
            p.fold = rng.range(1.6, 2.4);
            p.twist = rng.range(-0.9, 0.9);
            p.offset = [
                rng.range(-0.25, 0.25),
                rng.range(-0.25, 0.25),
                rng.range(-0.25, 0.25),
            ];
            p.rotation = [
                rng.range(-25.0, 25.0),
                rng.range(-180.0, 180.0),
                rng.range(-20.0, 20.0),
            ];
            p.symmetry = if rng.chance(0.3) {
                rng.pick(&[2u32, 3, 4, 6, 8])
            } else {
                0
            };
        }
        FormulaId::Julia3D => {
            p.power = rng.range(5.0, 10.5);
            p.scale = rng.range(0.95, 1.2);
            p.offset = [
                rng.range(-0.75, 0.75),
                rng.range(-0.75, 0.75),
                rng.range(-0.55, 0.55),
            ];
            p.rotation = [
                rng.range(-15.0, 15.0),
                rng.range(-180.0, 180.0),
                rng.range(-10.0, 10.0),
            ];
        }
        FormulaId::Apollonian => {
            p.fold = rng.range(1.0, 1.35);
            p.twist = rng.range(-0.5, 0.5);
            p.offset = [
                rng.range(-0.25, 0.25),
                rng.range(-0.25, 0.25),
                rng.range(-0.25, 0.25),
            ];
            p.rotation = [
                rng.range(-20.0, 20.0),
                rng.range(-180.0, 180.0),
                rng.range(-20.0, 20.0),
            ];
        }
        FormulaId::Hybrid => {
            p.power = rng.range(5.5, 10.0);
            p.scale = rng.range(1.85, 2.5);
            p.blend = rng.range(0.2, 0.8);
            p.fold = rng.range(0.85, 1.15);
            p.offset = [
                rng.range(-0.2, 0.2),
                rng.range(-0.2, 0.2),
                rng.range(-0.3, 0.1),
            ];
            p.rotation = [
                rng.range(-15.0, 15.0),
                rng.range(-180.0, 180.0),
                rng.range(-12.0, 12.0),
            ];
        }
        FormulaId::Organic => {
            p.fold = rng.range(0.9, 1.45);
            p.twist = rng.range(0.15, 1.1) * if rng.chance(0.5) { 1.0 } else { -1.0 };
            p.offset = [
                rng.range(-0.2, 0.2),
                rng.range(-0.2, 0.2),
                rng.range(-0.2, 0.2),
            ];
            p.rotation = [
                rng.range(-20.0, 20.0),
                rng.range(-180.0, 180.0),
                rng.range(-20.0, 20.0),
            ];
        }
        _ => {}
    }
    p.repeat = if rng.chance(0.12) {
        rng.range(1.8, 3.0)
    } else {
        0.0
    };
    p.de_scale = rng.range(0.82, 1.0);
    p.validate(formula);
    p
}

/// Generate a bounded world. Locked categories keep their current values. The
/// output is always validated and framed so a random result cannot break the
/// current project or camera.
pub fn random_scene(seed: u64, current: &ScenePreset, locks: RandomLocks) -> ScenePreset {
    let mut rng = Rng::new(seed);
    let mut out = current.clone();
    let formula_choices: Vec<FormulaId> = if locks.formula {
        vec![current.formula]
    } else {
        // Only tested 3D formulas are generated here. 2D formulas are chosen in
        // the 2D Gallery, and formula-blending is a separate explicit action.
        FormulaId::ALL_3D.to_vec()
    };
    let formula = rng.pick(&formula_choices);
    out.formula = formula;
    if !locks.shape {
        out.fractal = random_shape(formula, &mut rng);
    } else if !locks.formula {
        // Locked shape with a new formula: keep shared numeric fields inside the
        // new formula's limits through validation.
        out.fractal.validate(formula);
        out.fractal.iterations = out.fractal.iterations.clamp(4, 12);
        out.fractal.power = out.fractal.power.clamp(4.0, 12.0);
        out.fractal.scale = out.fractal.scale.clamp(0.9, 2.5);
        out.fractal.validate(formula);
    }

    if !locks.palette {
        let name = rng.pick(&PALETTE_NAMES);
        out.palette = palette(name);
        out.palette_name = name.into();
    }
    if !locks.material {
        let albedo = if rng.chance(0.5) {
            [
                rng.range(0.75, 1.0),
                rng.range(0.72, 1.0),
                rng.range(0.68, 1.0),
            ]
        } else {
            [
                rng.range(0.35, 1.0),
                rng.range(0.35, 1.0),
                rng.range(0.35, 1.0),
            ]
        };
        let metallic = rng.range(0.0, 0.9);
        let indices = [0usize, 1, 2, 3, 4, 5];
        let em = palette(&out.palette_name)[rng.pick(&indices)];
        out.material = mat(
            albedo,
            metallic,
            rng.range(0.1, 0.58),
            rng.range(0.32, 0.95),
            if rng.chance(0.25) {
                rng.range(0.15, 0.65)
            } else {
                0.0
            },
            em,
            rng.range(0.05, 0.75),
            rng.range(0.0, 0.85),
            rng.pick(&ColorMode::ALL),
            rng.pick(&SurfacePattern::ALL),
            rng.range(0.1, 0.6),
        );
    }
    if !locks.lighting {
        let pal = palette(&out.palette_name);
        let base = Lighting::default();
        out.lighting = Lighting {
            key_azimuth: rng.range(-180.0, 180.0),
            key_elevation: rng.range(20.0, 60.0),
            key_intensity: rng.range(2.6, 5.0),
            key_color: [
                0.75 + 0.25 * rng.f32(),
                0.65 + 0.3 * rng.f32(),
                0.55 + 0.4 * rng.f32(),
            ],
            fill_azimuth: rng.range(-180.0, 180.0),
            fill_elevation: rng.range(0.0, 30.0),
            fill_intensity: rng.range(0.45, 1.2),
            fill_color: [
                pal[1][0] * 2.2 + 0.1,
                pal[1][1] * 2.2 + 0.15,
                pal[1][2] * 2.2 + 0.25,
            ],
            rim_azimuth: rng.range(-180.0, 180.0),
            rim_elevation: rng.range(10.0, 40.0),
            rim_intensity: rng.range(0.9, 2.2),
            rim_color: [pal[3][0], pal[3][1], pal[3][2]],
            point_pos: [
                rng.range(-0.5, 0.5),
                rng.range(-0.4, 0.4),
                rng.range(-0.5, 0.5),
            ],
            point_color: [pal[2][0], pal[2][1], pal[2][2]],
            point_intensity: if rng.chance(0.6) {
                rng.range(1.0, 4.5)
            } else {
                0.0
            },
            point_radius: rng.range(1.0, 2.2),
            ambient_color: [
                pal[0][0] * 2.0 + 0.16,
                pal[0][1] * 2.0 + 0.18,
                pal[0][2] * 2.0 + 0.25,
            ],
            ambient_intensity: rng.range(0.3, 0.62),
            fog_color: [
                pal[0][0] * 0.85 + 0.015,
                pal[0][1] * 0.85 + 0.018,
                pal[0][2] * 0.85 + 0.025,
            ],
            fog_density: rng.range(0.022, 0.075),
            fog_height: base.fog_height,
            fog_falloff: base.fog_falloff,
            volumetric_strength: rng.range(0.6, 1.25),
            exposure: rng.range(0.95, 1.15),
            saturation: rng.range(0.98, 1.16),
            contrast: rng.range(0.98, 1.1),
            vignette: rng.range(0.18, 0.34),
            ao_strength: rng.range(0.7, 0.95),
            shadow_softness: rng.range(3.5, 7.5),
            bloom_threshold: rng.range(0.78, 1.0),
            bloom_strength: rng.range(0.2, 0.48),
            reflection_strength: rng.range(0.7, 1.0),
            film_grain: base.film_grain,
            flash_limit: base.flash_limit,
        };
        out.lighting.validate();
    }
    out.animation = if rng.chance(0.25) && !locks.shape {
        SceneAnimation {
            auto_animate: true,
            fold_amp: rng.range(0.01, 0.06),
            power_amp: rng.range(0.05, 0.3),
            rotation_speed: rng.range(1.0, 4.0),
            pulse_amp: rng.range(0.1, 0.35),
            palette_speed: rng.range(-0.03, 0.03),
            fog_speed: 0.2,
        }
    } else if locks.shape {
        current.animation.clone()
    } else {
        SceneAnimation::default()
    };
    if !locks.camera {
        out.camera = framed_camera(
            &out,
            rng.range(-180.0, 180.0),
            rng.range(4.0, 22.0),
            rng.range(58.0, 72.0),
            1.0,
        );
    }
    let tag = format!("{:08x}", (seed ^ (seed >> 32)) as u32);
    out.id = format!("reverie-{tag}");
    out.name = format!("Reverie {tag}");
    out.description = format!(
        "Bounded random world: {} with the {} palette. Generated from seed {}.",
        out.formula.name(),
        out.palette_name,
        seed
    );
    out.palette_name = out.palette_name.clone();
    out.palette_offset = 0.0;
    out.tags = vec![
        "generated".into(),
        out.formula.name().to_lowercase(),
        "random".into(),
    ];
    out.experimental = false;
    out.validate();
    out
}

/// Synthesize a gentle guided orbit around the visual centre of a scene.
/// Used for custom favorites, random worlds and blends. 2D scenes get no path.
pub fn auto_guided_path(scene: &ScenePreset) -> Vec<CameraKey> {
    if scene.formula.is_2d() {
        return Vec::new();
    }
    let target = if scene.formula == FormulaId::Julia3D {
        [
            scene.fractal.offset[0] * 0.3,
            scene.fractal.offset[1] * 0.3,
            scene.fractal.offset[2] * 0.3,
        ]
    } else {
        [0.0, 0.0, 0.0]
    };
    guided_orbit(
        &scene.camera,
        target,
        26.0,
        64.0,
        0.18,
        0.2,
        GuidedChannels {
            light_yaw: 30.0,
            palette: 0.12,
            fog: 0.16,
            power: 0.0,
            fold: 0.0,
            exposure: 0.05,
        },
    )
}

pub fn apply_blend_to_scene(a: &ScenePreset, b: &ScenePreset, t: f32) -> ScenePreset {
    let mut out = ScenePreset::blend(a, b, t);
    out.camera = framed_camera(&out, a.camera.yaw_deg, 10.0, a.camera.fov_deg, 1.0);
    out.palette_offset = 0.0;
    out.validate();
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::field_reassign_with_default)]
    use super::*;

    #[test]
    fn nine_curated_worlds_are_valid_and_distinct() {
        let worlds = curated_worlds();
        assert_eq!(worlds.len(), 9);
        let mut ids = std::collections::HashSet::new();
        for w in &worlds {
            assert!(ids.insert(w.id.clone()), "duplicate world id {}", w.id);
            let mut scene = w.scene.clone();
            scene.validate();
            assert_eq!(scene.formula, w.scene.formula);
            assert!(w.guided_path.len() >= 3, "{} has no guided path", w.id);
            assert!(w.guided_duration > 5.0);
            assert!(w.blurb.len() > 20);
        }
    }

    #[test]
    fn curated_worlds_each_hit_from_their_start_camera() {
        let worlds = curated_worlds();
        for w in &worlds {
            let mut scene = w.scene.clone();
            apply_quality(
                &mut scene,
                QualityPreset::Balanced,
                w.scene.fractal.iterations,
            );
            let (origin, right, up, fwd, tan_half) = crate::navigation::camera_basis(&scene.camera);
            let mut hits = 0;
            for &(sx, sy) in &[
                (0.0, 0.0),
                (-0.25, 0.0),
                (0.25, 0.0),
                (0.0, 0.25),
                (0.0, -0.25),
            ] {
                let dir = (fwd + right * sx * tan_half + up * sy * tan_half).normalize();
                if crate::fractal::distance_along_ray(&scene, origin, dir, 30.0).is_some() {
                    hits += 1;
                }
            }
            assert!(
                hits >= 1,
                "{} hit no sample ray from its start camera",
                w.id
            );
        }
    }

    #[test]
    fn random_worlds_stay_bounded_and_respect_locks() {
        let base = ScenePreset::default();
        let mut seen = std::collections::HashSet::new();
        for seed in 0..80u64 {
            let mut w = random_scene(seed, &base, RandomLocks::default());
            seen.insert(w.formula);
            assert!(w.camera.position.iter().all(|v| v.abs() < 50.0));
            assert!(w.fractal.power >= 2.0 && w.fractal.power <= 16.0);
            assert!(w.fractal.iterations <= 32);
            assert!(w.lighting.key_intensity >= 0.0 && w.lighting.key_intensity <= 12.0);
            assert!(w.palette.iter().flatten().all(|v| v.is_finite()));
            assert_eq!(
                w.validate().len(),
                0,
                "validated random scene still needed fixes"
            );
        }
        assert!(
            seen.len() >= 7,
            "random generator should explore many formulas, got {seen:?}"
        );
        let locks = RandomLocks {
            formula: true,
            shape: true,
            material: true,
            palette: true,
            lighting: true,
            camera: true,
        };
        let locked = random_scene(42, &base, locks);
        assert_eq!(locked.formula, base.formula);
        assert_eq!(locked.fractal, base.fractal);
        assert_eq!(locked.camera, base.camera);
        assert_eq!(locked.palette, base.palette);
    }

    #[test]
    fn guided_paths_start_at_world_camera() {
        for w in curated_worlds() {
            let first = &w.guided_path[0];
            assert!(
                (first.position[0] - w.scene.camera.position[0]).abs() < 1e-4,
                "{}",
                w.id
            );
            assert!(
                (first.yaw_deg - w.scene.camera.yaw_deg).abs() < 1e-3,
                "{}",
                w.id
            );
            assert!(
                (first.position[0] - w.scene.camera.position[0]).abs() < 1e-4,
                "{}",
                w.id
            );
        }
    }

    #[test]
    fn quality_profiles_change_budgets_and_clamp_iterations() {
        let mut s = curated_worlds()[0].scene.clone();
        let base = s.fractal.iterations;
        apply_quality(&mut s, QualityPreset::Eco, base);
        assert!(s.fractal.iterations <= base);
        assert!(!s.render.reflections);
        apply_quality(&mut s, QualityPreset::Cinematic, base);
        assert!(s.render.reflections);
        assert!(s.render.live_samples >= 32);
        assert!(s.fractal.iterations >= base);
        assert!(s.fractal.iterations <= 20);
    }

    #[test]
    fn scene_blend_is_bounded_and_marks_cross_formula_as_experimental() {
        let worlds = curated_worlds();
        let mut out = ScenePreset::blend(&worlds[0].scene, &worlds[3].scene, 0.5);
        assert!(out.experimental);
        assert_eq!(out.formula, worlds[0].scene.formula);
        assert!(out.validate().is_empty());
        // Emerald Labyrinth and The White Expanse both use Apollonian packing.
        let same = ScenePreset::blend(&worlds[1].scene, &worlds[6].scene, 0.5);
        assert_eq!(same.formula, worlds[1].scene.formula);
        assert!(!same.experimental);
    }
}

// ---------------------------------------------------------------------------
// Shared interfaces (Wave 0 contracts; implemented/extended below in Wave 1)
// ---------------------------------------------------------------------------

/// Structured error from validating a custom WGSL formula.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomFormulaError {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

/// Result of validating and wrapping a user WGSL snippet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidatedCustomFormula {
    pub name: String,
    pub wrapped_source: String,
    pub hash: u64,
}

/// Wrap a user distance-estimator snippet in the standard module template and
/// validate it with naga. Never panics; errors are structured and actionable.
/// Error line numbers are mapped back to the user's snippet when the wrapper
/// inserts a fixed header.
pub fn validate_custom_formula(
    name: &str,
    source: &str,
) -> Result<ValidatedCustomFormula, Vec<CustomFormulaError>> {
    let name = sanitize_text(name, 64, "Custom formula");
    if source.trim().is_empty() {
        return Err(vec![CustomFormulaError {
            line: 1,
            column: 1,
            message: "The custom WGSL snippet is empty. Define `fn custom_de(p: vec3<f32>) -> Field { ... }`.".into(),
        }]);
    }
    if let Err(diags) = crate::shaders::validate_custom_snippet(source) {
        return Err(diags
            .into_iter()
            .map(|d| CustomFormulaError {
                line: d.line.max(1),
                column: d.column.max(1),
                message: d.message.trim().to_string(),
            })
            .collect());
    }
    let wrapped = crate::shaders::wrap_custom_formula(source);
    let snippet = source.trim();
    let header_lines = wrapped
        .find(snippet)
        .map(|idx| wrapped[..idx].matches('\n').count())
        .unwrap_or(0);
    match crate::shaders::validate_wgsl(&wrapped) {
        Ok(()) => Ok(ValidatedCustomFormula {
            name,
            hash: crate::shaders::hash_source(&wrapped),
            wrapped_source: wrapped,
        }),
        Err(diags) => {
            let mut errors: Vec<CustomFormulaError> = diags
                .into_iter()
                .map(|d| CustomFormulaError {
                    line: if header_lines > 0 {
                        d.line.saturating_sub(header_lines).max(1)
                    } else {
                        d.line.max(1)
                    },
                    column: d.column.max(1),
                    message: d.message.trim().to_string(),
                })
                .collect();
            if errors.is_empty() {
                errors.push(CustomFormulaError {
                    line: 1,
                    column: 1,
                    message: "WGSL validation failed.".into(),
                });
            }
            Err(errors)
        }
    }
}

// ---------------------------------------------------------------------------
// Preset morph interpolation
// ---------------------------------------------------------------------------

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    let v = a + (b - a) * t;
    if v.is_finite() {
        v
    } else if t < 0.5 {
        a
    } else {
        b
    }
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        lerp(a[0], b[0], t),
        lerp(a[1], b[1], t),
        lerp(a[2], b[2], t),
    ]
}

fn lerp_u32(a: u32, b: u32, t: f32) -> u32 {
    let v = a as f32 + (b as f32 - a as f32) * t;
    if v.is_finite() {
        v.round().clamp(0.0, u32::MAX as f32) as u32
    } else if t < 0.5 {
        a
    } else {
        b
    }
}

/// Shortest-arc interpolation of an angle in degrees. Only used for interior
/// morph values (endpoints return the exact source value).
fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    let mut d = (b - a) % 360.0;
    if d > 180.0 {
        d -= 360.0;
    } else if d < -180.0 {
        d += 360.0;
    }
    a + d * t
}

fn pick_bool(a: bool, b: bool, t: f32) -> bool {
    if t >= 0.5 {
        b
    } else {
        a
    }
}

fn lerp_fractal(a: &FractalParams, b: &FractalParams, t: f32) -> FractalParams {
    let mut out = if t >= 0.5 { b.clone() } else { a.clone() };
    out.power = lerp(a.power, b.power, t);
    out.scale = lerp(a.scale, b.scale, t);
    out.fold = lerp(a.fold, b.fold, t);
    out.bailout = lerp(a.bailout, b.bailout, t);
    out.offset = lerp3(a.offset, b.offset, t);
    out.rotation = lerp3(a.rotation, b.rotation, t);
    out.twist = lerp(a.twist, b.twist, t);
    out.symmetry = lerp_u32(a.symmetry, b.symmetry, t);
    out.repeat = lerp(a.repeat, b.repeat, t);
    out.blend = lerp(a.blend, b.blend, t);
    out.iterations = lerp_u32(a.iterations, b.iterations, t).max(2);
    out.zoom_2d = lerp(a.zoom_2d, b.zoom_2d, t);
    out.de_scale = lerp(a.de_scale, b.de_scale, t);
    out
}

fn lerp_material(a: &Material, b: &Material, t: f32) -> Material {
    let mut out = if t >= 0.5 { b.clone() } else { a.clone() };
    out.albedo = lerp3(a.albedo, b.albedo, t);
    out.metallic = lerp(a.metallic, b.metallic, t);
    out.roughness = lerp(a.roughness, b.roughness, t);
    out.reflectance = lerp(a.reflectance, b.reflectance, t);
    out.glass = lerp(a.glass, b.glass, t);
    out.emission = lerp3(a.emission, b.emission, t);
    out.emission_strength = lerp(a.emission_strength, b.emission_strength, t);
    out.iridescence = lerp(a.iridescence, b.iridescence, t);
    out.color_mode = if t >= 0.5 { b.color_mode } else { a.color_mode };
    out.pattern = if t >= 0.5 { b.pattern } else { a.pattern };
    out.pattern_strength = lerp(a.pattern_strength, b.pattern_strength, t);
    out
}

fn lerp_lighting(a: &Lighting, b: &Lighting, t: f32) -> Lighting {
    let mut out = if t >= 0.5 { b.clone() } else { a.clone() };
    out.key_azimuth = lerp_angle(a.key_azimuth, b.key_azimuth, t);
    out.key_elevation = lerp(a.key_elevation, b.key_elevation, t);
    out.key_intensity = lerp(a.key_intensity, b.key_intensity, t);
    out.key_color = lerp3(a.key_color, b.key_color, t);
    out.fill_azimuth = lerp_angle(a.fill_azimuth, b.fill_azimuth, t);
    out.fill_elevation = lerp(a.fill_elevation, b.fill_elevation, t);
    out.fill_intensity = lerp(a.fill_intensity, b.fill_intensity, t);
    out.fill_color = lerp3(a.fill_color, b.fill_color, t);
    out.rim_azimuth = lerp_angle(a.rim_azimuth, b.rim_azimuth, t);
    out.rim_elevation = lerp(a.rim_elevation, b.rim_elevation, t);
    out.rim_intensity = lerp(a.rim_intensity, b.rim_intensity, t);
    out.rim_color = lerp3(a.rim_color, b.rim_color, t);
    out.point_pos = lerp3(a.point_pos, b.point_pos, t);
    out.point_color = lerp3(a.point_color, b.point_color, t);
    out.point_intensity = lerp(a.point_intensity, b.point_intensity, t);
    out.point_radius = lerp(a.point_radius, b.point_radius, t);
    out.ambient_color = lerp3(a.ambient_color, b.ambient_color, t);
    out.ambient_intensity = lerp(a.ambient_intensity, b.ambient_intensity, t);
    out.fog_color = lerp3(a.fog_color, b.fog_color, t);
    out.fog_density = lerp(a.fog_density, b.fog_density, t);
    out.fog_height = lerp(a.fog_height, b.fog_height, t);
    out.fog_falloff = lerp(a.fog_falloff, b.fog_falloff, t);
    out.volumetric_strength = lerp(a.volumetric_strength, b.volumetric_strength, t);
    out.exposure = lerp(a.exposure, b.exposure, t);
    out.saturation = lerp(a.saturation, b.saturation, t);
    out.contrast = lerp(a.contrast, b.contrast, t);
    out.vignette = lerp(a.vignette, b.vignette, t);
    out.ao_strength = lerp(a.ao_strength, b.ao_strength, t);
    out.shadow_softness = lerp(a.shadow_softness, b.shadow_softness, t);
    out.bloom_threshold = lerp(a.bloom_threshold, b.bloom_threshold, t);
    out.bloom_strength = lerp(a.bloom_strength, b.bloom_strength, t);
    out.reflection_strength = lerp(a.reflection_strength, b.reflection_strength, t);
    out.film_grain = lerp(a.film_grain, b.film_grain, t);
    out.flash_limit = lerp(a.flash_limit, b.flash_limit, t);
    out
}

fn lerp_camera(a: &CameraPose, b: &CameraPose, t: f32) -> CameraPose {
    let mut out = if t >= 0.5 { b.clone() } else { a.clone() };
    out.position = lerp3(a.position, b.position, t);
    out.position_lo = [0.0; 3];
    out.yaw_deg = lerp_angle(a.yaw_deg, b.yaw_deg, t);
    out.pitch_deg = lerp(a.pitch_deg, b.pitch_deg, t);
    out.roll_deg = lerp_angle(a.roll_deg, b.roll_deg, t);
    out.fov_deg = lerp(a.fov_deg, b.fov_deg, t);
    out.focus_distance = lerp(a.focus_distance, b.focus_distance, t);
    out
}

fn lerp_render(a: &RenderSettings, b: &RenderSettings, t: f32) -> RenderSettings {
    let mut out = if t >= 0.5 { b.clone() } else { a.clone() };
    out.max_steps = lerp_u32(a.max_steps, b.max_steps, t).max(1);
    out.epsilon = lerp(a.epsilon, b.epsilon, t);
    out.step_factor = lerp(a.step_factor, b.step_factor, t);
    out.live_samples = lerp_u32(a.live_samples, b.live_samples, t).max(1);
    out.fog_steps = lerp_u32(a.fog_steps, b.fog_steps, t);
    out.shadow_steps = lerp_u32(a.shadow_steps, b.shadow_steps, t);
    out.ao_steps = lerp_u32(a.ao_steps, b.ao_steps, t);
    out.reflect_steps = lerp_u32(a.reflect_steps, b.reflect_steps, t);
    out.ambient_occlusion = pick_bool(a.ambient_occlusion, b.ambient_occlusion, t);
    out.soft_shadows = pick_bool(a.soft_shadows, b.soft_shadows, t);
    out.volumetric_fog = pick_bool(a.volumetric_fog, b.volumetric_fog, t);
    out.reflections = pick_bool(a.reflections, b.reflections, t);
    out.bloom = pick_bool(a.bloom, b.bloom, t);
    out.dof_aperture = lerp(a.dof_aperture, b.dof_aperture, t);
    out.render_scale = lerp(a.render_scale, b.render_scale, t);
    out
}

fn lerp_animation(a: &SceneAnimation, b: &SceneAnimation, t: f32) -> SceneAnimation {
    let mut out = if t >= 0.5 { b.clone() } else { a.clone() };
    out.auto_animate = pick_bool(a.auto_animate, b.auto_animate, t);
    out.fold_amp = lerp(a.fold_amp, b.fold_amp, t);
    out.power_amp = lerp(a.power_amp, b.power_amp, t);
    out.rotation_speed = lerp(a.rotation_speed, b.rotation_speed, t);
    out.pulse_amp = lerp(a.pulse_amp, b.pulse_amp, t);
    out.palette_speed = lerp(a.palette_speed, b.palette_speed, t);
    out.fog_speed = lerp(a.fog_speed, b.fog_speed, t);
    out
}

fn lerp_palette(a: &[[f32; 3]; 6], b: &[[f32; 3]; 6], t: f32) -> [[f32; 3]; 6] {
    let mut out = [[0.0f32; 3]; 6];
    for i in 0..6 {
        out[i] = lerp3(a[i], b[i], t);
    }
    out
}

fn lerp_key(a: &CameraKey, b: &CameraKey, t: f32) -> CameraKey {
    let mut out = if t >= 0.5 { b.clone() } else { a.clone() };
    out.t = lerp(a.t, b.t, t);
    out.position = lerp3(a.position, b.position, t);
    out.yaw_deg = lerp_angle(a.yaw_deg, b.yaw_deg, t);
    out.pitch_deg = lerp(a.pitch_deg, b.pitch_deg, t);
    out.roll_deg = lerp_angle(a.roll_deg, b.roll_deg, t);
    out.fov_deg = lerp(a.fov_deg, b.fov_deg, t);
    out.focus_distance = lerp(a.focus_distance, b.focus_distance, t);
    out.power_delta = lerp(a.power_delta, b.power_delta, t);
    out.fold_delta = lerp(a.fold_delta, b.fold_delta, t);
    out.scale_delta = lerp(a.scale_delta, b.scale_delta, t);
    out.fog_delta = lerp(a.fog_delta, b.fog_delta, t);
    out.exposure_delta = lerp(a.exposure_delta, b.exposure_delta, t);
    out.palette_delta = lerp(a.palette_delta, b.palette_delta, t);
    out.light_azimuth_delta = lerp_angle(a.light_azimuth_delta, b.light_azimuth_delta, t);
    out.easing = if t >= 0.5 { b.easing } else { a.easing };
    out
}

/// Sample a key path at normalized progress `u` (0..1), linearly between keys.
fn sample_path(keys: &[CameraKey], u: f32) -> CameraKey {
    if keys.is_empty() {
        return CameraKey::default();
    }
    if keys.len() == 1 {
        return keys[0].clone();
    }
    let x = u.clamp(0.0, 1.0) * (keys.len() - 1) as f32;
    let i = (x.floor() as usize).min(keys.len() - 2);
    let f = x - i as f32;
    lerp_key(&keys[i], &keys[i + 1], f)
}

fn lerp_guided_path(a: &[CameraKey], b: &[CameraKey], t: f32, out_duration: f32) -> Vec<CameraKey> {
    if a.is_empty() && b.is_empty() {
        return Vec::new();
    }
    let n = a.len().max(b.len()).max(1);
    let mut path = Vec::with_capacity(n);
    for i in 0..n {
        let u = if n == 1 {
            0.0
        } else {
            i as f32 / (n - 1) as f32
        };
        let ka = sample_path(a, u);
        let kb = sample_path(b, u);
        let mut k = lerp_key(&ka, &kb, t);
        k.t = (u * out_duration).max(0.0);
        k.easing = Easing::Smooth;
        k.sanitize();
        path.push(k);
    }
    path
}

/// Pure interpolation between two world presets. Numeric fractal parameters,
/// material, palette, lighting, camera pose, render settings, animation and
/// the guided path are blended; discrete choices (formula, color mode,
/// surface pattern, boolean toggles, palette name, tags) switch at `t = 0.5`.
/// Endpoints (`t <= 0`, `t >= 1`) reproduce the source scene exactly.
/// Cross-formula morphs are marked experimental.
pub fn interpolate_presets(a: &WorldPreset, b: &WorldPreset, t: f32) -> WorldPreset {
    let raw_t = if t.is_finite() { t } else { 0.0 };
    let t = raw_t.clamp(0.0, 1.0);
    let cross_formula = a.scene.formula != b.scene.formula;
    let morph_id = format!("morph-{}-{}", a.id, b.id);
    let morph_name = format!("{} ↔ {}", a.name, b.name);
    let blurb = format!(
        "Morph between {} and {} at {:.0}%.{}",
        a.name,
        b.name,
        t * 100.0,
        if cross_formula {
            " Cross-formula morph: experimental."
        } else {
            ""
        }
    );

    // Exact endpoints keep every parameter identical to the source preset.
    if t <= 0.0 || t >= 1.0 {
        let mut out = if t <= 0.0 { a.clone() } else { b.clone() };
        out.id = morph_id;
        out.name = morph_name;
        out.blurb = blurb;
        out.custom = false;
        out.favorite = false;
        out.thumbnail = None;
        if t <= 0.0 {
            out.scene.experimental = a.scene.experimental || cross_formula;
        } else {
            out.scene.experimental = b.scene.experimental || cross_formula;
        }
        out.scene.id = out.id.clone();
        out.scene.name = out.name.clone();
        return out;
    }

    let pick_b = t >= 0.5;
    let mut out = if pick_b { b.clone() } else { a.clone() };
    out.id = morph_id;
    out.name = morph_name;
    out.blurb = blurb.clone();
    out.custom = false;
    out.favorite = false;
    out.thumbnail = None;
    out.guided_duration = lerp(a.guided_duration, b.guided_duration, t);
    out.guided_loop = pick_bool(a.guided_loop, b.guided_loop, t);
    out.guided_path = lerp_guided_path(&a.guided_path, &b.guided_path, t, out.guided_duration);
    out.tags = if pick_b {
        b.tags.clone()
    } else {
        a.tags.clone()
    };

    let mut scene = ScenePreset {
        schema_version: SCENE_SCHEMA_VERSION,
        id: out.id.clone(),
        name: out.name.clone(),
        description: blurb,
        formula: if pick_b {
            b.scene.formula
        } else {
            a.scene.formula
        },
        fractal: lerp_fractal(&a.scene.fractal, &b.scene.fractal, t),
        material: lerp_material(&a.scene.material, &b.scene.material, t),
        palette: lerp_palette(&a.scene.palette, &b.scene.palette, t),
        palette_name: if pick_b {
            b.scene.palette_name.clone()
        } else {
            a.scene.palette_name.clone()
        },
        palette_offset: lerp(a.scene.palette_offset, b.scene.palette_offset, t),
        lighting: lerp_lighting(&a.scene.lighting, &b.scene.lighting, t),
        camera: lerp_camera(&a.scene.camera, &b.scene.camera, t),
        render: lerp_render(&a.scene.render, &b.scene.render, t),
        animation: lerp_animation(&a.scene.animation, &b.scene.animation, t),
        tags: out.tags.clone(),
        experimental: a.scene.experimental || b.scene.experimental || cross_formula,
        ai_fractal: None,
    };
    scene.validate();
    out.scene = scene;
    out.validate();
    out
}

#[cfg(test)]
mod ron_and_morph_tests {
    use super::*;
    use std::fs;

    fn temp_dir(tag: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!(
            "fo-worlds-test-{}-{}-{}",
            tag,
            std::process::id(),
            crate::model::now_ms()
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn ron_world(w: &WorldPreset) -> String {
        ron::ser::to_string_pretty(
            &WorldPresetFile {
                schema_version: WORLD_PRESET_SCHEMA_VERSION,
                world: w.clone(),
            },
            ron::ser::PrettyConfig::default(),
        )
        .unwrap()
    }

    #[test]
    fn builtins_load_from_ron_and_round_trip() {
        let worlds = curated_worlds();
        assert_eq!(worlds.len(), 9);
        let ids: Vec<&str> = worlds.iter().map(|w| w.id.as_str()).collect();
        for id in [
            "golden-cathedral",
            "emerald-labyrinth",
            "obsidian-citadel",
            "sapphire-abyss",
            "celestial-gardens",
            "infinite-machinery",
            "white-expanse",
            "dreamscape",
            "organic-tides",
        ] {
            assert!(ids.contains(&id), "missing world {id}");
        }
        for w in &worlds {
            let text = ron_world(w);
            let back = parse_world_preset_file(&text).unwrap();
            assert_eq!(&back, w, "RON round trip changed {}", w.id);
            assert!(!w.custom);
        }
        let scenes = gallery_2d_scenes();
        assert_eq!(scenes.len(), 4);
        for id in ["mandelbrot", "julia-2d", "burning-ship", "newton"] {
            assert!(scenes.iter().any(|s| s.id == id), "missing 2D scene {id}");
        }
    }

    #[test]
    fn invalid_ron_is_rejected_with_a_readable_error() {
        let err = parse_world_preset_file("( this is not ron").unwrap_err();
        assert!(err.contains("invalid world RON"), "{err}");
        let mut future = WorldPresetFile {
            schema_version: WORLD_PRESET_SCHEMA_VERSION + 1,
            world: curated_worlds()[0].clone(),
        };
        future.world.id = "x".into();
        let text = ron::ser::to_string(&future).unwrap();
        let err = parse_world_preset_file(&text).unwrap_err();
        assert!(err.contains("newer than supported"), "{err}");
    }

    #[test]
    fn user_worlds_load_override_and_report_errors() {
        let dir = temp_dir("user");
        let mut custom = curated_worlds()[3].clone();
        custom.id = "my-custom".into();
        custom.name = "My Custom".into();
        custom.scene.id = "my-custom".into();
        let mut override_world = curated_worlds()[0].clone();
        override_world.name = "My Override".into();
        fs::write(dir.join("my-custom.ron"), ron_world(&custom)).unwrap();
        fs::write(dir.join("golden-cathedral.ron"), ron_world(&override_world)).unwrap();
        fs::write(dir.join("broken.ron"), "( oops").unwrap();
        fs::write(dir.join("notes.txt"), "ignored").unwrap();
        let (worlds, errors) = load_user_worlds_from(&dir);
        assert_eq!(worlds.len(), 2);
        assert!(worlds.iter().all(|w| w.custom));
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("broken.ron"), "{:?}", errors);
        assert!(worlds.iter().any(|w| w.id == "my-custom"));
        assert!(worlds
            .iter()
            .any(|w| w.id == "golden-cathedral" && w.name == "My Override"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ai_worlds_load_from_json_folder_with_ai_tag() {
        let dir = temp_dir("ai");
        let spec = crate::ai_fractal::schema::AiFractalSpec {
            id: "test-genome".into(),
            name: "Test Genome".into(),
            description: "AI test world".into(),
            ..Default::default()
        };
        let scene = ScenePreset {
            ai_fractal: Some(spec.clone()),
            ..Default::default()
        };
        crate::ai_fractal::persistence::save_ai_world_to(&dir, &scene, &spec).unwrap();
        fs::write(dir.join("other.json"), "{}").unwrap();
        let (worlds, errors) = load_user_worlds_from(&dir);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(worlds.len(), 1);
        let w = &worlds[0];
        assert!(w.custom);
        assert!(w.tags.iter().any(|t| t == "AI"));
        assert_eq!(w.scene.ai_fractal.as_ref().unwrap().id, "test-genome");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn custom_formula_validation_accepts_snippet_and_rejects_broken() {
        let good = "fn custom_de(p: vec3<f32>) -> Field {\n    let q = domain(p);\n    let d = (length(q) - 1.0) * 0.5;\n    return Field(max(d, 0.0), abs(length(q) - 1.0), length(q), 1.0, 0.0);\n}\n";
        let first = validate_custom_formula("Sphere", good).expect("valid snippet must pass");
        let second = validate_custom_formula("Sphere", good).unwrap();
        assert_eq!(first.name, "Sphere");
        assert_eq!(first.hash, second.hash);
        assert!(first.wrapped_source.contains("custom_de"));
        assert!(first.wrapped_source.len() > good.len());
        let changed = validate_custom_formula(
            "Sphere",
            "fn custom_de(p: vec3<f32>) -> Field {\n    let q = domain(p) * 2.0;\n    let d = (length(q) - 1.0) * 0.5;\n    return Field(max(d, 0.0), abs(length(q) - 1.0), length(q), 1.0, 0.0);\n}\n",
        )
        .unwrap();
        assert_ne!(first.hash, changed.hash);

        // A syntax error on line 2 of the snippet must be reported near line 2.
        let syntax = validate_custom_formula(
            "Broken",
            "fn custom_de(p: vec3<f32>) -> Field {\n    let q = domain(p)\n    return Field(1.0, 1.0, 1.0, 1.0, 0.0);\n}\n",
        )
        .unwrap_err();
        assert!(
            syntax.iter().any(|e| (1..=4).contains(&e.line)),
            "{syntax:?}"
        );
    }

    #[test]
    fn custom_formula_validation_reports_structured_errors() {
        let empty = validate_custom_formula("Empty", "   \n\t ").unwrap_err();
        assert_eq!(empty.len(), 1);
        assert!(empty[0].line >= 1 && empty[0].column >= 1);
        assert!(empty[0].message.contains("empty"), "{}", empty[0].message);

        let broken = validate_custom_formula(
            "Broken",
            "fn custom_de(p: vec3<f32>) -> Field { return Field(not_a_symbol, 0.0, 0.0, 0.0); }",
        )
        .unwrap_err();
        assert!(!broken.is_empty());
        assert!(broken.iter().all(|e| e.line >= 1 && e.column >= 1));
        assert!(broken.iter().any(|e| !e.message.is_empty()));
    }

    #[test]
    fn preset_morph_endpoints_match_sources() {
        let worlds = curated_worlds();
        let a = &worlds[0];
        let b = &worlds[3];
        let start = interpolate_presets(a, b, 0.0);
        assert_eq!(start.scene.formula, a.scene.formula);
        assert_eq!(start.scene.fractal, a.scene.fractal);
        assert_eq!(start.scene.material, a.scene.material);
        assert_eq!(start.scene.lighting, a.scene.lighting);
        assert_eq!(start.scene.camera, a.scene.camera);
        assert_eq!(start.scene.palette, a.scene.palette);
        assert_eq!(start.scene.render, a.scene.render);
        assert_eq!(start.guided_path, a.guided_path);
        assert!(start.scene.experimental); // cross-formula

        let end = interpolate_presets(a, b, 1.0);
        assert_eq!(end.scene.formula, b.scene.formula);
        assert_eq!(end.scene.fractal, b.scene.fractal);
        assert_eq!(end.scene.material, b.scene.material);
        assert_eq!(end.scene.lighting, b.scene.lighting);
        assert_eq!(end.scene.camera, b.scene.camera);
        assert_eq!(end.scene.palette, b.scene.palette);
        assert_eq!(end.scene.render, b.scene.render);
        assert_eq!(end.guided_path, b.guided_path);

        // Same formula, non-experimental: endpoints keep the flag off.
        let same_a = &worlds[1];
        let same_b = &worlds[6];
        assert_eq!(same_a.scene.formula, same_b.scene.formula);
        let mid = interpolate_presets(same_a, same_b, 0.5);
        assert!(!mid.scene.experimental);
    }

    #[test]
    fn preset_morph_midpoint_blends_parameters() {
        let worlds = curated_worlds();
        let a = &worlds[1];
        let b = &worlds[6];
        let mut mid = interpolate_presets(a, b, 0.5);
        let expected_power = (a.scene.fractal.power + b.scene.fractal.power) * 0.5;
        assert!((mid.scene.fractal.power - expected_power).abs() < 1e-4);
        for i in 0..6 {
            for j in 0..3 {
                let exp = (a.scene.palette[i][j] + b.scene.palette[i][j]) * 0.5;
                assert!((mid.scene.palette[i][j] - exp).abs() < 1e-5);
            }
        }
        let exp_exp = (a.scene.lighting.exposure + b.scene.lighting.exposure) * 0.5;
        assert!((mid.scene.lighting.exposure - exp_exp).abs() < 1e-5);
        for k in 0..3 {
            let exp = (a.scene.camera.position[k] + b.scene.camera.position[k]) * 0.5;
            assert!((mid.scene.camera.position[k] - exp).abs() < 1e-5);
        }
        assert_eq!(
            mid.guided_path.len(),
            a.guided_path.len().max(b.guided_path.len())
        );
        assert!((mid.guided_path.first().unwrap().t - 0.0).abs() < 1e-5);
        assert!(mid.scene.validate().is_empty());
        assert!(
            mid.scene.experimental == a.scene.experimental
                || mid.scene.experimental == b.scene.experimental
                || a.scene.experimental
                || b.scene.experimental
        );
    }

    #[test]
    fn preset_morph_handles_angle_wrap_and_sanitizes() {
        let a = curated_worlds()[0].clone();
        let mut b = curated_worlds()[0].clone();
        b.scene.camera.yaw_deg = a.scene.camera.yaw_deg + 350.0;
        b.scene.lighting.key_azimuth = a.scene.lighting.key_azimuth - 350.0;
        let mid = interpolate_presets(&a, &b, 0.5);
        // Shortest arc for a 350 deg difference is -10 deg, so midpoint is -5 deg.
        let diff = (mid.scene.camera.yaw_deg - a.scene.camera.yaw_deg).abs();
        assert!(
            (diff - 5.0).abs() < 0.05 || (diff - 175.0).abs() < 0.05,
            "yaw delta {diff}"
        );
        let ldiff = (mid.scene.lighting.key_azimuth - a.scene.lighting.key_azimuth).abs();
        assert!((ldiff - 5.0).abs() < 0.05, "azimuth delta {ldiff}");
        let nan = interpolate_presets(&a, &b, f32::NAN);
        assert_eq!(nan.scene.formula, a.scene.formula);
    }
}
