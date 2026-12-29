//! Optional local AI artistic director.
//!
//! Supports LM Studio (OpenAI-compatible `/v1/chat/completions`) and Ollama
//! (`/api/chat`) on a local HTTP endpoint. The AI only proposes bounded data:
//! every proposed palette, material, light, parameter set, camera, or camera
//! keyframe is validated against the deterministic scene schema before use.
//! Geometry is always evaluated by the fractal engine; the model never draws it.

use crate::model::*;
use crate::navigation::camera_basis;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiProvider {
    LmStudio,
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
}

#[derive(Default, Deserialize)]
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
}

// ---------------------------------------------------------------------------
// Tiny local HTTP client (plain HTTP only, no TLS dependency)
// ---------------------------------------------------------------------------

fn split_url(url: &str) -> Result<(String, u16, String), String> {
    let trimmed = url.trim().trim_end_matches('/');
    let rest = trimmed
        .strip_prefix("http://")
        .ok_or("Only local http:// endpoints are supported (for example http://127.0.0.1:1234/v1).")?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse::<u16>().map_err(|_| "Invalid port in endpoint URL.")?),
        None => (authority.to_string(), 80),
    };
    if host.is_empty() {
        return Err("Endpoint URL has no host.".into());
    }
    Ok((host, port, path.to_string()))
}

fn decode_chunked(mut data: &[u8]) -> Result<Vec<u8>, String> {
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
        if data.len() < size + 2 {
            return Err("Truncated chunked HTTP response.".into());
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size + 2..];
    }
    Ok(out)
}

fn http_request(method: &str, url: &str, body: Option<&str>, timeout_s: u64) -> Result<String, String> {
    let (host, port, path) = split_url(url)?;
    let addr_str = format!("{host}:{port}");
    let addrs: Vec<SocketAddr> = std::net::ToSocketAddrs::to_socket_addrs(&addr_str)
        .map_err(|e| format!("Cannot resolve {addr_str}: {e}"))?
        .collect();
    let addr = addrs.first().copied().ok_or_else(|| format!("No address for {addr_str}"))?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(700))
        .map_err(|e| format!("Could not connect to {addr_str}. Is the local provider running? ({e})"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(timeout_s)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let body_bytes = body.unwrap_or("").as_bytes();
    let request = if body.is_some() {
        format!(
            "{method} {path} HTTP/1.1\r\nHost: {host}:{port}\r\nContent-Type: application/json\r\nAccept: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
            body_bytes.len()
        )
    } else {
        format!("{method} {path} HTTP/1.1\r\nHost: {host}:{port}\r\nAccept: application/json\r\nConnection: close\r\n\r\n")
    };
    let mut req_bytes = request.into_bytes();
    if body.is_some() {
        req_bytes.extend_from_slice(body_bytes);
    }
    stream.write_all(&req_bytes).map_err(|e| format!("HTTP write failed: {e}"))?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).map_err(|e| format!("HTTP read failed: {e}"))?;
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
    let chunked = head.to_ascii_lowercase().contains("transfer-encoding: chunked");
    let body_raw = &raw[split + 4..];
    let body_bytes = if chunked {
        decode_chunked(body_raw).unwrap_or_else(|_| body_raw.to_vec())
    } else {
        body_raw.to_vec()
    };
    let text = String::from_utf8_lossy(&body_bytes).to_string();
    if !(200..300).contains(&status) {
        return Err(format!("Local provider returned HTTP {status}: {}", text.chars().take(240).collect::<String>()));
    }
    Ok(text)
}

fn model_path_tail(base_url: &str) -> &'static str {
    let b = base_url.trim().trim_end_matches('/');
    if b.ends_with("/v1") {
        ""
    } else {
        "/v1"
    }
}

