//! Runtime glue: saving, renderer stats, thumbnails, AI worker channel,
//! capture jobs, live renderer uniforms and the eframe update loop.

use crate::ai::{self, AiProvider, AiRequest, AiTask};
use crate::app::*;
use crate::export::{self, ExportControl, ExportRequest};
use crate::gpu::{
    EffectiveRender, LiveRenderer, PostUniform, ViewportRequest, FLAG_AO, FLAG_REFLECTIONS,
    FLAG_SOFT_SHADOWS, FLAG_VOLUMETRIC,
};
use crate::model::*;
use crate::navigation::NavMode;
use crate::storage;
use eframe::egui;
use std::path::PathBuf;
use std::time::{Duration, Instant};

impl FractalOdysseyApp {
    // ------------------------------------------------------------------
    // Saving and renderer stats
    // ------------------------------------------------------------------
    fn prepare_project_save(&mut self) -> bool {
        self.settings.capture_resolution = [self.cap_width, self.cap_height];
        self.settings.capture_samples = self.cap_samples;
        self.settings.capture_supersample = self.cap_ss;
        self.settings.capture_fps = self.cap_fps;
        self.settings.capture_duration = self.cap_duration;
        self.settings.ai_provider = self.ai_provider;
        self.settings.ai_base = self.ai_base.trim().to_string();
        self.settings.ai_model = self.ai_model.trim().to_string();
        self.settings.ai_allow_remote = self.ai_allow_remote;
        self.settings.ai_ca_cert_path = self.ai_ca_cert_path.trim().to_string();
        self.settings.ai_timeout_s = self.ai_timeout_s;
        self.settings.validate();
        self.project.settings = self.settings.clone();
        self.project.last_world_id = self.active_world_id.clone();
        self.project.last_scene = Some(
            self.ambient_base
                .clone()
                .unwrap_or_else(|| self.scene.clone()),
        );
        if self.recording.is_some() {
            self.project_dirty = true;
            return false;
        }
        true
    }

    /// Queue the latest project snapshot on the coalescing save worker.
    pub(crate) fn save_project_now(&mut self) {
        if crate::storage::ai_modal_tour_active() || !self.prepare_project_save() {
            return;
        }
        self.save_worker.schedule(self.project.clone());
        self.project_dirty = false;
        self.last_save = Instant::now();
    }

    /// Write the current project synchronously through the save worker.
    pub(crate) fn flush_project_save(&mut self) {
        if crate::storage::ai_modal_tour_active() {
            return;
        }
        if !self.prepare_project_save() {
            return;
        }
        match self.save_worker.flush(self.project.clone()) {
            Ok(()) => {
                self.project_dirty = false;
                self.last_save = Instant::now();
                self.last_autosave_error = None;
            }
            Err(e) => {
                if self.last_autosave_error.as_deref() != Some(e.as_str()) {
                    self.last_autosave_error = Some(e.clone());
                    self.toast(format!("Could not save the project: {e}"));
                }
            }
        }
    }

    pub(crate) fn collect_renderer_stats(&mut self, frame: &eframe::Frame) {
        let Some(rs) = frame.wgpu_render_state() else {
            return;
        };
        let device_lost_reason;
        let mut rejected_formula = None;
        {
            let mut map = rs.renderer.write();
            let Some(lr) = map.callback_resources.get_mut::<LiveRenderer>() else {
                return;
            };
            device_lost_reason = lr.take_device_lost();
            // Mirror the active AI shader or validated custom formula into the
            // live renderer. The pipeline key includes its source hash, so a
            // change resets accumulation.
            let ai_active = self.scene.ai_fractal.is_some();
            let mut ai_source_error = None;
            let desired: Option<(u64, String, bool)> = if let Some(spec) = &self.scene.ai_fractal {
                match crate::ai_fractal::wgsl_template::source_for_spec(spec) {
                    Ok(src) => Some((crate::shaders::hash_source(&src), src, true)),
                    Err(e) => {
                        ai_source_error = Some(e);
                        None
                    }
                }
            } else {
                self.custom_formula.as_ref().map(|cf| {
                    (
                        crate::shaders::hash_source(&cf.source),
                        cf.source.clone(),
                        false,
                    )
                })
            };
            let desired_hash = desired.as_ref().map(|(h, _, _)| *h);
            if lr.custom_formula_hash() != desired_hash {
                let res = match desired {
                    Some((_, src, true)) => lr.set_ai_formula(Some(src)),
                    Some((_, src, false)) => lr.set_custom_formula(Some(src)),
                    None if ai_active => lr.set_ai_formula(None),
                    None => lr.set_custom_formula(None),
                };
                if let Err(diags) = res {
                    rejected_formula = Some(
                        diags
                            .first()
                            .map(|d| format!("line {}, column {}: {}", d.line, d.column, d.message))
                            .unwrap_or_else(|| {
                                "Custom WGSL failed the loop-cost check.".to_string()
                            }),
                    );
                } else if ai_source_error.is_none() {
                    rejected_formula = None;
                }
            }
            if let Some(e) = ai_source_error {
                rejected_formula = Some(e);
            }
            // Protected GPU compile + 128x128 probe requests from the AI Lab
            // background worker run here on the render thread.
            while let Ok(req) = self.ai_lab_probe_rx.try_recv() {
                let spec = req.spec.clone();
                let result = match crate::ai_fractal::wgsl_template::source_for_spec(&spec) {
                    Ok(source) => {
                        let mut probe_scene = self.scene.clone();
                        spec.apply_to_scene(&mut probe_scene);
                        probe_scene.validate();
                        lr.probe_ai_source_preview(&source, &probe_scene)
                    }
                    Err(e) => Err(e),
                };
                if let Ok(out) = &result {
                    self.ai_lab.last_report = Some(out.report.clone());
                    let mut key_spec = spec.clone();
                    if let Some(pos) = out.report.suggested_camera_pos {
                        key_spec.camera.pos = pos;
                        key_spec.camera.sanitize();
                    }
                    let key = crate::ai_fractal::probe::preview_key(&key_spec);
                    self.ai_lab.store_probe_preview(key, out.preview.clone());
                    self.ai_lab.probe_count = self.ai_lab.probe_count.saturating_add(1);
                    if out.report.verdict.is_pass() {
                        self.ai_lab.probe_passed = self.ai_lab.probe_passed.saturating_add(1);
                    }
                }
                let _ = req.reply.send(result.map(|out| out.report));
            }
            // 128x128 AI probe previews for Gallery cards.
            while let Ok(req) = self.ai_preview_rx.try_recv() {
                let result = match crate::ai_fractal::wgsl_template::source_for_spec(&req.spec) {
                    Ok(source) => {
                        let mut probe_scene = self.scene.clone();
                        req.spec.apply_to_scene(&mut probe_scene);
                        probe_scene.validate();
                        lr.probe_ai_source_preview(&source, &probe_scene)
                    }
                    Err(e) => Err(e),
                };
                match result {
                    Ok(out) => {
                        let key = crate::ai_fractal::probe::preview_key(&req.spec);
                        self.ai_lab.store_probe_preview(key, out.preview.clone());
                        self.save_ai_preview_png(&req.id, &out.preview);
                        self.ai_preview_done.push((req.id, out.preview));
                    }
                    Err(e) => {
                        self.record_thumb_error(&req.id, e);
                    }
                }
            }
            self.live_samples_now = lr.sample_index;
            self.live_samples_target = lr.sample_count;
            self.live_dispatch_ms = lr.last_dispatch_ms;
        }
        if let Some(reason) = rejected_formula {
            let cleared_custom = self.custom_formula.take().is_some();
            let cleared_ai = self.scene.ai_fractal.take().is_some();
            if cleared_custom || cleared_ai {
                self.project_dirty = true;
            }
            self.toast(format!(
                "Custom formula rejected ({reason}). Built-in formula is active."
            ));
        }
        if let Some(reason) = device_lost_reason {
            self.handle_device_lost(reason);
        }
    }

