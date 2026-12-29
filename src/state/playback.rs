//! Playback and camera control: navigation modes, flight input, global keys,
//! timeline editing and the journey recorder.

use crate::app::*;
use crate::fractal;
use crate::model::*;
use crate::navigation::{self, NavMode, OrbitState};
use crate::worlds;
use eframe::egui;
use glam::{Vec2, Vec3};
use std::time::Instant;

pub(crate) fn egui_key(name: &str) -> Option<egui::Key> {
    let n = name.trim();
    if n.is_empty() {
        return None;
    }
    match n.to_ascii_lowercase().as_str() {
        "space" => Some(egui::Key::Space),
        "tab" => Some(egui::Key::Tab),
        "enter" | "return" => Some(egui::Key::Enter),
        "up" => Some(egui::Key::ArrowUp),
        "down" => Some(egui::Key::ArrowDown),
        "left" => Some(egui::Key::ArrowLeft),
        "right" => Some(egui::Key::ArrowRight),
        "backspace" => Some(egui::Key::Backspace),
        other => {
            let up = other.to_ascii_uppercase();
            match up.as_str() {
                "A" => Some(egui::Key::A),
                "B" => Some(egui::Key::B),
                "C" => Some(egui::Key::C),
                "D" => Some(egui::Key::D),
                "E" => Some(egui::Key::E),
                "F" => Some(egui::Key::F),
                "G" => Some(egui::Key::G),
                "H" => Some(egui::Key::H),
                "I" => Some(egui::Key::I),
                "J" => Some(egui::Key::J),
                "K" => Some(egui::Key::K),
                "L" => Some(egui::Key::L),
                "M" => Some(egui::Key::M),
                "N" => Some(egui::Key::N),
                "O" => Some(egui::Key::O),
                "P" => Some(egui::Key::P),
                "Q" => Some(egui::Key::Q),
                "R" => Some(egui::Key::R),
                "S" => Some(egui::Key::S),
                "T" => Some(egui::Key::T),
                "U" => Some(egui::Key::U),
                "V" => Some(egui::Key::V),
                "W" => Some(egui::Key::W),
                "X" => Some(egui::Key::X),
                "Y" => Some(egui::Key::Y),
                "Z" => Some(egui::Key::Z),
                "0" => Some(egui::Key::Num0),
                "1" => Some(egui::Key::Num1),
                "2" => Some(egui::Key::Num2),
                "3" => Some(egui::Key::Num3),
                "4" => Some(egui::Key::Num4),
                "5" => Some(egui::Key::Num5),
                "6" => Some(egui::Key::Num6),
                "7" => Some(egui::Key::Num7),
                "8" => Some(egui::Key::Num8),
                "9" => Some(egui::Key::Num9),
                _ => None,
            }
        }
    }
}

pub(crate) fn binding_down(input: &egui::InputState, binding: &str) -> bool {
    match binding.trim().to_ascii_lowercase().as_str() {
        "ctrl" | "control" => input.modifiers.ctrl,
        "shift" => input.modifiers.shift,
        _ => egui_key(binding)
            .map(|k| input.key_down(k))
            .unwrap_or(false),
    }
}

pub(crate) fn binding_pressed(input: &egui::InputState, binding: &str) -> bool {
    match binding.trim().to_ascii_lowercase().as_str() {
        "ctrl" | "control" => input.modifiers.ctrl,
        "shift" => input.modifiers.shift,
        _ => egui_key(binding)
            .map(|k| input.key_pressed(k))
            .unwrap_or(false),
    }
}

struct FlightIn {
    fwd: f32,
    right: f32,
    up: f32,
    roll: f32,
    boost: bool,
    moved: bool,
}

impl FractalOdysseyApp {
    pub(crate) fn input_enabled(&self) -> bool {
        self.modal == Modal::None && !self.typing_last_frame && !self.ambient_active
    }

    fn flight_input(&self, ctx: &egui::Context) -> FlightIn {
        if !self.input_enabled() {
            return FlightIn {
                fwd: 0.0,
                right: 0.0,
                up: 0.0,
                roll: 0.0,
                boost: false,
                moved: false,
            };
        }
        let b = &self.settings.bindings;
        ctx.input(|i| {
            let axis = |pos: &str, neg: &str| -> f32 {
                (binding_down(i, pos) as i8 - binding_down(i, neg) as i8) as f32
            };
            let fwd = axis(&b.forward, &b.back);
            let right = axis(&b.right, &b.left);
            let up = axis(&b.up, &b.down);
            let roll = axis(&b.roll_right, &b.roll_left);
            FlightIn {
                fwd,
                right,
                up,
                roll,
                boost: binding_down(i, &b.boost),
                moved: fwd != 0.0 || right != 0.0 || up != 0.0,
            }
        })
    }

    /// In Guided Exploration, Space and Ctrl are play/pause and speed keys, not
    /// manual takeover. Only directional flight and roll keys take over.
    fn guided_takeover_requested(&self, ctx: &egui::Context) -> bool {
        let b = &self.settings.bindings;
        ctx.input(|i| {
            binding_down(i, &b.forward)
                || binding_down(i, &b.back)
                || binding_down(i, &b.left)
                || binding_down(i, &b.right)
                || binding_down(i, &b.roll_left)
                || binding_down(i, &b.roll_right)
        })
    }

