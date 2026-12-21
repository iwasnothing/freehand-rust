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

impl From<std::io::Error> for CoreError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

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

pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    let mut s = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

pub mod paths {
    use super::*;
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};

    pub fn resolve_home(env_freehand_home: Option<&str>, user_home: &Path) -> Result<PathBuf> {
        let dir = match env_freehand_home {
            Some(s) if !s.trim().is_empty() => PathBuf::from(s),
            _ => user_home.join(".freehand"),
        };
        if !dir.exists() {
            let mut builder = std::fs::DirBuilder::new();
            builder.recursive(true).mode(0o700);
            builder.create(&dir)?;
        }
        let meta = std::fs::metadata(&dir)?;
        let uid = unsafe { libc::geteuid() };
        if (meta.mode() & 0o077) != 0 && meta.uid() == uid {
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
        }
        Ok(dir)
    }
}

pub mod auth {
    use super::*;
    use std::fs::{File, OpenOptions};
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    use std::os::unix::io::AsRawFd;

    pub struct AuthStore {
        home: PathBuf,
    }

    struct FileLock(File);
    impl Drop for FileLock {
        fn drop(&mut self) {
            unsafe {
                libc::flock(self.0.as_raw_fd(), libc::LOCK_UN);
            }
        }
    }

    impl AuthStore {
        pub fn open(home: &Path) -> Self {
            Self {
                home: home.to_path_buf(),
            }
        }

        fn lock(&self) -> Result<FileLock> {
            std::fs::create_dir_all(&self.home)?;
            let lock_path = self.home.join("auth.lock");
            let file = OpenOptions::new()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .mode(0o600)
                .open(lock_path)?;
            let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) };
            if rc != 0 {
                return Err(CoreError::Io(std::io::Error::last_os_error().to_string()));
            }
            Ok(FileLock(file))
        }

        fn write_private(&self, name: &str, bytes: &[u8]) -> Result<()> {
            std::fs::create_dir_all(&self.home)?;
            let target = self.home.join(name);
            let tmp = self
                .home
                .join(format!(".{name}.{}.tmp", std::process::id()));
            let mut file = OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .mode(0o600)
                .open(&tmp)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            std::fs::rename(&tmp, &target)?;
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o600))?;
            Ok(())
        }

        pub fn save(&self, data: &AuthData) -> Result<()> {
            let _guard = self.lock()?;
            let mut bytes =
                serde_json::to_vec_pretty(data).map_err(|e| CoreError::Io(e.to_string()))?;
            bytes.push(b'\n');
            self.write_private("auth.json", &bytes)
        }

        pub fn load(&self) -> Result<AuthData> {
            let path = self.home.join("auth.json");
            if !path.exists() {
                return Ok(AuthData::default());
            }
            let raw = std::fs::read_to_string(path)?;
            serde_json::from_str(&raw).map_err(|e| CoreError::Settings(e.to_string()))
        }

        pub fn host_id(&self) -> Result<String> {
            let _guard = self.lock()?;
            let path = self.home.join("host_id");
            if path.exists() {
                let s = std::fs::read_to_string(&path)?.trim().to_string();
                if !s.is_empty() {
                    return Ok(s);
                }
            }
            let id = format!("urn:uuid:{}", uuid::Uuid::new_v4());
            self.write_private("host_id", format!("{id}\n").as_bytes())?;
            Ok(id)
        }

        pub fn has_login(&self) -> Result<bool> {
            let data = self.load()?;
            let Some(active) = data.active.as_deref() else {
                return Ok(false);
            };
            let Some(acct) = data.accounts.get(active) else {
                return Ok(false);
            };
            let has_refresh = acct
                .refresh_token
                .as_deref()
                .is_some_and(|t| !t.trim().is_empty());
            Ok(has_refresh && acct.plan_usage == Some(true))
        }
    }

    fn canonical_provider_defaults(provider: &str) -> Option<(&'static str, &'static str)> {
        match provider {
            "openai-responses" => Some(("https://api.openai.com/v1", "OPENAI_API_KEY")),
            "anthropic" => Some(("https://api.anthropic.com", "ANTHROPIC_API_KEY")),
            _ => None,
        }
    }

    pub fn resolve_credential(
        provider: &str,
        api_base: &str,
        explicit_key_env: Option<&str>,
        env: &BTreeMap<String, String>,
        saved_keys: &BTreeMap<String, String>,
    ) -> Result<(Option<String>, AuthKind)> {
        if provider == "copilot" {
            return Ok((None, AuthKind::Copilot));
        }
        let env_var: Option<&str> = match explicit_key_env {
            Some(v) if !v.trim().is_empty() => Some(v),
            _ => canonical_provider_defaults(provider).and_then(|(canon_base, default_env)| {
                if api_base.trim_end_matches('/') == canon_base.trim_end_matches('/') {
                    Some(default_env)
                } else {
                    None
                }
            }),
        };

        let Some(var) = env_var else {
            return Ok((None, AuthKind::None));
        };

        let raw = env
            .get(var)
            .or_else(|| saved_keys.get(var))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let Some(key) = raw else {
            return Ok((None, AuthKind::None));
        };

        if !key.is_ascii() || !key.bytes().all(|b| (0x20..=0x7e).contains(&b)) {
            return Err(CoreError::InvalidKey);
        }
        Ok((Some(key), AuthKind::ApiKey))
    }
}

