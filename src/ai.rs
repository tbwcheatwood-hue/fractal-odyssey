//! Optional local AI artistic director.
//!
//! Supports any OpenAI-compatible local endpoint (`/v1/chat/completions` and
//! `/v1/models`; LM Studio and llama.cpp server), plus native Ollama
//! (`/api/chat`, `/api/tags`). Only local loopback HTTP endpoints are allowed.
//! The AI only proposes bounded data: every proposed palette, material, light,
//! parameter set, camera, scene patch or camera keyframe is validated against
//! the deterministic scene schema before it is shown, and nothing is applied
//! until the user presses Apply. Geometry is always evaluated by the fractal
//! engine; the model never draws it.
//!
//! Optional VLM mode attaches a downscaled PNG of the current viewport to the
//! chat message so the model can critique lighting, framing or geometry based
//! on what it actually sees.

use crate::model::*;
use crate::navigation::camera_basis;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use image::ImageEncoder;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Maximum width of the viewport image attached in VLM mode.
pub const VISION_MAX_WIDTH: u32 = 768;

/// Largest accepted HTTP timeout (seconds).
pub const MAX_TIMEOUT_S: u64 = 600;

/// Default chat request timeout (seconds).
pub const DEFAULT_TIMEOUT_S: u64 = 120;

/// Largest accepted HTTP response body (8 MiB).
pub const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_RAW_RESPONSE_BYTES: usize = MAX_RESPONSE_BYTES + 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_millis(700);
const POLL_INTERVAL: Duration = Duration::from_millis(250);

/// Thread-safe cooperative cancellation handle for blocking AI requests.
/// Clone it for the worker thread and call `cancel()` from the UI thread.
#[derive(Clone, Debug, Default)]
pub struct AiCancel {
    flag: Arc<AtomicBool>,
}

impl AiCancel {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

fn check_cancel(cancel: Option<&AiCancel>) -> Result<(), String> {
    if cancel.is_some_and(AiCancel::is_cancelled) {
        Err("AI request cancelled.".into())
    } else {
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiProvider {
    /// Any OpenAI-compatible local server: LM Studio, llama.cpp server, etc.
    LmStudio,
    /// Native Ollama API (`/api/chat`, `/api/tags`).
    Ollama,
}

impl AiProvider {
    pub const ALL: [AiProvider; 2] = [AiProvider::LmStudio, AiProvider::Ollama];
    pub fn name(self) -> &'static str {
        match self {
            AiProvider::LmStudio => "LM Studio",
            AiProvider::Ollama => "Ollama",
        }
    }
    pub fn default_base(self) -> &'static str {
        match self {
            AiProvider::LmStudio => "http://127.0.0.1:1234/v1",
            AiProvider::Ollama => "http://127.0.0.1:11434",
        }
    }
    pub fn default_model(self) -> &'static str {
        match self {
            AiProvider::LmStudio => "local-model",
            AiProvider::Ollama => "llama3.2",
        }
    }
    /// True for OpenAI-compatible chat/model endpoints (LM Studio, llama.cpp).
    pub fn is_openai_compatible(self) -> bool {
        matches!(self, AiProvider::LmStudio)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiTask {
    Palette,
    Lighting,
    Parameters,
    NameDescribe,
    Journey,
    Explain,
}

impl AiTask {
    pub const ALL: [AiTask; 6] = [
        AiTask::Palette,
        AiTask::Lighting,
        AiTask::Parameters,
        AiTask::NameDescribe,
        AiTask::Journey,
        AiTask::Explain,
    ];
    pub fn label(self) -> &'static str {
        match self {
            AiTask::Palette => "Suggest a color palette",
            AiTask::Lighting => "Suggest a lighting mood",
            AiTask::Parameters => "Suggest bounded fractal parameters",
            AiTask::NameDescribe => "Name and describe this world",
            AiTask::Journey => "Propose a camera journey",
            AiTask::Explain => "Explain the mathematics",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AiKeyframe {
    pub t: f32,
    pub advance: f32,
    pub strafe: f32,
    pub rise: f32,
    pub yaw_delta_deg: f32,
    pub pitch_delta_deg: f32,
    pub roll_delta_deg: f32,
    pub fov_delta_deg: f32,
}

/// The validated proposal shown to the user before anything is applied.
#[derive(Clone, Debug)]
pub struct AiProposal {
    pub task: AiTask,
    pub summary: String,
    pub explanation: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub palette: Option<[[f32; 3]; 6]>,
    pub material: Option<Material>,
    pub lighting: Option<Lighting>,
    pub fractal: Option<FractalParams>,
    pub camera: Option<CameraPose>,
    pub keys: Option<Vec<CameraKey>>,
    /// Complete validated scene produced by this proposal. Applying it is one
    /// atomic, undoable `AppCommand::ApplyScenePatch`. `None` for Explain and
    /// Journey proposals.
    pub scene_patch: Option<ScenePreset>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawProposal {
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    explanation: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    palette: Option<Vec<[f32; 3]>>,
    #[serde(default)]
    material: Option<Material>,
    #[serde(default)]
    lighting: Option<Lighting>,
    #[serde(default)]
    fractal: Option<FractalParams>,
    #[serde(default)]
    camera: Option<CameraPose>,
    #[serde(default)]
    keyframes: Option<Vec<AiKeyframe>>,
    /// Strict scene patch. `"scene"` is accepted as an alias.
    #[serde(default, alias = "scene")]
    scene_patch: Option<RawScenePatch>,
}

/// Strict patch object: unknown keys are rejected. Every supplied typed object
/// must be complete (it is validated and clamped before use).
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawScenePatch {
    name: Option<String>,
    description: Option<String>,
    formula: Option<FormulaId>,
    fractal: Option<FractalParams>,
    material: Option<Material>,
    lighting: Option<Lighting>,
    camera: Option<CameraPose>,
    render: Option<RenderSettings>,
    palette: Option<Vec<[f32; 3]>>,
    palette_name: Option<String>,
    palette_offset: Option<f32>,
}

// ---------------------------------------------------------------------------
// Tiny local HTTP client (plain HTTP only, loopback only, no TLS dependency)
// ---------------------------------------------------------------------------

/// Clamp a user-supplied timeout to a sane range.
pub fn clamp_timeout_s(timeout_s: u64) -> u64 {
    timeout_s.clamp(1, MAX_TIMEOUT_S)
}

fn split_url(url: &str) -> Result<(String, u16, String), String> {
    let trimmed = url.trim().trim_end_matches('/');
    let rest = trimmed.strip_prefix("http://").ok_or(
        "Only local http:// endpoints are supported (for example http://127.0.0.1:1234/v1).",
    )?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    let (host, port) = if let Some(stripped) = authority.strip_prefix('[') {
        let end = stripped
            .find(']')
            .ok_or("Invalid bracketed IPv6 endpoint URL.")?;
        let host = stripped[..end].to_string();
        let tail = &stripped[end + 1..];
        let port = if let Some(p) = tail.strip_prefix(':') {
            p.parse::<u16>()
                .map_err(|_| "Invalid port in endpoint URL.")?
        } else if tail.is_empty() {
            80
        } else {
            return Err("Invalid endpoint URL authority.".into());
        };
        (host, port)
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) => (
                h.to_string(),
                p.parse::<u16>()
                    .map_err(|_| "Invalid port in endpoint URL.")?,
            ),
            None => (authority.to_string(), 80),
        }
    };
    if host.is_empty() {
        return Err("Endpoint URL has no host.".into());
    }
    let bare = host
        .trim_matches(|c| c == '[' || c == ']')
        .to_ascii_lowercase();
    let loopback = bare == "localhost" || bare == "127.0.0.1" || bare == "::1";
    if !loopback {
        return Err(format!(
            "Only local loopback endpoints are supported (localhost, 127.0.0.1 or ::1); '{host}' is not allowed."
        ));
    }
    Ok((host, port, path.to_string()))
}

fn authority_for_connect(host: &str, port: u16) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

fn decode_chunked(mut data: &[u8], max_bytes: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let Some(pos) = data.windows(2).position(|w| w == b"\r\n") else {
            return Err("Malformed chunked HTTP response.".into());
        };
        let size_str = std::str::from_utf8(&data[..pos]).map_err(|_| "Invalid chunk size.")?;
        let size = usize::from_str_radix(size_str.split(';').next().unwrap_or("").trim(), 16)
            .map_err(|_| "Invalid chunk size.")?;
        data = &data[pos + 2..];
        if size == 0 {
            break;
        }
        if size > max_bytes || out.len().saturating_add(size) > max_bytes {
            return Err(format!(
                "Chunked HTTP response body is too large (limit {max_bytes} bytes)."
            ));
        }
        let chunk_len = size.checked_add(2).ok_or("Chunk size is too large.")?;
        if data.len() < chunk_len {
            return Err("Truncated chunked HTTP response.".into());
        }
        out.extend_from_slice(&data[..size]);
        data = &data[chunk_len..];
    }
    Ok(out)
}

fn header_content_length(head: &str) -> Result<Option<usize>, String> {
    for line in head.lines() {
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                let trimmed = value.trim();
                let len = trimmed
                    .parse::<usize>()
                    .map_err(|_| "Invalid Content-Length header.".to_string())?;
                return Ok(Some(len));
            }
        }
    }
    Ok(None)
}