    pub(crate) fn apply_look_delta(&mut self, dx: f32, dy: f32) {
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        let s = self.settings.mouse_sensitivity
            * if self.settings.reduced_motion {
                0.6
            } else {
                1.0
            };
        let k = 0.085 * s;
        let inv = if self.settings.invert_y { -1.0 } else { 1.0 };
        let p = &mut self.scene.camera;
        p.yaw_deg = wrap_deg(p.yaw_deg + dx * k, p.yaw_deg);
        p.pitch_deg = (p.pitch_deg - dy * k * inv).clamp(-89.0, 89.0);
    }

    // ------------------------------------------------------------------
    // Mode switching
    // ------------------------------------------------------------------
    pub(crate) fn enter_mode(&mut self, ctx: &egui::Context, new_mode: NavMode) {
        if self.is_2d() {
            self.mode = NavMode::FreeFlight;
            return;
        }
        if self.ambient_active {
            self.toggle_ambient(ctx);
        }
        if self.recording.is_some() && new_mode != NavMode::FreeFlight {
            self.finish_recording(false, ctx, false);
        }
        let old = self.mode;
        match new_mode {
            NavMode::FreeFlight | NavMode::PrecisionDive => {
                if old == NavMode::Cinematic
                    && self.timeline.keys.len() >= 2
                    && !self.timeline.manual_edit
                {
                    if let Some(eval) = evaluate_keys(&self.timeline.keys, self.timeline.time) {
                        Self::deapply_eval(&mut self.scene, &eval);
                    }
                    self.timeline.playing = false;
                    self.timeline.scene_base = self.scene.clone();
                }
                if old == NavMode::Guided && !self.guided_keys.is_empty() {
                    if let Some(eval) = evaluate_keys(&self.guided_keys, self.guided_time) {
                        Self::deapply_eval(&mut self.scene, &eval);
                    }
                    self.guided_playing = false;
                }
                if old == NavMode::Orbit {
                    // Keep the current orbit camera pose when leaving orbit.
                    self.scene.camera.sanitize();
                }
                self.mode = new_mode;
                self.velocity = Vec3::ZERO;
                self.roll_vel = 0.0;
                if new_mode == NavMode::PrecisionDive {
                    let d = fractal::local_distance(
                        &self.scene,
                        Vec3::from_array(self.scene.camera.position),
                    );
                    self.precision.reset(&self.scene.camera);
                    self.precision.near_surface = d.max(0.0);
                    self.toast("Precision Dive: speed now scales with the local distance. Press R to return to safety.");
                }
                self.timeline.scene_base = self.scene.clone();
            }
            NavMode::Orbit => {
                if old == NavMode::Cinematic
                    && self.timeline.keys.len() >= 2
                    && !self.timeline.manual_edit
                {
                    if let Some(eval) = evaluate_keys(&self.timeline.keys, self.timeline.time) {
                        Self::deapply_eval(&mut self.scene, &eval);
                    }
                }
                if old == NavMode::Guided && !self.guided_keys.is_empty() {
                    if let Some(eval) = evaluate_keys(&self.guided_keys, self.guided_time) {
                        Self::deapply_eval(&mut self.scene, &eval);
                    }
                }
                self.timeline.playing = false;
                self.guided_playing = false;
                let aspect =
                    (self.viewport_px[0] as f32 / self.viewport_px[1].max(1) as f32).max(0.2);
                let target = navigation::trace_feature(
                    &self.scene.camera,
                    Vec2::new(0.5, 0.5),
                    aspect,
                    &self.scene,
                )
                .unwrap_or_else(|| self.orbit_target_default());
                self.orbit = OrbitState::from_pose(&self.scene.camera, target);
                self.velocity = Vec3::ZERO;
                self.roll_vel = 0.0;
                self.mode = NavMode::Orbit;
                self.timeline.scene_base = self.scene.clone();
                self.set_pointer_lock(ctx, false);
                self.toast("Orbit: left-drag to circle, right-drag to pan, wheel to zoom, double-click to pick a new target.");
            }
            NavMode::Guided => {
                if old == NavMode::Cinematic
                    && self.timeline.keys.len() >= 2
                    && !self.timeline.manual_edit
                {
                    if let Some(eval) = evaluate_keys(&self.timeline.keys, self.timeline.time) {
                        Self::deapply_eval(&mut self.scene, &eval);
                    }
                }
                self.timeline.playing = false;
                let mut keys = self.guided_keys_for_active();
                if keys.len() < 2 {
                    keys = worlds::auto_guided_path(&self.scene);
                }
                if keys.len() < 2 {
                    self.toast("This scene has no guided path. Use a 3D world to explore with Guided Exploration.");
                    return;
                }
                self.guided_keys = keys;
                self.guided_duration = self
                    .guided_keys
                    .last()
                    .map(|k| k.t)
                    .unwrap_or(26.0)
                    .max(1.0);
                self.guided_loop = self
                    .find_world(&self.active_world_id)
                    .map(|w| w.guided_loop)
                    .unwrap_or(true);
                self.guided_base = self.scene.clone();
                self.guided_time = 0.0;
                self.guided_speed = 1.0;
                self.guided_playing = true;
                self.guided_name = self
                    .find_world(&self.active_world_id)
                    .map(|w| w.name)
                    .unwrap_or_else(|| self.scene.name.clone());
                self.mode = NavMode::Guided;
                self.velocity = Vec3::ZERO;
                self.roll_vel = 0.0;
                self.set_pointer_lock(ctx, false);
                self.toast("Guided Exploration: pause, rewind or change speed in the bar below. Any movement key takes over.");
            }
            NavMode::Cinematic => {
                if old == NavMode::Guided && !self.guided_keys.is_empty() {
                    if let Some(eval) = evaluate_keys(&self.guided_keys, self.guided_time) {
                        Self::deapply_eval(&mut self.scene, &eval);
                    }
                }
                self.guided_playing = false;
                if self.timeline.keys.is_empty() {
                    let tl = self.timeline_for_scene(&self.scene);
                    if !tl.keys.is_empty() {
                        self.timeline = tl;
                    }
                }
                self.timeline.scene_base = self.scene.clone();
                self.timeline.time = 0.0;
                self.timeline.playing = false;
                self.timeline.manual_edit = false;
                self.timeline.selected = None;
                self.mode = NavMode::Cinematic;
                self.velocity = Vec3::ZERO;
                self.roll_vel = 0.0;
                self.set_pointer_lock(ctx, false);
                self.toast("Cinematic Flight: press Space to play. Use Record Flight to capture a manual flight.");
            }
        }
    }

