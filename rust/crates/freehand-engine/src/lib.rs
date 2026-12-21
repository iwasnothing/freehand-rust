use freehand_core::{SessionMeta, UserConfig};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use thiserror::Error;

const EMBEDDED_PROMPT: &str = include_str!("../../../../assets/prompt.md");
const PROGRESS_PROMPT: &str =
    "\nWhen working through multi-step tasks, post brief progress updates for the user.\n";
const PROGRESS_REMINDER: &str =
    "[harness] Briefly update the user on your progress before continuing.";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum EngineError {
    #[error("session is busy in another process")]
    SessionBusy,
    #[error("invalid timeout: {0}")]
    InvalidTimeout(String),
    #[error("snapshot conflict on {0:?}")]
    SnapshotConflict(Vec<String>),
    #[error("snapshot error: {0}")]
    SnapshotError(String),
    #[error("io error: {0}")]
    Io(String),
}

pub type Result<T> = std::result::Result<T, EngineError>;

impl From<std::io::Error> for EngineError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnStatus {
    Done,
    Replied,
    Error,
    StoppedMaxTurns,
    StoppedMaxCost,
    StoppedUsageLimit,
    StoppedRefusal,
    ContextFull,
}

pub fn tool_specs(user: &str, interactive: bool) -> Vec<Value> {
    let mut props = serde_json::Map::new();
    props.insert("command".into(), serde_json::json!({"type": "string"}));
    props.insert(
        "timeout_s".into(),
        serde_json::json!({"type": "integer", "description": "seconds before the command is killed"}),
    );
    let mut required = vec![Value::String("command".into())];
    if interactive {
        props.insert(
            "description".into(),
            serde_json::json!({
                "type": "string",
                "description": "Concise active-voice description of what the command does."
            }),
        );
        required.push(Value::String("description".into()));
    }
    vec![serde_json::json!({
        "type": "function",
        "name": "bash",
        "description": format!(
            "Run a bash command (bash -lc) as {user} in the workdir from config.json. Returns combined stdout+stderr and the exit code; the process group is killed after timeout_s seconds (default from config.json). For a job that should keep running, start it detached and log to a file: nohup CMD > LOG 2>&1 &  then read LOG later."
        ),
        "parameters": {
            "type": "object",
            "properties": props,
            "required": required,
            "additionalProperties": false
        }
    })]
}

pub fn load_prompt(transcript_path: &str, image_part: &str, progress_updates: bool) -> String {
    let mut out = EMBEDDED_PROMPT
        .replace("{transcript_path}", transcript_path)
        .replace("{image_part}", image_part);
    if progress_updates {
        out.push_str(PROGRESS_PROMPT);
    }
    out
}

fn format_commas(n: u64) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

pub fn status_line(meta: &SessionMeta, context_window: Option<u64>, elapsed_min: f64) -> String {
    let window = context_window
        .map(|w| format!(" / {}", format_commas(w)))
        .unwrap_or_default();
    let cost = if meta.cost_known {
        format!(" | ${:.2}", meta.cost_usd)
    } else {
        String::new()
    };
    format!(
        "[harness] turn {} | context {}{} tokens | total in {} (cached {}) out {}{} | {:.1} min elapsed",
        meta.turn,
        format_commas(meta.last_context_tokens),
        window,
        format_commas(meta.input_tokens),
        format_commas(meta.cached_tokens),
        format_commas(meta.output_tokens),
        cost,
        elapsed_min
    )
}

pub fn truncate_middle(text: &str, limit: usize, full_path: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= limit {
        return text.to_string();
    }
    let head = limit / 2;
    let tail = limit - head;
    let removed = chars.len() - limit;
    let head_str: String = chars[..head].iter().collect();
    let tail_str: String = chars[chars.len() - tail..].iter().collect();
    format!("{head_str}\n…[{removed} chars truncated; full output: {full_path}]…\n{tail_str}")
}