    fn handle_device_lost(&mut self, reason: String) {
        self.gpu_device_lost = true;
        self.live_samples_target = self.live_samples_now;
        let cleared = self.custom_formula.take().is_some();
        if cleared {
            self.project_dirty = true;
        }
        if self.settings.quality != crate::model::QualityPreset::Eco {
            self.set_quality(crate::model::QualityPreset::Eco);
            self.live_samples_target = self.live_samples_now;
        }
        let mut message = format!("Graphics device was lost ({reason}).");
        if cleared {
            message.push_str(" The custom formula was cleared.");
        }
        message.push_str(" Quality is set to Eco. Restart the app if rendering does not recover.");
        self.toast(message);
    }

    // ------------------------------------------------------------------
    // Thumbnails
    // ------------------------------------------------------------------
    pub(crate) fn queue_thumb_decode(&mut self, id: &str, path: &std::path::Path) {
        if self.gallery_tex.contains_key(id) || self.thumb_requested.contains(id) {
            return;
        }
        let job = (id.to_string(), path.to_path_buf());
        if self.thumb_decode_tx.send(job).is_ok() {
            self.thumb_requested.insert(id.to_string());
        } else {
            self.record_thumb_error(id, "The thumbnail decoder stopped.".into());
        }
    }

    fn upload_thumb_texture(
        &mut self,
        ctx: &egui::Context,
        id: &str,
        width: usize,
        height: usize,
        rgba: Vec<u8>,
    ) {
        let color = egui::ColorImage::from_rgba_unmultiplied([width, height], &rgba);
        let handle = ctx.load_texture(
            format!("gallery-thumb-{id}"),
            color,
            egui::TextureOptions::LINEAR,
        );
        self.gallery_tex.insert(id.to_string(), handle);
        self.gallery_failed.remove(id);
        self.gallery_errors.remove(id);
        self.thumb_requested.remove(id);
    }

    fn record_thumb_error(&mut self, id: &str, error: String) {
        self.thumb_requested.remove(id);
        self.gallery_failed.insert(id.to_string());
        self.gallery_errors.insert(id.to_string(), error);
    }

    pub(crate) fn enqueue_thumbnail(&mut self, id: &str, scene: &ScenePreset, pose: &CameraPose) {
        if self.gallery_tex.contains_key(id) || self.gallery_failed.contains(id) {
            return;
        }
        if self.thumb_requested.contains(id) {
            return;
        }
        if self.thumb_worker.is_none() {
            self.thumb_worker = Some(ThumbWorker::spawn(self.settings.export_device));
        }
        let path = storage::thumbs_dir().join(format!("{id}.png"));
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let req = ThumbRequest {
            scene: scene.clone(),
            pose: pose.clone(),
            path,
            id: id.to_string(),
            time: if scene.animation.auto_animate {
                1.5
            } else {
                0.0
            },
        };
        if let Some(worker) = &self.thumb_worker {
            match worker.tx.send(req) {
                Ok(()) => {
                    self.thumb_requested.insert(id.to_string());
                }
                Err(_) => {
                    self.thumb_worker = None;
                }
            }
        }
    }

    /// Load a cached/bundled thumbnail, or queue one render if it is missing.
    /// Write one probe preview to the thumbnail cache as a PNG.
    fn save_ai_preview_png(&self, id: &str, preview: &crate::ai_fractal::probe::ProbePreview) {
        let path = storage::thumbs_dir().join(format!("{id}.png"));
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Some(img) =
            image::RgbaImage::from_raw(preview.width, preview.height, preview.rgba.clone())
        {
            let _ = img.save(&path);
        }
    }

    /// Preview an AI world with the 128x128 probe path. The same GPU probe
    /// image is reused for the Lab comparison view and Gallery cards.
    pub(crate) fn ensure_ai_preview(
        &mut self,
        ctx: &egui::Context,
        id: &str,
        spec: &crate::ai_fractal::AiFractalSpec,
    ) {
        if self.gallery_tex.contains_key(id)
            || self.gallery_failed.contains(id)
            || self.thumb_requested.contains(id)
        {
            return;
        }
        if let Some(path) = storage::find_thumbnail(id) {
            self.queue_thumb_decode(id, &path);
            return;
        }
        let key = crate::ai_fractal::probe::preview_key(spec);
        if let Some(preview) = self.ai_lab.probe_preview(key).cloned() {
            self.save_ai_preview_png(id, &preview);
            self.upload_thumb_texture(
                ctx,
                id,
                preview.width as usize,
                preview.height as usize,
                preview.rgba,
            );
            return;
        }
        let req = AiPreviewRequest {
            id: id.to_string(),
            spec: spec.clone(),
        };
        if self.ai_preview_tx.send(req).is_ok() {
            self.thumb_requested.insert(id.to_string());
        } else {
            self.record_thumb_error(id, "The AI preview channel closed.".into());
        }
    }

    pub(crate) fn ensure_thumbnail(&mut self, id: &str, scene: &ScenePreset, pose: &CameraPose) {
        if self.gallery_tex.contains_key(id)
            || self.gallery_failed.contains(id)
            || self.thumb_requested.contains(id)
        {
            return;
        }
        if let Some(path) = storage::find_thumbnail(id) {
            self.queue_thumb_decode(id, &path);
            return;
        }
        self.enqueue_thumbnail(id, scene, pose);
    }

    // ------------------------------------------------------------------
    // AI director
    // ------------------------------------------------------------------
    pub(crate) fn ai_set_provider(&mut self, provider: AiProvider) {
        if self.ai_provider == provider || self.ai_busy {
            return;
        }
        self.ai_provider = provider;
        self.ai_base = provider.default_base().into();
        self.ai_model = provider.default_model().into();
        self.ai_models.clear();
        self.ai_models_status.clear();
        self.ai_status.clear();
        self.ai_test_status.clear();
        self.ai_error = None;
        self.ai_proposal = None;
        self.project_dirty = true;
        self.ai_fetch_models();
    }

