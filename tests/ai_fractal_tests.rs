//! Headless verification for the AI Fractal Lab.
//!
//! These tests never contact a live LLM, open a network socket, or require a
//! physical GPU. Every check runs against the static gate, naga, pure probe
//! math, mock workers, and local JSON persistence.

use fractal_odyssey::ai::AiCancel;
use fractal_odyssey::ai_fractal::generator::{self, LlmClient, ProbeRunner};
use fractal_odyssey::ai_fractal::genome;
use fractal_odyssey::ai_fractal::persistence;
use fractal_odyssey::ai_fractal::presets;
use fractal_odyssey::ai_fractal::probe::{self, ProbeSample};
use fractal_odyssey::ai_fractal::prompts;
use fractal_odyssey::ai_fractal::sandbox;
use fractal_odyssey::ai_fractal::schema::*;
use fractal_odyssey::ai_fractal::wgsl_template;
use fractal_odyssey::model::ScenePreset;
use fractal_odyssey::shaders::validate_wgsl;
use std::collections::VecDeque;

fn expect_clean_static(src: &str) {
    if let Err(diags) = sandbox::validate_static(src, false) {
        panic!("expected clean snippet, got {diags:?}");
    }
}

fn assert_structured_error<T: std::fmt::Debug>(
    res: Result<T, Vec<fractal_odyssey::shaders::WgslDiagnostic>>,
) {
    let diags = res.expect_err("snippet must be rejected");
    assert!(!diags.is_empty(), "diagnostics must not be empty");
    for d in &diags {
        assert!(d.line >= 1, "line must be 1-based: {d:?}");
        assert!(d.column >= 1, "column must be 1-based: {d:?}");
        assert!(
            !d.message.trim().is_empty(),
            "message must be non-empty: {d:?}"
        );
    }
}

fn wrap_3d(body: &str) -> String {
    format!(
        "fn ai_fractal_de(p_in: vec3<f32>, u: AiParams) -> vec2<f32> {{\n{body}\n    return vec2<f32>(length(p_in) - 1.0, 0.5);\n}}\n"
    )
}

// ---------------------------------------------------------------------------
// 1. Static safety gate
// ---------------------------------------------------------------------------

#[test]
fn static_gate_rejects_forbidden_constructs_and_bad_loops() {
    let forbidden = [
        ("while", wrap_3d("    while (true) { let q = p_in; }")),
        ("loop", wrap_3d("    loop { let q = p_in; }")),
        (
            "@group",
            "@group(0) fn ai_fractal_de(p_in: vec3<f32>, u: AiParams) -> vec2<f32> { return vec2<f32>(0.0, 0.0); }".into(),
        ),
        (
            "@binding",
            "@binding(0) fn ai_fractal_de(p_in: vec3<f32>, u: AiParams) -> vec2<f32> { return vec2<f32>(0.0, 0.0); }".into(),
        ),
        (
            "@fragment",
            "@fragment fn ai_fractal_de(p_in: vec3<f32>, u: AiParams) -> vec2<f32> { return vec2<f32>(0.0, 0.0); }".into(),
        ),
        (
            "storage",
            "var<storage> buf: array<f32>;\nfn ai_fractal_de(p_in: vec3<f32>, u: AiParams) -> vec2<f32> { return vec2<f32>(0.0, 0.0); }".into(),
        ),
        (
            "texture_",
            wrap_3d("    let q = texture_foo(p_in);"),
        ),
        (
            "loop bound 64",
            wrap_3d("    for (var i = 0; i < 64; i = i + 1) { let q = p_in; }"),
        ),
        (
            "loop bound u.max_iter + 1",
            wrap_3d("    for (var i = 0; i < u.max_iter + 1; i = i + 1) { let q = p_in; }"),
        ),
    ];
    for (label, src) in forbidden {
        let err = sandbox::validate_static(&src, false)
            .expect_err(&format!("{label} must be rejected by the static gate"));
        assert!(!err.is_empty(), "{label}: diagnostics must not be empty");
        assert!(
            err.iter()
                .all(|d| d.line >= 1 && d.column >= 1 && !d.message.is_empty()),
            "{label}: diagnostics must be structured: {err:?}"
        );
    }
}

