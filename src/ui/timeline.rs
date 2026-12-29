//! Cinematic timeline, recording strip and capture status strip.

use crate::app::*;
use crate::navigation::NavMode;
use crate::ui::*;
use crate::worlds;
use eframe::egui;
use egui::{Align, Color32, RichText, Stroke};

impl FractalOdysseyApp {
    pub(crate) fn timeline_panel_ui(&mut self, ctx: &egui::Context) {
        let frame = egui::Frame::default()
            .fill(Color32::from_rgb(12, 11, 22))
            .inner_margin(egui::Margin::symmetric(12, 8))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(46, 40, 78)));
        egui::TopBottomPanel::bottom("timeline")
            .resizable(true)
            .default_height(172.0)
            .height_range(120.0..=300.0)
            .frame(frame)
            .show(ctx, |ui| {
                self.typing_last_frame = false;
                let exp_running = self.active_export.as_ref().map(|j| j.handle.is_some()).unwrap_or(false);
                // ---------------- Recording strip ----------------
                if self.recording.is_some() {
                    let (t, n, rec_name) = {
                        let rec = self.recording.as_ref().unwrap();
                        (rec.started.elapsed().as_secs_f32(), rec.keys.len(), rec.name.clone())
                    };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("● RECORDING FLIGHT").strong().color(C_DANGER));
                        ui.label(RichText::new(format!("{:.1}s · {n} keyframes · {}", t, truncate_text(&rec_name, 36))).color(C_TEXT));
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            if ui.add(egui::Button::new("Discard").fill(Color32::from_rgb(60, 26, 34))).clicked() {
                                self.recording = None;
                                self.toast("Recording discarded.");
                            }
                            if ui.add(egui::Button::new(RichText::new("Stop & Keep").strong().color(C_BG)).fill(C_GOLD)).clicked() {
                                self.dispatch(ctx, AppCommand::Timeline(TimelineCommand::StopRecording { install_on_timeline: true }));
                            }
                        });
                    });
                    dim(ui, "Fly with WASD / Space / Ctrl / Q / E and right-drag or F2 mouse look. Parameter edits are recorded as animation channels. Enter stops and keeps the flight.");
                    ui.add_space(6.0);
                    let w = ui.available_width().max(80.0);
                    let (bar, _) = ui.allocate_exact_size(egui::vec2(w, 6.0), egui::Sense::hover());
                    ui.painter().rect_filled(bar, egui::CornerRadius::same(3), Color32::from_rgb(34, 28, 48));
                    let frac = ((t % 20.0) / 20.0).clamp(0.02, 1.0);
                    let fill = egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * frac, bar.height()));
                    ui.painter().rect_filled(fill, egui::CornerRadius::same(3), C_DANGER);
                    return;
                }

                // ---------------- Capture-only strip ----------------
                if self.mode != NavMode::Cinematic || self.is_2d() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("CAPTURE STUDIO").family(display_font()).size(17.0).color(C_GOLD));
                        if exp_running {
                            let snap = self.active_export.as_ref().unwrap().control.snapshot();
                            ui.label(RichText::new(format!("· {} · {:.0}%", snap.stage, snap.fraction * 100.0)).color(C_TEXT));
                        } else {
                            ui.label(RichText::new("· no export running").color(C_DIM));
                        }
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            if button(ui, "Capture Studio…") {
                                self.open_modal(ctx, Modal::Capture);
                            }
                            if exp_running {
                                let job = self.active_export.as_ref().unwrap();
                                let paused = job.control.is_paused();
                                if button(ui, if paused { "Resume" } else { "Pause" }) {
                                    job.control.set_paused(!paused);
                                }
                                if button(ui, "Cancel") {
                                    job.control.cancel();
                                }
                            }
                        });
                    });
                    if let Some(job) = &self.active_export {
                        let snap = job.control.snapshot();
                        ui.add(egui::ProgressBar::new(snap.fraction.clamp(0.0, 1.0)).text(format!("{} — {}", job.label, snap.detail)));
                        if !self.last_export_note.is_empty() {
                            dim(ui, &self.last_export_note);
                        }
                    } else {
                        dim(ui, "Open Capture Studio to export a PNG still, a frame sequence or an FFmpeg video.");
                    }
                    return;
                }

                // ---------------- Cinematic timeline ----------------
                let dur = self.timeline.effective_duration();
                ui.horizontal(|ui| {
                    let label = if self.timeline.manual_edit {
                        "▶ Play (leaves free edit)"
                    } else if self.timeline.playing {
                        "⏸ Pause"
                    } else {
                        "▶ Play"
                    };
                    if ui.button(label).on_hover_text("Space also toggles playback when the timeline is in control.").clicked() {
                        self.dispatch(ctx, AppCommand::Timeline(TimelineCommand::PlayPause));
                    }
                    if ui.button("⏮ Restart").on_hover_text("Rewind to the start.").clicked() {
                        self.dispatch(ctx, AppCommand::Timeline(TimelineCommand::SetTime(0.0)));
                        self.dispatch(ctx, AppCommand::Timeline(TimelineCommand::PlayPause));
                    }
                    if ui.button("● Record Flight").on_hover_text("Start from the current camera, fly with WASD / mouse, then stop to keep the path.").clicked() {
                        self.dispatch(ctx, AppCommand::Timeline(TimelineCommand::StartRecording));
                        return;
                    }
                    let mut looped = self.timeline.looped;
                    if ui.checkbox(&mut looped, "Loop").changed() {
                        self.dispatch(ctx, AppCommand::Timeline(TimelineCommand::SetLoop(looped)));
                    }
                    ui.label(RichText::new("Speed").size(12.0).color(C_DIM));
                    let mut speed = self.timeline.speed;
                    if ui.add(egui::Slider::new(&mut speed, 0.1..=3.0).show_value(true).max_decimals(2)).changed() {
                        self.dispatch(ctx, AppCommand::Timeline(TimelineCommand::SetSpeed(speed)));
                    }
                    ui.label(
                        RichText::new(format!("{:.2} / {:.2} s", self.timeline.time, dur))
                            .monospace()
                            .color(C_TEXT),
                    );
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Reload guided path").on_hover_text("Replace the timeline keys with the current world's guided camera path.").clicked() {
                            self.dispatch(ctx, AppCommand::Timeline(TimelineCommand::ResetWorldPath));
                        }
                    });
                });
                let mut scrub_t = self.timeline.time;
                if ui.add(
                    egui::Slider::new(&mut scrub_t, 0.0..=dur)
                        .show_value(false)
                        .clamping(egui::SliderClamping::Always),
                ).changed() {
                    self.dispatch(ctx, AppCommand::Timeline(TimelineCommand::Scrub(scrub_t)));
                }
                // Preset morph target: blend the current world toward another
                // preset at the playhead using the same pure morph function.
                {
                    let all = worlds::all_worlds();
                    let cur = self.preset_morph.clone();
                    let mut from = cur.as_ref().map(|m| m.from.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| self.active_world_id.clone());
                    if !all.iter().any(|w| w.id == from) { from = all.first().map(|w| w.id.clone()).unwrap_or_default(); }
                    let mut to = cur.as_ref().map(|m| m.to.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| all.iter().find(|w| w.id != from).map(|w| w.id.clone()).unwrap_or_default());
                    let mut t = cur.as_ref().map(|m| m.t).unwrap_or(0.0);
                    let mut changed = false;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Blend target").size(12.0).color(C_DIM));
                        egui::ComboBox::from_id_salt("timeline_morph_from").width(150.0)
                            .selected_text(truncate_text(all.iter().find(|w| w.id == from).map(|w| w.name.as_str()).unwrap_or("From"), 20))
                            .show_ui(ui, |ui| {
                                for w in &all {
                                    if ui.selectable_label(w.id == from, &w.name).clicked() && from != w.id { from = w.id.clone(); changed = true; }
                                }
                            });
                        ui.label(RichText::new("→").color(C_DIM));
                        egui::ComboBox::from_id_salt("timeline_morph_to").width(150.0)
                            .selected_text(truncate_text(all.iter().find(|w| w.id == to).map(|w| w.name.as_str()).unwrap_or("To"), 20))
                            .show_ui(ui, |ui| {
                                for w in &all {
                                    if ui.selectable_label(w.id == to, &w.name).clicked() && to != w.id { to = w.id.clone(); changed = true; }
                                }
                            });
                        if ui.add(egui::Slider::new(&mut t, 0.0..=1.0).show_value(true).max_decimals(2).prefix("t ")).changed() { changed = true; }
                        let playing = cur.as_ref().map(|m| m.playing).unwrap_or(false);
                        if ui.button(if playing { "Pause morph" } else { "Play morph" }).clicked() && !from.is_empty() && !to.is_empty() {
                            self.dispatch(ctx, AppCommand::Timeline(TimelineCommand::SetMorphTarget { from: from.clone(), to: to.clone(), t, playing: !playing }));
                        }
                        if cur.is_some() && ui.button("Clear").clicked() {
                            self.dispatch(ctx, AppCommand::ClearPresetMorph);
                        }
                        if changed && !from.is_empty() && !to.is_empty() {
                            self.dispatch(ctx, AppCommand::Timeline(TimelineCommand::SetMorphTarget { from: from.clone(), to: to.clone(), t, playing }));
                        }
                    });
                }
                ui.horizontal(|ui| {
                    let free_edit = ui
                        .selectable_label(self.timeline.manual_edit, "Free camera edit")
                        .on_hover_text("Detach the camera from the timeline so you can fly freely, then key the camera at the playhead.")
                        .clicked();
                    if free_edit {
                        self.timeline.manual_edit = !self.timeline.manual_edit;
                        if self.timeline.manual_edit {
                            self.timeline.playing = false;
                            self.timeline.scene_base = self.scene.clone();
                            self.velocity = Vec3::ZERO;
                            self.toast("Free camera edit: fly with right-drag/WASD, then press 'Key camera here'.");
                        } else {
                            self.toast("Timeline drives the camera again.");
                        }
                    }
                    let key_here = ui
                        .add_enabled(
                            self.timeline.manual_edit || self.timeline.keys.is_empty(),
                            egui::Button::new("◆ Key camera here"),
                        )
                        .on_hover_text("Add or replace a keyframe at the playhead using the current camera.")
                        .clicked();
                    if key_here {
                        self.dispatch(ctx, AppCommand::Timeline(TimelineCommand::CaptureKeyHere));
                    }
                    if ui
                        .add_enabled(self.timeline.selected.is_some() && self.timeline.manual_edit, egui::Button::new("Update key from camera"))
                        .clicked()
                    {
                        self.dispatch(ctx, AppCommand::Timeline(TimelineCommand::UpdateSelectedFromCamera));
                    }
                    if ui
                        .add_enabled(self.timeline.selected.is_some(), egui::Button::new("Delete key"))
                        .clicked()
                    {
                        self.dispatch(ctx, AppCommand::Timeline(TimelineCommand::DeleteSelected));
                    }
                    ui.separator();
                    ui.label(RichText::new("Journey").size(12.0).color(C_DIM));
                    text_field(ui, &mut self.timeline_journey_name, "journey name", 122.0);
                    if ui.button("Save journey").clicked() {
                        let name = self.timeline_journey_name.clone();
                        self.dispatch(ctx, AppCommand::Timeline(TimelineCommand::SaveJourney { name }));
                    }
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if exp_running {
                            let job = self.active_export.as_ref().unwrap();
                            let snap = job.control.snapshot();
                            ui.label(RichText::new(format!("Export {:.0}%", snap.fraction * 100.0)).color(C_CYAN));
                        }
                    });
                });
                // Keyframe strip
                let mut pick_idx: Option<usize> = None;
                egui::ScrollArea::horizontal().id_salt("timeline_keys_strip").max_height(34.0).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{} keys", self.timeline.keys.len())).size(11.5).color(C_DIM));
                        for (i, k) in self.timeline.keys.iter().enumerate() {
                            let sel = self.timeline.selected == Some(i);
                            let label = format!("◆ {:.1}s", k.t);
                            let btn = egui::Button::new(RichText::new(label).size(11.5)).fill(if sel { Color32::from_rgb(48, 86, 116) } else { C_CARD });
                            if ui.add(btn).on_hover_text(format!("Key {}. Click to jump the playhead here.\nEasing: {}", i + 1, k.easing.name())).clicked() {
                                pick_idx = Some(i);
                            }
                        }
                    });
                });
                if let Some(i) = pick_idx {
                    let t = self.timeline.keys.get(i).map(|k| k.t.clamp(0.0, dur)).unwrap_or(0.0);
                    self.dispatch(ctx, AppCommand::Timeline(TimelineCommand::SelectKey(Some(i))));
                    self.dispatch(ctx, AppCommand::Timeline(TimelineCommand::SetTime(t)));
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Source: {}", truncate_text(&self.timeline.name, 46))).size(11.5).color(C_DIM));
                    if self.timeline.manual_edit {
                        ui.label(RichText::new("· FREE CAMERA EDIT").size(11.5).color(C_WARN));
                    }
                    if let Some(job) = &self.active_export {
                        let snap = job.control.snapshot();
                        if job.handle.is_some() {
                            ui.label(RichText::new(format!("· {} {:.0}%", job.label, snap.fraction * 100.0)).size(11.5).color(C_CYAN));
                        }
                    }
                });
            });
    }
}
