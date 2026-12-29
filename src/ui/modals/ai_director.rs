//! AI Director modal.

use crate::ai::{AiProvider, AiTask};
use crate::app::*;
use crate::ui::*;
use eframe::egui;
use egui::{Align2, Color32, Id, RichText};

impl FractalOdysseyApp {
    pub(crate) fn ai_modal_ui(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut fetch_models = false;
        let mut run_task = false;
        let mut apply = false;
        let mut discard = false;
        let mut undo = false;
        let mut new_provider: Option<AiProvider> = None;
        let mut cancel_request = false;
        egui::Window::new(RichText::new("AI Director · optional local models").family(display_font()).color(C_GOLD))
            .id(Id::new("ai_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([800.0, 640.0])
            .min_width(620.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().id_salt("ai_scroll").auto_shrink([false, false]).show(ui, |ui| {
                    ui.label("The AI Director is an optional creative assistant. It never generates geometry or renders anything: this app's deterministic engine always evaluates the fractal. The assistant only proposes bounded parameters, a palette, a lighting mood, a name, a camera journey, or an explanation. Every proposal is validated against the scene schema and shown here before you apply it.");
                    ui.add_space(3.0);
                    dim(ui, "The app works fully offline without a model. It contacts only the local HTTP endpoint below (LM Studio or llama.cpp at :1234/v1, Ollama at :11434 by default). HTTPS endpoints are rejected; this client intentionally has no remote or cloud mode. An API key is optional and never required for local endpoints.");

                    section(ui, "LOCAL PROVIDER");
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Provider").size(12.5).color(C_DIM));
                        ui.add_enabled_ui(!self.ai_busy, |ui| {
                            for p in AiProvider::ALL {
                                if ui.selectable_label(self.ai_provider == p, p.name()).clicked() && p != self.ai_provider {
                                    new_provider = Some(p);
                                }
                            }
                        });
                        if self.ai_pending != AiWorkerKind::Models && !self.ai_busy {
                            if ui.button("Refresh models").clicked() {
                                fetch_models = true;
                            }
                        } else if self.ai_pending == AiWorkerKind::Models {
                            ui.spinner();
                            if ui.button("Cancel").clicked() {
                                cancel_request = true;
                            }
                        }
                    });
                    egui::Grid::new("ai_cfg").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        ui.label(RichText::new("Endpoint base URL").size(12.5).color(C_DIM));
                        ui.add_enabled(!self.ai_busy, egui::TextEdit::singleline(&mut self.ai_base).desired_width(460.0).hint_text("http://127.0.0.1:1234/v1"));
                        ui.end_row();
                        ui.label(RichText::new("Model").size(12.5).color(C_DIM));
                        ui.horizontal(|ui| {
                            ui.add_enabled(!self.ai_busy, egui::TextEdit::singleline(&mut self.ai_model).desired_width(250.0));
                            if !self.ai_models.is_empty() {
                                egui::ComboBox::from_id_salt("ai_model_combo").width(200.0).selected_text(truncate_text(&self.ai_model, 28)).show_ui(ui, |ui| {
                                    for m in &self.ai_models {
                                        if ui.selectable_label(self.ai_model == *m, m).clicked() {
                                            self.ai_model = m.clone();
                                        }
                                    }
                                });
                            }
                        });
                        ui.end_row();
                        ui.label(RichText::new("API key (optional)").size(12.5).color(C_DIM));
                        ui.horizontal(|ui| {
                            ui.add_enabled(!self.ai_busy, egui::TextEdit::singleline(&mut self.ai_api_key).password(true).desired_width(300.0).hint_text("not needed for local endpoints"));
                            dim(ui, "Sent as Bearer only to the endpoint above.");
                        });
                        ui.end_row();
                        ui.label(RichText::new("Timeout (s)").size(12.5).color(C_DIM));
                        ui.add_enabled(!self.ai_busy, egui::DragValue::new(&mut self.ai_timeout_s).range(5..=crate::ai::MAX_TIMEOUT_S).speed(1.0));
                        ui.end_row();
                        ui.label(RichText::new("Vision feedback").size(12.5).color(C_DIM));
                        ui.horizontal(|ui| {
                            ui.add_enabled(!self.ai_busy && !matches!(self.ai_task, AiTask::Explain | AiTask::Journey), egui::Checkbox::new(&mut self.ai_vlm, "Attach a viewport image (VLM)"));
                            dim(ui, "Optional: critiques lighting, framing or geometry from a downscaled PNG of the current view.");
                        });
                        ui.end_row();
                    });
                    if !self.ai_models_status.is_empty() {
                        let is_err = self.ai_models_status.starts_with("Could not") || self.ai_models_status.contains("not supported") || self.ai_models_status.contains("error") || self.ai_models_status.contains("Failed") || self.ai_models_status.contains("returned no models");
                        ui.label(RichText::new(truncate_text(&self.ai_models_status, 160)).size(11.5).color(if is_err { C_WARN } else { C_DIM }));
                    }
                    if self.ai_provider == AiProvider::LmStudio {
                        dim(ui, "LM Studio: start the local server (Developer tab → Start Server), load a chat model, then Refresh models. Default endpoint http://127.0.0.1:1234/v1 uses /chat/completions and /models.");
                    } else {
                        dim(ui, "Ollama: run `ollama serve` and pull a model such as `ollama pull llama3.2`. Default endpoint http://127.0.0.1:11434 uses /api/chat and /api/tags with JSON mode.");
                    }

                    section(ui, "WHAT SHOULD THE DIRECTOR DO?");
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("ai_task_combo").width(330.0).selected_text(self.ai_task.label()).show_ui(ui, |ui| {
                            for t in AiTask::ALL {
                                ui.selectable_value(&mut self.ai_task, t, t.label());
                            }
                        });
                        if ui
                            .add_enabled(
                                !self.ai_busy,
                                egui::Button::new(RichText::new(if self.ai_busy { "Thinking…" } else { "Ask AI Director" }).color(C_BG).strong()).fill(C_CYAN),
                            )
                            .clicked()
                        {
                            run_task = true;
                        }
                        if self.ai_busy {
                            ui.spinner();
                            if ui.button("Cancel").clicked() {
                                cancel_request = true;
                            }
                        }
                    });
                    dim(ui, "Journeys are proposed relative to the current camera (4–6 keyframes, total forward travel ≤ 7 units). Other proposals return a preview before anything changes.");
                    if self.ai_busy {
                        ui.label(RichText::new(&self.ai_status).size(12.0).color(C_CYAN));
                    }
                    if let Some(err) = &self.ai_error {
                        egui::Frame::default().fill(Color32::from_rgb(48, 22, 30)).inner_margin(egui::Margin::same(9)).corner_radius(egui::CornerRadius::same(8)).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new("The proposal was rejected or the provider could not answer:").strong().size(12.0).color(C_DANGER));
                            ui.label(RichText::new(err).size(12.0).color(C_TEXT));
                        });
                    }

                    if let Some(prop) = self.ai_proposal.clone() {
                        section(ui, "PROPOSAL PREVIEW");
                        card_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(prop.summary.clone()).family(display_font()).size(18.0).color(C_TEXT));
                            if !prop.explanation.trim().is_empty() {
                                ui.label(RichText::new(prop.explanation.clone()).size(12.8).color(C_DIM));
                            }
                            ui.add_space(4.0);
                            if let Some(name) = &prop.name {
                                ui.label(RichText::new(format!("Name → {name}")).size(13.0).color(C_CYAN));
                            }
                            if let Some(desc) = &prop.description {
                                ui.label(RichText::new(format!("Description → {desc}")).size(12.5).color(C_TEXT));
                            }
                            if let Some(pal) = &prop.palette {
                                ui.label(RichText::new("Palette → 6 control colors:").size(12.5).color(C_DIM));
                                ui.horizontal(|ui| {
                                    for c in pal {
                                        let (rect, _) = ui.allocate_exact_size(egui::vec2(40.0, 22.0), egui::Sense::hover());
                                        let col = Color32::from_rgb(
                                            (c[0].clamp(0.0, 1.0) * 255.0) as u8,
                                            (c[1].clamp(0.0, 1.0) * 255.0) as u8,
                                            (c[2].clamp(0.0, 1.0) * 255.0) as u8,
                                        );
                                        ui.painter().rect_filled(rect, egui::CornerRadius::same(5), col);
                                        ui.painter().text(rect.center(), Align2::CENTER_CENTER, format!("{:.1},{:.1},{:.1}", c[0], c[1], c[2]).chars().take(3).collect::<String>(), egui::FontId::proportional(8.0), Color32::WHITE);
                                    }
                                });
                            }
                            if let Some(m) = &prop.material {
                                ui.label(RichText::new(format!("Material → metallic {:.2} · roughness {:.2} · reflectance {:.2} · glass {:.2} · emission {:.2} · iridescence {:.2} · mode {}", m.metallic, m.roughness, m.reflectance, m.glass, m.emission_strength, m.iridescence, m.color_mode.name())).size(12.3).color(C_TEXT));
                            }
                            if let Some(l) = &prop.lighting {
                                ui.label(RichText::new(format!("Lighting → exposure {:.2} · key {:.2} · fill {:.2} · rim {:.2} · point {:.2} · fog {:.3} · bloom {:.2} · shafts {:.2}", l.exposure, l.key_intensity, l.fill_intensity, l.rim_intensity, l.point_intensity, l.fog_density, l.bloom_strength, l.volumetric_strength)).size(12.3).color(C_TEXT));
                            }
                            if let Some(f) = &prop.fractal {
                                ui.label(RichText::new(format!("Fractal → power {:.2} · scale {:.3} · fold {:.3} · twist {:.2} · symmetry {} · iterations {} · DE scale {:.2} · bailout {:.1}", f.power, f.scale, f.fold, f.twist, f.symmetry, f.iterations, f.de_scale, f.bailout)).size(12.3).color(C_TEXT));
                            }
                            if let Some(c) = &prop.camera {
                                ui.label(RichText::new(format!("Camera → pos ({:.2}, {:.2}, {:.2}) · yaw {:.1}° · pitch {:.1}° · fov {:.0}°", c.position[0], c.position[1], c.position[2], c.yaw_deg, c.pitch_deg, c.fov_deg)).size(12.3).color(C_TEXT));
                            }
                            if let Some(keys) = &prop.keys {
                                ui.label(RichText::new(format!("Camera journey → {} keyframes over {:.1}s:", keys.len(), keys.last().map(|k| k.t).unwrap_or(0.0))).size(12.5).color(C_CYAN));
                                for (i, k) in keys.iter().enumerate() {
                                    ui.label(RichText::new(format!("  {}. t={:.1}s · pos ({:.2}, {:.2}, {:.2}) · yaw {:.1}° · pitch {:.1}° · fov {:.0}°", i + 1, k.t, k.position[0], k.position[1], k.position[2], k.yaw_deg, k.pitch_deg, k.fov_deg)).size(11.5).color(C_DIM));
                                }
                            }
                        });
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            if prop.task != AiTask::Explain {
                                let label = if prop.task == AiTask::Journey { "Apply journey & preview" } else { "Apply to scene" };
                                if ui.add(egui::Button::new(RichText::new(label).color(C_BG).strong()).fill(C_CYAN)).clicked() {
                                    apply = true;
                                }
                            }
                            if ui.button("Discard proposal").clicked() {
                                discard = true;
                            }
                            dim(ui, "Applying records an undo point. Ctrl+Z or 'Undo last AI change' restores the scene before the proposal.");
                        });
                    } else if !self.ai_busy && self.ai_error.is_none() && !self.ai_status.is_empty() {
                        ui.label(RichText::new(&self.ai_status).size(12.0).color(C_DIM));
                    }

                    section(ui, "UNDO & SAFETY");
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(self.ai_undo.is_some(), egui::Button::new("Undo last AI change")).clicked() {
                            undo = true;
                        }
                        if !self.ai_last_note.is_empty() {
                            dim(ui, &format!("Last applied: {}", self.ai_last_note));
                        }
                    });
                    dim(ui, "Validation enforces all documented formula ranges before a proposal is shown; palette needs exactly six colors; non-finite values are rejected; journeys need at least two keyframes, start at t=0 and are clamped to safe travel distances. AI changes never touch project files until the next autosave and can be undone with Ctrl+Z.");
                });
            });
        if let Some(p) = new_provider {
            self.ai_set_provider(p);
        }
        if fetch_models {
            self.ai_fetch_models();
        }
        if run_task {
            self.ai_run_task();
        }
        if cancel_request {
            self.cancel_ai();
        }
        if apply {
            self.ai_apply_proposal(ctx);
        }
        if discard {
            self.ai_proposal = None;
            self.ai_error = None;
            self.ai_status = "Proposal discarded.".into();
        }
        if undo {
            self.dispatch(ctx, AppCommand::AiUndo);
        }
        if !open {
            self.modal = Modal::None;
        }
    }
}
