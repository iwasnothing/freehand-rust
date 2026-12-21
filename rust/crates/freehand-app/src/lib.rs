use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum AppError {
    #[error("control error: {0}")]
    Control(String),
    #[error("http error ({0}): {1}")]
    Http(u16, String),
    #[error("rpc error ({0}): {1}")]
    Rpc(i32, String),
    #[error("cli error (exit {0}): {1}")]
    Cli(i32, String),
}

pub type Result<T> = std::result::Result<T, AppError>;

pub mod control {
    use super::*;
    pub struct Controller;
    impl Controller {
        pub fn new(_session_dir: &Path) -> Self {
            todo!("REQ-04-001")
        }
        pub fn send(&mut self, _text: &str, _mode: &str) -> Result<String> {
            todo!("REQ-04-001")
        }
        pub fn unqueue(&mut self, _queue_id: &str) -> Result<bool> {
            todo!("REQ-04-001")
        }
        pub fn replay_after(&self, _last_seq: u64) -> Option<Vec<Value>> {
            todo!("REQ-04-002")
        }
    }
}

pub mod server {
    use super::*;
    pub fn check_request_security(
        _port: u16,
        _host: &str,
        _method: &str,
        _path: &str,
        _content_type: Option<&str>,
        _auth_header: Option<&str>,
        _ticket: Option<&str>,
    ) -> Result<()> {
        todo!("REQ-04-003")
    }
    pub fn sse_hello_frame(_seq: u64, _state: &Value) -> String {
        todo!("REQ-04-004")
    }
    pub fn embedded_web_asset(_path: &str, _theme: &str) -> Option<(&'static str, Vec<u8>)> {
        todo!("REQ-05-001")
    }
}

pub mod daemon {
    use super::*;
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    pub struct DaemonInfo {
        pub url: String,
        pub version: String,
        pub reused: bool,
        pub stale: bool,
    }
    pub fn ensure(_home: &Path, _current_build: &str) -> Result<DaemonInfo> {
        todo!("REQ-04-005")
    }
}

pub mod cli {
    use super::*;
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct CliInvocation {
        pub subcommand: String,
        pub print_task: Option<String>,
        pub json: bool,
    }
    pub fn parse_args(_argv: &[&str]) -> Result<CliInvocation> {
        todo!("REQ-04-006")
    }
}

pub mod acp {
    use super::*;
    pub const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;
    pub const MAX_OPEN_SESSIONS: usize = 64;
    pub struct AcpServer;
    impl AcpServer {
        pub fn new() -> Self {
            todo!("REQ-04-007")
        }
        pub fn handle_frame(&mut self, _raw: &[u8]) -> Result<Value> {
            todo!("REQ-04-007")
        }
    }
    impl Default for AcpServer {
        fn default() -> Self {
            Self::new()
        }
    }
}

pub mod acp_mcp {
    use super::*;
    pub fn validate_client_servers(
        _client_specs: &Value,
        _global_names: &[&str],
    ) -> Result<Vec<String>> {
        todo!("REQ-04-008")
    }
}
