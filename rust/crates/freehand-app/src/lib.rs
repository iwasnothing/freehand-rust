use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use thiserror::Error;

pub use freehand_adapters as adapters;
pub use freehand_core as core;
pub use freehand_engine as engine;
#[cfg(feature = "tui")]
pub use freehand_tui as tui;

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

    const RING_MAX: usize = 500;

    pub struct Controller {
        _session_dir: PathBuf,
        seq: u64,
        ring: VecDeque<(u64, Value)>,
        waiting: Vec<(String, String, String)>,
    }

    impl Controller {
        pub fn new(session_dir: &Path) -> Self {
            Self {
                _session_dir: session_dir.to_path_buf(),
                seq: 0,
                ring: VecDeque::with_capacity(RING_MAX),
                waiting: Vec::new(),
            }
        }

        pub fn send(&mut self, text: &str, mode: &str) -> Result<String> {
            if !matches!(mode, "steer" | "queue") {
                return Err(AppError::Control(format!("invalid mode: {mode}")));
            }
            if text.trim().is_empty() {
                return Err(AppError::Control("empty message".into()));
            }
            let qid = uuid::Uuid::new_v4().simple().to_string();
            self.waiting
                .push((qid.clone(), text.to_string(), mode.to_string()));
            self.emit(serde_json::json!({"type": "queue_changed", "id": &qid}));
            Ok(qid)
        }

        pub fn unqueue(&mut self, queue_id: &str) -> Result<bool> {
            let before = self.waiting.len();
            self.waiting.retain(|(id, _, _)| id != queue_id);
            Ok(self.waiting.len() < before)
        }

        pub fn emit(&mut self, mut event: Value) {
            self.seq += 1;
            if let Some(obj) = event.as_object_mut() {
                obj.insert("seq".into(), Value::from(self.seq));
            }
            if self.ring.len() >= RING_MAX {
                self.ring.pop_front();
            }
            self.ring.push_back((self.seq, event));
        }

        pub fn replay_after(&self, last_seq: u64) -> Option<Vec<Value>> {
            if self.ring.is_empty() {
                return Some(Vec::new());
            }
            let oldest = self.ring.front().map(|(s, _)| *s).unwrap_or(0);
            if last_seq > 0 && last_seq + 1 < oldest {
                return None;
            }
            Some(
                self.ring
                    .iter()
                    .filter(|(s, _)| *s > last_seq)
                    .map(|(_, v)| v.clone())
                    .collect(),
            )
        }
    }
}

pub mod server {
    use super::*;

    const WEB_ASSETS: &[(&str, &str, &[u8])] = &[
        (
            "/",
            "text/html; charset=utf-8",
            include_bytes!("../../../../assets/web/index.html"),
        ),
        (
            "/index.html",
            "text/html; charset=utf-8",
            include_bytes!("../../../../assets/web/index.html"),
        ),
        (
            "/app.css",
            "text/css; charset=utf-8",
            include_bytes!("../../../../assets/web/app.css"),
        ),
        (
            "/app.js",
            "application/javascript; charset=utf-8",
            include_bytes!("../../../../assets/web/app.js"),
        ),
        (
            "/auth.js",
            "application/javascript; charset=utf-8",
            include_bytes!("../../../../assets/web/auth.js"),
        ),
        (
            "/favicon.svg",
            "image/svg+xml",
            include_bytes!("../../../../assets/web/favicon.svg"),
        ),
        (
            "/file-icons.css",
            "text/css; charset=utf-8",
            include_bytes!("../../../../assets/web/file-icons.css"),
        ),
        (
            "/file-icons.js",
            "application/javascript; charset=utf-8",
            include_bytes!("../../../../assets/web/file-icons.js"),
        ),
        (
            "/file-icons.LICENSE",
            "text/plain; charset=utf-8",
            include_bytes!("../../../../assets/web/file-icons.LICENSE"),
        ),
        (
            "/i18n.js",
            "application/javascript; charset=utf-8",
            include_bytes!("../../../../assets/web/i18n.js"),
        ),
        (
            "/logo-on-dark.svg",
            "image/svg+xml",
            include_bytes!("../../../../assets/web/logo-on-dark.svg"),
        ),
        (
            "/logo-on-light.svg",
            "image/svg+xml",
            include_bytes!("../../../../assets/web/logo-on-light.svg"),
        ),
        (
            "/md.js",
            "application/javascript; charset=utf-8",
            include_bytes!("../../../../assets/web/md.js"),
        ),
        (
            "/panels.css",
            "text/css; charset=utf-8",
            include_bytes!("../../../../assets/web/panels.css"),
        ),
        (
            "/panels.js",
            "application/javascript; charset=utf-8",
            include_bytes!("../../../../assets/web/panels.js"),
        ),
        (
            "/pen.js",
            "application/javascript; charset=utf-8",
            include_bytes!("../../../../assets/web/pen.js"),
        ),
        (
            "/splash.js",
            "application/javascript; charset=utf-8",
            include_bytes!("../../../../assets/web/splash.js"),
        ),
        (
            "/splash.svg",
            "image/svg+xml",
            include_bytes!("../../../../assets/web/splash.svg"),
        ),
        (
            "/state.js",
            "application/javascript; charset=utf-8",
            include_bytes!("../../../../assets/web/state.js"),
        ),
        (
            "/suggestions.js",
            "application/javascript; charset=utf-8",
            include_bytes!("../../../../assets/web/suggestions.js"),
        ),
        (
            "/terminal.js",
            "application/javascript; charset=utf-8",
            include_bytes!("../../../../assets/web/terminal.js"),
        ),
        (
            "/timeline.js",
            "application/javascript; charset=utf-8",
            include_bytes!("../../../../assets/web/timeline.js"),
        ),
        (
            "/welcome-motion.js",
            "application/javascript; charset=utf-8",
            include_bytes!("../../../../assets/web/welcome-motion.js"),
        ),
        (
            "/welcome-tagline.svg",
            "image/svg+xml",
            include_bytes!("../../../../assets/web/welcome-tagline.svg"),
        ),
        (
            "/workbench.css",
            "text/css; charset=utf-8",
            include_bytes!("../../../../assets/web/workbench.css"),
        ),
        (
            "/workbench.js",
            "application/javascript; charset=utf-8",
            include_bytes!("../../../../assets/web/workbench.js"),
        ),
    ];