#[test]
fn static_gate_accepts_clean_bounded_function_and_enforces_size_cap() {
    expect_clean_static(&wrap_3d(
        "    let power = clamp(u.p0.x, 2.0, 8.0);\n    for (var i = 0; i < 16; i = i + 1) {\n        let q = p_in * power;\n    }",
    ));
    // u.max_iter is the one accepted non-literal bound.
    expect_clean_static(&wrap_3d(
        "    for (var i = 0; i < u.max_iter; i = i + 1) { let q = p_in; }",
    ));
    // A 2D snippet accepts its own required signature.
    if let Err(d) = sandbox::validate_static(
        "fn ai_fractal_2d(c: vec2<f32>, u: AiParams) -> vec2<f32> { return vec2<f32>(c.x, clamp(c.y, 0.0, 1.0)); }",
        true,
    ) {
        panic!("valid 2D snippet rejected: {d:?}");
    }
    let padding = "x".repeat(9000);
    let huge = wrap_3d(&format!("    let pad = \"{padding}\";"));
    assert_structured_error(sandbox::validate_static(&huge, false));
}

// ---------------------------------------------------------------------------
// 2. Headless naga validation and snippet-relative diagnostics
// ---------------------------------------------------------------------------

#[test]
fn genome_shader_is_valid_end_to_end_with_naga() {
    let source = wgsl_template::assemble_genome();
    assert!(
        source.contains("fn genome_de"),
        "genome interpreter missing"
    );
    assert!(source.contains("fn cs_main"), "entry point missing");
    if let Err(diags) = validate_wgsl(&source) {
        panic!("assembled genome shader failed naga: {diags:?}");
    }
}

#[test]
fn all_four_few_shot_examples_pass_static_gate_and_naga() {
    let examples = prompts::few_shot_wgsl_examples();
    assert_eq!(examples.len(), 4, "four built-in WGSL examples required");
    for (i, example) in examples.iter().enumerate() {
        let assembled = sandbox::validate_static_and_naga(example, false)
            .unwrap_or_else(|diags| panic!("example {i} rejected: {diags:?}"));
        assert!(
            assembled.source.contains("fn custom_de"),
            "example {i} did not assemble into the 3D host"
        );
        if let Err(diags) = validate_wgsl(&assembled.source) {
            panic!("example {i} failed naga validation: {diags:?}");
        }
        let assembled_direct = wgsl_template::assemble(example, false)
            .unwrap_or_else(|e| panic!("example {i} failed to assemble directly: {e}"));
        if let Err(diags) = validate_wgsl(&assembled_direct.source) {
            panic!("example {i} direct assemble failed naga: {diags:?}");
        }
    }
}

#[test]
fn broken_wgsl_reports_snippet_relative_structured_diagnostic() {
    let broken = "fn ai_fractal_de(p_in: vec3<f32>, u: AiParams) -> vec2<f32> {\n    let x = ;\n    return vec2<f32>(x, 0.0);\n}\n";
    let diags = match sandbox::validate_static_and_naga(broken, false) {
        Ok(_) => panic!("broken WGSL must fail naga validation"),
        Err(diags) => diags,
    };
    assert!(!diags.is_empty());
    let first = &diags[0];
    assert_eq!(
        first.line, 2,
        "naga error must be relative to the snippet, not the host template: {diags:?}"
    );
    assert!(first.column >= 1, "column must be 1-based: {diags:?}");
    assert!(!first.message.trim().is_empty());
}

// ---------------------------------------------------------------------------
// 3. Probe verdicts and camera backoff math
// ---------------------------------------------------------------------------

fn sample(hit: bool, ray_dist: f32, luma: f32, nan: bool, step: f32) -> ProbeSample {
    ProbeSample {
        hit,
        ray_dist,
        step_count: step,
        luma,
        nan,
    }
}