    /// Called when the remote endpoint option changes. Validate the endpoint
    /// and custom CA first; only start a model refresh when they are valid.
    pub(crate) fn ai_endpoint_policy_changed(&mut self) {
        self.project_dirty = true;
        self.ai_test_status.clear();
        if let Err(err) = self.ai_validate_endpoint_for_refresh() {
            self.ai_models.clear();
            self.ai_models_status = err;
            return;
        }
        self.ai_fetch_models();
    }

    fn ai_validate_endpoint_for_refresh(&self) -> Result<(), String> {
        let ca = Some(self.ai_ca_cert_path.as_str()).filter(|p| !p.trim().is_empty());
        ai::validate_endpoint_with_ca(&self.ai_base, self.ai_allow_remote, ca)
    }

    pub(crate) fn ai_fetch_models(&mut self) {
        if self.ai_pending == AiWorkerKind::Models || self.ai_pending == AiWorkerKind::Test {
            return;
        }
        if let Err(err) = self.ai_validate_endpoint_for_refresh() {
            self.ai_models.clear();
            self.ai_models_status = err;
            return;
        }
        self.ai_pending = AiWorkerKind::Models;
        self.ai_models_status = format!(
            "Contacting {} at {}...",
            self.ai_provider.name(),
            self.ai_base
        );
        let tx = self.ai_tx.clone();
        let provider = self.ai_provider;
        let base = self.ai_base.clone();
        let host = ai::endpoint_host_label(&base);
        let key = self.ai_api_key.clone();
        let timeout = ai::clamp_timeout_s(self.ai_timeout_s).min(30);
        let allow_remote = self.ai_allow_remote;
        let ca_cert_path = Some(self.ai_ca_cert_path.clone()).filter(|p| !p.trim().is_empty());
        let cancel = crate::ai::AiCancel::new();
        self.ai_models_cancel = Some(cancel.clone());
        std::thread::spawn(move || {
            let started = Instant::now();
            let result = ai::fetch_models_with_config_cancel_full(
                provider,
                &base,
                &key,
                timeout,
                allow_remote,
                ca_cert_path.as_deref(),
                Some(&cancel),
            );
            let _ = tx.send(AiResult::Models {
                result,
                host,
                elapsed_ms: started.elapsed().as_millis() as u64,
            });
        });
    }

    /// Start a connection test on a worker thread. The result reports DNS, TCP,
    /// TLS and authentication problems in plain words.
    pub(crate) fn ai_test_connection(&mut self) {
        if self.ai_busy
            || self.ai_pending == AiWorkerKind::Test
            || self.ai_pending == AiWorkerKind::Models
        {
            return;
        }
        self.ai_pending = AiWorkerKind::Test;
        self.ai_test_status = format!("Testing {} at {}...", self.ai_provider.name(), self.ai_base);
        let tx = self.ai_tx.clone();
        let provider = self.ai_provider;
        let base = self.ai_base.clone();
        let host = ai::endpoint_host_label(&base);
        let key = self.ai_api_key.clone();
        let timeout = ai::clamp_timeout_s(self.ai_timeout_s).min(30);
        let allow_remote = self.ai_allow_remote;
        let ca_cert_path = Some(self.ai_ca_cert_path.clone()).filter(|p| !p.trim().is_empty());
        let cancel = crate::ai::AiCancel::new();
        self.ai_models_cancel = Some(cancel.clone());
        std::thread::spawn(move || {
            let started = Instant::now();
            let result = ai::test_connection(
                provider,
                &base,
                &key,
                timeout,
                allow_remote,
                ca_cert_path.as_deref(),
                Some(&cancel),
            );
            let _ = tx.send(AiResult::Test {
                result,
                host,
                elapsed_ms: started.elapsed().as_millis() as u64,
            });
        });
    }

    pub(crate) fn ai_record_log(&mut self, host: &str, ok: bool, elapsed_ms: u64, detail: &str) {
        let detail = ai::redact_secret(detail, &self.ai_api_key);
        let entry = ai::format_request_log(host, ok, elapsed_ms, &detail);
        self.ai_request_log.push(entry);
        if self.ai_request_log.len() > 20 {
            self.ai_request_log.remove(0);
        }
    }

    /// Send the current request to the AI worker thread. `vision_png` is the
    /// downscaled viewport image when VLM mode is active.
    fn ai_spawn_proposal(&mut self, vision_png: Option<Vec<u8>>) {
        self.ai_busy = true;
        self.ai_pending = AiWorkerKind::Proposal;
        self.ai_error = None;
        self.ai_proposal = None;
        let has_vision = vision_png.is_some();
        self.ai_status = format!(
            "{} is thinking… ({}{})",
            self.ai_provider.name(),
            self.ai_task.label(),
            if has_vision {
                ", with viewport image"
            } else {
                ""
            }
        );
        let tx = self.ai_tx.clone();
        let host = ai::endpoint_host_label(&self.ai_base);
        let req = AiRequest {
            provider: self.ai_provider,
            base_url: self.ai_base.clone(),
            model: self.ai_model.trim().to_string(),
            task: self.ai_task,
            scene: self.scene.clone(),
            api_key: self.ai_api_key.clone(),
            timeout_s: ai::clamp_timeout_s(self.ai_timeout_s),
            vision_png,
            allow_remote: self.ai_allow_remote,
            ca_cert_path: Some(self.ai_ca_cert_path.clone()).filter(|p| !p.trim().is_empty()),
        };
        let cancel = crate::ai::AiCancel::new();
        self.ai_cancel = Some(cancel.clone());
        std::thread::spawn(move || {
            let started = Instant::now();
            let result = ai::request_proposal_with_cancel(&req, Some(&cancel));
            let _ = tx.send(AiResult::Proposal {
                result,
                host,
                elapsed_ms: started.elapsed().as_millis() as u64,
            });
        });
    }

    pub(crate) fn cancel_ai(&mut self) {
        if self.ai_vision_requested && self.ai_cancel.is_none() {
            self.ai_vision_requested = false;
            self.ai_vision_waiting = false;
            self.ai_vision_frames = 0;
            self.ai_busy = false;
            self.ai_pending = AiWorkerKind::None;
            self.ai_status = "Request cancelled.".into();
            return;
        }
        if let Some(cancel) = &self.ai_cancel {
            cancel.cancel();
            self.ai_status = "Cancelling request…".into();
        } else if let Some(cancel) = &self.ai_models_cancel {
            cancel.cancel();
            if self.ai_pending == AiWorkerKind::Test {
                self.ai_test_status = "Cancelling connection test…".into();
            } else {
                self.ai_models_status = "Cancelling model refresh…".into();
            }
        }
    }

