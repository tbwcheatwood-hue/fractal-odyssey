//! Central command dispatch bus and runtime-state synchronization.
//!
//! Every `AppCommand` / `TimelineCommand` is handled here. UI code can route
//! interactions through `dispatch(ctx, AppCommand::...)`; continuous parameter
//! edits rely on the 650 ms history debounce in `runtime_glue::after_ui`, so a
//! slider drag becomes one undo step.

use crate::app::FractalOdysseyApp;
use crate::commands::{AppCommand, TimelineCommand};
use crate::state::document::{sanitize_id, CustomFormulaRef, PresetMorph};
use crate::worlds;
use eframe::egui;
use std::time::Instant;

impl FractalOdysseyApp {
    /// Apply one command atomically. Invalid or unknown ids leave the state
    /// untouched and show a toast instead of panicking.
    pub fn dispatch(&mut self, ctx: &egui::Context, cmd: AppCommand) {
        match cmd {
            AppCommand::Undo => self.undo(),
            AppCommand::Redo => self.redo(),

            AppCommand::SetMode(mode) => self.enter_mode(ctx, mode),
            AppCommand::LookDelta { dx, dy } => self.apply_look_delta(dx, dy),
            AppCommand::SetCamera(pose) => {
                let mut camera = *pose;
                camera.sanitize();
                self.scene.camera = camera;
                self.project_dirty = true;
            }
            AppCommand::ResetCamera => self.reset_camera_to_world_start(),
            AppCommand::Reset2DView => self.reset_2d_view(),
            AppCommand::SaveBookmark => self.save_bookmark(),
            AppCommand::GotoBookmark(i) => self.goto_bookmark(i, ctx),
            AppCommand::DeleteBookmark(i) => self.delete_bookmark(i),
            AppCommand::MarkSafePosition => self.mark_safe_position(),
            AppCommand::ToggleGhostFlight => {
                self.settings.ghost_flight = !self.settings.ghost_flight;
                let msg = if self.settings.ghost_flight {
                    "Ghost flight on: collision avoidance is bypassed."
                } else {
                    "Ghost flight off: collision avoidance is active again."
                };
                self.toast(msg);
            }

            AppCommand::LoadWorld(id) => self.load_world(&id),
            AppCommand::LoadScene(scene) => {
                let mut scene = *scene;
                let fixes = scene.validate();
                if !fixes.is_empty() {
                    self.toast("Scene loaded with values clamped to safe ranges.");
                }
                let world = crate::model::WorldPreset {
                    id: scene.id.clone(),
                    name: scene.name.clone(),
                    blurb: scene.description.clone(),
                    tags: scene.tags.clone(),
                    scene,
                    guided_path: Vec::new(),
                    guided_duration: 24.0,
                    guided_loop: true,
                    custom: false,
                    favorite: false,
                    thumbnail: None,
                };
                self.load_world_preset(world, false);
            }
            AppCommand::Preview2DScene(i) => self.preview_2d_scene(i),
            AppCommand::ResetWorld => self.reset_world(),
            AppCommand::SetQuality(q) => self.set_quality(q),
            AppCommand::SurpriseMe => self.surprise_me(),
            AppCommand::SaveFavorite => self.save_favorite(),
            AppCommand::DeleteCustomWorld(id) => self.remove_custom_world(&id),
            AppCommand::SetPresetMorph {
                from,
                to,
                t,
                playing,
            } => {
                self.apply_preset_morph(&from, &to, t, playing);
            }
            AppCommand::ClearPresetMorph => {
                self.preset_morph = None;
            }

            AppCommand::SetFormula(f) => self.set_formula(f),
            AppCommand::SetFractal(params) => {
                let iterations_changed = self.scene.fractal.iterations != params.iterations;
                self.scene.fractal = *params;
                self.scene.fractal.validate(self.scene.formula);
                if iterations_changed {
                    self.base_iterations = self.scene.fractal.iterations;
                }
                self.scene.palette_offset = 0.0;
                self.note_parameter_edit();
            }
            AppCommand::SetMaterial(material) => {
                self.scene.material = *material;
                self.scene.material.validate();
                self.note_parameter_edit();
            }
            AppCommand::SetLighting(lighting) => {
                self.scene.lighting = *lighting;
                self.scene.lighting.validate();
                self.note_parameter_edit();
            }
            AppCommand::SetRender(render) => {
                self.scene.render = *render;
                self.scene.render.validate();
                self.note_parameter_edit();
            }
            AppCommand::SetSceneAnimation(anim) => {
                self.scene.animation = *anim;
                self.scene.animation.validate();
                self.note_parameter_edit();
            }
            AppCommand::SetPalette { name, colors } => {
                self.scene.palette_name = crate::model::sanitize_text(&name, 48, "Custom");
                self.scene.palette = colors;
                for c in &mut self.scene.palette {
                    for v in c.iter_mut() {
                        *v = crate::model::clamp_finite(*v, 0.0, 1.5, 0.5);
                    }
                }
                self.note_parameter_edit();
            }
            AppCommand::SetPaletteOffset(offset) => {
                self.scene.palette_offset = crate::model::clamp_finite(offset, -64.0, 64.0, 0.0);
                self.note_parameter_edit();
            }
            AppCommand::SetSettings(settings) => {
                let mut settings = *settings;
                settings.validate();
                self.settings = settings;
                self.project_dirty = true;
            }

            AppCommand::Timeline(t) => self.dispatch_timeline(ctx, t),

            AppCommand::ApplyScenePatch { summary, scene } => {
                let mut scene = *scene;
                let fixes = scene.validate();
                let camera = self.scene.camera.clone();
                // Preserve the pilot's current camera unless the patch supplies
                // a different one explicitly (AI proposals keep the working
                // camera; journey proposals carry their own pose).
                if scene.camera == crate::model::CameraPose::default() {
                    scene.camera = camera;
                }
                self.push_history_now();
                self.scene = scene;
                self.after_action();
                let toast = if summary.trim().is_empty() {
                    if fixes.is_empty() {
                        "Scene patch applied.".to_string()
                    } else {
                        "Scene patch applied with clamped values.".to_string()
                    }
                } else {
                    format!("{summary} — patch applied.")
                };
                self.toast(toast);
            }
            AppCommand::AiUndo => self.ai_undo_last(),
            AppCommand::SetCustomFormula { name, source } => {
                let clean_name = crate::model::sanitize_text(&name, 64, "Custom formula");
                self.custom_formula = Some(CustomFormulaRef {
                    id: sanitize_id(&clean_name, "custom"),
                    name: clean_name.clone(),
                    source,
                    revision: crate::model::now_ms().max(1),
                });
                self.toast(format!("Custom formula '{clean_name}' installed."));
                self.project_dirty = true;
            }
            AppCommand::ClearCustomFormula => {
                self.custom_formula = None;
                self.toast("Custom formula cleared.");
                self.project_dirty = true;
            }
        }
    }

