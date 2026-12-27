use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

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
    #[serde(default)]
    pub reported_cost_micros: Option<u64>,
}

/// Parses an API-reported USD cost (`usage.cost` or `usage.total_cost`, e.g. from OpenRouter)
/// into integer micro-dollars (`1_000_000` micros = `$1.00`).
pub fn parse_reported_cost_micros(usage: &Value) -> Option<u64> {
    let usd = usage
        .get("cost")
        .and_then(Value::as_f64)
        .or_else(|| usage.get("total_cost").and_then(Value::as_f64))?;
    if !usd.is_finite() || usd < 0.0 {
        return None;
    }
    Some((usd * 1_000_000.0).round() as u64)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedResponse {
    pub status: String,
    pub model: String,
    pub output: Value,
    pub usage: NormalizedUsage,
}

fn parse_host_port(url: &str) -> Result<(String, String)> {
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("ws://"))
        .or_else(|| url.strip_prefix("https://"))
        .or_else(|| url.strip_prefix("wss://"))
        .unwrap_or(url);
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    Ok((authority.to_string(), path.to_string()))
}

fn decode_chunked_bytes(mut raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(pos) = raw.windows(2).position(|w| w == b"\r\n") {
        let size_line = String::from_utf8_lossy(&raw[..pos]);
        let hex_str = size_line.split(';').next().unwrap_or("").trim();
        let Ok(size) = usize::from_str_radix(hex_str, 16) else {
            return raw.to_vec();
        };
        raw = &raw[pos + 2..];
        if size == 0 {
            break;
        }
        if raw.len() < size {
            out.extend_from_slice(raw);
            break;
        }
        out.extend_from_slice(&raw[..size]);
        raw = &raw[size..];
        if let Some(after) = raw.strip_prefix(b"\r\n") {
            raw = after;
        }
    }
    out
}

async fn http_request_no_redirect(
    method: &str,
    url: &str,
    extra_headers: &[(&str, &str)],
    body: &str,
) -> Result<(u16, String)> {
    let (authority, path) = parse_host_port(url)?;
    let mut stream = TcpStream::connect(&authority)
        .await
        .map_err(|e| AdapterError::Io(e.to_string()))?;

    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (k, v) in extra_headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    req.push_str(body);

    stream
        .write_all(req.as_bytes())
        .await
        .map_err(|e| AdapterError::Io(e.to_string()))?;
    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .await
        .map_err(|e| AdapterError::Io(e.to_string()))?;

    let (head_bytes, body_bytes) = match raw.windows(4).position(|w| w == b"\r\n\r\n") {
        Some(idx) => (&raw[..idx], &raw[idx + 4..]),
        None => (raw.as_slice(), &[][..]),
    };
    let head = String::from_utf8_lossy(head_bytes);
    let status: u16 = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(500);
    if (300..=399).contains(&status) {
        return Err(AdapterError::RedirectNotAllowed(status));
    }
    let is_chunked = head.lines().skip(1).any(|line| {
        line.split_once(':').is_some_and(|(k, v)| {
            k.trim().eq_ignore_ascii_case("transfer-encoding")
                && v.to_ascii_lowercase().contains("chunked")
        })
    });
    let decoded = if is_chunked {
        decode_chunked_bytes(body_bytes)
    } else {
        body_bytes.to_vec()
    };
    Ok((status, String::from_utf8_lossy(&decoded).to_string()))
}

pub mod providers {
    use super::*;

    fn extract_message_text(content: &Value) -> String {
        if let Some(s) = content.as_str() {
            return s.to_string();
        }
        let mut out = String::new();
        if let Some(arr) = content.as_array() {
            for part in arr {
                if let Some(t) = part.get("text").and_then(Value::as_str) {
                    out.push_str(t);
                }
            }
        }
        out
    }

