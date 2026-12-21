# Slice 01 Test Cases — `freehand-core` (Schemas, Auth, Config, Session State & Metadata)

## `TC-01-001` — Home Directory Resolution & POSIX `0o700` Tightening
- **ID**: `TC-01-001`
- **Covers**: `REQ-01-001`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_auth.py::test_first_sign_in_registers_and_stores_credentials_privately`
- **Preconditions & Fixtures**: `fixtures/io/home_permissions.json`, isolated temp dir (`$TEST_HOME`)
- **Input / Action**: Call `freehand_core::paths::resolve_home(env)` with `FREEHAND_HOME` set to a `0o755` dir and unset.
- **Expected Outcome**: Returns exact path, creates dir if missing, and tightens mode to `0o700` (`mode & 0o777 == 0o700`).

## `TC-01-002` — Private Atomic `auth.json` & `host_id` Persistence
- **ID**: `TC-01-002`
- **Covers**: `REQ-01-002`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_auth.py::test_grant_without_plan_scope_disables_plan_usage`
- **Preconditions & Fixtures**: `fixtures/data/auth_valid.json`
- **Input / Action**: Save and reload `AuthStore` under `auth.lock`, read `host_id()`, and check `has_login()`.
- **Expected Outcome**: `auth.json` and `host_id` have mode `0o600`, `host_id` matches `^urn:uuid:[0-9a-f-]{36}$`, `has_login()` is `true` iff `refresh_token` is non-empty and `plan_usage == true`, and no `.tmp` files remain.

## `TC-01-003` — Config Parsing & Strict Compaction Validation
- **ID**: `TC-01-003`
- **Covers**: `REQ-01-003`
- **Category**: `boundary`
- **Upstream Reference**: `tests/test_compaction.py`, `tests/test_hardening.py::test_an_interrupted_save_leaves_the_previous_session_files`
- **Preconditions & Fixtures**: `fixtures/data/config_valid.json`, `fixtures/data/config_invalid_compaction.json`
- **Input / Action**: Parse valid `config.json` and each malformed case (non-object JSON `[]`, bad `compaction.enabled`, `model_overrides` key without `/`).
- **Expected Outcome**: Valid config deserializes with exact defaults; all malformed inputs return `Err(CoreError::Settings(_))` without modifying the file on disk.

## `TC-01-004` — Key-Stays-With-Its-Service & Credential Precedence
- **ID**: `TC-01-004`
- **Covers**: `REQ-01-004`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_key_stays_with_its_service.py::test_a_responses_address_set_by_hand_is_not_sent_the_openai_key`, `tests/test_auth.py::test_a_chatgpt_sign_in_is_never_sent_to_another_address_or_over_a_named_key`
- **Preconditions & Fixtures**: `fixtures/data/credential_precedence.json`
- **Input / Action**: Resolve credentials for official OpenAI base (env vs saved), custom proxy `api_base`, and non-ASCII key (`sk-é`).
- **Expected Outcome**: Env key beats saved key; custom `api_base` returns `(None, AuthKind::None)` (never leaks `OPENAI_API_KEY`); non-ASCII key returns `Err(CoreError::InvalidKey)`.

## `TC-01-005` — Named Connection Profiles & Active Sync
- **ID**: `TC-01-005`
- **Covers**: `REQ-01-005`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_connections.py`, `tests/test_connection_checks.py`
- **Preconditions & Fixtures**: `fixtures/data/connections_profiles.json`
- **Input / Action**: Validate profile IDs/limits, create a custom connection without `api_key_env`, sync top-level `CONNECTION_SETTINGS`, and inspect `connections::overview()`.
- **Expected Outcome**: Auto-assigns `FREEHAND_CONNECTION_<CID>_API_KEY`, rejects >100 profiles or invalid IDs, mirrors active config, and `overview()` never contains raw key values.

## `TC-01-006` — Folder Trust Boundaries & Untrusted Repo Gating
- **ID**: `TC-01-006`
- **Covers**: `REQ-01-006`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_trust.py::test_an_untrusted_folders_agents_md_is_left_out`
- **Preconditions & Fixtures**: `fixtures/io/trust_boundaries.json`
- **Input / Action**: Evaluate `load_project_context(cwd, settings)` for trusted vs untrusted repo dirs containing `AGENTS.md`, `.freehand/skills`, `.freehand/commands`, and `hooks`.
- **Expected Outcome**: Trusted dir loads `AGENTS.md`, skills, and commands (never hooks); untrusted dir loads none of them.

## `TC-01-007` — SafePath Containment & Symlink Escape Rejection
- **ID**: `TC-01-007`
- **Covers**: `REQ-01-007`
- **Category**: `error`
- **Upstream Reference**: `tests/test_local_action_boundaries.py::test_undo_refuses_when_a_folder_became_a_link_out_of_the_work_tree`
- **Preconditions & Fixtures**: `fixtures/io/safepath_cases.json`
- **Input / Action**: Call `safepath::check_within(root, target, false)` on normal subpath, `../outside.txt`, and a path traversing a symlinked intermediate dir.
- **Expected Outcome**: Normal subpath succeeds; lexical `..` and symlink intermediate return `Err(CoreError::OutsideRoot)`.

## `TC-01-008` — Shell Environment Policy Filtering
- **ID**: `TC-01-008`
- **Covers**: `REQ-01-008`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_runtime.py`
- **Preconditions & Fixtures**: `fixtures/io/shellenv_policy.json`
- **Input / Action**: Run `shellenv::filter_env(env, policy)` with `ignore_default_excludes: false` and with `inherit: "core"` + `set`.
- **Expected Outcome**: `*KEY*`, `*SECRET*`, `*TOKEN*` scrubbed case-insensitively when `ignore_default_excludes == false`; `core` preserves only `CORE_ENV` plus `set` overrides.