/// Fetch available model identifiers from a local provider.
pub fn fetch_models(provider: AiProvider, base_url: &str) -> Result<Vec<String>, String> {
    let base = base_url.trim().trim_end_matches('/');
    match provider {
        AiProvider::LmStudio => {
            let url = format!("{base}{}/models", model_path_tail(base_url));
            let text = http_request("GET", &url, None, 8)?;
            let v: Value = serde_json::from_str(&text).map_err(|e| format!("Invalid model list JSON: {e}"))?;
            let list: Vec<String> = v["data"]
                .as_array()
                .map(|arr| arr.iter().filter_map(|m| m["id"].as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            if list.is_empty() {
                Err("LM Studio returned no models. Load a model in LM Studio and try again.".into())
            } else {
                Ok(list)
            }
        }
        AiProvider::Ollama => {
            let url = format!("{base}/api/tags");
            let text = http_request("GET", &url, None, 8)?;
            let v: Value = serde_json::from_str(&text).map_err(|e| format!("Invalid model list JSON: {e}"))?;
            let list: Vec<String> = v["models"]
                .as_array()
                .map(|arr| arr.iter().filter_map(|m| m["name"].as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            if list.is_empty() {
                Err("Ollama returned no models. Pull a model (for example: ollama pull llama3.2) and try again.".into())
            } else {
                Ok(list)
            }
        }
    }
}

fn chat_url(provider: AiProvider, base_url: &str) -> String {
    let base = base_url.trim().trim_end_matches('/');
    match provider {
        AiProvider::LmStudio => format!("{base}{}/chat/completions", model_path_tail(base_url)),
        AiProvider::Ollama => format!("{base}/api/chat"),
    }
}

fn system_prompt(task: AiTask) -> String {
    let schema_help = r#"
You are the optional artistic director inside FRACTAL ODYSSEY, a GPU fractal explorer.
Return ONLY one JSON object (no markdown fences, no prose outside JSON).
Never claim to generate geometry: the deterministic engine evaluates all geometry.
Bounded ranges:
- fractal.power 2..16, scale 0.5..4, fold 0.05..3, bailout 1.5..64, offset xyz -2..2, rotation deg -180..180,
  twist -2..2, symmetry 0..12, repeat 0 (keep 0 unless asked), blend 0..1, iterations: 3D 4..20, zoom_2d -2..16, de_scale 0.3..2.5.
- palette: exactly 6 RGB triples, each component 0..1.5, ordered dark -> mid -> light -> accent.
- material: albedo rgb 0..2, metallic 0..1, roughness 0.04..1, reflectance 0..1, glass 0..1, emission rgb 0..2, emission_strength 0..8, iridescence 0..1.
- lighting: all fields must be finite. Intensities 0..8, exposure 0.1..5, fog_density 0..1, fog_color rgb 0..2.
- camera: position xyz, yaw_deg, pitch_deg (-89..89), roll_deg, fov_deg 20..110, focus_distance 0.05..100.
When you return a category object, return the COMPLETE object with all of its fields (copy unchanged fields from the current scene).
"#;
    let task_help = match task {
        AiTask::Palette => r#"Task: propose a fresh palette for the current world. Return JSON with keys: "summary" (one line), "explanation" (2-4 sentences on the mood), "palette" (6 RGB triples). You may also return a complete "lighting" object that harmonizes with it."#,
        AiTask::Lighting => r#"Task: propose a lighting mood. Return JSON with keys: "summary", "explanation", and a complete "lighting" object."#,
        AiTask::Parameters => r#"Task: propose a bounded surreal variation of the current world. Return JSON with keys: "summary", "explanation", and a complete "fractal" object. Do not change the formula. Keep de_scale >= 0.75 and iterations <= 16 so it stays stable."#,
        AiTask::NameDescribe => r#"Task: give this world an evocative name and a short gallery description. Return JSON with keys: "name" (max 6 words), "description" (max 45 words), "summary", "explanation"."#,
        AiTask::Journey => r#"Task: propose a cinematic camera journey relative to the current camera, 4 to 6 keyframes over 18 to 30 seconds.
Return JSON with keys: "summary", "explanation", "keyframes": [{"t": seconds, "advance": forward move in world units (-2..4), "strafe": units (-2..2), "rise": units (-2..2), "yaw_delta_deg": (-150..150), "pitch_delta_deg": (-35..35), "roll_delta_deg": (-25..25), "fov_delta_deg": (-20..20)}].
First keyframe must have t=0 and zero movement. Keep total advance within 5 units so the camera stays near the visible fractal."#,
        AiTask::Explain => r#"Task: explain the mathematics of the current formula and its visual parameters in accessible language for a curious visitor. Return JSON with keys: "summary" (one line) and "explanation" (3-6 short sentences). Do not propose changes."#,
    };
    format!("{schema_help}\n{task_help}")
}

#[derive(Clone, Debug)]
pub struct AiRequest {
    pub provider: AiProvider,
    pub base_url: String,
    pub model: String,
    pub task: AiTask,
    pub scene: ScenePreset,
}

/// Run one artistic-director request and convert its answer to a validated proposal.
/// This blocks; call it from a worker thread.
pub fn request_proposal(req: &AiRequest) -> Result<AiProposal, String> {
    let current = json!({
        "name": req.scene.name,
        "description": req.scene.description,
        "formula": req.scene.formula,
        "fractal": req.scene.fractal,
        "material": req.scene.material,
        "lighting": req.scene.lighting,
        "camera": req.scene.camera,
        "palette": req.scene.palette,
    });
    let user = format!(
        "{}\n\nCurrent scene (JSON):\n{}\n\nRespond with the single JSON object now.",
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
    let url = chat_url(req.provider, &req.base_url);
    let body = match req.provider {
        AiProvider::LmStudio => json!({
            "model": req.model,
            "messages": [
                {"role": "system", "content": system_prompt(req.task)},
                {"role": "user", "content": user}
            ],
            "temperature": 0.7,
            "max_tokens": 1600,
            "stream": false
        }),
        AiProvider::Ollama => json!({
            "model": req.model,
            "messages": [
                {"role": "system", "content": system_prompt(req.task)},
                {"role": "user", "content": user}
            ],
            "stream": false,
            "format": "json",
            "options": {"temperature": 0.7}
        }),
    };
    let response = http_request("POST", &url, Some(&body.to_string()), 120)?;
    let parsed: Value = serde_json::from_str(&response).map_err(|e| format!("Invalid response JSON from provider: {e}"))?;
    let content = match req.provider {
        AiProvider::LmStudio => parsed["choices"][0]["message"]["content"].as_str().unwrap_or("").to_string(),
        AiProvider::Ollama => parsed["message"]["content"].as_str().unwrap_or("").to_string(),
    };
    if content.trim().is_empty() {
        let err = parsed["error"]["message"].as_str().unwrap_or("The model returned an empty message.");
        return Err(format!("Provider error: {err}"));
    }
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

fn parse_content(req: &AiRequest, content: &str) -> Result<AiProposal, String> {
    let raw_text = if req.task == AiTask::Explain {
        content.to_string()
    } else {
        extract_json(content).ok_or_else(|| format!("The model did not return JSON: {}", content.chars().take(220).collect::<String>()))?.to_string()
    };
    let raw: RawProposal = serde_json::from_str(&raw_text).map_err(|e| {
        format!(
            "The model's JSON does not match the proposal schema ({e}). Raw answer: {}",
            content.chars().take(240).collect::<String>()
        )
    })?;
    let mut explanation = raw.explanation.clone().unwrap_or_default();
    let mut summary = raw.summary.clone().unwrap_or_default();
    let mut palette = None;
    if let Some(p) = raw.palette {
        if p.len() != 6 {
            return Err(format!("Proposal rejected: palette must have 6 colors, got {}.", p.len()));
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
        palette = Some(pal);
    }
    let material = raw.material.map(|mut m| {
        m.validate();
        m
    });
    let lighting = raw.lighting.map(|mut l| {
        l.validate();
        l
    });
    let fractal = raw.fractal.map(|mut f| {
        f.validate(req.scene.formula);
        f
    });
    let camera = raw.camera.map(|mut c| {
        c.sanitize();
        c
    });
    let mut keys = None;
    if let Some(kfs) = raw.keyframes {
        if kfs.len() >= 2 {
            let (eye, right, up, fwd, _) = camera_basis(&req.scene.camera);
            let mut out = Vec::new();
            let mut last_t = 0.0f32;
            for (i, k) in kfs.iter().enumerate() {
                let finite = [k.t, k.advance, k.strafe, k.rise, k.yaw_delta_deg, k.pitch_delta_deg, k.roll_delta_deg, k.fov_delta_deg]
                    .iter()
                    .all(|v| v.is_finite());
                if !finite {
                    return Err("Proposal rejected: journey keyframe contains a non-finite value.".into());
                }
                let t = if i == 0 { 0.0 } else { k.t.clamp(last_t + 0.5, 120.0) };
                last_t = t;
                let advance = if i == 0 { 0.0 } else { k.advance.clamp(-6.0, 7.0) };
                let strafe = if i == 0 { 0.0 } else { k.strafe.clamp(-4.0, 4.0) };
                let rise = if i == 0 { 0.0 } else { k.rise.clamp(-4.0, 4.0) };
                let mut pose = req.scene.camera.clone();
                let p = eye + fwd * advance + right * strafe + up * rise;
                pose.position = [p.x.clamp(-1.0e4, 1.0e4), p.y.clamp(-1.0e4, 1.0e4), p.z.clamp(-1.0e4, 1.0e4)];
                pose.yaw_deg = pose.yaw_deg + if i == 0 { 0.0 } else { k.yaw_delta_deg.clamp(-150.0, 150.0) };
                pose.pitch_deg = (pose.pitch_deg + if i == 0 { 0.0 } else { k.pitch_delta_deg.clamp(-35.0, 35.0) }).clamp(-89.0, 89.0);
                pose.roll_deg = (pose.roll_deg + if i == 0 { 0.0 } else { k.roll_delta_deg.clamp(-25.0, 25.0) }).clamp(-180.0, 180.0);
                pose.fov_deg = (pose.fov_deg + if i == 0 { 0.0 } else { k.fov_delta_deg.clamp(-20.0, 20.0) }).clamp(20.0, 110.0);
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
            AiTask::NameDescribe => raw.name.clone().unwrap_or_else(|| "Proposed name".into()),
            AiTask::Journey => "Proposed camera journey".into(),
            AiTask::Explain => "Mathematical notes".into(),
        };
    }
    if explanation.trim().is_empty() && req.task == AiTask::Explain {
        explanation = content.trim().to_string();
    }
    Ok(AiProposal {
        task: req.task,
        summary,
        explanation,
        name: raw.name.map(|s| sanitize_text(&s, 80, "AI World")),
        description: raw.description.map(|s| sanitize_text(&s, 600, "")),
        palette,
        material,
        lighting,
        fractal,
        camera,
        keys,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_remote_https_endpoints() {
        let e = fetch_models(AiProvider::LmStudio, "https://api.example.com/v1").unwrap_err();
        assert!(e.contains("http://"));
    }

    #[test]
    fn palette_proposal_is_clamped_and_complete() {
        let req = AiRequest {
            provider: AiProvider::LmStudio,
            base_url: "http://127.0.0.1:1234/v1".into(),
            model: "m".into(),
            task: AiTask::Palette,
            scene: ScenePreset::default(),
        };
        let content = r##"{"summary":"Cool night","palette":[[0.1,0.2,0.3],[0.2,0.3,0.4],[0.3,0.4,0.5],[0.4,0.5,0.6],[0.5,0.6,0.7],[9.0,-1.0,0.5]],"explanation":"A cool palette."}"##;
        let p = parse_content(&req, content).unwrap();
        let pal = p.palette.unwrap();
        assert_eq!(pal[5], [1.5, 0.0, 0.5]);
        assert_eq!(p.summary, "Cool night");
    }

    #[test]
    fn malformed_palette_is_rejected() {
        let req = AiRequest {
            provider: AiProvider::Ollama,
            base_url: "http://127.0.0.1:11434".into(),
            model: "m".into(),
            task: AiTask::Palette,
            scene: ScenePreset::default(),
        };
        let content = r#"{"palette":[[0.1,0.2,0.3]],"summary":"bad"}"#;
        assert!(parse_content(&req, content).unwrap_err().contains("6 colors"));
    }

    #[test]
    fn journey_keyframes_are_bounded_and_start_at_zero() {
        let req = AiRequest {
            provider: AiProvider::LmStudio,
            base_url: "http://127.0.0.1:1234/v1".into(),
            model: "m".into(),
            task: AiTask::Journey,
            scene: ScenePreset::default(),
        };
        let content = r#"{"summary":"Arc","explanation":"","keyframes":[{"t":3.0,"advance":99,"strafe":0,"rise":0,"yaw_delta_deg":0,"pitch_delta_deg":0,"roll_delta_deg":0,"fov_delta_deg":0},{"t":1.0,"advance":99,"strafe":50,"rise":-50,"yaw_delta_deg":500,"pitch_delta_deg":99,"roll_delta_deg":-99,"fov_delta_deg":99},{"t":10.0,"advance":0,"strafe":0,"rise":0,"yaw_delta_deg":0,"pitch_delta_deg":0,"roll_delta_deg":0,"fov_delta_deg":0}]}"#;
        let p = parse_content(&req, content).unwrap();
        let keys = p.keys.unwrap();
        assert_eq!(keys.len(), 3);
        assert_eq!(keys[0].t, 0.0);
        assert_eq!(keys[0].position, req.scene.camera.position);
        assert!(keys[1].position.iter().all(|v| v.is_finite() && v.abs() < 1.0e5));
        assert!(keys[1].t >= 0.5);
        assert!(keys[1].pitch_deg >= -89.0 && keys[1].pitch_deg <= 89.0);
        assert!(keys[1].fov_deg <= 110.0);
    }

    #[test]
    fn chat_urls_are_built_for_both_providers() {
        assert_eq!(chat_url(AiProvider::LmStudio, "http://127.0.0.1:1234/v1"), "http://127.0.0.1:1234/v1/chat/completions");
        assert_eq!(chat_url(AiProvider::LmStudio, "http://127.0.0.1:1234/v1/"), "http://127.0.0.1:1234/v1/chat/completions");
        assert_eq!(chat_url(AiProvider::Ollama, "http://127.0.0.1:11434"), "http://127.0.0.1:11434/api/chat");
    }
}
