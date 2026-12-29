//! Journeys and Blend Presets modals.

use crate::app::*;
use crate::ui::*;
use eframe::egui;
use egui::{Align2, Id, RichText};

impl FractalOdysseyApp {
    pub(crate) fn journeys_modal_ui(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut load: Option<usize> = None;
        let mut delete: Option<usize> = None;
        let mut toggle_loop: Option<usize> = None;
        let mut start_record = false;
        egui::Window::new(RichText::new("Journeys & Recordings").family(display_font()).color(C_GOLD))
            .id(Id::new("journeys_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([760.0, 520.0])
            .min_width(560.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    dim(ui, "Every Saved journey stores the base scene and its keyframes, so it replays the exact flight and parameter animation later.");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("● Record a new flight").color(C_BG).strong()).fill(C_GOLD)).clicked() {
                            start_record = true;
                        }
                    });
                });
                ui.separator();
                if self.project.journeys.is_empty() {
                    ui.add_space(16.0);
                    ui.label(RichText::new("No journeys yet.").family(display_font()).size(20.0).color(C_TEXT));
                    dim(ui, "Enter Cinematic Flight from the Mode menu, click '● Record Flight', fly with WASD / mouse look, then press Enter or 'Stop & Keep'. The path is saved here and can be replayed, edited, or exported as video.");
                    return;
                }
                let journeys = self.project.journeys.clone();
                egui::ScrollArea::vertical().id_salt("journeys_scroll").auto_shrink([false, false]).show(ui, |ui| {
                    for (i, j) in journeys.iter().enumerate().rev() {
                        card_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(truncate_text(&j.name, 48)).family(display_font()).size(17.0).color(C_TEXT));
                                    ui.label(RichText::new(format!("{} · {:.1}s · {} keyframes · base scene: {}", j.scene.formula.name(), j.duration, j.keys.len(), truncate_text(&j.scene.name, 28))).size(11.5).color(C_DIM));
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.button("Delete").clicked() {
                                        delete = Some(i);
                                    }
                                    if ui.button(if j.looped { "Loop: on" } else { "Loop: off" }).on_hover_text("Toggle looping for this journey.").clicked() {
                                        toggle_loop = Some(i);
                                    }
                                    if ui.add(egui::Button::new(RichText::new("Load & Play").color(C_BG).strong()).fill(C_CYAN)).clicked() {
                                        load = Some(i);
                                    }
                                });
                            });
                        });
                        ui.add_space(6.0);
                    }
                });
            });
        if let Some(i) = toggle_loop {
            self.dispatch(
                ctx,
                AppCommand::Timeline(TimelineCommand::ToggleJourneyLoop(i)),
            );
        }
        if let Some(i) = load {
            self.dispatch(ctx, AppCommand::Timeline(TimelineCommand::LoadJourney(i)));
        }
        if let Some(i) = delete {
            self.dispatch(ctx, AppCommand::Timeline(TimelineCommand::DeleteJourney(i)));
        }
        if start_record {
            self.close_modal();
            self.dispatch(ctx, AppCommand::Timeline(TimelineCommand::StartRecording));
        }
        if !open {
            self.close_modal();
        }
    }

    pub(crate) fn blend_modal_ui(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut close_after = false;
        let mut apply = false;
        egui::Window::new(RichText::new("Blend Presets").family(display_font()).color(C_GOLD))
            .id(Id::new("blend_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([640.0, 470.0])
            .min_width(520.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                dim(ui, "Interpolate shape, material, palette and lighting between two scenes. The left scene supplies the formula and camera. Mixing different formulas is marked EXPERIMENTAL; same-formula blends are direct parameter interpolations.");
                ui.add_space(4.0);
                let names: Vec<String> = self.blend_scenes.iter().map(|(n, _)| n.clone()).collect();
                let mut changed = false;
                egui::Grid::new("blend_grid").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
                    ui.label(RichText::new("Left (formula + camera)").size(12.5).color(C_DIM));
                    egui::ComboBox::from_id_salt("blend_left")
                        .width(280.0)
                        .selected_text(names.get(self.blend_left).cloned().unwrap_or_else(|| "—".into()))
                        .show_ui(ui, |ui| {
                            for (i, n) in names.iter().enumerate() {
                                if ui.selectable_label(self.blend_left == i, n).clicked() {
                                    self.blend_left = i;
                                    changed = true;
                                }
                            }
                        });
                    ui.end_row();
                    ui.label(RichText::new("Right").size(12.5).color(C_DIM));
                    egui::ComboBox::from_id_salt("blend_right")
                        .width(280.0)
                        .selected_text(names.get(self.blend_right).cloned().unwrap_or_else(|| "—".into()))
                        .show_ui(ui, |ui| {
                            for (i, n) in names.iter().enumerate() {
                                if ui.selectable_label(self.blend_right == i, n).clicked() {
                                    self.blend_right = i;
                                    changed = true;
                                }
                            }
                        });
                    ui.end_row();
                });
                ui.add_space(4.0);
                ui.label(RichText::new("Blend amount").size(12.5).color(C_DIM));
                if ui.add(egui::Slider::new(&mut self.blend_t, 0.0..=1.0).show_value(true).custom_formatter(|v, _| format!("{:.0}%", v * 100.0))).changed() {
                    changed = true;
                }
                let mismatch = self
                    .blend_scenes
                    .get(self.blend_left)
                    .zip(self.blend_scenes.get(self.blend_right))
                    .map(|(a, b)| a.1.formula != b.1.formula)
                    .unwrap_or(false);
                if mismatch {
                    ui.label(RichText::new("Different formulas selected: the result is experimental. The left formula is kept, and shape parameters are blended inside its validated limits.").size(12.0).color(C_WARN));
                }
                let mut preview_now = self.blend_preview;
                ui.checkbox(&mut preview_now, "Preview live in the viewport");
                if preview_now != self.blend_preview {
                    self.blend_preview = preview_now;
                    if !preview_now {
                        if let Some((scene, base)) = self.blend_original.clone() {
                            self.scene = scene;
                            self.base_iterations = base;
                            self.last_content = self.content_view();
                        }
                    } else {
                        changed = true;
                    }
                }
                if changed {
                    self.update_blend_preview();
                }
                ui.add_space(6.0);
                let a = self.blend_scenes.get(self.blend_left);
                let b = self.blend_scenes.get(self.blend_right);
                if let (Some((na, sa)), Some((nb, sb))) = (a, b) {
                    ui.label(RichText::new(format!("{}  ↔  {}  at {:.0}%", truncate_text(na, 28), truncate_text(nb, 28), self.blend_t * 100.0)).size(13.0).color(C_TEXT));
                    ui.label(RichText::new(format!("Formula: {}  ·  Power {:.2} → {:.2}  ·  Scale {:.2} → {:.2}", sa.formula.name(), sa.fractal.power, sb.fractal.power, sa.fractal.scale, sb.fractal.scale)).size(11.5).color(C_DIM));
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(RichText::new("Apply blend").color(C_BG).strong()).fill(C_CYAN)).clicked() {
                        apply = true;
                    }
                    if ui.button("Cancel").clicked() {
                        close_after = true;
                    }
                    dim(ui, "Apply adds the blended scene to history, so Ctrl+Z restores the previous scene.");
                });
            });
        if apply {
            self.apply_blend(); // validated scene patch with history
        } else if !open || close_after {
            self.close_modal();
        }
    }
}
