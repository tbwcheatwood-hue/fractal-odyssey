//! Capture Studio modal: stills, frames, video and export progress.

use crate::app::*;
use crate::export;
use crate::state::runtime_glue::human_size;
use crate::ui::*;
use eframe::egui;
use egui::{Align2, Color32, Id, RichText};

impl FractalOdysseyApp {
    pub(crate) fn capture_modal_ui(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut start = false;
        let mut browse = false;
        let export_device_before = self.settings.export_device;
        let before_capture = (
            self.cap_width,
            self.cap_height,
            self.cap_samples,
            self.cap_ss,
            self.cap_fps,
            self.cap_duration,
            self.cap_tile_size,
            self.cap_motion_blur,
            self.settings.export_device,
        );
        egui::Window::new(RichText::new("Capture Studio").family(display_font()).color(C_GOLD))
            .id(Id::new("capture_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([800.0, 660.0])
            .min_width(620.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().id_salt("capture_scroll").auto_shrink([false, false]).show(ui, |ui| {
                    section(ui, "WHAT TO EXPORT");
                    let mut kind = self.capture_kind;
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut kind, CaptureKind::Still, "Still image (PNG)");
                        ui.selectable_value(&mut kind, CaptureKind::Video, "Video (MP4 via FFmpeg)");
                        ui.selectable_value(&mut kind, CaptureKind::Frames, "Frame sequence (PNG)");
                    });
                    if kind != self.capture_kind {
                        self.capture_kind = kind;
                        self.cap_path_edited = false;
                        self.init_capture_path_default();
                    }
                    let is_motion = self.capture_kind != CaptureKind::Still;

                    section(ui, "RESOLUTION & QUALITY");
                    let presets: [(u32, u32, &str); 4] = [
                        (1280, 720, "720p · 1280×720"),
                        (1920, 1080, "1080p · 1920×1080"),
                        (2560, 1440, "1440p · 2560×1440"),
                        (3840, 2160, "4K · 3840×2160"),
                    ];
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Preset").size(12.5).color(C_DIM));
                        for (w, h, label) in presets {
                            if ui.selectable_label(self.cap_width == w && self.cap_height == h, label).clicked() {
                                self.cap_width = w;
                                self.cap_height = h;
                            }
                        }
                    });
                    egui::Grid::new("cap_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        ui.label(RichText::new("Width × height").size(12.5).color(C_DIM));
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            ui.add(egui::DragValue::new(&mut self.cap_width).range(64..=8192).speed(8.0).suffix(" px"));
                            ui.label("×");
                            ui.add(egui::DragValue::new(&mut self.cap_height).range(64..=8192).speed(8.0).suffix(" px"));
                        });
                        ui.end_row();
                        ui.label(RichText::new("Samples").size(12.5).color(C_DIM));
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for s in [4u32, 12, 24, 48, 96] {
                                if ui.selectable_label(self.cap_samples == s, format!("{s}")).clicked() {
                                    self.cap_samples = s;
                                }
                            }
                        });
                        ui.end_row();
                        ui.label(RichText::new("Supersampling").size(12.5).color(C_DIM));
                        ui.horizontal(|ui| {
                            for ss in 1u32..=3 {
                                if ui.selectable_label(self.cap_ss == ss, format!("{ss}× SSAA")).clicked() {
                                    self.cap_ss = ss;
                                }
                            }
                        });
                        ui.end_row();
                        if self.capture_kind == CaptureKind::Still {
                            ui.label(RichText::new("Tile size").size(12.5).color(C_DIM));
                            ui.add(
                                egui::DragValue::new(&mut self.cap_tile_size)
                                    .range(
                                        crate::pipeline_contract::MIN_EXPORT_TILE
                                            ..=crate::pipeline_contract::MAX_EXPORT_TILE,
                                    )
                                    .speed(32.0)
                                    .suffix(" px"),
                            );
                            ui.end_row();
                        }
                        if is_motion {
                            ui.label(RichText::new("Frame rate").size(12.5).color(C_DIM));
                            ui.add(egui::Slider::new(&mut self.cap_fps, 1..=60).suffix(" fps"));
                            ui.end_row();
                            ui.label(RichText::new("Duration").size(12.5).color(C_DIM));
                            ui.add(egui::Slider::new(&mut self.cap_duration, 1.0..=30.0).suffix(" s").max_decimals(1));
                            ui.end_row();
                            ui.label(RichText::new("Motion blur").size(12.5).color(C_DIM));
                            ui.add(
                                egui::Slider::new(
                                    &mut self.cap_motion_blur,
                                    1..=crate::pipeline_contract::MAX_MOTION_BLUR_SUBFRAMES,
                                )
                                .suffix(" sub-frames"),
                            );
                            ui.end_row();
                        }
                    });
                    dim(ui, "Stills render in tiles on the selected export GPU. Samples accumulate per pixel and SSAA supersamples each tile before downsampling. Higher values take longer; the current Quality preset still sets the step, iteration and shading budgets.");
                    if is_motion {
                        let frames = (self.cap_duration * self.cap_fps as f32).round().max(1.0) as u32;
                        let tw = self.cap_width.clamp(64, 8192);
                        let th = self.cap_height.clamp(64, 8192);
                        ui.label(
                            RichText::new(format!(
                                "Output: {frames} frames at {tw}×{th}{} · {} samples · SSAA {} · base budgets from Quality · {}.",
                                if tw % 2 != 0 || th % 2 != 0 { " (odd sizes are rounded up to even for video)" } else { "" },
                                self.cap_samples,
                                self.cap_ss,
                                self.settings.quality.name()
                            ))
                            .size(12.0)
                            .color(C_CYAN),
                        );
                        let keys = self.timeline.keys.len();
                        if keys < 2 {
                            ui.label(RichText::new("No camera path yet: videos and frame sequences need at least two keyframes. Open a 3D world, enter Cinematic Flight, or record a flight first.").size(12.0).color(C_WARN));
                        } else {
                            let old = self.timeline.effective_duration();
                            let base_name = self.timeline.name.clone();
                            ui.label(RichText::new(format!("Camera path: {base_name} · {keys} keyframes over {old:.1}s, time-rescaled to {:.1}s. Scene shape, material and lighting come from the timeline base; render budgets come from the current scene.", self.cap_duration)).size(11.5).color(C_DIM));
                        }
                    } else {
                        ui.label(RichText::new(format!("Still source: current camera · {} · {} iterations · {} steps · time {:.1}s (only used by animated worlds).", self.scene.formula.name(), self.scene.fractal.iterations, self.scene.render.max_steps, if self.scene.animation.auto_animate { self.anim_time } else { 0.0 })).size(11.5).color(C_DIM));
                    }

                    section(ui, "OUTPUT");
                    ui.horizontal(|ui| {
                        let label = if self.capture_kind == CaptureKind::Frames { "Folder" } else { "File" };
                        ui.label(RichText::new(label).size(12.5).color(C_DIM));
                        let resp = ui.add(egui::TextEdit::singleline(&mut self.cap_path).desired_width(520.0));
                        if resp.changed() {
                            self.cap_path_edited = true;
                        }
                        if ui.button("Browse…").clicked() {
                            browse = true;
                        }
                    });
                    egui::Grid::new("cap_export_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        ui.label(RichText::new("Export GPU").size(12.5).color(C_DIM));
                        let cur = self
                            .known_adapters
                            .iter()
                            .find(|a| a.index == self.settings.export_device)
                            .map(|a| a.label_short())
                            .unwrap_or_else(|| format!("Adapter {}", self.settings.export_device));
                        egui::ComboBox::from_id_salt("export_gpu_combo")
                            .width(420.0)
                            .selected_text(cur)
                            .show_ui(ui, |ui| {
                                for a in &self.known_adapters {
                                    if ui.selectable_label(self.settings.export_device == a.index, a.label_short()).clicked() {
                                        self.settings.export_device = a.index;
                                        self.gallery_tex.clear();
                                        self.gallery_failed.clear();
                                        self.thumb_requested.clear();
                                        self.thumb_worker = None;
                                        self.project_dirty = true;
                                    }
                                }
                            });
                        ui.end_row();
                        ui.label(RichText::new("FFmpeg").size(12.5).color(C_DIM));
                        match &self.ffmpeg_status {
                            Ok(v) => ui.label(RichText::new(format!("Ready · {v}")).size(11.5).color(C_CYAN)),
                            Err(e) => ui.label(RichText::new(e.clone()).size(11.5).color(C_WARN)),
                        };
                        ui.end_row();
                    });
                    dim(ui, &format!("Primary viewport renderer: {}. Exports use an independent device on the selected adapter above (secondary GPU export is supported when your system exposes both adapters to wgpu). Live nvidia-smi telemetry is not required and may be unavailable.", self.gpu_primary_line));

                    section(ui, "RENDER");
                    let running = self.active_export.as_ref().map(|j| j.handle.is_some()).unwrap_or(false);
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                !running,
                                egui::Button::new(RichText::new("Start render").color(C_BG).strong()).fill(C_CYAN),
                            )
                            .clicked()
                        {
                            start = true;
                        }
                        if let Some(job) = self.active_export.as_ref().filter(|j| j.handle.is_some()) {
                            let paused = job.control.is_paused();
                            if ui.button(if paused { "Resume" } else { "Pause" }).clicked() {
                                job.control.set_paused(!paused);
                            }
                            if ui.add(egui::Button::new(RichText::new("Cancel").color(C_TEXT)).fill(Color32::from_rgb(70, 28, 38))).clicked() {
                                job.control.cancel();
                            }
                            ui.spinner();
                        }
                        if !self.last_export_note.is_empty() && !running {
                            ui.label(RichText::new(truncate_text(&self.last_export_note, 80)).size(12.0).color(C_DIM));
                        }
                    });
                    if let Some(job) = &self.active_export {
                        let snap = job.control.snapshot();
                        ui.add_space(2.0);
                        ui.label(RichText::new(format!("{} — {}", job.label, if snap.stage.is_empty() { "Waiting" } else { &snap.stage })).size(12.5).color(C_TEXT));
                        let bar_text = if snap.total_frames > 1 {
                            format!("Frame {}/{} · {:.0}% · {}", snap.frame, snap.total_frames, snap.fraction * 100.0, snap.detail)
                        } else {
                            format!("{:.0}% · {}", snap.fraction * 100.0, snap.detail)
                        };
                        ui.add(egui::ProgressBar::new(snap.fraction.clamp(0.0, 1.0)).text(bar_text));
                        if self.capture_kind == CaptureKind::Still {
                            let tile = job.control.tile_size();
                            let w = if snap.actual_width > 0 { snap.actual_width } else { self.cap_width };
                            let h = if snap.actual_height > 0 { snap.actual_height } else { self.cap_height };
                            let tx = w.max(1).div_ceil(tile);
                            let ty = h.max(1).div_ceil(tile);
                            dim(ui, &format!("Tiled offscreen render: {w}×{h} px in {tile} px tiles · {tx}×{ty} = {} tile(s). Each tile accumulates {} sample(s); Cancel stops cleanly between tiles.", tx * ty, self.cap_samples.max(1)));
                        }
                        let mut line = format!("Elapsed {:.1}s", snap.elapsed_s());
                        if let Some(eta) = snap.eta_s() {
                            line.push_str(&format!(" · ETA {:.0}s", eta));
                        }
                        if snap.file_size > 0 {
                            line.push_str(&format!(" · file size {}", human_size(snap.file_size)));
                        }
                        if snap.actual_width > 0 {
                            line.push_str(&format!(" · {}×{}", snap.actual_width, snap.actual_height));
                        }
                        if snap.fps_rate > 0.01 && snap.total_frames > 1 {
                            line.push_str(&format!(" · {:.2} frames/s", snap.fps_rate));
                        }
                        ui.label(RichText::new(line).size(12.0).color(C_DIM));
                        ui.label(RichText::new(format!("Output: {}", snap.output)).size(11.5).color(C_DIM).monospace());
                        if let Some(err) = &snap.error {
                            ui.label(RichText::new(format!("Error: {err}")).size(12.0).color(C_DANGER));
                        } else if snap.cancelled {
                            ui.label(RichText::new("Cancelled. Partial output was cleaned up.").size(12.0).color(C_WARN));
                        } else if snap.done {
                            ui.label(RichText::new("Render finished. The file above was written and its real size is reported by the filesystem.").size(12.0).color(C_CYAN));
                        }
                    } else {
                        dim(ui, "No render has been started in this session yet.");
                    }
                    dim(ui, "You can close this window while a render runs; it keeps going on the export worker thread and progress stays visible in the toolbar and bottom strip.");
                    dim(ui, "Stills without SSAA and samples above 1 still run the full accumulation loop; every PNG is a genuine GPU render, not a viewport screenshot.");
                });
            });
        if self.settings.export_device != export_device_before {
            self.dispatch(
                ctx,
                AppCommand::SetSettings(Box::new(self.settings.clone())),
            );
        }
        if before_capture
            != (
                self.cap_width,
                self.cap_height,
                self.cap_samples,
                self.cap_ss,
                self.cap_fps,
                self.cap_duration,
                self.cap_tile_size,
                self.cap_motion_blur,
                self.settings.export_device,
            )
        {
            self.project_dirty = true;
        }
        if browse {
            self.browse_capture_path();
        }
        if start {
            self.start_export(ctx);
        }
        if !open {
            self.close_modal();
        }
    }

    pub(crate) fn browse_capture_path(&mut self) {
        let dir = std::path::Path::new(&self.cap_path)
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let picked = match self.capture_kind {
            CaptureKind::Still => rfd::FileDialog::new()
                .set_directory(if dir.is_dir() {
                    dir
                } else {
                    std::path::PathBuf::from(".")
                })
                .add_filter("PNG image", &["png", "jpg", "jpeg"])
                .set_file_name(
                    std::path::Path::new(&self.cap_path)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("fractal-odyssey.png"),
                )
                .save_file(),
            CaptureKind::Video => rfd::FileDialog::new()
                .set_directory(if dir.is_dir() {
                    dir
                } else {
                    std::path::PathBuf::from(".")
                })
                .add_filter("MP4 video", &["mp4"])
                .set_file_name(
                    std::path::Path::new(&self.cap_path)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("fractal-odyssey.mp4"),
                )
                .save_file(),
            CaptureKind::Frames => rfd::FileDialog::new()
                .set_directory(if dir.is_dir() {
                    dir
                } else {
                    std::path::PathBuf::from(".")
                })
                .pick_folder(),
        };
        if let Some(mut p) = picked {
            if self.capture_kind == CaptureKind::Still && p.extension().is_none() {
                p.set_extension("png");
            }
            if self.capture_kind == CaptureKind::Video && p.extension().is_none() {
                p.set_extension("mp4");
            }
            self.cap_path = p.display().to_string();
            self.cap_path_edited = true;
        }
    }
}

impl export::AdapterSummary {
    pub(crate) fn label_short(&self) -> String {
        format!(
            "[{}] {} · {} · {}{}",
            self.index,
            self.name,
            self.backend,
            self.device_type,
            self.vram_hint_mb
                .map(|m| format!(" · {m} MiB"))
                .unwrap_or_default()
        )
    }
}
