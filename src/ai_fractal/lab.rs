//! AI Fractal Lab runtime state and app-side actions.
//!
//! The background worker owns LLM calls and validation. This module owns the
//! UI-visible state and all scene mutations on the main thread.

use super::generator::{self, GenerationSettings};
use super::schema::*;
use crate::ai::AiCancel;
use crate::app::FractalOdysseyApp;
use crate::navigation::{NavMode, OrbitState};
use crate::state::document::CustomFormulaRef;
use crate::worlds;
use eframe::egui;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::time::Instant;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AiPromptPreset {
    pub name: String,
    pub prompt: String,
    pub guidance: String,
}

fn default_presets() -> Vec<AiPromptPreset> {
    vec![
        AiPromptPreset {
            name: "Cinematic glow".into(),
            prompt: "Bioluminescent coral cathedral at night".into(),
            guidance: "Use rich rim light and a deep cyan and gold palette.".into(),
        },
        AiPromptPreset {
            name: "Sharp crystal".into(),
            prompt: "Faceted crystal spire growing from frozen glass".into(),
            guidance: "Prefer crisp folds, high contrast and a cold palette.".into(),
        },
        AiPromptPreset {
            name: "Soft clouds".into(),
            prompt: "Layered smoke clouds in slow orbit".into(),
            guidance: "Prefer gentle folds, a low step fudge and soft fog.".into(),
        },
        AiPromptPreset {
            name: "Alien machine".into(),
            prompt: "Alien clockwork machine with orbiting rings".into(),
            guidance: "Prefer rotational symmetry and metallic accents.".into(),
        },
    ]
}

/// Draft saved to disk so a crash or restart keeps the prompt and last
/// pending proposal. It never contains an API key or endpoint.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct AiLabDraft {
    prompt: String,
    negative_guidance: String,
    style_guidance: String,
    style_presets: Vec<AiPromptPreset>,
    priority: AiLabPriority,
    mode_custom: bool,
    is_2d: bool,
    batch_size: usize,
    pending_spec: Option<AiFractalSpec>,
    batch_results: Vec<AiFractalSpec>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum AiLabPriority {
    #[default]
    Balanced,
    Speed,
    Detail,
    Symmetry,
}

impl AiLabPriority {
    pub const ALL: [AiLabPriority; 4] = [Self::Balanced, Self::Speed, Self::Detail, Self::Symmetry];
    pub fn label(self) -> &'static str {
        match self {
            Self::Balanced => "Balanced",
            Self::Speed => "Faster steps",
            Self::Detail => "More detail",
            Self::Symmetry => "More symmetry",
        }
    }
    pub fn instruction(self) -> Option<&'static str> {
        match self {
            Self::Balanced => None,
            Self::Speed => Some("Prefer a safer, faster distance estimate: modest scale, small iteration count and a step fudge near 0.9."),
            Self::Detail => Some("Prefer richer surface detail: add another fold or use a slightly larger iteration count while keeping the probe stable."),
            Self::Symmetry => Some("Prefer strong symmetry: use kaleidoscope, nesting or mirror folds with matching offsets."),
        }
    }
}

pub struct AiLabState {
    pub prompt: String,
    pub negative_guidance: String,
    pub style_guidance: String,
    pub style_presets: Vec<AiPromptPreset>,
    pub selected_preset: usize,
    pub priority: AiLabPriority,
    pub saved_filter: String,
    pub favorites_only: bool,
    pub tag_draft: String,
    pub batch_size: usize,
    pub batch_left: usize,
    pub batch_results: Vec<AiFractalSpec>,
    pub batch_request: Option<GenerationRequest>,
    pub total_requests: u32,
    pub total_failures: u32,
    pub total_retries: u32,
    pub last_elapsed_ms: u64,
    pub probe_count: u32,
    pub probe_passed: u32,
    pub draft_cache: String,
    pub failed_attempts: Vec<String>,
    pub pending_spec: Option<AiFractalSpec>,
    pub request_started: Option<Instant>,
    pub mode_custom: bool,
    pub is_2d: bool,
    pub mutate_directive: String,
    pub breed_a: String,
    pub breed_b: String,
    pub breed_guidance: String,
    pub critique_directive: String,
    pub progress: GenerationProgress,
    pub busy: bool,
    pub last_report: Option<ProbeReport>,
    /// Recent 128x128 probe images keyed by render-relevant spec hash.
    pub probe_previews: VecDeque<(u64, super::probe::ProbePreview)>,
    pub last_error: Option<String>,
    pub code_draft: String,
    pub code_is_2d: bool,
    pub code_diagnostics: Vec<(usize, usize, String)>,
    pub code_open: bool,
    pub genome_open: bool,
    pub history: Vec<AiFractalSpec>,
    pub saved_specs: Vec<AiFractalSpec>,
    pub cancel: Option<AiCancel>,
    pub pending_critique: Option<(AiFractalSpec, String)>,
    pub critique_waiting: bool,
    pub critique_frames: u32,
    pub last_saved_path: Option<String>,
}