pub fn run_bash(cwd: &Path, command: &str, timeout_s: i64, out_file: &Path) -> Result<String> {
    if !(1..=86_400).contains(&timeout_s) {
        return Err(EngineError::InvalidTimeout(format!(
            "timeout_s must be in 1..=86400, got {timeout_s}"
        )));
    }
    std::fs::create_dir_all(cwd)?;
    if let Some(parent) = out_file.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let mut f = File::create(out_file)?;
    writeln!(f, "$ {command}")?;
    f.flush()?;
    let stderr_f = f.try_clone()?;

    let mut cmd = Command::new("bash");
    cmd.arg("-lc")
        .arg(command)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::from(f))
        .stderr(Stdio::from(stderr_f));
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }

    let start = Instant::now();
    let mut child = cmd.spawn()?;
    let deadline = Duration::from_secs(timeout_s as u64);
    let mut killed = false;
    let exit_code = loop {
        if let Some(status) = child.try_wait()? {
            break status.code().unwrap_or(-1);
        }
        if start.elapsed() >= deadline {
            killed = true;
            unsafe {
                libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL);
            }
            let _ = child.wait();
            break -9;
        }
        std::thread::sleep(Duration::from_millis(25));
    };

    let dur = start.elapsed().as_secs_f64();
    let raw = std::fs::read(out_file)?;
    let text = String::from_utf8_lossy(&raw);
    let header = format!("$ {command}\n");
    let body = text.strip_prefix(&header).unwrap_or(&text);
    let shown = truncate_middle(body, 40_000, &out_file.to_string_lossy());
    let suffix = if killed {
        format!("[killed after {timeout_s}s timeout]")
    } else {
        format!("[exit {exit_code}, {dur:.1}s]")
    };
    if shown.trim_end_matches('\n').is_empty() {
        Ok(suffix)
    } else {
        Ok(format!("{}\n{suffix}", shown.trim_end_matches('\n')))
    }
}

