use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use thiserror::Error;

pub const VERSION: &str = "0.1.6";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CoreError {
    #[error("settings error: {0}")]
    Settings(String),
    #[error("invalid api key")]
    InvalidKey,
    #[error("path escapes root")]
    OutsideRoot,
    #[error("invalid image: {0}")]
    InvalidImage(String),
    #[error("disallowed workbench key: {0}")]
    DisallowedKey(String),
    #[error("io error: {0}")]
    Io(String),
}

pub type Result<T> = std::result::Result<T, CoreError>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthAccount {
    pub subject: String,
    pub email: Option<String>,
    pub issuer: Option<String>,
    pub client_id: String,
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    pub plan_usage: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthData {
    pub active: Option<String>,
    #[serde(default)]
    pub accounts: BTreeMap<String, AuthAccount>,
    #[serde(default)]
    pub api_keys: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthKind {
    Copilot,
    Google,
    Chatgpt,
    ApiKey,
    None,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompactionConfig {
    #[serde(default)]
    pub enabled: bool,
    pub threshold_tokens: Option<u64>,
    pub reserve_tokens: Option<u64>,
    pub keep_recent_tokens: Option<u64>,
    #[serde(default)]
    pub model_overrides: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserConfig {
    pub provider: Option<String>,
    pub model: Option<String>,
    pub api_base: Option<String>,
    pub api_key_env: Option<String>,
    pub reasoning_effort: Option<String>,
    pub compaction: Option<CompactionConfig>,
    #[serde(default)]
    pub projects: BTreeMap<String, String>,
    #[serde(default)]
    pub connections: BTreeMap<String, Value>,
    pub active_connection: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionMeta {
    pub turn: u64,
    pub status: String,
    pub session_id: String,
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub cache_write_tokens: u64,
    pub output_tokens: u64,
    pub cost_usd: f64,
    pub cost_known: bool,
    pub last_context_tokens: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellEnvPolicy {
    pub inherit: Option<String>,
    pub ignore_default_excludes: Option<bool>,
    #[serde(default)]
    pub exclude: Vec<String>,
    #[serde(default)]
    pub include_only: Vec<String>,
    #[serde(default)]
    pub set: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TokenRates {
    pub input: f64,
    pub cached_input: f64,
    pub cache_write: f64,
    pub output: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UsageCounts {
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub cache_write_tokens: u64,
    pub output_tokens: u64,
}

pub mod paths {
    use super::*;
    pub fn resolve_home(_env_freehand_home: Option<&str>, _user_home: &Path) -> Result<PathBuf> {
        todo!("REQ-01-001")
    }
}

pub mod auth {
    use super::*;
    pub struct AuthStore;
    impl AuthStore {
        pub fn open(_home: &Path) -> Self {
            todo!("REQ-01-002")
        }
        pub fn save(&self, _data: &AuthData) -> Result<()> {
            todo!("REQ-01-002")
        }
        pub fn load(&self) -> Result<AuthData> {
            todo!("REQ-01-002")
        }
        pub fn host_id(&self) -> Result<String> {
            todo!("REQ-01-002")
        }
        pub fn has_login(&self) -> Result<bool> {
            todo!("REQ-01-002")
        }
    }
    pub fn resolve_credential(
        _provider: &str,
        _api_base: &str,
        _explicit_key_env: Option<&str>,
        _env: &BTreeMap<String, String>,
        _saved_keys: &BTreeMap<String, String>,
    ) -> Result<(Option<String>, AuthKind)> {
        todo!("REQ-01-004")
    }
}

pub mod config {
    use super::*;
    pub fn parse_user_config(_raw: &str) -> Result<UserConfig> {
        todo!("REQ-01-003")
    }
}

pub mod connections {
    use super::*;
    pub fn assign_key_env(_connection_id: &str) -> String {
        todo!("REQ-01-005")
    }
    pub fn validate_profile_id(_connection_id: &str) -> Result<()> {
        todo!("REQ-01-005")
    }
    pub fn overview(_cfg: &UserConfig, _saved_keys: &BTreeMap<String, String>) -> Value {
        todo!("REQ-01-005")
    }
}

pub mod trust {
    use super::*;
    #[derive(Debug, Default, PartialEq, Eq)]
    pub struct LoadedProjectContext {
        pub agents_md: Option<String>,
        pub skills: Vec<String>,
        pub commands: Vec<String>,
    }
    pub fn load_project_context(_cwd: &Path, _cfg: &UserConfig) -> Result<LoadedProjectContext> {
        todo!("REQ-01-006")
    }
}

pub mod safepath {
    use super::*;
    pub fn check_within(_root: &Path, _target: &Path, _allow_root: bool) -> Result<PathBuf> {
        todo!("REQ-01-007")
    }
}

pub mod shellenv {
    use super::*;
    pub fn filter_env(
        _env: &BTreeMap<String, String>,
        _policy: Option<&ShellEnvPolicy>,
    ) -> BTreeMap<String, String> {
        todo!("REQ-01-008")
    }
}

pub mod imagefiles {
    use super::*;
    pub fn sniff_and_validate(_bytes: &[u8]) -> Result<&'static str> {
        todo!("REQ-01-009")
    }
}

pub mod modelmetadata {
    use super::*;
    pub fn fit_effort(_requested: &str, _supported: &[&str]) -> Option<String> {
        todo!("REQ-01-010")
    }
    pub fn validate_icon_slug(_slug: &str) -> Result<()> {
        todo!("REQ-01-010")
    }
}

pub mod calltrace {
    use super::*;
    pub struct CallTrace;
    impl CallTrace {
        pub fn open(_dir: &Path) -> Result<Self> {
            todo!("REQ-01-011")
        }
        pub fn record_request(
            &mut self,
            _turn: u64,
            _frame: &Value,
            _key: &str,
            _items: &[Value],
        ) -> Result<u64> {
            todo!("REQ-01-011")
        }
        pub fn rebuild_and_verify(&self, _n: u64) -> Result<(Value, usize)> {
            todo!("REQ-01-011")
        }
    }
}

pub mod pricing {
    use super::*;
    pub fn compute_cost(_rates: Option<&TokenRates>, _usage: &UsageCounts) -> (f64, bool) {
        todo!("REQ-01-012")
    }
}

pub mod workbench_state {
    use super::*;
    pub struct WorkbenchStateDb;
    impl WorkbenchStateDb {
        pub fn open(_path: &Path) -> Result<Self> {
            todo!("REQ-01-013")
        }
        pub fn patch(&mut self, _client: &str, _seq: u64, _values: &Value) -> Result<bool> {
            todo!("REQ-01-013")
        }
        pub fn get(&self, _key: &str) -> Result<Option<Value>> {
            todo!("REQ-01-013")
        }
    }
}

pub mod session {
    use super::*;
    pub fn recover_meta(_session_dir: &Path) -> Result<SessionMeta> {
        todo!("REQ-01-014")
    }
}