    // ------------------------------------------------------------------
    // Timeline editing actions
    // ------------------------------------------------------------------
    pub(crate) fn timeline_reset_world_path(&mut self) {
        let mut keys = self.guided_keys_for_active();
        if keys.len() < 2 {
            keys = worlds::auto_guided_path(&self.scene);
        }
        self.timeline.keys = keys;
        self.timeline.duration = self
            .timeline
            .keys
            .last()
            .map(|k| k.t)
            .unwrap_or(26.0)
            .max(1.0);
        self.timeline.time = 0.0;
        self.timeline.playing = false;
        self.timeline.manual_edit = false;
        self.timeline.selected = None;
        self.timeline.journey_id = None;
        self.timeline.name = format!("{} — guided path", self.active_world_name());
        self.timeline.scene_base = self.scene.clone();
        self.toast("Timeline reloaded with the guided path.");
    }

    pub(crate) fn timeline_play_pause(&mut self) {
        if self.timeline.keys.len() < 2 {
            self.toast("No keyframes yet. Use Record Flight or reload the guided path.");
            return;
        }
        if self.timeline.manual_edit {
            self.timeline.manual_edit = false;
        }
        self.timeline.playing = !self.timeline.playing;
        if self.timeline.playing && self.timeline.time >= self.timeline.effective_duration() - 0.02
        {
            self.timeline.time = 0.0;
        }
    }

    pub(crate) fn timeline_capture_key(&mut self) {
        let t = self.timeline.time.clamp(0.0, 600.0);
        let existing = self
            .timeline
            .keys
            .iter()
            .position(|k| (k.t - t).abs() < 0.02);
        let mut key = CameraKey::from_pose(t, &self.scene.camera);
        key.easing = Easing::Smooth;
        if let Some(i) = existing {
            // Preserve animated channel deltas when only the camera is re-keyed.
            let old = self.timeline.keys[i].clone();
            key.power_delta = old.power_delta;
            key.fold_delta = old.fold_delta;
            key.scale_delta = old.scale_delta;
            key.fog_delta = old.fog_delta;
            key.exposure_delta = old.exposure_delta;
            key.palette_delta = old.palette_delta;
            key.light_azimuth_delta = old.light_azimuth_delta;
            key.easing = old.easing;
            self.timeline.keys[i] = key;
            self.timeline.selected = Some(i);
            self.toast(format!(
                "Updated keyframe at {:.2}s from the current camera.",
                t
            ));
        } else {
            self.timeline.keys.push(key);
            self.timeline
                .keys
                .sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
            let idx = self
                .timeline
                .keys
                .iter()
                .position(|k| (k.t - t).abs() < 1e-4)
                .unwrap_or(0);
            self.timeline.selected = Some(idx);
            self.timeline.duration = self.timeline.duration.max(t).max(0.1);
            self.toast(format!("Keyframe added at {:.2}s.", t));
        }
        self.timeline.time = t;
        self.timeline_dirty();
    }

    pub(crate) fn timeline_delete_key(&mut self) {
        let Some(i) = self.timeline.selected else {
            self.toast("Select a keyframe first.");
            return;
        };
        if i >= self.timeline.keys.len() {
            self.timeline.selected = None;
            return;
        }
        if self.timeline.keys.len() <= 2 {
            self.toast("A journey needs at least two keyframes. Record a flight or reload the guided path instead.");
            return;
        }
        self.timeline.keys.remove(i);
        self.timeline.selected = Some(i.min(self.timeline.keys.len() - 1));
        self.timeline_dirty();
        self.toast("Keyframe deleted.");
    }