    /// Convert Freehand's internal Responses-style transcript items and tool specs
    /// into an OpenAI Chat Completions JSON request payload.
    pub fn build_chat_request(
        model: &str,
        instructions: &str,
        items: &[Value],
        tools: &[Value],
    ) -> Value {
        let mut messages: Vec<Value> = Vec::new();
        if !instructions.is_empty() {
            messages.push(serde_json::json!({
                "role": "system",
                "content": instructions,
            }));
        }

        for item in items {
            let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
            if kind == "function_call" {
                let call_id = item
                    .get("call_id")
                    .and_then(Value::as_str)
                    .unwrap_or("call_0");
                let name = item.get("name").and_then(Value::as_str).unwrap_or("bash");
                let arguments = match item.get("arguments") {
                    Some(Value::String(s)) => s.clone(),
                    Some(other) => other.to_string(),
                    None => "{}".to_string(),
                };
                let mut tc_map = serde_json::Map::new();
                tc_map.insert("id".into(), Value::String(call_id.to_string()));
                tc_map.insert("type".into(), Value::String("function".into()));
                tc_map.insert(
                    "function".into(),
                    serde_json::json!({
                        "name": name,
                        "arguments": arguments,
                    }),
                );
                // Replay vendor tool-call fields (e.g. Gemini `extra_content.google.thought_signature`).
                if let Some(item_obj) = item.as_object() {
                    for (k, v) in item_obj {
                        if !matches!(k.as_str(), "type" | "call_id" | "name" | "arguments")
                            && !v.is_null()
                        {
                            tc_map.insert(k.clone(), v.clone());
                        }
                    }
                }
                let tc = Value::Object(tc_map);
                let appended = messages.last_mut().is_some_and(|last| {
                    if last.get("role").and_then(Value::as_str) == Some("assistant") {
                        if let Some(obj) = last.as_object_mut() {
                            let arr = obj
                                .entry("tool_calls")
                                .or_insert_with(|| Value::Array(Vec::new()));
                            if let Some(vec) = arr.as_array_mut() {
                                vec.push(tc.clone());
                                return true;
                            }
                        }
                    }
                    false
                });
                if !appended {
                    messages.push(serde_json::json!({
                        "role": "assistant",
                        "content": Value::Null,
                        "tool_calls": [tc],
                    }));
                }
            } else if kind == "function_call_output" {
                let call_id = item
                    .get("call_id")
                    .and_then(Value::as_str)
                    .unwrap_or("call_0");
                let output = match item.get("output") {
                    Some(Value::String(s)) => s.clone(),
                    Some(other) => other.to_string(),
                    None => String::new(),
                };
                messages.push(serde_json::json!({
                    "role": "tool",
                    "tool_call_id": call_id,
                    "content": output,
                }));
            } else if kind == "message"
                || item.get("role").and_then(Value::as_str) == Some("assistant")
            {
                let text = item
                    .get("content")
                    .map(extract_message_text)
                    .unwrap_or_default();
                let mut msg_map = serde_json::Map::new();
                msg_map.insert("role".into(), Value::String("assistant".into()));
                msg_map.insert(
                    "content".into(),
                    if text.is_empty() {
                        Value::Null
                    } else {
                        Value::String(text)
                    },
                );
                if let Some(item_obj) = item.as_object() {
                    for k in ["reasoning_content", "reasoning_details", "extra_content"] {
                        if let Some(v) = item_obj.get(k) {
                            if !v.is_null() {
                                msg_map.insert(k.into(), v.clone());
                            }
                        }
                    }
                }
                messages.push(Value::Object(msg_map));
            } else if let Some(role) = item.get("role").and_then(Value::as_str) {
                let chat_role = if role == "developer" { "user" } else { role };
                let content = item
                    .get("content")
                    .cloned()
                    .unwrap_or(Value::String(String::new()));
                messages.push(serde_json::json!({
                    "role": chat_role,
                    "content": content,
                }));
            }
        }

        let chat_tools: Vec<Value> = tools
            .iter()
            .map(|t| {
                if t.get("function").is_some() {
                    t.clone()
                } else {
                    serde_json::json!({
                        "type": "function",
                        "function": {
                            "name": t.get("name").cloned().unwrap_or(Value::Null),
                            "description": t.get("description").cloned().unwrap_or(Value::Null),
                            "parameters": t.get("parameters").cloned().unwrap_or(serde_json::json!({})),
                        }
                    })
                }
            })
            .collect();

        let mut req = serde_json::json!({
            "model": model,
            "messages": messages,
            "stream": false,
        });
        if !chat_tools.is_empty() {
            req["tools"] = Value::Array(chat_tools);
        }
        req
    }

