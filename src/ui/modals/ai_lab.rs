//! AI Fractal Lab modal: prompt-to-fractal generation, self-healing pipeline
//! status, dynamic sliders, WGSL/genome inspector and world actions.

use crate::ai_fractal::lab::AiLabPriority;
use crate::ai_fractal::{AiFractalMode, BasePrimitive, FoldOpKind};
use crate::app::*;
use crate::ui::modals::ai_shared::{ai_connection_ui, AiConnectionAction, AiConnectionEdit};
use crate::ui::*;
use eframe::egui;
use egui::{Align2, Color32, Id, RichText};

fn probe_image_cell(ui: &mut egui::Ui, tex: Option<&egui::TextureHandle>, label: &str) {
    if let Some(tex) = tex {
        ui.add(egui::Image::new((tex.id(), egui::vec2(128.0, 128.0))));
    } else {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(128.0, 128.0), egui::Sense::hover());
        let p = ui.painter();
        p.rect_filled(
            rect,
            egui::CornerRadius::same(6),
            Color32::from_rgb(24, 20, 42),
        );
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            egui::FontId::new(11.0, egui::FontFamily::Proportional),
            C_DIM,
        );
    }
}

impl FractalOdysseyApp {
    pub(crate) fn ai_lab_modal_ui(&mut self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        let win_w = (screen.width() - 40.0).clamp(700.0, 900.0);
        let win_h = (screen.height() - 60.0).clamp(420.0, 780.0);
        let mut open = true;
        let mut conn_action = AiConnectionAction::default();
        let mut act_invent = false;
        let mut act_apply_pending = false;
        let mut act_discard_pending = false;
        let mut act_clear_failures = false;
        let mut act_export = false;
        let mut act_import = false;
        let mut act_reproduce = false;
        let mut load_builtin: Option<crate::ai_fractal::AiFractalSpec> = None;
        let mut load_saved: Option<crate::ai_fractal::AiFractalSpec> = None;
        let mut toggle_fav: Option<String> = None;
        let mut apply_batch: Option<crate::ai_fractal::AiFractalSpec> = None;
        let mut add_tag = false;
        let mut remove_tag: Option<String> = None;
        let mut act_mutate = false;
        let mut act_breed = false;
        let mut act_critique = false;
        let mut act_cancel = false;
        let mut act_save = false;
        let mut act_revert = false;
        let mut act_compile = false;
        let mut slider_changed = false;
        let mut genome_changed = false;

        // Upload cached 128x128 probe images for the active and proposed specs.
        let current_preview_key = self
            .scene
            .ai_fractal
            .as_ref()
            .map(crate::ai_fractal::probe::preview_key);
        let proposed_preview_key = self
            .ai_lab
            .pending_spec
            .as_ref()
            .map(crate::ai_fractal::probe::preview_key);
        let mut new_preview_tex = Vec::new();
        for key in [current_preview_key, proposed_preview_key]
            .into_iter()
            .flatten()
        {
            if self.ai_preview_tex.contains_key(&key) {
                continue;
            }
            if let Some(preview) = self.ai_lab.probe_preview(key).cloned() {
                let color = egui::ColorImage::from_rgba_unmultiplied(
                    [preview.width as usize, preview.height as usize],
                    &preview.rgba,
                );
                let handle = ctx.load_texture(
                    format!("ai-probe-{key}"),
                    color,
                    egui::TextureOptions::LINEAR,
                );
                new_preview_tex.push((key, handle));
            }
        }
        for (key, handle) in new_preview_tex {
            self.ai_preview_tex.insert(key, handle);
        }

        egui::Window::new(
            RichText::new("AI Fractal Lab · invent new geometries")
                .family(display_font())
                .color(C_GOLD),
        )
        .id(Id::new("ai_lab_window"))
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_size([win_w, win_h])
        .min_width(700.0)
        .max_width(win_w)
        .max_height(win_h)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("ai_lab_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let busy = self.ai_lab.busy;
                    dim(
                        ui,
                        "Local-first AI invents a 3D/2D fractal, validates the WGSL with naga, compiles inside a protected GPU error scope, then runs a 128×128 sanity probe. Failed candidates never replace the active viewport pipeline.",
                    );

                    // ------------------------------------------------ connection
                    {
                        let mut edit = AiConnectionEdit {
                            provider: &mut self.ai_provider,
                            base: &mut self.ai_base,
                            model: &mut self.ai_model,
                            api_key: &mut self.ai_api_key,
                            allow_remote: &mut self.ai_allow_remote,
                            ca_cert_path: &mut self.ai_ca_cert_path,
                            timeout_s: &mut self.ai_timeout_s,
                        };
                        conn_action = ai_connection_ui(
                            ui,
                            &mut edit,
                            &self.ai_models,
                            &self.ai_models_status,
                            &self.ai_test_status,
                            &self.ai_request_log,
                            self.ai_pending,
                            busy || self.ai_busy,
                            "ai_lab",
                        );
                    }

                    // ----------------------------------------------------- mode
                    section(ui, "CREATION MODE");
                    let mut custom = self.ai_lab.mode_custom;
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(!busy, |ui| {
                            if ui
                                .selectable_label(!custom, "Turbo Genome (Instant)")
                                .on_hover_text(
                                    "4–12 GPU fold steps with a base primitive. Fast and crash-proof.",
                                )
                                .clicked()
                            {
                                custom = false;
                            }
                            if ui
                                .selectable_label(custom, "Custom WGSL Math (Unlimited)")
                                .on_hover_text(
                                    "The model writes a bounded distance estimator validated by naga and probed on the GPU.",
                                )
                                .clicked()
                            {
                                custom = true;
                            }
                            if custom {
                                ui.checkbox(&mut self.ai_lab.is_2d, "2D escape-time formula");
                            }
                        });
                    });
                    self.ai_lab.mode_custom = custom;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Priority").size(12.5).color(C_DIM),
                        );
                        ui.add_enabled_ui(!busy, |ui| {
                            egui::ComboBox::from_id_salt("ai_lab_priority")
                                .width(170.0)
                                .selected_text(self.ai_lab.priority.label())
                                .show_ui(ui, |ui| {
                                    for p in AiLabPriority::ALL {
                                        ui.selectable_value(&mut self.ai_lab.priority, p, p.label());
                                    }
                                });
                        });
                        dim(
                            ui,
                            "Shapes the prompt: faster steps, more detail, or more symmetry.",
                        );
                    });

                    // ------------------------------------------------ creation
                    section(ui, "INVENT");
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Style preset").size(12.5).color(C_DIM));
                        let names: Vec<String> = self
                            .ai_lab
                            .style_presets
                            .iter()
                            .map(|p| p.name.clone())
                            .collect();
                        let selected = self
                            .ai_lab
                            .style_presets
                            .get(self.ai_lab.selected_preset)
                            .map(|p| p.name.clone())
                            .unwrap_or_else(|| "Select preset".into());
                        ui.add_enabled_ui(!busy, |ui| {
                            egui::ComboBox::from_id_salt("ai_lab_style_preset")
                                .width(180.0)
                                .selected_text(truncate_text(&selected, 30))
                                .show_ui(ui, |ui| {
                                    for (i, name) in names.iter().enumerate() {
                                        if ui
                                            .selectable_label(self.ai_lab.selected_preset == i, name)
                                            .clicked()
                                        {
                                            self.ai_lab.selected_preset = i;
                                            if let Some(preset) =
                                                self.ai_lab.style_presets.get(i).cloned()
                                            {
                                                self.ai_lab.prompt = preset.prompt;
                                                self.ai_lab.style_guidance = preset.guidance;
                                            }
                                        }
                                    }
                                });
                            if ui
                                .button("Save current as preset")
                                .on_hover_text("Save the prompt and style guidance below as a reusable preset.")
                                .clicked()
                                && !self.ai_lab.prompt.trim().is_empty()
                            {
                                let name: String = if self.ai_lab.prompt.trim().chars().count() > 28 {
                                    format!("{}…", self.ai_lab.prompt.trim().chars().take(28).collect::<String>())
                                } else {
                                    self.ai_lab.prompt.trim().to_string()
                                };
                                self.ai_lab.style_presets.push(
                                    crate::ai_fractal::lab::AiPromptPreset {
                                        name,
                                        prompt: self.ai_lab.prompt.clone(),
                                        guidance: self.ai_lab.style_guidance.clone(),
                                    },
                                );
                                self.ai_lab.selected_preset = self.ai_lab.style_presets.len() - 1;
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Style guidance").size(12.5).color(C_DIM));
                        ui.add_enabled(
                            !busy,
                            egui::TextEdit::singleline(&mut self.ai_lab.style_guidance)
                                .desired_width(460.0)
                                .hint_text("extra style notes for the model"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Negative guidance").size(12.5).color(C_DIM));
                        ui.add_enabled(
                            !busy,
                            egui::TextEdit::singleline(&mut self.ai_lab.negative_guidance)
                                .desired_width(420.0)
                                .hint_text("traits to avoid, e.g. empty void, flat contrast"),
                        );
                    });
                    ui.add_enabled(
                        !busy,
                        egui::TextEdit::multiline(&mut self.ai_lab.prompt)
                            .desired_width(f32::INFINITY)
                            .desired_rows(3)
                            .hint_text(
                                "Describe a fractal world: structure, material, lighting, mood…",
                            ),
                    );
                    ui.horizontal_wrapped(|ui| {
                        for chip in crate::ai_fractal::prompts::example_prompts() {
                            if ui.add_enabled(!busy, egui::Button::new(*chip)).clicked() {
                                self.ai_lab.prompt = (*chip).to_string();
                            }
                        }
                    });
                    dim(ui, "Offline example prompts work without a model or network.");
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                !busy && !self.ai_lab.prompt.trim().is_empty(),
                                egui::Button::new(
                                    RichText::new("Invent New Fractal")
                                        .color(C_BG)
                                        .strong(),
                                )
                                .fill(C_CYAN),
                            )
                            .clicked()
                        {
                            act_invent = true;
                        }
                        ui.label(RichText::new("Batch").size(12.5).color(C_DIM));
                        ui.add_enabled(
                            !busy,
                            egui::DragValue::new(&mut self.ai_lab.batch_size)
                                .range(1..=4)
                                .speed(0.1),
                        );
                        dim(ui, "1–4 candidates for Invent; keep the best from the contact sheet.");
                        if ui
                            .add_enabled(!busy && !self.ai_lab.prompt.is_empty(), egui::Button::new("Clear draft"))
                            .on_hover_text("Clear the saved prompt draft and pending proposals.")
                            .clicked()
                        {
                            self.ai_lab_clear_draft();
                        }
                    });

                    section(ui, "MUTATE CURRENT");
                    ui.horizontal(|ui| {
                        ui.add_enabled(
                            !busy,
                            egui::TextEdit::singleline(&mut self.ai_lab.mutate_directive)
                                .desired_width(480.0)
                                .hint_text("e.g. add spiraling towers, sharpen folds, warmer metal"),
                        );
                        if ui
                            .add_enabled(
                                !busy,
                                egui::Button::new("Mutate Current"),
                            )
                            .clicked()
                        {
                            act_mutate = true;
                        }
                    });

                    section(ui, "REMIX / BREED A + B");
                    let saved = self.ai_lab.saved_specs.clone();
                    ui.horizontal(|ui| {
                        let label_a = saved
                            .iter()
                            .find(|s| s.id == self.ai_lab.breed_a)
                            .map(|s| format!("A · {} ({})", s.name, s.mode_label()))
                            .unwrap_or_else(|| "Select parent A".into());
                        egui::ComboBox::from_id_salt("ai_lab_breed_a")
                            .width(260.0)
                            .selected_text(truncate_text(&label_a, 36))
                            .show_ui(ui, |ui| {
                                for s in &saved {
                                    if ui
                                        .selectable_label(
                                            self.ai_lab.breed_a == s.id,
                                            format!("{} · {}", s.name, s.mode_label()),
                                        )
                                        .clicked()
                                    {
                                        self.ai_lab.breed_a = s.id.clone();
                                    }
                                }
                            });
                        let label_b = saved
                            .iter()
                            .find(|s| s.id == self.ai_lab.breed_b)
                            .map(|s| format!("B · {} ({})", s.name, s.mode_label()))
                            .unwrap_or_else(|| "Select parent B".into());
                        egui::ComboBox::from_id_salt("ai_lab_breed_b")
                            .width(260.0)
                            .selected_text(truncate_text(&label_b, 36))
                            .show_ui(ui, |ui| {
                                for s in &saved {
                                    if ui
                                        .selectable_label(
                                            self.ai_lab.breed_b == s.id,
                                            format!("{} · {}", s.name, s.mode_label()),
                                        )
                                        .clicked()
                                    {
                                        self.ai_lab.breed_b = s.id.clone();
                                    }
                                }
                            });
                    });
                    ui.horizontal(|ui| {
                        ui.add_enabled(
                            !busy,
                            egui::TextEdit::singleline(&mut self.ai_lab.breed_guidance)
                                .desired_width(480.0)
                                .hint_text("remix text prompt (empty uses the Invent prompt above)"),
                        );
                        if ui
                            .add_enabled(
                                !busy && saved.len() >= 2,
                                egui::Button::new("Remix A + B"),
                            )
                            .on_hover_text("Combine two saved AI worlds using the remix text prompt.")
                            .clicked()
                        {
                            act_breed = true;
                        }
                    });
                    if saved.len() < 2 {
                        dim(ui, "Save at least two AI worlds to remix or breed them.");
                    }

                    section(ui, "VISUAL CRITIQUE (VLM)");
                    ui.horizontal(|ui| {
                        ui.add_enabled(
                            !busy,
                            egui::TextEdit::singleline(&mut self.ai_lab.critique_directive)
                                .desired_width(480.0)
                                .hint_text("what should the vision model fix?"),
                        );
                        if ui
                            .add_enabled(
                                !busy && self.scene.ai_fractal.is_some(),
                                egui::Button::new("Visual Critique (VLM)"),
                            )
                            .clicked()
                        {
                            act_critique = true;
                        }
                    });
                    dim(
                        ui,
                        "One-pass visual refinement: captures the current viewport, asks the VLM to fix artifacts or framing, and re-runs the full validation/probe loop.",
                    );

                    // ------------------------------------------------- status
                    section(ui, "LIVE PIPELINE STATUS");
                    ui.horizontal_wrapped(|ui| {
                        if busy || self.ai_lab.critique_waiting {
                            ui.spinner();
                        }
                        let label = if self.ai_lab.critique_waiting {
                            "Capturing viewport for VLM critique…".to_string()
                        } else {
                            self.ai_lab.progress.label()
                        };
                        let color = if busy {
                            C_CYAN
                        } else {
                            match &self.ai_lab.progress {
                                crate::ai_fractal::GenerationProgress::Failed(_) => C_WARN,
                                crate::ai_fractal::GenerationProgress::Succeeded(_) => C_GOLD,
                                _ => C_DIM,
                            }
                        };
                        ui.label(RichText::new(label).size(13.0).color(color));
                        if (busy || self.ai_lab.critique_waiting)
                            && ui
                                .add(egui::Button::new(
                                    RichText::new("Cancel").color(C_BG).strong(),
                                )
                                .fill(C_WARN))
                                .clicked()
                        {
                            act_cancel = true;
                        }
                    });
                    if let Some(summary) = self.ai_lab.probe_summary() {
                        ui.label(RichText::new(summary).size(12.0).color(C_CYAN));
                    }
                    dim(ui, &self.ai_lab_perf_summary());
                    if let Some(err) = &self.ai_lab.last_error {
                        egui::Frame::default()
                            .fill(Color32::from_rgb(48, 22, 30))
                            .inner_margin(egui::Margin::same(9))
                            .corner_radius(egui::CornerRadius::same(8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new(err)
                                        .size(12.0)
                                        .color(C_WARN),
                                );
                            });
                    }
                    if self.ai_lab.last_report.is_some() {
                        egui::CollapsingHeader::new("Probe stats")
                            .id_salt("ai_lab_probe_stats")
                            .show(ui, |ui| {
                                if let Some(r) = &self.ai_lab.last_report {
                                    egui::Grid::new("ai_lab_probe_grid")
                                        .num_columns(2)
                                        .spacing([14.0, 4.0])
                                        .show(ui, |ui| {
                                            ui.label("Hit rate");
                                            ui.label(format!("{:.1}%", r.hit_rate * 100.0));
                                            ui.end_row();
                                            ui.label("Median Dist");
                                            ui.label(format!("{:.4}", r.median_ray_dist));
                                            ui.end_row();
                                            ui.label("NaN / Inf");
                                            ui.label(format!("{:.2}%", r.nan_rate * 100.0));
                                            ui.end_row();
                                            ui.label("Contrast (luma σ)");
                                            ui.label(format!("{:.4}", r.luma_stddev));
                                            ui.end_row();
                                            ui.label("Average steps");
                                            ui.label(format!("{:.1}", r.avg_steps));
                                            ui.end_row();
                                            ui.label("Verdict");
                                            ui.label(RichText::new(r.verdict.label()).color(
                                                if r.verdict.is_pass() {
                                                    C_CYAN
                                                } else {
                                                    C_WARN
                                                },
                                            ));
                                            ui.end_row();
                                        });
                                    if let Some(pos) = r.suggested_camera_pos {
                                        dim(
                                            ui,
                                            &format!(
                                                "Suggested camera backoff applied: ({:.2}, {:.2}, {:.2})",
                                                pos[0], pos[1], pos[2]
                                            ),
                                        );
                                    }
                                }
                            });
                    }

                    // ------------------------------------- candidate comparison
                    if let Some(proposed) = self.ai_lab.pending_spec.clone() {
                        section(ui, "CURRENT vs PROPOSED");
                        let current_tex = current_preview_key
                            .and_then(|k| self.ai_preview_tex.get(&k))
                            .or_else(|| self.gallery_tex.get(&self.active_world_id))
                            .or_else(|| self.gallery_tex.get(&self.scene.id))
                            .cloned();
                        let proposed_tex = proposed_preview_key
                            .and_then(|k| self.ai_preview_tex.get(&k))
                            .cloned();
                        egui::Grid::new("ai_lab_compare")
                            .num_columns(2)
                            .spacing([14.0, 4.0])
                            .show(ui, |ui| {
                                ui.label(RichText::new("Current").strong().color(C_CYAN));
                                ui.label(RichText::new("Proposed").strong().color(C_GOLD));
                                ui.end_row();
                                ui.horizontal(|ui| {
                                    probe_image_cell(ui, current_tex.as_ref(), "No probe image");
                                });
                                ui.horizontal(|ui| {
                                    probe_image_cell(ui, proposed_tex.as_ref(), "Probe pending");
                                });
                                ui.end_row();
                                let current_name = self
                                    .scene
                                    .ai_fractal
                                    .as_ref()
                                    .map(|s| format!("{} · {}", s.name, s.mode_label()))
                                    .unwrap_or_else(|| "No active AI fractal".into());
                                ui.label(truncate_text(&current_name, 40));
                                ui.label(truncate_text(
                                    &format!("{} · {}", proposed.name, proposed.mode_label()),
                                    40,
                                ));
                                ui.end_row();
                                let current_desc = self
                                    .scene
                                    .ai_fractal
                                    .as_ref()
                                    .map(|s| truncate_text(&s.description, 60))
                                    .unwrap_or_default();
                                ui.label(current_desc);
                                ui.label(truncate_text(&proposed.description, 60));
                                ui.end_row();
                            });
                        dim(
                            ui,
                            "128×128 GPU probe images. The active viewport changes only after you apply.",
                        );
                        ui.horizontal(|ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Apply Proposal").color(C_BG).strong(),
                                    )
                                    .fill(C_CYAN),
                                )
                                .clicked()
                            {
                                act_apply_pending = true;
                            }
                            if ui.button("Discard Proposal").clicked() {
                                act_discard_pending = true;
                            }
                            dim(ui, "The current viewport does not change until you apply.");
                        });
                    }

                    if self.ai_lab.batch_results.len() > 1 || (self.ai_lab.busy && !self.ai_lab.batch_results.is_empty()) {
                        let total = self.ai_lab.batch_results.len() + self.ai_lab.batch_left;
                        section(
                            ui,
                            &format!(
                                "BATCH CANDIDATES ({}/{})",
                                self.ai_lab.batch_results.len(),
                                total.max(self.ai_lab.batch_results.len())
                            ),
                        );
                        ui.horizontal_wrapped(|ui| {
                            for (i, spec) in self.ai_lab.batch_results.iter().enumerate() {
                                let label = format!(
                                    "{} · {} · {}",
                                    i + 1,
                                    truncate_text(&spec.name, 20),
                                    spec.mode_label()
                                );
                                if ui
                                    .add_enabled(!busy, egui::Button::new(label))
                                    .on_hover_text(&spec.description)
                                    .clicked()
                                {
                                    apply_batch = Some(spec.clone());
                                }
                            }
                        });
                        dim(ui, "Pick any candidate from the batch. Each one already passed the probe.");
                    }

                    if !self.ai_lab.failed_attempts.is_empty() {
                        section(ui, "FAILED ATTEMPTS");
                        for reason in self.ai_lab.failed_attempts.iter().rev().take(5) {
                            ui.label(
                                RichText::new(truncate_text(reason, 160))
                                    .size(11.5)
                                    .color(C_WARN),
                            );
                        }
                        if ui.small_button("Clear failed attempts").clicked() {
                            act_clear_failures = true;
                        }
                        dim(ui, "Recent failures are added to the next prompt so the model avoids repeats.");
                    }

                    section(ui, "OFFLINE AI GALLERY");
                    dim(ui, "Built-in example worlds. They load instantly with no model and no network.");
                    let builtin = crate::ai_fractal::presets::builtin_ai_specs();
                    ui.horizontal_wrapped(|ui| {
                        for spec in builtin {
                            let label = format!("{} · {}", spec.name, spec.mode_label());
                            if ui
                                .add_enabled(!busy, egui::Button::new(label))
                                .on_hover_text(&spec.description)
                                .clicked()
                            {
                                load_builtin = Some(spec);
                            }
                        }
                    });

                    section(ui, "SAVED AI WORLDS");
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Search").size(12.5).color(C_DIM));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.ai_lab.saved_filter)
                                .desired_width(240.0)
                                .hint_text("name, tag, prompt or model"),
                        );
                        ui.checkbox(&mut self.ai_lab.favorites_only, "Favorites only");
                    });
                    let filtered = self.ai_lab_filtered_saved();
                    if filtered.is_empty() {
                        dim(ui, "No saved AI worlds match this filter.");
                    } else {
                        ui.horizontal_wrapped(|ui| {
                            for s in filtered.iter().take(24) {
                                if ui
                                    .add_enabled(
                                        !busy,
                                        egui::Button::new(format!(
                                            "{} {}",
                                            if s.favorite { "★" } else { "☆" },
                                            truncate_text(&s.name, 24)
                                        )),
                                    )
                                    .on_hover_text(format!(
                                        "{} · {} · {}{}",
                                        s.mode_label(),
                                        s.model,
                                        s.tags.join(", "),
                                        if s.prompt.is_empty() {
                                            String::new()
                                        } else {
                                            format!(" · prompt: {}", truncate_text(&s.prompt, 80))
                                        }
                                    ))
                                    .clicked()
                                {
                                    load_saved = Some(s.clone());
                                }
                                if ui
                                    .small_button(if s.favorite { "★" } else { "☆" })
                                    .on_hover_text(if s.favorite {
                                        "Remove from favorites"
                                    } else {
                                        "Add to favorites"
                                    })
                                    .clicked()
                                {
                                    toggle_fav = Some(s.id.clone());
                                }
                            }
                        });
                        if filtered.len() > 24 {
                            dim(ui, &format!("Showing 24 of {} saved AI worlds.", filtered.len()));
                        }
                    }

                    // ------------------------------------------ dynamic sliders
                    section(ui, "DYNAMIC AI SLIDERS");
                    if self.scene.ai_fractal.is_none() {
                        dim(ui, "Invent a fractal to unlock dynamic sliders and the inspector.");
                    } else {
                        if let Some(spec) = self.scene.ai_fractal.as_mut() {
                            let mut fudge = spec.mode.step_fudge();
                            if ui
                                .add(
                                    egui::Slider::new(&mut fudge, 0.25..=1.0)
                                        .text("Step Fudge Factor"),
                                )
                                .changed()
                            {
                                spec.mode.set_step_fudge(fudge);
                                slider_changed = true;
                            }
                            let mut iter = spec.mode.max_iter();
                            if ui
                                .add(
                                    egui::Slider::new(&mut iter, 4..=32)
                                        .text("Max Iterations"),
                                )
                                .changed()
                            {
                                spec.mode.set_max_iter(iter);
                                slider_changed = true;
                            }
                            match &mut spec.mode {
                                AiFractalMode::CustomWgsl(w) => {
                                    if w.sliders.is_empty() {
                                        dim(ui, "This formula defines no custom sliders.");
                                    } else {
                                        for s in &mut w.sliders {
                                            let slot_name = match s.slot {
                                                0 => "p0.x".to_string(),
                                                1 => "p0.y".to_string(),
                                                2 => "p0.z".to_string(),
                                                3 => "p0.w".to_string(),
                                                4 => "p1.x".to_string(),
                                                5 => "p1.y".to_string(),
                                                6 => "p1.z".to_string(),
                                                _ => "p1.w".to_string(),
                                            };
                                            let mut v = s.value;
                                            let label = format!("{} ({slot_name})", s.name);
                                            if ui
                                                .add(
                                                    egui::Slider::new(
                                                        &mut v,
                                                        s.min..=s.max,
                                                    )
                                                    .text(label),
                                                )
                                                .changed()
                                            {
                                                s.value = v;
                                                slider_changed = true;
                                            }
                                        }
                                        if ui.button("Reset All Sliders").clicked() {
                                            for s in &mut w.sliders {
                                                s.value = s.default;
                                            }
                                            slider_changed = true;
                                        }
                                    }
                                }
                                AiFractalMode::Genome(g) => {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("Base primitive")
                                                .size(12.0)
                                                .color(C_DIM),
                                        );
                                        egui::ComboBox::from_id_salt("ai_lab_base_prim")
                                            .selected_text(format!("{:?}", g.base_primitive))
                                            .show_ui(ui, |ui| {
                                                for p in BasePrimitive::ALL {
                                                    if ui
                                                        .selectable_label(
                                                            g.base_primitive == p,
                                                            format!("{p:?}"),
                                                        )
                                                        .clicked()
                                                    {
                                                        g.base_primitive = p;
                                                        slider_changed = true;
                                                    }
                                                }
                                            });
                                        ui.label(
                                            RichText::new("Orbit trap")
                                                .size(12.0)
                                                .color(C_DIM),
                                        );
                                        for m in 0..4u32 {
                                            if ui
                                                .selectable_label(
                                                    g.orbit_trap_mode == m,
                                                    format!("{m}"),
                                                )
                                                .clicked()
                                            {
                                                g.orbit_trap_mode = m;
                                                slider_changed = true;
                                            }
                                        }
                                    });
                                    ui.horizontal_wrapped(|ui| {
                                        for (k, val) in
                                            g.primitive_params.iter_mut().enumerate()
                                        {
                                            if ui
                                                .add(
                                                    egui::DragValue::new(val)
                                                        .speed(0.02)
                                                        .range(-4.0..=4.0)
                                                        .prefix(format!("base {k} ")),
                                                )
                                                .changed()
                                            {
                                                slider_changed = true;
                                            }
                                        }
                                    });
                                }
                            }
                        }
                    }
                    if slider_changed {
                        self.ai_lab_mark_param_edit();
                    }

                    // --------------------------------------------- inspector
                    section(ui, "CODE / GENOME INSPECTOR");
                    let resp = egui::CollapsingHeader::new("Code inspector")
                        .id_salt("ai_lab_code_inspector")
                        .default_open(self.ai_lab.code_open)
                        .show(ui, |ui| {
                            dim(
                                ui,
                                "Edit the AI WGSL DE fragment (`ai_fractal_de` for 3D or `ai_fractal_2d` for 2D). It is statically gated, naga-validated, then hot-swapped through the protected GPU compile path.",
                            );
                            ui.add_enabled(
                                !busy,
                                egui::TextEdit::multiline(&mut self.ai_lab.code_draft)
                                    .code_editor()
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(12),
                            );
                            ui.horizontal(|ui| {
                                ui.add_enabled(
                                    !busy,
                                    egui::Checkbox::new(
                                        &mut self.ai_lab.code_is_2d,
                                        "Snippet is a 2D escape-time formula",
                                    ),
                                );
                                if ui
                                    .add_enabled(
                                        !busy,
                                        egui::Button::new(
                                            RichText::new("Compile & Hot-Swap")
                                                .color(C_BG)
                                                .strong(),
                                        )
                                        .fill(C_CYAN),
                                    )
                                    .clicked()
                                {
                                    act_compile = true;
                                }
                            });
                            if !self.ai_lab.code_diagnostics.is_empty() {
                                egui::Frame::default()
                                    .fill(Color32::from_rgb(48, 22, 30))
                                    .inner_margin(egui::Margin::same(9))
                                    .corner_radius(egui::CornerRadius::same(8))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(
                                            RichText::new("WGSL validation errors")
                                                .strong()
                                                .size(12.0)
                                                .color(C_DANGER),
                                        );
                                        for (line, col, msg) in
                                            &self.ai_lab.code_diagnostics
                                        {
                                            ui.label(
                                                RichText::new(format!(
                                                    "line {line}, col {col}: {msg}"
                                                ))
                                                .monospace()
                                                .size(11.5)
                                                .color(C_TEXT),
                                            );
                                        }
                                    });
                            }
                        });
                    self.ai_lab.code_open = resp.openness > 0.5;

                    let resp = egui::CollapsingHeader::new("Genome inspector")
                        .id_salt("ai_lab_genome_inspector")
                        .default_open(self.ai_lab.genome_open)
                        .show(ui, |ui| {
                            if let Some(spec) = self.scene.ai_fractal.as_mut() {
                                if let AiFractalMode::Genome(g) = &mut spec.mode {
                                    dim(
                                        ui,
                                        "Active fold stack (max 12 steps). Disabled steps are skipped; parameter edits update uniforms without recompiling the shader.",
                                    );
                                    for (i, step) in g.steps.iter_mut().enumerate() {
                                        egui::Frame::default()
                                            .fill(C_CARD)
                                            .inner_margin(egui::Margin::same(7))
                                            .corner_radius(egui::CornerRadius::same(8))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.horizontal(|ui| {
                                                    if ui
                                                        .checkbox(
                                                            &mut step.enabled,
                                                            format!("#{}", i + 1),
                                                        )
                                                        .changed()
                                                    {
                                                        genome_changed = true;
                                                    }
                                                    egui::ComboBox::from_id_salt((
                                                        "ai_lab_fold_op",
                                                        i,
                                                    ))
                                                    .selected_text(
                                                        step.op.label(),
                                                    )
                                                    .show_ui(ui, |ui| {
                                                        for op in FoldOpKind::ALL {
                                                            if ui
                                                                .selectable_label(
                                                                    step.op == op,
                                                                    op.label(),
                                                                )
                                                                .clicked()
                                                            {
                                                                step.op = op;
                                                                genome_changed =
                                                                    true;
                                                            }
                                                        }
                                                    });
                                                    ui.label(
                                                        RichText::new(
                                                            step.op.label(),
                                                        )
                                                        .small()
                                                        .color(C_DIM),
                                                    );
                                                });
                                                ui.horizontal_wrapped(|ui| {
                                                    for (k, val) in
                                                        step.params.iter_mut().enumerate()
                                                    {
                                                        if ui
                                                            .add(
                                                                egui::DragValue::new(val)
                                                                    .speed(0.02)
                                                                    .range(-8.0..=8.0)
                                                                    .prefix(format!(
                                                                        "p{k} "
                                                                    )),
                                                            )
                                                            .changed()
                                                        {
                                                            genome_changed = true;
                                                        }
                                                    }
                                                });
                                                ui.horizontal_wrapped(|ui| {
                                                    for (k, val) in
                                                        step.vec_arg.iter_mut().enumerate()
                                                    {
                                                        if ui
                                                            .add(
                                                                egui::DragValue::new(val)
                                                                    .speed(0.02)
                                                                    .range(-8.0..=8.0)
                                                                    .prefix(format!(
                                                                        "v{k} "
                                                                    )),
                                                            )
                                                            .changed()
                                                        {
                                                            genome_changed = true;
                                                        }
                                                    }
                                                });
                                            });
                                    }
                                } else {
                                    dim(
                                        ui,
                                        "The active AI fractal uses Custom WGSL Math. Open the code inspector above.",
                                    );
                                }
                            } else {
                                dim(ui, "No active AI fractal.");
                            }
                        });
                    self.ai_lab.genome_open = resp.openness > 0.5;
                    if genome_changed {
                        self.ai_lab_mark_param_edit();
                    }

                    // ------------------------------------------ world actions
                    section(ui, "WORLD ACTIONS");
                    let current = self.scene.ai_fractal.clone();
                    if let Some(spec) = &current {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Active: {} · {}",
                                    spec.name,
                                    spec.mode_label()
                                ))
                                .size(13.0)
                                .color(C_TEXT),
                            );
                            ui.label(
                                RichText::new("AI")
                                    .strong()
                                    .size(11.0)
                                    .color(C_BG)
                                    .background_color(C_CYAN),
                            );
                        });
                        if !spec.prompt.trim().is_empty() {
                            dim(
                                ui,
                                &format!(
                                    "Prompt: {} · Model: {}",
                                    truncate_text(&spec.prompt, 100),
                                    if spec.model.is_empty() { "not recorded" } else { &spec.model }
                                ),
                            );
                        }
                        if !spec.parent_ids.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new("Lineage:").size(11.5).color(C_DIM));
                                for p in &spec.parent_ids {
                                    ui.label(
                                        RichText::new(p)
                                            .size(11.0)
                                            .color(C_VIOLET)
                                            .background_color(C_CARD_HI),
                                    );
                                }
                            });
                        }
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("Tags:").size(11.5).color(C_DIM));
                            for tag in &spec.tags {
                                if ui.small_button(format!("{tag} ×")).on_hover_text("Remove tag").clicked() {
                                    remove_tag = Some(tag.clone());
                                }
                            }
                            if spec.tags.len() < 8 {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.ai_lab.tag_draft)
                                        .desired_width(110.0)
                                        .hint_text("new tag"),
                                );
                                if ui.add_enabled(!self.ai_lab.tag_draft.trim().is_empty(), egui::Button::new("Add tag")).clicked() {
                                    add_tag = true;
                                }
                            }
                        });
                    } else {
                        dim(ui, "No active AI fractal yet. Invent or mutate one first.");
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                current.is_some() && !busy,
                                egui::Button::new(
                                    RichText::new("Save as World").color(C_BG).strong(),
                                )
                                .fill(C_GOLD),
                            )
                            .clicked()
                        {
                            act_save = true;
                        }
                        if ui
                            .add_enabled(
                                !self.ai_lab.history.is_empty() && !busy,
                                egui::Button::new("Revert Previous"),
                            )
                            .on_hover_text("Restore the AI fractal shown before the current one.")
                            .clicked()
                        {
                            act_revert = true;
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(current.is_some() && !busy, egui::Button::new("Export AI File"))
                            .on_hover_text("Save a shareable JSON file with the prompt, genome or WGSL code, palette and camera.")
                            .clicked()
                        {
                            act_export = true;
                        }
                        if ui
                            .add_enabled(!busy, egui::Button::new("Import AI File"))
                            .on_hover_text("Load a shareable AI fractal file or a saved ai_*.json world file.")
                            .clicked()
                        {
                            act_import = true;
                        }
                        if ui
                            .add_enabled(
                                current.as_ref().is_some_and(|s| !s.prompt.trim().is_empty()) && !busy,
                                egui::Button::new("Reproduce Saved Spec"),
                            )
                            .on_hover_text("Apply the exact saved spec again. Prompt and model stay as notes.")
                            .clicked()
                        {
                            act_reproduce = true;
                        }
                    });
                    if let Some(path) = &self.ai_lab.last_saved_path {
                        dim(ui, &format!("Last saved path: {path}"));
                    }
                    if !self.ai_lab.history.is_empty() {
                        dim(
                            ui,
                            &format!(
                                "{} previous AI fractal(s) available for Revert.",
                                self.ai_lab.history.len()
                            ),
                        );
                    }
                });
        });

        if let Some(p) = conn_action.new_provider {
            self.ai_set_provider(p);
        }
        if conn_action.test_connection {
            self.ai_test_connection();
        }
        if conn_action.remote_changed {
            self.ai_endpoint_policy_changed();
        } else if conn_action.refresh_models {
            self.ai_fetch_models();
        }
        if conn_action.config_changed {
            self.project_dirty = true;
        }
        if conn_action.clear_log {
            self.ai_request_log.clear();
        }
        if act_apply_pending {
            self.ai_lab_apply_pending();
        }
        if act_discard_pending {
            self.ai_lab_discard_pending();
        }
        if act_clear_failures {
            self.ai_lab.failed_attempts.clear();
        }
        if let Some(spec) = load_builtin {
            self.ai_lab_load_builtin(spec);
        }
        if let Some(spec) = load_saved {
            self.ai_lab_apply_spec(spec);
        }
        if let Some(spec) = apply_batch {
            self.ai_lab_apply_spec(spec);
        }
        if let Some(id) = toggle_fav {
            self.ai_lab_toggle_favorite(&id);
            self.ai_lab_save_draft();
        }
        if add_tag {
            self.ai_lab_add_tag();
            self.ai_lab_save_draft();
        }
        if let Some(tag) = remove_tag {
            self.ai_lab_remove_tag(&tag);
            self.ai_lab_save_draft();
        }
        if act_export {
            self.ai_lab_export_file();
        }
        if act_import {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("AI fractal JSON", &["json"])
                .pick_file()
            {
                self.ai_lab_import_file(&path);
            }
        }
        if act_reproduce {
            self.ai_lab_reproduce();
        }
        if act_cancel {
            self.ai_lab_cancel();
        }
        if act_invent {
            let prompt = self.ai_lab.prompt.clone();
            let custom = self.ai_lab.mode_custom;
            let is_2d = self.ai_lab.is_2d;
            self.ai_lab_start_invent(prompt, custom, is_2d);
        }
        if act_mutate {
            let directive = self.ai_lab.mutate_directive.clone();
            self.ai_lab_start_mutate(directive);
        }
        if act_breed {
            let a = self.ai_lab.breed_a.clone();
            let b = self.ai_lab.breed_b.clone();
            let guidance = self.ai_lab.breed_guidance.clone();
            self.ai_lab_start_breed(a, b, guidance);
        }
        if act_critique {
            let directive = self.ai_lab.critique_directive.clone();
            self.ai_lab_start_critique(ctx, directive);
        }
        if act_compile {
            let code = self.ai_lab.code_draft.clone();
            let is_2d = self.ai_lab.code_is_2d;
            self.ai_lab_compile_manual(code, is_2d);
        }
        if act_save {
            self.ai_lab_save_world();
        }
        if act_revert {
            self.ai_lab_revert();
        }
        if !open {
            self.modal = Modal::None;
        }
        self.ai_lab_save_draft();
    }
}
