# 03 — Provider Wire Protocols, WebSocket, MCP Client & Workbench/Git/Terminal I/O (`freehand-adapters`)

## 1. Scope & Upstream Traceability

- **Pinned Commit**: `200c7d95865d81901c6dc2d9a33a64de433e7803` (`0.1.6`)
- **Upstream Source Files & Graphify Node IDs**:
  - `src/freehand/runtime/providers.py` (`src_freehand_runtime_providers` [C69], `src_freehand_runtime_providers_anthropic` [C78], `src_freehand_runtime_providers_chat` [C89], `src_freehand_runtime_providers_responses_send_ws` [C79], `src_freehand_runtime_providers_stallwatch` [C141], `src_freehand_runtime_providers_streamstalled` [C141], plus C110, C158, C175)
  - `src/freehand/runtime/wsclient.py` (`src_freehand_runtime_wsclient`, `src_freehand_runtime_wsclient_connect`, `src_freehand_runtime_wsclient_closed`, `src_freehand_runtime_wsclient_websocket_recv_json` [C28])
  - `src/freehand/runtime/copilot.py` (`src_freehand_runtime_copilot`, `src_freehand_runtime_copilot_copiloterror`, `src_freehand_runtime_copilot_invoke` [C37], `src_freehand_runtime_copilot_remember` [C8])
  - `src/freehand/copilot_bridge.py` (`src_freehand_copilot_bridge`, `src_freehand_copilot_bridge_serve`, `src_freehand_copilot_bridge_call`, `src_freehand_copilot_bridge_login` [C37])
  - `src/freehand/mcp.py` (`src_freehand_mcp`, `src_freehand_mcp_mcperror`, `src_freehand_mcp_serve_daemon`, `src_freehand_mcp_socket_path` [C14, C181])
  - `src/freehand/workbench.py` (`src_freehand_workbench` [C97], `src_freehand_workbench_workbench_get` [C97], `src_freehand_workbench_workbench_post_a471cd` [C140], `src_freehand_workbench_require` [C140], plus C215, C218)
  - `src/freehand/gitflow.py` (`src_freehand_gitflow`, `src_freehand_gitflow_summary`, `src_freehand_gitflow_try`, `src_freehand_gitflow_new_worktree` [C68])
  - `src/freehand/terminals.py` (`src_freehand_terminals` [C32], `src_freehand_terminals_terminal` [C197], `src_freehand_terminals_terminal_read` [C197])
  - `src/freehand/terminal_child.py` (`src_freehand_terminal_child`, `src_freehand_terminal_child_main` [C32])
  - `src/freehand/html_preview.py` (`src_freehand_html_preview` [C10], `src_freehand_html_preview_htmlpreviews` [C4], `src_freehand_html_preview_previewhandler` [C216])
- **Graphify Communities**: `C10, C14, C28, C32, C37, C68, C69, C78, C79, C89, C97, C110, C140, C141, C158, C175, C181, C197, C215, C216, C218`
- **Upstream Docs Covered**: `docs/gateway.md`, `docs/copilot.md`, `docs/workbench.md`, `docs/security.md`

## 2. Behavioral Requirements

- **`REQ-03-001` (Four Wire Providers & Normalized Response Envelope)**: The adapter crate MUST implement `openai-responses` (`POST {api_base}/responses` & `ws(s)://{api_base}/responses`), `openai-chat` (`POST {api_base}/chat/completions`), `anthropic` (Messages API + Vertex AI + Bedrock + Azure Foundry routing), and `copilot` (NDJSON bridge). Every provider MUST return normalized `{output, usage: {input_tokens, input_tokens_details: {cached_tokens, cache_write_tokens}, output_tokens, output_tokens_details: {reasoning_tokens}, cost_usd?}, status, incomplete_details, model, refusal?, stop_reason?}` and emit unified Responses-style stream events (`response.output_text.delta`, `response.reasoning_summary_text.delta`, `response.output_item.done`, `response.completed`).
- **`REQ-03-002` (Provider Wire Quirks, Gateways & Cross-Format Conversion)**:
  - `Responses`: MUST strip `id` from `message`/`reasoning`/`function_call`, drop reasoning items lacking `encrypted_content`, set `store=false`, `include=["reasoning.encrypted_content"]`, pass `service_tier` when set, force `stream=true` and omit `max_output_tokens` for ChatGPT OAuth, and send `session_id` UUID header when `prompt_cache_key=true`.
  - `Chat`: MUST support `stream_options={"include_usage": true}` with 400 fallback, `max_completion_tokens` for `o1/o3/o4/gpt-5/gpt-6`, Mistral 9-char alphanumeric tool ID remapping + synthetic `"Done."` assistant bridge, vendor reasoning/effort mappings (OpenRouter, DeepSeek, Kimi, GLM, MiniMax, Qwen, Mistral, Groq, Gemini, xAI), and `request_extra` overrides.
  - `Anthropic`: MUST disable HTTP redirects, bypass proxies for loopback hosts, merge consecutive `tool_result`-only user messages, drop unsigned `thinking` / empty `redacted_thinking`, apply up to 3 explicit `cache_control: {"type": "ephemeral"}` breakpoints, and support `keepalive` (`max_tokens=0`).
  - Gateways MUST route `"claude-"` -> `anthropic`, `"gemini-"` -> `openai-chat`, others -> `openai-responses`, and apply `accounts` prefix rewrites on the wire only. Mid-session format conversion (`convert`) MUST pivot through Responses format and remap tool IDs to `^[a-zA-Z0-9_-]{1,64}$`.
