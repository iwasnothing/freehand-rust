use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

pub use freehand_adapters as adapters;
pub use freehand_core as core;
pub use freehand_engine as engine;
#[cfg(feature = "gui")]
pub use freehand_gui as gui;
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

    fn read_web_theme(home: &Path) -> String {
        std::fs::read_to_string(home.join("config.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| {
                v.get("web_theme")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .unwrap_or_else(|| "light".to_string())
    }

    fn format_http_response(status: u16, reason: &str, content_type: &str, body: &[u8]) -> Vec<u8> {
        let head = format!(
            "HTTP/1.1 {status} {reason}\r\n\
             Content-Type: {content_type}\r\n\
             Content-Length: {}\r\n\
             Cache-Control: no-store\r\n\
             X-Content-Type-Options: nosniff\r\n\
             Referrer-Policy: no-referrer\r\n\
             Connection: close\r\n\r\n",
            body.len()
        );
        let mut out = head.into_bytes();
        out.extend_from_slice(body);
        out
    }

    pub async fn serve(home: &Path, port: u16, print_json: bool) -> Result<()> {
        let listener = TcpListener::bind(("127.0.0.1", port))
            .await
            .map_err(|e| AppError::Control(format!("bind failed: {e}")))?;
        let actual_port = listener
            .local_addr()
            .map_err(|e| AppError::Control(e.to_string()))?
            .port();
        let token = uuid::Uuid::new_v4().simple().to_string();
        let url = format!("http://127.0.0.1:{actual_port}/?token={token}");
        let theme = read_web_theme(home);

        if print_json {
            let line = serde_json::json!({
                "url": &url,
                "version": freehand_core::VERSION,
            });
            println!("{line}");
            let _ = std::io::stdout().flush();
        }

        loop {
            let (mut sock, _) = listener
                .accept()
                .await
                .map_err(|e| AppError::Control(e.to_string()))?;
            let mut buf = vec![0u8; 65_536];
            let n = match sock.read(&mut buf).await {
                Ok(n) if n > 0 => n,
                _ => continue,
            };
            let req = String::from_utf8_lossy(&buf[..n]);
            let head = req.split("\r\n\r\n").next().unwrap_or("");
            let mut lines = head.lines();
            let req_line = lines.next().unwrap_or("");
            let mut parts = req_line.split_whitespace();
            let method = parts.next().unwrap_or("GET");
            let raw_target = parts.next().unwrap_or("/");
            let (path, query) = raw_target
                .split_once('?')
                .map(|(p, q)| (p, Some(q)))
                .unwrap_or((raw_target, None));

            let mut host = "";
            let mut content_type: Option<&str> = None;
            let mut auth_header: Option<&str> = None;
            for line in lines {
                if let Some((k, v)) = line.split_once(':') {
                    let v = v.trim();
                    if k.eq_ignore_ascii_case("host") {
                        host = v;
                    } else if k.eq_ignore_ascii_case("content-type") {
                        content_type = Some(v);
                    } else if k.eq_ignore_ascii_case("authorization") {
                        auth_header = Some(v);
                    }
                }
            }
            let ticket = query.and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("ticket=")));

            if let Err(AppError::Http(code, msg)) = check_request_security(
                actual_port,
                host,
                method,
                path,
                content_type,
                auth_header,
                ticket,
            ) {
                let resp = format_http_response(
                    code,
                    "Error",
                    "application/json",
                    format!("{{\"error\":\"{msg}\"}}").as_bytes(),
                );
                let _ = sock.write_all(&resp).await;
                let _ = sock.shutdown().await;
                continue;
            }

            if path.starts_with("/api/") && !path.starts_with("/api/model-icons/") {
                let expected_bearer = format!("Bearer {token}");
                let ok_token =
                    auth_header == Some(expected_bearer.as_str()) || ticket == Some(token.as_str());
                if !ok_token {
                    let resp = format_http_response(
                        401,
                        "Unauthorized",
                        "application/json",
                        b"{\"error\":\"invalid token\"}",
                    );
                    let _ = sock.write_all(&resp).await;
                    let _ = sock.shutdown().await;
                    continue;
                }
            }

            if method == "POST" && path == "/api/shutdown" {
                let resp = format_http_response(200, "OK", "application/json", b"{\"ok\":true}");
                let _ = sock.write_all(&resp).await;
                let _ = sock.shutdown().await;
                break;
            }

            if method == "GET" && path == "/api/ping" {
                let body = serde_json::json!({
                    "build": freehand_core::VERSION,
                    "version": freehand_core::VERSION,
                    "busy": false,
                    "pid": std::process::id(),
                })
                .to_string();
                let resp = format_http_response(200, "OK", "application/json", body.as_bytes());
                let _ = sock.write_all(&resp).await;
                let _ = sock.shutdown().await;
                continue;
            }

            if method == "GET" && path == "/api/state" {
                let body = serde_json::json!({
                    "version": freehand_core::VERSION,
                    "theme": &theme,
                    "ready": true,
                })
                .to_string();
                let resp = format_http_response(200, "OK", "application/json", body.as_bytes());
                let _ = sock.write_all(&resp).await;
                let _ = sock.shutdown().await;
                continue;
            }

            if method == "GET" && path.starts_with("/api/sessions/") && path.ends_with("/events") {
                let hello = sse_hello_frame(1, &serde_json::json!({"busy": false}));
                let resp = format_http_response(
                    200,
                    "OK",
                    "text/event-stream; charset=utf-8",
                    hello.as_bytes(),
                );
                let _ = sock.write_all(&resp).await;
                let _ = sock.shutdown().await;
                continue;
            }

            if method == "GET" {
                if let Some((mime, bytes)) = embedded_web_asset(path, &theme) {
                    let resp = format_http_response(200, "OK", mime, &bytes);
                    let _ = sock.write_all(&resp).await;
                    let _ = sock.shutdown().await;
                    continue;
                }
            }

            let resp = format_http_response(
                404,
                "Not Found",
                "application/json",
                b"{\"error\":\"not found\"}",
            );
            let _ = sock.write_all(&resp).await;
            let _ = sock.shutdown().await;
        }
        Ok(())
    }
}