pub mod config {
    use super::*;

    fn validate_compaction(val: &Value) -> Result<()> {
        let obj = val
            .as_object()
            .ok_or_else(|| CoreError::Settings("compaction must be an object".into()))?;
        let allowed = [
            "enabled",
            "threshold_tokens",
            "reserve_tokens",
            "keep_recent_tokens",
            "model_overrides",
        ];
        for (k, v) in obj {
            if !allowed.contains(&k.as_str()) {
                return Err(CoreError::Settings(format!("unknown compaction key: {k}")));
            }
            match k.as_str() {
                "enabled" => {
                    if !v.is_boolean() {
                        return Err(CoreError::Settings(
                            "compaction.enabled must be bool".into(),
                        ));
                    }
                }
                "threshold_tokens" => {
                    if !v.is_null() && v.as_u64().is_none_or(|n| n == 0) {
                        return Err(CoreError::Settings(
                            "compaction.threshold_tokens must be positive int or null".into(),
                        ));
                    }
                }
                "reserve_tokens" | "keep_recent_tokens" => {
                    if v.as_u64().is_none() {
                        return Err(CoreError::Settings(format!(
                            "compaction.{k} must be non-negative int"
                        )));
                    }
                }
                "model_overrides" => {
                    let overrides = v.as_object().ok_or_else(|| {
                        CoreError::Settings("compaction.model_overrides must be object".into())
                    })?;
                    let sub_allowed = ["threshold_tokens", "reserve_tokens", "keep_recent_tokens"];
                    for (model_key, mv) in overrides {
                        if !model_key.contains('/') {
                            return Err(CoreError::Settings(format!(
                                "model_overrides key must be provider/model: {model_key}"
                            )));
                        }
                        let mobj = mv.as_object().ok_or_else(|| {
                            CoreError::Settings("model_override entry must be object".into())
                        })?;
                        for sk in mobj.keys() {
                            if !sub_allowed.contains(&sk.as_str()) {
                                return Err(CoreError::Settings(format!(
                                    "unknown model_override key: {sk}"
                                )));
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub fn parse_user_config(raw: &str) -> Result<UserConfig> {
        let val: Value =
            serde_json::from_str(raw).map_err(|e| CoreError::Settings(e.to_string()))?;
        let obj = val
            .as_object()
            .ok_or_else(|| CoreError::Settings("config root must be a JSON object".into()))?;
        if let Some(comp) = obj.get("compaction") {
            if !comp.is_null() {
                validate_compaction(comp)?;
            }
        }
        serde_json::from_value(val).map_err(|e| CoreError::Settings(e.to_string()))
    }
}

pub mod connections {
    use super::*;

    pub fn assign_key_env(connection_id: &str) -> String {
        let norm: String = connection_id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_uppercase()
                } else {
                    '_'
                }
            })
            .collect();
        format!("FREEHAND_CONNECTION_{norm}_API_KEY")
    }

    pub fn validate_profile_id(connection_id: &str) -> Result<()> {
        if connection_id.is_empty() || connection_id.len() > 80 {
            return Err(CoreError::Settings("invalid profile id length".into()));
        }
        if !connection_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err(CoreError::Settings("invalid profile id characters".into()));
        }
        Ok(())
    }

    pub fn overview(cfg: &UserConfig, saved_keys: &BTreeMap<String, String>) -> Value {
        let mut out = serde_json::Map::new();
        for (cid, entry) in &cfg.connections {
            let var = entry
                .get("config")
                .and_then(|c| c.get("api_key_env"))
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| assign_key_env(cid));
            let saved = saved_keys.contains_key(&var);
            let env_set = std::env::var(&var).is_ok_and(|v| !v.trim().is_empty());
            let source = if env_set {
                "env"
            } else if saved {
                "saved"
            } else {
                "none"
            };
            out.insert(
                cid.clone(),
                serde_json::json!({
                    "source": source,
                    "variable": var,
                    "ready": env_set || saved,
                    "saved": saved,
                }),
            );
        }
        Value::Object(out)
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

    pub fn load_project_context(cwd: &Path, cfg: &UserConfig) -> Result<LoadedProjectContext> {
        let key_raw = cwd.to_string_lossy().to_string();
        let key_canon = std::fs::canonicalize(cwd)
            .ok()
            .map(|p| p.to_string_lossy().to_string());
        let is_trusted = cfg.projects.get(&key_raw).map(String::as_str) == Some("trusted")
            || key_canon
                .as_deref()
                .and_then(|k| cfg.projects.get(k))
                .map(String::as_str)
                == Some("trusted");
        if !is_trusted {
            return Ok(LoadedProjectContext::default());
        }

        let mut ctx = LoadedProjectContext::default();
        let agents_path = cwd.join("AGENTS.md");
        if agents_path.is_file() {
            ctx.agents_md = std::fs::read_to_string(agents_path).ok();
        }
        for rel in [".agents/skills", ".freehand/skills"] {
            let dir = cwd.join(rel);
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    if entry.path().join("SKILL.md").is_file() {
                        if let Some(name) = entry.file_name().to_str() {
                            ctx.skills.push(name.to_string());
                        }
                    }
                }
            }
        }
        let cmd_dir = cwd.join(".freehand/commands");
        if let Ok(entries) = std::fs::read_dir(cmd_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("md") {
                    if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                        ctx.commands.push(stem.to_string());
                    }
                }
            }
        }
        Ok(ctx)
    }
}

