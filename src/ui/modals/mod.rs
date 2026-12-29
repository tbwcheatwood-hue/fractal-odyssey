//! Modal windows and shared modal notes.

pub(crate) mod ai_director;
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
