# 04 — Orchestration, HTTP/SSE Server, Daemon, CLI & ACP v1 (`freehand-app`)

## 1. Scope & Upstream Traceability

- **Pinned Commit**: `200c7d95865d81901c6dc2d9a33a64de433e7803` (`0.1.6`)
- **Upstream Source Files & Graphify Node IDs**:
  - `src/freehand/control.py` (`src_freehand_control_controller` [C5], `src_freehand_control` [C38], `src_freehand_control_controller_state` [C5], `src_freehand_control_controlerror` [C5])
  - `src/freehand/server.py` (`src_freehand_server`, `src_freehand_server_hub`, `src_freehand_server_apierror`, `src_freehand_server_handler_get` [C4])
  - `src/freehand/daemon.py` (`src_freehand_daemon`, `src_freehand_daemon_ensure`, `src_freehand_daemon_serve`, `src_freehand_daemon_read_state` [C75])
  - `src/freehand/cli.py` (`src_freehand_cli`, `src_freehand_cli_main`, `src_freehand_cli_run_print` [C12], `src_freehand_cli_cmd_models` [C8])
  - `src/freehand/__main__.py` (`src_freehand_main` [C12])
  - `src/freehand/acp.py` (`src_freehand_acp`, `src_freehand_acp_conversation`, `src_freehand_acp_rpcerror` [C51], `src_freehand_acp_server_open` [C181])
  - `src/freehand/acp_mcp.py` (`src_freehand_acp_mcp`, `src_freehand_acp_mcp_remote`, `src_freehand_acp_mcp_binding` [C32], `src_freehand_acp_mcp_broker` [C51])
- **Graphify Communities**: `C4, C5, C12, C32, C38, C51, C75, C181`
- **Upstream Docs Covered**: `docs/usage.md`, `docs/web-ui.md`, `docs/acp.md`, `docs/security.md`

## 2. Behavioral Requirements

- **`REQ-04-001` (Controller Turn Queueing, Steering & Withdrawal)**: `Controller` MUST manage one `Agent` + `Snapshots` + `HistoryIndex` + `Suggestions` under a re-entrant lock, polling `.state/session.lock` and journal size every `0.5s` to emit `"external"` updates when another process modifies the session. `send(text, images, mode)` MUST accept `mode` in `{"steer", "queue"}`; queued steers forward to `Agent::queue_message`, deferred items run as subsequent turns after successful completion, and `unqueue` withdraws waiting items cleanly. Mid-turn `configure()` changes MUST queue and apply on `finally` with `model` applied first.
- **`REQ-04-002` (Controller Event Ring Buffer, Output Tailing & Rewind/Branch)**: `Controller` MUST assign monotonic `seq` IDs to events in a 500-event ring buffer (`replay_after`), tail `agent.out_dir` every `0.2s` up to `20,000` chars (`tool_output`), preserve partially streamed text on interrupt, and coordinate `undo`, `revert_files`, `put_back`, `rewind(n, what, force)` (`what` in `{"conversation", "code", "both"}`), and `branch(n)` (copying session artifacts and appending a `rewind` record to the branched journal when branching mid-history).
- **`REQ-04-003` (Loopback HTTP Server Security: Host, Origin, Bearer & Scoped Tickets)**: `server` MUST bind exclusively to `127.0.0.1:<port>`, generate a 24-byte URL-safe bearer token (`hub.token`), validate the `Host` header against `{127.0.0.1:<port>, localhost:<port>}` on **all** requests (including static assets and model icons), reject mismatched `Origin` headers, require `Content-Type: application/json` + constant-time `Authorization: Bearer` on all `POST` requests (body cap `64 MB`), and accept either Bearer auth or path-scoped `?ticket=` tokens (`TTL = 1800s`, restricted to `/api/workbench/bootstrap.js` and `/api/sessions/<sid>/{images,queued-images,file,pdf,events}`) on `GET` requests. All responses MUST set `Cache-Control: no-store`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, and strict CSP headers on HTML/downloads.
- **`REQ-04-004` (Web API Routes & SSE Streaming)**: The HTTP server MUST implement all authenticated `GET` and `POST` routes documented in Section 3 (all mutations via `POST`; no `PUT`/`DELETE`/`PATCH`), serve verbatim static assets from embedded `assets/web/*` (injecting `data-theme="dark|light"` into `index.html`), and stream SSE on `GET /api/sessions/<sid>/events` with `id: <seq>\ndata: <json>\n\n`, initial `hello` event (including `snapshot` when `Last-Event-ID`/`?after=` fell off the 500-event buffer), and `: ping\n\n` heartbeats every `15s`.
- **`REQ-04-005` (Background Daemon Lifecycle & Idle Shutdown)**: `daemon` MUST persist `~/.freehand/web.json` (`0o600`, atomic `fsync`+`rename`) with `{url, token, pid, build, version, started}`, rotate `~/.freehand/web.log` (`0o600`) at `> 5 MB`, reuse a running daemon matching `build_id()` (or shut down an idle stale daemon via `POST /api/shutdown` and spawn a fresh `freehand web --daemon`, waiting up to `45s`), and automatically shut down after `IDLE_S` (default `600s`, env `FREEHAND_WEB_IDLE_S`) with no active turns, SSE listeners, or open terminals. On exit, it MUST unlink `web.json` only if `pid == current_pid`.
- **`REQ-04-006` (CLI Entrypoint, Headless `-p` & Subcommands)**: The `freehand` binary MUST exit `2` on native Windows (`win32`, except `-h`/`--help`/`--version`), validate `config.json` upfront (except `web`), support positional first message, `-p`/`--print` (`-p -` reads stdin), `--json` (NDJSON schema version `1` on stdout), `-c`/`--continue`, `--resume [SESSION]`, `--fork`, `--model`, `--effort`, `--provider`, `--api-base`, `--api-key-env`, and all subcommands: `login`, `logout`, `status`, `models`, `sessions [list|export|rm]`, `trace`, `skills`, `mcp`, `acp`, `web`, `stats`, `doctor`, `gc`, `update`, `check`. In plain `-p` mode, activity goes to stderr and final summary goes to stdout (exit `0`) or stderr (exit `1`); CLI/config errors exit `2`; `SIGINT` exits `130`.
- **`REQ-04-007` (ACP v1 JSON-RPC Protocol over Stdio)**: `freehand acp` MUST speak newline-delimited JSON-RPC 2.0 over stdin/stdout (max incoming frame `16 MiB` -> `-32600`, bounded 128-entry writer queue with `5s` stall shutdown), implementing `initialize` (rejecting re-init with `-32600`, returning `protocolVersion: 1`, `loadSession: true`, `promptCapabilities: {image: true, embeddedContext: true}`, `mcpCapabilities: {http: true, sse: false}`), `session/new` (max 64 open sessions -> `-32001`), `session/load` (replaying history via `session/update`), `session/prompt` (validating up to 8 images, rejecting concurrent prompts with `-32000`, returning `stopReason` in `{end_turn, cancelled, refusal, max_turn_requests, max_tokens}`), and `session/cancel`.
- **`REQ-04-008` (ACP Session-Scoped MCP Broker)**: `acp_mcp::Broker` MUST validate up to 64 client-supplied `stdio` or Streamable `http` MCP servers (rejecting duplicates or shadowing global `mcp_servers`, marking specs `_literal: true` with no `${VAR}` expansion), hold exclusive `flock` on `.state/acp.lock`, serve requests over a private Unix socket in `/tmp/freehand-acp-*/mcp.sock` without writing client secrets to disk or argv, record tombstones in `session.json["acp_mcp_names"]` so removed servers cannot fall back to global ones, and `SIGKILL` active worker process groups on `session/cancel`.