    pub(crate) fn timeline_update_selected_camera(&mut self) {
        let Some(i) = self.timeline.selected else {
            self.toast("Select a keyframe first.");
            return;
        };
        if let Some(k) = self.timeline.keys.get_mut(i) {
            let p = &self.scene.camera;
            k.position = p.position;
            k.yaw_deg = p.yaw_deg;
            k.pitch_deg = p.pitch_deg;
            k.roll_deg = p.roll_deg;
            k.fov_deg = p.fov_deg;
            k.focus_distance = p.focus_distance;
            k.sanitize();
            self.timeline_dirty();
            self.toast("Keyframe camera replaced with the current camera.");
        }
    }

    pub(crate) fn timeline_dirty(&mut self) {
        self.timeline
            .keys
            .sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
        self.timeline.duration = self.timeline.effective_duration();
        self.timeline.playing = false;
        self.project_dirty = true;
    }

    pub(crate) fn save_timeline_as_journey(&mut self) {
        if self.timeline.keys.len() < 2 {
            self.toast("Nothing to save yet: the timeline has fewer than two keyframes.");
            return;
        }
        let name = if self.timeline_journey_name.trim().is_empty() {
            if self.timeline.name.trim().is_empty() {
                format!("Journey {}", self.project.journeys.len() + 1)
            } else {
                self.timeline.name.clone()
            }
        } else {
            self.timeline_journey_name.trim().chars().take(80).collect()
        };
        let duration = self.timeline.effective_duration();
        let mut base = self.timeline.scene_base.clone();
        base.palette_offset = 0.0;
        let mut j = Journey {
            id: format!(
                "journey-{}",
                short_hash(&format!("{}-{}-{}", name, duration, now_ms()))
            ),
            name: name.clone(),
            created_ms: now_ms(),
            duration,
            scene: base,
            keys: self.timeline.keys.clone(),
            looped: self.timeline.looped,
        };
        j.validate();
        self.project.journeys.push(j.clone());
        if self.project.journeys.len() > 256 {
            self.project.journeys.remove(0);
        }
        self.timeline.name = name.clone();
        self.timeline.journey_id = Some(j.id);
        self.timeline_journey_name.clear();
        self.project_dirty = true;
        self.save_project_now();
        self.toast(format!(
            "Saved journey '{}' ({} keyframes).",
            name,
            j.keys.len()
        ));
    }

    pub(crate) fn load_journey(&mut self, index: usize) {
        let Some(j) = self.project.journeys.get(index).cloned() else {
            return;
        };
        if self.recording.is_some() {
            self.recording = None;
        }
        self.record_before_action();
        self.ambient_active = false;
        self.ambient_base = None;
        self.ui_hidden = false;
        self.scene = j.scene.clone();
        self.base_iterations = self.scene.fractal.iterations.max(2);
        self.scene.validate();
        self.active_world_id = self.scene.id.clone();
        self.mode = NavMode::Cinematic;
        self.timeline.keys = j.keys.clone();
        self.timeline.scene_base = j.scene.clone();
        self.timeline.duration = j.duration.max(1.0);
        self.timeline.time = 0.0;
        self.timeline.looped = j.looped;
        self.timeline.speed = 1.0;
        self.timeline.selected = None;
        self.timeline.manual_edit = false;
        self.timeline.playing = true;
        self.timeline.name = j.name.clone();
        self.timeline.journey_id = Some(j.id.clone());
        self.velocity = Vec3::ZERO;
        self.roll_vel = 0.0;
        self.precision.reset(&self.scene.camera);
        self.modal = Modal::None;
        self.last_content = self.content_view();
        self.edit_dirty_since = None;
        self.project_dirty = true;
        self.toast(format!("Replaying journey '{}'.", j.name));
    }

    pub(crate) fn toggle_journey_loop(&mut self, index: usize) {
        if let Some(j) = self.project.journeys.get_mut(index) {
            j.looped = !j.looped;
            if self.timeline.journey_id.as_deref() == Some(j.id.as_str()) {
                self.timeline.looped = j.looped;
            }
            self.project_dirty = true;
            self.save_project_now();
        }
    }

    pub(crate) fn delete_journey(&mut self, index: usize) {
        if index < self.project.journeys.len() {
            let id = self.project.journeys[index].id.clone();
            self.project.journeys.remove(index);
            if self.timeline.journey_id.as_deref() == Some(id.as_str()) {
                self.timeline.journey_id = None;
            }
            self.project_dirty = true;
            self.save_project_now();
            self.toast("Journey deleted.");
        }
    }

