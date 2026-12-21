# 02 — Core Agent Loop, Bash Execution, Context Compaction & Snapshots (`freehand-engine`)

## 1. Scope & Upstream Traceability

- **Pinned Commit**: `200c7d95865d81901c6dc2d9a33a64de433e7803` (`0.1.6`)
- **Upstream Source Files & Graphify Node IDs**:
  - `src/freehand/runtime/agent.py` (`src_freehand_runtime_agent_agent` [C7], `src_freehand_runtime_agent` [C26], `src_freehand_runtime_agent_agent_run_turn` [C7], `src_freehand_runtime_agent_agent_start` [C76])
  - `src/freehand/runtime/run.sh` (`src_freehand_runtime_run`, `src_freehand_runtime_run_sh__entry` [C233])
  - `src/freehand/prompt.md` (verbatim static asset at `assets/prompt.md`)
  - `src/freehand/runtime/compaction.py` (`src_freehand_runtime_compaction`, `src_freehand_runtime_compaction_validate`, `src_freehand_runtime_compaction_summaryrequest`, `src_freehand_runtime_compaction_prepare` [C109])
  - `src/freehand/runtime/progress.py` (`src_freehand_runtime_progress`, `src_freehand_runtime_progress_reminder`, `src_freehand_runtime_progress_reminder_observe`, `src_freehand_runtime_progress_reminder_note` [C196])
  - `src/freehand/hooks.py` (`src_freehand_hooks`, `src_freehand_hooks_run_event`, `src_freehand_hooks_statuslinecommand`, `src_freehand_hooks_run_shell_json` [C55])
  - `src/freehand/snapshots.py` (`src_freehand_snapshots_snapshots` [C34], `src_freehand_snapshots` [C143], `src_freehand_snapshots_snapshoterror` [C113], `src_freehand_snapshots_snapshots_checkpoint` [C70])
  - `src/freehand/suggestions.py` (`src_freehand_suggestions`, `src_freehand_suggestions_suggestions`, `src_freehand_suggestions_suggestions_work`, `src_freehand_suggestions_suggestions_save` [C130])
  - `src/freehand/export.py` (`src_freehand_export`, `src_freehand_export_export_html`, `src_freehand_export_timeline` [C38])
- **Graphify Communities**: `C7, C26, C34, C38, C55, C70, C76, C109, C113, C130, C143, C158, C196, C223, C233`
- **Upstream Docs Covered**: `README.md`, `AGENTS.md`, `docs/config.md`, `docs/security.md`

## 2. Behavioral Requirements

- **`REQ-02-001` (Single-Tool Model Surface & Prompt Substitution)**: The engine MUST expose exactly one tool named `bash` (no `edit_transcript`, plan, todo, or sub-agent tools). In non-interactive mode (`interactive=false`), `bash` requires `{"command": string}` with optional `timeout_s: integer` and `additionalProperties: false`. In interactive mode (`interactive=true`), it MUST additionally require `"description": string`. System prompt loading MUST read `prompt.md` and substitute `{transcript_path}` and `{image_part}`, appending `progress.PROMPT` only when `cfg.progress_updates == true`.
- **`REQ-02-002` (Advisory Session Locking & Turn Lifecycle)**: `Agent::run` (headless) and `Agent::submit` (interactive) MUST acquire a non-blocking exclusive `flock(LOCK_EX | LOCK_NB)` on `.state/session.lock`, returning `SessionBusy` (exit code `2`) if held elsewhere. Each turn MUST enforce `max_turns`, `max_cost_usd` (stopping with `stopped_max_cost` if budget reached or `cost_known == false` when `max_cost_usd` is set), and cancellation checks. Empty non-incomplete replies with no tool calls MUST retry up to 2 times before returning `"error"`.
- **`REQ-02-003` (Status Meter Line Format)**: When `cfg.status_line != false`, after each turn the engine MUST append a harness note formatted identically to:
  `[harness] turn {turn} | context {used:,}{window} tokens | total in {input_tokens:,} (cached {cached_tokens:,}) out {output_tokens:,}{cost} | {elapsed_min:.1f} min elapsed`
  where `{window}` is `" / {context_window:,}"` when configured and `{cost}` is `" | ${cost_usd:.2f}"` when `cost_known == true`.