## 3. Data & Wire Contracts

- **Schemas**: `sdd/schemas/acp-rpc.schema.json`.
- **HTTP API Route Summary (`server.py`)**:
  - Public (Host-checked): `GET /`, `GET /<static>`, `GET /api/model-icons/<slug>.svg`
  - Authenticated `GET`: `/api/ticket`, `/api/ping`, `/api/state`, `/api/models`, `/api/archived`, `/api/commands`, `/api/settings`, `/api/search`, `/api/files`, `/api/mcp/<name>/tools`, `/api/sessions/<sid>`, `/api/sessions/<sid>/events`, `/api/sessions/<sid>/{images,queued-images}/<file>`, `/api/sessions/<sid>/{file,file-info,file-preview,download,pdf,changes,rewind-preview,context,export,models}`, `/api/workbench/bootstrap.js`, `/api/workbench/<action>`
  - Authenticated `POST`: `/api/model-icons`, `/api/shutdown`, `/api/trust`, `/api/sessions`, `/api/projects`, `/api/settings`, `/api/login`, `/api/provider`, `/api/logout`, `/api/mcp`, `/api/sessions/<sid>/{message,shell,interrupt,unqueue,undo,revert-files,put-back,rewind,branch,flag,delete,suggestion,config,title,file-action}`, `/api/workbench/<action>`
- **CLI `--json` NDJSON Events (`schema: 1`)**: `session`, `model_call`, `text`, `reasoning`, `tool_start`, `tool_end`, `context_edit`, `retry`, `transport_fallback`, `compaction_start`, `compaction`, `compaction_failed`, `result`.
- **Cross-Slice Contracts Consumed**: All public APIs from Slices 01, 02, and 03.

## 4. Runtime & Edge-Case Semantics

- **Daemon Shutdown Race**: `POST /api/shutdown` returns `409` if `hub.busy()`; `daemon::ensure` treats `409` as `"stale": true` and returns the running URL rather than disrupting an active turn.
- **Session Deletion Safety**: `POST /api/sessions/<sid>/delete` and `freehand sessions rm` MUST refuse (`409` / exit `1`) if the session is busy, locked by another process, or has open Workbench terminals.
- **Untrusted Headless Execution**: `freehand -p` in an untrusted directory MUST emit the untrusted-folder warning on stderr and exclude project instructions and project skills.
- **ACP Writer Stall**: If stdout blocks for `> 5s`, `acp::Stdio` marks the client disconnected, cancels active turns, and exits cleanly without deadlocking.

## 5. Explicit Non-Goals

- Interactive terminal TUI rendering (`ui.py`, `tui.py`) — optional feature-gated crate in Slice 05.
- Serving the web UI over non-loopback interfaces (strictly `127.0.0.1`).
- `freehand update` self-updating via Python `uv`/`pipx`/`pip` when built as a standalone Rust binary (Rust binary reports install method / release instructions cleanly).

## 6. Acceptance Criteria & Fixture Mapping

| Requirement | Golden Fixture(s) |
| :--- | :--- |
| `REQ-04-001` | `fixtures/api/controller_queue_steer.json` |
| `REQ-04-002` | `fixtures/api/controller_rewind_branch.json` |
| `REQ-04-003` | `fixtures/wire/server_auth_and_csrf.json` |
| `REQ-04-004` | `fixtures/wire/server_routes_and_sse.json` |
| `REQ-04-005` | `fixtures/io/daemon_lifecycle.json` |
| `REQ-04-006` | `fixtures/api/cli_flags_and_headless_json.json` |
| `REQ-04-007` | `fixtures/wire/acp_rpc_session.json` |
| `REQ-04-008` | `fixtures/io/acp_mcp_broker.json` |
