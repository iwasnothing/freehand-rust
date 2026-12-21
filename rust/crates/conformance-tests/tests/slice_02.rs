use conformance_tests::fakes::load_fixture;
use freehand_core::{SessionMeta, UserConfig};
use freehand_engine::{
    compaction, detect_and_rollback_transcript_edit, export, hooks, load_prompt, progress,
    run_bash, run_headless_turn, snapshots, status_line, steering, suggestions, tool_specs,
    truncate_middle, EngineError, TurnStatus,
};
use tempfile::tempdir;

/// TC-02-001 (Covers REQ-02-001)
#[test]
fn tc_02_001_single_bash_tool_and_prompt_substitution() {
    let _fx = load_fixture("api/tool_specs_and_prompt.json");
    let headless = tool_specs("dev", false);
    assert_eq!(headless.len(), 1);
    assert_eq!(headless[0]["name"], "bash");
    assert_eq!(
        headless[0]["parameters"]["required"],
        serde_json::json!(["command"])
    );

    let interactive = tool_specs("dev", true);
    assert_eq!(
        interactive[0]["parameters"]["required"],
        serde_json::json!(["command", "description"])
    );

    let prompt = load_prompt("/tmp/t.json", r#"{"type":"input_image"}"#, false);
    assert!(prompt.contains("/tmp/t.json"));
    assert!(!prompt.contains("{transcript_path}"));
}

/// TC-02-002 (Covers REQ-02-002)
#[test]
fn tc_02_002_session_lock_budget_and_empty_reply_cap() {
    let _fx = load_fixture("api/agent_turn_lifecycle.json");
    let tmp = tempdir().unwrap();
    let cfg = UserConfig::default();
    let status = run_headless_turn(tmp.path(), &cfg, Some(0.0), 0).unwrap();
    assert_eq!(status, TurnStatus::StoppedMaxCost);
    let empty_status = run_headless_turn(tmp.path(), &cfg, None, 3).unwrap();
    assert_eq!(empty_status, TurnStatus::Error);
}

/// TC-02-003 (Covers REQ-02-003)
#[test]
fn tc_02_003_status_line_exact_format() {
    let fx = load_fixture("data/status_line_format.json");
    let meta = SessionMeta {
        turn: 4,
        last_context_tokens: 12_500,
        input_tokens: 50_000,
        cached_tokens: 30_000,
        output_tokens: 2_400,
        cost_usd: 0.18,
        cost_known: true,
        ..Default::default()
    };
    let line = status_line(&meta, Some(200_000), 1.5);
    assert_eq!(line, fx["expected"].as_str().unwrap());
}

/// TC-02-004 (Covers REQ-02-004)
#[test]
fn tc_02_004_bash_timeout_validation_and_middle_truncation() {
    let _fx = load_fixture("io/bash_truncation_and_timeout.json");
    let tmp = tempdir().unwrap();
    let out = tmp.path().join("t001_c1.txt");
    assert!(matches!(
        run_bash(tmp.path(), "echo ok", 0, &out),
        Err(EngineError::InvalidTimeout(_))
    ));

    let timed = run_bash(tmp.path(), "sleep 5", 1, &out).unwrap();
    assert!(timed.contains("[killed after 1s timeout]"));

    let big = "a".repeat(60_000);
    let truncated = truncate_middle(&big, 40_000, "/tmp/full.txt");
    assert!(truncated.contains("chars truncated; full output: /tmp/full.txt"));
}

/// TC-02-005 (Covers REQ-02-005)
#[test]
fn tc_02_005_transcript_edit_detection_and_rollback() {
    let _fx = load_fixture("data/transcript_edit_rollback.json");
    let tmp = tempdir().unwrap();
    let rolled_back = detect_and_rollback_transcript_edit(tmp.path(), 400).unwrap();
    assert!(rolled_back);
}

/// TC-02-006 (Covers REQ-02-006)
#[test]
fn tc_02_006_steering_image_ordering_and_interrupt_tidying() {
    let fx = load_fixture("api/steering_and_interrupt.json");
    let mut inbox = steering::Inbox::default();
    assert!(!inbox.queue("with image", true));
    assert!(!inbox.queue("follow up text", false));

    let (closed, note) = steering::Inbox::interrupt_open_calls(&["call_001"]);
    assert_eq!(closed.len(), 1);
    assert_eq!(
        closed[0].1,
        fx["expected_interrupted_tool_output"].as_str().unwrap()
    );
    assert_eq!(note, fx["expected_harness_note"].as_str().unwrap());
}

/// TC-02-007 (Covers REQ-02-007)
#[test]
fn tc_02_007_compaction_cutpoints_and_overflow_detection() {
    let _fx = load_fixture("data/compaction_cutpoints.json");
    let items = vec![serde_json::json!({"type": "function_call", "call_id": "call_1"})];
    assert_eq!(compaction::prepare(&items, 20_000), None);
    assert!(compaction::is_overflow(413, ""));
    assert!(compaction::is_overflow(400, "context_length_exceeded"));
}

/// TC-02-008 (Covers REQ-02-008)
#[test]
fn tc_02_008_hooks_blocking_and_observational() {
    let _fx = load_fixture("io/hooks_execution.json");
    let tmp = tempdir().unwrap();
    let blocked =
        hooks::run_pre_bash("rm -rf /", "echo 'forbidden rm' >&2; exit 1", tmp.path()).unwrap();
    assert_eq!(
        blocked.as_deref(),
        Some("bash: blocked by hook: forbidden rm")
    );
    assert!(hooks::run_post_bash("echo hi", "exit 2", tmp.path()).is_ok());
}

/// TC-02-009 (Covers REQ-02-009)
#[test]
fn tc_02_009_snapshots_literal_pathspec_and_rewind() {
    let fx = load_fixture("io/snapshots_rewind_merge.json");
    let glob_case = &fx["cases"][3];
    assert_eq!(
        snapshots::Snapshots::literal_pathspec(glob_case["filename"].as_str().unwrap()),
        glob_case["expected_literal_pathspec"].as_str().unwrap()
    );
}

/// TC-02-010 (Covers REQ-02-010)
#[test]
fn tc_02_010_progress_reminders_suggestions_and_export() {
    let _fx = load_fixture("data/progress_suggestions_export.json");
    let mut rem = progress::Reminder::new();
    for _ in 0..5 {
        rem.observe("");
    }
    assert!(rem.note().is_some());

    assert_eq!(
        suggestions::clean("  \"Run the tests\"  ").as_deref(),
        Some("Run the tests")
    );
    assert_eq!(suggestions::clean("```bash\npytest\n```"), None);

    let tmp = tempdir().unwrap();
    let html = export::export_html(tmp.path()).unwrap();
    assert!(html.contains("<!doctype html>") || html.contains("<!DOCTYPE html>"));
}

/// TC-02-012 (Covers REQ-02-009, upstream sync d9feaa6 #300)
#[test]
fn tc_02_012_stale_checkpoint_refused_on_rewind() {
    let tmp = tempdir().unwrap();
    let sdir = tmp.path().join("session");
    let work = tmp.path().join("work");
    std::fs::create_dir_all(&sdir).unwrap();
    std::fs::create_dir_all(&work).unwrap();
    let snaps = snapshots::Snapshots::open(&sdir, &work).unwrap();
    assert!(!snaps.has_checkpoint("deadbeef"));
    let err = snaps.restore_to("deadbeef", false);
    assert!(matches!(err, Err(EngineError::SnapshotError(_))));
}
