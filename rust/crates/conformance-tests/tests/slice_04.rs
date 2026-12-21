use conformance_tests::fakes::load_fixture;
use freehand_app::{acp, acp_mcp, cli, control, daemon, server, AppError};
use tempfile::tempdir;

/// TC-04-001 (Covers REQ-04-001)
#[test]
fn tc_04_001_controller_queue_steer_and_invalid_mode() {
    let _fx = load_fixture("api/controller_queue_steer.json");
    let tmp = tempdir().unwrap();
    let mut ctl = control::Controller::new(tmp.path());
    assert!(matches!(
        ctl.send("hi", "invalid"),
        Err(AppError::Control(_))
    ));
    assert!(ctl.send("hi", "steer").is_ok());
}

/// TC-04-002 (Covers REQ-04-002)
#[test]
fn tc_04_002_controller_ring_buffer_replay() {
    let _fx = load_fixture("api/controller_rewind_branch.json");
    let tmp = tempdir().unwrap();
    let ctl = control::Controller::new(tmp.path());
    assert_eq!(ctl.replay_after(0), Some(vec![]));
}

/// TC-04-003 (Covers REQ-04-003)
#[test]
fn tc_04_003_server_host_csrf_and_auth_checks() {
    let _fx = load_fixture("wire/server_auth_and_csrf.json");
    assert!(matches!(
        server::check_request_security(
            8080,
            "evil.example.invalid:8080",
            "GET",
            "/",
            None,
            None,
            None
        ),
        Err(AppError::Http(403, _))
    ));
    assert!(matches!(
        server::check_request_security(
            8080,
            "127.0.0.1:8080",
            "POST",
            "/api/settings",
            Some("text/plain"),
            Some("Bearer tok"),
            None
        ),
        Err(AppError::Http(415, _))
    ));
    assert!(matches!(
        server::check_request_security(
            8080,
            "127.0.0.1:8080",
            "GET",
            "/api/state",
            None,
            None,
            None
        ),
        Err(AppError::Http(401, _))
    ));
}

/// TC-04-004 (Covers REQ-04-004)
#[test]
fn tc_04_004_sse_hello_frame_format() {
    let _fx = load_fixture("wire/server_routes_and_sse.json");
    let frame = server::sse_hello_frame(1, &serde_json::json!({"busy": false}));
    assert!(frame.starts_with("id: 1\ndata: "));
    assert!(frame.ends_with("\n\n"));
    assert!(frame.contains("\"type\":\"hello\""));
}

/// TC-04-005 (Covers REQ-04-005)
#[test]
fn tc_04_005_daemon_ensure_lifecycle() {
    let _fx = load_fixture("io/daemon_lifecycle.json");
    let tmp = tempdir().unwrap();
    let info = daemon::ensure(tmp.path(), "build-001").unwrap();
    assert!(info.url.starts_with("http://127.0.0.1:"));
}

/// TC-04-006 (Covers REQ-04-006)
#[test]
fn tc_04_006_cli_flags_and_headless_validation() {
    let _fx = load_fixture("api/cli_flags_and_headless_json.json");
    let inv = cli::parse_args(&["freehand", "-p", "hello", "--json"]).unwrap();
    assert_eq!(inv.print_task.as_deref(), Some("hello"));
    assert!(inv.json);

    let err = cli::parse_args(&["freehand", "--provider", "openai-chat"]);
    assert!(matches!(err, Err(AppError::Cli(2, _))));
}

/// TC-04-007 (Covers REQ-04-007)
#[test]
fn tc_04_007_acp_rpc_initialize_and_frame_limit() {
    let fx = load_fixture("wire/acp_rpc_session.json");
    let mut srv = acp::AcpServer::new();
    let req_bytes = fx["initialize_request"].to_string().into_bytes();
    let resp = srv.handle_frame(&req_bytes).unwrap();
    assert_eq!(resp["result"]["protocolVersion"], 1);
    assert_eq!(
        resp["result"]["agentCapabilities"]["mcpCapabilities"]["sse"],
        false
    );

    // Re-init rejected with -32600
    assert!(matches!(
        srv.handle_frame(&req_bytes),
        Err(AppError::Rpc(-32600, _))
    ));

    // Frame > 16 MiB rejected with -32600
    let huge = vec![b' '; acp::MAX_FRAME_BYTES + 1];
    assert!(matches!(
        srv.handle_frame(&huge),
        Err(AppError::Rpc(-32600, _))
    ));
}

/// TC-04-008 (Covers REQ-04-008)
#[test]
fn tc_04_008_acp_mcp_broker_shadow_rejection() {
    let _fx = load_fixture("io/acp_mcp_broker.json");
    let specs = serde_json::json!([{"name": "global-srv", "type": "http", "url": "https://mcp.example.invalid"}]);
    assert!(acp_mcp::validate_client_servers(&specs, &["global-srv"]).is_err());
}