    pub(crate) fn ai_run_task(&mut self) {
        if self.ai_busy {
            return;
        }
        if self.ai_model.trim().is_empty() {
            self.ai_error = Some("Enter a model name (or refresh the model list).".into());
            return;
        }
        self.ai_error = None;
        self.ai_proposal = None;
        if self.ai_vlm && !matches!(self.ai_task, AiTask::Explain | AiTask::Journey) {
            // Ask the UI loop for a real viewport screenshot; the request starts
            // when the screenshot event arrives (see poll_screenshot).
            self.ai_busy = true;
            self.ai_pending = AiWorkerKind::Proposal;
            self.ai_vision_requested = true;
            self.ai_vision_waiting = false;
            self.ai_vision_frames = 0;
            self.ai_status = "Capturing a viewport image for VLM feedback…".into();
            return;
        }
        self.ai_spawn_proposal(None);
    }

    pub(crate) fn ai_apply_proposal(&mut self, ctx: &egui::Context) {
        let Some(prop) = self.ai_proposal.clone() else {
            return;
        };
        if prop.task == AiTask::Explain {
            return;
        }
        let snapshot = (self.scene.clone(), self.base_iterations);
        match prop.task {
            AiTask::Journey => {
                let Some(keys) = prop.keys.clone() else {
                    self.ai_error = Some("The proposal has no valid keyframes.".into());
                    return;
                };
                if keys.len() < 2 {
                    self.ai_error = Some("The proposal needs at least two keyframes.".into());
                    return;
                }
                self.record_before_action();
                if self.ambient_active {
                    self.toggle_ambient(ctx);
                }
                self.timeline.keys = keys;
                self.timeline.duration = self
                    .timeline
                    .keys
                    .last()
                    .map(|k| k.t)
                    .unwrap_or(20.0)
                    .max(1.0);
                self.timeline.looped = false;
                self.timeline.speed = 1.0;
                self.timeline.time = 0.0;
                self.timeline.selected = None;
                self.timeline.manual_edit = false;
                self.timeline.playing = false;
                self.timeline.name = format!(
                    "AI journey — {}",
                    prop.summary.chars().take(44).collect::<String>()
                );
                self.timeline.journey_id = None;
                self.timeline.scene_base = self.scene.clone();
                self.enter_mode(ctx, NavMode::Cinematic);
                self.timeline.playing = true;
                self.ai_undo = Some(snapshot);
                self.ai_last_note = prop.summary.clone();
                self.after_action();
                self.modal = Modal::None;
                self.toast("AI journey applied and playing. Use Undo (Ctrl+Z) to remove it.");
            }
            _ => {
                // All non-journey proposals arrive as one validated ScenePreset.
                // Apply it atomically through the command bus so there is one
                // history entry and no partial mutation on failure.
                let Some(mut patched) = prop.scene_patch.clone() else {
                    self.ai_error =
                        Some("The proposal contains no scene changes. Nothing was applied.".into());
                    return;
                };
                let fixes = patched.validate();
                let fractal_changed =
                    prop.fractal.is_some() || (patched.fractal != self.scene.fractal);
                if fractal_changed {
                    self.base_iterations = patched.fractal.iterations;
                }
                self.ai_undo = Some(snapshot);
                self.ai_last_note = prop.summary.clone();
                self.dispatch(
                    ctx,
                    crate::commands::AppCommand::ApplyScenePatch {
                        summary: prop.summary.clone(),
                        scene: Box::new(patched),
                    },
                );
                self.timeline.scene_base = self.scene.clone();
                if !self.is_2d() {
                    self.precision.reset(&self.scene.camera);
                }
                self.modal = Modal::None;
                if !fixes.is_empty() {
                    self.ai_last_note = format!("{} (clamped to safe ranges)", prop.summary);
                }
                let _ = &self.ai_last_note;
            }
        }
    }

    pub(crate) fn ai_undo_last(&mut self) {
        self.ai_vision_requested = false;
        self.ai_vision_waiting = false;
        self.ai_vision_frames = 0;
        let Some((scene, base)) = self.ai_undo.take() else {
            self.toast("No AI change to undo.");
            return;
        };
        self.record_before_action();
        self.scene = scene;
        self.base_iterations = base;
        self.scene.validate();
        self.last_content = self.content_view();
        self.edit_dirty_since = None;
        self.timeline.scene_base = self.scene.clone();
        if self.mode == NavMode::Cinematic {
            self.timeline.playing = false;
            self.timeline.manual_edit = false;
            self.timeline.time = 0.0;
        }
        self.after_action();
        self.toast("Last AI change undone.");
    }