    pub async fn send_responses_sse(
        base_url: &str,
        token: &str,
        body: &Value,
    ) -> Result<NormalizedResponse> {
        let url = format!("{}/responses", base_url.trim_end_matches('/'));
        let auth = format!("Bearer {token}");
        let mut headers: Vec<(&str, &str)> = vec![("Content-Type", "application/json")];
        if !token.is_empty() {
            headers.push(("Authorization", &auth));
        }
        let (status, raw) =
            http_request_no_redirect("POST", &url, &headers, &body.to_string()).await?;
        if status >= 400 {
            return Err(AdapterError::Io(format!("HTTP {status}: {raw}")));
        }

        for line in raw.lines() {
            if let Some(data) = line.strip_prefix("data: ") {
                if let Ok(evt) = serde_json::from_str::<Value>(data) {
                    if evt.get("type").and_then(Value::as_str) == Some("response.completed") {
                        let resp = &evt["response"];
                        let usage = &resp["usage"];
                        return Ok(NormalizedResponse {
                            status: resp["status"].as_str().unwrap_or("completed").to_string(),
                            model: resp["model"].as_str().unwrap_or("").to_string(),
                            output: resp["output"].clone(),
                            usage: NormalizedUsage {
                                input_tokens: usage["input_tokens"].as_u64().unwrap_or(0),
                                cached_tokens: usage["input_tokens_details"]["cached_tokens"]
                                    .as_u64()
                                    .unwrap_or(0),
                                cache_write_tokens: 0,
                                output_tokens: usage["output_tokens"].as_u64().unwrap_or(0),
                                reasoning_tokens: usage["output_tokens_details"]
                                    ["reasoning_tokens"]
                                    .as_u64()
                                    .unwrap_or(0),
                                reported_cost_micros: parse_reported_cost_micros(usage),
                            },
                        });
                    }
                }
            }
        }
        Err(AdapterError::StreamStalled)
    }

    pub async fn send_anthropic(
        base_url: &str,
        api_key: &str,
        body: &Value,
    ) -> Result<NormalizedResponse> {
        let url = format!("{}/v1/messages", base_url.trim_end_matches('/'));
        let (status, raw) = http_request_no_redirect(
            "POST",
            &url,
            &[("Content-Type", "application/json"), ("x-api-key", api_key)],
            &body.to_string(),
        )
        .await?;
        if status >= 400 {
            return Err(AdapterError::Io(format!("HTTP {status}: {raw}")));
        }
        let v: Value = serde_json::from_str(&raw).map_err(|e| AdapterError::Io(e.to_string()))?;
        let u = &v["usage"];
        let base_in = u["input_tokens"].as_u64().unwrap_or(0);
        let cache_read = u["cache_read_input_tokens"].as_u64().unwrap_or(0);
        let cache_create = u["cache_creation_input_tokens"].as_u64().unwrap_or(0);
        Ok(NormalizedResponse {
            status: "completed".into(),
            model: v["model"].as_str().unwrap_or("").to_string(),
            output: v["content"].clone(),
            usage: NormalizedUsage {
                input_tokens: base_in + cache_read + cache_create,
                cached_tokens: cache_read,
                cache_write_tokens: cache_create,
                output_tokens: u["output_tokens"].as_u64().unwrap_or(0),
                reasoning_tokens: 0,
                reported_cost_micros: parse_reported_cost_micros(u),
            },
        })
    }