fn header_is_chunked(head: &str) -> bool {
    head.lines().any(|line| {
        line.split_once(':').is_some_and(|(name, value)| {
            name.trim().eq_ignore_ascii_case("transfer-encoding")
                && value
                    .split(',')
                    .any(|part| part.trim().eq_ignore_ascii_case("chunked"))
        })
    })
}

fn connect_any(
    addrs: &[SocketAddr],
    label: &str,
    connect_timeout: Duration,
    cancel: Option<&AiCancel>,
) -> Result<TcpStream, String> {
    let mut last_err = None;
    for addr in addrs {
        check_cancel(cancel)?;
        match TcpStream::connect_timeout(addr, connect_timeout) {
            Ok(stream) => return Ok(stream),
            Err(e) => last_err = Some(e),
        }
    }
    check_cancel(cancel)?;
    match last_err {
        Some(e) => Err(format!(
            "Could not connect to {label} (tried {} address(es)). Is the local provider running? ({e})",
            addrs.len()
        )),
        None => Err(format!("No address for {label}")),
    }
}

fn read_http_response(
    stream: &mut TcpStream,
    deadline: Instant,
    cancel: Option<&AiCancel>,
) -> Result<Vec<u8>, String> {
    let mut raw = Vec::new();
    let mut buf = [0u8; 8192];
    let mut header_end = None;
    let mut content_length = None;
    let mut chunked = false;
    loop {
        check_cancel(cancel)?;
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if header_end.is_none() {
                    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        if pos > MAX_HEADER_BYTES {
                            return Err("HTTP response headers are too large.".into());
                        }
                        let head = String::from_utf8_lossy(&raw[..pos]);
                        content_length = header_content_length(&head)?;
                        chunked = header_is_chunked(&head);
                        if let Some(len) = content_length {
                            if len > MAX_RESPONSE_BYTES {
                                return Err(format!(
                                    "HTTP response body is too large ({len} bytes; limit {MAX_RESPONSE_BYTES} bytes)."
                                ));
                            }
                        }
                        header_end = Some(pos + 4);
                    } else if raw.len() > MAX_HEADER_BYTES {
                        return Err("HTTP response headers are too large.".into());
                    }
                }
                if raw.len() > MAX_RAW_RESPONSE_BYTES {
                    return Err(format!(
                        "HTTP response is too large (limit {MAX_RESPONSE_BYTES} bytes)."
                    ));
                }
                if let Some(end) = header_end {
                    if !chunked {
                        if let Some(len) = content_length {
                            if raw.len() >= end.saturating_add(len) {
                                break;
                            }
                        }
                    }
                }
            }
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                check_cancel(cancel)?;
                if Instant::now() >= deadline {
                    return Err("HTTP read timed out.".into());
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(format!("HTTP read failed: {e}")),
        }
    }
    check_cancel(cancel)?;
    if header_end.is_none() {
        return Err("Invalid HTTP response from local provider.".into());
    }
    Ok(raw)
}

/// Optional API key header value. Empty/whitespace keys return `None`; CR/LF
/// characters are removed so a key cannot inject extra headers.
fn bearer_value(api_key: &str) -> Option<String> {
    let clean: String = api_key
        .chars()
        .filter(|c| *c != '\r' && *c != '\n')
        .collect();
    let clean = clean.trim();
    if clean.is_empty() {
        None
    } else {
        Some(clean.to_string())
    }
}

/// Build the HTTP/1.1 request head. Pure function so header injection can be
/// unit-tested without opening a socket.
fn build_request_head(
    method: &str,
    path: &str,
    host: &str,
    port: u16,
    content_length: Option<usize>,
    api_key: &str,
) -> String {
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: {host}:{port}\r\n");
    if let Some(key) = bearer_value(api_key) {
        head.push_str(&format!("Authorization: Bearer {key}\r\n"));
    }
    if content_length.is_some() {
        head.push_str("Content-Type: application/json\r\nAccept: application/json\r\n");
    } else {
        head.push_str("Accept: application/json\r\n");
    }
    head.push_str("Connection: close\r\n");
    if let Some(len) = content_length {
        head.push_str(&format!("Content-Length: {len}\r\n"));
    }
    head.push_str("\r\n");
    head
}

fn http_request_with(
    method: &str,
    url: &str,
    body: Option<&str>,
    timeout_s: u64,
    api_key: &str,
    cancel: Option<&AiCancel>,
) -> Result<String, String> {
    check_cancel(cancel)?;
    let (host, port, path) = split_url(url)?;
    let addr_str = authority_for_connect(&host, port);
    let addrs: Vec<SocketAddr> = std::net::ToSocketAddrs::to_socket_addrs(&addr_str)
        .map_err(|e| format!("Cannot resolve {addr_str}: {e}"))?
        .collect();
    if addrs.is_empty() {
        return Err(format!("No address for {addr_str}"));
    }
    let mut stream = connect_any(&addrs, &addr_str, CONNECT_TIMEOUT, cancel)?;
    let timeout = clamp_timeout_s(timeout_s);
    let _ = stream.set_read_timeout(Some(POLL_INTERVAL));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let body_bytes = body.unwrap_or("").as_bytes();
    let content_length = if body.is_some() {
        Some(body_bytes.len())
    } else {
        None
    };
    let head = build_request_head(method, &path, &host, port, content_length, api_key);
    let mut req_bytes = head.into_bytes();
    if body.is_some() {
        req_bytes.extend_from_slice(body_bytes);
    }
    check_cancel(cancel)?;
    stream
        .write_all(&req_bytes)
        .map_err(|e| format!("HTTP write failed: {e}"))?;
    check_cancel(cancel)?;
    let deadline = Instant::now() + Duration::from_secs(timeout);
    let raw = read_http_response(&mut stream, deadline, cancel)?;
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or("Invalid HTTP response from local provider.")?;
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let chunked = header_is_chunked(&head);
    let body_raw = &raw[split + 4..];
    let body_bytes = if chunked {
        decode_chunked(body_raw, MAX_RESPONSE_BYTES)?
    } else {
        if body_raw.len() > MAX_RESPONSE_BYTES {
            return Err(format!(
                "HTTP response body is too large (limit {MAX_RESPONSE_BYTES} bytes)."
            ));
        }
        body_raw.to_vec()
    };
    check_cancel(cancel)?;
    let text = String::from_utf8_lossy(&body_bytes).to_string();
    if !(200..300).contains(&status) {
        return Err(format!(
            "Local provider returned HTTP {status}: {}",
            text.chars().take(240).collect::<String>()
        ));
    }
    Ok(text)
}

