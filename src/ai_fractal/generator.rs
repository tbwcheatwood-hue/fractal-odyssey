//! AI Fractal Lab generation worker: strict parsing, clamping, static/naga
//! validation, protected GPU probing, auto-repair and cancellation.

use super::prompts;
use super::schema::*;
use crate::ai::{self, AiCancel, AiProvider};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const MAX_GENERATION_ATTEMPTS: u8 = 3;

#[derive(Clone, Debug)]
pub struct GenerationSettings {
    pub provider: AiProvider,
    pub base_url: String,
    pub model: String,
    pub api_key: String,
    pub timeout_s: u64,
    /// Opt-in to LAN, HTTPS or cloud endpoints. Defaults to false.
    pub allow_remote: bool,
    /// Optional PEM CA certificate file for opted-in HTTPS endpoints.
    pub ca_cert_path: Option<String>,
    /// Extra user guidance (priority settings and earlier failures) added to
    /// the user prompt.
    pub guidance: Vec<String>,
}

impl Default for GenerationSettings {
    fn default() -> Self {
        Self {
            provider: AiProvider::LmStudio,
            base_url: AiProvider::LmStudio.default_base().into(),
            model: AiProvider::LmStudio.default_model().into(),
            api_key: String::new(),
            timeout_s: ai::DEFAULT_TIMEOUT_S,
            allow_remote: false,
            ca_cert_path: None,
            guidance: Vec::new(),
        }
    }
}

pub trait LlmClient: Send {
    fn complete(
        &mut self,
        system: &str,
        user: &str,
        vision_png: Option<&[u8]>,
        cancel: &AiCancel,
    ) -> Result<String, String>;
}

pub trait ProbeRunner: Send {
    fn probe(&mut self, spec: &AiFractalSpec, cancel: &AiCancel) -> Result<ProbeReport, String>;
}

pub struct HttpLlmClient {
    pub settings: GenerationSettings,
}

impl LlmClient for HttpLlmClient {
    fn complete(
        &mut self,
        system: &str,
        user: &str,
        vision_png: Option<&[u8]>,
        cancel: &AiCancel,
    ) -> Result<String, String> {
        ai::request_raw_chat(
            self.settings.provider,
            &self.settings.base_url,
            &self.settings.model,
            &self.settings.api_key,
            self.settings.timeout_s,
            system,
            user,
            vision_png,
            self.settings.allow_remote,
            self.settings.ca_cert_path.as_deref(),
            Some(cancel),
        )
    }
}

/// Probe runner used by the app: sends a candidate to the UI/render thread and
/// waits for the protected GPU compile + 128x128 probe result.
pub struct ChannelProbeRunner {
    pub tx: Sender<ProbeRequest>,
    pub timeout: Duration,
}

impl ProbeRunner for ChannelProbeRunner {
    fn probe(&mut self, spec: &AiFractalSpec, cancel: &AiCancel) -> Result<ProbeReport, String> {
        if cancel.is_cancelled() {
            return Err("AI request cancelled.".into());
        }
        let (reply_tx, reply_rx) = channel::<Result<ProbeReport, String>>();
        self.tx
            .send(ProbeRequest {
                spec: spec.clone(),
                reply: reply_tx,
            })
            .map_err(|_| "The GPU probe channel closed.".to_string())?;
        let started = std::time::Instant::now();
        loop {
            if cancel.is_cancelled() {
                return Err("AI request cancelled.".into());
            }
            match reply_rx.recv_timeout(Duration::from_millis(250)) {
                Ok(result) => return result,
                Err(RecvTimeoutError::Timeout) => {
                    if started.elapsed() > self.timeout {
                        return Err("Timed out waiting for the GPU probe.".into());
                    }
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return Err("The GPU probe worker stopped unexpectedly.".into());
                }
            }
        }
    }
}

/// Remove markdown fences while preserving JSON content.
pub fn strip_markdown_fences(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.trim().to_string()
}

/// Parse one AiFractalSpec JSON object, tolerating markdown fences or prose.
pub fn parse_spec(text: &str) -> Result<AiFractalSpec, String> {
    let clean = strip_markdown_fences(text);
    let start = clean
        .find('{')
        .ok_or("The model did not return a JSON object.")?;
    let end = clean
        .rfind('}')
        .ok_or("The model did not return a complete JSON object.")?;
    if end < start {
        return Err("The model did not return a complete JSON object.".into());
    }
    let mut spec: AiFractalSpec = serde_json::from_str(&clean[start..=end])
        .map_err(|e| format!("Invalid AiFractalSpec JSON: {e}"))?;
    spec.sanitize();
    Ok(spec)
}

