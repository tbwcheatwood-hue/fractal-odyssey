//! Heads-up GPU visual regression smoke test.
//!
//! Renders a few fixed worlds at small size and runs the 128x128 probe for every
//! built-in AI gallery world. Checks image contrast and probe verdicts, not exact
//! pixel hashes, because GPU vendors differ in rounding. If no wgpu adapter is
//! present in the test environment, the test skips with a clear message.

use fractal_odyssey::ai_fractal::{presets, wgsl_template};
use fractal_odyssey::export::{render_still_sync, ExportControl, ExportDevice};
use fractal_odyssey::gpu::{EffectiveRender, LiveRenderer};
use fractal_odyssey::model::{QualityPreset, ScenePreset};
use fractal_odyssey::worlds;

fn luma_variance(img: &image::RgbaImage) -> (f32, f32) {
    let n = (img.width() * img.height()).max(1) as f32;
    let mut sum = 0.0f32;
    let mut sum2 = 0.0f32;
    for p in img.pixels() {
        let l = (0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32) / 255.0;
        sum += l;
        sum2 += l * l;
    }
    let mean = sum / n;
    (mean, (sum2 / n - mean * mean).max(0.0))
}

#[test]
fn fixed_scenes_and_builtin_ai_worlds_render_with_expected_contrast() {
    let device = match ExportDevice::new(0) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("Skipping GPU visual regression: {e}");
            return;
        }
    };
    let curated = worlds::curated_worlds();
    for id in ["golden-cathedral", "emerald-labyrinth"] {
        let Some(world) = curated.iter().find(|w| w.id == id) else {
            panic!("missing curated world {id}");
        };
        let mut scene = world.scene.clone();
        let base_iters = scene.fractal.iterations;
        worlds::apply_quality(&mut scene, QualityPreset::Eco, base_iters);
        let effective = EffectiveRender::from_scene(&scene, false, false);
        let img = render_still_sync(
            &device,
            &scene,
            &effective,
            &scene.camera,
            0.0,
            64,
            64,
            1,
            1,
            &ExportControl::new(),
        )
        .unwrap_or_else(|e| panic!("render failed for {id}: {e}"));
        assert_eq!((img.width(), img.height()), (64, 64));
        let (mean, variance) = luma_variance(&img);
        assert!(
            mean > 0.01 && variance > 0.002,
            "scene {id} rendered flat: mean={mean:.4} variance={variance:.5}"
        );
    }

    let mut renderer = LiveRenderer::new(
        &device.device,
        &device.queue,
        device.info.clone(),
        wgpu::TextureFormat::Rgba8Unorm,
        None,
    );
    let specs = presets::builtin_ai_specs();
    assert!(specs.len() >= 8, "offline AI gallery is too small");
    let mut failures = Vec::new();
    for spec in specs {
        let source = wgsl_template::source_for_spec(&spec)
            .unwrap_or_else(|e| panic!("{} source failed: {e}", spec.name));
        let mut scene = ScenePreset::default();
        spec.apply_to_scene(&mut scene);
        scene.validate();
        match renderer.probe_ai_source(&source, &scene) {
            Ok(report) if report.verdict.is_pass() => {
                println!("{} probe pass hit {:.2}", spec.name, report.hit_rate);
            }
            Ok(report) => failures.push(format!(
                "{} probe verdict {:?} (hit {:.2}, contrast {:.3})",
                spec.name, report.verdict, report.hit_rate, report.luma_stddev
            )),
            Err(e) => failures.push(format!("{} probe error: {e}", spec.name)),
        }
    }
    assert!(
        failures.is_empty(),
        "AI gallery probe failures: {failures:#?}"
    );
}