impl Default for AiLabState {
    fn default() -> Self {
        Self {
            prompt: String::new(),
            negative_guidance: String::new(),
            style_guidance: String::new(),
            style_presets: default_presets(),
            selected_preset: usize::MAX,
            priority: AiLabPriority::Balanced,
            saved_filter: String::new(),
            favorites_only: false,
            tag_draft: String::new(),
            batch_size: 1,
            batch_left: 0,
            batch_results: Vec::new(),
            batch_request: None,
            total_requests: 0,
            total_failures: 0,
            total_retries: 0,
            last_elapsed_ms: 0,
            probe_count: 0,
            probe_passed: 0,
            draft_cache: String::new(),
            failed_attempts: Vec::new(),
            pending_spec: None,
            request_started: None,
            mode_custom: false,
            is_2d: false,
            mutate_directive: String::new(),
            breed_a: String::new(),
            breed_b: String::new(),
            breed_guidance: String::new(),
            critique_directive: "Fix visual artifacts, framing and contrast.".into(),
            progress: GenerationProgress::Idle,
            busy: false,
            last_report: None,
            probe_previews: VecDeque::new(),
            last_error: None,
            code_draft: "fn ai_fractal_de(p_in: vec3<f32>, u: AiParams) -> vec2<f32> {\n    let d = length(p_in) - 1.25;\n    return vec2<f32>(d * 0.65, clamp(0.5 + p_in.y * 0.1, 0.0, 1.0));\n}\n".into(),
            code_is_2d: false,
            code_diagnostics: Vec::new(),
            code_open: false,
            genome_open: false,
            history: Vec::new(),
            saved_specs: Vec::new(),
            cancel: None,
            pending_critique: None,
            critique_waiting: false,
            critique_frames: 0,
            last_saved_path: None,
        }
    }
}

impl AiLabState {
    /// Store a probe image, keeping a small bounded history.
    pub fn store_probe_preview(&mut self, key: u64, preview: super::probe::ProbePreview) {
        self.probe_previews.retain(|(k, _)| *k != key);
        self.probe_previews.push_back((key, preview));
        while self.probe_previews.len() > 32 {
            self.probe_previews.pop_front();
        }
    }

    /// Look up a stored probe image for a spec hash.
    pub fn probe_preview(&self, key: u64) -> Option<&super::probe::ProbePreview> {
        self.probe_previews
            .iter()
            .rev()
            .find(|(k, _)| *k == key)
            .map(|(_, p)| p)
    }

    /// Human-readable probe summary for the status panel.
    pub fn probe_summary(&self) -> Option<String> {
        let r = self.last_report.as_ref()?;
        Some(format!(
            "Hit {:.1}% · median {:.3} · NaN {:.2}% · contrast {:.3} · {}",
            r.hit_rate * 100.0,
            r.median_ray_dist,
            r.nan_rate * 100.0,
            r.luma_stddev,
            r.verdict.label()
        ))
    }
}

