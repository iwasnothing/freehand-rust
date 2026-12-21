# Graph Report - FreeHand  (2026-12-21)

## Corpus Check
- cluster-only mode — file stats not available

## Summary
- 6478 nodes · 18427 edges · 246 communities (206 shown, 40 thin omitted)
- Extraction: 92% EXTRACTED · 8% INFERRED · 0% AMBIGUOUS · INFERRED: 1383 edges (avg confidence: 0.86)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `200c7d95`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- Community 0
- Community 1
- Community 2
- Community 3
- Community 4
- Community 5
- Community 6
- Community 7
- Community 8
- Community 9
- Community 10
- Community 11
- Community 12
- Community 13
- Community 14
- Community 15
- Community 16
- Community 17
- Community 18
- Community 19
- Community 20
- Community 21
- Community 22
- Community 23
- Community 24
- Community 25
- Community 26
- Community 27
- Community 28
- Community 29
- Community 30
- Community 31
- Community 32
- Community 33
- Community 34
- Community 35
- Community 36
- Community 37
- Community 38
- Community 39
- Community 40
- Community 41
- Community 42
- Community 43
- Community 44
- Community 45
- Community 46
- Community 47
- Community 48
- Community 49
- Community 50
- Community 51
- Community 52
- Community 53
- Community 54
- Community 55
- Community 56
- Community 57
- Community 58
- Community 59
- Community 60
- Community 61
- Community 62
- Community 63
- Community 64
- Community 65
- Community 66
- Community 67
- Community 68
- Community 69
- Community 70
- Community 71
- Community 72
- Community 73
- Community 74
- Community 75
- Community 76
- Community 77
- Community 78
- Community 79
- Community 80
- Community 81
- Community 82
- Community 83
- Community 84
- Community 85
- Community 86
- Community 87
- Community 88
- Community 89
- Community 90
- Community 91
- Community 92
- Community 93
- Community 94
- Community 95
- Community 96
- Community 97
- Community 98
- Community 99
- Community 100
- Community 101
- Community 102
- Community 103
- Community 104
- Community 105
- Community 106
- Community 107
- Community 108
- Community 109
- Community 110
- Community 111
- Community 112
- Community 113
- Community 114
- Community 115
- Community 116
- Community 117
- Community 118
- Community 119
- Community 120
- Community 121
- Community 122
- Community 123
- Community 124
- Community 125
- Community 126
- Community 127
- Community 128
- Community 129
- Community 130
- Community 131
- Community 132
- Community 133
- Community 134
- Community 135
- Community 136
- Community 137
- Community 138
- Community 139
- Community 140
- Community 141
- Community 142
- Community 143
- Community 144
- Community 145
- Community 146
- Community 147
- Community 148
- Community 149
- Community 150
- Community 151
- Community 152
- Community 153
- Community 154
- Community 155
- Community 156
- Community 157
- Community 158
- Community 159
- Community 160
- Community 161
- Community 162
- Community 163
- Community 164
- Community 165
- Community 166
- Community 167
- Community 168
- Community 169
- Community 170
- Community 171
- Community 172
- Community 173
- Community 174
- Community 175
- Community 176
- Community 177
- Community 178
- Community 179
- Community 180
- Community 181
- Community 182
- Community 183
- Community 184
- Community 185
- Community 186
- Community 187
- Community 188
- Community 189
- Community 190
- Community 191
- Community 192
- Community 193
- Community 194
- Community 195
- Community 196
- Community 197
- Community 198
- Community 199
- Community 200
- Community 201
- Community 202
- Community 203
- Community 204
- Community 205
- Community 206
- Community 207
- Community 208
- Community 209
- Community 210
- Community 211
- Community 212
- Community 213
- Community 214
- Community 215
- Community 216
- Community 217
- Community 218
- Community 219
- Community 220
- Community 221
- Community 222
- Community 223
- Community 225
- Community 226
- Community 227
- Community 228
- Community 229
- Community 230
- Community 231
- Community 233
- Community 234
- Community 236
- Community 237
- Community 238
- Community 239

## God Nodes (most connected - your core abstractions)
1. `say()` - 305 edges
2. `FakeResponses` - 246 edges
3. `create()` - 176 edges
4. `make_session()` - 150 edges
5. `load_runtime()` - 146 edges
6. `start()` - 144 edges
7. `wait_until()` - 143 edges
8. `call()` - 141 edges
9. `click()` - 123 edges
10. `Agent` - 117 edges

## Surprising Connections (you probably didn't know these)
- `test_the_page_asks_for_the_resource_and_the_deployment_and_refuses_an_address_left_open()` --uses--> `WorkbenchError`  [INFERRED]
  tests/test_azure.py → src/freehand/workbench.py
- `test_the_page_offers_bedrock_with_a_region_and_refuses_an_address_left_unfilled()` --uses--> `WorkbenchError`  [INFERRED]
  tests/test_bedrock.py → src/freehand/workbench.py
- `test_removing_a_session_that_is_running_elsewhere_is_refused()` --uses--> `Agent`  [INFERRED]
  tests/test_calltrace.py → src/freehand/runtime/agent.py
- `broken()` --calls--> `SnapshotError`  [INFERRED]
  tests/test_gitflow.py → src/freehand/snapshots.py
- `test_undo_refuses_when_a_folder_became_a_link_out_of_the_work_tree()` --uses--> `SnapshotError`  [INFERRED]
  tests/test_local_action_boundaries.py → src/freehand/snapshots.py

## Import Cycles
- 2-file cycle: `src/freehand/cli.py -> src/freehand/ui.py -> src/freehand/cli.py`
- 2-file cycle: `src/freehand/connections.py -> src/freehand/ui.py -> src/freehand/connections.py`
- 2-file cycle: `src/freehand/connections.py -> src/freehand/session.py -> src/freehand/connections.py`
- 2-file cycle: `src/freehand/connections.py -> src/freehand/workbench.py -> src/freehand/connections.py`
- 2-file cycle: `src/freehand/export.py -> src/freehand/session.py -> src/freehand/export.py`
- 2-file cycle: `src/freehand/gitflow.py -> src/freehand/workbench.py -> src/freehand/gitflow.py`
- 3-file cycle: `src/freehand/cli.py -> src/freehand/connections.py -> src/freehand/ui.py -> src/freehand/cli.py`
- 3-file cycle: `src/freehand/cli.py -> src/freehand/server.py -> src/freehand/ui.py -> src/freehand/cli.py`
- 3-file cycle: `src/freehand/connections.py -> src/freehand/workbench.py -> src/freehand/ui.py -> src/freehand/connections.py`
- 3-file cycle: `src/freehand/connections.py -> src/freehand/ui.py -> src/freehand/session.py -> src/freehand/connections.py`
- 3-file cycle: `src/freehand/connections.py -> src/freehand/workbench.py -> src/freehand/session.py -> src/freehand/connections.py`
- 4-file cycle: `src/freehand/acp.py -> src/freehand/control.py -> src/freehand/ui.py -> src/freehand/cli.py -> src/freehand/acp.py`
- 4-file cycle: `src/freehand/cli.py -> src/freehand/connections.py -> src/freehand/workbench.py -> src/freehand/ui.py -> src/freehand/cli.py`
- 4-file cycle: `src/freehand/cli.py -> src/freehand/daemon.py -> src/freehand/server.py -> src/freehand/ui.py -> src/freehand/cli.py`
- 4-file cycle: `src/freehand/cli.py -> src/freehand/server.py -> src/freehand/control.py -> src/freehand/ui.py -> src/freehand/cli.py`
- 4-file cycle: `src/freehand/cli.py -> src/freehand/server.py -> src/freehand/connections.py -> src/freehand/ui.py -> src/freehand/cli.py`
- 4-file cycle: `src/freehand/cli.py -> src/freehand/server.py -> src/freehand/workbench.py -> src/freehand/ui.py -> src/freehand/cli.py`
- 4-file cycle: `src/freehand/cli.py -> src/freehand/session.py -> src/freehand/connections.py -> src/freehand/ui.py -> src/freehand/cli.py`
- 4-file cycle: `src/freehand/connections.py -> src/freehand/ui.py -> src/freehand/usercommands.py -> src/freehand/session.py -> src/freehand/connections.py`
- 4-file cycle: `src/freehand/connections.py -> src/freehand/ui.py -> src/freehand/snapshots.py -> src/freehand/session.py -> src/freehand/connections.py`

## Communities (246 total, 40 thin omitted)

### Community 0 - "Community 0"
Cohesion: 0.04
Nodes (96): check(), call(), developer_texts(), FakeResponses, run_runner(), test_a_provider_without_explicit_cache_lifetimes_is_left_alone(), test_the_trace_command_lists_rebuilds_and_verifies(), test_benchmark_sessions_without_a_window_keep_the_old_status_line() (+88 more)

