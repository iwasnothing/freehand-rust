use freehand_adapters::{NormalizedResponse, NormalizedUsage};
use freehand_gui::agent::{parse_review_verdict, LlmClient};
use freehand_gui::model::{
    BoardStore, ChatRole, Column, KanbanConfig, NewTicketInput, TraceKind,
    DEFAULT_MAX_CONCURRENT_AGENTS,
};
use freehand_gui::scrum_master::ScrumMaster;
use serde_json::Value;
use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tempfile::tempdir;

fn empty_usage() -> NormalizedUsage {
    NormalizedUsage {
        input_tokens: 0,
        cached_tokens: 0,
        cache_write_tokens: 0,
        output_tokens: 0,
        reasoning_tokens: 0,
        reported_cost_micros: None,
    }
}

fn text_response(text: &str) -> NormalizedResponse {
    NormalizedResponse {
        status: "completed".into(),
        model: "mock-model".into(),
        output: serde_json::json!([{
            "type": "message",
            "role": "assistant",
            "content": [{"type": "output_text", "text": text}],
        }]),
        usage: empty_usage(),
    }
}

fn bash_call_response(call_id: &str, cmd: &str) -> NormalizedResponse {
    NormalizedResponse {
        status: "completed".into(),
        model: "mock-model".into(),
        output: serde_json::json!([{
            "type": "function_call",
            "call_id": call_id,
            "name": "bash",
            "arguments": serde_json::json!({"command": cmd, "timeout_s": 10}).to_string(),
        }]),
        usage: empty_usage(),
    }
}

struct RecordedCall {
    _instructions: String,
    user_prompt: String,
    items: Vec<Value>,
}

struct ScriptedLlm {
    responses: Mutex<VecDeque<NormalizedResponse>>,
    calls: Mutex<Vec<RecordedCall>>,
    delay: Duration,
}

impl ScriptedLlm {
    fn new(responses: Vec<NormalizedResponse>) -> Arc<Self> {
        Arc::new(Self {
            responses: Mutex::new(responses.into()),
            calls: Mutex::new(Vec::new()),
            delay: Duration::from_millis(0),
        })
    }

    fn with_delay(responses: Vec<NormalizedResponse>, delay: Duration) -> Arc<Self> {
        Arc::new(Self {
            responses: Mutex::new(responses.into()),
            calls: Mutex::new(Vec::new()),
            delay,
        })
    }

    fn recorded_prompts(&self) -> Vec<String> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .map(|c| c.user_prompt.clone())
            .collect()
    }

    fn recorded_items(&self) -> Vec<Vec<Value>> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .map(|c| c.items.clone())
            .collect()
    }
}