/// Append the OpenAI-style version segment if the base URL does not have one.
fn openai_base(base_url: &str) -> String {
    let base = base_url.trim().trim_end_matches('/');
    if base.ends_with("/v1") {
        base.to_string()
    } else {
        format!("{base}/v1")
    }
}

/// Native Ollama root, even when the user pasted an OpenAI-style `/v1` base.
fn ollama_root(base_url: &str) -> String {
    let base = base_url.trim().trim_end_matches('/');
    base.strip_suffix("/v1")
        .unwrap_or(base)
        .trim_end_matches('/')
        .to_string()
}

fn models_url(provider: AiProvider, base_url: &str) -> String {
    let base = base_url.trim().trim_end_matches('/');
    match provider {
        AiProvider::LmStudio => format!("{}/models", openai_base(base)),
        AiProvider::Ollama => format!("{}/api/tags", ollama_root(base)),
    }
}

fn chat_url(provider: AiProvider, base_url: &str) -> String {
    let base = base_url.trim().trim_end_matches('/');
    match provider {
        AiProvider::LmStudio => format!("{}/chat/completions", openai_base(base)),
        AiProvider::Ollama => format!("{}/api/chat", ollama_root(base)),
    }
}

/// Tolerant model-list parser: OpenAI `data[].id`, Ollama `models[].name` or
/// `models[].model`, llama.cpp variants, or plain string arrays.
pub fn parse_model_list(v: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |m: &Value| {
        let id = m
            .as_str()
            .map(str::to_string)
            .or_else(|| m["id"].as_str().map(str::to_string))
            .or_else(|| m["name"].as_str().map(str::to_string))
            .or_else(|| m["model"].as_str().map(str::to_string));
        if let Some(id) = id {
            let id = id.trim().to_string();
            if !id.is_empty() && !out.contains(&id) {
                out.push(id);
            }
        }
    };
    if let Some(arr) = v["data"].as_array() {
        for m in arr {
            push(m);
        }
    }
    if let Some(arr) = v["models"].as_array() {
        for m in arr {
            push(m);
        }
    }
    out
}

/// Fetch model identifiers with timeout and optional API key.
pub fn fetch_models_with_config(
    provider: AiProvider,
    base_url: &str,
    api_key: &str,
    timeout_s: u64,
) -> Result<Vec<String>, String> {
    fetch_models_with_config_cancel(provider, base_url, api_key, timeout_s, None)
}

