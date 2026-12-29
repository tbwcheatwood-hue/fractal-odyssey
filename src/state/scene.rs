//! Scene, history, world-loading, bookmark, modal and import/export handlers.

use crate::app::*;
use crate::model::*;
use crate::navigation::{NavMode, OrbitState};
use crate::storage;
use crate::worlds;
use eframe::egui;
use glam::Vec3;
use std::time::{Duration, Instant};

impl FractalOdysseyApp {
    // ------------------------------------------------------------------
    // Pointer lock, modals, keys
    // ------------------------------------------------------------------
    /// Mouse capture is useful only for direct look control. Orbit, Guided and
    /// automatic Cinematic playback keep a normal, visible pointer.
    pub(crate) fn can_capture_mouse(&self) -> bool {
        if self.is_2d() {
            return false;
        }
        matches!(self.mode, NavMode::FreeFlight | NavMode::PrecisionDive)
            || (self.mode == NavMode::Cinematic && self.timeline.manual_edit)
    }

    pub(crate) fn set_pointer_lock(&mut self, ctx: &egui::Context, mut locked: bool) {
        if self.scene.formula.is_2d() {
            locked = false;
        }
        if locked && (self.modal != Modal::None || !self.can_capture_mouse()) {
            return;
        }
        if locked == self.pointer_locked {
            return;
        }
        self.pointer_locked = locked;
        self.look_warp_pending = false;
        if locked {
            self.modal = Modal::None;
            // winit's X11 backend rejects Locked and supports Confined only.
            // Wayland supports Locked (relative motion) and not Confined.
            let grab = if self.pointer_lock_confined {
                egui::viewport::CursorGrab::Confined
            } else {
                egui::viewport::CursorGrab::Locked
            };
            ctx.send_viewport_cmd(egui::ViewportCommand::CursorGrab(grab));
            ctx.send_viewport_cmd(egui::ViewportCommand::CursorVisible(false));
            if self.pointer_lock_confined {
                self.recenter_captured_pointer(ctx);
            }
            self.toast("Mouse captured for direct look. Press F2 or Esc to release.");
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::CursorGrab(
                egui::viewport::CursorGrab::None,
            ));
            ctx.send_viewport_cmd(egui::ViewportCommand::CursorVisible(true));
        }
    }

    /// Warp the hidden cursor back to the viewport centre so it never reaches
    /// the window edge or hovers over panels during captured look.
    pub(crate) fn recenter_captured_pointer(&mut self, ctx: &egui::Context) {
        if !self.pointer_lock_confined
            || self.viewport_rect.width() < 8.0
            || self.viewport_rect.height() < 8.0
        {
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::CursorPosition(
            self.viewport_rect.center(),
        ));
        self.look_warp_pending = true;
    }

    pub(crate) fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        self.fullscreen = !self.fullscreen;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
    }

    pub(crate) fn close_modal(&mut self) {
        if self.modal == Modal::Blend {
            if let Some((scene, base)) = self.blend_original.take() {
                self.scene = scene;
                self.base_iterations = base;
                self.last_content = self.content_view();
            }
        }
        self.modal = Modal::None;
        self.typing_last_frame = false;
    }

    pub(crate) fn open_modal(&mut self, ctx: &egui::Context, modal: Modal) {
        if self.pointer_locked {
            self.set_pointer_lock(ctx, false);
        }
        if modal == Modal::Blend {
            self.open_blend();
        }
        if modal == Modal::Capture {
            self.init_capture_path_default();
        }
        if modal == Modal::Ai && self.ai_models.is_empty() && !self.ai_busy {
            self.ai_fetch_models();
        }
        if modal == Modal::AiLab {
            self.ai_lab_refresh_saved();
            if self.ai_models.is_empty() && !self.ai_busy {
                self.ai_fetch_models();
            }
        }
        self.modal = modal;
        self.typing_last_frame = false;
        if modal == Modal::Tutorial {
            self.tutorial_page = 0;
        }
    }

    pub(crate) fn is_2d(&self) -> bool {
        self.scene.formula.is_2d()
    }

    pub(crate) fn toggle_ambient(&mut self, ctx: &egui::Context) {
        if self.ambient_active {
            if let Some(base) = self.ambient_base.take() {
                self.scene = base;
                self.scene.validate();
            }
            self.ambient_active = false;
            self.ambient_paused = false;
            self.ui_hidden = false;
            self.mode = NavMode::FreeFlight;
            self.last_content = self.content_view();
            self.timeline.scene_base = self.scene.clone();
            self.set_pointer_lock(ctx, false);
            self.toast("Ambient Mode ended.");
        } else {
            if self.is_2d() {
                self.toast("Ambient Mode needs a 3D world. Open one from the world list first.");
                return;
            }
            if self.recording.is_some() {
                self.finish_recording(false, ctx, false);
            }
            self.ambient_base = Some(self.scene.clone());
            self.ambient_time = 0.0;
            self.ambient_paused = false;
            self.ambient_active = true;
            self.ui_hidden = true;
            self.modal = Modal::None;
            self.hint_until = Instant::now() + Duration::from_secs(4);
            self.set_pointer_lock(ctx, false);
            self.timeline.playing = false;
            self.guided_playing = false;
        }
    }

    // ------------------------------------------------------------------
    // History
    // ------------------------------------------------------------------
    pub(crate) fn push_history_now(&mut self) {
        let snap = self.content_view();
        // `History::record` coalesces equal snapshots and drops the redo branch.
        // Continuous slider drags call this only after the 650 ms debounce, so
        // one drag produces one undo step.
        self.history
            .record((snap, self.base_iterations), &mut self.history_idx);
        self.last_content = self.content_view();
        self.edit_dirty_since = None;
    }

    pub(crate) fn record_before_action(&mut self) {
        self.push_history_now();
    }

    pub(crate) fn after_action(&mut self) {
        self.push_history_now();
        self.edit_dirty_since = None;
        self.project_dirty = true;
    }

    pub(crate) fn undo(&mut self) {
        if self.history_idx == 0 || self.history.is_empty() {
            self.toast("Nothing to undo.");
            return;
        }
        self.history_idx -= 1;
        self.restore_history();
    }

    pub(crate) fn redo(&mut self) {
        if self.history.is_empty() || self.history_idx + 1 >= self.history.len() {
            self.toast("Nothing to redo.");
            return;
        }
        self.history_idx += 1;
        self.restore_history();
    }

    fn restore_history(&mut self) {
        let (snap, base) = self.history[self.history_idx].clone();
        let cam = self.scene.camera.clone();
        self.scene = snap;
        self.scene.camera = cam;
        self.base_iterations = base;
        self.scene.validate();
        self.last_content = self.content_view();
        self.edit_dirty_since = None;
        self.project_dirty = true;
        if self.mode == NavMode::Cinematic {
            self.timeline.playing = false;
            self.timeline.manual_edit = false;
            self.timeline.time = 0.0;
            self.timeline.scene_base = self.scene.clone();
        } else {
            self.timeline.scene_base = self.scene.clone();
        }
        self.toast("Restored a previous parameter state.");
    }

    // ------------------------------------------------------------------
    // World / scene loading
    // ------------------------------------------------------------------
    pub(crate) fn load_world(&mut self, id: &str) {
        let Some(world) = self.find_world(id) else {
            self.toast(format!("World '{id}' was not found."));
            return;
        };
        self.load_world_preset(world, true);
    }

    pub(crate) fn load_world_preset(&mut self, world: WorldPreset, remember_start: bool) {
        self.recording = None;
        self.scene = world.scene.clone();
        self.base_iterations = world.scene.fractal.iterations.max(2);
        worlds::apply_quality(&mut self.scene, self.settings.quality, self.base_iterations);
        self.scene.validate();
        self.active_world_id = world.id.clone();
        if remember_start {
            self.world_start_scene = self.scene.clone();
            self.world_start_iterations = self.base_iterations;
        }
        self.precision.reset(&self.scene.camera);
        self.orbit = OrbitState::from_pose(&self.scene.camera, self.orbit_target_default());
        self.velocity = Vec3::ZERO;
        self.roll_vel = 0.0;
        self.mode = NavMode::FreeFlight;
        self.ambient_active = false;
        self.ambient_base = None;
        self.ui_hidden = false;
        self.guided_playing = false;
        self.guided_time = 0.0;

        let mut tl = TimelineState::empty(&self.scene);
        if !world.scene.formula.is_2d() && world.guided_path.len() >= 2 {
            tl.keys = world.guided_path.clone();
            tl.duration = world.guided_duration.max(1.0);
            tl.looped = world.guided_loop;
            tl.name = format!("{} — guided path", world.name);
        } else {
            tl = self.timeline_for_scene(&self.scene);
        }
        self.timeline = tl;
        self.guided_keys = self.guided_keys_for_active();
        self.guided_duration = self.timeline.duration.max(1.0);
        self.guided_name = self.timeline.name.clone();
        self.slot_a = (self.scene.clone(), self.base_iterations);
        self.slot_b = (self.scene.clone(), self.base_iterations);
        self.history.reset(
            (self.content_view(), self.base_iterations),
            &mut self.history_idx,
        );
        self.preset_morph = None;
        self.last_content = self.content_view();
        self.edit_dirty_since = None;
        self.favorite_name = String::new();
        self.favorite_name = String::new();
        self.settings.last_world_id = world.id.clone();
        self.project.last_world_id = world.id.clone();
        if let Some(entry) = self
            .project
            .custom_worlds
            .iter_mut()
            .find(|w| w.id == world.id)
        {
            // Keep the saved camera updated only when loading? No: saved data is immutable here.
            let _ = entry;
        }
        self.enqueue_thumbnail(&world.id, &world.scene, &world.scene.camera);
        self.project_dirty = true;
        self.init_capture_path_default();
    }

    pub(crate) fn preview_2d_scene(&mut self, index: usize) {
        let Some(src) = self.two_d_scenes.get(index).cloned() else {
            return;
        };
        self.record_before_action();
        self.recording = None;
        self.scene = src;
        self.scene.id = format!("2d-{}", self.scene.id);
        self.base_iterations = self.scene.fractal.iterations;
        worlds::apply_quality(&mut self.scene, self.settings.quality, self.base_iterations);
        self.scene.validate();
        self.active_world_id = self.scene.id.clone();
        self.mode = NavMode::FreeFlight;
        self.velocity = Vec3::ZERO;
        self.roll_vel = 0.0;
        self.precision.reset(&self.scene.camera);
        self.precision.warning = None;
        self.timeline = TimelineState::empty(&self.scene);
        self.guided_keys.clear();
        self.timeline.scene_base = self.scene.clone();
        self.after_action();
        self.modal = Modal::None;
        self.init_capture_path_default();
        self.toast(
            "2D Gallery open. Drag to pan, use the wheel to zoom, press R to reset the view.",
        );
    }

    pub(crate) fn set_quality(&mut self, q: QualityPreset) {
        if q == self.settings.quality {
            return;
        }
        self.record_before_action();
        self.settings.quality = q;
        worlds::apply_quality(&mut self.scene, q, self.base_iterations);
        self.scene.validate();
        self.last_content = self.content_view();
        self.edit_dirty_since = Some(Instant::now());
        self.project_dirty = true;
        self.toast(format!("Quality: {} — {}", q.name(), q.description()));
    }

    pub(crate) fn set_formula(&mut self, formula: FormulaId) {
        if formula == self.scene.formula {
            return;
        }
        self.record_before_action();
        if self.recording.is_some() {
            self.finish_recording(false, &egui::Context::default(), false);
        }
        self.scene.formula = formula;
        self.scene.fractal = worlds::default_params_for(formula);
        self.scene.palette_offset = 0.0;
        self.scene.experimental = false;
        self.scene.id = format!("study-{}", formula.name().to_lowercase().replace(' ', "-"));
        self.scene.name = format!("{} Study", formula.name());
        self.scene.description = formula.description().to_string();
        self.scene.tags = vec!["study".into(), "formula".into()];
        if formula.is_2d() {
            if let Some(src) = self.two_d_scenes.iter().find(|s| s.formula == formula) {
                self.scene.camera = src.camera.clone();
                self.scene.fractal.zoom_2d = src.fractal.zoom_2d;
                self.scene.fractal.iterations = src.fractal.iterations;
                self.scene.palette = src.palette;
                self.scene.palette_name = src.palette_name.clone();
            }
            self.scene.animation.auto_animate = false;
        } else {
            self.scene.camera = worlds::framed_camera(&self.scene, 24.0, 10.0, 64.0, 1.05);
        }
        self.base_iterations = self.scene.fractal.iterations;
        worlds::apply_quality(&mut self.scene, self.settings.quality, self.base_iterations);
        self.scene.validate();
        self.active_world_id = self.scene.id.clone();
        self.mode = NavMode::FreeFlight;
        self.velocity = Vec3::ZERO;
        self.roll_vel = 0.0;
        self.precision.reset(&self.scene.camera);
        self.timeline = self.timeline_for_scene(&self.scene);
        self.guided_keys = self.timeline.keys.clone();
        self.guided_duration = self.timeline.duration.max(1.0);
        self.guided_name = self.timeline.name.clone();
        self.after_action();
        self.toast(format!("Formula: {}. {}", formula.name(), formula.limits()));
    }

    // ------------------------------------------------------------------
    // Presets: Surprise Me, favorites, blend
    // ------------------------------------------------------------------
    pub(crate) fn surprise_me(&mut self) {
        let all_locked = self.random_locks.formula
            && self.random_locks.shape
            && self.random_locks.material
            && self.random_locks.palette
            && self.random_locks.lighting
            && self.random_locks.camera;
        if all_locked {
            self.toast("All random categories are locked. Unlock at least one to use Surprise Me.");
            return;
        }
        if self.is_2d() {
            self.toast("Surprise Me generates 3D worlds. Pick a 3D world first.");
            return;
        }
        let seed = self.random_seed.trim().parse::<u64>().unwrap_or_else(|_| {
            now_ms()
                ^ (short_hash(&self.scene.id).len() as u64) << 32
                ^ short_hash(&self.scene.id)
                    .as_bytes()
                    .iter()
                    .fold(0u64, |a, b| a.wrapping_mul(131) ^ *b as u64)
        });
        self.record_before_action();
        let mut next = worlds::random_scene(seed, &self.scene, self.random_locks);
        self.base_iterations = next.fractal.iterations;
        worlds::apply_quality(&mut next, self.settings.quality, self.base_iterations);
        next.validate();
        self.scene = next;
        self.active_world_id = self.scene.id.clone();
        self.mode = NavMode::FreeFlight;
        self.velocity = Vec3::ZERO;
        self.roll_vel = 0.0;
        self.precision.reset(&self.scene.camera);
        self.orbit = OrbitState::from_pose(&self.scene.camera, self.orbit_target_default());
        self.timeline = self.timeline_for_scene(&self.scene);
        self.guided_keys = self.timeline.keys.clone();
        self.guided_duration = self.timeline.duration.max(1.0);
        self.guided_name = self.timeline.name.clone();
        self.random_seed = seed.to_string();
        self.after_action();
        self.last_content = self.content_view();
        self.init_capture_path_default();
        self.toast(format!(
            "Reverie generated from seed {seed}. Save it as a favorite if you like it."
        ));
    }

    pub(crate) fn remove_custom_world(&mut self, id: &str) {
        let before = self.project.custom_worlds.len();
        self.project.custom_worlds.retain(|w| w.id != id);
        if self.project.custom_worlds.len() != before {
            self.gallery_tex.remove(id);
            self.thumb_requested.remove(id);
            self.gallery_failed.remove(id);
            self.gallery_errors.remove(id);
            self.refresh_world_cache();
            self.project_dirty = true;
            if self.active_world_id == id {
                let first = self
                    .curated
                    .first()
                    .map(|w| w.id.clone())
                    .unwrap_or_default();
                if !first.is_empty() {
                    self.load_world(&first);
                }
            }
            self.save_project_now();
            self.toast("Removed from your Gallery.");
        }
    }

    pub(crate) fn save_favorite(&mut self) {
        if self.recording.is_some() {
            self.toast("Stop the flight recording before saving a favorite.");
            return;
        }
        let mut scene = if self.mode == NavMode::Cinematic
            && !self.timeline.manual_edit
            && self.timeline.keys.len() >= 2
        {
            let mut b = self.timeline.scene_base.clone();
            b.camera = self.scene.camera.clone();
            b
        } else {
            self.scene.clone()
        };
        let custom_name = self.favorite_name.trim().to_string();
        if !custom_name.is_empty() {
            scene.name = custom_name.chars().take(80).collect();
        }
        scene.palette_offset = 0.0;
        let stamp = now_ms();
        let existing_custom_id = if self.scene.id.starts_with("custom-")
            || self.scene.id.starts_with("reverie-")
            || self.scene.id.starts_with("blend-")
        {
            self.project
                .custom_worlds
                .iter()
                .find(|w| w.id == self.scene.id)
                .map(|w| w.id.clone())
        } else {
            None
        };
        let id = existing_custom_id.unwrap_or_else(|| {
            format!(
                "custom-{}",
                short_hash(&format!("{}-{}-{}", self.scene.id, scene.name, stamp))
            )
        });
        scene.id = id.clone();
        scene.experimental = self.scene.experimental;
        scene.validate();
        let mut tags = scene.tags.clone();
        tags.retain(|t| t != "favorite");
        tags.push("favorite".into());
        tags.truncate(12);
        let keys = worlds::auto_guided_path(&scene);
        let duration = keys.last().map(|k| k.t).unwrap_or(26.0);
        let thumb_path = storage::thumbs_dir().join(format!("{id}.png"));
        let world = WorldPreset {
            id: id.clone(),
            name: scene.name.clone(),
            blurb: scene.description.clone(),
            tags,
            guided_path: keys,
            guided_duration: duration,
            guided_loop: true,
            custom: true,
            favorite: true,
            thumbnail: Some(thumb_path.display().to_string()),
            scene: scene.clone(),
        };
        let mut world = world;
        world.validate();
        if let Some(existing) = self.project.custom_worlds.iter_mut().find(|w| w.id == id) {
            *existing = world.clone();
        } else {
            self.project.custom_worlds.push(world.clone());
            if self.project.custom_worlds.len() > 256 {
                self.project.custom_worlds.remove(0);
            }
        }
        // Keep the live scene clean and point bookmarks at the new world id.
        self.scene.id = id.clone();
        self.scene.name = world.name.clone();
        self.scene.palette_offset = 0.0;
        self.active_world_id = id.clone();
        if self.mode == NavMode::Cinematic && self.timeline.keys.len() >= 2 {
            self.timeline.scene_base.id = id.clone();
        } else {
            // Current keys were framed for the live camera; keep them.
            self.timeline.scene_base.id = id.clone();
        }
        if !self.world_start_scene.formula.is_2d() && self.world_start_scene.id == self.scene.id {
            self.world_start_scene = self.scene.clone();
        }
        self.last_content = self.content_view();
        self.refresh_world_cache();
        self.project_dirty = true;
        self.save_project_now();
        self.enqueue_thumbnail(&id, &world.scene, &world.scene.camera);
        self.favorite_name.clear();
        self.toast(format!("Saved '{}' to your Gallery.", world.name));
    }

    pub(crate) fn open_blend(&mut self) {
        self.blend_scenes.clear();
        self.blend_scenes
            .push(("Slot A".into(), self.slot_a.0.clone()));
        self.blend_scenes
            .push(("Slot B".into(), self.slot_b.0.clone()));
        for w in self.curated.iter().chain(self.project.custom_worlds.iter()) {
            if !w.scene.formula.is_2d() {
                self.blend_scenes.push((w.name.clone(), w.scene.clone()));
            }
        }
        self.blend_left = 0;
        self.blend_right = 1;
        self.blend_t = 0.5;
        self.blend_preview = true;
        self.blend_original = Some((self.scene.clone(), self.base_iterations));
        if self.blend_scenes.len() >= 2 {
            self.blend_left = 0;
            self.blend_right = self.blend_scenes.len().min(2) - 1;
            if self.blend_left == self.blend_right {
                self.blend_right = 1;
            }
        }
    }

    pub(crate) fn blend_current(&self) -> Option<ScenePreset> {
        let a = &self.blend_scenes.get(self.blend_left)?.1;
        let b = &self.blend_scenes.get(self.blend_right)?.1;
        Some(worlds::apply_blend_to_scene(a, b, self.blend_t))
    }

    pub(crate) fn update_blend_preview(&mut self) {
        if !self.blend_preview {
            return;
        }
        if let Some(mut out) = self.blend_current() {
            let base = out.fractal.iterations.max(2);
            worlds::apply_quality(&mut out, self.settings.quality, base);
            out.validate();
            self.scene = out;
        }
    }

    pub(crate) fn apply_blend(&mut self) {
        let Some(mut out) = self.blend_current() else {
            return;
        };
        self.base_iterations = out.fractal.iterations.max(2);
        worlds::apply_quality(&mut out, self.settings.quality, self.base_iterations);
        out.validate();
        self.scene = out;
        self.active_world_id = self.scene.id.clone();
        self.mode = NavMode::FreeFlight;
        self.velocity = Vec3::ZERO;
        self.roll_vel = 0.0;
        self.precision.reset(&self.scene.camera);
        self.timeline = self.timeline_for_scene(&self.scene);
        self.guided_keys = self.timeline.keys.clone();
        self.guided_duration = self.timeline.duration.max(1.0);
        self.guided_name = self.timeline.name.clone();
        self.blend_original = None;
        self.modal = Modal::None;
        self.after_action();
        self.init_capture_path_default();
        self.toast(if self.scene.experimental {
            "Blended preset applied. Mixed formulas are experimental — inspect the result before saving."
        } else {
            "Blended preset applied."
        });
    }

    // ------------------------------------------------------------------
    // Bookmarks, safe return, camera reset
    // ------------------------------------------------------------------
    pub(crate) fn save_bookmark(&mut self) {
        let name = if self.bookmark_name.trim().is_empty() {
            format!("View {}", self.project.bookmarks.len() + 1)
        } else {
            self.bookmark_name.trim().chars().take(80).collect()
        };
        let mut bm = Bookmark {
            id: format!(
                "bm-{}",
                short_hash(&format!("{}-{}-{}", self.active_world_id, name, now_ms()))
            ),
            world_id: if self.active_world_id.is_empty() {
                self.scene.id.clone()
            } else {
                self.active_world_id.clone()
            },
            name,
            created_ms: now_ms(),
            pose: self.scene.camera.clone(),
        };
        bm.pose.sanitize();
        self.project.bookmarks.push(bm);
        if self.project.bookmarks.len() > 512 {
            self.project.bookmarks.remove(0);
        }
        self.bookmark_name.clear();
        self.project_dirty = true;
        self.save_project_now();
        self.toast("Position bookmarked.");
    }

    pub(crate) fn goto_bookmark(&mut self, index: usize, ctx: &egui::Context) {
        let Some(bm) = self.project.bookmarks.get(index).cloned() else {
            return;
        };
        let mut pose = bm.pose.clone();
        pose.sanitize();
        if bm.world_id != self.active_world_id {
            if self.find_world(&bm.world_id).is_some() {
                self.load_world(&bm.world_id);
            } else if bm.world_id.starts_with("2d-") {
                if let Some(src) = self
                    .two_d_scenes
                    .iter()
                    .find(|s| format!("2d-{}", s.id) == bm.world_id)
                    .cloned()
                {
                    let idx = self
                        .two_d_scenes
                        .iter()
                        .position(|s| s.id == src.id)
                        .unwrap_or(0);
                    self.preview_2d_scene(idx);
                }
            } else {
                self.toast(
                    "That bookmark's world no longer exists; restored the camera in this scene.",
                );
            }
        }
        if self.recording.is_some() {
            self.finish_recording(false, ctx, false);
        }
        self.set_pointer_lock(ctx, false);
        self.mode = NavMode::FreeFlight;
        self.ambient_active = false;
        self.ambient_base = None;
        self.ui_hidden = false;
        if self.is_2d() {
            self.scene.camera = pose;
        } else {
            self.scene.camera = pose;
            self.velocity = Vec3::ZERO;
            self.roll_vel = 0.0;
            self.precision.reset(&self.scene.camera);
            self.orbit = OrbitState::from_pose(&self.scene.camera, self.orbit_target_default());
        }
        self.timeline.playing = false;
        self.timeline.scene_base.camera = self.scene.camera.clone();
        self.toast(format!("Returned to bookmark '{}'.", bm.name));
    }

    pub(crate) fn delete_bookmark(&mut self, index: usize) {
        if index < self.project.bookmarks.len() {
            self.project.bookmarks.remove(index);
            self.project_dirty = true;
            self.save_project_now();
        }
    }

    pub(crate) fn mark_safe_position(&mut self) {
        self.precision.mark_safe(&self.scene.camera);
        self.precision.warning = None;
        self.precision.limit_hits = 0;
        self.toast("Safe position updated. Press the safe-return key to come back here.");
    }

    pub(crate) fn reset_2d_view(&mut self) {
        let Some(src) = self
            .two_d_scenes
            .iter()
            .find(|s| s.formula == self.scene.formula)
        else {
            self.scene.fractal.zoom_2d = 0.0;
            return;
        };
        self.scene.camera = src.camera.clone();
        self.scene.fractal.zoom_2d = src.fractal.zoom_2d;
        self.scene.validate();
        self.precision.warning = None;
        self.toast(format!("Reset the {} view.", src.name));
    }

    pub(crate) fn safe_return(&mut self, ctx: &egui::Context) {
        if self.is_2d() {
            self.reset_2d_view();
            return;
        }
        if self.ambient_active {
            self.ambient_time = 0.0;
            self.toast("Ambient drift restarted from the world camera.");
            return;
        }
        if self.recording.is_some() {
            self.finish_recording(false, ctx, false);
        }
        let pose = self
            .precision
            .last_safe_pose
            .clone()
            .or_else(|| {
                self.find_world(&self.active_world_id)
                    .map(|w| w.scene.camera)
            })
            .unwrap_or_else(|| self.world_start_scene.camera.clone());
        let mut pose = pose;
        pose.sanitize();
        if self.mode == NavMode::Cinematic && self.timeline.keys.len() >= 2 {
            self.timeline.playing = false;
        }
        if self.mode == NavMode::Guided {
            self.guided_playing = false;
        }
        self.mode = NavMode::FreeFlight;
        self.scene.camera = pose;
        self.velocity = Vec3::ZERO;
        self.roll_vel = 0.0;
        self.precision.reset(&self.scene.camera);
        self.precision.warning = None;
        self.orbit = OrbitState::from_pose(&self.scene.camera, self.orbit_target_default());
        self.timeline.scene_base.camera = self.scene.camera.clone();
        self.toast("Returned to the last safe position.");
    }

    pub(crate) fn reset_camera_to_world_start(&mut self) {
        if self.is_2d() {
            self.reset_2d_view();
            return;
        }
        let start = self
            .find_world(&self.active_world_id)
            .map(|w| w.scene.camera)
            .or_else(|| self.timeline.keys.first().map(|k| k.to_pose()))
            .unwrap_or_else(|| self.world_start_scene.camera.clone());
        self.scene.camera = start;
        self.velocity = Vec3::ZERO;
        self.roll_vel = 0.0;
        self.precision.reset(&self.scene.camera);
        self.orbit = OrbitState::from_pose(&self.scene.camera, self.orbit_target_default());
        self.timeline.scene_base.camera = self.scene.camera.clone();
        self.toast("Camera reset to the world's starting view.");
    }

    pub(crate) fn reset_world(&mut self) {
        if self.find_world(&self.active_world_id).is_some() {
            let id = self.active_world_id.clone();
            self.load_world(&id);
            self.toast("World reset to its curated preset.");
            return;
        }
        self.record_before_action();
        self.scene = self.world_start_scene.clone();
        self.base_iterations = self.world_start_iterations;
        self.precision.reset(&self.scene.camera);
        self.orbit = OrbitState::from_pose(&self.scene.camera, self.orbit_target_default());
        self.velocity = Vec3::ZERO;
        self.roll_vel = 0.0;
        self.mode = NavMode::FreeFlight;
        self.timeline = self.timeline_for_scene(&self.scene);
        self.guided_keys = self.timeline.keys.clone();
        self.guided_duration = self.timeline.duration.max(1.0);
        self.guided_name = self.timeline.name.clone();
        self.after_action();
        self.toast("Restored the starting scene.");
    }

    // ------------------------------------------------------------------
    // Scene JSON import/export
    // ------------------------------------------------------------------
    pub(crate) fn import_scene_dialog(&mut self) {
        let picked = rfd::FileDialog::new()
            .add_filter("Fractal Odyssey scene", &["json"])
            .pick_file();
        let Some(path) = picked else { return };
        match storage::load_scene_document(&path) {
            Ok(doc) => {
                let mut imported = doc.scene;
                self.record_before_action();
                let was_2d = imported.formula.is_2d();
                let base = imported.fractal.iterations.max(2);
                imported.palette_offset = 0.0;
                if imported.id.trim().is_empty() || imported.id == "scene" {
                    imported.id = format!(
                        "imported-{}",
                        short_hash(&format!("{}-{}", imported.name, now_ms()))
                    );
                }
                self.scene = imported;
                self.base_iterations = base;
                worlds::apply_quality(&mut self.scene, self.settings.quality, self.base_iterations);
                self.scene.validate();
                self.active_world_id = self.scene.id.clone();
                self.mode = NavMode::FreeFlight;
                self.velocity = Vec3::ZERO;
                self.roll_vel = 0.0;
                self.precision.reset(&self.scene.camera);
                self.timeline = TimelineState::empty(&self.scene);
                if !was_2d {
                    self.timeline = self.timeline_for_scene(&self.scene);
                }
                self.guided_keys = self.timeline.keys.clone();
                self.guided_duration = self.timeline.duration.max(1.0);
                self.guided_name = self.timeline.name.clone();
                self.preset_morph = doc.preset_morph;
                self.custom_formula = doc.custom_formula;
                self.after_action();
                self.toast(format!("Imported scene '{}'.", self.scene.name));
            }
            Err(e) => self.toast(format!("Import failed: {e}")),
        }
    }

    pub(crate) fn export_scene_dialog(&mut self) {
        let default_name = format!("{}.json", self.scene.id.replace('/', "-"));
        let picked = rfd::FileDialog::new()
            .add_filter("Fractal Odyssey scene", &["json"])
            .set_file_name(&default_name)
            .save_file();
        let Some(path) = picked else { return };
        let mut exported = self.scene.clone();
        exported.palette_offset = 0.0;
        let mut doc = crate::state::document::SceneDocument::from_scene(exported);
        doc.preset_morph = self.preset_morph.clone();
        doc.custom_formula = self.custom_formula.clone();
        match storage::save_scene_document(&path, &doc) {
            Ok(()) => self.toast(format!("Scene exported to {}", path.display())),
            Err(e) => self.toast(format!("Export failed: {e}")),
        }
    }
}