    // ------------------------------------------------------------------
    // Journey recorder
    // ------------------------------------------------------------------
    pub(crate) fn start_recording(&mut self, ctx: &egui::Context) {
        if self.is_2d() {
            self.toast("Flight recording needs a 3D world. Pick a 3D world first.");
            return;
        }
        if self.recording.is_some() {
            return;
        }
        if self.ambient_active {
            self.toggle_ambient(ctx);
        }
        // Leave guided/cinematic playback and start from the current view.
        if self.mode != NavMode::FreeFlight && self.mode != NavMode::PrecisionDive {
            self.enter_mode(ctx, NavMode::FreeFlight);
        }
        if self.mode != NavMode::FreeFlight {
            self.mode = NavMode::FreeFlight;
        }
        let base_iter = self.base_iterations;
        let base_scene = self.scene.clone();
        let mut first = CameraKey::from_pose(0.0, &base_scene.camera);
        first.easing = Easing::Linear;
        let name = format!("{} — recorded flight", self.active_world_name());
        self.recording = Some(RecordingState {
            started: Instant::now(),
            base_scene,
            base_iterations: base_iter,
            keys: vec![first],
            last_t: -1.0,
            name: name.clone(),
        });
        self.timeline.name = name;
        self.timeline_journey_name.clear();
        self.modal = Modal::None;
        self.set_pointer_lock(ctx, false);
        self.hint_until = Instant::now() + std::time::Duration::from_secs(4);
        self.toast("Recording flight. Fly with WASD / mouse look. Press the stop button or Enter to finish.");
    }

    /// Finish the active recording. When `install_on_timeline` is true the
    /// recorded path becomes the working timeline and the app enters Cinematic
    /// mode paused at the first frame. Otherwise the journey is still saved to
    /// the project's Journeys list but the current scene is left alone.
    pub(crate) fn finish_recording(
        &mut self,
        install_on_timeline: bool,
        ctx: &egui::Context,
        switch_mode: bool,
    ) {
        let Some(rec) = self.recording.take() else {
            return;
        };
        let mut keys = rec.keys;
        if keys.len() == 1 {
            let mut k2 = keys[0].clone();
            k2.t = 0.1;
            keys.push(k2);
        }
        let duration = keys.last().map(|k| k.t).unwrap_or(0.1).max(0.1);
        let name = rec.name.clone();
        let mut journey = Journey {
            id: format!(
                "journey-{}",
                short_hash(&format!("{}-{}-{}", name, duration, now_ms()))
            ),
            name: name.clone(),
            created_ms: now_ms(),
            duration,
            scene: rec.base_scene.clone(),
            keys: keys.clone(),
            looped: false,
        };
        journey.validate();
        self.project.journeys.push(journey.clone());
        if self.project.journeys.len() > 256 {
            self.project.journeys.remove(0);
        }
        if install_on_timeline {
            self.timeline.keys = keys.clone();
            self.timeline.scene_base = rec.base_scene.clone();
            self.timeline.duration = duration;
            self.timeline.time = 0.0;
            self.timeline.looped = false;
            self.timeline.speed = 1.0;
            self.timeline.selected = None;
            self.timeline.manual_edit = false;
            self.timeline.playing = false;
            self.timeline.name = name.clone();
            self.timeline.journey_id = Some(journey.id.clone());
            self.base_iterations = rec.base_iterations;
            self.active_world_id = rec.base_scene.id.clone();
            if switch_mode {
                self.mode = NavMode::Cinematic;
                self.velocity = Vec3::ZERO;
                self.roll_vel = 0.0;
                self.modal = Modal::None;
                self.set_pointer_lock(ctx, false);
                if let Some(eval) = evaluate_keys(&self.timeline.keys, 0.0) {
                    let mut s = self.timeline.scene_base.clone();
                    apply_evaluated(&mut s, &eval);
                    self.scene = s;
                }
            }
        }
        self.project_dirty = true;
        self.save_project_now();
        self.toast(format!(
            "Flight recorded: {} keyframes, {:.1}s. Saved to Journeys.",
            keys.len(),
            duration
        ));
    }

