#![allow(clippy::field_reassign_with_default)]
//! Integration coverage for the local-first AI Director: request building,
//! loopback-only enforcement, model discovery, strict JSON patch validation
//! and VLM payload helpers.

mod common;

use base64::Engine as _;
use fractal_odyssey::ai::{
    self, build_chat_body, clamp_timeout_s, encode_vision_png, fetch_models_with_config,
    parse_model_list, request_proposal, request_proposal_with_cancel, vision_base64,
    vision_data_url, AiCancel, AiProvider, AiRequest, AiTask, MAX_RESPONSE_BYTES, VISION_MAX_WIDTH,
};
use fractal_odyssey::model::{FormulaId, ScenePreset};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

fn scene() -> ScenePreset {
    let mut s = ScenePreset::default();
    s.id = "ai-test".into();
    s.formula = FormulaId::Mandelbulb;
    s
}

fn openai_response(content: &str) -> String {
    json!({"choices": [{"message": {"content": content}}]}).to_string()
}

fn ollama_response(content: &str) -> String {
    json!({"message": {"content": content}}).to_string()
}

fn palette_proposal_json() -> String {
    json!({
        "summary": "Warm test palette",
        "explanation": "A bounded palette for tests.",
        "palette": [
            [0.0, 0.0, 0.0],
            [0.1, 0.2, 0.3],
            [0.2, 0.3, 0.4],
            [0.3, 0.4, 0.5],
            [0.4, 0.5, 0.6],
            [5.0, 0.0, 0.0]
        ]
    })
    .to_string()
}

/// Serve one raw HTTP response and close the connection.
fn spawn_raw_response(response: String) -> (String, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind raw test server");
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept raw test request");
        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
        let mut buf = [0u8; 4096];
        let _ = stream.read(&mut buf);
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.flush();
    });
    (format!("http://127.0.0.1:{port}"), handle)
}

#[test]
fn strict_scene_patch_is_validated_and_clamped_before_use() {
    let content = json!({
        "summary": "Neon citadel variation",
        "explanation": "Clamped test patch.",
        "scene_patch": {
            "name": "Neon Citadel",
            "fractal": {"power": 9999.0, "scale": -100.0, "fold": 99.0},
            "palette": [
                [0.0, 0.0, 0.0],
                [0.1, 0.1, 0.1],
                [0.2, 0.2, 0.2],
                [0.3, 0.3, 0.3],
                [0.4, 0.4, 0.4],
                [9.0, 9.0, 9.0]
            ],
            "palette_offset": 999.0
        }
    })
    .to_string();
    let server = common::spawn_http_server(vec![(200, openai_response(&content))]);
    let mut req = AiRequest::new(
        AiProvider::LmStudio,
        format!("{}/v1", server.base_url),
        "test-model",
        AiTask::Parameters,
        scene(),
    );
    req.api_key = "local-secret-key".into();
    req.timeout_s = 5000;
    let proposal = request_proposal(&req).expect("valid strict patch must be accepted");
    let patch = proposal
        .scene_patch
        .expect("non-journey proposal has a scene patch");
    assert_eq!(proposal.summary, "Neon citadel variation");
    assert_eq!(patch.name, "Neon Citadel");
    // Every numeric value is finite and clamped into the documented ranges.
    assert!(patch.fractal.power.is_finite());
    assert!(patch.fractal.power <= 16.0 && patch.fractal.power >= 2.0);
    assert!(patch.fractal.scale >= 0.5 && patch.fractal.scale <= 4.0);
    assert!(patch.fractal.fold <= 3.0 && patch.fractal.fold >= 0.05);
    assert!(patch
        .palette
        .iter()
        .flatten()
        .all(|v| v.is_finite() && *v <= 1.5));
    assert!((patch.palette[5][0] - 1.5).abs() < 1.0e-5);
    assert!(patch.palette_offset.abs() <= 64.0);

    let requests = server.finish();
    assert_eq!(requests.len(), 1);
    let head = requests[0].to_ascii_lowercase();
    assert!(
        head.starts_with("post /v1/chat/completions http/1.1"),
        "{head}"
    );
    assert!(
        requests[0].contains("Authorization: Bearer local-secret-key"),
        "optional API key must be sent as a Bearer header"
    );
    assert!(requests[0].contains("test-model"));
    assert!(requests[0].contains("Current scene (JSON)"));
}

