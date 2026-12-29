//! Fractal formulas, parameters, color mode and material contracts.

use super::document::clamp_finite;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Formula identifiers (must match the `formula_id` mapping in src/shaders/)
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
            FormulaId::Mandelbulb => {
                "Spherical power-8 escape-time fractal with a distance estimator."
            }
            FormulaId::Mandelbox => {
                "Box and sphere folds with affine scaling. Produces architectural boxes."
            }
            FormulaId::MengerSponge => {
                "Recursive cube drilling. Endless square arches and columns."
            }
            FormulaId::Sierpinski => "Tetrahedral reflections folded toward four corner points.",
            FormulaId::Kifs => {
                "Kaleidoscopic folding with a rotation twist. Strong arch and grid motifs."
            }
            FormulaId::Julia3D => {
                "Mandelbulb iteration with a free constant. Offset shapes the form."
            }
            FormulaId::Apollonian => {
                "Sphere inversions packed by modular folding. Dense bead-like detail."
            }
            FormulaId::Hybrid => {
                "Smooth union of Mandelbulb and Mandelbox. Blend controls the mix."
            }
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
            FormulaId::Mandelbox => {
                "scale 1.3–3.5 · fold 0.5–1.5 · min radius 0.2–0.9 · iterations 4–24"
            }
            FormulaId::MengerSponge => {
                "domain scale 0.6–2.0 · iterations 2–10 (higher is very slow)"
            }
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
        self.zoom_2d = clamp_finite(self.zoom_2d, -2.0, 32.0, 0.0);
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
            FormulaId::Newton2D
            | FormulaId::Mandelbrot2D
            | FormulaId::Julia2D
            | FormulaId::BurningShip2D => {}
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
