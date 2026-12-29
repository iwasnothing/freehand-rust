use crate::coding::{
    clone_repository_to_local, detect_workspace_language, resolve_coding_test_command,
    run_test_suite, CodingTicketConfig, TaskType, TestEvaluationResult, DEFAULT_TEST_TIMEOUT_SECS,
};
use crate::memory::{workspace_group, GLOBAL_GROUP};
use crate::model::{
    now_ms, ArtifactChange, ArtifactKind, BoardStore, ChatRole, Column, KanbanConfig, ReviewResult,
    RunOutcome, RunStage, Ticket, TraceKind,
};
use crate::skills::{
    default_coding_skill_for_language, is_language_best_practice_preset, InstalledSkill,
};
use freehand_adapters::NormalizedResponse;
use freehand_core::{pricing, TokenRates, UsageCounts};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use uuid::Uuid;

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

const MAX_SINGLE_SKILL_PROMPT_BYTES: usize = 16_000;

fn format_installed_skills_block(skills: &[InstalledSkill]) -> String {
    if skills.is_empty() {
        return "None".to_string();
    }
    skills
        .iter()
        .map(|s| {
            let mut header = format!(
                "### Skill: {} [{} • {}]",
                s.name,
                s.category,
                s.source.badge_label()
            );
            if let Some(p) = s.source.path() {
                header.push_str(&format!("\nSource Path: {}", p.display()));
            }
            if !s.resource_files.is_empty() {
                header.push_str(&format!(
                    "\nCompanion Resource Files (inside Source Path): {}",
                    s.resource_files.join(", ")
                ));
            }
            let body = truncate_utf8(s.content.trim(), MAX_SINGLE_SKILL_PROMPT_BYTES);
            format!("{header}\n\n{body}")
        })
        .collect::<Vec<_>>()
        .join("\n\n---\n\n")
}

fn format_installed_skills_summary(skills: &[InstalledSkill]) -> String {
    if skills.is_empty() {
        return "None".to_string();
    }
    skills
        .iter()
        .map(|s| format!("- **{}** ({}): {}", s.name, s.category, s.description))
        .collect::<Vec<_>>()
        .join("\n")
}

fn format_coding_context_block(ticket: &Ticket) -> String {
    let Some(coding) = ticket.coding_config() else {
        return format!("Task Type: {}", ticket.task_type.label());
    };
    let mut lines = vec![format!("Task Type: {} (Coding Workflow)", ticket.task_type.label())];
    if let Some(repo) = coding.repo_url.as_deref().filter(|s| !s.trim().is_empty()) {
        let branch_suffix = coding
            .branch
            .as_deref()
            .filter(|b| !b.trim().is_empty())
            .map(|b| format!(" (branch: {b})"))
            .unwrap_or_default();
        lines.push(format!("GitHub Repository: {repo}{branch_suffix}"));
    }
    if let Some(lang) = coding.effective_language() {
        lines.push(format!("Programming Language: {}", lang.label()));
    } else {
        lines.push("Programming Language: Auto-detect".to_string());
    }
    if coding.run_all_tests {
        let cmd_note = resolve_coding_test_command(&ticket.workspace_dir, coding)
            .map(|c| format!("`{c}`"))
            .unwrap_or_else(|| "auto-discover and run all project tests".to_string());
        lines.push(format!(
            "Mandatory Evaluation Policy: Run ALL tests before passing ({cmd_note})."
        ));
    } else {
        lines.push("Evaluation Policy: Standard acceptance-criteria review.".to_string());
    }
    lines.join("\n")
}

fn format_test_evaluation_block(eval: Option<&TestEvaluationResult>) -> String {
    let Some(ev) = eval else {
        return "Not run".to_string();
    };
    let status = if ev.passed { "PASS" } else { "FAIL" };
    let preview = truncate_utf8(ev.output.trim(), 3_500);
    format!(
        "Status: {status} (exit code {}, {:.1}s)\nCommand: `{}`\nOutput:\n```\n{}\n```",
        ev.exit_code,
        ev.duration_ms as f64 / 1000.0,
        ev.command,
        if preview.is_empty() {
            "(no output)"
        } else {
            &preview
        }
    )
}

async fn run_coding_tests_async(
    workspace_dir: PathBuf,
    command: String,
    out_file: PathBuf,
    iteration: u32,
) -> TestEvaluationResult {
    match tokio::task::spawn_blocking(move || {
        run_test_suite(
            &workspace_dir,
            &command,
            DEFAULT_TEST_TIMEOUT_SECS,
            &out_file,
            iteration,
        )
    })
    .await
    {
        Ok(res) => res,
        Err(err) => TestEvaluationResult {
            command: "(test runner join error)".into(),
            passed: false,
            exit_code: -1,
            output: format!("Test runner worker error: {err}"),
            duration_ms: 0,
            timestamp_ms: now_ms(),
            iteration,
        },
    }
}

/// Enforces that a Coding ticket with `run_all_tests` cannot pass review when the automated
/// test suite exited non-zero.
fn apply_test_gate(mut verdict: ReviewVerdict, test_eval: Option<&TestEvaluationResult>) -> ReviewVerdict {
    if let Some(ev) = test_eval {
        if !ev.passed {
            let failure_note = format!(
                "Automated full test suite FAILED (`{}`, exit code {}):\n{}",
                ev.command,
                ev.exit_code,
                truncate_utf8(ev.output.trim(), 1_600)
            );
            verdict.passed = false;
            if verdict.summary.trim().is_empty() {
                verdict.summary = format!(
                    "Test suite failed (`{}` exited with code {}).",
                    ev.command, ev.exit_code
                );
            } else if !verdict.summary.to_ascii_lowercase().contains("test") {
                verdict.summary = format!(
                    "{} (Blocked by failing test suite `{}` exit {})",
                    verdict.summary.trim(),
                    ev.command,
                    ev.exit_code
                );
            }
            if verdict.gap_analysis.trim().is_empty() {
                verdict.gap_analysis = failure_note;
            } else {
                verdict.gap_analysis =
                    format!("{failure_note}\n\nAdditional review gaps:\n{}", verdict.gap_analysis.trim());
            }
        }
    }
    verdict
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

/// Optional per-token USD rates for common hosted cloud models (returns None for local/unknown).
fn lookup_model_rates(model_id: &str) -> Option<TokenRates> {
    let m = model_id.to_ascii_lowercase();
    let per_m = |inp: f64, cached: f64, out: f64| TokenRates {
        input: inp / 1_000_000.0,
        cached_input: cached / 1_000_000.0,
        cache_write: inp * 1.25 / 1_000_000.0,
        output: out / 1_000_000.0,
    };
    if m.contains("claude-opus-4") || m.contains("claude-3-opus") {
        Some(per_m(15.0, 1.5, 75.0))
    } else if m.contains("claude-sonnet-4") || m.contains("claude-3-5-sonnet") || m.contains("claude-3-7-sonnet") {
        Some(per_m(3.0, 0.3, 15.0))
    } else if m.contains("claude-haiku-4") || m.contains("claude-3-5-haiku") {
        Some(per_m(0.8, 0.08, 4.0))
    } else if m.contains("gpt-5") || m.contains("gpt-4.1") {
        if m.contains("nano") {
            Some(per_m(0.10, 0.025, 0.40))
        } else if m.contains("mini") {
            Some(per_m(0.40, 0.10, 1.60))
        } else {
            Some(per_m(2.0, 0.50, 8.0))
        }
    } else if m.contains("gpt-4o-mini") {
        Some(per_m(0.15, 0.075, 0.60))
    } else if m.contains("gpt-4o") {
        Some(per_m(2.5, 1.25, 10.0))
    } else if m.contains("gemini-2.5-pro") || m.contains("gemini-3-pro") {
        Some(per_m(1.25, 0.3125, 10.0))
    } else if m.contains("gemini-2.5-flash") || m.contains("gemini-2.0-flash") || m.contains("gemini-3-flash") {
        Some(per_m(0.15, 0.0375, 0.60))
    } else {
        None
    }
}

fn record_response_usage(
    store: &BoardStore,
    ticket_id: &str,
    cfg: &KanbanConfig,
    resp: &NormalizedResponse,
) {
    let model = if resp.model.trim().is_empty() || resp.model == "mock-model" {
        cfg.model_id.as_str()
    } else {
        resp.model.as_str()
    };
    let counts = UsageCounts {
        input_tokens: resp.usage.input_tokens,
        cached_tokens: resp.usage.cached_tokens,
        cache_write_tokens: resp.usage.cache_write_tokens,
        output_tokens: resp.usage.output_tokens,
    };
    let cost_micros = resp.usage.reported_cost_micros.or_else(|| {
        let rates = lookup_model_rates(model);
        let (cost_usd, known) = pricing::compute_cost(rates.as_ref(), &counts);
        if known {
            Some((cost_usd * 1_000_000.0).round().max(0.0) as u64)
        } else {
            None
        }
    });
    let _ = store.record_llm_usage(ticket_id, model, &resp.usage, cost_micros);
}

const MAX_SNAPSHOT_FILES: usize = 4_000;
const MAX_ARTIFACTS_RECORDED: usize = 50;

fn should_skip_dir_name(name: &str) -> bool {
    matches!(
        name,
        ".git"
            | "target"
            | "node_modules"
            | ".venv"
            | "venv"
            | "__pycache__"
            | ".next"
            | "dist"
            | ".freehand-sag2"
    )
}

/// Captures a lightweight `(size_bytes, mtime_nanos)` snapshot of files inside `root`.
fn snapshot_workspace_files(root: &std::path::Path) -> BTreeMap<String, (u64, u128)> {
    let mut map = BTreeMap::new();
    if !root.is_dir() {
        return map;
    }
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if map.len() >= MAX_SNAPSHOT_FILES {
                return map;
            }
            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if ft.is_dir() {
                if !should_skip_dir_name(&name) {
                    stack.push(path);
                }
            } else if ft.is_file() {
                let Ok(rel) = path.strip_prefix(root) else {
                    continue;
                };
                let rel_str = rel.to_string_lossy().replace('\\', "/");
                if let Ok(meta) = entry.metadata() {
                    let len = meta.len();
                    let mtime_ns = meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_nanos())
                        .unwrap_or(0);
                    map.insert(rel_str, (len, mtime_ns));
                }
            }
        }
    }
    map
}

fn diff_workspace_snapshots(
    before: &BTreeMap<String, (u64, u128)>,
    after: &BTreeMap<String, (u64, u128)>,
) -> Vec<ArtifactChange> {
    let mut changes = Vec::new();
    for (path, after_meta) in after {
        match before.get(path) {
            None => changes.push(ArtifactChange {
                kind: ArtifactKind::Created,
                path: path.clone(),
            }),
            Some(before_meta) if before_meta != after_meta => changes.push(ArtifactChange {
                kind: ArtifactKind::Modified,
                path: path.clone(),
            }),
            _ => {}
        }
    }
    for path in before.keys() {
        if !after.contains_key(path) {
            changes.push(ArtifactChange {
                kind: ArtifactKind::Deleted,
                path: path.clone(),
            });
        }
    }
    changes.sort_by(|a, b| a.path.cmp(&b.path));
    changes.truncate(MAX_ARTIFACTS_RECORDED);
    changes
}

fn is_git_worktree(root: &std::path::Path) -> bool {
    std::process::Command::new("git")
        .args(["rev-parse", "--is-inside-work-tree"])
        .current_dir(root)
        .output()
        .map(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "true")
        .unwrap_or(false)
}

fn capture_git_head(root: &std::path::Path) -> Option<String> {
    let out = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(root)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let sha = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if sha.is_empty() {
        None
    } else {
        Some(sha)
    }
}

fn filter_gitignored_changes(
    root: &std::path::Path,
    changes: Vec<ArtifactChange>,
) -> Vec<ArtifactChange> {
    if changes.is_empty() {
        return changes;
    }
    use std::io::Write;
    use std::process::{Command, Stdio};

    let Ok(mut child) = Command::new("git")
        .args(["check-ignore", "--stdin", "-z"])
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return changes;
    };

    if let Some(mut stdin) = child.stdin.take() {
        for c in &changes {
            let _ = stdin.write_all(c.path.as_bytes());
            let _ = stdin.write_all(&[0]);
        }
    }
    let Ok(output) = child.wait_with_output() else {
        return changes;
    };
    let ignored: std::collections::HashSet<String> = output
        .stdout
        .split(|&b| b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).to_string())
        .collect();
    if ignored.is_empty() {
        return changes;
    }
    changes
        .into_iter()
        .filter(|c| !ignored.contains(&c.path))
        .collect()
}

/// Reconciles `Files Changed` with Git when inside a repository: combines committed changes
/// since `before_head` (`git diff --name-status`) plus uncommitted working-tree changes
/// (`git status --porcelain`), excluding `.gitignore`d / generated files such as `Cargo.lock`.
/// Falls back to filesystem snapshot diffing for non-git workspaces.
pub fn collect_workspace_artifacts(
    root: &std::path::Path,
    before_head: Option<&str>,
    before_snap: &BTreeMap<String, (u64, u128)>,
    after_snap: &BTreeMap<String, (u64, u128)>,
) -> Vec<ArtifactChange> {
    if !is_git_worktree(root) {
        return diff_workspace_snapshots(before_snap, after_snap);
    }

    let mut by_path: BTreeMap<String, ArtifactKind> = BTreeMap::new();
    let mut git_ok = false;

    // 1. Committed changes made during this run (before_head..HEAD)
    if let (Some(prev), Some(curr)) = (before_head, capture_git_head(root)) {
        if prev != curr {
            if let Ok(out) = std::process::Command::new("git")
                .args(["diff", "--name-status", "--no-renames", &format!("{prev}..{curr}")])
                .current_dir(root)
                .output()
            {
                if out.status.success() {
                    git_ok = true;
                    for line in String::from_utf8_lossy(&out.stdout).lines() {
                        let mut parts = line.splitn(2, '\t');
                        let Some(code) = parts.next() else { continue };
                        let Some(path) = parts.next() else { continue };
                        let path = path.trim().replace('\\', "/");
                        if path.is_empty() {
                            continue;
                        }
                        let kind = match code.chars().next() {
                            Some('A') => ArtifactKind::Created,
                            Some('D') => ArtifactKind::Deleted,
                            _ => ArtifactKind::Modified,
                        };
                        by_path.insert(path, kind);
                    }
                }
            }
        }
    }

    // 2. Uncommitted working-tree changes (natively respects .gitignore)
    if let Ok(out) = std::process::Command::new("git")
        .args(["status", "--porcelain", "--untracked-files=all"])
        .current_dir(root)
        .output()
    {
        if out.status.success() {
            git_ok = true;
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                if line.len() < 4 {
                    continue;
                }
                let code = &line[..2];
                let raw_path = line[3..].trim();
                let path = raw_path
                    .split(" -> ")
                    .last()
                    .unwrap_or(raw_path)
                    .trim_matches('"')
                    .replace('\\', "/");
                if path.is_empty() {
                    continue;
                }
                let kind = if code == "??" || code.contains('A') {
                    ArtifactKind::Created
                } else if code.contains('D') {
                    ArtifactKind::Deleted
                } else {
                    ArtifactKind::Modified
                };
                by_path.insert(path, kind);
            }
        }
    }

    if git_ok {
        let mut changes: Vec<ArtifactChange> = by_path
            .into_iter()
            .map(|(path, kind)| ArtifactChange { kind, path })
            .collect();
        changes.truncate(MAX_ARTIFACTS_RECORDED);
        return changes;
    }

    let raw = diff_workspace_snapshots(before_snap, after_snap);
    filter_gitignored_changes(root, raw)
}