pub mod safepath {
    use super::*;
    use std::path::Component;

    fn normalize_lexical(path: &Path) -> PathBuf {
        let mut out = PathBuf::new();
        for comp in path.components() {
            match comp {
                Component::Prefix(p) => out.push(p.as_os_str()),
                Component::RootDir => out.push(comp.as_os_str()),
                Component::CurDir => {}
                Component::ParentDir => {
                    if !out.pop() {
                        out.push("..");
                    }
                }
                Component::Normal(s) => out.push(s),
            }
        }
        out
    }

    pub fn check_within(root: &Path, target: &Path, allow_root: bool) -> Result<PathBuf> {
        let abs_root = normalize_lexical(root);
        let abs_target = normalize_lexical(target);
        let rel = abs_target
            .strip_prefix(&abs_root)
            .map_err(|_| CoreError::OutsideRoot)?;
        if rel.as_os_str().is_empty() && !allow_root {
            return Err(CoreError::OutsideRoot);
        }
        let parts: Vec<_> = rel.components().collect();
        for c in &parts {
            if matches!(c, Component::ParentDir | Component::RootDir) {
                return Err(CoreError::OutsideRoot);
            }
        }

        let resolved_root = if root.exists() {
            let r = std::fs::canonicalize(root)?;
            if !r.is_dir() {
                return Err(CoreError::OutsideRoot);
            }
            r
        } else {
            abs_root
        };

        let mut cursor = resolved_root.clone();
        let intermediate_len = parts.len().saturating_sub(1);
        for c in &parts[..intermediate_len] {
            cursor.push(c.as_os_str());
            match std::fs::symlink_metadata(&cursor) {
                Ok(meta) => {
                    if meta.file_type().is_symlink() || !meta.is_dir() {
                        return Err(CoreError::OutsideRoot);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                Err(e) => return Err(e.into()),
            }
        }

        Ok(resolved_root.join(rel))
    }
}

pub mod shellenv {
    use super::*;

    const CORE_ENV: &[&str] = &[
        "HOME",
        "LANG",
        "LC_ALL",
        "LC_CTYPE",
        "LOGNAME",
        "PATH",
        "SHELL",
        "TERM",
        "TMPDIR",
        "USER",
        "TZ",
        "FREEHAND_HOME",
        "FREEHAND_SESSION",
    ];
    const DEFAULT_EXCLUDES: &[&str] = &["*KEY*", "*SECRET*", "*TOKEN*"];

    fn glob_match_ci(pattern: &str, text: &str) -> bool {
        let p: Vec<char> = pattern.to_ascii_lowercase().chars().collect();
        let t: Vec<char> = text.to_ascii_lowercase().chars().collect();
        let (mut pi, mut ti) = (0, 0);
        let (mut star, mut match_ti) = (None, 0);
        while ti < t.len() {
            if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
                pi += 1;
                ti += 1;
            } else if pi < p.len() && p[pi] == '*' {
                star = Some(pi);
                match_ti = ti;
                pi += 1;
            } else if let Some(s) = star {
                pi = s + 1;
                match_ti += 1;
                ti = match_ti;
            } else {
                return false;
            }
        }
        while pi < p.len() && p[pi] == '*' {
            pi += 1;
        }
        pi == p.len()
    }

    pub fn filter_env(
        env: &BTreeMap<String, String>,
        policy: Option<&ShellEnvPolicy>,
    ) -> BTreeMap<String, String> {
        let Some(p) = policy else {
            return env.clone();
        };
        let inherit = p.inherit.as_deref().unwrap_or("all");
        let mut out: BTreeMap<String, String> = match inherit {
            "none" => BTreeMap::new(),
            "core" => env
                .iter()
                .filter(|(k, _)| CORE_ENV.contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            _ => env.clone(),
        };

        if !p.include_only.is_empty() {
            out.retain(|k, _| p.include_only.iter().any(|pat| glob_match_ci(pat, k)));
        }

        if p.ignore_default_excludes == Some(false) {
            out.retain(|k, _| !DEFAULT_EXCLUDES.iter().any(|pat| glob_match_ci(pat, k)));
        }
        if !p.exclude.is_empty() {
            out.retain(|k, _| !p.exclude.iter().any(|pat| glob_match_ci(pat, k)));
        }

        for (k, v) in &p.set {
            out.insert(k.clone(), v.clone());
        }
        out
    }
}

pub mod imagefiles {
    use super::*;

    fn complete_png(data: &[u8]) -> bool {
        if data.len() < 33 || &data[..8] != b"\x89PNG\r\n\x1a\n" || &data[12..16] != b"IHDR" {
            return false;
        }
        let mut pos = 8usize;
        let mut has_idat = false;
        let mut has_iend = false;
        while pos + 12 <= data.len() {
            let len = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]])
                as usize;
            let chunk_type = &data[pos + 4..pos + 8];
            let end = match pos.checked_add(12).and_then(|v| v.checked_add(len)) {
                Some(e) if e <= data.len() => e,
                _ => return false,
            };
            let expected_crc =
                u32::from_be_bytes([data[end - 4], data[end - 3], data[end - 2], data[end - 1]]);
            let actual_crc = crc32fast::hash(&data[pos + 4..end - 4]);
            if actual_crc != expected_crc {
                return false;
            }
            if chunk_type == b"IDAT" && len > 0 {
                has_idat = true;
            } else if chunk_type == b"IEND" {
                has_iend = len == 0;
                break;
            }
            pos = end;
        }
        has_idat && has_iend
    }

    fn complete_jpeg(data: &[u8]) -> bool {
        if data.len() < 16 || !data.starts_with(&[0xff, 0xd8, 0xff]) {
            return false;
        }
        let sos = data.windows(2).position(|w| w == [0xff, 0xda]);
        let eoi = data.windows(2).rposition(|w| w == [0xff, 0xd9]);
        matches!((sos, eoi), (Some(s), Some(e)) if e >= s + 8)
    }

    fn complete_gif(data: &[u8]) -> bool {
        if data.len() < 26 || !(data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a")) {
            return false;
        }
        let desc = data[13..].iter().position(|&b| b == 0x2c).map(|i| i + 13);
        let trailer = data.windows(2).rposition(|w| w == [0x00, 0x3b]);
        matches!((desc, trailer), (Some(d), Some(t)) if t >= d + 11)
    }

    fn complete_webp(data: &[u8]) -> bool {
        if data.len() < 21 || &data[..4] != b"RIFF" || &data[8..12] != b"WEBP" {
            return false;
        }
        let riff_len = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as usize;
        let total = 8usize.saturating_add(riff_len);
        let kind = &data[12..16];
        total > 20 && total <= data.len() && matches!(kind, b"VP8 " | b"VP8L" | b"VP8X")
    }

    pub fn sniff_and_validate(bytes: &[u8]) -> Result<&'static str> {
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return if complete_png(bytes) {
                Ok("image/png")
            } else {
                Err(CoreError::InvalidImage("incomplete png".into()))
            };
        }
        if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
            return if complete_jpeg(bytes) {
                Ok("image/jpeg")
            } else {
                Err(CoreError::InvalidImage("incomplete jpeg".into()))
            };
        }
        if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            return if complete_gif(bytes) {
                Ok("image/gif")
            } else {
                Err(CoreError::InvalidImage("incomplete gif".into()))
            };
        }
        if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            return if complete_webp(bytes) {
                Ok("image/webp")
            } else {
                Err(CoreError::InvalidImage("incomplete webp".into()))
            };
        }
        Err(CoreError::InvalidImage("unrecognized image format".into()))
    }
}

