# FreeHand Rust Port — Vertical-Slice Implementation Checklist

> **Upstream Pin**: `microsoft/FreeHand` @ `200c7d95865d81901c6dc2d9a33a64de433e7803` (`v0.1.6`)
> **Workflow**: Approve this SDD bundle first, then execute Mode 2 (`generate-tests slice=<NN>`) followed by Mode 3 (`implement-rust slice=<NN>`) in topological order.

---

## Slice 01 — `crates/freehand-core` (Schemas, Auth, Config, Session State & Metadata)

- **Spec**: `sdd/01-schemas-auth-session-metadata.md`
- **Schemas**: `sdd/schemas/auth.schema.json`, `sdd/schemas/config.schema.json`, `sdd/schemas/session-meta.schema.json`, `sdd/schemas/transcript.schema.json`
- **Fixtures**: `fixtures/io/home_permissions.json`, `fixtures/data/auth_valid.json`, `fixtures/data/config_valid.json`, `fixtures/data/config_invalid_compaction.json`, `fixtures/data/credential_precedence.json`, `fixtures/data/connections_profiles.json`, `fixtures/io/trust_boundaries.json`, `fixtures/io/safepath_cases.json`, `fixtures/io/shellenv_policy.json`, `fixtures/data/image_validation.json`, `fixtures/data/model_efforts.json`, `fixtures/data/calltrace_roundtrip.json`, `fixtures/data/pricing_cases.json`, `fixtures/data/workbench_state_patch.json`, `fixtures/data/session_meta_recovery.json`

- [x] **01.1** Scaffold Cargo workspace (`rust/Cargo.toml`) and `crates/freehand-core` with typed error enums (`thiserror`) and `serde` models.
- [x] **01.2** Implement `HomePaths`, `SafePath` (`REQ-01-001`, `REQ-01-007`), and `ShellEnvFilter` (`REQ-01-008`).
- [x] **01.3** Implement `AuthStore`, `ConfigStore`, `CredentialResolver`, and `Connections` with atomic `0o600` writes and `flock` locking (`REQ-01-002`–`REQ-01-005`).
- [x] **01.4** Implement folder trust, `ImageBlobStore` (magic + structural checks), `ModelMetadata` / `ModelIcons` (embedded `assets/model-*.json`), `CallTrace`, `PricingTable` / `Stats`, `WorkbenchStateDb` (`SQLite`), and `SessionStore` recovery (`REQ-01-006`, `REQ-01-009`–`REQ-01-014`).
- [x] **01.5** Verify: `cargo test --manifest-path rust/Cargo.toml -p freehand-core` and `cargo clippy --manifest-path rust/Cargo.toml -p freehand-core --all-targets -- -D warnings`.

---

## Slice 02 — `crates/freehand-engine` (Agent Loop, Bash, Compaction, Hooks, Snapshots & Export)

- **Spec**: `sdd/02-agent-loop-bash-compaction-snapshots.md`
- **Fixtures**: `fixtures/api/tool_specs_and_prompt.json`, `fixtures/api/agent_turn_lifecycle.json`, `fixtures/data/status_line_format.json`, `fixtures/io/bash_truncation_and_timeout.json`, `fixtures/data/transcript_edit_rollback.json`, `fixtures/api/steering_and_interrupt.json`, `fixtures/data/compaction_cutpoints.json`, `fixtures/io/hooks_execution.json`, `fixtures/io/snapshots_rewind_merge.json`, `fixtures/data/progress_suggestions_export.json`

- [x] **02.1** Define `ModelProvider` and `AgentObserver` traits; embed `assets/prompt.md` and `assets/runtime/run.sh`; implement `tool_specs` and prompt substitution (`REQ-02-001`).
- [x] **02.2** Implement `Agent` turn loop, `session.lock`, status meter line, `bash` process-group runner + truncation, transcript edit detection/rollback, and steering/interrupt tidying (`REQ-02-002`–`REQ-02-006`).
- [x] **02.3** Implement optional auto-compaction & overflow fallback (`compaction`), user-only non-blocking `hooks`, shadow-git `snapshots` with atomic index + 3-way merge rewind, `progress` reminders, `suggestions`, and HTML `export` (`REQ-02-007`–`REQ-02-010`).
- [x] **02.4** Verify: `cargo test --manifest-path rust/Cargo.toml -p freehand-engine` and `cargo clippy --manifest-path rust/Cargo.toml -p freehand-engine --all-targets -- -D warnings`.

---

## Slice 03 — `crates/freehand-adapters` (Providers, WebSocket, Copilot Bridge, MCP, Workbench, Gitflow, PTY & Preview)

- **Spec**: `sdd/03-providers-mcp-workbench-io.md`
- **Fixtures**: `fixtures/wire/responses_sse_turn.json`, `fixtures/wire/anthropic_messages_turn.json`, `fixtures/wire/chat_completions_turn.json`, `fixtures/wire/provider_quirks_and_gateway.json`, `fixtures/wire/ws_steering_and_fallback.json`, `fixtures/wire/retry_stall_and_recovery.json`, `fixtures/wire/copilot_bridge_ipc.json`, `fixtures/wire/mcp_http_sse_and_pagination.json`, `fixtures/io/mcp_unix_socket_daemon.json`, `fixtures/io/workbench_git_safety.json`, `fixtures/io/gitflow_push_and_pr.json`, `fixtures/io/terminal_pty_lifecycle.json`, `fixtures/wire/html_preview_sandbox.json`

