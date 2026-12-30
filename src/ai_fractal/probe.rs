//! CPU-side probe verdicts and camera-backoff calculations.

use crate::ai_fractal::schema::{
    AiCameraHint, AiFractalMode, AiFractalSpec, AiPaletteHint, ProbeReport, ProbeVerdict,
};
use serde::Serialize;

/// One 128x128 RGBA probe image. Used in the Lab comparison view and as an AI
/// world preview in the Gallery.
#[derive(Clone, Debug, PartialEq)]
pub struct ProbePreview {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Hash only the render-relevant parts of a spec, so a probe image matches
/// the candidate even after notes, tags or the model label change.
pub fn preview_key(spec: &AiFractalSpec) -> u64 {
    #[derive(Serialize)]
    struct Key<'a> {
        mode: &'a AiFractalMode,
        camera: &'a AiCameraHint,
        palette: &'a AiPaletteHint,
    }
    let key = Key {
        mode: &spec.mode,
        camera: &spec.camera,
        palette: &spec.palette,
    };
    let bytes = serde_json::to_vec(&key).unwrap_or_default();
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// Small synthetic probe image for screenshot tours and UI tests.
pub fn sample_preview(seed: u8) -> ProbePreview {
    let size = 128u32;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    let phase = seed as f32 * 0.7;
    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 / size as f32 - 0.5;
            let fy = y as f32 / size as f32 - 0.5;
            let r = (fx * fx + fy * fy).sqrt();
            let ring = ((r * 22.0 + phase).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
            let glow = (1.0 - r * 2.2).max(0.0);
            let red = (40.0 + glow * 190.0 + ring * 50.0).clamp(0.0, 255.0) as u8;
            let green = (60.0 + ring * 160.0 + (1.0 - fy) * 30.0).clamp(0.0, 255.0) as u8;
            let blue = (90.0 + glow * 120.0 + ring * 90.0).clamp(0.0, 255.0) as u8;
            rgba.extend_from_slice(&[red, green, blue, 255]);
        }
    }
    ProbePreview {
        width: size,
        height: size,
        rgba,
    }
}

/// One pixel from the 128x128 offscreen sanity probe.
#[derive(Clone, Copy, Debug)]
pub struct ProbeSample {
    pub hit: bool,
    pub ray_dist: f32,
    pub step_count: f32,
    pub luma: f32,
    pub nan: bool,
}

fn median(values: &mut [f32]) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mid = values.len() / 2;
    if values.len() % 2 == 0 {
        0.5 * (values[mid - 1] + values[mid])
    } else {
        values[mid]
    }
}

/// Turn raw probe samples into a verdict and statistics.
pub fn evaluate_probe(samples: &[ProbeSample]) -> ProbeReport {
    if samples.is_empty() {
        return ProbeReport {
            verdict: ProbeVerdict::EmptyVoid,
            ..ProbeReport::default()
        };
    }
    let total = samples.len() as f32;
    let mut hits = 0usize;
    let mut nans = 0usize;
    let mut step_sum = 0.0f32;
    let mut ray_dists = Vec::with_capacity(samples.len());
    let mut lumas = Vec::with_capacity(samples.len());
    for s in samples {
        if s.nan || !s.ray_dist.is_finite() || !s.luma.is_finite() || !s.step_count.is_finite() {
            nans += 1;
        }
        if s.hit {
            hits += 1;
        }
        if s.ray_dist.is_finite() {
            ray_dists.push(s.ray_dist.max(0.0));
        }
        if s.step_count.is_finite() && s.step_count >= 0.0 {
            step_sum += s.step_count;
        }
        if s.luma.is_finite() {
            lumas.push(s.luma);
        }
    }
    let hit_rate = hits as f32 / total;
    let nan_rate = nans as f32 / total;
    let avg_steps = step_sum / total;
    let median_ray_dist = median(&mut ray_dists);

    let luma_mean = if lumas.is_empty() {
        0.0
    } else {
        lumas.iter().sum::<f32>() / lumas.len() as f32
    };
    let luma_stddev = if lumas.is_empty() {
        0.0
    } else {
        (lumas
            .iter()
            .map(|v| {
                let d = *v - luma_mean;
                d * d
            })
            .sum::<f32>()
            / lumas.len() as f32)
            .sqrt()
    };

    let verdict = if nan_rate > 0.01 {
        ProbeVerdict::NanOrInf
    } else if hit_rate < 0.05 {
        ProbeVerdict::EmptyVoid
    } else if hit_rate > 0.95 && median_ray_dist < 0.05 {
        ProbeVerdict::CameraInside
    } else if luma_stddev < 0.015 {
        ProbeVerdict::FlatImage
    } else {
        ProbeVerdict::Pass
    };

    ProbeReport {
        hit_rate,
        median_ray_dist,
        avg_steps,
        nan_rate,
        luma_stddev,
        verdict,
        suggested_camera_pos: None,
    }
}

