//! Shared data contracts for FRACTAL ODYSSEY.
//!
//! Everything that can be saved, exported, blended, animated or sent to the GPU
//! is defined here. All numeric fields are validated and clamped by
//! [`ScenePreset::validate`] before they reach a shader.

use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

pub const SCENE_SCHEMA_VERSION: u32 = 1;
pub const PROJECT_SCHEMA_VERSION: u32 = 1;

// ---------------------------------------------------------------------------
// Formula identifiers (must match the `formula_id` switch in shader.wgsl)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormulaId {
    #[default]
    Mandelbulb,
    Mandelbox,
    MengerSponge,
    Sierpinski,
    Kifs,
    Julia3D,
    Apollonian,
    Hybrid,
    Organic,
    Mandelbrot2D,
    Julia2D,
    BurningShip2D,
    Newton2D,
}

impl FormulaId {
    pub const ALL_3D: [FormulaId; 9] = [
        FormulaId::Mandelbulb,
        FormulaId::Mandelbox,
        FormulaId::MengerSponge,
        FormulaId::Sierpinski,
        FormulaId::Kifs,
        FormulaId::Julia3D,
        FormulaId::Apollonian,
        FormulaId::Hybrid,
        FormulaId::Organic,
    ];
    pub const ALL_2D: [FormulaId; 4] = [
        FormulaId::Mandelbrot2D,
        FormulaId::Julia2D,
        FormulaId::BurningShip2D,
        FormulaId::Newton2D,
    ];

    pub fn gpu_id(self) -> u32 {
        match self {
            FormulaId::Mandelbulb => 0,
            FormulaId::Mandelbox => 1,
            FormulaId::MengerSponge => 2,
            FormulaId::Sierpinski => 3,
            FormulaId::Kifs => 4,
            FormulaId::Julia3D => 5,
            FormulaId::Apollonian => 6,
            FormulaId::Hybrid => 7,
            FormulaId::Organic => 8,
            FormulaId::Mandelbrot2D => 9,
            FormulaId::Julia2D => 10,
            FormulaId::BurningShip2D => 11,
            FormulaId::Newton2D => 12,
        }
    }

    pub fn is_2d(self) -> bool {
        self.gpu_id() >= 9
    }

    pub fn name(self) -> &'static str {
        match self {
            FormulaId::Mandelbulb => "Mandelbulb",
            FormulaId::Mandelbox => "Mandelbox",
            FormulaId::MengerSponge => "Menger Sponge",
            FormulaId::Sierpinski => "Sierpinski Tetrahedron",
            FormulaId::Kifs => "KIFS Kaleidoscope",
            FormulaId::Julia3D => "3D Julia",
            FormulaId::Apollonian => "Apollonian",
            FormulaId::Hybrid => "Hybrid Bulb + Box",
            FormulaId::Organic => "Organic Spiral",
            FormulaId::Mandelbrot2D => "Mandelbrot",
            FormulaId::Julia2D => "Julia",
            FormulaId::BurningShip2D => "Burning Ship",
            FormulaId::Newton2D => "Newton",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            FormulaId::Mandelbulb => "Spherical power-8 escape-time fractal with a distance estimator.",
            FormulaId::Mandelbox => "Box and sphere folds with affine scaling. Produces architectural boxes.",
            FormulaId::MengerSponge => "Recursive cube drilling. Endless square arches and columns.",
            FormulaId::Sierpinski => "Tetrahedral reflections folded toward four corner points.",
            FormulaId::Kifs => "Kaleidoscopic folding with a rotation twist. Strong arch and grid motifs.",
            FormulaId::Julia3D => "Mandelbulb iteration with a free constant. Offset shapes the form.",
            FormulaId::Apollonian => "Sphere inversions packed by modular folding. Dense bead-like detail.",
            FormulaId::Hybrid => "Smooth union of Mandelbulb and Mandelbox. Blend controls the mix.",
            FormulaId::Organic => "Inversion and rotation folds. Shell-like, coral-like growth.",
            FormulaId::Mandelbrot2D => "The classic complex quadratic escape-time set.",
            FormulaId::Julia2D => "Complex quadratic with a variable constant. Offset XY sets it.",
            FormulaId::BurningShip2D => "Absolute-value folds with a quadratic iteration.",
            FormulaId::Newton2D => "Newton iteration for z^3 = 1. Color shows the root basins.",
        }
    }

    pub fn limits(self) -> &'static str {
        match self {
            FormulaId::Mandelbulb => "power 2–16 · domain scale 0.6–2.5 · iterations 4–32",
            FormulaId::Mandelbox => "scale 1.3–3.5 · fold 0.5–1.5 · min radius 0.2–0.9 · iterations 4–24",
            FormulaId::MengerSponge => "domain scale 0.6–2.0 · iterations 2–10 (higher is very slow)",
            FormulaId::Sierpinski => "domain scale 0.6–2.0 · iterations 3–14",
            FormulaId::Kifs => "fold 1.5–3.0 · domain scale 0.6–2.0 · twist -2–2 · iterations 3–16",
            FormulaId::Julia3D => "power 2–16 · offset xyz -1.6–1.6 · iterations 4–32",
            FormulaId::Apollonian => "fold (inversion scale) 0.8–1.5 · iterations 4–12",
            FormulaId::Hybrid => "scale 1.5–3.0 · power 2–12 · blend 0–1 · iterations 3–14",
            FormulaId::Organic => "fold 1.8–3.0 · twist -2–2 · iterations 4–16",
            FormulaId::Mandelbrot2D => "iterations 32–512 · zoom 2^x, x -2–16 (f32 detail limit)",
            FormulaId::Julia2D => "iterations 32–512 · offset xy -1.5–1.5 · zoom 2^x, x -2–16",
            FormulaId::BurningShip2D => "iterations 32–512 · zoom 2^x, x -2–16",
            FormulaId::Newton2D => "iterations 8–128 · zoom 2^x, x -2–16",
        }
    }
}