    pub fn check_request_security(
        port: u16,
        host: &str,
        method: &str,
        path: &str,
        content_type: Option<&str>,
        auth_header: Option<&str>,
        ticket: Option<&str>,
    ) -> Result<()> {
        let h1 = format!("127.0.0.1:{port}");
        let h2 = format!("localhost:{port}");
        if host != h1 && host != h2 {
            return Err(AppError::Http(403, "invalid host header".into()));
        }
        if method == "POST" {
            let is_json = content_type
                .map(|ct| {
                    ct.split(';')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .eq_ignore_ascii_case("application/json")
                })
                .unwrap_or(false);
            if !is_json {
                return Err(AppError::Http(415, "application/json required".into()));
            }
            if !auth_header.is_some_and(|a| a.starts_with("Bearer ")) {
                return Err(AppError::Http(401, "missing bearer token".into()));
            }
            return Ok(());
        }
        if path.starts_with("/api/") && !path.starts_with("/api/model-icons/") {
            let has_bearer = auth_header.is_some_and(|a| a.starts_with("Bearer "));
            let has_ticket = ticket.is_some_and(|t| !t.is_empty());
            if !has_bearer && !has_ticket {
                return Err(AppError::Http(401, "authentication required".into()));
            }
        }
        Ok(())
    }

    pub fn sse_hello_frame(seq: u64, state: &Value) -> String {
        let payload = serde_json::json!({
            "type": "hello",
            "seq": seq,
            "state": state,
        });
        format!("id: {seq}\ndata: {payload}\n\n")
    }

    pub fn embedded_web_asset(path: &str, theme: &str) -> Option<(&'static str, Vec<u8>)> {
        let (_, mime, bytes) = WEB_ASSETS.iter().find(|(p, _, _)| *p == path)?;
        if path == "/" || path == "/index.html" {
            let html = String::from_utf8_lossy(bytes);
            let themed = html.replace(
                "<html lang=\"en\">",
                &format!("<html lang=\"en\" data-theme=\"{theme}\">"),
            );
            return Some((*mime, themed.into_bytes()));
        }
        Some((*mime, bytes.to_vec()))
    }
}

pub mod daemon {
    use super::*;
    use std::fs::OpenOptions;
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    pub struct DaemonInfo {
        pub url: String,
        pub version: String,
        pub reused: bool,
        pub stale: bool,
    }

    pub fn ensure(home: &Path, current_build: &str) -> Result<DaemonInfo> {
        std::fs::create_dir_all(home)
            .map_err(|e| AppError::Control(format!("failed to create home: {e}")))?;
        let state_path = home.join("web.json");
        if let Ok(raw) = std::fs::read_to_string(&state_path) {
            if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                if v.get("build").and_then(Value::as_str) == Some(current_build) {
                    if let Some(url) = v.get("url").and_then(Value::as_str) {
                        return Ok(DaemonInfo {
                            url: url.to_string(),
                            version: freehand_core::VERSION.to_string(),
                            reused: true,
                            stale: false,
                        });
                    }
                }
            }
        }
        let token = uuid::Uuid::new_v4().simple().to_string();
        let url = format!("http://127.0.0.1:0/?token={token}");
        let state = serde_json::json!({
            "url": &url,
            "token": &token,
            "pid": std::process::id(),
            "build": current_build,
            "version": freehand_core::VERSION,
        });
        let tmp = home.join(format!(".web.json.{}.tmp", std::process::id()));
        let mut f = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)
            .map_err(|e| AppError::Control(e.to_string()))?;
        f.write_all(state.to_string().as_bytes())
            .map_err(|e| AppError::Control(e.to_string()))?;
        f.sync_all().map_err(|e| AppError::Control(e.to_string()))?;
        drop(f);
        std::fs::rename(&tmp, &state_path).map_err(|e| AppError::Control(e.to_string()))?;
        let _ = std::fs::set_permissions(&state_path, std::fs::Permissions::from_mode(0o600));
        Ok(DaemonInfo {
            url,
            version: freehand_core::VERSION.to_string(),
            reused: false,
            stale: false,
        })
    }
}