    pub async fn send_chat(
        base_url: &str,
        token: &str,
        body: &Value,
    ) -> Result<NormalizedResponse> {
        let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
        let auth = format!("Bearer {token}");
        let mut headers: Vec<(&str, &str)> = vec![("Content-Type", "application/json")];
        if !token.is_empty() {
            headers.push(("Authorization", &auth));
        }
        let (status, raw) =
            http_request_no_redirect("POST", &url, &headers, &body.to_string()).await?;
        if status >= 400 {
            return Err(AdapterError::Io(format!("HTTP {status}: {raw}")));
        }
        let v: Value = serde_json::from_str(&raw).map_err(|e| AdapterError::Io(e.to_string()))?;
        let u = &v["usage"];
        let msg = &v["choices"][0]["message"];

        let mut normalized_output: Vec<Value> = Vec::new();
        let content_str = msg.get("content").and_then(Value::as_str).unwrap_or("");
        let has_msg_extras = msg.as_object().is_some_and(|obj| {
            ["reasoning_content", "reasoning_details", "extra_content"]
                .iter()
                .any(|k| obj.get(*k).is_some_and(|v| !v.is_null()))
        });
        if !content_str.is_empty() || has_msg_extras {
            let mut msg_item = serde_json::Map::new();
            msg_item.insert("type".into(), Value::String("message".into()));
            msg_item.insert("role".into(), Value::String("assistant".into()));
            let parts = if content_str.is_empty() {
                Vec::new()
            } else {
                vec![serde_json::json!({"type": "output_text", "text": content_str})]
            };
            msg_item.insert("content".into(), Value::Array(parts));
            if let Some(obj) = msg.as_object() {
                for k in ["reasoning_content", "reasoning_details", "extra_content"] {
                    if let Some(v) = obj.get(k) {
                        if !v.is_null() {
                            msg_item.insert(k.into(), v.clone());
                        }
                    }
                }
            }
            normalized_output.push(Value::Object(msg_item));
        }
        if let Some(tool_calls) = msg.get("tool_calls").and_then(Value::as_array) {
            for (idx, tc) in tool_calls.iter().enumerate() {
                let call_id = tc
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("call_{idx}"));
                let func = &tc["function"];
                let name = func.get("name").and_then(Value::as_str).unwrap_or("");
                let arguments = match func.get("arguments") {
                    Some(Value::String(s)) => s.clone(),
                    Some(other) => other.to_string(),
                    None => "{}".to_string(),
                };
                let mut fc = serde_json::Map::new();
                fc.insert("type".into(), Value::String("function_call".into()));
                fc.insert("call_id".into(), Value::String(call_id));
                fc.insert("name".into(), Value::String(name.to_string()));
                fc.insert("arguments".into(), Value::String(arguments));
                // Keep vendor tool-call fields (e.g. Gemini `extra_content.google.thought_signature`).
                if let Some(tc_obj) = tc.as_object() {
                    for (k, v) in tc_obj {
                        if !matches!(k.as_str(), "index" | "id" | "type" | "function")
                            && !v.is_null()
                        {
                            fc.insert(k.clone(), v.clone());
                        }
                    }
                }
                normalized_output.push(Value::Object(fc));
            }
        }

        let reasoning_tokens = u["reasoning_tokens"]
            .as_u64()
            .or_else(|| u["completion_tokens_details"]["reasoning_tokens"].as_u64())
            .unwrap_or(0);

