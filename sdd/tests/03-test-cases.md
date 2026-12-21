# Slice 03 Test Cases — `freehand-adapters` (Providers, WebSocket, Copilot, MCP, Workbench, Gitflow, PTY & Preview)

## `TC-03-001` — Normalized Provider Responses (Responses SSE, Anthropic, Chat Completions)
- **ID**: `TC-03-001`
- **Covers**: `REQ-03-001`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_providers.py`, `tests/test_provider_http.py`
- **Preconditions & Fixtures**: `fixtures/wire/responses_sse_turn.json`, `fixtures/wire/anthropic_messages_turn.json`, `fixtures/wire/chat_completions_turn.json`, local mock server in `conformance-tests/src/fakes.rs`
- **Input / Action**: Send 1 turn through each of `ResponsesProvider`, `AnthropicProvider`, and `ChatProvider` against local mock HTTP server.
- **Expected Outcome**: All three return normalized `NormalizedResponse` with exact `input_tokens` (Anthropic sums `input + cache_read + cache_creation == 170`), `output_tokens`, `status`, and Responses-style stream events.

## `TC-03-002` — Gateway Routing, Account Pinning & No-Redirect Enforcement
- **ID**: `TC-03-002`
- **Covers**: `REQ-03-002`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_api_redirects.py::test_api_requests_require_the_final_url`, `tests/test_azure.py`, `tests/test_bedrock.py`, `tests/test_vertex.py`
- **Preconditions & Fixtures**: `fixtures/wire/provider_quirks_and_gateway.json`
- **Input / Action**: Route `claude-opus-5-5`, `gemini-4-carbon`, and `gpt-6-astra` through gateway; pin `gw-gpt-6-astra` with `accounts: {"gw-": "team-a"}`; return HTTP 302 from mock server.
- **Expected Outcome**: Routes to `anthropic`, `openai-chat`, `openai-responses`; rewrites wire model to `gw/gpt-6-astra@team-a`; HTTP 302 fails with `AdapterError::RedirectNotAllowed` without following `Location`.

## `TC-03-003` — WebSocket RFC 6455 Steering & HTTP SSE Fallback
- **ID**: `TC-03-003`
- **Covers**: `REQ-03-003`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_transport.py`, `tests/test_ws_proxy_ipv6.py`
- **Preconditions & Fixtures**: `fixtures/wire/ws_steering_and_fallback.json`, local mock WS server in `fakes.rs`
- **Input / Action**: Connect via `WsClient`, send `response.create` + concurrent `response.steer`, verify `response.steer.accepted`, and test non-401/429/5xx HTTP 404 WS handshake fallback.
- **Expected Outcome**: Client frames are masked, `Ping` triggers immediate `Pong`, steering merges responses cleanly, and handshake 404 falls back to HTTP SSE.

## `TC-03-004` — Two-Layer Retry, Stall Watch & Image/Reasoning Recovery
- **ID**: `TC-03-004`
- **Covers**: `REQ-03-004`
- **Category**: `error`
- **Upstream Reference**: `tests/test_retry.py`, `tests/test_stream_stall.py::test_a_stream_of_only_keepalives_times_out_and_is_retried`, `tests/test_image_recovery.py`
- **Preconditions & Fixtures**: `fixtures/wire/retry_stall_and_recovery.json`
- **Input / Action**: Replay HTTP 429 with `Retry-After: 2`, HTTP 401 with `chatgpt` auth, SSE stream emitting only `: ping` past stall timeout, and SSL cert error.
- **Expected Outcome**: 429 retries honoring `Retry-After`; 401 refreshes token once; keepalive-only stream raises `StreamStalled` and aborts socket; SSL cert error fails immediately without retry.

## `TC-03-005` — Copilot Bridge NDJSON IPC & Env Scrubbing
- **ID**: `TC-03-005`
- **Covers**: `REQ-03-005`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_copilot.py`, `tests/test_copilot_sdk_contract.py`
- **Preconditions & Fixtures**: `fixtures/wire/copilot_bridge_ipc.json`, fake bridge script
- **Input / Action**: Invoke `CopilotBridge::status()` with `COPILOT_PROVIDER_URL` and `COPILOT_API_URL` set in parent env.
- **Expected Outcome**: Strips BYOK/proxy vars from child env, parses NDJSON `{"result": ...}`, and kills child process group on `close()`.