#[test]
fn probe_verdicts_follow_thresholds_and_precedence() {
    // Empty samples and fewer than 5% hits are EmptyVoid.
    assert_eq!(probe::evaluate_probe(&[]).verdict, ProbeVerdict::EmptyVoid);
    let misses: Vec<ProbeSample> = (0..100)
        .map(|i| sample(false, 56.0, 0.1 + (i % 5) as f32 * 0.15, false, 30.0))
        .collect();
    let empty = probe::evaluate_probe(&misses);
    assert_eq!(empty.verdict, ProbeVerdict::EmptyVoid);
    assert!(empty.hit_rate < 0.05);

    // More than 1% NaN samples wins, even if the image also looks empty/flat.
    let mut nan_samples: Vec<ProbeSample> = (0..100)
        .map(|i| sample(i % 2 == 0, 2.0, 0.1 + (i % 5) as f32 * 0.15, false, 10.0))
        .collect();
    nan_samples[0].nan = true;
    nan_samples[1].nan = true;
    let nan = probe::evaluate_probe(&nan_samples);
    assert_eq!(nan.verdict, ProbeVerdict::NanOrInf);
    assert!(nan.nan_rate > 0.01);

    // Almost every ray hits very close geometry: CameraInside.
    let inside_samples: Vec<ProbeSample> = (0..100)
        .map(|i| {
            sample(
                true,
                0.01 + (i % 3) as f32 * 0.01,
                0.1 + (i % 5) as f32 * 0.15,
                false,
                8.0,
            )
        })
        .collect();
    let inside = probe::evaluate_probe(&inside_samples);
    assert_eq!(inside.verdict, ProbeVerdict::CameraInside);
    assert!(inside.hit_rate > 0.95 && inside.median_ray_dist < 0.05);

    // Enough hits but near-constant luma: FlatImage.
    let flat_samples: Vec<ProbeSample> = (0..100)
        .map(|i| sample(i < 60, 2.0, 0.4, false, 12.0))
        .collect();
    let flat = probe::evaluate_probe(&flat_samples);
    assert_eq!(flat.verdict, ProbeVerdict::FlatImage);
    assert!(flat.luma_stddev < 0.015);

    // Healthy mix with varied contrast and no NaNs: Pass.
    let healthy: Vec<ProbeSample> = (0..100)
        .map(|i| {
            sample(
                i < 60,
                1.5 + (i % 10) as f32 * 0.1,
                0.1 + (i % 5) as f32 * 0.18,
                false,
                14.0,
            )
        })
        .collect();
    let pass = probe::evaluate_probe(&healthy);
    assert_eq!(pass.verdict, ProbeVerdict::Pass);
    assert!(pass.hit_rate >= 0.05 && pass.hit_rate <= 0.95);
    assert!(pass.luma_stddev >= 0.015);
    assert!(pass.nan_rate <= 0.01);
}

#[test]
fn camera_backoff_candidates_follow_target_view_ray_distances() {
    let hint = AiCameraHint {
        pos: [0.0, 0.0, 1.0],
        target: [0.0, 0.0, 0.0],
        fov_deg: 60.0,
    };
    let candidates = probe::camera_backoff_candidates(&hint);
    assert_eq!(candidates.len(), 4);
    let expected = [2.5f32, 4.5, 7.5, 12.0];
    for (i, (candidate, dist)) in candidates.iter().zip(expected).enumerate() {
        assert!(
            candidate.iter().all(|v| v.is_finite()),
            "candidate {i} must be finite: {candidate:?}"
        );
        assert!(
            (candidate[0]).abs() < 1.0e-5,
            "x should stay 0: {candidate:?}"
        );
        assert!(
            (candidate[1]).abs() < 1.0e-5,
            "y should stay 0: {candidate:?}"
        );
        assert!(
            (candidate[2] - dist).abs() < 1.0e-5,
            "candidate {i} should sit {dist} behind the target along +Z: {candidate:?}"
        );
    }

    // General direction: every candidate is exactly dist from target along
    // -normalize(target - pos), i.e. past the camera away from the target.
    let hint = AiCameraHint {
        pos: [2.0, 0.0, 0.0],
        target: [0.0, 0.0, 0.0],
        fov_deg: 60.0,
    };
    let candidates = probe::camera_backoff_candidates(&hint);
    assert_eq!(candidates.len(), 4);
    for (candidate, dist) in candidates.iter().zip(expected) {
        let len = (candidate[0] * candidate[0]
            + candidate[1] * candidate[1]
            + candidate[2] * candidate[2])
            .sqrt();
        assert!(
            (len - dist).abs() < 1.0e-4,
            "candidate {candidate:?} not at {dist}"
        );
        assert!(candidate[0] > 0.0 && candidate[1].abs() < 1.0e-5 && candidate[2].abs() < 1.0e-5);
    }
}

// ---------------------------------------------------------------------------
// 4. Auto-repair retry loop with mock LLM and mock probe
// ---------------------------------------------------------------------------

struct MockLlm {
    replies: VecDeque<String>,
    calls: Vec<(String, String, bool)>,
}

impl LlmClient for MockLlm {
    fn complete(
        &mut self,
        system: &str,
        user: &str,
        vision_png: Option<&[u8]>,
        _cancel: &AiCancel,
    ) -> Result<String, String> {
        self.calls
            .push((system.to_string(), user.to_string(), vision_png.is_some()));
        self.replies
            .pop_front()
            .ok_or_else(|| "mock LLM ran out of replies".into())
    }
}

struct MockProbe {
    reports: VecDeque<ProbeReport>,
    calls: usize,
    seen_ids: Vec<String>,
}