pub mod modelmetadata {
    use super::*;

    const LEVELS: &[&str] = &["none", "low", "medium", "high", "xhigh", "max"];

    pub fn fit_effort(requested: &str, supported: &[&str]) -> Option<String> {
        if supported.is_empty() {
            return None;
        }
        if supported.contains(&requested) {
            return Some(requested.to_string());
        }
        let req_idx = LEVELS.iter().position(|&l| l == requested).unwrap_or(3) as isize;
        let has_non_none = supported.iter().any(|&s| s != "none");

        supported
            .iter()
            .filter(|&&s| !(has_non_none && s == "none"))
            .filter_map(|&s| {
                LEVELS
                    .iter()
                    .position(|&l| l == s)
                    .map(|idx| (s, idx as isize))
            })
            .min_by_key(|&(_, idx)| ((idx - req_idx).abs(), -idx))
            .map(|(s, _)| s.to_string())
    }

    pub fn validate_icon_slug(slug: &str) -> Result<()> {
        if slug.is_empty() || slug.len() > 61 {
            return Err(CoreError::Settings("invalid icon slug length".into()));
        }
        let bytes = slug.as_bytes();
        if !(bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit()) {
            return Err(CoreError::Settings("invalid icon slug start".into()));
        }
        if !bytes
            .iter()
            .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(CoreError::Settings("invalid icon slug chars".into()));
        }
        Ok(())
    }
}

