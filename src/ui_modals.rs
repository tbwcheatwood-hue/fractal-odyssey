//! Modal windows: Gallery, 2D Gallery, Journeys and Blend.

use crate::app::*;
use crate::model::*;
use crate::storage;
use crate::ui::*;
use eframe::egui;
use egui::{Align2, Color32, Id, RichText, Stroke};
use std::time::Duration;

impl FractalOdysseyApp {
    pub(crate) fn modal_ui(&mut self, ctx: &egui::Context) {
        // Dim backdrop; the Window is created afterwards so it sits above.
        egui::Area::new(Id::new("modal_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(ctx.screen_rect().min)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(ctx.screen_rect().size(), egui::Sense::click());
                ui.painter().rect_filled(rect, egui::CornerRadius::same(0), Color32::from_black_alpha(150));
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

    fn image_or_placeholder(&self, ui: &mut egui::Ui, id: &str, size: egui::Vec2, label: &str) {
        if let Some(tex) = self.gallery_tex.get(id) {
            ui.add(egui::Image::new((tex.id(), size)));
        } else {
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let p = ui.painter();
            p.rect_filled(rect, egui::CornerRadius::same(6), Color32::from_rgb(24, 20, 42));
            let stripe = egui::Rect::from_min_max(rect.min, egui::pos2(rect.max.x, rect.min.y + rect.height() * 0.45));
            p.rect_filled(stripe, egui::CornerRadius::same(6), Color32::from_rgb(44, 32, 78));
            let msg = if self.gallery_failed.contains(id) {
                format!("{label} · thumbnail unavailable")
            } else if self.thumb_requested.contains(id) {
                format!("{label} · rendering thumbnail…")
            } else {
                format!("{label} · no thumbnail yet")
            };
            p.text(rect.center(), Align2::CENTER_CENTER, msg, egui::FontId::new(12.0, egui::FontFamily::Proportional), C_DIM);
        }
    }

    // ------------------------------------------------------------------
    // Gallery
    // ------------------------------------------------------------------
    fn gallery_modal_ui(&mut self, ctx: &egui::Context) {
        let mut open = true;
        egui::Window::new(RichText::new("Gallery · Infinite Worlds").family(display_font()).color(C_GOLD))
            .id(Id::new("gallery_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([980.0, 660.0])
            .min_width(760.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.selectable_label(!self.gallery_filter_custom, "All worlds").clicked() {
                        self.gallery_filter_custom = false;
                    }
                    if ui.selectable_label(self.gallery_filter_custom, format!("My favorites ({})", self.project.custom_worlds.len())).clicked() {
                        self.gallery_filter_custom = true;
                    }
                    ui.separator();
                    if ui.button("2D Fractal Gallery").clicked() {
                        self.open_modal(ctx, Modal::TwoD);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        dim(ui, "Click a card to enter. Thumbnails are rendered on the GPU and cached locally.");
                    });
                });
                ui.add_space(4.0);
                let entries: Vec<WorldPreset> = if self.gallery_filter_custom {
                    self.project.custom_worlds.iter().rev().cloned().collect()
                } else {
                    let mut v = self.curated.clone();
                    v.extend(self.project.custom_worlds.iter().cloned());
                    v
                };
                if entries.is_empty() {
                    ui.add_space(20.0);
                    ui.label(RichText::new("Your Gallery is empty.").family(display_font()).size(20.0).color(C_TEXT));
                    dim(ui, "Enter a world you like, shape it, then press ★ Favorite in the Worlds sidebar. The app renders a thumbnail and saves the current camera, material, lighting and timeline-ready guided path.");
                    ui.add_space(8.0);
                    if ui.button("★ Surprise Me with a new world").clicked() {
                        self.surprise_me();
                        self.gallery_filter_custom = false;
                    }
                }
                let avail_w = ui.available_width().max(300.0);
                let cols = if avail_w > 880.0 { 3 } else if avail_w > 580.0 { 2 } else { 1 };
                let card_w = ((avail_w - 12.0 * (cols as f32 - 1.0)) / cols as f32 - 20.0).max(180.0);
                let img_h = (card_w * 9.0 / 16.0).max(100.0);
                let mut enter_id: Option<String> = None;
                let mut remove_id: Option<String> = None;
                egui::ScrollArea::vertical().id_salt("gallery_scroll").auto_shrink([false, false]).show(ui, |ui| {
                    egui::Grid::new("gallery_grid").num_columns(cols).spacing([12.0, 12.0]).show(ui, |ui| {
                        for (n, w) in entries.iter().enumerate() {
                            self.ensure_thumbnail(ctx, &w.id, &w.scene, &w.scene.camera);
                            let selected = self.active_world_id == w.id;
                            let frame = egui::Frame::default()
                                .fill(if selected { C_CARD_HI } else { C_CARD })
                                .stroke(Stroke::new(1.0_f32, if selected { C_CYAN } else { Color32::from_rgb(44, 38, 76) }))
                                .corner_radius(egui::CornerRadius::same(11))
                                .inner_margin(egui::Margin::same(10));
                            frame.show(ui, |ui| {
                                ui.set_width(card_w);
                                ui.vertical(|ui| {
                                    self.image_or_placeholder(ui, &w.id, egui::vec2(card_w, img_h), &w.name);
                                    ui.add_space(3.0);
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(if w.custom { "★" } else { "◆" }).color(if w.custom { C_GOLD } else { C_VIOLET }).size(11.0));
                                        ui.label(RichText::new(truncate_text(&w.name, 30)).family(display_font()).size(16.5).color(C_TEXT));
                                    });
                                    let meta = format!(
                                        "{} · {}",
                                        w.scene.formula.name(),
                                        w.tags.iter().take(3).cloned().collect::<Vec<_>>().join(" · ")
                                    );
                                    ui.label(RichText::new(truncate_text(&meta, 46)).size(10.8).color(C_CYAN));
                                    ui.label(RichText::new(truncate_text(&w.blurb, 150)).size(12.0).color(C_DIM));
                                    ui.add_space(3.0);
                                    ui.horizontal(|ui| {
                                        if ui.add(egui::Button::new(RichText::new("Enter world").color(C_BG).strong()).fill(C_CYAN)).clicked() {
                                            enter_id = Some(w.id.clone());
                                        }
                                        if w.custom {
                                            if ui.button("Remove").on_hover_text("Delete this favorite and its thumbnail.").clicked() {
                                                remove_id = Some(w.id.clone());
                                            }
                                        } else {
                                            ui.label(RichText::new("Curated").size(10.5).color(C_DIM));
                                        }
                                    });
                                });
                            });
                            if (n + 1) % cols == 0 {
                                ui.end_row();
                            }
                        }
                    });
                });
                if let Some(id) = enter_id {
                    self.load_world(&id);
                    self.modal = Modal::None;
                }
                if let Some(id) = remove_id {
                    self.remove_custom_world(&id);
                }
            });
        if !open {
            self.close_modal();
        }
    }

    // ------------------------------------------------------------------
    // 2D Gallery
    // ------------------------------------------------------------------
    fn two_d_modal_ui(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut pick: Option<usize> = None;
        egui::Window::new(RichText::new("2D Fractal Gallery").family(display_font()).color(C_GOLD))
            .id(Id::new("two_d_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([960.0, 790.0])
            .min_width(640.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                dim(ui, "These complex-plane scenes use exact 2D iteration on the GPU. Open one, then drag to pan, use the wheel or Space/Ctrl to zoom, and press R to reset the view. Float32 detail holds to roughly 2^11 zoom.");
                ui.add_space(4.0);
                let scenes = self.two_d_scenes.clone();
                let avail_w = ui.available_width().max(320.0);
                let cols = if avail_w > 760.0 { 2 } else { 1 };
                let card_w = ((avail_w - 12.0) / cols as f32 - 20.0).max(220.0);
                let img_h = card_w * 0.46;
                egui::ScrollArea::vertical().id_salt("two_d_scroll").auto_shrink([false, false]).show(ui, |ui| {
                    egui::Grid::new("two_d_grid").num_columns(cols).spacing([12.0, 12.0]).show(ui, |ui| {
                        for (i, s) in scenes.iter().enumerate() {
                            let tid = format!("2d-{}", s.id);
                            self.ensure_thumbnail(ctx, &tid, s, &s.camera);
                            card_frame().show(ui, |ui| {
                                ui.set_width(card_w);
                                ui.vertical(|ui| {
                                    self.image_or_placeholder(ui, &tid, egui::vec2(card_w, img_h), &s.name);
                                    ui.add_space(2.0);
                                    ui.label(RichText::new(&s.name).family(display_font()).size(18.0).color(C_TEXT));
                                    ui.label(RichText::new(format!("{} · palette {}", s.formula.name(), s.palette_name)).size(11.0).color(C_CYAN));
                                    ui.label(RichText::new(truncate_text(&s.description, 118)).size(12.0).color(C_DIM));
                                    ui.label(RichText::new(s.formula.limits()).size(10.8).color(C_DIM));
                                    ui.add_space(3.0);
                                    let active = self.is_2d() && self.two_d_scenes.iter().position(|x| x.formula == self.scene.formula) == Some(i);
                                    let label = if active { "Current scene · reopen" } else { "Open 2D scene" };
                                    if ui.add(egui::Button::new(RichText::new(label).color(C_BG).strong()).fill(C_CYAN)).clicked() {
                                        pick = Some(i);
                                    }
                                });
                            });
                            if (i + 1) % cols == 0 {
                                ui.end_row();
                            }
                        }
                    });
                });
                if self.is_2d() {
                    ui.add_space(4.0);
                    dim(ui, "To return to the 3D worlds, use the World menu in the top toolbar. Your 3D working scene stays saved in the project until you overwrite it.");
                }
            });
        if let Some(i) = pick {
            self.preview_2d_scene(i);
            self.modal = Modal::None;
        }
        if !open {
            self.close_modal();
        }
    }

    // ------------------------------------------------------------------
    // Journeys
    // ------------------------------------------------------------------
    fn journeys_modal_ui(&mut self, ctx: &egui::Context) {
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
            self.toggle_journey_loop(i);
        }
        if let Some(i) = load {
            self.load_journey(i);
        }
        if let Some(i) = delete {
            self.delete_journey(i);
        }
        if start_record {
            self.close_modal();
            self.start_recording(ctx);
        }
        if !open {
            self.close_modal();
        }
    }

    // ------------------------------------------------------------------
    // Blend presets
    // ------------------------------------------------------------------
    fn blend_modal_ui(&mut self, ctx: &egui::Context) {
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
            self.apply_blend();
        } else if !open || close_after {
            self.close_modal();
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