/// Fetch model identifiers with timeout, optional API key and cancellation.
pub fn fetch_models_with_config_cancel(
    provider: AiProvider,
    base_url: &str,
    api_key: &str,
    timeout_s: u64,
    cancel: Option<&AiCancel>,
) -> Result<Vec<String>, String> {
    check_cancel(cancel)?;
    let timeout = clamp_timeout_s(timeout_s).min(30);
    match provider {
        AiProvider::LmStudio => {
            let url = models_url(provider, base_url);
            let text = http_request_with("GET", &url, None, timeout, api_key, cancel)?;
            let v: Value =
                serde_json::from_str(&text).map_err(|e| format!("Invalid model list JSON: {e}"))?;
            let list = parse_model_list(&v);
            if list.is_empty() {
                Err("The endpoint returned no models. Load a model in LM Studio or llama.cpp and try again.".into())
            } else {
                Ok(list)
            }
        }
        AiProvider::Ollama => {
            let native = models_url(provider, base_url);
            match http_request_with("GET", &native, None, timeout, api_key, cancel) {
                Ok(text) => {
                    let v: Value = serde_json::from_str(&text)
                        .map_err(|e| format!("Invalid model list JSON: {e}"))?;
                    let list = parse_model_list(&v);
                    if list.is_empty() {
                        Err("Ollama returned no models. Pull a model (for example: ollama pull llama3.2) and try again.".into())
                    } else {
                        Ok(list)
                    }
                }
                Err(native_err) => {
                    if cancel.is_some_and(AiCancel::is_cancelled) {
                        return Err("AI request cancelled.".into());
                    }
                    // Fall back to the OpenAI-compatible endpoint when the
                    // server exposes only /v1/models (some Ollama proxies).
                    let fallback = format!("{}/models", openai_base(base_url));
                    match http_request_with("GET", &fallback, None, timeout, api_key, cancel) {
                        Ok(text) => {
                            let v: Value = serde_json::from_str(&text)
                                .map_err(|e| format!("Invalid model list JSON: {e}"))?;
                            let list = parse_model_list(&v);
                            if list.is_empty() {
                                Err(native_err)
                            } else {
                                Ok(list)
                            }
                        }
                        Err(_) => {
                            if cancel.is_some_and(AiCancel::is_cancelled) {
                                Err("AI request cancelled.".into())
                            } else {
                                Err(native_err)
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Fetch available model identifiers from a local provider (no API key,
/// 8-second timeout). Kept for compatibility with existing callers/tests.
pub fn fetch_models(provider: AiProvider, base_url: &str) -> Result<Vec<String>, String> {
    fetch_models_with_config(provider, base_url, "", 8)
}

/// Fetch model identifiers with cancellation support.
pub fn fetch_models_cancel(
    provider: AiProvider,
    base_url: &str,
    cancel: Option<&AiCancel>,
) -> Result<Vec<String>, String> {
    fetch_models_with_config_cancel(provider, base_url, "", 8, cancel)
}

fn system_prompt(task: AiTask, has_vision: bool) -> String {
    let schema_help = r#"
You are the optional artistic director inside FRACTAL ODYSSEY, a GPU fractal explorer.
Return ONLY one strict JSON object (no markdown fences, no prose outside JSON, no unknown keys).
Never claim to generate geometry: the deterministic engine evaluates all geometry.
Bounded ranges:
- formula: mandelbulb, mandelbox, menger_sponge, sierpinski, kifs, julia_3d, apollonian, hybrid, organic,
  mandelbrot_2d, julia_2d, burning_ship_2d, newton_2d.
- fractal.power 2..16, scale 0.5..4, fold 0.05..3, bailout 1.5..64, offset xyz -2..2, rotation deg -180..180,
  twist -2..2, symmetry 0..12, repeat 0 (keep 0 unless asked), blend 0..1, iterations: 3D 4..20, zoom_2d -2..32, de_scale 0.3..2.5.
- palette: exactly 6 RGB triples, each component 0..1.5, ordered dark -> mid -> light -> accent.
- material: albedo rgb 0..2, metallic 0..1, roughness 0.04..1, reflectance 0..1, glass 0..1, emission rgb 0..2, emission_strength 0..8, iridescence 0..1.
- lighting: all fields must be finite. Intensities 0..8, exposure 0.1..5, fog_density 0..1, fog_color rgb 0..2. Return the complete lighting object (copy unchanged fields from the current scene).
- camera: position xyz, yaw_deg, pitch_deg (-89..89), roll_deg, fov_deg 20..110, focus_distance 0.05..100.
- Every number MUST be finite. Unknown keys are rejected. When you return a category object, return the COMPLETE object with all of its fields (copy unchanged fields from the current scene).
Scene patch schema: for any task except Journey and Explain you may return changes as top-level keys or inside a "scene_patch" object.
Allowed keys in "scene_patch": "name", "description", "formula", "fractal", "material", "lighting", "camera",
"render", "palette", "palette_name", "palette_offset". No other keys are allowed.
"#;
    let task_help = match task {
        AiTask::Palette => {
            r#"Task: propose a fresh palette for the current world. Return JSON with keys: "summary" (one line), "explanation" (2-4 sentences on the mood), "palette" (6 RGB triples). You may also return a complete "lighting" object that harmonizes with it."#
        }
        AiTask::Lighting => {
            r#"Task: propose a lighting mood. Return JSON with keys: "summary", "explanation", and a complete "lighting" object."#
        }
        AiTask::Parameters => {
            r#"Task: propose a bounded surreal variation of the current world. Return JSON with keys: "summary", "explanation", and a complete "fractal" object. Do not change the formula. Keep de_scale >= 0.75 and iterations <= 16 so it stays stable."#
        }
        AiTask::NameDescribe => {
            r#"Task: give this world an evocative name and a short gallery description. Return JSON with keys: "name" (max 6 words), "description" (max 45 words), "summary", "explanation"."#
        }
        AiTask::Journey => {
            r#"Task: propose a cinematic camera journey relative to the current camera, 4 to 6 keyframes over 18 to 30 seconds.
Return JSON with keys: "summary", "explanation", "keyframes": [{"t": seconds, "advance": forward move in world units (-2..4), "strafe": units (-2..2), "rise": units (-2..2), "yaw_delta_deg": (-150..150), "pitch_delta_deg": (-35..35), "roll_delta_deg": (-25..25), "fov_delta_deg": (-20..20)}].
First keyframe must have t=0 and zero movement. Keep total advance within 5 units so the camera stays near the visible fractal."#
        }
        AiTask::Explain => {
            r#"Task: explain the mathematics of the current formula and its visual parameters in accessible language for a curious visitor. Return JSON with keys: "summary" (one line) and "explanation" (3-6 short sentences). Do not propose changes."#
        }
    };
    let vision_help = if has_vision {
        "\nA downscaled image of the current viewport is attached. Look at it and critique lighting, framing or geometry based on what you actually see. Still return only the strict JSON object described above."
    } else {
        ""
    };
    format!("{schema_help}\n{task_help}{vision_help}")
}

#[derive(Clone, Debug)]
pub struct AiRequest {
    pub provider: AiProvider,
    pub base_url: String,
    pub model: String,
    pub task: AiTask,
    pub scene: ScenePreset,
    /// Optional API key sent as `Authorization: Bearer ...` only when non-empty.
    pub api_key: String,
    /// HTTP read timeout in seconds (clamped to 1..=600).
    pub timeout_s: u64,
    /// Optional downscaled viewport PNG for VLM feedback mode.
    pub vision_png: Option<Vec<u8>>,
}

impl AiRequest {
    /// Request with default timeout/API key and no image.
    pub fn new(
        provider: AiProvider,
        base_url: impl Into<String>,
        model: impl Into<String>,
        task: AiTask,
        scene: ScenePreset,
    ) -> Self {
        Self {
            provider,
            base_url: base_url.into(),
            model: model.into(),
            task,
            scene,
            api_key: String::new(),
            timeout_s: DEFAULT_TIMEOUT_S,
            vision_png: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Vision helpers
// ---------------------------------------------------------------------------

/// Downscale RGBA pixels to at most `VISION_MAX_WIDTH` (768) px wide and encode
/// them as PNG. Images at or below the limit are encoded unchanged.
pub fn encode_vision_png(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("Cannot encode an empty viewport image.".into());
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or("Viewport image dimensions are too large.")?;
    if rgba.len() < expected {
        return Err(format!(
            "Viewport image buffer is too small ({} bytes for {}x{} RGBA).",
            rgba.len(),
            width,
            height
        ));
    }
    let mut img = image::RgbaImage::from_raw(width, height, rgba[..expected].to_vec())
        .ok_or("Could not create a viewport image from the captured pixels.")?;
    if width > VISION_MAX_WIDTH {
        let new_h =
            (((height as f32) * (VISION_MAX_WIDTH as f32) / (width as f32)).round() as u32).max(1);
        img = image::imageops::resize(
            &img,
            VISION_MAX_WIDTH,
            new_h,
            image::imageops::FilterType::Triangle,
        );
    }
    let mut out = Vec::new();
    {
        let encoder = image::codecs::png::PngEncoder::new(&mut out);
        encoder
            .write_image(
                img.as_raw(),
                img.width(),
                img.height(),
                image::ExtendedColorType::Rgba8,
            )
            .map_err(|e| format!("PNG encode failed: {e}"))?;
    }
    Ok(out)
}

/// Data URL for an OpenAI-compatible multimodal image part.
pub fn vision_data_url(png: &[u8]) -> String {
    format!("data:image/png;base64,{}", BASE64.encode(png))
}

/// Base64 payload for an Ollama `images` array.
pub fn vision_base64(png: &[u8]) -> String {
    BASE64.encode(png)
}

/// Build the JSON request body for a chat call. Pure and unit-testable.
pub fn build_chat_body(req: &AiRequest, user_text: &str) -> Value {
    let sys = system_prompt(req.task, req.vision_png.is_some());
    match req.provider {
        AiProvider::LmStudio => {
            let user_content = if let Some(png) = &req.vision_png {
                json!([
                    {"type": "text", "text": user_text},
                    {"type": "image_url", "image_url": {"url": vision_data_url(png)}}
                ])
            } else {
                json!(user_text)
            };
            json!({
                "model": req.model,
                "messages": [
                    {"role": "system", "content": sys},
                    {"role": "user", "content": user_content}
                ],
                "temperature": 0.5,
                "max_tokens": 1800,
                "stream": false,
                "response_format": {"type": "json_object"}
            })
        }
        AiProvider::Ollama => {
            let mut user_msg = json!({"role": "user", "content": user_text});
            if let Some(png) = &req.vision_png {
                user_msg["images"] = json!([vision_base64(png)]);
            }
            json!({
                "model": req.model,
                "messages": [
                    {"role": "system", "content": sys},
                    user_msg
                ],
                "stream": false,
                "format": "json",
                "options": {"temperature": 0.5}
            })
        }
    }
}

fn extract_chat_content(provider: AiProvider, parsed: &Value) -> String {
    match provider {
        AiProvider::LmStudio => {
            let content = &parsed["choices"][0]["message"]["content"];
            if let Some(s) = content.as_str() {
                s.to_string()
            } else if let Some(parts) = content.as_array() {
                parts
                    .iter()
                    .filter_map(|p| p["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            } else {
                String::new()
            }
        }
        AiProvider::Ollama => parsed["message"]["content"]
            .as_str()
            .unwrap_or("")
            .to_string(),
    }
}

/// Run one artistic-director request and convert its answer to a validated proposal.
/// This blocks; call it from a worker thread.
pub fn request_proposal(req: &AiRequest) -> Result<AiProposal, String> {
    request_proposal_with_cancel(req, None)
}

/// Run one artistic-director request with cooperative cancellation.
/// This blocks; call it from a worker thread.
pub fn request_proposal_with_cancel(
    req: &AiRequest,
    cancel: Option<&AiCancel>,
) -> Result<AiProposal, String> {
    check_cancel(cancel)?;
    let current = json!({
        "name": req.scene.name,
        "description": req.scene.description,
        "formula": req.scene.formula,
        "fractal": req.scene.fractal,
        "material": req.scene.material,
        "lighting": req.scene.lighting,
        "camera": req.scene.camera,
        "render": req.scene.render,
        "palette": req.scene.palette,
        "palette_name": req.scene.palette_name,
        "palette_offset": req.scene.palette_offset,
    });
    let mut user = format!(
        "{}\n\nCurrent scene (JSON):\n{}\n\nRespond with the single strict JSON object now.",
        match req.task {
            AiTask::Palette => "Propose a palette for this scene.",
            AiTask::Lighting => "Propose lighting for this scene.",
            AiTask::Parameters => "Propose bounded parameter changes for this scene.",
            AiTask::NameDescribe => "Name and describe this scene.",
            AiTask::Journey => "Propose a camera journey for this scene.",
            AiTask::Explain => "Explain this scene's mathematics.",
        },
        serde_json::to_string(&current).unwrap_or_else(|_| "{}".into())
    );
    if req.vision_png.is_some() {
        user.push_str(
            "\nA viewport screenshot is attached. Critique what you see (lighting, framing, geometry) and refine the proposal accordingly.",
        );
    }
    let url = chat_url(req.provider, &req.base_url);
    let body = build_chat_body(req, &user);
    let response = http_request_with(
        "POST",
        &url,
        Some(&body.to_string()),
        clamp_timeout_s(req.timeout_s),
        &req.api_key,
        cancel,
    )?;
    check_cancel(cancel)?;
    let parsed: Value = serde_json::from_str(&response)
        .map_err(|e| format!("Invalid response JSON from provider: {e}"))?;
    let content = extract_chat_content(req.provider, &parsed);
    if content.trim().is_empty() {
        let err = parsed["error"]["message"]
            .as_str()
            .or_else(|| parsed["error"].as_str())
            .unwrap_or("The model returned an empty message.");
        return Err(format!("Provider error: {err}"));
    }
    check_cancel(cancel)?;
    parse_content(req, &content)
}

fn extract_json(text: &str) -> Option<&str> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    if end > start {
        Some(&text[start..=end])
    } else {
        None
    }
}

macro_rules! reject_non_finite {
    ($label:expr, $($value:expr),+ $(,)?) => {{
        $(
            if !$value.is_finite() {
                return Err(format!("Proposal rejected: {} contains a non-finite value.", $label));
            }
        )+
    }};
}

fn check_camera_finite(c: &CameraPose) -> Result<(), String> {
    reject_non_finite!(
        "camera",
        c.position[0],
        c.position[1],
        c.position[2],
        c.yaw_deg,
        c.pitch_deg,
        c.roll_deg,
        c.fov_deg,
        c.focus_distance,
    );
    Ok(())
}

fn check_fractal_finite(f: &FractalParams) -> Result<(), String> {
    reject_non_finite!(
        "fractal",
        f.power,
        f.scale,
        f.fold,
        f.bailout,
        f.offset[0],
        f.offset[1],
        f.offset[2],
        f.rotation[0],
        f.rotation[1],
        f.rotation[2],
        f.twist,
        f.repeat,
        f.blend,
        f.zoom_2d,
        f.de_scale,
    );
    Ok(())
}

fn check_material_finite(m: &Material) -> Result<(), String> {
    reject_non_finite!(
        "material",
        m.albedo[0],
        m.albedo[1],
        m.albedo[2],
        m.metallic,
        m.roughness,
        m.reflectance,
        m.glass,
        m.emission[0],
        m.emission[1],
        m.emission[2],
        m.emission_strength,
        m.iridescence,
        m.pattern_strength,
    );
    Ok(())
}

fn check_lighting_finite(l: &Lighting) -> Result<(), String> {
    reject_non_finite!(
        "lighting",
        l.key_azimuth,
        l.key_elevation,
        l.key_intensity,
        l.key_color[0],
        l.key_color[1],
        l.key_color[2],
        l.fill_azimuth,
        l.fill_elevation,
        l.fill_intensity,
        l.fill_color[0],
        l.fill_color[1],
        l.fill_color[2],
        l.rim_azimuth,
        l.rim_elevation,
        l.rim_intensity,
        l.rim_color[0],
        l.rim_color[1],
        l.rim_color[2],
        l.point_pos[0],
        l.point_pos[1],
        l.point_pos[2],
        l.point_color[0],
        l.point_color[1],
        l.point_color[2],
        l.point_intensity,
        l.point_radius,
        l.ambient_color[0],
        l.ambient_color[1],
        l.ambient_color[2],
        l.ambient_intensity,
        l.fog_color[0],
        l.fog_color[1],
        l.fog_color[2],
        l.fog_density,
        l.fog_height,
        l.fog_falloff,
        l.volumetric_strength,
        l.exposure,
        l.saturation,
        l.contrast,
        l.vignette,
        l.ao_strength,
        l.shadow_softness,
        l.bloom_threshold,
        l.bloom_strength,
        l.reflection_strength,
        l.film_grain,
        l.flash_limit,
    );
    Ok(())
}

fn check_render_finite(r: &RenderSettings) -> Result<(), String> {
    reject_non_finite!(
        "render",
        r.epsilon,
        r.step_factor,
        r.dof_aperture,
        r.render_scale
    );
    Ok(())
}

fn validated_palette(p: &[[f32; 3]]) -> Result<[[f32; 3]; 6], String> {
    if p.len() != 6 {
        return Err(format!(
            "Proposal rejected: palette must have 6 colors, got {}.",
            p.len()
        ));
    }
    let mut pal = [[0.5f32; 3]; 6];
    for (i, c) in p.iter().enumerate() {
        for j in 0..3 {
            if !c[j].is_finite() {
                return Err("Proposal rejected: palette contains a non-finite value.".into());
            }
            pal[i][j] = c[j].clamp(0.0, 1.5);
        }
    }
    Ok(pal)
}

fn parse_content(req: &AiRequest, content: &str) -> Result<AiProposal, String> {
    if req.task == AiTask::Explain && extract_json(content).is_none() {
        // Explanations do not change the scene; allow plain text from models
        // that ignore JSON mode.
        let text = content.trim();
        if text.is_empty() {
            return Err("The model returned an empty explanation.".into());
        }
        return Ok(AiProposal {
            task: req.task,
            summary: "Mathematical notes".into(),
            explanation: text.to_string(),
            name: None,
            description: None,
            palette: None,
            material: None,
            lighting: None,
            fractal: None,
            camera: None,
            keys: None,
            scene_patch: None,
        });
    }
    let raw_text = if req.task == AiTask::Explain {
        content.to_string()
    } else {
        extract_json(content)
            .ok_or_else(|| {
                format!(
                    "The model did not return JSON: {}",
                    content.chars().take(220).collect::<String>()
                )
            })?
            .to_string()
    };
    let raw: RawProposal = serde_json::from_str(&raw_text).map_err(|e| {
        format!(
            "The model's JSON does not match the strict proposal schema ({e}). Fix the model output or instructions; no changes were applied. Raw answer: {}",
            content.chars().take(240).collect::<String>()
        )
    })?;

    let mut explanation = raw.explanation.clone().unwrap_or_default();
    let mut summary = raw.summary.clone().unwrap_or_default();

    // Start from the current scene. Every accepted change is applied to this
    // copy first; only a completely valid result becomes `scene_patch`.
    let mut patched = req.scene.clone();
    let mut changed = false;

    let mut palette = None;
    if let Some(p) = raw.palette {
        let pal = validated_palette(&p)?;
        patched.palette = pal;
        patched.palette_name = "AI Director".into();
        patched.palette_offset = 0.0;
        palette = Some(pal);
        changed = true;
    }

    let material = if let Some(mut m) = raw.material {
        check_material_finite(&m)?;
        m.validate();
        patched.material = m.clone();
        changed = true;
        Some(m)
    } else {
        None
    };

    let lighting = if let Some(mut l) = raw.lighting {
        check_lighting_finite(&l)?;
        l.validate();
        patched.lighting = l.clone();
        changed = true;
        Some(l)
    } else {
        None
    };

    let fractal = if let Some(mut f) = raw.fractal {
        check_fractal_finite(&f)?;
        let mut keep = req.scene.fractal.clone();
        // Keep structure-defining fields if the model omitted them
        // (serde defaults); only apply values that pass validation.
        keep.power = f.power;
        keep.scale = f.scale;
        keep.fold = f.fold;
        keep.bailout = f.bailout;
        keep.offset = f.offset;
        keep.rotation = f.rotation;
        keep.twist = f.twist;
        keep.symmetry = f.symmetry;
        keep.repeat = f.repeat;
        keep.blend = f.blend;
        keep.de_scale = f.de_scale;
        if f.iterations > 0 {
            keep.iterations = f.iterations;
        }
        f = keep;
        f.validate(req.scene.formula);
        patched.fractal = f.clone();
        changed = true;
        Some(f)
    } else {
        None
    };

    let camera = if let Some(mut c) = raw.camera {
        check_camera_finite(&c)?;
        c.sanitize();
        patched.camera = c.clone();
        changed = true;
        Some(c)
    } else {
        None
    };

    let mut name = raw.name.map(|s| sanitize_text(&s, 80, "AI World"));
    let mut description = raw.description.map(|s| sanitize_text(&s, 600, ""));
    if let Some(n) = &name {
        patched.name = n.clone();
        changed = true;
    }
    if let Some(d) = &description {
        patched.description = d.clone();
        changed = true;
    }

    // Strict nested `scene_patch` object. Applied on top of top-level fields.
    if let Some(sp) = raw.scene_patch {
        if let Some(f) = sp.formula {
            patched.formula = f;
            patched.fractal.validate(f);
            changed = true;
        }
        if let Some(mut f) = sp.fractal {
            check_fractal_finite(&f)?;
            f.validate(patched.formula);
            patched.fractal = f;
            changed = true;
        }
        if let Some(mut m) = sp.material {
            check_material_finite(&m)?;
            m.validate();
            patched.material = m;
            changed = true;
        }
        if let Some(mut l) = sp.lighting {
            check_lighting_finite(&l)?;
            l.validate();
            patched.lighting = l;
            changed = true;
        }
        if let Some(mut c) = sp.camera {
            check_camera_finite(&c)?;
            c.sanitize();
            patched.camera = c;
            changed = true;
        }
        if let Some(mut r) = sp.render {
            check_render_finite(&r)?;
            r.validate();
            patched.render = r;
            changed = true;
        }
        if let Some(p) = sp.palette {
            let pal = validated_palette(&p)?;
            patched.palette = pal;
            patched.palette_name = sp
                .palette_name
                .clone()
                .map(|s| sanitize_text(&s, 48, "AI Director"))
                .unwrap_or_else(|| "AI Director".into());
            changed = true;
        } else if let Some(pn) = sp.palette_name {
            patched.palette_name = sanitize_text(&pn, 48, "Custom");
            changed = true;
        }
        if let Some(po) = sp.palette_offset {
            if !po.is_finite() {
                return Err(
                    "Proposal rejected: palette_offset contains a non-finite value.".into(),
                );
            }
            patched.palette_offset = po.clamp(-64.0, 64.0);
            changed = true;
        }
        if let Some(n) = sp.name {
            let clean = sanitize_text(&n, 80, "AI World");
            patched.name = clean.clone();
            name = Some(clean);
            changed = true;
        }
        if let Some(d) = sp.description {
            let clean = sanitize_text(&d, 600, "");
            patched.description = clean.clone();
            description = Some(clean);
            changed = true;
        }
    }

    let mut keys = None;
    if let Some(kfs) = raw.keyframes {
        if kfs.len() >= 2 {
            let (eye, right, up, fwd, _) = camera_basis(&req.scene.camera);
            let mut out = Vec::new();
            let mut last_t = 0.0f32;
            for (i, k) in kfs.iter().enumerate() {
                let finite = [
                    k.t,
                    k.advance,
                    k.strafe,
                    k.rise,
                    k.yaw_delta_deg,
                    k.pitch_delta_deg,
                    k.roll_delta_deg,
                    k.fov_delta_deg,
                ]
                .iter()
                .all(|v| v.is_finite());
                if !finite {
                    return Err(
                        "Proposal rejected: journey keyframe contains a non-finite value.".into(),
                    );
                }
                let t = if i == 0 {
                    0.0
                } else {
                    k.t.clamp(last_t + 0.5, 120.0)
                };
                last_t = t;
                let advance = if i == 0 {
                    0.0
                } else {
                    k.advance.clamp(-6.0, 7.0)
                };
                let strafe = if i == 0 {
                    0.0
                } else {
                    k.strafe.clamp(-4.0, 4.0)
                };
                let rise = if i == 0 { 0.0 } else { k.rise.clamp(-4.0, 4.0) };
                let mut pose = req.scene.camera.clone();
                let p = eye + fwd * advance + right * strafe + up * rise;
                pose.position = [
                    p.x.clamp(-1.0e4, 1.0e4),
                    p.y.clamp(-1.0e4, 1.0e4),
                    p.z.clamp(-1.0e4, 1.0e4),
                ];
                pose.yaw_deg += if i == 0 {
                    0.0
                } else {
                    k.yaw_delta_deg.clamp(-150.0, 150.0)
                };
                pose.pitch_deg = (pose.pitch_deg
                    + if i == 0 {
                        0.0
                    } else {
                        k.pitch_delta_deg.clamp(-35.0, 35.0)
                    })
                .clamp(-89.0, 89.0);
                pose.roll_deg = (pose.roll_deg
                    + if i == 0 {
                        0.0
                    } else {
                        k.roll_delta_deg.clamp(-25.0, 25.0)
                    })
                .clamp(-180.0, 180.0);
                pose.fov_deg = (pose.fov_deg
                    + if i == 0 {
                        0.0
                    } else {
                        k.fov_delta_deg.clamp(-20.0, 20.0)
                    })
                .clamp(20.0, 110.0);
                pose.sanitize();
                let mut key = CameraKey::from_pose(t, &pose);
                key.easing = Easing::Smooth;
                key.sanitize();
                out.push(key);
            }
            keys = Some(out);
        } else if req.task == AiTask::Journey {
            return Err("Proposal rejected: a journey needs at least 2 keyframes.".into());
        }
    }

    if summary.trim().is_empty() {
        summary = match req.task {
            AiTask::Palette => "Proposed palette".into(),
            AiTask::Lighting => "Proposed lighting".into(),
            AiTask::Parameters => "Proposed fractal parameters".into(),
            AiTask::NameDescribe => name.clone().unwrap_or_else(|| "Proposed name".into()),
            AiTask::Journey => "Proposed camera journey".into(),
            AiTask::Explain => "Mathematical notes".into(),
        };
    }
    if explanation.trim().is_empty() && req.task == AiTask::Explain {
        explanation = content.trim().to_string();
    }

    let scene_patch = if changed && !matches!(req.task, AiTask::Journey | AiTask::Explain) {
        let fixes = patched.validate();
        if !fixes.is_empty() {
            // validate() clamps and reports what it adjusted; the patch is still
            // safe. It is never partially applied: the caller applies this whole
            // validated scene in one undoable command.
        }
        Some(patched)
    } else {
        None
    };

    Ok(AiProposal {
        task: req.task,
        summary,
        explanation,
        name,
        description,
        palette,
        material,
        lighting,
        fractal,
        camera,
        keys,
        scene_patch,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::field_reassign_with_default)]
    use super::*;

    fn req(provider: AiProvider, base_url: &str, task: AiTask) -> AiRequest {
        AiRequest::new(provider, base_url, "m", task, ScenePreset::default())
    }

    #[test]
    fn rejects_remote_https_endpoints() {
        let e = fetch_models(AiProvider::LmStudio, "https://api.example.com/v1").unwrap_err();
        assert!(e.contains("http://"));
    }

    #[test]
    fn rejects_non_loopback_http_endpoints() {
        for url in [
            "http://192.168.1.20:1234/v1",
            "http://example.com/v1",
            "http://10.0.0.2:8080",
        ] {
            let e = fetch_models(AiProvider::LmStudio, url).unwrap_err();
            assert!(e.contains("loopback"), "unexpected error for {url}: {e}");
        }
        // Loopback forms parse without a network connection.
        assert!(split_url("http://localhost:1234/v1").is_ok());
        assert!(split_url("http://127.0.0.1:11434").is_ok());
        assert!(split_url("http://[::1]:8080/v1").is_ok());
    }

    #[test]
    fn palette_proposal_is_clamped_and_complete() {
        let req = req(
            AiProvider::LmStudio,
            "http://127.0.0.1:1234/v1",
            AiTask::Palette,
        );
        let content = r##"{"summary":"Cool night","palette":[[0.1,0.2,0.3],[0.2,0.3,0.4],[0.3,0.4,0.5],[0.4,0.5,0.6],[0.5,0.6,0.7],[9.0,-1.0,0.5]],"explanation":"A cool palette."}"##;
        let p = parse_content(&req, content).unwrap();
        let pal = p.palette.unwrap();
        assert_eq!(pal[5], [1.5, 0.0, 0.5]);
        assert_eq!(p.summary, "Cool night");
        let patch = p.scene_patch.expect("palette should build a scene patch");
        assert_eq!(patch.palette, pal);
        assert_eq!(patch.palette_name, "AI Director");
    }

    #[test]
    fn malformed_palette_is_rejected() {
        let req = req(
            AiProvider::Ollama,
            "http://127.0.0.1:11434",
            AiTask::Palette,
        );
        let content = r#"{"palette":[[0.1,0.2,0.3]],"summary":"bad"}"#;
        assert!(parse_content(&req, content)
            .unwrap_err()
            .contains("6 colors"));
    }

    #[test]
    fn journey_keyframes_are_bounded_and_start_at_zero() {
        let req = req(
            AiProvider::LmStudio,
            "http://127.0.0.1:1234/v1",
            AiTask::Journey,
        );
        let content = r#"{"summary":"Arc","explanation":"","keyframes":[{"t":3.0,"advance":99,"strafe":0,"rise":0,"yaw_delta_deg":0,"pitch_delta_deg":0,"roll_delta_deg":0,"fov_delta_deg":0},{"t":1.0,"advance":99,"strafe":50,"rise":-50,"yaw_delta_deg":500,"pitch_delta_deg":99,"roll_delta_deg":-99,"fov_delta_deg":99},{"t":10.0,"advance":0,"strafe":0,"rise":0,"yaw_delta_deg":0,"pitch_delta_deg":0,"roll_delta_deg":0,"fov_delta_deg":0}]}"#;
        let p = parse_content(&req, content).unwrap();
        let keys = p.keys.unwrap();
        assert_eq!(keys.len(), 3);
        assert_eq!(keys[0].t, 0.0);
        assert_eq!(keys[0].position, req.scene.camera.position);
        assert!(keys[1]
            .position
            .iter()
            .all(|v| v.is_finite() && v.abs() < 1.0e5));
        assert!(keys[1].t >= 0.5);
        assert!(keys[1].pitch_deg >= -89.0 && keys[1].pitch_deg <= 89.0);
        assert!(keys[1].fov_deg <= 110.0);
        assert!(p.scene_patch.is_none());
    }

    #[test]
    fn chat_urls_are_built_for_both_providers() {
        assert_eq!(
            chat_url(AiProvider::LmStudio, "http://127.0.0.1:1234/v1"),
            "http://127.0.0.1:1234/v1/chat/completions"
        );
        assert_eq!(
            chat_url(AiProvider::LmStudio, "http://127.0.0.1:1234/v1/"),
            "http://127.0.0.1:1234/v1/chat/completions"
        );
        assert_eq!(
            chat_url(AiProvider::LmStudio, "http://127.0.0.1:8080"),
            "http://127.0.0.1:8080/v1/chat/completions"
        );
        assert_eq!(
            chat_url(AiProvider::Ollama, "http://127.0.0.1:11434"),
            "http://127.0.0.1:11434/api/chat"
        );
        assert_eq!(
            chat_url(AiProvider::Ollama, "http://127.0.0.1:11434/v1"),
            "http://127.0.0.1:11434/api/chat"
        );
        assert_eq!(
            models_url(AiProvider::LmStudio, "http://127.0.0.1:8080/v1"),
            "http://127.0.0.1:8080/v1/models"
        );
        assert_eq!(
            models_url(AiProvider::Ollama, "http://127.0.0.1:11434/v1"),
            "http://127.0.0.1:11434/api/tags"
        );
    }

    #[test]
    fn model_list_parser_handles_openai_ollama_and_llamacpp_shapes() {
        let openai = json!({"data": [{"id": "qwen2.5"}, {"id": "llama-3.2"}]});
        assert_eq!(parse_model_list(&openai), vec!["qwen2.5", "llama-3.2"]);
        let ollama = json!({"models": [{"name": "llama3.2:latest", "model": "llama3.2:latest"}]});
        assert_eq!(parse_model_list(&ollama), vec!["llama3.2:latest"]);
        let strings = json!({"models": ["local-a", "local-b"]});
        assert_eq!(parse_model_list(&strings), vec!["local-a", "local-b"]);
    }

    #[test]
    fn api_key_header_is_optional_and_never_injects_lines() {
        let none = build_request_head("GET", "/v1/models", "127.0.0.1", 1234, None, "   ");
        assert!(!none.to_ascii_lowercase().contains("authorization"));
        let keyed = build_request_head(
            "POST",
            "/v1/chat/completions",
            "127.0.0.1",
            1234,
            Some(12),
            "secret-token",
        );
        assert!(keyed.contains("Authorization: Bearer secret-token\r\n"));
        assert!(keyed.contains("Content-Length: 12\r\n"));
        let injected = build_request_head(
            "GET",
            "/v1/models",
            "127.0.0.1",
            1234,
            None,
            "abc\r\nX-Evil: 1",
        );
        assert!(!injected.contains("\r\nX-Evil"));
        assert_eq!(
            injected.lines().filter(|l| l.starts_with("X-Evil")).count(),
            0
        );
        assert!(injected.contains("Authorization: Bearer abcX-Evil: 1\r\n"));
    }

    #[test]
    fn timeout_is_clamped() {
        assert_eq!(clamp_timeout_s(0), 1);
        assert_eq!(clamp_timeout_s(60), 60);
        assert_eq!(clamp_timeout_s(9999), MAX_TIMEOUT_S);
    }

    #[test]
    fn chunked_decoder_rejects_oversized_chunks() {
        let data = b"10\r\n0123456789abcdef\r\n0\r\n\r\n";
        assert_eq!(decode_chunked(data, 16).unwrap(), b"0123456789abcdef");
        let err = decode_chunked(data, 15).unwrap_err();
        assert!(err.contains("too large"), "{err}");
        let huge = b"800001\r\n";
        let err = decode_chunked(huge, MAX_RESPONSE_BYTES).unwrap_err();
        assert!(err.contains("too large"), "{err}");
    }

    #[test]
    fn cancellation_handle_is_shared_between_clones() {
        let cancel = AiCancel::new();
        let clone = cancel.clone();
        assert!(!cancel.is_cancelled());
        clone.cancel();
        assert!(cancel.is_cancelled());
        assert!(check_cancel(Some(&cancel))
            .unwrap_err()
            .contains("cancelled"));
    }

    #[test]
    fn connect_any_falls_back_to_next_resolved_address() {
        let dead = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let bad = dead.local_addr().unwrap();
        drop(dead);
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let good = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let _ = listener.accept();
        });
        let stream = connect_any(&[bad, good], "test", Duration::from_millis(150), None);
        assert!(stream.is_ok(), "fallback should reach second address");
        handle.join().unwrap();
    }

    #[test]
    fn strict_scene_patch_is_clamped_and_validated() {
        let mut base = ScenePreset::default();
        base.name = "Base".into();
        let req = AiRequest::new(
            AiProvider::LmStudio,
            "http://127.0.0.1:1234/v1",
            "m",
            AiTask::Parameters,
            base.clone(),
        );
        let content = r#"{
            "summary": "Warm dramatic lighting",
            "explanation": "Changed exposure, faint glass and camera fov.",
            "scene": {
                "name": "Amber Vault",
                "camera": {"position": [1.0, 2.0, 3.0], "yaw_deg": 400.0, "pitch_deg": 90.0, "roll_deg": 0.0, "fov_deg": 120.0, "focus_distance": 4.0},
                "lighting": {"key_azimuth": 42.0, "key_elevation": 34.0, "key_intensity": 99.0, "key_color": [1.0, 0.87, 0.7], "fill_azimuth": 0.0, "fill_elevation": 0.0, "fill_intensity": 0.5, "fill_color": [1.0, 1.0, 1.0], "rim_azimuth": 0.0, "rim_elevation": 0.0, "rim_intensity": 0.5, "rim_color": [1.0, 1.0, 1.0], "point_pos": [0.0, 0.0, 0.0], "point_color": [1.0, 1.0, 1.0], "point_intensity": 0.0, "point_radius": 1.0, "ambient_color": [1.0, 1.0, 1.0], "ambient_intensity": 0.2, "fog_color": [0.1, 0.1, 0.2], "fog_density": 0.01, "fog_height": 2.0, "fog_falloff": 0.2, "volumetric_strength": 0.4, "exposure": 99.0, "saturation": 1.0, "contrast": 1.0, "vignette": 0.2, "ao_strength": 1.0, "shadow_softness": 4.0, "bloom_threshold": 1.0, "bloom_strength": 0.5, "reflection_strength": 0.5, "film_grain": 0.0, "flash_limit": 50.0}
            }
        }"#;
        let p = parse_content(&req, content).unwrap();
        let patched = p.scene_patch.expect("patch should be built");
        assert_eq!(patched.name, "Amber Vault");
        assert!(patched.lighting.exposure <= 5.0 && patched.lighting.key_intensity <= 12.0);
        assert!(patched.camera.pitch_deg <= 89.0);
        assert!(patched.camera.fov_deg <= 110.0);
        // Untouched fields keep the base scene values.
        assert_eq!(patched.formula, base.formula);
        assert_eq!(patched.render, base.render);
        assert_eq!(patched.fractal, base.fractal);
    }

    #[test]
    fn malformed_or_unknown_patch_fields_are_rejected_atomically() {
        let req = req(
            AiProvider::LmStudio,
            "http://127.0.0.1:1234/v1",
            AiTask::Lighting,
        );
        let unknown = r#"{"summary":"x","scene_patch":{"exposure":99.0}}"#;
        let err = parse_content(&req, unknown).unwrap_err();
        assert!(err.contains("strict proposal schema"), "{err}");
        let partial = r#"{"summary":"x","scene_patch":{"lighting":{"exposure":2.0}}}"#;
        // A lighting object that omits required fields is accepted as a complete
        // struct with clamped defaults, never as a partial mutation.
        let p = parse_content(&req, partial).unwrap();
        assert!(p.scene_patch.is_some());
        let bad_palette = r#"{"summary":"x","scene_patch":{"palette":[[1,1,1],[2,2,2],[3,3,3],[4,4,4],[5,5,5]]}}"#;
        assert!(parse_content(&req, bad_palette)
            .unwrap_err()
            .contains("6 colors"));
        let bad_json = "{not json";
        assert!(parse_content(&req, bad_json)
            .unwrap_err()
            .contains("did not return JSON"));
    }

    #[test]
    fn vlm_image_is_downscaled_encoded_and_attached_in_both_apis() {
        // 1536x2 solid image must be scaled to 768 wide.
        let rgba = vec![128u8; 1536 * 2 * 4];
        let png = encode_vision_png(&rgba, 1536, 2).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let decoded = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(decoded.width(), VISION_MAX_WIDTH);
        assert_eq!(decoded.height(), 1);
        // Small images are not upscaled.
        let small = encode_vision_png(&[255u8; 4 * 3 * 4], 4, 3).unwrap();
        let small_img = image::load_from_memory(&small).unwrap().to_rgba8();
        assert_eq!((small_img.width(), small_img.height()), (4, 3));

        let mut req = self::req(
            AiProvider::LmStudio,
            "http://127.0.0.1:1234/v1",
            AiTask::Lighting,
        );
        req.vision_png = Some(png.clone());
        let body = build_chat_body(&req, "hello");
        let content = &body["messages"][1]["content"];
        assert!(content.is_array());
        assert_eq!(content[0]["type"], "text");
        assert_eq!(content[1]["type"], "image_url");
        let url = content[1]["image_url"]["url"].as_str().unwrap();
        assert!(url.starts_with("data:image/png;base64,"));
        assert!(body["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("image of the current viewport"));
        assert!(body["response_format"]["type"] == "json_object");

        let mut oreq = self::req(
            AiProvider::Ollama,
            "http://127.0.0.1:11434",
            AiTask::Lighting,
        );
        oreq.vision_png = Some(png);
        let obody = build_chat_body(&oreq, "hello");
        let images = obody["messages"][1]["images"].as_array().unwrap();
        assert_eq!(images.len(), 1);
        assert!(images[0].as_str().unwrap().len() > 32);
        // Text-only requests keep the plain string content.
        let plain = self::req(
            AiProvider::LmStudio,
            "http://127.0.0.1:1234/v1",
            AiTask::Lighting,
        );
        let pbody = build_chat_body(&plain, "hello");
        assert_eq!(pbody["messages"][1]["content"], "hello");
        assert!(pbody["messages"].as_array().unwrap().len() == 2);
    }

    #[test]
    fn chat_response_content_supports_string_and_parts() {
        let openai = json!({"choices":[{"message":{"content":"{\"summary\":\"ok\"}"}}]});
        assert_eq!(
            extract_chat_content(AiProvider::LmStudio, &openai),
            "{\"summary\":\"ok\"}"
        );
        let parts = json!({"choices":[{"message":{"content":[{"type":"text","text":"a"},{"type":"text","text":"b"}]}}]});
        assert_eq!(extract_chat_content(AiProvider::LmStudio, &parts), "a\nb");
        let ollama = json!({"message":{"content":"hi"}});
        assert_eq!(extract_chat_content(AiProvider::Ollama, &ollama), "hi");
    }
}
