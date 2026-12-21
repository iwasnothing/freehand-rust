use conformance_tests::fakes::{load_fixture, MockHttpServer};

/// TC-04-009 (Covers REQ-04-006, Category: differential)
/// Gated behind `#[ignore]` (run with `--features diff-upstream -- --ignored` once Rust binary is implemented).
#[tokio::test]
#[ignore = "differential parity test requires implemented Rust binary and local Python upstream"]
async fn tc_04_009_differential_headless_cli_parity() {
    let _fx = load_fixture("api/cli_flags_and_headless_json.json");
    let sse_fx = load_fixture("wire/responses_sse_turn.json");
    let sse_body: String = sse_fx["sse_frames"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    let _srv = MockHttpServer::start_single_response(200, "text/event-stream", sse_body).await;
    todo!("Invoke both upstream python freehand and Rust freehand -p --json and diff normalized NDJSON")
}
