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

    fn run_frame(ctx: &egui::Context, app: &mut FractalOdysseyApp) -> egui::FullOutput {
        ctx.run(egui::RawInput::default(), |ctx| {
            app.ai_modal_ui(ctx);
            app.ai_lab_modal_ui(ctx);
        })
    }

    #[test]
    fn both_ai_modals_render_headlessly_in_common_states() {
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
        let spec = builtin[0].clone();
        app.scene.ai_fractal = Some(spec.clone());
        app.ai_lab.saved_specs = builtin.clone();
        app.ai_lab.pending_spec = Some(builtin[1].clone());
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

        // Third pass: idle Lab with no active AI fractal, no pending result.
        app.ai_lab.busy = false;
        app.ai_lab.pending_spec = None;
        app.scene.ai_fractal = None;
        app.ai_pending = crate::app::AiWorkerKind::None;
        let output = run_frame(&ctx, &mut app);
        assert!(!output.shapes.is_empty());
    }
}
