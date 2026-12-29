//! Capture Studio and Settings windows.

use crate::app::*;
use crate::export;
use crate::model::*;
use crate::ui::*;
use crate::app_runtime::human_size;
use eframe::egui;
use egui::{Align2, Color32, Id, RichText};
use std::time::Duration;

impl FractalOdysseyApp {
    // ------------------------------------------------------------------
    // Capture Studio
    // ------------------------------------------------------------------
    pub(crate) fn capture_modal_ui(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut start = false;
        let mut browse = false;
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
                        if is_motion {
                            ui.label(RichText::new("Frame rate").size(12.5).color(C_DIM));
                            ui.add(egui::Slider::new(&mut self.cap_fps, 1..=60).suffix(" fps"));
                            ui.end_row();
                            ui.label(RichText::new("Duration").size(12.5).color(C_DIM));
                            ui.add(egui::Slider::new(&mut self.cap_duration, 1.0..=30.0).suffix(" s").max_decimals(1));
                            ui.end_row();
                        }
                    });
                    dim(ui, "Stills render in 512 px tiles on the selected export GPU. Samples accumulate per pixel and SSAA supersamples each tile before downsampling. Higher values take longer; the current Quality preset still sets the step, iteration and shading budgets.");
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
                        if running {
                            let job = self.active_export.as_ref().unwrap();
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
                            ui.label(RichText::new("Cancelled. Partial files may remain at the output path.").size(12.0).color(C_WARN));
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

    fn browse_capture_path(&mut self) {
        let dir = std::path::Path::new(&self.cap_path).parent().map(|p| p.to_path_buf()).unwrap_or_else(|| std::path::PathBuf::from("."));
        let picked = match self.capture_kind {
            CaptureKind::Still => rfd::FileDialog::new()
                .set_directory(if dir.is_dir() { dir } else { std::path::PathBuf::from(".") })
                .add_filter("PNG image", &["png", "jpg", "jpeg"])
                .set_file_name(std::path::Path::new(&self.cap_path).file_name().and_then(|s| s.to_str()).unwrap_or("fractal-odyssey.png"))
                .save_file(),
            CaptureKind::Video => rfd::FileDialog::new()
                .set_directory(if dir.is_dir() { dir } else { std::path::PathBuf::from(".") })
                .add_filter("MP4 video", &["mp4"])
                .set_file_name(std::path::Path::new(&self.cap_path).file_name().and_then(|s| s.to_str()).unwrap_or("fractal-odyssey.mp4"))
                .save_file(),
            CaptureKind::Frames => rfd::FileDialog::new()
                .set_directory(if dir.is_dir() { dir } else { std::path::PathBuf::from(".") })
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

    // ------------------------------------------------------------------
    // Settings
    // ------------------------------------------------------------------
    pub(crate) fn settings_modal_ui(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut reset_all = false;
        egui::Window::new(RichText::new("Settings").family(display_font()).color(C_GOLD))
            .id(Id::new("settings_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([780.0, 640.0])
            .min_width(600.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().id_salt("settings_scroll").auto_shrink([false, false]).show(ui, |ui| {
                    section(ui, "FLIGHT & NAVIGATION");
                    egui::Grid::new("set_nav").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        srow(ui, "Mouse sensitivity", &mut self.settings.mouse_sensitivity, 0.2..=4.0, "×");
                        ui.end_row();
                        srow(ui, "Flight speed", &mut self.settings.base_speed, 0.05..=30.0, " u/s");
                        ui.end_row();
                        srow(ui, "Boost multiplier", &mut self.settings.boost_multiplier, 1.0..=10.0, "×");
                        ui.end_row();
                        srow(ui, "Inertia", &mut self.settings.inertia, 0.0..=0.95, "");
                        ui.end_row();
                        srow(ui, "Ambient drift speed", &mut self.settings.ambient_speed, 0.0..=2.0, "");
                        ui.end_row();
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut self.settings.invert_y, "Invert Y look");
                        ui.checkbox(&mut self.settings.collision_avoidance, "Collision avoidance");
                        ui.checkbox(&mut self.settings.ghost_flight, "Ghost flight");
                        ui.checkbox(&mut self.settings.ambient_auto_rotate, "Ambient orbit drift");
                    });

                    section(ui, "ACCESSIBILITY & COMFORT");
                    egui::Grid::new("set_access").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        ui.label(RichText::new("Interface").size(12.5).color(C_DIM));
                        ui.checkbox(&mut self.settings.high_contrast, "High contrast text and borders");
                        ui.end_row();
                        ui.label(RichText::new("Motion").size(12.5).color(C_DIM));
                        ui.checkbox(&mut self.settings.reduced_motion, "Reduced motion and slow animation");
                        ui.end_row();
                        ui.label(RichText::new("Light").size(12.5).color(C_DIM));
                        ui.checkbox(&mut self.settings.remove_flashes, "Remove flashes and cap bright emission");
                        ui.end_row();
                        ui.label(RichText::new("Bloom").size(12.5).color(C_DIM));
                        ui.checkbox(&mut self.settings.reduce_bloom, "Reduce bloom (also sets Remove flashes)");
                        ui.end_row();
                        ui.label(RichText::new("Camera").size(12.5).color(C_DIM));
                        ui.add_enabled(false, egui::Checkbox::new(&mut self.settings.camera_shake, "Camera shake (not used: this build adds no shake)"));
                        ui.end_row();
                        ui.label(RichText::new("HUD").size(12.5).color(C_DIM));
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut self.settings.show_hud, "Show HUD");
                            ui.checkbox(&mut self.settings.show_fps, "Show FPS in HUD");
                        });
                        ui.end_row();
                    });
                    dim(ui, "Reduced motion slows flight, guides, ambient drift and scene animation, and removes UI easing. High contrast applies immediately. Flash removal sets a strict emission limit and lower bloom energy while keeping the event flag.");

                    section(ui, "KEY BINDINGS");
                    dim(ui, "Choose a key for each flight action. Fixed shortcuts that are not listed here: F2 captures the mouse, H hides the interface, P toggles Ambient Mode, F11 toggles fullscreen, Esc releases the mouse or closes overlays, Enter stops a recording and toggles guided/cinematic playback.");
                    let choices = [
                        "W", "A", "S", "D", "Q", "E", "R", "F", "G", "H", "J", "K", "L", "T", "Y", "U", "I", "O", "P", "X", "C", "V", "B", "N", "M",
                        "Space", "Ctrl", "Shift", "Tab", "Up", "Down", "Left", "Right", "Enter",
                    ];
                    egui::Grid::new("set_keys").num_columns(4).spacing([10.0, 5.0]).show(ui, |ui| {
                        for (n, (action, label)) in KeyBindings::ACTIONS.iter().enumerate() {
                            ui.label(RichText::new(*label).size(12.5).color(C_DIM));
                            let mut current = self.settings.bindings.get(action).to_string();
                            egui::ComboBox::from_id_salt(format!("bind_{action}"))
                                .width(92.0)
                                .selected_text(RichText::new(&current).size(12.5))
                                .show_ui(ui, |ui| {
                                    for key in choices {
                                        if ui.selectable_label(current == key, key).clicked() {
                                            self.settings.bindings.set(action, key);
                                            current = key.to_string();
                                        }
                                    }
                                    if !choices.contains(&current.as_str()) && ui.selectable_label(false, &current).clicked() {
                                        // keep unknown imported keys visible
                                    }
                                });
                            if n % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Reset key bindings").clicked() {
                            self.settings.bindings = KeyBindings::default();
                            self.toast("Key bindings reset to defaults.");
                        }
                        dim(ui, "Bindings are stored in project.json and take effect immediately.");
                    });

                    section(ui, "CAPTURE & EXPORT DEFAULTS");
                    dim(ui, &format!("Export GPU: {}", self.known_adapters.iter().find(|a| a.index == self.settings.export_device).map(|a| a.label_short()).unwrap_or_else(|| format!("adapter {}", self.settings.export_device))));
                    dim(ui, &format!("Export folder: {}", if self.settings.last_export_dir.trim().is_empty() { "(not set yet — Capture Studio picks Pictures/Fractal Odyssey)".into() } else { self.settings.last_export_dir.clone() }));
                    dim(ui, "Use Capture Studio to change the export adapter, resolution, samples, SSAA, frame rate and duration.");

                    section(ui, "GPU & TELEMETRY");
                    ui.label(RichText::new(&self.gpu_primary_info).size(12.0).color(C_TEXT));
                    for a in &self.known_adapters {
                        let label = format!("[{}] {} · {} · {}{}", a.index, a.name, a.backend, a.device_type, a.vram_hint_mb.map(|m| format!(" · {m} MiB total")).unwrap_or_default());
                        ui.label(RichText::new(label).size(11.5).color(C_DIM));
                    }
                    let live = export::nvidia_live();
                    if live.is_empty() {
                        dim(ui, "NVIDIA live telemetry (nvidia-smi): not available in this environment. Per-frame timings and accumulated sample counts come from the app's own wgpu renderer; VRAM usage is shown only when the adapter or nvidia-smi reports it.");
                    } else {
                        for (name, total, used, util, temp) in live {
                            ui.label(RichText::new(format!("{name}: {used}/{total} MiB · util {util}% · {temp}°C")).size(11.5).color(C_CYAN));
                        }
                    }
                    dim(ui, &format!("Project data: {}\\nProject file: {}", self.data_dir_display, crate::storage::project_path().display()));
                    let _ = Duration::from_secs(1);

                    section(ui, "TUTORIAL & RESET");
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Open tutorial").clicked() {
                            self.open_modal(ctx, Modal::Tutorial);
                        }
                        if ui.button("Reset all settings").on_hover_text("Restore default flight, accessibility and key bindings. Saved worlds, journeys and bookmarks are kept.").clicked() {
                            reset_all = true;
                        }
                    });
                    section(ui, "ABOUT");
                    ui.label(RichText::new(format!("FRACTAL ODYSSEY {} — Infinite Worlds", env!("CARGO_PKG_VERSION"))).family(display_font()).size(16.0).color(C_TEXT));
                    dim(ui, "A native Rust + wgpu/Vulkan desktop app. Fractal worlds are evaluated live on the GPU by an original WGSL compute raymarcher, with CPU reference distance estimators for navigation and tests. The app works fully offline; the optional AI Director talks only to a local LM Studio or Ollama endpoint that you configure.");
                    dim(ui, "Fonts: Fraunces and Nunito Sans, SIL Open Font License (see assets/fonts). Reference projects studied for techniques only: Mandelbulber2 (GPL-3.0), Fracto (GPL-3.0), Sebastian Lague Ray-Marching (MIT), Godot volumetric fog demo. No source code was copied.");
                    dim(ui, "Tested vs experimental: Mandelbulb, Mandelbox, Menger, Sierpinski, KIFS, 3D Julia, Apollonian, Hybrid, Organic and the four 2D formulas are validated and reference-tested. Cross-formula blends, traced reflection, DoF and the AI director are optional/experimental; see README for the tested feature table. PDF export, audio, tiling-based gigapixel deep zoom and multi-precision 2D are not implemented.");
                });
            });
        if reset_all {
            let old_quality = self.settings.quality;
            self.settings = AppSettings::default();
            self.settings.quality = old_quality;
            self.settings.tutorial_seen = true;
            self.project_dirty = true;
            crate::ui::setup_style(ctx, &self.settings);
            self.toast("Settings reset to defaults. Worlds, journeys and bookmarks are unchanged.");
        }
        self.settings.validate();
        if !open {
            self.close_modal();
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
            self.vram_hint_mb.map(|m| format!(" · {m} MiB")).unwrap_or_default()
        )
    }
}
