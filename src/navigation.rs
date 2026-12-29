//! Camera mathematics and navigation-mode contracts.

use crate::model::{CameraPose, Easing};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavMode {
    #[default]
    FreeFlight,
    PrecisionDive,
    Orbit,
    Guided,
    Cinematic,
}

impl NavMode {
    pub const ALL: [NavMode; 5] = [
        NavMode::FreeFlight,
        NavMode::PrecisionDive,
        NavMode::Orbit,
        NavMode::Guided,
        NavMode::Cinematic,
    ];
    pub fn name(self) -> &'static str {
        match self {
            NavMode::FreeFlight => "Free Flight",
            NavMode::PrecisionDive => "Precision Dive",
            NavMode::Orbit => "Orbit",
            NavMode::Guided => "Guided Exploration",
            NavMode::Cinematic => "Cinematic Flight",
        }
    }
    pub fn short_name(self) -> &'static str {
        match self {
            NavMode::FreeFlight => "FLY",
            NavMode::PrecisionDive => "DIVE",
            NavMode::Orbit => "ORBIT",
            NavMode::Guided => "GUIDED",
            NavMode::Cinematic => "CINEMATIC",
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            NavMode::FreeFlight => "WASD flight. Drag with the right mouse button (or press F2) to look around.",
            NavMode::PrecisionDive => "Approach small structures. Speed lowers automatically near surfaces.",
            NavMode::Orbit => "Circle a picked feature. Left-drag orbits, right-drag pans, wheel zooms.",
            NavMode::Guided => "Play a curated camera path. Take over at any time with a movement key.",
            NavMode::Cinematic => "Record, edit and replay keyframed flights and scene animation.",
        }
    }
}

/// Camera basis: position, right, up, forward, tan(half vertical FOV).
pub fn camera_basis(pose: &CameraPose) -> (Vec3, Vec3, Vec3, Vec3, f32) {
    let yaw = pose.yaw_deg.to_radians();
    let pitch = pose.pitch_deg.to_radians();
    let roll = pose.roll_deg.to_radians();
    let fwd = Vec3::new(yaw.sin() * pitch.cos(), pitch.sin(), -yaw.cos() * pitch.cos()).normalize_or_zero();
    let world_up = Vec3::Y;
    let mut right = fwd.cross(world_up).normalize_or_zero();
    if right.length_squared() < 1.0e-6 {
        right = Vec3::X;
    }
    let mut up = right.cross(fwd).normalize_or_zero();
    // Apply roll around the forward axis.
    let (s, c) = roll.sin_cos();
    let r2 = right * c + up * s;
    let u2 = -right * s + up * c;
    right = r2;
    up = u2;
    let tan_half = (pose.fov_deg.clamp(10.0, 150.0).to_radians() * 0.5).tan();
    (Vec3::from_array(pose.position), right, up, fwd, tan_half)
}

/// Build a camera pose at `eye` that looks at `target`.
pub fn look_at_pose(eye: Vec3, target: Vec3, fov_deg: f32, roll_deg: f32) -> CameraPose {
    let d = target - eye;
    let dist = d.length().max(1.0e-4);
    let yaw = d.x.atan2(-d.z);
    let pitch = (d.y / dist).clamp(-1.0, 1.0).asin();
    CameraPose {
        position: [eye.x, eye.y, eye.z],
        yaw_deg: normalise_deg(yaw.to_degrees()),
        pitch_deg: normalise_deg(pitch.to_degrees()).clamp(-89.0, 89.0),
        roll_deg: roll_deg.clamp(-180.0, 180.0),
        fov_deg: fov_deg.clamp(20.0, 110.0),
        focus_distance: dist.clamp(0.05, 100.0),
    }
}

pub fn normalise_deg(mut d: f32) -> f32 {
    while d > 180.0 {
        d -= 360.0;
    }
    while d < -180.0 {
        d += 360.0;
    }
    d
}