impl FractalOdysseyApp {
    pub(crate) fn ai_lab_refresh_saved(&mut self) {
        let mut specs: Vec<AiFractalSpec> = Vec::new();
        for w in &self.worlds_cache {
            if let Some(spec) = &w.scene.ai_fractal {
                if !specs.iter().any(|s| s.id == spec.id) {
                    specs.push(spec.clone());
                }
            }
        }
        if let Some(current) = &self.scene.ai_fractal {
            if !specs.iter().any(|s| s.id == current.id) {
                specs.push(current.clone());
            }
        }
        specs.sort_by(|a, b| a.name.cmp(&b.name));
        self.ai_lab.saved_specs = specs;
        if self.ai_lab.breed_a.is_empty() {
            if let Some(first) = self.ai_lab.saved_specs.first() {
                self.ai_lab.breed_a = first.id.clone();
            }
        }
        if self.ai_lab.breed_b.is_empty() {
            if let Some(second) = self.ai_lab.saved_specs.get(1) {
                self.ai_lab.breed_b = second.id.clone();
            } else if let Some(first) = self.ai_lab.saved_specs.first() {
                self.ai_lab.breed_b = first.id.clone();
            }
        }
        if let Some(spec) = &self.scene.ai_fractal {
            if let AiFractalMode::CustomWgsl(w) = &spec.mode {
                self.ai_lab.code_draft = w.wgsl_de.clone();
                self.ai_lab.code_is_2d = w.is_2d;
            }
        }
    }

    pub(crate) fn ai_lab_settings(&self) -> GenerationSettings {
        let mut guidance = Vec::new();
        if let Some(note) = self.ai_lab.priority.instruction() {
            guidance.push(note.to_string());
        }
        let style = self.ai_lab.style_guidance.trim();
        if !style.is_empty() {
            guidance.push(format!(
                "Style guidance: {}",
                style.chars().take(240).collect::<String>()
            ));
        }
        let negative = self.ai_lab.negative_guidance.trim();
        if !negative.is_empty() {
            guidance.push(format!(
                "Avoid these traits: {}",
                negative.chars().take(240).collect::<String>()
            ));
        }
        for failure in self.ai_lab.failed_attempts.iter().rev().take(3) {
            guidance.push(format!(
                "Avoid this earlier failure: {}",
                failure.chars().take(200).collect::<String>()
            ));
        }
        GenerationSettings {
            provider: self.ai_provider,
            base_url: self.ai_base.clone(),
            model: self.ai_model.clone(),
            api_key: self.ai_api_key.clone(),
            timeout_s: self.ai_timeout_s,
            allow_remote: self.ai_allow_remote,
            ca_cert_path: Some(self.ai_ca_cert_path.clone()).filter(|p| !p.trim().is_empty()),
            guidance,
        }
    }

    pub(crate) fn ai_lab_perf_summary(&self) -> String {
        let pass = if self.ai_lab.probe_count == 0 {
            0.0
        } else {
            self.ai_lab.probe_passed as f32 / self.ai_lab.probe_count as f32 * 100.0
        };
        format!(
            "Requests {} · failures {} · retries {} · last {} ms · probe pass {:.0}%",
            self.ai_lab.total_requests,
            self.ai_lab.total_failures,
            self.ai_lab.total_retries,
            self.ai_lab.last_elapsed_ms,
            pass
        )
    }

    pub(crate) fn ai_lab_record_failure(&mut self, reason: String) {
        let reason = reason.trim().to_string();
        if reason.is_empty() {
            return;
        }
        if self.ai_lab.failed_attempts.last() != Some(&reason) {
            self.ai_lab.failed_attempts.push(reason);
            if self.ai_lab.failed_attempts.len() > 8 {
                self.ai_lab.failed_attempts.remove(0);
            }
        }
    }

    fn ai_lab_spawn_worker(
        &mut self,
        request: GenerationRequest,
        vision_png: Option<Vec<u8>>,
    ) -> bool {
        if let Some(cancel) = self.ai_lab.cancel.take() {
            cancel.cancel();
        }
        let cancel = AiCancel::new();
        self.ai_lab.cancel = Some(cancel.clone());
        self.ai_lab.busy = true;
        self.ai_lab.last_error = None;
        self.ai_lab.last_report = None;
        self.ai_lab.request_started = Some(Instant::now());
        self.ai_lab.progress = GenerationProgress::Idle;
        self.ai_lab.total_requests = self.ai_lab.total_requests.saturating_add(1);
        let rx = generator::spawn_generation_worker(
            request,
            self.ai_lab_settings(),
            self.ai_lab_probe_tx.clone(),
            vision_png,
            cancel,
        );
        self.ai_lab_progress_rx = Some(rx);
        true
    }

    /// Start the next candidate in an Invent batch using the same request.
    /// The caller has already kept `busy` true and cleared `cancel`.
    pub(crate) fn ai_lab_spawn_batch_next(&mut self) {
        let Some(request) = self.ai_lab.batch_request.clone() else {
            return;
        };
        self.ai_lab.pending_spec = None;
        self.ai_lab_progress_rx = None;
        let _ = self.ai_lab_spawn_worker(request, None);
        self.ai_lab_save_draft();
    }