impl ProbeRunner for MockProbe {
    fn probe(&mut self, spec: &AiFractalSpec, _cancel: &AiCancel) -> Result<ProbeReport, String> {
        self.calls += 1;
        self.seen_ids.push(spec.id.clone());
        Ok(self.reports.pop_front().unwrap_or_default())
    }
}

fn custom_spec(code: &str, name: &str) -> AiFractalSpec {
    AiFractalSpec {
        id: format!("mock-{}", name.to_lowercase()),
        name: name.into(),
        mode: AiFractalMode::CustomWgsl(WgslDeSpec {
            wgsl_de: code.into(),
            is_2d: false,
            max_iter: 16,
            step_fudge: 0.85,
            sliders: Vec::new(),
        }),
        ..AiFractalSpec::default()
    }
}

fn clean_custom_snippet() -> &'static str {
    "fn ai_fractal_de(p_in: vec3<f32>, u: AiParams) -> vec2<f32> {\n    let d = length(p_in) - 1.25;\n    return vec2<f32>(d * 0.65, clamp(0.5 + p_in.y * 0.1, 0.0, 1.0));\n}\n"
}

#[test]
fn auto_repair_loop_survives_naga_error_then_empty_probe() {
    let invalid_code = "fn ai_fractal_de(p_in: vec3<f32>, u: AiParams) -> vec2<f32> {\n    let x = ;\n    return vec2<f32>(x, 0.0);\n}\n";
    // Capture the exact snippet-relative naga diagnostic used on attempt 1.
    let invalid_diags = sandbox::validate_static_and_naga(invalid_code, false)
        .expect_err("attempt 1 snippet must fail naga");
    let invalid_reason = invalid_diags
        .iter()
        .map(|d| format!("line {}, column {}: {}", d.line, d.column, d.message))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        invalid_reason.contains("line 2"),
        "unexpected naga reason: {invalid_reason}"
    );

    let void_report = ProbeReport {
        hit_rate: 0.01,
        verdict: ProbeVerdict::EmptyVoid,
        ..ProbeReport::default()
    };
    let void_reason = void_report.diagnosis();
    assert!(
        void_reason.contains("Only 1.0%"),
        "unexpected diagnosis: {void_reason}"
    );

    let invalid = custom_spec(invalid_code, "Broken");
    let void_spec = custom_spec(clean_custom_snippet(), "Void");
    let good_spec = custom_spec(clean_custom_snippet(), "Good Result");

    let mut llm = MockLlm {
        replies: VecDeque::from([
            serde_json::to_string(&invalid).unwrap(),
            serde_json::to_string(&void_spec).unwrap(),
            serde_json::to_string(&good_spec).unwrap(),
        ]),
        calls: Vec::new(),
    };
    let mut mock_probe = MockProbe {
        reports: VecDeque::from([
            void_report,
            ProbeReport {
                hit_rate: 0.55,
                avg_steps: 14.0,
                luma_stddev: 0.2,
                verdict: ProbeVerdict::Pass,
                ..ProbeReport::default()
            },
        ]),
        calls: 0,
        seen_ids: Vec::new(),
    };
    let request = GenerationRequest::Invent {
        prompt: "a luminous coral cathedral".into(),
        mode: AiFractalMode::CustomWgsl(WgslDeSpec::default()),
    };
    let cancel = AiCancel::new();
    let mut events: Vec<GenerationProgress> = Vec::new();
    let mut emit = |p: GenerationProgress| events.push(p);

    let spec =
        generator::run_generation_loop(&request, &mut llm, &mut mock_probe, &cancel, &mut emit)
            .expect("attempt 3 must succeed after repair");

    assert_eq!(spec.name, "Good Result");
    assert_eq!(spec.id, "mock-good-result");
    assert_eq!(llm.calls.len(), 3, "exactly three LLM attempts");
    assert_eq!(mock_probe.calls, 2, "probe runs only after WGSL validates");
    assert_eq!(mock_probe.seen_ids, vec!["mock-void", "mock-good-result"]);
    assert!(llm.calls.iter().all(|(_, _, vision)| !*vision));

    // Attempt 2 must receive the exact naga diagnostic from attempt 1.
    let second_user = &llm.calls[1].1;
    assert!(
        second_user.contains(&invalid_reason),
        "attempt 2 prompt is missing the naga diagnostic `{invalid_reason}`:\n{second_user}"
    );
    // Attempt 3 must receive the EmptyVoid probe diagnosis from attempt 2.
    let third_user = &llm.calls[2].1;
    assert!(
        third_user.contains(&void_reason),
        "attempt 3 prompt is missing the probe diagnosis `{void_reason}`:\n{third_user}"
    );

    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, GenerationProgress::AutoRepairing { .. }))
            .count(),
        2,
        "one repair event after the WGSL error and one after EmptyVoid"
    );
    assert!(events.iter().any(|e| matches!(
        e,
        GenerationProgress::AutoRepairing { attempt: 2, reason } if reason == &invalid_reason
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        GenerationProgress::AutoRepairing { attempt: 3, reason } if reason == &void_reason
    )));
    assert!(events
        .iter()
        .any(|e| matches!(e, GenerationProgress::ValidatingWgsl { attempt: 1 })));
    assert!(events
        .iter()
        .any(|e| matches!(e, GenerationProgress::ProbingRender { attempt: 3 })));
    assert!(matches!(
        events.last(),
        Some(GenerationProgress::Succeeded(s)) if s.name == "Good Result"
    ));
}

