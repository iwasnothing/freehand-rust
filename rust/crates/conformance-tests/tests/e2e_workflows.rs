use conformance_tests::fakes::{load_fixture, MockHttpServer};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use tempfile::tempdir;

fn freehand_bin() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir.parent().unwrap().parent().unwrap();
    let bin = workspace_root.join("target/debug/freehand-app");
    assert!(
        bin.exists(),
        "compiled freehand-app binary not found at {} (run `cargo build -p freehand-app` first)",
        bin.display()
    );
    bin
}

fn raw_http(addr: &str, request: &str) -> String {
    let mut stream = TcpStream::connect(addr).expect("connect to freehand web server");
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(3)))
        .unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut buf = Vec::new();
    let _ = stream.read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).to_string()
}

/// TC-E2E-001 (Covers REQ-01-001, REQ-01-003, REQ-01-004, REQ-02-001, REQ-02-002, REQ-03-001, REQ-04-006)
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tc_e2e_001_cold_start_headless_cli_json_workflow() {
    let sse_fx = load_fixture("wire/responses_sse_turn.json");
    let sse_body: String = sse_fx["sse_frames"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    let srv = MockHttpServer::start_single_response(200, "text/event-stream", sse_body).await;

    let tmp = tempdir().unwrap();
    let fh_home = tmp.path().join("fh-home");
    let workdir = tmp.path().join("work");
    std::fs::create_dir_all(&workdir).unwrap();

    let out = Command::new(freehand_bin())
        .current_dir(&workdir)
        .env("FREEHAND_HOME", &fh_home)
        .env("TEST_API_KEY", "<FAKE_TOKEN>")
        .args([
            "-p",
            "say hello",
            "--json",
            "--api-base",
            &srv.addr,
            "--api-key-env",
            "TEST_API_KEY",
            "--model",
            "gpt-6-astra",
        ])
        .output()
        .expect("spawn freehand-app");

    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let events: Vec<Value> = stdout
        .lines()
        .map(|l| serde_json::from_str(l).expect("valid NDJSON line"))
        .collect();
    assert!(events.iter().any(|e| e["type"] == "session"));
    assert!(events.iter().any(|e| e["type"] == "model_call"));
    let result = events
        .iter()
        .find(|e| e["type"] == "result")
        .expect("result event");
    assert_eq!(result["status"], "done");
    assert_eq!(result["summary"], "Hello");
    assert_eq!(result["usage"]["input_tokens"], 100);

    let sid = result["session"].as_str().expect("session id");
    let sdir = fh_home.join("sessions").join(sid);
    assert!(sdir.join("transcript.json").is_file());
    assert!(sdir.join(".state/meta.json").is_file());
    let mode = std::fs::metadata(&fh_home).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
}

/// TC-E2E-002 (Covers REQ-01-014, REQ-02-004, REQ-02-005, REQ-03-001, REQ-04-006)
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tc_e2e_002_stateful_bash_tool_execution_and_resume() {
    let turn1_sse = concat!(
        "event: response.completed\n",
        "data: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_1\",\"status\":\"completed\",\"model\":\"gpt-6-astra\",\"output\":[{\"type\":\"function_call\",\"call_id\":\"call_1\",\"name\":\"bash\",\"arguments\":\"{\\\"command\\\":\\\"echo e2e-marker > marker.txt\\\"}\"}],\"usage\":{\"input_tokens\":50,\"input_tokens_details\":{\"cached_tokens\":0},\"output_tokens\":10,\"output_tokens_details\":{\"reasoning_tokens\":0}}}}\n\n"
    );
    let turn2_sse = concat!(
        "event: response.completed\n",
        "data: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_2\",\"status\":\"completed\",\"model\":\"gpt-6-astra\",\"output\":[{\"type\":\"message\",\"role\":\"assistant\",\"content\":[{\"type\":\"output_text\",\"text\":\"Marker created.\"}]}],\"usage\":{\"input_tokens\":80,\"input_tokens_details\":{\"cached_tokens\":20},\"output_tokens\":5,\"output_tokens_details\":{\"reasoning_tokens\":0}}}}\n\n"
    );
    let turn3_sse = concat!(
        "event: response.completed\n",
        "data: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_3\",\"status\":\"completed\",\"model\":\"gpt-6-astra\",\"output\":[{\"type\":\"message\",\"role\":\"assistant\",\"content\":[{\"type\":\"output_text\",\"text\":\"Resumed OK.\"}]}],\"usage\":{\"input_tokens\":110,\"input_tokens_details\":{\"cached_tokens\":40},\"output_tokens\":4,\"output_tokens_details\":{\"reasoning_tokens\":0}}}}\n\n"
    );

    let srv = MockHttpServer::start_sequence(vec![
        (200, "text/event-stream", turn1_sse.to_string()),
        (200, "text/event-stream", turn2_sse.to_string()),
        (200, "text/event-stream", turn3_sse.to_string()),
    ])
    .await;

    let tmp = tempdir().unwrap();
    let fh_home = tmp.path().join("fh-home");
    let workdir = tmp.path().join("work");
    std::fs::create_dir_all(&workdir).unwrap();

    // First invocation: executes bash tool and persists session
    let out1 = Command::new(freehand_bin())
        .current_dir(&workdir)
        .env("FREEHAND_HOME", &fh_home)
        .env("TEST_API_KEY", "<FAKE_TOKEN>")
        .args([
            "-p",
            "create marker",
            "--json",
            "--api-base",
            &srv.addr,
            "--api-key-env",
            "TEST_API_KEY",
            "--model",
            "gpt-6-astra",
        ])
        .output()
        .expect("spawn first run");
    assert_eq!(
        out1.status.code(),
        Some(0),
        "stderr1: {}",
        String::from_utf8_lossy(&out1.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(workdir.join("marker.txt"))
            .unwrap()
            .trim(),
        "e2e-marker"
    );
    let res1: Value = String::from_utf8_lossy(&out1.stdout)
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .find(|v| v["type"] == "result")
        .unwrap();
    let sid1 = res1["session"].as_str().unwrap().to_string();
    assert_eq!(res1["summary"], "Marker created.");

    // Second invocation: resume with -c
    let out2 = Command::new(freehand_bin())
        .current_dir(&workdir)
        .env("FREEHAND_HOME", &fh_home)
        .env("TEST_API_KEY", "<FAKE_TOKEN>")
        .args([
            "-c",
            "-p",
            "verify",
            "--json",
            "--api-base",
            &srv.addr,
            "--api-key-env",
            "TEST_API_KEY",
            "--model",
            "gpt-6-astra",
        ])
        .output()
        .expect("spawn resumed run");
    assert_eq!(
        out2.status.code(),
        Some(0),
        "stderr2: {}",
        String::from_utf8_lossy(&out2.stderr)
    );
    let res2: Value = String::from_utf8_lossy(&out2.stdout)
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .find(|v| v["type"] == "result")
        .unwrap();
    assert_eq!(res2["session"].as_str().unwrap(), sid1);
    assert_eq!(res2["summary"], "Resumed OK.");

    let meta: Value = serde_json::from_str(
        &std::fs::read_to_string(
            fh_home
                .join("sessions")
                .join(&sid1)
                .join(".state/meta.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert!(meta["turn"].as_u64().unwrap() >= 3);
}

/// TC-E2E-003 (Covers REQ-04-003, REQ-04-004, REQ-04-005, REQ-05-001, REQ-05-002)
#[test]
fn tc_e2e_003_web_server_assets_security_sse_and_shutdown() {
    let tmp = tempdir().unwrap();
    let fh_home = tmp.path().join("fh-home");
    std::fs::create_dir_all(&fh_home).unwrap();
    std::fs::write(fh_home.join("config.json"), r#"{"web_theme": "dark"}"#).unwrap();

    let mut child = Command::new(freehand_bin())
        .current_dir(tmp.path())
        .env("FREEHAND_HOME", &fh_home)
        .args(["web", "--json", "--port", "0"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn freehand web");

    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut first_line = String::new();
    reader.read_line(&mut first_line).unwrap();
    let info: Value = serde_json::from_str(first_line.trim())
        .unwrap_or_else(|e| panic!("invalid web --json startup line '{first_line}': {e}"));
    let url = info["url"].as_str().expect("url");
    let (base, token) = url.split_once("/?token=").expect("token in url");
    let host_port = base.strip_prefix("http://").unwrap();

    // 1. GET / serves embedded index.html with data-theme="dark" and security headers
    let index_resp = raw_http(
        host_port,
        &format!("GET / HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\n\r\n"),
    );
    assert!(index_resp.starts_with("HTTP/1.1 200"));
    assert!(index_resp.contains("data-theme=\"dark\""));
    assert!(index_resp.contains("Cache-Control: no-store"));
    assert!(index_resp.contains("X-Content-Type-Options: nosniff"));

    // 2. Spoofed Host header -> 403
    let bad_host = raw_http(
        host_port,
        "GET / HTTP/1.1\r\nHost: evil.invalid:1234\r\nConnection: close\r\n\r\n",
    );
    assert!(bad_host.starts_with("HTTP/1.1 403"));

    // 3. Unauthenticated GET /api/state -> 401
    let unauth = raw_http(
        host_port,
        &format!("GET /api/state HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\n\r\n"),
    );
    assert!(unauth.starts_with("HTTP/1.1 401"));

    // 4. Authenticated GET /api/ping -> 200 JSON
    let ping = raw_http(
        host_port,
        &format!(
            "GET /api/ping HTTP/1.1\r\nHost: {host_port}\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
        ),
    );
    assert!(ping.starts_with("HTTP/1.1 200"));
    let ping_body: Value = serde_json::from_str(ping.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(ping_body["version"], "0.1.6");
    assert!(ping_body["pid"].is_u64());

    // 5. Authenticated SSE stream emits hello frame
    let sse = raw_http(
        host_port,
        &format!(
            "GET /api/sessions/demo/events HTTP/1.1\r\nHost: {host_port}\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
        ),
    );
    assert!(sse.starts_with("HTTP/1.1 200"));
    assert!(sse.contains("text/event-stream"));
    assert!(sse.contains("\"type\":\"hello\""));

    // 6. POST /api/shutdown -> 200 + clean process exit
    let shut = raw_http(
        host_port,
        &format!(
            "POST /api/shutdown HTTP/1.1\r\nHost: {host_port}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}"
        ),
    );
    assert!(shut.starts_with("HTTP/1.1 200"));
    let status = child.wait().unwrap();
    assert_eq!(status.code(), Some(0));
}

/// TC-E2E-004 (Covers REQ-04-007, REQ-04-008)
#[test]
fn tc_e2e_004_acp_v1_stdio_json_rpc_lifecycle() {
    let fx = load_fixture("wire/acp_rpc_session.json");
    let tmp = tempdir().unwrap();
    let fh_home = tmp.path().join("fh-home");
    let workdir = tmp.path().join("work");
    std::fs::create_dir_all(&workdir).unwrap();

    let mut child = Command::new(freehand_bin())
        .current_dir(&workdir)
        .env("FREEHAND_HOME", &fh_home)
        .arg("acp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn freehand acp");

    let mut stdin = child.stdin.take().unwrap();
    let init_req = fx["initialize_request"].to_string();
    let new_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "session/new",
        "params": {
            "cwd": workdir.to_string_lossy(),
            "mcpServers": [{"name": "local-mcp", "type": "http", "url": "http://127.0.0.1:9999"}]
        }
    })
    .to_string();

    writeln!(stdin, "{init_req}").unwrap();
    writeln!(stdin, "{init_req}").unwrap();
    writeln!(stdin, "{new_req}").unwrap();
    drop(stdin);

    let out = child.wait_with_output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let lines: Vec<Value> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).expect("valid JSON-RPC line"))
        .collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0]["result"]["protocolVersion"], 1);
    assert_eq!(
        lines[0]["result"]["agentCapabilities"]["mcpCapabilities"]["sse"],
        false
    );
    assert_eq!(lines[1]["error"]["code"], -32600);
    let sid = lines[2]["result"]["sessionId"].as_str().expect("sessionId");
    assert!(fh_home.join("sessions").join(sid).is_dir());
}

/// TC-E2E-005 (Covers REQ-01-003, REQ-03-002, REQ-04-006)
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tc_e2e_005_error_propagation_invalid_config_and_redirect() {
    let tmp = tempdir().unwrap();
    let fh_home = tmp.path().join("fh-home");
    std::fs::create_dir_all(&fh_home).unwrap();

    // 1. Malformed config.json -> exit 2, file preserved
    std::fs::write(fh_home.join("config.json"), "[]").unwrap();
    let bad_cfg = Command::new(freehand_bin())
        .current_dir(tmp.path())
        .env("FREEHAND_HOME", &fh_home)
        .args(["-p", "hi"])
        .output()
        .expect("spawn bad config");
    assert_eq!(bad_cfg.status.code(), Some(2));
    assert_eq!(
        std::fs::read_to_string(fh_home.join("config.json")).unwrap(),
        "[]"
    );

    // 2. Valid config + HTTP 302 redirect from external provider -> exit 1
    std::fs::write(fh_home.join("config.json"), "{}").unwrap();
    let redir = MockHttpServer::start_single_response(302, "text/plain", String::new()).await;
    let redir_out = Command::new(freehand_bin())
        .current_dir(tmp.path())
        .env("FREEHAND_HOME", &fh_home)
        .env("TEST_API_KEY", "<FAKE_TOKEN>")
        .args([
            "-p",
            "hi",
            "--api-base",
            &redir.addr,
            "--api-key-env",
            "TEST_API_KEY",
            "--model",
            "gpt-6-astra",
        ])
        .output()
        .expect("spawn redirect run");
    assert_eq!(redir_out.status.code(), Some(1));
    assert!(!String::from_utf8_lossy(&redir_out.stderr).trim().is_empty());
}
