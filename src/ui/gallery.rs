//! Gallery, 2D gallery and thumbnail cards.

use crate::app::*;
use crate::model::*;
use crate::ui::*;
use eframe::egui;
use egui::{Align2, Color32, Id, RichText, Stroke};

impl FractalOdysseyApp {
    pub(crate) fn image_or_placeholder(
        &self,
        ui: &mut egui::Ui,
        id: &str,
        size: egui::Vec2,
        label: &str,
    ) {
        if let Some(tex) = self.gallery_tex.get(id) {
            let px = tex.size();
            if px[0] == px[1] {
                // Square 128x128 probe previews stay square inside the card.
                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                let side = size.y.min(size.x);
                let img_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(side, side));
                ui.put(img_rect, egui::Image::new((tex.id(), img_rect.size())));
            } else {
                ui.add(egui::Image::new((tex.id(), size)));
            }
        } else {
            let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
            let p = ui.painter();
            p.rect_filled(
                rect,
                egui::CornerRadius::same(6),
                Color32::from_rgb(24, 20, 42),
            );
            let stripe = egui::Rect::from_min_max(
                rect.min,
                egui::pos2(rect.max.x, rect.min.y + rect.height() * 0.45),
            );
            p.rect_filled(
                stripe,
                egui::CornerRadius::same(6),
                Color32::from_rgb(44, 32, 78),
            );
            let msg = if self.gallery_failed.contains(id) {
                format!("{label} · thumbnail unavailable")
            } else if self.thumb_requested.contains(id) {
                format!("{label} · rendering thumbnail…")
            } else {
                format!("{label} · no thumbnail yet")
            };
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                msg,
                egui::FontId::new(12.0, egui::FontFamily::Proportional),
                C_DIM,
            );
            if let Some(err) = self.gallery_errors.get(id) {
                response.on_hover_text(err);
            }
        }
    }

    pub(crate) fn gallery_modal_ui(&mut self, ctx: &egui::Context) {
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
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Search").size(12.5).color(C_DIM));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.gallery_search)
                            .desired_width(240.0)
                            .hint_text("name, tag, prompt or model"),
                    );
                    if !self.gallery_search.trim().is_empty() && ui.small_button("Clear").clicked() {
                        self.gallery_search.clear();
                    }
                });
                ui.add_space(4.0);
                let query = self.gallery_search.trim().to_ascii_lowercase();
                let match_query = |w: &WorldPreset| -> bool {
                    if query.is_empty() {
                        return true;
                    }
                    w.name.to_ascii_lowercase().contains(&query)
                        || w.blurb.to_ascii_lowercase().contains(&query)
                        || w.tags.iter().any(|t| t.to_ascii_lowercase().contains(&query))
                        || w.scene.ai_fractal.as_ref().is_some_and(|s| {
                            s.prompt.to_ascii_lowercase().contains(&query)
                                || s.model.to_ascii_lowercase().contains(&query)
                                || s.tags.iter().any(|t| t.to_ascii_lowercase().contains(&query))
                        })
                };
                let mut entries: Vec<WorldPreset> = if self.gallery_filter_custom {
                    self.project.custom_worlds.iter().rev().cloned().collect()
                } else {
                    let mut v = self.curated.clone();
                    v.extend(self.project.custom_worlds.iter().cloned());
                    v
                };
                entries.retain(match_query);
                if entries.is_empty() {
                    ui.add_space(20.0);
                    ui.label(RichText::new("Your Gallery is empty.").family(display_font()).size(20.0).color(C_TEXT));
                    dim(ui, "Enter a world you like, shape it, then press ★ Favorite in the Worlds sidebar. The app renders a thumbnail and saves the current camera, material, lighting and timeline-ready guided path.");
                    ui.add_space(8.0);
                    if ui.button("★ Surprise Me with a new world").clicked() {
                        self.dispatch(ui.ctx(), AppCommand::SurpriseMe);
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
                            if let Some(spec) = &w.scene.ai_fractal {
                                self.ensure_ai_preview(ui.ctx(), &w.id, spec);
                            } else {
                                self.ensure_thumbnail(&w.id, &w.scene, &w.scene.camera);
                            }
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
                                        if w.scene.ai_fractal.is_some() {
                                            ui.label(RichText::new("AI").strong().size(10.5).color(C_BG).background_color(C_CYAN));
                                        }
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
                    self.dispatch(ctx, AppCommand::LoadWorld(id));
                    self.modal = Modal::None;
                }
                if let Some(id) = remove_id {
                    self.dispatch(ctx, AppCommand::DeleteCustomWorld(id));
                }
            });
        if !open {
            self.close_modal();
        }
    }

    pub(crate) fn two_d_modal_ui(&mut self, ctx: &egui::Context) {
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
                            self.ensure_thumbnail(&tid, s, &s.camera);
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
            self.dispatch(ctx, AppCommand::Preview2DScene(i));
            self.modal = Modal::None;
        }
        if !open {
            self.close_modal();
        }
    }
}
