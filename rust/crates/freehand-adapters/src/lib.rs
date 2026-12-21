use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum AdapterError {
    #[error("HTTP redirect not allowed: {0}")]
    RedirectNotAllowed(u16),
    #[error("stream stalled")]
    StreamStalled,
    #[error("mcp error: {0}")]
    Mcp(String),
    #[error("workbench error ({0}): {1}")]
    Workbench(u16, String),
    #[error("terminal error: {0}")]
    Terminal(String),
    #[error("io error: {0}")]
    Io(String),
}

pub type Result<T> = std::result::Result<T, AdapterError>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedUsage {
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub cache_write_tokens: u64,
    pub output_tokens: u64,
    pub reasoning_tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedResponse {
    pub status: String,
    pub model: String,
    pub output: Value,
    pub usage: NormalizedUsage,
}

pub mod providers {
    use super::*;
    pub async fn send_responses_sse(
        _base_url: &str,
        _token: &str,
        _body: &Value,
    ) -> Result<NormalizedResponse> {
        todo!("REQ-03-001")
    }
    pub async fn send_anthropic(
        _base_url: &str,
        _api_key: &str,
        _body: &Value,
    ) -> Result<NormalizedResponse> {
        todo!("REQ-03-001")
    }
    pub async fn send_chat(
        _base_url: &str,
        _token: &str,
        _body: &Value,
    ) -> Result<NormalizedResponse> {
        todo!("REQ-03-001")
    }
    pub fn gateway_route(_model: &str) -> &'static str {
        todo!("REQ-03-002")
    }
    pub fn pin_account(_model: &str, _accounts: &BTreeMap<String, String>) -> String {
        todo!("REQ-03-002")
    }
    pub fn remap_anthropic_tool_id(_raw: &str) -> String {
        todo!("REQ-03-002")
    }
    pub fn remap_mistral_tool_id(_raw: &str) -> String {
        todo!("REQ-03-002")
    }
    pub fn should_retry_status(_status: u16, _is_ssl_cert_error: bool) -> bool {
        todo!("REQ-03-004")
    }
}

pub mod wsclient {
    use super::*;
    pub fn mask_payload(_payload: &[u8], _mask: [u8; 4]) -> Vec<u8> {
        todo!("REQ-03-003")
    }
    pub async fn send_ws_or_fallback(
        _ws_url: &str,
        _http_url: &str,
        _body: &Value,
    ) -> Result<(&'static str, Value)> {
        todo!("REQ-03-003")
    }
}

pub mod copilot {
    use super::*;
    pub fn scrub_bridge_env(_env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        todo!("REQ-03-005")
    }
}

pub mod mcp {
    use super::*;
    pub fn socket_path(_home: &Path, _temp_dir: &Path, _uid: u32, _name: &str, _sig: &str) -> PathBuf {
        todo!("REQ-03-006")
    }
    pub async fn http_list_tools(_url: &str) -> Result<Vec<Value>> {
        todo!("REQ-03-006")
    }
}

pub mod workbench {
    use super::*;
    pub fn read_git_args() -> Vec<String> {
        todo!("REQ-03-007")
    }
    pub fn check_csv_limits(_bytes: usize, _rows: usize, _cols: usize) -> Result<()> {
        todo!("REQ-03-007")
    }
}

pub mod gitflow {
    use super::*;
    pub fn verify_push_expect(_actual: &str, _expected: &str) -> Result<()> {
        todo!("REQ-03-008")
    }
    pub fn compare_url(_web_url: &str, _base: &str, _head: &str) -> String {
        todo!("REQ-03-008")
    }
}

pub mod terminals {
    use super::*;
    pub const MAX_TERMINALS: usize = 12;
    pub const MAX_WRITE_BYTES: usize = 65_536;
    pub fn clamp_resize(_rows: u16, _cols: u16) -> (u16, u16) {
        todo!("REQ-03-009")
    }
    pub fn validate_write(_bytes: &[u8]) -> Result<()> {
        todo!("REQ-03-009")
    }
}

pub mod html_preview {
    use super::*;
    pub fn validate_preview_request(
        _expected_host: &str,
        _actual_host: &str,
        _rel_path: &str,
        _size_bytes: u64,
    ) -> Result<String> {
        todo!("REQ-03-010")
    }
}