pub mod calltrace {
    use super::*;
    use std::collections::HashMap;
    use std::fs::OpenOptions;
    use std::io::Write;

    pub struct CallTrace {
        dir: PathBuf,
        next_n: u64,
        prev_hashes: Vec<String>,
        written_blobs: HashMap<String, Value>,
    }

    impl CallTrace {
        pub fn open(dir: &Path) -> Result<Self> {
            std::fs::create_dir_all(dir)?;
            Ok(Self {
                dir: dir.to_path_buf(),
                next_n: 0,
                prev_hashes: Vec::new(),
                written_blobs: HashMap::new(),
            })
        }

        fn put_blob(&mut self, val: &Value) -> Result<String> {
            let compact = serde_json::to_string(val).map_err(|e| CoreError::Io(e.to_string()))?;
            let h = sha256_hex(compact.as_bytes());
            if !self.written_blobs.contains_key(&h) {
                let mut f = OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(self.dir.join("blobs.jsonl"))?;
                let line = serde_json::to_string(&serde_json::json!({"h": &h, "v": val}))
                    .map_err(|e| CoreError::Io(e.to_string()))?;
                writeln!(f, "{line}")?;
                self.written_blobs.insert(h.clone(), val.clone());
            }
            Ok(h)
        }

        pub fn record_request(
            &mut self,
            turn: u64,
            frame: &Value,
            key: &str,
            items: &[Value],
        ) -> Result<u64> {
            self.next_n += 1;
            let frame_h = self.put_blob(frame)?;
            let mut item_hashes = Vec::with_capacity(items.len());
            for item in items {
                item_hashes.push(self.put_blob(item)?);
            }
            let keep = self
                .prev_hashes
                .iter()
                .zip(item_hashes.iter())
                .take_while(|(a, b)| a == b)
                .count();
            let add = item_hashes[keep..].to_vec();

            let mut full = frame.clone();
            if let Some(obj) = full.as_object_mut() {
                obj.insert(key.to_string(), Value::Array(items.to_vec()));
            }
            let full_json =
                serde_json::to_string(&full).map_err(|e| CoreError::Io(e.to_string()))?;
            let sha = sha256_hex(full_json.as_bytes());

            let rec = serde_json::json!({
                "n": self.next_n,
                "kind": "request",
                "turn": turn,
                "frame": frame_h,
                "key": key,
                "keep": keep,
                "add": add,
                "items": items.len(),
                "sha": sha,
                "bytes": full_json.len(),
            });
            let mut f = OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.dir.join("requests.jsonl"))?;
            writeln!(f, "{rec}")?;
            self.prev_hashes = item_hashes;
            Ok(self.next_n)
        }

