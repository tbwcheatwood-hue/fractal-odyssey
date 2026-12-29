//! Optional real-model evaluation for the AI Fractal Lab.
//!
//! Run against a local LM Studio or Ollama endpoint:
//!   cargo run --release --example ai_eval -- --base http://127.0.0.1:1234/v1 --model qwen2.5
//!
//! It sends a small fixed prompt set through the same prompt builder, parser,
//! retry loop, WGSL checks and GPU probe as the app. It prints the valid rate,
//! repair count and probe pass rate. It uses a real model and a real local GPU;
//! it never fakes a probe result. Network access stays loopback unless --remote
//! is given explicitly.

use fractal_odyssey::ai::{AiCancel, AiProvider};
use fractal_odyssey::ai_fractal::generator::{
    run_generation_loop, GenerationSettings, HttpLlmClient, ProbeRunner,
};
use fractal_odyssey::ai_fractal::schema::{
    AiFractalMode, AiFractalSpec, FoldStackSpec, GenerationProgress, GenerationRequest,
    ProbeReport, WgslDeSpec,
};
use fractal_odyssey::ai_fractal::wgsl_template;
use fractal_odyssey::export::ExportDevice;
use fractal_odyssey::gpu::LiveRenderer;
use fractal_odyssey::model::ScenePreset;

struct GpuProbe<'a> {
    renderer: &'a mut LiveRenderer,
    base: ScenePreset,
    attempts: u32,
    passes: u32,
}

impl ProbeRunner for GpuProbe<'_> {
    fn probe(&mut self, spec: &AiFractalSpec, cancel: &AiCancel) -> Result<ProbeReport, String> {
        if cancel.is_cancelled() {
            return Err("AI request cancelled.".into());
        }
        let source = wgsl_template::source_for_spec(spec)?;
        let mut scene = self.base.clone();
        spec.apply_to_scene(&mut scene);
        scene.validate();
        self.attempts += 1;
        let report = self.renderer.probe_ai_source(&source, &scene)?;
        if report.verdict.is_pass() {
            self.passes += 1;
        }
        Ok(report)
    }
}

fn prompt_set() -> Vec<(&'static str, AiFractalMode)> {
    vec![
        (
            "Bioluminescent coral cathedral on a dark sea floor",
            AiFractalMode::Genome(FoldStackSpec::default()),
        ),
        (
            "Frozen glass lotus garden with sharp crystal petals",
            AiFractalMode::Genome(FoldStackSpec::default()),
        ),
        (
            "Brass clockwork apollonian vault with orbiting rings",
            AiFractalMode::CustomWgsl(WgslDeSpec {
                is_2d: false,
                ..WgslDeSpec::default()
            }),
        ),
        (
            "Violet folded Sierpinski tetrahedron in space",
            AiFractalMode::CustomWgsl(WgslDeSpec {
                is_2d: false,
                ..WgslDeSpec::default()
            }),
        ),
    ]
}

fn main() {
    let mut base =
        std::env::var("FRACTAL_AI_EVAL_BASE").unwrap_or_else(|_| "http://127.0.0.1:1234/v1".into());
    let mut model = std::env::var("FRACTAL_AI_EVAL_MODEL").unwrap_or_else(|_| "local-model".into());
    let mut provider = AiProvider::LmStudio;
    let mut allow_remote = false;
    let mut ca_cert_path: Option<String> = None;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--base" if i + 1 < args.len() => {
                i += 1;
                base = args[i].clone();
            }
            "--model" if i + 1 < args.len() => {
                i += 1;
                model = args[i].clone();
            }
            "--provider" if i + 1 < args.len() => {
                i += 1;
                provider = match args[i].to_ascii_lowercase().as_str() {
                    "ollama" => AiProvider::Ollama,
                    _ => AiProvider::LmStudio,
                };
            }
            "--ca" if i + 1 < args.len() => {
                i += 1;
                ca_cert_path = Some(args[i].clone());
            }
            "--remote" => allow_remote = true,
            "--help" | "-h" => {
                println!("Usage: ai_eval [--base URL] [--model NAME] [--provider lmstudio|ollama] [--ca FILE.pem] [--remote]");
                return;
            }
            _ => {}
        }
        i += 1;
    }

    let device = match ExportDevice::new(0) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("Cannot run AI evaluation without a GPU adapter: {e}");
            std::process::exit(1);
        }
    };
    let mut renderer = LiveRenderer::new(
        &device.device,
        &device.queue,
        device.info.clone(),
        wgpu::TextureFormat::Rgba8Unorm,
        None,
    );
    let settings = GenerationSettings {
        provider,
        base_url: base.clone(),
        model: model.clone(),
        api_key: String::new(),
        timeout_s: 180,
        allow_remote,
        ca_cert_path,
        guidance: Vec::new(),
    };
    let prompts = prompt_set();
    let total = prompts.len();
    let mut valid = 0usize;
    let mut repairs = 0u32;
    let mut probe_attempts = 0u32;
    let mut probe_passes = 0u32;
    for (n, (prompt, mode)) in prompts.into_iter().enumerate() {
        let request = GenerationRequest::Invent {
            prompt: prompt.into(),
            mode,
        };
        let mut llm = HttpLlmClient {
            settings: settings.clone(),
        };
        // Probe access is not needed through the trait object for the LLM.
        let mut probe = GpuProbe {
            renderer: &mut renderer,
            base: ScenePreset::default(),
            attempts: 0,
            passes: 0,
        };
        let cancel = AiCancel::new();
        let mut case_repairs = 0u32;
        let mut emit = |ev: GenerationProgress| {
            if matches!(ev, GenerationProgress::AutoRepairing { .. }) {
                case_repairs += 1;
            }
        };
        let result = run_generation_loop(&request, &mut llm, &mut probe, &cancel, &mut emit);
        repairs += case_repairs;
        probe_attempts += probe.attempts;
        probe_passes += probe.passes;
        match result {
            Ok(spec) => {
                valid += 1;
                println!(
                    "[{}/{total}] OK {} · {} · repairs {case_repairs}",
                    n + 1,
                    spec.name,
                    spec.mode_label()
                );
            }
            Err(e) => println!("[{}/{total}] FAIL {e}", n + 1),
        }
    }
    let valid_rate = valid as f32 / total as f32 * 100.0;
    let probe_rate = if probe_attempts == 0 {
        0.0
    } else {
        probe_passes as f32 / probe_attempts as f32 * 100.0
    };
    println!(
        "Summary: valid {valid}/{total} ({valid_rate:.0}%) · repairs {repairs} · probe pass {probe_passes}/{probe_attempts} ({probe_rate:.0}%) · endpoint {}",
        fractal_odyssey::ai::endpoint_host_label(&base)
    );
    let _ = model;
    if valid == 0 {
        std::process::exit(1);
    }
}