### Community 1 - "Community 1"
Cohesion: 0.05
Nodes (9): ago(), copy_to_clipboard(), fit(), discard(), Interactive, notify(), work(), session_rows() (+1 more)

### Community 2 - "Community 2"
Cohesion: 0.05
Nodes (59): FakeAnthropic, text(), thinking(), tool_use(), load_runtime(), test_claude_in_foundry_gets_the_key_as_x_api_key_at_the_anthropic_path(), test_claude_on_bedrock_gets_the_key_as_the_anthropic_sdk_sends_it_and_the_model_id_verbatim(), claude() (+51 more)

### Community 3 - "Community 3"
Cohesion: 0.04
Nodes (59): do_POST(), meta(), send_json(), send_sse(), stream_events(), reply(), test_removing_a_session_that_is_running_elsewhere_is_refused(), test_requests_are_rebuilt_exactly_failures_kept_and_edits_name_what_they_cut() (+51 more)

### Community 4 - "Community 4"
Cohesion: 0.05
Nodes (16): HTMLPreviews, address(), ApiError, file_preview(), Handler, Hub, linked_file(), linked_file_action() (+8 more)

### Community 5 - "Community 5"
Cohesion: 0.05
Nodes (10): clip(), ControlError, Controller, read(), finish_text(), record(), item_summary(), store_image() (+2 more)

### Community 6 - "Community 6"
Cohesion: 0.06
Nodes (65): add(), state(), test_builtin_account_action_reuses_ui_saved_api_key_profile(), test_credential_source_environment_precedes_saved_and_remove_only_removes_saved(), test_current_snapshot_does_not_update_default_after_same_profile_endpoint_changes(), test_delete_requires_nondefault_and_keeps_shared_keys_and_sessions(), test_discovery_errors_do_not_echo_secret_response_content(), test_existing_session_gateway_and_discovery_cache_are_not_global() (+57 more)

### Community 7 - "Community 7"
Cohesion: 0.06
Nodes (14): Agent, invalid_arguments(), main(), now(), read_json(), sha(), src_hash(), write_json() (+6 more)

### Community 8 - "Community 8"
Cohesion: 0.05
Nodes (33): cmd_check(), cmd_models(), save_key(), send(), plan_signs(), api_opener(), connect(), create() (+25 more)

### Community 9 - "Community 9"
Cohesion: 0.06
Nodes (44): cmd_sessions(), home(), all_sessions(), _atomic_write_json(), auto_title(), checkpointing(), clean_title(), clip_title() (+36 more)

### Community 10 - "Community 10"
Cohesion: 0.05
Nodes (36): FakeResponsesWS, do_GET(), reader(), do_POST(), _frame(), _read_frame(), fake_jwt(), do_POST() (+28 more)

### Community 11 - "Community 11"
Cohesion: 0.03
Nodes (72): app, appendSent(), applyTheme(), attachmentReads, attachmentsSaved, backlog, backlogStep(), brandTile() (+64 more)

### Community 12 - "Community 12"
Cohesion: 0.05
Nodes (40): ask_places(), ask_trust(), cmd_acp(), cmd_doctor(), cmd_gc(), remove(), cmd_login(), cmd_logout() (+32 more)

### Community 13 - "Community 13"
Cohesion: 0.06
Nodes (73): activityGlyph(), add(), addTool(), answerFoot(), calm(), card(), clipTitle(), clockTime() (+65 more)

### Community 14 - "Community 14"
Cohesion: 0.05
Nodes (19): Client, _client_alive(), expand(), Http, McpError, _NoRedirect, open_client(), PersistentClient (+11 more)

### Community 15 - "Community 15"
Cohesion: 0.06
Nodes (48): test_a_leading_space_sends_literal_text_and_absolute_paths_remain_messages(), test_editor_receives_the_pasted_body_to_edit_not_its_placeholder(), test_killing_part_of_a_paste_removes_the_whole_token_and_yanks_it_intact(), test_returning_a_paste_before_a_pasted_draft_preserves_both_placeholders(), test_small_picker_keeps_the_selected_choice_and_cancel_hint_visible(), test_typing_inside_a_collapsed_paste_preserves_the_original_and_the_new_text(), test_unknown_commands_with_arguments_stay_in_the_input_and_do_not_call_the_model(), test_vi_word_delete_and_put_preserve_a_paste_and_the_next_token() (+40 more)

### Community 16 - "Community 16"
Cohesion: 0.07
Nodes (5): clean(), Deferred, Renderer, build(), Spinner

### Community 17 - "Community 17"
Cohesion: 0.11
Nodes (49): Driver, wait_until(), test_a_windows_image_path_reaches_the_model_as_an_image(), test_an_image_path_in_a_message_is_attached(), test_bang_shares_output_and_double_bang_does_not(), test_enter_completes_an_inline_skill_without_sending_the_message(), test_ctrl_c_cuts_a_model_response_that_is_still_streaming(), test_esc_esc_rewinds_the_conversation_and_the_files_to_before_a_message() (+41 more)

### Community 18 - "Community 18"
Cohesion: 0.04
Nodes (18): prepare(), read(), started(), existing(), FileIndex, find_images(), _image_file(), image_path() (+10 more)

### Community 19 - "Community 19"
Cohesion: 0.05
Nodes (46): test_anthropic_discovery_does_not_retry_or_follow_pages(), test_check_failure_keeps_saved_config_and_never_echoes_third_party_text(), test_discovery_fetches_once_with_a_short_timeout(), test_empty_model_list_is_not_an_authentication_failure(), test_save_requests_a_check_only_when_connection_details_change(), test_sdk_errors_use_only_status_or_exception_category(), test_explicit_discovery_uses_selected_saved_connection_not_active_gateway(), test_profile_save_and_advanced_and_cli_default_writes_stay_in_sync() (+38 more)

### Community 20 - "Community 20"
Cohesion: 0.12
Nodes (55): editor(), save_address(), test_check_runs_once_after_save_without_locking_and_can_be_retried(), test_failed_check_is_inline_translated_and_does_not_undo_save(), test_first_model_does_not_replace_a_custom_model_draft(), test_late_check_cannot_replace_new_check_or_unsaved_draft(), test_result_is_scoped_to_its_connection_and_survives_reopening(), test_simple_add_and_key_replacement_share_checks_without_duplicate_discovery() (+47 more)

### Community 21 - "Community 21"
Cohesion: 0.05
Nodes (40): test_an_effort_a_model_does_not_take_becomes_the_nearest_it_does(), test_catalog_reasoning_options_become_freehand_levels(), test_claude_turns_thinking_off_for_none_instead_of_sending_an_effort_it_rejects(), test_levels_are_kept_per_service_and_looked_up_by_the_api_host(), test_mistral_medium_35_cli_accepts_documented_efforts(), test_mistral_medium_35_cli_rejects_unsupported_efforts(), test_new_sessions_and_model_switches_get_an_effort_the_model_takes(), test_the_bundled_snapshot_has_the_levels_the_services_document() (+32 more)

### Community 22 - "Community 22"
Cohesion: 0.05
Nodes (28): FakeChat, login(), new_config(), no_aimlapi_key(), test_aimlapi_sends_bearer_key_to_chat_completions(), test_login_aimlapi_keeps_existing_default_unless_default_flag_is_passed(), test_login_aimlapi_saves_key_and_uses_chat_endpoint_without_changing_default_login(), login() (+20 more)

### Community 23 - "Community 23"
Cohesion: 0.04
Nodes (28): stopped(), SnapshotConflict, code_blocks(), _CodeBlock, cost_text(), effort_label(), efforts_text(), file_changes() (+20 more)

### Community 24 - "Community 24"
Cohesion: 0.04
Nodes (14): test_legacy_sessions_still_belong_to_their_folder(), test_no_project_group_pagination_pins_archives_and_search(), read(), test_a_conversation_opened_while_the_model_writes_has_the_reply_so_far(), test_a_held_ticket_is_given_more_time_only_while_it_is_good(), test_a_session_is_listed_under_its_first_line_while_its_first_turn_runs(), test_empty_chat_replies_keep_working_or_report_a_persistent_error(), test_identical_followups_deliver_with_their_own_ids_and_empty_the_queue() (+6 more)

### Community 25 - "Community 25"
Cohesion: 0.07
Nodes (42): test_pending_desktop_update_notice_in_the_real_page(), test_usage_rows_say_which_service_and_whether_a_plan_paid(), record(), test_copilot_device_login_adds_connection_in_browser(), daily(), assert_three_header_icons(), click_at(), click_control() (+34 more)

