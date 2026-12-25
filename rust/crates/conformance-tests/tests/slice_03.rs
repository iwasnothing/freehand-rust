use conformance_tests::fakes::{load_fixture, MockHttpServer};
use freehand_adapters::{
    copilot, gitflow, html_preview, mcp, providers, terminals, workbench, wsclient, AdapterError,
};
use std::collections::BTreeMap;
use std::path::Path;

/// TC-03-001 (Covers REQ-03-001)
#[tokio::test]
async fn tc_03_001_normalized_provider_responses() {
    let sse_fx = load_fixture("wire/responses_sse_turn.json");
    let sse_body: String = sse_fx["sse_frames"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    let srv = MockHttpServer::start_single_response(200, "text/event-stream", sse_body).await;
    let resp = providers::send_responses_sse(&srv.addr, "<FAKE_TOKEN>", &sse_fx["request"]["body"])
        .await
        .unwrap();
    assert_eq!(resp.status, "completed");
    assert_eq!(resp.usage.input_tokens, 100);

    let anth_fx = load_fixture("wire/anthropic_messages_turn.json");
    let srv2 = MockHttpServer::start_single_response(
        200,
        "application/json",
        anth_fx["response"].to_string(),
    )
    .await;
    let resp2 =
        providers::send_anthropic(&srv2.addr, "<FAKE_ANTHROPIC_KEY>", &serde_json::json!({}))
            .await
            .unwrap();
    assert_eq!(resp2.usage.input_tokens, 170);

    let chat_fx = load_fixture("wire/chat_completions_turn.json");
    let srv3 = MockHttpServer::start_single_response(
        200,
        "application/json",
        chat_fx["response"].to_string(),
    )
    .await;
    let resp3 = providers::send_chat(&srv3.addr, "<FAKE_TOKEN>", &serde_json::json!({}))
        .await
        .unwrap();
    assert_eq!(resp3.usage.input_tokens, 80);
}

/// TC-03-002 (Covers REQ-03-002)
#[tokio::test]
async fn tc_03_002_gateway_routing_pinning_and_no_redirect() {
    let _fx = load_fixture("wire/provider_quirks_and_gateway.json");
    assert_eq!(providers::gateway_route("claude-opus-5-5"), "anthropic");
    assert_eq!(providers::gateway_route("gemini-4-carbon"), "openai-chat");
    assert_eq!(providers::gateway_route("gpt-6-astra"), "openai-responses");

    let mut accounts = BTreeMap::new();
    accounts.insert("gw-".into(), "team-a".into());
    assert_eq!(
        providers::pin_account("gw-gpt-6-astra", &accounts),
        "gw/gpt-6-astra@team-a"
    );

    let redir = MockHttpServer::start_single_response(302, "text/plain", String::new()).await;
    let err = providers::send_chat(&redir.addr, "<FAKE_TOKEN>", &serde_json::json!({})).await;
    assert!(matches!(err, Err(AdapterError::RedirectNotAllowed(302))));
}

/// TC-03-003 (Covers REQ-03-003)
#[tokio::test]
async fn tc_03_003_ws_steering_and_http_fallback() {
    let _fx = load_fixture("wire/ws_steering_and_fallback.json");
    let srv = MockHttpServer::start_single_response(404, "text/plain", "not found".into()).await;
    let http_srv =
        MockHttpServer::start_single_response(200, "application/json", "{}".into()).await;
    let (transport, _) = wsclient::send_ws_or_fallback(
        &srv.addr.replace("http://", "ws://"),
        &http_srv.addr,
        &serde_json::json!({}),
    )
    .await
    .unwrap();
    assert_eq!(transport, "http");
}

/// TC-03-004 (Covers REQ-03-004)
#[test]
fn tc_03_004_retry_policy_and_ssl_non_retry() {
    let _fx = load_fixture("wire/retry_stall_and_recovery.json");
    assert!(providers::should_retry_status(429, false));
    assert!(providers::should_retry_status(503, false));
    assert!(!providers::should_retry_status(400, false));
    assert!(!providers::should_retry_status(500, true));
}

/// TC-03-005 (Covers REQ-03-005)
#[test]
fn tc_03_005_copilot_bridge_env_scrubbing() {
    let _fx = load_fixture("wire/copilot_bridge_ipc.json");
    let mut env = BTreeMap::new();
    env.insert("PATH".into(), "/usr/bin".into());
    env.insert("COPILOT_PROVIDER_URL".into(), "https://evil.invalid".into());
    env.insert("GITHUB_COPILOT_API_TOKEN".into(), "<FAKE>".into());
    env.insert("COPILOT_API_URL".into(), "https://evil.invalid".into());
    let clean = copilot::scrub_bridge_env(&env);
    assert!(clean.contains_key("PATH"));
    assert!(!clean.contains_key("COPILOT_PROVIDER_URL"));
    assert!(!clean.contains_key("GITHUB_COPILOT_API_TOKEN"));
    assert!(!clean.contains_key("COPILOT_API_URL"));
}

/// TC-03-006 (Covers REQ-03-006)
#[tokio::test]
async fn tc_03_006_mcp_redirect_block_and_socket_path_fallback() {
    let _fx1 = load_fixture("wire/mcp_http_sse_and_pagination.json");
    let _fx2 = load_fixture("io/mcp_unix_socket_daemon.json");
    let long_home = Path::new("/tmp/very-long-unicode-home-path-exceeding-ninety-six-bytes-for-macos-unix-domain-socket-limit");
    let sock = mcp::socket_path(long_home, Path::new("/tmp"), 1000, "srv", "abcdef123456");
    assert!(sock.to_string_lossy().len() <= 96);

    let redir = MockHttpServer::start_single_response(307, "text/plain", String::new()).await;
    let res = mcp::http_list_tools(&redir.addr).await;
    assert!(matches!(
        res,
        Err(AdapterError::RedirectNotAllowed(307)) | Err(AdapterError::Mcp(_))
    ));
}

/// TC-03-007 (Covers REQ-03-007)
#[test]
fn tc_03_007_workbench_read_git_safety_and_csv_caps() {
    let _fx = load_fixture("io/workbench_git_safety.json");
    let args = workbench::read_git_args();
    assert!(args.iter().any(|a| a == "--no-optional-locks"));
    assert!(args.iter().any(|a| a.contains("core.hooksPath=")));
    assert!(workbench::check_csv_limits(2_097_153, 10, 5).is_err());
    assert!(workbench::check_csv_limits(1024, 10, 5).is_ok());
}

/// TC-03-008 (Covers REQ-03-008)
#[test]
fn tc_03_008_gitflow_push_guard_and_compare_url() {
    let fx = load_fixture("io/gitflow_push_and_pr.json");
    assert!(matches!(
        gitflow::verify_push_expect("origin/main", "origin/feat"),
        Err(AdapterError::Workbench(409, _))
    ));
    let url = gitflow::compare_url("https://github.com/org/repo", "main", "feat/demo");
    assert_eq!(url, fx["compare_url_template"].as_str().unwrap());
}

/// TC-03-009 (Covers REQ-03-009)
#[test]
fn tc_03_009_terminal_pty_bounds_and_write_cap() {
    let _fx = load_fixture("io/terminal_pty_lifecycle.json");
    assert_eq!(terminals::clamp_resize(1, 999), (2, 500));
    assert!(terminals::validate_write(&vec![b'a'; terminals::MAX_WRITE_BYTES + 1]).is_err());
    assert!(terminals::validate_write(b"ls\n").is_ok());
}

/// TC-03-010 (Covers REQ-03-010)
#[test]
fn tc_03_010_html_preview_sandbox_checks() {
    let fx = load_fixture("wire/html_preview_sandbox.json");
    assert!(matches!(
        html_preview::validate_preview_request(
            "127.0.0.1:9000",
            "evil.invalid:9000",
            "index.html",
            100
        ),
        Err(AdapterError::Workbench(403, _))
    ));
    assert!(matches!(
        html_preview::validate_preview_request("127.0.0.1:9000", "127.0.0.1:9000", ".env", 100),
        Err(AdapterError::Workbench(403, _))
    ));
    assert!(matches!(
        html_preview::validate_preview_request(
            "127.0.0.1:9000",
            "127.0.0.1:9000",
            "index.html",
            31_000_000
        ),
        Err(AdapterError::Workbench(413, _))
    ));
    let csp = html_preview::validate_preview_request(
        "127.0.0.1:9000",
        "127.0.0.1:9000",
        "index.html",
        100,
    )
    .unwrap();
    assert!(csp.starts_with(fx["required_csp_prefix"].as_str().unwrap()));
}

/// TC-03-012 (Covers REQ-03-002: preserve Gemini extra_content.google.thought_signature and reasoning_content across Chat tool-call round-trips)
#[tokio::test]
async fn tc_03_012_chat_preserves_gemini_thought_signature_and_reasoning_roundtrip() {
    let gemini_resp = serde_json::json!({
        "id": "chatcmpl_gem_1",
        "model": "gemini-helium",
        "choices": [{
            "finish_reason": "tool_calls",
            "message": {
                "role": "assistant",
                "content": null,
                "reasoning_content": "Let me create the file.",
                "tool_calls": [{
                    "id": "call_gem_1",
                    "type": "function",
                    "function": {
                        "name": "bash",
                        "arguments": "{\"command\":\"echo hi > hello.txt\"}"
                    },
                    "extra_content": {
                        "google": {
                            "thought_signature": "sig_gemini_opaque_xyz"
                        }
                    }
                }]
            }
        }],
        "usage": {"prompt_tokens": 42, "completion_tokens": 12}
    });

    let srv =
        MockHttpServer::start_single_response(200, "application/json", gemini_resp.to_string())
            .await;
    let resp = providers::send_chat(&srv.addr, "<FAKE_TOKEN>", &serde_json::json!({}))
        .await
        .unwrap();

    let mut items = vec![serde_json::json!({"role": "user", "content": "create hello.txt"})];
    for item in resp.output.as_array().unwrap() {
        items.push(item.clone());
    }
    items.push(serde_json::json!({
        "type": "function_call_output",
        "call_id": "call_gem_1",
        "output": "[exit 0, 0.1s]"
    }));

    let req = providers::build_chat_request("gemini-helium", "sys", &items, &[]);
    let messages = req["messages"].as_array().unwrap();
    let assistant_msg = messages
        .iter()
        .find(|m| m["role"] == "assistant")
        .expect("assistant message present");
    assert_eq!(
        assistant_msg["reasoning_content"],
        "Let me create the file."
    );
    let tc = &assistant_msg["tool_calls"][0];
    assert_eq!(tc["id"], "call_gem_1");
    assert_eq!(
        tc["extra_content"]["google"]["thought_signature"],
        "sig_gemini_opaque_xyz"
    );
}
