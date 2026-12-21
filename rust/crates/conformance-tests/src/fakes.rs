use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Resolve the repository root containing `fixtures/` and `assets/`.
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .expect("workspace root")
        .to_path_buf()
}

/// Load a sanitized golden JSON fixture from `fixtures/<rel>`.
pub fn load_fixture(rel: &str) -> Value {
    let path = repo_root().join("fixtures").join(rel);
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read fixture {}: {e}", path.display()));
    serde_json::from_str(&raw)
        .unwrap_or_else(|e| panic!("invalid JSON in fixture {}: {e}", path.display()))
}

/// Reusable offline loopback HTTP/SSE mock server (zero external network calls).
pub struct MockHttpServer {
    pub addr: String,
    pub recorded_requests: Arc<Mutex<Vec<String>>>,
    handle: tokio::task::JoinHandle<()>,
}

impl MockHttpServer {
    pub async fn start_single_response(
        status: u16,
        content_type: &'static str,
        body: String,
    ) -> Self {
        Self::start_sequence(vec![(status, content_type, body)]).await
    }

    pub async fn start_sequence(responses: Vec<(u16, &'static str, String)>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        let addr = format!("http://127.0.0.1:{port}");
        let recorded = Arc::new(Mutex::new(Vec::new()));
        let rec_clone = Arc::clone(&recorded);
        let handle = tokio::spawn(async move {
            for (status, content_type, body) in responses {
                if let Ok((mut sock, _)) = listener.accept().await {
                    let mut buf = vec![0u8; 65_536];
                    if let Ok(n) = sock.read(&mut buf).await {
                        let req = String::from_utf8_lossy(&buf[..n]).to_string();
                        rec_clone.lock().unwrap().push(req);
                    }
                    let resp = format!(
                        "HTTP/1.1 {status} OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                    let _ = sock.shutdown().await;
                }
            }
        });
        Self {
            addr,
            recorded_requests: recorded,
            handle,
        }
    }
}

impl Drop for MockHttpServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}
