//! Inspector tabs: formula/sculpt, material, lighting, camera, animation.

use crate::app::*;
use crate::model::*;
use crate::navigation::{self, NavMode, OrbitState};
use crate::ui::*;
use crate::worlds;
use eframe::egui;
use egui::RichText;
use glam::Vec3;

impl FractalOdysseyApp {
    pub(crate) fn right_panel_ui(&mut self, ctx: &egui::Context) {
        let frame = egui::Frame::default()
            .fill(C_PANEL)
            .inner_margin(egui::Margin::symmetric(12, 10))
            .stroke(egui::Stroke::new(
                1.0_f32,
                egui::Color32::from_rgb(38, 33, 64),
            ));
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
                            self.dispatch(ctx, AppCommand::Redo);
                        }
                        let can_undo = self.history_idx > 0;
                        if ui.add_enabled(can_undo, egui::Button::new("↶")).on_hover_text("Undo (Ctrl+Z)").clicked() {
                            self.dispatch(ctx, AppCommand::Undo);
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

    pub(crate) fn formula_tab_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let fractal_before = self.scene.fractal.clone();
        let palette_offset_before = self.scene.palette_offset;
        // A/B stash + blend
        ui.horizontal(|ui| {
            if ui
                .small_button("Store A")
                .on_hover_text("Stash the current scene in slot A.")
                .clicked()
            {
                self.slot_a = (self.scene.clone(), self.base_iterations);
                self.toast("Stashed current scene in slot A.");
            }
            if ui
                .small_button("Store B")
                .on_hover_text("Stash the current scene in slot B.")
                .clicked()
            {
                self.slot_b = (self.scene.clone(), self.base_iterations);
                self.toast("Stashed current scene in slot B.");
            }
            if ui.small_button("View A").clicked() {
                self.load_slot('a');
            }
            if ui.small_button("View B").clicked() {
                self.load_slot('b');
            }
            if ui
                .small_button("Blend A/B…")
                .on_hover_text("Blend presets, not only A and B, in the Blend window.")
                .clicked()
            {
                self.open_modal(ctx, Modal::Blend);
            }
        });
        ui.add_space(4.0);
        ui_separator(ui);

        // Formula selector
        let mut pick: Option<FormulaId> = None;
        egui::ComboBox::from_id_salt("formula_combo")
            .width(ui.available_width())
            .selected_text(RichText::new(self.scene.formula.name().to_string()).size(14.0))
            .show_ui(ui, |ui| {
                ui.label(RichText::new("3D fractal families").size(11.0).color(C_DIM));
                for f in FormulaId::ALL_3D {
                    if ui
                        .selectable_label(self.scene.formula == f, f.name())
                        .on_hover_text(f.limits())
                        .clicked()
                    {
                        pick = Some(f);
                    }
                }
                ui.separator();
                ui.label(RichText::new("2D gallery families").size(11.0).color(C_DIM));
                for f in FormulaId::ALL_2D {
                    if ui
                        .selectable_label(self.scene.formula == f, f.name())
                        .on_hover_text(f.limits())
                        .clicked()
                    {
                        pick = Some(f);
                    }
                }
            });
        if let Some(f) = pick {
            self.dispatch(ui.ctx(), AppCommand::SetFormula(f));
        }
        dim(ui, self.scene.formula.description());
        dim(ui, self.scene.formula.limits());
        ui.add_space(4.0);

        let f = &mut self.scene.fractal;
        let formula = self.scene.formula;
        let is_2d = formula.is_2d();
        let mut changed = false;
        let mut shape_changed = false;
        egui::Grid::new("grid_fractal")
            .num_columns(2)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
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
                changed |= vec3_row(
                    ui,
                    if formula == FormulaId::Julia3D || formula == FormulaId::Julia2D {
                        "Julia const"
                    } else {
                        "Offset"
                    },
                    &mut f.offset,
                    -2.0..=2.0,
                    "",
                    0.005,
                );
                ui.end_row();
            });
        shape_changed |= changed;
        if formula == FormulaId::Hybrid && changed {
            dim(
                ui,
                "Hybrid blends a power-8 bulb with a Mandelbox. Values near 0.35–0.6 work best.",
            );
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
            if ui
                .button("Reset world")
                .on_hover_text("Restore the active curated world or the starting scene.")
                .clicked()
            {
                self.dispatch(ui.ctx(), AppCommand::ResetWorld);
            }
            if ui
                .button("Import JSON…")
                .on_hover_text("Load a portable scene preset (.json).")
                .clicked()
            {
                self.import_scene_dialog(); // native dialog + SceneDocument parser
            }
            if ui
                .button("Export JSON…")
                .on_hover_text("Save this scene as a portable versioned JSON preset.")
                .clicked()
            {
                self.export_scene_dialog(); // native dialog + SceneDocument serializer
            }
        });
        if !self.is_2d() {
            ui.add_space(4.0);
            if ui
                .add_sized(
                    [ui.available_width(), 28.0],
                    egui::Button::new(RichText::new("★  Surprise Me").color(C_BG).strong())
                        .fill(C_GOLD),
                )
                .clicked()
            {
                self.dispatch(ui.ctx(), AppCommand::SurpriseMe);
            }
            dim(
                ui,
                "Surprise Me uses the lock checkboxes in the Worlds sidebar.",
            );
        }
        self.scene.validate();
        if self.scene.fractal != fractal_before
            || self.scene.palette_offset != palette_offset_before
        {
            let ctx = ui.ctx().clone();
            self.dispatch(
                &ctx,
                AppCommand::SetFractal(Box::new(self.scene.fractal.clone())),
            );
        }
    }

    pub(crate) fn load_slot(&mut self, slot: char) {
        let (src, base) = if slot == 'a' {
            self.slot_a.clone()
        } else {
            self.slot_b.clone()
        };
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

    pub(crate) fn material_tab_ui(&mut self, ui: &mut egui::Ui) {
        let palette_before = self.scene.palette;
        let palette_name_before = self.scene.palette_name.clone();
        let palette_offset_before = self.scene.palette_offset;
        let material_before = self.scene.material.clone();
        let render_before = self.scene.render.clone();
        section(ui, "PALETTE");
        let mut pick_palette: Option<&'static str> = None;
        egui::ComboBox::from_id_salt("palette_combo")
            .width(ui.available_width())
            .selected_text(RichText::new(self.scene.palette_name.clone()).size(13.5))
            .show_ui(ui, |ui| {
                for name in worlds::PALETTE_NAMES {
                    if ui
                        .selectable_label(self.scene.palette_name == name, name)
                        .clicked()
                    {
                        pick_palette = Some(name);
                    }
                }
            });
        if let Some(name) = pick_palette {
            self.scene.palette = worlds::palette(name);
            self.scene.palette_name = name.to_string();
            self.scene.palette_offset = 0.0;
        }
        egui::Grid::new("grid_palette")
            .num_columns(2)
            .spacing([8.0, 5.0])
            .show(ui, |ui| {
                let labels = ["Deep", "Low", "Mid", "Accent", "Highlight", "Cool"];
                for (i, label) in labels.iter().enumerate() {
                    ui.label(RichText::new(*label).size(12.5).color(C_DIM));
                    ui.color_edit_button_rgb(&mut self.scene.palette[i]);
                    ui.end_row();
                }
            });
        if srow(
            ui,
            "Palette cycle",
            &mut self.scene.palette_offset,
            -2.0..=2.0,
            "",
        ) {
            // manual palette shift; animated worlds add on top in the shader
        }
        dim(ui, "Palette colors map dark → accent → highlight. Color modes below decide which pattern drives the lookup.");
        ui.add_space(2.0);

        section(ui, "SURFACE");
        let m = &mut self.scene.material;
        egui::Grid::new("grid_material")
            .num_columns(2)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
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
                srow(
                    ui,
                    "Emission power",
                    &mut m.emission_strength,
                    0.0..=8.0,
                    "",
                );
                ui.end_row();
            });
        dim(ui, "Glass is a thin highlight tint, not true refraction. Traced reflection is one optional reflected ray, not path tracing.");

        section(ui, "OPTIONAL RAY FEATURES");
        ui.checkbox(
            &mut self.scene.render.reflections,
            "Traced reflection (experimental)",
        );
        ui.checkbox(&mut self.scene.render.bloom, "Bloom");
        if srow(
            ui,
            "Depth of field",
            &mut self.scene.render.dof_aperture,
            0.0..=4.0,
            "",
        ) && self.scene.render.dof_aperture > 0.001
        {
            dim(ui, "DoF blurs using the accumulated distance and the camera focus distance (Camera tab).");
        }
        ui.checkbox(
            &mut self.scene.render.ambient_occlusion,
            "Ambient occlusion",
        );
        ui.checkbox(&mut self.scene.render.soft_shadows, "Soft shadows");
        ui.checkbox(
            &mut self.scene.render.volumetric_fog,
            "Volumetric fog and light shafts",
        );
        self.scene.validate();
        let ctx = ui.ctx().clone();
        if self.scene.palette != palette_before || self.scene.palette_name != palette_name_before {
            self.dispatch(
                &ctx,
                AppCommand::SetPalette {
                    name: self.scene.palette_name.clone(),
                    colors: self.scene.palette,
                },
            );
        }
        if self.scene.palette_offset != palette_offset_before {
            self.dispatch(
                &ctx,
                AppCommand::SetPaletteOffset(self.scene.palette_offset),
            );
        }
        if self.scene.material != material_before {
            self.dispatch(
                &ctx,
                AppCommand::SetMaterial(Box::new(self.scene.material.clone())),
            );
        }
        if self.scene.render != render_before {
            self.dispatch(
                &ctx,
                AppCommand::SetRender(Box::new(self.scene.render.clone())),
            );
        }
    }

    pub(crate) fn lighting_tab_ui(&mut self, ui: &mut egui::Ui) {
        let lighting_before = self.scene.lighting.clone();
        let render_before = self.scene.render.clone();
        let l = &mut self.scene.lighting;
        section(ui, "KEY LIGHT");
        egui::Grid::new("grid_key")
            .num_columns(2)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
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
        egui::Grid::new("grid_fillrim")
            .num_columns(2)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                srow(ui, "Fill azimuth", &mut l.fill_azimuth, -180.0..=180.0, "°");
                ui.end_row();
                srow(
                    ui,
                    "Fill elevation",
                    &mut l.fill_elevation,
                    -89.0..=89.0,
                    "°",
                );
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
        egui::Grid::new("grid_point")
            .num_columns(2)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                vec3_row(
                    ui,
                    "Point position",
                    &mut l.point_pos,
                    -50.0..=50.0,
                    "",
                    0.01,
                );
                ui.end_row();
                crow(ui, "Point color", &mut l.point_color);
                ui.end_row();
                srow(
                    ui,
                    "Point intensity",
                    &mut l.point_intensity,
                    0.0..=40.0,
                    "",
                );
                ui.end_row();
                srow(ui, "Point radius", &mut l.point_radius, 0.1..=12.0, "");
                ui.end_row();
                crow(ui, "Ambient color", &mut l.ambient_color);
                ui.end_row();
                srow(ui, "Ambient level", &mut l.ambient_intensity, 0.0..=4.0, "");
                ui.end_row();
            });
        section(ui, "ATMOSPHERE");
        egui::Grid::new("grid_fog")
            .num_columns(2)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                crow(ui, "Fog color", &mut l.fog_color);
                ui.end_row();
                srow(ui, "Fog density", &mut l.fog_density, 0.0..=1.0, "");
                ui.end_row();
                srow(ui, "Fog height", &mut l.fog_height, -10.0..=10.0, "");
                ui.end_row();
                srow(ui, "Fog falloff", &mut l.fog_falloff, 0.0..=4.0, "");
                ui.end_row();
                srow(
                    ui,
                    "Light shafts",
                    &mut l.volumetric_strength,
                    0.0..=4.0,
                    "",
                );
                ui.end_row();
            });
        section(ui, "IMAGE & TONE");
        egui::Grid::new("grid_tone")
            .num_columns(2)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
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
                srow(
                    ui,
                    "Shadow softness",
                    &mut l.shadow_softness,
                    0.5..=30.0,
                    "",
                );
                ui.end_row();
                srow(ui, "Bloom threshold", &mut l.bloom_threshold, 0.0..=4.0, "");
                ui.end_row();
                srow(ui, "Bloom strength", &mut l.bloom_strength, 0.0..=2.0, "");
                ui.end_row();
                srow(
                    ui,
                    "Reflection mix",
                    &mut l.reflection_strength,
                    0.0..=2.0,
                    "",
                );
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
        let ctx = ui.ctx().clone();
        if self.scene.lighting != lighting_before {
            self.dispatch(
                &ctx,
                AppCommand::SetLighting(Box::new(self.scene.lighting.clone())),
            );
        }
        if self.scene.render != render_before {
            self.dispatch(
                &ctx,
                AppCommand::SetRender(Box::new(self.scene.render.clone())),
            );
        }
    }

    pub(crate) fn camera_tab_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let settings_before = self.settings.clone();
        let camera_before = self.scene.camera.clone();
        let render_before = self.scene.render.clone();
        section(ui, "NAVIGATION");
        dim(ui, self.mode.description());
        let is_2d = self.is_2d();
        if !is_2d {
            ui.horizontal_wrapped(|ui| {
                let can_capture = self.pointer_locked || self.can_capture_mouse();
                let lock_label = if self.pointer_locked {
                    "Release mouse (F2)"
                } else {
                    "Capture mouse (F2)"
                };
                let lock_help = if can_capture {
                    "Captured mouse gives direct look control. Esc or F2 releases it."
                } else {
                    "Mouse capture works in Free Flight, Precision Dive and manual Cinematic look."
                };
                let lock_btn = ui
                    .add_enabled(can_capture, egui::Button::new(lock_label))
                    .on_hover_text(lock_help);
                if lock_btn.clicked() {
                    let locked = !self.pointer_locked;
                    self.set_pointer_lock(ctx, locked);
                }
                ui.label(
                    RichText::new(format!("Mode: {}", self.mode.short_name()))
                        .size(12.0)
                        .color(C_DIM),
                );
            });
            egui::Grid::new("grid_nav_settings")
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    srow(
                        ui,
                        "Mouse sensitivity",
                        &mut self.settings.mouse_sensitivity,
                        0.2..=4.0,
                        "×",
                    );
                    ui.end_row();
                    srow(
                        ui,
                        "Flight speed",
                        &mut self.settings.base_speed,
                        0.05..=30.0,
                        " u/s",
                    );
                    ui.end_row();
                    srow(
                        ui,
                        "Boost multiplier",
                        &mut self.settings.boost_multiplier,
                        1.0..=10.0,
                        "×",
                    );
                    ui.end_row();
                    srow(ui, "Inertia", &mut self.settings.inertia, 0.0..=0.95, "");
                    ui.end_row();
                });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.settings.invert_y, "Invert Y");
                ui.checkbox(
                    &mut self.settings.collision_avoidance,
                    "Collision avoidance",
                );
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
                    self.dispatch(ui.ctx(), AppCommand::MarkSafePosition);
                }
                if ui.button("Return to safe (R)").on_hover_text("Instantly return to the last safe camera. Also works from extreme zoom and invalid parameters.").clicked() {
                    self.safe_return(ctx); // UI-only recovery path (no command equivalent)
                }
                if ui.button("Reset camera").on_hover_text("Move the camera back to the world's starting view.").clicked() {
                    self.dispatch(ctx, AppCommand::ResetCamera);
                }
            });

            if self.mode == NavMode::Orbit {
                section(ui, "ORBIT TARGET");
                egui::Grid::new("grid_orbit")
                    .num_columns(2)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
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
                        ui.add(
                            egui::DragValue::new(&mut self.orbit.distance)
                                .range(0.05..=80.0)
                                .speed(0.01)
                                .suffix(" u"),
                        );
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
            if srow(
                ui,
                "2D zoom log₂",
                &mut self.scene.fractal.zoom_2d,
                -2.0..=16.0,
                "",
            ) {
                self.scene.validate();
            }
            ui.label(
                RichText::new(format!(
                    "Current magnification: {:.2}×",
                    self.scene.fractal.zoom_2d.exp2()
                ))
                .size(12.0)
                .color(C_DIM),
            );
            if ui.button("Reset 2D view").clicked() {
                self.dispatch(ui.ctx(), AppCommand::Reset2DView);
            }
            dim(ui, "Zoom is stored as log₂ and rendered in float32. Expect detail to break down beyond roughly 2^11; very deep zoom would need a multi-precision renderer, which this build does not include.");
        }

        // Editable camera pose (not while a timeline/guided path drives it, or in Orbit).
        let cinematic_driven = self.mode == NavMode::Cinematic
            && !self.timeline.manual_edit
            && !self.timeline.keys.is_empty();
        let guided_driven = self.mode == NavMode::Guided;
        section(ui, "CAMERA POSE");
        if is_2d {
            let mut cx = self.scene.camera.position[0];
            let mut cy = self.scene.camera.position[1];
            let mut center_changed = false;
            egui::Grid::new("grid_cam2d")
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label(RichText::new("Centre x").size(12.5).color(C_DIM));
                    if ui
                        .add(
                            egui::DragValue::new(&mut cx)
                                .range(-8.0..=8.0)
                                .speed(0.002)
                                .max_decimals(6),
                        )
                        .changed()
                    {
                        self.scene.camera.position[0] = cx;
                        self.scene.camera.position_lo[0] = 0.0;
                        center_changed = true;
                    }
                    ui.end_row();
                    ui.label(RichText::new("Centre y").size(12.5).color(C_DIM));
                    if ui
                        .add(
                            egui::DragValue::new(&mut cy)
                                .range(-8.0..=8.0)
                                .speed(0.002)
                                .max_decimals(6),
                        )
                        .changed()
                    {
                        self.scene.camera.position[1] = cy;
                        self.scene.camera.position_lo[1] = 0.0;
                        center_changed = true;
                    }
                    ui.end_row();
                });
            if center_changed {
                self.scene.camera.sanitize();
            }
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
            egui::Grid::new("grid_cam")
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    cam_changed |= vec3_row(
                        ui,
                        "Position xyz",
                        &mut self.scene.camera.position,
                        -100000.0..=100000.0,
                        "",
                        0.01,
                    );
                    ui.end_row();
                    cam_changed |= srow(
                        ui,
                        "Yaw",
                        &mut self.scene.camera.yaw_deg,
                        -180.0..=180.0,
                        "°",
                    );
                    ui.end_row();
                    cam_changed |= srow(
                        ui,
                        "Pitch",
                        &mut self.scene.camera.pitch_deg,
                        -89.0..=89.0,
                        "°",
                    );
                    ui.end_row();
                    cam_changed |= srow(
                        ui,
                        "Roll",
                        &mut self.scene.camera.roll_deg,
                        -180.0..=180.0,
                        "°",
                    );
                    ui.end_row();
                    cam_changed |= srow(
                        ui,
                        "Field of view",
                        &mut self.scene.camera.fov_deg,
                        20.0..=110.0,
                        "°",
                    );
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
        egui::Grid::new("grid_cam_extra")
            .num_columns(2)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                srow(
                    ui,
                    "Focus distance",
                    &mut self.scene.camera.focus_distance,
                    0.05..=100.0,
                    "",
                );
                ui.end_row();
                srow(
                    ui,
                    "DoF aperture",
                    &mut self.scene.render.dof_aperture,
                    0.0..=4.0,
                    "",
                );
                ui.end_row();
            });

        section(ui, "BOOKMARKS");
        ui.horizontal(|ui| {
            text_field(ui, &mut self.bookmark_name, "bookmark name", 150.0);
            if ui.button("Save position").on_hover_text("Remember this camera pose with the current world. Jump back from here or the Worlds sidebar.").clicked() {
                self.dispatch(ui.ctx(), AppCommand::SaveBookmark);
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
                    if ui
                        .small_button("×")
                        .on_hover_text("Delete this bookmark.")
                        .clicked()
                    {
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
        let cmd_ctx = ui.ctx().clone();
        if self.scene.camera != camera_before {
            self.dispatch(
                &cmd_ctx,
                AppCommand::SetCamera(Box::new(self.scene.camera.clone())),
            );
        }
        if self.scene.render != render_before {
            self.dispatch(
                &cmd_ctx,
                AppCommand::SetRender(Box::new(self.scene.render.clone())),
            );
        }
        if self.settings != settings_before {
            self.dispatch(
                &cmd_ctx,
                AppCommand::SetSettings(Box::new(self.settings.clone())),
            );
        }
    }

    pub(crate) fn animation_tab_ui(&mut self, ui: &mut egui::Ui) {
        let animation_before = self.scene.animation.clone();
        let selected_before = self
            .timeline
            .selected
            .and_then(|i| self.timeline.keys.get(i).cloned());
        // ---------------- Preset morph ----------------
        section(ui, "PRESET MORPH");
        {
            let all = self.worlds_cache.clone();
            let cur = self.preset_morph.clone();
            let mut from = cur
                .as_ref()
                .map(|m| m.from.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| self.active_world_id.clone());
            if !all.iter().any(|w| w.id == from) {
                from = all.first().map(|w| w.id.clone()).unwrap_or_default();
            }
            let mut to = cur
                .as_ref()
                .map(|m| m.to.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    all.iter()
                        .find(|w| w.id != from)
                        .map(|w| w.id.clone())
                        .unwrap_or_default()
                });
            let mut t = cur.as_ref().map(|m| m.t).unwrap_or(0.0);
            let mut playing = cur.as_ref().map(|m| m.playing).unwrap_or(false);
            let mut changed = false;
            egui::Grid::new("grid_preset_morph")
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label(RichText::new("From world").size(12.5).color(C_DIM));
                    egui::ComboBox::from_id_salt("morph_from_combo")
                        .width(ui.available_width())
                        .selected_text(truncate_text(
                            all.iter()
                                .find(|w| w.id == from)
                                .map(|w| w.name.as_str())
                                .unwrap_or("From"),
                            26,
                        ))
                        .show_ui(ui, |ui| {
                            for w in &all {
                                if ui.selectable_label(w.id == from, &w.name).clicked()
                                    && from != w.id
                                {
                                    from = w.id.clone();
                                    changed = true;
                                }
                            }
                        });
                    ui.end_row();
                    ui.label(RichText::new("To world").size(12.5).color(C_DIM));
                    egui::ComboBox::from_id_salt("morph_to_combo")
                        .width(ui.available_width())
                        .selected_text(truncate_text(
                            all.iter()
                                .find(|w| w.id == to)
                                .map(|w| w.name.as_str())
                                .unwrap_or("To"),
                            26,
                        ))
                        .show_ui(ui, |ui| {
                            for w in &all {
                                if ui.selectable_label(w.id == to, &w.name).clicked() && to != w.id
                                {
                                    to = w.id.clone();
                                    changed = true;
                                }
                            }
                        });
                    ui.end_row();
                    ui.label(RichText::new("Blend t").size(12.5).color(C_DIM));
                    if ui
                        .add(
                            egui::Slider::new(&mut t, 0.0..=1.0)
                                .show_value(true)
                                .max_decimals(2),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                    ui.end_row();
                });
            let mut clear = false;
            ui.horizontal_wrapped(|ui| {
                let label = if playing { "⏸ Pause morph" } else { "▶ Play morph" };
                if ui.button(label).on_hover_text("Play advances the blend between the two worlds over time.").clicked() && !from.is_empty() && !to.is_empty() {
                    playing = !playing;
                    changed = true;
                }
                if cur.is_some() && ui.button("Clear morph").clicked() { clear = true; }
                dim(ui, "Pure interpolation of fractal, palette, lighting, camera, render settings and guided path.");
            });
            if clear {
                self.dispatch(ui.ctx(), AppCommand::ClearPresetMorph);
            } else if changed && !from.is_empty() && !to.is_empty() {
                self.dispatch(
                    ui.ctx(),
                    AppCommand::SetPresetMorph {
                        from,
                        to,
                        t,
                        playing,
                    },
                );
            }
        }
        section(ui, "SCENE ANIMATION");
        ui.checkbox(
            &mut self.scene.animation.auto_animate,
            "Animate this scene continuously",
        );
        egui::Grid::new("grid_scene_anim")
            .num_columns(2)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                srow(
                    ui,
                    "Fold amplitude",
                    &mut self.scene.animation.fold_amp,
                    0.0..=0.45,
                    "",
                );
                ui.end_row();
                srow(
                    ui,
                    "Power amplitude",
                    &mut self.scene.animation.power_amp,
                    0.0..=2.0,
                    "",
                );
                ui.end_row();
                srow(
                    ui,
                    "Rotation speed",
                    &mut self.scene.animation.rotation_speed,
                    -45.0..=45.0,
                    "°/s",
                );
                ui.end_row();
                srow(
                    ui,
                    "Emission pulse",
                    &mut self.scene.animation.pulse_amp,
                    0.0..=1.0,
                    "",
                );
                ui.end_row();
                srow(
                    ui,
                    "Palette cycle",
                    &mut self.scene.animation.palette_speed,
                    -1.0..=1.0,
                    " /s",
                );
                ui.end_row();
                srow(
                    ui,
                    "Fog drift",
                    &mut self.scene.animation.fog_speed,
                    -2.0..=2.0,
                    "",
                );
                ui.end_row();
            });
        dim(ui, "Live animation runs from the render clock. Videos and frame sequences use their frame time, so exported motion is deterministic. Reduced Motion slows animation.");

        if self.is_2d() {
            self.scene.validate();
            if self.scene.animation != animation_before {
                let ctx = ui.ctx().clone();
                self.dispatch(
                    &ctx,
                    AppCommand::SetSceneAnimation(Box::new(self.scene.animation.clone())),
                );
            }
            return;
        }
        section(ui, "TIMELINE CHANNELS");
        dim(ui, "Select a keyframe in the bottom timeline (enter Cinematic Flight first) to animate camera channels, fractal parameters, fog, exposure, palette and light direction.");
        if self.mode != NavMode::Cinematic
            && ui
                .add_sized(
                    [ui.available_width(), 28.0],
                    egui::Button::new("Open Cinematic Flight").fill(C_CARD_HI),
                )
                .clicked()
        {
            self.dispatch(ui.ctx(), AppCommand::SetMode(NavMode::Cinematic));
        }
        if self.timeline.keys.is_empty() {
            dim(ui, "The timeline has no keys. Record a flight or enter Cinematic Flight to load the guided path.");
        } else if let Some(i) = self.timeline.selected {
            let key_count = self.timeline.keys.len();
            if let Some(k) = self.timeline.keys.get_mut(i) {
                ui.label(
                    RichText::new(format!("Key {} of {} at {:.2}s", i + 1, key_count, k.t))
                        .strong()
                        .size(13.0)
                        .color(C_TEXT),
                );
                egui::Grid::new("grid_key_channels")
                    .num_columns(2)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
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
                        srow(
                            ui,
                            "Light azimuth Δ",
                            &mut k.light_azimuth_delta,
                            -180.0..=180.0,
                            "°",
                        );
                        ui.end_row();
                    });
                k.sanitize();
                if k.t > self.timeline.duration {
                    self.timeline.duration = k.t;
                }
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("Update key from camera").clicked() {
                    self.dispatch(
                        ui.ctx(),
                        AppCommand::Timeline(TimelineCommand::UpdateSelectedFromCamera),
                    );
                }
                if ui.button("Delete key").clicked() {
                    self.dispatch(
                        ui.ctx(),
                        AppCommand::Timeline(TimelineCommand::DeleteSelected),
                    );
                }
            });
        } else {
            dim(
                ui,
                "No keyframe selected. Click a ◆ key in the timeline strip.",
            );
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Save journey").clicked() {
                self.dispatch(
                    ui.ctx(),
                    AppCommand::Timeline(TimelineCommand::SaveJourney {
                        name: self.timeline_journey_name.clone(),
                    }),
                );
            }
            if ui.button("Reload world path").clicked() {
                self.dispatch(
                    ui.ctx(),
                    AppCommand::Timeline(TimelineCommand::ResetWorldPath),
                );
            }
        });
        self.scene.validate();
        let ctx = ui.ctx().clone();
        if self.scene.animation != animation_before {
            self.dispatch(
                &ctx,
                AppCommand::SetSceneAnimation(Box::new(self.scene.animation.clone())),
            );
        }
        let selected_after = self
            .timeline
            .selected
            .and_then(|i| self.timeline.keys.get(i).cloned());
        if let Some(key) = selected_after {
            if selected_before.as_ref() != Some(&key) {
                self.dispatch(
                    &ctx,
                    AppCommand::Timeline(TimelineCommand::ReplaceSelectedKey(Box::new(key))),
                );
            }
        }
    }
}

fn ui_separator(ui: &mut egui::Ui) {
    ui.separator();
}