### Community 26 - "Community 26"
Cohesion: 0.06
Nodes (27): Cancelled, connection_failure(), _connection_problem(), dev_message(), _edit_tokens(), error_detail(), estimate_tokens(), image_input_error() (+19 more)

### Community 27 - "Community 27"
Cohesion: 0.08
Nodes (19): ColorParser, environment(), Pty, started(), test_a_task_after_freehand_is_the_first_message(), test_quitting_gives_the_terminal_back_as_it_was(), test_shortcuts_can_be_paged_in_a_small_terminal(), test_small_terminal_setup_reaches_every_choice_and_shows_how_to_cancel() (+11 more)

### Community 28 - "Community 28"
Cohesion: 0.07
Nodes (18): system_ca_file(), base(), _brand(), build(), icon_for(), icons_for(), index(), norm() (+10 more)

### Community 29 - "Community 29"
Cohesion: 0.07
Nodes (19): clipboard_image(), chatgpt(), _codex_windows(), find_codex(), find_npm(), install(), install_codex(), read() (+11 more)

### Community 30 - "Community 30"
Cohesion: 0.05
Nodes (26): make_session(), test_provider_real_freehand_loop_executes_bash_and_sees_edited_transcript(), test_an_empty_response_keeps_a_message_delivered_mid_call(), test_a_pre_bash_hook_that_starts_a_background_process_returns_at_once(), test_an_interrupted_save_leaves_the_previous_session_files(), test_an_observational_hook_that_starts_a_background_process_returns_at_once(), test_doctor_redacts_a_proxy_password_that_is_not_percent_encoded(), test_gc_retention_starts_when_session_moves_to_trash() (+18 more)

### Community 31 - "Community 31"
Cohesion: 0.06
Nodes (32): chrome_binary(), isolated_home(), pytest_addoption(), pytest_collection_modifyitems(), pytest_runtest_makereport(), pytest_sessionstart(), shard(), test_required_browser_rejects_missing_chrome() (+24 more)

### Community 32 - "Community 32"
Cohesion: 0.06
Nodes (17): changed_files(), documentation(), failures(), full_checks(), main(), parse_parallel_args(), prepare_chrome(), run_parallel() (+9 more)

### Community 33 - "Community 33"
Cohesion: 0.07
Nodes (24): blocks(), messages(), params(), test_image_rejection_is_stripped_and_retried(), test_malformed_sources_are_converted_or_replaced(), test_native_sources_and_unrelated_blocks_are_unchanged(), test_path_images_are_sniffed_and_materialized_without_editing_items(), test_recovery_does_not_loop_or_strip_images_for_unrelated_422() (+16 more)

### Community 34 - "Community 34"
Cohesion: 0.09
Nodes (5): Snapshots, _status(), test_snapshots_batch_restore_and_md_js_nested_links(), turn(), test_rewind_keeps_edits_to_other_files_when_the_turn_touched_a_name_git_reads_as_a_glob()

### Community 35 - "Community 35"
Cohesion: 0.10
Nodes (45): say(), agent(), history(), summarizing(), respond(), test_accepted_continuation_allows_compaction_again_after_progress(), respond(), test_compaction_notifications_survive_history_and_html_export() (+37 more)

### Community 36 - "Community 36"
Cohesion: 0.17
Nodes (41): _press(), browse(), choose_group(), clean(), click_at(), gate_models(), new_page(), open_picker() (+33 more)

### Community 37 - "Community 37"
Cohesion: 0.09
Nodes (21): call(), check_policy(), history(), login(), main(), emit(), options(), serve() (+13 more)

### Community 38 - "Community 38"
Cohesion: 0.08
Nodes (24): doing(), edit_event(), history(), HistoryIndex, TurnStart, _args(), asked_count(), bash_output() (+16 more)

### Community 39 - "Community 39"
Cohesion: 0.05
Nodes (19): append_journal(), test_asked_count_matches_timeline_across_journal_edges(), test_asked_count_matches_timeline_for_empty_missing_and_malformed_journals(), test_controller_asked_count_matches_asked_list_and_skips_the_timeline(), timeline_count(), test_native_sdk_preserves_prompt_tools_history_and_one_call_per_turn(), client_with_pages(), test_a_repeated_tool_cursor_reports_an_error_instead_of_duplicate_tools() (+11 more)

### Community 40 - "Community 40"
Cohesion: 0.08
Nodes (26): activate(), clean_models(), config_of(), credential(), DiscoveryGuidance, identity(), label(), materialize() (+18 more)

### Community 41 - "Community 41"
Cohesion: 0.08
Nodes (28): test_tui_status_row_preserves_ansi_and_truncates_to_width(), contrast(), input_area(), plain(), renderer(), said(), Session, Sized (+20 more)

### Community 42 - "Community 42"
Cohesion: 0.07
Nodes (3): highlight(), LogControl, ScreenLog

### Community 43 - "Community 43"
Cohesion: 0.06
Nodes (9): diff_view(), edit_note(), record(), JsonEvents, _ListItem, service_text(), urlparse_host(), user_item_text() (+1 more)

### Community 44 - "Community 44"
Cohesion: 0.07
Nodes (4): InputArea, build(), copied(), prefix()

### Community 45 - "Community 45"
Cohesion: 0.10
Nodes (35): test_large_image_errors_and_cancellation(), test_small_attachment_does_not_overtake_large_one(), attachments(), key(), _listed(), send(), serve(), Stalls (+27 more)

### Community 46 - "Community 46"
Cohesion: 0.08
Nodes (43): ACCENTS, bareWebLinks(), BRAND_HOSTS, BRAND_PATHS, brandOf(), CODE_ALIASES, CODE_RULES, CODE_SETS (+35 more)

### Community 47 - "Community 47"
Cohesion: 0.09
Nodes (17): bar(), bar_width(), blend(), _block(), Cell, ease(), footer(), gradient() (+9 more)

### Community 48 - "Community 48"
Cohesion: 0.06
Nodes (10): test_a_command_that_writes_a_file_is_not_summed_up_as_reading_it(), test_bash_tool_names_the_real_account(), test_live_commands_fold_into_one_summary_line_and_thinking_stays_out(), test_status_line_refreshes_while_idle_and_not_during_a_turn(), test_status_line_takes_the_first_line_and_clears_on_error_or_timeout(), pick(), test_clipboard_image_on_macos(), test_select_moves_with_arrows_filters_by_typing_and_cancels() (+2 more)

### Community 49 - "Community 49"
Cohesion: 0.12
Nodes (25): project(), advance(), contents(), finish(), git(), repository(), test_an_unreadable_directory_aborts_the_plan_before_any_changes(), test_every_restore_entry_point_protects_the_repository() (+17 more)

### Community 50 - "Community 50"
Cohesion: 0.10
Nodes (42): addFoldedDot(), appendSessions(), choose(), clearSession(), commandPalette(), drawActivity(), drawConversationDot(), drawSessionLists() (+34 more)

### Community 51 - "Community 51"
Cohesion: 0.09
Nodes (10): content(), Conversation, wait(), Broker, RpcError, run(), Server, Stdio (+2 more)

### Community 52 - "Community 52"
Cohesion: 0.07
Nodes (19): FakeAuth, do_GET(), signed_in_store(), browser(), fake_auth(), test_first_sign_in_registers_and_stores_credentials_privately(), test_grant_without_plan_scope_disables_plan_usage(), test_later_sign_in_reuses_the_issued_client_id() (+11 more)

### Community 53 - "Community 53"
Cohesion: 0.13
Nodes (39): announce(), api(), at(), atWork(), branch, cap(), confirmDialog(), confirmRewind() (+31 more)

### Community 54 - "Community 54"
Cohesion: 0.06
Nodes (11): test_api_requests_require_the_final_url(), test_markdown_export_closes_a_command_that_never_received_a_result(), test_a_server_that_closes_stdout_fails_subsequent_receives_immediately(), test_a_server_that_closes_stdout_without_exiting_reports_an_mcp_error(), serve(), test_a_redirect_is_reported_and_its_target_never_receives_the_credentials(), test_a_relative_location_is_reported_as_given_and_not_offered_as_a_url(), test_a_second_edit_before_the_next_request_starts_from_the_first_edits_estimate() (+3 more)

### Community 55 - "Community 55"
Cohesion: 0.10
Nodes (13): attach(), post_bash(), pre_bash(), _clamp_timeout(), _command_spec(), configured(), _hook_reason(), _read_stream() (+5 more)

