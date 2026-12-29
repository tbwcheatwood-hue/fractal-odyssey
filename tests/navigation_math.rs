#![allow(clippy::field_reassign_with_default)]
//! Integration coverage for camera flight, orbit, precision and ambient math.

use fractal_odyssey::gpu::{EffectiveRender, GpuUniforms};
use fractal_odyssey::model::{CameraPose, Easing, FormulaId, ScenePreset};
use fractal_odyssey::navigation::{
    ambient_pose, camera_basis, eased, look_at_pose, normalise_deg, ray_from_uv, OrbitState,
    PrecisionGuard, PITCH_LIMIT_DEG,
};
use glam::{Vec2, Vec3};

fn orthonormal(right: Vec3, up: Vec3, fwd: Vec3) {
    for v in [right, up, fwd] {
        assert!(v.is_finite(), "basis vector is not finite: {v:?}");
        assert!((v.length() - 1.0).abs() < 1.0e-4, "not unit length: {v:?}");
    }
    assert!(right.dot(up).abs() < 1.0e-4, "right·up = {}", right.dot(up));
    assert!(
        right.dot(fwd).abs() < 1.0e-4,
        "right·fwd = {}",
        right.dot(fwd)
    );
    assert!(up.dot(fwd).abs() < 1.0e-4, "up·fwd = {}", up.dot(fwd));
}

#[test]
fn camera_basis_is_orthonormal_across_angles() {
    for yaw in [-720.0, -180.0, -45.0, 0.0, 37.5, 180.0, 540.0] {
        for pitch in [-89.0, -60.0, 0.0, 30.0, 60.0, 89.0] {
            let pose = CameraPose {
                yaw_deg: yaw,
                pitch_deg: pitch,
                roll_deg: 17.0,
                ..CameraPose::default()
            };
            let (pos, right, up, fwd, tan_half) = camera_basis(&pose);
            orthonormal(right, up, fwd);
            assert!(pos.is_finite());
            assert!(tan_half.is_finite() && tan_half > 0.0);
        }
    }
}

#[test]
fn poles_are_clamped_and_stay_orthonormal() {
    for pitch in [
        PITCH_LIMIT_DEG,
        -PITCH_LIMIT_DEG,
        120.0,
        -120.0,
        f32::INFINITY,
    ] {
        let pose = CameraPose {
            pitch_deg: pitch,
            ..CameraPose::default()
        };
        let (_, right, up, fwd, _) = camera_basis(&pose);
        orthonormal(right, up, fwd);
        assert!(fwd.y.abs() <= 0.9999 || pitch.is_infinite());
    }
    let up_pose = CameraPose {
        pitch_deg: 89.0,
        ..CameraPose::default()
    };
    assert!(camera_basis(&up_pose).3.y > 0.9);
    let down_pose = CameraPose {
        pitch_deg: -89.0,
        ..CameraPose::default()
    };
    assert!(camera_basis(&down_pose).3.y < -0.9);
}

#[test]
fn look_at_pose_round_trips_and_handles_degenerate_inputs() {
    let eye = Vec3::new(3.0, 2.0, 1.0);
    let target = Vec3::new(-0.5, 0.25, -2.0);
    let pose = look_at_pose(eye, target, 70.0, 5.0);
    let (_, _, _, fwd, _) = camera_basis(&pose);
    let expected = (target - eye).normalize();
    assert!(fwd.dot(expected) > 0.9999, "fwd {fwd:?} vs {expected:?}");
    let (pos, _, _, _, _) = camera_basis(&pose);
    assert!((pos - eye).length() < 1.0e-5);
    assert!((pose.fov_deg - 70.0).abs() < 1.0e-5);
    assert!((pose.roll_deg - 5.0).abs() < 1.0e-5);

    // Coincident points must not produce NaN: the camera faces -Z.
    let same = look_at_pose(Vec3::ZERO, Vec3::ZERO, 60.0, 0.0);
    assert!(same.position.iter().all(|v| v.is_finite()));
    assert!(same.yaw_deg.is_finite() && same.pitch_deg.is_finite());
    let (_, r, u, f, _) = camera_basis(&same);
    orthonormal(r, u, f);
    assert!(f.dot(Vec3::NEG_Z) > 0.999);

    // Non-finite inputs must be sanitized.
    let bad = look_at_pose(
        Vec3::splat(f32::NAN),
        Vec3::splat(f32::INFINITY),
        f32::NAN,
        f32::NAN,
    );
    assert!(bad.position.iter().all(|v| v.is_finite()));
    assert!(bad.yaw_deg.is_finite() && bad.pitch_deg.is_finite());
    assert!(bad.fov_deg.is_finite() && bad.roll_deg.is_finite());

    // Nearly vertical directions stay below the pitch limit.
    let vertical = look_at_pose(Vec3::ZERO, Vec3::new(0.0, 100.0, 0.0), 60.0, 0.0);
    assert!(vertical.pitch_deg.abs() <= PITCH_LIMIT_DEG + 1.0e-4);
    let (_, r, u, f, _) = camera_basis(&vertical);
    orthonormal(r, u, f);
}