        Ok(NormalizedResponse {
            status: "completed".into(),
            model: v["model"].as_str().unwrap_or("").to_string(),
            output: Value::Array(normalized_output),
            usage: NormalizedUsage {
                input_tokens: u["prompt_tokens"].as_u64().unwrap_or(0),
                cached_tokens: u["prompt_tokens_details"]["cached_tokens"]
                    .as_u64()
                    .unwrap_or(0),
                cache_write_tokens: 0,
                output_tokens: u["completion_tokens"].as_u64().unwrap_or(0),
                reasoning_tokens,
                reported_cost_micros: parse_reported_cost_micros(u),
            },
        })
    }

    pub fn gateway_route(model: &str) -> &'static str {
        if model.starts_with("claude-") {
            "anthropic"
        } else if model.starts_with("gemini-") {
            "openai-chat"
        } else {
            "openai-responses"
        }
    }

    pub fn pin_account(model: &str, accounts: &BTreeMap<String, String>) -> String {
        for (prefix, acct) in accounts {
            if let Some(rest) = model.strip_prefix(prefix.as_str()) {
                let p = prefix.trim_end_matches('-');
                return format!("{p}/{rest}@{acct}");
            }
        }
        model.to_string()
    }

    pub fn remap_anthropic_tool_id(raw: &str) -> String {
        let mut clean: String = raw
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .take(64)
            .collect();
        if clean.is_empty() {
            let h = freehand_core::sha256_hex(raw.as_bytes());
            clean = format!("toolu_{}", &h[..16]);
        }
        clean
    }

    pub fn remap_mistral_tool_id(raw: &str) -> String {
        let h = freehand_core::sha256_hex(raw.as_bytes());
        h[..9].to_string()
    }

    pub fn should_retry_status(status: u16, is_ssl_cert_error: bool) -> bool {
        if is_ssl_cert_error {
            return false;
        }
        matches!(status, 408 | 409 | 429 | 500..=599)
    }
}

pub mod wsclient {
    use super::*;

    pub fn mask_payload(payload: &[u8], mask: [u8; 4]) -> Vec<u8> {
        payload
            .iter()
            .enumerate()
            .map(|(i, &b)| b ^ mask[i % 4])
            .collect()
    }

    pub async fn send_ws_or_fallback(
        ws_url: &str,
        http_url: &str,
        body: &Value,
    ) -> Result<(&'static str, Value)> {
        let ws_res = http_request_no_redirect(
            "GET",
            ws_url,
            &[
                ("Upgrade", "websocket"),
                ("Connection", "Upgrade"),
                ("Sec-WebSocket-Key", "dGhlIHNhbXBsZSBub25jZQ=="),
                ("Sec-WebSocket-Version", "13"),
            ],
            "",
        )
        .await;
        if let Ok((101, _)) = ws_res {
            return Ok(("ws", Value::Null));
        }
        let (_status, raw) = http_request_no_redirect(
            "POST",
            http_url,
            &[("Content-Type", "application/json")],
            &body.to_string(),
        )
        .await?;
        let parsed = serde_json::from_str(&raw).unwrap_or(Value::Null);
        Ok(("http", parsed))
    }
}

pub mod copilot {
    use super::*;

    pub fn scrub_bridge_env(env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        env.iter()
            .filter(|(k, _)| {
                !k.starts_with("COPILOT_PROVIDER")
                    && k.as_str() != "GITHUB_COPILOT_API_TOKEN"
                    && k.as_str() != "COPILOT_API_URL"
            })
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }
}

pub mod mcp {
    use super::*;

    pub fn socket_path(home: &Path, temp_dir: &Path, uid: u32, name: &str, sig: &str) -> PathBuf {
        let sanitized: String = name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .take(20)
            .collect();
        let short_sig: String = sig.chars().take(12).collect();
        let primary = home
            .join("mcp")
            .join(format!("{sanitized}-{short_sig}.sock"));
        if primary.to_string_lossy().len() <= 96 {
            primary
        } else {
            temp_dir.join(format!("fh-mcp-{uid}-{short_sig}.sock"))
        }
    }

    pub async fn http_list_tools(url: &str) -> Result<Vec<Value>> {
        let payload = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/list",
            "params": {}
        });
        let (_status, raw) = http_request_no_redirect(
            "POST",
            url,
            &[
                ("Content-Type", "application/json"),
                ("Accept", "application/json, text/event-stream"),
            ],
            &payload.to_string(),
        )
        .await?;
        let v: Value = serde_json::from_str(&raw).map_err(|e| AdapterError::Mcp(e.to_string()))?;
        Ok(v["result"]["tools"].as_array().cloned().unwrap_or_default())
    }
}

