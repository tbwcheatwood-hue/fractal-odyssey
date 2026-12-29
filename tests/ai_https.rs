//! End-to-end HTTPS tests for the AI client: a local TLS server with a trusted
//! test certificate, custom CA opt-in, and endpoint validation before refresh.

mod common;

use fractal_odyssey::ai::{
    self, endpoint_host_label, fetch_models_with_config_cancel_full, format_request_log,
    request_raw_chat, test_connection, validate_ca_certificate, validate_endpoint_with_ca,
    AiProvider,
};
use serde_json::json;
use std::io::Write;

fn openai_response(content: &str) -> String {
    json!({"choices": [{"message": {"content": content}}]}).to_string()
}

fn write_ca(dir: &std::path::Path, pem: &str) -> String {
    let path = dir.join("test-ca.pem");
    let mut file = std::fs::File::create(&path).expect("create test CA file");
    file.write_all(pem.as_bytes()).expect("write test CA file");
    path.to_string_lossy().to_string()
}

#[test]
fn https_model_discovery_and_chat_work_with_trusted_custom_ca() {
    let server = common::spawn_https_server(vec![
        (200, json!({"data": [{"id": "qwen2.5"}]}).to_string()),
        (200, openai_response("remote https answer")),
    ]);
    let dir = common::temp_dir("https-ca");
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let ca_path = write_ca(&dir, &server.ca_cert_pem);
    let base = format!("{}/v1", server.base_url);

    // Loopback-only policy rejects HTTPS before any connection.
    let err = fetch_models_with_config_cancel_full(
        AiProvider::LmStudio,
        &base,
        "remote-key",
        5,
        false,
        Some(&ca_path),
        None,
    )
    .expect_err("loopback-only mode must reject HTTPS");
    assert!(err.to_lowercase().contains("https"), "{err}");

    let models = fetch_models_with_config_cancel_full(
        AiProvider::LmStudio,
        &base,
        "remote-key",
        5,
        true,
        Some(&ca_path),
        None,
    )
    .expect("HTTPS model discovery with trusted CA");
    assert_eq!(models, vec!["qwen2.5"]);

    let answer = request_raw_chat(
        AiProvider::LmStudio,
        &base,
        "qwen2.5",
        "remote-key",
        5,
        "system prompt",
        "user prompt",
        None,
        true,
        Some(&ca_path),
        None,
    )
    .expect("HTTPS chat with trusted CA");
    assert_eq!(answer, "remote https answer");

    let requests = server.finish();
    assert_eq!(requests.len(), 2);
    assert!(requests[0].starts_with("GET /v1/models HTTP/1.1"));
    assert!(requests[0].contains("Authorization: Bearer remote-key"));
    assert!(requests[1].starts_with("POST /v1/chat/completions HTTP/1.1"));
    assert!(requests[1].contains("qwen2.5"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn https_without_trusted_ca_fails_certificate_verification() {
    let server = common::spawn_https_server(vec![(200, json!({"data": []}).to_string())]);
    let base = format!("{}/v1", server.base_url);
    let err =
        fetch_models_with_config_cancel_full(AiProvider::LmStudio, &base, "", 5, true, None, None)
            .expect_err("untrusted self-signed server must fail");
    assert!(
        err.to_lowercase().contains("tls") || err.to_lowercase().contains("certificate"),
        "unexpected error: {err}"
    );
    let _ = server.finish();
}

#[test]
fn connection_test_reports_success_tls_and_auth_errors() {
    let server = common::spawn_https_server(vec![(
        200,
        json!({"data": [{"id": "qwen2.5"}]}).to_string(),
    )]);
    let dir = common::temp_dir("https-test-conn");
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let ca_path = write_ca(&dir, &server.ca_cert_pem);
    let base = format!("{}/v1", server.base_url);
    let ok = test_connection(
        AiProvider::LmStudio,
        &base,
        "key",
        5,
        true,
        Some(&ca_path),
        None,
    )
    .expect("trusted HTTPS connection test");
    assert!(ok.contains("Connection OK"), "{ok}");
    assert!(ok.contains("1 model"), "{ok}");
    server.finish();

    let server = common::spawn_https_server(vec![(
        401,
        json!({"error": {"message": "bad key"}}).to_string(),
    )]);
    let ca_path = write_ca(&dir, &server.ca_cert_pem);
    let base = format!("{}/v1", server.base_url);
    let err = test_connection(
        AiProvider::LmStudio,
        &base,
        "wrong-key",
        5,
        true,
        Some(&ca_path),
        None,
    )
    .expect_err("401 must fail the connection test");
    assert!(err.contains("Authentication failed"), "{err}");
    server.finish();

    // Host labels drop paths and queries, and malformed URLs leak nothing.
    assert_eq!(
        endpoint_host_label("https://example.com:8443/v1?api_key=secret"),
        "example.com:8443"
    );
    assert_eq!(
        endpoint_host_label("http://user:pass@example.com/v1"),
        "(invalid endpoint)"
    );
    let log = format_request_log("example.com:443", false, 42, "HTTP 401 bad key");
    assert!(log.contains("FAILED") && log.contains("42 ms") && log.contains("example.com:443"));
    assert!(!log.contains("wrong-key"));
    let redacted = ai::redact_secret("server said: wrong-key rejected", "wrong-key");
    assert!(!redacted.contains("wrong-key"));
    assert!(redacted.contains("[hidden]"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn invalid_or_untrusted_ca_paths_are_rejected_early() {
    let dir = common::temp_dir("https-bad-ca");
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let missing = dir.join("missing.pem").to_string_lossy().to_string();
    assert!(validate_ca_certificate(&missing).is_err());

    let garbage = dir.join("garbage.pem");
    std::fs::write(&garbage, "not a certificate").expect("write garbage file");
    let garbage = garbage.to_string_lossy().to_string();
    assert!(validate_ca_certificate(&garbage).is_err());

    // A valid CA file is only accepted when remote access is opted in.
    let certified = rcgen::generate_simple_self_signed(vec!["localhost".to_string()])
        .expect("generate test certificate");
    let ca_path = write_ca(&dir, &certified.cert.pem());
    let base = "https://localhost:443/v1";
    assert!(validate_ca_certificate(&ca_path).is_ok());
    let err = validate_endpoint_with_ca(base, false, Some(&ca_path))
        .expect_err("CA must require the remote opt-in");
    assert!(err.to_lowercase().contains("ca"), "{err}");
    assert!(validate_endpoint_with_ca(base, true, Some(&ca_path)).is_ok());
    assert!(validate_endpoint_with_ca(base, true, Some(&missing)).is_err());

    // Fetch validates the endpoint and CA before connecting.
    let err =
        fetch_models_with_config_cancel_full(AiProvider::LmStudio, base, "", 2, false, None, None)
            .expect_err("endpoint validation runs before model refresh");
    assert!(
        err.to_lowercase().contains("https") || err.to_lowercase().contains("remote"),
        "{err}"
    );

    // Converting a plain URL to a remote one is rejected by the same check.
    assert!(ai::validate_endpoint("http://192.168.1.50:1234/v1", false).is_err());
    assert!(ai::validate_endpoint("http://192.168.1.50:1234/v1", true).is_ok());

    let _ = std::fs::remove_dir_all(&dir);
}
