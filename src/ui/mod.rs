//! Core interface: theme, helpers, toolbar, viewport, overlays and routing.

pub(crate) mod gallery;
pub(crate) mod hud;
pub(crate) mod modals;
pub(crate) mod panels;
pub(crate) mod timeline;

// Core interface: theme, toolbar, viewport, HUD, world sidebar, timeline.

use crate::app::*;
pub(crate) use crate::commands::{AppCommand, TimelineCommand};
use crate::gpu::FractalCallback;
use crate::model::*;
use crate::navigation::NavMode;
use crate::worlds;
use eframe::egui;
use egui::text::{LayoutJob, TextFormat};
use egui::{Align2, Color32, FontFamily, FontId, Id, Order, RichText, Stroke};
use glam::{Vec2, Vec3};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub(crate) const C_BG: Color32 = Color32::from_rgb(10, 9, 19);
pub(crate) const C_PANEL: Color32 = Color32::from_rgb(14, 12, 25);
pub(crate) const C_CARD: Color32 = Color32::from_rgb(22, 19, 38);
pub(crate) const C_CARD_HI: Color32 = Color32::from_rgb(31, 27, 54);
pub(crate) const C_TEXT: Color32 = Color32::from_rgb(229, 226, 240);
pub(crate) const C_DIM: Color32 = Color32::from_rgb(158, 152, 184);
pub(crate) const C_CYAN: Color32 = Color32::from_rgb(96, 224, 240);
pub(crate) const C_VIOLET: Color32 = Color32::from_rgb(170, 132, 255);
pub(crate) const C_GOLD: Color32 = Color32::from_rgb(255, 208, 128);
pub(crate) const C_WARN: Color32 = Color32::from_rgb(255, 190, 100);
pub(crate) const C_DANGER: Color32 = Color32::from_rgb(255, 112, 100);
pub(crate) const C_LINE: Color32 = Color32::from_rgb(52, 44, 86);

pub(crate) fn display_font() -> FontFamily {
    FontFamily::Name(Arc::from(DISPLAY_FONT))
}

pub(crate) fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "fraunces".to_owned(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../../assets/fonts/Fraunces.ttf"
        ))),
    );
    fonts.font_data.insert(
        "nunito".to_owned(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../../assets/fonts/NunitoSans.ttf"
        ))),
    );
    // Interface face first, then the bundled egui fonts. Hack adds arrows,
    // diamonds and other technical symbols that Nunito/Fraunces lack; the
    // emoji font supplies stars and transport glyphs.
    let display = fonts
        .families
        .entry(FontFamily::Name(Arc::from(DISPLAY_FONT)))
        .or_default();
    display.clear();
    display.extend([
        "fraunces".into(),
        "nunito".into(),
        "Hack".into(),
        "NotoEmoji-Regular".into(),
        "emoji-icon-font".into(),
    ]);
    if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        list.insert(0, "nunito".into());
        for key in ["Hack", "NotoEmoji-Regular", "emoji-icon-font"] {
            if !list.iter().any(|f| f == key) {
                list.push(key.into());
            }
        }
    }
    if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
        list.push("nunito".into());
    }
    ctx.set_fonts(fonts);
}