- **`REQ-03-003` (RFC 6455 WebSocket Client & Mid-Turn Steering)**: The WebSocket client MUST use Happy-Eyeballs staggered TCP connect (`tcp.rs`, `0.25s` stagger, IPv6 support), support HTTP/HTTPS `CONNECT` proxies (bypassing loopback, reading `CONNECT` response 1 byte at a time up to 64 KiB), validate `101 Switching Protocols` + SHA-1 `Sec-WebSocket-Accept`, mask all client frames under a send lock, handle fragmented frames and `Ping`/`Pong`/`Close`, and support `response.create` / `response.steer` mid-turn steering with automatic fallback to HTTP SSE on non-401/429/5xx handshake or socket failures.
- **`REQ-03-004` (Two-Layer Retry, Stall Detection & Socket Abortion)**:
  - Stream stall watch MUST track real payload bytes (ignoring SSE comments, `ping`/`keepalive` frames, WS pings) with `response_timeout = stream_idle_timeout_ms / 1000` (default `300s`) and `stall_timeout = response_timeout * 4` (`1200s`), forcibly aborting tracked sockets on stall or cancellation.
  - Request retries (`request_max_retries=4`) MUST retry 5xx/network errors (never SSL cert errors); stream/outer retries (`stream_max_retries=5`) MUST refresh OAuth/Google tokens once on 401, honor `Retry-After` / `retry_after_ms`, retry 408/409/429 and stream interrupts, and support `unbounded_connection_retries=true` (`5s * 2^min(n,4)` capped at `60s`).
- **`REQ-03-005` (Copilot SDK Subprocess IPC Bridge)**: The Copilot adapter MUST communicate with `freehand.copilot_bridge` over newline-delimited JSON on stdin/stdout, stripping BYOK/proxy env vars (`COPILOT_PROVIDER*`, `GITHUB_COPILOT_API_TOKEN`, `COPILOT_API_URL`), supporting operations `login`, `logout`, `status`, `models`, `call`, closing idle children after `60s`, restarting when `copilot-status.json` inode/mtime changes, and killing the child process group on cancellation/close.
- **`REQ-03-006` (MCP Client: Stdio, Streamable HTTP/SSE & Persistent Unix Socket Daemon)**:
  - Must implement MCP JSON-RPC 2.0 (`PROTOCOL = "2025-06-18"`, `TIMEOUT_S = 120.0`), sending `initialize` + `notifications/initialized`, answering server `ping` with `{}` and other server requests with `-32601`.
  - HTTP transport MUST disable all redirects (`301/302/303/307/308` -> `McpError`), track `Mcp-Session-Id` & `MCP-Protocol-Version`, and parse both JSON and `text/event-stream` replies (stopping early when matching `id` arrives).
  - `tools/list` pagination MUST follow `nextCursor` up to 50 pages and reject repeated or non-string cursors.
  - Persistent stdio servers MUST run behind a `0o600` Unix domain socket daemon (`~/.freehand/mcp/<name>-<sha12>.sock`, falling back to `{tempdir}/fh-mcp-{uid}-{sig}.sock` when path > 96 bytes), with `300s` idle timeout and `(st_dev, st_ino)` race-safe unlink on crash recovery.
- **`REQ-03-007` (Workbench File Tree, CSV & Read-Only Git Safety)**: `Workbench` MUST enforce path containment (`inside(root, raw)` -> 403/404), validate cross-worktree paths via `git worktree list --porcelain -z` + `--git-common-dir`, strip `GIT_*` env vars, set `GIT_LITERAL_PATHSPECS=1` and `GIT_TERMINAL_PROMPT=0`, disable git hooks and clean/smudge/process filters on all read-only git calls (`read_git`), cap file listings at `2,000` entries, diffs at `400 KB`, and CSV previews at `2 MB` / `1,000 × 100`. Mutating git/workspace actions MUST require `idle_folder`.
- **`REQ-03-008` (Gitflow Quick Actions, Push Guard & Worktree Lifecycle)**: `gitflow` MUST compute branch/upstream/ahead/behind/default_branch/web_url/PR status (`gh` cached 60s), verify `expect == "{remote}/{into}"` before pushing (409 on drift), push with `-c protocol.ext.allow=never --receive-pack=git-receive-pack`, refuse PR creation on the default branch (falling back to compare URL when `gh` is absent), create worktrees under `~/.freehand/worktrees/`, and abort conflicted `merge-back` operations (`409`).
- **`REQ-03-009` (POSIX PTY Terminals)**: `terminals` MUST support up to 12 concurrent POSIX PTYs per `Workbench` (`30×100` initial size, `TERM=xterm-256color`, `COLORTERM=truecolor`), acquiring controlling TTY in a clean child (`setsid` + `TIOCSCTTY` + `execv`), buffering up to `1,000,000` chars with monotonic cursors (`reset: true` on overflow), capping writes at `64 KB` with a `2s` deadline, clamping resize to `2..200 × 10..500`, and tearing down via `SIGHUP` (2s) -> `SIGKILL` to the process group.
- **`REQ-03-010` (Isolated HTML Preview Sandbox Server)**: `HTMLPreviews` MUST serve local HTML/asset previews on a separate `127.0.0.1:0` loopback port scoped by 24-byte capability tokens (LRU-capped at 128 roots), enforcing exact `Host` match (`403`), rejecting hidden `.` segments, symlinks escaping the granted root, unlisted extensions, and files `> 30 MB` (`413`), and setting strict sandbox CSP headers (`sandbox allow-scripts; default-src 'none'; ...`).

