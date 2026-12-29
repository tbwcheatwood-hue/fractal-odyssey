//! Tutorial and optional AI Director windows.

use crate::ai::{AiProvider, AiTask};
use crate::app::*;
use crate::ui::*;
use eframe::egui;
use egui::{Align2, Color32, Id, RichText};

impl FractalOdysseyApp {
    // ------------------------------------------------------------------
    // Tutorial
    // ------------------------------------------------------------------
    pub(crate) fn tutorial_modal_ui(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut go_start = false;
        let pages = 4usize;
        let page = self.tutorial_page.min(pages - 1);
        egui::Window::new(RichText::new("Tutorial & Help").family(display_font()).color(C_GOLD))
            .id(Id::new("tutorial_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([800.0, 620.0])
            .min_width(620.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (i, label) in ["Welcome", "Fly", "Cinematic & Capture", "Reference"].iter().enumerate() {
                        if ui.selectable_label(page == i, RichText::new(format!("{}. {label}", i + 1)).size(12.5)).clicked() {
                            self.tutorial_page = i;
                        }
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical().id_salt("tutorial_scroll").max_height(430.0).auto_shrink([false, false]).show(ui, |ui| {
                    match page {
                        0 => {
                            ui.label(RichText::new("A living mathematical dream").family(display_font()).size(24.0).color(C_TEXT));
                            ui.label("FRACTAL ODYSSEY renders every world live from real fractal formulas on your GPU. Nothing you fly through is a pre-rendered image or a triangle mesh: the imposter is a distance-estimator raymarcher written in WGSL, working through recursive folding, sphere inversions and escape-time iterations for every pixel, every frame.");
                            ui.add_space(6.0);
                            section(ui, "FIVE WAYS TO EXPLORE");
                            ui.label("• Free Flight — WASD, Space/Ctrl, Q/E roll, Shift boost, mouse look; the central experience.");
                            ui.label("• Precision Dive — the same flight, but speed drops automatically as you approach a surface, and a precision guard watches for the float32 limit.");
                            ui.label("• Orbit — circle a picked feature, zoom and pan around it, reset to the world's framing in one click.");
                            ui.label("• Guided Exploration — a curated camera path in every world. Adjust speed, pause, rewind, or take manual control.");
                            ui.label("• Cinematic Flight — record your own flight, edit keyframes and channels, replay it, and export it as video or frames.");
                            ui.add_space(6.0);
                            section(ui, "FIRST FLIGHT IN 30 SECONDS");
                            ui.label("1. Pick a world in the top bar (try The Sapphire Abyss or Emerald Labyrinth).");
                            ui.label("2. Hold W or S to fly forward or back; use A/D and Space/Ctrl to weave around structures.");
                            ui.label("3. Press F2 to capture the mouse for direct looking (Esc or F2 releases it), or right-drag in the viewport.");
                            ui.label("4. Change any slider in the right-hand inspector and watch the geometry rebuild immediately.");
                            ui.label("5. If you ever feel lost, press R to return to the last safe camera, or choose another world from the top bar.");
                            dim(ui, "Everything works offline. Your worlds, settings, journeys and bookmarks are stored in your user data folder as plain JSON.");
                        }
                        1 => {
                            ui.label(RichText::new("Fly, dive, orbit").family(display_font()).size(24.0).color(C_TEXT));
                            let b = &self.settings.bindings;
                            section(ui, "FLIGHT CONTROLS (current bindings)");
                            ui.label(format!("Fly forward / back: {} / {}", b.forward, b.back));
                            ui.label(format!("Strafe left / right: {} / {}", b.left, b.right));
                            ui.label(format!("Rise / sink: {} / {}", b.up, b.down));
                            ui.label(format!("Roll left / right: {} / {}   ·   Boost: {} (hold)", b.roll_left, b.roll_right, b.boost));
                            ui.label(format!("{} toggles Ghost Flight. {} returns to the last safe position.", b.ghost, b.safe_return));
                            ui.label("F2 captures or releases the mouse look. Without capture, hold the right mouse button and drag to look.");
                            ui.label("Mouse wheel over the viewport changes travel speed in Free Flight and Precision Dive.");
                            ui.add_space(6.0);
                            section(ui, "STAYING SAFE");
                            ui.label("Collision avoidance checks the CPU reference distance estimate before a move and stops or slides along the surface. Thin features can be missed; it is an assistant, not a physical body.");
                            ui.label("Ghost Flight (G by default) deliberately bypasses avoidance so you can cross solid surfaces — useful for getting out of a recursive cavern.");
                            ui.label("Precision Dive lowers speed near surfaces and limits jitter, but float32 coordinates do not allow infinite depth. The guard shows a warning when it loses confidence; press R or use 'Return to safe'.");
                            ui.label("Every time you enter a world or mark a safe point, the camera position is remembered. Saving a named bookmark stores the pose in project.json; leave the world, come back, and jump to it from the Camera tab or Worlds sidebar.");
                            ui.add_space(6.0);
                            section(ui, "ORBIT & GUIDED DETAILS");
                            ui.label("Orbit: left-drag circles, right-drag pans when the target is unlocked, wheel zooms. Double-click a visible feature to pick a new target; 'Pick target from centre ray' does the same from the Camera tab.");
                            ui.label("Guided Exploration: the floating bar at the bottom controls Play/Pause, Rewind, speed and Take control. Any movement key also takes over as Free Flight at the current view.");
                            ui.label("H hides the whole interface for a clean view. Esc restores it. F11 toggles fullscreen. P (or the Ambient button) starts Ambient Mode, a slow drifting fullscreen experience; Esc leaves.");
                        }
                        2 => {
                            ui.label(RichText::new("Record, replay, render").family(display_font()).size(24.0).color(C_TEXT));
                            section(ui, "JOURNEY RECORDER");
                            ui.label("Enter Cinematic Flight from the Mode menu (or click Record Flight in the bottom timeline). Click '● Record Flight', fly with WASD / mouse look, and optionally move parameter sliders. Flight samples at 20 Hz.");
                            ui.label("Press Enter or 'Stop & Keep'. The path is stored in the timeline and in the Journeys list, including any shape, light, fog and exposure changes you made while recording.");
                            ui.label("It replays deterministically: camera positions are stored absolutely; parameter changes are stored as deltas against the base scene.");
                            ui.add_space(6.0);
                            section(ui, "TIMELINE EDITING");
                            ui.label("Space plays or pauses the timeline. The scrub slider and scrolling over the viewport move the playhead. Click a ◆ key in the strip to jump to it.");
                            ui.label("Tick 'Free camera edit' to detach the camera: fly freely, scrub to a time, then click '◆ Key camera here' to add or replace a keyframe. 'Update key from camera' refreshes the selected key.");
                            ui.label("The Motion tab edits the selected keyframe's time, easing (Linear, Smooth, Ease in, Ease out) and channel deltas: power, fold, scale, fog, exposure, palette, light azimuth, in addition to camera position, orientation, roll, FOV and focus distance.");
                            ui.label("Keys with camera and parameter animation can be saved as a named Journey. Load & Play from the Journeys window replays the exact sequence on its base scene.");
                            ui.add_space(6.0);
                            section(ui, "CAPTURE STUDIO");
                            ui.label("Still PNG: renders the current camera at your chosen resolution with accumulation samples, optional SSAA 1–3 and 512 px tiles on the export GPU. Animated worlds use the live animation clock for stills.");
                            ui.label("Video MP4: plays the timeline path rescaled to your chosen duration. Frames are rendered on the export GPU and piped as raw RGBA to FFmpeg (libx264, yuv420p). FFmpeg must be available on PATH or via FRACTAL_FFMPEG.");
                            ui.label("Frame sequence: writes numbered PNGs instead, for any external encoder or compositor.");
                            ui.label("Pause, resume and cancel are on the export thread. Progress shows real frame counts and file sizes. Closing the window does not stop a render.");
                            ui.label("The 2D Fractal Gallery (More ▾) opens Mandelbrot, Julia, Burning Ship and Newton sets: drag to pan, wheel or Space/Ctrl to zoom, R resets the view.");
                        }
                        _ => {
                            ui.label(RichText::new("Reference").family(display_font()).size(24.0).color(C_TEXT));
                            section(ui, "FIXED SHORTCUTS");
                            ui.label("H — hide/show the interface        P — Ambient Mode        F11 — fullscreen        F2 — capture/release mouse        Esc — close overlay, release mouse, restore UI or leave Ambient");
                            ui.label("Space / Enter — play/pause guided or cinematic playback (Enter also stops recording)        Ctrl+Z / Ctrl+Shift+Z — undo / redo parameter history");
                            dim(ui, "Rebindable flight keys are in Settings.");
                            ui.add_space(6.0);
                            section(ui, "PERFORMANCE & HONEST LIMITS");
                            ui.label("Eco, Balanced, Ultra and Cinematic change step budgets, iteration counts, shadows, reflection, fog steps and accumulated samples. While you fly, resolution and step budgets drop; when the camera rests, progressive samples accumulate to the full target.");
                            ui.label("The HUD shows measured frame rate and frame time from the app loop, plus current accumulation progress. The first launch compiles shaders (a few seconds on a cold driver cache); pipeline cache data is saved locally to speed later starts where the driver supports it.");
                            ui.label("All 3D formulas here are real distance estimators, but some are not exact bounds. Collision avoidance and precision warnings are safeguards, not guarantees. Very deep detail and extreme coordinates eventually meet float32 limits; R and 'Reset world' are always available.");
                            ui.label("2D zoom is float32; beyond about 2^11, detail degrades. Multi-precision 2D, path-traced global illumination, audio and Windows/macOS builds are not part of this tested Linux release.");
                            ui.add_space(6.0);
                            section(ui, "OPTIONAL AI DIRECTOR");
                            ui.label("More ▾ → AI Director talks only to a local LM Studio (OpenAI-compatible) or Ollama endpoint. It proposes palettes, lighting, bounded fractal parameters, names/descriptions, camera journeys, or an explanation. Proposals are validated, shown as a summary, and only applied when you press Apply; Ctrl+Z undoes. The engine never asks a model to draw geometry.");
                            ui.add_space(6.0);
                            section(ui, "SAVED DATA");
                            ui.label(format!("Project file: {}", crate::storage::project_path().display()));
                            dim(ui, "Saved thumbnails are cached under thumbnails/ in the same data folder. Use FRACTAL_ODYSSEY_HOME to relocate all data for a portable install.");
                        }
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.add_enabled(page > 0, egui::Button::new("← Back")).clicked() {
                        self.tutorial_page = page.saturating_sub(1);
                    }
                    if ui.add_enabled(page + 1 < pages, egui::Button::new("Next →")).clicked() {
                        self.tutorial_page = page + 1;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new(if page + 1 == pages { "Start exploring" } else { "Finish & explore" }).color(C_BG).strong()).fill(C_CYAN)).clicked() {
                            go_start = true;
                        }
                        dim(ui, &format!("{} / {}", page + 1, pages));
                    });
                });
            });
        if go_start {
            self.settings.tutorial_seen = true;
            self.project_dirty = true;
            self.save_project_now();
            self.modal = Modal::None;
            self.toast("Welcome to FRACTAL ODYSSEY. Press F2 to capture the mouse, or pick a world and fly with WASD.");
            return;
        }
        if !open {
            self.settings.tutorial_seen = true;
            self.project_dirty = true;
            self.close_modal();
        }
    }

    // ------------------------------------------------------------------
    // AI Director
    // ------------------------------------------------------------------
    pub(crate) fn ai_modal_ui(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut fetch_models = false;
        let mut run_task = false;
        let mut apply = false;
        let mut discard = false;
        let mut undo = false;
        let mut new_provider: Option<AiProvider> = None;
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
                    dim(ui, "The app works fully offline without a model. It contacts only the local HTTP endpoint below (LM Studio at :1234 or Ollama at :11434 by default). HTTPS endpoints are rejected; this client intentionally has no remote or cloud mode.");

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
        if apply {
            self.ai_apply_proposal(ctx);
        }
        if discard {
            self.ai_proposal = None;
            self.ai_error = None;
            self.ai_status = "Proposal discarded.".into();
        }
        if undo {
            self.ai_undo_last();
        }
        if !open {
            self.modal = Modal::None;
        }
    }
}