pub mod daemon {
    use super::*;
    use std::fs::OpenOptions;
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
        "ui", "gui", "stats", "doctor", "gc", "update", "check",
    ];

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct CliInvocation {
        pub subcommand: String,
        pub print_task: Option<String>,
        pub json: bool,
        pub continue_last: bool,
        pub provider: Option<String>,
        pub api_base: Option<String>,
        pub api_key_env: Option<String>,
        pub model: Option<String>,
        pub port: u16,
        pub background: bool,
    }

    pub fn parse_args(argv: &[&str]) -> Result<CliInvocation> {
        let mut i = 1usize;
        let mut subcommand = String::new();
        let mut print_task: Option<String> = None;
        let mut json = false;
        let mut continue_last = false;
        let mut provider: Option<String> = None;
        let mut api_base: Option<String> = None;
        let mut api_key_env: Option<String> = None;
        let mut model: Option<String> = None;
        let mut port = 0u16;
        let mut background = false;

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
                "-c" | "--continue" => continue_last = true,
                "--background" => background = true,
                "--provider" => {
                    i += 1;
                    provider = argv.get(i).map(|s| (*s).to_string());
                }
                "--api-base" => {
                    i += 1;
                    api_base = argv.get(i).map(|s| (*s).to_string());
                }
                "--api-key-env" => {
                    i += 1;
                    api_key_env = argv.get(i).map(|s| (*s).to_string());
                }
                "--model" => {
                    i += 1;
                    model = argv.get(i).map(|s| (*s).to_string());
                }
                "--port" => {
                    i += 1;
                    if let Some(p) = argv.get(i) {
                        port = p
                            .parse::<u16>()
                            .map_err(|_| AppError::Cli(2, format!("invalid port: {p}")))?;
                    }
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
            continue_last,
            provider,
            api_base,
            api_key_env,
            model,
            port,
            background,
        })
    }
}