    pub(crate) fn ai_lab_start_request(
        &mut self,
        request: GenerationRequest,
        vision_png: Option<Vec<u8>>,
    ) {
        if self.ai_lab.busy {
            self.toast("AI Fractal Lab is already generating. Cancel or wait.");
            return;
        }
        self.ai_lab.batch_left = 0;
        self.ai_lab.batch_request = None;
        self.ai_lab.batch_results.clear();
        self.ai_lab.pending_spec = None;
        self.ai_lab.code_diagnostics.clear();
        self.ai_lab_spawn_worker(request, vision_png);
        self.ai_lab_save_draft();
    }

    pub(crate) fn ai_lab_start_invent(&mut self, prompt: String, custom: bool, is_2d: bool) {
        let prompt = prompt.trim().to_string();
        if prompt.is_empty() {
            self.toast("Write a fractal prompt first.");
            return;
        }
        if self.ai_lab.busy {
            self.toast("AI Fractal Lab is already generating. Cancel or wait.");
            return;
        }
        self.ai_lab.mode_custom = custom;
        self.ai_lab.is_2d = is_2d;
        let mode = if custom {
            AiFractalMode::CustomWgsl(WgslDeSpec {
                wgsl_de: self.ai_lab.code_draft.clone(),
                is_2d,
                max_iter: 16,
                step_fudge: 0.85,
                sliders: Vec::new(),
            })
        } else {
            AiFractalMode::Genome(FoldStackSpec::default())
        };
        let request = GenerationRequest::Invent { prompt, mode };
        self.ai_lab.batch_left = 0;
        self.ai_lab.batch_request = None;
        self.ai_lab.batch_results.clear();
        self.ai_lab.pending_spec = None;
        self.ai_lab.code_diagnostics.clear();
        let count = self.ai_lab.batch_size.clamp(1, 4);
        if count > 1 {
            self.ai_lab.batch_left = count - 1;
            self.ai_lab.batch_request = Some(request.clone());
        }
        if self.ai_lab_spawn_worker(request, None) {
            self.ai_lab_save_draft();
        }
    }

    pub(crate) fn ai_lab_start_mutate(&mut self, directive: String) {
        let directive = directive.trim().to_string();
        if directive.is_empty() {
            self.toast("Write a mutation directive first.");
            return;
        }
        let Some(parent) = self.scene.ai_fractal.clone() else {
            self.toast("No active AI fractal to mutate.");
            return;
        };
        self.ai_lab_start_request(GenerationRequest::Mutate { parent, directive }, None);
    }

    pub(crate) fn ai_lab_start_breed(
        &mut self,
        parent_a_id: String,
        parent_b_id: String,
        guidance: String,
    ) {
        let find = |id: &str| {
            self.ai_lab
                .saved_specs
                .iter()
                .find(|s| s.id == id)
                .cloned()
                .or_else(|| {
                    self.scene
                        .ai_fractal
                        .as_ref()
                        .filter(|s| s.id == id)
                        .cloned()
                })
        };
        let (Some(parent_a), Some(parent_b)) = (find(&parent_a_id), find(&parent_b_id)) else {
            self.toast("Pick two saved AI fractals to breed.");
            return;
        };
        let mut guidance = guidance.trim().to_string();
        if guidance.is_empty() {
            guidance = self.ai_lab.prompt.trim().to_string();
        }
        if guidance.is_empty() {
            self.toast("Write a remix prompt or blend guidance first.");
            return;
        }
        self.ai_lab_start_request(
            GenerationRequest::Breed {
                parent_a,
                parent_b,
                guidance,
            },
            None,
        );
    }

    /// Ask for one viewport screenshot, then start a VLM critique request when
    /// the screenshot arrives in `poll_screenshot`.
    pub(crate) fn ai_lab_start_critique(&mut self, ctx: &egui::Context, directive: String) {
        if self.ai_lab.busy {
            self.toast("AI Fractal Lab is already generating.");
            return;
        }
        let Some(current) = self.scene.ai_fractal.clone() else {
            self.toast("No active AI fractal to critique.");
            return;
        };
        self.ai_lab.pending_critique = Some((current, directive));
        self.ai_lab.critique_waiting = true;
        self.ai_lab.critique_frames = 0;
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        ctx.request_repaint();
        self.toast("Capturing a 512×512 viewport image for VLM critique…");
    }