        pub fn rebuild_and_verify(&self, n: u64) -> Result<(Value, usize)> {
            let mut blobs: HashMap<String, Value> = HashMap::new();
            let blobs_raw = std::fs::read_to_string(self.dir.join("blobs.jsonl"))?;
            for line in blobs_raw.lines() {
                if let Ok(v) = serde_json::from_str::<Value>(line) {
                    if let (Some(h), Some(val)) = (v.get("h").and_then(Value::as_str), v.get("v")) {
                        blobs.insert(h.to_string(), val.clone());
                    }
                }
            }

            let reqs_raw = std::fs::read_to_string(self.dir.join("requests.jsonl"))?;
            let mut current_items: Vec<Value> = Vec::new();
            for line in reqs_raw.lines() {
                let Ok(rec) = serde_json::from_str::<Value>(line) else {
                    continue;
                };
                if rec.get("kind").and_then(Value::as_str) != Some("request") {
                    continue;
                }
                let keep = rec.get("keep").and_then(Value::as_u64).unwrap_or(0) as usize;
                current_items.truncate(keep);
                if let Some(adds) = rec.get("add").and_then(Value::as_array) {
                    for h in adds {
                        if let Some(hs) = h.as_str() {
                            if let Some(val) = blobs.get(hs) {
                                current_items.push(val.clone());
                            }
                        }
                    }
                }
                if rec.get("n").and_then(Value::as_u64) == Some(n) {
                    let frame_h = rec
                        .get("frame")
                        .and_then(Value::as_str)
                        .ok_or_else(|| CoreError::Io("missing frame hash".into()))?;
                    let mut body = blobs
                        .get(frame_h)
                        .cloned()
                        .ok_or_else(|| CoreError::Io("missing frame blob".into()))?;
                    let key = rec.get("key").and_then(Value::as_str).unwrap_or("input");
                    if let Some(obj) = body.as_object_mut() {
                        obj.insert(key.to_string(), Value::Array(current_items.clone()));
                    }
                    let rebuilt =
                        serde_json::to_string(&body).map_err(|e| CoreError::Io(e.to_string()))?;
                    let expected_sha = rec.get("sha").and_then(Value::as_str).unwrap_or("");
                    if sha256_hex(rebuilt.as_bytes()) != expected_sha {
                        return Err(CoreError::Io("calltrace sha256 mismatch".into()));
                    }
                    return Ok((body, keep));
                }
            }
            Err(CoreError::Io(format!("request {n} not found")))
        }
    }
}