pub(crate) fn setup_style(ctx: &egui::Context, settings: &AppSettings) {
    let mut style = (*ctx.style()).clone();
    style
        .text_styles
        .insert(egui::TextStyle::Heading, FontId::new(23.0, display_font()));
    style.text_styles.insert(
        egui::TextStyle::Body,
        FontId::new(14.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        FontId::new(13.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Small,
        FontId::new(11.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Monospace,
        FontId::new(12.5, FontFamily::Monospace),
    );
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(9.0, 5.0);
    style.spacing.slider_width = 145.0;
    style.spacing.interact_size = egui::vec2(40.0, 22.0);
    style.animation_time = if settings.reduced_motion { 0.0 } else { 0.14 };
    let mut v = egui::Visuals::dark();
    let hc = settings.high_contrast;
    v.override_text_color = Some(if hc {
        Color32::from_rgb(255, 255, 255)
    } else {
        C_TEXT
    });
    v.panel_fill = if hc {
        Color32::from_rgb(4, 5, 9)
    } else {
        C_PANEL
    };
    v.window_fill = if hc {
        Color32::from_rgb(8, 9, 16)
    } else {
        Color32::from_rgb(16, 14, 29)
    };
    v.window_stroke = Stroke::new(1.0_f32, if hc { C_CYAN } else { C_LINE });
    v.faint_bg_color = if hc {
        Color32::from_rgb(18, 20, 30)
    } else {
        Color32::from_rgb(20, 18, 35)
    };
    v.extreme_bg_color = Color32::from_rgb(7, 6, 13);
    v.selection.bg_fill = if hc {
        Color32::from_rgb(20, 110, 150)
    } else {
        Color32::from_rgb(56, 46, 112)
    };
    v.selection.stroke = Stroke::new(1.0_f32, if hc { Color32::WHITE } else { C_CYAN });
    v.hyperlink_color = if hc {
        Color32::from_rgb(140, 240, 255)
    } else {
        C_CYAN
    };
    v.warn_fg_color = C_WARN;
    v.error_fg_color = C_DANGER;
    v.widgets.noninteractive.bg_fill = if hc {
        Color32::from_rgb(12, 14, 22)
    } else {
        C_PANEL
    };
    v.widgets.noninteractive.bg_stroke = Stroke::new(
        1.0_f32,
        if hc {
            Color32::from_rgb(110, 120, 150)
        } else {
            Color32::from_rgb(38, 33, 64)
        },
    );
    v.widgets.inactive.bg_fill = if hc {
        Color32::from_rgb(24, 28, 42)
    } else {
        Color32::from_rgb(26, 23, 45)
    };
    v.widgets.inactive.weak_bg_fill = if hc {
        Color32::from_rgb(22, 25, 38)
    } else {
        Color32::from_rgb(24, 21, 42)
    };
    v.widgets.inactive.bg_stroke = Stroke::new(
        1.0_f32,
        if hc {
            Color32::from_rgb(120, 130, 160)
        } else {
            Color32::from_rgb(52, 46, 84)
        },
    );
    v.widgets.hovered.bg_fill = if hc {
        Color32::from_rgb(36, 46, 66)
    } else {
        Color32::from_rgb(40, 35, 68)
    };
    v.widgets.hovered.weak_bg_fill = v.widgets.hovered.bg_fill;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, C_CYAN);
    v.widgets.active.bg_fill = if hc {
        Color32::from_rgb(22, 96, 128)
    } else {
        Color32::from_rgb(52, 66, 112)
    };
    v.widgets.active.weak_bg_fill = v.widgets.active.bg_fill;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, C_CYAN);
    style.visuals = v;
    ctx.set_style(style);
}

// ---------------------------------------------------------------------------
// Small UI helpers shared with other UI modules
// ---------------------------------------------------------------------------

pub(crate) fn h2(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .family(display_font())
            .size(19.0)
            .color(C_GOLD),
    );
}

pub(crate) fn section(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(text).size(11.5).strong().color(C_CYAN));
    ui.separator();
}

pub(crate) fn dim(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(12.0).color(C_DIM));
}

pub(crate) fn card_frame() -> egui::Frame {
    egui::Frame::default()
        .fill(C_CARD)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(44, 38, 76)))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .corner_radius(egui::CornerRadius::same(10))
}

pub(crate) fn glass_frame() -> egui::Frame {
    egui::Frame::default()
        .fill(Color32::from_rgba_unmultiplied(9, 8, 18, 224))
        .stroke(Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(110, 96, 170, 130),
        ))
        .inner_margin(egui::Margin::symmetric(12, 9))
        .corner_radius(egui::CornerRadius::same(12))
}

/// One label + slider row inside a two-column Grid. Caller ends the row.
pub(crate) fn srow(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
) -> bool {
    ui.label(RichText::new(label).size(12.5).color(C_DIM));
    let r = ui.add(
        egui::Slider::new(value, range)
            .suffix(suffix)
            .max_decimals(3),
    );
    r.changed()
}

pub(crate) fn srow_int(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    suffix: &str,
) -> bool {
    ui.label(RichText::new(label).size(12.5).color(C_DIM));
    let r = ui.add(egui::Slider::new(value, range).suffix(suffix));
    r.changed()
}

pub(crate) fn crow(ui: &mut egui::Ui, label: &str, color: &mut [f32; 3]) -> bool {
    ui.label(RichText::new(label).size(12.5).color(C_DIM));
    ui.color_edit_button_rgb(color).changed()
}

pub(crate) fn vec3_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut [f32; 3],
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
    speed: f32,
) -> bool {
    ui.label(RichText::new(label).size(12.5).color(C_DIM));
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for v in value.iter_mut() {
            let r = ui.add(
                egui::DragValue::new(v)
                    .range(range.clone())
                    .speed(speed)
                    .suffix(suffix)
                    .max_decimals(2),
            );
            changed |= r.changed();
        }
    });
    changed
}

pub(crate) fn button(ui: &mut egui::Ui, label: &str) -> bool {
    ui.button(label).clicked()
}

pub(crate) fn truncate_text(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

pub(crate) fn text_field(ui: &mut egui::Ui, value: &mut String, hint: &str, width: f32) -> bool {
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(hint)
            .desired_width(width),
    )
    .changed()
}

