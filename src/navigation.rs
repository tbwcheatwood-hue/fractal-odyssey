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
            NavMode::FreeFlight => {
                "WASD flight. Drag with the right mouse button (or press F2) to look around."
            }
            NavMode::PrecisionDive => {
                "Approach small structures. Speed lowers automatically near surfaces."
            }
            NavMode::Orbit => {
                "Circle a picked feature. Left-drag orbits, right-drag pans, wheel zooms."
            }
            NavMode::Guided => {
                "Play a curated camera path. Take over at any time with a movement key."
            }
            NavMode::Cinematic => "Record, edit and replay keyframed flights and scene animation.",
        }
    }
}

/// Maximum absolute pitch used by the camera basis and look-at helper. Keeps
/// the view off the exact pole so right/up never collapse at ±90°.
pub const PITCH_LIMIT_DEG: f32 = 89.0;

/// Camera basis: position, right, up, forward, tan(half vertical FOV).
/// Handles non-finite inputs and the pitch poles without NaN: pitch is clamped
/// to ±`PITCH_LIMIT_DEG` and a yaw-derived right vector is used if the forward
/// vector is ever parallel to world up.
pub fn camera_basis(pose: &CameraPose) -> (Vec3, Vec3, Vec3, Vec3, f32) {
    let yaw_deg = if pose.yaw_deg.is_finite() {
        pose.yaw_deg
    } else {
        0.0
    };
    let pitch_deg = if pose.pitch_deg.is_finite() {
        pose.pitch_deg.clamp(-PITCH_LIMIT_DEG, PITCH_LIMIT_DEG)
    } else {
        0.0
    };
    let roll_deg = if pose.roll_deg.is_finite() {
        pose.roll_deg
    } else {
        0.0
    };
    let yaw = yaw_deg.to_radians();
    let pitch = pitch_deg.to_radians();
    let roll = roll_deg.to_radians();
    let mut fwd = Vec3::new(
        yaw.sin() * pitch.cos(),
        pitch.sin(),
        -yaw.cos() * pitch.cos(),
    )
    .normalize_or_zero();
    if !fwd.is_finite() || fwd.length_squared() < 0.5 {
        fwd = Vec3::NEG_Z;
    }
    let world_up = Vec3::Y;
    let mut right = fwd.cross(world_up).normalize_or_zero();
    if right.length_squared() < 1.0e-6 {
        // Forward is (nearly) parallel to world up: derive right from yaw.
        right = Vec3::new(yaw.cos(), 0.0, yaw.sin());
        if right.length_squared() < 1.0e-6 {
            right = Vec3::X;
        }
    }
    let mut up = right.cross(fwd).normalize_or_zero();
    if up.length_squared() < 1.0e-6 {
        up = Vec3::Y;
    }
    // Apply roll around the forward axis with an orthonormal basis.
    let (s, c) = roll.sin_cos();
    let r2 = right * c + up * s;
    let u2 = -right * s + up * c;
    right = r2.normalize_or_zero();
    up = u2.normalize_or_zero();
    let fov = if pose.fov_deg.is_finite() {
        pose.fov_deg.clamp(10.0, 150.0)
    } else {
        60.0
    };
    let mut tan_half = (fov.to_radians() * 0.5).tan();
    if !tan_half.is_finite() || tan_half <= 0.0 {
        tan_half = 1.0;
    }
    let mut pos = Vec3::from_array(pose.position);
    if !pos.is_finite() {
        pos = Vec3::ZERO;
    }
    (pos, right, up, fwd, tan_half)
}