pub mod pricing {
    use super::*;

    pub fn compute_cost(rates: Option<&TokenRates>, usage: &UsageCounts) -> (f64, bool) {
        let Some(r) = rates else {
            return (0.0, false);
        };
        let plain = usage
            .input_tokens
            .saturating_sub(usage.cached_tokens.saturating_add(usage.cache_write_tokens));
        let raw = (plain as f64) * r.input
            + (usage.cached_tokens as f64) * r.cached_input
            + (usage.cache_write_tokens as f64) * r.cache_write
            + (usage.output_tokens as f64) * r.output;
        let rounded = (raw * 1_000_000.0).round() / 1_000_000.0;
        (rounded, true)
    }
}

pub mod workbench_state {
    use super::*;
    use rusqlite::{params, Connection};
    use std::os::unix::fs::PermissionsExt;

    const ALLOWED_KEYS: &[&str] = &[
        "folded", "next", "theme", "sidebar", "drawer", "codeWrap", "wide", "noside",
    ];

    pub struct WorkbenchStateDb {
        conn: Connection,
    }

    impl WorkbenchStateDb {
        pub fn open(path: &Path) -> Result<Self> {
            let conn = Connection::open(path).map_err(|e| CoreError::Io(e.to_string()))?;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
            conn.busy_timeout(std::time::Duration::from_secs(10))
                .map_err(|e| CoreError::Io(e.to_string()))?;
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS ui (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE IF NOT EXISTS revisions (key TEXT, client TEXT, seq INTEGER, PRIMARY KEY (key, client));",
            )
            .map_err(|e| CoreError::Io(e.to_string()))?;
            Ok(Self { conn })
        }

        fn key_allowed(key: &str) -> bool {
            !key.is_empty()
                && key.len() <= 200
                && (key.starts_with("freehand.") || ALLOWED_KEYS.contains(&key))
        }