## `TC-01-009` — Image Magic Sniffing & Structural Completeness
- **ID**: `TC-01-009`
- **Covers**: `REQ-01-009`
- **Category**: `boundary`
- **Upstream Reference**: `tests/test_image_storage.py`, `tests/test_anthropic_images.py`
- **Preconditions & Fixtures**: `fixtures/data/image_validation.json`
- **Input / Action**: Call `imagefiles::sniff_and_validate(bytes)` on valid 1×1 PNG, truncated PNG, and plain text.
- **Expected Outcome**: Valid PNG returns `Ok("image/png")`; truncated PNG and non-image return `Err(CoreError::InvalidImage(_))`.

## `TC-01-010` — Model Effort Fitting & Brand Icon Slugs
- **ID**: `TC-01-010`
- **Covers**: `REQ-01-010`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_model_efforts.py::test_an_effort_a_model_does_not_take_becomes_the_nearest_it_does`, `tests/test_model_icons.py`
- **Preconditions & Fixtures**: `fixtures/data/model_efforts.json`
- **Input / Action**: Run `modelmetadata::fit_effort(requested, supported)` across tie-break and `none` cases, and validate icon slugs.
- **Expected Outcome**: Prefers higher effort on ties (`medium` -> `high` for `[low, high]`), never selects `none` when non-`none` exists (`none` -> `low`), and rejects invalid icon slugs (`../etc`).

## `TC-01-011` — Calltrace Content-Addressed Deduplication & Round-Trip
- **ID**: `TC-01-011`
- **Covers**: `REQ-01-011`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_calltrace.py::test_the_trace_command_lists_rebuilds_and_verifies`
- **Preconditions & Fixtures**: `fixtures/data/calltrace_roundtrip.json`
- **Input / Action**: Record 2 sequential requests via `CallTrace::record_request`, then rebuild and verify SHA-256 via `CallTraceReader::rebuild`.
- **Expected Outcome**: Request 2 records `keep == 1`, rebuilt payload matches exact original SHA-256, and truncated JSONL trailing lines are skipped cleanly.

## `TC-01-012` — Token Pricing & Long-Context Tiering
- **ID**: `TC-01-012`
- **Covers**: `REQ-01-012`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_harbor_pricing.py`, `tests/test_pricing_display.py`
- **Preconditions & Fixtures**: `fixtures/data/pricing_cases.json`
- **Input / Action**: Compute cost for known pricing (with cached + cache_write tokens) and unknown model pricing.
- **Expected Outcome**: Exact rounded `cost_usd == 0.00915` with `cost_known == true`; unknown rate yields `cost_usd == 0.0` and `cost_known == false`.

## `TC-01-013` — Workbench SQLite UI State Patching & Sequence Guards
- **ID**: `TC-01-013`
- **Covers**: `REQ-01-013`
- **Category**: `boundary`
- **Upstream Reference**: `tests/test_web_storage.py`
- **Preconditions & Fixtures**: `fixtures/data/workbench_state_patch.json`
- **Input / Action**: Apply patch `(c1, seq=1)`, replay stale `(c1, seq=1)`, and attempt disallowed key.
- **Expected Outcome**: First patch persists with `0o600` DB permissions; stale `seq <= old` is ignored; disallowed key returns `Err(CoreError::DisallowedKey(_))`.

## `TC-01-014` — Session Metadata & Corrupt Transcript Recovery
- **ID**: `TC-01-014`
- **Covers**: `REQ-01-014`
- **Category**: `error`
- **Upstream Reference**: `tests/test_invalid_session_metadata.py::test_invalid_runtime_metadata_keeps_the_session_available`
- **Preconditions & Fixtures**: `fixtures/data/session_meta_recovery.json`
- **Input / Action**: Recover session state from corrupt `meta.json`, `log/outputs/t003_c2.txt`, truncated `journal.jsonl`, and non-empty transcript.
- **Expected Outcome**: Recovers `turn == 3` and sets `cost_known == false` without panicking.

## `TC-01-015` — Property: Config & Auth JSON Round-Trip + SafePath Panic-Freedom
- **ID**: `TC-01-015`
- **Covers**: `REQ-01-002`, `REQ-01-003`, `REQ-01-007`, `REQ-01-010`
- **Category**: `property`
- **Preconditions & Fixtures**: `proptest` generators in `rust/crates/freehand-core/tests/proptests.rs`
- **Input / Action**: Fuzz arbitrary path strings in `safepath::check_within`, arbitrary effort combinations in `fit_effort`, and arbitrary valid `AuthData`/`UserConfig` round-trips.
- **Expected Outcome**: Zero panics; `fit_effort` always returns a member of `supported` when non-empty; serde JSON round-trips preserve equality.
