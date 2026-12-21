# FreeHand SDD Traceability Matrix (`REQ-*` -> `TC-*` -> Fixtures -> Rust Tests)

> **Coverage**: `46 / 46` requirements (`100%`) mapped to `50` executable test cases (`49` active `GREEN` + `1` `DIFFERENTIAL` gated behind `#[ignore]`).

| REQ ID | TC ID(s) | Category | Fixture(s) | Rust Test Path | Status |
| :--- | :--- | :--- | :--- | :--- | :---: |
| `REQ-01-001` | `TC-01-001` | parity | `fixtures/io/home_permissions.json` | `rust/crates/conformance-tests/tests/slice_01.rs::tc_01_001_home_directory_resolution_and_0700_permissions` | GREEN |
| `REQ-01-002` | `TC-01-002`, `TC-01-015` | parity, property | `fixtures/data/auth_valid.json` | `rust/crates/conformance-tests/tests/slice_01.rs::tc_01_002_private_atomic_auth_and_host_id` | GREEN |
| `REQ-01-003` | `TC-01-003`, `TC-01-015` | boundary, property | `fixtures/data/config_valid.json`, `fixtures/data/config_invalid_compaction.json` | `rust/crates/conformance-tests/tests/slice_01.rs::tc_01_003_config_parsing_and_invalid_compaction` | GREEN |
| `REQ-01-004` | `TC-01-004` | parity | `fixtures/data/credential_precedence.json` | `rust/crates/conformance-tests/tests/slice_01.rs::tc_01_004_key_stays_with_its_service_and_precedence` | GREEN |
| `REQ-01-005` | `TC-01-005` | parity | `fixtures/data/connections_profiles.json` | `rust/crates/conformance-tests/tests/slice_01.rs::tc_01_005_connection_profiles_and_redacted_overview` | GREEN |
| `REQ-01-006` | `TC-01-006` | parity | `fixtures/io/trust_boundaries.json` | `rust/crates/conformance-tests/tests/slice_01.rs::tc_01_006_folder_trust_boundaries` | GREEN |
| `REQ-01-007` | `TC-01-007`, `TC-01-015` | error, property | `fixtures/io/safepath_cases.json` | `rust/crates/conformance-tests/tests/slice_01.rs::tc_01_007_safepath_containment_and_symlink_rejection`, `rust/crates/freehand-core/tests/proptests.rs::tc_01_015_safepath_and_effort_invariants` | GREEN |
| `REQ-01-008` | `TC-01-008` | parity | `fixtures/io/shellenv_policy.json` | `rust/crates/conformance-tests/tests/slice_01.rs::tc_01_008_shellenv_policy_filtering` | GREEN |
| `REQ-01-009` | `TC-01-009` | boundary | `fixtures/data/image_validation.json` | `rust/crates/conformance-tests/tests/slice_01.rs::tc_01_009_image_sniffing_and_structural_validation` | GREEN |
| `REQ-01-010` | `TC-01-010`, `TC-01-015` | parity, property | `fixtures/data/model_efforts.json` | `rust/crates/conformance-tests/tests/slice_01.rs::tc_01_010_model_effort_fitting_and_icon_slugs`, `rust/crates/freehand-core/tests/proptests.rs::tc_01_015_safepath_and_effort_invariants` | GREEN |
| `REQ-01-011` | `TC-01-011` | parity | `fixtures/data/calltrace_roundtrip.json` | `rust/crates/conformance-tests/tests/slice_01.rs::tc_01_011_calltrace_deduplication_and_roundtrip` | GREEN |
| `REQ-01-012` | `TC-01-012` | parity | `fixtures/data/pricing_cases.json` | `rust/crates/conformance-tests/tests/slice_01.rs::tc_01_012_token_pricing_and_unknown_cost` | GREEN |
| `REQ-01-013` | `TC-01-013` | boundary | `fixtures/data/workbench_state_patch.json` | `rust/crates/conformance-tests/tests/slice_01.rs::tc_01_013_workbench_state_patch_and_sequence_guards` | GREEN |
| `REQ-01-014` | `TC-01-014` | error | `fixtures/data/session_meta_recovery.json` | `rust/crates/conformance-tests/tests/slice_01.rs::tc_01_014_session_meta_recovery_from_corrupt_state` | GREEN |
| `REQ-02-001` | `TC-02-001` | parity | `fixtures/api/tool_specs_and_prompt.json` | `rust/crates/conformance-tests/tests/slice_02.rs::tc_02_001_single_bash_tool_and_prompt_substitution` | GREEN |
| `REQ-02-002` | `TC-02-002` | error | `fixtures/api/agent_turn_lifecycle.json` | `rust/crates/conformance-tests/tests/slice_02.rs::tc_02_002_session_lock_budget_and_empty_reply_cap` | GREEN |
| `REQ-02-003` | `TC-02-003` | parity | `fixtures/data/status_line_format.json` | `rust/crates/conformance-tests/tests/slice_02.rs::tc_02_003_status_line_exact_format` | GREEN |
| `REQ-02-004` | `TC-02-004`, `TC-02-011` | error, property | `fixtures/io/bash_truncation_and_timeout.json` | `rust/crates/conformance-tests/tests/slice_02.rs::tc_02_004_bash_timeout_validation_and_middle_truncation`, `rust/crates/freehand-engine/tests/proptests.rs::tc_02_011_truncate_middle_utf8_safe` | GREEN |
| `REQ-02-005` | `TC-02-005` | parity | `fixtures/data/transcript_edit_rollback.json` | `rust/crates/conformance-tests/tests/slice_02.rs::tc_02_005_transcript_edit_detection_and_rollback` | GREEN |
| `REQ-02-006` | `TC-02-006` | error | `fixtures/api/steering_and_interrupt.json` | `rust/crates/conformance-tests/tests/slice_02.rs::tc_02_006_steering_image_ordering_and_interrupt_tidying` | GREEN |
| `REQ-02-007` | `TC-02-007`, `TC-02-011` | boundary, property | `fixtures/data/compaction_cutpoints.json` | `rust/crates/conformance-tests/tests/slice_02.rs::tc_02_007_compaction_cutpoints_and_overflow_detection` | GREEN |
| `REQ-02-008` | `TC-02-008` | parity | `fixtures/io/hooks_execution.json` | `rust/crates/conformance-tests/tests/slice_02.rs::tc_02_008_hooks_blocking_and_observational` | GREEN |
| `REQ-02-009` | `TC-02-009`, `TC-02-012` | parity, error | `fixtures/io/snapshots_rewind_merge.json` | `rust/crates/conformance-tests/tests/slice_02.rs::tc_02_009_snapshots_literal_pathspec_and_rewind`, `rust/crates/conformance-tests/tests/slice_02.rs::tc_02_012_stale_checkpoint_refused_on_rewind` | GREEN |
| `REQ-02-010` | `TC-02-010` | parity | `fixtures/data/progress_suggestions_export.json` | `rust/crates/conformance-tests/tests/slice_02.rs::tc_02_010_progress_reminders_suggestions_and_export` | GREEN |
| `REQ-03-001` | `TC-03-001` | parity | `fixtures/wire/responses_sse_turn.json`, `fixtures/wire/anthropic_messages_turn.json`, `fixtures/wire/chat_completions_turn.json` | `rust/crates/conformance-tests/tests/slice_03.rs::tc_03_001_normalized_provider_responses` | GREEN |
| `REQ-03-002` | `TC-03-002`, `TC-03-011` | parity, property | `fixtures/wire/provider_quirks_and_gateway.json` | `rust/crates/conformance-tests/tests/slice_03.rs::tc_03_002_gateway_routing_pinning_and_no_redirect`, `rust/crates/freehand-adapters/tests/proptests.rs::tc_03_011_ws_mask_and_tool_id_invariants` | GREEN |
| `REQ-03-003` | `TC-03-003`, `TC-03-011` | parity, property | `fixtures/wire/ws_steering_and_fallback.json` | `rust/crates/conformance-tests/tests/slice_03.rs::tc_03_003_ws_steering_and_http_fallback`, `rust/crates/freehand-adapters/tests/proptests.rs::tc_03_011_ws_mask_and_tool_id_invariants` | GREEN |
| `REQ-03-004` | `TC-03-004` | error | `fixtures/wire/retry_stall_and_recovery.json` | `rust/crates/conformance-tests/tests/slice_03.rs::tc_03_004_retry_policy_and_ssl_non_retry` | GREEN |
| `REQ-03-005` | `TC-03-005` | parity | `fixtures/wire/copilot_bridge_ipc.json` | `rust/crates/conformance-tests/tests/slice_03.rs::tc_03_005_copilot_bridge_env_scrubbing` | GREEN |
| `REQ-03-006` | `TC-03-006` | error | `fixtures/wire/mcp_http_sse_and_pagination.json`, `fixtures/io/mcp_unix_socket_daemon.json` | `rust/crates/conformance-tests/tests/slice_03.rs::tc_03_006_mcp_redirect_block_and_socket_path_fallback` | GREEN |
| `REQ-03-007` | `TC-03-007` | error | `fixtures/io/workbench_git_safety.json` | `rust/crates/conformance-tests/tests/slice_03.rs::tc_03_007_workbench_read_git_safety_and_csv_caps` | GREEN |
| `REQ-03-008` | `TC-03-008` | parity | `fixtures/io/gitflow_push_and_pr.json` | `rust/crates/conformance-tests/tests/slice_03.rs::tc_03_008_gitflow_push_guard_and_compare_url` | GREEN |
| `REQ-03-009` | `TC-03-009` | boundary | `fixtures/io/terminal_pty_lifecycle.json` | `rust/crates/conformance-tests/tests/slice_03.rs::tc_03_009_terminal_pty_bounds_and_write_cap` | GREEN |
| `REQ-03-010` | `TC-03-010` | error | `fixtures/wire/html_preview_sandbox.json` | `rust/crates/conformance-tests/tests/slice_03.rs::tc_03_010_html_preview_sandbox_checks` | GREEN |
| `REQ-04-001` | `TC-04-001` | parity | `fixtures/api/controller_queue_steer.json` | `rust/crates/conformance-tests/tests/slice_04.rs::tc_04_001_controller_queue_steer_and_invalid_mode` | GREEN |
| `REQ-04-002` | `TC-04-002` | parity | `fixtures/api/controller_rewind_branch.json` | `rust/crates/conformance-tests/tests/slice_04.rs::tc_04_002_controller_ring_buffer_replay` | GREEN |
| `REQ-04-003` | `TC-04-003` | error | `fixtures/wire/server_auth_and_csrf.json` | `rust/crates/conformance-tests/tests/slice_04.rs::tc_04_003_server_host_csrf_and_auth_checks` | GREEN |
| `REQ-04-004` | `TC-04-004` | parity | `fixtures/wire/server_routes_and_sse.json` | `rust/crates/conformance-tests/tests/slice_04.rs::tc_04_004_sse_hello_frame_format` | GREEN |
| `REQ-04-005` | `TC-04-005` | parity | `fixtures/io/daemon_lifecycle.json` | `rust/crates/conformance-tests/tests/slice_04.rs::tc_04_005_daemon_ensure_lifecycle` | GREEN |
| `REQ-04-006` | `TC-04-006`, `TC-04-009` | parity, differential | `fixtures/api/cli_flags_and_headless_json.json` | `rust/crates/conformance-tests/tests/slice_04.rs::tc_04_006_cli_flags_and_headless_validation`, `rust/crates/conformance-tests/tests/differential_cli.rs::tc_04_009_differential_headless_cli_parity` | GREEN / DIFFERENTIAL |
| `REQ-04-007` | `TC-04-007` | parity | `fixtures/wire/acp_rpc_session.json` | `rust/crates/conformance-tests/tests/slice_04.rs::tc_04_007_acp_rpc_initialize_and_frame_limit` | GREEN |
| `REQ-04-008` | `TC-04-008` | error | `fixtures/io/acp_mcp_broker.json` | `rust/crates/conformance-tests/tests/slice_04.rs::tc_04_008_acp_mcp_broker_shadow_rejection` | GREEN |
| `REQ-05-001` | `TC-05-001` | parity | `fixtures/wire/web_static_bootstrap.json` | `rust/crates/conformance-tests/tests/slice_05.rs::tc_05_001_embedded_web_assets_and_theme_injection` | GREEN |
| `REQ-05-002` | `TC-05-002` | parity | `fixtures/api/desktop_background_contract.json` | `rust/crates/conformance-tests/tests/slice_05.rs::tc_05_002_desktop_background_json_contract` | GREEN |
| `REQ-05-003` | `TC-05-003` | parity | `fixtures/api/tui_slash_commands.json` | `rust/crates/conformance-tests/tests/slice_05.rs::tc_05_003_tui_slash_commands_and_scrollback_cap` | GREEN |
| `REQ-05-004` | `TC-05-004` | boundary | `fixtures/api/lean_build_smoke.json` | `rust/crates/conformance-tests/tests/slice_05.rs::tc_05_004_lean_build_subcommands_smoke` | GREEN |