pub mod workbench {
    use super::*;

    pub fn read_git_args() -> Vec<String> {
        vec![
            "--no-optional-locks".into(),
            "-c".into(),
            "core.hooksPath=/dev/null".into(),
            "-c".into(),
            "log.showSignature=false".into(),
        ]
    }

    pub fn check_csv_limits(bytes: usize, rows: usize, cols: usize) -> Result<()> {
        if bytes > 2_097_152 {
            return Err(AdapterError::Workbench(413, "csv exceeds 2MB".into()));
        }
        if rows > 1_000 || cols > 100 {
            return Err(AdapterError::Workbench(
                413,
                "csv dimensions exceeded".into(),
            ));
        }
        Ok(())
    }
}

pub mod gitflow {
    use super::*;

    pub fn verify_push_expect(actual: &str, expected: &str) -> Result<()> {
        if actual != expected {
            return Err(AdapterError::Workbench(
                409,
                format!("push target drifted: expected {expected}, got {actual}"),
            ));
        }
        Ok(())
    }

    fn percent_encode_segment(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        for b in s.bytes() {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                out.push(b as char);
            } else {
                out.push_str(&format!("%{b:02X}"));
            }
        }
        out
    }

    pub fn compare_url(web_url: &str, base: &str, head: &str) -> String {
        format!(
            "{}/compare/{}...{}?expand=1",
            web_url.trim_end_matches('/'),
            percent_encode_segment(base),
            percent_encode_segment(head)
        )
    }
}

pub mod terminals {
    use super::*;
    pub const MAX_TERMINALS: usize = 12;
    pub const MAX_WRITE_BYTES: usize = 65_536;

    pub fn clamp_resize(rows: u16, cols: u16) -> (u16, u16) {
        (rows.clamp(2, 200), cols.clamp(10, 500))
    }

    pub fn validate_write(bytes: &[u8]) -> Result<()> {
        if bytes.len() > MAX_WRITE_BYTES {
            return Err(AdapterError::Terminal("write exceeds 64KB cap".into()));
        }
        Ok(())
    }
}

pub mod html_preview {
    use super::*;

    const ASSET_MAX: u64 = 30_000_000;

    pub fn validate_preview_request(
        expected_host: &str,
        actual_host: &str,
        rel_path: &str,
        size_bytes: u64,
    ) -> Result<String> {
        if actual_host != expected_host {
            return Err(AdapterError::Workbench(403, "host mismatch".into()));
        }
        if rel_path.contains('\\')
            || rel_path.bytes().any(|b| b < 0x20 || b == 0x7f)
            || rel_path
                .split('/')
                .any(|seg| seg.is_empty() || seg.starts_with('.') || seg == "..")
        {
            return Err(AdapterError::Workbench(403, "forbidden path".into()));
        }
        if size_bytes > ASSET_MAX {
            return Err(AdapterError::Workbench(413, "asset too large".into()));
        }
        Ok(format!(
            "sandbox allow-scripts; default-src 'none'; script-src 'unsafe-inline' http://{expected_host}; style-src 'unsafe-inline' http://{expected_host}; base-uri 'none'; form-action 'none'; object-src 'none'"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_openrouter_and_proxy_reported_cost_micros() {
        let u1 = serde_json::json!({"prompt_tokens": 100, "completion_tokens": 50, "cost": 0.001234});
        assert_eq!(parse_reported_cost_micros(&u1), Some(1234));

        let u2 = serde_json::json!({"total_cost": 0.0215});
        assert_eq!(parse_reported_cost_micros(&u2), Some(21500));

        let u3 = serde_json::json!({"prompt_tokens": 100});
        assert_eq!(parse_reported_cost_micros(&u3), None);

        let u4 = serde_json::json!({"cost": -0.5});
        assert_eq!(parse_reported_cost_micros(&u4), None);
    }
}