### Community 56 - "Community 56"
Cohesion: 0.09
Nodes (21): review_screenshots(), show(), test_inline_limits_and_formula_source_copy(), test_math_and_code_themes_and_horizontal_overflow_stay_local(), test_native_math_layout_highlighting_and_no_remote_dependencies(), test_reported_math_is_set_aligned_and_ruled(), test_streamed_code_recolours_without_losing_wrap_focus_or_copy(), test_history_hides_thoughts_while_preserving_answers_tool_titles_source_and_output() (+13 more)

### Community 57 - "Community 57"
Cohesion: 0.11
Nodes (34): { app, BrowserWindow, Menu, dialog, ipcMain, shell, nativeImage, nativeTheme, screen }, assertTrusted(), buildMenu(), callService(), checkUpdates(), createWindow(), DOCK_ICON, findFreehand() (+26 more)

### Community 58 - "Community 58"
Cohesion: 0.06
Nodes (36): author, dependencies, electron-updater@^6.6.2, semver@^7.8.6, description, devDependencies, electron@^45.0.0, electron-builder@^26.0.0 (+28 more)

### Community 59 - "Community 59"
Cohesion: 0.07
Nodes (34): evaluate_pr(), github_api(), has_visual_evidence(), is_core_file(), is_visual_file(), list_paginated(), main(), render_comment() (+26 more)

### Community 60 - "Community 60"
Cohesion: 0.08
Nodes (21): queue_text(), queued_session(), say(), test_composer_sends_explicit_intent_and_keeps_old_backend_steering(), test_delivery_does_not_remove_identical_deferred_followup_or_resurrect_it(), test_enter_steers_and_modified_enter_queues_without_breaking_ime_or_newlines(), test_failed_send_restores_attachments_before_newer_draft_even_after_reload(), test_first_connection_recovers_an_expired_replay_without_reconnecting() (+13 more)

### Community 61 - "Community 61"
Cohesion: 0.06
Nodes (6): cells(), _clip_fragments(), pad(), picker_body(), redraw_questions(), wrap()

### Community 62 - "Community 62"
Cohesion: 0.06
Nodes (9): budget(), duration(), context_share(), close(), key_text(), plain_line(), plan_text(), shimmer() (+1 more)

### Community 63 - "Community 63"
Cohesion: 0.11
Nodes (34): authURL(), baseName(), bindReplyImages(), closeDrawer(), copyAttachments(), downloadFile(), drawFilePreview(), drawSideButtons() (+26 more)

### Community 64 - "Community 64"
Cohesion: 0.11
Nodes (26): key(), terminal_requests(), test_daily_round_trip_preserves_each_draft_and_attachment(), switch(), test_external_dialog_close_settles_and_does_not_close_a_replacement(), test_hidden_sidebar_is_not_keyboard_reachable_and_escape_closes_the_top_layer(), test_hiding_a_loading_terminal_keeps_it_hidden_and_preserves_focus(), test_late_send_acknowledgement_cannot_restore_an_already_finished_spinner() (+18 more)

### Community 65 - "Community 65"
Cohesion: 0.09
Nodes (23): respond(), respond(), _Server, _sse(), agent_for(), context(), test_another_tool_resets_the_empty_reply_count(), test_empty_reply_after_a_tool_retries_the_same_context_and_keeps_usage() (+15 more)

### Community 66 - "Community 66"
Cohesion: 0.07
Nodes (16): right_click(), test_a_local_server_and_a_custom_endpoint_are_really_connected(), test_a_message_without_a_model_opens_the_way_to_connect_one_and_stays(), test_a_project_shows_a_closed_folder_when_folded_and_an_open_one_when_open(), test_a_right_click_on_a_session_or_a_project_opens_its_menu(), test_a_runs_dots_line_up_with_the_text_and_its_thread_runs_through_their_centres_between_them(), test_folded_conversations_show_working_then_unread_until_reviewed(), test_one_click_on_a_turns_line_shows_its_commands() (+8 more)

### Community 67 - "Community 67"
Cohesion: 0.08
Nodes (26): args, result, { spawnSync }, assets(), crypto, { execFileSync }, fs, hashFile() (+18 more)

### Community 68 - "Community 68"
Cohesion: 0.14
Nodes (17): branch_name(), create_pr(), default_branch(), forget_pull_request(), main_worktree(), merge_back(), new_worktree(), pull_request() (+9 more)

### Community 69 - "Community 69"
Cohesion: 0.10
Nodes (16): _anthropic_id(), _anthropic_parts(), _chat_effort(), _chat_mark_anthropic_cache(), _chat_sends_reasoning(), _chat_target(), chat_to_responses(), convert() (+8 more)

### Community 70 - "Community 70"
Cohesion: 0.12
Nodes (21): git(), objects_in(), test_a_diff_names_a_file_with_chinese_in_its_name_as_it_is(), test_a_file_the_person_already_put_back_is_left_alone(), test_a_nested_repository_with_no_commit_yet_is_left_out_and_undo_stays_on(), test_a_session_from_before_the_shared_store_keeps_its_own(), test_an_interrupted_index_write_keeps_the_previous_checkpoints(), test_files_whose_lines_cannot_be_merged_are_conflicts() (+13 more)

### Community 71 - "Community 71"
Cohesion: 0.15
Nodes (26): click(), hold_requests(), test_search_results_refresh_cannot_swallow_a_click_in_progress(), test_settings_failed_load_retries_in_place(), test_settings_responds_immediately_and_can_cancel_a_slow_open(), click_at(), pointer(), preview() (+18 more)

### Community 72 - "Community 72"
Cohesion: 0.13
Nodes (32): attach(), attachStored(), bringDraft(), draftKey(), drawSendButton(), drawThumbs(), ensureSession(), fileSize() (+24 more)

### Community 73 - "Community 73"
Cohesion: 0.15
Nodes (24): draw(), draw_long_reply(), history(), hover(), long_session(), test_find_fetches_old_work_and_stale_pages_cannot_overwrite_a_session(), test_find_reveals_matches_inside_both_scroll_areas(), test_find_searches_the_conversation_that_replaced_the_one_on_screen() (+16 more)

### Community 74 - "Community 74"
Cohesion: 0.12
Nodes (20): ask(), head(), _columns(), confirm(), hold_screen(), _modal(), _rows(), run_question() (+12 more)

### Community 75 - "Community 75"
Cohesion: 0.11
Nodes (11): main(), fetch(), main(), main(), build_id(), _call(), ensure(), ping() (+3 more)

### Community 76 - "Community 76"
Cohesion: 0.14
Nodes (18): run_headless(), test_active_window_reaches_the_model_and_survives_resume(), test_auto_uses_the_active_window_instead_of_an_unrelated_catalog_default(), test_copilot_can_report_a_larger_window_on_a_later_turn(), test_copilot_status_includes_new_tool_output_without_billing_it(), add(), picture(), sent_images() (+10 more)

### Community 77 - "Community 77"
Cohesion: 0.12
Nodes (18): discovery_error(), models(), build(), build_efforts(), bundled(), bundled_efforts(), capabilities(), clean() (+10 more)

### Community 78 - "Community 78"
Cohesion: 0.08
Nodes (4): Anthropic, clean(), claude_name(), takes_system()

### Community 79 - "Community 79"
Cohesion: 0.12
Nodes (6): Responses, send_steer(), steer(), _text(), _TrackedNetStream, _wsclient()

### Community 80 - "Community 80"
Cohesion: 0.16
Nodes (22): post(), test_invalid_profiles_do_not_modify_config_or_credentials(), test_key_failure_prevents_config_mutation_and_config_failure_is_explicit(), test_invalid_tiers_fail_before_saving(), test_tier_model_overrides_restore_connection_default(), activate(), choose(), picker() (+14 more)

### Community 81 - "Community 81"
Cohesion: 0.10
Nodes (19): drop(), test_a_draft_saved_in_another_tab_leaves_this_ones_attachments(), test_browser_office_document_stays_visible_as_failed_and_blocks_send(), test_cards_and_brand_copy_survive_reload_and_fit_small_windows(), test_document_only_send_does_not_run_a_slash_command(), test_failed_attachment_blocks_click_enter_and_queue_without_losing_draft(), test_failed_send_restores_the_card_and_draft(), test_office_documents_send_local_references_not_text() (+11 more)

### Community 82 - "Community 82"
Cohesion: 0.12
Nodes (21): chart_png(), office_examples(), review(), right_click(), shot(), test_file_matrix_previews_menus_downloads_copy_and_finder(), test_html_source_refresh_tabs_browser_actions_and_mobile(), write_examples() (+13 more)

