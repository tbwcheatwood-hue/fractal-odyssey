//! Shared data contracts for the AI Fractal Lab. These types are plain,
//! serializable data used by the generator, GPU packer, sandbox, probe,
//! persistence layer and interface.

use crate::model::{CameraPose, FormulaId, ScenePreset};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::sync::mpsc::Sender;

pub const AI_FRACTAL_SCHEMA_VERSION: u32 = 1;
pub const MAX_FOLD_STEPS: usize = 12;
pub const MAX_DYNAMIC_SLIDERS: usize = 8;
pub const MAX_AI_WGSL_BYTES: usize = 8 * 1024;

fn clamp_finite(v: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v.clamp(min, max)
    } else {
        fallback
    }
}

fn clean_text(text: &str, max_chars: usize, fallback: &str) -> String {
    let trimmed = text.trim();
    let source = if trimmed.is_empty() {
        fallback
    } else {
        trimmed
    };
    source.chars().take(max_chars).collect()
}

fn clean_id(text: &str, fallback: &str) -> String {
    let mut out = String::new();
    for c in text.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if (c == '-' || c == '_' || c == ' ') && !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.len() >= 48 {
            break;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        fallback.to_string()
    } else {
        out
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiFractalMode {
    Genome(FoldStackSpec),
    CustomWgsl(WgslDeSpec),
}

impl Default for AiFractalMode {
    fn default() -> Self {
        Self::Genome(FoldStackSpec::default())
    }
}

impl AiFractalMode {
    pub fn is_2d(&self) -> bool {
        matches!(self, Self::CustomWgsl(spec) if spec.is_2d)
    }
    pub fn max_iter(&self) -> u32 {
        match self {
            Self::Genome(g) => g.max_iter,
            Self::CustomWgsl(w) => w.max_iter,
        }
    }
    pub fn step_fudge(&self) -> f32 {
        match self {
            Self::Genome(g) => g.step_fudge,
            Self::CustomWgsl(w) => w.step_fudge,
        }
    }
    pub fn set_max_iter(&mut self, max_iter: u32) {
        let max_iter = max_iter.clamp(4, 32);
        match self {
            Self::Genome(g) => g.max_iter = max_iter,
            Self::CustomWgsl(w) => w.max_iter = max_iter,
        }
    }
    pub fn set_step_fudge(&mut self, fudge: f32) {
        let fudge = clamp_finite(fudge, 0.3, 1.0, 0.85);
        match self {
            Self::Genome(g) => g.step_fudge = fudge,
            Self::CustomWgsl(w) => w.step_fudge = fudge,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BasePrimitive {
    Sphere,
    Box,
    Octahedron,
    Torus,
    Cross,
}

impl BasePrimitive {
    pub const ALL: [BasePrimitive; 5] = [
        Self::Sphere,
        Self::Box,
        Self::Octahedron,
        Self::Torus,
        Self::Cross,
    ];
    pub fn gpu_code(self) -> u32 {
        match self {
            Self::Sphere => 0,
            Self::Box => 1,
            Self::Octahedron => 2,
            Self::Torus => 3,
            Self::Cross => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FoldOpKind {
    BoxFold,
    SphereFold,
    KaleidoFold,
    OctaFold,
    MengerFold,
    PlaneFold,
    ApollonianFold,
    Rotate,
    Twist,
    ScaleTranslate,
    AbsMirror,
    SinDisplace,
}

impl FoldOpKind {
    pub const ALL: [FoldOpKind; 12] = [
        Self::BoxFold,
        Self::SphereFold,
        Self::KaleidoFold,
        Self::OctaFold,
        Self::MengerFold,
        Self::PlaneFold,
        Self::ApollonianFold,
        Self::Rotate,
        Self::Twist,
        Self::ScaleTranslate,
        Self::AbsMirror,
        Self::SinDisplace,
    ];
    pub fn gpu_code(self) -> u32 {
        // Keep in sync with `src/shaders/ai_genome.wgsl`.
        match self {
            Self::BoxFold => 0,
            Self::SphereFold => 1,
            Self::KaleidoFold => 2,
            Self::OctaFold => 3,
            Self::MengerFold => 4,
            Self::PlaneFold => 5,
            Self::ApollonianFold => 6,
            Self::Rotate => 7,
            Self::Twist => 8,
            Self::ScaleTranslate => 9,
            Self::AbsMirror => 10,
            Self::SinDisplace => 11,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::BoxFold => "Box fold",
            Self::SphereFold => "Sphere fold",
            Self::KaleidoFold => "Kaleido fold",
            Self::OctaFold => "Octa fold",
            Self::MengerFold => "Menger fold",
            Self::PlaneFold => "Plane fold",
            Self::ApollonianFold => "Apollonian fold",
            Self::Rotate => "Rotate",
            Self::Twist => "Twist",
            Self::ScaleTranslate => "Scale + move",
            Self::AbsMirror => "Abs mirror",
            Self::SinDisplace => "Sine displace",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FoldStep {
    pub op: FoldOpKind,
    pub params: [f32; 4],
    pub vec_arg: [f32; 4],
    pub enabled: bool,
}

impl Default for FoldStep {
    fn default() -> Self {
        Self {
            op: FoldOpKind::BoxFold,
            params: [1.0, 1.0, 1.0, 1.0],
            vec_arg: [0.0; 4],
            enabled: true,
        }
    }
}

impl FoldStep {
    pub fn sanitize(&mut self) {
        for i in 0..4 {
            self.params[i] = clamp_finite(self.params[i], -50.0, 50.0, 1.0);
            self.vec_arg[i] = clamp_finite(self.vec_arg[i], -50.0, 50.0, 0.0);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FoldStackSpec {
    pub steps: Vec<FoldStep>,
    pub base_primitive: BasePrimitive,
    pub primitive_params: [f32; 4],
    pub max_iter: u32,
    pub bailout: f32,
    pub step_fudge: f32,
    pub orbit_trap_mode: u32,
}

impl Default for FoldStackSpec {
    fn default() -> Self {
        Self {
            steps: vec![
                FoldStep {
                    op: FoldOpKind::BoxFold,
                    params: [1.0, 1.0, 1.0, 1.0],
                    ..Default::default()
                },
                FoldStep {
                    op: FoldOpKind::SphereFold,
                    params: [0.5, 1.0, 2.0, 0.25],
                    ..Default::default()
                },
                FoldStep {
                    op: FoldOpKind::ScaleTranslate,
                    params: [1.4, 0.0, 0.0, 0.0],
                    ..Default::default()
                },
            ],
            base_primitive: BasePrimitive::Sphere,
            primitive_params: [1.0, 0.35, 0.0, 0.0],
            max_iter: 12,
            bailout: 6.0,
            step_fudge: 0.85,
            orbit_trap_mode: 0,
        }
    }
}

impl FoldStackSpec {
    pub fn sanitize(&mut self) {
        if self.steps.len() > MAX_FOLD_STEPS {
            self.steps.truncate(MAX_FOLD_STEPS);
        }
        for step in &mut self.steps {
            step.sanitize();
        }
        for v in &mut self.primitive_params {
            *v = clamp_finite(*v, -20.0, 20.0, 1.0);
        }
        self.max_iter = self.max_iter.clamp(4, 32);
        self.bailout = clamp_finite(self.bailout, 1.5, 64.0, 6.0);
        self.step_fudge = clamp_finite(self.step_fudge, 0.3, 1.0, 0.85);
        self.orbit_trap_mode = self.orbit_trap_mode.min(3);
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DynamicSliderSpec {
    pub slot: u8,
    pub name: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub value: f32,
}

impl Default for DynamicSliderSpec {
    fn default() -> Self {
        Self {
            slot: 0,
            name: "Slider".into(),
            min: 0.0,
            max: 1.0,
            default: 0.5,
            value: 0.5,
        }
    }
}

impl DynamicSliderSpec {
    pub fn sanitize(&mut self) {
        self.name = clean_text(&self.name, 32, "Slider");
        self.min = clamp_finite(self.min, -100.0, 100.0, 0.0);
        self.max = clamp_finite(self.max, -100.0, 100.0, 1.0);
        if self.max <= self.min {
            self.max = self.min + 1.0;
        }
        self.default = clamp_finite(self.default, self.min, self.max, self.min);
        self.value = clamp_finite(self.value, self.min, self.max, self.default);
        self.slot = self.slot.min((MAX_DYNAMIC_SLIDERS - 1) as u8);
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WgslDeSpec {
    pub wgsl_de: String,
    pub is_2d: bool,
    pub max_iter: u32,
    pub step_fudge: f32,
    pub sliders: Vec<DynamicSliderSpec>,
}

impl Default for WgslDeSpec {
    fn default() -> Self {
        Self {
            wgsl_de: "fn ai_fractal_de(p: vec3<f32>, u: AiParams) -> vec2<f32> {\n    let r = length(p);\n    return vec2<f32>((r - 1.25) * 0.65, clamp(0.5 + p.y * 0.15, 0.0, 1.0));\n}\n".into(),
            is_2d: false,
            max_iter: 16,
            step_fudge: 0.85,
            sliders: Vec::new(),
        }
    }
}

impl WgslDeSpec {
    pub fn sanitize(&mut self) {
        if self.sliders.len() > MAX_DYNAMIC_SLIDERS {
            self.sliders.truncate(MAX_DYNAMIC_SLIDERS);
        }
        let mut seen = [false; MAX_DYNAMIC_SLIDERS];
        let mut kept = Vec::new();
        for mut slider in self.sliders.drain(..) {
            slider.sanitize();
            let slot = slider.slot as usize;
            if !seen[slot] {
                seen[slot] = true;
                kept.push(slider);
            }
        }
        kept.sort_by_key(|s| s.slot);
        self.sliders = kept;
        self.max_iter = self.max_iter.clamp(4, 32);
        self.step_fudge = clamp_finite(self.step_fudge, 0.3, 1.0, 0.85);
    }

    /// Slots 0..=7 map to p0.xyzw and p1.xyzw.
    pub fn slider_pairs(&self) -> ([f32; 4], [f32; 4]) {
        let mut p0 = [0.0; 4];
        let mut p1 = [0.0; 4];
        for s in &self.sliders {
            let v = clamp_finite(s.value, s.min, s.max, s.default);
            match s.slot {
                0 => p0[0] = v,
                1 => p0[1] = v,
                2 => p0[2] = v,
                3 => p0[3] = v,
                4 => p1[0] = v,
                5 => p1[1] = v,
                6 => p1[2] = v,
                7 => p1[3] = v,
                _ => {}
            }
        }
        (p0, p1)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiCameraHint {
    pub pos: [f32; 3],
    pub target: [f32; 3],
    pub fov_deg: f32,
}

impl Default for AiCameraHint {
    fn default() -> Self {
        Self {
            pos: [0.0, 0.55, 4.2],
            target: [0.0, 0.0, 0.0],
            fov_deg: 62.0,
        }
    }
}

impl AiCameraHint {
    pub fn sanitize(&mut self) {
        for i in 0..3 {
            self.pos[i] = clamp_finite(self.pos[i], -100.0, 100.0, 0.0);
            self.target[i] = clamp_finite(self.target[i], -100.0, 100.0, 0.0);
        }
        self.fov_deg = clamp_finite(self.fov_deg, 25.0, 110.0, 62.0);
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiPaletteHint {
    pub base_rgb: [f32; 3],
    pub accent_rgb: [f32; 3],
    pub glow_rgb: [f32; 3],
    pub bg_rgb: [f32; 3],
    pub fog_density: f32,
}

impl Default for AiPaletteHint {
    fn default() -> Self {
        Self {
            base_rgb: [0.35, 0.55, 0.95],
            accent_rgb: [0.95, 0.55, 0.25],
            glow_rgb: [1.0, 0.92, 0.7],
            bg_rgb: [0.02, 0.025, 0.06],
            fog_density: 0.04,
        }
    }
}

impl AiPaletteHint {
    pub fn sanitize(&mut self) {
        for c in [
            &mut self.base_rgb,
            &mut self.accent_rgb,
            &mut self.glow_rgb,
            &mut self.bg_rgb,
        ] {
            for v in c.iter_mut() {
                *v = clamp_finite(*v, 0.0, 1.5, 0.5);
            }
        }
        self.fog_density = clamp_finite(self.fog_density, 0.0, 1.0, 0.04);
    }

    pub fn to_palette(&self) -> [[f32; 3]; 6] {
        let mix = |a: [f32; 3], b: [f32; 3], t: f32| -> [f32; 3] {
            [
                (a[0] + (b[0] - a[0]) * t).clamp(0.0, 1.5),
                (a[1] + (b[1] - a[1]) * t).clamp(0.0, 1.5),
                (a[2] + (b[2] - a[2]) * t).clamp(0.0, 1.5),
            ]
        };
        let bg = [
            self.bg_rgb[0] * 0.5,
            self.bg_rgb[1] * 0.5,
            self.bg_rgb[2] * 0.5,
        ];
        [
            bg,
            mix(bg, self.base_rgb, 0.45),
            self.base_rgb,
            self.accent_rgb,
            self.glow_rgb,
            mix(self.accent_rgb, self.glow_rgb, 0.55),
        ]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiFractalSpec {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub description: String,
    pub prompt: String,
    /// Model label that made this spec. Empty for manual, built-in or imported specs.
    /// Never holds an endpoint, API key or other secret.
    pub model: String,
    pub parent_ids: Vec<String>,
    pub mode: AiFractalMode,
    pub camera: AiCameraHint,
    pub palette: AiPaletteHint,
    pub tags: Vec<String>,
    pub favorite: bool,
    pub created_unix: u64,
}

impl Default for AiFractalSpec {
    fn default() -> Self {
        Self {
            schema_version: AI_FRACTAL_SCHEMA_VERSION,
            id: "ai-fractal".into(),
            name: "AI Fractal".into(),
            description: "An invented fractal".into(),
            prompt: String::new(),
            model: String::new(),
            parent_ids: Vec::new(),
            mode: AiFractalMode::default(),
            camera: AiCameraHint::default(),
            palette: AiPaletteHint::default(),
            tags: Vec::new(),
            favorite: false,
            created_unix: 0,
        }
    }
}

impl AiFractalSpec {
    pub fn sanitize(&mut self) {
        self.schema_version = AI_FRACTAL_SCHEMA_VERSION;
        self.id = clean_id(&self.id, "ai-fractal");
        self.name = clean_text(&self.name, 72, "AI Fractal");
        self.description = clean_text(&self.description, 600, "");
        self.prompt = clean_text(&self.prompt, 1200, "");
        let model = self.model.trim().chars().take(80).collect::<String>();
        self.model = if model.to_ascii_lowercase().starts_with("http")
            || model.to_ascii_lowercase().contains("api_key")
            || model.to_ascii_lowercase().contains("bearer")
        {
            String::new()
        } else {
            model
        };
        let mut tags = Vec::new();
        for tag in self.tags.drain(..).take(24) {
            let tag = clean_text(&tag, 24, "");
            if !tag.is_empty() && !tags.iter().any(|t: &String| t.eq_ignore_ascii_case(&tag)) {
                tags.push(tag);
            }
            if tags.len() >= 8 {
                break;
            }
        }
        self.tags = tags;
        self.parent_ids.retain(|s| !s.trim().is_empty());
        self.parent_ids.truncate(8);
        for p in &mut self.parent_ids {
            *p = clean_id(p, "parent");
        }
        match &mut self.mode {
            AiFractalMode::Genome(g) => g.sanitize(),
            AiFractalMode::CustomWgsl(w) => {
                w.sanitize();
                if w.wgsl_de.len() > MAX_AI_WGSL_BYTES * 2 {
                    w.wgsl_de.truncate(MAX_AI_WGSL_BYTES * 2);
                }
            }
        }
        self.camera.sanitize();
        self.palette.sanitize();
    }

    pub fn sliders(&self) -> &[DynamicSliderSpec] {
        match &self.mode {
            AiFractalMode::Genome(_) => &[],
            AiFractalMode::CustomWgsl(w) => &w.sliders,
        }
    }

    pub fn slider_pairs(&self) -> ([f32; 4], [f32; 4]) {
        match &self.mode {
            AiFractalMode::Genome(_) => ([0.0; 4], [0.0; 4]),
            AiFractalMode::CustomWgsl(w) => w.slider_pairs(),
        }
    }

    pub fn set_slider_value(&mut self, slot: u8, value: f32) -> bool {
        if let AiFractalMode::CustomWgsl(w) = &mut self.mode {
            if let Some(s) = w.sliders.iter_mut().find(|s| s.slot == slot) {
                s.value = clamp_finite(value, s.min, s.max, s.default);
                return true;
            }
        }
        false
    }

    pub fn reset_sliders(&mut self) {
        if let AiFractalMode::CustomWgsl(w) = &mut self.mode {
            for s in &mut w.sliders {
                s.value = s.default;
            }
        }
    }

    /// Apply the AI camera/palette hints and attach the spec to a scene.
    pub fn apply_to_scene(&self, scene: &mut ScenePreset) {
        let mut spec = self.clone();
        spec.sanitize();
        scene.name = spec.name.clone();
        scene.description = spec.description.clone();
        if spec.id != "ai-fractal" && !spec.id.is_empty() {
            scene.id = format!("ai-{}", spec.id);
        }
        let eye = Vec3::from_array(spec.camera.pos);
        let target = Vec3::from_array(spec.camera.target);
        scene.camera = crate::navigation::look_at_pose(eye, target, spec.camera.fov_deg, 0.0);
        let is_2d = spec.mode.is_2d();
        if is_2d {
            scene.formula = FormulaId::Mandelbrot2D;
        } else if scene.formula.is_2d() {
            scene.formula = FormulaId::Mandelbulb;
        }
        let max_iter = spec.mode.max_iter();
        scene.fractal.iterations = if is_2d {
            max_iter.clamp(32, 512)
        } else {
            max_iter.clamp(4, 32)
        };
        scene.fractal.de_scale = 1.0;
        scene.palette = spec.palette.to_palette();
        scene.palette_name = format!("AI · {}", spec.name);
        scene.palette_offset = 0.0;
        scene.lighting.fog_density = spec.palette.fog_density;
        scene.tags = vec!["AI".into(), "AI Fractal Lab".into()];
        scene.experimental = true;
        scene.ai_fractal = Some(spec);
    }

    pub fn mode_label(&self) -> &'static str {
        match self.mode {
            AiFractalMode::Genome(_) => "Turbo Fold-Stack Genome",
            AiFractalMode::CustomWgsl(_) => "Custom WGSL Math",
        }
    }

    pub fn wrap_code_fenced_fix(&self) -> Self {
        self.clone()
    }
}

impl From<AiCameraHint> for CameraPose {
    fn from(hint: AiCameraHint) -> Self {
        let mut pose = crate::navigation::look_at_pose(
            Vec3::from_array(hint.pos),
            Vec3::from_array(hint.target),
            hint.fov_deg,
            0.0,
        );
        pose.sanitize();
        pose
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProbeVerdict {
    Pass,
    EmptyVoid,
    CameraInside,
    NanOrInf,
    FlatImage,
}

impl ProbeVerdict {
    pub fn is_pass(self) -> bool {
        self == Self::Pass
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Pass => "Pass",
            Self::EmptyVoid => "Empty void",
            Self::CameraInside => "Camera inside geometry",
            Self::NanOrInf => "NaN or Inf pixels",
            Self::FlatImage => "Flat image",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProbeReport {
    pub hit_rate: f32,
    pub median_ray_dist: f32,
    pub avg_steps: f32,
    pub nan_rate: f32,
    pub luma_stddev: f32,
    pub verdict: ProbeVerdict,
    pub suggested_camera_pos: Option<[f32; 3]>,
}

impl Default for ProbeReport {
    fn default() -> Self {
        Self {
            hit_rate: 0.0,
            median_ray_dist: 0.0,
            avg_steps: 0.0,
            nan_rate: 0.0,
            luma_stddev: 0.0,
            verdict: ProbeVerdict::Pass,
            suggested_camera_pos: None,
        }
    }
}

impl ProbeReport {
    pub fn diagnosis(&self) -> String {
        match self.verdict {
            ProbeVerdict::Pass => "probe passed".into(),
            ProbeVerdict::EmptyVoid => format!(
                "Only {:.1}% of rays hit geometry; center fractal near origin with bounding radius ~1.5-3.0",
                self.hit_rate * 100.0
            ),
            ProbeVerdict::CameraInside => {
                "Camera appears inside geometry; move the camera back along the view direction".into()
            }
            ProbeVerdict::NanOrInf => {
                "NaN/Inf pixels detected; guard denominators, sqrt(), and pow() inputs".into()
            }
            ProbeVerdict::FlatImage => {
                "Render has near-zero visual contrast/detail; vary the distance estimate or camera".into()
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct ProbeRequest {
    pub spec: AiFractalSpec,
    pub reply: Sender<Result<ProbeReport, String>>,
}

/// Request variants supported by the auto-repair generator.
#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)]
pub enum GenerationRequest {
    Invent {
        prompt: String,
        mode: AiFractalMode,
    },
    Mutate {
        parent: AiFractalSpec,
        directive: String,
    },
    Breed {
        parent_a: AiFractalSpec,
        parent_b: AiFractalSpec,
        guidance: String,
    },
    VisualCritique {
        current: AiFractalSpec,
        viewport_png_b64: String,
        directive: String,
    },
}

impl GenerationRequest {
    pub fn directive(&self) -> &str {
        match self {
            Self::Invent { prompt, .. } => prompt,
            Self::Mutate { directive, .. } => directive,
            Self::Breed { guidance, .. } => guidance,
            Self::VisualCritique { directive, .. } => directive,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum GenerationProgress {
    #[default]
    Idle,
    QueryingLlm {
        attempt: u8,
    },
    ValidatingWgsl {
        attempt: u8,
    },
    CompilingPipeline {
        attempt: u8,
    },
    ProbingRender {
        attempt: u8,
    },
    AutoRepairing {
        attempt: u8,
        reason: String,
    },
    Succeeded(AiFractalSpec),
    Failed(String),
}

impl GenerationProgress {
    pub fn label(&self) -> String {
        match self {
            Self::Idle => "Idle".into(),
            Self::QueryingLlm { attempt } => format!("Querying LLM (attempt {attempt}/3)"),
            Self::ValidatingWgsl { attempt } => format!("Validating WGSL (attempt {attempt}/3)"),
            Self::CompilingPipeline { attempt } => {
                format!("Compiling GPU pipeline (attempt {attempt}/3)")
            }
            Self::ProbingRender { attempt } => {
                format!("Running 128x128 probe (attempt {attempt}/3)")
            }
            Self::AutoRepairing { attempt, reason } => {
                format!("Auto-repairing (retry {attempt}/3): {reason}")
            }
            Self::Succeeded(spec) => format!("Succeeded: {}", spec.name),
            Self::Failed(e) => format!("Failed: {e}"),
        }
    }
    pub fn is_running(&self) -> bool {
        matches!(
            self,
            Self::QueryingLlm { .. }
                | Self::ValidatingWgsl { .. }
                | Self::CompilingPipeline { .. }
                | Self::ProbingRender { .. }
                | Self::AutoRepairing { .. }
        )
    }
}

/// Interface/runtime state for the AI Fractal Lab modal.
#[derive(Clone, Debug)]
pub struct AiLabState {
    pub prompt: String,
    pub mode_custom_wgsl: bool,
    pub mutate_directive: String,
    pub breed_a: String,
    pub breed_b: String,
    pub breed_guidance: String,
    pub critique_directive: String,
    pub code_editor: String,
    pub code_message: String,
    pub code_errors: Vec<crate::shaders::WgslDiagnostic>,
    pub progress: GenerationProgress,
    pub probe: Option<ProbeReport>,
    pub last_error: Option<String>,
    pub history: Vec<AiFractalSpec>,
    pub vision_pending: bool,
    pub vision_frames: u32,
    pub active_preset: String,
    pub status_note: String,
}

impl Default for AiLabState {
    fn default() -> Self {
        Self {
            prompt: "Bioluminescent coral cathedral".into(),
            mode_custom_wgsl: false,
            mutate_directive: "Make the folds deeper and add glowing symmetry".into(),
            breed_a: String::new(),
            breed_b: String::new(),
            breed_guidance: "Fuse the strongest motifs of both parents".into(),
            critique_directive: "Improve framing, contrast and surface detail".into(),
            code_editor: WgslDeSpec::default().wgsl_de,
            code_message: String::new(),
            code_errors: Vec::new(),
            progress: GenerationProgress::Idle,
            probe: None,
            last_error: None,
            history: Vec::new(),
            vision_pending: false,
            vision_frames: 0,
            active_preset: String::new(),
            status_note: String::new(),
        }
    }
}