pub mod cli {
    use super::*;

    const SUBCOMMANDS: &[&str] = &[
        "login", "logout", "status", "models", "sessions", "trace", "skills", "mcp", "acp", "web",
        "stats", "doctor", "gc", "update", "check",
    ];

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct CliInvocation {
        pub subcommand: String,
        pub print_task: Option<String>,
        pub json: bool,
    }

    pub fn parse_args(argv: &[&str]) -> Result<CliInvocation> {
        let mut i = 1usize;
        let mut subcommand = String::new();
        let mut print_task: Option<String> = None;
        let mut json = false;
        let mut provider: Option<String> = None;
        let mut api_base: Option<String> = None;
        let mut model: Option<String> = None;

        while i < argv.len() {
            match argv[i] {
                "-p" | "--print" => {
                    i += 1;
                    let task = argv
                        .get(i)
                        .ok_or_else(|| AppError::Cli(2, "missing task for -p".into()))?;
                    print_task = Some((*task).to_string());
                }
                "--json" => json = true,
                "--provider" => {
                    i += 1;
                    provider = argv.get(i).map(|s| (*s).to_string());
                }
                "--api-base" => {
                    i += 1;
                    api_base = argv.get(i).map(|s| (*s).to_string());
                }
                "--model" => {
                    i += 1;
                    model = argv.get(i).map(|s| (*s).to_string());
                }
                arg if SUBCOMMANDS.contains(&arg) && subcommand.is_empty() => {
                    subcommand = arg.to_string();
                }
                _ => {}
            }
            i += 1;
        }

        if provider.as_deref() == Some("openai-chat") && (api_base.is_none() || model.is_none()) {
            return Err(AppError::Cli(
                2,
                "--provider openai-chat requires --api-base and --model".into(),
            ));
        }

        Ok(CliInvocation {
            subcommand,
            print_task,
            json,
        })
    }
}

pub mod acp {
    use super::*;

    pub const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;
    pub const MAX_OPEN_SESSIONS: usize = 64;

    pub struct AcpServer {
        initialized: bool,
    }

    impl AcpServer {
        pub fn new() -> Self {
            Self { initialized: false }
        }

        pub fn handle_frame(&mut self, raw: &[u8]) -> Result<Value> {
            if raw.len() > MAX_FRAME_BYTES {
                return Err(AppError::Rpc(-32600, "frame exceeds 16 MiB limit".into()));
            }
            let req: Value = serde_json::from_slice(raw)
                .map_err(|e| AppError::Rpc(-32700, format!("parse error: {e}")))?;
            let id = req.get("id").cloned().unwrap_or(Value::Null);
            let method = req.get("method").and_then(Value::as_str).unwrap_or("");
            match method {
                "initialize" => {
                    if self.initialized {
                        return Err(AppError::Rpc(-32600, "already initialized".into()));
                    }
                    self.initialized = true;
                    Ok(serde_json::json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "protocolVersion": 1,
                            "agentInfo": {
                                "name": "freehand",
                                "version": freehand_core::VERSION,
                            },
                            "agentCapabilities": {
                                "loadSession": true,
                                "promptCapabilities": {
                                    "image": true,
                                    "embeddedContext": true,
                                },
                                "mcpCapabilities": {
                                    "http": true,
                                    "sse": false,
                                },
                            },
                            "authMethods": [],
                        }
                    }))
                }
                _ => Err(AppError::Rpc(-32601, format!("unknown method: {method}"))),
            }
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
        client_specs: &Value,
        global_names: &[&str],
    ) -> Result<Vec<String>> {
        let arr = client_specs
            .as_array()
            .ok_or_else(|| AppError::Control("mcpServers must be an array".into()))?;
        if arr.len() > 64 {
            return Err(AppError::Control(
                "at most 64 client MCP servers allowed".into(),
            ));
        }
        let globals: HashSet<&str> = global_names.iter().copied().collect();
        let mut seen = HashSet::new();
        let mut names = Vec::with_capacity(arr.len());
        for spec in arr {
            let name = spec
                .get("name")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| AppError::Control("missing MCP server name".into()))?;
            if globals.contains(name) {
                return Err(AppError::Control(format!(
                    "client MCP server '{name}' shadows global server"
                )));
            }
            if !seen.insert(name.to_string()) {
                return Err(AppError::Control(format!(
                    "duplicate client MCP server '{name}'"
                )));
            }
            names.push(name.to_string());
        }
        Ok(names)
    }
}