pub mod runtime {
    use super::*;
    use std::fs::OpenOptions;

    fn find_last_session(home: &Path, cwd: &Path) -> Option<String> {
        let sessions_dir = home.join("sessions");
        let entries = std::fs::read_dir(sessions_dir).ok()?;
        let cwd_str = cwd.to_string_lossy().to_string();
        let mut matches: Vec<String> = Vec::new();
        for entry in entries.flatten() {
            let sjson = entry.path().join("session.json");
            if let Ok(raw) = std::fs::read_to_string(sjson) {
                if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                    if v.get("cwd").and_then(Value::as_str) == Some(cwd_str.as_str()) {
                        if let Some(id) = v.get("id").and_then(Value::as_str) {
                            matches.push(id.to_string());
                        }
                    }
                }
            }
        }
        matches.sort();
        matches.pop()
    }

    pub async fn run_print(home: &Path, cwd: &Path, inv: &cli::CliInvocation) -> Result<i32> {
        let cfg_path = home.join("config.json");
        let user_cfg = if cfg_path.exists() {
            let raw =
                std::fs::read_to_string(&cfg_path).map_err(|e| AppError::Cli(2, e.to_string()))?;
            freehand_core::config::parse_user_config(&raw)
                .map_err(|e| AppError::Cli(2, e.to_string()))?
        } else {
            freehand_core::UserConfig::default()
        };

        let task = inv.print_task.as_deref().unwrap_or("");
        let provider = inv
            .provider
            .as_deref()
            .or(user_cfg.provider.as_deref())
            .unwrap_or("openai-responses");
        let model = inv
            .model
            .as_deref()
            .or(user_cfg.model.as_deref())
            .unwrap_or("gpt-6-astra");
        let api_base = inv
            .api_base
            .as_deref()
            .or(user_cfg.api_base.as_deref())
            .unwrap_or("https://api.openai.com/v1");
        let key_env = inv
            .api_key_env
            .as_deref()
            .or(user_cfg.api_key_env.as_deref());

        let env_map: BTreeMap<String, String> = std::env::vars().collect();
        let auth_data = freehand_core::auth::AuthStore::open(home)
            .load()
            .unwrap_or_default();
        let (token_opt, _kind) = freehand_core::auth::resolve_credential(
            provider,
            api_base,
            key_env,
            &env_map,
            &auth_data.api_keys,
        )
        .map_err(|e| AppError::Cli(2, e.to_string()))?;
        let token = token_opt.unwrap_or_default();

        let sid = if inv.continue_last {
            find_last_session(home, cwd)
                .ok_or_else(|| AppError::Cli(2, "no previous session found to continue".into()))?
        } else {
            format!(
                "20261221-000000-{}",
                &uuid::Uuid::new_v4().simple().to_string()[..6]
            )
        };

        let session_dir = home.join("sessions").join(&sid);
        std::fs::create_dir_all(session_dir.join(".state"))
            .map_err(|e| AppError::Control(e.to_string()))?;
        std::fs::create_dir_all(session_dir.join("log/outputs"))
            .map_err(|e| AppError::Control(e.to_string()))?;

        if !session_dir.join("session.json").exists() {
            let sjson = serde_json::json!({
                "id": &sid,
                "cwd": cwd.to_string_lossy(),
                "interactive": false,
            });
            std::fs::write(session_dir.join("session.json"), sjson.to_string())
                .map_err(|e| AppError::Control(e.to_string()))?;
        }

        let mut meta = if inv.continue_last {
            freehand_core::session::recover_meta(&session_dir).unwrap_or_default()
        } else {
            freehand_core::SessionMeta {
                turn: 0,
                status: "running".into(),
                session_id: sid.clone(),
                cost_known: true,
                ..Default::default()
            }
        };
        meta.session_id = sid.clone();

        let transcript_path = session_dir.join("transcript.json");
        let mut items: Vec<Value> = if transcript_path.exists() {
            std::fs::read_to_string(&transcript_path)
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .and_then(|v| v.get("items").and_then(Value::as_array).cloned())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        items.push(serde_json::json!({"role": "user", "content": task}));

        let instructions = freehand_engine::load_prompt(
            &transcript_path.to_string_lossy(),
            r#"{"type":"input_image"}"#,
            false,
        );
        let tools = freehand_engine::tool_specs("user", false);

        if inv.json {
            println!(
                "{}",
                serde_json::json!({"type": "session", "schema": 1, "session": &sid})
            );
        }

        let mut final_summary = String::new();
        for _step in 0..32 {
            meta.turn += 1;
            if inv.json {
                println!(
                    "{}",
                    serde_json::json!({"type": "model_call", "turn": meta.turn, "model": model})
                );
            }

            let resp = match provider {
                "anthropic" => {
                    let body = serde_json::json!({
                        "model": model,
                        "instructions": &instructions,
                        "input": &items,
                        "tools": &tools,
                        "stream": true,
                        "store": false,
                    });
                    freehand_adapters::providers::send_anthropic(api_base, &token, &body).await
                }
                "openai-chat" => {
                    let body = freehand_adapters::providers::build_chat_request(
                        model,
                        &instructions,
                        &items,
                        &tools,
                    );
                    freehand_adapters::providers::send_chat(api_base, &token, &body).await
                }
                _ => {
                    let body = serde_json::json!({
                        "model": model,
                        "instructions": &instructions,
                        "input": &items,
                        "tools": &tools,
                        "stream": true,
                        "store": false,
                    });
                    freehand_adapters::providers::send_responses_sse(api_base, &token, &body).await
                }
            }
            .map_err(|e| AppError::Control(e.to_string()))?;

            meta.input_tokens += resp.usage.input_tokens;
            meta.cached_tokens += resp.usage.cached_tokens;
            meta.output_tokens += resp.usage.output_tokens;
            meta.last_context_tokens = resp.usage.input_tokens;

            let mut tool_calls: Vec<(String, String, i64)> = Vec::new();
            let mut reply_text = String::new();

            if let Some(arr) = resp.output.as_array() {
                for item in arr {
                    items.push(item.clone());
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
                        let args: Value = serde_json::from_str(args_str)
                            .unwrap_or_else(|_| serde_json::json!({}));
                        let cmd = args
                            .get("command")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let timeout_s =
                            args.get("timeout_s").and_then(Value::as_i64).unwrap_or(120);
                        tool_calls.push((call_id, cmd, timeout_s));
                    }
                }
            }

            if !reply_text.is_empty() && inv.json {
                println!(
                    "{}",
                    serde_json::json!({"type": "text", "text": &reply_text})
                );
            }

            if tool_calls.is_empty() {
                final_summary = reply_text;
                let sline = freehand_engine::status_line(&meta, None, 0.0);
                items.push(serde_json::json!({"role": "developer", "content": sline}));
                break;
            }

            for (idx, (call_id, cmd, timeout_s)) in tool_calls.iter().enumerate() {
                if inv.json {
                    println!(
                        "{}",
                        serde_json::json!({
                            "type": "tool_call",
                            "turn": meta.turn,
                            "call_id": call_id,
                            "name": "bash",
                            "command": cmd,
                        })
                    );
                }
                let out_file = session_dir.join("log/outputs").join(format!(
                    "t{:03}_c{}.txt",
                    meta.turn,
                    idx + 1
                ));
                let output = freehand_engine::run_bash(cwd, cmd, *timeout_s, &out_file)
                    .map_err(|e| AppError::Control(e.to_string()))?;
                if inv.json {
                    println!(
                        "{}",
                        serde_json::json!({
                            "type": "tool_output",
                            "turn": meta.turn,
                            "call_id": call_id,
                            "output": &output,
                        })
                    );
                }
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

        meta.status = "done".into();
        std::fs::write(
            &transcript_path,
            serde_json::json!({"items": &items}).to_string(),
        )
        .map_err(|e| AppError::Control(e.to_string()))?;
        std::fs::write(
            session_dir.join(".state/meta.json"),
            serde_json::to_string_pretty(&meta).unwrap(),
        )
        .map_err(|e| AppError::Control(e.to_string()))?;
        if let Ok(mut jf) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(session_dir.join("log/journal.jsonl"))
        {
            let _ = writeln!(
                jf,
                "{}",
                serde_json::json!({"kind": "finish", "turn": meta.turn, "status": "done"})
            );
        }

        if inv.json {
            println!(
                "{}",
                serde_json::json!({
                    "type": "result",
                    "schema": 1,
                    "status": "done",
                    "summary": &final_summary,
                    "session": &sid,
                    "model": model,
                    "usage": {
                        "input_tokens": meta.input_tokens,
                        "cached_tokens": meta.cached_tokens,
                        "output_tokens": meta.output_tokens,
                    }
                })
            );
        } else {
            println!("{final_summary}");
        }
        Ok(0)
    }
}

pub mod acp {
    use super::*;

    pub const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;
    pub const MAX_OPEN_SESSIONS: usize = 64;

    pub struct AcpServer {
        initialized: bool,
        home: Option<PathBuf>,
        open_sessions: usize,
    }

    impl AcpServer {
        pub fn new() -> Self {
            Self {
                initialized: false,
                home: None,
                open_sessions: 0,
            }
        }

        pub fn with_home(home: PathBuf) -> Self {
            Self {
                initialized: false,
                home: Some(home),
                open_sessions: 0,
            }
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
                "session/new" => {
                    if !self.initialized {
                        return Err(AppError::Rpc(-32600, "not initialized".into()));
                    }
                    if self.open_sessions >= MAX_OPEN_SESSIONS {
                        return Err(AppError::Rpc(-32001, "max open sessions reached".into()));
                    }
                    let params = req.get("params").cloned().unwrap_or(Value::Null);
                    if let Some(mcp_specs) = params.get("mcpServers") {
                        acp_mcp::validate_client_servers(mcp_specs, &[])
                            .map_err(|e| AppError::Rpc(-32602, e.to_string()))?;
                    }
                    let sid = format!(
                        "20261221-acp-{}",
                        &uuid::Uuid::new_v4().simple().to_string()[..6]
                    );
                    if let Some(home) = &self.home {
                        let sdir = home.join("sessions").join(&sid);
                        std::fs::create_dir_all(sdir.join(".state"))
                            .map_err(|e| AppError::Rpc(-32603, e.to_string()))?;
                    }
                    self.open_sessions += 1;
                    Ok(serde_json::json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "sessionId": sid,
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

    pub fn serve_stdio(home: PathBuf) -> Result<()> {
        let mut srv = AcpServer::with_home(home);
        let stdin = std::io::stdin();
        let mut stdout = std::io::stdout();
        for line in stdin.lock().lines() {
            let line = line.map_err(|e| AppError::Control(e.to_string()))?;
            if line.trim().is_empty() {
                continue;
            }
            let req_id = serde_json::from_str::<Value>(&line)
                .ok()
                .and_then(|v| v.get("id").cloned())
                .unwrap_or(Value::Null);
            let out = match srv.handle_frame(line.as_bytes()) {
                Ok(resp) => resp,
                Err(AppError::Rpc(code, msg)) => serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "error": {"code": code, "message": msg},
                }),
                Err(e) => serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "error": {"code": -32603, "message": e.to_string()},
                }),
            };
            writeln!(stdout, "{out}").map_err(|e| AppError::Control(e.to_string()))?;
            stdout
                .flush()
                .map_err(|e| AppError::Control(e.to_string()))?;
        }
        Ok(())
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
