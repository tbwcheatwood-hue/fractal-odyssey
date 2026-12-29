//! Right sidebar: Formula, Materials and Lighting tabs.

use crate::app::*;
use crate::model::*;
use crate::navigation::{NavMode, OrbitState};
use crate::ui::*;
use crate::worlds;
use eframe::egui;
use egui::RichText;

impl FractalOdysseyApp {
    pub(crate) fn right_panel_ui(&mut self, ctx: &egui::Context) {
        let frame = egui::Frame::default()
            .fill(C_PANEL)
            .inner_margin(egui::Margin::symmetric(12, 10))
            .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(38, 33, 64)));
        egui::SidePanel::right("inspector")
            .resizable(true)
            .default_width(332.0)
            .width_range(288.0..=450.0)
            .frame(frame)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Sculpt").family(display_font()).size(20.0).color(C_GOLD));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let can_redo = self.history_idx + 1 < self.history.len();
                        if ui.add_enabled(can_redo, egui::Button::new("↷")).on_hover_text("Redo (Ctrl+Shift+Z)").clicked() {
                            self.redo();
                        }
                        let can_undo = self.history_idx > 0;
                        if ui.add_enabled(can_undo, egui::Button::new("↶")).on_hover_text("Undo (Ctrl+Z)").clicked() {
                            self.undo();
                        }
                        if self.scene.experimental {
                            ui.label(RichText::new("EXPERIMENTAL").size(10.5).color(C_WARN)).on_hover_text("This scene mixes formulas or was blended from different formulas. Inspect the result before saving.");
                        }
                    });
                });
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    for tab in [RightTab::Formula, RightTab::Material, RightTab::Lighting, RightTab::Camera, RightTab::Animation] {
                        let label = match tab {
                            RightTab::Formula => "Formula",
                            RightTab::Material => "Material",
                            RightTab::Lighting => "Lighting",
                            RightTab::Camera => "Camera",
                            RightTab::Animation => "Motion",
                        };
                        if ui.selectable_label(self.right_tab == tab, RichText::new(label).size(12.5)).clicked() {
                            self.right_tab = tab;
                        }
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    // Keep slider labels compact in a narrow sidebar.
                    ui.spacing_mut().slider_width = (ui.available_width() - 150.0).clamp(80.0, 190.0);
                    match self.right_tab {
                        RightTab::Formula => self.formula_tab_ui(ui, ctx),
                        RightTab::Material => self.material_tab_ui(ui),
                        RightTab::Lighting => self.lighting_tab_ui(ui),
                        RightTab::Camera => self.camera_tab_ui(ui, ctx),
                        RightTab::Animation => self.animation_tab_ui(ui),
                    }
                });
            });
    }

    // ------------------------------------------------------------------
    // Formula / sculpting
    // ------------------------------------------------------------------
    pub(crate) fn formula_tab_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // A/B stash + blend
        ui.horizontal(|ui| {
            if ui.small_button("Store A").on_hover_text("Stash the current scene in slot A.").clicked() {
                self.slot_a = (self.scene.clone(), self.base_iterations);
                self.toast("Stashed current scene in slot A.");
            }
            if ui.small_button("Store B").on_hover_text("Stash the current scene in slot B.").clicked() {
                self.slot_b = (self.scene.clone(), self.base_iterations);
                self.toast("Stashed current scene in slot B.");
            }
            if ui.small_button("View A").clicked() {
                self.load_slot('a');
            }
            if ui.small_button("View B").clicked() {
                self.load_slot('b');
            }
            if ui.small_button("Blend A/B…").on_hover_text("Blend presets, not only A and B, in the Blend window.").clicked() {
                self.open_modal(ctx, Modal::Blend);
            }
        });
        ui.add_space(4.0);
        ui_separator(ui);

        // Formula selector
        let mut pick: Option<FormulaId> = None;
        egui::ComboBox::from_id_salt("formula_combo")
            .width(ui.available_width())
            .selected_text(RichText::new(format!("{}", self.scene.formula.name())).size(14.0))
            .show_ui(ui, |ui| {
                ui.label(RichText::new("3D fractal families").size(11.0).color(C_DIM));
                for f in FormulaId::ALL_3D {
                    if ui.selectable_label(self.scene.formula == f, f.name()).on_hover_text(f.limits()).clicked() {
                        pick = Some(f);
                    }
                }
                ui.separator();
                ui.label(RichText::new("2D gallery families").size(11.0).color(C_DIM));
                for f in FormulaId::ALL_2D {
                    if ui.selectable_label(self.scene.formula == f, f.name()).on_hover_text(f.limits()).clicked() {
                        pick = Some(f);
                    }
                }
            });
        if let Some(f) = pick {
            self.set_formula(f);
        }
        dim(ui, self.scene.formula.description());
        dim(ui, self.scene.formula.limits());
        ui.add_space(4.0);

        let f = &mut self.scene.fractal;
        let formula = self.scene.formula;
        let is_2d = formula.is_2d();
        let mut changed = false;
        let mut shape_changed = false;
        egui::Grid::new("grid_fractal").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            changed |= srow(ui, "Power", &mut f.power, 2.0..=16.0, "");
            ui.end_row();
            changed |= srow(ui, "Scale", &mut f.scale, 0.5..=4.0, "");
            ui.end_row();
            changed |= srow(ui, "Fold", &mut f.fold, 0.05..=3.0, "");
            ui.end_row();
            changed |= srow(ui, "Bailout", &mut f.bailout, 1.5..=64.0, "");
            ui.end_row();
            let (imin, imax) = if is_2d { (8u32, 512u32) } else { (2u32, 32u32) };
            changed |= srow_int(ui, "Iterations", &mut f.iterations, imin..=imax, "");
            ui.end_row();
            changed |= srow(ui, "DE scale", &mut f.de_scale, 0.3..=2.5, "");
            ui.end_row();
            changed |= srow(ui, "Twist", &mut f.twist, -2.0..=2.0, "");
            ui.end_row();
            changed |= srow_int(ui, "Symmetry", &mut f.symmetry, 0..=12, "×");
            ui.end_row();
            changed |= srow(ui, "Repeat", &mut f.repeat, -6.0..=6.0, "");
            ui.end_row();
            if formula == FormulaId::Hybrid {
                changed |= srow(ui, "Bulb ↔ box", &mut f.blend, 0.0..=1.0, "");
                ui.end_row();
            }
            if is_2d {
                changed |= srow(ui, "2D zoom log₂", &mut f.zoom_2d, -2.0..=16.0, "");
                ui.end_row();
                ui.label(RichText::new("Zoom").size(12.5).color(C_DIM));
                ui.label(format!("{:.2}×", f.zoom_2d.exp2()));
                ui.end_row();
            }
            changed |= vec3_row(ui, "Rotation °", &mut f.rotation, -180.0..=180.0, "", 0.5);
            ui.end_row();
            changed |= vec3_row(ui, if formula == FormulaId::Julia3D || formula == FormulaId::Julia2D { "Julia const" } else { "Offset" }, &mut f.offset, -2.0..=2.0, "", 0.005);
            ui.end_row();
        });
        shape_changed |= changed;
        if formula == FormulaId::Hybrid && changed {
            dim(ui, "Hybrid blends a power-8 bulb with a Mandelbox. Values near 0.35–0.6 work best.");
        }
        if f.repeat.abs() > 0.05 && !is_2d {
            ui.label(RichText::new("Non-zero Repeat repeats the domain and can create an infinite lattice. If the frame turns dense or slow, choose Reload guided path / Reset world.").size(11.5).color(C_WARN));
        }
        if is_2d {
            ui.label(RichText::new("2D zoom is 2^x. Float32 detail holds well to about 2^11; press R to reset the view.").size(11.5).color(C_DIM));
        }
        if changed {
            self.scene.palette_offset = 0.0;
            if shape_changed {
                self.base_iterations = self.scene.fractal.iterations;
                if self.scene.formula.is_2d() {
                    self.base_iterations = self.scene.fractal.iterations.clamp(8, 512);
                }
                self.scene.validate();
            }
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Reset world").on_hover_text("Restore the active curated world or the starting scene.").clicked() {
                self.reset_world();
            }
            if ui.button("Import JSON…").on_hover_text("Load a portable scene preset (.json).").clicked() {
                self.import_scene_dialog();
            }
            if ui.button("Export JSON…").on_hover_text("Save this scene as a portable versioned JSON preset.").clicked() {
                self.export_scene_dialog();
            }
        });
        if !self.is_2d() {
            ui.add_space(4.0);
            if ui.add_sized([ui.available_width(), 28.0], egui::Button::new(RichText::new("★  Surprise Me").color(C_BG).strong()).fill(C_GOLD)).clicked() {
                self.surprise_me();
            }
            dim(ui, "Surprise Me uses the lock checkboxes in the Worlds sidebar.");
        }
        self.scene.validate();
    }

    pub(crate) fn load_slot(&mut self, slot: char) {
        let (src, base) = if slot == 'a' { self.slot_a.clone() } else { self.slot_b.clone() };
        self.record_before_action();
        if self.recording.is_some() {
            self.recording = None;
        }
        let mut scene = src;
        self.base_iterations = base;
        worlds::apply_quality(&mut scene, self.settings.quality, self.base_iterations);
        scene.validate();
        self.scene = scene;
        self.active_world_id = self.scene.id.clone();
        self.mode = NavMode::FreeFlight;
        self.velocity = glam::Vec3::ZERO;
        self.roll_vel = 0.0;
        self.precision.reset(&self.scene.camera);
        self.orbit = OrbitState::from_pose(&self.scene.camera, self.orbit_target_default());
        self.timeline = TimelineState::empty(&self.scene);
        if !self.scene.formula.is_2d() {
            self.timeline = self.timeline_for_scene(&self.scene);
        }
        self.guided_keys = self.timeline.keys.clone();
        self.guided_duration = self.timeline.duration.max(1.0);
        self.guided_name = self.timeline.name.clone();
        self.after_action();
        self.toast(format!("Loaded slot {}.", slot.to_ascii_uppercase()));
    }

    // ------------------------------------------------------------------
    // Material and palette
    // ------------------------------------------------------------------
    pub(crate) fn material_tab_ui(&mut self, ui: &mut egui::Ui) {
        section(ui, "PALETTE");
        let mut pick_palette: Option<&'static str> = None;
        egui::ComboBox::from_id_salt("palette_combo")
            .width(ui.available_width())
            .selected_text(RichText::new(self.scene.palette_name.clone()).size(13.5))
            .show_ui(ui, |ui| {
                for name in worlds::PALETTE_NAMES {
                    if ui.selectable_label(self.scene.palette_name == name, name).clicked() {
                        pick_palette = Some(name);
                    }
                }
            });
        if let Some(name) = pick_palette {
            self.scene.palette = worlds::palette(name);
            self.scene.palette_name = name.to_string();
            self.scene.palette_offset = 0.0;
        }
        egui::Grid::new("grid_palette").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
            let labels = ["Deep", "Low", "Mid", "Accent", "Highlight", "Cool"];
            for (i, label) in labels.iter().enumerate() {
                ui.label(RichText::new(*label).size(12.5).color(C_DIM));
                ui.color_edit_button_rgb(&mut self.scene.palette[i]);
                ui.end_row();
            }
        });
        if srow(ui, "Palette cycle", &mut self.scene.palette_offset, -2.0..=2.0, "") {
            // manual palette shift; animated worlds add on top in the shader
        }
        dim(ui, "Palette colors map dark → accent → highlight. Color modes below decide which pattern drives the lookup.");
        ui.add_space(2.0);

        section(ui, "SURFACE");
        let m = &mut self.scene.material;
        egui::Grid::new("grid_material").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label(RichText::new("Color mode").size(12.5).color(C_DIM));
            egui::ComboBox::from_id_salt("color_mode")
                .width(ui.available_width())
                .selected_text(m.color_mode.name())
                .show_ui(ui, |ui| {
                    for c in ColorMode::ALL {
                        ui.selectable_value(&mut m.color_mode, c, c.name());
                    }
                });
            ui.end_row();
            ui.label(RichText::new("Pattern").size(12.5).color(C_DIM));
            egui::ComboBox::from_id_salt("pattern_mode")
                .width(ui.available_width())
                .selected_text(m.pattern.name())
                .show_ui(ui, |ui| {
                    for p in SurfacePattern::ALL {
                        ui.selectable_value(&mut m.pattern, p, p.name());
                    }
                });
            ui.end_row();
            crow(ui, "Albedo tint", &mut m.albedo);
            ui.end_row();
            srow(ui, "Metallic", &mut m.metallic, 0.0..=1.0, "");
            ui.end_row();
            srow(ui, "Roughness", &mut m.roughness, 0.04..=1.0, "");
            ui.end_row();
            srow(ui, "Reflectance", &mut m.reflectance, 0.0..=1.0, "");
            ui.end_row();
            srow(ui, "Glass tint", &mut m.glass, 0.0..=1.0, "");
            ui.end_row();
            srow(ui, "Iridescence", &mut m.iridescence, 0.0..=1.0, "");
            ui.end_row();
            srow(ui, "Pattern mix", &mut m.pattern_strength, 0.0..=1.0, "");
            ui.end_row();
            crow(ui, "Emission", &mut m.emission);
            ui.end_row();
            srow(ui, "Emission power", &mut m.emission_strength, 0.0..=8.0, "");
            ui.end_row();
        });
        dim(ui, "Glass is a thin highlight tint, not true refraction. Traced reflection is one optional reflected ray, not path tracing.");

        section(ui, "OPTIONAL RAY FEATURES");
        ui.checkbox(&mut self.scene.render.reflections, "Traced reflection (experimental)");
        ui.checkbox(&mut self.scene.render.bloom, "Bloom");
        if srow(ui, "Depth of field", &mut self.scene.render.dof_aperture, 0.0..=4.0, "") {
            if self.scene.render.dof_aperture > 0.001 {
                dim(ui, "DoF blurs using the accumulated distance and the camera focus distance (Camera tab).");
            }
        }
        ui.checkbox(&mut self.scene.render.ambient_occlusion, "Ambient occlusion");
        ui.checkbox(&mut self.scene.render.soft_shadows, "Soft shadows");
        ui.checkbox(&mut self.scene.render.volumetric_fog, "Volumetric fog and light shafts");
        self.scene.validate();
    }

    // ------------------------------------------------------------------
    // Lighting
    // ------------------------------------------------------------------
    pub(crate) fn lighting_tab_ui(&mut self, ui: &mut egui::Ui) {
        let l = &mut self.scene.lighting;
        section(ui, "KEY LIGHT");
        egui::Grid::new("grid_key").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            srow(ui, "Azimuth", &mut l.key_azimuth, -180.0..=180.0, "°");
            ui.end_row();
            srow(ui, "Elevation", &mut l.key_elevation, -89.0..=89.0, "°");
            ui.end_row();
            srow(ui, "Intensity", &mut l.key_intensity, 0.0..=12.0, "");
            ui.end_row();
            crow(ui, "Color", &mut l.key_color);
            ui.end_row();
        });
        section(ui, "FILL & RIM");
        egui::Grid::new("grid_fillrim").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            srow(ui, "Fill azimuth", &mut l.fill_azimuth, -180.0..=180.0, "°");
            ui.end_row();
            srow(ui, "Fill elevation", &mut l.fill_elevation, -89.0..=89.0, "°");
            ui.end_row();
            srow(ui, "Fill intensity", &mut l.fill_intensity, 0.0..=8.0, "");
            ui.end_row();
            crow(ui, "Fill color", &mut l.fill_color);
            ui.end_row();
            srow(ui, "Rim azimuth", &mut l.rim_azimuth, -180.0..=180.0, "°");
            ui.end_row();
            srow(ui, "Rim elevation", &mut l.rim_elevation, -89.0..=89.0, "°");
            ui.end_row();
            srow(ui, "Rim intensity", &mut l.rim_intensity, 0.0..=8.0, "");
            ui.end_row();
            crow(ui, "Rim color", &mut l.rim_color);
            ui.end_row();
        });
        section(ui, "POINT LIGHT & AMBIENT");
        egui::Grid::new("grid_point").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            vec3_row(ui, "Point position", &mut l.point_pos, -50.0..=50.0, "", 0.01);
            ui.end_row();
            crow(ui, "Point color", &mut l.point_color);
            ui.end_row();
            srow(ui, "Point intensity", &mut l.point_intensity, 0.0..=40.0, "");
            ui.end_row();
            srow(ui, "Point radius", &mut l.point_radius, 0.1..=12.0, "");
            ui.end_row();
            crow(ui, "Ambient color", &mut l.ambient_color);
            ui.end_row();
            srow(ui, "Ambient level", &mut l.ambient_intensity, 0.0..=4.0, "");
            ui.end_row();
        });
        section(ui, "ATMOSPHERE");
        egui::Grid::new("grid_fog").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            crow(ui, "Fog color", &mut l.fog_color);
            ui.end_row();
            srow(ui, "Fog density", &mut l.fog_density, 0.0..=1.0, "");
            ui.end_row();
            srow(ui, "Fog height", &mut l.fog_height, -10.0..=10.0, "");
            ui.end_row();
            srow(ui, "Fog falloff", &mut l.fog_falloff, 0.0..=4.0, "");
            ui.end_row();
            srow(ui, "Light shafts", &mut l.volumetric_strength, 0.0..=4.0, "");
            ui.end_row();
        });
        section(ui, "IMAGE & TONE");
        egui::Grid::new("grid_tone").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            srow(ui, "Exposure", &mut l.exposure, 0.1..=5.0, "");
            ui.end_row();
            srow(ui, "Saturation", &mut l.saturation, 0.0..=2.0, "");
            ui.end_row();
            srow(ui, "Contrast", &mut l.contrast, 0.5..=2.0, "");
            ui.end_row();
            srow(ui, "Vignette", &mut l.vignette, 0.0..=1.0, "");
            ui.end_row();
            srow(ui, "AO strength", &mut l.ao_strength, 0.0..=1.5, "");
            ui.end_row();
            srow(ui, "Shadow softness", &mut l.shadow_softness, 0.5..=30.0, "");
            ui.end_row();
            srow(ui, "Bloom threshold", &mut l.bloom_threshold, 0.0..=4.0, "");
            ui.end_row();
            srow(ui, "Bloom strength", &mut l.bloom_strength, 0.0..=2.0, "");
            ui.end_row();
            srow(ui, "Reflection mix", &mut l.reflection_strength, 0.0..=2.0, "");
            ui.end_row();
            srow(ui, "Film grain", &mut l.film_grain, 0.0..=0.2, "");
            ui.end_row();
            srow(ui, "Flash limit", &mut l.flash_limit, 0.5..=30.0, "");
            ui.end_row();
        });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.scene.render.bloom, "Bloom");
            ui.checkbox(&mut self.scene.render.volumetric_fog, "Fog");
            ui.checkbox(&mut self.scene.render.soft_shadows, "Shadows");
            ui.checkbox(&mut self.scene.render.ambient_occlusion, "AO");
        });
        dim(ui, "Eco quality turns shadows off; Ultra adds one traced reflection. Reduced-motion and flash settings are in Settings.");
        self.scene.validate();
    }
}

fn ui_separator(ui: &mut egui::Ui) {
    ui.separator();
}