#[test]
fn cancelled_generation_never_calls_llm_or_probe() {
    struct NeverLlm;
    impl LlmClient for NeverLlm {
        fn complete(
            &mut self,
            _system: &str,
            _user: &str,
            _vision_png: Option<&[u8]>,
            _cancel: &AiCancel,
        ) -> Result<String, String> {
            panic!("cancelled generation must not call the LLM");
        }
    }
    struct NeverProbe;
    impl ProbeRunner for NeverProbe {
        fn probe(
            &mut self,
            _spec: &AiFractalSpec,
            _cancel: &AiCancel,
        ) -> Result<ProbeReport, String> {
            panic!("cancelled generation must not probe the GPU");
        }
    }
    let cancel = AiCancel::new();
    cancel.cancel();
    let request = GenerationRequest::Invent {
        prompt: "cancelled".into(),
        mode: AiFractalMode::Genome(FoldStackSpec::default()),
    };
    let mut events = Vec::new();
    let err = generator::run_generation_loop(
        &request,
        &mut NeverLlm,
        &mut NeverProbe,
        &cancel,
        &mut |p| events.push(p),
    )
    .expect_err("pre-cancelled request must fail");
    assert!(
        err.to_lowercase().contains("cancelled"),
        "unexpected error: {err}"
    );
    assert!(matches!(events.last(), Some(GenerationProgress::Failed(_))));
}

// ---------------------------------------------------------------------------
// 5. Persistence, clamping and genome interpolation
// ---------------------------------------------------------------------------

fn sample_genome_spec() -> AiFractalSpec {
    AiFractalSpec {
        id: "Coral Cathedral!".into(),
        name: "  Coral Cathedral  ".into(),
        description: "A luminous vault of folds".into(),
        prompt: "bioluminescent coral cathedral".into(),
        parent_ids: vec!["Parent One".into(), "  ".into()],
        mode: AiFractalMode::Genome(FoldStackSpec {
            steps: vec![
                FoldStep {
                    op: FoldOpKind::KaleidoFold,
                    params: [1.2, 0.4, 8.0, 0.0],
                    vec_arg: [0.0, 0.0, 0.0, 0.0],
                    enabled: true,
                },
                FoldStep {
                    op: FoldOpKind::Twist,
                    params: [0.5, 0.2, 0.0, 0.0],
                    vec_arg: [0.0, 1.0, 0.0, 0.0],
                    enabled: true,
                },
            ],
            ..FoldStackSpec::default()
        }),
        camera: AiCameraHint {
            pos: [0.0, 0.55, 4.2],
            target: [0.0, 0.0, 0.0],
            fov_deg: 62.0,
        },
        ..AiFractalSpec::default()
    }
}

fn sample_custom_spec() -> AiFractalSpec {
    AiFractalSpec {
        id: "Bioluminescent Coral".into(),
        name: "Bioluminescent Coral".into(),
        description: "A custom folded DE".into(),
        prompt: "turn the coral into glass".into(),
        parent_ids: vec!["Coral Cathedral!".into()],
        mode: AiFractalMode::CustomWgsl(WgslDeSpec {
            wgsl_de: clean_custom_snippet().into(),
            is_2d: false,
            max_iter: 14,
            step_fudge: 0.9,
            sliders: vec![
                DynamicSliderSpec {
                    slot: 0,
                    name: "Fold Scale".into(),
                    min: 0.5,
                    max: 2.0,
                    default: 1.2,
                    value: 1.4,
                },
                DynamicSliderSpec {
                    slot: 5,
                    name: "Glow".into(),
                    min: 0.0,
                    max: 1.0,
                    default: 0.5,
                    value: 0.75,
                },
            ],
        }),
        ..AiFractalSpec::default()
    }
}