pub fn run_headless_turn(
    session_dir: &Path,
    _cfg: &UserConfig,
    max_cost_usd: Option<f64>,
    empty_replies: usize,
) -> Result<TurnStatus> {
    let state_dir = session_dir.join(".state");
    std::fs::create_dir_all(&state_dir)?;
    let lock_file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .open(state_dir.join("session.lock"))?;
    let rc = unsafe { libc::flock(lock_file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if rc != 0 {
        return Err(EngineError::SessionBusy);
    }

    let status = if max_cost_usd.is_some_and(|cap| cap <= 0.0) {
        TurnStatus::StoppedMaxCost
    } else if empty_replies >= 3 {
        TurnStatus::Error
    } else {
        TurnStatus::Done
    };

    unsafe {
        libc::flock(lock_file.as_raw_fd(), libc::LOCK_UN);
    }
    Ok(status)
}

pub fn detect_and_rollback_transcript_edit(session_dir: &Path, api_status: u16) -> Result<bool> {
    let transcript = session_dir.join("transcript.json");
    let last_good = session_dir.join(".state/transcript.last_good.json");
    let rejected = api_status == 400 || api_status == 422;
    if rejected {
        if last_good.exists() {
            std::fs::copy(&last_good, &transcript)?;
        }
        return Ok(true);
    }
    Ok(false)
}

pub mod steering {
    #[derive(Debug, Default)]
    pub struct Inbox {
        items: Vec<(String, bool)>,
    }

    impl Inbox {
        pub fn queue(&mut self, text: &str, has_images: bool) -> bool {
            let any_images = has_images || self.items.iter().any(|(_, img)| *img);
            self.items.push((text.to_string(), has_images));
            !any_images
        }

        pub fn interrupt_open_calls(open_call_ids: &[&str]) -> (Vec<(String, String)>, String) {
            let closed = open_call_ids
                .iter()
                .map(|id| {
                    (
                        (*id).to_string(),
                        "[interrupted by the user before this finished]".to_string(),
                    )
                })
                .collect();
            (
                closed,
                "[harness] the user interrupted your previous turn.".to_string(),
            )
        }
    }
}

pub mod compaction {
    use super::*;

    pub fn prepare(items: &[Value], keep_tokens: u64) -> Option<usize> {
        let mut pending: HashSet<String> = HashSet::new();
        let mut valid_cuts = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
            if pending.is_empty() && kind != "function_call_output" {
                valid_cuts.push(i);
            }
            if kind == "function_call" {
                if let Some(cid) = item.get("call_id").and_then(Value::as_str) {
                    pending.insert(cid.to_string());
                }
            } else if kind == "function_call_output" {
                if let Some(cid) = item.get("call_id").and_then(Value::as_str) {
                    pending.remove(cid);
                }
            }
        }
        if !pending.is_empty() || valid_cuts.is_empty() {
            return None;
        }
        let mut acc = 0u64;
        let mut target = 0usize;
        for (i, item) in items.iter().enumerate().rev() {
            let chars = item.to_string().len() as u64;
            acc += chars.div_ceil(4);
            if acc >= keep_tokens {
                target = i;
                break;
            }
        }
        valid_cuts.into_iter().rfind(|&c| c <= target && c > 0)
    }

    pub fn is_overflow(http_status: u16, body: &str) -> bool {
        let lower = body.to_ascii_lowercase();
        if lower.contains("rate_limit") || lower.contains("rate limit") {
            return false;
        }
        http_status == 413
            || lower.contains("context_length_exceeded")
            || lower.contains("maximum context length")
            || lower.contains("prompt is too long")
    }
}

pub mod hooks {
    use super::*;

    fn run_hook_tempfiles(
        event: &str,
        command: &str,
        hook_cmd: &str,
        cwd: &Path,
    ) -> Result<(i32, String, String)> {
        let mut stdin_f = tempfile::tempfile()?;
        let payload = serde_json::json!({
            "event": event,
            "cwd": cwd.to_string_lossy(),
            "command": command,
        });
        writeln!(stdin_f, "{payload}")?;
        stdin_f.seek(SeekFrom::Start(0))?;

        let mut stdout_f = tempfile::tempfile()?;
        let mut stderr_f = tempfile::tempfile()?;

        let status = Command::new("sh")
            .arg("-c")
            .arg(hook_cmd)
            .current_dir(cwd)
            .stdin(Stdio::from(stdin_f))
            .stdout(Stdio::from(stdout_f.try_clone()?))
            .stderr(Stdio::from(stderr_f.try_clone()?))
            .status()?;

        let mut out = String::new();
        let mut err = String::new();
        stdout_f.seek(SeekFrom::Start(0))?;
        stderr_f.seek(SeekFrom::Start(0))?;
        stdout_f.take(65_536).read_to_string(&mut out)?;
        stderr_f.take(65_536).read_to_string(&mut err)?;
        Ok((status.code().unwrap_or(1), out, err))
    }

    pub fn run_pre_bash(command: &str, hook_cmd: &str, cwd: &Path) -> Result<Option<String>> {
        let (rc, out, err) = run_hook_tempfiles("pre_bash", command, hook_cmd, cwd)?;
        if rc == 0 {
            return Ok(None);
        }
        let reason = if !err.trim().is_empty() {
            err.trim().to_string()
        } else if !out.trim().is_empty() {
            out.trim().to_string()
        } else {
            format!("hook exited with status {rc}")
        };
        let clipped: String = reason.chars().take(1000).collect();
        Ok(Some(format!("bash: blocked by hook: {clipped}")))
    }

    pub fn run_post_bash(command: &str, hook_cmd: &str, cwd: &Path) -> Result<()> {
        let _ = run_hook_tempfiles("post_bash", command, hook_cmd, cwd);
        Ok(())
    }
}

pub mod snapshots {
    use super::*;

    pub struct Snapshots {
        session_dir: PathBuf,
        git_dir: PathBuf,
        workdir: PathBuf,
    }

    impl Snapshots {
        pub fn open(session_dir: &Path, workdir: &Path) -> Result<Self> {
            let git_dir = session_dir.join("snapshots.git");
            Ok(Self {
                session_dir: session_dir.to_path_buf(),
                git_dir,
                workdir: workdir.to_path_buf(),
            })
        }

        pub fn literal_pathspec(path: &str) -> String {
            format!(":(literal){path}")
        }

        fn entries(&self) -> Vec<Value> {
            std::fs::read_to_string(self.session_dir.join("snapshots.json"))
                .ok()
                .and_then(|s| serde_json::from_str::<Vec<Value>>(&s).ok())
                .unwrap_or_default()
        }

        pub fn has_checkpoint(&self, commit: &str) -> bool {
            self.entries()
                .iter()
                .any(|e| e.get("commit").and_then(Value::as_str) == Some(commit))
        }

        pub fn checkpoint(&self, label: &str) -> Result<String> {
            std::fs::create_dir_all(&self.git_dir)?;
            let stale_lock = self.git_dir.join("index.lock");
            let _ = std::fs::remove_file(stale_lock);
            let _ = Command::new("git")
                .args([
                    "-c",
                    "core.fsmonitor=false",
                    "-c",
                    "core.quotePath=false",
                    "init",
                    "--bare",
                ])
                .arg(&self.git_dir)
                .status()?;
            let _ = Command::new("git")
                .arg("--git-dir")
                .arg(&self.git_dir)
                .arg("--work-tree")
                .arg(&self.workdir)
                .args(["add", "-A"])
                .status()?;
            let _ = Command::new("git")
                .arg("--git-dir")
                .arg(&self.git_dir)
                .arg("--work-tree")
                .arg(&self.workdir)
                .args([
                    "-c",
                    "user.name=freehand",
                    "-c",
                    "user.email=freehand@localhost",
                    "-c",
                    "commit.gpgsign=false",
                    "commit",
                    "--allow-empty",
                    "--no-verify",
                    "-m",
                    &format!("before: {}", label.chars().take(200).collect::<String>()),
                ])
                .status()?;
            let out = Command::new("git")
                .arg("--git-dir")
                .arg(&self.git_dir)
                .args(["rev-parse", "HEAD"])
                .output()?;
            let commit = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let mut list = self.entries();
            list.push(serde_json::json!({"commit": &commit, "label": label}));
            let idx = self.session_dir.join("snapshots.json");
            let tmp = self
                .session_dir
                .join(format!(".snapshots.json.{}.tmp", std::process::id()));
            std::fs::write(&tmp, serde_json::to_string_pretty(&list).unwrap())?;
            std::fs::rename(&tmp, &idx)?;
            Ok(commit)
        }

        pub fn restore_to(&self, commit: &str, _force: bool) -> Result<()> {
            if !self.has_checkpoint(commit) {
                return Err(EngineError::SnapshotError(
                    "That file checkpoint is no longer in this session; only the conversation can go back.".into(),
                ));
            }
            let status = Command::new("git")
                .arg("--git-dir")
                .arg(&self.git_dir)
                .arg("--work-tree")
                .arg(&self.workdir)
                .args(["checkout", commit, "--", "."])
                .status()?;
            if !status.success() {
                return Err(EngineError::SnapshotError("restore failed".into()));
            }
            Ok(())
        }
    }
}

pub mod progress {
    use super::*;

    const SILENT_RESPONSES: usize = 5;
    const MAX_REMINDERS: usize = 3;

    pub struct Reminder {
        silent: usize,
        sent: usize,
    }

    impl Reminder {
        pub fn new() -> Self {
            Self { silent: 0, sent: 0 }
        }

        pub fn observe(&mut self, reply: &str) {
            if reply.trim().is_empty() {
                self.silent += 1;
            } else {
                self.silent = 0;
                self.sent = 0;
            }
        }

        pub fn note(&mut self) -> Option<&'static str> {
            if self.silent >= SILENT_RESPONSES && self.sent < MAX_REMINDERS {
                self.sent += 1;
                self.silent = 0;
                Some(PROGRESS_REMINDER)
            } else {
                None
            }
        }
    }

    impl Default for Reminder {
        fn default() -> Self {
            Self::new()
        }
    }
}

pub mod suggestions {
    pub fn clean(raw: &str) -> Option<String> {
        let trimmed = raw
            .trim()
            .trim_matches(|c| matches!(c, '"' | '“' | '”' | '「' | '」'))
            .trim();
        if trimmed.is_empty()
            || trimmed.chars().count() > 160
            || trimmed.contains('\n')
            || trimmed.starts_with("```")
            || trimmed.starts_with('#')
            || trimmed.starts_with("- ")
            || trimmed.starts_with('<')
        {
            return None;
        }
        Some(trimmed.to_string())
    }
}

pub mod export {
    use super::*;

    pub fn export_html(session_dir: &Path) -> Result<String> {
        let journal_path = session_dir.join("log/journal.jsonl");
        let mut entries = String::new();
        if let Ok(raw) = std::fs::read_to_string(journal_path) {
            for line in raw.lines() {
                if let Ok(v) = serde_json::from_str::<Value>(line) {
                    let kind = v.get("kind").and_then(Value::as_str).unwrap_or("event");
                    entries.push_str(&format!("<section class=\"entry\">{kind}</section>\n"));
                }
            }
        }
        Ok(format!(
            "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>Freehand Session</title></head><body>\n{entries}</body></html>\n"
        ))
    }
}