### Community 83 - "Community 83"
Cohesion: 0.12
Nodes (19): runner(), script(), test_a_transient_image_service_failure_keeps_the_normal_stream_retry_budget(), test_cancel_interrupts_the_network_wait(), test_cancellation_takes_precedence_over_a_concurrent_stream_failure(), test_certificate_errors_are_terminal(), test_explicit_wait_cap_overrides_network_recovery(), test_failure_after_http_headers_uses_stream_retries() (+11 more)

### Community 84 - "Community 84"
Cohesion: 0.14
Nodes (14): check_within(), _is_link(), make_parents(), OutsideRoot, remove(), write_bytes(), crashable_server(), _parse_pid_count() (+6 more)

### Community 85 - "Community 85"
Cohesion: 0.16
Nodes (27): branchMenu(), choose(), chooseWorktree(), closeTerminal(), commitMessage(), describe(), draw(), drawAll() (+19 more)

### Community 86 - "Community 86"
Cohesion: 0.08
Nodes (20): fs, install(), installed, path, types, createNotices(), path, assert (+12 more)

### Community 87 - "Community 87"
Cohesion: 0.13
Nodes (19): client(), launches(), test_a_users_own_site_on_a_code_host_keeps_its_own_icon(), test_bare_url_detection_leaves_code_and_non_web_text_alone(), test_bare_urls_do_not_swallow_adjacent_inline_markup_or_nest_links(), test_bare_urls_in_chinese_prose_and_wrappers(), test_bare_urls_preserve_destinations_without_eating_prose(), test_code_hosts_get_their_own_mark_in_the_links_colour_and_no_request() (+11 more)

### Community 88 - "Community 88"
Cohesion: 0.07
Nodes (27): ANTHROPIC_API_KEY, DEEPSEEK_API_KEY, GEMINI_API_KEY, OPENAI_API_KEY, OPENROUTER_API_KEY, TARGET_ENV, env, service (+19 more)

### Community 89 - "Community 89"
Cohesion: 0.10
Nodes (7): Chat, check_json_reply(), iter_sse(), _merge_stream_list(), read_stream(), StreamFailure, StreamInterrupted

### Community 90 - "Community 90"
Cohesion: 0.10
Nodes (16): appearance(), applyAppearance(), chord(), editor(), feedback(), files(), git(), modelRing() (+8 more)

### Community 91 - "Community 91"
Cohesion: 0.24
Nodes (22): transcript(), body(), edit_command(), journal(), messages(), parts(), test_422_content_schema_rejection_reverts_only_a_pending_edit(), test_422_missing_tool_call_id_restores_last_accepted_transcript() (+14 more)

### Community 92 - "Community 92"
Cohesion: 0.16
Nodes (6): _json(), _lines(), mark_cache_points(), Reader, _sha(), Trace

### Community 93 - "Community 93"
Cohesion: 0.10
Nodes (11): completions(), test_converted_windows_images_still_get_attachment_validation(), test_file_index_in_a_repository_lists_tracked_and_untracked_but_not_ignored(), test_literal_image_paths_take_priority_over_shell_unescaping(), test_non_windows_rooted_paths_do_not_run_wslpath(), test_posix_image_paths_still_resolve_in_both_entry_points(), test_unavailable_windows_images_do_not_crash_or_use_a_corrupted_path(), test_windows_image_paths_are_converted_without_losing_separators() (+3 more)

### Community 94 - "Community 94"
Cohesion: 0.10
Nodes (8): bash_parts(), command_kind(), Commands, gutter(), band_(), _shaded(), summary_text(), tail_lines()

### Community 95 - "Community 95"
Cohesion: 0.09
Nodes (9): stop(), test_a_background_server_is_started_reused_and_replaced_by_a_newer_build(), test_a_refused_shutdown_never_starts_a_second_server(), test_ping_treats_an_incomplete_response_as_unavailable(), document(), fetch(), test_assets_are_relative_bounded_and_do_not_serve_other_files(), test_html_gets_an_isolated_origin_but_source_and_download_stay_data() (+1 more)

### Community 97 - "Community 97"
Cohesion: 0.18
Nodes (15): all_records(), filters(), git_root(), git_status(), read(), inside(), inventory(), locked() (+7 more)

### Community 98 - "Community 98"
Cohesion: 0.12
Nodes (15): configure(), test_a_prompt_another_process_took_first_is_reported_as_not_sent(), test_cancel_model_wait_and_stream_then_continue(), test_cancel_running_command_and_continue(), test_cancel_while_waiting_for_model_response(), wait(), test_eof_during_a_command_stops_it(), test_image_and_embedded_context_survive_reload() (+7 more)

### Community 99 - "Community 99"
Cohesion: 0.12
Nodes (16): Creds, fake_google(), google_home(), login(), new_config(), run_with_tokens(), sign_in(), test_a_token_is_read_once_and_refreshed_when_it_has_expired_or_was_refused() (+8 more)

### Community 100 - "Community 100"
Cohesion: 0.17
Nodes (16): advisories(), installed(), main(), problems(), advisory(), glob_report(), lock(), report() (+8 more)

### Community 101 - "Community 101"
Cohesion: 0.14
Nodes (16): test_anthropic_dependency_preserves_the_supported_api_key_contract(), job(), test_desktop_build_node_requirement_matches_the_toolchain_and_docs(), test_desktop_checks_use_persisted_channel_and_rosetta_architecture(), test_desktop_main_ipc_handlers_validate_trusted_sender(), test_desktop_package_and_lockfile_versions_match_the_cli(), test_desktop_publishing_joins_all_platforms_and_never_lets_builders_upload(), test_linux_desktop_release_builds_and_collects_rpm_alongside_existing_formats() (+8 more)

### Community 103 - "Community 103"
Cohesion: 0.19
Nodes (24): chooseConnectionModel(), chooseModel(), chooseNext(), drawModel(), effortChange(), effortName(), effortNow(), effortsFor() (+16 more)

### Community 104 - "Community 104"
Cohesion: 0.11
Nodes (10): fake_process(), test_adapter_cancellation_kills_child(), test_adapter_protocol_reuses_process_and_scrubs_byok_environment(), test_adapter_timeout_cancels_child_and_does_not_log_stderr(), test_authentication_change_restarts_existing_sdk_process(), test_failed_login_does_not_change_default(), test_idle_adapter_releases_native_runtime_memory(), test_large_transcript_write_is_cancellable() (+2 more)

### Community 105 - "Community 105"
Cohesion: 0.17
Nodes (18): git(), hostile(), marker_script(), pushable(), repo(), test_gc_does_not_follow_a_link_out_of_the_home(), test_helper_command_does_not_import_a_project_module_of_the_same_name(), test_plain_git_would_have_run_them() (+10 more)

### Community 106 - "Community 106"
Cohesion: 0.24
Nodes (21): assert_fitted(), attach_images(), attach_in_order(), mouse(), picture_rect(), shown_picture(), swipe(), test_broken_image_preview_can_be_closed() (+13 more)

### Community 107 - "Community 107"
Cohesion: 0.16
Nodes (18): model_label(), run(), screen(), test_colours_and_attributes_are_kept_per_cell(), test_diff_lines_carry_their_numbers_and_file_for_a_review_comment_and_are_coloured(), test_full_screen_programs_get_their_alternate_screen_and_scroll_region_back(), test_lines_scrolled_off_stay_in_the_scrollback_and_resizing_keeps_the_last_lines(), test_the_composer_names_a_model_as_people_say_it() (+10 more)

### Community 108 - "Community 108"
Cohesion: 0.11
Nodes (10): diff_fixture(), test_diff_split_wrap_folds_current_file_and_live_refresh_position(), test_interface_visual_fixtures(), test_late_overview_refresh_does_not_replace_a_turn_diff(), test_local_link_type_icons_are_escaped_local_svg(), test_palette_keyboard_groups_search_race_and_no_model_command(), test_quick_command_refreshes_changes_once(), test_streamed_text_blocks_share_markdown_fences() (+2 more)

### Community 109 - "Community 109"
Cohesion: 0.19
Nodes (15): calls_and_results(), context_tokens(), estimate(), chars(), fingerprint(), prepare(), prompt(), serialize() (+7 more)

### Community 110 - "Community 110"
Cohesion: 0.12
Nodes (9): anthropic_client(), Copilot, _hook_httpx_sockets(), connect_tcp(), HTTPStatusError, _post(), response_timeout(), _retry_after() (+1 more)

### Community 111 - "Community 111"
Cohesion: 0.17
Nodes (12): expected_prompt(), agent(), Clock, fake(), test_elapsed_time_counts_tool_work_but_never_interrupts_it(), test_opt_in_prompt_and_reminder_reach_all_providers_without_extra_calls(), test_prompt_reloads_do_not_duplicate_and_disabling_restores_original(), test_reminders_wait_for_silence_rearm_and_stop_after_three() (+4 more)