    // ------------------------------------------------------------------
    // Capture jobs
    // ------------------------------------------------------------------
    pub(crate) fn start_export(&mut self, ctx: &egui::Context) {
        if self
            .active_export
            .as_ref()
            .map(|j| j.handle.is_some())
            .unwrap_or(false)
        {
            self.toast("An export is already running. Pause, cancel or wait for it to finish.");
            return;
        }
        if self.ambient_active {
            self.toggle_ambient(ctx);
        }
        self.settings.validate();
        let width = self.cap_width.clamp(64, 8192);
        let height = self.cap_height.clamp(64, 8192);
        let samples = self.cap_samples.clamp(1, 128);
        let ss = self.cap_ss.clamp(1, 3);
        let fps = self.cap_fps.clamp(1, 60);
        let duration = self.cap_duration.clamp(1.0, 120.0);
        if (self.capture_kind == CaptureKind::Video || self.capture_kind == CaptureKind::Frames)
            && (width % 2 != 0 || height % 2 != 0)
        {
            // Even dimensions are required by yuv420p video encoding; make them even.
            self.cap_width = width + (width % 2);
            self.cap_height = height + (height % 2);
        }
        let width = self.cap_width.clamp(64, 8192);
        let height = self.cap_height.clamp(64, 8192);
        let raw_path = self.cap_path.trim().to_string();
        if raw_path.is_empty() {
            self.toast("Choose an output path first.");
            return;
        }
        let mut out_path = PathBuf::from(&raw_path);
        let control = ExportControl::new();
        control.set_tile_size(self.cap_tile_size);
        control.set_motion_blur_subframes(self.cap_motion_blur);
        let request = match self.capture_kind {
            CaptureKind::Still => {
                if out_path.extension().is_none() {
                    out_path.set_extension("png");
                }
                if out_path.is_dir() {
                    self.toast(
                        "The still output path is a directory. Use a file name ending in .png.",
                    );
                    return;
                }
                let eff =
                    EffectiveRender::from_scene(&self.scene, self.settings.remove_flashes, false);
                let pose = self.scene.camera.clone();
                let time = if self.scene.animation.auto_animate {
                    self.anim_time
                } else {
                    0.0
                };
                ExportRequest::Still {
                    scene: self.scene.clone(),
                    effective: eff,
                    pose,
                    time,
                    width,
                    height,
                    samples,
                    supersample: ss,
                    path: out_path.clone(),
                }
            }
            CaptureKind::Video | CaptureKind::Frames => {
                if self.timeline.keys.len() < 2 {
                    self.toast("No camera path yet. Record a flight or open a 3D world, then export again.");
                    return;
                }
                let old_dur = self.timeline.effective_duration().max(0.05);
                let scale_t = duration / old_dur;
                let mut keys = self.timeline.keys.clone();
                for k in &mut keys {
                    k.t = (k.t * scale_t).clamp(0.0, duration);
                }
                keys.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
                let mut base = self.timeline.scene_base.clone();
                // Use the working render settings and animation switches, while
                // keeping the timeline's base shape, material and lighting.
                base.render = self.scene.render.clone();
                base.animation = self.timeline.scene_base.animation.clone();
                base.palette_offset = 0.0;
                base.validate();
                let eff = EffectiveRender::from_scene(&base, self.settings.remove_flashes, false);
                if self.capture_kind == CaptureKind::Video {
                    if out_path.extension().is_none() {
                        out_path.set_extension("mp4");
                    }
                    if let Err(e) = &self.ffmpeg_status {
                        self.toast(format!("FFmpeg is not ready: {e}"));
                        return;
                    }
                    ExportRequest::Video {
                        scene: base,
                        effective: eff,
                        keys,
                        duration,
                        fps,
                        width,
                        height,
                        samples,
                        supersample: ss,
                        path: out_path.clone(),
                        ffmpeg: export::ffmpeg_binary(),
                    }
                } else {
                    ExportRequest::Frames {
                        scene: base,
                        effective: eff,
                        keys,
                        duration,
                        fps,
                        width,
                        height,
                        samples,
                        supersample: ss,
                        directory: out_path.clone(),
                    }
                }
            }
        };
        if let Some(parent) = out_path.parent() {
            self.settings.last_export_dir = parent.display().to_string();
        }
        self.settings.capture_resolution = [width, height];
        self.settings.capture_samples = samples;
        self.settings.capture_supersample = ss;
        self.settings.capture_fps = fps;
        self.settings.capture_duration = duration;
        self.project_dirty = true;
        let label = match self.capture_kind {
            CaptureKind::Still => {
                format!("Still {}×{} · {samples} samples · SSAA {ss}", width, height)
            }
            CaptureKind::Video => format!(
                "Video {}×{} · {fps} fps · {duration:.1}s · {samples} samples",
                width, height
            ),
            CaptureKind::Frames => {
                format!("Frames {}×{} · {fps} fps · {duration:.1}s", width, height)
            }
        };
        self.last_export_note = String::new();
        let dev_index = self.settings.export_device;
        let c2 = control.clone();
        let handle = std::thread::spawn(move || -> Result<PathBuf, String> {
            let device = export::ExportDevice::new(dev_index)?;
            export::run_export_job(&device, request, &c2)
        });
        self.active_export = Some(ActiveExport {
            control,
            handle: Some(handle),
            kind: self.capture_kind,
            label,
            path: out_path,
            notified: false,
        });
    }