/// Runs the Plan -> Execute -> Test Evaluation -> Self-Review loop for a ticket in `InProgress`.
pub async fn run_execution_agent(
    store: BoardStore,
    client: Arc<dyn LlmClient>,
    ticket_id: String,
    run_id: String,
) {
    let Some(mut initial_ticket) = store.get_ticket(&ticket_id) else {
        return;
    };
    let cfg = store.config();
    let token = resolve_token(&store, &cfg);
    let log_dir = store.kanban_dir().join("logs").join(&ticket_id);
    let _ = std::fs::create_dir_all(&log_dir);

    if initial_ticket.is_research() {
        run_research_execution_agent(store, client, initial_ticket, cfg, token, run_id).await;
        return;
    }

    if initial_ticket.is_data_transform() {
        run_data_transform_execution_agent(store, client, initial_ticket, cfg, token, run_id).await;
        return;
    }

    // --- PHASE 0: CODING REPOSITORY CLONE & LANGUAGE AUTO-SETUP ---
    if let Some(coding) = initial_ticket.coding_config().cloned() {
        let needs_clone = coding
            .repo_url
            .as_deref()
            .is_some_and(|u| !u.trim().is_empty())
            && (!coding.repo_cloned || !initial_ticket.workspace_dir.join(".git").exists());

        if needs_clone {
            let _ = store.set_active_stage(&ticket_id, &run_id, RunStage::Cloning);
            let repo_url = coding.repo_url.clone().unwrap_or_default();
            let branch = coding.branch.clone();
            let base_ws = initial_ticket.workspace_dir.clone();
            let _ = store.append_trace(
                &ticket_id,
                Some(&run_id),
                0,
                TraceKind::System,
                "Cloning GitHub repository",
                format!(
                    "Cloning `{repo_url}`{} into workspace `{}`…",
                    branch
                        .as_deref()
                        .filter(|b| !b.trim().is_empty())
                        .map(|b| format!(" (branch `{b}`)"))
                        .unwrap_or_default(),
                    base_ws.display()
                ),
            );
            let clone_res = tokio::task::spawn_blocking(move || {
                clone_repository_to_local(&repo_url, branch.as_deref(), &base_ws)
            })
            .await;

            match clone_res {
                Ok(Ok(outcome)) => {
                    let has_lang_skill = initial_ticket
                        .skills
                        .iter()
                        .any(|s| is_language_best_practice_preset(&s.id));
                    let eff_lang = if coding.language != crate::coding::ProgrammingLanguage::Auto {
                        Some(coding.language)
                    } else {
                        outcome.detected_language
                    };
                    let mut auto_skills = Vec::new();
                    if !has_lang_skill {
                        if let Some(lang) = eff_lang {
                            if let Some(skill) = default_coding_skill_for_language(lang) {
                                auto_skills.push(skill);
                            }
                        }
                    }
                    if let Ok(Some(updated)) = store.update_coding_after_setup(
                        &ticket_id,
                        &run_id,
                        Some(outcome.local_path.clone()),
                        outcome.detected_language,
                        Some(true),
                        auto_skills,
                    ) {
                        initial_ticket = updated;
                    }
                    let lang_note = outcome
                        .detected_language
                        .map(|l| format!(" • Detected language: {}", l.label()))
                        .unwrap_or_default();
                    let _ = store.append_trace(
                        &ticket_id,
                        Some(&run_id),
                        0,
                        TraceKind::System,
                        "Repository ready",
                        format!("{}{lang_note}", outcome.summary),
                    );
                }
                Ok(Err(err)) => {
                    let _ = store.append_trace(
                        &ticket_id,
                        Some(&run_id),
                        0,
                        TraceKind::Error,
                        "GitHub repository clone failed",
                        err.clone(),
                    );
                    let _ = store.complete_agent_run(
                        &ticket_id,
                        &run_id,
                        RunOutcome {
                            target_column: Column::Blocked,
                            blocked_reason: Some(format!(
                                "Failed to clone GitHub repository: {err}"
                            )),
                            increment_rejections: false,
                            reset_rejections: false,
                            summary_title: "Moved to Blocked (repo clone failed)".into(),
                            summary_detail: err,
                        },
                    );
                    return;
                }
                Err(join_err) => {
                    let msg = format!("Repository clone worker failed: {join_err}");
                    let _ = store.complete_agent_run(
                        &ticket_id,
                        &run_id,
                        RunOutcome {
                            target_column: Column::Blocked,
                            blocked_reason: Some(msg.clone()),
                            increment_rejections: false,
                            reset_rejections: false,
                            summary_title: "Moved to Blocked (repo clone failed)".into(),
                            summary_detail: msg,
                        },
                    );
                    return;
                }
            }
        } else if coding.effective_language().is_none() {
            let ws_probe = initial_ticket.workspace_dir.clone();
            let detected = tokio::task::spawn_blocking(move || detect_workspace_language(&ws_probe))
                .await
                .ok()
                .flatten();
            if let Some(lang) = detected {
                let has_lang_skill = initial_ticket
                    .skills
                    .iter()
                    .any(|s| is_language_best_practice_preset(&s.id));
                let auto_skills = if !has_lang_skill {
                    default_coding_skill_for_language(lang).into_iter().collect()
                } else {
                    Vec::new()
                };
                if let Ok(Some(updated)) = store.update_coding_after_setup(
                    &ticket_id,
                    &run_id,
                    None,
                    Some(lang),
                    None,
                    auto_skills,
                ) {
                    initial_ticket = updated;
                }
            }
        }
    }

    let mut prior_gap = initial_ticket.latest_gap_analysis.clone();
    let comments_block = format_comments_block(&initial_ticket);
    let chat_block = format_chat_context_block(&initial_ticket);
    let skills_block = format_installed_skills_block(&initial_ticket.skills);
    let skills_summary = format_installed_skills_summary(&initial_ticket.skills);
    let coding_block = format_coding_context_block(&initial_ticket);

    if !initial_ticket.skills.is_empty() {
        let names: Vec<&str> = initial_ticket
            .skills
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        let _ = store.append_trace(
            &ticket_id,
            Some(&run_id),
            0,
            TraceKind::System,
            format!("Loaded {} installed skill(s)", initial_ticket.skills.len()),
            format!("Active skills: {}\n\n{skills_summary}", names.join(", ")),
        );
    }

    // --- PRE-PLAN LONG-TERM MEMORY RECALL (global + workspace + ticket) ---
    let recalled = store
        .memory()
        .recall_for_execution_async(initial_ticket.clone())
        .await;
    let memory_block = recalled.format_prompt_block();
    if !recalled.is_empty() {
        let _ = store.append_trace(
            &ticket_id,
            Some(&run_id),
            0,
            TraceKind::Memory,
            recalled.summary_line(),
            truncate_utf8(&memory_block, TRACE_PREVIEW_BYTES),
        );
    }

    for iter in 1..=cfg.max_iterations {
        if !store.is_run_active(&ticket_id, &run_id) {
            return;
        }
        let _ = store.set_iteration(&ticket_id, &run_id, iter);

        // --- PHASE 1: PLAN ---
        let _ = store.set_active_stage(&ticket_id, &run_id, RunStage::Planning);
        let plan_instructions = "You are a senior software engineering planning agent. \
            Produce a concise, concrete numbered execution plan to satisfy the objective and every acceptance criterion. \
            Strictly follow all Installed Agent Skills, recalled long-term memory lessons, and workspace conventions. \
            For Coding tickets, include writing/updating tests and running the full test suite before completion. \
            If a prior gap analysis or human review comments are provided, explicitly address every single gap.";
        let plan_prompt = format!(
            "Ticket: {id}\n\
             {coding}\n\
             Workspace: {ws}\n\
             Objective:\n{obj}\n\n\
             Task Description:\n{desc}\n\n\
             Acceptance Criteria:\n{ac}\n\n\
             Installed Agent Skills:\n{skills}\n\n\
             Long-Term Memory Recall:\n{mem}\n\n\
             Human / Review Comments:\n{comments}\n\n\
             Recent Ticket Chat:\n{chat}\n\n\
             Prior Gap Analysis:\n{gap}\n\n\
             Iteration: {iter}/{max_iter}\n\
             Output a clear numbered step-by-step plan.",
            id = initial_ticket.id,
            coding = coding_block,
            ws = initial_ticket.workspace_dir.display(),
            obj = initial_ticket.objective,
            desc = if initial_ticket.description.is_empty() {
                "(none)"
            } else {
                &initial_ticket.description
            },
            ac = initial_ticket.acceptance_criteria,
            skills = skills_block,
            mem = memory_block,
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
            Ok(r) => {
                record_response_usage(&store, &ticket_id, &cfg, &r);
                r
            }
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
        store
            .memory()
            .record_episode_async(
                ticket_id.clone(),
                "execution_agent".into(),
                "plan".into(),
                format!("Iteration {iter} Execution Plan"),
                plan_text.clone(),
            )
            .await;

        // --- PHASE 2: EXECUTE ---
        let _ = store.set_active_stage(&ticket_id, &run_id, RunStage::Executing);
        let ws_for_before = initial_ticket.workspace_dir.clone();
        let (before_head, before_snap) = tokio::task::spawn_blocking(move || {
            let head = capture_git_head(&ws_for_before);
            let snap = snapshot_workspace_files(&ws_for_before);
            (head, snap)
        })
        .await
        .unwrap_or_default();

        let transcript_path = log_dir.join(format!("iter_{iter}_transcript.json"));
        let exec_instructions = freehand_engine::load_prompt(
            &transcript_path.to_string_lossy(),
            r#"{"type":"input_image"}"#,
            false,
        );
        let tools = freehand_engine::tool_specs("user", false);
        let exec_prompt = format!(
            "Execute the following plan inside the current working directory ({ws}) using the bash tool to read, write, and verify files.\n\n\
             {coding}\n\n\
             Objective: {obj}\n\
             Task Description: {desc}\n\
             Acceptance Criteria:\n{ac}\n\n\
             Installed Agent Skills (follow strictly; if a skill lists a Source Path and companion resource files, you may read/run them via bash):\n{skills}\n\n\
             Long-Term Memory Recall:\n{mem}\n\n\
             Human / Review Comments:\n{comments}\n\n\
             Recent Ticket Chat:\n{chat}\n\n\
             Execution Plan:\n{plan}\n\n\
             Execute all steps completely, verify your work in the workspace, and end with a concise Markdown completion summary covering what was changed, files modified/created, and verification performed.",
            ws = initial_ticket.workspace_dir.display(),
            coding = coding_block,
            obj = initial_ticket.objective,
            desc = initial_ticket.description,
            ac = initial_ticket.acceptance_criteria,
            skills = skills_block,
            mem = memory_block,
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
                Ok(r) => {
                    record_response_usage(&store, &ticket_id, &cfg, &r);
                    r
                }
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

        let ws_for_after = initial_ticket.workspace_dir.clone();
        let artifacts = tokio::task::spawn_blocking(move || {
            let after_snap = snapshot_workspace_files(&ws_for_after);
            collect_workspace_artifacts(
                &ws_for_after,
                before_head.as_deref(),
                &before_snap,
                &after_snap,
            )
        })
        .await
        .unwrap_or_default();
        if !artifacts.is_empty() {
            let _ = store.set_artifacts(&ticket_id, &run_id, artifacts);
        }

        if !exec_summary.trim().is_empty() {
            let _ = store.set_completion_summary(&ticket_id, &run_id, exec_summary.clone());
        }

        // --- PHASE 2.5: AUTOMATED TEST SUITE EVALUATION (Coding tickets) ---
        let mut iter_test_eval: Option<TestEvaluationResult> = None;
        if let Some(coding) = initial_ticket.coding_config() {
            if coding.run_all_tests {
                if let Some(test_cmd) =
                    resolve_coding_test_command(&initial_ticket.workspace_dir, coding)
                {
                    if !store.is_run_active(&ticket_id, &run_id) {
                        return;
                    }
                    let _ = store.set_active_stage(&ticket_id, &run_id, RunStage::Testing);
                    let test_log = log_dir.join(format!("iter_{iter}_tests.log"));
                    let eval = run_coding_tests_async(
                        initial_ticket.workspace_dir.clone(),
                        test_cmd,
                        test_log,
                        iter,
                    )
                    .await;
                    if !store.is_run_active(&ticket_id, &run_id) {
                        return;
                    }
                    let _ = store.set_latest_test_evaluation(&ticket_id, &run_id, eval.clone());
                    let status_lbl = if eval.passed { "PASS" } else { "FAIL" };
                    let _ = store.append_trace(
                        &ticket_id,
                        Some(&run_id),
                        iter,
                        TraceKind::TestRun,
                        format!(
                            "Iter {iter} • Test Suite: {status_lbl} (exit {}, {:.1}s)",
                            eval.exit_code,
                            eval.duration_ms as f64 / 1000.0
                        ),
                        format!(
                            "$ {}\n\n{}",
                            eval.command,
                            truncate_utf8(&eval.output, TRACE_PREVIEW_BYTES)
                        ),
                    );
                    iter_test_eval = Some(eval);
                }
            }
        }

        // --- PHASE 3: SELF-REVIEW & GAP ANALYSIS ---
        if !store.is_run_active(&ticket_id, &run_id) {
            return;
        }
        let _ = store.set_active_stage(&ticket_id, &run_id, RunStage::SelfReviewing);
        let review_instructions = "You are a strict engineering self-reviewer. \
            Evaluate whether the work performed satisfies the objective, ALL acceptance criteria, any Installed Agent Skills, \
            and (for Coding tickets) that the full test suite passes completely. \
            Respond with ONLY a JSON object: {\"passed\": true|false, \"summary\": \"...\", \"gap_analysis\": \"...\"}. \
            If anything is missing, untested, failing tests, or incorrect, set \"passed\": false and provide a concrete, actionable \"gap_analysis\".";
        let test_eval_block = format_test_evaluation_block(iter_test_eval.as_ref());
        let review_prompt = format!(
            "{coding}\n\n\
             Objective:\n{obj}\n\n\
             Task Description:\n{desc}\n\n\
             Acceptance Criteria:\n{ac}\n\n\
             Installed Agent Skills:\n{skills}\n\n\
             Human / Review Comments:\n{comments}\n\n\
             Plan Executed:\n{plan}\n\n\
             Execution Log:\n{log}\n\n\
             Automated Full Test Suite Result:\n{tests}\n\n\
             Final Execution Summary:\n{summary}\n\n\
             Return JSON: {{\"passed\": bool, \"summary\": string, \"gap_analysis\": string}}",
            coding = coding_block,
            obj = initial_ticket.objective,
            desc = initial_ticket.description,
            ac = initial_ticket.acceptance_criteria,
            skills = skills_summary,
            comments = comments_block,
            plan = plan_text,
            log = exec_log_lines.join("\n"),
            tests = test_eval_block,
            summary = exec_summary,
        );
        let review_items = vec![serde_json::json!({"role": "user", "content": review_prompt})];
        let review_resp = match client
            .invoke(&cfg, &token, review_instructions, &review_items, &[])
            .await
        {
            Ok(r) => {
                record_response_usage(&store, &ticket_id, &cfg, &r);
                r
            }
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
        let verdict = apply_test_gate(parse_review_verdict(&review_raw), iter_test_eval.as_ref());

        if verdict.passed {
            if exec_summary.trim().is_empty() && !verdict.summary.trim().is_empty() {
                let _ = store.set_completion_summary(&ticket_id, &run_id, verdict.summary.clone());
            }
            let _ = store.append_trace(
                &ticket_id,
                Some(&run_id),
                iter,
                TraceKind::SelfReview,
                format!("Iteration {iter} Self-Review: PASS"),
                verdict.summary.clone(),
            );
            store
                .memory()
                .record_episode_async(
                    ticket_id.clone(),
                    "execution_agent".into(),
                    "self_review_pass".into(),
                    format!("Iteration {iter} Self-Review PASS"),
                    format!("{}\nExecution Summary: {}", verdict.summary, exec_summary),
                )
                .await;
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
                        "Execution agent satisfied acceptance criteria on iteration {iter}."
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
        store
            .memory()
            .record_episode_async(
                ticket_id.clone(),
                "execution_agent".into(),
                "gap_analysis".into(),
                format!("Iteration {iter} Self-Review Gap Analysis"),
                gap_text.clone(),
            )
            .await;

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
            if let Some(blocked_ticket) = store.get_ticket(&ticket_id) {
                store
                    .memory()
                    .record_blocker_async(blocked_ticket, reason)
                    .await;
            }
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

    if ticket.is_research() {
        run_research_review_agent(store, client, ticket, cfg, token, run_id).await;
        return;
    }

    if ticket.is_data_transform() {
        run_data_transform_review_agent(store, client, ticket, cfg, token, run_id).await;
        return;
    }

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

    let recalled = store
        .memory()
        .recall_for_execution_async(ticket.clone())
        .await;
    let memory_block = recalled.format_prompt_block();
    if !recalled.is_empty() {
        let _ = store.append_trace(
            &ticket_id,
            Some(&run_id),
            ticket.current_iteration,
            TraceKind::Memory,
            format!("Review {}", recalled.summary_line()),
            truncate_utf8(&memory_block, TRACE_PREVIEW_BYTES),
        );
    }

    // --- AUTOMATED FULL TEST SUITE EVALUATION (Coding tickets) ---
    let mut review_test_eval: Option<TestEvaluationResult> = None;
    if let Some(coding) = ticket.coding_config() {
        if coding.run_all_tests {
            if let Some(test_cmd) = resolve_coding_test_command(&ticket.workspace_dir, coding) {
                if !store.is_run_active(&ticket_id, &run_id) {
                    return;
                }
                let _ = store.set_active_stage(&ticket_id, &run_id, RunStage::Testing);
                let test_log = log_dir.join(format!("review_iter_{}_tests.log", ticket.current_iteration));
                let eval = run_coding_tests_async(
                    ticket.workspace_dir.clone(),
                    test_cmd,
                    test_log,
                    ticket.current_iteration,
                )
                .await;
                if !store.is_run_active(&ticket_id, &run_id) {
                    return;
                }
                let _ = store.set_latest_test_evaluation(&ticket_id, &run_id, eval.clone());
                let status_lbl = if eval.passed { "PASS" } else { "FAIL" };
                let _ = store.append_trace(
                    &ticket_id,
                    Some(&run_id),
                    ticket.current_iteration,
                    TraceKind::TestRun,
                    format!(
                        "Independent Evaluation • Test Suite: {status_lbl} (exit {}, {:.1}s)",
                        eval.exit_code,
                        eval.duration_ms as f64 / 1000.0
                    ),
                    format!(
                        "$ {}\n\n{}",
                        eval.command,
                        truncate_utf8(&eval.output, TRACE_PREVIEW_BYTES)
                    ),
                );
                review_test_eval = Some(eval);
            }
        }
    }

    let _ = store.set_active_stage(&ticket_id, &run_id, RunStage::AgentReviewing);
    let coding_block = format_coding_context_block(&ticket);
    let test_eval_block = format_test_evaluation_block(review_test_eval.as_ref());

    let prompt = format!(
        "Ticket: {id}\n\
         {coding}\n\
         Workspace: {ws}\n\
         Objective:\n{obj}\n\n\
         Task Description:\n{desc}\n\n\
         Acceptance Criteria:\n{ac}\n\n\
         Installed Agent Skills:\n{skills}\n\n\
         Automated Full Test Suite Evaluation:\n{tests}\n\n\
         Long-Term Memory Recall (Global Standards & Ticket History):\n{mem}\n\n\
         Human / Prior Comments:\n{comments}\n\n\
         Latest Execution Plan:\n{plan}\n\n\
         Task Completion Summary:\n{completion}\n\n\
         Verify the workspace output (and confirm all tests pass for Coding tickets) and return the JSON review verdict.",
        id = ticket.id,
        coding = coding_block,
        ws = ticket.workspace_dir.display(),
        obj = ticket.objective,
        desc = ticket.description,
        ac = ticket.acceptance_criteria,
        skills = format_installed_skills_summary(&ticket.skills),
        tests = test_eval_block,
        mem = memory_block,
        comments = format_comments_block(&ticket),
        plan = ticket.latest_plan.as_deref().unwrap_or("(none)"),
        completion = ticket.completion_summary.as_deref().unwrap_or("(none)"),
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
            Ok(r) => {
                record_response_usage(&store, &ticket_id, &cfg, &r);
                r
            }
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
    let verdict = apply_test_gate(
        parse_review_verdict(&final_reply),
        review_test_eval.as_ref(),
    );
    let review_result = ReviewResult {
        passed: verdict.passed,
        summary: verdict.summary.clone(),
        gap_analysis: verdict.gap_analysis.clone(),
        iteration: ticket.current_iteration,
        timestamp_ms: now_ms(),
    };
    let _ = store.set_latest_review_result(&ticket_id, &run_id, review_result);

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
                summary_detail: "Independent review passed; ready for human approval.".into(),
            },
        );
        store
            .memory()
            .record_episode_async(
                ticket_id.clone(),
                "review_agent".into(),
                "review_pass".into(),
                "Independent Review PASS".into(),
                verdict.summary.clone(),
            )
            .await;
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
pub async fn run_chat_turn(store: BoardStore, client: Arc<dyn LlmClient>, ticket_id: String) {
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
    let recalled = store
        .memory()
        .recall_for_execution_async(ticket.clone())
        .await;
    let memory_block = recalled.format_prompt_block();

    let instructions = format!(
        "{base_prompt}\n\n\
         You are the FreeHand Ticket Assistant chatting directly with the user inside Kanban ticket {id}.\n\
         Answer based on the ticket's current state, conversation history, long-term memory, and workspace ({ws}).\n\
         Stay read-only when using the bash tool to inspect files, git status/diff, or run checks/tests, \
         unless the user explicitly asks you to modify files in chat.\n\
         Do NOT assume the ticket has moved columns. Respond in clear, concise Markdown.\n\n\
         --- CURRENT TICKET STATE ---\n\
         {coding}\n\
         Status Column: {col}\n\
         Iteration: {iter}\n\
         Objective: {obj}\n\
         Description: {desc}\n\
         Acceptance Criteria:\n{ac}\n\
         Installed Agent Skills:\n{skills}\n\
         Latest Test Evaluation:\n{tests}\n\
         Blocked Reason: {blocked}\n\
         Latest Plan:\n{plan}\n\
         Task Completion Summary:\n{completion}\n\
         Latest Review Result:\n{review}\n\
         Latest Gap Analysis:\n{gap}\n\
         Review Comments:\n{comments}\n\
         Recent Execution Trace:\n{trace}\n\n\
         --- LONG-TERM MEMORY RECALL ---\n\
         {mem}",
        id = ticket.id,
        ws = ticket.workspace_dir.display(),
        coding = format_coding_context_block(&ticket),
        col = ticket.column.label(),
        iter = ticket.current_iteration,
        obj = ticket.objective,
        desc = if ticket.description.is_empty() {
            "(none)"
        } else {
            &ticket.description
        },
        ac = ticket.acceptance_criteria,
        skills = format_installed_skills_summary(&ticket.skills),
        tests = format_test_evaluation_block(ticket.latest_test_evaluation.as_ref()),
        blocked = ticket.blocked_reason.as_deref().unwrap_or("None"),
        plan = ticket.latest_plan.as_deref().unwrap_or("(none)"),
        completion = ticket.completion_summary.as_deref().unwrap_or("(none)"),
        review = format_review_result_block(&ticket),
        gap = ticket.latest_gap_analysis.as_deref().unwrap_or("(none)"),
        comments = format_comments_block(&ticket),
        trace = format_recent_trace_block(&ticket),
        mem = memory_block,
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
            Ok(r) => {
                record_response_usage(&store, &ticket_id, &cfg, &r);
                r
            }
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
            let output = run_bash_async(
                ticket.workspace_dir.clone(),
                cmd.clone(),
                timeout_s,
                out_file,
            )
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

#[derive(Debug, Default, Deserialize)]
struct ConsolidationExtraction {
    #[serde(default)]
    workspace_facts: Vec<String>,
    #[serde(default)]
    global_lessons: Vec<String>,
    #[serde(default)]
    workspace_lessons: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
struct CommentDistillation {
    #[serde(default)]
    scope: String, // "global" | "workspace" | "ticket"
    #[serde(default)]
    lesson: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    supersedes_ids: Vec<String>,
}

fn parse_json_payload<T: for<'de> Deserialize<'de>>(raw: &str) -> Option<T> {
    if let Ok(v) = serde_json::from_str::<T>(raw.trim()) {
        return Some(v);
    }
    for segment in raw.split("```") {
        let trimmed = segment.trim();
        let candidate = trimmed
            .strip_prefix("json")
            .or_else(|| trimmed.strip_prefix("JSON"))
            .unwrap_or(trimmed)
            .trim();
        if let Ok(v) = serde_json::from_str::<T>(candidate) {
            return Some(v);
        }
    }
    if let (Some(start), Some(end)) = (raw.find('{'), raw.rfind('}')) {
        if end > start {
            if let Ok(v) = serde_json::from_str::<T>(&raw[start..=end]) {
                return Some(v);
            }
        }
    }
    None
}

/// 6.5 Moving to `Done`: distills `ticket:{id}` traces into reusable `WorkspaceFact` and `Lesson` nodes
/// in `workspace:{hash}` and `global`, linked via `LEARNED_FROM` and `APPLIES_TO` edges.
pub async fn run_done_consolidation(
    store: BoardStore,
    client: Arc<dyn LlmClient>,
    ticket_id: String,
) {
    let Some(ticket) = store.get_ticket(&ticket_id) else {
        return;
    };
    let cfg = store.config();
    let token = resolve_token(&store, &cfg);

    let instructions = "You are a memory consolidation agent. Given a completed Kanban ticket's objective, plan, \
        gap analyses, review comments, and recent trace, extract concise, reusable long-term knowledge.\n\
        Respond with ONLY a JSON object:\n\
        {\"workspace_facts\": [\"repo-specific paths, commands, or quirks\"], \
         \"workspace_lessons\": [\"repo-specific coding or review rules\"], \
         \"global_lessons\": [\"general user preferences or standards applicable to all projects\"]}.\n\
        Keep each list to at most 3 high-signal items; use empty lists if nothing reusable was learned.";

    let prompt = format!(
        "Ticket: {id}\n\
         Workspace: {ws}\n\
         Objective: {obj}\n\
         Description: {desc}\n\
         Acceptance Criteria: {ac}\n\
         Latest Plan:\n{plan}\n\
         Task Completion Summary:\n{completion}\n\
         Latest Review Result:\n{review}\n\
         Latest Gap Analysis:\n{gap}\n\
         Review Comments:\n{comments}\n\
         Recent Trace:\n{trace}",
        id = ticket.id,
        ws = ticket.workspace_dir.display(),
        obj = ticket.objective,
        desc = ticket.description,
        ac = ticket.acceptance_criteria,
        plan = ticket.latest_plan.as_deref().unwrap_or("(none)"),
        completion = ticket.completion_summary.as_deref().unwrap_or("(none)"),
        review = format_review_result_block(&ticket),
        gap = ticket.latest_gap_analysis.as_deref().unwrap_or("(none)"),
        comments = format_comments_block(&ticket),
        trace = format_recent_trace_block(&ticket),
    );
    let items = vec![serde_json::json!({"role": "user", "content": prompt})];

    let extracted = match client.invoke(&cfg, &token, instructions, &items, &[]).await {
        Ok(resp) => {
            let (raw, _) = extract_reply_and_tool_calls(&resp);
            parse_json_payload::<ConsolidationExtraction>(&raw).unwrap_or_default()
        }
        Err(_) => ConsolidationExtraction::default(),
    };

    // Deterministic fallback if LLM returned nothing usable: promote human comments & summary
    let mut ws_facts = extracted.workspace_facts;
    let mut ws_lessons = extracted.workspace_lessons;
    let global_lessons = extracted.global_lessons;
    if ws_facts.is_empty() && ws_lessons.is_empty() && global_lessons.is_empty() {
        for c in &ticket.comments {
            if c.author == "human" && !c.body.trim().is_empty() {
                ws_lessons.push(c.body.trim().to_string());
            }
        }
        if ws_lessons.is_empty() {
            ws_facts.push(format!(
                "Completed ticket {} ({}): {}",
                ticket.id,
                ticket.objective,
                truncate_utf8(&ticket.acceptance_criteria, 200)
            ));
        }
    }

    let mem = store.memory();
    let ticket_clone = ticket.clone();
    let (facts_written, lessons_written) = tokio::task::spawn_blocking(move || {
        let wg = workspace_group(&ticket_clone.workspace_dir);
        let mut f_count = 0usize;
        let mut l_count = 0usize;
        for fact in ws_facts.into_iter().take(5) {
            if !fact.trim().is_empty()
                && mem
                    .record_workspace_fact(&ticket_clone.workspace_dir, &ticket_clone.id, &fact)
                    .is_ok()
            {
                f_count += 1;
            }
        }
        for lesson in ws_lessons.into_iter().take(5) {
            if !lesson.trim().is_empty()
                && mem
                    .record_lesson(
                        &wg,
                        Some(&ticket_clone.workspace_dir),
                        &ticket_clone.id,
                        &lesson,
                        "consolidated",
                        &[],
                    )
                    .is_ok()
            {
                l_count += 1;
            }
        }
        for lesson in global_lessons.into_iter().take(5) {
            if !lesson.trim().is_empty()
                && mem
                    .record_lesson(
                        GLOBAL_GROUP,
                        Some(&ticket_clone.workspace_dir),
                        &ticket_clone.id,
                        &lesson,
                        "consolidated",
                        &[],
                    )
                    .is_ok()
            {
                l_count += 1;
            }
        }
        let _ = mem.record_episode(
            &ticket_clone.id,
            "memory_consolidator",
            "consolidation",
            "Consolidated memory on Done",
            &format!(
                "Stored {f_count} workspace fact(s) and {l_count} lesson(s) in long-term memory."
            ),
        );
        (f_count, l_count)
    })
    .await
    .unwrap_or((0, 0));

    let _ = store.append_trace(
        &ticket_id,
        None,
        ticket.current_iteration,
        TraceKind::Memory,
        "Consolidated memory on Done",
        format!(
            "Stored {facts_written} workspace fact(s) and {lessons_written} lesson(s) in grit-core."
        ),
    );
}

/// 6.5 Human review comment distillation: extracts a reusable `Lesson` into `global` or `workspace:{hash}`
/// and invalidates any contradicted older lesson edges via `SUPERSEDES` + `InvalidateEdge`.
pub async fn run_human_comment_distillation(
    store: BoardStore,
    client: Arc<dyn LlmClient>,
    ticket_id: String,
    comment_body: String,
) {
    let Some(ticket) = store.get_ticket(&ticket_id) else {
        return;
    };
    let trimmed = comment_body.trim().to_string();
    if trimmed.is_empty() {
        return;
    }

    let wg = workspace_group(&ticket.workspace_dir);
    let mem_for_list = store.memory();
    let wg_clone = wg.clone();
    let existing_lessons = tokio::task::spawn_blocking(move || {
        let mut all = mem_for_list.list_active_lessons(GLOBAL_GROUP);
        all.extend(mem_for_list.list_active_lessons(&wg_clone));
        all
    })
    .await
    .unwrap_or_default();

    let existing_block = if existing_lessons.is_empty() {
        "None".to_string()
    } else {
        existing_lessons
            .iter()
            .take(20)
            .map(|l| format!("- id={} [{}]: {}", l.id, l.group_id, l.text))
            .collect::<Vec<_>>()
            .join("\n")
    };

    let cfg = store.config();
    let token = resolve_token(&store, &cfg);
    let instructions = "You extract reusable engineering lessons from human review comments and detect contradictions.\n\
        Respond with ONLY a JSON object:\n\
        {\"scope\": \"global\"|\"workspace\"|\"ticket\", \"lesson\": \"concise reusable rule\", \"category\": \"style|quality|architecture|workflow\", \"supersedes_ids\": [\"uuid-of-contradicted-rule\"]}.\n\
        Use \"global\" for preferences that apply to every project, \"workspace\" for repo-specific rules, or \"ticket\" if purely one-off.\n\
        Include any existing lesson UUID in \"supersedes_ids\" ONLY if the new human comment contradicts or replaces that older rule.";

    let prompt = format!(
        "Ticket: {id} ({obj})\n\
         Workspace: {ws}\n\
         New Human Review Comment:\n{comment}\n\n\
         Existing Active Lessons:\n{existing}",
        id = ticket.id,
        obj = ticket.objective,
        ws = ticket.workspace_dir.display(),
        comment = trimmed,
        existing = existing_block,
    );
    let items = vec![serde_json::json!({"role": "user", "content": prompt})];

    let distilled = match client.invoke(&cfg, &token, instructions, &items, &[]).await {
        Ok(resp) => {
            let (raw, _) = extract_reply_and_tool_calls(&resp);
            parse_json_payload::<CommentDistillation>(&raw)
        }
        Err(_) => None,
    };

    let (scope_group, lesson_text, category, supersedes_ids) = match distilled {
        Some(d) if !d.lesson.trim().is_empty() => {
            let scope = match d.scope.trim().to_ascii_lowercase().as_str() {
                "global" => GLOBAL_GROUP.to_string(),
                "workspace" => wg.clone(),
                _ => format!("ticket:{}", ticket.id),
            };
            let ids: Vec<Uuid> = d
                .supersedes_ids
                .iter()
                .filter_map(|s| Uuid::parse_str(s.trim()).ok())
                .collect();
            let cat = if d.category.trim().is_empty() {
                "human_feedback".to_string()
            } else {
                d.category.trim().to_string()
            };
            (scope, d.lesson.trim().to_string(), cat, ids)
        }
        _ => {
            // Deterministic fallback: persist human comment as a workspace-scoped lesson
            (
                wg.clone(),
                trimmed,
                "human_feedback".to_string(),
                Vec::new(),
            )
        }
    };

    let mem = store.memory();
    let scope_for_trace = scope_group.clone();
    let lesson_for_trace = lesson_text.clone();
    let superseded_count = supersedes_ids.len();
    let ws_dir = ticket.workspace_dir.clone();
    let tid = ticket.id.clone();

    let saved = tokio::task::spawn_blocking(move || {
        mem.record_lesson(
            &scope_group,
            Some(&ws_dir),
            &tid,
            &lesson_text,
            &category,
            &supersedes_ids,
        )
        .is_ok()
    })
    .await
    .unwrap_or(false);

    if saved {
        let detail = if superseded_count > 0 {
            format!(
                "Saved lesson in `{scope_for_trace}` (superseded {superseded_count} older rule(s)): {lesson_for_trace}"
            )
        } else {
            format!("Saved lesson in `{scope_for_trace}`: {lesson_for_trace}")
        };
        let _ = store.append_trace(
            &ticket_id,
            None,
            ticket.current_iteration,
            TraceKind::Memory,
            "Lesson extracted from human comment",
            detail,
        );
    }
}

fn format_review_result_block(ticket: &Ticket) -> String {
    let Some(res) = &ticket.latest_review_result else {
        return "(none)".to_string();
    };
    let status = if res.passed { "PASS" } else { "FAIL" };
    if res.gap_analysis.trim().is_empty() {
        format!("[{status} | iter {}]\n{}", res.iteration, res.summary)
    } else {
        format!(
            "[{status} | iter {}]\nSummary: {}\nGap Analysis: {}",
            res.iteration, res.summary, res.gap_analysis
        )
    }
}

#[derive(Debug, Clone, Default)]
pub struct TicketDraftRequest {
    pub objective: String,
    pub workspace_dir: PathBuf,
    pub existing_description: String,
    pub existing_acceptance_criteria: String,
    pub skills: Vec<InstalledSkill>,
    pub task_type: TaskType,
    pub coding: Option<CodingTicketConfig>,
    pub research: Option<crate::research::ResearchTicketConfig>,
    pub data_transform: Option<crate::data_transform::DataTransformTicketConfig>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketDraft {
    pub description: String,
    pub acceptance_criteria: String,
}

/// Parses a structured `TicketDraft` from raw LLM output.
/// Prefers JSON (`{"description": "...", "acceptance_criteria": "..."}`), with a Markdown fallback.
pub fn parse_ticket_draft(raw: &str) -> std::result::Result<TicketDraft, String> {
    if let Some(mut parsed) = parse_json_payload::<TicketDraft>(raw) {
        parsed.description = parsed.description.trim().to_string();
        parsed.acceptance_criteria = parsed.acceptance_criteria.trim().to_string();
        if !parsed.description.is_empty() || !parsed.acceptance_criteria.is_empty() {
            return Ok(parsed);
        }
    }

    // Fallback: attempt to split Markdown output containing an Acceptance Criteria heading/section.
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("LLM returned an empty response.".to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    if let Some(pos) = lower.find("acceptance criteria") {
        let before = trimmed[..pos]
            .trim()
            .trim_end_matches('#')
            .trim()
            .trim_start_matches('#')
            .trim();
        let desc = before
            .strip_prefix("Task Description")
            .or_else(|| before.strip_prefix("Description"))
            .unwrap_or(before)
            .trim_start_matches(':')
            .trim()
            .to_string();
        let after_heading = &trimmed[pos + "acceptance criteria".len()..];
        let ac = after_heading
            .trim_start_matches(':')
            .trim_start_matches('*')
            .trim()
            .to_string();
        if !desc.is_empty() || !ac.is_empty() {
            return Ok(TicketDraft {
                description: desc,
                acceptance_criteria: ac,
            });
        }
    }

    Err("Could not parse Description and Acceptance Criteria from LLM response.".to_string())
}

fn collect_workspace_listing(workspace_dir: &std::path::Path) -> String {
    if !workspace_dir.is_dir() {
        return "(workspace directory not yet available)".to_string();
    }
    let Ok(entries) = std::fs::read_dir(workspace_dir) else {
        return "(unable to list workspace directory)".to_string();
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') && name != ".github" {
                return None;
            }
            let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            Some(if is_dir { format!("{name}/") } else { name })
        })
        .collect();
    names.sort();
    if names.is_empty() {
        return "(empty directory)".to_string();
    }
    let total = names.len();
    let shown: Vec<String> = names.into_iter().take(30).collect();
    if total > shown.len() {
        format!("{}\n... ({} total entries)", shown.join(", "), total)
    } else {
        shown.join(", ")
    }
}

/// Generates a structured Task Description and verifiable Acceptance Criteria from an Objective
/// using the configured LLM provider, grounded in workspace structure and long-term memory.
pub async fn generate_ticket_draft(
    store: BoardStore,
    client: Arc<dyn LlmClient>,
    req: TicketDraftRequest,
) -> std::result::Result<TicketDraft, String> {
    let objective = req.objective.trim().to_string();
    if objective.is_empty() {
        return Err("Objective is required to generate a ticket draft.".to_string());
    }

    let ws_dir = req.workspace_dir.clone();
    let mem = store.memory();
    let (workspace_listing, memory_lessons) = tokio::task::spawn_blocking(move || {
        let listing = collect_workspace_listing(&ws_dir);
        let wg = workspace_group(&ws_dir);
        let mut lessons = mem.list_active_lessons(&wg);
        lessons.extend(mem.list_active_lessons(GLOBAL_GROUP));
        let lesson_block = if lessons.is_empty() {
            "None".to_string()
        } else {
            lessons
                .into_iter()
                .take(8)
                .map(|l| format!("- [{}] {}", l.group_id, l.text))
                .collect::<Vec<_>>()
                .join("\n")
        };
        (listing, lesson_block)
    })
    .await
    .unwrap_or_else(|_| ("(unavailable)".to_string(), "None".to_string()));

    let cfg = store.config();
    let token = resolve_token(&store, &cfg);

    let instructions = if req.task_type == TaskType::Research {
        "You are a concise research analyst drafting a Kanban Research Ticket. \
         Stay tightly scoped to the user's Research Objective:\n\
         - Treat Installed Agent Skills as citation/quality guidance, NOT permission to pad the ticket with redundant boilerplate.\n\
         Write:\n\
         1. `description`: a crisp, scannable Content Details brief (6-10 lines max) containing:\n\
            - 1-2 sentences stating the research goal and target audience.\n\
            - A `Required Sections:` Markdown bullet list naming 4-6 concrete report sections tailored to the Objective (e.g., Executive Summary, Comparative Analysis / Matrix, Key Findings & Risks, Actionable Recommendations — adapted directly to the Objective and any Sample Template headings).\n\
            - 2-3 specific questions or data points to extract from the source docs.\n\
         2. `acceptance_criteria`: 3-5 concise, verifiable Markdown bullet items (`- ...`) covering inline source citations (`[P-xxxx | filename]`), completeness of the Required Sections, honest gap reporting when source docs lack data, and writing the report to the configured output path.\n\
         Respond with ONLY a valid JSON object: {\"description\": \"...\", \"acceptance_criteria\": \"...\"}. \
         Do not wrap the response in extra prose outside the JSON object."
    } else if req.task_type == TaskType::DataTransform {
        "You are a concise analytics engineer drafting a Kanban dbt v2.0 + DuckDB Data Transformation Ticket. \
         Stay tightly scoped to the user's Objective and provided data source schemas:\n\
         Write:\n\
         1. `description`: a crisp 5-8 line Transformation Logic & Business Rules specification covering source tables, staging cleanup/casts, mart joins/aggregations, grain keys, and required dbt configs/YAML/SQL files.\n\
         2. `acceptance_criteria`: 3-5 concise, verifiable Markdown bullet items (`- ...`) covering dbt v2.0 config/YAML/SQL generation, `dbt parse --write-index --no-write-json`, `dbt compile`, `dbt build --target dev` passing with 0 test failures, and read-only raw data compliance.\n\
         Respond with ONLY a valid JSON object: {\"description\": \"...\", \"acceptance_criteria\": \"...\"}. \
         Do not wrap the response in extra prose outside the JSON object."
    } else {
        "You are a concise software engineer drafting a Kanban task ticket for an autonomous coding agent. \
         Stay STRICTLY scoped to the user's Objective:\n\
         - Preserve exact function signatures, types, and requirements stated in the Objective — do NOT invent alternative API designs (e.g. changing `&str` to `Cow`), extra helper variants, README/documentation updates, or extra lint/formatting gates (`clippy`, `rustfmt`, `eslint`) unless explicitly requested by the user.\n\
         - Treat Installed Agent Skills as quality guidance for execution, NOT permission to expand ticket scope.\n\
         Write:\n\
         1. `description`: a tight, actionable 3-6 line description covering only the requested behavior and core edge cases.\n\
         2. `acceptance_criteria`: 3-5 concise, verifiable Markdown bullet items (`- ...`) directly matching the Objective (plus unit tests and passing the project test suite for Coding tickets).\n\
         Respond with ONLY a valid JSON object: {\"description\": \"...\", \"acceptance_criteria\": \"...\"}. \
         Do not wrap the response in extra prose outside the JSON object."
    };

    let task_type_block = match (
        req.task_type,
        req.coding.as_ref(),
        req.research.as_ref(),
        req.data_transform.as_ref(),
    ) {
        (TaskType::DataTransform, _, _, Some(dt)) => {
            let mut dt_eff = dt.clone();
            if dt_eff.cached_schemas.is_empty()
                && crate::data_transform::resolve_duckdb_binary().is_some()
            {
                let ws_s = req.workspace_dir.clone();
                let src_s = dt_eff.data_source.clone();
                if let Ok(Ok(schemas)) = tokio::task::spawn_blocking(move || {
                    crate::data_transform::inspect_data_source_schemas(&ws_s, &src_s)
                })
                .await
                {
                    dt_eff.cached_schemas = schemas;
                }
            }
            format!(
                "{}\nIMPORTANT: Only reference columns that actually exist in the Inspected Source Schemas above — do NOT invent columns.",
                format_data_transform_spec_block(&req.workspace_dir, &dt_eff)
            )
        }
        (TaskType::Research, _, Some(r), _) => {
            let summary = crate::research::scan_source_docs_summary(
                &req.workspace_dir,
                &r.source_docs_subfolder,
                Some(&r.output_folder),
            );
            let sample_note = r
                .sample_template
                .as_ref()
                .map(|t| {
                    format!(
                        "Sample report template: `{}` (match format: {})",
                        t.file_name, r.match_sample_format
                    )
                })
                .unwrap_or_else(|| "Sample report template: none".into());
            format!(
                "Task Type: Research Report (Agentic SAG v2 golden-source retrieval)\n\
                 Source Docs Subfolder: `{}` ({})\n\
                 Sample Files: {}\n\
                 Output Report Path: `{}`\n\
                 {sample_note}\n\
                 Draft Content Details (required sections/questions/tables) and Acceptance Criteria focused on golden-source citations, completeness, accuracy, and report output.",
                r.source_docs_subfolder,
                summary.format_badge(),
                if summary.sample_files.is_empty() {
                    "(none)".to_string()
                } else {
                    summary.sample_files.join(", ")
                },
                r.resolve_report_rel_path(&objective)
            )
        }
        (TaskType::Coding, Some(c), _, _) => {
            let repo = c
                .repo_url
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("(local workspace)");
            let lang = c
                .effective_language()
                .map(|l| l.label())
                .unwrap_or("Auto-detect");
            let test_cmd = resolve_coding_test_command(&req.workspace_dir, c)
                .unwrap_or_else(|| "all project tests".to_string());
            format!(
                "Task Type: Coding\nGitHub Repository: {repo}\nProgramming Language: {lang}\nEvaluation Policy: {}",
                if c.run_all_tests {
                    format!("Must run and pass all tests (`{test_cmd}`)")
                } else {
                    "Standard review".to_string()
                }
            )
        }
        (TaskType::Coding, None, _, _) => {
            "Task Type: Coding\nEvaluation Policy: Must run and pass all tests".to_string()
        }
        (TaskType::Research, _, None, _) => {
            "Task Type: Research Report (Agentic SAG v2 golden-source retrieval)".to_string()
        }
        (TaskType::DataTransform, _, _, None) => {
            "Task Type: Data Transformation (dbt v2.0 + DuckDB + DuckLake/Parquet)".to_string()
        }
        (TaskType::General, _, _, _) => "Task Type: General".to_string(),
    };

    let prompt = format!(
        "{task_type_block}\n\n\
         Objective (stay strictly within this scope — do not invent unrequested API changes, docs, or extra gates):\n{obj}\n\n\
         Workspace Path: {ws}\n\
         Workspace Top-Level Entries:\n{listing}\n\n\
         Installed Agent Skills (reference for quality only — do not inflate scope):\n{skills}\n\n\
         Known Workspace / Global Conventions:\n{lessons}\n\n\
         Existing Draft Description (refine if provided):\n{desc}\n\n\
         Existing Draft Acceptance Criteria (refine if provided):\n{ac}\n\n\
         Return ONLY JSON: {{\"description\": string, \"acceptance_criteria\": string}}",
        task_type_block = task_type_block,
        obj = objective,
        ws = req.workspace_dir.display(),
        listing = workspace_listing,
        skills = format_installed_skills_summary(&req.skills),
        lessons = memory_lessons,
        desc = if req.existing_description.trim().is_empty() {
            "(none)"
        } else {
            req.existing_description.trim()
        },
        ac = if req.existing_acceptance_criteria.trim().is_empty() {
            "(none)"
        } else {
            req.existing_acceptance_criteria.trim()
        },
    );
    let items = vec![serde_json::json!({"role": "user", "content": prompt})];
    let resp = client
        .invoke(&cfg, &token, instructions, &items, &[])
        .await?;
    let (raw, _) = extract_reply_and_tool_calls(&resp);
    parse_ticket_draft(&raw)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResearchPlan {
    pub report_outline: Vec<String>,
    pub queries: Vec<String>,
    pub raw: String,
}

pub fn parse_research_plan(raw: &str, fallback_objective: &str) -> ResearchPlan {
    if let Some(v) = parse_json_payload::<Value>(raw) {
        let outline: Vec<String> = v
            .get("report_outline")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let queries: Vec<String> = v
            .get("queries")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .take(4)
                    .collect()
            })
            .unwrap_or_default();
        if !queries.is_empty() {
            return ResearchPlan {
                report_outline: outline,
                queries,
                raw: raw.trim().to_string(),
            };
        }
    }
    // Fallback: extract numbered/bulleted lines or use the objective verbatim.
    let mut queries = Vec::new();
    for line in raw.lines() {
        let t = line.trim();
        let cleaned = t
            .strip_prefix("- ")
            .or_else(|| t.strip_prefix("* "))
            .or_else(|| {
                let idx = t.find(". ")?;
                if t[..idx].chars().all(|c| c.is_ascii_digit()) && idx > 0 {
                    Some(&t[idx + 2..])
                } else {
                    None
                }
            });
        if let Some(q) = cleaned {
            let qt = q.trim();
            if !qt.is_empty() && qt.len() >= 4 {
                queries.push(qt.to_string());
                if queries.len() >= 5 {
                    break;
                }
            }
        }
    }
    if queries.is_empty() {
        queries.push(fallback_objective.trim().to_string());
    }
    ResearchPlan {
        report_outline: Vec::new(),
        queries,
        raw: raw.trim().to_string(),
    }
}

pub fn parse_research_quality_scores(
    raw: &str,
    min_score: u8,
    has_template: bool,
    iteration: u32,
) -> crate::research::ResearchQualityScores {
    use crate::research::ResearchQualityScores;
    if let Some(v) = parse_json_payload::<Value>(raw) {
        let clamp_u8 = |key: &str, default_v: u8| -> u8 {
            v.get(key)
                .and_then(|x| x.as_u64().or_else(|| x.as_f64().map(|f| f.round() as u64)))
                .map(|n| n.min(100) as u8)
                .unwrap_or(default_v)
        };
        let str_field = |key: &str| -> String {
            v.get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string()
        };
        let raw_passed = v.get("passed").and_then(Value::as_bool).unwrap_or(false);
        let default_score = if raw_passed { 80 } else { 50 };
        let relevancy = clamp_u8("relevancy", default_score);
        let completeness = clamp_u8("completeness", default_score);
        let accuracy = clamp_u8("accuracy", default_score);
        let format_adherence = if has_template || v.get("format_adherence").is_some() {
            v.get("format_adherence")
                .and_then(|x| x.as_u64().or_else(|| x.as_f64().map(|f| f.round() as u64)))
                .map(|n| n.min(100) as u8)
        } else {
            None
        };
        let overall = ResearchQualityScores::compute_overall(
            relevancy,
            completeness,
            accuracy,
            format_adherence,
        );
        let meets = relevancy >= min_score && completeness >= min_score && accuracy >= min_score;
        let passed = raw_passed && meets;
        let mut gap = str_field("gap_analysis");
        if raw_passed && !meets {
            let note = format!(
                "Quality score threshold ({min_score}/100) not met: relevancy={relevancy}, completeness={completeness}, accuracy={accuracy}."
            );
            gap = if gap.is_empty() {
                note
            } else {
                format!("{note}\n{gap}")
            };
        }
        return ResearchQualityScores {
            relevancy,
            relevancy_notes: str_field("relevancy_notes"),
            completeness,
            completeness_notes: str_field("completeness_notes"),
            accuracy,
            accuracy_notes: str_field("accuracy_notes"),
            format_adherence,
            format_notes: str_field("format_notes"),
            overall,
            passed,
            summary: str_field("summary"),
            gap_analysis: gap,
            iteration,
            timestamp_ms: now_ms(),
        };
    }

    let verdict = parse_review_verdict(raw);
    let score = if verdict.passed { 80 } else { 45 };
    ResearchQualityScores {
        relevancy: score,
        relevancy_notes: String::new(),
        completeness: score,
        completeness_notes: String::new(),
        accuracy: score,
        accuracy_notes: String::new(),
        format_adherence: if has_template { Some(score) } else { None },
        format_notes: String::new(),
        overall: score,
        passed: verdict.passed && score >= min_score,
        summary: verdict.summary,
        gap_analysis: verdict.gap_analysis,
        iteration,
        timestamp_ms: now_ms(),
    }
}

fn build_decision_scorer(
    store: &BoardStore,
    client: Arc<dyn LlmClient>,
    cfg: &KanbanConfig,
    token: &str,
) -> Arc<dyn crate::sag2::DecisionScorer> {
    if cfg.decision_model_mode == crate::research::DecisionModelMode::Gemini {
        if let Some(api_key) = store.resolve_gemini_api_key() {
            return Arc::new(crate::sag2::GeminiDecisionScorer::new(
                api_key,
                cfg.gemini_decision_model.clone(),
            ));
        }
    }
    Arc::new(crate::sag2::SystemLlmDecisionScorer::new(
        client,
        cfg.clone(),
        token.to_string(),
    ))
}

fn format_verified_passages_block(passages: &[crate::sag2::PassageRecord]) -> String {
    if passages.is_empty() {
        return "(No passages retrieved from golden-source docs)".to_string();
    }
    passages
        .iter()
        .map(|p| {
            format!(
                "### [{} | {} | {}]\n{}",
                p.passage_id, p.rel_path, p.heading, p.body
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Executes the Research workflow:
/// Ingest (recursive TXT/MD/PDF/DOCX -> SAG2 FTS5) -> Loop (Plan -> Agentic SAG2 Retrieve ->
/// Write Report -> Self-Evaluate) -> AgentReview.
async fn run_research_execution_agent(
    store: BoardStore,
    client: Arc<dyn LlmClient>,
    ticket: Ticket,
    cfg: KanbanConfig,
    token: String,
    run_id: String,
) {
    let ticket_id = ticket.id.clone();
    let res_cfg = ticket.research_config().cloned().unwrap_or_default();
    let db_path = store.sag2_db_path(&ticket_id);
    let report_rel_path = res_cfg.resolve_report_rel_path(&ticket.objective);
    let report_abs_path = res_cfg
        .resolve_output_dir(&ticket.workspace_dir)
        .join(res_cfg.resolve_report_filename(&ticket.objective));

    // --- PHASE 0: INGESTION INTO SAG v2 FTS5 ---
    let _ = store.set_active_stage(&ticket_id, &run_id, RunStage::Ingesting);
    let ws_clone = ticket.workspace_dir.clone();
    let res_cfg_clone = res_cfg.clone();
    let ingest_res = tokio::task::spawn_blocking(move || {
        crate::research::discover_and_convert_docs(&ws_clone, &res_cfg_clone)
    })
    .await;

    let (docs, warnings) = match ingest_res {
        Ok(Ok(pair)) => pair,
        Ok(Err(err)) => {
            let reason = format!("Research document ingestion failed: {err}");
            let _ = store.append_trace(&ticket_id, Some(&run_id), 0, TraceKind::Error, "Ingestion failed", &reason);
            let _ = store.complete_agent_run(
                &ticket_id,
                &run_id,
                RunOutcome {
                    target_column: Column::Blocked,
                    blocked_reason: Some(reason.clone()),
                    increment_rejections: false,
                    reset_rejections: false,
                    summary_title: "Moved to Blocked (ingestion failed)".into(),
                    summary_detail: reason,
                },
            );
            return;
        }
        Err(err) => {
            let reason = format!("Ingestion task error: {err}");
            let _ = store.complete_agent_run(
                &ticket_id,
                &run_id,
                RunOutcome {
                    target_column: Column::Blocked,
                    blocked_reason: Some(reason.clone()),
                    increment_rejections: false,
                    reset_rejections: false,
                    summary_title: "Moved to Blocked (ingestion error)".into(),
                    summary_detail: reason,
                },
            );
            return;
        }
    };

    let docs_converted = docs.iter().filter(|d| d.converted_to_md).count();
    let mut sag_store = match crate::sag2::Sag2Store::open(&db_path, crate::sag2::Sag2Config::default()) {
        Ok(s) => s,
        Err(err) => {
            let reason = format!("Failed to open SAG2 database: {err}");
            let _ = store.complete_agent_run(
                &ticket_id,
                &run_id,
                RunOutcome {
                    target_column: Column::Blocked,
                    blocked_reason: Some(reason.clone()),
                    increment_rejections: false,
                    reset_rejections: false,
                    summary_title: "Moved to Blocked (SAG2 init error)".into(),
                    summary_detail: reason,
                },
            );
            return;
        }
    };
    let ingest_stats = match sag_store.ingest_documents(&docs) {
        Ok(st) => st,
        Err(err) => {
            let reason = format!("SAG2 indexing failed: {err}");
            let _ = store.complete_agent_run(
                &ticket_id,
                &run_id,
                RunOutcome {
                    target_column: Column::Blocked,
                    blocked_reason: Some(reason.clone()),
                    increment_rejections: false,
                    reset_rejections: false,
                    summary_title: "Moved to Blocked (SAG2 indexing error)".into(),
                    summary_detail: reason,
                },
            );
            return;
        }
    };

    let shallow_corpus_warning =
        crate::research::assess_shallow_corpus(&docs, ingest_stats.passages_indexed);
    let mut metrics = crate::research::ResearchRunMetrics {
        ingest_duration_ms: ingest_stats.duration_ms,
        docs_ingested: ingest_stats.docs_indexed,
        docs_converted,
        passages_indexed: ingest_stats.passages_indexed,
        report_rel_path: Some(report_rel_path.clone()),
        shallow_corpus_warning: shallow_corpus_warning.clone(),
        ..Default::default()
    };
    let _ = store.set_research_metrics(&ticket_id, &run_id, metrics.clone());

    let catalog_lines: Vec<String> = docs
        .iter()
        .map(|d| format!("- `{}` ({}{}) — {}", d.rel_path, d.source_format, if d.converted_to_md { "→md" } else { "" }, d.title))
        .collect();
    let warn_note = if warnings.is_empty() {
        String::new()
    } else {
        format!("\n\nSkipped/warnings:\n- {}", warnings.join("\n- "))
    };
    let shallow_note = shallow_corpus_warning
        .as_ref()
        .map(|w| format!("\n\n⚠ {w}"))
        .unwrap_or_default();
    let _ = store.append_trace(
        &ticket_id,
        Some(&run_id),
        0,
        TraceKind::System,
        format!(
            "Ingested {} doc(s) → {} SAG2 passage(s) ({}ms)",
            ingest_stats.docs_indexed, ingest_stats.passages_indexed, ingest_stats.duration_ms
        ),
        format!(
            "Decision model: {} ({})\nSource folder: `{}`\n\nCatalog:\n{}{warn_note}{shallow_note}",
            cfg.decision_model_mode.label(),
            if cfg.decision_model_mode == crate::research::DecisionModelMode::Gemini {
                if store.resolve_gemini_api_key().is_some() {
                    cfg.gemini_decision_model.as_str()
                } else {
                    "fallback: no Gemini key set"
                }
            } else {
                cfg.model_id.as_str()
            },
            res_cfg.source_docs_subfolder,
            catalog_lines.join("\n")
        ),
    );

    let skills_block = format_installed_skills_block(&ticket.skills);
    let comments_block = format_comments_block(&ticket);
    let template_block = if res_cfg.match_sample_format {
        res_cfg.sample_template.as_ref().map(|t| {
            format!(
                "Sample Report Format Template (`{}`) — STRICTLY follow this structure, section headings, tone, and table style:\n\n{}",
                t.file_name, t.markdown_content
            )
        }).unwrap_or_default()
    } else {
        String::new()
    };

    let sag_store = Arc::new(sag_store);
    let scorer = build_decision_scorer(&store, client.clone(), &cfg, &token);
    let mut prior_gap = ticket.latest_gap_analysis.clone();
    let mut evidence_map: BTreeMap<String, crate::sag2::PassageRecord> = BTreeMap::new();

    for iter in 1..=cfg.max_iterations {
        if !store.is_run_active(&ticket_id, &run_id) {
            return;
        }
        let _ = store.set_iteration(&ticket_id, &run_id, iter);

        // --- PHASE 1: RESEARCH QUERY PLANNING ---
        let _ = store.set_active_stage_with_detail(
            &ticket_id,
            &run_id,
            RunStage::Planning,
            Some("Query plan".into()),
        );
        let plan_instructions = if evidence_map.is_empty() {
            "You are a senior research planning agent. \
             Decompose the user's Research Objective and Content Details into a structured report outline and \
             2 to 3 focused, non-overlapping retrieval queries for the Agentic SAG2 golden-source database. \
             Include any missing aspects from prior gap analysis or human feedback. \
             Output STRICT JSON only: {\"report_outline\": [\"...\"], \"queries\": [\"...\"]}."
        } else {
            "You are a senior research planning agent revising a research report. \
             You ALREADY have verified passages from previous iterations. \
             Emit ONLY 1 to 2 targeted retrieval queries to fill the specific missing items in Prior Gap Analysis (do not repeat already-answered queries). \
             Output STRICT JSON only: {\"report_outline\": [\"...\"], \"queries\": [\"...\"]}."
        };
        let plan_prompt = format!(
            "Ticket: {}\n\
             Research Objective:\n{}\n\n\
             Content Details:\n{}\n\n\
             Acceptance Criteria:\n{}\n\n\
             Golden-Source Document Catalog:\n{}\n\n\
             {}\n\n\
             Already Verified Passages Collected: {}\n\n\
             Installed Skills:\n{skills_block}\n\n\
             Human / Review Comments:\n{comments_block}\n\n\
             Prior Gap Analysis (address every gap!):\n{}",
            ticket.id,
            ticket.objective,
            ticket.description,
            ticket.acceptance_criteria,
            catalog_lines.join("\n"),
            if template_block.is_empty() {
                "Sample Report Template: None".to_string()
            } else {
                format!(
                    "Sample Template Headings: {}",
                    res_cfg
                        .sample_template
                        .as_ref()
                        .map(|t| t.outline_headings.join(" | "))
                        .unwrap_or_default()
                )
            },
            evidence_map.len(),
            prior_gap.as_deref().unwrap_or("None")
        );
        let plan_items = vec![serde_json::json!({"type": "message", "role": "user", "content": plan_prompt})];
        let plan_resp = match client.invoke(&cfg, &token, plan_instructions, &plan_items, &[]).await {
            Ok(r) => {
                record_response_usage(&store, &ticket_id, &cfg, &r);
                r
            }
            Err(err) => {
                let reason = format!("Research planning failed: {err}");
                let _ = store.complete_agent_run(
                    &ticket_id,
                    &run_id,
                    RunOutcome {
                        target_column: Column::Blocked,
                        blocked_reason: Some(reason.clone()),
                        increment_rejections: false,
                        reset_rejections: false,
                        summary_title: "Moved to Blocked (plan error)".into(),
                        summary_detail: reason,
                    },
                );
                return;
            }
        };
        let (plan_text, _) = extract_reply_and_tool_calls(&plan_resp);
        let plan = parse_research_plan(&plan_text, &ticket.objective);
        metrics.queries_planned += plan.queries.len();
        let plan_md = format!(
            "### Report Outline\n{}\n\n### SAG2 Queries\n{}",
            if plan.report_outline.is_empty() {
                "- (Default grounded structure)".to_string()
            } else {
                plan.report_outline
                    .iter()
                    .map(|s| format!("- {s}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            },
            plan.queries
                .iter()
                .enumerate()
                .map(|(i, q)| format!("{}. {q}", i + 1))
                .collect::<Vec<_>>()
                .join("\n")
        );
        let _ = store.set_latest_plan(&ticket_id, &run_id, plan_md.clone());
        let _ = store.append_trace(
            &ticket_id,
            Some(&run_id),
            iter,
            TraceKind::Plan,
            format!("Iter {iter}/{}: Research Query Plan ({} queries)", cfg.max_iterations, plan.queries.len()),
            plan_md,
        );

        // --- PHASE 2: AGENTIC SAG v2 RETRIEVAL (PARALLEL BOUNDED BATCHES OF 3) ---
        let total_queries = plan.queries.len();
        let _ = store.set_active_stage_with_detail(
            &ticket_id,
            &run_id,
            RunStage::Retrieving,
            Some(format!("Q 0/{total_queries}")),
        );
        let mut completed_queries = 0usize;
        let indexed_queries: Vec<(usize, String)> = plan
            .queries
            .iter()
            .cloned()
            .enumerate()
            .collect();
        for batch in indexed_queries.chunks(3) {
            if !store.is_run_active(&ticket_id, &run_id) {
                return;
            }
            let mut join_set = tokio::task::JoinSet::new();
            for (q_ix, query) in batch.iter().cloned() {
                let sag_ref = sag_store.clone();
                let client_ref = client.clone();
                let cfg_ref = cfg.clone();
                let token_ref = token.clone();
                let scorer_ref = scorer.clone();
                join_set.spawn(async move {
                    let out = crate::sag2::run_agentic_sag2_query(
                        sag_ref.as_ref(),
                        &query,
                        client_ref,
                        &cfg_ref,
                        &token_ref,
                        Some(scorer_ref.as_ref()),
                    )
                    .await;
                    (q_ix, query, out)
                });
            }

            let mut batch_results = Vec::with_capacity(batch.len());
            while let Some(res) = join_set.join_next().await {
                if let Ok((q_ix, query, sag_out)) = res {
                    completed_queries += 1;
                    let _ = store.set_active_stage_with_detail(
                        &ticket_id,
                        &run_id,
                        RunStage::Retrieving,
                        Some(format!("Q {completed_queries}/{total_queries}")),
                    );
                    batch_results.push((q_ix, query, sag_out));
                }
            }
            // Keep trace entries in deterministic plan order
            batch_results.sort_by_key(|(q_ix, _, _)| *q_ix);
            for (q_ix, query, sag_out) in batch_results {
                metrics.tool_calls_used += sag_out.tool_calls_used;
                metrics.bm25_ms += sag_out.bm25_ms;
                metrics.expansion_ms += sag_out.expansion_ms;
                metrics.jev_ms += sag_out.jev_ms;
                metrics.jev_degraded_count += sag_out.jev_degraded_count;
                metrics.hallucinated_ids_dropped += sag_out.hallucinated_ids_dropped;
                if sag_out.budget_exhausted {
                    metrics.budget_exhausted_count += 1;
                }
                for p in sag_out.verified_passages {
                    evidence_map.entry(p.passage_id.clone()).or_insert(p);
                }
                metrics.verified_passages_count = evidence_map.len();
                let _ = store.set_research_metrics(&ticket_id, &run_id, metrics.clone());

                let trace_detail = format!(
                    "Query: `{query}`\nTool calls: {} | Verified passages total: {} | Hallucinated dropped: {}{}\n\n{}\n\nIntent: {}",
                    sag_out.tool_calls_used,
                    evidence_map.len(),
                    sag_out.hallucinated_ids_dropped,
                    if sag_out.budget_exhausted { " [budget exhausted]" } else { "" },
                    sag_out.search_trace.join("\n"),
                    if sag_out.intent_summary.is_empty() { "—" } else { &sag_out.intent_summary }
                );
                let _ = store.append_trace(
                    &ticket_id,
                    Some(&run_id),
                    iter,
                    TraceKind::SagSearch,
                    format!("Iter {iter} • SAG2 Query {}/{total_queries} ({} calls)", q_ix + 1, sag_out.tool_calls_used),
                    trace_detail,
                );
            }
        }

        if !store.is_run_active(&ticket_id, &run_id) {
            return;
        }

        // --- PHASE 3: GROUNDED REPORT WRITING ---
        let _ = store.set_active_stage(&ticket_id, &run_id, RunStage::Drafting);
        let verified_list: Vec<crate::sag2::PassageRecord> = evidence_map.values().cloned().collect();
        let evidence_block = format_verified_passages_block(&verified_list);
        let write_instructions = "You are a senior research analyst writing a comprehensive, well-structured Markdown research report. \
            Ground EVERY factual claim strictly in the provided Verified Golden-Source Passages and cite them inline as `[P-xxxx | filename]`. \
            Do NOT fabricate numbers, quotes, citations, or facts absent from the passages. \
            If a Sample Report Format Template is provided, mirror its headings, layout, and tone faithfully. \
            Output ONLY the final Markdown report.";
        let write_prompt = format!(
            "Objective:\n{}\n\n\
             Content Details:\n{}\n\n\
             Acceptance Criteria:\n{}\n\n\
             Installed Research Skills:\n{skills_block}\n\n\
             {}\n\n\
             Prior Gap Analysis (fix every item!):\n{}\n\n\
             Verified Golden-Source Passages ({} total):\n{evidence_block}",
            ticket.objective,
            ticket.description,
            ticket.acceptance_criteria,
            template_block,
            prior_gap.as_deref().unwrap_or("None"),
            verified_list.len()
        );
        let write_items = vec![serde_json::json!({"type": "message", "role": "user", "content": write_prompt})];
        let write_resp = match client.invoke(&cfg, &token, write_instructions, &write_items, &[]).await {
            Ok(r) => {
                record_response_usage(&store, &ticket_id, &cfg, &r);
                r
            }
            Err(err) => {
                let reason = format!("Report generation failed: {err}");
                let _ = store.complete_agent_run(
                    &ticket_id,
                    &run_id,
                    RunOutcome {
                        target_column: Column::Blocked,
                        blocked_reason: Some(reason.clone()),
                        increment_rejections: false,
                        reset_rejections: false,
                        summary_title: "Moved to Blocked (report write error)".into(),
                        summary_detail: reason,
                    },
                );
                return;
            }
        };
        let (report_md, _) = extract_reply_and_tool_calls(&write_resp);
        if let Some(parent) = report_abs_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let art_kind = if report_abs_path.exists() {
            ArtifactKind::Modified
        } else {
            ArtifactKind::Created
        };
        if let Err(e) = std::fs::write(&report_abs_path, &report_md) {
            let reason = format!("Failed to write report to {}: {e}", report_abs_path.display());
            let _ = store.complete_agent_run(
                &ticket_id,
                &run_id,
                RunOutcome {
                    target_column: Column::Blocked,
                    blocked_reason: Some(reason.clone()),
                    increment_rejections: false,
                    reset_rejections: false,
                    summary_title: "Moved to Blocked (file write error)".into(),
                    summary_detail: reason,
                },
            );
            return;
        }
        let _ = store.set_artifacts(
            &ticket_id,
            &run_id,
            vec![ArtifactChange {
                kind: art_kind,
                path: report_rel_path.clone(),
            }],
        );
        let summary = format!(
            "Generated research report at `{report_rel_path}` ({} chars, {} verified golden-source passages from {} docs).",
            report_md.chars().count(),
            verified_list.len(),
            metrics.docs_ingested
        );
        let _ = store.set_completion_summary(&ticket_id, &run_id, summary.clone());
        let _ = store.append_trace(
            &ticket_id,
            Some(&run_id),
            iter,
            TraceKind::Step,
            format!("Iter {iter} • Report written to {report_rel_path}"),
            format!("{summary}\n\n{}", truncate_utf8(&report_md, TRACE_PREVIEW_BYTES)),
        );

        // --- PHASE 4: SELF-EVALUATION ---
        let _ = store.set_active_stage(&ticket_id, &run_id, RunStage::SelfReviewing);
        let eval_instructions = "You are a strict Research Self-Evaluation Agent. \
            Evaluate whether the generated report is complete, factually accurate against the golden-source passages, \
            and adheres to the user's Objective, Content Details, Acceptance Criteria, and Sample Template (if provided). \
            Respond with STRICT JSON only: {\"passed\": true|false, \"summary\": \"...\", \"gap_analysis\": \"...\"}.";
        let eval_prompt = format!(
            "Objective:\n{}\n\nContent Details:\n{}\n\nAcceptance Criteria:\n{}\n\n{}\n\n\
             Generated Report (`{report_rel_path}`):\n{}\n\n\
             Verified Golden-Source Passages:\n{}",
            ticket.objective,
            ticket.description,
            ticket.acceptance_criteria,
            template_block,
            truncate_utf8(&report_md, 14_000),
            truncate_utf8(&evidence_block, 14_000)
        );
        let eval_items = vec![serde_json::json!({"type": "message", "role": "user", "content": eval_prompt})];
        let eval_resp = match client.invoke(&cfg, &token, eval_instructions, &eval_items, &[]).await {
            Ok(r) => {
                record_response_usage(&store, &ticket_id, &cfg, &r);
                r
            }
            Err(err) => {
                let reason = format!("Research self-evaluation failed: {err}");
                let _ = store.complete_agent_run(
                    &ticket_id,
                    &run_id,
                    RunOutcome {
                        target_column: Column::Blocked,
                        blocked_reason: Some(reason.clone()),
                        increment_rejections: false,
                        reset_rejections: false,
                        summary_title: "Moved to Blocked (eval error)".into(),
                        summary_detail: reason,
                    },
                );
                return;
            }
        };
        let (eval_text, _) = extract_reply_and_tool_calls(&eval_resp);
        let verdict = parse_review_verdict(&eval_text);

        if verdict.passed {
            let _ = store.append_trace(
                &ticket_id,
                Some(&run_id),
                iter,
                TraceKind::SelfReview,
                format!("Iter {iter} Self-Evaluation: PASS"),
                &verdict.summary,
            );
            let _ = store.complete_agent_run(
                &ticket_id,
                &run_id,
                RunOutcome {
                    target_column: Column::AgentReview,
                    blocked_reason: None,
                    increment_rejections: false,
                    reset_rejections: false,
                    summary_title: "Moved to Agent Review (quality scoring)".into(),
                    summary_detail: verdict.summary,
                },
            );
            return;
        }

        let gap = if verdict.gap_analysis.trim().is_empty() {
            verdict.summary.clone()
        } else {
            verdict.gap_analysis.clone()
        };
        prior_gap = Some(gap.clone());
        let _ = store.set_latest_gap(&ticket_id, &run_id, gap.clone());
        let _ = store.append_trace(
            &ticket_id,
            Some(&run_id),
            iter,
            TraceKind::GapAnalysis,
            format!("Iter {iter} Self-Evaluation: FAIL (looping back to planning)"),
            &gap,
        );
        if iter == cfg.max_iterations {
            let reason = format!(
                "Max iterations ({}) reached without passing research self-evaluation. Latest gap:\n{gap}",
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
                    summary_detail: reason,
                },
            );
            return;
        }
    }
}

/// Independent Agent Review for Research tickets: computes 0..=100 scores for
/// Content Relevancy, Completeness, Accuracy, and optional Format Adherence.
async fn run_research_review_agent(
    store: BoardStore,
    client: Arc<dyn LlmClient>,
    ticket: Ticket,
    cfg: KanbanConfig,
    token: String,
    run_id: String,
) {
    let ticket_id = ticket.id.clone();
    let res_cfg = ticket.research_config().cloned().unwrap_or_default();
    let has_template = res_cfg.match_sample_format && res_cfg.sample_template.is_some();
    let report_rel = res_cfg.resolve_report_rel_path(&ticket.objective);
    let report_abs = res_cfg
        .resolve_output_dir(&ticket.workspace_dir)
        .join(res_cfg.resolve_report_filename(&ticket.objective));
    let report_md = std::fs::read_to_string(&report_abs).unwrap_or_default();

    let _ = store.set_active_stage(&ticket_id, &run_id, RunStage::AgentReviewing);

    let db_path = store.sag2_db_path(&ticket_id);
    let evidence_block = if db_path.exists() {
        crate::sag2::Sag2Store::open(&db_path, crate::sag2::Sag2Config::default())
            .ok()
            .map(|s| {
                let hits = s.fetch_bm25_pool(&ticket.objective, 16);
                format_verified_passages_block(&hits)
            })
            .unwrap_or_default()
    } else {
        String::new()
    };

    let template_note = if has_template {
        res_cfg
            .sample_template
            .as_ref()
            .map(|t| format!("Sample Format Template (`{}`):\n{}", t.file_name, truncate_utf8(&t.markdown_content, 6_000)))
            .unwrap_or_default()
    } else {
        String::new()
    };

    let instructions = format!(
        "You are an INDEPENDENT RESEARCH QUALITY REVIEW AGENT.\n\
         Evaluate the generated report strictly against the user's Objective, Content Details, Acceptance Criteria, \
         and golden-source SAG2 passages{}.\n\
         Assign integer scores from 0 to 100 for:\n\
         - `relevancy`: How tightly the report addresses the user's Objective and Content Details.\n\
         - `completeness`: Whether all requested questions, sections, and acceptance criteria are thoroughly covered.\n\
         - `accuracy`: Whether claims, figures, and citations are strictly faithful to the golden-source passages.\n\
         {}\
         Pass threshold: relevancy, completeness, and accuracy MUST each be >= {}.\n\
         Respond with STRICT JSON only:\n\
         {{\"passed\": true|false, \"relevancy\": 0-100, \"relevancy_notes\": \"...\", \"completeness\": 0-100, \"completeness_notes\": \"...\", \"accuracy\": 0-100, \"accuracy_notes\": \"...\"{}, \"summary\": \"...\", \"gap_analysis\": \"...\"}}",
        if has_template { " and the Sample Report Format Template" } else { "" },
        if has_template { "- `format_adherence`: How closely the report matches the Sample Report Format Template.\n" } else { "" },
        res_cfg.min_quality_score,
        if has_template { ", \"format_adherence\": 0-100, \"format_notes\": \"...\"" } else { "" }
    );
    let prompt = format!(
        "Objective:\n{}\n\nContent Details:\n{}\n\nAcceptance Criteria:\n{}\n\n{template_note}\n\n\
         Generated Report (`{report_rel}`):\n{}\n\n\
         Golden-Source SAG2 Reference Passages:\n{}",
        ticket.objective,
        ticket.description,
        ticket.acceptance_criteria,
        if report_md.is_empty() {
            "(REPORT FILE MISSING!)"
        } else {
            &report_md
        },
        truncate_utf8(&evidence_block, 14_000)
    );
    let items = vec![serde_json::json!({"type": "message", "role": "user", "content": prompt})];
    let resp = match client.invoke(&cfg, &token, &instructions, &items, &[]).await {
        Ok(r) => {
            record_response_usage(&store, &ticket_id, &cfg, &r);
            r
        }
        Err(err) => {
            let reason = format!("Research quality review failed: {err}");
            let _ = store.complete_agent_run(
                &ticket_id,
                &run_id,
                RunOutcome {
                    target_column: Column::Blocked,
                    blocked_reason: Some(reason.clone()),
                    increment_rejections: false,
                    reset_rejections: false,
                    summary_title: "Moved to Blocked (review error)".into(),
                    summary_detail: reason,
                },
            );
            return;
        }
    };
    let (raw_text, _) = extract_reply_and_tool_calls(&resp);
    let mut scores = parse_research_quality_scores(
        &raw_text,
        res_cfg.min_quality_score,
        has_template,
        ticket.current_iteration,
    );
    if report_md.trim().is_empty() {
        scores.passed = false;
        scores.completeness = 0;
        scores.overall = 0;
        scores.gap_analysis = format!("Generated report file `{report_rel}` is missing or empty.");
    }

    let _ = store.set_research_quality(&ticket_id, &run_id, scores.clone());
    let _ = store.set_latest_review_result(
        &ticket_id,
        &run_id,
        ReviewResult {
            passed: scores.passed,
            summary: format!(
                "Relevancy: {}/100 | Completeness: {}/100 | Accuracy: {}/100{} (Overall: {}/100)\n\n{}",
                scores.relevancy,
                scores.completeness,
                scores.accuracy,
                scores
                    .format_adherence
                    .map(|f| format!(" | Format: {f}/100"))
                    .unwrap_or_default(),
                scores.overall,
                scores.summary
            ),
            gap_analysis: scores.gap_analysis.clone(),
            iteration: ticket.current_iteration,
            timestamp_ms: now_ms(),
        },
    );
    let _ = store.append_trace(
        &ticket_id,
        Some(&run_id),
        ticket.current_iteration,
        TraceKind::AgentReview,
        format!(
            "Research Quality Review: {} (Rel {} • Comp {} • Acc {})",
            if scores.passed { "PASS" } else { "FAIL" },
            scores.relevancy,
            scores.completeness,
            scores.accuracy
        ),
        format!(
            "{}\n\nRelevancy ({}): {}\nCompleteness ({}): {}\nAccuracy ({}): {}{}",
            scores.summary,
            scores.relevancy,
            scores.relevancy_notes,
            scores.completeness,
            scores.completeness_notes,
            scores.accuracy,
            scores.accuracy_notes,
            scores
                .format_adherence
                .map(|f| format!("\nFormat Adherence ({f}): {}", scores.format_notes))
                .unwrap_or_default()
        ),
    );

    if scores.passed {
        let _ = store.complete_agent_run(
            &ticket_id,
            &run_id,
            RunOutcome {
                target_column: Column::HumanReview,
                blocked_reason: None,
                increment_rejections: false,
                reset_rejections: true,
                summary_title: "Passed Quality Review -> Human Review".into(),
                summary_detail: format!("Overall quality score {}/100.", scores.overall),
            },
        );
    } else {
        let rejections = ticket.review_rejections + 1;
        let _ = store.set_latest_gap(&ticket_id, &run_id, scores.gap_analysis.clone());
        let (target, blocked, title) = if rejections >= cfg.max_review_rejections {
            (
                Column::Blocked,
                Some(format!(
                    "Research quality review failed {rejections} time(s) (Rel {}, Comp {}, Acc {}):\n{}",
                    scores.relevancy, scores.completeness, scores.accuracy, scores.gap_analysis
                )),
                "Moved to Blocked (review rejections exceeded)".into(),
            )
        } else {
            (
                Column::ToDo,
                None,
                "Quality Review FAIL -> Returned to To-Do".into(),
            )
        };
        let _ = store.complete_agent_run(
            &ticket_id,
            &run_id,
            RunOutcome {
                target_column: target,
                blocked_reason: blocked,
                increment_rejections: true,
                reset_rejections: false,
                summary_title: title,
                summary_detail: scores.gap_analysis,
            },
        );
    }
}

// ============================================================================
// Data Transformation Workflow (dbt v2.0 + DuckDB + DuckLake / Parquet)
// ============================================================================

fn format_data_transform_spec_block(
    workspace_dir: &std::path::Path,
    dt: &crate::data_transform::DataTransformTicketConfig,
) -> String {
    let summary = crate::data_transform::scan_data_sources_summary(workspace_dir, &dt.data_source);
    let source_files = if summary.resolved_files.is_empty() && summary.remote_uris.is_empty() {
        "(none detected yet)".to_string()
    } else {
        let mut all = summary.resolved_files.clone();
        all.extend(summary.remote_uris.clone());
        all.join(", ")
    };

    let schemas_block = if dt.cached_schemas.is_empty() {
        "(not yet inspected)".to_string()
    } else {
        dt.cached_schemas
            .iter()
            .map(|ds| {
                let cols = ds
                    .columns
                    .iter()
                    .map(|c| format!("{} ({})", c.name, c.data_type))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("- {} [{} | {}]: {}", ds.dataset_name, ds.format, ds.source_path, cols)
            })
            .collect::<Vec<_>>()
            .join("\n")
    };

    let target_models = if dt.target_models.is_empty() {
        "(derive from objective & source datasets)".to_string()
    } else {
        dt.target_models.join(", ")
    };
    let primary_keys = if dt.primary_keys.is_empty() {
        "(infer from schema & business grain)".to_string()
    } else {
        dt.primary_keys.join(", ")
    };
    let required_tests = if dt.required_tests.is_empty() {
        "unique, not_null".to_string()
    } else {
        dt.required_tests.join(", ")
    };
    let extra = if dt.extra_constraints.trim().is_empty() {
        "None".to_string()
    } else {
        dt.extra_constraints.trim().to_string()
    };

    let abs_source = crate::data_transform::resolve_workspace_path(workspace_dir, &dt.data_source);
    let abs_project =
        crate::data_transform::resolve_workspace_path(workspace_dir, &dt.dbt_project_dir);
    let abs_lake =
        crate::data_transform::resolve_workspace_path(workspace_dir, &dt.output_lake_dir);
    let abs_meta =
        crate::data_transform::resolve_workspace_path(workspace_dir, &dt.catalog_metadata_or_uri);
    let locked_note = if dt.human_edited_files.is_empty() {
        "None".to_string()
    } else {
        dt.human_edited_files.join(", ")
    };

    format!(
        "Task Type: Data Transformation (dbt v2.0 Fusion + DuckDB + {})\n\
         Workspace Root: `{}`\n\
         Data Source (READ-ONLY): `{}` (absolute: `{}`)\n\
         Discovered Source Files / URIs: {source_files}\n\
         dbt Project Name: `{}`\n\
         dbt Profile Name: `{}`\n\
         dbt Project Folder: `{}` (absolute: `{}`)\n\
         Catalog Backend: {} (`{}`)\n\
         Catalog Name: `{}`\n\
         Output Lake / Warehouse Path: `{}` (absolute: `{}`)\n\
         Catalog Metadata / REST URI: `{}` (absolute: `{}`)\n\
         Task Kind: {}\n\
         Target Models: {target_models}\n\
         Layer: {}\n\
         Default Materialization: {}\n\
         Primary / Grain Keys: {primary_keys}\n\
         Target Environment: `{}`{}\n\
         Required Data Quality Tests: {required_tests}\n\
         Extra Constraints / Custom Rules: {extra}\n\
         Human-Edited Locked Files (DO NOT OVERWRITE): {locked_note}\n\
         Inspected Source Schemas (DuckDB):\n{schemas_block}",
        dt.catalog_backend.label(),
        workspace_dir.display(),
        dt.data_source,
        abs_source.display(),
        dt.project_name,
        dt.profile_name,
        dt.dbt_project_dir,
        abs_project.display(),
        dt.catalog_backend.label(),
        dt.catalog_backend.dbt_catalog_type(),
        dt.catalog_name,
        dt.output_lake_dir,
        abs_lake.display(),
        dt.catalog_metadata_or_uri,
        abs_meta.display(),
        dt.task_kind.label(),
        dt.layer.label(),
        dt.materialization.label(),
        dt.dbt_target.label(),
        if dt.requires_human_approval() {
            " (POLICY GATE: do NOT run --target prod during execution; validate with --target dev)"
        } else {
            ""
        },
    )
}

async fn run_data_transform_bash_async(
    cwd: PathBuf,
    cmd: String,
    timeout_s: i64,
    out_file: PathBuf,
    dt_cfg: crate::data_transform::DataTransformTicketConfig,
) -> String {
    match crate::data_transform::evaluate_policy_command(&cmd, &cwd, &dt_cfg) {
        crate::data_transform::PolicyDecision::Deny(reason) => {
            return format!("[POLICY DENIED] {reason}");
        }
        crate::data_transform::PolicyDecision::RequireApproval(reason) => {
            return format!(
                "[POLICY GATE: APPROVAL REQUIRED] {reason} Use `--target dev` during agent execution; prod promotion happens in Human Review."
            );
        }
        crate::data_transform::PolicyDecision::Allow => {}
    }

    let ext_path = crate::data_transform::extended_tool_path();
    let wrapped_cmd = if cfg!(windows) {
        cmd
    } else {
        let escaped_path = ext_path.replace('\'', "'\\''");
        format!("export PATH='{escaped_path}'; {cmd}")
    };

    run_bash_async(cwd, wrapped_cmd, timeout_s, out_file).await
}

async fn run_data_transform_execution_agent(
    store: BoardStore,
    client: Arc<dyn LlmClient>,
    ticket: Ticket,
    cfg: KanbanConfig,
    token: String,
    run_id: String,
) {
    let ticket_id = ticket.id.clone();
    let mut dt_cfg = ticket.data_transform.clone().unwrap_or_default();
    let ws = ticket.workspace_dir.clone();
    let log_dir = store.kanban_dir().join("logs").join(&ticket_id);
    let _ = std::fs::create_dir_all(&log_dir);
    let transcript_path = log_dir.join("data_transform_transcript.json");

    // --- PHASE 0: TOOLCHAIN CHECK / AUTO-INSTALL (NO SILENT FALLBACK) ---
    let _ = store.set_active_stage_with_detail(
        &ticket_id,
        &run_id,
        RunStage::Installing,
        Some("Checking dbt v2.0 & DuckDB CLI binaries…".into()),
    );

    let auto_install = dt_cfg.auto_install_tools;
    let toolchain_res = tokio::task::spawn_blocking(move || {
        if auto_install {
            crate::data_transform::ensure_data_toolchain()
        } else {
            let status = crate::data_transform::detect_data_toolchain();
            if status.both_installed() {
                Ok(status)
            } else {
                Err(format!(
                    "Missing required data toolchain (auto-install disabled): dbt={:?}, duckdb={:?}. Enable Auto-install or click 'Install dbt v2 & DuckDB'.",
                    status.dbt_path, status.duckdb_path
                ))
            }
        }
    })
    .await
    .unwrap_or_else(|e| Err(format!("Toolchain check task panicked: {e}")));

    let toolchain = match toolchain_res {
        Ok(status) => {
            let _ = store.append_trace(
                &ticket_id,
                Some(&run_id),
                0,
                TraceKind::DataTransform,
                "dbt v2.0 & DuckDB toolchain ready",
                format!(
                    "dbt: {}\nduckdb: {}",
                    status.dbt_version.as_deref().unwrap_or("installed"),
                    status.duckdb_version.as_deref().unwrap_or("installed")
                ),
            );
            status
        }
        Err(err) => {
            let clean_err = crate::data_transform::strip_ansi_codes(&err);
            let _ = store.append_trace(
                &ticket_id,
                Some(&run_id),
                0,
                TraceKind::Error,
                "dbt v2.0 / DuckDB toolchain unavailable",
                clean_err.clone(),
            );
            let _ = store.complete_agent_run(
                &ticket_id,
                &run_id,
                RunOutcome {
                    target_column: Column::Blocked,
                    blocked_reason: Some(format!("Data toolchain installation failed: {clean_err}")),
                    increment_rejections: false,
                    reset_rejections: false,
                    summary_title: "Blocked: dbt v2.0 / DuckDB missing".into(),
                    summary_detail: clean_err,
                },
            );
            return;
        }
    };

    // --- PHASE 1: DISCOVER SCHEMAS VIA DUCKDB ---
    let _ = store.set_active_stage_with_detail(
        &ticket_id,
        &run_id,
        RunStage::Discovering,
        Some(format!("Inspecting schemas under `{}` via DuckDB…", dt_cfg.data_source)),
    );
    let ws_disc = ws.clone();
    let src_disc = dt_cfg.data_source.clone();
    let schema_res = tokio::task::spawn_blocking(move || {
        crate::data_transform::inspect_data_source_schemas(&ws_disc, &src_disc)
    })
    .await
    .unwrap_or_else(|e| Err(format!("Schema discovery join error: {e}")));

    match schema_res {
        Ok(schemas) => {
            let summary_lines = schemas
                .iter()
                .map(|s| format!("- {} ({}, {} cols)", s.dataset_name, s.format, s.columns.len()))
                .collect::<Vec<_>>()
                .join("\n");
            dt_cfg.cached_schemas = schemas.clone();
            let _ = store.set_data_transform_cached_schemas(&ticket_id, &run_id, schemas);
            let _ = store.append_trace(
                &ticket_id,
                Some(&run_id),
                0,
                TraceKind::DataTransform,
                "Discovered source dataset schemas",
                summary_lines,
            );
        }
        Err(err) => {
            let _ = store.append_trace(
                &ticket_id,
                Some(&run_id),
                0,
                TraceKind::System,
                "Schema discovery note",
                format!("Proceeding with agent inspection: {err}"),
            );
        }
    }

    let before_head = capture_git_head(&ws);
    let before_snap = snapshot_workspace_files(&ws);

    let base_prompt = freehand_engine::load_prompt(
        &transcript_path.to_string_lossy(),
        r#"{"type":"input_image"}"#,
        false,
    );
    let tools = freehand_engine::tool_specs("user", false);

    let recalled = store
        .memory()
        .recall_for_execution_async(ticket.clone())
        .await;
    let memory_block = recalled.format_prompt_block();
    let skills_block = format_installed_skills_block(&ticket.skills);

    let existing_files = crate::data_transform::list_dbt_workspace_files(&ws, &dt_cfg);
    let existing_files_note = if existing_files.is_empty() {
        "None yet — generate the complete dbt v2.0 project from scratch.".to_string()
    } else {
        let names = existing_files
            .iter()
            .map(|f| f.rel_path.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        format!("Existing dbt files (preserve user manual edits where relevant): {names}")
    };

    let abs_lake = crate::data_transform::resolve_workspace_path(&ws, &dt_cfg.output_lake_dir);
    let spec_block = format_data_transform_spec_block(&ws, &dt_cfg);
    let instructions = format!(
        "{base_prompt}\n\n\
         You are an AUTONOMOUS DATA TRANSFORMATION ENGINEER working with native dbt v2.0 (Fusion) and DuckDB.\n\
         Toolchain verified: dbt={} | duckdb={}.\n\
         Your job is to generate ALL required dbt v2.0 project configuration, YAML, policy, and SQL model files directly from the user's specification:\n\
         - `{}/dbt_project.yml` (include `flags: {{ use_catalogs_v2: true }}` when using DuckLake or Iceberg REST; configure mart post-hooks to persist Parquet to `{}` so output data is durable and queryable)\n\
         - `{}/profiles.yml` (DuckDB ADBC `type: duckdb`, `outputs: {{ dev: ..., prod: ... }}`)\n\
         - `{}/catalogs.yml` (use workspace-anchored absolute paths or `../` relative to `{}` so lake files NEVER drift inside `{}`!)\n\
         - `{}/models/staging/_sources.yml` (CRITICAL dbt v2.0 syntax: NEVER put file paths in `identifier:`; ALWAYS use `config: {{ external_location: \"<abs_or_rel_path>\" }}`, and NEVER use dbt v1 top-level `meta:` — nest under `config: {{ meta: ... }}`)\n\
         - `{}/models/staging/*.sql` and/or `{}/models/marts/*.sql` (clean CTEs, `{{{{ source(...) }}}}`, `{{{{ ref(...) }}}}`, and `mkdir -p {}` + `post_hook: \"COPY {{{{ this }}}} TO '{}/{{{{ this.name }}}}.parquet' (FORMAT PARQUET)\"` on marts so materialized Parquet files exist in `{}`)\n\
         - `{}/models/**/schema.yml` (with all requested data quality tests: unique, not_null, accepted_values, relationships, etc.)\n\
         - `freehand-config/policy_gates.toml` (documenting read-only raw mount, writable lake/dbt dirs, and prod approval gate)\n\
         RULES & LOOP GUARDRAILS:\n\
         1. NEVER modify or delete files inside the read-only raw data source (`{}`).\n\
         2. NEVER overwrite any file listed under `Human-Edited Locked Files`.\n\
         3. NEVER execute `dbt build --target prod` (always validate with `--target dev`; prod runs after Human Review approval).\n\
         4. NEVER run `strings`, `objdump`, `nm`, or binary inspection on `dbt` or `duckdb` — fix errors directly in YAML/SQL using the exact dbt error message.\n\
         5. On iteration 2+, do NOT re-discover the workspace from scratch; go straight to fixing the exact dbt error shown in Previous Error Feedback.",
        toolchain.dbt_version.as_deref().unwrap_or("dbt v2.0"),
        toolchain.duckdb_version.as_deref().unwrap_or("duckdb"),
        dt_cfg.dbt_project_dir,
        abs_lake.display(),
        dt_cfg.dbt_project_dir,
        dt_cfg.dbt_project_dir,
        dt_cfg.dbt_project_dir,
        dt_cfg.dbt_project_dir,
        dt_cfg.dbt_project_dir,
        dt_cfg.dbt_project_dir,
        dt_cfg.dbt_project_dir,
        abs_lake.display(),
        abs_lake.display(),
        dt_cfg.output_lake_dir,
        dt_cfg.dbt_project_dir,
        dt_cfg.data_source
    );

    let max_iters = cfg.max_iterations.max(1);
    let mut last_error_feedback = ticket.latest_gap_analysis.clone().unwrap_or_default();

    for iteration in 1..=max_iters {
        let Some(current) = store.get_ticket(&ticket_id) else {
            return;
        };
        if current.active_run_id.as_deref() != Some(run_id.as_str()) {
            return;
        }
        let _ = store.set_iteration(&ticket_id, &run_id, iteration);

        // --- PHASE 2: GENERATE / REFINE DBT CONFIGS, YAML & SQL ---
        let _ = store.set_active_stage_with_detail(
            &ticket_id,
            &run_id,
            RunStage::Generating,
            Some(format!("Iteration {iteration}/{max_iters}: generating dbt v2.0 configs, YAML & SQL…")),
        );

        let user_prompt = format!(
            "Ticket {ticket_id} (Iteration {iteration}/{max_iters})\n\
             Objective: {}\n\
             Transformation Logic & Business Rules:\n{}\n\
             Acceptance Criteria:\n{}\n\n\
             {spec_block}\n\n\
             {existing_files_note}\n\n\
             Human Review Comments:\n{}\n\n\
             Previous Error / Gap Feedback:\n{}\n\n\
             {skills_block}\n\n\
             {memory_block}\n\n\
             Use the `bash` tool to create/update all dbt v2.0 config files, YAML files, SQL models, and `freehand-config/policy_gates.toml`, then respond with a concise summary of all generated files.",
            current.objective,
            current.description,
            current.acceptance_criteria,
            format_comments_block(&current),
            if last_error_feedback.trim().is_empty() {
                "None"
            } else {
                last_error_feedback.as_str()
            },
        );

        let mut items = vec![serde_json::json!({
            "role": "user",
            "content": user_prompt
        })];

        let mut last_reply = String::new();
        for step in 1..=MAX_EXEC_STEPS_PER_ITER {
            let resp = match client
                .invoke(&cfg, &token, &instructions, &items, &tools)
                .await
            {
                Ok(r) => r,
                Err(err) => {
                    let _ = store.append_trace(
                        &ticket_id,
                        Some(&run_id),
                        iteration,
                        TraceKind::Error,
                        "LLM call failed",
                        err.clone(),
                    );
                    let _ = store.complete_agent_run(
                        &ticket_id,
                        &run_id,
                        RunOutcome {
                            target_column: Column::Blocked,
                            blocked_reason: Some(format!("LLM error during dbt generation: {err}")),
                            increment_rejections: false,
                            reset_rejections: false,
                            summary_title: "Blocked: LLM error".into(),
                            summary_detail: err,
                        },
                    );
                    return;
                }
            };
            record_response_usage(&store, &ticket_id, &cfg, &resp);
            let (reply_text, tool_calls) = extract_reply_and_tool_calls(&resp);
            if !reply_text.trim().is_empty() {
                last_reply = reply_text.clone();
            }
            if let Some(arr) = resp.output.as_array() {
                for item in arr {
                    items.push(item.clone());
                }
            }
            if tool_calls.is_empty() {
                break;
            }
            for (call_id, cmd, timeout_s) in tool_calls {
                let _ = store.append_trace(
                    &ticket_id,
                    Some(&run_id),
                    iteration,
                    TraceKind::ToolCall,
                    format!("bash (step {step})"),
                    truncate_utf8(&cmd, TRACE_PREVIEW_BYTES),
                );
                let out_file = log_dir.join(format!("dt_iter{iteration}_step{step}.out"));
                let out = run_data_transform_bash_async(
                    ws.clone(),
                    cmd,
                    timeout_s,
                    out_file,
                    dt_cfg.clone(),
                )
                .await;
                let _ = store.append_trace(
                    &ticket_id,
                    Some(&run_id),
                    iteration,
                    TraceKind::ToolOutput,
                    format!("bash output (step {step})"),
                    truncate_utf8(&out, TRACE_PREVIEW_BYTES),
                );
                items.push(serde_json::json!({
                    "type": "function_call_output",
                    "call_id": call_id,
                    "output": truncate_utf8(&out, 16_000)
                }));
            }
        }

        // Snapshot generated dbt files for in-app Diff view against human edits.
        let mut agent_snaps = BTreeMap::new();
        for f in crate::data_transform::list_dbt_workspace_files(&ws, &dt_cfg) {
            if let Ok(text) = std::fs::read_to_string(ws.join(&f.rel_path)) {
                agent_snaps.insert(f.rel_path, text);
            }
        }
        if !agent_snaps.is_empty() {
            let _ = store.set_data_transform_agent_snapshots(&ticket_id, &run_id, agent_snaps);
        }

        // Opt-in Pre-Execution Config Review Gate: pause after generation & `dbt parse` before first `dbt build`.
        if dt_cfg.pause_for_config_review && iteration == 1 && dt_cfg.human_edited_files.is_empty() {
            let _ = store.set_active_stage_with_detail(
                &ticket_id,
                &run_id,
                RunStage::Compiling,
                Some("Running `dbt parse` for Pre-Execution Config Review…".into()),
            );
            let ws_parse = ws.clone();
            let cfg_parse = dt_cfg.clone();
            let parse_res = tokio::task::spawn_blocking(move || {
                crate::data_transform::run_dbt_parse_only(&ws_parse, &cfg_parse)
            })
            .await
            .unwrap_or_else(|e| crate::data_transform::DbtPipelineResult {
                error: Some(format!("dbt parse task panicked: {e}")),
                ..Default::default()
            });
            let _ = store.set_data_transform_metrics(&ticket_id, &run_id, parse_res.metrics.clone());
            let after_snap = snapshot_workspace_files(&ws);
            let artifacts =
                collect_workspace_artifacts(&ws, before_head.as_deref(), &before_snap, &after_snap);
            let _ = store.set_artifacts(&ticket_id, &run_id, artifacts);

            let summary = format!(
                "Paused for Config Review before first `dbt build` (dbt parse: {}). Review/edit generated dbt YAML & SQL below, then click `▶ Save & Rerun dbt Build`.",
                if parse_res.metrics.parse_passed { "PASS" } else { "FAIL" }
            );
            let _ = store.set_completion_summary(&ticket_id, &run_id, summary.clone());
            let _ = store.complete_agent_run(
                &ticket_id,
                &run_id,
                RunOutcome {
                    target_column: Column::HumanReview,
                    blocked_reason: None,
                    increment_rejections: false,
                    reset_rejections: false,
                    summary_title: "Paused for Config Review -> Human Review".into(),
                    summary_detail: summary,
                },
            );
            return;
        }

        // --- PHASE 3: PROGRAMMATIC DBT PARSE -> COMPILE -> BUILD (--target dev) ---
        let _ = store.set_active_stage_with_detail(
            &ticket_id,
            &run_id,
            RunStage::Compiling,
            Some("Running dbt parse --write-index, dbt compile, dbt build --target dev…".into()),
        );
        let ws_pipe = ws.clone();
        let cfg_pipe = dt_cfg.clone();
        let pipe_res = tokio::task::spawn_blocking(move || {
            crate::data_transform::run_dbt_pipeline(
                &ws_pipe,
                &cfg_pipe,
                Some(crate::data_transform::DbtTarget::Dev),
            )
        })
        .await
        .unwrap_or_else(|e| crate::data_transform::DbtPipelineResult {
            error: Some(format!("dbt pipeline task panicked: {e}")),
            ..Default::default()
        });

        let _ = store.set_data_transform_metrics(&ticket_id, &run_id, pipe_res.metrics.clone());
        let _ = store.append_trace(
            &ticket_id,
            Some(&run_id),
            iteration,
            if pipe_res.metrics.all_checks_passed() {
                TraceKind::DataTransform
            } else {
                TraceKind::Error
            },
            format!(
                "dbt build --target dev: {}",
                if pipe_res.metrics.all_checks_passed() {
                    "PASS"
                } else {
                    "FAIL"
                }
            ),
            truncate_utf8(&pipe_res.combined_log, TRACE_PREVIEW_BYTES),
        );

        let after_snap = snapshot_workspace_files(&ws);
        let artifacts = collect_workspace_artifacts(&ws, before_head.as_deref(), &before_snap, &after_snap);
        let _ = store.set_artifacts(&ticket_id, &run_id, artifacts);

        if pipe_res.metrics.all_checks_passed() {
            let summary = if last_reply.trim().is_empty() {
                format!(
                    "Generated dbt v2.0 project `{}` and passed `dbt parse`, `dbt compile`, and `dbt build --target dev` ({} models, {} tests passed).",
                    dt_cfg.project_name,
                    pipe_res.metrics.models_built,
                    pipe_res.metrics.tests_passed
                )
            } else {
                truncate_utf8(last_reply.trim(), 1200)
            };
            let _ = store.set_completion_summary(&ticket_id, &run_id, summary.clone());
            let _ = store.complete_agent_run(
                &ticket_id,
                &run_id,
                RunOutcome {
                    target_column: Column::AgentReview,
                    blocked_reason: None,
                    increment_rejections: false,
                    reset_rejections: false,
                    summary_title: "dbt dev build passed -> Agent Review".into(),
                    summary_detail: summary,
                },
            );
            return;
        }

        // Failed dbt parse/compile/build: feed exact ANSI-stripped error lines + targeted hint back.
        let concise_err = pipe_res
            .metrics
            .inline_error_summary
            .clone()
            .unwrap_or_else(|| crate::data_transform::extract_dbt_error_summary(&pipe_res.combined_log));
        let lower_err = concise_err.to_ascii_lowercase();
        let targeted_hint = if lower_err.contains("no files found") {
            "\nHINT: Do NOT put file paths in `identifier:` in `_sources.yml`. Use `config: { external_location: \"<abs_or_rel_path>\" }` instead."
        } else if lower_err.contains("unusedconfigkey") || lower_err.contains("meta") {
            "\nHINT: In dbt v2.0 Fusion, nest `meta:` or `external_location:` inside `config:`."
        } else {
            ""
        };
        last_error_feedback = format!(
            "dbt pipeline failed ({}). Key error lines:\n{}{targeted_hint}\n\nFull output excerpt:\n{}",
            pipe_res.error.as_deref().unwrap_or("check errors"),
            concise_err,
            truncate_utf8(&pipe_res.combined_log, 2200)
        );
        let _ = store.set_latest_gap(&ticket_id, &run_id, last_error_feedback.clone());
    }

    let _ = store.complete_agent_run(
        &ticket_id,
        &run_id,
        RunOutcome {
            target_column: Column::Blocked,
            blocked_reason: Some(format!(
                "Exhausted {max_iters} iterations without passing dbt parse/compile/build."
            )),
            increment_rejections: false,
            reset_rejections: false,
            summary_title: "Blocked: dbt verification failed".into(),
            summary_detail: last_error_feedback,
        },
    );
}

async fn run_data_transform_review_agent(
    store: BoardStore,
    client: Arc<dyn LlmClient>,
    ticket: Ticket,
    cfg: KanbanConfig,
    token: String,
    run_id: String,
) {
    let ticket_id = ticket.id.clone();
    let dt_cfg = ticket.data_transform.clone().unwrap_or_default();
    let ws = ticket.workspace_dir.clone();

    let _ = store.set_active_stage_with_detail(
        &ticket_id,
        &run_id,
        RunStage::AgentReviewing,
        Some("Verifying dbt configs, YAML, SQL, tests, lineage & policy gates…".into()),
    );

    let ws_pipe = ws.clone();
    let cfg_pipe = dt_cfg.clone();
    let pipe_res = tokio::task::spawn_blocking(move || {
        crate::data_transform::run_dbt_pipeline(
            &ws_pipe,
            &cfg_pipe,
            Some(crate::data_transform::DbtTarget::Dev),
        )
    })
    .await
    .unwrap_or_else(|e| crate::data_transform::DbtPipelineResult {
        error: Some(format!("dbt review pipeline panicked: {e}")),
        ..Default::default()
    });

    let _ = store.set_data_transform_metrics(&ticket_id, &run_id, pipe_res.metrics.clone());
    let dbt_files = crate::data_transform::list_dbt_workspace_files(&ws, &dt_cfg);
    let files_list = dbt_files
        .iter()
        .map(|f| format!("- [{}] {}", f.kind.label(), f.rel_path))
        .collect::<Vec<_>>()
        .join("\n");
    let lineage_list = pipe_res
        .metrics
        .lineage_edges
        .iter()
        .map(|e| format!("- {} -> {} ({})", e.upstream, e.downstream, e.edge_kind))
        .collect::<Vec<_>>()
        .join("\n");

    let instructions = "You are an INDEPENDENT DATA ENGINEERING REVIEW AGENT for dbt v2.0 + DuckDB.\n\
        Verify the generated dbt config files, YAML sources/tests, SQL models, lineage, and dbt build results against the Objective and Acceptance Criteria.\n\
        Respond with ONLY a JSON object:\n\
        {\"passed\": true|false, \"summary\": \"...\", \"gap_analysis\": \"...\"}";

    let review_prompt = format!(
        "Ticket {ticket_id}\n\
         Objective: {}\n\
         Description:\n{}\n\
         Acceptance Criteria:\n{}\n\n\
         dbt Verification:\n\
         - parse_passed: {}\n\
         - compile_passed: {}\n\
         - build_passed: {}\n\
         - models_built: {}\n\
         - tests_passed: {}\n\
         - tests_failed: {}\n\
         - policy_gate_reasons: {:?}\n\n\
         Generated dbt Files:\n{files_list}\n\n\
         DAG Lineage:\n{}\n\n\
         dbt Output:\n{}",
        ticket.objective,
        ticket.description,
        ticket.acceptance_criteria,
        pipe_res.metrics.parse_passed,
        pipe_res.metrics.compile_passed,
        pipe_res.metrics.build_passed,
        pipe_res.metrics.models_built,
        pipe_res.metrics.tests_passed,
        pipe_res.metrics.tests_failed,
        pipe_res.metrics.policy_gate_reasons,
        if lineage_list.is_empty() { "(none)" } else { lineage_list.as_str() },
        truncate_utf8(&pipe_res.combined_log, 3000)
    );

    let items = vec![serde_json::json!({
        "role": "user",
        "content": review_prompt
    })];
    let mut verdict = match client.invoke(&cfg, &token, instructions, &items, &[]).await {
        Ok(resp) => {
            record_response_usage(&store, &ticket_id, &cfg, &resp);
            let (reply_text, _) = extract_reply_and_tool_calls(&resp);
            parse_review_verdict(&reply_text)
        }
        Err(err) => ReviewVerdict {
            passed: pipe_res.metrics.all_checks_passed(),
            summary: format!("Programmatic dbt review (LLM reviewer error: {err})"),
            gap_analysis: pipe_res.error.clone().unwrap_or_default(),
        },
    };

    // Programmatic gate: cannot pass if dbt parse/compile/build or any dbt test failed.
    if !pipe_res.metrics.all_checks_passed() {
        verdict.passed = false;
        let reason = pipe_res
            .error
            .clone()
            .unwrap_or_else(|| "dbt parse/compile/build or data quality tests failed.".to_string());
        if verdict.gap_analysis.trim().is_empty() {
            verdict.gap_analysis = reason;
        } else {
            verdict.gap_analysis = format!("{}\n\nProgrammatic dbt gate: {reason}", verdict.gap_analysis);
        }
    }

    let _ = store.set_latest_review_result(
        &ticket_id,
        &run_id,
        ReviewResult {
            passed: verdict.passed,
            summary: verdict.summary.clone(),
            gap_analysis: verdict.gap_analysis.clone(),
            iteration: ticket.current_iteration,
            timestamp_ms: now_ms(),
        },
    );
    let _ = store.append_trace(
        &ticket_id,
        Some(&run_id),
        ticket.current_iteration,
        TraceKind::AgentReview,
        if verdict.passed {
            "Data Transform Review: PASS"
        } else {
            "Data Transform Review: FAIL"
        },
        format!("{}\n{}", verdict.summary, verdict.gap_analysis),
    );

    if verdict.passed {
        let _ = store.complete_agent_run(
            &ticket_id,
            &run_id,
            RunOutcome {
                target_column: Column::HumanReview,
                blocked_reason: None,
                increment_rejections: false,
                reset_rejections: true,
                summary_title: if pipe_res.metrics.requires_human_approval {
                    "Passed review -> Human Review (Approval Gate)".into()
                } else {
                    "Passed review -> Human Review".into()
                },
                summary_detail: verdict.summary,
            },
        );
    } else {
        let next_rejections = ticket.review_rejections.saturating_add(1);
        let exceeded = next_rejections >= cfg.max_review_rejections.max(1);
        let _ = store.set_latest_gap(&ticket_id, &run_id, verdict.gap_analysis.clone());
        let _ = store.complete_agent_run(
            &ticket_id,
            &run_id,
            RunOutcome {
                target_column: if exceeded { Column::Blocked } else { Column::ToDo },
                blocked_reason: if exceeded {
                    Some(format!(
                        "Exceeded {} review rejections: {}",
                        cfg.max_review_rejections, verdict.summary
                    ))
                } else {
                    None
                },
                increment_rejections: true,
                reset_rejections: false,
                summary_title: if exceeded {
                    "Blocked: max review rejections reached".into()
                } else {
                    "Rejected -> back to To-Do".into()
                },
                summary_detail: verdict.gap_analysis,
            },
        );
    }
}

/// Runs `dbt parse` -> `dbt compile` -> `dbt build` directly (without LLM calls) after
/// the user edits dbt config/YAML/SQL files in-app or approves a `prod` build.
pub async fn run_data_transform_direct_rerun(
    store: BoardStore,
    ticket_id: String,
    promote_to_done_on_pass: bool,
) -> std::result::Result<crate::data_transform::DataTransformRunMetrics, String> {
    let ticket = store
        .get_ticket(&ticket_id)
        .ok_or_else(|| format!("Ticket `{ticket_id}` not found."))?;
    let dt_cfg = ticket
        .data_transform
        .clone()
        .ok_or_else(|| format!("Ticket `{ticket_id}` is not a Data Transform ticket."))?;

    let target = if promote_to_done_on_pass && dt_cfg.dbt_target == crate::data_transform::DbtTarget::Prod {
        crate::data_transform::DbtTarget::Prod
    } else if promote_to_done_on_pass {
        dt_cfg.dbt_target
    } else {
        // Direct rerun after editing keeps dev safe until user explicitly approves prod.
        crate::data_transform::DbtTarget::Dev
    };

    let ws = ticket.workspace_dir.clone();
    let cfg_clone = dt_cfg.clone();
    let tid_clone = ticket_id.clone();

    let mut pipe_res = tokio::task::spawn_blocking(move || {
        crate::data_transform::run_dbt_pipeline(&ws, &cfg_clone, Some(target))
    })
    .await
    .map_err(|e| format!("Direct dbt rerun join error: {e}"))?;

    if pipe_res.metrics.all_checks_passed() && (promote_to_done_on_pass || target == crate::data_transform::DbtTarget::Prod) {
        let audit_summary = format!(
            "Direct dbt build --target {} passed (models={}, tests_passed={}, tests_failed={})",
            target.label(),
            pipe_res.metrics.models_built,
            pipe_res.metrics.tests_passed,
            pipe_res.metrics.tests_failed
        );
        pipe_res.metrics.audit_log_ref = crate::data_transform::append_data_audit_journal(
            &ticket.workspace_dir,
            &tid_clone,
            &audit_summary,
        );
        if target == crate::data_transform::DbtTarget::Prod {
            pipe_res.metrics.prod_build_executed = true;
            pipe_res.metrics.requires_human_approval = false;
        }
    }

    let title = if promote_to_done_on_pass {
        format!(
            "Approved dbt build --target {}: {}",
            target.label(),
            if pipe_res.metrics.all_checks_passed() { "PASS" } else { "FAIL" }
        )
    } else {
        format!(
            "Manual dbt rerun (--target {}): {}",
            target.label(),
            if pipe_res.metrics.all_checks_passed() { "PASS" } else { "FAIL" }
        )
    };

    store
        .update_data_transform_metrics_manual(
            &ticket_id,
            pipe_res.metrics.clone(),
            title,
            truncate_utf8(&pipe_res.combined_log, TRACE_PREVIEW_BYTES),
            promote_to_done_on_pass,
        )
        .map_err(|e| e.to_string())?;

    if let Some(err) = pipe_res.error {
        let detail = pipe_res
            .metrics
            .inline_error_summary
            .filter(|s| !s.is_empty())
            .map(|s| format!("{err}\n{s}"))
            .unwrap_or(err);
        Err(detail)
    } else {
        Ok(pipe_res.metrics)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use tempfile::tempdir;

    #[test]
    fn collect_workspace_artifacts_excludes_gitignored_cargo_lock_and_tracks_commits() {
        let tmp = tempdir().unwrap();
        let repo = tmp.path().join("crate-repo");
        std::fs::create_dir_all(repo.join("src")).unwrap();
        std::fs::write(repo.join(".gitignore"), "/target\nCargo.lock\n").unwrap();
        std::fs::write(repo.join("src/lib.rs"), "pub fn a() -> i32 { 1 }\n").unwrap();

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
            .args(["commit", "-q", "-m", "init"])
            .current_dir(&repo)
            .status()
            .unwrap()
            .success());

        let before_head = capture_git_head(&repo);
        let before_snap = snapshot_workspace_files(&repo);

        // Simulate agent editing src/lib.rs, committing it, creating an untracked test file,
        // and cargo generating a gitignored Cargo.lock
        std::fs::write(repo.join("src/lib.rs"), "pub fn a() -> i32 { 2 }\n").unwrap();
        Command::new("git")
            .args(["add", "src/lib.rs"])
            .current_dir(&repo)
            .status()
            .unwrap();
        assert!(Command::new("git")
            .args(["commit", "-q", "-m", "update a"])
            .current_dir(&repo)
            .status()
            .unwrap()
            .success());
        std::fs::write(repo.join("src/extra.rs"), "pub fn b() {}\n").unwrap();
        std::fs::write(repo.join("Cargo.lock"), "# auto-generated lockfile\n").unwrap();

        let after_snap = snapshot_workspace_files(&repo);
        let artifacts =
            collect_workspace_artifacts(&repo, before_head.as_deref(), &before_snap, &after_snap);

        assert!(
            !artifacts.iter().any(|a| a.path == "Cargo.lock"),
            "gitignored Cargo.lock must be excluded, got {artifacts:?}"
        );
        assert!(artifacts
            .iter()
            .any(|a| a.path == "src/lib.rs" && a.kind == ArtifactKind::Modified));
        assert!(artifacts
            .iter()
            .any(|a| a.path == "src/extra.rs" && a.kind == ArtifactKind::Created));
    }

    #[test]
    fn collect_workspace_artifacts_falls_back_to_snapshot_for_non_git_folder() {
        let tmp = tempdir().unwrap();
        let ws = tmp.path().join("plain");
        std::fs::create_dir_all(&ws).unwrap();
        let before = snapshot_workspace_files(&ws);
        std::fs::write(ws.join("hello.txt"), "hi\n").unwrap();
        let after = snapshot_workspace_files(&ws);

        let artifacts = collect_workspace_artifacts(&ws, None, &before, &after);
        assert_eq!(artifacts.len(), 1);
        assert_eq!(artifacts[0].path, "hello.txt");
        assert_eq!(artifacts[0].kind, ArtifactKind::Created);
    }
}