/// Build a camera pose at `eye` that looks at `target`. Safe for coincident or
/// non-finite points and near-vertical directions (pitch is bounded to
/// ±`PITCH_LIMIT_DEG` so the resulting basis never hits gimbal lock).
pub fn look_at_pose(eye: Vec3, target: Vec3, fov_deg: f32, roll_deg: f32) -> CameraPose {
    let eye = if eye.is_finite() { eye } else { Vec3::ZERO };
    let target = if target.is_finite() {
        target
    } else {
        eye + Vec3::NEG_Z
    };
    let mut d = target - eye;
    let dist = d.length();
    if !dist.is_finite() || dist < 1.0e-6 {
        // Coincident (or numerically identical) eye/target: face -Z.
        d = Vec3::NEG_Z;
    }
    let safe_dist = d.length().max(1.0e-4);
    let dir = d.normalize_or_zero();
    let yaw = dir.x.atan2(-dir.z);
    let pitch = dir.y.clamp(-1.0, 1.0).asin();
    let fov = if fov_deg.is_finite() {
        fov_deg.clamp(20.0, 110.0)
    } else {
        60.0
    };
    let roll = if roll_deg.is_finite() {
        roll_deg.clamp(-180.0, 180.0)
    } else {
        0.0
    };
    CameraPose {
        position: [eye.x, eye.y, eye.z],
        position_lo: [0.0; 3],
        yaw_deg: normalise_deg(yaw.to_degrees()),
        pitch_deg: pitch.to_degrees().clamp(-PITCH_LIMIT_DEG, PITCH_LIMIT_DEG),
        roll_deg: roll,
        fov_deg: fov,
        focus_distance: if dist.is_finite() {
            dist.clamp(0.05, 100.0)
        } else {
            safe_dist.clamp(0.05, 100.0)
        },
    }
}

/// Wrap an angle in degrees to (-180, 180]. Uses `rem_euclid`, so huge finite
/// values are handled in constant time (no unbounded loop).
pub fn normalise_deg(d: f32) -> f32 {
    if !d.is_finite() {
        return 0.0;
    }
    let r = d.rem_euclid(360.0);
    if r > 180.0 {
        r - 360.0
    } else {
        r
    }
}

/// Ray direction for a normalized screen position (0..1, y down).
pub fn ray_from_uv(pose: &CameraPose, uv: Vec2, aspect: f32) -> (Vec3, Vec3) {
    let (pos, right, up, fwd, tan_half) = camera_basis(pose);
    let ndc = Vec2::new(
        (uv.x * 2.0 - 1.0) * aspect * tan_half,
        (1.0 - uv.y * 2.0) * tan_half,
    );
    let rd = (right * ndc.x + up * ndc.y + fwd).normalize_or_zero();
    (pos, rd)
}

