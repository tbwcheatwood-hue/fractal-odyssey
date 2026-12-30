//! Modal windows and shared modal notes.

pub(crate) mod ai_director;
pub(crate) mod ai_lab;
pub(crate) mod ai_shared;
pub(crate) mod capture;
pub(crate) mod extras;
pub(crate) mod settings;
pub(crate) mod tutorial;

use crate::app::*;
use crate::storage;
use crate::ui::*;
use eframe::egui;
use egui::{Color32, Id, RichText};
use std::time::Duration;

impl FractalOdysseyApp {
    pub(crate) fn modal_ui(&mut self, ctx: &egui::Context) {
        // Dim backdrop; the Window is created afterwards so it sits above.
        egui::Area::new(Id::new("modal_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(ctx.screen_rect().min)
            .show(ctx, |ui| {
                let (rect, _) =
                    ui.allocate_exact_size(ctx.screen_rect().size(), egui::Sense::click());
                ui.painter().rect_filled(
                    rect,
                    egui::CornerRadius::same(0),
                    Color32::from_black_alpha(150),
                );
            });
        match self.modal {
            Modal::Gallery => self.gallery_modal_ui(ctx),
            Modal::TwoD => self.two_d_modal_ui(ctx),
            Modal::Journeys => self.journeys_modal_ui(ctx),
            Modal::Blend => self.blend_modal_ui(ctx),
            Modal::Capture => self.capture_modal_ui(ctx),
            Modal::Settings => self.settings_modal_ui(ctx),
            Modal::Tutorial => self.tutorial_modal_ui(ctx),
            Modal::Ai => self.ai_modal_ui(ctx),
            Modal::AiLab => self.ai_lab_modal_ui(ctx),
            Modal::None => {}
        }
    }
}

#[allow(dead_code)]
pub(crate) fn window_note(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(12.0).color(C_DIM));
    ui.add_space(2.0);
    let _ = Duration::from_secs(1);
    let _ = storage::data_dir();
}

#[cfg(test)]
mod smoke_tests {
    use crate::app::FractalOdysseyApp;
    use crate::app::Modal;

    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn run_frame(ctx: &egui::Context, app: &mut FractalOdysseyApp) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(960.0, 600.0),
            )),
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            app.ai_modal_ui(ctx);
            app.ai_lab_modal_ui(ctx);
        })
    }

    #[test]
    fn both_ai_modals_render_headlessly_in_common_states() {
        let _env_guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let temp_home = std::env::temp_dir().join(format!("fo-ui-smoke-{}", std::process::id()));
        let temp_worlds = temp_home.join("worlds");
        let _ = std::fs::remove_dir_all(&temp_home);
        let _ = std::fs::create_dir_all(&temp_worlds);
        std::env::set_var("FRACTAL_ODYSSEY_HOME", &temp_home);
        std::env::set_var("FRACTAL_ODYSSEY_WORLDS_DIR", &temp_worlds);
        let ctx = egui::Context::default();
        let mut app = FractalOdysseyApp::new_headless_for_tests();
        crate::ui::setup_fonts(&ctx);
        crate::ui::setup_style(&ctx, &app.settings);
        let builtin = crate::ai_fractal::presets::builtin_ai_specs();

        // First pass: local loopback defaults, idle state.
        let output = run_frame(&ctx, &mut app);
        assert!(
            !output.shapes.is_empty(),
            "Director and Lab produced no shapes"
        );

        // Second pass: remote warning, status lines, log, current AI fractal,
        // pending proposal comparison, failures and busy Lab state.
        app.modal = Modal::Ai;
        app.ai_provider = crate::ai::AiProvider::Ollama;
        app.ai_base = "https://lan.example:8443".into();
        app.ai_allow_remote = true;
        app.ai_ca_cert_path = "/tmp/example-ca.pem".into();
        app.ai_models = vec!["qwen2.5".into(), "llama3.2".into()];
        app.ai_models_status = "2 model(s) available.".into();
        app.ai_test_status = "Connection OK · lan.example:8443 · 2 model(s) available.".into();
        app.ai_request_log = vec!["lan.example:8443 · OK · 25 ms".into()];
        app.ai_task = crate::ai::AiTask::Palette;
        app.ai_proposal = None;
        app.ai_busy = false;
        app.ai_pending = crate::app::AiWorkerKind::Test;
        let mut spec = builtin[0].clone();
        spec.favorite = true;
        app.scene.ai_fractal = Some(spec);
        app.ai_lab.saved_specs = builtin.clone();
        app.ai_lab.saved_filter.clear();
        app.ai_lab.favorites_only = false;
        app.ai_lab.tag_draft = "demo".into();
        app.ai_lab.style_guidance = "Prefer cool blue light".into();
        app.ai_lab.negative_guidance = "Avoid empty void".into();
        app.ai_lab.batch_size = 4;
        app.ai_lab.batch_left = 1;
        app.ai_lab.batch_results = builtin.iter().take(3).cloned().collect();
        app.ai_lab.total_requests = 3;
        app.ai_lab.total_failures = 1;
        app.ai_lab.total_retries = 2;
        app.ai_lab.last_elapsed_ms = 1840;
        app.ai_lab.probe_count = 5;
        app.ai_lab.probe_passed = 4;
        app.ai_lab.pending_spec = Some(builtin[1].clone());
        app.ai_lab.store_probe_preview(
            crate::ai_fractal::probe::preview_key(&builtin[0]),
            crate::ai_fractal::probe::sample_preview(1),
        );
        app.ai_lab.store_probe_preview(
            crate::ai_fractal::probe::preview_key(&builtin[1]),
            crate::ai_fractal::probe::sample_preview(2),
        );
        app.ai_lab.failed_attempts = vec!["Probe failed: empty void".into()];
        app.ai_lab.progress =
            crate::ai_fractal::GenerationProgress::Failed("Probe failed: empty void".into());
        app.ai_lab.last_report = Some(crate::ai_fractal::ProbeReport {
            hit_rate: 0.4,
            verdict: crate::ai_fractal::ProbeVerdict::Pass,
            ..Default::default()
        });
        app.ai_lab.busy = true;
        app.ai_lab.request_started = Some(std::time::Instant::now());
        let output = run_frame(&ctx, &mut app);
        assert!(!output.shapes.is_empty());
        let lab_rect = ctx
            .memory(|m| m.area_rect(egui::Id::new("ai_lab_window")))
            .expect("AI Lab window rect");
        eprintln!("AI Lab window rect: {lab_rect:?}");
        assert!(
            lab_rect.left() >= 0.0 && lab_rect.right() <= 960.0,
            "AI Lab window overflows a 960-point screen: {lab_rect:?}"
        );

        // Fresh context: open both modals with populated state on their very
        // first frame. This catches auto-size blowout on high-DPI screens.
        let fresh = egui::Context::default();
        crate::ui::setup_fonts(&fresh);
        crate::ui::setup_style(&fresh, &app.settings);
        let output = run_frame(&fresh, &mut app);
        assert!(!output.shapes.is_empty());
        let fresh_lab = fresh
            .memory(|m| m.area_rect(egui::Id::new("ai_lab_window")))
            .expect("fresh AI Lab window rect");
        let fresh_ai = fresh
            .memory(|m| m.area_rect(egui::Id::new("ai_window")))
            .expect("fresh AI Director window rect");
        assert!(
            fresh_lab.left() >= 0.0 && fresh_lab.right() <= 960.0,
            "AI Lab overflows a 960-point first frame: {fresh_lab:?}"
        );
        assert!(
            fresh_ai.left() >= 0.0 && fresh_ai.right() <= 960.0,
            "AI Director overflows a 960-point first frame: {fresh_ai:?}"
        );

        // Third pass: idle Lab with no active AI fractal, no pending result.
        app.ai_lab.busy = false;
        app.ai_lab.pending_spec = None;
        app.ai_lab.batch_results.clear();
        app.ai_lab.batch_left = 0;
        app.ai_lab.saved_filter.clear();
        app.ai_lab.favorites_only = true;
        app.scene.ai_fractal = None;
        app.ai_pending = crate::app::AiWorkerKind::None;
        let output = run_frame(&ctx, &mut app);
        assert!(!output.shapes.is_empty());

        // Drive the same action handlers the modal buttons call.
        let base = &builtin[0];
        let alt = &builtin[1];
        app.scene.ai_fractal = Some(base.clone());
        app.ai_lab.pending_spec = Some(alt.clone());
        app.ai_lab_apply_pending();
        assert!(app.ai_lab.pending_spec.is_none());
        assert_eq!(
            app.scene.ai_fractal.as_ref().map(|s| s.id.as_str()),
            Some(alt.id.as_str())
        );
        app.ai_lab.pending_spec = Some(base.clone());
        let before = app.scene.ai_fractal.clone().map(|s| s.id);
        app.ai_lab_discard_pending();
        assert!(app.ai_lab.pending_spec.is_none());
        assert_eq!(app.scene.ai_fractal.as_ref().map(|s| s.id.clone()), before);

        // Reproduce keeps the resolved spec, prompt note and model note.
        let mut active = alt.clone();
        active.prompt = "saved prompt note".into();
        active.model = "qwen2.5".into();
        app.scene.ai_fractal = Some(active);
        app.ai_lab_reproduce();
        let reproduced = app.scene.ai_fractal.as_ref().expect("spec reproduced");
        assert_eq!(reproduced.id, alt.id);
        assert_eq!(reproduced.prompt, "saved prompt note");
        assert_eq!(reproduced.model, "qwen2.5");
        assert!(!app.ai_lab.busy, "reproduce needs no model call");

        // Add tag and toggle favorite persist to the temporary worlds folder.
        app.ai_lab.saved_specs = vec![reproduced.clone()];
        app.ai_lab.tag_draft = "crystal".into();
        app.ai_lab_add_tag();
        assert!(app
            .scene
            .ai_fractal
            .as_ref()
            .is_some_and(|s| s.tags.iter().any(|t| t == "crystal")));
        app.ai_lab_toggle_favorite(&alt.id);
        assert!(app.scene.ai_fractal.as_ref().is_some_and(|s| s.favorite));
        let world_file = crate::worlds::user_worlds_dir().join(format!(
            "ai_{}.json",
            crate::ai_fractal::persistence::ai_world_slug(alt)
        ));
        assert!(
            world_file.exists(),
            "favorite/tag update should save the world file"
        );
        std::env::remove_var("FRACTAL_ODYSSEY_HOME");
        std::env::remove_var("FRACTAL_ODYSSEY_WORLDS_DIR");
        let _ = std::fs::remove_dir_all(&temp_home);
    }

    #[test]
    fn favorite_and_tag_updates_keep_non_active_world_scene_metadata() {
        use crate::ai_fractal::persistence;
        use crate::model::ScenePreset;
        let _env_guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let temp_home =
            std::env::temp_dir().join(format!("fo-ui-nonactive-{}", std::process::id()));
        let temp_worlds = temp_home.join("worlds");
        let _ = std::fs::remove_dir_all(&temp_home);
        std::fs::create_dir_all(&temp_worlds).expect("create temp worlds dir");
        std::env::set_var("FRACTAL_ODYSSEY_HOME", &temp_home);
        std::env::set_var("FRACTAL_ODYSSEY_WORLDS_DIR", &temp_worlds);

        let mut app = FractalOdysseyApp::new_headless_for_tests();
        let builtin = crate::ai_fractal::presets::builtin_ai_specs();
        let stored_spec = builtin[1].clone();
        let mut stored_scene = ScenePreset::default();
        stored_spec.apply_to_scene(&mut stored_scene);
        stored_scene.camera.position = [9.0, 8.0, 7.0];
        stored_scene.palette_name = "Stored Palette".into();
        stored_scene.lighting.exposure = 1.77;
        let path = persistence::save_ai_world_to(&temp_worlds, &stored_scene, &stored_spec)
            .expect("save stored world");
        assert!(path.exists());

        // A different AI world is active, with a different camera and metadata.
        let active_spec = builtin[0].clone();
        active_spec.apply_to_scene(&mut app.scene);
        app.scene.camera.position = [1.0, 2.0, 3.0];
        app.scene.palette_name = "Active Palette".into();
        app.scene.ai_fractal = Some(active_spec);
        app.ai_lab.saved_specs = vec![stored_spec.clone()];

        // Update favorite on the non-active saved world.
        app.ai_lab_toggle_favorite(&stored_spec.id);
        let (worlds, errors) = persistence::load_ai_worlds_from(&temp_worlds);
        assert!(errors.is_empty(), "{errors:?}");
        let saved = worlds
            .iter()
            .find(|w| {
                w.scene
                    .ai_fractal
                    .as_ref()
                    .is_some_and(|s| s.id == stored_spec.id)
            })
            .expect("stored world loaded");
        assert!(saved.favorite);
        assert_eq!(saved.scene.camera.position, [9.0, 8.0, 7.0]);
        assert_eq!(saved.scene.palette_name, "Stored Palette");
        assert_eq!(saved.scene.lighting.exposure, 1.77);
        assert_eq!(saved.name, stored_spec.name);
        assert_eq!(saved.blurb, stored_spec.description);

        // Update tags on the same non-active world through the save path.
        let mut tagged = stored_spec.clone();
        tagged.favorite = true;
        tagged.tags.push("crystal".into());
        tagged.sanitize();
        app.ai_lab_persist_saved_spec(tagged);
        let (worlds, errors) = persistence::load_ai_worlds_from(&temp_worlds);
        assert!(errors.is_empty(), "{errors:?}");
        let saved = worlds
            .iter()
            .find(|w| {
                w.scene
                    .ai_fractal
                    .as_ref()
                    .is_some_and(|s| s.id == stored_spec.id)
            })
            .expect("tagged world loaded");
        assert!(saved
            .scene
            .ai_fractal
            .as_ref()
            .is_some_and(|s| s.tags.iter().any(|t| t == "crystal")));
        assert_eq!(saved.scene.camera.position, [9.0, 8.0, 7.0]);
        assert_eq!(saved.scene.palette_name, "Stored Palette");
        assert_eq!(saved.scene.lighting.exposure, 1.77);
        // The active scene was never changed.
        assert_eq!(app.scene.camera.position, [1.0, 2.0, 3.0]);
        assert_eq!(app.scene.palette_name, "Active Palette");

        std::env::remove_var("FRACTAL_ODYSSEY_HOME");
        std::env::remove_var("FRACTAL_ODYSSEY_WORLDS_DIR");
        let _ = std::fs::remove_dir_all(&temp_home);
    }
}
