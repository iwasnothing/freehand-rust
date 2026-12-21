# Slice 02 Test Cases — `freehand-engine` (Agent Loop, Bash, Compaction, Hooks, Snapshots & Export)

## `TC-02-001` — Single `bash` Tool Schema & Prompt Placeholder Substitution
- **ID**: `TC-02-001`
- **Covers**: `REQ-02-001`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_tool_descriptions.py`
- **Preconditions & Fixtures**: `fixtures/api/tool_specs_and_prompt.json`, `assets/prompt.md`
- **Input / Action**: Build `tool_specs("user", false)` and `tool_specs("user", true)` and `load_prompt(transcript_path, image_part, false)`.
- **Expected Outcome**: Exposes only `["bash"]`; headless requires `["command"]`, interactive requires `["command", "description"]`; prompt substitutes `{transcript_path}` and `{image_part}` verbatim.

## `TC-02-002` — Session Lock Contention, Cost Budget Stop & Empty-Reply Retry Cap
- **ID**: `TC-02-002`
- **Covers**: `REQ-02-002`
- **Category**: `error`
- **Upstream Reference**: `tests/test_empty_replies.py`, `tests/test_stop_under_lock.py`
- **Preconditions & Fixtures**: `fixtures/api/agent_turn_lifecycle.json`, `conformance-tests/src/fakes.rs`
- **Input / Action**: Run `Agent::run` while `.state/session.lock` is held, run with `max_cost_usd` exceeded, and return 3 consecutive empty replies from fake provider.
- **Expected Outcome**: Contended lock returns `Err(EngineError::SessionBusy)` (exit 2); budget returns `TurnStatus::StoppedMaxCost`; 3 empty replies return `TurnStatus::Error`.

## `TC-02-003` — Exact Status Meter Line Formatting
- **ID**: `TC-02-003`
- **Covers**: `REQ-02-003`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_status_line_command.py`, `tests/test_context_window.py`
- **Preconditions & Fixtures**: `fixtures/data/status_line_format.json`
- **Input / Action**: Format `Agent::status_line(&meta, &cfg, elapsed_min)` using fixture values.
- **Expected Outcome**: Exact string match: `[harness] turn 4 | context 12,500 / 200,000 tokens | total in 50,000 (cached 30,000) out 2,400 | $0.18 | 1.5 min elapsed`.

## `TC-02-004` — Bash Process-Group Timeout, Invalid Timeout & Middle Truncation
- **ID**: `TC-02-004`
- **Covers**: `REQ-02-004`
- **Category**: `error`
- **Upstream Reference**: `tests/test_runtime.py`
- **Preconditions & Fixtures**: `fixtures/io/bash_truncation_and_timeout.json`
- **Input / Action**: Execute `sleep 5` with `timeout_s=1`, `echo ok` with `timeout_s=0`, and run `truncate_middle` on a 60,000-char string with limit `40,000`.
- **Expected Outcome**: `sleep 5` kills process group and ends with `[killed after 1s timeout]`; `timeout_s=0` returns validation error without spawning; truncation preserves 20,000 head + 20,000 tail chars with full output path notice.

## `TC-02-005` — Direct Transcript Edit Detection & Last-Good Rollback
- **ID**: `TC-02-005`
- **Covers**: `REQ-02-005`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_state_recovery.py`, `tests/test_provider_conformance.py`
- **Preconditions & Fixtures**: `fixtures/data/transcript_edit_rollback.json`
- **Input / Action**: Modify `transcript.json` on disk during a turn, have fake provider reject with HTTP 400.
- **Expected Outcome**: Engine detects SHA-256 mismatch, increments `transcript_edits`, reverts to `.state/transcript.last_good.json` on 400, appends harness note, and continues.

## `TC-02-006` — Mid-Turn Steering Ordering & Interrupt Tool-Call Tidying
- **ID**: `TC-02-006`
- **Covers**: `REQ-02-006`
- **Category**: `error`
- **Upstream Reference**: `tests/test_steering.py::test_image_messages_wait_whole_and_later_text_does_not_overtake_them`
- **Preconditions & Fixtures**: `fixtures/api/steering_and_interrupt.json`
- **Input / Action**: Queue an image message then a text message while live steer is active; trigger `Agent::cancel()` while a tool call `call_001` is open.
- **Expected Outcome**: Text does not overtake queued image; `interrupted()` closes `call_001` with `[interrupted by the user before this finished]` and queues `[harness] the user interrupted your previous turn.`.

## `TC-02-007` — Compaction Cut-Points & Last-Resort Overflow Fallback
- **ID**: `TC-02-007`
- **Covers**: `REQ-02-007`
- **Category**: `boundary`
- **Upstream Reference**: `tests/test_compaction.py::test_accepted_continuation_allows_compaction_again_after_progress`
- **Preconditions & Fixtures**: `fixtures/data/compaction_cutpoints.json`
- **Input / Action**: Call `compaction::prepare` on history with pending tool calls, and simulate HTTP 413 overflow when `compaction.enabled == false`.
- **Expected Outcome**: Pending tool call prevents cut (`None`); HTTP 413 triggers single overflow fallback compaction and archives original transcript under `log/outputs/compaction-*.json`.

## `TC-02-008` — Blocking `pre_bash` Hook, Background Child Non-Stall & Observational `post_bash`
- **ID**: `TC-02-008`
- **Covers**: `REQ-02-008`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_hardening.py::test_a_pre_bash_hook_that_starts_a_background_process_returns_at_once`
- **Preconditions & Fixtures**: `fixtures/io/hooks_execution.json`
- **Input / Action**: Run `pre_bash` exiting 1 with stderr, `pre_bash` spawning `sleep 10 &`, and `post_bash` exiting 2.
- **Expected Outcome**: Failing `pre_bash` returns `Some("bash: blocked by hook: forbidden rm")`; background-spawning hook returns immediately without pipe stall; failing `post_bash` is ignored.