    // ------------------------------------------------------------------
    // Per-frame navigation and mode playback
    // ------------------------------------------------------------------
    pub(crate) fn step_navigation(&mut self, ctx: &egui::Context, dt: f32) {
        let pose_before = self.scene.camera.clone();
        let content_before = self.content_view();
        let mut moving = false;

        if self.ambient_active {
            if !self.ambient_paused {
                self.ambient_time += dt;
                if self.settings.ambient_auto_rotate {
                    if let Some(base) = self.ambient_base.clone() {
                        self.scene.camera = navigation::ambient_pose(
                            &base.camera,
                            self.ambient_time,
                            self.settings.ambient_speed.max(0.02),
                            self.settings.reduced_motion,
                        );
                    }
                } else if let Some(base) = self.ambient_base.clone() {
                    self.scene.camera = base.camera;
                }
                moving = true;
            }
        } else if self.is_2d() {
            moving = self.step_2d_keys(ctx, dt);
        } else {
            match self.mode {
                NavMode::FreeFlight => {
                    moving = self.step_free(ctx, dt, false);
                }
                NavMode::PrecisionDive => {
                    moving = self.step_free(ctx, dt, true);
                }
                NavMode::Orbit => {
                    // Orbit interaction is pointer-driven in the viewport; the
                    // OrbitState is always the source of truth for the pose.
                    let base = self.scene.camera.clone();
                    self.scene.camera = self.orbit.pose(&base);
                }
                NavMode::Guided => {
                    // Any flight movement key hands control back to the pilot.
                    // The guided path stays available on its bar to resume.
                    if self.guided_takeover_requested(ctx) {
                        self.enter_mode(ctx, NavMode::FreeFlight);
                        self.toast("Manual takeover: Guided Exploration paused. Choose Guided to resume the path.");
                        moving = self.step_free(ctx, dt, false);
                    } else {
                        if self.guided_playing && !self.guided_keys.is_empty() {
                            self.guided_time += dt
                                * self.guided_speed
                                * if self.settings.reduced_motion {
                                    0.5
                                } else {
                                    1.0
                                };
                            if self.guided_time >= self.guided_duration {
                                if self.guided_loop {
                                    self.guided_time %= self.guided_duration.max(0.1);
                                } else {
                                    self.guided_time = self.guided_duration;
                                    self.guided_playing = false;
                                }
                            }
                            moving = true;
                        }
                        if let Some(eval) = evaluate_keys(&self.guided_keys, self.guided_time) {
                            let mut s = self.guided_base.clone();
                            apply_evaluated(&mut s, &eval);
                            self.scene = s;
                        }
                    }
                }
                NavMode::Cinematic => {
                    if !self.timeline.keys.is_empty() && !self.timeline.manual_edit {
                        if self.timeline.playing {
                            let dur = self.timeline.effective_duration();
                            self.timeline.time += dt
                                * self.timeline.speed
                                * if self.settings.reduced_motion {
                                    0.5
                                } else {
                                    1.0
                                };
                            if self.timeline.time >= dur {
                                if self.timeline.looped {
                                    self.timeline.time %= dur;
                                } else {
                                    self.timeline.time = dur;
                                    self.timeline.playing = false;
                                }
                            }
                            moving = true;
                        }
                        if let Some(eval) = evaluate_keys(&self.timeline.keys, self.timeline.time) {
                            let mut s = self.timeline.scene_base.clone();
                            apply_evaluated(&mut s, &eval);
                            self.scene = s;
                        }
                    } else if self.timeline.manual_edit {
                        moving = self.step_free(ctx, dt, false);
                        let mut base = self.scene.clone();
                        base.camera = self.timeline.scene_base.camera.clone();
                        self.timeline.scene_base = base;
                    }
                }
            }
        }

        // Flight recording samples at 20 Hz while the user is in manual flight.
        if self.recording.is_some() && !self.is_2d() && self.modal == Modal::None {
            let formula_changed = self
                .recording
                .as_ref()
                .map(|r| r.base_scene.formula != self.scene.formula)
                .unwrap_or(false);
            if formula_changed {
                self.finish_recording(false, ctx, false);
                self.timeline = self.timeline_for_scene(&self.scene);
                self.guided_keys = self.timeline.keys.clone();
                self.guided_duration = self.timeline.duration.max(1.0);
                self.toast("Formula changed. The flight was stopped; the partial journey is saved in Journeys.");
            } else {
                let now = Instant::now();
                let Some(rec) = self.recording.as_mut() else {
                    return;
                };
                let t = now.duration_since(rec.started).as_secs_f32();
                if t - rec.last_t >= 0.05 && rec.keys.len() < 20_000 {
                    let base = &rec.base_scene;
                    let mut k = CameraKey::from_pose(t, &self.scene.camera);
                    k.power_delta = self.scene.fractal.power - base.fractal.power;
                    k.fold_delta = self.scene.fractal.fold - base.fractal.fold;
                    k.scale_delta = if base.fractal.scale.abs() > 1e-4 {
                        self.scene.fractal.scale / base.fractal.scale - 1.0
                    } else {
                        0.0
                    };
                    k.fog_delta = if base.lighting.fog_density.abs() > 1e-4 {
                        self.scene.lighting.fog_density / base.lighting.fog_density - 1.0
                    } else {
                        0.0
                    };
                    k.exposure_delta = self.scene.lighting.exposure - base.lighting.exposure;
                    k.palette_delta = 0.0;
                    k.light_azimuth_delta = wrap_deg(
                        self.scene.lighting.key_azimuth - base.lighting.key_azimuth,
                        0.0,
                    );
                    k.easing = Easing::Linear;
                    k.sanitize();
                    rec.keys.push(k);
                    rec.last_t = t;
                }
            }
        }

        // Animation clock (auto-animated worlds, exports).
        self.anim_time += dt
            * if self.settings.reduced_motion {
                0.4
            } else {
                1.0
            };

        // 2D deep-zoom precision warning.
        if self.is_2d() {
            if self.scene.fractal.zoom_2d > 11.0 {
                self.precision.warning = Some(
                    "Deep zoom is nearing the float32 precision limit. Press R to reset the 2D view.".into(),
                );
            } else if self
                .precision
                .warning
                .as_deref()
                .map(|w| w.contains("float32"))
                .unwrap_or(false)
            {
                self.precision.warning = None;
            }
        }

        let camera_moved = self.scene.camera != pose_before;
        let content_changed = self.content_view() != content_before;
        let anim_live = self.scene.animation.auto_animate && !self.is_2d();
        self.moving_now = moving || camera_moved || anim_live || content_changed;

        // Dynamic resolution: adapt the live scale to measured frame time while moving.
        let now = Instant::now();
        if self.moving_now
            && now.duration_since(self.adapt_checked) > std::time::Duration::from_millis(600)
        {
            self.adapt_checked = now;
            if self.frame_ms_smooth > 34.0 {
                self.adapt_scale = (self.adapt_scale - 0.07).max(0.55);
            } else if self.frame_ms_smooth < 21.0 {
                self.adapt_scale = (self.adapt_scale + 0.035).min(1.0);
            }
        }
        if !self.moving_now {
            self.adapt_scale = (self.adapt_scale + 0.05).min(1.0);
        }
    }