#[test]
fn normalise_deg_wraps_and_handles_huge_or_non_finite_values() {
    assert!((normalise_deg(370.0) - 10.0).abs() < 1.0e-4);
    assert!((normalise_deg(-370.0) + 10.0).abs() < 1.0e-4);
    assert!((normalise_deg(540.0) - 180.0).abs() < 1.0e-4);
    assert!((normalise_deg(-180.0) - 180.0).abs() < 1.0e-4);
    assert!(normalise_deg(360.0).abs() < 1.0e-4);
    let huge = normalise_deg(1.0e12);
    assert!(huge.is_finite() && (-180.0..=180.0).contains(&huge));
    assert_eq!(normalise_deg(f32::NAN), 0.0);
    assert_eq!(normalise_deg(f32::INFINITY), 0.0);
    assert_eq!(normalise_deg(f32::NEG_INFINITY), 0.0);
}

#[test]
fn ray_from_uv_is_normalised_and_centre_matches_forward() {
    let pose = CameraPose::default();
    let (pos, _, _, f, _) = camera_basis(&pose);
    let (ro, rd) = ray_from_uv(&pose, Vec2::new(0.5, 0.5), 16.0 / 9.0);
    assert!((ro - pos).length() < 1.0e-5);
    assert!((rd.length() - 1.0).abs() < 1.0e-4);
    assert!(rd.dot(f) > 0.9999, "centre ray should match forward");
    // Corner rays are unit length and stay inside the frustum cone.
    for (x, y) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
        let (_, rd) = ray_from_uv(&pose, Vec2::new(x, y), 16.0 / 9.0);
        assert!((rd.length() - 1.0).abs() < 1.0e-4);
        assert!(rd.dot(f) > 0.0);
        assert!(rd.x.is_finite() && rd.y.is_finite() && rd.z.is_finite());
    }
}

