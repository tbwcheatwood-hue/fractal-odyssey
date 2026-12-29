//! LOCAL MOCK model server for demos and manual UI testing only.
//!
//! It is not a real language model. It returns fixed canned JSON so the AI
//! Director and AI Fractal Lab can be tried without LM Studio or Ollama.
//!
//! Run: `cargo run --example mock_model_server -- 11434`
//! Then set the endpoint to `http://127.0.0.1:11434` (Ollama) or
//! `http://127.0.0.1:11434/v1` (LM Studio).

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

const GENOME_SPEC: &str = r#"{"schema_version":1,"id":"mock-coral","name":"Mock Coral Vault","description":"A canned genome from the local mock server.","prompt":"mock coral","parent_ids":[],"mode":{"genome":{"steps":[{"op":"box_fold","params":[1.0,1.0,1.0,1.0],"vec_arg":[0.0,0.0,0.0,0.0],"enabled":true},{"op":"sphere_fold","params":[0.5,1.0,2.0,0.25],"vec_arg":[0.0,0.0,0.0,0.0],"enabled":true},{"op":"twist","params":[0.4,0.2,0.0,0.0],"vec_arg":[0.0,1.0,0.0,0.0],"enabled":true},{"op":"scale_translate","params":[1.35,0.0,0.0,0.0],"vec_arg":[0.0,0.0,0.0,0.0],"enabled":true}],"base_primitive":"sphere","primitive_params":[1.0,0.35,0.0,0.0],"max_iter":12,"bailout":6.0,"step_fudge":0.85,"orbit_trap_mode":1}},"camera":{"pos":[0.0,0.5,4.2],"target":[0.0,0.0,0.0],"fov_deg":62.0},"palette":{"base_rgb":[0.12,0.65,0.72],"accent_rgb":[0.95,0.35,0.55],"glow_rgb":[0.85,1.0,0.8],"bg_rgb":[0.01,0.03,0.06],"fog_density":0.04},"created_unix":0}"#;

const DIRECTOR_PALETTE: &str = r#"{"summary":"Mock warm palette","explanation":"A canned palette from the local mock model server.","palette":[[0.01,0.01,0.03],[0.15,0.08,0.2],[0.45,0.2,0.5],[0.85,0.4,0.45],[1.0,0.75,0.5],[1.0,0.95,0.8]]}"#;

fn main() {
    let port: u16 = std::env::args()
        .nth(1)
        .and_then(|p| p.parse().ok())
        .unwrap_or(11434);
    let listener = TcpListener::bind(("127.0.0.1", port)).expect("bind mock model server");
    println!("Mock model server (canned replies, not a real model)");
    println!("LM Studio endpoint: http://127.0.0.1:{port}/v1");
    println!("Ollama endpoint:    http://127.0.0.1:{port}");
    for stream in listener.incoming().flatten() {
        handle_client(stream);
    }
}

fn handle_client(mut stream: TcpStream) {
    let Some(request) = read_request(&mut stream) else {
        return;
    };
    let head = request
        .split("\r\n\r\n")
        .next()
        .unwrap_or_default()
        .to_string();
    let body = request
        .split_once("\r\n\r\n")
        .map(|(_, b)| b)
        .unwrap_or_default();
    let first_line = head.lines().next().unwrap_or_default();
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let path = parts
        .next()
        .unwrap_or_default()
        .split('?')
        .next()
        .unwrap_or("/");
    let (status, response) = if method == "GET"
        && (path == "/v1/models" || path == "/models" || path == "/api/tags")
    {
        (
            200,
            r#"{"data":[{"id":"mock-fractal"}],"models":[{"name":"mock-fractal"}]}"#.to_string(),
        )
    } else if method == "POST" && (path == "/v1/chat/completions" || path == "/chat/completions") {
        let content = if body.contains("AI Fractal Inventor") {
            GENOME_SPEC
        } else {
            DIRECTOR_PALETTE
        };
        let escaped = content.replace('\\', "\\\\").replace('"', "\\\"");
        (
            200,
            format!(r#"{{"choices":[{{"message":{{"content":"{escaped}"}}}}]}}"#),
        )
    } else if method == "POST" && path == "/api/chat" {
        let content = if body.contains("AI Fractal Inventor") {
            GENOME_SPEC
        } else {
            DIRECTOR_PALETTE
        };
        let escaped = content.replace('\\', "\\\\").replace('"', "\\\"");
        (200, format!(r#"{{"message":{{"content":"{escaped}"}}}}"#))
    } else if method == "GET" && path == "/" {
        (
            200,
            "Mock model server. Use /v1 or /api endpoints.".to_string(),
        )
    } else {
        (404, r#"{"error":{"message":"Not found"}}"#.to_string())
    };
    let reason = if status == 200 { "OK" } else { "Not Found" };
    let reply = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
        response.len()
    );
    let _ = stream.write_all(reply.as_bytes());
    let _ = stream.flush();
}

fn read_request(stream: &mut TcpStream) -> Option<String> {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    let mut data = Vec::new();
    let mut buf = [0u8; 4096];
    let mut header_end: Option<usize> = None;
    let mut content_length = 0usize;
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                data.extend_from_slice(&buf[..n]);
                if header_end.is_none() {
                    if let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = Some(pos + 4);
                        let head = String::from_utf8_lossy(&data[..pos]).to_ascii_lowercase();
                        for line in head.lines() {
                            if let Some(rest) = line.strip_prefix("content-length:") {
                                content_length = rest.trim().parse().unwrap_or(0);
                            }
                        }
                    }
                }
                if let Some(end) = header_end {
                    if data.len() >= end + content_length {
                        break;
                    }
                }
            }
            Err(_) => break,
        }
    }
    if data.is_empty() {
        None
    } else {
        Some(String::from_utf8_lossy(&data).to_string())
    }
}