        pub fn patch(&mut self, client: &str, seq: u64, values: &Value) -> Result<bool> {
            let obj = values
                .as_object()
                .ok_or_else(|| CoreError::Settings("patch values must be object".into()))?;
            if obj.len() > 100 {
                return Err(CoreError::Settings("too many keys in patch".into()));
            }
            for k in obj.keys() {
                if !Self::key_allowed(k) {
                    return Err(CoreError::DisallowedKey(k.clone()));
                }
            }
            let tx = self
                .conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| CoreError::Io(e.to_string()))?;
            let mut applied = false;
            for (k, v) in obj {
                let prev: Option<i64> = tx
                    .query_row(
                        "SELECT seq FROM revisions WHERE key = ?1 AND client = ?2",
                        params![k, client],
                        |r| r.get(0),
                    )
                    .ok();
                if let Some(old) = prev {
                    if (seq as i64) <= old {
                        continue;
                    }
                }
                let encoded = serde_json::to_string(v).map_err(|e| CoreError::Io(e.to_string()))?;
                if encoded.len() > 48_000_000 {
                    return Err(CoreError::Settings("value exceeds 48MB limit".into()));
                }
                tx.execute(
                    "INSERT INTO ui(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![k, encoded],
                )
                .map_err(|e| CoreError::Io(e.to_string()))?;
                tx.execute(
                    "INSERT INTO revisions(key, client, seq) VALUES (?1, ?2, ?3) ON CONFLICT(key, client) DO UPDATE SET seq = excluded.seq",
                    params![k, client, seq as i64],
                )
                .map_err(|e| CoreError::Io(e.to_string()))?;
                applied = true;
            }
            tx.commit().map_err(|e| CoreError::Io(e.to_string()))?;
            Ok(applied)
        }

        pub fn get(&self, key: &str) -> Result<Option<Value>> {
            let raw: Option<String> = self
                .conn
                .query_row("SELECT value FROM ui WHERE key = ?1", params![key], |r| {
                    r.get(0)
                })
                .ok();
            match raw {
                Some(s) => serde_json::from_str(&s)
                    .map(Some)
                    .map_err(|e| CoreError::Io(e.to_string())),
                None => Ok(None),
            }
        }
    }
}

pub mod session {
    use super::*;

    pub fn recover_meta(session_dir: &Path) -> Result<SessionMeta> {
        let meta_path = session_dir.join(".state/meta.json");
        let parsed: Option<Value> = std::fs::read_to_string(&meta_path)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .filter(Value::is_object);

        let mut meta = SessionMeta {
            status: "running".into(),
            cost_known: true,
            ..Default::default()
        };

        let mut has_cost = false;
        let mut has_turn = false;
        if let Some(obj) = parsed.as_ref().and_then(Value::as_object) {
            if let Some(t) = obj.get("turn").and_then(Value::as_u64) {
                meta.turn = t;
                has_turn = true;
            }
            if let Some(c) = obj.get("cost_usd").and_then(Value::as_f64) {
                meta.cost_usd = c;
                has_cost = true;
            }
            if let Some(ck) = obj.get("cost_known").and_then(Value::as_bool) {
                meta.cost_known = ck;
            }
        }

        if !has_turn {
            let mut max_turn = 0u64;
            if let Ok(entries) = std::fs::read_dir(session_dir.join("log/outputs")) {
                for entry in entries.flatten() {
                    if let Some(name) = entry.file_name().to_str() {
                        if let Some(rest) = name.strip_prefix('t') {
                            if let Some((num, _)) = rest.split_once('_') {
                                if let Ok(n) = num.parse::<u64>() {
                                    max_turn = max_turn.max(n);
                                }
                            }
                        }
                    }
                }
            }
            if let Ok(journal) = std::fs::read_to_string(session_dir.join("log/journal.jsonl")) {
                for line in journal.lines() {
                    if let Ok(v) = serde_json::from_str::<Value>(line) {
                        if let Some(t) = v.get("turn").and_then(Value::as_u64) {
                            max_turn = max_turn.max(t);
                        }
                    }
                }
            }
            meta.turn = max_turn;
        }

        let transcript_nonempty = std::fs::read_to_string(session_dir.join("transcript.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .is_some_and(|v| {
                v.get("items")
                    .and_then(Value::as_array)
                    .or_else(|| v.as_array())
                    .is_some_and(|a| !a.is_empty())
            });
        if transcript_nonempty && !has_cost {
            meta.cost_known = false;
        }
        Ok(meta)
    }
}