    fn step_2d_keys(&mut self, ctx: &egui::Context, dt: f32) -> bool {
        let inp = self.flight_input(ctx);
        let fast = if inp.boost { 2.5 } else { 1.0 } * self.settings.base_speed / 1.2;
        let span = 3.2 / (self.scene.fractal.zoom_2d.clamp(-2.0, 32.0).exp2());
        let mut changed = false;
        let dx = inp.right * span * 0.65 * fast * dt;
        let dy = inp.fwd * span * 0.65 * fast * dt;
        if dx != 0.0 || dy != 0.0 {
            self.scene.camera.pan_2d(dx, dy);
            self.scene.camera.position[0] = self.scene.camera.position[0].clamp(-8.0, 8.0);
            self.scene.camera.position[1] = self.scene.camera.position[1].clamp(-8.0, 8.0);
            changed = true;
        }
        let zoom_axis = inp.up;
        if zoom_axis != 0.0 {
            self.scene.fractal.zoom_2d =
                (self.scene.fractal.zoom_2d + zoom_axis * 1.8 * fast * dt).clamp(-2.0, 32.0);
            changed = true;
        }
        let _ = self
            .precision
            .update(&self.scene.camera, 1.0, self.settings.base_speed);
        changed
    }

    fn step_free(&mut self, ctx: &egui::Context, dt: f32, dive: bool) -> bool {
        let inp = self.flight_input(ctx);
        let _ = ctx;
        let mut pose = self.scene.camera.clone();
        if !self.input_enabled() && !(self.modal == Modal::None) {
            return false;
        }
        let (eye, right, _up, fwd, _) = navigation::camera_basis(&pose);
        let mut speed = self.settings.base_speed
            * if inp.boost {
                self.settings.boost_multiplier
            } else {
                1.0
            };
        if self.settings.reduced_motion {
            speed *= 0.55;
        }
        if dive {
            let d = fractal::local_distance(&self.scene, eye);
            let scale = self.precision.update(&pose, d, self.settings.base_speed);
            speed *= scale.max(0.0004);
        }
        let dir = (fwd * inp.fwd + right * inp.right + Vec3::Y * inp.up).normalize_or_zero();
        let target_vel = dir * speed;
        let tau = 0.035 + self.settings.inertia.clamp(0.0, 0.95) * 0.55;
        let k = 1.0 - (-dt.max(0.001) / tau.max(0.01)).exp();
        self.velocity += (target_vel - self.velocity) * k;
        if self.velocity.length_squared() < 1.0e-6 && dir.length_squared() == 0.0 {
            self.velocity = Vec3::ZERO;
        }
        let roll_target = inp.roll
            * 68.0
            * if self.settings.reduced_motion {
                0.4
            } else {
                1.0
            };
        self.roll_vel += (roll_target - self.roll_vel) * k;
        pose.roll_deg = wrap_deg(pose.roll_deg + self.roll_vel * dt, pose.roll_deg);

        let mut moved = false;
        if self.velocity.length_squared() > 1.0e-8 {
            let mut next = eye + self.velocity * dt;
            let mut blocked = false;
            if !self.settings.ghost_flight && self.settings.collision_avoidance {
                let cur_d = fractal::local_distance(&self.scene, eye);
                let nxt_d = fractal::local_distance(&self.scene, next);
                let threshold = 0.032;
                if nxt_d < threshold && nxt_d < cur_d {
                    // Try a small slide along each axis separately before stopping.
                    let mut slid = None;
                    for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                        let side = axis * self.velocity[axis_index(axis)] * dt;
                        if side.length_squared() < 1.0e-10 {
                            continue;
                        }
                        let cand = eye + side;
                        let d = fractal::local_distance(&self.scene, cand);
                        if d >= cur_d.min(threshold * 0.85) && d > 1.0e-4 {
                            slid = Some(cand);
                            break;
                        }
                    }
                    if let Some(cand) = slid {
                        next = cand;
                    } else {
                        blocked = true;
                        self.velocity = Vec3::ZERO;
                        next = eye;
                        if self.last_blocked_toast.elapsed().as_secs_f32() > 6.0 {
                            self.last_blocked_toast = Instant::now();
                            self.toast("Collision avoidance stopped the camera. Press G for ghost flight, or R to return to safety.");
                        }
                    }
                }
            }
            if next.distance(eye) > 1.0e-7 {
                moved = true;
            }
            pose.position = [next.x, next.y, next.z];
            if blocked && moved {
                moved = false;
            }
        }
        if !pose.position.iter().all(|v| v.is_finite()) {
            pose.position = self
                .precision
                .last_safe_pose
                .as_ref()
                .map(|p| p.position)
                .unwrap_or([0.0, 0.4, 4.2]);
            self.velocity = Vec3::ZERO;
            self.precision.warning =
                Some("Camera position became invalid. Press R to return to safety.".into());
        }
        pose.sanitize();
        self.scene.camera = pose;
        moved || self.velocity.length_squared() > 1.0e-5 || inp.moved || inp.roll != 0.0
    }

    // ------------------------------------------------------------------
    // Global keys
    // ------------------------------------------------------------------
    pub(crate) fn handle_global_keys(&mut self, ctx: &egui::Context) {
        // A confined pointer grab survives focus changes on X11. Release it
        // when the window loses focus so the mouse is never trapped.
        if self.pointer_locked && ctx.input(|i| i.viewport().focused == Some(false)) {
            self.set_pointer_lock(ctx, false);
        }
        let (esc, f11, z, y, enter, ctrl, shift) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::F11),
                i.key_pressed(egui::Key::Z),
                i.key_pressed(egui::Key::Y),
                i.key_pressed(egui::Key::Enter),
                i.modifiers.ctrl,
                i.modifiers.shift,
            )
        });
        if self.modal != Modal::None {
            if esc {
                self.close_modal();
            }
            if self.modal == Modal::Tutorial {
                // Allow Enter to advance tutorial pages without text focus.
                if enter && !self.typing_last_frame {
                    if self.tutorial_page >= 3 {
                        self.settings.tutorial_seen = true;
                        self.close_modal();
                    } else {
                        self.tutorial_page += 1;
                    }
                }
            }
            return;
        }
        if esc {
            if self.ambient_active {
                self.toggle_ambient(ctx);
            } else if self.ui_hidden {
                self.ui_hidden = false;
                self.hint_until = Instant::now() + std::time::Duration::from_secs(3);
            } else if self.pointer_locked {
                self.set_pointer_lock(ctx, false);
            } else if self.fullscreen {
                self.toggle_fullscreen(ctx);
            }
            return;
        }
        if f11 {
            self.toggle_fullscreen(ctx);
        }
        if self.typing_last_frame {
            return;
        }
        if self.ambient_active {
            let (space, p_key) =
                ctx.input(|i| (i.key_pressed(egui::Key::Space), i.key_pressed(egui::Key::P)));
            if space {
                self.ambient_paused = !self.ambient_paused;
                self.toast(if self.ambient_paused {
                    "Ambient drift paused."
                } else {
                    "Ambient drift resumed."
                });
            }
            if p_key {
                self.toggle_ambient(ctx);
            }
            // Keep two-key shortcuts alive in Ambient Mode.
            self.handle_command_keys(ctx, ctrl, shift, z, y, enter);
            return;
        }
        if self.recording.is_some() && enter && self.modal == Modal::None {
            self.finish_recording(true, ctx, true);
            return;
        }
        // H, F2, P are fixed interface shortcuts.
        if ctx.input(|i| i.key_pressed(egui::Key::H)) {
            self.ui_hidden = !self.ui_hidden;
            self.hint_until = Instant::now() + std::time::Duration::from_secs(3);
            if self.ui_hidden && self.pointer_locked {
                self.set_pointer_lock(ctx, false);
            }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F2))
            && (self.pointer_locked || self.can_capture_mouse())
        {
            let lock = !self.pointer_locked;
            self.set_pointer_lock(ctx, lock);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::P)) {
            self.toggle_ambient(ctx);
        }
        self.handle_command_keys(ctx, ctrl, shift, z, y, enter);
    }

    fn handle_command_keys(
        &mut self,
        ctx: &egui::Context,
        ctrl: bool,
        shift: bool,
        z: bool,
        y: bool,
        enter: bool,
    ) {
        if ctrl && z && !shift {
            self.undo();
        } else if ctrl && (z && shift || y) {
            self.redo();
        }
        let ghost = self.settings.bindings.ghost.clone();
        let safe = self.settings.bindings.safe_return.clone();
        let (ghost_pressed, safe_pressed, space_pressed) = ctx.input(|i| {
            (
                binding_pressed(i, &ghost),
                binding_pressed(i, &safe),
                i.key_pressed(egui::Key::Space),
            )
        });
        if ghost_pressed {
            self.settings.ghost_flight = !self.settings.ghost_flight;
            self.project_dirty = true;
            let msg = if self.settings.ghost_flight {
                "Ghost flight on: collision avoidance is bypassed so you can cross solid surfaces."
            } else {
                "Ghost flight off: collision avoidance is active again."
            };
            self.toast(msg);
        }
        if safe_pressed {
            self.safe_return(ctx);
        }
        if enter && self.recording.is_none() && self.modal == Modal::None {
            if self.mode == NavMode::Guided {
                self.guided_playing = !self.guided_playing;
            } else if self.mode == NavMode::Cinematic && !self.timeline.manual_edit {
                self.timeline_play_pause();
            }
        }
        // In FreeFlight Space is "rise", so it only controls playback in the
        // two playback modes. Cinematic manual camera edit keeps Space as rise.
        if space_pressed && self.input_enabled() && !self.is_2d() {
            match self.mode {
                NavMode::Guided => self.guided_playing = !self.guided_playing,
                NavMode::Cinematic if !self.timeline.manual_edit => self.timeline_play_pause(),
                _ => {}
            }
        }
    }
}

fn axis_index(axis: Vec3) -> usize {
    if axis.x != 0.0 {
        0
    } else if axis.y != 0.0 {
        1
    } else {
        2
    }
}