// ---------------------------------------------------------------------------
// Camera
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CameraPose {
    /// World position. In the 2D gallery, XY is the complex-plane center.
    pub position: [f32; 3],
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub roll_deg: f32,
    pub fov_deg: f32,
    /// Distance used by depth of field when aperture > 0.
    pub focus_distance: f32,
}

impl Default for CameraPose {
    fn default() -> Self {
        Self {
            position: [0.0, 0.4, 4.2],
            yaw_deg: 0.0,
            pitch_deg: -4.0,
            roll_deg: 0.0,
            fov_deg: 62.0,
            focus_distance: 4.0,
        }
    }
}

impl CameraPose {
    pub fn sanitize(&mut self) {
        for v in &mut self.position {
            if !v.is_finite() {
                *v = 0.0;
            }
            *v = v.clamp(-1.0e5, 1.0e5);
        }
        self.yaw_deg = if self.yaw_deg.is_finite() { self.yaw_deg } else { 0.0 };
        self.pitch_deg = if self.pitch_deg.is_finite() { self.pitch_deg.clamp(-89.0, 89.0) } else { 0.0 };
        self.roll_deg = if self.roll_deg.is_finite() { self.roll_deg.clamp(-180.0, 180.0) } else { 0.0 };
        self.fov_deg = if self.fov_deg.is_finite() { self.fov_deg.clamp(20.0, 110.0) } else { 62.0 };
        self.focus_distance = if self.focus_distance.is_finite() { self.focus_distance.clamp(0.05, 100.0) } else { 4.0 };
    }
}

// ---------------------------------------------------------------------------
// Fractal parameters
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FractalParams {
    /// Spherical power (Mandelbulb / Julia / Hybrid) or secondary shape power.
    pub power: f32,
    /// Domain scale for escape-time and folding formulas, or box scale for Mandelbox.
    pub scale: f32,
    /// Box fold limit / sphere radius / KIFS fold factor, depending on the formula.
    pub fold: f32,
    /// Escape radius (or radius-squared threshold for Mandelbox).
    pub bailout: f32,
    /// Julia constant or per-formula offset.
    pub offset: [f32; 3],
    /// Euler rotation of the domain in degrees: [x, y, z].
    pub rotation: [f32; 3],
    pub twist: f32,
    /// Rotational symmetry order. 0 or 1 disables it.
    pub symmetry: u32,
    /// Domain repetition period. 0 disables it. Non-zero values can create infinite lattices.
    pub repeat: f32,
    /// Blend weight for Hybrid (0 = bulb, 1 = box).
    pub blend: f32,
    pub iterations: u32,
    /// Base-2 logarithm of the 2D gallery zoom.
    pub zoom_2d: f32,
    /// Multiplier on the distance estimate. Values below 1 are more conservative.
    pub de_scale: f32,
}

impl Default for FractalParams {
    fn default() -> Self {
        Self {
            power: 8.0,
            scale: 1.0,
            fold: 1.0,
            bailout: 4.0,
            offset: [0.0; 3],
            rotation: [0.0; 3],
            twist: 0.0,
            symmetry: 0,
            repeat: 0.0,
            blend: 0.5,
            iterations: 12,
            zoom_2d: 0.0,
            de_scale: 1.0,
        }
    }
}