### Community 112 - "Community 112"
Cohesion: 0.17
Nodes (13): test_urls_built_with_an_asset_ticket_stay_good_while_the_page_is_open(), test_web_e2e_a_command_stopped_by_the_person_reads_stopped_not_failed(), test_web_e2e_a_failed_turn_is_tried_again_with_the_same_message(), test_web_e2e_amazon_bedrock_is_added_in_the_region_named(), test_web_e2e_azure_openai_is_added_with_its_resource_and_deployment(), test_web_e2e_settings_inline_key_and_a_command_that_runs_without_a_question(), test_web_e2e_state_machine_fuzz_invariants(), test_web_e2e_stress_session_scroll_ime_and_responsive_layout() (+5 more)

### Community 113 - "Community 113"
Cohesion: 0.13
Nodes (12): SnapshotError, check(), test_an_unreadable_checkpoint_is_explained_not_dumped(), broken(), _setup(), test_index_lock_is_not_removed_when_flock_is_not_held(), test_repeated_timeouts_disable_snapshots_permanently(), test_stale_index_lock_is_cleaned_before_checkpoint() (+4 more)

### Community 114 - "Community 114"
Cohesion: 0.26
Nodes (16): conversation(), finish(), message(), preview(), test_a_conflict_stops_the_rewind_until_forced_and_the_change_can_be_put_back(), test_preview_conflict_still_allows_conversation_only(), test_preview_lists_owned_files_and_counts_without_changing_anything(), test_preview_reports_missing_unfinished_and_busy_checkpoints() (+8 more)

### Community 115 - "Community 115"
Cohesion: 0.22
Nodes (17): add_worktree(), endpoint(), test_a_git_pointer_without_registration_is_not_a_worktree(), test_current_workdir_not_server_launch_directory_owns_worktrees(), test_git_failure_keeps_local_previews_and_refuses_external_files(), test_incomplete_or_inactive_worktree_listings_do_not_grant_access(), test_new_worktrees_are_discovered_without_restarting_the_session(), test_pdf_and_html_previews_use_the_worktree_boundary() (+9 more)

### Community 116 - "Community 116"
Cohesion: 0.17
Nodes (13): freeze(), _complete_png(), image_mime(), local_data(), _looks_complete(), outgoing(), expand(), _read() (+5 more)

### Community 117 - "Community 117"
Cohesion: 0.14
Nodes (14): test_auto_keeps_explicit_limit_and_other_providers_keep_the_catalog(), test_chatgpt_cli_bounds_signin_and_model_requests(), record(), moving(), session(), test_a_menu_grows_from_its_control_and_a_dialog_comes_forward(), test_a_reply_flows_in_at_a_pace_a_person_can_read(), test_archiving_and_deleting_can_be_undone_from_the_toast() (+6 more)

### Community 119 - "Community 119"
Cohesion: 0.18
Nodes (16): createUpdates(), check(), install(), manual(), updater(), installerNames(), installerURL(), latestRelease() (+8 more)

### Community 120 - "Community 120"
Cohesion: 0.11
Nodes (19): uses, jobs, checks, pypi, name, on, push, permissions (+11 more)

### Community 121 - "Community 121"
Cohesion: 0.15
Nodes (11): http_server(), remote(), test_cancel_stops_a_blocked_http_request_before_returning(), call_tool(), test_connection_errors_do_not_echo_host_secrets(), test_failed_broker_setup_releases_lease_and_private_socket(), test_invalid_configs_are_rejected_without_echoing_values(), test_missing_binding_fails_closed_and_can_be_reconnected() (+3 more)

### Community 122 - "Community 122"
Cohesion: 0.10
Nodes (10): test_web_device_login_exposes_only_verification_fields(), client(), client(), test_retry_settings_validate_and_apply_to_new_sessions_only(), Client, client(), test_two_servers_keep_their_tokens_separate(), test_the_page_may_load_site_icons_and_nothing_else_remote() (+2 more)

### Community 123 - "Community 123"
Cohesion: 0.18
Nodes (15): math_of(), test_a_bar_in_table_math_is_not_a_column_edge_and_a_norm_stays_a_norm(), test_a_numbered_environment_needs_no_dollars_but_only_on_its_own_lines(), test_a_short_formula_needs_no_operator_to_be_math(), test_array_rules_follow_the_column_spec_and_hline(), test_common_tex_is_set_rather_than_left_as_source(), test_display_math_in_a_list_item_and_before_punctuation(), test_dollars_that_are_not_math_stay_as_written() (+7 more)

### Community 124 - "Community 124"
Cohesion: 0.20
Nodes (5): TerminalTheme, Output, test_late_capability_reply_does_not_override_explicit_theme(), test_negotiation_and_cleanup_restore_the_original_mode(), test_plain_text_output_and_non_vt_input_do_not_send_terminal_queries()

### Community 125 - "Community 125"
Cohesion: 0.20
Nodes (9): available(), command_dirs(), expand(), expand_inline(), _first_line(), inline_names(), prose(), _with_skills() (+1 more)

### Community 127 - "Community 127"
Cohesion: 0.18
Nodes (7): test_browser_connects(), notice(), CDPPage, chrome_page(), page(), test_the_sidebar_lists_every_project_and_session_and_search_finds_projects(), test_web_e2e_typing_with_nothing_focused_writes_in_the_input()

### Community 128 - "Community 128"
Cohesion: 0.22
Nodes (10): base_model(), cached_pricing(), claude_code(), codex(), collect(), estimate(), freehand(), _lines() (+2 more)

### Community 129 - "Community 129"
Cohesion: 0.11
Nodes (10): assert, { chime, CHIMES, DEFAULT_CHIME }, fakeContext(), ctx, path, unknown, assert, cases (+2 more)

### Community 130 - "Community 130"
Cohesion: 0.22
Nodes (3): clean(), context(), Suggestions

### Community 131 - "Community 131"
Cohesion: 0.21
Nodes (18): addProject, askText(), cancelling(), closeMenus(), composing(), copyPicture(), dismissOnOutside(), growFrom() (+10 more)

### Community 132 - "Community 132"
Cohesion: 0.11
Nodes (13): assert, context, { EventEmitter }, FakeWindow, file, files, fs, handlers (+5 more)

### Community 133 - "Community 133"
Cohesion: 0.13
Nodes (12): assert, check(), deferred(), { EventEmitter }, fs, harness(), h, path (+4 more)

### Community 134 - "Community 134"
Cohesion: 0.23
Nodes (14): pause(), setup(), test_accepted_suggestion_does_not_return_after_a_turn_or_session_change_or_attachment(), test_accepted_suggestion_returns_when_draft_is_cleared_without_another_request(), test_attachments_cancel_and_stale_sse_results_are_ignored_and_render_as_text(), test_clicking_suggestion_area_only_focuses_editor_on_desktop_and_mobile(), test_current_scope_default_scope_and_mobile_layout_for_next_question(), test_description_drives_live_status_without_reasoning_and_stops_cleanly() (+6 more)

### Community 136 - "Community 136"
Cohesion: 0.12
Nodes (17): build, appId, extraResources, files, linux, mac, publish, category (+9 more)

### Community 137 - "Community 137"
Cohesion: 0.12
Nodes (15): assert, builderRequire, child, config, { createRequire }, desktopRequire, { FileMatcher }, files (+7 more)

### Community 138 - "Community 138"
Cohesion: 0.19
Nodes (10): create(), finished(), test_api_generates_only_after_completed_turn_and_never_changes_agent_context_or_accounting(), test_empty_or_malformed_suggestions_are_not_displayed(), test_enabled_setting_alone_never_starts_a_request_and_stale_events_are_suppressed(), test_failure_is_silent_and_does_not_retry_even_if_model_settings_allow_retries(), test_one_tool_free_request_uses_public_text_and_never_executes_tools(), test_reopened_controller_preserves_completed_turn_and_cached_prediction() (+2 more)

### Community 139 - "Community 139"
Cohesion: 0.13
Nodes (5): ask_background(), background_theme(), rich_theme(), syntax_theme(), _with_spectrum()

### Community 140 - "Community 140"
Cohesion: 0.27
Nodes (6): commit_all(), endpoint(), require(), save_scripts(), validate_advanced(), Workbench

### Community 142 - "Community 142"
Cohesion: 0.12
Nodes (14): app, assert, badges, context, cursor, { EventEmitter }, fs, listeners (+6 more)

### Community 143 - "Community 143"
Cohesion: 0.17
Nodes (6): _counts(), ignores_case(), _literal(), SnapshotTimeout, store_for(), test_ignores_case_matches_the_file_system()