#[test]
fn orbit_round_trip_orbit_pan_and_zoom() {
    let pose = CameraPose {
        position: [0.0, 0.0, 3.0],
        yaw_deg: 0.0,
        pitch_deg: 0.0,
        ..CameraPose::default()
    };
    let mut orbit = OrbitState::from_pose(&pose, Vec3::ZERO);
    assert!(!orbit.locked);
    assert!(
        (orbit.distance - 3.0).abs() < 0.05,
        "distance {}",
        orbit.distance
    );
    // The pose produced by orbit must look at the target.
    let p = orbit.pose(&pose);
    let eye = Vec3::from_array(p.position);
    let (_, _, _, fwd, _) = camera_basis(&p);
    let to_target = (orbit.target - eye).normalize();
    assert!(fwd.dot(to_target) > 0.9999);
    assert!(eye.is_finite() && p.position.iter().all(|v| v.is_finite()));

    // Orbit rotation sensitivity is 0.22 degrees per pixel.
    let yaw0 = orbit.yaw_deg;
    orbit.orbit(100.0, 0.0, 1.0);
    let delta = normalise_deg(orbit.yaw_deg - yaw0);
    assert!((delta + 22.0).abs() < 1.0e-3, "yaw delta {delta}");
    orbit.orbit(0.0, 1000.0, 1.0);
    assert!(
        (orbit.pitch_deg - 88.0).abs() < 1.0e-3,
        "pitch {}",
        orbit.pitch_deg
    );
    orbit.orbit(0.0, -5000.0, 1.0);
    assert!(
        (orbit.pitch_deg + 88.0).abs() < 1.0e-3,
        "pitch {}",
        orbit.pitch_deg
    );
    // Huge and non-finite input stays finite.
    orbit.orbit(f32::NAN, f32::INFINITY, 1.0);
    orbit.orbit(1.0e12, -1.0e12, 1.0);
    assert!(orbit.yaw_deg.is_finite() && orbit.pitch_deg.is_finite());

    // Pan moves the target and keeps yaw/pitch unchanged.
    let yaw = orbit.yaw_deg;
    let pitch = orbit.pitch_deg;
    let target0 = orbit.target;
    orbit.pan(80.0, 20.0, 1.0);
    assert!((orbit.target - target0).length() > 1.0e-4);
    assert!(orbit.target.is_finite());
    assert_eq!(orbit.yaw_deg, yaw);
    assert_eq!(orbit.pitch_deg, pitch);
    orbit.pan(f32::NAN, 1.0e12, 1.0);
    assert!(orbit.target.is_finite());

    // Zoom: positive scroll moves closer with exponential response.
    let mut zoom_orbit = OrbitState::from_pose(&pose, Vec3::ZERO);
    zoom_orbit.distance = 10.0;
    let before = zoom_orbit.distance;
    zoom_orbit.zoom(100.0);
    let ratio = zoom_orbit.distance / before;
    let expected = (-100.0f32 * 0.0018).exp();
    assert!(
        (ratio - expected).abs() < 1.0e-3,
        "zoom ratio {ratio} vs {expected}"
    );
    // Scroll input is clamped to +/-500 per event, so repeated zoom reaches
    // the hard distance limits without any single huge step overflowing.
    for _ in 0..12 {
        zoom_orbit.zoom(500.0);
    }
    assert!(
        (zoom_orbit.distance - 0.05).abs() < 1.0e-5,
        "min zoom {}",
        zoom_orbit.distance
    );
    for _ in 0..12 {
        zoom_orbit.zoom(-500.0);
    }
    assert!(
        (zoom_orbit.distance - 80.0).abs() < 1.0e-3,
        "max zoom {}",
        zoom_orbit.distance
    );
    zoom_orbit.zoom(f32::NAN);
    assert!(zoom_orbit.distance.is_finite());

    // Extreme starting distance is clamped and still finite.
    let mut extreme = OrbitState::from_pose(
        &CameraPose {
            position: [1.0e30, -1.0e30, 1.0e30],
            ..CameraPose::default()
        },
        Vec3::new(f32::NAN, 0.0, f32::NAN),
    );
    extreme.distance = 1.0e30;
    assert!(extreme.eye().is_finite());
    assert!(extreme.pose(&pose).position.iter().all(|v| v.is_finite()));
}

#[test]
fn precision_guard_slows_near_surfaces_and_stays_finite() {
    let pose = CameraPose::default();
    let mut guard = PrecisionGuard::default();
    guard.reset(&pose);
    let base = 2.0f32;
    let far = guard.update(&pose, 2.0, base);
    assert!(far.is_finite() && far > 0.0);
    let mut near = far;
    for _ in 0..60 {
        near = guard.update(&pose, 0.002, base);
    }
    assert!(near.is_finite() && near > 0.0);
    assert!(
        near < far,
        "near speed multiplier {near} should be below {far}"
    );
    let mut recovered = near;
    for _ in 0..120 {
        recovered = guard.update(&pose, 10.0, base);
    }
    assert!(recovered > near);
    assert!(recovered <= base * 2.0 + 1.0e-3);
    // Non-finite inputs never poison the guard.
    let weird = guard.update(&pose, f32::NAN, f32::INFINITY);
    assert!(weird.is_finite() && weird >= 0.0);
    let bad_pose = CameraPose {
        position: [f32::NAN, f32::INFINITY, 0.0],
        ..CameraPose::default()
    };
    let after_bad = guard.update(&bad_pose, -5.0, -2.0);
    assert!(after_bad.is_finite() && after_bad >= 0.0);
}