#[test]
fn palette_proposal_clamps_out_of_range_components() {
    let server = common::spawn_http_server(vec![(200, openai_response(&palette_proposal_json()))]);
    let req = AiRequest::new(
        AiProvider::LmStudio,
        format!("{}/v1", server.base_url),
        "test-model",
        AiTask::Palette,
        scene(),
    );
    let prop = request_proposal(&req).unwrap();
    let palette = prop.palette.expect("palette proposal");
    assert!((palette[5][0] - 1.5).abs() < 1.0e-5);
    let patch = prop.scene_patch.expect("palette also yields a scene patch");
    assert_eq!(patch.formula, FormulaId::Mandelbulb);
    let requests = server.finish();
    assert!(
        !requests[0].contains("Authorization:"),
        "no API key means no auth header"
    );
}

#[test]
fn ollama_uses_native_chat_endpoint_and_response_shape() {
    let server = common::spawn_http_server(vec![(200, ollama_response(&palette_proposal_json()))]);
    let req = AiRequest::new(
        AiProvider::Ollama,
        server.base_url.clone(), // root URL; native /api/chat is added
        "llama3.2",
        AiTask::Palette,
        scene(),
    );
    let prop = request_proposal(&req).expect("Ollama proposal parses");
    assert!(prop.palette.is_some());
    let requests = server.finish();
    assert!(
        requests[0].starts_with("POST /api/chat HTTP/1.1"),
        "unexpected request target: {}",
        requests[0].lines().next().unwrap_or("")
    );
    assert!(requests[0].contains("\"format\":\"json\""));
}

#[test]
fn malformed_or_unknown_ai_output_is_rejected_atomically() {
    // Non-JSON answer.
    let server = common::spawn_http_server(vec![(200, openai_response("I cannot do that"))]);
    let req = AiRequest::new(
        AiProvider::LmStudio,
        format!("{}/v1", server.base_url),
        "m",
        AiTask::Palette,
        scene(),
    );
    let err = request_proposal(&req).expect_err("plain text is not JSON");
    assert!(
        err.contains("did not return JSON"),
        "unexpected error: {err}"
    );
    server.finish();

    // Unknown top-level key is rejected by the strict schema.
    let unknown = json!({"summary": "x", "explanation": "y", "bogus": 1}).to_string();
    let server = common::spawn_http_server(vec![(200, openai_response(&unknown))]);
    let req = AiRequest::new(
        AiProvider::LmStudio,
        format!("{}/v1", server.base_url),
        "m",
        AiTask::Lighting,
        scene(),
    );
    let err = request_proposal(&req).expect_err("unknown key must be rejected");
    assert!(
        err.contains("strict proposal schema"),
        "unexpected error: {err}"
    );
    server.finish();

    // Unknown key inside scene_patch is rejected too.
    let unknown_patch = json!({
        "summary": "x",
        "explanation": "y",
        "scene_patch": {"name": "ok", "bogus": true}
    })
    .to_string();
    let server = common::spawn_http_server(vec![(200, openai_response(&unknown_patch))]);
    let req = AiRequest::new(
        AiProvider::LmStudio,
        format!("{}/v1", server.base_url),
        "m",
        AiTask::Parameters,
        scene(),
    );
    let err = request_proposal(&req).expect_err("unknown scene_patch key must be rejected");
    assert!(
        err.contains("strict proposal schema"),
        "unexpected error: {err}"
    );
    server.finish();

    // Wrong palette length is rejected.
    let bad_palette = json!({
        "summary": "x",
        "explanation": "y",
        "palette": [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]]
    })
    .to_string();
    let server = common::spawn_http_server(vec![(200, openai_response(&bad_palette))]);
    let req = AiRequest::new(
        AiProvider::LmStudio,
        format!("{}/v1", server.base_url),
        "m",
        AiTask::Palette,
        scene(),
    );
    let err = request_proposal(&req).expect_err("wrong palette length must be rejected");
    assert!(
        err.contains("palette must have 6 colors"),
        "unexpected error: {err}"
    );
    server.finish();

    // HTTP error status is surfaced with the provider message.
    let body = json!({"error": {"message": "No models loaded"}}).to_string();
    let server = common::spawn_http_server(vec![(400, body)]);
    let req = AiRequest::new(
        AiProvider::LmStudio,
        format!("{}/v1", server.base_url),
        "m",
        AiTask::Palette,
        scene(),
    );
    let err = request_proposal(&req).expect_err("HTTP 400 must be an error");
    assert!(err.contains("No models loaded"), "unexpected error: {err}");
    server.finish();
}