    pub(crate) fn ai_lab_cancel(&mut self) {
        if let Some(cancel) = self.ai_lab.cancel.take() {
            cancel.cancel();
        }
        self.ai_lab.busy = false;
        self.ai_lab.batch_left = 0;
        self.ai_lab.batch_request = None;
        self.ai_lab_progress_rx = None;
        self.ai_lab.pending_critique = None;
        self.ai_lab.critique_waiting = false;
        self.ai_lab.progress = GenerationProgress::Failed("Cancelled".into());
        self.ai_lab.last_error = Some("Cancelled.".into());
    }

    fn apply_ai_spec_inner(&mut self, mut spec: AiFractalSpec, remember_previous: bool) {
        spec.sanitize();
        if remember_previous {
            if let Some(old) = self.scene.ai_fractal.clone() {
                self.ai_lab.history.push(old);
                if self.ai_lab.history.len() > 16 {
                    self.ai_lab.history.remove(0);
                }
            }
        }
        self.record_before_action();
        let base = spec.mode.max_iter().clamp(2, 512);
        let mut scene = self.scene.clone();
        spec.apply_to_scene(&mut scene);
        worlds::apply_quality(&mut scene, self.settings.quality, base);
        scene.validate();
        self.scene = scene;
        self.base_iterations = base;
        self.active_world_id = self.scene.id.clone();
        self.mode = NavMode::FreeFlight;
        self.velocity = Vec3::ZERO;
        self.roll_vel = 0.0;
        self.precision.reset(&self.scene.camera);
        self.orbit = OrbitState::from_pose(&self.scene.camera, self.orbit_target_default());
        self.timeline = crate::app::TimelineState::empty(&self.scene);
        self.guided_keys = self.timeline.keys.clone();
        self.guided_duration = self.timeline.duration.max(1.0);
        self.guided_name = self.timeline.name.clone();
        // AI shaders are derived from scene.ai_fractal, not the generic
        // custom-formula slot. Clear any stale generic formula.
        self.custom_formula = None::<CustomFormulaRef>;
        if let AiFractalMode::CustomWgsl(w) = &self.scene.ai_fractal.as_ref().unwrap().mode {
            self.ai_lab.code_draft = w.wgsl_de.clone();
            self.ai_lab.code_is_2d = w.is_2d;
        }
        self.ai_lab.mode_custom = matches!(
            self.scene.ai_fractal.as_ref().map(|s| &s.mode),
            Some(AiFractalMode::CustomWgsl(_))
        );
        self.ai_lab.last_error = None;
        self.ai_lab.pending_spec = None;
        self.ai_lab.code_diagnostics.clear();
        self.after_action();
        self.ai_lab_refresh_saved();
        self.toast(format!(
            "AI fractal active: {} ({})",
            spec.name,
            spec.mode_label()
        ));
    }

    pub(crate) fn ai_lab_apply_spec(&mut self, spec: AiFractalSpec) {
        self.apply_ai_spec_inner(spec, true);
    }

    pub(crate) fn ai_lab_revert(&mut self) {
        let Some(prev) = self.ai_lab.history.pop() else {
            self.toast("No previous AI fractal to revert to.");
            return;
        };
        self.apply_ai_spec_inner(prev, false);
        self.toast("Reverted to the previous AI fractal.");
    }

    pub(crate) fn ai_lab_save_world(&mut self) {
        let Some(spec) = self.scene.ai_fractal.clone() else {
            self.toast("No active AI fractal to save.");
            return;
        };
        match crate::ai_fractal::persistence::save_ai_world(&self.scene, &spec) {
            Ok(path) => {
                self.ai_lab.last_saved_path = Some(path.display().to_string());
                self.worlds_cache = {
                    worlds::reload_user_worlds();
                    worlds::all_worlds()
                };
                self.ai_lab_refresh_saved();
                self.active_world_id = self.scene.id.clone();
                self.toast(format!("Saved AI world · {}", path.display()));
            }
            Err(e) => {
                self.ai_lab.last_error = Some(e.clone());
                self.toast(format!("Could not save AI world: {e}"));
            }
        }
    }