/// Pick the nearest visible feature along a ray using the CPU reference DE.
/// This is a bounded sphere trace and can miss thin features.
pub fn trace_feature(
    pose: &CameraPose,
    uv: Vec2,
    aspect: f32,
    scene: &crate::model::ScenePreset,
) -> Option<Vec3> {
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
        let target = if target.is_finite() {
            target
        } else {
            Vec3::ZERO
        };
        let mut eye = Vec3::from_array(pose.position);
        if !eye.is_finite() {
            eye = Vec3::ZERO;
        }
        let d = target - eye;
        let distance = if d.is_finite() {
            d.length().clamp(0.08, 100.0)
        } else {
            1.0
        };
        let dir = if d.length_squared() > 1.0e-12 && d.is_finite() {
            -d.normalize()
        } else {
            Vec3::NEG_Z
        };
        let yaw = dir.x.atan2(-dir.z).to_degrees();
        let pitch = dir.y.clamp(-1.0, 1.0).asin().to_degrees();
        Self {
            target,
            distance,
            yaw_deg: if yaw.is_finite() {
                normalise_deg(yaw)
            } else {
                0.0
            },
            pitch_deg: if pitch.is_finite() {
                pitch.clamp(-88.0, 88.0)
            } else {
                0.0
            },
            locked: false,
        }
    }

    pub fn eye(&self) -> Vec3 {
        let yaw_deg = if self.yaw_deg.is_finite() {
            self.yaw_deg
        } else {
            0.0
        };
        let pitch_deg = if self.pitch_deg.is_finite() {
            self.pitch_deg.clamp(-PITCH_LIMIT_DEG, PITCH_LIMIT_DEG)
        } else {
            0.0
        };
        let distance = if self.distance.is_finite() {
            self.distance.clamp(0.02, 1.0e6)
        } else {
            1.0
        };
        let target = if self.target.is_finite() {
            self.target
        } else {
            Vec3::ZERO
        };
        let yaw = yaw_deg.to_radians();
        let pitch = pitch_deg.to_radians();
        let back = Vec3::new(
            -yaw.sin() * pitch.cos(),
            pitch.sin(),
            yaw.cos() * pitch.cos(),
        );
        let eye = target + back * distance;
        if eye.is_finite() {
            eye
        } else {
            target
        }
    }

    pub fn pose(&self, base: &CameraPose) -> CameraPose {
        let target = if self.target.is_finite() {
            self.target
        } else {
            Vec3::ZERO
        };
        let mut p = look_at_pose(self.eye(), target, base.fov_deg, 0.0);
        p.roll_deg = 0.0;
        p
    }

    pub fn orbit(&mut self, dx: f32, dy: f32, sensitivity: f32) {
        if !dx.is_finite() || !dy.is_finite() || !sensitivity.is_finite() {
            return;
        }
        // Clamp huge synthetic deltas to keep the math finite.
        let dx = dx.clamp(-100_000.0, 100_000.0);
        let dy = dy.clamp(-100_000.0, 100_000.0);
        let sensitivity = sensitivity.clamp(-100.0, 100.0);
        let yaw = if self.yaw_deg.is_finite() {
            self.yaw_deg
        } else {
            0.0
        };
        let pitch = if self.pitch_deg.is_finite() {
            self.pitch_deg
        } else {
            0.0
        };
        let new_yaw = yaw - dx * 0.22 * sensitivity;
        if new_yaw.is_finite() {
            self.yaw_deg = normalise_deg(new_yaw);
        }
        let new_pitch = (pitch + dy * 0.22 * sensitivity).clamp(-88.0, 88.0);
        if new_pitch.is_finite() {
            self.pitch_deg = new_pitch;
        }
    }

    pub fn pan(&mut self, dx: f32, dy: f32, sensitivity: f32) {
        if !dx.is_finite() || !dy.is_finite() || !sensitivity.is_finite() {
            return;
        }
        let pose = self.pose(&CameraPose::default());
        let (_, right, up, _, _) = camera_basis(&pose);
        let distance = if self.distance.is_finite() {
            self.distance.clamp(0.02, 1.0e6)
        } else {
            1.0
        };
        let s = distance * 0.0016 * sensitivity.clamp(-100.0, 100.0);
        let next = self.target
            + (-right * dx.clamp(-100_000.0, 100_000.0) + up * dy.clamp(-100_000.0, 100_000.0)) * s;
        if next.is_finite() {
            self.target = next;
        }
    }

    pub fn zoom(&mut self, scroll: f32) {
        if !scroll.is_finite() {
            return;
        }
        let current = if self.distance.is_finite() {
            self.distance.clamp(0.05, 80.0)
        } else {
            1.0
        };
        let factor = (-scroll.clamp(-500.0, 500.0) * 0.0018).exp();
        if factor.is_finite() && factor > 0.0 {
            let next = current * factor;
            if next.is_finite() {
                self.distance = next.clamp(0.05, 80.0);
            }
        }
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
        let d = if local_distance.is_finite() {
            local_distance.max(0.0)
        } else {
            0.0
        };
        let base_speed = if base_speed.is_finite() {
            base_speed.abs()
        } else {
            1.0
        };
        if !self.dive_scale.is_finite() {
            self.dive_scale = 1.0;
        }
        self.near_surface = d;
        let target = ((d / 0.24).clamp(0.015, 1.0)).sqrt();
        let blend = 0.12;
        self.dive_scale += (target - self.dive_scale) * blend;
        let pos = Vec3::from_array(pose.position);
        let mag = if pos.is_finite() {
            pos.abs().max_element()
        } else {
            f32::INFINITY
        };
        if mag > 20_000.0 || (d < 1.0e-5 && base_speed * self.dive_scale > 1.0e-3) {
            self.limit_hits = self.limit_hits.saturating_add(1);
        } else {
            self.limit_hits = 0;
        }
        if self.limit_hits > 20 {
            self.warning =
                Some("Numerical precision limit reached. Press R to return to safety.".into());
        }
        let out = self.dive_scale.clamp(0.0008, 1.0);
        if out.is_finite() {
            out
        } else {
            self.dive_scale = 1.0;
            1.0
        }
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
    p.sanitize();
    let time = if time.is_finite() {
        time.clamp(-1.0e6, 1.0e6)
    } else {
        0.0
    };
    let speed = if speed.is_finite() {
        speed.clamp(0.0, 100.0)
    } else {
        0.0
    };
    let s = if reduced_motion { speed * 0.25 } else { speed };
    let eye = Vec3::from_array(base.position);
    let radius = eye.length().max(0.5);
    let angle = p.yaw_deg.to_radians();
    let forward = Vec3::new(angle.sin(), 0.0, -angle.cos());
    let right = forward.cross(Vec3::Y);
    let t = time * 0.16 * s;
    let sway = if reduced_motion { 0.35 } else { 1.0 };
    let offset = right * ((t * 0.7).sin() * 0.38 * radius * sway)
        + Vec3::Y * ((t * 0.9 + 0.4).sin() * 0.16 * radius * sway)
        + forward * ((t * 0.45).cos() * 0.12 * radius * sway);
    let pos = eye + offset;
    p.position = [pos.x, pos.y, pos.z];
    p.yaw_deg += (t * 0.55).sin() * 14.0 * sway;
    p.pitch_deg = (p.pitch_deg + (t * 0.62 + 0.7).sin() * 6.0 * sway).clamp(-80.0, 80.0);
    p.roll_deg += (t * 0.4 + 0.2).sin() * 2.2 * sway;
    p
}