- **`REQ-02-004` (Bash Execution, Process Groups & Truncation)**: `bash` execution MUST await `tools_gate`, validate `1 <= timeout_s <= 86400` (default `cfg.bash_timeout_s` = `120`), filter env via Slice 01 `shellenv::filter_env`, set `FREEHAND_SESSION`, spawn `[shell, "-lc", cmd]` in a new session (`setsid` / `start_new_session=true`), log `$ {cmd}\n` + combined stdout/stderr to `log/outputs/t{turn:03d}_c{k}.txt`, and kill the entire process group (`SIGKILL` to `-pid`) on timeout or cancellation. Output MUST apply a 4,000,000-byte head/tail read cap and `tool_output_max_chars` (default `40,000`) middle truncation, appending `[killed after {timeout}s timeout]` or `[exit {rc}, {dur:.1f}s]`.
- **`REQ-02-005` (Direct Transcript Editing & Rollback)**: Before each model call, mid-turn after tools, and between turns, the engine MUST detect on-disk `transcript.json` edits via SHA-256 comparison against `meta.transcript_sha`, preserve mid-turn tail items (`items[saved_len:]`), record the edit in `calltrace` and `journal.jsonl`, and mark `edited_pending = true`. If the API rejects an edited transcript (`rejects_transcript_edit`), the engine MUST restore `.state/transcript.last_good.json`, append a harness note, and continue. `.state/transcript.last_good.json` MUST only be updated after an API-accepted turn.
- **`REQ-02-006` (Steering, Queueing & Interrupt Tidying)**: `queue_message(text, images)` MUST forward text live over an active WebSocket steer hook only when no queued entry contains images. On interrupt (`cancel()`), the engine MUST kill the active bash process group, abort in-flight sockets, close any open tool calls with `"[interrupted by the user before this finished]"`, queue `"[harness] the user interrupted your previous turn."`, journal `"interrupt"`, and save state while holding `session.lock`.
- **`REQ-02-007` (Optional Auto-Compaction & Last-Resort Overflow Fallback)**: Auto-compaction MUST default to `enabled: false`. When `enabled == true`, the engine MUST compact when `context_tokens > threshold(cfg, opts)`. When `enabled == false`, it MUST still trigger fallback compaction when exceeding `context_window - reserve_tokens` or on provider context-overflow errors (`HTTP 413`, `context_length_exceeded`). Cut-point selection (`compaction::prepare`) MUST never split pending tool call/result pairs, MUST run summarization in an isolated `SummaryRequest` (no tools, no steering), MUST verify token reduction and unchanged `transcript_sha`, MUST archive the pre-compaction transcript to `log/outputs/compaction-{turn:04d}-{hex8}.json`, and MUST roll back if the provider rejects the compacted history.
- **`REQ-02-008` (User-Only Lifecycle Hooks & Non-Blocking Pipes)**: Hooks (`on_session_start`, `pre_bash`, `post_bash`, `post_turn`) MUST be read exclusively from `~/.freehand/config.json` (never from repositories) with timeouts clamped to `[1.0, 120.0]`s (default `15.0`s). Hook execution MUST pass JSON payloads via temporary files (never OS pipes) so background child processes spawned by a hook do not stall EOF. `pre_bash` is blocking (first non-zero exit blocks execution with `"bash: blocked by hook: {reason}"`); all other hooks are observational and MUST NOT fail a turn.
- **`REQ-02-009` (Per-Turn Shadow Git Snapshots & Safe Rewind)**: Snapshots MUST use a private shadow git repo under `~/.freehand/snapshots/<name>-<sha16>` (disabled when `workdir` is `$HOME` or `/`), borrowing objects read-only via `objects/info/alternates`, excluding `ALWAYS_LEFT_OUT` and untracked files `> 1 MiB`, and serializing operations via `RLock` + `flock(LOCK_EX)` on `freehand.lock` (clearing stale `index.lock` on lock acquisition and timeout). Checkpoint index `snapshots.json` MUST be written atomically inside the lock. Rewind MUST verify `has_checkpoint(commit)` and refuse stale/dropped checkpoints with `SnapshotError` (never bypassing conflict checks), reject overlapping checkpoints from another session, 3-way merge via `git merge-file -p` when files changed since the turn, validate every path with Slice 01 `safepath::check_within` (rejecting symlink escapes and nested `.git` dirs), and quote all git pathspecs with `:(literal)`.
- **`REQ-02-010` (Progress Reminders, Follow-Up Suggestions & HTML Export)**:
  - `progress::Reminder` (when `progress_updates == true`) MUST emit a harness reminder after `5` silent responses or `60s` of silence, up to `3` reminders per user turn.
  - `Suggestions` MUST send only the last 8 public user/assistant text turns (`<= 10,000` chars, no tool outputs/secrets), persist `"pending"` atomically *before* sending so restarts never re-bill, enforce a `15s` timeout, and reject outputs `> 160` chars or containing newlines/Markdown fences.
  - `export::timeline` & `export::export_html` MUST reconstruct sessions from `log/journal.jsonl` (applying `rewind` events and recovering legacy truncated entries from `transcript.json`) and emit a self-contained HTML5 document with middle-truncated bash outputs (`400` lines max) and inline base64 images (`<= 8 MB`).