impl LlmClient for ScriptedLlm {
    fn invoke<'a>(
        &'a self,
        _cfg: &'a KanbanConfig,
        _token: &'a str,
        instructions: &'a str,
        items: &'a [Value],
        _tools: &'a [Value],
    ) -> Pin<Box<dyn Future<Output = std::result::Result<NormalizedResponse, String>> + Send + 'a>>
    {
        let user_prompt = items
            .first()
            .and_then(|v| v.get("content"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        self.calls.lock().unwrap().push(RecordedCall {
            _instructions: instructions.to_string(),
            user_prompt,
            items: items.to_vec(),
        });
        let delay = self.delay;
        let next = self.responses.lock().unwrap().pop_front();
        Box::pin(async move {
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            Ok(next.unwrap_or_else(|| {
                text_response(r#"{"passed": true, "summary": "default ok", "gap_analysis": ""}"#)
            }))
        })
    }
}

async fn wait_for_column(store: &BoardStore, ticket_id: &str, target: Column, max_wait: Duration) {
    let deadline = tokio::time::Instant::now() + max_wait;
    loop {
        if let Some(t) = store.get_ticket(ticket_id) {
            if t.column == target {
                return;
            }
        }
        if tokio::time::Instant::now() >= deadline {
            let cur = store.get_ticket(ticket_id).map(|t| (t.column, t.trace));
            panic!("timed out waiting for ticket {ticket_id} to reach {target:?}; current={cur:?}");
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[test]
fn ticket_crud_and_config_persistence() {
    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("workspace");
    std::fs::create_dir_all(&ws).unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    assert_eq!(
        store.config().max_concurrent_agents,
        DEFAULT_MAX_CONCURRENT_AGENTS
    );

    let mut cfg = store.config();
    cfg.endpoint_url = "http://localhost:30008/v1".into();
    cfg.model_id = "RadixArk/Qwen4-35B-A3B-NVFP4".into();
    cfg.stall_timeout_secs = 90;
    cfg.max_concurrent_agents = 3;
    store.update_config(cfg.clone()).unwrap();

    let ticket = store
        .create_ticket(NewTicketInput {
            objective: "Generate report".into(),
            description: "Write report.txt".into(),
            acceptance_criteria: "report.txt contains DONE".into(),
            workspace_dir: ws.clone(),
        })
        .unwrap();
    assert_eq!(ticket.column, Column::ToDo);
    assert_eq!(ticket.id, "FH-001");

    // Reopen from disk and confirm persistence
    let reopened = BoardStore::open(tmp.path()).unwrap();
    assert_eq!(reopened.config(), cfg);
    let loaded = reopened.get_ticket("FH-001").expect("persisted ticket");
    assert_eq!(loaded.objective, "Generate report");
    assert_eq!(loaded.workspace_dir, ws);
    assert_eq!(loaded.column, Column::ToDo);
}

#[test]
fn verdict_parser_handles_fenced_json_and_fallback() {
    let fenced = "Here is my verdict:\n```json\n{\"passed\": false, \"summary\": \"Missing file\", \"gap_analysis\": \"Create output.txt\"}\n```";
    let v = parse_review_verdict(fenced);
    assert!(!v.passed);
    assert_eq!(v.gap_analysis, "Create output.txt");

    let fallback = "All checks passed.\nVERDICT: PASS";
    let v2 = parse_review_verdict(fallback);
    assert!(v2.passed);
}

#[tokio::test]
async fn plan_execute_review_loop_with_gap_revision_and_real_bash() {
    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("work");
    std::fs::create_dir_all(&ws).unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    let mut cfg = store.config();
    cfg.max_iterations = 3;
    store.update_config(cfg).unwrap();

    let ticket = store
        .create_ticket(NewTicketInput {
            objective: "Create artifact.txt with OK".into(),
            description: "Use bash to write artifact.txt".into(),
            acceptance_criteria: "artifact.txt contains OK".into(),
            workspace_dir: ws.clone(),
        })
        .unwrap();

    let llm = ScriptedLlm::new(vec![
        // Iter 1: Plan -> Execute (wrong content) -> Done -> Self-Review FAIL
        text_response("1. Write initial file"),
        bash_call_response("c1", "echo DRAFT > artifact.txt"),
        text_response("Wrote DRAFT to artifact.txt"),
        text_response(
            r#"{"passed": false, "summary": "Wrong content", "gap_analysis": "artifact.txt has DRAFT instead of OK"}"#,
        ),
        // Iter 2: Revised Plan -> Execute (fixed content) -> Done -> Self-Review PASS
        text_response("1. Replace DRAFT with OK in artifact.txt"),
        bash_call_response("c2", "echo OK > artifact.txt"),
        text_response("Updated artifact.txt with OK"),
        text_response(
            r#"{"passed": true, "summary": "artifact.txt now contains OK", "gap_analysis": ""}"#,
        ),
        // Independent Review Agent: inspect via bash -> PASS
        bash_call_response("r1", "cat artifact.txt"),
        text_response(
            r#"{"passed": true, "summary": "Verified OK in artifact.txt", "gap_analysis": ""}"#,
        ),
    ]);

    let (sm, handle) = ScrumMaster::new(store.clone(), llm.clone());
    let sm = sm.with_scan_interval(Duration::from_millis(40));
    let bg = tokio::spawn(sm.run_loop());

    wait_for_column(
        &store,
        &ticket.id,
        Column::HumanReview,
        Duration::from_secs(5),
    )
    .await;
    handle.shutdown();
    let _ = bg.await;

    let content = std::fs::read_to_string(ws.join("artifact.txt")).unwrap();
    assert_eq!(content.trim(), "OK");

    let final_ticket = store.get_ticket(&ticket.id).unwrap();
    assert_eq!(final_ticket.current_iteration, 2);
    assert!(final_ticket.trace.iter().any(|t| t.kind == TraceKind::Plan));
    assert!(final_ticket
        .trace
        .iter()
        .any(|t| t.kind == TraceKind::ToolCall));
    assert!(final_ticket
        .trace
        .iter()
        .any(|t| t.kind == TraceKind::ToolOutput));
    assert!(final_ticket
        .trace
        .iter()
        .any(|t| t.kind == TraceKind::GapAnalysis));
    assert!(final_ticket
        .trace
        .iter()
        .any(|t| t.kind == TraceKind::SelfReview));
    assert!(final_ticket
        .trace
        .iter()
        .any(|t| t.kind == TraceKind::AgentReview));

    // Verify iteration 2's plan prompt received iteration 1's gap analysis
    let prompts = llm.recorded_prompts();
    assert!(
        prompts
            .iter()
            .any(|p| p.contains("artifact.txt has DRAFT instead of OK")),
        "expected revised plan prompt to include prior gap analysis"
    );
}

#[tokio::test]
async fn max_iterations_exhausted_moves_ticket_to_blocked() {
    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("work");
    std::fs::create_dir_all(&ws).unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    let mut cfg = store.config();
    cfg.max_iterations = 2;
    store.update_config(cfg).unwrap();

    let ticket = store
        .create_ticket(NewTicketInput {
            objective: "Impossible task".into(),
            description: "Always fails review".into(),
            acceptance_criteria: "Must pass".into(),
            workspace_dir: ws,
        })
        .unwrap();

    let llm = ScriptedLlm::new(vec![
        // Iter 1
        text_response("Plan 1"),
        text_response("Attempt 1 done"),
        text_response(r#"{"passed": false, "summary": "Fail 1", "gap_analysis": "Gap 1"}"#),
        // Iter 2
        text_response("Plan 2"),
        text_response("Attempt 2 done"),
        text_response(r#"{"passed": false, "summary": "Fail 2", "gap_analysis": "Gap 2"}"#),
    ]);

    let (sm, handle) = ScrumMaster::new(store.clone(), llm);
    let sm = sm.with_scan_interval(Duration::from_millis(30));
    let bg = tokio::spawn(sm.run_loop());

    wait_for_column(&store, &ticket.id, Column::Blocked, Duration::from_secs(5)).await;
    handle.shutdown();
    let _ = bg.await;

    let t = store.get_ticket(&ticket.id).unwrap();
    assert!(t
        .blocked_reason
        .as_deref()
        .unwrap_or("")
        .contains("Max iterations"));
    assert_eq!(t.latest_gap_analysis.as_deref(), Some("Gap 2"));
}

#[tokio::test]
async fn scrum_master_recovers_orphan_in_progress_ticket() {
    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("work");
    std::fs::create_dir_all(&ws).unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    let ticket = store
        .create_ticket(NewTicketInput {
            objective: "Orphaned task".into(),
            description: "Simulate restart while in progress".into(),
            acceptance_criteria: "Passes".into(),
            workspace_dir: ws,
        })
        .unwrap();

    // Move directly to InProgress with no running worker (simulating crash/restart orphan)
    store
        .move_ticket_manual(&ticket.id, Column::InProgress)
        .unwrap();

    let llm = ScriptedLlm::new(vec![
        text_response("Recovered plan"),
        text_response("Executed cleanly"),
        text_response(r#"{"passed": true, "summary": "Recovered ok", "gap_analysis": ""}"#),
        text_response(r#"{"passed": true, "summary": "Review ok", "gap_analysis": ""}"#),
    ]);

    let (sm, handle) = ScrumMaster::new(store.clone(), llm);
    let sm = sm.with_scan_interval(Duration::from_millis(30));
    let bg = tokio::spawn(sm.run_loop());

    wait_for_column(
        &store,
        &ticket.id,
        Column::HumanReview,
        Duration::from_secs(5),
    )
    .await;
    handle.shutdown();
    let _ = bg.await;

    let t = store.get_ticket(&ticket.id).unwrap();
    assert!(t
        .trace
        .iter()
        .any(|e| e.detail.contains("Orphaned ticket detected")));
}

#[tokio::test]
async fn scrum_master_stall_watchdog_moves_hung_agent_to_blocked() {
    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("work");
    std::fs::create_dir_all(&ws).unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    let mut cfg = store.config();
    cfg.stall_timeout_secs = 1;
    store.update_config(cfg).unwrap();

    let ticket = store
        .create_ticket(NewTicketInput {
            objective: "Hung agent task".into(),
            description: "LLM never responds".into(),
            acceptance_criteria: "Should stall".into(),
            workspace_dir: ws,
        })
        .unwrap();

    // LLM sleeps for 30s -> exceeds 1s stall timeout
    let llm = ScriptedLlm::with_delay(vec![text_response("too late")], Duration::from_secs(30));

    let (mut sm, _handle) = ScrumMaster::new(store.clone(), llm.clone());
    // Tick 1: dispatches ticket to InProgress
    sm.tick().await;
    assert_eq!(
        store.get_ticket(&ticket.id).unwrap().column,
        Column::InProgress
    );

    // Wait until the spawned worker has finished its pre-LLM stage/trace writes and entered
    // `ScriptedLlm::invoke` (where it sleeps for 30s), so it cannot race and overwrite the
    // backdated heartbeat right before the watchdog tick.
    let enter_deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while llm.recorded_prompts().is_empty() {
        assert!(
            tokio::time::Instant::now() < enter_deadline,
            "timed out waiting for hung worker to enter LLM call"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    // Force heartbeat into the past so watchdog fires immediately on next tick
    store.force_heartbeat_ms(&ticket.id, 1);
    sm.tick().await;

    let t = store.get_ticket(&ticket.id).unwrap();
    assert_eq!(t.column, Column::Blocked);
    assert!(t
        .blocked_reason
        .as_deref()
        .unwrap_or("")
        .contains("stalled"));
}

#[tokio::test]
async fn independent_review_fail_returns_to_todo_and_human_comment_guides_rework() {
    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("work");
    std::fs::create_dir_all(&ws).unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    let ticket = store
        .create_ticket(NewTicketInput {
            objective: "Write greeting".into(),
            description: "Write hello".into(),
            acceptance_criteria: "Greeting includes world".into(),
            workspace_dir: ws,
        })
        .unwrap();

    let llm = ScriptedLlm::new(vec![
        // Run 1: Execution passes self-review -> AgentReview
        text_response("Plan 1"),
        text_response("Exec 1"),
        text_response(r#"{"passed": true, "summary": "Self pass 1", "gap_analysis": ""}"#),
        // Review 1: Independent review FAILS -> returns to ToDo with gap analysis
        text_response(
            r#"{"passed": false, "summary": "Missing punctuation", "gap_analysis": "Add exclamation mark"}"#,
        ),
        // Run 2: Re-executes after review rejection -> AgentReview
        text_response("Plan 2 addressing exclamation mark"),
        text_response("Exec 2"),
        text_response(r#"{"passed": true, "summary": "Self pass 2", "gap_analysis": ""}"#),
        // Review 2: Independent review PASSES -> HumanReview
        text_response(r#"{"passed": true, "summary": "All good", "gap_analysis": ""}"#),
        // Run 3 (after human comment & move to To-Do):
        text_response("Plan 3 addressing human comment"),
        text_response("Exec 3"),
        text_response(r#"{"passed": true, "summary": "Self pass 3", "gap_analysis": ""}"#),
        // Review 3: PASS -> HumanReview
        text_response(
            r#"{"passed": true, "summary": "Human feedback verified", "gap_analysis": ""}"#,
        ),
    ]);

    let (sm, handle) = ScrumMaster::new(store.clone(), llm.clone());
    let sm = sm.with_scan_interval(Duration::from_millis(30));
    let bg = tokio::spawn(sm.run_loop());

    // Wait until it reaches HumanReview after review-1 fail + run-2 pass
    wait_for_column(
        &store,
        &ticket.id,
        Column::HumanReview,
        Duration::from_secs(5),
    )
    .await;
    let mid = store.get_ticket(&ticket.id).unwrap();
    assert!(mid
        .comments
        .iter()
        .any(|c| c.author == "review-agent" && c.body.contains("Add exclamation mark")));

    // User adds human review comment and drags back to To-Do
    store
        .add_comment(&ticket.id, "human", "Please also add footer line")
        .unwrap();
    store.move_ticket_manual(&ticket.id, Column::ToDo).unwrap();
    handle.wake();

    wait_for_column(
        &store,
        &ticket.id,
        Column::HumanReview,
        Duration::from_secs(5),
    )
    .await;
    handle.shutdown();
    let _ = bg.await;

    let prompts = llm.recorded_prompts();
    assert!(
        prompts.iter().any(|p| p.contains("Add exclamation mark")),
        "expected execution prompt after review failure to include review gap analysis"
    );
    assert!(
        prompts
            .iter()
            .any(|p| p.contains("Please also add footer line")),
        "expected execution prompt after human review rework to include human comment"
    );
}

#[tokio::test]
async fn concurrency_cap_and_manual_drag_cancellation() {
    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("work");
    std::fs::create_dir_all(&ws).unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    let mut cfg = store.config();
    cfg.max_concurrent_agents = 2;
    store.update_config(cfg).unwrap();

    let t1 = store
        .create_ticket(NewTicketInput {
            objective: "Task 1".into(),
            description: "".into(),
            acceptance_criteria: "Done".into(),
            workspace_dir: ws.clone(),
        })
        .unwrap();
    let t2 = store
        .create_ticket(NewTicketInput {
            objective: "Task 2".into(),
            description: "".into(),
            acceptance_criteria: "Done".into(),
            workspace_dir: ws.clone(),
        })
        .unwrap();
    let t3 = store
        .create_ticket(NewTicketInput {
            objective: "Task 3".into(),
            description: "".into(),
            acceptance_criteria: "Done".into(),
            workspace_dir: ws,
        })
        .unwrap();

    let llm = ScriptedLlm::with_delay(vec![], Duration::from_secs(10));
    let (mut sm, handle) = ScrumMaster::new(store.clone(), llm);
    sm.tick().await;

    assert_eq!(store.get_ticket(&t1.id).unwrap().column, Column::InProgress);
    assert_eq!(store.get_ticket(&t2.id).unwrap().column, Column::InProgress);
    assert_eq!(store.get_ticket(&t3.id).unwrap().column, Column::ToDo);
    assert_eq!(handle.active_count(), 2);

    // User drags t1 to Done -> cancels t1's worker and frees a slot for t3
    store.move_ticket_manual(&t1.id, Column::Done).unwrap();
    handle.cancel_ticket(&t1.id);
    sm.tick().await;

    assert_eq!(store.get_ticket(&t1.id).unwrap().column, Column::Done);
    assert_eq!(store.get_ticket(&t3.id).unwrap().column, Column::InProgress);
}

#[test]
fn manual_move_out_of_blocked_clears_blocked_reason() {
    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("work");
    std::fs::create_dir_all(&ws).unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    let ticket = store
        .create_ticket(NewTicketInput {
            objective: "Blocked task".into(),
            description: String::new(),
            acceptance_criteria: "Done".into(),
            workspace_dir: ws,
        })
        .unwrap();

    store.mark_stalled(&ticket.id, 120).unwrap();
    let blocked = store.get_ticket(&ticket.id).unwrap();
    assert_eq!(blocked.column, Column::Blocked);
    assert!(blocked.blocked_reason.is_some());

    store.move_ticket_manual(&ticket.id, Column::Done).unwrap();
    let done = store.get_ticket(&ticket.id).unwrap();
    assert_eq!(done.column, Column::Done);
    assert_eq!(done.blocked_reason, None);
}

#[test]
fn corrupt_board_and_config_are_backed_up_with_load_warnings() {
    let tmp = tempdir().unwrap();
    let kanban_dir = tmp.path().join("kanban");
    std::fs::create_dir_all(&kanban_dir).unwrap();

    let corrupt_board = r#"{"next_seq": 1, "tickets": [{"column": "not-a-valid-column"}]}"#;
    let corrupt_cfg = r#"{"stall_timeout_secs": "not-a-number"}"#;
    std::fs::write(kanban_dir.join("board.json"), corrupt_board).unwrap();
    std::fs::write(kanban_dir.join("config.json"), corrupt_cfg).unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    let warnings = store.load_warnings();
    assert_eq!(warnings.len(), 2);
    assert!(warnings.iter().any(|w| w.contains("board.json")));
    assert!(warnings.iter().any(|w| w.contains("config.json")));

    let entries: Vec<_> = std::fs::read_dir(&kanban_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect();
    let board_backup = entries
        .iter()
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("board.json.corrupt.") && n.ends_with(".bak"))
        })
        .expect("expected corrupt board.json backup file");
    let cfg_backup = entries
        .iter()
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("config.json.corrupt.") && n.ends_with(".bak"))
        })
        .expect("expected corrupt config.json backup file");
    assert_eq!(
        std::fs::read_to_string(board_backup).unwrap(),
        corrupt_board
    );
    assert_eq!(std::fs::read_to_string(cfg_backup).unwrap(), corrupt_cfg);

    store.dismiss_load_warnings();
    assert!(store.load_warnings().is_empty());
    assert!(store.snapshot().load_warnings.is_empty());
}

#[test]
fn validation_errors_omit_internal_invalid_state_prefix() {
    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("work");
    std::fs::create_dir_all(&ws).unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    let ticket = store
        .create_ticket(NewTicketInput {
            objective: "Valid".into(),
            description: String::new(),
            acceptance_criteria: "Valid".into(),
            workspace_dir: ws.clone(),
        })
        .unwrap();

    let err = store.add_comment(&ticket.id, "human", "   ").unwrap_err();
    assert_eq!(err.to_string(), "Comment cannot be empty");

    let err = store
        .create_ticket(NewTicketInput {
            objective: "  ".into(),
            description: String::new(),
            acceptance_criteria: "Valid".into(),
            workspace_dir: ws,
        })
        .unwrap_err();
    assert_eq!(err.to_string(), "Objective is required");
}

#[tokio::test]
async fn ticket_chat_preserves_column_and_uses_history_and_workspace() {
    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("workspace");
    std::fs::create_dir_all(&ws).unwrap();
    std::fs::write(ws.join("notes.txt"), "workspace-secret-42\n").unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    let ticket = store
        .create_ticket(NewTicketInput {
            objective: "Inspect workspace notes".into(),
            description: "Check notes.txt".into(),
            acceptance_criteria: "Confirm value".into(),
            workspace_dir: ws.clone(),
        })
        .unwrap();

    // Move ticket to HumanReview so Scrum Master will NOT auto-run execution on it.
    store
        .move_ticket_manual(&ticket.id, Column::HumanReview)
        .unwrap();

    let llm = ScriptedLlm::new(vec![
        // Turn 1: agent runs a bash command to inspect the workspace, then replies.
        bash_call_response("chat_call_1", "cat notes.txt"),
        text_response("I checked `notes.txt` and found **workspace-secret-42**."),
        // Turn 2: follow-up turn referencing conversation history.
        text_response("Yes, the value from `notes.txt` is `workspace-secret-42`."),
    ]);

    let (sm, handle) = ScrumMaster::new(store.clone(), llm.clone());
    let sm_task = tokio::spawn(sm.with_scan_interval(Duration::from_millis(20)).run_loop());

    // Turn 1
    handle.send_chat(&ticket.id, "What is inside notes.txt?".into());
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let t = store.get_ticket(&ticket.id).unwrap();
        if t.chat_history.len() == 2 && !store.is_chat_busy(&ticket.id) {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for chat turn 1"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    let after_t1 = store.get_ticket(&ticket.id).unwrap();
    assert_eq!(after_t1.column, Column::HumanReview);
    assert_eq!(after_t1.chat_history[0].role, ChatRole::User);
    assert_eq!(after_t1.chat_history[1].role, ChatRole::Assistant);
    assert!(after_t1.chat_history[1]
        .content
        .contains("workspace-secret-42"));
    assert_eq!(after_t1.chat_history[1].tool_summary.len(), 1);
    assert!(after_t1.chat_history[1].tool_summary[0].contains("cat notes.txt"));

    // Turn 2
    handle.send_chat(&ticket.id, "Can you repeat that value?".into());
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let t = store.get_ticket(&ticket.id).unwrap();
        if t.chat_history.len() == 4 && !store.is_chat_busy(&ticket.id) {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for chat turn 2"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    handle.shutdown();
    let _ = sm_task.await;

    // Verify ticket never moved out of HumanReview and persisted to disk.
    let reloaded = BoardStore::open(tmp.path()).unwrap();
    let final_ticket = reloaded.get_ticket(&ticket.id).unwrap();
    assert_eq!(final_ticket.column, Column::HumanReview);
    assert_eq!(final_ticket.chat_history.len(), 4);

    // Verify Turn 2 received the full prior conversation history (user1, assistant1, user2).
    let calls = llm.recorded_items();
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[2].len(), 3);
    assert_eq!(calls[2][0]["role"], "user");
    assert_eq!(calls[2][1]["role"], "assistant");
    assert_eq!(calls[2][2]["role"], "user");
}

#[tokio::test]
async fn done_consolidation_enables_cross_ticket_workspace_and_global_recall() {
    use freehand_gui::memory::{
        ExplorerScopeFilter, ExplorerTypeFilter, MemoryExplorerFilter, GLOBAL_GROUP,
    };

    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("workspace");
    std::fs::create_dir_all(&ws).unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    let t1 = store
        .create_ticket(NewTicketInput {
            objective: "Set up build script".into(),
            description: "Add verification target".into(),
            acceptance_criteria: "Build passes".into(),
            workspace_dir: ws.clone(),
        })
        .unwrap();

    // Move t1 directly to Done and trigger consolidation with scripted distillation JSON
    store.move_ticket_manual(&t1.id, Column::Done).unwrap();

    let llm = ScriptedLlm::new(vec![
        // 1. Done consolidation response for t1
        text_response(
            r#"{"workspace_facts": ["Project uses Makefile target `make check-all`"], "workspace_lessons": ["Always verify Cargo.lock stays clean"], "global_lessons": ["Always include a concise verification summary"]}"#,
        ),
        // 2. Ticket 2 Execution (Plan -> Exec -> Self-Review PASS) + Review PASS
        text_response("Plan 2 using recalled memory"),
        text_response("Exec 2"),
        text_response(r#"{"passed": true, "summary": "Self pass", "gap_analysis": ""}"#),
        text_response(r#"{"passed": true, "summary": "Review pass", "gap_analysis": ""}"#),
    ]);

    let (sm, handle) = ScrumMaster::new(store.clone(), llm.clone());
    let sm_task = tokio::spawn(sm.with_scan_interval(Duration::from_millis(25)).run_loop());

    handle.consolidate_done(&t1.id);

    // Wait until consolidation trace is logged on t1
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(t) = store.get_ticket(&t1.id) {
            if t.trace
                .iter()
                .any(|e| e.kind == TraceKind::Memory && e.title.contains("Consolidated"))
            {
                break;
            }
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for Done consolidation"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // Create Ticket 2 in the SAME workspace and verify it recalls Ticket 1's consolidated memory!
    let t2 = store
        .create_ticket(NewTicketInput {
            objective: "Add new CLI flag".into(),
            description: "Extend build and CLI".into(),
            acceptance_criteria: "Flag works and passes build".into(),
            workspace_dir: ws.clone(),
        })
        .unwrap();
    handle.wake();

    wait_for_column(&store, &t2.id, Column::HumanReview, Duration::from_secs(5)).await;
    handle.shutdown();
    let _ = sm_task.await;

    let prompts = llm.recorded_prompts();
    assert!(
        prompts
            .iter()
            .any(|p| p.contains("make check-all") && p.contains("concise verification summary")),
        "expected Ticket 2 prompts to recall consolidated workspace fact and global lesson; prompts={prompts:?}"
    );

    // Verify Global Memory Explorer sees the consolidated items
    let explorer_res = store.memory().explore_memory(&MemoryExplorerFilter {
        query: "check-all".into(),
        scope: ExplorerScopeFilter::Workspaces,
        item_type: ExplorerTypeFilter::WorkspaceFacts,
        ..Default::default()
    });
    assert!(
        explorer_res
            .items
            .iter()
            .any(|i| i.content.contains("make check-all")),
        "expected Global Memory Explorer search to find workspace fact"
    );
    assert!(
        !store.memory().list_active_lessons(GLOBAL_GROUP).is_empty(),
        "expected global lesson to be persisted"
    );
}

#[tokio::test]
async fn human_comment_distillation_extracts_and_supersedes_lessons() {
    use freehand_gui::memory::{
        ExplorerScopeFilter, ExplorerTypeFilter, MemoryExplorerFilter, GLOBAL_GROUP,
    };

    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("workspace");
    std::fs::create_dir_all(&ws).unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    let ticket = store
        .create_ticket(NewTicketInput {
            objective: "Format docs".into(),
            description: "Generate documentation".into(),
            acceptance_criteria: "Docs generated".into(),
            workspace_dir: ws,
        })
        .unwrap();
    store
        .move_ticket_manual(&ticket.id, Column::HumanReview)
        .unwrap();

    // Seed an initial active global lesson
    let old_lesson_id = store
        .memory()
        .record_lesson(
            GLOBAL_GROUP,
            None,
            &ticket.id,
            "Write documentation in plain text",
            "style",
            &[],
        )
        .unwrap();

    let llm = ScriptedLlm::new(vec![text_response(&format!(
        r#"{{"scope": "global", "lesson": "Always write documentation in GitHub-Flavored Markdown", "category": "style", "supersedes_ids": ["{old_lesson_id}"]}}"#
    ))]);

    let (sm, handle) = ScrumMaster::new(store.clone(), llm);
    let sm_task = tokio::spawn(sm.with_scan_interval(Duration::from_millis(25)).run_loop());

    handle.distill_human_comment(
        &ticket.id,
        "Actually switch all docs to GitHub-Flavored Markdown instead of plain text.".into(),
    );

    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(t) = store.get_ticket(&ticket.id) {
            if t.trace
                .iter()
                .any(|e| e.kind == TraceKind::Memory && e.title.contains("Lesson extracted"))
            {
                break;
            }
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for human comment distillation"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    handle.shutdown();
    let _ = sm_task.await;

    // Active global lessons should now contain ONLY the new Markdown rule
    let active = store.memory().list_active_lessons(GLOBAL_GROUP);
    assert_eq!(active.len(), 1);
    assert!(active[0].text.contains("GitHub-Flavored Markdown"));

    // Including superseded in explorer shows both the new rule and the invalidated old rule
    let all_global = store.memory().explore_memory(&MemoryExplorerFilter {
        scope: ExplorerScopeFilter::Global,
        item_type: ExplorerTypeFilter::Lessons,
        include_superseded: true,
        ..Default::default()
    });
    assert_eq!(all_global.stats.active_lessons, 1);
    assert_eq!(all_global.stats.superseded_lessons, 1);
}

#[tokio::test]
async fn orphan_recovery_recalls_prior_ticket_episodes_across_restart() {
    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("work");
    std::fs::create_dir_all(&ws).unwrap();

    let ticket_id = {
        let store = BoardStore::open(tmp.path()).unwrap();
        let ticket = store
            .create_ticket(NewTicketInput {
                objective: "Resume interrupted migration".into(),
                description: "Migrate data".into(),
                acceptance_criteria: "Migration complete".into(),
                workspace_dir: ws,
            })
            .unwrap();
        store
            .move_ticket_manual(&ticket.id, Column::InProgress)
            .unwrap();
        store
            .memory()
            .record_episode(
                &ticket.id,
                "execution_agent",
                "gap_analysis",
                "Pre-crash gap",
                "Remember to preserve column_v2 index during migration",
            )
            .unwrap();
        ticket.id
    };

    // Simulate full app restart by reopening BoardStore (and grit-core memory.db) from disk
    let reopened = BoardStore::open(tmp.path()).unwrap();
    let llm = ScriptedLlm::new(vec![
        text_response("Resumed plan preserving column_v2 index"),
        text_response("Migration done"),
        text_response(r#"{"passed": true, "summary": "Self pass", "gap_analysis": ""}"#),
        text_response(r#"{"passed": true, "summary": "Review pass", "gap_analysis": ""}"#),
    ]);

    let (sm, handle) = ScrumMaster::new(reopened.clone(), llm.clone());
    let sm_task = tokio::spawn(sm.with_scan_interval(Duration::from_millis(25)).run_loop());

    wait_for_column(
        &reopened,
        &ticket_id,
        Column::HumanReview,
        Duration::from_secs(5),
    )
    .await;
    handle.shutdown();
    let _ = sm_task.await;

    let prompts = llm.recorded_prompts();
    assert!(
        prompts
            .iter()
            .any(|p| p.contains("preserve column_v2 index")),
        "expected recovered execution agent to recall pre-crash episode from grit-core"
    );
}

#[tokio::test]
async fn scrum_master_active_count_clears_and_ticket_memory_node_syncs_on_blocked() {
    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("work");
    std::fs::create_dir_all(&ws).unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    let ticket = store
        .create_ticket(NewTicketInput {
            objective: "Test immediate active count & memory node sync".into(),
            description: "Fails during plan".into(),
            acceptance_criteria: "None".into(),
            workspace_dir: ws,
        })
        .unwrap();

    struct FailingLlm;
    impl LlmClient for FailingLlm {
        fn invoke<'a>(
            &'a self,
            _cfg: &'a KanbanConfig,
            _token: &'a str,
            _instructions: &'a str,
            _items: &'a [Value],
            _tools: &'a [Value],
        ) -> Pin<Box<dyn Future<Output = Result<NormalizedResponse, String>> + Send + 'a>> {
            Box::pin(async { Err("simulated dead endpoint".to_string()) })
        }
    }

    let llm: Arc<dyn LlmClient> = Arc::new(FailingLlm);
    let (sm, handle) = ScrumMaster::new(store.clone(), llm);
    // Use a huge scan interval (1 hour) to prove WakeOnDrop reconciles active_count immediately.
    let sm_task = tokio::spawn(sm.with_scan_interval(Duration::from_secs(3600)).run_loop());

    wait_for_column(&store, &ticket.id, Column::Blocked, Duration::from_secs(5)).await;

    // active_count() must drop to 0 quickly without waiting 3600s for the next scan tick.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    while handle.active_count() != 0 && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        handle.active_count(),
        0,
        "Scrum Master active_count stayed stale after worker finished"
    );

    handle.shutdown();
    let _ = sm_task.await;

    // Verify Ticket node in memory.db reflects "Status: blocked" rather than stale "Status: to-do".
    use freehand_gui::memory::{ExplorerScopeFilter, ExplorerTypeFilter, MemoryExplorerFilter};
    let view = store.memory().explore_memory(&MemoryExplorerFilter {
        scope: ExplorerScopeFilter::All,
        item_type: ExplorerTypeFilter::All,
        ..Default::default()
    });
    let ticket_prefix = format!("{}:", ticket.id);
    let ticket_node = view
        .items
        .iter()
        .find(|item| item.title.starts_with(&ticket_prefix))
        .expect("Ticket node present in memory explorer");
    assert!(
        ticket_node.content.contains("Status: blocked"),
        "expected Ticket node summary to contain 'Status: blocked', got: {}",
        ticket_node.content
    );
}

#[tokio::test]
async fn completion_summary_and_review_result_persist_on_pass_and_fail() {
    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("workspace");
    std::fs::create_dir_all(&ws).unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    let ticket = store
        .create_ticket(NewTicketInput {
            objective: "Create greeting file".into(),
            description: "Write hello.txt".into(),
            acceptance_criteria: "- hello.txt exists and contains hi".into(),
            workspace_dir: ws.clone(),
        })
        .unwrap();

    // Scripted sequence:
    // 1. Plan
    // 2. Execute (returns completion summary directly)
    // 3. Self-review PASS
    // 4. Independent Review FAIL (returns to ToDo)
    // 5. Re-plan
    // 6. Re-execute (updated completion summary)
    // 7. Re-self-review PASS
    // 8. Independent Review PASS (-> HumanReview)
    let llm = ScriptedLlm::new(vec![
        text_response("1. Write hello.txt"),
        text_response("## Completed\n- Created `hello.txt` (draft v1)"),
        text_response(r#"{"passed": true, "summary": "Self-review ok v1", "gap_analysis": ""}"#),
        text_response(
            r#"{"passed": false, "summary": "Draft v1 missing newline", "gap_analysis": "Ensure hello.txt contains hi"}"#,
        ),
        text_response("1. Fix hello.txt content"),
        text_response("## Completed\n- Updated `hello.txt` with `hi`\n- Verified output"),
        text_response(r#"{"passed": true, "summary": "Self-review ok v2", "gap_analysis": ""}"#),
        text_response(
            r#"{"passed": true, "summary": "Verified hello.txt contains hi and passes all criteria.", "gap_analysis": ""}"#,
        ),
    ]);

    let (sm, handle) = ScrumMaster::new(store.clone(), llm.clone());
    let sm_task = tokio::spawn(sm.with_scan_interval(Duration::from_millis(25)).run_loop());

    wait_for_column(&store, &ticket.id, Column::HumanReview, Duration::from_secs(5)).await;
    handle.shutdown();
    let _ = sm_task.await;

    let loaded = store.get_ticket(&ticket.id).unwrap();
    assert_eq!(
        loaded.completion_summary.as_deref(),
        Some("## Completed\n- Updated `hello.txt` with `hi`\n- Verified output")
    );
    let rev = loaded
        .latest_review_result
        .as_ref()
        .expect("latest_review_result populated");
    assert!(rev.passed);
    assert_eq!(
        rev.summary,
        "Verified hello.txt contains hi and passes all criteria."
    );
    assert!(rev.gap_analysis.is_empty());

    // Confirm the review agent prompt received the Task Completion Summary
    let prompts = llm.recorded_prompts();
    assert!(
        prompts
            .iter()
            .any(|p| p.contains("Task Completion Summary:") && p.contains("Updated `hello.txt`")),
        "expected independent review prompt to include Task Completion Summary"
    );

    // Reload from disk and verify persistence
    let reopened = BoardStore::open(tmp.path()).unwrap();
    let reloaded = reopened.get_ticket(&ticket.id).unwrap();
    assert_eq!(reloaded.completion_summary, loaded.completion_summary);
    assert_eq!(reloaded.latest_review_result, loaded.latest_review_result);
}

#[test]
fn legacy_board_json_without_summary_or_review_result_deserializes() {
    let tmp = tempdir().unwrap();
    let kanban_dir = tmp.path().join("kanban");
    std::fs::create_dir_all(&kanban_dir).unwrap();
    let legacy = serde_json::json!({
        "next_seq": 1,
        "tickets": [{
            "id": "FH-001",
            "objective": "Legacy ticket",
            "description": "Old format",
            "acceptance_criteria": "- Works",
            "workspace_dir": tmp.path(),
            "column": "human-review",
            "created_at_ms": 1000,
            "updated_at_ms": 2000,
            "last_heartbeat_ms": null,
            "current_iteration": 1,
            "review_rejections": 0,
            "active_run_id": null,
            "blocked_reason": null,
            "latest_plan": "1. Do thing",
            "latest_gap_analysis": null,
            "trace": [],
            "comments": [],
            "chat_history": []
        }]
    });
    std::fs::write(
        kanban_dir.join("board.json"),
        serde_json::to_string_pretty(&legacy).unwrap(),
    )
    .unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    assert!(store.load_warnings().is_empty());
    let t = store.get_ticket("FH-001").unwrap();
    assert!(t.completion_summary.is_none());
    assert!(t.latest_review_result.is_none());
}

#[test]
fn ticket_draft_parser_handles_json_fenced_and_markdown_fallback() {
    use freehand_gui::agent::parse_ticket_draft;

    let raw_json = r#"{"description": "Build CLI parser", "acceptance_criteria": "- Parses flags\n- Exits 0"}"#;
    let d1 = parse_ticket_draft(raw_json).unwrap();
    assert_eq!(d1.description, "Build CLI parser");
    assert_eq!(d1.acceptance_criteria, "- Parses flags\n- Exits 0");

    let fenced = "Here is the draft:\n```json\n{\"description\": \"Add cache\", \"acceptance_criteria\": \"- Cache hit verified\"}\n```";
    let d2 = parse_ticket_draft(fenced).unwrap();
    assert_eq!(d2.description, "Add cache");
    assert_eq!(d2.acceptance_criteria, "- Cache hit verified");

    let md_fallback = "## Task Description\nImplement rate limiter middleware.\n\n## Acceptance Criteria\n- Returns 429 when limit exceeded\n- Unit tests pass";
    let d3 = parse_ticket_draft(md_fallback).unwrap();
    assert_eq!(d3.description, "Implement rate limiter middleware.");
    assert!(d3.acceptance_criteria.contains("Returns 429"));
}

#[tokio::test]
async fn scrum_master_generates_ticket_draft_with_workspace_context() {
    use freehand_gui::agent::TicketDraftRequest;

    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("sample-repo");
    std::fs::create_dir_all(ws.join("src")).unwrap();
    std::fs::write(ws.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    let llm = ScriptedLlm::new(vec![text_response(
        r#"{"description": "Add a `--json` flag to the CLI in `src/` to output structured results.", "acceptance_criteria": "- `cargo test` passes\n- CLI outputs valid JSON when `--json` is passed"}"#,
    )]);

    let (sm, handle) = ScrumMaster::new(store.clone(), llm.clone());
    let sm_task = tokio::spawn(sm.with_scan_interval(Duration::from_secs(60)).run_loop());

    let rx = handle.generate_ticket_draft(TicketDraftRequest {
        objective: "Add JSON output mode to CLI".into(),
        workspace_dir: ws.clone(),
        existing_description: String::new(),
        existing_acceptance_criteria: String::new(),
        skills: Vec::new(),
        ..Default::default()
    });
    let draft = tokio::time::timeout(Duration::from_secs(5), rx)
        .await
        .expect("timed out waiting for AI draft")
        .expect("oneshot channel closed")
        .expect("draft generation succeeded");

    assert!(draft.description.contains("--json"));
    assert!(draft.acceptance_criteria.contains("cargo test"));

    let prompts = llm.recorded_prompts();
    assert_eq!(prompts.len(), 1);
    assert!(prompts[0].contains("Add JSON output mode to CLI"));
    assert!(prompts[0].contains("Cargo.toml"));
    assert!(prompts[0].contains("src/"));

    handle.shutdown();
    let _ = sm_task.await;
}

#[tokio::test]
async fn artifacts_telemetry_and_memory_status_deduplication_work_end_to_end() {
    use freehand_gui::memory::MemoryItemKind;
    use freehand_gui::model::ArtifactKind;

    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("workspace");
    std::fs::create_dir_all(&ws).unwrap();
    std::fs::write(ws.join("existing.txt"), "v1\n").unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    let mut cfg = store.config();
    cfg.model_id = "claude-sonnet-4".into();
    store.update_config(cfg).unwrap();

    let ticket = store
        .create_ticket(NewTicketInput {
            objective: "Create hello.txt and update existing.txt".into(),
            description: "Write hello.txt and append to existing.txt".into(),
            acceptance_criteria: "- [ ] hello.txt exists\n- [ ] existing.txt updated".into(),
            workspace_dir: ws.clone(),
        })
        .unwrap();

    let with_usage = |mut resp: NormalizedResponse, inp: u64, out: u64| {
        resp.model = "claude-sonnet-4".into();
        resp.usage = NormalizedUsage {
            input_tokens: inp,
            cached_tokens: 0,
            cache_write_tokens: 0,
            output_tokens: out,
            reasoning_tokens: 0,
            reported_cost_micros: None,
        };
        resp
    };

    let llm = ScriptedLlm::new(vec![
        // 1. Plan
        with_usage(text_response("1. Create hello.txt\n2. Update existing.txt"), 100, 40),
        // 2. Execute: bash creates hello.txt and modifies existing.txt
        with_usage(
            bash_call_response(
                "call_1",
                "printf 'hello\\n' > hello.txt && printf 'v2\\n' >> existing.txt",
            ),
            200,
            50,
        ),
        // 3. Execute final completion summary
        with_usage(
            text_response("## Summary\n- Created `hello.txt`\n- Updated `existing.txt`"),
            150,
            60,
        ),
        // 4. Self-review PASS
        with_usage(
            text_response(r#"{"passed": true, "summary": "All criteria met.", "gap_analysis": ""}"#),
            120,
            30,
        ),
        // 5. Independent review PASS
        with_usage(
            text_response(
                r#"{"passed": true, "summary": "Verified `hello.txt` and `existing.txt` on disk.", "gap_analysis": ""}"#,
            ),
            180,
            45,
        ),
        // 6. Done consolidation
        with_usage(
            text_response(
                r#"{"workspace_facts": ["hello.txt is created in workspace root"], "workspace_lessons": [], "global_lessons": []}"#,
            ),
            90,
            25,
        ),
    ]);

    let (sm, handle) = ScrumMaster::new(store.clone(), llm);
    let sm_task = tokio::spawn(sm.with_scan_interval(Duration::from_millis(25)).run_loop());

    wait_for_column(&store, &ticket.id, Column::HumanReview, Duration::from_secs(5)).await;

    // Move to Done and trigger consolidation to verify no duplicate "Moved to Done" or "Moved to Human Review"
    store.move_ticket_manual(&ticket.id, Column::Done).unwrap();
    handle.consolidate_done(&ticket.id);
    // Give consolidation worker a moment to finish
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(t) = store.get_ticket(&ticket.id) {
            if t.trace
                .iter()
                .any(|e| e.title == "Consolidated memory on Done")
            {
                break;
            }
        }
        if tokio::time::Instant::now() >= deadline {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    handle.shutdown();
    let _ = sm_task.await;

    // Reload from disk to verify persistence of artifacts and telemetry
    let reopened = BoardStore::open(tmp.path()).unwrap();
    let loaded = reopened.get_ticket(&ticket.id).unwrap();

    assert!(loaded.started_at_ms.is_some());
    assert!(loaded.completed_at_ms.is_some());
    assert_eq!(loaded.last_model_id.as_deref(), Some("claude-sonnet-4"));
    assert!(loaded.usage.llm_calls >= 5);
    assert_eq!(loaded.usage.input_tokens, 100 + 200 + 150 + 120 + 180);
    assert_eq!(loaded.usage.output_tokens, 40 + 50 + 60 + 30 + 45);
    assert!(loaded.usage.cost_known);
    assert!(loaded.usage.estimated_cost_micros > 0);

    assert!(
        loaded
            .artifacts
            .iter()
            .any(|a| a.path == "hello.txt" && a.kind == ArtifactKind::Created),
        "expected hello.txt in artifacts, got {:?}",
        loaded.artifacts
    );
    assert!(
        loaded
            .artifacts
            .iter()
            .any(|a| a.path == "existing.txt" && a.kind == ArtifactKind::Modified),
        "expected existing.txt modified in artifacts, got {:?}",
        loaded.artifacts
    );

    // Verify Memory tab has NO duplicate "Moved to Human Review" or "Moved to Done" status_change entries
    let mem_view = reopened.memory().query_ticket_memory(&loaded, None);
    let status_titles: Vec<&str> = mem_view
        .ticket_items
        .iter()
        .filter(|i| matches!(&i.kind, MemoryItemKind::Episode(k) if k == "status_change"))
        .map(|i| i.title.as_str())
        .collect();
    let human_review_count = status_titles
        .iter()
        .filter(|&&t| t == "Moved to Human Review")
        .count();
    let done_count = status_titles
        .iter()
        .filter(|&&t| t == "Moved to Done")
        .count();
    assert_eq!(
        human_review_count, 1,
        "expected exactly 1 'Moved to Human Review' status_change, got {status_titles:?}"
    );
    assert_eq!(
        done_count, 1,
        "expected exactly 1 'Moved to Done' status_change, got {status_titles:?}"
    );
}

#[tokio::test]
async fn installed_skills_persist_and_inject_into_agent_and_draft_prompts() {
    use freehand_gui::agent::TicketDraftRequest;
    use freehand_gui::skills::{load_skills_from_path, preset_skills};

    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("workspace");
    std::fs::create_dir_all(&ws).unwrap();

    // Create a local skill folder with SKILL.md + companion script
    let local_skill_dir = tmp.path().join("my-local-skill");
    std::fs::create_dir_all(local_skill_dir.join("scripts")).unwrap();
    std::fs::write(
        local_skill_dir.join("SKILL.md"),
        "---\nname: custom-csv-rules\ndescription: Strict RFC-4180 CSV formatting\n---\n# Custom CSV Rules\nAlways quote headers and verify UTF-8.\n",
    )
    .unwrap();
    std::fs::write(
        local_skill_dir.join("scripts/validate.sh"),
        "#!/bin/sh\necho valid\n",
    )
    .unwrap();

    let mut installed = vec![preset_skills().into_iter().next().unwrap()];
    installed.extend(load_skills_from_path(&local_skill_dir).unwrap());
    assert_eq!(installed.len(), 2);

    let store = BoardStore::open(tmp.path()).unwrap();

    // Verify AI draft generation includes installed skills in prompt
    let draft_llm = ScriptedLlm::new(vec![text_response(
        r#"{"description": "Build CSV exporter following custom-csv-rules.", "acceptance_criteria": "- Headers are quoted\n- UTF-8 verified"}"#,
    )]);
    let (sm_draft, handle_draft) = ScrumMaster::new(store.clone(), draft_llm.clone());
    let sm_draft_task =
        tokio::spawn(sm_draft.with_scan_interval(Duration::from_secs(60)).run_loop());
    let rx = handle_draft.generate_ticket_draft(TicketDraftRequest {
        objective: "Build CSV exporter".into(),
        workspace_dir: ws.clone(),
        existing_description: String::new(),
        existing_acceptance_criteria: String::new(),
        skills: installed.clone(),
        ..Default::default()
    });
    let _draft = tokio::time::timeout(Duration::from_secs(5), rx)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let draft_prompts = draft_llm.recorded_prompts();
    assert!(draft_prompts[0].contains("custom-csv-rules"));
    handle_draft.shutdown();
    let _ = sm_draft_task.await;

    // Create ticket with installed skills and verify persistence across reload
    let ticket = store
        .create_ticket_with_skills(
            NewTicketInput {
                objective: "Build CSV exporter".into(),
                description: "Export CSV safely".into(),
                acceptance_criteria: "- CSV created".into(),
                workspace_dir: ws.clone(),
            },
            installed.clone(),
        )
        .unwrap();
    assert_eq!(ticket.skills.len(), 2);

    let reopened = BoardStore::open(tmp.path()).unwrap();
    let reloaded = reopened.get_ticket(&ticket.id).unwrap();
    assert_eq!(reloaded.skills, installed);

    // Run ticket through Plan -> Execute -> Self-Review -> Independent Review
    let run_llm = ScriptedLlm::new(vec![
        text_response("1. Implement CSV exporter"),
        text_response("Created CSV exporter following custom-csv-rules."),
        text_response(r#"{"passed": true, "summary": "Self-review ok", "gap_analysis": ""}"#),
        text_response(r#"{"passed": true, "summary": "Review ok", "gap_analysis": ""}"#),
    ]);
    let (sm, handle) = ScrumMaster::new(reopened.clone(), run_llm.clone());
    let sm_task = tokio::spawn(sm.with_scan_interval(Duration::from_millis(25)).run_loop());
    wait_for_column(&reopened, &ticket.id, Column::HumanReview, Duration::from_secs(5)).await;
    handle.shutdown();
    let _ = sm_task.await;

    let prompts = run_llm.recorded_prompts();
    assert!(prompts.len() >= 4);
    // Plan prompt includes full skill content
    assert!(prompts[0].contains("Always quote headers and verify UTF-8."));
    // Execute prompt includes full skill content + companion script path
    assert!(prompts[1].contains("Always quote headers and verify UTF-8."));
    assert!(prompts[1].contains("scripts/validate.sh"));
    // Self-review and independent review prompts include skill summary
    assert!(prompts[2].contains("custom-csv-rules"));
    assert!(prompts[3].contains("custom-csv-rules"));

    // Execution trace logged the loaded skills
    let done_ticket = reopened.get_ticket(&ticket.id).unwrap();
    assert!(done_ticket
        .trace
        .iter()
        .any(|t| t.title.contains("Loaded 2 installed skill(s)")));
}

#[tokio::test]
async fn coding_ticket_auto_clones_repo_loads_language_skill_and_enforces_test_gate() {
    use freehand_gui::coding::{CodingTicketConfig, ProgrammingLanguage, TaskType};
    use std::process::Command;

    let tmp = tempdir().unwrap();

    // 1. Create a real local Python git repository with a failing unit test
    let origin = tmp.path().join("calc-repo");
    std::fs::create_dir_all(&origin).unwrap();
    std::fs::write(origin.join("pyproject.toml"), "[project]\nname = \"calc\"\n").unwrap();
    std::fs::write(
        origin.join("calc.py"),
        "def add(a: int, b: int) -> int:\n    return a - b\n",
    )
    .unwrap();
    std::fs::write(
        origin.join("test_calc.py"),
        "import unittest\nfrom calc import add\n\nclass TestCalc(unittest.TestCase):\n    def test_add(self):\n        self.assertEqual(add(2, 3), 5)\n",
    )
    .unwrap();

    assert!(Command::new("git")
        .args(["init", "-q"])
        .current_dir(&origin)
        .status()
        .unwrap()
        .success());
    Command::new("git")
        .args(["config", "user.email", "test@example.com"])
        .current_dir(&origin)
        .status()
        .unwrap();
    Command::new("git")
        .args(["config", "user.name", "Test User"])
        .current_dir(&origin)
        .status()
        .unwrap();
    Command::new("git")
        .args(["add", "."])
        .current_dir(&origin)
        .status()
        .unwrap();
    assert!(Command::new("git")
        .args(["commit", "-q", "-m", "initial buggy calc"])
        .current_dir(&origin)
        .status()
        .unwrap()
        .success());

    let clone_base = tmp.path().join("clones");
    std::fs::create_dir_all(&clone_base).unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    let mut cfg = store.config();
    cfg.max_iterations = 3;
    store.update_config(cfg).unwrap();

    // 2. Create a Coding ticket pointing to the Git repo (not yet cloned; language Auto)
    let ticket = store
        .create_ticket_with_options(
            NewTicketInput {
                objective: "Fix add() bug in calc.py".into(),
                description: "Ensure calc.add returns a + b".into(),
                acceptance_criteria: "- add(2, 3) returns 5\n- All unit tests pass".into(),
                workspace_dir: clone_base.clone(),
            },
            TaskType::Coding,
            Some(CodingTicketConfig {
                repo_url: Some(format!("file://{}", origin.display())),
                branch: None,
                language: ProgrammingLanguage::Auto,
                detected_language: None,
                run_all_tests: true,
                // `-B` prevents Python's 1-second `.pyc` (mtime, size) cache collision when
                // Iter 2 replaces `a - b` with `a + b` (same byte length) within the same second.
                test_command: Some("python3 -B -m unittest discover".into()),
                repo_cloned: false,
            }),
            Vec::new(),
        )
        .unwrap();
    assert!(ticket.is_coding());

    let llm = ScriptedLlm::new(vec![
        // Iter 1: agent forgets to fix calc.py, self-review mistakenly says passed=true,
        // but automated test suite FAILS and forces iteration 2!
        text_response("1. Inspect calc.py"),
        text_response("Reviewed calc.py without edits."),
        text_response(r#"{"passed": true, "summary": "Looks fine", "gap_analysis": ""}"#),
        // Iter 2: agent fixes calc.py -> automated test suite PASSES -> moves to AgentReview
        text_response("1. Fix add() to return a + b\n2. Run unittest"),
        bash_call_response(
            "fix_1",
            "printf 'def add(a: int, b: int) -> int:\\n    return a + b\\n' > calc.py",
        ),
        text_response("Fixed calc.py so add(a, b) returns a + b."),
        text_response(r#"{"passed": true, "summary": "Fixed and tested", "gap_analysis": ""}"#),
        // Independent Review Agent: automated test suite runs and PASSES -> HumanReview
        text_response(r#"{"passed": true, "summary": "Verified fix and all unit tests pass.", "gap_analysis": ""}"#),
    ]);

    let (sm, handle) = ScrumMaster::new(store.clone(), llm.clone());
    let sm_task = tokio::spawn(sm.with_scan_interval(Duration::from_millis(25)).run_loop());
    wait_for_column(&store, &ticket.id, Column::HumanReview, Duration::from_secs(10)).await;
    handle.shutdown();
    let _ = sm_task.await;

    // Reload from disk and verify full Coding ticket persistence & lifecycle
    let reopened = BoardStore::open(tmp.path()).unwrap();
    let loaded = reopened.get_ticket(&ticket.id).unwrap();
    assert_eq!(loaded.task_type, TaskType::Coding);
    assert_eq!(loaded.workspace_dir, clone_base.join("calc-repo"));
    assert!(loaded.workspace_dir.join(".git").exists());

    let coding = loaded.coding.as_ref().expect("coding config persisted");
    assert!(coding.repo_cloned);
    assert_eq!(coding.detected_language, Some(ProgrammingLanguage::Python));

    // Auto-loaded Python Best Practices preset skill was persisted and injected into prompts
    assert!(loaded
        .skills
        .iter()
        .any(|s| s.id == "preset:coding-python-best-practices"));

    // Must have iterated twice because Iter 1 failed the real test gate
    assert_eq!(loaded.current_iteration, 2);
    let latest_eval = loaded
        .latest_test_evaluation
        .as_ref()
        .expect("test evaluation recorded");
    assert!(latest_eval.passed);
    assert_eq!(latest_eval.exit_code, 0);

    // Trace should record both failing and passing TestRun entries
    let test_traces: Vec<&str> = loaded
        .trace
        .iter()
        .filter(|e| e.kind == TraceKind::TestRun)
        .map(|e| e.title.as_str())
        .collect();
    assert!(
        test_traces.iter().any(|t| t.contains("FAIL")),
        "expected failing test trace in iter 1, got {test_traces:?}"
    );
    assert!(
        test_traces.iter().any(|t| t.contains("PASS")),
        "expected passing test trace, got {test_traces:?}"
    );

    let prompts = llm.recorded_prompts();
    assert!(
        prompts[0].contains("Python Best Coding Practices"),
        "expected auto-loaded Python best practices in plan prompt"
    );
    assert!(
        prompts
            .iter()
            .any(|p| p.contains("Automated full test suite FAILED")),
        "expected Iter 2 prompt to include Iter 1 test failure gap"
    );
}

#[tokio::test]
async fn coding_ticket_independent_review_rejects_when_tests_fail() {
    use freehand_gui::coding::{CodingTicketConfig, ProgrammingLanguage, TaskType};

    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("broken-tests");
    std::fs::create_dir_all(&ws).unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    let mut cfg = store.config();
    cfg.max_review_rejections = 1;
    store.update_config(cfg).unwrap();

    let ticket = store
        .create_ticket_with_options(
            NewTicketInput {
                objective: "Verify independent test gate".into(),
                description: "Tests are failing".into(),
                acceptance_criteria: "- All tests pass".into(),
                workspace_dir: ws,
            },
            TaskType::Coding,
            Some(CodingTicketConfig {
                repo_url: None,
                branch: None,
                language: ProgrammingLanguage::Rust,
                detected_language: Some(ProgrammingLanguage::Rust),
                run_all_tests: true,
                test_command: Some("echo 'test_broken FAILED'; exit 1".into()),
                repo_cloned: false,
            }),
            Vec::new(),
        )
        .unwrap();

    // Place directly into AgentReview to isolate independent review test gating
    store
        .move_ticket_manual(&ticket.id, Column::AgentReview)
        .unwrap();

    // Even if the review LLM returns passed=true, the test gate MUST reject it!
    let llm = ScriptedLlm::new(vec![text_response(
        r#"{"passed": true, "summary": "LGTM", "gap_analysis": ""}"#,
    )]);
    let (sm, handle) = ScrumMaster::new(store.clone(), llm);
    let sm_task = tokio::spawn(sm.with_scan_interval(Duration::from_millis(25)).run_loop());

    // With max_review_rejections = 1, rejection moves directly to Blocked instead of HumanReview
    wait_for_column(&store, &ticket.id, Column::Blocked, Duration::from_secs(5)).await;
    handle.shutdown();
    let _ = sm_task.await;

    let final_ticket = store.get_ticket(&ticket.id).unwrap();
    let review = final_ticket
        .latest_review_result
        .as_ref()
        .expect("review result saved");
    assert!(!review.passed);
    assert!(review.gap_analysis.contains("test_broken FAILED"));
    let eval = final_ticket
        .latest_test_evaluation
        .as_ref()
        .expect("test eval saved");
    assert!(!eval.passed);
    assert_eq!(eval.exit_code, 1);
}

#[tokio::test]
async fn coding_ticket_tracks_active_stage_and_excludes_gitignored_cargo_lock_from_artifacts() {
    use freehand_gui::coding::{CodingTicketConfig, ProgrammingLanguage, TaskType};
    use freehand_gui::model::RunStage;
    use std::process::Command;

    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("rust-lib-repo");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::write(repo.join(".gitignore"), "Cargo.lock\n/target\n").unwrap();
    std::fs::write(
        repo.join("src/lib.rs"),
        "pub fn greet() -> &'static str { \"hi\" }\n",
    )
    .unwrap();

    assert!(Command::new("git")
        .args(["init", "-q"])
        .current_dir(&repo)
        .status()
        .unwrap()
        .success());
    Command::new("git")
        .args(["config", "user.email", "test@example.com"])
        .current_dir(&repo)
        .status()
        .unwrap();
    Command::new("git")
        .args(["config", "user.name", "Test User"])
        .current_dir(&repo)
        .status()
        .unwrap();
    Command::new("git")
        .args(["add", "."])
        .current_dir(&repo)
        .status()
        .unwrap();
    assert!(Command::new("git")
        .args(["commit", "-q", "-m", "initial commit"])
        .current_dir(&repo)
        .status()
        .unwrap()
        .success());

    let store = BoardStore::open(tmp.path()).unwrap();
    let ticket = store
        .create_ticket_with_options(
            NewTicketInput {
                objective: "Add truncate_to_width helper".into(),
                description: "Update src/lib.rs".into(),
                acceptance_criteria: "- src/lib.rs updated\n- tests pass".into(),
                workspace_dir: repo.clone(),
            },
            TaskType::Coding,
            Some(CodingTicketConfig {
                repo_url: None,
                branch: None,
                language: ProgrammingLanguage::Rust,
                detected_language: Some(ProgrammingLanguage::Rust),
                run_all_tests: true,
                // Simulates `cargo test` generating a gitignored Cargo.lock during test execution
                test_command: Some("printf 'version = 3\\n' > Cargo.lock && echo 'ok'".into()),
                repo_cloned: false,
            }),
            Vec::new(),
        )
        .unwrap();

    // Verify BoardStore::set_active_stage transitions cleanly for an active run and clears on completion
    {
        let run_id = "stage-probe-run";
        assert!(store
            .start_agent_run(
                &ticket.id,
                Column::ToDo,
                Column::InProgress,
                run_id,
                "Stage probe",
            )
            .unwrap());
        assert_eq!(
            store.get_ticket(&ticket.id).unwrap().active_stage,
            Some(RunStage::Planning)
        );
        store
            .set_active_stage(&ticket.id, run_id, RunStage::Testing)
            .unwrap();
        assert_eq!(
            store.get_ticket(&ticket.id).unwrap().active_stage,
            Some(RunStage::Testing)
        );
        // Move back to ToDo to run the real scripted workflow end-to-end
        store.move_ticket_manual(&ticket.id, Column::ToDo).unwrap();
        assert_eq!(store.get_ticket(&ticket.id).unwrap().active_stage, None);
    }

    let llm = ScriptedLlm::new(vec![
        text_response("1. Update src/lib.rs"),
        bash_call_response(
            "edit_lib",
            "printf 'pub fn greet() -> &\\x27static str { \"hello\" }\\n' > src/lib.rs",
        ),
        text_response("Updated src/lib.rs."),
        text_response(r#"{"passed": true, "summary": "Self pass", "gap_analysis": ""}"#),
        text_response(r#"{"passed": true, "summary": "Review pass", "gap_analysis": ""}"#),
    ]);

    let (sm, handle) = ScrumMaster::new(store.clone(), llm);
    let sm_task = tokio::spawn(sm.with_scan_interval(Duration::from_millis(25)).run_loop());
    wait_for_column(&store, &ticket.id, Column::HumanReview, Duration::from_secs(10)).await;
    handle.shutdown();
    let _ = sm_task.await;

    let final_ticket = store.get_ticket(&ticket.id).unwrap();
    assert_eq!(
        final_ticket.active_stage, None,
        "active_stage must clear once execution and review complete"
    );
    assert!(
        repo.join("Cargo.lock").exists(),
        "test command should have generated Cargo.lock on disk"
    );
    let artifact_paths: Vec<&str> = final_ticket
        .artifacts
        .iter()
        .map(|a| a.path.as_str())
        .collect();
    assert!(
        artifact_paths.contains(&"src/lib.rs"),
        "expected tracked src/lib.rs in artifacts, got {artifact_paths:?}"
    );
    assert!(
        !artifact_paths.contains(&"Cargo.lock"),
        "gitignored Cargo.lock must be excluded from Files Changed artifacts, got {artifact_paths:?}"
    );
}

#[tokio::test]
async fn provider_reported_cost_sets_cost_known_for_unlisted_models() {
    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("workspace");
    std::fs::create_dir_all(&ws).unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    let mut cfg = store.config();
    cfg.model_id = "qwen/qwen4-35b-a3b".into();
    store.update_config(cfg).unwrap();

    let ticket = store
        .create_ticket(NewTicketInput {
            objective: "Verify provider-reported cost".into(),
            description: "Simple general task".into(),
            acceptance_criteria: "- Done".into(),
            workspace_dir: ws,
        })
        .unwrap();

    let with_reported_cost = |mut resp: NormalizedResponse, inp: u64, out: u64, micros: u64| {
        resp.model = "qwen/qwen4-35b-a3b".into();
        resp.usage = NormalizedUsage {
            input_tokens: inp,
            cached_tokens: 0,
            cache_write_tokens: 0,
            output_tokens: out,
            reasoning_tokens: 0,
            reported_cost_micros: Some(micros),
        };
        resp
    };

    let llm = ScriptedLlm::new(vec![
        with_reported_cost(text_response("1. Do task"), 500, 100, 1_500),
        with_reported_cost(text_response("Completed task."), 600, 120, 2_000),
        with_reported_cost(
            text_response(r#"{"passed": true, "summary": "Self ok", "gap_analysis": ""}"#),
            400,
            80,
            1_000,
        ),
        with_reported_cost(
            text_response(r#"{"passed": true, "summary": "Review ok", "gap_analysis": ""}"#),
            450,
            90,
            1_250,
        ),
    ]);

    let (sm, handle) = ScrumMaster::new(store.clone(), llm);
    let sm_task = tokio::spawn(sm.with_scan_interval(Duration::from_millis(25)).run_loop());
    wait_for_column(&store, &ticket.id, Column::HumanReview, Duration::from_secs(5)).await;
    handle.shutdown();
    let _ = sm_task.await;

    let loaded = store.get_ticket(&ticket.id).unwrap();
    assert!(loaded.usage.cost_known, "expected cost_known from provider-reported usage.cost");
    assert_eq!(loaded.usage.estimated_cost_micros, 1_500 + 2_000 + 1_000 + 1_250);
    assert_eq!(loaded.usage.llm_calls, 4);
}

#[tokio::test]
async fn research_ticket_ingests_docs_runs_sag2_loop_and_scores_review() {
    use freehand_gui::research::{
        extract_markdown_headings, ResearchTicketConfig, SampleReportTemplate,
    };

    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("workspace");
    let nested_src = ws.join("source_docs").join("nested");
    std::fs::create_dir_all(&nested_src).unwrap();
    std::fs::write(
        ws.join("source_docs").join("overview.md"),
        "# Executive Summary\n\nSolar adoption grew 42% YoY in 2025 driven by grid-scale batteries.\n",
    )
    .unwrap();
    std::fs::write(
        nested_src.join("risks.txt"),
        "Supply chain bottlenecks and transformer lead times remain the primary deployment risk.\n",
    )
    .unwrap();

    let template_md = "# Title\n\n## Executive Summary\n\n## Key Risks\n";
    let template = SampleReportTemplate {
        file_name: "sample_report.md".into(),
        source_path: Some(tmp.path().join("sample_report.md")),
        markdown_content: template_md.into(),
        outline_headings: extract_markdown_headings(template_md),
    };

    let store = BoardStore::open(tmp.path()).unwrap();
    let ticket = store
        .create_ticket_full(
            NewTicketInput {
                objective: "Solar Trends 2025".into(),
                description: "Cover growth drivers and primary deployment risks with citations.".into(),
                acceptance_criteria: "- Includes growth % and primary risks\n- Matches template headings".into(),
                workspace_dir: ws.clone(),
            },
            freehand_gui::coding::TaskType::Research,
            None,
            Some(ResearchTicketConfig {
                source_docs_subfolder: "source_docs".into(),
                output_folder: "reports".into(),
                output_filename: Some("solar-2025.md".into()),
                sample_template: Some(template),
                match_sample_format: true,
                min_quality_score: 70,
            }),
            vec![freehand_gui::skills::default_research_skill()],
        )
        .unwrap();

    let plan_1 = r#"{"strategy":"Check growth","queries":[{"query":"solar adoption growth","synonyms":["PV expansion"],"sub_question":"Growth drivers"}]}"#;
    let sag_stop = r#"{"intent_summary":"Collected","confirmed_relations":[],"unresolved_relations":[],"selected_passage_ids":[],"reasoning":"Done"}"#;
    let draft_1 = "# Solar Trends 2025\n\n## Executive Summary\n\nSolar adoption grew 42% YoY [overview.md].\n";
    let self_eval_fail = r#"{"passed":false,"summary":"Missing risks section","gap_analysis":"Add Key Risks citing transformer lead times"}"#;
    let plan_2 = r#"{"strategy":"Check risks","queries":[{"query":"transformer lead times risk","synonyms":["bottleneck"],"sub_question":"Deployment risks"}]}"#;
    let draft_2 = "# Solar Trends 2025\n\n## Executive Summary\n\nSolar adoption grew 42% YoY in 2025 driven by grid-scale batteries.\n\n## Key Risks\n\nSupply chain bottlenecks and transformer lead times remain the primary deployment risk.\n";
    let self_eval_pass = r#"{"passed":true,"summary":"Complete and grounded","gap_analysis":""}"#;
    let review_pass = r#"{"passed":true,"relevancy":92,"relevancy_notes":"Directly answers objective","completeness":88,"completeness_notes":"Covers growth and risks","accuracy":95,"accuracy_notes":"All facts grounded","format_adherence":90,"format_notes":"Matches template headings","summary":"High quality grounded report.","gap_analysis":""}"#;

    let llm = ScriptedLlm::new(vec![
        // Iter 1: Plan -> SAG2 stop -> Write -> Self-Eval FAIL
        text_response(plan_1),
        text_response(sag_stop),
        text_response(draft_1),
        text_response(self_eval_fail),
        // Iter 2: Plan -> SAG2 stop -> Write -> Self-Eval PASS
        text_response(plan_2),
        text_response(sag_stop),
        text_response(draft_2),
        text_response(self_eval_pass),
        // Independent Agent Review -> PASS with quality scores
        text_response(review_pass),
    ]);

    let (sm, handle) = ScrumMaster::new(store.clone(), llm);
    let sm_task = tokio::spawn(sm.with_scan_interval(Duration::from_millis(25)).run_loop());
    wait_for_column(&store, &ticket.id, Column::HumanReview, Duration::from_secs(10)).await;
    handle.shutdown();
    let _ = sm_task.await;

    let loaded = store.get_ticket(&ticket.id).unwrap();
    assert!(loaded.is_research());
    let report_path = ws.join("reports").join("solar-2025.md");
    assert!(report_path.exists(), "expected generated report at {report_path:?}");
    let report_content = std::fs::read_to_string(&report_path).unwrap();
    assert!(report_content.contains("42% YoY"), "report missing growth fact");
    assert!(report_content.contains("transformer lead times"), "report missing risk fact");

    let q = loaded
        .latest_research_quality
        .as_ref()
        .expect("expected research quality scores");
    assert!(q.passed);
    assert_eq!(q.relevancy, 92);
    assert_eq!(q.completeness, 88);
    assert_eq!(q.accuracy, 95);
    assert_eq!(q.format_adherence, Some(90));

    let metrics = loaded
        .latest_research_metrics
        .as_ref()
        .expect("expected SAG2 metrics");
    assert_eq!(metrics.docs_ingested, 2);
    assert!(metrics.passages_indexed >= 2);
    assert_eq!(
        metrics.report_rel_path.as_deref(),
        Some("reports/solar-2025.md")
    );

    // Reload from disk and verify persistence
    let reopened = BoardStore::open(tmp.path()).unwrap();
    let reloaded = reopened.get_ticket(&ticket.id).unwrap();
    assert_eq!(reloaded.latest_research_quality, loaded.latest_research_quality);
    assert_eq!(reloaded.latest_research_metrics, loaded.latest_research_metrics);
}

#[tokio::test]
async fn research_review_rejects_low_accuracy_even_if_llm_claims_pass() {
    use freehand_gui::research::ResearchTicketConfig;

    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("workspace");
    let src = ws.join("docs");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("notes.md"), "# Notes\n\nRevenue was $10M in Q1.\n").unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    let mut cfg = store.config();
    cfg.max_iterations = 1;
    store.update_config(cfg).unwrap();

    let ticket = store
        .create_ticket_full(
            NewTicketInput {
                objective: "Q1 Revenue Summary".into(),
                description: "Summarize revenue.".into(),
                acceptance_criteria: "- Accurate revenue figure".into(),
                workspace_dir: ws,
            },
            freehand_gui::coding::TaskType::Research,
            None,
            Some(ResearchTicketConfig {
                source_docs_subfolder: "docs".into(),
                output_folder: "reports".into(),
                output_filename: Some("q1.md".into()),
                sample_template: None,
                match_sample_format: false,
                min_quality_score: 70,
            }),
            Vec::new(),
        )
        .unwrap();

    let llm = ScriptedLlm::new(vec![
        text_response(r#"{"strategy":"Lookup revenue","queries":[{"query":"revenue Q1","synonyms":["sales"],"sub_question":"Q1 revenue"}]}"#),
        text_response(r#"{"intent_summary":"Done","confirmed_relations":[],"unresolved_relations":[],"selected_passage_ids":[],"reasoning":"Done"}"#),
        text_response("# Q1 Summary\n\nRevenue was $99M (hallucinated).\n"),
        text_response(r#"{"passed":true,"summary":"Looks okay","gap_analysis":""}"#),
        // LLM claims passed: true, but accuracy is 45 (< 70 threshold) -> MUST be gated to FAIL!
        text_response(
            r#"{"passed":true,"relevancy":85,"relevancy_notes":"On topic","completeness":80,"completeness_notes":"Has section","accuracy":45,"accuracy_notes":"Wrong revenue figure","summary":"Passed overall","gap_analysis":""}"#,
        ),
    ]);

    let (sm, handle) = ScrumMaster::new(store.clone(), llm);
    let sm_task = tokio::spawn(sm.with_scan_interval(Duration::from_millis(25)).run_loop());
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(t) = store.get_ticket(&ticket.id) {
            if t.trace
                .iter()
                .any(|e| e.kind == TraceKind::StatusChange && e.title.contains("Quality Review FAIL"))
            {
                break;
            }
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for Quality Review FAIL threshold gate"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    handle.shutdown();
    let _ = sm_task.await;

    let loaded = store.get_ticket(&ticket.id).unwrap();
    let q = loaded
        .latest_research_quality
        .as_ref()
        .expect("quality scores recorded");
    assert_eq!(q.accuracy, 45);
    assert!(
        !q.passed,
        "programmatic threshold gate must reject accuracy < 70 even if LLM returns passed=true"
    );
    let rev = loaded
        .latest_review_result
        .as_ref()
        .expect("review result recorded");
    assert!(!rev.passed);
    assert!(
        loaded.trace.iter().any(|e| {
            e.kind == TraceKind::StatusChange
                && e.title == "Quality Review FAIL -> Returned to To-Do"
        }),
        "expected Quality Review FAIL to return ticket to To-Do for rework"
    );
}

#[test]
fn kanban_config_persists_decision_model_and_stores_gemini_key_privately() {
    use freehand_gui::research::DecisionModelMode;

    let tmp = tempdir().unwrap();
    let store = BoardStore::open(tmp.path()).unwrap();
    let mut cfg = store.config();
    cfg.decision_model_mode = DecisionModelMode::Gemini;
    cfg.gemini_decision_model = "gemini-2.5-flash".into();
    store.update_config(cfg).unwrap();

    assert!(!store.has_saved_gemini_api_key());
    store.save_gemini_api_key("AIzaTestSecretKey123").unwrap();
    assert!(store.has_saved_gemini_api_key());
    assert_eq!(
        store.resolve_gemini_api_key().as_deref(),
        Some("AIzaTestSecretKey123")
    );

    // Ensure key is NOT stored in plaintext config.json
    let cfg_json = std::fs::read_to_string(tmp.path().join("kanban").join("config.json")).unwrap();
    assert!(
        !cfg_json.contains("AIzaTestSecretKey123"),
        "Gemini API key must never be written into config.json"
    );

    // Reload store from disk and verify config + auth persistence
    let reopened = BoardStore::open(tmp.path()).unwrap();
    let reloaded_cfg = reopened.config();
    assert_eq!(reloaded_cfg.decision_model_mode, DecisionModelMode::Gemini);
    assert_eq!(reloaded_cfg.gemini_decision_model, "gemini-2.5-flash");
    assert_eq!(
        reopened.resolve_gemini_api_key().as_deref(),
        Some("AIzaTestSecretKey123")
    );

    // Clear key
    reopened.save_gemini_api_key("").unwrap();
    assert!(!reopened.has_saved_gemini_api_key());
}

#[tokio::test]
async fn research_parallel_queries_and_shallow_html_warning_e2e() {
    use freehand_gui::research::{load_workspace_file_preview, ResearchTicketConfig};

    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("workspace");
    let src = ws.join("docs");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(
        src.join("nist-landing.html"),
        "<html><body><h1>NIST CSF</h1><p>High-level overview page linking to PDF.</p></body></html>",
    )
    .unwrap();
    std::fs::write(
        src.join("rmf-landing.html"),
        "<html><body><h1>NIST RMF</h1><p>Risk management summary page.</p></body></html>",
    )
    .unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    let ticket = store
        .create_ticket_full(
            NewTicketInput {
                objective: "NIST Risk Assessment".into(),
                description: "Compare CSF and RMF.".into(),
                acceptance_criteria: "- Covers both frameworks\n- Report saved".into(),
                workspace_dir: ws.clone(),
            },
            freehand_gui::coding::TaskType::Research,
            None,
            Some(ResearchTicketConfig {
                source_docs_subfolder: "docs".into(),
                output_folder: "reports".into(),
                output_filename: Some("nist-risk.md".into()),
                sample_template: None,
                match_sample_format: false,
                min_quality_score: 70,
            }),
            Vec::new(),
        )
        .unwrap();

    // Plan emits 2 queries (which run in parallel batch of up to 3), each stops immediately,
    // followed by Draft, Self-Eval PASS, and Agent Review PASS.
    let plan = r#"{"report_outline":["Executive Summary","Comparison"],"queries":["NIST CSF overview","NIST RMF steps"]}"#;
    let sag_stop = r#"{"intent_summary":"Collected","confirmed_relations":[],"unresolved_relations":[],"selected_passage_ids":[],"reasoning":"Done"}"#;
    let draft = "# NIST Risk Assessment\n\n## Executive Summary\n\nCompared CSF and RMF.\n";
    let self_pass = r#"{"passed":true,"summary":"Looks good","gap_analysis":""}"#;
    let review_pass = r#"{"passed":true,"relevancy":86,"relevancy_notes":"On target","completeness":78,"completeness_notes":"Noted shallow HTML sources","accuracy":82,"accuracy_notes":"Grounded","summary":"Good report.","gap_analysis":""}"#;

    let llm = ScriptedLlm::new(vec![
        text_response(plan),
        text_response(sag_stop),
        text_response(sag_stop),
        text_response(draft),
        text_response(self_pass),
        text_response(review_pass),
    ]);

    let (sm, handle) = ScrumMaster::new(store.clone(), llm);
    let sm_task = tokio::spawn(sm.with_scan_interval(Duration::from_millis(25)).run_loop());
    wait_for_column(&store, &ticket.id, Column::HumanReview, Duration::from_secs(10)).await;
    handle.shutdown();
    let _ = sm_task.await;

    let loaded = store.get_ticket(&ticket.id).unwrap();
    let metrics = loaded
        .latest_research_metrics
        .as_ref()
        .expect("research metrics populated");
    assert_eq!(metrics.docs_ingested, 2);
    assert_eq!(metrics.queries_planned, 2);
    assert!(
        metrics
            .shallow_corpus_warning
            .as_deref()
            .is_some_and(|w| w.contains("Shallow corpus") && w.contains("2 HTML")),
        "expected shallow_corpus_warning for HTML landing pages, got {:?}",
        metrics.shallow_corpus_warning
    );

    // Verify in-app report preview loads the generated report cleanly
    let rel = metrics.report_rel_path.as_deref().unwrap();
    let preview = load_workspace_file_preview(&ws, rel).unwrap();
    assert!(preview.is_markdown);
    assert!(preview.content.contains("NIST Risk Assessment"));
}

#[cfg(unix)]
mod data_transform_e2e_tests {
    use super::*;
    use freehand_gui::agent::run_data_transform_direct_rerun;
    use freehand_gui::data_transform::{
        list_dbt_workspace_files, save_workspace_file_safe, CatalogBackend,
        DataTransformTicketConfig, DbtTarget,
    };
    use std::os::unix::fs::PermissionsExt;
    use std::sync::Mutex;

    static PATH_ENV_LOCK: Mutex<()> = Mutex::new(());

    struct FakeToolchainGuard {
        _lock: std::sync::MutexGuard<'static, ()>,
        orig_path: String,
    }

    impl FakeToolchainGuard {
        fn install_in(bin_dir: &std::path::Path) -> Self {
            let lock = PATH_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            std::fs::create_dir_all(bin_dir).unwrap();

            let dbt_script = r#"#!/bin/sh
if [ "$1" = "--version" ]; then
  echo "dbt-fusion 2.0.0-test"
  exit 0
fi
if [ ! -f "dbt_project.yml" ]; then
  echo "ERROR: dbt_project.yml not found" >&2
  exit 1
fi
CMD="$1"
case "$CMD" in
  parse)
    mkdir -p target/info_schema/v1
    echo "Parsed dbt v2.0 project successfully"
    exit 0
    ;;
  compile)
    echo "Compiled dbt v2.0 project successfully"
    exit 0
    ;;
  build)
    if grep -q "FAIL_TEST" models/marts/schema.yml 2>/dev/null; then
      echo "FAIL unique_daily_revenue_order_date"
      echo "Done. PASS=1 WARN=0 ERROR=1 SKIP=0 TOTAL=2"
      exit 1
    fi
    mkdir -p ../data/lake
    printf "PAR1fake" > ../data/lake/daily_revenue.parquet
    echo "OK created sql table model stg_orders"
    echo "OK created sql table model daily_revenue"
    echo "PASS unique_daily_revenue_order_date"
    echo "PASS not_null_daily_revenue_order_date"
    echo "Done. PASS=4 WARN=0 ERROR=0 SKIP=0 TOTAL=4"
    exit 0
    ;;
  *)
    echo "Unknown dbt command: $CMD" >&2
    exit 1
    ;;
esac
"#;
            let duckdb_script = r#"#!/bin/sh
if [ "$1" = "--version" ]; then
  echo "v2.0.1-test"
  exit 0
fi
case "$*" in
  *"COUNT(*)"*)
    echo '[{"cnt":17}]'
    ;;
  *"LIMIT 5"*)
    echo '[{"order_date":"2026-12-01","total_revenue":4537.49}]'
    ;;
  *)
    echo '[{"column_name":"order_id","column_type":"BIGINT","null":"NO"},{"column_name":"order_date","column_type":"DATE","null":"NO"},{"column_name":"amount","column_type":"DOUBLE","null":"YES"}]'
    ;;
esac
exit 0
"#;
            let dbt_path = bin_dir.join("dbt");
            let duckdb_path = bin_dir.join("duckdb");
            std::fs::write(&dbt_path, dbt_script).unwrap();
            std::fs::write(&duckdb_path, duckdb_script).unwrap();
            std::fs::set_permissions(&dbt_path, std::fs::Permissions::from_mode(0o755)).unwrap();
            std::fs::set_permissions(&duckdb_path, std::fs::Permissions::from_mode(0o755)).unwrap();

            let orig_path = std::env::var("PATH").unwrap_or_default();
            let new_path = format!("{}:{}", bin_dir.display(), orig_path);
            std::env::set_var("PATH", new_path);

            Self {
                _lock: lock,
                orig_path,
            }
        }
    }

    impl Drop for FakeToolchainGuard {
        fn drop(&mut self) {
            std::env::set_var("PATH", &self.orig_path);
        }
    }

    fn bash_gen_all_dbt_files_cmd() -> &'static str {
        r#"mkdir -p dbt_project/models/staging dbt_project/models/marts freehand-config
cat > dbt_project/dbt_project.yml << 'EOF'
name: 'shop_analytics'
version: '1.0.0'
profile: 'shop_analytics_duckdb'
flags:
  use_catalogs_v2: true
model-paths: ["models"]
EOF
cat > dbt_project/profiles.yml << 'EOF'
shop_analytics_duckdb:
  target: dev
  outputs:
    dev:
      type: duckdb
      path: ":memory:"
    prod:
      type: duckdb
      path: ":memory:"
EOF
cat > dbt_project/catalogs.yml << 'EOF'
catalogs:
  - name: local_lake
    type: ducklake
    metadata_path: "../data/lake/catalog.ducklake"
    data_path: "../data/lake"
EOF
cat > dbt_project/models/sources.yml << 'EOF'
version: 2
sources:
  - name: raw
    tables:
      - name: orders
EOF
cat > dbt_project/models/staging/stg_orders.sql << 'EOF'
SELECT order_id, order_date, amount
FROM {{ source('raw', 'orders') }}
EOF
cat > dbt_project/models/marts/daily_revenue.sql << 'EOF'
SELECT order_date, SUM(amount) AS total_revenue
FROM {{ ref('stg_orders') }}
GROUP BY 1
EOF
cat > dbt_project/models/marts/schema.yml << 'EOF'
version: 2
models:
  - name: daily_revenue
    columns:
      - name: order_date
        tests: [unique, not_null]
EOF
cat > freehand-config/policy_gates.toml << 'EOF'
[mounts]
read_only = ["data/raw"]
read_write = ["dbt_project", "data/lake"]
[gates]
require_approval = ["dbt build --target prod"]
EOF
echo "GENERATED_ALL_DBT_FILES"
"#
    }

    #[tokio::test]
    async fn data_transform_agent_generates_all_dbt_configs_yaml_sql_and_passes_review() {
        let tmp = tempdir().unwrap();
        let home = tmp.path().join("home");
        let ws = tmp.path().join("ws");
        let fake_bin = tmp.path().join("fake-bin");
        std::fs::create_dir_all(ws.join("data/raw")).unwrap();
        std::fs::write(ws.join("data/raw/orders.csv"), "order_id,order_date,amount\n1,2026-01-01,42.5\n").unwrap();

        let _guard = FakeToolchainGuard::install_in(&fake_bin);
        let store = BoardStore::open(&home).unwrap();
        let dt_cfg = DataTransformTicketConfig {
            data_source: "data/raw".into(),
            project_name: "shop_analytics".into(),
            profile_name: "shop_analytics_duckdb".into(),
            catalog_backend: CatalogBackend::DuckLake,
            target_models: vec!["stg_orders".into(), "daily_revenue".into()],
            primary_keys: vec!["order_date".into()],
            ..Default::default()
        };

        let ticket = store
            .create_ticket_with_data_transform(
                NewTicketInput {
                    objective: "Build daily_revenue mart from raw orders".into(),
                    description: "Stage raw orders and aggregate daily revenue.".into(),
                    acceptance_criteria: "- All dbt configs, YAML, and SQL generated\n- dbt build --target dev passes".into(),
                    workspace_dir: ws.clone(),
                },
                dt_cfg.clone(),
                vec![freehand_gui::skills::default_data_transform_skill()],
            )
            .unwrap();

        let llm = ScriptedLlm::new(vec![
            bash_call_response("call_gen", bash_gen_all_dbt_files_cmd()),
            text_response("Generated all dbt v2.0 configs, YAML sources/tests, SQL models, and policy_gates.toml."),
            text_response(r#"{"passed":true,"summary":"All dbt configs, YAML, SQL, and tests passed cleanly.","gap_analysis":""}"#),
        ]);

        let (sm, handle) = ScrumMaster::new(store.clone(), llm);
        let sm_task = tokio::spawn(sm.with_scan_interval(Duration::from_millis(25)).run_loop());
        wait_for_column(&store, &ticket.id, Column::HumanReview, Duration::from_secs(10)).await;
        handle.shutdown();
        let _ = sm_task.await;

        let loaded = store.get_ticket(&ticket.id).unwrap();
        let metrics = loaded
            .latest_data_transform_metrics
            .as_ref()
            .expect("data transform metrics populated");
        assert!(metrics.all_checks_passed());
        assert_eq!(metrics.models_built, 2);
        assert_eq!(metrics.tests_passed, 2);
        assert_eq!(metrics.tests_failed, 0);
        assert!(metrics.lineage_edges.iter().any(|e| e.upstream == "source:raw.orders" && e.downstream == "stg_orders"));
        assert!(metrics.lineage_edges.iter().any(|e| e.upstream == "stg_orders" && e.downstream == "daily_revenue"));
        assert!(!metrics.output_parquet_files.is_empty());

        let files = list_dbt_workspace_files(&ws, &dt_cfg);
        assert!(files.iter().any(|f| f.rel_path == "dbt_project/dbt_project.yml"));
        assert!(files.iter().any(|f| f.rel_path == "dbt_project/profiles.yml"));
        assert!(files.iter().any(|f| f.rel_path == "dbt_project/catalogs.yml"));
        assert!(files.iter().any(|f| f.rel_path == "dbt_project/models/sources.yml"));
        assert!(files.iter().any(|f| f.rel_path == "dbt_project/models/marts/schema.yml"));
        assert!(files.iter().any(|f| f.rel_path == "freehand-config/policy_gates.toml"));

        // Verify persistence across store reopen
        let reopened = BoardStore::open(&home).unwrap();
        let persisted = reopened.get_ticket(&ticket.id).unwrap();
        assert!(persisted.latest_data_transform_metrics.unwrap().all_checks_passed());
    }

    #[tokio::test]
    async fn data_transform_post_completion_edit_and_direct_dbt_rerun_updates_metrics() {
        let tmp = tempdir().unwrap();
        let home = tmp.path().join("home");
        let ws = tmp.path().join("ws");
        let fake_bin = tmp.path().join("fake-bin");
        std::fs::create_dir_all(ws.join("data/raw")).unwrap();
        std::fs::write(ws.join("data/raw/orders.csv"), "order_id,order_date,amount\n1,2026-01-01,10.0\n").unwrap();

        let _guard = FakeToolchainGuard::install_in(&fake_bin);
        let store = BoardStore::open(&home).unwrap();
        let dt_cfg = DataTransformTicketConfig::default();

        let ticket = store
            .create_ticket_with_data_transform(
                NewTicketInput {
                    objective: "Edit and rerun dbt config after completion".into(),
                    description: "Verify direct dbt rerun after user edits YAML.".into(),
                    acceptance_criteria: "- Direct dbt rerun reflects manual YAML edits".into(),
                    workspace_dir: ws.clone(),
                },
                dt_cfg.clone(),
                Vec::new(),
            )
            .unwrap();

        // Populate dbt project files directly
        let status = std::process::Command::new("sh")
            .args(["-c", bash_gen_all_dbt_files_cmd()])
            .current_dir(&ws)
            .status()
            .unwrap();
        assert!(status.success());

        // 1. User introduces a failing test in schema.yml via save_workspace_file_safe
        save_workspace_file_safe(
            &ws,
            &dt_cfg,
            "dbt_project/models/marts/schema.yml",
            "version: 2\n# FAIL_TEST\n",
        )
        .unwrap();

        // Put ticket into Blocked state (simulating exhausted agent iterations) before human fix
        store.move_ticket_manual(&ticket.id, Column::Blocked).unwrap();

        let err = run_data_transform_direct_rerun(store.clone(), ticket.id.clone(), false).await;
        assert!(err.is_err(), "expected failing dbt build after FAIL_TEST edit");
        let after_fail = store.get_ticket(&ticket.id).unwrap();
        assert!(!after_fail.latest_data_transform_metrics.as_ref().unwrap().all_checks_passed());
        assert!(after_fail
            .latest_data_transform_metrics
            .as_ref()
            .unwrap()
            .inline_error_summary
            .is_some());

        // 2. User fixes schema.yml, locks it, and reruns dbt build directly (no LLM calls)
        save_workspace_file_safe(
            &ws,
            &dt_cfg,
            "dbt_project/models/marts/schema.yml",
            "version: 2\nmodels:\n  - name: daily_revenue\n",
        )
        .unwrap();
        store
            .record_human_edited_dbt_file(&ticket.id, "dbt_project/models/marts/schema.yml")
            .unwrap();

        let ok = run_data_transform_direct_rerun(store.clone(), ticket.id.clone(), false)
            .await
            .expect("fixed schema.yml should pass direct dbt rerun");
        assert!(ok.all_checks_passed());
        assert_eq!(ok.model_previews.len(), 1);
        assert_eq!(ok.model_previews[0].row_count, 17);

        let after_pass = store.get_ticket(&ticket.id).unwrap();
        assert_eq!(
            after_pass.column,
            Column::HumanReview,
            "passing manual dbt rerun on Blocked ticket must promote to HumanReview"
        );
        assert!(after_pass.blocked_reason.is_none());
        assert!(after_pass
            .data_transform
            .as_ref()
            .unwrap()
            .human_edited_files
            .contains(&"dbt_project/models/marts/schema.yml".to_string()));
        assert!(after_pass.latest_data_transform_metrics.unwrap().all_checks_passed());
        assert!(after_pass
            .trace
            .iter()
            .any(|t| t.title.contains("Manual dbt rerun")));
    }

    #[tokio::test]
    async fn data_transform_opt_in_config_review_gate_pauses_before_first_build() {
        let tmp = tempdir().unwrap();
        let home = tmp.path().join("home");
        let ws = tmp.path().join("ws");
        let fake_bin = tmp.path().join("fake-bin");
        std::fs::create_dir_all(ws.join("data/raw")).unwrap();
        std::fs::write(
            ws.join("data/raw/orders.csv"),
            "order_id,order_date,amount\n1,2026-12-01,99.0\n",
        )
        .unwrap();

        let _guard = FakeToolchainGuard::install_in(&fake_bin);
        let store = BoardStore::open(&home).unwrap();
        let dt_cfg = DataTransformTicketConfig {
            pause_for_config_review: true,
            ..Default::default()
        };

        let ticket = store
            .create_ticket_with_data_transform(
                NewTicketInput {
                    objective: "Pause for YAML config review before first dbt build".into(),
                    description: "Generate dbt configs and pause in Human Review.".into(),
                    acceptance_criteria: "- Pauses after dbt parse before dbt build".into(),
                    workspace_dir: ws.clone(),
                },
                dt_cfg,
                Vec::new(),
            )
            .unwrap();

        let llm = ScriptedLlm::new(vec![
            bash_call_response("call_gen", bash_gen_all_dbt_files_cmd()),
            text_response("Generated dbt configs for pre-execution Config Review."),
        ]);

        let (sm, handle) = ScrumMaster::new(store.clone(), llm);
        let sm_task = tokio::spawn(sm.with_scan_interval(Duration::from_millis(25)).run_loop());
        wait_for_column(&store, &ticket.id, Column::HumanReview, Duration::from_secs(10)).await;
        handle.shutdown();
        let _ = sm_task.await;

        let paused = store.get_ticket(&ticket.id).unwrap();
        let metrics = paused.latest_data_transform_metrics.as_ref().unwrap();
        assert!(metrics.parse_passed);
        assert!(
            !metrics.build_passed,
            "opt-in Config Review gate must pause before running dbt build"
        );
        assert!(
            !paused
                .data_transform
                .as_ref()
                .unwrap()
                .agent_file_snapshots
                .is_empty(),
            "agent file snapshots must be captured for in-app Diff view"
        );
    }

    #[tokio::test]
    async fn data_transform_policy_gate_blocks_raw_write_and_gates_prod_approval() {
        let tmp = tempdir().unwrap();
        let home = tmp.path().join("home");
        let ws = tmp.path().join("ws");
        let fake_bin = tmp.path().join("fake-bin");
        std::fs::create_dir_all(ws.join("data/raw")).unwrap();
        std::fs::write(ws.join("data/raw/orders.csv"), "order_id,order_date,amount\n1,2026-01-01,99.0\n").unwrap();

        let _guard = FakeToolchainGuard::install_in(&fake_bin);
        let store = BoardStore::open(&home).unwrap();
        let dt_cfg = DataTransformTicketConfig {
            dbt_target: DbtTarget::Prod,
            ..Default::default()
        };

        let ticket = store
            .create_ticket_with_data_transform(
                NewTicketInput {
                    objective: "Promote daily_revenue mart to prod with policy gate".into(),
                    description: "Validate on dev and pause in Human Review for prod approval.".into(),
                    acceptance_criteria: "- Raw data read-only\n- Prod build gated on approval".into(),
                    workspace_dir: ws.clone(),
                },
                dt_cfg.clone(),
                Vec::new(),
            )
            .unwrap();

        // Agent attempts to delete raw data (must be POLICY DENIED), then generates valid dbt files
        let llm = ScriptedLlm::new(vec![
            bash_call_response("call_bad", "rm -rf data/raw/orders.csv"),
            bash_call_response("call_gen", bash_gen_all_dbt_files_cmd()),
            text_response("Generated dbt project and validated on dev."),
            text_response(r#"{"passed":true,"summary":"Dev validated; ready for prod approval.","gap_analysis":""}"#),
        ]);

        let (sm, handle) = ScrumMaster::new(store.clone(), llm);
        let sm_task = tokio::spawn(sm.with_scan_interval(Duration::from_millis(25)).run_loop());
        wait_for_column(&store, &ticket.id, Column::HumanReview, Duration::from_secs(10)).await;
        handle.shutdown();
        let _ = sm_task.await;

        // Raw data file must still exist untouched, and policy denial must be logged in trace
        assert!(ws.join("data/raw/orders.csv").is_file());
        let in_review = store.get_ticket(&ticket.id).unwrap();
        assert!(in_review
            .trace
            .iter()
            .any(|t| t.detail.contains("[POLICY DENIED]")));
        assert!(in_review.requires_prod_approval());

        // Human clicks "Approve & Build (prod) -> Done"
        let prod_metrics = run_data_transform_direct_rerun(store.clone(), ticket.id.clone(), true)
            .await
            .expect("approved prod build should pass");
        assert!(prod_metrics.prod_build_executed);
        assert_eq!(prod_metrics.target_executed, "prod");
        assert!(prod_metrics
            .audit_log_ref
            .as_deref()
            .is_some_and(|r| r.contains("journal.jsonl#L")));

        let done_ticket = store.get_ticket(&ticket.id).unwrap();
        assert_eq!(done_ticket.column, Column::Done);
        assert!(!done_ticket.requires_prod_approval());
        assert!(ws.join(".freehand/audit/journal.jsonl").is_file());
    }
}