#[test]
fn specs_round_trip_json_and_sanitize_both_modes() {
    for original in [sample_genome_spec(), sample_custom_spec()] {
        let mut spec = original;
        spec.sanitize();
        let json = serde_json::to_string(&spec).expect("serialize spec");
        let back: AiFractalSpec = serde_json::from_str(&json).expect("deserialize spec");
        assert_eq!(back, spec, "JSON round-trip must preserve sanitized spec");
        let reparsed =
            generator::parse_spec(&format!("```json\n{json}\n```")).expect("parse fenced JSON");
        assert_eq!(reparsed, spec);
        // Serialization remains stable after a second round trip.
        let again = serde_json::to_string(&reparsed).expect("re-serialize spec");
        let back_again: AiFractalSpec = serde_json::from_str(&again).expect("re-deserialize");
        assert_eq!(back_again, spec);
    }

    // Out-of-range values are clamped by sanitize.
    let mut raw = AiFractalSpec {
        id: "Bad Id !!!".into(),
        name: "   ".into(),
        parent_ids: vec!["A B".into(), "   ".into()],
        ..AiFractalSpec::default()
    };
    raw.mode = AiFractalMode::CustomWgsl(WgslDeSpec {
        wgsl_de: clean_custom_snippet().into(),
        is_2d: false,
        max_iter: 999,
        step_fudge: 99.0,
        sliders: vec![
            DynamicSliderSpec {
                slot: 99,
                name: "  ".into(),
                min: 2.0,
                max: 1.0,
                default: 500.0,
                value: f32::NAN,
            },
            DynamicSliderSpec {
                slot: 0,
                name: "Duplicate slot".into(),
                min: 0.0,
                max: 1.0,
                default: 0.5,
                value: 0.5,
            },
        ],
    });
    raw.camera.pos = [9999.0, -9999.0, f32::NAN];
    raw.camera.target = [0.0, f32::INFINITY, 0.0];
    raw.camera.fov_deg = 5000.0;
    raw.palette.base_rgb = [f32::NAN, 99.0, -5.0];
    raw.sanitize();

    assert_eq!(raw.id, "bad-id");
    assert_eq!(raw.name, "AI Fractal", "empty names get a fallback");
    assert_eq!(raw.parent_ids, vec!["a-b"]);
    assert!(raw.camera.pos.iter().all(|v| v.is_finite()));
    assert!(raw.camera.target.iter().all(|v| v.is_finite()));
    assert!((25.0..=110.0).contains(&raw.camera.fov_deg));
    assert!(raw.camera.pos[0] <= 100.0 && raw.camera.pos[0] >= -100.0);
    assert!(raw.palette.base_rgb.iter().all(|v| v.is_finite()));
    match &raw.mode {
        AiFractalMode::CustomWgsl(w) => {
            assert_eq!(w.max_iter, 32);
            assert_eq!(w.step_fudge, 1.0);
            assert_eq!(w.sliders.len(), 2, "slot 99 clamps into the 0..=7 range");
            let mut slots: Vec<u8> = w.sliders.iter().map(|s| s.slot).collect();
            slots.sort_unstable();
            assert_eq!(slots, vec![0, 7]);
            for s in &w.sliders {
                assert!(s.name.trim().len() <= 32);
                assert!(s.min.is_finite() && s.max.is_finite() && s.max > s.min);
                assert!(s.min <= s.default && s.default <= s.max);
                assert!(s.min <= s.value && s.value <= s.max);
            }
            let clamped = w.sliders.iter().find(|s| s.slot == 7).unwrap();
            assert_eq!(clamped.min, 2.0);
            assert_eq!(clamped.max, 3.0);
            assert_eq!(clamped.default, 3.0);
            assert_eq!(clamped.value, 3.0);
        }
        AiFractalMode::Genome(_) => panic!("expected custom WGSL mode"),
    }

    // Clamping also works through parse_spec on raw JSON.
    let mut json_value = serde_json::to_value(sample_custom_spec()).unwrap();
    json_value["mode"]["custom_wgsl"]["max_iter"] = serde_json::json!(1);
    json_value["mode"]["custom_wgsl"]["step_fudge"] = serde_json::json!(0.05);
    json_value["camera"]["fov_deg"] = serde_json::json!(9999.0);
    let parsed = generator::parse_spec(&json_value.to_string()).expect("raw JSON parses");
    assert_eq!(parsed.mode.max_iter(), 4);
    assert_eq!(parsed.mode.step_fudge(), 0.3);
    assert!(parsed.camera.fov_deg <= 110.0);
}