## `TC-02-009` — Shadow Git Snapshots, Stale Lock Recovery, 3-Way Merge & Glob Safety
- **ID**: `TC-02-009`
- **Covers**: `REQ-02-009`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_snapshots.py`, `tests/test_snapshot_stale_lock.py::test_stale_index_lock_is_cleaned_before_checkpoint`
- **Preconditions & Fixtures**: `fixtures/io/snapshots_rewind_merge.json`
- **Input / Action**: Plant stale `index.lock`, checkpoint file `foo[1]*.txt`, edit cleanly and conflictingly, and test `restore_to` with `force=false` vs `force=true` and overlapping session checkpoint.
- **Expected Outcome**: Clears stale `index.lock` inside `flock`, uses `:(literal)foo[1]*.txt`, merges clean edits (`kept`), raises `SnapshotConflict` when `force=false`, and raises `SnapshotError` on overlapping session.

## `TC-02-010` — Progress Reminders, Follow-Up Suggestion Cleaning & HTML Export
- **ID**: `TC-02-010`
- **Covers**: `REQ-02-010`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_progress_updates.py`, `tests/test_next_question.py`, `tests/test_interrupted_markdown_export.py`
- **Preconditions & Fixtures**: `fixtures/data/progress_suggestions_export.json`
- **Input / Action**: Feed 5 silent turns to `Reminder`, clean quoted/fenced suggestion strings, and render `export_html` on a journal with rewind + long bash output.
- **Expected Outcome**: Emits reminder on 5th silent turn (capped at 3); strips quotes and rejects fenced code blocks; HTML truncates bash output at 400 lines and omits rewound turns.

## `TC-02-011` — Property: `truncate_middle` Length Bound & Compaction Cut Safety
- **ID**: `TC-02-011`
- **Covers**: `REQ-02-004`, `REQ-02-007`
- **Category**: `property`
- **Preconditions & Fixtures**: `proptest` generators in `rust/crates/freehand-engine/tests/proptests.rs`
- **Input / Action**: Fuzz UTF-8 strings (including multibyte CJK/emoji) through `truncate_middle` and arbitrary valid/invalid message sequences through `compaction::prepare`.
- **Expected Outcome**: Zero UTF-8 boundary panics; output preserves head/tail invariants; `compaction::prepare` never returns a cut index that splits an open tool call.

## `TC-02-012` — Refuse Stale File Checkpoints on Rewind (Upstream Sync `d9feaa6` #300)
- **ID**: `TC-02-012`
- **Covers**: `REQ-02-009`
- **Category**: `error`
- **Upstream Reference**: `tests/test_snapshots.py`, `tests/test_rewind_preview.py` (`d9feaa6`)
- **Preconditions & Fixtures**: `fixtures/io/snapshots_rewind_merge.json`, isolated temp session & workdir
- **Input / Action**: Call `Snapshots::has_checkpoint("deadbeef")` and `Snapshots::restore_to("deadbeef", false)` for a commit not in `snapshots.json`.
- **Expected Outcome**: `has_checkpoint` returns `false`; `restore_to` returns `Err(EngineError::SnapshotError(_))` without modifying worktree files.
