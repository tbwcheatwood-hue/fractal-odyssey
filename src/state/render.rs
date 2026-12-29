//! Render settings, lighting, quality tiers and scene animation contracts.

use super::document::{clamp_finite, wrap_deg};
use serde::{Deserialize, Serialize};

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
            QualityPreset::Balanced => {
                "Smooth 1080p navigation with progressive refinement while idle."
            }
            QualityPreset::Ultra => {
                "Full resolution, one traced reflection bounce and deeper budgets."
            }
            QualityPreset::Cinematic => {
                "Highest budgets and up to 96 progressive samples while idle."
            }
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
