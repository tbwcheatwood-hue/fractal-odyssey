//! Shared helpers for integration tests. A tiny loopback HTTP server lets the
//! AI client tests exercise real request/response handling without a network.

#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub struct MockServer {
    pub base_url: String,
    handle: JoinHandle<Vec<String>>,
}

impl MockServer {
    /// Wait for the server thread and return the captured raw requests.
    pub fn finish(self) -> Vec<String> {
        self.handle.join().expect("mock server thread panicked")
    }
}

/// Start a loopback HTTP server that answers `responses.len()` sequential
/// requests. Each item is `(status, body)`. The returned `base_url` has no
/// trailing slash (for example `http://127.0.0.1:43123`).
pub fn spawn_http_server(responses: Vec<(u16, String)>) -> MockServer {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback test server");
    let port = listener.local_addr().unwrap().port();
    let handle = thread::spawn(move || {
        let mut captured = Vec::new();
        for (status, body) in responses {
            let (mut stream, _) = listener.accept().expect("accept test request");
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            let request = read_request(&mut stream);
            captured.push(request);
            let reason = if (200..300).contains(&status) {
                "OK"
            } else if status == 400 {
                "Bad Request"
            } else {
                "Error"
            };
            let response = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(response.as_bytes());
            let _ = stream.flush();
        }
        captured
    });
    MockServer {
        base_url: format!("http://127.0.0.1:{port}"),
        handle,
    }
}

fn read_request<R: Read>(stream: &mut R) -> String {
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
                    if let Some(pos) = find_bytes(&data, b"\r\n\r\n") {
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
    String::from_utf8_lossy(&data).to_string()
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// A loopback HTTPS test server with a self-signed certificate for
/// `localhost`. The PEM certificate is returned so tests can trust it.
pub struct HttpsMockServer {
    pub base_url: String,
    pub ca_cert_pem: String,
    handle: JoinHandle<Vec<String>>,
}

impl HttpsMockServer {
    pub fn finish(self) -> Vec<String> {
        self.handle
            .join()
            .expect("HTTPS mock server thread panicked")
    }
}

/// Start a loopback HTTPS server that answers `responses.len()` sequential
/// requests with one self-signed certificate for `localhost`.
pub fn spawn_https_server(responses: Vec<(u16, String)>) -> HttpsMockServer {
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};

    let certified = rcgen::generate_simple_self_signed(vec!["localhost".to_string()])
        .expect("generate self-signed test certificate");
    let ca_cert_pem = certified.cert.pem();
    let cert_der = CertificateDer::from(certified.cert.der().to_vec());
    let key_der = PrivatePkcs8KeyDer::from(certified.key_pair.serialize_der());

    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("safe TLS versions")
        .with_no_client_auth()
        .with_single_cert(vec![cert_der], PrivateKeyDer::Pkcs8(key_der))
        .expect("server certificate config");
    let config = Arc::new(config);

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback HTTPS test server");
    let port = listener.local_addr().unwrap().port();
    let handle = thread::spawn(move || {
        let mut captured = Vec::new();
        for (status, body) in responses {
            let (stream, _) = listener.accept().expect("accept HTTPS test request");
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            let conn = match rustls::ServerConnection::new(config.clone()) {
                Ok(conn) => conn,
                Err(_) => {
                    captured.push(String::new());
                    continue;
                }
            };
            let mut tls = rustls::StreamOwned::new(conn, stream);
            let request = read_request(&mut tls);
            captured.push(request);
            let reason = if (200..300).contains(&status) {
                "OK"
            } else if status == 400 {
                "Bad Request"
            } else {
                "Error"
            };
            let response = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = tls.write_all(response.as_bytes());
            let _ = tls.flush();
            tls.conn.send_close_notify();
        }
        captured
    });
    HttpsMockServer {
        base_url: format!("https://localhost:{port}"),
        ca_cert_pem,
        handle,
    }
}

/// Unique temporary directory path for tests that need files.
pub fn temp_dir(name: &str) -> std::path::PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "fractal-odyssey-test-{name}-{}-{stamp}",
        std::process::id()
    ))
}
