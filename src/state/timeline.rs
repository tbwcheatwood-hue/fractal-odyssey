//! Keyframes, easing, evaluation and saved journeys.

use super::camera::CameraPose;
use super::document::{clamp_finite, now_ms, sanitize_id, sanitize_text, wrap_deg, ScenePreset};
use serde::{Deserialize, Serialize};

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
    pub const ALL: [Easing; 4] = [
        Easing::Linear,
        Easing::Smooth,
        Easing::EaseIn,
        Easing::EaseOut,
    ];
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
            position_lo: [0.0; 3],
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
    let last = keys.last()?;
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
    let k2 = if seg + 2 < keys.len() {
        &keys[seg + 2]
    } else {
        k1
    };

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
            position_lo: [0.0; 3],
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
    scene.fractal.scale *= 1.0 + eval.scale_delta;
    scene.lighting.fog_density =
        (scene.lighting.fog_density * (1.0 + eval.fog_delta)).clamp(0.0, 1.0);
    scene.lighting.exposure = (scene.lighting.exposure + eval.exposure_delta).clamp(0.1, 5.0);
    scene.lighting.key_azimuth =
        wrap_deg(scene.lighting.key_azimuth + eval.light_azimuth_delta, 0.0);
    scene.palette_offset = eval.palette_delta;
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
        self.keys
            .sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
        fixes.extend(self.scene.validate());
        fixes
    }
}
