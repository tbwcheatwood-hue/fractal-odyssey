//! Right sidebar: Camera and Motion (animation + timeline channels) tabs.

use crate::app::*;
use crate::model::*;
use crate::navigation::{self, NavMode, OrbitState};
use crate::ui::*;
use eframe::egui;
use egui::RichText;
use glam::Vec3;

impl FractalOdysseyApp {
    pub(crate) fn camera_tab_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        section(ui, "NAVIGATION");
        dim(ui, self.mode.description());
        let is_2d = self.is_2d();
        if !is_2d {
            ui.horizontal_wrapped(|ui| {
                let can_capture = self.pointer_locked || self.can_capture_mouse();
                let lock_label = if self.pointer_locked { "Release mouse (F2)" } else { "Capture mouse (F2)" };
                let lock_help = if can_capture {
                    "Captured mouse gives direct look control. Esc or F2 releases it."
                } else {
                    "Mouse capture works in Free Flight, Precision Dive and manual Cinematic look."
                };
                let lock_btn = ui.add_enabled(can_capture, egui::Button::new(lock_label)).on_hover_text(lock_help);
                if lock_btn.clicked() {
                    let locked = !self.pointer_locked;
                    self.set_pointer_lock(ctx, locked);
                }
                ui.label(RichText::new(format!("Mode: {}", self.mode.short_name())).size(12.0).color(C_DIM));
            });
            egui::Grid::new("grid_nav_settings").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                srow(ui, "Mouse sensitivity", &mut self.settings.mouse_sensitivity, 0.2..=4.0, "×");
                ui.end_row();
                srow(ui, "Flight speed", &mut self.settings.base_speed, 0.05..=30.0, " u/s");
                ui.end_row();
                srow(ui, "Boost multiplier", &mut self.settings.boost_multiplier, 1.0..=10.0, "×");
                ui.end_row();
                srow(ui, "Inertia", &mut self.settings.inertia, 0.0..=0.95, "");
                ui.end_row();
            });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.settings.invert_y, "Invert Y");
                ui.checkbox(&mut self.settings.collision_avoidance, "Collision avoidance");
                ui.checkbox(&mut self.settings.ghost_flight, "Ghost flight");
            });
            dim(ui, "Wheel over the viewport changes flight speed (Free Flight/Precision Dive). Collision avoidance uses the CPU distance estimate and may not catch thin features; Ghost Flight lets you cross solid regions.");

            section(ui, "PRECISION DIVE & RECOVERY");
            ui.label(
                RichText::new(format!(
                    "Near-surface distance {:.4} · speed scale ×{:.3}",
                    self.precision.near_surface, self.precision.dive_scale
                ))
                .size(12.0)
                .color(C_DIM),
            );
            if let Some(warn) = &self.precision.warning {
                ui.label(RichText::new(warn).size(12.0).color(C_WARN));
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("Mark safe position").on_hover_text("Store the current camera as the instant-return point.").clicked() {
                    self.mark_safe_position();
                }
                if ui.button("Return to safe (R)").on_hover_text("Instantly return to the last safe camera. Also works from extreme zoom and invalid parameters.").clicked() {
                    self.safe_return(ctx);
                }
                if ui.button("Reset camera").on_hover_text("Move the camera back to the world's starting view.").clicked() {
                    self.reset_camera_to_world_start();
                }
            });

            if self.mode == NavMode::Orbit {
                section(ui, "ORBIT TARGET");
                egui::Grid::new("grid_orbit").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                    ui.label(RichText::new("Target xyz").size(12.5).color(C_DIM));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let mut t = self.orbit.target.to_array();
                        for v in t.iter_mut() {
                            ui.add(egui::DragValue::new(v).speed(0.01).max_decimals(2));
                        }
                        self.orbit.target = Vec3::from_array(t);
                    });
                    ui.end_row();
                    ui.label(RichText::new("Distance").size(12.5).color(C_DIM));
                    ui.add(egui::DragValue::new(&mut self.orbit.distance).range(0.05..=80.0).speed(0.01).suffix(" u"));
                    ui.end_row();
                });
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut self.orbit.locked, "Lock target (no pan)")
                        .on_hover_text("Keep the orbit target fixed. Right-drag pan is off while this is checked.");
                    if ui.button("Pick target from centre ray").on_hover_text("Cast a CPU reference ray through the viewport centre and orbit the nearest hit.").clicked() {
                        let aspect = (self.viewport_px[0] as f32 / self.viewport_px[1].max(1) as f32).max(0.2);
                        if let Some(t) = navigation::trace_feature(&self.scene.camera, glam::Vec2::new(0.5, 0.5), aspect, &self.scene) {
                            let keep_lock = self.orbit.locked;
                            self.orbit = OrbitState::from_pose(&self.scene.camera, t);
                            self.orbit.locked = keep_lock;
                            self.toast("Orbit target picked from the centre ray.");
                        } else {
                            self.toast("No hit on the centre ray. Fly closer or double-click a visible feature.");
                        }
                    }
                    if ui.button("Reset orientation").on_hover_text("Return to the world's start camera and orbit its centre.").clicked() {
                        let start = self.find_world(&self.active_world_id).map(|w| w.scene.camera).unwrap_or_else(|| self.world_start_scene.camera.clone());
                        self.scene.camera = start;
                        self.orbit = OrbitState::from_pose(&self.scene.camera, self.orbit_target_default());
                        self.velocity = Vec3::ZERO;
                        self.toast("Orbit orientation reset.");
                    }
                });
                dim(ui, "Left-drag circles. Right-drag pans when the target is unlocked. Wheel zooms. Double-click a feature in the viewport to pick a new target.");
            }
        } else {
            section(ui, "2D EXPLORATION");
            dim(ui, "Drag inside the viewport to pan the complex plane. Use the wheel or Space/Ctrl to zoom. R or 'Reset 2D view' returns to the gallery framing.");
            if srow(ui, "2D zoom log₂", &mut self.scene.fractal.zoom_2d, -2.0..=16.0, "") {
                self.scene.validate();
            }
            ui.label(RichText::new(format!("Current magnification: {:.2}×", self.scene.fractal.zoom_2d.exp2())).size(12.0).color(C_DIM));
            if ui.button("Reset 2D view").clicked() {
                self.reset_2d_view();
            }
            dim(ui, "Zoom is stored as log₂ and rendered in float32. Expect detail to break down beyond roughly 2^11; very deep zoom would need a multi-precision renderer, which this build does not include.");
        }

        // Editable camera pose (not while a timeline/guided path drives it, or in Orbit).
        let cinematic_driven = self.mode == NavMode::Cinematic && !self.timeline.manual_edit && !self.timeline.keys.is_empty();
        let guided_driven = self.mode == NavMode::Guided;
        section(ui, "CAMERA POSE");
        if is_2d {
            egui::Grid::new("grid_cam2d").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.label(RichText::new("Centre x").size(12.5).color(C_DIM));
                ui.add(egui::DragValue::new(&mut self.scene.camera.position[0]).range(-8.0..=8.0).speed(0.002).max_decimals(6));
                ui.end_row();
                ui.label(RichText::new("Centre y").size(12.5).color(C_DIM));
                ui.add(egui::DragValue::new(&mut self.scene.camera.position[1]).range(-8.0..=8.0).speed(0.002).max_decimals(6));
                ui.end_row();
            });
        } else if guided_driven || cinematic_driven || self.mode == NavMode::Orbit {
            let note = if self.mode == NavMode::Guided {
                "The guided path drives the camera. Press a movement key or 'Take control' to fly manually."
            } else if self.mode == NavMode::Orbit {
                "Orbit drives the camera. Switch to Free Flight or Precision Dive in the top bar to edit the pose directly."
            } else {
                "The timeline drives the camera. Tick 'Free camera edit' in the timeline to fly and key the camera, or press Space to pause."
            };
            dim(ui, note);
            dim(ui, &format!("Current: pos ({:.2}, {:.2}, {:.2}) · yaw {:.1}° · pitch {:.1}° · roll {:.1}° · fov {:.0}°", self.scene.camera.position[0], self.scene.camera.position[1], self.scene.camera.position[2], self.scene.camera.yaw_deg, self.scene.camera.pitch_deg, self.scene.camera.roll_deg, self.scene.camera.fov_deg));
        } else {
            let mut cam_changed = false;
            egui::Grid::new("grid_cam").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                cam_changed |= vec3_row(ui, "Position xyz", &mut self.scene.camera.position, -100000.0..=100000.0, "", 0.01);
                ui.end_row();
                cam_changed |= srow(ui, "Yaw", &mut self.scene.camera.yaw_deg, -180.0..=180.0, "°");
                ui.end_row();
                cam_changed |= srow(ui, "Pitch", &mut self.scene.camera.pitch_deg, -89.0..=89.0, "°");
                ui.end_row();
                cam_changed |= srow(ui, "Roll", &mut self.scene.camera.roll_deg, -180.0..=180.0, "°");
                ui.end_row();
                cam_changed |= srow(ui, "Field of view", &mut self.scene.camera.fov_deg, 20.0..=110.0, "°");
                ui.end_row();
            });
            if cam_changed {
                self.scene.camera.sanitize();
                if self.mode == NavMode::FreeFlight || self.mode == NavMode::PrecisionDive {
                    self.velocity = Vec3::ZERO;
                }
                if self.mode == NavMode::FreeFlight || self.mode == NavMode::PrecisionDive {
                    self.precision.mark_safe(&self.scene.camera);
                }
            }
        }
        egui::Grid::new("grid_cam_extra").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            srow(ui, "Focus distance", &mut self.scene.camera.focus_distance, 0.05..=100.0, "");
            ui.end_row();
            srow(ui, "DoF aperture", &mut self.scene.render.dof_aperture, 0.0..=4.0, "");
            ui.end_row();
        });

        section(ui, "BOOKMARKS");
        ui.horizontal(|ui| {
            text_field(ui, &mut self.bookmark_name, "bookmark name", 150.0);
            if ui.button("Save position").on_hover_text("Remember this camera pose with the current world. Jump back from here or the Worlds sidebar.").clicked() {
                self.save_bookmark();
            }
        });
        let active = self.active_world_id.clone();
        let scene_id = self.scene.id.clone();
        let mut goto: Option<usize> = None;
        let mut del: Option<usize> = None;
        let list: Vec<(usize, Bookmark)> = self
            .project
            .bookmarks
            .iter()
            .cloned()
            .enumerate()
            .filter(|(_, b)| b.world_id == active || b.world_id == scene_id)
            .collect();
        if list.is_empty() {
            dim(ui, "No saved positions for this world yet. Save one above, leave the world, and return later.");
        } else {
            for (i, bm) in list.iter().rev().take(20) {
                ui.horizontal(|ui| {
                    if ui.small_button("Go").clicked() {
                        goto = Some(*i);
                    }
                    if ui.small_button("×").on_hover_text("Delete this bookmark.").clicked() {
                        del = Some(*i);
                    }
                    ui.label(RichText::new(truncate_text(&bm.name, 28)).size(12.5));
                });
            }
        }
        if let Some(i) = goto {
            self.goto_bookmark(i, ctx);
        }
        if let Some(i) = del {
            self.delete_bookmark(i);
        }
        self.scene.validate();
    }

    pub(crate) fn animation_tab_ui(&mut self, ui: &mut egui::Ui) {
        section(ui, "SCENE ANIMATION");
        ui.checkbox(&mut self.scene.animation.auto_animate, "Animate this scene continuously");
        egui::Grid::new("grid_scene_anim").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            srow(ui, "Fold amplitude", &mut self.scene.animation.fold_amp, 0.0..=0.45, "");
            ui.end_row();
            srow(ui, "Power amplitude", &mut self.scene.animation.power_amp, 0.0..=2.0, "");
            ui.end_row();
            srow(ui, "Rotation speed", &mut self.scene.animation.rotation_speed, -45.0..=45.0, "°/s");
            ui.end_row();
            srow(ui, "Emission pulse", &mut self.scene.animation.pulse_amp, 0.0..=1.0, "");
            ui.end_row();
            srow(ui, "Palette cycle", &mut self.scene.animation.palette_speed, -1.0..=1.0, " /s");
            ui.end_row();
            srow(ui, "Fog drift", &mut self.scene.animation.fog_speed, -2.0..=2.0, "");
            ui.end_row();
        });
        dim(ui, "Live animation runs from the render clock. Videos and frame sequences use their frame time, so exported motion is deterministic. Reduced Motion slows animation.");

        if self.is_2d() {
            self.scene.validate();
            return;
        }
        section(ui, "TIMELINE CHANNELS");
        dim(ui, "Select a keyframe in the bottom timeline (enter Cinematic Flight first) to animate camera channels, fractal parameters, fog, exposure, palette and light direction.");
        if self.mode != NavMode::Cinematic {
            if ui.add_sized([ui.available_width(), 28.0], egui::Button::new("Open Cinematic Flight").fill(C_CARD_HI)).clicked() {
                self.enter_mode(ui.ctx(), NavMode::Cinematic);
            }
        }
        if self.timeline.keys.is_empty() {
            dim(ui, "The timeline has no keys. Record a flight or enter Cinematic Flight to load the guided path.");
        } else if let Some(i) = self.timeline.selected {
            let key_count = self.timeline.keys.len();
            if let Some(k) = self.timeline.keys.get_mut(i) {
                ui.label(RichText::new(format!("Key {} of {} at {:.2}s", i + 1, key_count, k.t)).strong().size(13.0).color(C_TEXT));
                egui::Grid::new("grid_key_channels").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                    ui.label(RichText::new("Easing").size(12.5).color(C_DIM));
                    egui::ComboBox::from_id_salt("key_easing")
                        .width(ui.available_width())
                        .selected_text(k.easing.name())
                        .show_ui(ui, |ui| {
                            for e in Easing::ALL {
                                ui.selectable_value(&mut k.easing, e, e.name());
                            }
                        });
                    ui.end_row();
                    srow(ui, "Time (s)", &mut k.t, 0.0..=120.0, " s");
                    ui.end_row();
                    srow(ui, "Power Δ", &mut k.power_delta, -6.0..=6.0, "");
                    ui.end_row();
                    srow(ui, "Fold Δ", &mut k.fold_delta, -1.0..=1.0, "");
                    ui.end_row();
                    srow(ui, "Scale Δ", &mut k.scale_delta, -0.5..=1.0, "");
                    ui.end_row();
                    srow(ui, "Fog Δ", &mut k.fog_delta, -0.8..=4.0, "");
                    ui.end_row();
                    srow(ui, "Exposure Δ", &mut k.exposure_delta, -1.5..=2.0, "");
                    ui.end_row();
                    srow(ui, "Palette Δ", &mut k.palette_delta, -4.0..=4.0, "");
                    ui.end_row();
                    srow(ui, "Light azimuth Δ", &mut k.light_azimuth_delta, -180.0..=180.0, "°");
                    ui.end_row();
                });
                k.sanitize();
                if k.t > self.timeline.duration {
                    self.timeline.duration = k.t;
                }
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("Update key from camera").clicked() {
                    self.timeline_update_selected_camera();
                }
                if ui.button("Delete key").clicked() {
                    self.timeline_delete_key();
                }
            });
        } else {
            dim(ui, "No keyframe selected. Click a ◆ key in the timeline strip.");
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Save journey").clicked() {
                self.save_timeline_as_journey();
            }
            if ui.button("Reload world path").clicked() {
                self.timeline_reset_world_path();
            }
        });
        self.scene.validate();
    }
}
