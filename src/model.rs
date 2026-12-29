//! Shared data contracts for FRACTAL ODYSSEY.
//!
//! Compatibility facade: the domain definitions live under `crate::state::*`
//! and are re-exported here so existing `crate::model::*` imports keep working.

pub use crate::state::camera::*;
pub use crate::state::document::*;
pub use crate::state::fractal::*;
pub use crate::state::render::*;
pub use crate::state::timeline::*;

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