## `TC-03-006` — MCP HTTP Redirect Block, Cursor Pagination & Unix Socket Daemon
- **ID**: `TC-03-006`
- **Covers**: `REQ-03-006`
- **Category**: `error`
- **Upstream Reference**: `tests/test_mcp_redirect.py`, `tests/test_mcp_pagination.py`, `tests/test_mcp_socket_paths.py`, `tests/test_mcp_persistent_crash.py`
- **Preconditions & Fixtures**: `fixtures/wire/mcp_http_sse_and_pagination.json`, `fixtures/io/mcp_unix_socket_daemon.json`
- **Input / Action**: Hit mock MCP HTTP server returning 307 redirect, repeated `nextCursor`, >50 pages, and server-initiated `sampling/createMessage`; compute socket path for long Unicode `$FREEHAND_HOME`.
- **Expected Outcome**: 307 rejected without forwarding headers; repeated cursor & >50 pages return `McpError`; unknown server request gets `-32601`; socket path >96 bytes falls back to `{tempdir}/fh-mcp-{uid}-{sig}.sock` with `0o600`.

## `TC-03-007` — Workbench Path Containment & Read-Only Git Safety
- **ID**: `TC-03-007`
- **Covers**: `REQ-03-007`
- **Category**: `error`
- **Upstream Reference**: `tests/test_workbench.py`, `tests/test_worktree_files.py`
- **Preconditions & Fixtures**: `fixtures/io/workbench_git_safety.json`
- **Input / Action**: Call `Workbench::read_git` and `Workbench::list_files` on a repo with a malicious `core.hooksPath` and symlink escaping root; preview >2 MB CSV.
- **Expected Outcome**: `read_git` passes `--no-optional-locks -c core.hooksPath=/dev/null -c log.showSignature=false` and disables content filters; escaping symlink returns 403; >2 MB CSV rejected cleanly.

## `TC-03-008` — Gitflow Push Target Drift Guard & Compare URL Fallback
- **ID**: `TC-03-008`
- **Covers**: `REQ-03-008`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_gitflow.py`, `tests/test_git_compare_urls.py`
- **Preconditions & Fixtures**: `fixtures/io/gitflow_push_and_pr.json`
- **Input / Action**: Call `gitflow::push` with mismatched `expect` target, `create_pr` on default branch, and `create_pr` on feature branch without `gh`.
- **Expected Outcome**: Mismatched `expect` returns `409`; PR on default branch refused; feature branch without `gh` returns `created: false` and encoded compare URL.

## `TC-03-009` — POSIX PTY Terminal Lifecycle, Resize Clamping & Buffer Cursor
- **ID**: `TC-03-009`
- **Covers**: `REQ-03-009`
- **Category**: `boundary`
- **Upstream Reference**: `tests/test_terminal_safety.py`, `tests/test_terminal_startup_cleanup.py`
- **Preconditions & Fixtures**: `fixtures/io/terminal_pty_lifecycle.json`
- **Input / Action**: Spawn PTY terminal, write >64 KB payload, resize to `(1, 999)`, spawn 13th concurrent terminal, and close.
- **Expected Outcome**: >64 KB write rejected; resize clamps to `(2, 500)`; 13th terminal rejected (`max 12`); close sends `SIGHUP` -> `SIGKILL` to process group.

## `TC-03-010` — Isolated HTML Preview Sandbox Origin & CSP
- **ID**: `TC-03-010`
- **Covers**: `REQ-03-010`
- **Category**: `error`
- **Upstream Reference**: `tests/test_html_preview.py`
- **Preconditions & Fixtures**: `fixtures/wire/html_preview_sandbox.json`
- **Input / Action**: Mint preview grant, request with spoofed `Host`, request `.env` hidden file, request valid `index.html`, and request >30 MB asset.
- **Expected Outcome**: Spoofed `Host` -> 403; `.env` -> 403; >30 MB -> 413; valid HTML -> 200 with `sandbox allow-scripts; default-src 'none';` CSP scoped to `/{grant}/`.

## `TC-03-011` — Property: WebSocket Frame Masking & Provider Format Conversion
- **ID**: `TC-03-011`
- **Covers**: `REQ-03-002`, `REQ-03-003`
- **Category**: `property`
- **Preconditions & Fixtures**: `proptest` generators in `rust/crates/freehand-adapters/tests/proptests.rs`
- **Input / Action**: Fuzz arbitrary byte payloads through WS frame encode/decode (masking involution) and arbitrary tool call IDs through Anthropic/Mistral ID remappers.
- **Expected Outcome**: Masking is an exact involution; remapped Anthropic tool IDs always match `^[a-zA-Z0-9_-]{1,64}$` and Mistral IDs are always 9 alphanumeric chars.