    /// Continuous parameter edit: validate already happened; mark the project
    /// dirty and let the 650 ms debounce record a single undo step.
    fn note_parameter_edit(&mut self) {
        self.project_dirty = true;
        if self.edit_dirty_since.is_none() {
            self.edit_dirty_since = Some(Instant::now());
        }
    }

    fn apply_preset_morph(&mut self, from: &str, to: &str, t: f32, playing: bool) {
        let (Some(a), Some(b)) = (self.find_world(from), self.find_world(to)) else {
            self.toast("Morph rejected: one of the worlds was not found.");
            return;
        };
        let t = crate::model::clamp_finite(t, 0.0, 1.0, 0.0);
        let morphed = worlds::interpolate_presets(&a, &b, t);
        let mut scene = morphed.scene;
        scene.validate();
        self.scene = scene;
        self.preset_morph = Some(PresetMorph {
            from: from.to_string(),
            to: to.to_string(),
            t,
            playing,
        });
        self.active_world_id = self.scene.id.clone();
        self.note_parameter_edit();
    }

    fn dispatch_timeline(&mut self, ctx: &egui::Context, cmd: TimelineCommand) {
        match cmd {
            TimelineCommand::PlayPause => self.timeline_play_pause(),
            TimelineCommand::Restart => {
                self.timeline.time = 0.0;
                self.timeline.playing = false;
                self.timeline_dirty();
            }
            TimelineCommand::SetTime(t) | TimelineCommand::Scrub(t) => {
                let dur = self.timeline.effective_duration();
                self.timeline.time = crate::model::clamp_finite(t, 0.0, dur, 0.0);
                self.timeline.playing = false;
                self.timeline_dirty();
            }
            TimelineCommand::SetSpeed(s) => {
                self.timeline.speed = crate::model::clamp_finite(s, 0.05, 8.0, 1.0);
                self.timeline_dirty();
            }
            TimelineCommand::SetLoop(looped) => {
                self.timeline.looped = looped;
                self.timeline_dirty();
            }
            TimelineCommand::SetManualEdit(manual) => {
                self.timeline.manual_edit = manual;
                if manual {
                    self.timeline.playing = false;
                    self.timeline.scene_base = self.scene.clone();
                }
            }
            TimelineCommand::ReplaceSelectedKey(key) => {
                let mut key = *key;
                key.sanitize();
                if let Some(slot) = self
                    .timeline
                    .selected
                    .and_then(|i| self.timeline.keys.get_mut(i))
                {
                    *slot = key;
                    let t = slot.t;
                    if t > self.timeline.duration {
                        self.timeline.duration = t;
                    }
                    self.timeline_dirty();
                }
            }
            TimelineCommand::SelectKey(index) => {
                self.timeline.selected = index.filter(|i| *i < self.timeline.keys.len());
            }
            TimelineCommand::CaptureKeyHere => self.timeline_capture_key(),
            TimelineCommand::UpdateSelectedFromCamera => self.timeline_update_selected_camera(),
            TimelineCommand::DeleteSelected => self.timeline_delete_key(),
            TimelineCommand::SaveJourney { name } => {
                if !name.trim().is_empty() {
                    self.timeline_journey_name = name;
                }
                self.save_timeline_as_journey();
            }
            TimelineCommand::LoadJourney(i) => self.load_journey(i),
            TimelineCommand::ToggleJourneyLoop(i) => self.toggle_journey_loop(i),
            TimelineCommand::DeleteJourney(i) => self.delete_journey(i),
            TimelineCommand::ResetWorldPath => self.timeline_reset_world_path(),
            TimelineCommand::StartRecording => self.start_recording(ctx),
            TimelineCommand::StopRecording {
                install_on_timeline,
            } => self.finish_recording(install_on_timeline, ctx, true),
            TimelineCommand::SetMorphTarget {
                from,
                to,
                t,
                playing,
            } => {
                self.apply_preset_morph(&from, &to, t, playing);
            }
        }
    }
}