## Cross-Slice End-to-End Integration Tests (`TC-E2E-*`)

| TC ID | Covers | Category | Fixture(s) | Rust Test Path | Status |
| :--- | :--- | :--- | :--- | :--- | :---: |
| `TC-E2E-001` | `REQ-01-001`, `REQ-01-003`, `REQ-01-004`, `REQ-02-001`, `REQ-02-002`, `REQ-03-001`, `REQ-04-006` | e2e | `fixtures/wire/responses_sse_turn.json` | `rust/crates/conformance-tests/tests/e2e_workflows.rs::tc_e2e_001_cold_start_headless_cli_json_workflow` | GREEN |
| `TC-E2E-002` | `REQ-01-014`, `REQ-02-004`, `REQ-02-005`, `REQ-03-001`, `REQ-04-006` | e2e | inline multi-turn SSE fixture | `rust/crates/conformance-tests/tests/e2e_workflows.rs::tc_e2e_002_stateful_bash_tool_execution_and_resume` | GREEN |
| `TC-E2E-003` | `REQ-04-003`, `REQ-04-004`, `REQ-04-005`, `REQ-05-001`, `REQ-05-002` | e2e | `fixtures/wire/server_auth_and_csrf.json`, `fixtures/wire/web_static_bootstrap.json` | `rust/crates/conformance-tests/tests/e2e_workflows.rs::tc_e2e_003_web_server_assets_security_sse_and_shutdown` | GREEN |
| `TC-E2E-004` | `REQ-04-007`, `REQ-04-008` | e2e | `fixtures/wire/acp_rpc_session.json` | `rust/crates/conformance-tests/tests/e2e_workflows.rs::tc_e2e_004_acp_v1_stdio_json_rpc_lifecycle` | GREEN |
| `TC-E2E-005` | `REQ-01-003`, `REQ-03-002`, `REQ-04-006` | e2e | `fixtures/data/config_invalid_compaction.json`, `fixtures/wire/provider_quirks_and_gateway.json` | `rust/crates/conformance-tests/tests/e2e_workflows.rs::tc_e2e_005_error_propagation_invalid_config_and_redirect` | GREEN |
