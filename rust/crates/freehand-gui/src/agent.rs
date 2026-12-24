use crate::model::{BoardStore, ChatRole, Column, KanbanConfig, RunOutcome, Ticket, TraceKind};
use freehand_adapters::NormalizedResponse;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;

const MAX_EXEC_STEPS_PER_ITER: usize = 24;
const MAX_REVIEW_STEPS: usize = 12;
const MAX_CHAT_STEPS: usize = 12;
const TRACE_PREVIEW_BYTES: usize = 2_000;

pub trait LlmClient: Send + Sync + 'static {
    fn invoke<'a>(
        &'a self,
        cfg: &'a KanbanConfig,
        token: &'a str,
        instructions: &'a str,
        items: &'a [Value],
        tools: &'a [Value],
    ) -> Pin<Box<dyn Future<Output = std::result::Result<NormalizedResponse, String>> + Send + 'a>>;
}

#[derive(Debug, Default, Clone)]
pub struct LiveLlmClient;

impl LlmClient for LiveLlmClient {
    fn invoke<'a>(
        &'a self,
        cfg: &'a KanbanConfig,
        token: &'a str,
        instructions: &'a str,
        items: &'a [Value],
        tools: &'a [Value],
    ) -> Pin<Box<dyn Future<Output = std::result::Result<NormalizedResponse, String>> + Send + 'a>>
    {
        Box::pin(async move {
            let res = match cfg.provider.as_str() {
                "anthropic" => {
                    let body = serde_json::json!({
                        "model": &cfg.model_id,
                        "instructions": instructions,
                        "input": items,
                        "tools": tools,
                        "stream": true,
                        "store": false,
                    });
                    freehand_adapters::providers::send_anthropic(&cfg.endpoint_url, token, &body)
                        .await
                }
                "openai-responses" => {
                    let body = serde_json::json!({
                        "model": &cfg.model_id,
                        "instructions": instructions,
                        "input": items,
                        "tools": tools,
                        "stream": true,
                        "store": false,
                    });
                    freehand_adapters::providers::send_responses_sse(
                        &cfg.endpoint_url,
                        token,
                        &body,
                    )
                    .await
                }
                _ => {
                    let body = freehand_adapters::providers::build_chat_request(
                        &cfg.model_id,
                        instructions,
                        items,
                        tools,
                    );
                    freehand_adapters::providers::send_chat(&cfg.endpoint_url, token, &body).await
                }
            };
            res.map_err(|e| e.to_string())
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewVerdict {
    pub passed: bool,
    pub summary: String,
    pub gap_analysis: String,
}

pub fn parse_review_verdict(raw: &str) -> ReviewVerdict {
    if let Some(v) = try_parse_json_verdict(raw) {
        return v;
    }

    // Try fenced JSON blocks (```json ... ``` or ``` ... ```)
    for segment in raw.split("```") {
        let trimmed = segment.trim();
        let candidate = trimmed
            .strip_prefix("json")
            .or_else(|| trimmed.strip_prefix("JSON"))
            .unwrap_or(trimmed)
            .trim();
        if let Some(v) = try_parse_json_verdict(candidate) {
            return v;
        }
    }

    // Scan for embedded JSON object containing "passed"
    if let Some(start) = raw.find('{') {
        if let Some(end) = raw.rfind('}') {
            if end > start {
                if let Some(v) = try_parse_json_verdict(&raw[start..=end]) {
                    return v;
                }
            }
        }
    }

    // Fallback text heuristics
    let upper = raw.to_ascii_uppercase();
    let passed = (upper.contains("VERDICT: PASS") || upper.contains("\"PASSED\": TRUE"))
        && !upper.contains("VERDICT: FAIL")
        && !upper.contains("\"PASSED\": FALSE");
    ReviewVerdict {
        passed,
        summary: truncate_utf8(raw.trim(), 500),
        gap_analysis: if passed {
            String::new()
        } else {
            raw.trim().to_string()
        },
    }
}

fn try_parse_json_verdict(candidate: &str) -> Option<ReviewVerdict> {
    let v: Value = serde_json::from_str(candidate).ok()?;
    let passed = v.get("passed").and_then(Value::as_bool)?;
    let summary = v
        .get("summary")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let gap_analysis = v
        .get("gap_analysis")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    Some(ReviewVerdict {
        passed,
        summary,
        gap_analysis,
    })
}

fn truncate_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let cut = s.floor_char_boundary(max_bytes);
    format!("{}...\n[truncated; {} bytes total]", &s[..cut], s.len())
}

fn resolve_token(store: &BoardStore, cfg: &KanbanConfig) -> String {
    let env_map: BTreeMap<String, String> = std::env::vars().collect();
    let auth_data = freehand_core::auth::AuthStore::open(store.home())
        .load()
        .unwrap_or_default();
    freehand_core::auth::resolve_credential(
        &cfg.provider,
        &cfg.endpoint_url,
        cfg.api_key_env.as_deref(),
        &env_map,
        &auth_data.api_keys,
    )
    .ok()
    .and_then(|(tok, _)| tok)
    .unwrap_or_default()
}

fn extract_reply_and_tool_calls(resp: &NormalizedResponse) -> (String, Vec<(String, String, i64)>) {
    let mut reply_text = String::new();
    let mut tool_calls = Vec::new();
    if let Some(arr) = resp.output.as_array() {
        for item in arr {
            let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
            if kind == "message" {
                if let Some(content) = item.get("content").and_then(Value::as_array) {
                    for part in content {
                        if let Some(t) = part.get("text").and_then(Value::as_str) {
                            reply_text.push_str(t);
                        }
                    }
                }
            } else if kind == "function_call"
                && item.get("name").and_then(Value::as_str) == Some("bash")
            {
                let call_id = item
                    .get("call_id")
                    .and_then(Value::as_str)
                    .unwrap_or("call_0")
                    .to_string();
                let args_str = item
                    .get("arguments")
                    .and_then(Value::as_str)
                    .unwrap_or("{}");
                let args: Value =
                    serde_json::from_str(args_str).unwrap_or_else(|_| serde_json::json!({}));
                let cmd = args
                    .get("command")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let timeout_s = args.get("timeout_s").and_then(Value::as_i64).unwrap_or(120);
                tool_calls.push((call_id, cmd, timeout_s));
            }
        }
    }
    (reply_text, tool_calls)
}

fn format_comments_block(ticket: &Ticket) -> String {
    if ticket.comments.is_empty() {
        return "None".to_string();
    }
    ticket
        .comments
        .iter()
        .map(|c| format!("- [{}]: {}", c.author, c.body))
        .collect::<Vec<_>>()
        .join("\n")
}

fn format_chat_context_block(ticket: &Ticket) -> String {
    if ticket.chat_history.is_empty() {
        return "None".to_string();
    }
    let start = ticket.chat_history.len().saturating_sub(10);
    ticket.chat_history[start..]
        .iter()
        .map(|m| {
            let role = match m.role {
                ChatRole::User => "user",
                ChatRole::Assistant => "assistant",
            };
            format!("- [{role}]: {}", truncate_utf8(&m.content, 500))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn format_recent_trace_block(ticket: &Ticket) -> String {
    if ticket.trace.is_empty() {
        return "None".to_string();
    }
    let start = ticket.trace.len().saturating_sub(12);
    ticket.trace[start..]
        .iter()
        .map(|t| {
            let detail = truncate_utf8(t.detail.trim(), 240);
            if detail.is_empty() {
                format!("- [iter {} | {}] {}", t.iteration, t.kind.label(), t.title)
            } else {
                format!(
                    "- [iter {} | {}] {}: {}",
                    t.iteration,
                    t.kind.label(),
                    t.title,
                    detail.replace('\n', " ")
                )
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

async fn run_bash_async(cwd: PathBuf, cmd: String, timeout_s: i64, out_file: PathBuf) -> String {
    match tokio::task::spawn_blocking(move || {
        freehand_engine::run_bash(&cwd, &cmd, timeout_s, &out_file)
    })
    .await
    {
        Ok(Ok(out)) => out,
        Ok(Err(e)) => format!("bash error: {e}"),
        Err(e) => format!("worker join error: {e}"),
    }
}

/// Runs the Plan -> Execute -> Self-Review loop for a ticket in `InProgress`.
pub async fn run_execution_agent(
    store: BoardStore,
    client: Arc<dyn LlmClient>,
    ticket_id: String,
    run_id: String,
) {
    let Some(initial_ticket) = store.get_ticket(&ticket_id) else {
        return;
    };
    let cfg = store.config();
    let token = resolve_token(&store, &cfg);
    let log_dir = store.kanban_dir().join("logs").join(&ticket_id);
    let _ = std::fs::create_dir_all(&log_dir);

    let mut prior_gap = initial_ticket.latest_gap_analysis.clone();
    let comments_block = format_comments_block(&initial_ticket);
    let chat_block = format_chat_context_block(&initial_ticket);

    for iter in 1..=cfg.max_iterations {
        if !store.is_run_active(&ticket_id, &run_id) {
            return;
        }
        let _ = store.set_iteration(&ticket_id, &run_id, iter);

        // --- PHASE 1: PLAN ---
        let plan_instructions = "You are a senior software engineering planning agent. \
            Produce a concise, concrete numbered execution plan to satisfy the objective and every acceptance criterion. \
            If a prior gap analysis or human review comments are provided, explicitly address every single gap.";
        let plan_prompt = format!(
            "Ticket: {id}\n\
             Workspace: {ws}\n\
             Objective:\n{obj}\n\n\
             Task Description:\n{desc}\n\n\
             Acceptance Criteria:\n{ac}\n\n\
             Human / Review Comments:\n{comments}\n\n\
             Recent Ticket Chat:\n{chat}\n\n\
             Prior Gap Analysis:\n{gap}\n\n\
             Iteration: {iter}/{max_iter}\n\
             Output a clear numbered step-by-step plan.",
            id = initial_ticket.id,
            ws = initial_ticket.workspace_dir.display(),
            obj = initial_ticket.objective,
            desc = if initial_ticket.description.is_empty() {
                "(none)"
            } else {
                &initial_ticket.description
            },
            ac = initial_ticket.acceptance_criteria,
            comments = comments_block,
            chat = chat_block,
            gap = prior_gap.as_deref().unwrap_or("None"),
            iter = iter,
            max_iter = cfg.max_iterations,
        );
        let plan_items = vec![serde_json::json!({"role": "user", "content": plan_prompt})];
        let plan_resp = match client
            .invoke(&cfg, &token, plan_instructions, &plan_items, &[])
            .await
        {
            Ok(r) => r,
            Err(err) => {
                let _ = store.append_trace(
                    &ticket_id,
                    Some(&run_id),
                    iter,
                    TraceKind::Error,
                    format!("Iteration {iter} plan failed"),
                    err.clone(),
                );
                let _ = store.complete_agent_run(
                    &ticket_id,
                    &run_id,
                    RunOutcome {
                        target_column: Column::Blocked,
                        blocked_reason: Some(format!("LLM error during plan: {err}")),
                        increment_rejections: false,
                        reset_rejections: false,
                        summary_title: "Moved to Blocked (LLM error)".into(),
                        summary_detail: err,
                    },
                );
                return;
            }
        };
        if !store.is_run_active(&ticket_id, &run_id) {
            return;
        }
        let (plan_text, _) = extract_reply_and_tool_calls(&plan_resp);
        let plan_text = if plan_text.trim().is_empty() {
            "1. Inspect workspace and implement required changes.\n2. Verify acceptance criteria."
                .to_string()
        } else {
            plan_text
        };
        let _ = store.set_latest_plan(&ticket_id, &run_id, plan_text.clone());
        let _ = store.append_trace(
            &ticket_id,
            Some(&run_id),
            iter,
            TraceKind::Plan,
            format!("Iteration {iter}/{}: Execution Plan", cfg.max_iterations),
            plan_text.clone(),
        );

        // --- PHASE 2: EXECUTE ---
        let transcript_path = log_dir.join(format!("iter_{iter}_transcript.json"));
        let exec_instructions = freehand_engine::load_prompt(
            &transcript_path.to_string_lossy(),
            r#"{"type":"input_image"}"#,
            false,
        );
        let tools = freehand_engine::tool_specs("user", false);
        let exec_prompt = format!(
            "Execute the following plan inside the current working directory ({ws}) using the bash tool to read, write, and verify files.\n\n\
             Objective: {obj}\n\
             Task Description: {desc}\n\
             Acceptance Criteria:\n{ac}\n\n\
             Human / Review Comments:\n{comments}\n\n\
             Recent Ticket Chat:\n{chat}\n\n\
             Execution Plan:\n{plan}\n\n\
             Execute all steps completely, verify your work in the workspace, and summarize what was done.",
            ws = initial_ticket.workspace_dir.display(),
            obj = initial_ticket.objective,
            desc = initial_ticket.description,
            ac = initial_ticket.acceptance_criteria,
            comments = comments_block,
            chat = chat_block,
            plan = plan_text,
        );
        let mut items = vec![serde_json::json!({"role": "user", "content": exec_prompt})];
        let mut exec_summary = String::new();
        let mut exec_log_lines: Vec<String> = Vec::new();

        for step in 1..=MAX_EXEC_STEPS_PER_ITER {
            if !store.is_run_active(&ticket_id, &run_id) {
                return;
            }
            let _ = store.touch_heartbeat(&ticket_id, &run_id);
            let resp = match client
                .invoke(&cfg, &token, &exec_instructions, &items, &tools)
                .await
            {
                Ok(r) => r,
                Err(err) => {
                    let _ = store.append_trace(
                        &ticket_id,
                        Some(&run_id),
                        iter,
                        TraceKind::Error,
                        format!("Iteration {iter} step {step} failed"),
                        err.clone(),
                    );
                    let _ = store.complete_agent_run(
                        &ticket_id,
                        &run_id,
                        RunOutcome {
                            target_column: Column::Blocked,
                            blocked_reason: Some(format!("LLM error during execution: {err}")),
                            increment_rejections: false,
                            reset_rejections: false,
                            summary_title: "Moved to Blocked (LLM error)".into(),
                            summary_detail: err,
                        },
                    );
                    return;
                }
            };
            if !store.is_run_active(&ticket_id, &run_id) {
                return;
            }

            if let Some(arr) = resp.output.as_array() {
                for item in arr {
                    items.push(item.clone());
                }
            }
            let (reply_text, tool_calls) = extract_reply_and_tool_calls(&resp);
            if !reply_text.trim().is_empty() {
                exec_summary = reply_text.clone();
                exec_log_lines.push(format!(
                    "Step {step} note: {}",
                    truncate_utf8(&reply_text, 400)
                ));
                let _ = store.append_trace(
                    &ticket_id,
                    Some(&run_id),
                    iter,
                    TraceKind::Step,
                    format!("Iter {iter} • Step {step}"),
                    truncate_utf8(&reply_text, TRACE_PREVIEW_BYTES),
                );
            }

            if tool_calls.is_empty() {
                break;
            }

            for (idx, (call_id, cmd, timeout_s)) in tool_calls.into_iter().enumerate() {
                if !store.is_run_active(&ticket_id, &run_id) {
                    return;
                }
                let _ = store.append_trace(
                    &ticket_id,
                    Some(&run_id),
                    iter,
                    TraceKind::ToolCall,
                    format!("Iter {iter} • Step {step} • bash #{}", idx + 1),
                    cmd.clone(),
                );
                let out_file = log_dir.join(format!("i{iter}_s{step}_c{}.txt", idx + 1));
                let output = run_bash_async(
                    initial_ticket.workspace_dir.clone(),
                    cmd.clone(),
                    timeout_s,
                    out_file,
                )
                .await;
                if !store.is_run_active(&ticket_id, &run_id) {
                    return;
                }
                exec_log_lines.push(format!(
                    "Step {step} bash `{}` => {}",
                    truncate_utf8(&cmd, 120),
                    truncate_utf8(&output, 300)
                ));
                let _ = store.append_trace(
                    &ticket_id,
                    Some(&run_id),
                    iter,
                    TraceKind::ToolOutput,
                    format!("Iter {iter} • Step {step} • output #{}", idx + 1),
                    truncate_utf8(&output, TRACE_PREVIEW_BYTES),
                );
                items.push(serde_json::json!({
                    "type": "function_call_output",
                    "call_id": call_id,
                    "output": output,
                }));
            }
            let _ = std::fs::write(
                &transcript_path,
                serde_json::json!({"items": &items}).to_string(),
            );
        }

        // --- PHASE 3: SELF-REVIEW & GAP ANALYSIS ---
        if !store.is_run_active(&ticket_id, &run_id) {
            return;
        }
        let review_instructions = "You are a strict engineering self-reviewer. \
            Evaluate whether the work performed satisfies the objective and ALL acceptance criteria. \
            Respond with ONLY a JSON object: {\"passed\": true|false, \"summary\": \"...\", \"gap_analysis\": \"...\"}. \
            If anything is missing, untested, or incorrect, set \"passed\": false and provide a concrete, actionable \"gap_analysis\".";
        let review_prompt = format!(
            "Objective:\n{obj}\n\n\
             Task Description:\n{desc}\n\n\
             Acceptance Criteria:\n{ac}\n\n\
             Human / Review Comments:\n{comments}\n\n\
             Plan Executed:\n{plan}\n\n\
             Execution Log:\n{log}\n\n\
             Final Execution Summary:\n{summary}\n\n\
             Return JSON: {{\"passed\": bool, \"summary\": string, \"gap_analysis\": string}}",
            obj = initial_ticket.objective,
            desc = initial_ticket.description,
            ac = initial_ticket.acceptance_criteria,
            comments = comments_block,
            plan = plan_text,
            log = exec_log_lines.join("\n"),
            summary = exec_summary,
        );
        let review_items = vec![serde_json::json!({"role": "user", "content": review_prompt})];
        let review_resp = match client
            .invoke(&cfg, &token, review_instructions, &review_items, &[])
            .await
        {
            Ok(r) => r,
            Err(err) => {
                let _ = store.append_trace(
                    &ticket_id,
                    Some(&run_id),
                    iter,
                    TraceKind::Error,
                    format!("Iteration {iter} self-review failed"),
                    err.clone(),
                );
                let _ = store.complete_agent_run(
                    &ticket_id,
                    &run_id,
                    RunOutcome {
                        target_column: Column::Blocked,
                        blocked_reason: Some(format!("LLM error during self-review: {err}")),
                        increment_rejections: false,
                        reset_rejections: false,
                        summary_title: "Moved to Blocked (self-review error)".into(),
                        summary_detail: err,
                    },
                );
                return;
            }
        };
        if !store.is_run_active(&ticket_id, &run_id) {
            return;
        }
        let (review_raw, _) = extract_reply_and_tool_calls(&review_resp);
        let verdict = parse_review_verdict(&review_raw);

        if verdict.passed {
            let _ = store.append_trace(
                &ticket_id,
                Some(&run_id),
                iter,
                TraceKind::SelfReview,
                format!("Iteration {iter} Self-Review: PASS"),
                verdict.summary.clone(),
            );
            let _ = store.complete_agent_run(
                &ticket_id,
                &run_id,
                RunOutcome {
                    target_column: Column::AgentReview,
                    blocked_reason: None,
                    increment_rejections: false,
                    reset_rejections: false,
                    summary_title: "Moved to Agent Review".into(),
                    summary_detail: format!(
                        "Execution agent satisfied acceptance criteria on iteration {iter}: {}",
                        verdict.summary
                    ),
                },
            );
            return;
        }

        let gap_text = if verdict.gap_analysis.is_empty() {
            verdict.summary.clone()
        } else {
            verdict.gap_analysis.clone()
        };
        prior_gap = Some(gap_text.clone());
        let _ = store.set_latest_gap(&ticket_id, &run_id, gap_text.clone());
        let _ = store.append_trace(
            &ticket_id,
            Some(&run_id),
            iter,
            TraceKind::GapAnalysis,
            format!("Iteration {iter} Self-Review: FAIL (revising plan)"),
            gap_text.clone(),
        );

        if iter == cfg.max_iterations {
            let reason = format!(
                "Max iterations ({}) reached without meeting acceptance criteria",
                cfg.max_iterations
            );
            let _ = store.complete_agent_run(
                &ticket_id,
                &run_id,
                RunOutcome {
                    target_column: Column::Blocked,
                    blocked_reason: Some(reason.clone()),
                    increment_rejections: false,
                    reset_rejections: false,
                    summary_title: "Moved to Blocked (max iterations)".into(),
                    summary_detail: format!("{reason}. Latest gap analysis:\n{gap_text}"),
                },
            );
            return;
        }
    }
}

/// Runs the independent Review Agent for a ticket in `AgentReview`.
pub async fn run_review_agent(
    store: BoardStore,
    client: Arc<dyn LlmClient>,
    ticket_id: String,
    run_id: String,
) {
    let Some(ticket) = store.get_ticket(&ticket_id) else {
        return;
    };
    let cfg = store.config();
    let token = resolve_token(&store, &cfg);
    let log_dir = store.kanban_dir().join("logs").join(&ticket_id);
    let _ = std::fs::create_dir_all(&log_dir);
    let transcript_path = log_dir.join("agent_review_transcript.json");

    let base_prompt = freehand_engine::load_prompt(
        &transcript_path.to_string_lossy(),
        r#"{"type":"input_image"}"#,
        false,
    );
    let instructions = format!(
        "{base_prompt}\n\n\
         You are an INDEPENDENT REVIEW AGENT. Do NOT modify files unless running read-only verification checks. \
         Inspect the workspace using bash (e.g., reading files, running tests or scripts) to verify whether the output \
         strictly meets the Objective and ALL Acceptance Criteria. \
         When finished inspecting, respond with ONLY a JSON object:\n\
         {{\"passed\": true|false, \"summary\": \"...\", \"gap_analysis\": \"...\"}}"
    );
    let tools = freehand_engine::tool_specs("user", false);

    let prompt = format!(
        "Ticket: {id}\n\
         Workspace: {ws}\n\
         Objective:\n{obj}\n\n\
         Task Description:\n{desc}\n\n\
         Acceptance Criteria:\n{ac}\n\n\
         Human / Prior Comments:\n{comments}\n\n\
         Latest Execution Plan:\n{plan}\n\n\
         Verify the workspace output and return the JSON review verdict.",
        id = ticket.id,
        ws = ticket.workspace_dir.display(),
        obj = ticket.objective,
        desc = ticket.description,
        ac = ticket.acceptance_criteria,
        comments = format_comments_block(&ticket),
        plan = ticket.latest_plan.as_deref().unwrap_or("(none)"),
    );

    let mut items = vec![serde_json::json!({"role": "user", "content": prompt})];
    let mut final_reply = String::new();

    for step in 1..=MAX_REVIEW_STEPS {
        if !store.is_run_active(&ticket_id, &run_id) {
            return;
        }
        let _ = store.touch_heartbeat(&ticket_id, &run_id);
        let resp = match client
            .invoke(&cfg, &token, &instructions, &items, &tools)
            .await
        {
            Ok(r) => r,
            Err(err) => {
                let _ = store.append_trace(
                    &ticket_id,
                    Some(&run_id),
                    ticket.current_iteration,
                    TraceKind::Error,
                    format!("Review agent step {step} failed"),
                    err.clone(),
                );
                let _ = store.complete_agent_run(
                    &ticket_id,
                    &run_id,
                    RunOutcome {
                        target_column: Column::Blocked,
                        blocked_reason: Some(format!("Review agent LLM error: {err}")),
                        increment_rejections: false,
                        reset_rejections: false,
                        summary_title: "Moved to Blocked (review error)".into(),
                        summary_detail: err,
                    },
                );
                return;
            }
        };
        if !store.is_run_active(&ticket_id, &run_id) {
            return;
        }
        if let Some(arr) = resp.output.as_array() {
            for item in arr {
                items.push(item.clone());
            }
        }
        let (reply_text, tool_calls) = extract_reply_and_tool_calls(&resp);
        if !reply_text.trim().is_empty() {
            final_reply = reply_text.clone();
        }
        if tool_calls.is_empty() {
            break;
        }

        for (idx, (call_id, cmd, timeout_s)) in tool_calls.into_iter().enumerate() {
            if !store.is_run_active(&ticket_id, &run_id) {
                return;
            }
            let _ = store.append_trace(
                &ticket_id,
                Some(&run_id),
                ticket.current_iteration,
                TraceKind::ToolCall,
                format!("Review • Step {step} • bash #{}", idx + 1),
                cmd.clone(),
            );
            let out_file = log_dir.join(format!("review_s{step}_c{}.txt", idx + 1));
            let output =
                run_bash_async(ticket.workspace_dir.clone(), cmd, timeout_s, out_file).await;
            if !store.is_run_active(&ticket_id, &run_id) {
                return;
            }
            let _ = store.append_trace(
                &ticket_id,
                Some(&run_id),
                ticket.current_iteration,
                TraceKind::ToolOutput,
                format!("Review • Step {step} • output #{}", idx + 1),
                truncate_utf8(&output, TRACE_PREVIEW_BYTES),
            );
            items.push(serde_json::json!({
                "type": "function_call_output",
                "call_id": call_id,
                "output": output,
            }));
        }
    }

    if !store.is_run_active(&ticket_id, &run_id) {
        return;
    }
    let verdict = parse_review_verdict(&final_reply);
    if verdict.passed {
        let _ = store.append_trace(
            &ticket_id,
            Some(&run_id),
            ticket.current_iteration,
            TraceKind::AgentReview,
            "Independent Review: PASS",
            verdict.summary.clone(),
        );
        let _ = store.complete_agent_run(
            &ticket_id,
            &run_id,
            RunOutcome {
                target_column: Column::HumanReview,
                blocked_reason: None,
                increment_rejections: false,
                reset_rejections: true,
                summary_title: "Moved to Human Review".into(),
                summary_detail: format!("Independent review passed: {}", verdict.summary),
            },
        );
    } else {
        let gap = if verdict.gap_analysis.is_empty() {
            verdict.summary.clone()
        } else {
            verdict.gap_analysis.clone()
        };
        let _ = store.set_latest_gap(&ticket_id, &run_id, gap.clone());
        let _ = store.append_trace(
            &ticket_id,
            Some(&run_id),
            ticket.current_iteration,
            TraceKind::GapAnalysis,
            "Independent Review: FAIL (Gap Analysis)",
            gap.clone(),
        );
        let _ = store.add_comment(&ticket_id, "review-agent", gap.clone());

        let next_rejections = ticket.review_rejections + 1;
        if next_rejections >= cfg.max_review_rejections {
            let reason = format!(
                "Failed independent review {} times consecutively",
                next_rejections
            );
            let _ = store.complete_agent_run(
                &ticket_id,
                &run_id,
                RunOutcome {
                    target_column: Column::Blocked,
                    blocked_reason: Some(reason.clone()),
                    increment_rejections: true,
                    reset_rejections: false,
                    summary_title: "Moved to Blocked (repeated review failure)".into(),
                    summary_detail: format!("{reason}. Latest gap analysis:\n{gap}"),
                },
            );
        } else {
            let _ = store.complete_agent_run(
                &ticket_id,
                &run_id,
                RunOutcome {
                    target_column: Column::ToDo,
                    blocked_reason: None,
                    increment_rejections: true,
                    reset_rejections: false,
                    summary_title: "Returned to To-Do (review failed)".into(),
                    summary_detail: format!("Review agent found gaps; returning to To-Do:\n{gap}"),
                },
            );
        }
    }
}

struct ChatBusyGuard {
    store: BoardStore,
    ticket_id: String,
}

impl Drop for ChatBusyGuard {
    fn drop(&mut self) {
        self.store.set_chat_busy(&self.ticket_id, false);
    }
}

/// Runs a single conversational turn inside a ticket without changing its Kanban column.
/// Grounded in the ticket's current state, conversation history, and workspace directory.
pub async fn run_chat_turn(
    store: BoardStore,
    client: Arc<dyn LlmClient>,
    ticket_id: String,
) {
    let _guard = ChatBusyGuard {
        store: store.clone(),
        ticket_id: ticket_id.clone(),
    };

    let Some(ticket) = store.get_ticket(&ticket_id) else {
        return;
    };
    let cfg = store.config();
    let token = resolve_token(&store, &cfg);
    let log_dir = store.kanban_dir().join("logs").join(&ticket_id);
    let _ = std::fs::create_dir_all(&log_dir);
    let transcript_path = log_dir.join("chat_transcript.json");

    let base_prompt = freehand_engine::load_prompt(
        &transcript_path.to_string_lossy(),
        r#"{"type":"input_image"}"#,
        false,
    );
    let instructions = format!(
        "{base_prompt}\n\n\
         You are the FreeHand Ticket Assistant chatting directly with the user inside Kanban ticket {id}.\n\
         Answer based on the ticket's current state, conversation history, and workspace ({ws}).\n\
         Stay read-only when using the bash tool to inspect files, git status/diff, or run checks/tests, \
         unless the user explicitly asks you to modify files in chat.\n\
         Do NOT assume the ticket has moved columns. Respond in clear, concise Markdown.\n\n\
         --- CURRENT TICKET STATE ---\n\
         Status Column: {col}\n\
         Iteration: {iter}\n\
         Objective: {obj}\n\
         Description: {desc}\n\
         Acceptance Criteria:\n{ac}\n\
         Blocked Reason: {blocked}\n\
         Latest Plan:\n{plan}\n\
         Latest Gap Analysis:\n{gap}\n\
         Review Comments:\n{comments}\n\
         Recent Execution Trace:\n{trace}",
        id = ticket.id,
        ws = ticket.workspace_dir.display(),
        col = ticket.column.label(),
        iter = ticket.current_iteration,
        obj = ticket.objective,
        desc = if ticket.description.is_empty() {
            "(none)"
        } else {
            &ticket.description
        },
        ac = ticket.acceptance_criteria,
        blocked = ticket.blocked_reason.as_deref().unwrap_or("None"),
        plan = ticket.latest_plan.as_deref().unwrap_or("(none)"),
        gap = ticket.latest_gap_analysis.as_deref().unwrap_or("(none)"),
        comments = format_comments_block(&ticket),
        trace = format_recent_trace_block(&ticket),
    );

    let tools = freehand_engine::tool_specs("user", false);
    let mut items: Vec<Value> = ticket
        .chat_history
        .iter()
        .map(|m| {
            let role = match m.role {
                ChatRole::User => "user",
                ChatRole::Assistant => "assistant",
            };
            serde_json::json!({
                "role": role,
                "content": m.content,
            })
        })
        .collect();

    if items.is_empty() {
        return;
    }

    let mut final_reply = String::new();
    let mut tool_summary: Vec<String> = Vec::new();

    for step in 1..=MAX_CHAT_STEPS {
        if store.get_ticket(&ticket_id).is_none() {
            return;
        }
        let resp = match client
            .invoke(&cfg, &token, &instructions, &items, &tools)
            .await
        {
            Ok(r) => r,
            Err(err) => {
                let _ = store.append_chat_message(
                    &ticket_id,
                    ChatRole::Assistant,
                    format!("**Error:** Failed to reach LLM provider: `{err}`"),
                    tool_summary,
                );
                return;
            }
        };

        if let Some(arr) = resp.output.as_array() {
            for item in arr {
                items.push(item.clone());
            }
        }
        let (reply_text, tool_calls) = extract_reply_and_tool_calls(&resp);
        if !reply_text.trim().is_empty() {
            final_reply = reply_text;
        }
        if tool_calls.is_empty() {
            break;
        }

        for (idx, (call_id, cmd, timeout_s)) in tool_calls.into_iter().enumerate() {
            let out_file = log_dir.join(format!("chat_s{step}_c{}.txt", idx + 1));
            let output =
                run_bash_async(ticket.workspace_dir.clone(), cmd.clone(), timeout_s, out_file)
                    .await;
            let short_cmd = truncate_utf8(cmd.trim(), 100).replace('\n', " ");
            let short_out = truncate_utf8(output.trim(), 160).replace('\n', " ");
            tool_summary.push(format!("`{short_cmd}` -> {short_out}"));
            items.push(serde_json::json!({
                "type": "function_call_output",
                "call_id": call_id,
                "output": output,
            }));
        }
    }

    let reply = if final_reply.trim().is_empty() {
        "(No response generated.)".to_string()
    } else {
        final_reply
    };
    let _ = store.append_chat_message(&ticket_id, ChatRole::Assistant, reply, tool_summary);
}