pub fn request_mode(request: &GenerationRequest) -> AiFractalMode {
    match request {
        GenerationRequest::Invent { mode, .. } => mode.clone(),
        GenerationRequest::Mutate { parent, .. } => parent.mode.clone(),
        GenerationRequest::Breed {
            parent_a, parent_b, ..
        } => {
            let a_2d = parent_a.mode.is_2d();
            let b_2d = parent_b.mode.is_2d();
            if matches!(parent_a.mode, AiFractalMode::CustomWgsl(_))
                && matches!(parent_b.mode, AiFractalMode::CustomWgsl(_))
            {
                AiFractalMode::CustomWgsl(WgslDeSpec {
                    is_2d: a_2d && b_2d,
                    ..WgslDeSpec::default()
                })
            } else {
                AiFractalMode::Genome(FoldStackSpec::default())
            }
        }
        GenerationRequest::VisualCritique { current, .. } => current.mode.clone(),
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn format_diagnostics(diags: &[crate::shaders::WgslDiagnostic]) -> String {
    if diags.is_empty() {
        return "WGSL validation failed without diagnostics.".into();
    }
    diags
        .iter()
        .take(8)
        .map(|d| format!("line {}, column {}: {}", d.line, d.column, d.message))
        .collect::<Vec<_>>()
        .join("\n")
}

fn attach_request_metadata(spec: &mut AiFractalSpec, request: &GenerationRequest) {
    match request {
        GenerationRequest::Invent { prompt, .. } => {
            spec.parent_ids.clear();
            if spec.prompt.trim().is_empty() {
                spec.prompt = prompt.clone();
            }
        }
        GenerationRequest::Mutate { parent, .. } => {
            let parent_id = parent.id.clone();
            if spec.id == parent.id || spec.id.trim().is_empty() {
                spec.id = format!("{parent_id}-next");
            }
            spec.parent_ids = vec![parent_id];
            if spec.prompt.trim().is_empty() {
                spec.prompt = parent.prompt.clone();
            }
        }
        GenerationRequest::Breed {
            parent_a, parent_b, ..
        } => {
            if spec.id == parent_a.id || spec.id == parent_b.id || spec.id.trim().is_empty() {
                spec.id = format!("{}-x-{}", parent_a.id, parent_b.id);
            }
            spec.parent_ids = vec![parent_a.id.clone(), parent_b.id.clone()];
        }
        GenerationRequest::VisualCritique { current, .. } => {
            if spec.id == current.id || spec.id.trim().is_empty() {
                spec.id = format!("{}-critique", current.id);
            }
            spec.parent_ids = vec![current.id.clone()];
            if spec.prompt.trim().is_empty() {
                spec.prompt = current.prompt.clone();
            }
        }
    }
    if spec.id.trim().is_empty() || spec.id == "ai-fractal" {
        spec.id = format!("ai-{}", now_unix());
    }
    if spec.created_unix == 0 {
        spec.created_unix = now_unix();
    }
    spec.sanitize();
}

fn check_cancel(cancel: &AiCancel) -> Result<(), String> {
    if cancel.is_cancelled() {
        Err("AI request cancelled.".into())
    } else {
        Ok(())
    }
}

fn run_generation_loop_inner(
    request: &GenerationRequest,
    llm: &mut dyn LlmClient,
    probe: &mut dyn ProbeRunner,
    cancel: &AiCancel,
    guidance: &[String],
    emit: &mut dyn FnMut(GenerationProgress),
    external_vision_png: Option<&[u8]>,
) -> Result<AiFractalSpec, String> {
    let expected_mode = request_mode(request);
    let system = prompts::system_prompt(request, &expected_mode);
    let mut last_reason: Option<String> = None;
    let mut last_response = String::new();

    for attempt in 1..=MAX_GENERATION_ATTEMPTS {
        if let Err(e) = check_cancel(cancel) {
            emit(GenerationProgress::Failed(e.clone()));
            return Err(e);
        }
        emit(GenerationProgress::QueryingLlm { attempt });
        let repair = last_reason
            .as_deref()
            .map(|reason| (reason, last_response.as_str()));
        let user =
            prompts::build_user_prompt_with_guidance(request, &expected_mode, repair, guidance);
        let vision_owned = match request {
            GenerationRequest::VisualCritique {
                viewport_png_b64, ..
            } if !viewport_png_b64.trim().is_empty() => {
                match prompts::decode_viewport_png_b64(viewport_png_b64) {
                    Ok(bytes) => Some(bytes),
                    Err(e) => {
                        let msg = format!("Invalid viewport PNG: {e}");
                        emit(GenerationProgress::Failed(msg.clone()));
                        return Err(msg);
                    }
                }
            }
            _ => None,
        };
        let vision = vision_owned.as_deref().or(external_vision_png);
        let raw = match llm.complete(&system, &user, vision, cancel) {
            Ok(text) => text,
            Err(e) => {
                let msg = if e.to_ascii_lowercase().contains("cancelled") {
                    "AI request cancelled.".to_string()
                } else {
                    e
                };
                emit(GenerationProgress::Failed(msg.clone()));
                return Err(msg);
            }
        };
        if let Err(e) = check_cancel(cancel) {
            emit(GenerationProgress::Failed(e.clone()));
            return Err(e);
        }
        last_response = raw.clone();
        let mut spec = match parse_spec(&raw) {
            Ok(spec) => spec,
            Err(e) => {
                let reason = format!("Invalid AiFractalSpec JSON: {e}");
                if attempt < MAX_GENERATION_ATTEMPTS {
                    emit(GenerationProgress::AutoRepairing {
                        attempt: attempt + 1,
                        reason: reason.clone(),
                    });
                    last_reason = Some(reason);
                    continue;
                }
                emit(GenerationProgress::Failed(reason.clone()));
                return Err(reason);
            }
        };
        attach_request_metadata(&mut spec, request);
        if matches!(spec.mode, AiFractalMode::Genome(_))
            && match &spec.mode {
                AiFractalMode::Genome(g) => g.steps.is_empty(),
                _ => false,
            }
        {
            let reason =
                "Genome has no fold steps; provide 4 to 12 enabled steps with finite parameters."
                    .to_string();
            if attempt < MAX_GENERATION_ATTEMPTS {
                emit(GenerationProgress::AutoRepairing {
                    attempt: attempt + 1,
                    reason: reason.clone(),
                });
                last_reason = Some(reason);
                continue;
            }
            emit(GenerationProgress::Failed(reason.clone()));
            return Err(reason);
        }
        if let AiFractalMode::CustomWgsl(w) = &spec.mode {
            emit(GenerationProgress::ValidatingWgsl { attempt });
            if let Err(diags) = super::sandbox::validate_static_and_naga(&w.wgsl_de, w.is_2d) {
                let reason = format_diagnostics(&diags);
                if attempt < MAX_GENERATION_ATTEMPTS {
                    emit(GenerationProgress::AutoRepairing {
                        attempt: attempt + 1,
                        reason: reason.clone(),
                    });
                    last_reason = Some(reason);
                    continue;
                }
                emit(GenerationProgress::Failed(reason.clone()));
                return Err(reason);
            }
        }
        if let Err(e) = check_cancel(cancel) {
            emit(GenerationProgress::Failed(e.clone()));
            return Err(e);
        }
        emit(GenerationProgress::CompilingPipeline { attempt });
        emit(GenerationProgress::ProbingRender { attempt });
        let probe_result = probe.probe(&spec, cancel);
        match probe_result {
            Ok(report) => {
                if let Some(pos) = report.suggested_camera_pos {
                    spec.camera.pos = pos;
                    spec.camera.sanitize();
                }
                if report.verdict == ProbeVerdict::Pass {
                    spec.sanitize();
                    emit(GenerationProgress::Succeeded(spec.clone()));
                    return Ok(spec);
                }
                let reason = report.diagnosis();
                if attempt < MAX_GENERATION_ATTEMPTS {
                    emit(GenerationProgress::AutoRepairing {
                        attempt: attempt + 1,
                        reason: reason.clone(),
                    });
                    last_reason = Some(reason);
                    continue;
                }
                emit(GenerationProgress::Failed(reason.clone()));
                return Err(reason);
            }
            Err(e) => {
                let reason = if e.to_ascii_lowercase().contains("cancelled") {
                    "AI request cancelled.".to_string()
                } else {
                    format!("GPU validation failed: {e}")
                };
                if attempt < MAX_GENERATION_ATTEMPTS && !cancel.is_cancelled() {
                    emit(GenerationProgress::AutoRepairing {
                        attempt: attempt + 1,
                        reason: reason.clone(),
                    });
                    last_reason = Some(reason);
                    continue;
                }
                emit(GenerationProgress::Failed(reason.clone()));
                return Err(reason);
            }
        }
    }
    let reason = last_reason.unwrap_or_else(|| "Generation failed.".into());
    emit(GenerationProgress::Failed(reason.clone()));
    Err(reason)
}

/// Run the complete non-streaming generation loop with up to three attempts.
/// LLM work and retries are synchronous here; callers run this on a worker
/// thread. `probe` may block waiting for the main/render thread's protected
/// compile and 128x128 probe.
pub fn run_generation_loop(
    request: &GenerationRequest,
    llm: &mut dyn LlmClient,
    probe: &mut dyn ProbeRunner,
    cancel: &AiCancel,
    emit: &mut dyn FnMut(GenerationProgress),
) -> Result<AiFractalSpec, String> {
    run_generation_loop_with_guidance(request, llm, probe, cancel, &[], emit)
}

/// Run the generation loop with extra user guidance (priorities and notes
/// from earlier failed candidates) appended to each user prompt.
pub fn run_generation_loop_with_guidance(
    request: &GenerationRequest,
    llm: &mut dyn LlmClient,
    probe: &mut dyn ProbeRunner,
    cancel: &AiCancel,
    guidance: &[String],
    emit: &mut dyn FnMut(GenerationProgress),
) -> Result<AiFractalSpec, String> {
    run_generation_loop_inner(request, llm, probe, cancel, guidance, emit, None)
}

/// Spawn a background generation worker. Progress events (including
/// `Succeeded(spec)` / `Failed`) arrive on the returned receiver. The worker
/// requests protected GPU probes through `probe_tx`.
pub fn spawn_generation_worker(
    request: GenerationRequest,
    settings: GenerationSettings,
    probe_tx: Sender<ProbeRequest>,
    vision_png: Option<Vec<u8>>,
    cancel: AiCancel,
) -> Receiver<GenerationProgress> {
    let (tx, rx) = channel::<GenerationProgress>();
    std::thread::spawn(move || {
        let guidance = settings.guidance.clone();
        let model = settings.model.clone();
        let mut llm = HttpLlmClient { settings };
        let mut probe = ChannelProbeRunner {
            tx: probe_tx,
            timeout: Duration::from_secs(45),
        };
        let mut emit = |mut progress: GenerationProgress| {
            if let GenerationProgress::Succeeded(spec) = &mut progress {
                spec.model = model.clone();
                spec.sanitize();
            }
            let _ = tx.send(progress);
        };
        let _ = run_generation_loop_inner(
            &request,
            &mut llm,
            &mut probe,
            &cancel,
            &guidance,
            &mut emit,
            vision_png.as_deref(),
        );
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shaders::WgslDiagnostic;
    use std::collections::VecDeque;

    struct MockLlm {
        replies: VecDeque<String>,
        prompts: Vec<(String, String, bool)>,
    }

    impl LlmClient for MockLlm {
        fn complete(
            &mut self,
            system: &str,
            user: &str,
            vision_png: Option<&[u8]>,
            _cancel: &AiCancel,
        ) -> Result<String, String> {
            self.prompts
                .push((system.to_string(), user.to_string(), vision_png.is_some()));
            self.replies
                .pop_front()
                .ok_or_else(|| "mock LLM ran out of replies".into())
        }
    }

    struct MockProbe {
        reports: VecDeque<ProbeReport>,
        calls: usize,
    }

    impl ProbeRunner for MockProbe {
        fn probe(
            &mut self,
            _spec: &AiFractalSpec,
            _cancel: &AiCancel,
        ) -> Result<ProbeReport, String> {
            self.calls += 1;
            Ok(self.reports.pop_front().unwrap_or_default())
        }
    }

    fn custom_spec(code: &str, name: &str) -> AiFractalSpec {
        AiFractalSpec {
            id: "mock-custom".into(),
            name: name.into(),
            mode: AiFractalMode::CustomWgsl(WgslDeSpec {
                wgsl_de: code.into(),
                is_2d: false,
                ..WgslDeSpec::default()
            }),
            ..AiFractalSpec::default()
        }
    }

    fn clean_snippet() -> &'static str {
        "fn ai_fractal_de(p_in: vec3<f32>, u: AiParams) -> vec2<f32> {\n    let d = length(p_in) - 1.25;\n    return vec2<f32>(d * 0.65, clamp(0.5 + p_in.y * 0.1, 0.0, 1.0));\n}\n"
    }

    #[test]
    fn fences_are_stripped_and_specs_are_sanitized() {
        let mut spec = AiFractalSpec {
            id: "Test World!".into(),
            ..Default::default()
        };
        spec.camera.fov_deg = 9999.0;
        spec.camera.pos = [9999.0, 0.0, 0.0];
        let text = format!("```json\n{}\n```", serde_json::to_string(&spec).unwrap());
        let parsed = parse_spec(&text).unwrap();
        assert!(parsed.camera.pos[0] <= 100.0);
        assert!(parsed.camera.fov_deg <= 110.0);
        assert!(!parsed.id.is_empty());
        assert_eq!(
            strip_markdown_fences("```json\n{\"a\":1}\n```"),
            "{\"a\":1}"
        );
        assert!(parse_spec("not json").is_err());
        let mut bad = AiFractalSpec::default();
        bad.camera.fov_deg = f32::NAN;
        bad.sanitize();
        assert!(bad.camera.fov_deg.is_finite());
    }

    #[test]
    fn repair_loop_applies_validation_and_probe_feedback() {
        let invalid = custom_spec(
            "fn ai_fractal_de(p_in: vec3<f32>, u: AiParams) -> vec2<f32> {\n    let x = ;\n    return vec2<f32>(x, 0.0);\n}\n",
            "Broken",
        );
        let void = custom_spec(clean_snippet(), "Void");
        let good = custom_spec(clean_snippet(), "Good");
        let mut llm = MockLlm {
            replies: VecDeque::from([
                serde_json::to_string(&invalid).unwrap(),
                serde_json::to_string(&void).unwrap(),
                serde_json::to_string(&good).unwrap(),
            ]),
            prompts: Vec::new(),
        };
        let mut probe = MockProbe {
            reports: VecDeque::from([
                ProbeReport {
                    hit_rate: 0.01,
                    verdict: ProbeVerdict::EmptyVoid,
                    ..ProbeReport::default()
                },
                ProbeReport {
                    hit_rate: 0.55,
                    luma_stddev: 0.2,
                    verdict: ProbeVerdict::Pass,
                    ..ProbeReport::default()
                },
            ]),
            calls: 0,
        };
        let request = GenerationRequest::Invent {
            prompt: "test".into(),
            mode: AiFractalMode::CustomWgsl(WgslDeSpec::default()),
        };
        let cancel = AiCancel::new();
        let mut progress = Vec::new();
        let spec = run_generation_loop_with_guidance(
            &request,
            &mut llm,
            &mut probe,
            &cancel,
            &["Prefer bilateral symmetry.".to_string()],
            &mut |p| progress.push(p),
        )
        .expect("third attempt must succeed");
        assert_eq!(spec.name, "Good");
        assert_eq!(llm.prompts.len(), 3);
        assert!(llm.prompts[0].1.contains("Prefer bilateral symmetry."));
        assert_eq!(probe.calls, 2);
        assert!(llm.prompts[1].1.contains("AUTO-REPAIR REQUIRED"));
        assert!(llm.prompts[1].1.contains("line "));
        assert!(llm.prompts[2].1.contains("AUTO-REPAIR REQUIRED"));
        assert!(llm.prompts[2].1.contains("Only"));
        assert!(progress
            .iter()
            .any(|p| matches!(p, GenerationProgress::AutoRepairing { attempt: 2, .. })));
        assert!(progress
            .iter()
            .any(|p| matches!(p, GenerationProgress::AutoRepairing { attempt: 3, .. })));
        assert!(matches!(
            progress.last(),
            Some(GenerationProgress::Succeeded(_))
        ));
    }

    #[test]
    fn cancel_stops_before_querying() {
        struct NeverLlm;
        impl LlmClient for NeverLlm {
            fn complete(
                &mut self,
                _system: &str,
                _user: &str,
                _vision_png: Option<&[u8]>,
                _cancel: &AiCancel,
            ) -> Result<String, String> {
                panic!("cancelled request must not call the LLM");
            }
        }
        struct NeverProbe;
        impl ProbeRunner for NeverProbe {
            fn probe(
                &mut self,
                _spec: &AiFractalSpec,
                _cancel: &AiCancel,
            ) -> Result<ProbeReport, String> {
                panic!("cancelled request must not probe");
            }
        }
        let cancel = AiCancel::new();
        cancel.cancel();
        let request = GenerationRequest::Invent {
            prompt: "x".into(),
            mode: AiFractalMode::Genome(FoldStackSpec::default()),
        };
        let mut progress = Vec::new();
        let err = run_generation_loop(
            &request,
            &mut NeverLlm,
            &mut NeverProbe,
            &cancel,
            &mut |p| progress.push(p),
        )
        .unwrap_err();
        assert!(err.to_lowercase().contains("cancelled"));
        assert!(matches!(
            progress.last(),
            Some(GenerationProgress::Failed(_))
        ));
    }

    #[test]
    fn diagnostic_format_is_snippet_relative_and_readable() {
        let text = format_diagnostics(&[WgslDiagnostic {
            line: 3,
            column: 7,
            message: "unexpected token".into(),
        }]);
        assert!(text.contains("line 3, column 7: unexpected token"));
    }
}