    /// Validate manual WGSL edits synchronously, then swap the active AI spec.
    /// The live renderer still runs its own protected compile before drawing.
    pub(crate) fn ai_lab_compile_manual(&mut self, code: String, is_2d: bool) {
        self.ai_lab.code_diagnostics.clear();
        self.ai_lab.last_error = None;
        match crate::ai_fractal::sandbox::validate_static_and_naga(&code, is_2d) {
            Ok(_) => {}
            Err(diags) => {
                self.ai_lab.code_diagnostics = diags
                    .iter()
                    .map(|d| (d.line, d.column, d.message.clone()))
                    .collect();
                let reason = diags
                    .first()
                    .map(|d| format!("line {}, column {}: {}", d.line, d.column, d.message))
                    .unwrap_or_else(|| "WGSL validation failed.".into());
                self.ai_lab.last_error = Some(reason.clone());
                self.toast(format!("WGSL rejected: {reason}"));
                return;
            }
        }
        let mut spec = self.scene.ai_fractal.clone().unwrap_or_default();
        let (max_iter, step_fudge, sliders) = match &spec.mode {
            AiFractalMode::CustomWgsl(w) => {
                if w.is_2d == is_2d {
                    (w.max_iter, w.step_fudge, w.sliders.clone())
                } else {
                    (w.max_iter, w.step_fudge, Vec::new())
                }
            }
            AiFractalMode::Genome(g) => (g.max_iter, g.step_fudge, Vec::new()),
        };
        spec.mode = AiFractalMode::CustomWgsl(WgslDeSpec {
            wgsl_de: code.trim().to_string(),
            is_2d,
            max_iter,
            step_fudge,
            sliders,
        });
        spec.sanitize();
        self.ai_lab.code_is_2d = is_2d;
        self.ai_lab.mode_custom = true;
        self.ai_lab_apply_spec(spec);
        self.toast("WGSL validated and hot-swapped.");
    }

    pub(crate) fn ai_lab_apply_pending(&mut self) {
        let Some(spec) = self.ai_lab.pending_spec.take() else {
            self.toast("No pending AI fractal to apply.");
            return;
        };
        self.ai_lab_apply_spec(spec);
    }

    pub(crate) fn ai_lab_discard_pending(&mut self) {
        self.ai_lab.pending_spec = None;
        self.ai_lab.progress = GenerationProgress::Idle;
        self.toast("Proposed AI fractal discarded. The current viewport stays unchanged.");
    }

    pub(crate) fn ai_lab_load_builtin(&mut self, spec: AiFractalSpec) {
        self.ai_lab_apply_spec(spec);
        self.toast("Loaded a built-in AI example. Save it to keep it in your worlds.");
    }

    pub(crate) fn ai_lab_export_file(&mut self) {
        let Some(spec) = self.scene.ai_fractal.clone() else {
            self.toast("No active AI fractal to export.");
            return;
        };
        let path = crate::storage::exports_dir()
            .join("ai-worlds")
            .join(format!(
                "ai_{}.json",
                crate::ai_fractal::persistence::ai_world_slug(&spec)
            ));
        match crate::ai_fractal::persistence::export_ai_fractal_to(&path, &spec) {
            Ok(()) => {
                self.ai_lab.last_saved_path = Some(path.display().to_string());
                self.toast(format!("Exported AI fractal file · {}", path.display()));
            }
            Err(e) => {
                self.ai_lab.last_error = Some(e.clone());
                self.toast(format!("Could not export AI fractal: {e}"));
            }
        }
    }

    pub(crate) fn ai_lab_import_file(&mut self, path: &std::path::Path) {
        match crate::ai_fractal::persistence::import_ai_fractal_from(path) {
            Ok(spec) => {
                self.ai_lab_apply_spec(spec);
                self.toast(format!("Imported AI fractal from {}", path.display()));
            }
            Err(e) => {
                self.ai_lab.last_error = Some(e.clone());
                self.toast(format!("Could not import AI fractal: {e}"));
            }
        }
    }

