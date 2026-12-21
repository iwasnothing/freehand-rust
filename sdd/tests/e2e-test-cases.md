# End-to-End Integration Test Cases (`TC-E2E-*`)

All tests in this specification invoke the **real compiled `freehand-app` binary** across all wired slices (`freehand-core` -> `freehand-engine` -> `freehand-adapters` -> `freehand-app`) with **zero internal mocks**. Only external third-party model API endpoints are backed by local loopback test servers (`conformance-tests/src/fakes.rs`).

---

## `TC-E2E-001` — Cold-Start Headless CLI (`freehand -p --json`) Full Vertical Flow
- **ID**: `TC-E2E-001`
- **Covers**: `REQ-01-001`, `REQ-01-003`, `REQ-01-004`, `REQ-02-001`, `REQ-02-002`, `REQ-03-001`, `REQ-04-006`
- **Category**: `e2e`
- **Graphify Path**: `src_freehand_cli_main` → `src_freehand_runtime_agent_agent` → `src_freehand_runtime_providers`
- **Preconditions & Fixtures**: `fixtures/wire/responses_sse_turn.json`, isolated `$FREEHAND_HOME` + workdir, local loopback mock Responses SSE server.
- **Input / Action**: Spawn real `freehand-app` binary with `-p "say hello" --json --api-base <mock> --api-key-env TEST_API_KEY --model gpt-6-astra` and `TEST_API_KEY=<FAKE_TOKEN>`.
- **Expected Outcome**: Exit code `0`; stdout contains schema-1 NDJSON lines (`session`, `model_call`, `text`, `result` with `summary: "Hello"` and `usage.input_tokens == 100`); `$FREEHAND_HOME/sessions/<sid>/transcript.json` and `.state/meta.json` are persisted on disk with `0o700` home permissions.

## `TC-E2E-002` — Stateful Multi-Step Tool Execution & Session Resume (`-c`)
- **ID**: `TC-E2E-002`
- **Covers**: `REQ-01-014`, `REQ-02-004`, `REQ-02-005`, `REQ-03-001`, `REQ-04-006`
- **Category**: `e2e`
- **Graphify Path**: `src_freehand_cli_main` → `src_freehand_runtime_agent_agent` → `bash` → `transcript.json`
- **Preconditions & Fixtures**: Multi-response loopback mock server: Turn 1 returns a `bash` function call (`echo e2e-marker > marker.txt`); Turn 2 returns final text `"Marker created."`; Turn 3 (resumed with `-c`) returns `"Resumed OK."`.
- **Input / Action**: Spawn real `freehand-app` with `-p "create marker" --json ...`, then spawn a second real `freehand-app` with `-c -p "verify" --json ...` in the same workdir and `$FREEHAND_HOME`.
- **Expected Outcome**: Both invocations exit `0`; `marker.txt` exists on disk with `"e2e-marker"`; Turn 2 request sent to mock server includes the real bash output; second invocation reuses the same `session` ID and increments persisted `meta.json["turn"]`.

## `TC-E2E-003` — Real Loopback Web Server, Embedded `assets/web`, Security & Graceful Shutdown
- **ID**: `TC-E2E-003`
- **Covers**: `REQ-04-003`, `REQ-04-004`, `REQ-04-005`, `REQ-05-001`, `REQ-05-002`
- **Category**: `e2e`
- **Graphify Path**: `src_freehand_cli_main` → `src_freehand_server_hub` → `assets/web/index.html`
- **Preconditions & Fixtures**: `fixtures/wire/server_auth_and_csrf.json`, `fixtures/wire/web_static_bootstrap.json`, isolated `$FREEHAND_HOME` with `config.json` setting `web_theme: "dark"`.
- **Input / Action**: Spawn real `freehand-app web --json --port 0`; parse `{"url", "version"}` from stdout; send real TCP HTTP requests:
  1. `GET /` with valid `Host` -> verify `200`, `data-theme="dark"`, security headers (`Cache-Control: no-store`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`).
  2. `GET /` with spoofed `Host: evil.invalid:1234` -> verify `403`.
  3. `GET /api/state` without auth -> verify `401`.
  4. `GET /api/ping` with `Authorization: Bearer <token>` -> verify `200` + `{build, version, busy, pid}`.
  5. `GET /api/sessions/demo/events` with `Authorization: Bearer <token>` -> verify `text/event-stream` and initial `hello` frame.
  6. `POST /api/shutdown` with `Content-Type: application/json` + Bearer token -> verify `200` and clean process exit (`0`).
- **Expected Outcome**: Every HTTP status, header, body, and graceful process exit matches the specification.

## `TC-E2E-004` — Real ACP v1 JSON-RPC Protocol Over Stdio Pipes
- **ID**: `TC-E2E-004`
- **Covers**: `REQ-04-007`, `REQ-04-008`
- **Category**: `e2e`
- **Graphify Path**: `src_freehand_cli_main` → `src_freehand_acp` → `src_freehand_acp_conversation`
- **Preconditions & Fixtures**: `fixtures/wire/acp_rpc_session.json`, isolated `$FREEHAND_HOME` + workdir.
- **Input / Action**: Spawn real `freehand-app acp` with piped stdin/stdout; write newline-delimited JSON-RPC `initialize`, duplicate `initialize`, and `session/new` (with `cwd` and valid `mcpServers`), then close stdin.
- **Expected Outcome**: First `initialize` returns `protocolVersion: 1` and `mcpCapabilities.sse == false`; duplicate `initialize` returns JSON-RPC error `-32600`; `session/new` returns a non-empty `sessionId` and creates the session directory on disk; closing stdin exits cleanly with code `0`.

## `TC-E2E-005` — End-to-End Error Propagation (Invalid Config & Provider HTTP 302 Redirect)
- **ID**: `TC-E2E-005`
- **Covers**: `REQ-01-003`, `REQ-03-002`, `REQ-04-006`
- **Category**: `e2e`
- **Graphify Path**: `src_freehand_cli_main` → `src_freehand_session_read_settings` / `src_freehand_runtime_providers`
- **Preconditions & Fixtures**: `fixtures/data/config_invalid_compaction.json`, `fixtures/wire/provider_quirks_and_gateway.json`.
- **Input / Action**:
  1. Write malformed `config.json` (`[]`) into `$FREEHAND_HOME` and spawn `freehand-app -p "hi"`.
  2. Write valid `config.json` and spawn `freehand-app -p "hi" --api-base <302-mock> --api-key-env TEST_API_KEY --model gpt-6-astra`.
- **Expected Outcome**: Case 1 exits `2` with diagnostic on stderr and leaves `config.json` untouched on disk. Case 2 refuses the HTTP 302 redirect in `freehand-adapters` and propagates exit code `1` with error output on stderr.