- [x] **03.1** Implement `Responses` (HTTP SSE + RFC 6455 WebSocket steering with Happy-Eyeballs TCP & proxy `CONNECT`), `Chat`, `Anthropic` (including Vertex/Bedrock/Foundry + prompt cache keepalive), gateway routing, format conversion, and two-layer retry/stall watch (`REQ-03-001`–`REQ-03-004`).
- [x] **03.2** Implement `Copilot` NDJSON subprocess IPC client (`REQ-03-005`) and `McpClient` + `AF_UNIX` persistent socket daemon (`REQ-03-006`).
- [x] **03.3** Implement `Workbench` (safe read-only git, file tree, CSV), `Gitflow` (push guard, PR/compare URL, worktrees), POSIX PTY `TerminalManager`, and isolated `HtmlPreviewServer` (`REQ-03-007`–`REQ-03-010`).
- [x] **03.4** Verify: `cargo test --manifest-path rust/Cargo.toml -p freehand-adapters` (100% offline with mock servers; zero live network calls).

---

## Slice 04 — `crates/freehand-app` (Controller, HTTP/SSE Server, Daemon, CLI & ACP v1)

- **Spec**: `sdd/04-controller-server-cli-acp.md`
- **Schemas**: `sdd/schemas/acp-rpc.schema.json`
- **Fixtures**: `fixtures/api/controller_queue_steer.json`, `fixtures/api/controller_rewind_branch.json`, `fixtures/wire/server_auth_and_csrf.json`, `fixtures/wire/server_routes_and_sse.json`, `fixtures/io/daemon_lifecycle.json`, `fixtures/api/cli_flags_and_headless_json.json`, `fixtures/wire/acp_rpc_session.json`, `fixtures/io/acp_mcp_broker.json`

- [x] **04.1** Implement `Controller` (turn queueing, steering, withdrawal, 500-event ring buffer, output tailing, rewind/branch coordination) (`REQ-04-001`, `REQ-04-002`).
- [x] **04.2** Implement loopback `server` (Host/Origin/Bearer/ticket auth, all GET/POST API routes, SSE stream, embedded `assets/web/*`) and `daemon` (`web.json`, idle shutdown) (`REQ-04-003`–`REQ-04-005`).
- [x] **04.3** Implement `freehand` CLI (`-p`, `--json`, `-c`, `--resume`, `--fork`, all subcommands) and `acp` v1 stdio JSON-RPC server + `acp_mcp` broker (`REQ-04-006`–`REQ-04-008`).
- [x] **04.4** Verify: `cargo test --manifest-path rust/Cargo.toml -p freehand-app --no-default-features`.

---

## Slice 05 — Optional Surfaces (`--features tui`, Desktop Interop & Conformance Suite)

- **Spec**: `sdd/05-optional-surfaces.md`
- **Fixtures**: `fixtures/wire/web_static_bootstrap.json`, `fixtures/api/desktop_background_contract.json`, `fixtures/api/tui_slash_commands.json`, `fixtures/api/lean_build_smoke.json`

- [x] **05.1** Verify embedded `assets/web/*` bootstrap & `freehand web --background` contract against Electron `desktop/` (`REQ-05-001`, `REQ-05-002`, `REQ-05-004`).
- [x] **05.2** Implement feature-gated `crates/freehand-tui` (`--features tui`) with slash commands, keybindings, scrollback find, and terminal restoration (`REQ-05-003`).
- [x] **05.3** Run full workspace verification: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --workspace`.

---

## Final Integration & Wiring Milestone (Mode 3 Part B)

- **Spec**: `sdd/00-overview-and-scope.md`, `sdd/tests/e2e-test-cases.md`
- **Tests**: `rust/crates/conformance-tests/tests/e2e_workflows.rs` (`TC-E2E-001`–`TC-E2E-005`)

- [x] **INT.1** Wire `freehand-app` composition root (`main.rs` + `lib.rs`): headless `-p`/`--json`/`-c` agent loop calling `freehand-core`, `freehand-engine`, and `freehand-adapters` with real bash tool execution and session persistence.
- [x] **INT.2** Wire real loopback `freehand web --json` / `--background` HTTP+SSE server serving embedded `assets/web/*`, Host/CSRF/Bearer security, `/api/ping`, `/api/state`, `/api/sessions/<sid>/events`, and graceful `/api/shutdown`.
- [x] **INT.3** Wire real `freehand acp` stdio JSON-RPC server (`initialize`, `session/new`, `session/load`, `session/cancel`, clean EOF shutdown).
- [x] **INT.4** Pass dead-code audit (`cargo clippy --workspace --all-targets -- -D warnings -D dead_code`) and full `cargo test --workspace` including all `TC-E2E-*` tests.