/// Candidate camera positions farther back along the view ray. The first
/// passing probe is used as the suggested camera.
pub fn camera_backoff_candidates(hint: &AiCameraHint) -> Vec<[f32; 3]> {
    let pos = glam::Vec3::from_array(hint.pos);
    let target = glam::Vec3::from_array(hint.target);
    let mut dir = pos - target;
    if !dir.is_finite() || dir.length_squared() < 1.0e-12 {
        dir = glam::Vec3::new(0.0, 0.0, 1.0);
    } else {
        dir = dir.normalize();
    }
    let mut out = Vec::with_capacity(4);
    for dist in [2.5f32, 4.5, 7.5, 12.0] {
        let p = target + dir * dist;
        if p.is_finite() {
            out.push(p.to_array());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(hit: bool, ray_dist: f32, luma: f32) -> ProbeSample {
        ProbeSample {
            hit,
            ray_dist,
            step_count: 12.0,
            luma,
            nan: false,
        }
    }

    #[test]
    fn empty_probe_is_empty_void() {
        let r = evaluate_probe(&[]);
        assert_eq!(r.verdict, ProbeVerdict::EmptyVoid);
        let r2 = evaluate_probe(&[sample(false, 56.0, 0.2), sample(false, 56.0, 0.4)]);
        assert_eq!(r2.verdict, ProbeVerdict::EmptyVoid);
        assert_eq!(r2.hit_rate, 0.0);
    }

    #[test]
    fn nan_samples_are_rejected() {
        let mut samples = vec![sample(true, 2.0, 0.3); 19];
        let mut bad = sample(true, 2.0, 0.5);
        bad.nan = true;
        samples.push(bad);
        let r = evaluate_probe(&samples);
        assert_eq!(r.verdict, ProbeVerdict::NanOrInf);
        assert!((r.nan_rate - 0.05).abs() < 1.0e-6);
    }

    #[test]
    fn camera_inside_detected_from_close_hits() {
        let samples = vec![sample(true, 0.02, 0.3); 20];
        let r = evaluate_probe(&samples);
        assert_eq!(r.verdict, ProbeVerdict::CameraInside);
        assert!(r.hit_rate > 0.95);
        assert!(r.median_ray_dist < 0.05);
    }

    #[test]
    fn flat_luma_is_detected() {
        let samples = vec![sample(true, 2.0, 0.4); 20];
        let r = evaluate_probe(&samples);
        assert_eq!(r.verdict, ProbeVerdict::FlatImage);
        assert!(r.luma_stddev < 0.015);
    }

    #[test]
    fn varied_lit_hits_pass() {
        let mut samples = Vec::new();
        for i in 0..20 {
            samples.push(sample(
                true,
                1.5 + i as f32 * 0.05,
                0.1 + (i % 5) as f32 * 0.18,
            ));
        }
        let r = evaluate_probe(&samples);
        assert_eq!(r.verdict, ProbeVerdict::Pass);
        assert!(r.luma_stddev >= 0.015);
        assert!(r.hit_rate >= 0.05);
    }

    #[test]
    fn camera_backoff_candidates_move_along_view_ray() {
        let hint = AiCameraHint {
            pos: [0.0, 0.0, 1.0],
            target: [0.0, 0.0, 0.0],
            fov_deg: 60.0,
        };
        let c = camera_backoff_candidates(&hint);
        assert_eq!(c.len(), 4);
        assert!((c[0][2] - 2.5).abs() < 1.0e-5);
        assert!((c[1][2] - 4.5).abs() < 1.0e-5);
        assert!((c[2][2] - 7.5).abs() < 1.0e-5);
        assert!((c[3][2] - 12.0).abs() < 1.0e-5);

        let same = AiCameraHint {
            pos: [0.0, 0.0, 0.0],
            target: [0.0, 0.0, 0.0],
            fov_deg: 60.0,
        };
        let c2 = camera_backoff_candidates(&same);
        assert_eq!(c2.len(), 4);
        assert!(c2[0].iter().all(|v| v.is_finite()));
    }
}