#[test]
fn model_discovery_handles_openai_ollama_and_llamacpp_shapes() {
    // OpenAI-compatible (/v1/models), as served by LM Studio and llama.cpp.
    let listing =
        json!({"data": [{"id": "qwen2.5"}, {"id": "qwen2.5"}, {"id": "llama-3.2"}]}).to_string();
    let server = common::spawn_http_server(vec![(200, listing)]);
    let models = fetch_models_with_config(
        AiProvider::LmStudio,
        &format!("{}/v1", server.base_url),
        "optional-key",
        5,
    )
    .expect("OpenAI model list");
    assert_eq!(models, vec!["qwen2.5", "llama-3.2"]);
    let requests = server.finish();
    assert!(requests[0].starts_with("GET /v1/models HTTP/1.1"));
    assert!(requests[0].contains("Authorization: Bearer optional-key"));
    assert!(requests[0].contains("Connection: close"));

    // Native Ollama tags endpoint, with "name" and "model" spellings.
    let tags = json!({"models": [{"name": "llama3.2:latest"}, {"model": "qwen2.5:7b"}, {"name": "llama3.2:latest"}]}).to_string();
    let server = common::spawn_http_server(vec![(200, tags)]);
    let models = fetch_models_with_config(AiProvider::Ollama, &server.base_url, "", 5)
        .expect("Ollama model list");
    assert_eq!(models, vec!["llama3.2:latest", "qwen2.5:7b"]);
    let requests = server.finish();
    assert!(requests[0].starts_with("GET /api/tags HTTP/1.1"));
    assert!(!requests[0].contains("Authorization:"));

    // Tolerant pure parser shapes (OpenAI, Ollama, llama.cpp, plain arrays).
    let parsed = parse_model_list(
        &json!({"data": [{"id": "a"}], "models": [{"name": "b"}, {"model": "c"}, "d", {"id": "a"}]}),
    );
    assert_eq!(parsed, vec!["a", "b", "c", "d"]);
    assert!(parse_model_list(&json!({})).is_empty());
    assert!(parse_model_list(&json!({"data": [{"id": "  "}, {}]})).is_empty());
}

#[test]
fn remote_and_https_endpoints_are_rejected_by_default_and_allowed_when_opted_in() {
    for base in [
        "https://example.com/v1",
        "http://192.168.1.50:1234/v1",
        "http://example.com/v1",
        "not-a-url",
    ] {
        let req = AiRequest::new(
            AiProvider::LmStudio,
            base,
            "model",
            AiTask::Palette,
            scene(),
        );
        let err = request_proposal(&req).expect_err("non-loopback endpoints must be rejected");
        assert!(!err.trim().is_empty(), "error for {base}");
        let models_err = fetch_models_with_config(AiProvider::LmStudio, base, "", 2)
            .expect_err("model discovery must also reject remote endpoints");
        assert!(!models_err.trim().is_empty());
    }
    assert!(ai::fetch_models(AiProvider::LmStudio, "https://example.com").is_err());

    // Opt-in validation accepts LAN and HTTPS cloud URLs without connecting.
    for base in ["https://example.com/v1", "http://192.168.1.50:1234/v1"] {
        ai::validate_endpoint(base, true).expect("opt-in endpoint must validate");
        ai::validate_endpoint(base, false).expect_err("default stays loopback-only");
    }
    assert!(ai::validate_endpoint("not-a-url", true).is_err());
    assert!(ai::validate_endpoint("http://user@127.0.0.1:1234/v1", true).is_err());

    // The opt-in flag also reaches real loopback requests and model discovery.
    let server = common::spawn_http_server(vec![(200, openai_response(&palette_proposal_json()))]);
    let mut req = AiRequest::new(
        AiProvider::LmStudio,
        format!("{}/v1", server.base_url),
        "m",
        AiTask::Palette,
        scene(),
    );
    req.allow_remote = true;
    assert!(request_proposal(&req).is_ok());
    server.finish();

    let listing = json!({"data": [{"id": "qwen2.5"}]}).to_string();
    let server = common::spawn_http_server(vec![(200, listing)]);
    let models = ai::fetch_models_with_config_cancel_policy(
        AiProvider::LmStudio,
        &format!("{}/v1", server.base_url),
        "",
        5,
        true,
        None,
    )
    .expect("opt-in model discovery works");
    assert_eq!(models, vec!["qwen2.5"]);
    server.finish();
}