#[test]
fn deep_2d_pan_preserves_low_bits_and_reaches_uniforms() {
    let mut pose = CameraPose::default();
    let base_x = -0.743643887037151;
    let base_y = 0.131825904205330;
    pose.set_center_2d_f64(base_x, base_y);
    let hi_before = pose.position[0];
    // A 1e-10 pan is below one f32 ulp at this centre.
    let dx = 1.0e-10f32;
    let dy = -2.0e-10f32;
    pose.pan_2d(dx, dy);
    assert_eq!(
        pose.position[0], hi_before,
        "high part cannot move this far"
    );
    let (cx, cy) = pose.center_2d();
    assert!((cx.to_f64() - (base_x + dx as f64)).abs() < 1.0e-15);
    assert!((cy.to_f64() - (base_y + dy as f64)).abs() < 1.0e-15);

    // Repeated tiny pans accumulate in the low part instead of rounding away.
    let mut repeated = pose.clone();
    for _ in 0..1000 {
        repeated.pan_2d(dx, 0.0);
    }
    let (rx, _) = repeated.center_2d();
    assert!((rx.to_f64() - (cx.to_f64() + 1000.0 * dx as f64)).abs() < 1.0e-14);

    let mut scene = ScenePreset::default();
    scene.formula = FormulaId::Mandelbrot2D;
    let eff = EffectiveRender::from_scene(&scene, false, false);
    let u = GpuUniforms::build(&scene, &eff, &pose, [64, 64], [0, 0], [64, 64], 0, 1, 0.0);
    assert_eq!(u.cam_pos[0], cx.hi);
    assert_eq!(u.cam_pos[1], cy.hi);
    assert_eq!(u.misc[0], cx.lo);
    assert_eq!(u.misc[1], cy.lo);

    // Old JSON without position_lo still loads cleanly with zero residuals.
    let legacy = r#"{"position":[-0.75,0.1,4.0],"yaw_deg":0.0,"pitch_deg":0.0,"roll_deg":0.0,"fov_deg":60.0,"focus_distance":4.0}"#;
    let parsed: CameraPose = serde_json::from_str(legacy).unwrap();
    assert_eq!(parsed.position_lo, [0.0; 3]);
    assert_eq!(parsed.position, [-0.75, 0.1, 4.0]);

    // Sanitising non-finite residuals keeps the pose usable.
    let mut bad = pose.clone();
    bad.position_lo = [f32::NAN, f32::INFINITY, 9.0];
    bad.sanitize();
    assert!(bad.position_lo.iter().all(|v| v.is_finite()));
    assert_eq!(bad.position_lo[2], 0.0);
}

#[test]
fn ambient_pose_and_easing_are_safe_and_monotonic() {
    let base = CameraPose::default();
    let a = ambient_pose(&base, 0.0, 0.45, false);
    let b = ambient_pose(&base, 12.5, 0.45, false);
    let c = ambient_pose(&base, 12.5, 0.45, false);
    assert_eq!(b, c, "ambient pose must be deterministic");
    assert!(a.position.iter().all(|v| v.is_finite()));
    assert!(b.position.iter().all(|v| v.is_finite()));
    assert!((a.position[0] - base.position[0]).abs() < 1.0e-6);
    assert!((b.position[0] - base.position[0]).abs() > 1.0e-4);
    let weird = ambient_pose(&base, f32::NAN, f32::NAN, false);
    assert!(weird.position.iter().all(|v| v.is_finite()));
    assert!(weird.yaw_deg.is_finite() && weird.pitch_deg.is_finite());

    for easing in Easing::ALL {
        let start = eased(0.0, easing);
        let mid = eased(0.5, easing);
        let end = eased(1.0, easing);
        assert!(start.is_finite() && mid.is_finite() && end.is_finite());
        assert!(start.abs() < 1.0e-4, "{easing:?} start {start}");
        assert!((end - 1.0).abs() < 1.0e-4, "{easing:?} end {end}");
        assert!((0.0..=1.0).contains(&mid), "{easing:?} mid {mid}");
        assert!(eased(-2.0, easing).abs() < 1.0e-4);
        assert!((eased(5.0, easing) - 1.0).abs() < 1.0e-4);
    }
}
