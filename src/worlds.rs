//! Curated worlds, palette presets, quality application, guided camera paths,
//! bounded random world generation and scene blending helpers.

use crate::model::*;
use crate::navigation::look_at_pose;
use glam::Vec3;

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
pub fn framed_camera(scene: &ScenePreset, azimuth_deg: f32, elevation_deg: f32, fov_deg: f32, dive: f32) -> CameraPose {
    let radius = framing_radius(scene.formula, &scene.fractal) * dive;
    let az = azimuth_deg.to_radians();
    let el = elevation_deg.to_radians();
    let center = if scene.formula == FormulaId::Julia3D {
        Vec3::new(scene.fractal.offset[0] * 0.3, scene.fractal.offset[1] * 0.3, scene.fractal.offset[2] * 0.3)
    } else {
        Vec3::ZERO
    };
    let eye = center + Vec3::new(radius * el.cos() * az.sin(), radius * el.sin(), radius * el.cos() * az.cos());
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

fn base_scene(id: &str, name: &str, formula: FormulaId, palette_name: &str, material: Material, lighting: Lighting) -> ScenePreset {
    let mut s = ScenePreset {
        id: id.into(),
        name: name.into(),
        formula,
        fractal: default_params_for(formula),
        material,
        palette: palette(palette_name),
        palette_name: palette_name.into(),
        lighting,
        ..Default::default()
    };
    s.render = RenderSettings::default();
    s.validate();
    s
}

fn mat(albedo: [f32; 3], metallic: f32, roughness: f32, reflectance: f32, glass: f32, emission: [f32; 3], emission_strength: f32, iridescence: f32, color_mode: ColorMode, pattern: SurfacePattern, pattern_strength: f32) -> Material {
    Material { albedo, metallic, roughness, reflectance, glass, emission, emission_strength, iridescence, color_mode, pattern, pattern_strength }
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
        let pose = look_at_pose(eye, target, base.fov_deg, if i == 0 { base.roll_deg } else { 0.0 });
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

fn make_world(
    id: &str,
    name: &str,
    blurb: &str,
    tags: &[&str],
    mut scene: ScenePreset,
    camera: CameraPose,
    target: [f32; 3],
    duration: f32,
    sweep_deg: f32,
    dive: f32,
    lift: f32,
    channels: GuidedChannels,
) -> WorldPreset {
    scene.id = id.into();
    scene.name = name.into();
    scene.description = blurb.into();
    scene.camera = camera;
    scene.tags = tags.iter().map(|s| s.to_string()).collect();
    let guided_path = guided_orbit(&scene.camera, target, duration, sweep_deg, dive, lift, channels);
    let mut w = WorldPreset {
        id: id.into(),
        name: name.into(),
        blurb: blurb.into(),
        tags: tags.iter().map(|s| s.to_string()).collect(),
        scene,
        guided_path,
        guided_duration: duration,
        guided_loop: true,
        custom: false,
        favorite: true,
        thumbnail: None,
    };
    w.validate();
    w
}

/// The nine curated starter worlds.
pub fn curated_worlds() -> Vec<WorldPreset> {
    let mut worlds = Vec::new();

    // 1. The Golden Cathedral — KIFS arches, warm metal, volumetrics.
    let mut s = base_scene(
        "golden-cathedral",
        "The Golden Cathedral",
        FormulaId::Mandelbox,
        "Aurum",
        mat([1.0, 0.8, 0.46], 0.34, 0.27, 0.74, 0.0, [1.0, 0.62, 0.2], 0.42, 0.1, ColorMode::OrbitTrap, SurfacePattern::Veins, 0.24),
        Lighting {
            key_azimuth: 38.0,
            key_elevation: 45.0,
            key_intensity: 5.6,
            key_color: [1.0, 0.82, 0.55],
            fill_azimuth: -125.0,
            fill_elevation: 8.0,
            fill_intensity: 0.26,
            fill_color: [0.22, 0.28, 0.65],
            rim_azimuth: 155.0,
            rim_elevation: 20.0,
            rim_intensity: 1.5,
            rim_color: [1.0, 0.68, 0.35],
            point_pos: [0.0, -0.2, 0.0],
            point_color: [1.0, 0.55, 0.18],
            point_intensity: 2.2,
            point_radius: 1.6,
            ambient_color: [0.25, 0.18, 0.28],
            ambient_intensity: 0.2,
            fog_color: [0.025, 0.018, 0.02],
            fog_density: 0.026,
            fog_height: -1.6,
            fog_falloff: 0.28,
            volumetric_strength: 0.85,
            exposure: 1.05,
            saturation: 1.08,
            contrast: 1.12,
            vignette: 0.3,
            ao_strength: 0.9,
            shadow_softness: 5.0,
            bloom_threshold: 0.9,
            bloom_strength: 0.3,
            reflection_strength: 0.85,
            film_grain: 0.018,
            flash_limit: 8.0,
        },
    );
    // A high-scale Mandelbox gives carved, column-like recursive relief; the
    // dark haze and low fill keep the gold reading as warm metal in a void.
    s.fractal.scale = 2.6;
    s.fractal.fold = 1.8;
    s.fractal.bailout = 5.0;
    s.fractal.offset = [0.0, 0.0, 0.0];
    s.fractal.rotation = [8.0, 18.0, 4.0];
    s.fractal.iterations = 12;
    s.fractal.de_scale = 0.8;
    let cam = framed_camera(&s, 30.0, 9.0, 66.0, 0.78);
    worlds.push(make_world(
        "golden-cathedral",
        "The Golden Cathedral",
        "Carved golden colonnades and ornate recursive relief walls in warm metal, lit by radiant shafts through deep haze.",
        &["architecture", "gold", "volumetric", "warm", "mandelbox", "flagship"],
        s,
        cam,
        [0.0, 0.0, 0.0],
        34.0,
        62.0,
        0.16,
        0.22,
        GuidedChannels { light_yaw: 28.0, palette: 0.1, fog: 0.15, fold: 0.04, power: 0.0, exposure: 0.05 },
    ));

    // 2. Emerald Labyrinth — Apollonian crystal shards, green glass, cavern depth.
    let mut s = base_scene(
        "emerald-labyrinth",
        "Emerald Labyrinth",
        FormulaId::Apollonian,
        "Emerald",
        mat([0.72, 1.0, 0.82], 0.08, 0.17, 0.92, 0.55, [0.1, 0.9, 0.55], 0.28, 0.35, ColorMode::Bands, SurfacePattern::Veins, 0.18),
        Lighting {
            key_azimuth: 52.0,
            key_elevation: 42.0,
            key_intensity: 4.8,
            key_color: [0.95, 1.0, 0.88],
            fill_azimuth: -130.0,
            fill_elevation: 15.0,
            fill_intensity: 0.32,
            fill_color: [0.08, 0.5, 0.75],
            rim_azimuth: 168.0,
            rim_elevation: 26.0,
            rim_intensity: 1.8,
            rim_color: [0.35, 1.0, 0.65],
            point_pos: [0.0, 0.1, 0.0],
            point_color: [0.25, 1.0, 0.55],
            point_intensity: 5.0,
            point_radius: 1.2,
            ambient_color: [0.08, 0.3, 0.28],
            ambient_intensity: 0.22,
            fog_color: [0.008, 0.045, 0.04],
            fog_density: 0.028,
            fog_height: -1.3,
            fog_falloff: 0.3,
            volumetric_strength: 0.7,
            exposure: 0.98,
            saturation: 1.12,
            contrast: 1.14,
            vignette: 0.32,
            ao_strength: 0.9,
            shadow_softness: 5.0,
            bloom_threshold: 0.82,
            bloom_strength: 0.38,
            reflection_strength: 1.05,
            film_grain: 0.018,
            flash_limit: 8.0,
        },
    );
    // Apollonian packing produces sharp emerald shards and deep gaps at this
    // camera distance; low fill and dark green fog keep the facets readable.
    s.fractal.offset = [0.0, 0.0, 0.0];
    s.fractal.rotation = [0.0, 0.0, 0.0];
    s.fractal.iterations = 12;
    s.fractal.de_scale = 0.9;
    let cam = framed_camera(&s, 34.0, 10.0, 66.0, 0.76);
    worlds.push(make_world(
        "emerald-labyrinth",
        "Emerald Labyrinth",
        "Brilliant emerald crystal caverns with sharp faceted shards, deep shadowed passages and glowing formations.",
        &["crystal", "green", "reflective", "apollonian", "flagship"],
        s,
        cam,
        [0.0, 0.0, 0.0],
        30.0,
        76.0,
        0.2,
        0.16,
        GuidedChannels { light_yaw: 35.0, palette: 0.08, fog: 0.2, fold: 0.015, power: 0.0, exposure: 0.05 },
    ));

    // 3. Obsidian Citadel — Menger megastructure, polished black, ember glow.
    let mut s = base_scene(
        "obsidian-citadel",
        "Obsidian Citadel",
        FormulaId::MengerSponge,
        "Obsidian Ember",
        mat([0.62, 0.62, 0.72], 0.52, 0.19, 0.94, 0.0, [1.0, 0.2, 0.04], 1.8, 0.14, ColorMode::Bands, SurfacePattern::Brushed, 0.45),
        Lighting {
            key_azimuth: 20.0,
            key_elevation: 38.0,
            key_intensity: 5.0,
            key_color: [0.76, 0.84, 1.0],
            fill_azimuth: -120.0,
            fill_elevation: 22.0,
            fill_intensity: 0.75,
            fill_color: [0.2, 0.34, 0.8],
            rim_azimuth: 165.0,
            rim_elevation: 32.0,
            rim_intensity: 2.2,
            rim_color: [1.0, 0.36, 0.12],
            point_pos: [0.0, -0.05, 0.0],
            point_color: [1.0, 0.32, 0.08],
            point_intensity: 7.0,
            point_radius: 1.4,
            ambient_color: [0.1, 0.11, 0.2],
            ambient_intensity: 0.3,
            fog_color: [0.014, 0.016, 0.03],
            fog_density: 0.045,
            fog_height: -1.3,
            fog_falloff: 0.32,
            volumetric_strength: 1.15,
            exposure: 1.1,
            saturation: 1.12,
            contrast: 1.12,
            vignette: 0.36,
            ao_strength: 1.0,
            shadow_softness: 5.5,
            bloom_threshold: 0.72,
            bloom_strength: 0.46,
            reflection_strength: 1.0,
            film_grain: 0.02,
            flash_limit: 8.0,
        },
    );
    s.fractal.scale = 1.14;
    s.fractal.fold = 1.02;
    s.fractal.rotation = [10.0, -24.0, 6.0];
    s.fractal.iterations = 7;
    s.fractal.de_scale = 0.95;
    let cam = framed_camera(&s, -20.0, 8.0, 64.0, 0.7);
    worlds.push(make_world(
        "obsidian-citadel",
        "Obsidian Citadel",
        "Dark polished megastructures with ember-lit recursive drill holes, dramatic reflections and smoke.",
        &["dark", "ember", "menger", "cinematic", "reflective"],
        s,
        cam,
        [0.0, 0.0, 0.0],
        32.0,
        58.0,
        0.18,
        0.2,
        GuidedChannels { light_yaw: 40.0, palette: 0.0, fog: 0.22, fold: 0.0, power: 0.0, exposure: 0.08 },
    ));

    // 4. The Sapphire Abyss — Mandelbulb, deep blue, towering cavities and mist.
    let mut s = base_scene(
        "sapphire-abyss",
        "The Sapphire Abyss",
        FormulaId::Mandelbulb,
        "Sapphire",
        mat([0.46, 0.65, 1.0], 0.18, 0.26, 0.82, 0.25, [0.18, 0.45, 1.0], 0.48, 0.3, ColorMode::OrbitTrap, SurfacePattern::Veins, 0.16),
        Lighting {
            key_azimuth: 42.0,
            key_elevation: 46.0,
            key_intensity: 4.0,
            key_color: [0.72, 0.86, 1.0],
            fill_azimuth: -125.0,
            fill_elevation: 5.0,
            fill_intensity: 1.05,
            fill_color: [0.12, 0.36, 0.95],
            rim_azimuth: 160.0,
            rim_elevation: 18.0,
            rim_intensity: 2.0,
            rim_color: [0.34, 0.72, 1.0],
            point_pos: [0.0, -0.2, 0.2],
            point_color: [0.18, 0.55, 1.0],
            point_intensity: 5.0,
            point_radius: 1.6,
            ambient_color: [0.16, 0.3, 0.58],
            ambient_intensity: 0.48,
            fog_color: [0.02, 0.055, 0.15],
            fog_density: 0.09,
            fog_height: -1.1,
            fog_falloff: 0.26,
            volumetric_strength: 1.4,
            exposure: 1.13,
            saturation: 1.12,
            contrast: 1.07,
            vignette: 0.33,
            ao_strength: 0.9,
            shadow_softness: 5.0,
            bloom_threshold: 0.8,
            bloom_strength: 0.42,
            reflection_strength: 0.9,
            film_grain: 0.02,
            flash_limit: 8.0,
        },
    );
    s.fractal.power = 8.0;
    s.fractal.scale = 1.06;
    s.fractal.offset = [0.0, 0.0, 0.0];
    s.fractal.rotation = [0.0, 12.0, 0.0];
    s.fractal.iterations = 12;
    s.fractal.de_scale = 1.0;
    let cam = framed_camera(&s, 10.0, 4.0, 62.0, 0.58);
    worlds.push(make_world(
        "sapphire-abyss",
        "The Sapphire Abyss",
        "Towering blue fractal cavities and coral-like growths suspended in a deep, luminous mist.",
        &["blue", "mandelbulb", "mist", "cavern", "flagship"],
        s,
        cam,
        [0.0, 0.0, 0.0],
        32.0,
        72.0,
        0.18,
        0.2,
        GuidedChannels { light_yaw: 30.0, palette: 0.09, fog: 0.1, fold: 0.0, power: 0.15, exposure: 0.05 },
    ));

    // 5. Celestial Gardens — Hybrid, pastel iridescent forms.
    let mut s = base_scene(
        "celestial-gardens",
        "Celestial Gardens",
        FormulaId::Hybrid,
        "Celestial",
        mat([0.95, 0.82, 0.95], 0.05, 0.32, 0.68, 0.18, [0.72, 0.42, 1.0], 0.38, 0.92, ColorMode::OrbitTrap, SurfacePattern::Veins, 0.12),
        Lighting {
            key_azimuth: 48.0,
            key_elevation: 36.0,
            key_intensity: 3.5,
            key_color: [1.0, 0.9, 0.95],
            fill_azimuth: -140.0,
            fill_elevation: 14.0,
            fill_intensity: 1.0,
            fill_color: [0.5, 0.68, 1.0],
            rim_azimuth: 172.0,
            rim_elevation: 24.0,
            rim_intensity: 2.0,
            rim_color: [1.0, 0.55, 0.86],
            point_pos: [0.0, 0.0, 0.0],
            point_color: [0.6, 0.72, 1.0],
            point_intensity: 3.0,
            point_radius: 1.8,
            ambient_color: [0.42, 0.36, 0.6],
            ambient_intensity: 0.6,
            fog_color: [0.085, 0.07, 0.16],
            fog_density: 0.038,
            fog_height: -1.5,
            fog_falloff: 0.3,
            volumetric_strength: 0.95,
            exposure: 1.0,
            saturation: 1.12,
            contrast: 1.02,
            vignette: 0.22,
            ao_strength: 0.8,
            shadow_softness: 4.0,
            bloom_threshold: 0.85,
            bloom_strength: 0.46,
            reflection_strength: 0.9,
            film_grain: 0.02,
            flash_limit: 8.0,
        },
    );
    s.fractal.power = 8.0;
    s.fractal.scale = 2.05;
    s.fractal.fold = 1.0;
    s.fractal.blend = 0.38;
    s.fractal.offset = [0.0, 0.1, 0.0];
    s.fractal.rotation = [6.0, 40.0, 0.0];
    s.fractal.iterations = 10;
    s.fractal.bailout = 5.0;
    s.fractal.de_scale = 0.85;
    let cam = framed_camera(&s, 26.0, 12.0, 64.0, 0.36);
    worlds.push(make_world(
        "celestial-gardens",
        "Celestial Gardens",
        "Luminous hybrid forms with pearlescent, iridescent surfaces drifting in soft violet light.",
        &["pastel", "iridescent", "hybrid", "dreamy"],
        s,
        cam,
        [0.0, 0.0, 0.0],
        36.0,
        66.0,
        0.2,
        0.22,
        GuidedChannels { light_yaw: 38.0, palette: 0.24, fog: 0.15, fold: 0.02, power: 0.25, exposure: 0.04 },
    ));

    // 6. Infinite Machinery — KIFS mechanical chambers, brushed metal, cool light.
    let mut s = base_scene(
        "infinite-machinery",
        "Infinite Machinery",
        FormulaId::Kifs,
        "Machinery",
        mat([0.5, 0.62, 0.8], 0.58, 0.33, 0.78, 0.0, [0.25, 0.7, 1.0], 0.95, 0.06, ColorMode::Bands, SurfacePattern::Brushed, 0.82),
        Lighting {
            key_azimuth: 30.0,
            key_elevation: 48.0,
            key_intensity: 5.2,
            key_color: [0.82, 0.92, 1.0],
            fill_azimuth: -115.0,
            fill_elevation: 8.0,
            fill_intensity: 0.5,
            fill_color: [0.15, 0.4, 0.9],
            rim_azimuth: 172.0,
            rim_elevation: 24.0,
            rim_intensity: 2.0,
            rim_color: [0.3, 0.8, 1.0],
            point_pos: [0.0, 0.0, 0.0],
            point_color: [0.2, 0.64, 1.0],
            point_intensity: 4.0,
            point_radius: 1.5,
            ambient_color: [0.16, 0.24, 0.4],
            ambient_intensity: 0.48,
            fog_color: [0.025, 0.04, 0.075],
            fog_density: 0.03,
            fog_height: -1.2,
            fog_falloff: 0.3,
            volumetric_strength: 0.85,
            exposure: 1.45,
            saturation: 1.05,
            contrast: 1.08,
            vignette: 0.3,
            ao_strength: 0.95,
            shadow_softness: 6.0,
            bloom_threshold: 0.82,
            bloom_strength: 0.38,
            reflection_strength: 1.0,
            film_grain: 0.016,
            flash_limit: 8.0,
        },
    );
    s.fractal.fold = 2.7;
    s.fractal.twist = 0.0;
    s.fractal.offset = [-0.12, 0.06, 0.1];
    s.fractal.rotation = [12.0, 52.0, 5.0];
    s.fractal.symmetry = 0;
    s.fractal.iterations = 12;
    s.fractal.bailout = 6.0;
    s.fractal.de_scale = 0.8;
    let cam = framed_camera(&s, 60.0, 14.0, 66.0, 0.50);
    worlds.push(make_world(
        "infinite-machinery",
        "Infinite Machinery",
        "Intricate clockwork-like recursive geometry, repeating chambers, brushed metal and cold blue light.",
        &["machinery", "metal", "cool", "kifs", "symmetry"],
        s,
        cam,
        [0.0, 0.0, 0.0],
        30.0,
        68.0,
        0.18,
        0.18,
        GuidedChannels { light_yaw: 42.0, palette: 0.12, fog: 0.16, fold: 0.05, power: 0.0, exposure: 0.04 },
    ));

    // 7. The White Expanse — Apollonian, ivory, soft diffuse minimalism.
    let mut s = base_scene(
        "white-expanse",
        "The White Expanse",
        FormulaId::Apollonian,
        "Ivory",
        mat([1.0, 0.97, 0.91], 0.0, 0.56, 0.32, 0.0, [1.0, 0.94, 0.85], 0.0, 0.04, ColorMode::Depth, SurfacePattern::Ceramic, 0.3),
        Lighting {
            key_azimuth: 35.0,
            key_elevation: 52.0,
            key_intensity: 3.6,
            key_color: [1.0, 0.95, 0.86],
            fill_azimuth: -130.0,
            fill_elevation: 20.0,
            fill_intensity: 1.3,
            fill_color: [0.76, 0.82, 0.95],
            rim_azimuth: 160.0,
            rim_elevation: 30.0,
            rim_intensity: 1.3,
            rim_color: [1.0, 0.88, 0.72],
            point_pos: [0.0, 0.3, 0.4],
            point_color: [1.0, 0.86, 0.64],
            point_intensity: 1.6,
            point_radius: 1.8,
            ambient_color: [0.72, 0.68, 0.66],
            ambient_intensity: 0.55,
            fog_color: [0.4, 0.4, 0.43],
            fog_density: 0.012,
            fog_height: -1.8,
            fog_falloff: 0.24,
            volumetric_strength: 0.55,
            exposure: 0.78,
            saturation: 0.88,
            contrast: 1.0,
            vignette: 0.16,
            ao_strength: 0.72,
            shadow_softness: 3.4,
            bloom_threshold: 1.25,
            bloom_strength: 0.14,
            reflection_strength: 0.5,
            film_grain: 0.012,
            flash_limit: 8.0,
        },
    );
    s.fractal.fold = 1.2;
    s.fractal.scale = 1.0;
    s.fractal.twist = 0.15;
    s.fractal.iterations = 6;
    s.fractal.bailout = 6.0;
    s.fractal.de_scale = 1.0;
    s.material.color_mode = ColorMode::Depth;
    s.material.pattern_strength = 0.16;
    let cam = framed_camera(&s, 18.0, 14.0, 62.0, 3.7);
    worlds.push(make_world(
        "white-expanse",
        "The White Expanse",
        "Elegant ivory formations under soft diffuse light. A calm, minimal composition of beads and arches.",
        &["ivory", "minimal", "soft", "apollonian"],
        s,
        cam,
        [0.0, 0.0, 0.0],
        28.0,
        58.0,
        0.16,
        0.16,
        GuidedChannels { light_yaw: 22.0, palette: 0.05, fog: 0.1, fold: 0.015, power: 0.0, exposure: 0.03 },
    ));

    // 8. Dreamscape — animated 3D Julia, flowing palette, symmetry drift.
    let mut s = base_scene(
        "dreamscape",
        "Dreamscape",
        FormulaId::Julia3D,
        "Dreamscape",
        mat([0.95, 0.86, 1.0], 0.24, 0.24, 0.75, 0.25, [0.72, 0.42, 1.0], 0.55, 0.9, ColorMode::OrbitTrap, SurfacePattern::None, 0.0),
        Lighting {
            key_azimuth: 46.0,
            key_elevation: 34.0,
            key_intensity: 3.6,
            key_color: [1.0, 0.82, 1.0],
            fill_azimuth: -128.0,
            fill_elevation: 10.0,
            fill_intensity: 1.0,
            fill_color: [0.28, 0.62, 1.0],
            rim_azimuth: 170.0,
            rim_elevation: 20.0,
            rim_intensity: 2.1,
            rim_color: [0.32, 0.86, 1.0],
            point_pos: [0.0, -0.1, 0.0],
            point_color: [0.82, 0.3, 1.0],
            point_intensity: 4.0,
            point_radius: 1.6,
            ambient_color: [0.36, 0.26, 0.56],
            ambient_intensity: 0.42,
            fog_color: [0.055, 0.03, 0.12],
            fog_density: 0.055,
            fog_height: -1.4,
            fog_falloff: 0.3,
            volumetric_strength: 1.05,
            exposure: 1.1,
            saturation: 1.16,
            contrast: 1.05,
            vignette: 0.28,
            ao_strength: 0.85,
            shadow_softness: 5.0,
            bloom_threshold: 0.8,
            bloom_strength: 0.48,
            reflection_strength: 0.85,
            film_grain: 0.022,
            flash_limit: 8.0,
        },
    );
    s.fractal.power = 8.0;
    s.fractal.scale = 1.04;
    s.fractal.offset = [0.42, 0.32, -0.18];
    s.fractal.rotation = [4.0, 20.0, 0.0];
    s.fractal.iterations = 12;
    s.fractal.bailout = 4.2;
    s.fractal.de_scale = 1.0;
    s.animation = SceneAnimation {
        auto_animate: true,
        fold_amp: 0.0,
        power_amp: 0.38,
        rotation_speed: 3.2,
        pulse_amp: 0.38,
        palette_speed: 0.035,
        fog_speed: 0.6,
    };
    let cam = framed_camera(&s, 12.0, 6.0, 64.0, 0.64);
    worlds.push(make_world(
        "dreamscape",
        "Dreamscape",
        "A living 3D Julia form. Rotational symmetry drifts while colors, light and emission breathe.",
        &["animated", "julia", "surreal", "violet", "flagship"],
        s,
        cam,
        [0.12, 0.1, -0.05],
        40.0,
        84.0,
        0.2,
        0.24,
        GuidedChannels { light_yaw: 45.0, palette: 0.2, fog: 0.18, fold: 0.0, power: 0.35, exposure: 0.06 },
    ));

    // 9. Organic Worlds — organic spiral, shell and coral surfaces.
    let mut s = base_scene(
        "organic-tides",
        "Organic Worlds",
        FormulaId::Organic,
        "Organic Tides",
        mat([1.0, 0.74, 0.56], 0.16, 0.34, 0.56, 0.1, [1.0, 0.42, 0.24], 0.24, 0.38, ColorMode::OrbitTrap, SurfacePattern::Veins, 0.36),
        Lighting {
            key_azimuth: 40.0,
            key_elevation: 40.0,
            key_intensity: 4.1,
            key_color: [1.0, 0.84, 0.68],
            fill_azimuth: -122.0,
            fill_elevation: 6.0,
            fill_intensity: 0.95,
            fill_color: [0.12, 0.6, 0.68],
            rim_azimuth: 164.0,
            rim_elevation: 24.0,
            rim_intensity: 1.9,
            rim_color: [0.3, 0.9, 0.88],
            point_pos: [0.0, -0.15, 0.1],
            point_color: [1.0, 0.5, 0.28],
            point_intensity: 3.5,
            point_radius: 1.5,
            ambient_color: [0.22, 0.38, 0.42],
            ambient_intensity: 0.44,
            fog_color: [0.018, 0.07, 0.075],
            fog_density: 0.05,
            fog_height: -1.3,
            fog_falloff: 0.3,
            volumetric_strength: 1.05,
            exposure: 1.1,
            saturation: 1.1,
            contrast: 1.05,
            vignette: 0.28,
            ao_strength: 0.9,
            shadow_softness: 5.0,
            bloom_threshold: 0.86,
            bloom_strength: 0.36,
            reflection_strength: 0.85,
            film_grain: 0.02,
            flash_limit: 8.0,
        },
    );
    s.fractal.fold = 2.62;
    s.fractal.scale = 1.0;
    s.fractal.twist = -0.12;
    s.fractal.offset = [0.04, 0.02, 0.04];
    s.fractal.rotation = [0.0, 16.0, 8.0];
    s.fractal.iterations = 12;
    s.fractal.bailout = 6.0;
    s.fractal.de_scale = 0.8;
    let cam = framed_camera(&s, 24.0, 10.0, 64.0, 0.54);
    worlds.push(make_world(
        "organic-tides",
        "Organic Worlds",
        "Shell-like spirals, fern-like branches and coral growth generated by rotating inversions, warm against deep sea light.",
        &["organic", "coral", "shell", "natural"],
        s,
        cam,
        [0.0, 0.0, 0.0],
        32.0,
        64.0,
        0.17,
        0.18,
        GuidedChannels { light_yaw: 30.0, palette: 0.1, fog: 0.18, fold: 0.03, power: 0.0, exposure: 0.05 },
    ));

    worlds
}

/// 2D gallery scenes. These are not part of the 3D world browser's starter
/// collection; they open in the dedicated 2D Gallery mode.
pub fn gallery_2d_scenes() -> Vec<ScenePreset> {
    let mut out = Vec::new();
    for (id, name, formula, palette_name, material) in [
        (
            "mandelbrot",
            "Mandelbrot",
            FormulaId::Mandelbrot2D,
            "Aurum",
            mat([1.0, 0.85, 0.6], 0.1, 0.4, 0.3, 0.0, [1.0, 0.6, 0.25], 0.5, 0.2, ColorMode::Iterations, SurfacePattern::None, 0.0),
        ),
        (
            "julia-2d",
            "Julia",
            FormulaId::Julia2D,
            "Sapphire",
            mat([0.7, 0.85, 1.0], 0.1, 0.4, 0.3, 0.0, [0.3, 0.6, 1.0], 0.5, 0.3, ColorMode::Iterations, SurfacePattern::None, 0.0),
        ),
        (
            "burning-ship",
            "Burning Ship",
            FormulaId::BurningShip2D,
            "Solaris",
            mat([1.0, 0.7, 0.4], 0.1, 0.4, 0.3, 0.0, [1.0, 0.55, 0.2], 0.5, 0.2, ColorMode::Iterations, SurfacePattern::None, 0.0),
        ),
        (
            "newton",
            "Newton",
            FormulaId::Newton2D,
            "Emerald",
            mat([0.7, 1.0, 0.8], 0.1, 0.4, 0.3, 0.0, [0.3, 1.0, 0.6], 0.5, 0.2, ColorMode::Iterations, SurfacePattern::None, 0.0),
        ),
    ] {
        let mut s = ScenePreset {
            id: id.into(),
            name: name.into(),
            description: formula.description().into(),
            formula,
            fractal: default_params_for(formula),
            material,
            palette: palette(palette_name),
            palette_name: palette_name.into(),
            camera: CameraPose {
                position: if formula == FormulaId::Julia2D { [0.0, 0.0, 0.0] } else { [-0.65, 0.0, 0.0] },
                yaw_deg: 0.0,
                pitch_deg: 0.0,
                roll_deg: 0.0,
                fov_deg: 62.0,
                focus_distance: 4.0,
            },
            ..Default::default()
        };
        if formula == FormulaId::BurningShip2D {
            s.camera.position = [-0.45, -0.5, 0.0];
            s.fractal.zoom_2d = 0.5;
        }
        if formula == FormulaId::Newton2D {
            s.camera.position = [0.0, 0.0, 0.0];
            s.fractal.zoom_2d = 0.3;
        }
        s.animation.auto_animate = false;
        s.validate();
        out.push(s);
    }
    out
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

impl RandomLocks {
    pub const ALL: [(&'static str, fn(&mut RandomLocks) -> &mut bool); 6] = [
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
            p.offset = [rng.range(-0.2, 0.2), rng.range(-0.2, 0.2), rng.range(-0.2, 0.2)];
            p.rotation = [rng.range(-25.0, 25.0), rng.range(-180.0, 180.0), rng.range(-12.0, 12.0)];
        }
        FormulaId::Mandelbox => {
            p.scale = rng.range(1.85, 2.45);
            p.fold = rng.range(0.85, 1.15);
            p.offset = [rng.range(-0.3, 0.3), rng.range(-0.3, 0.3), rng.range(-0.45, 0.15)];
            p.rotation = [rng.range(-15.0, 15.0), rng.range(-180.0, 180.0), rng.range(-10.0, 10.0)];
        }
        FormulaId::MengerSponge => {
            p.scale = rng.range(1.0, 1.35);
            p.fold = rng.range(0.9, 1.1);
            p.rotation = [rng.range(-20.0, 20.0), rng.range(-180.0, 180.0), rng.range(-15.0, 15.0)];
            p.offset = [rng.range(-0.25, 0.25), rng.range(-0.25, 0.25), rng.range(-0.25, 0.25)];
        }
        FormulaId::Sierpinski => {
            p.scale = rng.range(0.85, 1.3);
            p.offset = [rng.range(-0.3, 0.3), rng.range(-0.3, 0.3), rng.range(-0.3, 0.3)];
            p.rotation = [rng.range(-60.0, 60.0), rng.range(-180.0, 180.0), rng.range(-30.0, 30.0)];
        }
        FormulaId::Kifs => {
            p.fold = rng.range(1.6, 2.4);
            p.twist = rng.range(-0.9, 0.9);
            p.offset = [rng.range(-0.25, 0.25), rng.range(-0.25, 0.25), rng.range(-0.25, 0.25)];
            p.rotation = [rng.range(-25.0, 25.0), rng.range(-180.0, 180.0), rng.range(-20.0, 20.0)];
            p.symmetry = if rng.chance(0.3) { rng.pick(&[2u32, 3, 4, 6, 8]) } else { 0 };
        }
        FormulaId::Julia3D => {
            p.power = rng.range(5.0, 10.5);
            p.scale = rng.range(0.95, 1.2);
            p.offset = [rng.range(-0.75, 0.75), rng.range(-0.75, 0.75), rng.range(-0.55, 0.55)];
            p.rotation = [rng.range(-15.0, 15.0), rng.range(-180.0, 180.0), rng.range(-10.0, 10.0)];
        }
        FormulaId::Apollonian => {
            p.fold = rng.range(1.0, 1.35);
            p.twist = rng.range(-0.5, 0.5);
            p.offset = [rng.range(-0.25, 0.25), rng.range(-0.25, 0.25), rng.range(-0.25, 0.25)];
            p.rotation = [rng.range(-20.0, 20.0), rng.range(-180.0, 180.0), rng.range(-20.0, 20.0)];
        }
        FormulaId::Hybrid => {
            p.power = rng.range(5.5, 10.0);
            p.scale = rng.range(1.85, 2.5);
            p.blend = rng.range(0.2, 0.8);
            p.fold = rng.range(0.85, 1.15);
            p.offset = [rng.range(-0.2, 0.2), rng.range(-0.2, 0.2), rng.range(-0.3, 0.1)];
            p.rotation = [rng.range(-15.0, 15.0), rng.range(-180.0, 180.0), rng.range(-12.0, 12.0)];
        }
        FormulaId::Organic => {
            p.fold = rng.range(0.9, 1.45);
            p.twist = rng.range(0.15, 1.1) * if rng.chance(0.5) { 1.0 } else { -1.0 };
            p.offset = [rng.range(-0.2, 0.2), rng.range(-0.2, 0.2), rng.range(-0.2, 0.2)];
            p.rotation = [rng.range(-20.0, 20.0), rng.range(-180.0, 180.0), rng.range(-20.0, 20.0)];
        }
        _ => {}
    }
    p.repeat = if rng.chance(0.12) { rng.range(1.8, 3.0) } else { 0.0 };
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
            [rng.range(0.75, 1.0), rng.range(0.72, 1.0), rng.range(0.68, 1.0)]
        } else {
            [rng.range(0.35, 1.0), rng.range(0.35, 1.0), rng.range(0.35, 1.0)]
        };
        let metallic = rng.range(0.0, 0.9);
        let indices = [0usize, 1, 2, 3, 4, 5];
        let em = palette(&out.palette_name)[rng.pick(&indices)];
        out.material = mat(
            albedo,
            metallic,
            rng.range(0.1, 0.58),
            rng.range(0.32, 0.95),
            if rng.chance(0.25) { rng.range(0.15, 0.65) } else { 0.0 },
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
            fill_color: [pal[1][0] * 2.2 + 0.1, pal[1][1] * 2.2 + 0.15, pal[1][2] * 2.2 + 0.25],
            rim_azimuth: rng.range(-180.0, 180.0),
            rim_elevation: rng.range(10.0, 40.0),
            rim_intensity: rng.range(0.9, 2.2),
            rim_color: [pal[3][0], pal[3][1], pal[3][2]],
            point_pos: [rng.range(-0.5, 0.5), rng.range(-0.4, 0.4), rng.range(-0.5, 0.5)],
            point_color: [pal[2][0], pal[2][1], pal[2][2]],
            point_intensity: if rng.chance(0.6) { rng.range(1.0, 4.5) } else { 0.0 },
            point_radius: rng.range(1.0, 2.2),
            ambient_color: [pal[0][0] * 2.0 + 0.16, pal[0][1] * 2.0 + 0.18, pal[0][2] * 2.0 + 0.25],
            ambient_intensity: rng.range(0.3, 0.62),
            fog_color: [pal[0][0] * 0.85 + 0.015, pal[0][1] * 0.85 + 0.018, pal[0][2] * 0.85 + 0.025],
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
        out.camera = framed_camera(&out, rng.range(-180.0, 180.0), rng.range(4.0, 22.0), rng.range(58.0, 72.0), 1.0);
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
    out.tags = vec!["generated".into(), out.formula.name().to_lowercase(), "random".into()];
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
        [scene.fractal.offset[0] * 0.3, scene.fractal.offset[1] * 0.3, scene.fractal.offset[2] * 0.3]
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
        GuidedChannels { light_yaw: 30.0, palette: 0.12, fog: 0.16, power: 0.0, fold: 0.0, exposure: 0.05 },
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
            apply_quality(&mut scene, QualityPreset::Balanced, w.scene.fractal.iterations);
            let (origin, right, up, fwd, tan_half) = crate::navigation::camera_basis(&scene.camera);
            let mut hits = 0;
            for &(sx, sy) in &[(0.0, 0.0), (-0.25, 0.0), (0.25, 0.0), (0.0, 0.25), (0.0, -0.25)] {
                let dir = (fwd + right * sx * tan_half + up * sy * tan_half).normalize();
                if crate::fractal::distance_along_ray(&scene, origin, dir, 30.0).is_some() {
                    hits += 1;
                }
            }
            assert!(hits >= 1, "{} hit no sample ray from its start camera", w.id);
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
            assert_eq!(w.validate().len(), 0, "validated random scene still needed fixes");
        }
        assert!(seen.len() >= 7, "random generator should explore many formulas, got {seen:?}");
        let locks = RandomLocks { formula: true, shape: true, material: true, palette: true, lighting: true, camera: true };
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
            assert!((first.position[0] - w.scene.camera.position[0]).abs() < 1e-4, "{}", w.id);
            assert!((first.yaw_deg - w.scene.camera.yaw_deg).abs() < 1e-3, "{}", w.id);
            assert!((first.position[0] - w.scene.camera.position[0]).abs() < 1e-4, "{}", w.id);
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
