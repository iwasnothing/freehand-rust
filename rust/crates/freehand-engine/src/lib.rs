use freehand_core::{SessionMeta, UserConfig};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;
use thiserror::Error;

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

pub fn tool_specs(_user: &str, _interactive: bool) -> Vec<Value> {
    todo!("REQ-02-001")
}

pub fn load_prompt(_transcript_path: &str, _image_part: &str, _progress_updates: bool) -> String {
    todo!("REQ-02-001")
}

pub fn status_line(
    _meta: &SessionMeta,
    _context_window: Option<u64>,
    _elapsed_min: f64,
) -> String {
    todo!("REQ-02-003")
}

pub fn truncate_middle(_text: &str, _limit: usize, _full_path: &str) -> String {
    todo!("REQ-02-004")
}

pub fn run_bash(_cwd: &Path, _command: &str, _timeout_s: i64, _out_file: &Path) -> Result<String> {
    todo!("REQ-02-004")
}

pub fn run_headless_turn(
    _session_dir: &Path,
    _cfg: &UserConfig,
    _max_cost_usd: Option<f64>,
    _empty_replies: usize,
) -> Result<TurnStatus> {
    todo!("REQ-02-002")
}

pub fn detect_and_rollback_transcript_edit(_session_dir: &Path, _api_status: u16) -> Result<bool> {
    todo!("REQ-02-005")
}

pub mod steering {
    #[derive(Debug, Default)]
    pub struct Inbox;
    impl Inbox {
        pub fn queue(&mut self, _text: &str, _has_images: bool) -> bool {
            todo!("REQ-02-006")
        }
        pub fn interrupt_open_calls(_open_call_ids: &[&str]) -> (Vec<(String, String)>, String) {
            todo!("REQ-02-006")
        }
    }
}

pub mod compaction {
    use super::*;
    pub fn prepare(_items: &[Value], _keep_tokens: u64) -> Option<usize> {
        todo!("REQ-02-007")
    }
    pub fn is_overflow(_http_status: u16, _body: &str) -> bool {
        todo!("REQ-02-007")
    }
}

pub mod hooks {
    use super::*;
    pub fn run_pre_bash(_command: &str, _hook_cmd: &str, _cwd: &Path) -> Result<Option<String>> {
        todo!("REQ-02-008")
    }
    pub fn run_post_bash(_command: &str, _hook_cmd: &str, _cwd: &Path) -> Result<()> {
        todo!("REQ-02-008")
    }
}

pub mod snapshots {
    use super::*;
    pub struct Snapshots;
    impl Snapshots {
        pub fn open(_session_dir: &Path, _workdir: &Path) -> Result<Self> {
            todo!("REQ-02-009")
        }
        pub fn literal_pathspec(_path: &str) -> String {
            todo!("REQ-02-009")
        }
        pub fn checkpoint(&self, _label: &str) -> Result<String> {
            todo!("REQ-02-009")
        }
        pub fn restore_to(&self, _commit: &str, _force: bool) -> Result<()> {
            todo!("REQ-02-009")
        }
    }
}

pub mod progress {
    pub struct Reminder;
    impl Reminder {
        pub fn new() -> Self {
            todo!("REQ-02-010")
        }
        pub fn observe(&mut self, _reply: &str) {
            todo!("REQ-02-010")
        }
        pub fn note(&mut self) -> Option<&'static str> {
            todo!("REQ-02-010")
        }
    }
    impl Default for Reminder {
        fn default() -> Self {
            Self::new()
        }
    }
}

pub mod suggestions {
    pub fn clean(_raw: &str) -> Option<String> {
        todo!("REQ-02-010")
    }
}

pub mod export {
    use super::*;
    pub fn export_html(_session_dir: &Path) -> Result<String> {
        todo!("REQ-02-010")
    }
}