### Community 144 - "Community 144"
Cohesion: 0.13
Nodes (14): description, label, placeholder, render, value, body, attributes, id (+6 more)

### Community 145 - "Community 145"
Cohesion: 0.19
Nodes (7): command(), configure(), model_service(), test_api_and_cli_use_settings_safe_errors(), test_cli_times_out_without_retrying_a_silent_service(), test_missing_anthropic_key_keeps_freehands_own_guidance(), test_untrusted_exception_text_never_reaches_a_picker()

### Community 146 - "Community 146"
Cohesion: 0.13
Nodes (10): colors, exts, mod, page, palette, rows, src, style (+2 more)

### Community 147 - "Community 147"
Cohesion: 0.14
Nodes (13): assert, assertTrusted(), context, fs, handlers, listeners, main, path (+5 more)

### Community 148 - "Community 148"
Cohesion: 0.14
Nodes (13): description, label, options, value, body, attributes, id, type (+5 more)

### Community 149 - "Community 149"
Cohesion: 0.14
Nodes (12): concurrency, cancel-in-progress, group, jobs, quality, name, permissions, contents (+4 more)

### Community 151 - "Community 151"
Cohesion: 0.32
Nodes (12): conversationTimeline(), cancelJump(), draw(), hide(), jump(), layout(), leave(), marker() (+4 more)

### Community 152 - "Community 152"
Cohesion: 0.21
Nodes (3): Peer, peers(), make()

### Community 153 - "Community 153"
Cohesion: 0.20
Nodes (8): login(), new_config(), no_azure_keys(), test_azure_openai_gets_the_key_as_a_bearer_token_over_http_and_the_deployment_name(), test_claude_in_foundry_offers_a_deployment_named_for_the_model(), test_login_azure_names_the_resource_and_the_deployment_the_model_is_called_by(), test_no_key_is_saved_without_a_resource_name_that_stays_on_azures_host(), test_the_page_asks_for_the_resource_and_the_deployment_and_refuses_an_address_left_open()

### Community 154 - "Community 154"
Cohesion: 0.22
Nodes (10): _client(), _listed(), Stalls, test_a_reply_stopped_midway_is_kept_for_the_model_and_the_history(), test_a_service_that_needs_no_key_is_not_said_to_be_signed_out_and_models_are_listed_before_a_session(), test_a_turn_another_process_runs_is_followed_and_a_message_sent_meanwhile_is_refused(), slow(), test_images_of_a_message_come_back_with_a_rewind_and_are_sent_again() (+2 more)

### Community 155 - "Community 155"
Cohesion: 0.15
Nodes (12): description, label, value, body, attributes, id, type, validations (+4 more)

### Community 156 - "Community 156"
Cohesion: 0.17
Nodes (13): if, name, needs, runs-on, strategy, timeout-minutes, strategy, browser (+5 more)

### Community 157 - "Community 157"
Cohesion: 0.21
Nodes (11): app, assert, browser(), answer(), greet(), open(), request(), cases (+3 more)

### Community 158 - "Community 158"
Cohesion: 0.18
Nodes (3): _abort_socket(), _abortable_opener(), _SocketTracker

### Community 159 - "Community 159"
Cohesion: 0.15
Nodes (8): test_cli_login_asks_before_any_device_code_is_issued(), test_copilot_connections_reject_other_routes(), test_organization_controls_fail_closed(), test_policy_change_during_inference_does_not_release_tool_calls(), test_sdk_device_login_never_makes_other_decisions(), test_sdk_session_is_disposable_one_turn_and_declaration_only(), test_service_errors_are_sanitized(), test_unusable_sdk_window_is_not_a_measurement()

### Community 160 - "Community 160"
Cohesion: 0.21
Nodes (7): catalog_entry(), test_bundle_lookup_returns_independent_values_and_missing_snapshot_is_optional(), test_catalog_conflicts_are_conservative_deterministic_and_exact_ids_win(), test_generator_is_reproducible_offline_and_does_not_replace_snapshot_with_empty_catalog(), test_invalid_limits_are_not_suggested(), test_malformed_catalog_fields_and_private_fields_do_not_escape(), test_sync_uses_same_capabilities_and_keeps_price_support()

### Community 162 - "Community 162"
Cohesion: 0.26
Nodes (9): journal(), said_by_the_person(), saved(), test_a_message_run_without_the_interface_is_tidied_once_under_the_lock(), test_a_turn_stopped_before_it_began_keeps_what_another_window_did(), test_a_turn_stopped_in_the_browser_cannot_replace_one_started_in_another_window(), test_only_one_of_two_windows_gets_to_run_a_turn_at_a_time(), test_output_is_not_shared_into_a_turn_another_window_is_running() (+1 more)

### Community 163 - "Community 163"
Cohesion: 0.22
Nodes (7): reply_images(), stream(), test_failed_image_fallback_stays_stable_during_streaming(), test_image_already_shown_at_block_end_does_not_revert_when_text_resumes(), test_multiple_and_repeated_images_keep_their_own_nodes(), test_pending_image_request_survives_more_streamed_text(), test_reply_image_loads_before_stream_ends_and_keeps_its_node()

### Community 164 - "Community 164"
Cohesion: 0.30
Nodes (12): steps, steps, steps, steps, steps, steps, id, if (+4 more)

### Community 165 - "Community 165"
Cohesion: 0.17
Nodes (12): default, description, type, default, description, options, type, allow_unsigned (+4 more)

### Community 166 - "Community 166"
Cohesion: 0.24
Nodes (9): device_login(), advance(), begin(), cancel(), internal(), step(), test_sdk_device_login_names_an_expired_code_without_repeating_the_runtime(), test_sdk_device_login_stores_the_sign_in_only_after_consent() (+1 more)

### Community 167 - "Community 167"
Cohesion: 0.18
Nodes (3): screenshot(), sent_image(), test_browser_large_image()

### Community 168 - "Community 168"
Cohesion: 0.20
Nodes (6): codex(), test_an_expired_codex_sign_in_asks_for_a_login(), test_chatgpt_limits_come_from_the_codex_app_server(), test_install_runs_the_fixed_npm_command_only_when_confirmed(), test_limits_lists_only_services_in_use_that_can_report(), test_without_codex_the_row_says_how_to_get_it()

### Community 169 - "Community 169"
Cohesion: 0.35
Nodes (10): checked(), no_question(), older_service(), settings(), test_chinese_label_and_mobile_layout(), test_desktop_restart_is_explicit_and_failure_stays_visible_above_settings(), test_failed_save_leaves_the_switch_as_it_was(), test_old_service_explains_restart_instead_of_showing_an_unsupported_switch() (+2 more)

### Community 170 - "Community 170"
Cohesion: 0.18
Nodes (11): with, cache, cache-dependency-path, chrome-version, fetch-depth, if-no-files-found, install-dependencies, name (+3 more)

### Community 171 - "Community 171"
Cohesion: 0.25
Nodes (4): banner(), mark(), slogan(), spectrum()

### Community 172 - "Community 172"
Cohesion: 0.36
Nodes (11): run(), abort(), create(), delete(), finish(), import_history(), invoke(), models() (+3 more)

### Community 173 - "Community 173"
Cohesion: 0.38
Nodes (8): begin(), show(), test_diagnostics_are_visible_escaped_and_countdown_does_not_duplicate(), test_final_errors_clear_retry_and_keep_provider_guidance(), test_network_status_restores_from_hello_and_is_translated(), test_retry_removes_all_failed_blocks_and_preserves_completed_tools(), test_terminal_failure_discards_unaccepted_streamed_blocks(), test_transport_fallback_is_visible_and_clears_failed_output()

### Community 174 - "Community 174"
Cohesion: 0.27
Nodes (4): connect(), patch(), read(), size()

### Community 175 - "Community 175"
Cohesion: 0.22
Nodes (3): content(), image(), part()

### Community 176 - "Community 176"
Cohesion: 0.22
Nodes (4): index(), test_a_model_name_gets_the_icon_of_its_family_or_maker(), test_every_service_offered_has_a_bundled_brand(), test_the_bundled_icons_are_served_to_the_page_without_the_network()

### Community 177 - "Community 177"
Cohesion: 0.29
Nodes (7): create(), test_automatic_title_call_does_not_inherit_progress_instructions(), test_busy_session_defers_prompt_change_until_the_turn_ends(), test_current_session_can_enable_disable_and_resume_without_rewriting_prompt_file(), test_default_is_on_and_new_sessions_inherit_the_explicit_choice(), test_headless_and_older_sessions_stay_off(), test_settings_reject_non_booleans()