#[test]
fn vlm_helpers_downscale_encode_and_build_multimodal_bodies() {
    // 1600x800 RGBA image -> downscaled to VISION_MAX_WIDTH (768) x 384.
    let (w, h) = (1600u32, 800u32);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            rgba.extend_from_slice(&[(x % 256) as u8, (y % 256) as u8, 128, 255]);
        }
    }
    let png = encode_vision_png(&rgba, w, h).expect("encode vision PNG");
    assert!(png.starts_with(&[0x89, b'P', b'N', b'G']), "PNG signature");
    let decoded = image::load_from_memory(&png)
        .expect("decode vision PNG")
        .to_rgba8();
    assert_eq!(decoded.width(), VISION_MAX_WIDTH);
    assert_eq!(decoded.height(), 384);

    // Small images stay at their original size.
    let small_rgba = vec![255u8; 8 * 4 * 4];
    let small_png = encode_vision_png(&small_rgba, 8, 4).unwrap();
    let small = image::load_from_memory(&small_png).unwrap().to_rgba8();
    assert_eq!(small.dimensions(), (8, 4));

    // Invalid buffers produce an error, not a panic.
    assert!(encode_vision_png(&[], 0, 10).is_err());
    assert!(encode_vision_png(&[0u8; 8], 10, 10).is_err());

    // Base64 / data URL helpers.
    let b64 = vision_base64(&png);
    let decoded_b64 = base64::engine::general_purpose::STANDARD
        .decode(b64.as_bytes())
        .expect("valid base64");
    assert_eq!(decoded_b64, png);
    assert_eq!(
        vision_data_url(&png),
        format!("data:image/png;base64,{b64}")
    );

    // OpenAI-compatible multimodal body (LM Studio / llama.cpp).
    let mut req = AiRequest::new(
        AiProvider::LmStudio,
        "http://127.0.0.1:1234/v1",
        "vision-model",
        AiTask::Lighting,
        scene(),
    );
    req.vision_png = Some(png.clone());
    let body: Value = build_chat_body(&req, "Critique this view");
    let content = &body["messages"][1]["content"];
    assert!(content.is_array(), "multimodal content must be an array");
    assert_eq!(content[0]["type"], "text");
    assert_eq!(content[0]["text"], "Critique this view");
    assert_eq!(content[1]["type"], "image_url");
    assert!(content[1]["image_url"]["url"]
        .as_str()
        .unwrap()
        .starts_with("data:image/png;base64,"));
    let sys = body["messages"][0]["content"].as_str().unwrap();
    assert!(
        sys.to_ascii_lowercase().contains("viewport") || sys.to_ascii_lowercase().contains("image")
    );

    // Without an image the OpenAI content stays a plain string.
    req.vision_png = None;
    let text_body = build_chat_body(&req, "Plain text");
    assert_eq!(text_body["messages"][1]["content"], "Plain text");

    // Native Ollama uses the `images` array on the user message.
    let mut ollama_req = AiRequest::new(
        AiProvider::Ollama,
        "http://127.0.0.1:11434",
        "llava",
        AiTask::Lighting,
        scene(),
    );
    ollama_req.vision_png = Some(png.clone());
    let body: Value = build_chat_body(&ollama_req, "Critique this view");
    assert_eq!(body["messages"][1]["content"], "Critique this view");
    assert_eq!(
        body["messages"][1]["images"][0].as_str().unwrap(),
        vision_base64(&png)
    );
    ollama_req.vision_png = None;
    let body = build_chat_body(&ollama_req, "No image");
    assert!(body["messages"][1].get("images").is_none());
}