## 3. Data & Wire Contracts

- **Provider Wire Payloads**:
  - `POST {api_base}/responses` / `wss://{api_base}/responses`: JSON body `{model, instructions, input, tools, reasoning, store: false, include: ["reasoning.encrypted_content"], prompt_cache_key?, service_tier?, stream?}`.
  - `POST {api_base}/chat/completions`: JSON body `{model, messages, tools, stream, stream_options?, reasoning_effort?|thinking?|reasoning?, max_completion_tokens?|max_tokens?}`.
  - `POST {api_base}/v1/messages` (Anthropic): JSON body `{model, system, messages, tools, max_tokens, thinking?, output_config?, cache_control}`.
- **MCP Unix Socket NDJSON Protocol**:
  - Request: `{"op": "ping"|"tools"|"call"|"stop", "name"?, "arguments"?, "timeout": float}`
  - Response: `{"ok": true, "result": ...}` or `{"ok": false, "error": "..."}`
- **Cross-Slice Contracts Consumed (from Slices 01 & 02)**: `AuthStore`, `SessionConfig`, `SafePath`, `HappyEyeballsTcp`, `PyLaunchEnv`, `WorkbenchStateDb`, `ModelProvider` trait.
- **Cross-Slice Contracts Provided (to Slice 04)**: `ProviderRegistry`, `McpClient`, `McpDaemon`, `Workbench`, `Gitflow`, `TerminalManager`, `HtmlPreviewServer`.

## 4. Runtime & Edge-Case Semantics

- **Loopback Proxy Bypass**: Both `wsclient` and `Anthropic`/`HTTP` clients MUST bypass `HTTP_PROXY`/`HTTPS_PROXY` for `127.0.0.1`, `localhost`, and `::1`.
- **No-Redirect Enforcement**: HTTP 3xx responses on model providers and MCP HTTP endpoints MUST fail immediately without following `Location` headers.
- **Socket & Subprocess Cleanup**: Every WebSocket, HTTP stream, Copilot bridge, MCP daemon, and PTY terminal MUST be cleanly aborted/killed on cancellation or server shutdown with zero leaked child processes.
- **OS Differences**: POSIX PTY (`openpty`, `TIOCSCTTY`, `TIOCSWINSZ`) and Unix domain sockets (`AF_UNIX`, `umask 0o177`) target macOS/Linux/WSL2.

## 5. Explicit Non-Goals

- Reimplementing `microsoft-copilot-sdk` natively in Rust (delegated to the existing Python `copilot_bridge.py` over NDJSON IPC).
- Supporting legacy MCP SSE-only servers in ACP (`acp.py` explicitly advertises `mcpCapabilities: {http: true, sse: false}`).
- Interactive git credential prompts or executing repo-defined git hooks/filters during Workbench read operations.

## 6. Acceptance Criteria & Fixture Mapping

| Requirement | Golden Fixture(s) |
| :--- | :--- |
| `REQ-03-001` | `fixtures/wire/responses_sse_turn.json`, `fixtures/wire/anthropic_messages_turn.json`, `fixtures/wire/chat_completions_turn.json` |
| `REQ-03-002` | `fixtures/wire/provider_quirks_and_gateway.json` |
| `REQ-03-003` | `fixtures/wire/ws_steering_and_fallback.json` |
| `REQ-03-004` | `fixtures/wire/retry_stall_and_recovery.json` |
| `REQ-03-005` | `fixtures/wire/copilot_bridge_ipc.json` |
| `REQ-03-006` | `fixtures/wire/mcp_http_sse_and_pagination.json`, `fixtures/io/mcp_unix_socket_daemon.json` |
| `REQ-03-007` | `fixtures/io/workbench_git_safety.json` |
| `REQ-03-008` | `fixtures/io/gitflow_push_and_pr.json` |
| `REQ-03-009` | `fixtures/io/terminal_pty_lifecycle.json` |
| `REQ-03-010` | `fixtures/wire/html_preview_sandbox.json` |