## 3. Data & Wire Contracts

- **Schemas**: `sdd/schemas/transcript.schema.json`, `sdd/schemas/session-meta.schema.json`, `sdd/schemas/config.schema.json`.
- **Cross-Slice Contracts Consumed (from Slice 01)**: `AuthStore`, `SessionConfig`, `SafePath`, `ShellEnvFilter`, `ImageBlobStore`, `CallTrace`, `PricingTable`.
- **Cross-Slice Contracts Consumed via Trait (implemented by Slice 03)**:
  - `ModelProvider` trait: `send(...)`, `digest(resp, keep_reasoning)`, `tool_result(call_id, output)`, `open_calls(items)`, `pair_calls(items)`, `strip_images(items)`, `strip_reasoning(items)`, `keepalive(...)`, `image_part()`.
- **Cross-Slice Contracts Provided (to Slice 04)**: `Agent`, `AgentObserver` trait, `TurnStatus`, `Snapshots`, `SnapshotConflict`, `SnapshotError`, `Hooks`, `Suggestions`, `TimelineExporter`.

## 4. Runtime & Edge-Case Semantics

- **Concurrency**: `Agent` uses `tools_gate` (signaled by async pre-turn snapshot) so bash execution never races with `git add -A` snapshotting. Two consecutive `SnapshotTimeout`s (`30s` each) permanently disable snapshots for the session.
- **Provider Error Recovery**: `run_turn` handles effort validation 400 (immediate error), overflow -> forced compaction once, unpaired tool calls -> `repair_tool_pairs()`, image rejection -> `strip_images()`, reasoning rejection -> `strip_reasoning()`, `USAGE_LIMIT_CODE` -> `stopped_usage_limit`, and Anthropic cache keepalive (`cache_keepalive_s`, default `240s`, `< 300s`) while waiting for long bash commands.
- **Signals & Process Teardown**: `SIGKILL` is sent to the entire process group of any timed-out or cancelled bash command.
- **Encoding**: All tool output files are decoded as UTF-8 with lossy replacement (`errors="replace"`). `journal.jsonl` is strictly LF-delimited.

## 5. Explicit Non-Goals

- Standalone Markdown-only export from `export.py` (upstream's `export.py` renders CommonMark to HTML; `session.py:export_markdown` handles Markdown export in Slice 01/04).
- Sandboxing bash commands (explicitly prohibited by Freehand's design; users run inside containers/VMs).
- Automatic tool approval prompts, plan mode, or sub-agent spawning tools.

## 6. Acceptance Criteria & Fixture Mapping

| Requirement | Golden Fixture(s) |
| :--- | :--- |
| `REQ-02-001` | `fixtures/api/tool_specs_and_prompt.json` |
| `REQ-02-002` | `fixtures/api/agent_turn_lifecycle.json` |
| `REQ-02-003` | `fixtures/data/status_line_format.json` |
| `REQ-02-004` | `fixtures/io/bash_truncation_and_timeout.json` |
| `REQ-02-005` | `fixtures/data/transcript_edit_rollback.json` |
| `REQ-02-006` | `fixtures/api/steering_and_interrupt.json` |
| `REQ-02-007` | `fixtures/data/compaction_cutpoints.json` |
| `REQ-02-008` | `fixtures/io/hooks_execution.json` |
| `REQ-02-009` | `fixtures/io/snapshots_rewind_merge.json` |
| `REQ-02-010` | `fixtures/data/progress_suggestions_export.json` |
