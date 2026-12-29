//! HUD overlay: world/mode, samples, capture and help hints.

use crate::app::*;
use crate::navigation::NavMode;
use crate::ui::*;
use eframe::egui;
use egui::{Color32, FontFamily, FontId};

impl FractalOdysseyApp {
    pub(crate) fn paint_hud(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        let p = ui.painter();
        let x = rect.min.x + 14.0;
        let y = rect.min.y + 12.0;
        let world = self.active_world_name();
        let title = truncate_text(&world, 44);
        let res_scale = self.live_samples_target;
        let mut line2 = if self.is_2d() {
            format!(
                "2D FRACTAL · {} · zoom {:.2}× · {} iterations · {:.0} fps ({:.1} ms) · samples {}/{}",
                self.scene.formula.name(),
                self.scene.fractal.zoom_2d.clamp(-2.0, 32.0).exp2(),
                self.scene.fractal.iterations,
                self.fps_smooth,
                self.frame_ms_smooth,
                self.live_samples_now.min(self.live_samples_target),
                res_scale
            )
        } else {
            let spd = self.velocity.length();
            let live = if self.precision.dive_scale < 0.999 && self.mode == NavMode::PrecisionDive {
                format!(
                    "{:.2} u/s (dive ×{:.2})",
                    self.settings.base_speed * self.precision.dive_scale,
                    self.precision.dive_scale
                )
            } else {
                format!(
                    "{:.2} u/s{}",
                    spd,
                    if self.settings.ghost_flight {
                        " · GHOST"
                    } else {
                        ""
                    }
                )
            };
            format!(
                "{} · {} · {} · {:.0} fps ({:.1} ms) · {}×{} · samples {}/{}",
                self.mode.short_name(),
                live,
                self.settings.quality.name(),
                self.fps_smooth,
                self.frame_ms_smooth,
                self.viewport_px[0],
                self.viewport_px[1],
                self.live_samples_now.min(self.live_samples_target),
                res_scale
            )
        };
        if self.recording.is_some() {
            line2.push_str(" · ● REC");
        }
        if let Some(job) = &self.active_export {
            if job.handle.is_some() {
                let snap = job.control.snapshot();
                line2.push_str(&format!(" · Export {:.0}%", snap.fraction * 100.0));
            }
        }
        let target = self.live_samples_target.max(1);
        let now_s = self.live_samples_now.min(target);
        let (badge, badge_color) = if now_s >= target {
            (
                format!("✓ ACCUMULATION {now_s}/{target} samples · converged"),
                C_CYAN,
            )
        } else {
            (
                format!("◐ ACCUMULATION {now_s}/{target} samples · converging…"),
                C_WARN,
            )
        };
        let mut lines: Vec<(String, FontId, Color32)> = vec![
            (title, FontId::new(19.0, display_font()), C_TEXT),
            (
                line2,
                FontId::new(12.0, FontFamily::Proportional),
                Color32::from_rgb(196, 192, 216),
            ),
            (badge, FontId::new(11.0, FontFamily::Monospace), badge_color),
        ];
        if let Some(warn) = &self.precision.warning {
            lines.push((
                warn.clone(),
                FontId::new(12.0, FontFamily::Proportional),
                C_WARN,
            ));
        }
        if self.pointer_locked {
            lines.push((
                "Mouse captured · F2 or Esc releases".into(),
                FontId::new(11.0, FontFamily::Proportional),
                C_CYAN,
            ));
        }
        if !self.pointer_locked && !self.is_2d() && self.modal == Modal::None && !self.ui_hidden {
            let help = match self.mode {
                NavMode::FreeFlight | NavMode::PrecisionDive => {
                    "WASD fly · Space/Ctrl up/down · Q/E roll · right-drag look · F2 captures mouse"
                }
                NavMode::Orbit => {
                    "Left-drag circle · right-drag pan · wheel zoom · double-click picks a target"
                }
                NavMode::Guided => "Guided playback · any movement key takes over",
                NavMode::Cinematic => {
                    "Space play/pause · scroll scrubs · bottom timeline edits keys"
                }
            };
            lines.push((
                help.into(),
                FontId::new(11.0, FontFamily::Proportional),
                C_DIM,
            ));
        }
        let pad = 11.0;
        let mut width = 0.0f32;
        for (text, font, _) in &lines {
            let g = p.layout_no_wrap(text.clone(), font.clone(), C_TEXT);
            width = width.max(g.size().x);
        }
        width = width.min((rect.width() - 28.0).max(120.0));
        let lh = 19.0;
        let mut height = pad * 2.0;
        for (i, _) in lines.iter().enumerate() {
            height += if i == 0 { 24.0 } else { lh };
        }
        let box_rect = egui::Rect::from_min_size(
            egui::pos2(x, y),
            egui::vec2(width + pad * 2.0, height + 2.0),
        );
        p.rect_filled(
            box_rect,
            egui::CornerRadius::same(12),
            Color32::from_rgba_unmultiplied(8, 8, 17, 196),
        );
        let mut ty = y + pad;
        for (i, (text, font, color)) in lines.iter().enumerate() {
            let g = p.layout(text.clone(), font.clone(), *color, width.max(40.0));
            let gh = g.size().y;
            p.galley(egui::pos2(x + pad, ty), g, *color);
            ty += if i == 0 {
                24.0
            } else {
                lh.max(gh.min(lh + 6.0))
            };
        }
    }
}
