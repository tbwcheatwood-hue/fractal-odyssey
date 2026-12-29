//! Settings modal: navigation, accessibility, HUD, key bindings and adapters.

use crate::app::*;
use crate::export;
use crate::model::*;
use crate::ui::*;
use eframe::egui;
use egui::{Align2, Id, RichText};
use std::time::Duration;

impl FractalOdysseyApp {
    pub(crate) fn settings_modal_ui(&mut self, ctx: &egui::Context) {
        let settings_before = self.settings.clone();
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
                    ui.horizontal_wrapped(|ui| {
                        ui.hyperlink_to(
                            "Check releases on GitHub (optional, needs network)",
                            "https://github.com/tbwcheatwood-hue/fractal-odyssey/releases",
                        );
                    });
                    dim(ui, "To refresh a source checkout and the local install: run ./scripts/update_local.sh. The app itself works fully offline.");
                    dim(ui, "A native Rust + wgpu/Vulkan desktop app. Fractal worlds are evaluated live on the GPU by an original WGSL compute raymarcher, with CPU reference distance estimators for navigation and tests. The app works fully offline; the optional AI Director talks only to a local LM Studio or Ollama endpoint that you configure.");
                    dim(ui, "Fonts: Fraunces and Nunito Sans, SIL Open Font License (see assets/fonts). Reference projects studied for techniques only: Mandelbulber2 (GPL-3.0), Fracto (GPL-3.0), Sebastian Lague Ray-Marching (MIT), Godot volumetric fog demo. No source code was copied.");
                    dim(ui, "Tested vs experimental: Mandelbulb, Mandelbox, Menger, Sierpinski, KIFS, 3D Julia, Apollonian, Hybrid, Organic and the four 2D formulas are validated and reference-tested. Cross-formula blends, traced reflection, DoF and the AI director are optional/experimental; see README for the tested feature table. PDF export, audio, tiling-based gigapixel deep zoom and multi-precision 2D are not implemented.");
                });
            });
        if reset_all {
            let old_quality = self.settings.quality;
            let defaults = AppSettings::default();
            self.cap_width = defaults.capture_resolution[0];
            self.cap_height = defaults.capture_resolution[1];
            self.cap_samples = defaults.capture_samples;
            self.cap_ss = defaults.capture_supersample;
            self.cap_fps = defaults.capture_fps;
            self.cap_duration = defaults.capture_duration;
            self.cap_tile_size = crate::pipeline_contract::DEFAULT_EXPORT_TILE;
            self.cap_motion_blur = 1;
            self.settings = defaults;
            self.settings.quality = old_quality;
            self.settings.tutorial_seen = true;
            self.project_dirty = true;
            crate::ui::setup_style(ctx, &self.settings);
            self.toast("Settings reset to defaults. Worlds, journeys and bookmarks are unchanged.");
        }
        if self.settings != settings_before {
            let ctx = ctx.clone();
            self.dispatch(
                &ctx,
                AppCommand::SetSettings(Box::new(self.settings.clone())),
            );
        }
        self.settings.validate();
        if !open {
            self.close_modal();
        }
    }
}