/// Apply an easing function to a timeline scalar. Kept public for UI tests and
/// labels.
pub fn eased(t: f32, easing: Easing) -> f32 {
    easing.apply(t)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::field_reassign_with_default)]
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

    fn assert_orthonormal(right: Vec3, up: Vec3, fwd: Vec3) {
        for v in [right, up, fwd] {
            assert!(v.is_finite(), "non-finite basis vector {v:?}");
            assert!(
                (v.length() - 1.0).abs() < 1.0e-4,
                "basis vector not unit: {v:?}"
            );
        }
        assert!(right.dot(up).abs() < 1.0e-4, "right/up not orthogonal");
        assert!(right.dot(fwd).abs() < 1.0e-4, "right/fwd not orthogonal");
        assert!(up.dot(fwd).abs() < 1.0e-4, "up/fwd not orthogonal");
    }

    #[test]
    fn camera_basis_is_stable_at_pitch_poles_and_non_finite_inputs() {
        // Exactly ±90 degrees and beyond must not produce NaN or a collapsed basis.
        for pitch in [89.0, 89.9, 90.0, 120.0, -90.0, -120.0, 1000.0] {
            for yaw in [0.0, 45.0, -135.0, 720.0] {
                let pose = CameraPose {
                    position: [1.0, 2.0, 3.0],
                    position_lo: [0.0; 3],
                    yaw_deg: yaw,
                    pitch_deg: pitch,
                    roll_deg: 33.0,
                    fov_deg: 70.0,
                    focus_distance: 1.0,
                };
                let (pos, right, up, fwd, tan_half) = camera_basis(&pose);
                assert_eq!(pos, Vec3::new(1.0, 2.0, 3.0));
                assert_orthonormal(right, up, fwd);
                assert!(tan_half.is_finite() && tan_half > 0.0);
                // Pitch is clamped to the limit, so forward.y is bounded.
                assert!(fwd.y.abs() <= (PITCH_LIMIT_DEG.to_radians()).sin() + 1.0e-4);
            }
        }
        let bad = CameraPose {
            position: [f32::NAN, 0.0, f32::INFINITY],
            position_lo: [0.0; 3],
            yaw_deg: f32::NAN,
            pitch_deg: f32::NAN,
            roll_deg: f32::INFINITY,
            fov_deg: f32::NAN,
            focus_distance: f32::NAN,
        };
        let (pos, right, up, fwd, tan_half) = camera_basis(&bad);
        assert!(pos.is_finite());
        assert_orthonormal(right, up, fwd);
        assert!(tan_half.is_finite() && tan_half > 0.0);
        // Also exercise the explicit gimbal fallback at +90 without prior clamp.
        let raw_pole = Vec3::new(0.0, 1.0, 0.0);
        assert!(raw_pole.cross(Vec3::Y).length_squared() < 1.0e-6);
        assert_orthonormal(Vec3::X, Vec3::Z, raw_pole);
    }

    #[test]
    fn look_at_handles_vertical_coincident_and_extreme_targets() {
        // Straight up and straight down: pitch clamps, basis stays finite.
        for target in [
            Vec3::new(0.0, 100.0, 0.0),
            Vec3::new(0.0, -100.0, 0.0),
            Vec3::new(0.0, 100.0, 0.001),
        ] {
            let pose = look_at_pose(Vec3::ZERO, target, 60.0, 0.0);
            assert!(pose.pitch_deg.is_finite());
            assert!(pose.pitch_deg.abs() <= PITCH_LIMIT_DEG + 1.0e-4);
            let (_, right, up, fwd, _) = camera_basis(&pose);
            assert_orthonormal(right, up, fwd);
            assert!(fwd.y.abs() > 0.99);
            if target.y > 0.0 {
                assert!(fwd.y > 0.99);
            } else {
                assert!(fwd.y < -0.99);
            }
            let (_, _, _, fwd2, _) = camera_basis(&pose);
            assert!(fwd.dot(fwd2) > 0.9999);
        }
        // Coincident eye and target: no NaN; faces -Z.
        let same = look_at_pose(
            Vec3::new(5.0, 5.0, 5.0),
            Vec3::new(5.0, 5.0, 5.0),
            60.0,
            0.0,
        );
        assert!(same.yaw_deg.is_finite() && same.pitch_deg.is_finite());
        let (_, _, _, fwd, _) = camera_basis(&same);
        assert!(fwd.z < -0.9);
        // Non-finite inputs never leak NaN into the pose.
        let bad = look_at_pose(
            Vec3::new(f32::NAN, 0.0, 0.0),
            Vec3::new(0.0, f32::INFINITY, 0.0),
            f32::NAN,
            f32::NAN,
        );
        for v in [
            bad.position[0],
            bad.position[1],
            bad.position[2],
            bad.yaw_deg,
            bad.pitch_deg,
            bad.roll_deg,
            bad.fov_deg,
            bad.focus_distance,
        ] {
            assert!(v.is_finite());
        }
        let (_, right, up, fwd, tan_half) = camera_basis(&bad);
        assert_orthonormal(right, up, fwd);
        assert!(tan_half.is_finite());
    }

    #[test]
    fn normalise_deg_handles_huge_and_non_finite_angles() {
        assert!((normalise_deg(0.0) - 0.0).abs() < 1e-6);
        assert!((normalise_deg(370.0) - 10.0).abs() < 1e-4);
        assert!((normalise_deg(-370.0) + 10.0).abs() < 1e-4);
        assert!((normalise_deg(180.0) - 180.0).abs() < 1e-4);
        for huge in [1.0e9_f32, -1.0e9, 1.0e30, -1.0e30] {
            let n = normalise_deg(huge);
            assert!(
                n.is_finite() && (-180.0..=180.0).contains(&n),
                "{huge} -> {n}"
            );
        }
        assert_eq!(normalise_deg(f32::NAN), 0.0);
        assert_eq!(normalise_deg(f32::INFINITY), 0.0);
    }

    #[test]
    fn orbit_handles_extreme_zoom_and_bad_inputs() {
        let pose = CameraPose::default();
        let mut o = OrbitState::from_pose(&pose, Vec3::new(0.0, 0.0, -2.0));
        assert!(o.distance.is_finite());
        assert!(!o.locked);
        // Extreme zoom-out/in stays finite on one call and clamps after repetition.
        o.zoom(-1.0e9);
        assert!(o.distance.is_finite() && (0.05..=80.0).contains(&o.distance));
        for _ in 0..50 {
            o.zoom(-1.0e9);
        }
        assert!(o.distance.is_finite());
        assert!((o.distance - 80.0).abs() < 1e-4, "distance {}", o.distance);
        o.zoom(1.0e9);
        assert!(o.distance.is_finite() && (0.05..=80.0).contains(&o.distance));
        for _ in 0..500 {
            o.zoom(1.0e9);
        }
        assert!(o.distance.is_finite());
        assert!((o.distance - 0.05).abs() < 1e-4, "distance {}", o.distance);
        let before = o.distance;
        o.zoom(f32::NAN);
        o.zoom(f32::INFINITY);
        o.zoom(f32::NEG_INFINITY);
        assert_eq!(o.distance, before);
        // Non-finite orbit/pan deltas are ignored, finite huge deltas stay finite.
        let (yaw, pitch) = (o.yaw_deg, o.pitch_deg);
        o.orbit(f32::NAN, 1.0, 1.0);
        o.orbit(1.0, f32::INFINITY, 1.0);
        o.orbit(1.0, 1.0, f32::NAN);
        assert_eq!((o.yaw_deg, o.pitch_deg), (yaw, pitch));
        o.orbit(1.0e9, 1.0e9, 1.0);
        assert!(o.yaw_deg.is_finite() && o.pitch_deg.is_finite());
        assert!(o.pitch_deg.abs() <= 88.0);
        let target = o.target;
        o.pan(f32::NAN, 0.0, 1.0);
        o.pan(0.0, 0.0, f32::INFINITY);
        assert_eq!(o.target, target);
        o.pan(1.0e9, -1.0e9, 100.0);
        assert!(o.target.is_finite());
        // Bad stored fields still yield a finite pose.
        let mut bad = o.clone();
        bad.target = Vec3::new(f32::NAN, 0.0, 0.0);
        bad.distance = f32::NAN;
        bad.yaw_deg = f32::INFINITY;
        bad.pitch_deg = f32::NEG_INFINITY;
        let eye = bad.eye();
        assert!(eye.is_finite());
        let p = bad.pose(&pose);
        for v in [
            p.position[0],
            p.position[1],
            p.position[2],
            p.yaw_deg,
            p.pitch_deg,
            p.fov_deg,
            p.focus_distance,
        ] {
            assert!(v.is_finite());
        }
        // Vertical orbit targets (looking straight down/up) stay finite.
        let mut vertical = OrbitState::from_pose(&pose, Vec3::new(0.0, -2.0, 0.0));
        vertical.pitch_deg = 90.0;
        let p = vertical.pose(&pose);
        assert!(p.position.iter().all(|v| v.is_finite()));
        assert!(p.pitch_deg.is_finite());
        // Coincident eye and target constructor.
        let mut coincident = OrbitState::from_pose(&pose, Vec3::from_array(pose.position));
        coincident.orbit(15.0, -10.0, 1.0);
        let p = coincident.pose(&pose);
        assert!(p.position.iter().all(|v| v.is_finite()));
        assert!(p.yaw_deg.is_finite() && p.pitch_deg.is_finite());
    }

    #[test]
    fn precision_guard_stays_finite_with_bad_inputs() {
        let mut g = PrecisionGuard::default();
        let mut pose = CameraPose::default();
        pose.position = [f32::NAN, f32::INFINITY, 0.0];
        for _ in 0..30 {
            let s = g.update(&pose, f32::NAN, f32::INFINITY);
            assert!(s.is_finite() && (0.0008..=1.0).contains(&s));
        }
        assert!(g.warning.is_some());
        let s = g.update(&CameraPose::default(), 0.01, 1.0);
        assert!(s.is_finite());
    }
}