impl FractalParams {
    pub fn validate(&mut self, formula: FormulaId) {
        self.power = clamp_finite(self.power, 2.0, 16.0, 8.0);
        self.scale = clamp_finite(self.scale, 0.5, 4.0, 1.0);
        self.fold = clamp_finite(self.fold, 0.05, 3.0, 1.0);
        self.bailout = clamp_finite(self.bailout, 1.5, 64.0, 4.0);
        for v in &mut self.offset {
            *v = clamp_finite(*v, -2.0, 2.0, 0.0);
        }
        for v in &mut self.rotation {
            *v = clamp_finite(*v, -180.0, 180.0, 0.0);
        }
        self.twist = clamp_finite(self.twist, -2.0, 2.0, 0.0);
        self.symmetry = self.symmetry.min(12);
        self.repeat = clamp_finite(self.repeat, -6.0, 6.0, 0.0);
        if self.repeat.abs() < 0.05 {
            self.repeat = 0.0;
        }
        self.blend = clamp_finite(self.blend, 0.0, 1.0, 0.5);
        self.zoom_2d = clamp_finite(self.zoom_2d, -2.0, 16.0, 0.0);
        self.de_scale = clamp_finite(self.de_scale, 0.3, 2.5, 1.0);

        let max_iter = if formula.is_2d() { 512 } else { 32 };
        let min_iter = if formula.is_2d() { 8 } else { 2 };
        self.iterations = self.iterations.clamp(min_iter, max_iter);

        match formula {
            FormulaId::Mandelbox => {
                self.scale = clamp_finite(self.scale, 1.3, 3.5, 2.0);
                self.fold = clamp_finite(self.fold, 0.5, 1.5, 1.0);
                self.iterations = self.iterations.min(24);
            }
            FormulaId::MengerSponge => {
                self.scale = clamp_finite(self.scale, 0.6, 2.0, 1.0);
                self.iterations = self.iterations.clamp(2, 10);
            }
            FormulaId::Sierpinski => {
                self.scale = clamp_finite(self.scale, 0.6, 2.0, 1.0);
                self.iterations = self.iterations.clamp(3, 14);
            }
            FormulaId::Kifs => {
                self.fold = clamp_finite(self.fold, 1.5, 3.0, 2.0);
                self.scale = clamp_finite(self.scale, 0.6, 2.0, 1.0);
                self.iterations = self.iterations.clamp(3, 16);
            }
            FormulaId::Apollonian => {
                self.fold = clamp_finite(self.fold, 0.8, 1.5, 1.2);
                self.iterations = self.iterations.clamp(4, 12);
            }
            FormulaId::Hybrid => {
                self.scale = clamp_finite(self.scale, 1.5, 3.0, 2.0);
                self.power = clamp_finite(self.power, 2.0, 12.0, 8.0);
                self.iterations = self.iterations.clamp(3, 14);
            }
            FormulaId::Organic => {
                self.fold = clamp_finite(self.fold, 1.8, 3.0, 2.6);
                self.iterations = self.iterations.clamp(4, 16);
            }
            FormulaId::Newton2D | FormulaId::Mandelbrot2D | FormulaId::Julia2D | FormulaId::BurningShip2D => {}
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Material, palette, lighting
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorMode {
    Iterations,
    #[default]
    OrbitTrap,
    Depth,
    Position,
    Bands,
}

impl ColorMode {
    pub const ALL: [ColorMode; 5] = [
        ColorMode::Iterations,
        ColorMode::OrbitTrap,
        ColorMode::Depth,
        ColorMode::Position,
        ColorMode::Bands,
    ];
    pub fn name(self) -> &'static str {
        match self {
            ColorMode::Iterations => "Iteration bands",
            ColorMode::OrbitTrap => "Orbit trap",
            ColorMode::Depth => "Depth",
            ColorMode::Position => "Position",
            ColorMode::Bands => "Recursive bands",
        }
    }
    pub fn gpu_id(self) -> u32 {
        match self {
            ColorMode::Iterations => 0,
            ColorMode::OrbitTrap => 1,
            ColorMode::Depth => 2,
            ColorMode::Position => 3,
            ColorMode::Bands => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfacePattern {
    #[default]
    None,
    Veins,
    Brushed,
    Ceramic,
}

impl SurfacePattern {
    pub const ALL: [SurfacePattern; 4] = [
        SurfacePattern::None,
        SurfacePattern::Veins,
        SurfacePattern::Brushed,
        SurfacePattern::Ceramic,
    ];
    pub fn name(self) -> &'static str {
        match self {
            SurfacePattern::None => "None",
            SurfacePattern::Veins => "Triplanar veins",
            SurfacePattern::Brushed => "Brushed metal",
            SurfacePattern::Ceramic => "Ceramic speckle",
        }
    }
    pub fn gpu_id(self) -> u32 {
        match self {
            SurfacePattern::None => 0,
            SurfacePattern::Veins => 1,
            SurfacePattern::Brushed => 2,
            SurfacePattern::Ceramic => 3,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Material {
    /// Base tint multiplied with palette color.
    pub albedo: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    /// 0–1 strength of Fresnel environment reflection and optional traced reflection.
    pub reflectance: f32,
    /// Glass-like tint weight for thin transparent-looking highlights (not true refraction).
    pub glass: f32,
    pub emission: [f32; 3],
    pub emission_strength: f32,
    pub iridescence: f32,
    pub color_mode: ColorMode,
    pub pattern: SurfacePattern,
    pub pattern_strength: f32,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            albedo: [0.9, 0.86, 0.8],
            metallic: 0.25,
            roughness: 0.32,
            reflectance: 0.55,
            glass: 0.0,
            emission: [1.0, 0.55, 0.2],
            emission_strength: 0.0,
            iridescence: 0.0,
            color_mode: ColorMode::OrbitTrap,
            pattern: SurfacePattern::Veins,
            pattern_strength: 0.2,
        }
    }
}

impl Material {
    pub fn validate(&mut self) {
        for v in &mut self.albedo {
            *v = clamp_finite(*v, 0.0, 2.0, 0.9);
        }
        for v in &mut self.emission {
            *v = clamp_finite(*v, 0.0, 2.0, 0.5);
        }
        self.metallic = clamp_finite(self.metallic, 0.0, 1.0, 0.0);
        self.roughness = clamp_finite(self.roughness, 0.04, 1.0, 0.35);
        self.reflectance = clamp_finite(self.reflectance, 0.0, 1.0, 0.5);
        self.glass = clamp_finite(self.glass, 0.0, 1.0, 0.0);
        self.emission_strength = clamp_finite(self.emission_strength, 0.0, 8.0, 0.0);
        self.iridescence = clamp_finite(self.iridescence, 0.0, 1.0, 0.0);
        self.pattern_strength = clamp_finite(self.pattern_strength, 0.0, 1.0, 0.2);
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lighting {
    pub key_azimuth: f32,
    pub key_elevation: f32,
    pub key_intensity: f32,
    pub key_color: [f32; 3],
    pub fill_azimuth: f32,
    pub fill_elevation: f32,
    pub fill_intensity: f32,
    pub fill_color: [f32; 3],
    pub rim_azimuth: f32,
    pub rim_elevation: f32,
    pub rim_intensity: f32,
    pub rim_color: [f32; 3],
    pub point_pos: [f32; 3],
    pub point_color: [f32; 3],
    pub point_intensity: f32,
    pub point_radius: f32,
    pub ambient_color: [f32; 3],
    pub ambient_intensity: f32,
    pub fog_color: [f32; 3],
    pub fog_density: f32,
    /// Height above which fog starts to thin.
    pub fog_height: f32,
    pub fog_falloff: f32,
    pub volumetric_strength: f32,
    pub exposure: f32,
    pub saturation: f32,
    pub contrast: f32,
    pub vignette: f32,
    pub ao_strength: f32,
    pub shadow_softness: f32,
    pub bloom_threshold: f32,
    pub bloom_strength: f32,
    pub reflection_strength: f32,
    pub film_grain: f32,
    /// Upper limit for very bright emissive/bloom energy. Lower values reduce flashes.
    pub flash_limit: f32,
}

impl Default for Lighting {
    fn default() -> Self {
        Self {
            key_azimuth: 42.0,
            key_elevation: 34.0,
            key_intensity: 3.2,
            key_color: [1.0, 0.87, 0.7],
            fill_azimuth: -115.0,
            fill_elevation: 12.0,
            fill_intensity: 0.75,
            fill_color: [0.42, 0.55, 0.9],
            rim_azimuth: 170.0,
            rim_elevation: 28.0,
            rim_intensity: 1.0,
            rim_color: [0.7, 0.8, 1.0],
            point_pos: [0.0, 0.0, 0.0],
            point_color: [1.0, 0.45, 0.2],
            point_intensity: 0.0,
            point_radius: 2.0,
            ambient_color: [0.3, 0.36, 0.5],
            ambient_intensity: 0.35,
            fog_color: [0.03, 0.04, 0.075],
            fog_density: 0.035,
            fog_height: -1.2,
            fog_falloff: 0.35,
            volumetric_strength: 0.8,
            exposure: 1.1,
            saturation: 1.08,
            contrast: 1.04,
            vignette: 0.28,
            ao_strength: 0.85,
            shadow_softness: 6.0,
            bloom_threshold: 0.85,
            bloom_strength: 0.32,
            reflection_strength: 1.0,
            film_grain: 0.02,
            flash_limit: 8.0,
        }
    }
}

impl Lighting {
    pub fn validate(&mut self) {
        self.key_azimuth = wrap_deg(self.key_azimuth, 0.0);
        self.fill_azimuth = wrap_deg(self.fill_azimuth, 0.0);
        self.rim_azimuth = wrap_deg(self.rim_azimuth, 0.0);
        self.key_elevation = clamp_finite(self.key_elevation, -89.0, 89.0, 34.0);
        self.fill_elevation = clamp_finite(self.fill_elevation, -89.0, 89.0, 12.0);
        self.rim_elevation = clamp_finite(self.rim_elevation, -89.0, 89.0, 28.0);
        self.key_intensity = clamp_finite(self.key_intensity, 0.0, 12.0, 3.0);
        self.fill_intensity = clamp_finite(self.fill_intensity, 0.0, 8.0, 0.7);
        self.rim_intensity = clamp_finite(self.rim_intensity, 0.0, 8.0, 1.0);
        self.point_intensity = clamp_finite(self.point_intensity, 0.0, 40.0, 0.0);
        self.point_radius = clamp_finite(self.point_radius, 0.1, 12.0, 2.0);
        self.ambient_intensity = clamp_finite(self.ambient_intensity, 0.0, 4.0, 0.35);
        self.fog_density = clamp_finite(self.fog_density, 0.0, 1.0, 0.035);
        self.fog_height = clamp_finite(self.fog_height, -10.0, 10.0, -1.0);
        self.fog_falloff = clamp_finite(self.fog_falloff, 0.0, 4.0, 0.35);
        self.volumetric_strength = clamp_finite(self.volumetric_strength, 0.0, 4.0, 0.8);
        self.exposure = clamp_finite(self.exposure, 0.1, 5.0, 1.1);
        self.saturation = clamp_finite(self.saturation, 0.0, 2.0, 1.0);
        self.contrast = clamp_finite(self.contrast, 0.5, 2.0, 1.0);
        self.vignette = clamp_finite(self.vignette, 0.0, 1.0, 0.25);
        self.ao_strength = clamp_finite(self.ao_strength, 0.0, 1.5, 0.85);
        self.shadow_softness = clamp_finite(self.shadow_softness, 0.5, 30.0, 6.0);
        self.bloom_threshold = clamp_finite(self.bloom_threshold, 0.0, 4.0, 0.85);
        self.bloom_strength = clamp_finite(self.bloom_strength, 0.0, 2.0, 0.3);
        self.reflection_strength = clamp_finite(self.reflection_strength, 0.0, 2.0, 1.0);
        self.film_grain = clamp_finite(self.film_grain, 0.0, 0.2, 0.02);
        self.flash_limit = clamp_finite(self.flash_limit, 0.5, 30.0, 8.0);
        for c in [
            &mut self.key_color,
            &mut self.fill_color,
            &mut self.rim_color,
            &mut self.point_color,
            &mut self.ambient_color,
            &mut self.fog_color,
        ] {
            for v in c.iter_mut() {
                *v = clamp_finite(*v, 0.0, 2.0, 1.0);
            }
        }
        for v in &mut self.point_pos {
            *v = clamp_finite(*v, -50.0, 50.0, 0.0);
        }
    }
}

// ---------------------------------------------------------------------------
// Render settings and quality presets
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RenderSettings {
    pub max_steps: u32,
    pub epsilon: f32,
    pub step_factor: f32,
    pub live_samples: u32,
    pub fog_steps: u32,
    pub shadow_steps: u32,
    pub ao_steps: u32,
    pub reflect_steps: u32,
    pub ambient_occlusion: bool,
    pub soft_shadows: bool,
    pub volumetric_fog: bool,
    pub reflections: bool,
    pub bloom: bool,
    /// 0 disables depth of field. Larger values blur more.
    pub dof_aperture: f32,
    pub render_scale: f32,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            max_steps: 110,
            epsilon: 0.0007,
            step_factor: 0.82,
            live_samples: 12,
            fog_steps: 10,
            shadow_steps: 12,
            ao_steps: 4,
            reflect_steps: 36,
            ambient_occlusion: true,
            soft_shadows: true,
            volumetric_fog: true,
            reflections: false,
            bloom: true,
            dof_aperture: 0.0,
            render_scale: 0.8,
        }
    }
}

impl RenderSettings {
    pub fn validate(&mut self) {
        self.max_steps = self.max_steps.clamp(24, 400);
        self.epsilon = clamp_finite(self.epsilon, 0.00008, 0.01, 0.0007);
        self.step_factor = clamp_finite(self.step_factor, 0.35, 1.0, 0.82);
        self.live_samples = self.live_samples.clamp(1, 128);
        self.fog_steps = self.fog_steps.min(48);
        self.shadow_steps = self.shadow_steps.clamp(4, 64);
        self.ao_steps = self.ao_steps.clamp(2, 12);
        self.reflect_steps = self.reflect_steps.clamp(8, 128);
        self.dof_aperture = clamp_finite(self.dof_aperture, 0.0, 8.0, 0.0);
        self.render_scale = clamp_finite(self.render_scale, 0.35, 1.0, 0.8);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualityPreset {
    Eco,
    #[default]
    Balanced,
    Ultra,
    Cinematic,
}

impl QualityPreset {
    pub const ALL: [QualityPreset; 4] = [
        QualityPreset::Eco,
        QualityPreset::Balanced,
        QualityPreset::Ultra,
        QualityPreset::Cinematic,
    ];
    pub fn name(self) -> &'static str {
        match self {
            QualityPreset::Eco => "Eco",
            QualityPreset::Balanced => "Balanced",
            QualityPreset::Ultra => "Ultra",
            QualityPreset::Cinematic => "Cinematic",
        }
    }
    pub fn profile(self) -> QualityProfile {
        match self {
            QualityPreset::Eco => QualityProfile {
                live_scale: 0.55,
                idle_scale: 0.82,
                samples: 4,
                iter_scale: 0.7,
                iter_cap: 8,
                max_steps: 72,
                epsilon_mul: 1.6,
                step_factor: 0.9,
                fog_steps: 6,
                shadow_steps: 8,
                ao_steps: 3,
                reflect_steps: 24,
                reflections: false,
                ao: true,
                shadows: false,
                fog: true,
                bloom: true,
            },
            QualityPreset::Balanced => QualityProfile {
                live_scale: 0.78,
                idle_scale: 1.0,
                samples: 12,
                iter_scale: 1.0,
                iter_cap: 12,
                max_steps: 110,
                epsilon_mul: 1.0,
                step_factor: 0.82,
                fog_steps: 10,
                shadow_steps: 12,
                ao_steps: 4,
                reflect_steps: 36,
                reflections: false,
                ao: true,
                shadows: true,
                fog: true,
                bloom: true,
            },
            QualityPreset::Ultra => QualityProfile {
                live_scale: 0.9,
                idle_scale: 1.0,
                samples: 32,
                iter_scale: 1.15,
                iter_cap: 16,
                max_steps: 150,
                epsilon_mul: 0.75,
                step_factor: 0.8,
                fog_steps: 16,
                shadow_steps: 20,
                ao_steps: 5,
                reflect_steps: 56,
                reflections: true,
                ao: true,
                shadows: true,
                fog: true,
                bloom: true,
            },
            QualityPreset::Cinematic => QualityProfile {
                live_scale: 1.0,
                idle_scale: 1.0,
                samples: 96,
                iter_scale: 1.3,
                iter_cap: 20,
                max_steps: 200,
                epsilon_mul: 0.55,
                step_factor: 0.72,
                fog_steps: 24,
                shadow_steps: 28,
                ao_steps: 6,
                reflect_steps: 80,
                reflections: true,
                ao: true,
                shadows: true,
                fog: true,
                bloom: true,
            },
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            QualityPreset::Eco => "Low resolution and step budgets for integrated GPUs.",
            QualityPreset::Balanced => "Smooth 1080p navigation with progressive refinement while idle.",
            QualityPreset::Ultra => "Full resolution, one traced reflection bounce and deeper budgets.",
            QualityPreset::Cinematic => "Highest budgets and up to 96 progressive samples while idle.",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct QualityProfile {
    pub live_scale: f32,
    pub idle_scale: f32,
    pub samples: u32,
    pub iter_scale: f32,
    pub iter_cap: u32,
    pub max_steps: u32,
    pub epsilon_mul: f32,
    pub step_factor: f32,
    pub fog_steps: u32,
    pub shadow_steps: u32,
    pub ao_steps: u32,
    pub reflect_steps: u32,
    pub reflections: bool,
    pub ao: bool,
    pub shadows: bool,
    pub fog: bool,
    pub bloom: bool,
}

// ---------------------------------------------------------------------------
// Scene animation and interpolation
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SceneAnimation {
    pub auto_animate: bool,
    pub fold_amp: f32,
    pub power_amp: f32,
    /// Degrees per second.
    pub rotation_speed: f32,
    /// Subtle emission pulse, in 0–1 units.
    pub pulse_amp: f32,
    /// Palette rotations per second.
    pub palette_speed: f32,
    pub fog_speed: f32,
}

impl Default for SceneAnimation {
    fn default() -> Self {
        Self {
            auto_animate: false,
            fold_amp: 0.0,
            power_amp: 0.0,
            rotation_speed: 0.0,
            pulse_amp: 0.0,
            palette_speed: 0.0,
            fog_speed: 0.0,
        }
    }
}

impl SceneAnimation {
    pub fn validate(&mut self) {
        self.fold_amp = clamp_finite(self.fold_amp, 0.0, 0.45, 0.0);
        self.power_amp = clamp_finite(self.power_amp, 0.0, 2.0, 0.0);
        self.rotation_speed = clamp_finite(self.rotation_speed, -45.0, 45.0, 0.0);
        self.pulse_amp = clamp_finite(self.pulse_amp, 0.0, 1.0, 0.0);
        self.palette_speed = clamp_finite(self.palette_speed, -1.0, 1.0, 0.0);
        self.fog_speed = clamp_finite(self.fog_speed, -2.0, 2.0, 0.0);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Easing {
    Linear,
    #[default]
    Smooth,
    EaseIn,
    EaseOut,
}

impl Easing {
    pub const ALL: [Easing; 4] = [Easing::Linear, Easing::Smooth, Easing::EaseIn, Easing::EaseOut];
    pub fn name(self) -> &'static str {
        match self {
            Easing::Linear => "Linear",
            Easing::Smooth => "Smooth",
            Easing::EaseIn => "Ease in",
            Easing::EaseOut => "Ease out",
        }
    }
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Easing::Linear => t,
            Easing::Smooth => t * t * (3.0 - 2.0 * t),
            Easing::EaseIn => t * t,
            Easing::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
        }
    }
}

/// A cinematic keyframe. All `*_delta` channels are relative to the scene
/// snapshot that owns the timeline, so neutral (0) leaves the scene unchanged.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CameraKey {
    pub t: f32,
    pub position: [f32; 3],
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub roll_deg: f32,
    pub fov_deg: f32,
    pub focus_distance: f32,
    pub power_delta: f32,
    pub fold_delta: f32,
    pub scale_delta: f32,
    pub fog_delta: f32,
    pub exposure_delta: f32,
    pub palette_delta: f32,
    pub light_azimuth_delta: f32,
    pub easing: Easing,
}

impl Default for CameraKey {
    fn default() -> Self {
        let pose = CameraPose::default();
        Self {
            t: 0.0,
            position: pose.position,
            yaw_deg: pose.yaw_deg,
            pitch_deg: pose.pitch_deg,
            roll_deg: pose.roll_deg,
            fov_deg: pose.fov_deg,
            focus_distance: pose.focus_distance,
            power_delta: 0.0,
            fold_delta: 0.0,
            scale_delta: 0.0,
            fog_delta: 0.0,
            exposure_delta: 0.0,
            palette_delta: 0.0,
            light_azimuth_delta: 0.0,
            easing: Easing::Smooth,
        }
    }
}

impl CameraKey {
    pub fn from_pose(t: f32, pose: &CameraPose) -> Self {
        Self {
            t,
            position: pose.position,
            yaw_deg: pose.yaw_deg,
            pitch_deg: pose.pitch_deg,
            roll_deg: pose.roll_deg,
            fov_deg: pose.fov_deg,
            focus_distance: pose.focus_distance,
            ..Default::default()
        }
    }

    pub fn sanitize(&mut self) {
        if !self.t.is_finite() {
            self.t = 0.0;
        }
        self.t = self.t.max(0.0);
        for v in &mut self.position {
            *v = clamp_finite(*v, -1.0e5, 1.0e5, 0.0);
        }
        self.yaw_deg = clamp_finite(self.yaw_deg, -3600.0, 3600.0, 0.0);
        self.pitch_deg = clamp_finite(self.pitch_deg, -89.0, 89.0, 0.0);
        self.roll_deg = clamp_finite(self.roll_deg, -360.0, 360.0, 0.0);
        self.fov_deg = clamp_finite(self.fov_deg, 20.0, 110.0, 62.0);
        self.focus_distance = clamp_finite(self.focus_distance, 0.05, 100.0, 4.0);
        self.power_delta = clamp_finite(self.power_delta, -10.0, 10.0, 0.0);
        self.fold_delta = clamp_finite(self.fold_delta, -2.0, 2.0, 0.0);
        self.scale_delta = clamp_finite(self.scale_delta, -0.8, 2.0, 0.0);
        self.fog_delta = clamp_finite(self.fog_delta, -0.9, 12.0, 0.0);
        self.exposure_delta = clamp_finite(self.exposure_delta, -2.0, 3.0, 0.0);
        self.palette_delta = clamp_finite(self.palette_delta, -20.0, 20.0, 0.0);
        self.light_azimuth_delta = clamp_finite(self.light_azimuth_delta, -360.0, 360.0, 0.0);
    }

    pub fn to_pose(&self) -> CameraPose {
        CameraPose {
            position: self.position,
            yaw_deg: self.yaw_deg,
            pitch_deg: self.pitch_deg,
            roll_deg: self.roll_deg,
            fov_deg: self.fov_deg,
            focus_distance: self.focus_distance,
        }
    }
}

/// Evaluated timeline state at one instant.
#[derive(Clone, Debug)]
pub struct EvaluatedKey {
    pub pose: CameraPose,
    pub power_delta: f32,
    pub fold_delta: f32,
    pub scale_delta: f32,
    pub fog_delta: f32,
    pub exposure_delta: f32,
    pub palette_delta: f32,
    pub light_azimuth_delta: f32,
}

/// Interpolate a key list at time `time`. Positions use Catmull-Rom; angles and
/// channels use eased Hermite interpolation. Returns `None` for an empty list.
pub fn evaluate_keys(keys: &[CameraKey], time: f32) -> Option<EvaluatedKey> {
    if keys.is_empty() {
        return None;
    }
    if keys.len() == 1 {
        let k = &keys[0];
        return Some(EvaluatedKey {
            pose: k.to_pose(),
            power_delta: k.power_delta,
            fold_delta: k.fold_delta,
            scale_delta: k.scale_delta,
            fog_delta: k.fog_delta,
            exposure_delta: k.exposure_delta,
            palette_delta: k.palette_delta,
            light_azimuth_delta: k.light_azimuth_delta,
        });
    }
    if time <= keys[0].t {
        let k = &keys[0];
        return Some(EvaluatedKey {
            pose: k.to_pose(),
            power_delta: k.power_delta,
            fold_delta: k.fold_delta,
            scale_delta: k.scale_delta,
            fog_delta: k.fog_delta,
            exposure_delta: k.exposure_delta,
            palette_delta: k.palette_delta,
            light_azimuth_delta: k.light_azimuth_delta,
        });
    }
    let last = keys.last().unwrap();
    if time >= last.t {
        return Some(EvaluatedKey {
            pose: last.to_pose(),
            power_delta: last.power_delta,
            fold_delta: last.fold_delta,
            scale_delta: last.scale_delta,
            fog_delta: last.fog_delta,
            exposure_delta: last.exposure_delta,
            palette_delta: last.palette_delta,
            light_azimuth_delta: last.light_azimuth_delta,
        });
    }
    let mut seg = 0usize;
    for i in 0..keys.len() - 1 {
        if time >= keys[i].t && time <= keys[i + 1].t {
            seg = i;
            break;
        }
    }
    let k0 = &keys[seg];
    let k1 = &keys[seg + 1];
    let span = (k1.t - k0.t).max(1.0e-5);
    let u = ((time - k0.t) / span).clamp(0.0, 1.0);
    let s = k0.easing.apply(u);
    let km1 = if seg > 0 { &keys[seg - 1] } else { k0 };
    let k2 = if seg + 2 < keys.len() { &keys[seg + 2] } else { k1 };

    let mut pos = [0.0f32; 3];
    for a in 0..3 {
        let p0 = km1.position[a];
        let p1 = k0.position[a];
        let p2 = k1.position[a];
        let p3 = k2.position[a];
        // Non-uniform Catmull-Rom tangents, then cubic Hermite.
        let m1 = if seg > 0 {
            (p2 - p0) / (k1.t - km1.t).max(1.0e-5) * span
        } else {
            p2 - p1
        };
        let m2 = if seg + 2 < keys.len() {
            (p3 - p1) / (k2.t - k0.t).max(1.0e-5) * span
        } else {
            p2 - p1
        };
        let s2 = s * s;
        let s3 = s2 * s;
        pos[a] = (2.0 * s3 - 3.0 * s2 + 1.0) * p1
            + (s3 - 2.0 * s2 + s) * m1
            + (-2.0 * s3 + 3.0 * s2) * p2
            + (s3 - s2) * m2;
    }
    // Interpolate yaw without taking the long way around.
    let mut dyaw = k1.yaw_deg - k0.yaw_deg;
    while dyaw > 180.0 {
        dyaw -= 360.0;
    }
    while dyaw < -180.0 {
        dyaw += 360.0;
    }
    let lerp = |a: f32, b: f32| a + (b - a) * s;
    Some(EvaluatedKey {
        pose: CameraPose {
            position: pos,
            yaw_deg: k0.yaw_deg + dyaw * s,
            pitch_deg: lerp(k0.pitch_deg, k1.pitch_deg),
            roll_deg: lerp(k0.roll_deg, k1.roll_deg),
            fov_deg: lerp(k0.fov_deg, k1.fov_deg),
            focus_distance: lerp(k0.focus_distance, k1.focus_distance),
        },
        power_delta: lerp(k0.power_delta, k1.power_delta),
        fold_delta: lerp(k0.fold_delta, k1.fold_delta),
        scale_delta: lerp(k0.scale_delta, k1.scale_delta),
        fog_delta: lerp(k0.fog_delta, k1.fog_delta),
        exposure_delta: lerp(k0.exposure_delta, k1.exposure_delta),
        palette_delta: lerp(k0.palette_delta, k1.palette_delta),
        light_azimuth_delta: lerp(k0.light_azimuth_delta, k1.light_azimuth_delta),
    })
}

/// Apply evaluated deltas to a scene snapshot.
pub fn apply_evaluated(scene: &mut ScenePreset, eval: &EvaluatedKey) {
    scene.camera = eval.pose.clone();
    scene.fractal.power = (scene.fractal.power + eval.power_delta).clamp(2.0, 16.0);
    scene.fractal.fold = (scene.fractal.fold + eval.fold_delta).clamp(0.05, 3.0);
    scene.fractal.scale = scene.fractal.scale * (1.0 + eval.scale_delta);
    scene.lighting.fog_density = (scene.lighting.fog_density * (1.0 + eval.fog_delta)).clamp(0.0, 1.0);
    scene.lighting.exposure = (scene.lighting.exposure + eval.exposure_delta).clamp(0.1, 5.0);
    scene.lighting.key_azimuth = wrap_deg(scene.lighting.key_azimuth + eval.light_azimuth_delta, 0.0);
    scene.palette_offset = eval.palette_delta;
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

        let labels: [(&str, bool); 8] = [
            ("fractal parameters", self.fractal != before.fractal),
            ("material", self.material != before.material),
            ("lighting", self.lighting != before.lighting),
            ("camera", self.camera != before.camera),
            ("render settings", self.render != before.render),
            ("animation", self.animation != before.animation),
            ("palette", self.palette != before.palette),
            ("palette offset", self.palette_offset != before.palette_offset),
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
        let lerp3 = |x: [f32; 3], y: [f32; 3]| [lerp(x[0], y[0]), lerp(x[1], y[1]), lerp(x[2], y[2])];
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
        out.fractal.iterations = ((lerp(a.fractal.iterations as f32, b.fractal.iterations as f32)).round() as u32).max(2);
        out.fractal.de_scale = lerp(a.fractal.de_scale, b.fractal.de_scale);
        out.fractal.zoom_2d = lerp(a.fractal.zoom_2d, b.fractal.zoom_2d);
        out.material.albedo = lerp3(a.material.albedo, b.material.albedo);
        out.material.metallic = lerp(a.material.metallic, b.material.metallic);
        out.material.roughness = lerp(a.material.roughness, b.material.roughness);
        out.material.reflectance = lerp(a.material.reflectance, b.material.reflectance);
        out.material.glass = lerp(a.material.glass, b.material.glass);
        out.material.emission = lerp3(a.material.emission, b.material.emission);
        out.material.emission_strength = lerp(a.material.emission_strength, b.material.emission_strength);
        out.material.iridescence = lerp(a.material.iridescence, b.material.iridescence);
        out.material.pattern_strength = lerp(a.material.pattern_strength, b.material.pattern_strength);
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
        out.lighting.ambient_intensity = lerp(a.lighting.ambient_intensity, b.lighting.ambient_intensity);
        out.lighting.fog_color = lerp3(a.lighting.fog_color, b.lighting.fog_color);
        out.lighting.fog_density = lerp(a.lighting.fog_density, b.lighting.fog_density);
        out.lighting.volumetric_strength = lerp(a.lighting.volumetric_strength, b.lighting.volumetric_strength);
        out.lighting.exposure = lerp(a.lighting.exposure, b.lighting.exposure);
        out.lighting.saturation = lerp(a.lighting.saturation, b.lighting.saturation);
        out.lighting.contrast = lerp(a.lighting.contrast, b.lighting.contrast);
        out.lighting.bloom_strength = lerp(a.lighting.bloom_strength, b.lighting.bloom_strength);
        out.camera = a.camera.clone();
        out.id = format!("blend-{}", short_hash(&format!("{}-{}-{}", a.id, b.id, (t * 1000.0) as i32)));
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
        self.guided_path.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
        fixes.extend(self.scene.validate());
        if self.scene.id.is_empty() || self.scene.id == "scene" {
            self.scene.id = self.id.clone();
        }
        fixes
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Journey {
    pub id: String,
    pub name: String,
    pub created_ms: u64,
    pub duration: f32,
    pub scene: ScenePreset,
    pub keys: Vec<CameraKey>,
    pub looped: bool,
}

impl Default for Journey {
    fn default() -> Self {
        Self {
            id: "journey".into(),
            name: "Untitled Journey".into(),
            created_ms: now_ms(),
            duration: 12.0,
            scene: ScenePreset::default(),
            keys: Vec::new(),
            looped: false,
        }
    }
}

impl Journey {
    pub fn validate(&mut self) -> Vec<String> {
        let mut fixes = Vec::new();
        self.id = sanitize_id(&self.id, "journey");
        self.name = sanitize_text(&self.name, 80, "Untitled Journey");
        self.duration = clamp_finite(self.duration, 1.0, 3600.0, 12.0);
        for k in &mut self.keys {
            k.sanitize();
            k.t = k.t.clamp(0.0, self.duration);
        }
        self.keys.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
        fixes.extend(self.scene.validate());
        fixes
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bookmark {
    pub id: String,
    pub world_id: String,
    pub name: String,
    pub created_ms: u64,
    pub pose: CameraPose,
}

impl Default for Bookmark {
    fn default() -> Self {
        Self {
            id: "bookmark".into(),
            world_id: String::new(),
            name: "Saved position".into(),
            created_ms: now_ms(),
            pose: CameraPose::default(),
        }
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
    let value: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("Invalid JSON: {e}"))?;
    let scene_value = if value.get("kind").and_then(|k| k.as_str()) == Some("fractal-odyssey.scene") {
        value.get("scene").cloned().ok_or("Scene file has no 'scene' field.")?
    } else if value.get("scene").is_some() && value.get("kind").is_some() {
        value.get("scene").cloned().unwrap()
    } else {
        value
    };
    let mut scene: ScenePreset =
        serde_json::from_value(scene_value).map_err(|e| format!("Scene does not match the schema: {e}"))?;
    let fixes = scene.validate();
    if !fixes.is_empty() {
        eprintln!("Scene import fixes: {}", fixes.join(" "));
    }
    Ok(scene)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_scene_gets_clamped() {
        let mut s = ScenePreset::default();
        s.fractal.power = f32::NAN;
        s.fractal.offset = [999.0, -999.0, f32::INFINITY];
        s.fractal.iterations = 99_999;
        s.lighting.exposure = -50.0;
        s.palette[0] = [f32::NAN, 100.0, -5.0];
        let fixes = s.validate();
        assert!(!fixes.is_empty());
        assert!(s.fractal.power.is_finite());
        assert!(s.fractal.iterations <= 32);
        assert!(s.lighting.exposure >= 0.1);
        assert!(s.palette[0].iter().all(|v| v.is_finite()));
    }

    #[test]
    fn keyframes_interpolate_endpoints_and_midpoint() {
        let mut a = CameraKey::from_pose(0.0, &CameraPose::default());
        a.easing = Easing::Linear;
        let mut b = a.clone();
        b.t = 10.0;
        b.position = [10.0, 0.4, 4.2];
        let keys = vec![a, b];
        let start = evaluate_keys(&keys, 0.0).unwrap();
        let mid = evaluate_keys(&keys, 5.0).unwrap();
        let end = evaluate_keys(&keys, 99.0).unwrap();
        assert!((start.pose.position[0] - 0.0).abs() < 1e-5);
        assert!((mid.pose.position[0] - 5.0).abs() < 1e-4);
        assert!((end.pose.position[0] - 10.0).abs() < 1e-5);
    }

    #[test]
    fn scene_json_round_trip_keeps_schema() {
        let scene = ScenePreset::default();
        let text = serde_json::to_string(&SceneFile::new(&scene)).unwrap();
        let parsed = parse_scene_json(&text).unwrap();
        assert_eq!(parsed.schema_version, SCENE_SCHEMA_VERSION);
        assert_eq!(parsed.formula, scene.formula);
    }
}