// ---------------------------------------------------------------------------
// build_ui
// ---------------------------------------------------------------------------

impl FractalOdysseyApp {
    pub(crate) fn build_ui(&mut self, ctx: &egui::Context) {
        self.typing_last_frame = false;
        self.handle_dropped_files(ctx);
        let hide_chrome = self.ui_hidden || self.ambient_active;
        if !hide_chrome {
            self.toolbar_ui(ctx);
            if self.left_open {
                self.left_panel_ui(ctx);
            }
            if self.right_open {
                self.right_panel_ui(ctx);
            }
            let show_timeline = self.recording.is_some()
                || (self.mode == NavMode::Cinematic && !self.is_2d())
                || self.modal == Modal::Capture
                || self
                    .active_export
                    .as_ref()
                    .map(|j| j.handle.is_some())
                    .unwrap_or(false);
            if show_timeline {
                self.timeline_panel_ui(ctx);
            }
        }
        self.central_ui(ctx);
        self.overlays_ui(ctx);
        if !hide_chrome && self.modal != Modal::None {
            self.modal_ui(ctx);
        }
        self.custom_formula_editor_window(ctx);
        self.typing_last_frame = ctx.wants_keyboard_input();
    }

    /// Drag-and-drop import: PNG stills with embedded `SceneDocument` metadata
    /// and JSON scene documents. Errors are shown as a toast; nothing panics.
    pub(crate) fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if dropped.is_empty() {
            return;
        }
        let mut handled = 0usize;
        for file in dropped {
            let Some(path) = file.path.clone() else {
                continue;
            };
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let label = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file")
                .to_string();
            let doc = match ext.as_str() {
                "png" => crate::export::read_scene_document_from_png(&path)
                    .map_err(|e| format!("{label}: {e}")),
                "json" => {
                    crate::storage::load_scene_document(&path).map_err(|e| format!("{label}: {e}"))
                }
                _ => continue,
            };
            match doc {
                Ok(mut doc) => {
                    let fixes = doc.validate();
                    match doc.custom_formula.clone() {
                        Some(cf) => self.dispatch(
                            ctx,
                            AppCommand::SetCustomFormula {
                                name: cf.name,
                                source: cf.source,
                            },
                        ),
                        None => self.dispatch(ctx, AppCommand::ClearCustomFormula),
                    }
                    let note = if fixes.is_empty() {
                        format!("Imported scene from {label}")
                    } else {
                        format!(
                            "Imported scene from {label} ({} values clamped)",
                            fixes.len()
                        )
                    };
                    self.dispatch(
                        ctx,
                        AppCommand::ApplyScenePatch {
                            summary: note.clone(),
                            scene: Box::new(doc.scene),
                        },
                    );
                    self.toast(format!("{note}."));
                    handled += 1;
                }
                Err(e) => self.toast(format!("Could not import dropped file: {e}")),
            }
        }
        if handled > 0 {
            self.hint_until = Instant::now() + Duration::from_secs(3);
        }
    }

    pub(crate) fn toolbar_ui(&mut self, ctx: &egui::Context) {
        let frame = egui::Frame::default()
            .fill(C_PANEL)
            .inner_margin(egui::Margin::symmetric(12, 7))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(38, 33, 64)));
        egui::TopBottomPanel::top("toolbar")
            .frame(frame)
            .show(ctx, |ui| {
                let mut pick_world: Option<String> = None;
                let mut pick_mode: Option<NavMode> = None;
                let mut pick_quality: Option<QualityPreset> = None;
                let mut pending_modal: Option<Modal> = None;
                let mut ambient_clicked = false;
                let mut toggle_left = false;
                let mut toggle_right = false;
                let mut open_formula_editor = false;
                let mut reload_worlds = false;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("FRACTAL ODYSSEY")
                            .family(display_font())
                            .size(20.0)
                            .color(C_GOLD),
                    );
                    ui.label(RichText::new("Infinite Worlds").size(11.0).color(C_DIM));
                    ui.add_space(6.0);
                    ui.separator();
                    // World preset
                    let world_label = truncate_text(&self.active_world_name(), 22);
                    egui::ComboBox::from_id_salt("world_combo")
                        .width(172.0)
                        .selected_text(RichText::new(format!("World · {world_label}")).size(13.0))
                        .show_ui(ui, |ui| {
                            for (id, name, custom) in self.all_world_ids() {
                                let label = if custom { format!("★ {name}") } else { name };
                                if ui
                                    .selectable_label(self.active_world_id == id, label)
                                    .clicked()
                                {
                                    pick_world = Some(id);
                                }
                            }
                        })
                        .response
                        .on_hover_text(
                            "Switch between the nine curated worlds and your saved favorites.",
                        );
                    // Navigation mode
                    ui.add_enabled_ui(!self.is_2d(), |ui| {
                        egui::ComboBox::from_id_salt("mode_combo")
                            .width(148.0)
                            .selected_text(
                                RichText::new(format!("Mode · {}", self.mode.name())).size(13.0),
                            )
                            .show_ui(ui, |ui| {
                                for m in NavMode::ALL {
                                    if ui
                                        .selectable_label(self.mode == m, m.name())
                                        .on_hover_text(m.description())
                                        .clicked()
                                    {
                                        pick_mode = Some(m);
                                    }
                                }
                            });
                    });
                    // Quality
                    egui::ComboBox::from_id_salt("quality_combo")
                        .width(112.0)
                        .selected_text(
                            RichText::new(format!("Quality · {}", self.settings.quality.name()))
                                .size(13.0),
                        )
                        .show_ui(ui, |ui| {
                            for q in QualityPreset::ALL {
                                if ui
                                    .selectable_label(self.settings.quality == q, q.name())
                                    .on_hover_text(q.description())
                                    .clicked()
                                {
                                    pick_quality = Some(q);
                                }
                            }
                        });
                    toggle_left = ui
                        .selectable_label(self.left_open, "Worlds")
                        .on_hover_text("Show or hide the world browser (collapsed by default).")
                        .clicked();
                    toggle_right = ui
                        .selectable_label(self.right_open, "Inspector")
                        .on_hover_text("Show or hide the sculpting inspector.")
                        .clicked();
                    if ui
                        .button("Gallery")
                        .on_hover_text(
                            "Local gallery of worlds, thumbnails, descriptions and bookmarks.",
                        )
                        .clicked()
                    {
                        pending_modal = Some(Modal::Gallery);
                    }
                    let exp_running = self
                        .active_export
                        .as_ref()
                        .map(|j| j.handle.is_some())
                        .unwrap_or(false);
                    let exp_frac = self
                        .active_export
                        .as_ref()
                        .map(|j| j.control.snapshot().fraction)
                        .unwrap_or(0.0);
                    let cap_label = if exp_running {
                        format!("Capture {:.0}%", exp_frac * 100.0)
                    } else {
                        "Capture".to_string()
                    };
                    if ui
                        .button(&cap_label)
                        .on_hover_text(
                            "Capture Studio: PNG stills, frame sequences and FFmpeg video.",
                        )
                        .clicked()
                    {
                        pending_modal = Some(Modal::Capture);
                    }
                    if ui
                        .button("AI Lab")
                        .on_hover_text("AI Fractal Lab: invent new genome or custom-WGSL fractals.")
                        .clicked()
                    {
                        pending_modal = Some(Modal::AiLab);
                    }
                    ui.menu_button("More ▾", |ui| {
                        ui.set_min_width(220.0);
                        if ui.button("2D Fractal Gallery").clicked() {
                            pending_modal = Some(Modal::TwoD);
                        }
                        if ui.button("Journeys").clicked() {
                            pending_modal = Some(Modal::Journeys);
                        }
                        if ui.button("Blend Presets").clicked() {
                            pending_modal = Some(Modal::Blend);
                        }
                        if ui.button("AI Lab").clicked() {
                            pending_modal = Some(Modal::AiLab);
                        }
                        if ui.button("AI Director").clicked() {
                            pending_modal = Some(Modal::Ai);
                        }
                        if ui.button("Custom WGSL Formula…").clicked() {
                            open_formula_editor = true;
                        }
                        if ui.button("Reload User Worlds").clicked() {
                            reload_worlds = true;
                        }
                        ui.separator();
                        if ui.button("Settings & Key Bindings").clicked() {
                            pending_modal = Some(Modal::Settings);
                        }
                        if ui.button("Tutorial & Help").clicked() {
                            pending_modal = Some(Modal::Tutorial);
                        }
                        ui.separator();
                        if ui.button("Hide Interface (H)").clicked() {
                            self.ui_hidden = true;
                            self.hint_until = Instant::now() + Duration::from_secs(3);
                        }
                        if ui.button("Toggle Fullscreen (F11)").clicked() {
                            self.toggle_fullscreen(ctx);
                        }
                    });
                    ambient_clicked = ui
                        .selectable_label(false, "Ambient")
                        .on_hover_text(
                            "Hide all controls and drift slowly in fullscreen. Esc exits.",
                        )
                        .clicked();
                });
                if let Some(id) = pick_world {
                    self.dispatch(ctx, AppCommand::LoadWorld(id));
                }
                if let Some(m) = pick_mode {
                    self.dispatch(ctx, AppCommand::SetMode(m));
                }
                if let Some(q) = pick_quality {
                    self.dispatch(ctx, AppCommand::SetQuality(q));
                }
                if open_formula_editor {
                    self.open_custom_formula_editor(ctx);
                }
                if reload_worlds {
                    let _ = worlds::reload_user_worlds();
                    self.curated = worlds::all_worlds();
                    self.refresh_world_cache();
                    let errs = worlds::user_world_errors();
                    if errs.is_empty() {
                        self.toast(format!(
                            "World presets reloaded: {} available.",
                            self.curated.len()
                        ));
                    } else {
                        self.toast(format!(
                            "World presets reloaded with {} issue(s): {}",
                            errs.len(),
                            errs.first().cloned().unwrap_or_default()
                        ));
                    }
                }
                if toggle_left {
                    self.left_open = !self.left_open;
                }
                if toggle_right {
                    self.right_open = !self.right_open;
                }
                if let Some(modal) = pending_modal {
                    self.open_modal(ctx, modal);
                }
                if ambient_clicked {
                    self.toggle_ambient(ctx);
                }
            });
    }

    pub(crate) fn left_panel_ui(&mut self, ctx: &egui::Context) {
        let frame = egui::Frame::default()
            .fill(C_PANEL)
            .inner_margin(egui::Margin::symmetric(12, 10))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(38, 33, 64)));
        egui::SidePanel::left("world_browser")
            .resizable(true)
            .default_width(292.0)
            .width_range(250.0..=420.0)
            .frame(frame)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    h2(ui, "Wander");
                    dim(ui, "Curated worlds and your saved favorites. Pick one to fly.");
                    ui.add_space(4.0);
                    let mut pick: Option<String> = None;
                    let mut worlds_list: Vec<WorldPreset> = self.curated.clone();
                    worlds_list.extend(self.project.custom_worlds.iter().cloned());
                    for w in &worlds_list {
                        let selected = self.active_world_id == w.id;
                        let fill = if selected { C_CARD_HI } else { C_CARD };
                        let stroke = Stroke::new(1.0_f32, if selected { C_CYAN } else { Color32::from_rgb(42, 36, 72) });
                        let resp = egui::Frame::default()
                            .fill(fill)
                            .stroke(stroke)
                            .inner_margin(egui::Margin::symmetric(10, 7))
                            .corner_radius(egui::CornerRadius::same(9))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(if w.custom { "★" } else { "◆" }).color(if w.custom { C_GOLD } else { C_VIOLET }).size(12.0));
                                    ui.label(RichText::new(&w.name).strong().size(13.5).color(C_TEXT));
                                    if w.scene.ai_fractal.is_some() {
                                        ui.label(RichText::new("AI").strong().size(10.5).color(C_BG).background_color(C_CYAN));
                                    }
                                });
                                ui.label(RichText::new(w.scene.formula.name()).size(11.0).color(C_DIM));
                            })
                            .response
                            .interact(egui::Sense::click());
                        if resp.on_hover_text(&w.blurb).clicked() {
                            pick = Some(w.id.clone());
                        }
                        ui.add_space(5.0);
                    }
                    if let Some(id) = pick {
                        self.dispatch(ctx, AppCommand::LoadWorld(id));
                    }

                    section(ui, "SURPRISE ME");
                    dim(ui, "Bounded random worlds. Lock what you want to keep, then let the dice roll a new formula, shape, palette and camera.");
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        for (label, get) in worlds::RandomLocks::ALL {
                            let locked = (get)(&mut self.random_locks);
                            ui.checkbox(locked, label);
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Seed").size(12.0).color(C_DIM));
                        text_field(ui, &mut self.random_seed, "auto", 130.0);
                    });
                    let surprise = ui
                        .add_sized([ui.available_width(), 32.0], egui::Button::new(RichText::new("★  Surprise Me").size(14.0).color(C_BG).strong()).fill(C_GOLD))
                        .on_hover_text("Generate a bounded world and frame it automatically. Undo with Ctrl+Z if you prefer the last one.")
                        .clicked();
                    if surprise {
                        self.dispatch(ctx, AppCommand::SurpriseMe);
                    }
                    section(ui, "SAVE CURRENT WORLD");
                    ui.horizontal(|ui| {
                        text_field(ui, &mut self.favorite_name, "optional name", 160.0);
                        if ui.button("★ Favorite").on_hover_text("Save the current scene and camera to your Gallery with a rendered thumbnail.").clicked() {
                            self.dispatch(ctx, AppCommand::SaveFavorite);
                        }
                    });
                    dim(ui, "Favorites appear in the Gallery and the world list. Each gets a rendered thumbnail.");

                    section(ui, "BOOKMARKS HERE");
                    let active = self.active_world_id.clone();
                    let bookmarks: Vec<(usize, Bookmark)> = self
                        .project
                        .bookmarks
                        .iter()
                        .cloned()
                        .enumerate()
                        .filter(|(_, b)| b.world_id == active || b.world_id == self.scene.id)
                        .collect();
                    if bookmarks.is_empty() {
                        dim(ui, "No bookmarks in this world yet. Save one from the Camera tab.");
                    } else {
                        let mut goto: Option<usize> = None;
                        for (i, bm) in bookmarks.iter().rev().take(12) {
                            ui.horizontal(|ui| {
                                if ui.small_button("Go").clicked() {
                                    goto = Some(*i);
                                }
                                ui.label(RichText::new(&bm.name).size(12.5));
                            });
                        }
                        if let Some(i) = goto {
                            self.dispatch(ctx, AppCommand::GotoBookmark(i));
                        }
                    }
                });
            });
    }

    pub(crate) fn central_ui(&mut self, ctx: &egui::Context) {
        let frame = egui::Frame::default().fill(Color32::BLACK);
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            let rect = ui.available_rect_before_wrap();
            if rect.width() < 8.0 || rect.height() < 8.0 {
                return;
            }
            let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());
            self.viewport_rect = rect;
            self.handle_viewport_input(ctx, &response, rect);
            let ppp = ctx.pixels_per_point();
            let px = [
                ((rect.width() * ppp).round() as u32).max(1),
                ((rect.height() * ppp).round() as u32).max(1),
            ];
            let origin = [
                (rect.min.x * ppp).round().max(0.0) as u32,
                (rect.min.y * ppp).round().max(0.0) as u32,
            ];
            let req = self.make_viewport_request(px, origin);
            ui.painter().add(egui_wgpu::Callback::new_paint_callback(
                rect,
                FractalCallback { request: req },
            ));
            if !self.ui_hidden && !self.ambient_active && self.settings.show_hud {
                self.paint_hud(ui, rect);
            }
            if self.modal == Modal::None && self.scene.formula.is_2d() && !self.ui_hidden {
                let hint =
                    "2D GALLERY  ·  drag to pan  ·  wheel or Space/Ctrl to zoom  ·  R resets view";
                let pos = egui::pos2(rect.center().x, rect.max.y - 16.0);
                let galley = ui.painter().layout_no_wrap(
                    hint.to_string(),
                    FontId::new(12.0, FontFamily::Proportional),
                    C_DIM,
                );
                let bg = egui::Rect::from_center_size(pos, galley.size() + egui::vec2(18.0, 10.0));
                ui.painter().rect_filled(
                    bg,
                    egui::CornerRadius::same(8),
                    Color32::from_rgba_unmultiplied(8, 8, 16, 190),
                );
                ui.painter()
                    .galley(egui::pos2(bg.min.x + 9.0, bg.min.y + 5.0), galley, C_DIM);
            }
        });
    }

    pub(crate) fn handle_viewport_input(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
        rect: egui::Rect,
    ) {
        if self.modal != Modal::None || self.ambient_active {
            return;
        }
        if response.clicked() || response.dragged() {
            if let Some(id) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
        }
        if self.is_2d() {
            if response.dragged_by(egui::PointerButton::Primary)
                || response.dragged_by(egui::PointerButton::Secondary)
            {
                let d = response.drag_delta();
                let span = 3.2 / self.scene.fractal.zoom_2d.clamp(-2.0, 16.0).exp2();
                let aspect = (rect.width() / rect.height().max(1.0)).max(0.2);
                let dx = -d.x * (span * aspect / rect.width().max(1.0));
                let dy = d.y * (span / rect.height().max(1.0));
                self.scene.camera.pan_2d(dx, dy);
                self.scene.camera.position[0] = self.scene.camera.position[0].clamp(-8.0, 8.0);
                self.scene.camera.position[1] = self.scene.camera.position[1].clamp(-8.0, 8.0);
            }
        } else if self.pointer_locked {
            // X11/XWayland uses a confined cursor: read cursor deltas and skip
            // the one delta created by our own recenter warp. Wayland uses a
            // locked relative pointer: read its raw device deltas, and fall
            // back to cursor deltas if the compositor sends only those.
            let (raw, delta, cursor) = ctx.input(|i| {
                (
                    i.pointer.motion(),
                    i.pointer.delta(),
                    i.pointer.latest_pos(),
                )
            });
            let d = if self.pointer_lock_confined {
                // The recenter warp is applied at the end of the previous frame,
                // so its pointer delta arrives one frame later, with the cursor
                // now at the viewport centre. Skip that one delta.
                let mut warp_delta = false;
                if self.look_warp_pending {
                    if let Some(p) = cursor {
                        if (p - rect.center()).length() < 4.0 {
                            self.look_warp_pending = false;
                            warp_delta = true;
                        }
                    }
                }
                if warp_delta {
                    egui::Vec2::ZERO
                } else {
                    delta
                }
            } else {
                raw.unwrap_or(delta)
            };
            if d != egui::Vec2::ZERO {
                let clamp = 150.0;
                let dx = d.x.clamp(-clamp, clamp);
                let dy = d.y.clamp(-clamp, clamp);
                if self.mode == NavMode::FreeFlight
                    || self.mode == NavMode::PrecisionDive
                    || (self.mode == NavMode::Cinematic && self.timeline.manual_edit)
                {
                    self.apply_look_delta(dx, dy);
                }
            }
            if self.pointer_lock_confined {
                let center = rect.center();
                let p = cursor.unwrap_or(center);
                if (p.x - center.x).abs() > (rect.width() * 0.24).max(40.0)
                    || (p.y - center.y).abs() > (rect.height() * 0.24).max(40.0)
                {
                    self.recenter_captured_pointer(ctx);
                }
            }
        } else {
            match self.mode {
                NavMode::FreeFlight | NavMode::PrecisionDive => {
                    if response.dragged_by(egui::PointerButton::Secondary)
                        || response.dragged_by(egui::PointerButton::Middle)
                    {
                        let d = response.drag_delta();
                        self.apply_look_delta(d.x, d.y);
                    }
                }
                NavMode::Cinematic if self.timeline.manual_edit => {
                    if response.dragged_by(egui::PointerButton::Secondary)
                        || response.dragged_by(egui::PointerButton::Middle)
                    {
                        let d = response.drag_delta();
                        self.apply_look_delta(d.x, d.y);
                    }
                }
                NavMode::Orbit => {
                    if response.dragged_by(egui::PointerButton::Primary) {
                        let d = response.drag_delta();
                        self.orbit.orbit(d.x, d.y, self.settings.mouse_sensitivity);
                        let base = self.scene.camera.clone();
                        let pose = self.orbit.pose(&base);
                        self.dispatch(ctx, AppCommand::SetCamera(Box::new(pose)));
                    } else if response.dragged_by(egui::PointerButton::Secondary) {
                        let d = response.drag_delta();
                        if self.orbit.locked {
                            self.toast("Orbit target is locked. Clear 'Lock target' in the Camera tab to pan freely.");
                        } else {
                            self.orbit.pan(d.x, d.y, self.settings.mouse_sensitivity);
                            let base = self.scene.camera.clone();
                            let pose = self.orbit.pose(&base);
                            self.dispatch(ctx, AppCommand::SetCamera(Box::new(pose)));
                        }
                    }
                    if response.double_clicked() {
                        if let Some(pos) = response.interact_pointer_pos() {
                            let uv = Vec2::new(
                                ((pos.x - rect.min.x) / rect.width().max(1.0)).clamp(0.0, 1.0),
                                ((pos.y - rect.min.y) / rect.height().max(1.0)).clamp(0.0, 1.0),
                            );
                            let aspect = (rect.width() / rect.height().max(1.0)).max(0.2);
                            match crate::navigation::trace_feature(&self.scene.camera, uv, aspect, &self.scene) {
                                Some(target) => {
                                    let keep_lock = self.orbit.locked;
                                    self.orbit = crate::navigation::OrbitState::from_pose(&self.scene.camera, target);
                                    self.orbit.locked = keep_lock;
                                    self.toast("Orbit target picked. Drag to circle it.");
                                }
                                None => self.toast("No visible feature on that ray. Double-click closer to the centre or move nearer."),
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if response.hovered() {
            let (scroll, fine, coarse) =
                ctx.input(|i| (i.smooth_scroll_delta.y, i.modifiers.shift, i.modifiers.ctrl));
            let s = scroll;
            if s.abs() > 0.001 {
                if self.is_2d() {
                    let mut fractal = self.scene.fractal.clone();
                    fractal.zoom_2d = (fractal.zoom_2d
                        + s * if fine || coarse { 0.0007 } else { 0.0022 })
                    .clamp(-2.0, 16.0);
                    self.dispatch(ctx, AppCommand::SetFractal(Box::new(fractal)));
                } else {
                    match self.mode {
                        NavMode::FreeFlight | NavMode::PrecisionDive => {
                            let mut settings = self.settings.clone();
                            settings.base_speed =
                                (settings.base_speed * (s * 0.0015).exp()).clamp(0.05, 30.0);
                            self.dispatch(ctx, AppCommand::SetSettings(Box::new(settings)));
                        }
                        NavMode::Orbit => {
                            self.orbit.zoom(s);
                            let base = self.scene.camera.clone();
                            let pose = self.orbit.pose(&base);
                            self.dispatch(ctx, AppCommand::SetCamera(Box::new(pose)));
                        }
                        NavMode::Guided => {
                            self.guided_speed =
                                (self.guided_speed * (s * 0.001).exp()).clamp(0.1, 4.0);
                        }
                        NavMode::Cinematic => {
                            if self.timeline.keys.len() >= 2 {
                                let dur = self.timeline.effective_duration();
                                let time = (self.timeline.time + s * 0.01).clamp(0.0, dur);
                                self.dispatch(
                                    ctx,
                                    AppCommand::Timeline(TimelineCommand::SetTime(time)),
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn overlays_ui(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        let hide_chrome = self.ui_hidden || self.ambient_active;
        if !hide_chrome
            && self.mode == NavMode::Guided
            && self.modal == Modal::None
            && self.recording.is_none()
            && !self.is_2d()
        {
            egui::Area::new(Id::new("guided_bar"))
                .anchor(Align2::CENTER_BOTTOM, [0.0, -16.0])
                .order(Order::Foreground)
                .show(ctx, |ui| {
                    glass_frame().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("GUIDED").strong().color(C_CYAN).size(12.0));
                            ui.label(RichText::new(truncate_text(&self.guided_name, 26)).color(C_TEXT));
                            if ui.button(if self.guided_playing { "⏸ Pause" } else { "▶ Play" }).clicked() {
                                self.guided_playing = !self.guided_playing;
                            }
                            if ui.button("⏮ Rewind").clicked() {
                                self.guided_time = 0.0;
                            }
                            ui.label(RichText::new("Speed").size(12.0).color(C_DIM));
                            ui.add(egui::Slider::new(&mut self.guided_speed, 0.1..=3.0).show_value(true).max_decimals(2));
                            ui.label(
                                RichText::new(format!("{:.1}/{:.1}s", self.guided_time, self.guided_duration))
                                    .monospace()
                                    .size(11.5)
                                    .color(C_DIM),
                            );
                            if ui.button("Take control").on_hover_text("Leave the guided path and fly yourself. You can also press any movement key.").clicked() {
                                self.dispatch(ctx, AppCommand::SetMode(NavMode::FreeFlight));
                            }
                        });
                    });
                });
        }
        if now < self.hint_until && (self.ambient_active || self.ui_hidden) {
            let text = if self.ambient_active {
                if self.ambient_paused {
                    "AMBIENT MODE — paused · Space resumes drift · Esc exits"
                } else {
                    "AMBIENT MODE — Space pauses drift · Esc exits"
                }
            } else {
                "Interface hidden · press H or Esc to restore controls · F11 fullscreen"
            };
            egui::Area::new(Id::new("hint_bar"))
                .anchor(Align2::CENTER_BOTTOM, [0.0, -26.0])
                .order(Order::Foreground)
                .interactable(false)
                .show(ctx, |ui| {
                    glass_frame().show(ui, |ui| {
                        ui.label(RichText::new(text).size(12.5).color(C_TEXT));
                    });
                });
        }
        if let Some((msg, when)) = self.toast_msg.clone() {
            let age = now.duration_since(when).as_secs_f32();
            if age < 6.0 {
                let alpha = if age > 5.0 {
                    ((6.0 - age) * 255.0) as u8
                } else {
                    255
                };
                egui::Area::new(Id::new("toast"))
                    .anchor(Align2::CENTER_TOP, [0.0, 64.0])
                    .order(Order::Foreground)
                    .interactable(false)
                    .show(ctx, |ui| {
                        egui::Frame::default()
                            .fill(Color32::from_rgba_unmultiplied(16, 14, 30, alpha.min(238)))
                            .stroke(Stroke::new(
                                1.0_f32,
                                Color32::from_rgba_unmultiplied(120, 104, 190, 180),
                            ))
                            .inner_margin(egui::Margin::symmetric(14, 8))
                            .corner_radius(egui::CornerRadius::same(10))
                            .show(ui, |ui| {
                                ui.set_max_width(640.0);
                                ui.label(RichText::new(&msg).size(13.0).color(C_TEXT));
                            });
                    });
            } else {
                self.toast_msg = None;
            }
        }
    }
}

/// Used by the title text helper when we want a compact job preview; kept for
/// callers that need wrapped rich text without allocating a full layout job.
#[allow(dead_code)]
pub(crate) fn rich_job(text: &str) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.append(
        text,
        0.0,
        TextFormat::simple(FontId::new(12.0, FontFamily::Proportional), C_DIM),
    );
    job
}