### Community 178 - "Community 178"
Cohesion: 0.44
Nodes (8): ack(), allowed(), fs, object(), path, read(), save(), write()

### Community 180 - "Community 180"
Cohesion: 0.31
Nodes (4): lines(), test_a_chinese_paragraph_fills_every_line_but_its_last(), test_english_still_wraps_at_spaces(), test_no_line_starts_with_closing_punctuation_or_ends_with_opening()

### Community 181 - "Community 181"
Cohesion: 0.28
Nodes (6): servers(), validate(), cmd_mcp(), describe(), note(), servers()

### Community 182 - "Community 182"
Cohesion: 0.28
Nodes (5): colors(), svg(), test_desktop_packages_use_the_current_icons(), test_readme_references_both_updated_headers_with_a_shared_cache_version(), test_signature_and_original_spectrum_match_in_both_themes_and_readme()

### Community 183 - "Community 183"
Cohesion: 0.42
Nodes (6): in_view(), open_picker(), search(), test_all_branches_can_be_searched_and_main_selected(), test_branch_picker_dismissal_search_reset_and_small_viewports(), test_only_current_branch_still_offers_actions_and_localized_search()

### Community 184 - "Community 184"
Cohesion: 0.25
Nodes (7): concurrency, cancel-in-progress, group, name, permissions, contents, permissions

### Community 185 - "Community 185"
Cohesion: 0.25
Nodes (8): uses, jobs, checks, publish, if, needs, runs-on, timeout-minutes

### Community 186 - "Community 186"
Cohesion: 0.25
Nodes (8): APPLE_API_ISSUER, APPLE_API_KEY_CONTENT, APPLE_API_KEY_ID, CSC_KEY_PASSWORD, CSC_LINK, GH_TOKEN, RELEASE_COMMIT, env

### Community 187 - "Community 187"
Cohesion: 0.25
Nodes (8): package, os, needs, runs-on, strategy, timeout-minutes, fail-fast, matrix

### Community 188 - "Community 188"
Cohesion: 0.25
Nodes (8): with, cache, cache-dependency-path, name, node-version, path, pattern, persist-credentials

### Community 189 - "Community 189"
Cohesion: 0.29
Nodes (3): _Callback, do_GET(), _page()

### Community 190 - "Community 190"
Cohesion: 0.32
Nodes (6): api(), do_GET(), do_POST(), reply(), do_POST(), do_POST()

### Community 191 - "Community 191"
Cohesion: 0.50
Nodes (5): saved_session(), test_context_only_first_message_has_no_title(), test_edge_case_title_keeps_other_projects_listed_and_forks_without_changing_history(), test_non_string_text_parts_are_ignored(), test_readable_first_message_titles_are_unchanged()

### Community 192 - "Community 192"
Cohesion: 0.29
Nodes (6): interval, updates, directory, package-ecosystem, schedule, version

### Community 193 - "Community 193"
Cohesion: 0.29
Nodes (7): scope, full, name, outputs, runs-on, steps, timeout-minutes

### Community 194 - "Community 194"
Cohesion: 0.43
Nodes (7): steps, steps, if, name, run, uses, working-directory

### Community 195 - "Community 195"
Cohesion: 0.33
Nodes (3): token_operator(), apply(), begin()

### Community 198 - "Community 198"
Cohesion: 0.48
Nodes (5): show(), test_a_long_title_is_cut_short_and_the_card_stays_inside_the_window(), test_the_cards_never_scroll_sideways(), test_the_window_hears_whether_cards_are_there_and_where_the_pointer_is(), test_three_cards_at_most_and_clearing_removes_them()

### Community 199 - "Community 199"
Cohesion: 0.40
Nodes (4): chime(), CHIMES, strike(), VOICES

### Community 202 - "Community 202"
Cohesion: 0.33
Nodes (5): blank_issues_enabled, contact_links, about, name, url

### Community 203 - "Community 203"
Cohesion: 0.33
Nodes (6): if, name, needs, runs-on, timeout-minutes, core

### Community 204 - "Community 204"
Cohesion: 0.33
Nodes (6): result, if, name, needs, runs-on, timeout-minutes

### Community 205 - "Community 205"
Cohesion: 0.33
Nodes (6): runtime-python39, if, needs, runs-on, steps, timeout-minutes

### Community 207 - "Community 207"
Cohesion: 0.40
Nodes (3): editor_command(), edit(), run()

### Community 209 - "Community 209"
Cohesion: 0.60
Nodes (5): drawMark(), finish(), flightPlan(), frame(), ink()

### Community 210 - "Community 210"
Cohesion: 0.53
Nodes (4): assert_sign_in_survived(), test_freehand_models_does_not_sign_the_person_out_on_a_slow_token_endpoint(), test_new_session_picker_does_not_sign_the_person_out_on_a_slow_token_endpoint(), test_settings_check_does_not_sign_the_person_out_on_a_slow_token_endpoint()

### Community 211 - "Community 211"
Cohesion: 0.40
Nodes (5): if, needs, runs-on, timeout-minutes, desktop-dependencies

### Community 212 - "Community 212"
Cohesion: 0.40
Nodes (5): CHROME_BINARY, CI_NEEDS, FREEHAND_UI_ARTIFACTS, FREEHAND_UI_SCREENSHOTS, env

### Community 213 - "Community 213"
Cohesion: 0.40
Nodes (5): if, needs, runs-on, timeout-minutes, install-script

### Community 214 - "Community 214"
Cohesion: 0.40
Nodes (5): on, pull_request, push, workflow_call, branches

### Community 217 - "Community 217"
Cohesion: 0.60
Nodes (3): lettering(), logo(), wiper()

### Community 218 - "Community 218"
Cohesion: 0.50
Nodes (3): git(), in_related_worktree(), identity()

### Community 221 - "Community 221"
Cohesion: 0.67
Nodes (4): MAC_SIGNED, RELEASE_CHANNEL, env, env

### Community 222 - "Community 222"
Cohesion: 0.50
Nodes (4): publish, default, description, type

### Community 226 - "Community 226"
Cohesion: 0.67
Nodes (3): test_tools_are_listed_and_called_over_http_with_json_and_event_stream_answers(), answer(), do_POST()

### Community 227 - "Community 227"
Cohesion: 0.83
Nodes (4): test_failed_reasoning_does_not_return_after_reloading_history(), cut(), done(), thinking()

## Knowledge Gaps
- **1 isolated node(s):** `freehand-ai`
  These have ≤1 connection - possible missing edges. (Counts symbols only; 2198 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **40 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `wait_until()` connect `Community 17` to `Community 0`, `Community 2`, `Community 15`, `Community 19`, `Community 24`, `Community 25`, `Community 27`, `Community 41`, `Community 48`, `Community 70`, `Community 82`, `Community 87`, `Community 93`, `Community 104`, `Community 106`, `Community 115`, `Community 122`, `Community 138`, `Community 145`, `Community 154`, `Community 161`, `Community 162`?**
  _High betweenness centrality (0.022) - this node is a cross-community bridge._
- **Are the 4 inferred relationships involving `FakeResponses` (e.g. with `upstream()` and `test_one_tool_free_request_uses_public_text_and_never_executes_tools()`) actually correct?**
  _`FakeResponses` has 4 INFERRED edges - model-reasoned connections that need verification._
- **What connects `freehand-ai` to the rest of the system?**
  _1 weakly-connected nodes found - possible missing edges._
- **Should `Community 0` be split into smaller, more focused modules?**
  _Cohesion score 0.043697478991596636 - nodes in this community are weakly interconnected._
- **Why does `jobs` connect `Community 149` to `Community 156`, `Community 193`, `Community 203`, `Community 204`, `Community 205`, `Community 211`, `Community 213`?**
  _High betweenness centrality (0.018) - this node is a cross-community bridge._
- **Should `Community 1` be split into smaller, more focused modules?**
  _Cohesion score 0.047524752475247525 - nodes in this community are weakly interconnected._
- **Why does `say()` connect `Community 35` to `Community 0`, `Community 2`, `Community 3`, `Community 10`, `Community 14`, `Community 15`, `Community 17`, `Community 22`, `Community 24`, `Community 27`, `Community 30`, `Community 41`, `Community 45`, `Community 48`, `Community 52`, `Community 65`, `Community 70`, `Community 76`, `Community 81`, `Community 93`, `Community 98`, `Community 111`, `Community 112`, `Community 134`, `Community 138`, `Community 153`, `Community 154`, `Community 161`, `Community 162`, `Community 167`, `Community 177`, `Community 190`?**
  _High betweenness centrality (0.016) - this node is a cross-community bridge._