    /// Reproduce the exact resolved spec. The prompt and model stay as notes;
    /// no model call is needed, so the result is the same every time.
    pub(crate) fn ai_lab_reproduce(&mut self) {
        let Some(mut spec) = self.scene.ai_fractal.clone() else {
            self.toast("No active AI fractal to reproduce.");
            return;
        };
        if spec.prompt.trim().is_empty() {
            self.toast("This AI fractal has no saved prompt note.");
            return;
        }
        spec.reset_sliders();
        spec.sanitize();
        self.ai_lab_apply_spec(spec);
        self.toast("Reproduced the saved spec. Prompt and model are kept as notes.");
    }

    pub(crate) fn ai_lab_mark_param_edit(&mut self) {
        self.project_dirty = true;
        if self.edit_dirty_since.is_none() {
            self.edit_dirty_since = Some(Instant::now());
        }
    }

    fn ai_lab_draft(&self) -> AiLabDraft {
        AiLabDraft {
            prompt: self.ai_lab.prompt.clone(),
            negative_guidance: self.ai_lab.negative_guidance.clone(),
            style_guidance: self.ai_lab.style_guidance.clone(),
            style_presets: self.ai_lab.style_presets.clone(),
            priority: self.ai_lab.priority,
            mode_custom: self.ai_lab.mode_custom,
            is_2d: self.ai_lab.is_2d,
            batch_size: self.ai_lab.batch_size,
            pending_spec: self.ai_lab.pending_spec.clone(),
            batch_results: self.ai_lab.batch_results.clone(),
        }
    }

    /// Write the prompt draft and last pending proposals to the data folder.
    /// The file has no endpoint, API key or other secret.
    pub(crate) fn ai_lab_save_draft(&mut self) {
        if crate::storage::ai_modal_tour_active() {
            return;
        }
        let draft = self.ai_lab_draft();
        let Ok(json) = serde_json::to_string_pretty(&draft) else {
            return;
        };
        if json == self.ai_lab.draft_cache {
            return;
        }
        self.ai_lab.draft_cache = json.clone();
        let path = crate::storage::data_dir().join("ai_lab_draft.json");
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }

    /// Restore a draft from disk after a restart or crash. Returns true when a
    /// draft was found and loaded.
    pub(crate) fn ai_lab_restore_draft(&mut self) -> bool {
        if crate::storage::ai_modal_tour_active() {
            return false;
        }
        let path = crate::storage::data_dir().join("ai_lab_draft.json");
        let Ok(text) = std::fs::read_to_string(&path) else {
            return false;
        };
        let Ok(mut draft) = serde_json::from_str::<AiLabDraft>(&text) else {
            return false;
        };
        self.ai_lab.prompt = draft.prompt;
        self.ai_lab.negative_guidance = draft.negative_guidance;
        self.ai_lab.style_guidance = draft.style_guidance;
        if !draft.style_presets.is_empty() {
            self.ai_lab.style_presets = draft.style_presets;
        }
        self.ai_lab.priority = draft.priority;
        self.ai_lab.mode_custom = draft.mode_custom;
        self.ai_lab.is_2d = draft.is_2d;
        self.ai_lab.batch_size = draft.batch_size.clamp(1, 4);
        if let Some(spec) = &mut draft.pending_spec {
            spec.sanitize();
        }
        for spec in &mut draft.batch_results {
            spec.sanitize();
        }
        self.ai_lab.pending_spec = draft.pending_spec;
        self.ai_lab.batch_results = draft.batch_results.into_iter().take(4).collect();
        self.ai_lab.draft_cache = text;
        true
    }

    pub(crate) fn ai_lab_clear_draft(&mut self) {
        self.ai_lab.pending_spec = None;
        self.ai_lab.batch_results.clear();
        self.ai_lab.prompt.clear();
        self.ai_lab.negative_guidance.clear();
        self.ai_lab.style_guidance.clear();
        self.ai_lab_save_draft();
    }