/// Ray direction for a normalized screen position (0..1, y down).
pub fn ray_from_uv(pose: &CameraPose, uv: Vec2, aspect: f32) -> (Vec3, Vec3) {
    let (pos, right, up, fwd, tan_half) = camera_basis(pose);
    let ndc = Vec2::new((uv.x * 2.0 - 1.0) * aspect * tan_half, (1.0 - uv.y * 2.0) * tan_half);
    let rd = (right * ndc.x + up * ndc.y + fwd).normalize_or_zero();
    (pos, rd)
}

/// Pick the nearest visible feature along a ray using the CPU reference DE.
/// This is a bounded sphere trace and can miss thin features.
pub fn trace_feature(pose: &CameraPose, uv: Vec2, aspect: f32, scene: &crate::model::ScenePreset) -> Option<Vec3> {
    if scene.formula.is_2d() {
        return None;
    }
    let (ro, rd) = ray_from_uv(pose, uv, aspect);
    let base = crate::fractal::eval_3d(scene, ro, false).d;
    let _ = base;
    let mut t = 0.03f32;
    let eps = (scene.render.epsilon * 1.5).max(0.0012);
    for _ in 0..220 {
        let p = ro + rd * t;
        let hit = crate::fractal::eval_3d(scene, p, false);
        if hit.d < eps * t.max(0.3) {
            return Some(p);
        }
        t += (hit.d * 0.7).max(eps * 0.6);
        if t > 30.0 {
            return None;
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Orbit camera state
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct OrbitState {
    pub target: Vec3,
    pub distance: f32,
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub locked: bool,
}

impl OrbitState {
    pub fn from_pose(pose: &CameraPose, target: Vec3) -> Self {
        let eye = Vec3::from_array(pose.position);
        let d = target - eye;
        let distance = d.length().clamp(0.08, 100.0);
        let dir = -d.normalize_or_zero();
        let yaw = dir.x.atan2(-dir.z).to_degrees();
        let pitch = dir.y.clamp(-1.0, 1.0).asin().to_degrees();
        Self {
            target,
            distance,
            yaw_deg: yaw,
            pitch_deg: pitch.clamp(-89.0, 89.0),
            locked: false,
        }
    }

    pub fn eye(&self) -> Vec3 {
        let yaw = self.yaw_deg.to_radians();
        let pitch = self.pitch_deg.to_radians();
        let back = Vec3::new(-yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos());
        self.target + back * self.distance
    }

    pub fn pose(&self, base: &CameraPose) -> CameraPose {
        let mut p = look_at_pose(self.eye(), self.target, base.fov_deg, 0.0);
        p.roll_deg = 0.0;
        p
    }

    pub fn orbit(&mut self, dx: f32, dy: f32, sensitivity: f32) {
        self.yaw_deg -= dx * 0.22 * sensitivity;
        self.pitch_deg = (self.pitch_deg + dy * 0.22 * sensitivity).clamp(-88.0, 88.0);
    }

    pub fn pan(&mut self, dx: f32, dy: f32, sensitivity: f32) {
        let pose = self.pose(&CameraPose::default());
        let (_, right, up, _, _) = camera_basis(&pose);
        let s = self.distance * 0.0016 * sensitivity;
        self.target += (-right * dx + up * dy) * s;
    }

    pub fn zoom(&mut self, scroll: f32) {
        self.distance = (self.distance * (-scroll * 0.0018).exp()).clamp(0.05, 80.0);
    }
}

// ---------------------------------------------------------------------------
// Precision helpers
// ---------------------------------------------------------------------------

/// A small state machine that detects when float32 coordinates stop being
/// trustworthy. It does not claim to fix precision loss; it stops motion and
/// tells the caller to return to the last safe pose.
#[derive(Clone, Debug, Default)]
pub struct PrecisionGuard {
    pub dive_scale: f32,
    pub near_surface: f32,
    pub last_safe_pose: Option<CameraPose>,
    pub limit_hits: u32,
    pub warning: Option<String>,
}

impl PrecisionGuard {
    pub const MIN_STEP: f32 = 0.0025;

    pub fn reset(&mut self, pose: &CameraPose) {
        self.dive_scale = 1.0;
        self.near_surface = 0.0;
        self.last_safe_pose = Some(pose.clone());
        self.limit_hits = 0;
        self.warning = None;
    }

    /// Update speed scaling from a local distance estimate. Returns the
    /// multiplier for movement speed in Precision Dive mode.
    pub fn update(&mut self, pose: &CameraPose, local_distance: f32, base_speed: f32) -> f32 {
        let d = local_distance.max(0.0);
        self.near_surface = d;
        let target = ((d / 0.24).clamp(0.015, 1.0)).sqrt();
        let blend = 0.12;
        self.dive_scale += (target - self.dive_scale) * blend;
        let mag = Vec3::from_array(pose.position).abs().max_element();
        if mag > 20_000.0 || (d < 1.0e-5 && base_speed * self.dive_scale > 1.0e-3) {
            self.limit_hits = self.limit_hits.saturating_add(1);
        } else {
            self.limit_hits = 0;
        }
        if self.limit_hits > 20 {
            self.warning = Some("Numerical precision limit reached. Press R to return to safety.".into());
        }
        self.dive_scale.clamp(0.0008, 1.0)
    }

    pub fn mark_safe(&mut self, pose: &CameraPose) {
        self.last_safe_pose = Some(pose.clone());
    }
}

// ---------------------------------------------------------------------------
// Deterministic path helpers for ambient mode and synthesis
// ---------------------------------------------------------------------------

/// Smooth deterministic closed loop around a start pose. Used only for Ambient
/// Mode, where the app slowly drifts around the preset's starting composition.
pub fn ambient_pose(base: &CameraPose, time: f32, speed: f32, reduced_motion: bool) -> CameraPose {
    let mut p = base.clone();
    let s = if reduced_motion { speed * 0.25 } else { speed };
    let eye = Vec3::from_array(base.position);
    let radius = eye.length().max(0.5);
    let angle = base.yaw_deg.to_radians();
    let forward = Vec3::new(angle.sin(), 0.0, -angle.cos());
    let right = forward.cross(Vec3::Y);
    let t = time * 0.16 * s;
    let sway = if reduced_motion { 0.35 } else { 1.0 };
    let offset = right * ((t * 0.7).sin() * 0.38 * radius * sway)
        + Vec3::Y * ((t * 0.9 + 0.4).sin() * 0.16 * radius * sway)
        + forward * ((t * 0.45).cos() * 0.12 * radius * sway);
    let pos = eye + offset;
    p.position = [pos.x, pos.y, pos.z];
    p.yaw_deg = base.yaw_deg + (t * 0.55).sin() * 14.0 * sway;
    p.pitch_deg = (base.pitch_deg + (t * 0.62 + 0.7).sin() * 6.0 * sway).clamp(-80.0, 80.0);
    p.roll_deg = base.roll_deg + (t * 0.4 + 0.2).sin() * 2.2 * sway;
    p
}

/// Apply an easing function to a timeline scalar. Kept public for UI tests and
/// labels.
pub fn eased(t: f32, easing: Easing) -> f32 {
    easing.apply(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_camera_looks_along_negative_z() {
        let p = CameraPose::default();
        let (_, right, up, fwd, _) = camera_basis(&p);
        assert!(fwd.z < -0.9);
        assert!(right.x > 0.9);
        assert!(up.y > 0.9);
    }

    #[test]
    fn look_at_round_trips_direction() {
        let eye = Vec3::new(3.0, 2.0, 4.0);
        let target = Vec3::new(0.0, 0.0, 0.0);
        let pose = look_at_pose(eye, target, 60.0, 0.0);
        let (_, _, _, fwd, _) = camera_basis(&pose);
        let expected = (target - eye).normalize();
        assert!(fwd.dot(expected) > 0.9999);
    }

    #[test]
    fn precision_guard_reduces_speed_near_surface() {
        let mut g = PrecisionGuard::default();
        let pose = CameraPose::default();
        g.reset(&pose);
        for _ in 0..80 {
            g.update(&pose, 0.01, 1.0);
        }
        assert!(g.dive_scale < 0.3);
        assert!(g.warning.is_none());
    }
}
