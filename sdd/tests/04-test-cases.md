# Slice 04 Test Cases — `freehand-app` (Controller, HTTP/SSE Server, Daemon, CLI & ACP v1)

## `TC-04-001` — Controller Queue, Steer, Withdrawal & Mid-Turn Config Ordering
- **ID**: `TC-04-001`
- **Covers**: `REQ-04-001`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_queue_withdrawal.py`, `tests/test_server.py::test_a_failed_turn_returns_followups_it_never_started`
- **Preconditions & Fixtures**: `fixtures/api/controller_queue_steer.json`
- **Input / Action**: Submit a turn, enqueue two identical deferred follow-ups and withdraw one by `queue_id`, queue invalid mode `"bad"`, and call `configure("reasoning_effort", "low")` then `configure("model", "gpt-6-astra")` mid-turn.
- **Expected Outcome**: Invalid mode returns `ControlError`; withdrawal removes only the targeted `queue_id`; pending config applies `model` before `reasoning_effort` on turn completion.

## `TC-04-002` — Controller Event Ring Buffer Replay, Rewind & Branch
- **ID**: `TC-04-002`
- **Covers**: `REQ-04-002`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_rewind_preview.py`, `tests/test_session_history.py`
- **Preconditions & Fixtures**: `fixtures/api/controller_rewind_branch.json`
- **Input / Action**: Emit >500 events and call `replay_after(1)` vs `replay_after(490)`; call `rewind(1, "conversation", false)` and `branch(1)`.
- **Expected Outcome**: `replay_after(1)` returns `None` (fell off 500-event ring buffer), `replay_after(490)` returns exact slice; `branch(1)` creates a new session directory with appended `rewind` journal entry.

## `TC-04-003` — Loopback Server Host, Origin, CSRF Content-Type & Scoped Tickets
- **ID**: `TC-04-003`
- **Covers**: `REQ-04-003`
- **Category**: `error`
- **Upstream Reference**: `tests/test_server.py::test_a_held_ticket_is_given_more_time_only_while_it_is_good`
- **Preconditions & Fixtures**: `fixtures/wire/server_auth_and_csrf.json`
- **Input / Action**: Send requests with spoofed `Host: evil.example.invalid`, `POST /api/settings` with `text/plain`, unauthenticated `GET /api/state`, and ticket-scoped `GET /api/sessions/sid1/events` vs out-of-scope `/api/state`.
- **Expected Outcome**: Spoofed `Host` -> 403; non-JSON `POST` -> 415; missing auth -> 401; in-scope ticket -> 200; out-of-scope ticket -> 401/403.

## `TC-04-004` — Web API Routes, Security Headers & SSE Hello/Heartbeat
- **ID**: `TC-04-004`
- **Covers**: `REQ-04-004`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_server.py`, `tests/test_web_server_extras.py`
- **Preconditions & Fixtures**: `fixtures/wire/server_routes_and_sse.json`
- **Input / Action**: Connect to `GET /api/sessions/<sid>/events` with Bearer token, inspect initial event and headers, and verify `GET /api/ping` & `GET /api/state`.
- **Expected Outcome**: First SSE frame is `hello` with `seq` and `state`; response sets `Cache-Control: no-store`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`.

## `TC-04-005` — Background Daemon Reuse, Busy-Shutdown `409` & Idle Exit
- **ID**: `TC-04-005`
- **Covers**: `REQ-04-005`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_daemon.py::test_a_refused_shutdown_never_starts_a_second_server`
- **Preconditions & Fixtures**: `fixtures/io/daemon_lifecycle.json`
- **Input / Action**: Write `web.json` (`0o600`), call `daemon::ensure` with matching build, then stale build while busy (`POST /api/shutdown` -> 409), then idle shutdown.
- **Expected Outcome**: Matching build returns `reused: true, stale: false`; busy stale server is kept (`stale: true`, no second server); idle daemon unlinks `web.json` only if PID matches.

## `TC-04-006` — CLI Argument Parsing, Headless `-p --json` & Exit Codes
- **ID**: `TC-04-006`
- **Covers**: `REQ-04-006`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_no_project.py`, `tests/test_failures.py`
- **Preconditions & Fixtures**: `fixtures/api/cli_flags_and_headless_json.json`
- **Input / Action**: Invoke CLI parser/runner with `-p "hi" --json`, `--provider openai-chat` without `--api-base`, and invalid `config.json`.
- **Expected Outcome**: `-p --json` emits schema-1 NDJSON (`session` -> ... -> `result`) on stdout with exit 0; missing `--api-base` and invalid config exit 2.

## `TC-04-007` — ACP v1 JSON-RPC Handshake, Session Limits, Frame Cap & Stall Shutdown
- **ID**: `TC-04-007`
- **Covers**: `REQ-04-007`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_acp.py::test_a_client_that_does_not_read_stdout_cannot_hold_the_agent_open`
- **Preconditions & Fixtures**: `fixtures/wire/acp_rpc_session.json`, `sdd/schemas/acp-rpc.schema.json`
- **Input / Action**: Send `initialize`, duplicate `initialize`, >16 MiB frame, `session/new`, `session/prompt`, and `session/cancel` over mock stdio pipes.
- **Expected Outcome**: First `initialize` returns `protocolVersion: 1` & capabilities; re-init returns `-32600`; >16 MiB frame returns `-32600`; `session/cancel` resolves prompt with `stopReason: "cancelled"`.

## `TC-04-008` — ACP Session-Scoped MCP Broker Isolation & Tombstones
- **ID**: `TC-04-008`
- **Covers**: `REQ-04-008`
- **Category**: `error`
- **Upstream Reference**: `tests/test_acp_mcp.py::test_connection_errors_do_not_echo_host_secrets`
- **Preconditions & Fixtures**: `fixtures/io/acp_mcp_broker.json`
- **Input / Action**: Validate client MCP specs shadowing a global server name, pass `${SECRET}` literal value, and cancel an in-flight broker call.
- **Expected Outcome**: Shadowing global server rejected; `${SECRET}` is not expanded (`_literal: true`); tombstones written to `session.json["acp_mcp_names"]`; cancel kills active worker process group.

## `TC-04-009` — Differential Parity: Headless CLI `-p --json` Upstream vs Rust
- **ID**: `TC-04-009`
- **Covers**: `REQ-04-006`
- **Category**: `differential`
- **Preconditions & Fixtures**: `fixtures/api/cli_flags_and_headless_json.json`, local mock Responses HTTP server (`#[ignore]` / `--features diff-upstream`)
- **Input / Action**: Run identical `-p "say hello" --json` command against both upstream Python `freehand` and compiled Rust `freehand` binary pointed at the same mock server in isolated temp dirs.
- **Expected Outcome**: Exit codes match (`0`), NDJSON event types and final `result.summary` match after normalizing timestamps/session IDs.