#[test]
fn timeout_clamping_and_provider_metadata_are_stable() {
    assert_eq!(clamp_timeout_s(0), 1);
    assert_eq!(clamp_timeout_s(1), 1);
    assert_eq!(clamp_timeout_s(45), 45);
    assert_eq!(clamp_timeout_s(u64::MAX), ai::MAX_TIMEOUT_S);
    assert_eq!(ai::MAX_TIMEOUT_S, 600);
    assert_eq!(ai::DEFAULT_TIMEOUT_S, 120);
    let default_req = AiRequest::new(
        AiProvider::LmStudio,
        "http://127.0.0.1:1234/v1",
        "m",
        AiTask::Palette,
        scene(),
    );
    assert_eq!(default_req.timeout_s, ai::DEFAULT_TIMEOUT_S);

    assert!(AiProvider::LmStudio.is_openai_compatible());
    assert!(!AiProvider::Ollama.is_openai_compatible());
    assert_eq!(
        AiProvider::LmStudio.default_base(),
        "http://127.0.0.1:1234/v1"
    );
    assert_eq!(AiProvider::Ollama.default_base(), "http://127.0.0.1:11434");
    assert_eq!(AiTask::ALL.len(), 6);
    assert!(AiTask::ALL.iter().all(|t| !t.label().is_empty()));
}

#[test]
fn oversized_content_length_is_rejected_before_the_body() {
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        MAX_RESPONSE_BYTES + 1
    );
    let (base, handle) = spawn_raw_response(response);
    let err = fetch_models_with_config(AiProvider::LmStudio, &format!("{base}/v1"), "", 2)
        .expect_err("oversized Content-Length must fail");
    assert!(err.contains("too large"), "unexpected error: {err}");
    handle.join().unwrap();
}

#[test]
fn oversized_chunked_response_is_rejected() {
    // 0x800001 is one byte above the 8 MiB body limit. The declared chunk size
    // is rejected before waiting for the chunk data.
    let response = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n800001\r\n".to_string();
    let (base, handle) = spawn_raw_response(response);
    let err = fetch_models_with_config(AiProvider::LmStudio, &format!("{base}/v1"), "", 2)
        .expect_err("oversized chunked body must fail");
    assert!(err.contains("too large"), "unexpected error: {err}");
    handle.join().unwrap();
}

#[test]
fn cancelled_request_stops_before_connecting_or_while_waiting() {
    let cancel = AiCancel::new();
    cancel.cancel();
    let req = AiRequest::new(
        AiProvider::LmStudio,
        "http://127.0.0.1:9/v1",
        "m",
        AiTask::Palette,
        scene(),
    );
    let err = request_proposal_with_cancel(&req, Some(&cancel))
        .expect_err("pre-cancelled request must fail");
    assert!(err.to_ascii_lowercase().contains("cancelled"), "{err}");

    // Server accepts the request but never sends a response. Cancellation
    // must wake the read loop at the next short poll interval.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind slow test server");
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept slow request");
        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
        let mut buf = [0u8; 4096];
        let _ = stream.read(&mut buf);
        std::thread::sleep(Duration::from_millis(800));
    });
    let req = AiRequest::new(
        AiProvider::LmStudio,
        format!("http://127.0.0.1:{port}/v1"),
        "m",
        AiTask::Palette,
        scene(),
    );
    let cancel = AiCancel::new();
    let cancel_worker = cancel.clone();
    let canceller = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(80));
        cancel_worker.cancel();
    });
    let started = Instant::now();
    let err = request_proposal_with_cancel(&req, Some(&cancel))
        .expect_err("in-flight cancellation must fail");
    let elapsed = started.elapsed();
    assert!(err.to_ascii_lowercase().contains("cancelled"), "{err}");
    assert!(
        elapsed < Duration::from_millis(700),
        "cancellation took {elapsed:?}"
    );
    canceller.join().unwrap();
    handle.join().unwrap();
}