    /// Save favorite/tag metadata for one AI world. For the active world the
    /// current scene is kept. For any other saved world its stored scene is
    /// loaded first, so the active camera and metadata never overwrite it.
    pub(crate) fn ai_lab_persist_saved_spec(&mut self, mut spec: AiFractalSpec) {
        spec.sanitize();
        let active = self
            .scene
            .ai_fractal
            .as_ref()
            .is_some_and(|s| s.id == spec.id);
        let mut world_scene = if active {
            Some(self.scene.clone())
        } else {
            let from_cache = self
                .worlds_cache
                .iter()
                .find(|w| w.scene.ai_fractal.as_ref().is_some_and(|s| s.id == spec.id))
                .map(|w| w.scene.clone());
            from_cache.or_else(|| {
                let (worlds, _) =
                    crate::ai_fractal::persistence::load_ai_worlds_from(&worlds::user_worlds_dir());
                worlds
                    .into_iter()
                    .find(|w| w.scene.ai_fractal.as_ref().is_some_and(|s| s.id == spec.id))
                    .map(|w| w.scene)
            })
        };
        let Some(mut world_scene) = world_scene.take() else {
            self.ai_lab.last_error =
                Some("Stored AI world file was not found; no file was changed.".into());
            self.toast("Could not update saved AI world: its stored file was not found.");
            return;
        };
        world_scene.ai_fractal = Some(spec.clone());
        world_scene.name = spec.name.clone();
        world_scene.description = spec.description.clone();
        match crate::ai_fractal::persistence::save_ai_world(&world_scene, &spec) {
            Ok(_) => {
                self.worlds_cache = {
                    worlds::reload_user_worlds();
                    worlds::all_worlds()
                };
            }
            Err(e) => {
                self.ai_lab.last_error = Some(e.clone());
                self.toast(format!("Could not update saved AI world: {e}"));
            }
        }
    }

    pub(crate) fn ai_lab_toggle_favorite(&mut self, id: &str) {
        let current = self
            .ai_lab
            .saved_specs
            .iter()
            .find(|s| s.id == id)
            .map(|s| !s.favorite);
        let Some(favorite) = current else { return };
        for spec in &mut self.ai_lab.saved_specs {
            if spec.id == id {
                spec.favorite = favorite;
            }
        }
        let mut updated = None;
        if let Some(spec) = &mut self.scene.ai_fractal {
            if spec.id == id {
                spec.favorite = favorite;
                updated = Some(spec.clone());
            }
        }
        if updated.is_none() {
            updated = self.ai_lab.saved_specs.iter().find(|s| s.id == id).cloned();
        }
        if let Some(spec) = updated {
            self.ai_lab_persist_saved_spec(spec);
        }
    }

    pub(crate) fn ai_lab_add_tag(&mut self) {
        let tag = self
            .ai_lab
            .tag_draft
            .trim()
            .chars()
            .take(24)
            .collect::<String>();
        if tag.is_empty() {
            return;
        }
        let Some(spec) = &mut self.scene.ai_fractal else {
            self.toast("No active AI fractal to tag.");
            return;
        };
        if !spec.tags.iter().any(|t| t.eq_ignore_ascii_case(&tag)) {
            spec.tags.push(tag);
            spec.sanitize();
        }
        let updated = spec.clone();
        self.ai_lab.tag_draft.clear();
        for saved in &mut self.ai_lab.saved_specs {
            if saved.id == updated.id {
                saved.tags = updated.tags.clone();
            }
        }
        self.ai_lab_persist_saved_spec(updated);
        self.project_dirty = true;
    }

    pub(crate) fn ai_lab_remove_tag(&mut self, tag: &str) {
        let Some(spec) = &mut self.scene.ai_fractal else {
            return;
        };
        spec.tags.retain(|t| !t.eq_ignore_ascii_case(tag));
        let updated = spec.clone();
        for saved in &mut self.ai_lab.saved_specs {
            if saved.id == updated.id {
                saved.tags = updated.tags.clone();
            }
        }
        self.ai_lab_persist_saved_spec(updated);
        self.project_dirty = true;
    }

    /// Filter saved AI worlds by name, description, prompt, model or tags.
    pub(crate) fn ai_lab_filtered_saved(&self) -> Vec<AiFractalSpec> {
        let query = self.ai_lab.saved_filter.trim().to_ascii_lowercase();
        self.ai_lab
            .saved_specs
            .iter()
            .filter(|s| !self.ai_lab.favorites_only || s.favorite)
            .filter(|s| {
                query.is_empty()
                    || s.name.to_ascii_lowercase().contains(&query)
                    || s.description.to_ascii_lowercase().contains(&query)
                    || s.prompt.to_ascii_lowercase().contains(&query)
                    || s.model.to_ascii_lowercase().contains(&query)
                    || s.tags
                        .iter()
                        .any(|t| t.to_ascii_lowercase().contains(&query))
            })
            .cloned()
            .collect()
    }
}