#[test]
fn genome_interpolation_morphs_numerics_and_switches_discrete_ops() {
    let mut a = FoldStackSpec {
        base_primitive: BasePrimitive::Sphere,
        primitive_params: [1.0, 0.3, 0.0, 0.0],
        max_iter: 8,
        bailout: 4.0,
        step_fudge: 0.6,
        orbit_trap_mode: 0,
        ..FoldStackSpec::default()
    };
    a.steps = vec![
        FoldStep {
            op: FoldOpKind::BoxFold,
            params: [1.0, 1.0, 1.0, 0.0],
            vec_arg: [0.0; 4],
            enabled: true,
        },
        FoldStep {
            op: FoldOpKind::SphereFold,
            params: [0.5, 1.0, 2.0, 0.25],
            vec_arg: [0.0; 4],
            enabled: true,
        },
    ];
    let mut b = a.clone();
    b.base_primitive = BasePrimitive::Octahedron;
    b.primitive_params = [3.0, 0.7, 0.2, 0.4];
    b.max_iter = 20;
    b.bailout = 10.0;
    b.step_fudge = 1.0;
    b.orbit_trap_mode = 2;
    b.steps[0] = FoldStep {
        op: FoldOpKind::Rotate,
        params: [3.0, 3.0, 3.0, 0.0],
        vec_arg: [0.5, 0.5, 0.5, 0.0],
        enabled: true,
    };
    b.steps[1] = FoldStep {
        op: FoldOpKind::Twist,
        params: [2.5, 1.5, 2.0, 0.0],
        vec_arg: [0.4, 0.0, 0.4, 0.0],
        enabled: false,
    };

    let start = genome::interpolate_genomes(&a, &b, 0.0);
    assert_eq!(start.steps[0].op, FoldOpKind::BoxFold);
    assert_eq!(start.base_primitive, BasePrimitive::Sphere);
    assert_eq!(start.steps[1].op, FoldOpKind::SphereFold);
    assert!(start.steps[1].enabled);
    assert!(start
        .steps
        .iter()
        .flat_map(|s| s.params.iter().chain(s.vec_arg.iter()))
        .all(|v| v.is_finite()));
    assert_eq!(start.max_iter, 8);
    assert_eq!(start.orbit_trap_mode, 0);

    let end = genome::interpolate_genomes(&a, &b, 1.0);
    assert_eq!(end.steps[0].op, FoldOpKind::Rotate);
    assert_eq!(end.base_primitive, BasePrimitive::Octahedron);
    assert_eq!(end.steps[1].op, FoldOpKind::Twist);
    assert!(!end.steps[1].enabled);
    assert_eq!(end.max_iter, 20);
    assert_eq!(end.orbit_trap_mode, 2);

    let mid = genome::interpolate_genomes(&a, &b, 0.5);
    assert_eq!(mid.base_primitive, BasePrimitive::Octahedron);
    assert_eq!(mid.steps[0].op, FoldOpKind::Rotate);
    assert_eq!(mid.primitive_params[0], 2.0);
    assert!((mid.steps[0].params[0] - 2.0).abs() < 1.0e-5);
    assert!((mid.steps[0].vec_arg[0] - 0.25).abs() < 1.0e-5);
    assert_eq!(mid.max_iter, 14);
    assert!(mid
        .steps
        .iter()
        .flat_map(|s| s.params.iter().chain(s.vec_arg.iter()))
        .all(|v| v.is_finite()));

    // Non-finite t and long fold stacks are sanitized.
    let weird = genome::interpolate_genomes(&a, &b, f32::NAN);
    assert_eq!(weird.steps[0].op, FoldOpKind::BoxFold);
    let mut long = FoldStackSpec {
        steps: vec![FoldStep::default(); 15],
        ..FoldStackSpec::default()
    };
    long.sanitize();
    assert_eq!(long.steps.len(), MAX_FOLD_STEPS);
    assert_eq!(long.steps.len(), 12);
}

