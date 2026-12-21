# Changes & Test Results (`freehand-rust`)

- **Date**: 2026-12-22
- **Workspace**: `/root/local-llm/freehand-rust`
- **Local LLM Endpoint**: `http://localhost:30008/v1` (OpenAI Chat Completions API)
- **Model**: `RadixArk/Qwen4-35B-A3B-NVFP4` (`max_model_len: 262144`)

---

## 1. Summary of Changes

To connect `freehand-app` with a live OpenAI-compatible local LLM serving `/v1/chat/completions`, the following files were updated or added:

| File | Status | Diff | Summary |
| :--- | :--- | :--- | :--- |
| `rust/crates/freehand-adapters/src/lib.rs` | Modified | `+278 / -36` | Added `providers::build_chat_request` to translate Freehand's internal Responses-style transcript items (`message`, `function_call`, `function_call_output`, `user`, `developer`) and tool specs into OpenAI Chat Completions payloads; updated `providers::send_chat` to normalize assistant text and `tool_calls` into Responses-style output arrays, omit `Authorization` when no API key is configured, surface HTTP `>= 400` errors, and record `cached_tokens` / `reasoning_tokens`; added byte-safe HTTP `Transfer-Encoding: chunked` decoding in `http_request_no_redirect`. |
| `rust/crates/freehand-app/src/lib.rs` | Modified | `+58 / -9` | Wired `--provider openai-chat` in `runtime::run_print` to use `build_chat_request` + `send_chat`; emitted `tool_call` and `tool_output` NDJSON events in `--json` mode; persisted `transcript.json` after every tool turn. |
| `rust/crates/conformance-tests/tests/live_local_llm.rs` | Added | New file | Added 5 live end-to-end integration tests (`#[ignore]` by default to preserve offline `cargo test --workspace`) exercising `freehand-app` against `http://localhost:30008/v1`. |

### Example CLI Invocation

```bash
./rust/target/debug/freehand-app \
  --provider openai-chat \
  --api-base http://localhost:30008/v1 \
  --model RadixArk/Qwen4-35B-A3B-NVFP4 \
  -p "List files in the current directory" --json
```

---

## 2. Offline Build, Lint & Test Suite Results

All offline build, format, lint, unit, property, conformance, and mocked E2E integration checks passed with zero failures:

| Check | Command | Result |
| :--- | :--- | :--- |
| Formatting | `cargo fmt --all -- --check` | Passed |
| Clippy lint | `cargo clippy --workspace --all-targets -- -D warnings` | Passed |
| Full workspace build | `cargo build --workspace --all-targets --all-features` | Passed |
| Lean binary build & test (no `tui`) | `cargo test -p freehand-app --no-default-features` | Passed |
| Workspace doc-tests | `cargo test --workspace --doc --all-features` | Passed (`0 tests`) |
| Workspace offline test suite | `cargo test --workspace --all-targets --all-features` | **55 passed, 0 failed, 6 ignored** |

### Offline Test Breakdown

| Suite | File | Passed | Ignored |
| :--- | :--- | :---: | :---: |
| End-to-end workflows (mocked HTTP) | `rust/crates/conformance-tests/tests/e2e_workflows.rs` | 5 | 0 |
| Slice 01 conformance | `rust/crates/conformance-tests/tests/slice_01.rs` | 14 | 0 |
| Slice 02 conformance | `rust/crates/conformance-tests/tests/slice_02.rs` | 11 | 0 |
| Slice 03 conformance | `rust/crates/conformance-tests/tests/slice_03.rs` | 10 | 0 |
| Slice 04 conformance | `rust/crates/conformance-tests/tests/slice_04.rs` | 8 | 0 |
| Slice 05 conformance | `rust/crates/conformance-tests/tests/slice_05.rs` | 4 | 0 |
| Core property tests | `rust/crates/freehand-core/tests/proptests.rs` | 1 | 0 |
| Engine property tests | `rust/crates/freehand-engine/tests/proptests.rs` | 1 | 0 |
| Adapters property tests | `rust/crates/freehand-adapters/tests/proptests.rs` | 1 | 0 |
| Differential CLI parity stub | `rust/crates/conformance-tests/tests/differential_cli.rs` | 0 | 1 |
| Live local LLM tests (gated) | `rust/crates/conformance-tests/tests/live_local_llm.rs` | 0 | 5 |
| **Total (offline run)** | | **55** | **6** |

---

## 3. Live Local LLM Integration Test Results

Executed against `http://localhost:30008/v1` with `RadixArk/Qwen4-35B-A3B-NVFP4`:

```bash
cd rust && cargo test -p conformance-tests --test live_local_llm -- --ignored --nocapture --test-threads=1
```

**Overall Result**: **5 passed, 0 failed, 0 ignored** (finished in `12.20s`)

| # | Test Case | Capability Tested | Model Tool Actions | Verified Outcome | Token Usage (in / cached / out) | Status |
| :---: | :--- | :--- | :--- | :--- | :--- | :---: |
| 1 | `live_01_read_file` | Read file | `cat data/inventory.txt` | Extracted `TOKEN-9482-ALPHA`, summed `12 + 7 + 23 = 42`, persisted `transcript.json` | `1334 / 576 / 135` | PASS |
| 2 | `live_02_write_files` | Write multiple files | Created `config/app.env` & `notes/summary.txt` via heredocs and verified with `cat` / `ls` | Verified exact contents on disk (`APP_NAME=freehand-rust`, `APP_PORT=8080`, `Hello from Qwen4`) | `1671 / 704 / 228` | PASS |
| 3 | `live_03_write_shell_script` | Write executable shell script | Wrote `scripts/greet.sh`, inspected and refined escaping, ran `chmod +x` and `./scripts/greet.sh World` | Verified shebang (`#!`), executable mode (`+x`), and independently ran `./scripts/greet.sh RustTest` -> `GREETING:RustTest` | `3271 / 2560 / 569` | PASS |
| 4 | `live_04_execute_command` | Execute bash commands | Ran `wc -l` and `awk` sum on `numbers.txt` and wrote `cmd_result.txt` | Verified `cmd_result.txt` contains `COUNT=5 SUM=100` and summary matches | `2211 / 1805 / 126` | PASS |
| 5 | `live_05_read_script_execute_and_resume` | Read file + write script + execute + `-c` session resume | Turn 1: read `logs/events.csv`, wrote executable `analyze.sh`, ran `./analyze.sh` -> `report.txt`; Turn 2 (`-c`): ran `cat report.txt` | Verified executable `analyze.sh`, `report.txt` (`ERRORS=3`), identical session ID across `-c` resume, and `tool_output` NDJSON events | Turn 2: `2194 / 1897 / 44` | PASS |