    pub(crate) fn poll_active_export(&mut self) {
        type Finalize = (Result<PathBuf, String>, bool, CaptureKind, String, PathBuf);
        let mut finalize: Option<Finalize> = None;
        if let Some(job) = self.active_export.as_mut() {
            let snap = job.control.snapshot();
            if job.handle.is_some() && snap.done {
                if let Some(handle) = job.handle.take() {
                    let result = handle
                        .join()
                        .unwrap_or_else(|_| Err("The export worker stopped unexpectedly.".into()));
                    finalize = Some((
                        result,
                        job.notified,
                        job.kind,
                        job.label.clone(),
                        job.path.clone(),
                    ));
                    job.notified = true;
                }
            }
        }
        if let Some((result, already_notified, kind, label, path)) = finalize {
            if already_notified {
                return;
            }
            let snap = self
                .active_export
                .as_ref()
                .map(|j| j.control.snapshot())
                .unwrap_or_default();
            match result {
                Ok(out) => {
                    let size = if out.is_file() {
                        std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0)
                    } else {
                        std::fs::read_dir(&out)
                            .map(|rd| {
                                rd.filter_map(|e| e.ok())
                                    .filter_map(|e| e.metadata().ok())
                                    .map(|m| m.len())
                                    .sum()
                            })
                            .unwrap_or(0)
                    };
                    let sz = human_size(size);
                    let msg = format!(
                        "Export complete: {} ({}) in {:.1}s",
                        out.display(),
                        sz,
                        snap.elapsed_s()
                    );
                    self.last_export_note = msg.clone();
                    self.toast(msg);
                    self.project_dirty = true;
                    let _ = (kind, label, path);
                }
                Err(e) => {
                    let msg = if e == "Cancelled" {
                        "Export cancelled. Partial output was cleaned up.".to_string()
                    } else {
                        format!("Export failed: {e}")
                    };
                    self.last_export_note = msg.clone();
                    self.toast(msg);
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Worker polling
    // ------------------------------------------------------------------
    pub(crate) fn poll_workers(&mut self, ctx: &egui::Context) {
        // Export completion
        self.poll_active_export();

        // Background project save result.
        while let Some(res) = self.save_worker.poll() {
            match res {
                Ok(()) => {
                    self.last_save = Instant::now();
                    self.last_autosave_error = None;
                }
                Err(e) => {
                    self.project_dirty = true;
                    if self.last_autosave_error.as_deref() != Some(e.as_str()) {
                        self.last_autosave_error = Some(e.clone());
                        self.toast(format!("Could not save the project: {e}"));
                    }
                }
            }
        }

        // Deferred FFmpeg availability probe.
        if let Ok(res) = self.ffmpeg_rx.try_recv() {
            self.ffmpeg_status = res;
        }

        // Thumbnail worker (render) and async PNG decoders.
        if let Some(worker) = &self.thumb_worker {
            let mut results = Vec::new();
            while let Ok(r) = worker.rx.try_recv() {
                results.push(r);
            }
            for (id, path, res) in results {
                match res {
                    Ok(()) => {
                        // Rendering is done; allow the decode queue to take it.
                        self.thumb_requested.remove(&id);
                        self.queue_thumb_decode(&id, &path);
                    }
                    Err(e) => {
                        self.record_thumb_error(&id, e);
                    }
                }
            }
        }
        let mut decoded = Vec::new();
        while let Ok(r) = self.thumb_decode_rx.try_recv() {
            decoded.push(r);
        }
        for item in decoded {
            match item.result {
                Ok((w, h, rgba)) => {
                    self.upload_thumb_texture(ctx, &item.id, w, h, rgba);
                }
                Err(e) => {
                    self.record_thumb_error(&item.id, format!("Could not decode thumbnail: {e}"));
                }
            }
        }
        let preview_done = std::mem::take(&mut self.ai_preview_done);
        for (id, preview) in preview_done {
            self.upload_thumb_texture(
                ctx,
                &id,
                preview.width as usize,
                preview.height as usize,
                preview.rgba,
            );
        }

        // AI Fractal Lab progress events and accepted specs.
        let mut lab_events = Vec::new();
        if let Some(rx) = &self.ai_lab_progress_rx {
            while let Ok(ev) = rx.try_recv() {
                lab_events.push(ev);
            }
        }
        for ev in lab_events {
            match ev {
                crate::ai_fractal::GenerationProgress::Succeeded(spec) => {
                    self.ai_lab.cancel = None;
                    self.ai_lab_progress_rx = None;
                    let elapsed = self
                        .ai_lab
                        .request_started
                        .take()
                        .map(|t| t.elapsed().as_millis() as u64)
                        .unwrap_or(0);
                    self.ai_lab.last_elapsed_ms = elapsed;
                    self.ai_lab.batch_results.push(spec.clone());
                    self.ai_lab.batch_results.truncate(4);
                    let host = ai::endpoint_host_label(&self.ai_base);
                    let item = self.ai_lab.batch_results.len();
                    self.ai_record_log(&host, true, elapsed, &format!("candidate {item} ready"));
                    if self.ai_lab.batch_left > 0 && self.ai_lab.batch_request.is_some() {
                        self.ai_lab.batch_left -= 1;
                        self.ai_lab_spawn_batch_next();
                    } else {
                        self.ai_lab.busy = false;
                        self.ai_lab.batch_request = None;
                        self.ai_lab.progress =
                            crate::ai_fractal::GenerationProgress::Succeeded(spec.clone());
                        // Keep the last candidate for comparison until applied.
                        self.ai_lab.pending_spec = Some(spec);
                        self.ai_lab_save_draft();
                    }
                }
                crate::ai_fractal::GenerationProgress::Failed(reason) => {
                    self.ai_lab.busy = false;
                    self.ai_lab.cancel = None;
                    self.ai_lab.batch_left = 0;
                    self.ai_lab.batch_request = None;
                    self.ai_lab_progress_rx = None;
                    self.ai_lab.last_error = Some(reason.clone());
                    self.ai_lab.total_failures = self.ai_lab.total_failures.saturating_add(1);
                    self.ai_lab_record_failure(reason.clone());
                    if self.ai_lab.pending_spec.is_none() {
                        self.ai_lab.pending_spec = self.ai_lab.batch_results.last().cloned();
                    }
                    self.ai_lab.progress = crate::ai_fractal::GenerationProgress::Failed(reason);
                    let elapsed = self
                        .ai_lab
                        .request_started
                        .take()
                        .map(|t| t.elapsed().as_millis() as u64)
                        .unwrap_or(0);
                    self.ai_lab.last_elapsed_ms = elapsed;
                    let host = ai::endpoint_host_label(&self.ai_base);
                    let detail = self.ai_lab.last_error.clone().unwrap_or_default();
                    self.ai_record_log(&host, false, elapsed, &detail);
                    self.ai_lab_save_draft();
                }
                crate::ai_fractal::GenerationProgress::AutoRepairing { attempt, reason } => {
                    self.ai_lab.total_retries = self.ai_lab.total_retries.saturating_add(1);
                    self.ai_lab_record_failure(reason.clone());
                    self.ai_lab.progress =
                        crate::ai_fractal::GenerationProgress::AutoRepairing { attempt, reason };
                }
                other => {
                    self.ai_lab.progress = other;
                }
            }
        }

        // AI results
        let mut ai_results = Vec::new();
        while let Ok(r) = self.ai_rx.try_recv() {
            ai_results.push(r);
        }
        for r in ai_results {
            match r {
                AiResult::Models {
                    result,
                    host,
                    elapsed_ms,
                } => {
                    if self.ai_pending == AiWorkerKind::Models {
                        self.ai_pending = AiWorkerKind::None;
                    }
                    self.ai_models_cancel = None;
                    match result {
                        Ok(list) => {
                            self.ai_models_status = format!("{} model(s) available.", list.len());
                            self.ai_record_log(&host, true, elapsed_ms, "models refreshed");
                            if !list.iter().any(|m| m == &self.ai_model)
                                || self.ai_model == AiProvider::LmStudio.default_model()
                            {
                                if let Some(first) = list.first() {
                                    self.ai_model = first.clone();
                                }
                            }
                            self.ai_models = list;
                        }
                        Err(e) => {
                            self.ai_record_log(&host, false, elapsed_ms, &e);
                            self.ai_models_status = if e.contains("cancelled") {
                                "Model refresh cancelled.".into()
                            } else {
                                e
                            };
                        }
                    }
                }
                AiResult::Test {
                    result,
                    host,
                    elapsed_ms,
                } => {
                    if self.ai_pending == AiWorkerKind::Test {
                        self.ai_pending = AiWorkerKind::None;
                    }
                    self.ai_models_cancel = None;
                    match result {
                        Ok(msg) => {
                            self.ai_record_log(&host, true, elapsed_ms, "connection test");
                            self.ai_test_status = msg;
                        }
                        Err(e) => {
                            if e.contains("cancelled") {
                                self.ai_test_status = "Connection test cancelled.".into();
                            } else {
                                self.ai_record_log(&host, false, elapsed_ms, &e);
                                self.ai_test_status = e;
                            }
                        }
                    }
                }
                AiResult::Proposal {
                    result,
                    host,
                    elapsed_ms,
                } => {
                    self.ai_busy = false;
                    self.ai_pending = AiWorkerKind::None;
                    self.ai_vision_requested = false;
                    self.ai_vision_waiting = false;
                    self.ai_vision_frames = 0;
                    self.ai_cancel = None;
                    match result {
                        Ok(p) => {
                            self.ai_record_log(&host, true, elapsed_ms, "proposal ready");
                            self.ai_status = format!("Proposal ready: {}", p.summary);
                            self.ai_error = None;
                            self.ai_proposal = Some(p);
                        }
                        Err(e) => {
                            if e.contains("cancelled") {
                                self.ai_status = "Request cancelled.".into();
                                self.ai_error = None;
                            } else {
                                self.ai_record_log(&host, false, elapsed_ms, &e);
                                self.ai_status = "No proposal.".into();
                                self.ai_error = Some(e);
                            }
                        }
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Live viewport uniforms
    // ------------------------------------------------------------------
    pub(crate) fn make_viewport_request(
        &mut self,
        view_size_px: [u32; 2],
        view_origin_px: [u32; 2],
    ) -> ViewportRequest {
        let w = view_size_px[0].max(1);
        let h = view_size_px[1].max(1);
        self.viewport_px = [w, h];
        let profile = self.settings.quality.profile();
        let anim_live = self.scene.animation.auto_animate && !self.is_2d();
        let adaptive_moving = self.moving_now || anim_live;
        let base_scale = if adaptive_moving {
            profile.live_scale * self.adapt_scale
        } else {
            profile.idle_scale
        };
        let base_scale = base_scale.clamp(0.35, 1.0);
        let rw = (((w as f32) * base_scale).round() as u32).clamp(64, 8192);
        let rh = (((h as f32) * base_scale).round() as u32).clamp(64, 8192);
        let mut effective = EffectiveRender::from_scene(
            &self.scene,
            self.settings.remove_flashes,
            self.settings.ghost_flight,
        );
        if adaptive_moving {
            effective = effective.moving_variant(self.adapt_scale);
        }
        if self.is_2d() {
            effective.max_steps = 24;
            effective.flags &= !(FLAG_REFLECTIONS | FLAG_SOFT_SHADOWS | FLAG_AO | FLAG_VOLUMETRIC);
            effective.iterations = self.scene.fractal.iterations.clamp(8, 512);
        }
        let target_samples = if anim_live || adaptive_moving {
            1
        } else {
            self.scene.render.live_samples.clamp(1, 128)
        };
        let time = if anim_live { self.anim_time } else { 0.0 };
        let uniforms = crate::gpu::GpuUniforms::build(
            &self.scene,
            &effective,
            &self.scene.camera,
            [rw, rh],
            [0, 0],
            [rw, rh],
            0,
            target_samples,
            time,
        );
        let post = PostUniform::build(
            &self.scene,
            &effective,
            [
                w as f32,
                h as f32,
                view_origin_px[0] as f32,
                view_origin_px[1] as f32,
            ],
            [rw, rh],
            time,
            &self.scene.camera,
        );
        let reset = match &self.last_live {
            Some((u, p, s)) => *u != uniforms || *p != post || *s != [rw, rh],
            None => true,
        };
        self.last_live = Some((uniforms, post, [rw, rh]));
        self.live_samples_target = target_samples;
        ViewportRequest {
            uniforms,
            post,
            reset_accum: reset,
        }
    }

    // ------------------------------------------------------------------
    // After-UI synchronization and the eframe update loop
    // ------------------------------------------------------------------
    pub(crate) fn after_ui(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let now = Instant::now();
        // Keep derived timeline/guided bases in sync with edits made in the UI.
        if self.mode == NavMode::Cinematic && !self.ambient_active {
            if self.timeline.keys.len() >= 2 && !self.timeline.manual_edit {
                if let Some(eval) = evaluate_keys(&self.timeline.keys, self.timeline.time) {
                    let mut base = self.scene.clone();
                    Self::deapply_eval(&mut base, &eval);
                    base.camera = eval.pose.clone();
                    base.palette_offset = 0.0;
                    self.timeline.scene_base = base;
                }
            } else {
                self.timeline.scene_base = self.scene.clone();
            }
        } else if self.mode == NavMode::Guided && !self.ambient_active {
            if let Some(eval) = evaluate_keys(&self.guided_keys, self.guided_time) {
                let mut base = self.scene.clone();
                Self::deapply_eval(&mut base, &eval);
                base.palette_offset = 0.0;
                self.guided_base = base;
            }
        } else if !self.ambient_active && self.recording.is_none() {
            // In manual modes the timeline base mirrors the shaped scene so
            // video exports use the current look.
            self.timeline.scene_base = self.scene.clone();
        }

        // History debounce for slider edits.
        if self.modal != Modal::Blend && self.recording.is_none() {
            let cur = self.content_view();
            if cur != self.last_content {
                if self.edit_dirty_since.is_none() {
                    self.edit_dirty_since = Some(now);
                }
                if now.duration_since(self.edit_dirty_since.unwrap_or(now))
                    > Duration::from_millis(650)
                {
                    self.push_history_now();
                }
            } else {
                self.edit_dirty_since = None;
            }
            if cur != self.last_content || self.active_export.is_some() {
                self.project_dirty = true;
            }
            if self.settings != self.project.settings {
                self.project_dirty = true;
            }
            if cur != self.last_content && self.mode == NavMode::FreeFlight && self.is_2d() {
                // 2D pan/zoom is stored in the project but not treated as a shape edit.
                self.last_content = self.content_view();
                self.project_dirty = true;
            }
            // Camera flight also changes the saved working scene. Compare
            // against the last saved snapshot so flying triggers autosave.
            let current = self.ambient_base.as_ref().unwrap_or(&self.scene);
            if self.project.last_scene.as_ref() != Some(current) {
                self.project_dirty = true;
            }
        }

        // Style changes from accessibility toggles.
        if self.settings.high_contrast != self.last_high_contrast
            || self.settings.reduced_motion != self.last_reduced_motion
        {
            self.last_high_contrast = self.settings.high_contrast;
            self.last_reduced_motion = self.settings.reduced_motion;
            crate::ui::setup_style(ctx, &self.settings);
        }

        // Save periodically while something changed.
        if self.project_dirty
            && self.last_save.elapsed() > Duration::from_millis(1500)
            && self.recording.is_none()
        {
            self.save_project_now();
        }

        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if close_requested {
            if self.recording.is_some() {
                self.finish_recording(false, ctx, false);
            }
            if let Some(cancel) = &self.ai_cancel {
                cancel.cancel();
            }
            if let Some(cancel) = &self.ai_models_cancel {
                cancel.cancel();
            }
            if let Some(cancel) = &self.ai_lab.cancel {
                cancel.cancel();
            }
            self.flush_project_save();
        }

        // Renderer stats and device-lost / custom-formula checks.
        self.collect_renderer_stats(frame);

        // Persistent repaint for progressive accumulation and animation.
        let wait = if self.gpu_device_lost {
            Duration::from_secs(1)
        } else if self.live_samples_now < self.live_samples_target {
            Duration::from_millis(4)
        } else if self.moving_now || self.scene.animation.auto_animate {
            Duration::from_millis(8)
        } else {
            Duration::from_millis(16)
        };
        ctx.request_repaint_after(wait);
    }
}

pub(crate) fn human_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

impl eframe::App for FractalOdysseyApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let now = Instant::now();
        let real_dt = now
            .duration_since(self.last_frame)
            .as_secs_f32()
            .max(0.0005);
        self.last_frame = now;
        let dt = real_dt.clamp(0.001, 0.1);
        let inst_fps = 1.0 / real_dt;
        self.fps_smooth += (inst_fps.clamp(1.0, 480.0) - self.fps_smooth) * 0.08;
        self.frame_ms_smooth += (real_dt * 1000.0 - self.frame_ms_smooth) * 0.1;

        self.poll_screenshot(ctx);
        crate::tour::tick_ai_modals(self, ctx);
        crate::tour::tick(self, ctx);
        if ctx.input(|i| i.key_pressed(egui::Key::F12)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        self.poll_workers(ctx);
        self.handle_global_keys(ctx);
        self.step_navigation(ctx, dt);
        self.build_ui(ctx);
        self.after_ui(ctx, frame);
    }
}

impl FractalOdysseyApp {
    /// F12 captures the application framebuffer, including the interface, and
    /// writes a PNG to the exports folder. eframe delivers the image through
    /// the next frame's input events.
    fn poll_screenshot(&mut self, ctx: &egui::Context) {
        if self.ai_vision_requested && !self.ai_vision_waiting {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            self.ai_vision_waiting = true;
            self.ai_vision_frames = 0;
            ctx.request_repaint();
        }
        let shots: Vec<(std::sync::Arc<egui::ColorImage>, Option<String>)> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Screenshot {
                        image, user_data, ..
                    } => {
                        let path = user_data
                            .data
                            .as_ref()
                            .and_then(|d| d.downcast_ref::<String>())
                            .cloned();
                        Some((image.clone(), path))
                    }
                    _ => None,
                })
                .collect()
        });
        let auto_target = std::env::var("FRACTAL_ODYSSEY_AUTOSHOT")
            .ok()
            .filter(|s| !s.trim().is_empty());
        for (image, user_path) in shots {
            if self.ai_lab.critique_waiting && self.ai_lab.pending_critique.is_some() {
                let [w, h] = image.size;
                let mut rgba = Vec::with_capacity(w * h * 4);
                for p in &image.pixels {
                    rgba.extend_from_slice(&p.to_array());
                }
                let pending = self.ai_lab.pending_critique.take().unwrap();
                self.ai_lab.critique_waiting = false;
                self.ai_lab.critique_frames = 0;
                match ai::encode_vision_png(&rgba, w as u32, h as u32) {
                    Ok(png) => {
                        use base64::Engine as _;
                        let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
                        let (current, directive) = pending;
                        self.ai_lab_start_request(
                            crate::ai_fractal::GenerationRequest::VisualCritique {
                                current,
                                viewport_png_b64: b64,
                                directive,
                            },
                            None,
                        );
                    }
                    Err(e) => {
                        self.ai_lab.last_error = Some(format!(
                            "VLM viewport capture failed: {e}. The AI request was not sent."
                        ));
                        self.toast(format!(
                            "VLM viewport capture failed: {e}. The AI request was not sent."
                        ));
                    }
                }
                continue;
            }
            if self.ai_vision_requested && self.ai_vision_waiting {
                // This screenshot belongs to the VLM request: consume it and
                // start the AI worker instead of saving a screenshot file.
                let [w, h] = image.size;
                let mut rgba = Vec::with_capacity(w * h * 4);
                for p in &image.pixels {
                    rgba.extend_from_slice(&p.to_array());
                }
                self.ai_vision_requested = false;
                self.ai_vision_waiting = false;
                self.ai_vision_frames = 0;
                match ai::encode_vision_png(&rgba, w as u32, h as u32) {
                    Ok(png) => self.ai_spawn_proposal(Some(png)),
                    Err(e) => {
                        self.ai_busy = false;
                        self.ai_pending = AiWorkerKind::None;
                        self.ai_status = "No proposal.".into();
                        self.ai_error = Some(format!(
                            "VLM viewport capture failed: {e}. The AI request was not sent."
                        ));
                    }
                }
                continue;
            }
            let [w, h] = image.size;
            let mut rgba = Vec::with_capacity(w * h * 4);
            for p in &image.pixels {
                rgba.extend_from_slice(&p.to_array());
            }
            let path = if let Some(t) = &user_path {
                let p = std::path::PathBuf::from(t);
                if let Some(parent) = p.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                p.clone()
            } else if let Some(t) = &auto_target {
                let p = std::path::PathBuf::from(t);
                if let Some(parent) = p.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                p.clone()
            } else {
                let dir = storage::exports_dir();
                let _ = std::fs::create_dir_all(&dir);
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                dir.join(format!("fractal-odyssey-{stamp}.png"))
            };
            match image::save_buffer(&path, &rgba, w as u32, h as u32, image::ColorType::Rgba8) {
                Ok(_) => {
                    if user_path.is_none() {
                        self.toast(format!("Saved screenshot · {}", path.display()));
                    }
                    if auto_target.is_some() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                Err(e) => self.toast(format!("Could not save screenshot: {e}")),
            }
        }
        // AI Lab visual critique screenshot timeout.
        if self.ai_lab.critique_waiting {
            self.ai_lab.critique_frames = self.ai_lab.critique_frames.saturating_add(1);
            if self.ai_lab.critique_frames > 600 {
                self.ai_lab.critique_waiting = false;
                self.ai_lab.critique_frames = 0;
                self.ai_lab.pending_critique = None;
                self.ai_lab.last_error =
                    Some("VLM viewport capture timed out before the screenshot arrived.".into());
                self.toast("VLM viewport capture timed out.");
            } else {
                ctx.request_repaint();
            }
        }
        // VLM screenshot timeout: give up cleanly if no Screenshot event arrives
        // (for example when the window is hidden or the backend cannot capture).
        if self.ai_vision_requested {
            self.ai_vision_frames = self.ai_vision_frames.saturating_add(1);
            if self.ai_vision_waiting && self.ai_vision_frames > 600 {
                self.ai_vision_requested = false;
                self.ai_vision_waiting = false;
                self.ai_vision_frames = 0;
                self.ai_busy = false;
                self.ai_pending = AiWorkerKind::None;
                self.ai_status = "No proposal.".into();
                self.ai_error = Some(
                    "VLM viewport capture timed out before the screenshot arrived. Keep the window visible and try again, or turn off vision feedback."
                        .into(),
                );
            } else {
                ctx.request_repaint();
            }
        }
        // Deterministic automated window capture: `--ui-shot FILE` sets this
        // variable. Wait for startup and accumulation, then ask eframe for one
        // framebuffer image and close after saving it.
        if let Some(target) = auto_target {
            use std::sync::atomic::{AtomicU32, Ordering};
            static SHOT_FRAME: AtomicU32 = AtomicU32::new(0);
            static SHOT_DONE: std::sync::atomic::AtomicBool =
                std::sync::atomic::AtomicBool::new(false);
            if !SHOT_DONE.load(Ordering::SeqCst) {
                let f = SHOT_FRAME.fetch_add(1, Ordering::SeqCst) + 1;
                if f == 150 {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                        egui::UserData::default(),
                    ));
                    ctx.request_repaint();
                } else if f < 150 {
                    ctx.request_repaint();
                }
                // Stop the screenshot loop once the file exists (save happens
                // on the following frame's event).
                if std::path::Path::new(&target).exists() {
                    SHOT_DONE.store(true, Ordering::SeqCst);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }
}