#[test]
fn builtin_gallery_specs_are_valid_and_offline_prompts_exist() {
    let specs = presets::builtin_ai_specs();
    assert!(specs.len() >= 3);
    let mut ids = Vec::new();
    for spec in &specs {
        assert!(!spec.id.is_empty() && !spec.name.is_empty());
        assert!(!spec.prompt.trim().is_empty());
        assert!(!ids.contains(&spec.id));
        ids.push(spec.id.clone());
        match &spec.mode {
            AiFractalMode::Genome(g) => assert!(!g.steps.is_empty()),
            AiFractalMode::CustomWgsl(w) => {
                sandbox::validate_static_and_naga(&w.wgsl_de, w.is_2d)
                    .unwrap_or_else(|d| panic!("{} failed validation: {d:?}", spec.id));
            }
        }
    }
    assert!(prompts::example_prompts().len() >= 6);
    let request = GenerationRequest::Invent {
        prompt: "test".into(),
        mode: AiFractalMode::Genome(FoldStackSpec::default()),
    };
    let text = prompts::build_user_prompt_with_guidance(
        &request,
        &AiFractalMode::Genome(FoldStackSpec::default()),
        None,
        &[
            "Prefer strong symmetry.".to_string(),
            "Avoid empty probes.".to_string(),
        ],
    );
    assert!(text.contains("Prefer strong symmetry."));
    assert!(text.contains("Avoid empty probes."));
}

#[test]
fn ai_world_persistence_round_trips_both_modes() {
    let dir = std::env::temp_dir().join(format!(
        "fo-ai-tests-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");

    let scene = ScenePreset::default();
    for (spec, expected_fragment) in [
        (sample_genome_spec(), "coral"),
        (sample_custom_spec(), "bioluminescent"),
    ] {
        let path = persistence::save_ai_world_to(&dir, &scene, &spec).expect("save AI world");
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        assert!(
            name.starts_with("ai_") && name.ends_with(".json"),
            "unexpected name: {name}"
        );
        assert!(
            name.contains(expected_fragment),
            "slug should reflect the name: {name}"
        );
    }
    let (worlds, errors) = persistence::load_ai_worlds_from(&dir);
    assert!(errors.is_empty(), "unexpected loader errors: {errors:?}");
    assert_eq!(worlds.len(), 2);
    for world in &worlds {
        assert!(world.custom);
        assert!(world.tags.iter().any(|t| t.eq_ignore_ascii_case("AI")));
        let spec = world.scene.ai_fractal.as_ref().expect("AI spec preserved");
        assert_eq!(spec.id, world.scene.ai_fractal.as_ref().unwrap().id);
        assert!(spec.schema_version >= 1);
    }
    // Malformed AI JSON is reported, not fatal.
    std::fs::write(dir.join("ai_broken.json"), "{ not json").expect("write bad json");
    let (worlds_after, errors_after) = persistence::load_ai_worlds_from(&dir);
    assert_eq!(worlds_after.len(), 2);
    assert_eq!(errors_after.len(), 1);
    assert!(errors_after[0].contains("ai_broken.json"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn provenance_tags_and_favorites_sanitize_and_round_trip() {
    let mut spec = sample_genome_spec();
    spec.model = "http://user:secret@example.com/v1?api_key=leak".into();
    spec.tags = vec![
        "AI".into(),
        "ai".into(),
        "  crystal  ".into(),
        "".into(),
        "crystal".into(),
    ];
    spec.favorite = true;
    spec.sanitize();
    assert!(
        spec.model.is_empty(),
        "endpoint-like model labels must be dropped"
    );
    assert_eq!(spec.tags, vec!["AI".to_string(), "crystal".to_string()]);
    assert!(spec.favorite);

    spec.model = "qwen2.5".into();
    let dir = std::env::temp_dir().join(format!(
        "fo-ai-prov-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let world_path =
        persistence::save_ai_world_to(&dir, &ScenePreset::default(), &spec).expect("save AI world");
    let (worlds, errors) = persistence::load_ai_worlds_from(&dir);
    assert!(errors.is_empty(), "{errors:?}");
    let world = worlds.first().expect("world loaded");
    assert!(world.favorite);
    assert!(world.tags.iter().any(|t| t == "crystal"));
    let loaded = world.scene.ai_fractal.as_ref().expect("AI spec");
    assert_eq!(loaded.model, "qwen2.5");
    assert_eq!(loaded.tags, spec.tags);
    assert!(loaded.favorite);

    let share = dir.join("share.json");
    persistence::export_ai_fractal_to(&share, loaded).expect("export");
    let imported = persistence::import_ai_fractal_from(&share).expect("import");
    assert_eq!(imported.model, "qwen2.5");
    assert_eq!(imported.tags, spec.tags);
    assert!(imported.favorite);
    assert!(world_path.exists());
    let _ = std::fs::remove_dir_all(&dir);
}
