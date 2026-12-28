use crate::agent::LlmClient;
use crate::model::KanbanConfig;
use crate::research::IngestedDocument;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::process::Command;
use std::sync::Arc;
use std::time::Instant;

/// Configuration parameters matching Agentic SAG2 SDD Section 3.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sag2Config {
    pub max_passage_chars: usize,
    pub title_weight: f64,
    pub heading_weight: f64,
    pub body_weight: f64,
    pub max_query_tokens: usize,
    pub initial_pool_size: usize,
    pub protected_top_k: usize,
    pub seed_passages_per_round: usize,
    pub max_bridge_terms: usize,
    pub default_expansion_rounds: usize,
    pub max_tool_calls: usize,
    pub top_k_per_call: usize,
    pub final_top_n: usize,
    pub max_jev_candidates: usize,
}

impl Default for Sag2Config {
    fn default() -> Self {
        Self {
            max_passage_chars: 2200,
            title_weight: 2.0,
            heading_weight: 2.0,
            body_weight: 1.0,
            max_query_tokens: 80,
            initial_pool_size: 100,
            protected_top_k: 5,
            seed_passages_per_round: 10,
            max_bridge_terms: 20,
            default_expansion_rounds: 1,
            max_tool_calls: 3,
            top_k_per_call: 20,
            final_top_n: 10,
            max_jev_candidates: 20,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PassageRecord {
    pub passage_id: String,
    pub document_id: String,
    pub rel_path: String,
    pub title: String,
    pub heading: String,
    pub body: String,
    #[serde(default)]
    pub score: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfirmedRelation {
    pub relation: String,
    pub passage_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngestStats {
    pub docs_indexed: usize,
    pub passages_indexed: usize,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SearchTelemetry {
    pub bm25_ms: u64,
    pub expansion_ms: u64,
    pub jev_ms: u64,
    pub jev_degraded: bool,
    pub bridge_terms_used: Vec<String>,
    pub pool_size: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sag2SearchOutput {
    pub query_executed: String,
    pub results: Vec<PassageRecord>,
    pub telemetry: SearchTelemetry,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgenticSag2Output {
    pub question: String,
    pub intent_summary: String,
    pub confirmed_relations: Vec<ConfirmedRelation>,
    pub unresolved_relations: Vec<String>,
    pub reasoning: String,
    pub tool_calls_used: usize,
    pub budget_exhausted: bool,
    pub hallucinated_ids_dropped: usize,
    pub jev_degraded_count: usize,
    pub bm25_ms: u64,
    pub expansion_ms: u64,
    pub jev_ms: u64,
    pub search_trace: Vec<String>,
    pub verified_passages: Vec<PassageRecord>,
}

/// Future returned by a [`DecisionScorer`].
pub type DecisionScoresFuture<'a> =
    Pin<Box<dyn Future<Output = Result<HashMap<String, f64>, String>> + Send + 'a>>;

/// Decision Model (Jev) scoring abstraction (Spec §5.2).
pub trait DecisionScorer: Send + Sync {
    fn score_passages<'a>(
        &'a self,
        query: &'a str,
        shared_context: &'a str,
        candidates: &'a [PassageRecord],
    ) -> DecisionScoresFuture<'a>;
}

/// Uses the board's configured primary LLM via `LlmClient` as the SAG2 Decision Model.
pub struct SystemLlmDecisionScorer {
    llm: Arc<dyn LlmClient>,
    cfg: KanbanConfig,
    token: String,
}

impl SystemLlmDecisionScorer {
    pub fn new(llm: Arc<dyn LlmClient>, cfg: KanbanConfig, token: String) -> Self {
        Self { llm, cfg, token }
    }
}

impl DecisionScorer for SystemLlmDecisionScorer {
    fn score_passages<'a>(
        &'a self,
        query: &'a str,
        shared_context: &'a str,
        candidates: &'a [PassageRecord],
    ) -> Pin<Box<dyn Future<Output = Result<HashMap<String, f64>, String>> + Send + 'a>> {
        Box::pin(async move {
            if candidates.is_empty() {
                return Ok(HashMap::new());
            }
            let prompt = build_jev_scoring_prompt(query, shared_context, candidates);
            let instructions = "You are Jev, a strict retrieval decision model. Score each candidate passage from 0.0 to 1.0 on whether it contains a necessary fact to answer the query or advance the multi-hop evidence chain. Output STRICT JSON only: {\"scores\": {\"<passage_id>\": <float 0..1>}}.";
            let items = vec![serde_json::json!({
                "type": "message",
                "role": "user",
                "content": prompt,
            })];
            let resp = self
                .llm
                .invoke(&self.cfg, &self.token, instructions, &items, &[])
                .await?;
            let text = extract_text_from_response(&resp);
            parse_jev_scores(&text)
        })
    }
}

/// Uses Google Gemini REST API (via `curl` HTTPS) as the SAG2 Decision Model.
pub struct GeminiDecisionScorer {
    api_key: String,
    model_id: String,
}

impl GeminiDecisionScorer {
    pub fn new(api_key: String, model_id: String) -> Self {
        Self { api_key, model_id }
    }
}

impl DecisionScorer for GeminiDecisionScorer {
    fn score_passages<'a>(
        &'a self,
        query: &'a str,
        shared_context: &'a str,
        candidates: &'a [PassageRecord],
    ) -> Pin<Box<dyn Future<Output = Result<HashMap<String, f64>, String>> + Send + 'a>> {
        Box::pin(async move {
            if candidates.is_empty() {
                return Ok(HashMap::new());
            }
            let prompt = build_jev_scoring_prompt(query, shared_context, candidates);
            let model = self.model_id.trim();
            let model = if model.is_empty() {
                "gemini-2.5-flash"
            } else {
                model
            };
            let url = format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
            );
            let body = serde_json::json!({
                "contents": [{
                    "parts": [{"text": prompt}]
                }],
                "systemInstruction": {
                    "parts": [{"text": "You are Jev, a strict retrieval decision model. Score each candidate passage 0.0 to 1.0 on whether it provides a necessary fact for the query. Return strict JSON: {\"scores\": {\"<passage_id>\": <float>}}."}]
                },
                "generationConfig": {
                    "temperature": 0.0,
                    "responseMimeType": "application/json"
                }
            })
            .to_string();
            let api_key = self.api_key.clone();
            let out = tokio::task::spawn_blocking(move || {
                Command::new("curl")
                    .args([
                        "-sS",
                        "--max-time",
                        "15",
                        "-X",
                        "POST",
                        "-H",
                        "Content-Type: application/json",
                        "-H",
                        &format!("x-goog-api-key: {api_key}"),
                        "-d",
                        &body,
                        &url,
                    ])
                    .output()
            })
            .await
            .map_err(|e| format!("gemini scorer task error: {e}"))?
            .map_err(|e| format!("curl failed: {e}"))?;
            if !out.status.success() {
                return Err(format!(
                    "Gemini decision API failed: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ));
            }
            let raw = String::from_utf8_lossy(&out.stdout);
            let v: Value = serde_json::from_str(&raw)
                .map_err(|e| format!("Gemini response JSON error: {e}"))?;
            if let Some(err) = v.get("error").and_then(|e| e.get("message")).and_then(Value::as_str) {
                return Err(format!("Gemini API error: {err}"));
            }
            let text = v["candidates"][0]["content"]["parts"][0]["text"]
                .as_str()
                .ok_or_else(|| "Gemini response missing text part".to_string())?;
            parse_jev_scores(text)
        })
    }
}

fn build_jev_scoring_prompt(
    query: &str,
    shared_context: &str,
    candidates: &[PassageRecord],
) -> String {
    let mut s = format!("Query: {query}\n");
    if !shared_context.trim().is_empty() {
        s.push_str(&format!("\nCurrent Top Evidence Context:\n{shared_context}\n"));
    }
    s.push_str("\nCandidate Passages (score 0.0 to 1.0):\n");
    for p in candidates.iter().take(20) {
        let preview = truncate_chars(&p.body.replace('\n', " "), 240);
        s.push_str(&format!(
            "- {} | {} | {}: {}\n",
            p.passage_id, p.rel_path, p.heading, preview
        ));
    }
    s.push_str("\nReturn STRICT JSON only: {\"scores\": {\"<passage_id>\": 0.0}}");
    s
}

pub fn parse_jev_scores(raw: &str) -> Result<HashMap<String, f64>, String> {
    let cleaned = strip_json_fence(raw);
    let v: Value = serde_json::from_str(cleaned)
        .or_else(|_| {
            let start = cleaned.find('{').ok_or_else(|| "no JSON object".to_string())?;
            let end = cleaned.rfind('}').ok_or_else(|| "no JSON end".to_string())?;
            serde_json::from_str(&cleaned[start..=end]).map_err(|e| e.to_string())
        })
        .map_err(|e| format!("failed to parse Jev scores JSON: {e}"))?;
    let obj = v
        .get("scores")
        .and_then(Value::as_object)
        .or_else(|| v.as_object())
        .ok_or_else(|| "missing scores object".to_string())?;
    let mut out = HashMap::new();
    for (k, val) in obj {
        if let Some(f) = val.as_f64() {
            if f.is_finite() {
                out.insert(k.clone(), f.clamp(0.0, 1.0));
            }
        }
    }
    if out.is_empty() {
        return Err("Jev returned empty score map".to_string());
    }
    Ok(out)
}

/// SQLite FTS5 store backing Core SAG2 (Spec §5.1 & §5.2).
pub struct Sag2Store {
    conn: std::sync::Mutex<Connection>,
    cfg: Sag2Config,
}

impl Sag2Store {
    pub fn open(db_path: &Path, cfg: Sag2Config) -> Result<Self, String> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create sag2 dir: {e}"))?;
        }
        let conn = Connection::open(db_path).map_err(|e| format!("sqlite open error: {e}"))?;
        Self::init_schema(&conn)?;
        Ok(Self {
            conn: std::sync::Mutex::new(conn),
            cfg,
        })
    }

    pub fn open_in_memory(cfg: Sag2Config) -> Result<Self, String> {
        let conn = Connection::open_in_memory().map_err(|e| format!("sqlite mem error: {e}"))?;
        Self::init_schema(&conn)?;
        Ok(Self {
            conn: std::sync::Mutex::new(conn),
            cfg,
        })
    }

    fn init_schema(conn: &Connection) -> Result<(), String> {
        conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            CREATE TABLE IF NOT EXISTS documents (
                document_id TEXT PRIMARY KEY,
                rel_path TEXT NOT NULL,
                title TEXT NOT NULL,
                source_format TEXT NOT NULL,
                converted_to_md INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS passages (
                passage_id TEXT PRIMARY KEY,
                document_id TEXT NOT NULL,
                rel_path TEXT NOT NULL,
                title TEXT NOT NULL,
                heading TEXT NOT NULL,
                body TEXT NOT NULL
            );
            CREATE VIRTUAL TABLE IF NOT EXISTS passages_fts USING fts5(
                passage_id UNINDEXED,
                title,
                heading,
                body,
                tokenize='unicode61'
            );
            CREATE TABLE IF NOT EXISTS term_df (
                term TEXT PRIMARY KEY,
                doc_freq INTEGER NOT NULL
            );
            "#,
        )
        .map_err(|e| format!("sag2 schema error: {e}"))
    }

    pub fn config(&self) -> &Sag2Config {
        &self.cfg
    }

    /// Rebuilds the SAG2 index cleanly from the ingested golden-source documents.
    pub fn ingest_documents(&mut self, docs: &[IngestedDocument]) -> Result<IngestStats, String> {
        let t0 = Instant::now();
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "sag2 mutex poisoned".to_string())?;
        let tx = conn
            .transaction()
            .map_err(|e| format!("sag2 tx error: {e}"))?;
        tx.execute_batch(
            "DELETE FROM documents; DELETE FROM passages; DELETE FROM passages_fts; DELETE FROM term_df;",
        )
        .map_err(|e| format!("sag2 clear error: {e}"))?;

        let mut term_df_map: HashMap<String, usize> = HashMap::new();
        let mut total_passages = 0usize;

        for doc in docs {
            tx.execute(
                "INSERT INTO documents (document_id, rel_path, title, source_format, converted_to_md) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    doc.document_id,
                    doc.rel_path,
                    doc.title,
                    doc.source_format,
                    i32::from(doc.converted_to_md)
                ],
            )
            .map_err(|e| format!("sag2 doc insert error: {e}"))?;

            let chunks = chunk_markdown_into_passages(
                &doc.document_id,
                &doc.rel_path,
                &doc.title,
                &doc.markdown_content,
                self.cfg.max_passage_chars,
            );
            for p in chunks {
                let unique_terms: BTreeSet<String> = tokenize_terms(&format!(
                    "{} {} {}",
                    p.title, p.heading, p.body
                ))
                .into_iter()
                .collect();
                for t in unique_terms {
                    *term_df_map.entry(t).or_insert(0) += 1;
                }
                tx.execute(
                    "INSERT INTO passages (passage_id, document_id, rel_path, title, heading, body) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![p.passage_id, p.document_id, p.rel_path, p.title, p.heading, p.body],
                )
                .map_err(|e| format!("sag2 passage insert error: {e}"))?;
                tx.execute(
                    "INSERT INTO passages_fts (passage_id, title, heading, body) VALUES (?1, ?2, ?3, ?4)",
                    params![p.passage_id, p.title, p.heading, p.body],
                )
                .map_err(|e| format!("sag2 fts insert error: {e}"))?;
                total_passages += 1;
            }
        }

        for (term, df) in term_df_map {
            tx.execute(
                "INSERT INTO term_df (term, doc_freq) VALUES (?1, ?2)",
                params![term, df as i64],
            )
            .map_err(|e| format!("sag2 term_df insert error: {e}"))?;
        }

        tx.commit().map_err(|e| format!("sag2 commit error: {e}"))?;
        Ok(IngestStats {
            docs_indexed: docs.len(),
            passages_indexed: total_passages,
            duration_ms: t0.elapsed().as_millis() as u64,
        })
    }

    pub fn passage_count(&self) -> usize {
        let Ok(conn) = self.conn.lock() else {
            return 0;
        };
        conn.query_row("SELECT COUNT(*) FROM passages", [], |row| row.get::<_, i64>(0))
            .unwrap_or(0) as usize
    }

    pub fn list_document_catalog(&self) -> Vec<(String, String, String)> {
        let Ok(conn) = self.conn.lock() else {
            return Vec::new();
        };
        let Ok(mut stmt) = conn
            .prepare("SELECT rel_path, title, source_format FROM documents ORDER BY rel_path")
        else {
            return Vec::new();
        };
        let Ok(rows) = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        }) else {
            return Vec::new();
        };
        rows.filter_map(|r| r.ok()).collect()
    }

    pub fn fetch_bm25_pool(&self, raw_query: &str, limit: usize) -> Vec<PassageRecord> {
        let Some(match_expr) = sanitize_fts5_query(raw_query, self.cfg.max_query_tokens) else {
            return Vec::new();
        };
        let sql = r#"
            SELECT p.passage_id, p.document_id, p.rel_path, p.title, p.heading, p.body,
                   bm25(passages_fts, 0.0, ?2, ?3, ?4) AS rank
            FROM passages_fts
            JOIN passages p ON p.passage_id = passages_fts.passage_id
            WHERE passages_fts MATCH ?1
            ORDER BY rank ASC
            LIMIT ?5
        "#;
        let Ok(conn) = self.conn.lock() else {
            return Vec::new();
        };
        let Ok(mut stmt) = conn.prepare(sql) else {
            return Vec::new();
        };
        let Ok(rows) = stmt.query_map(
            params![
                match_expr,
                self.cfg.title_weight,
                self.cfg.heading_weight,
                self.cfg.body_weight,
                limit as i64
            ],
            |row| {
                let raw_rank: f64 = row.get(6)?;
                // SQLite FTS5 bm25() returns more negative values for better matches.
                let positive = (-raw_rank).max(0.0);
                Ok(PassageRecord {
                    passage_id: row.get(0)?,
                    document_id: row.get(1)?,
                    rel_path: row.get(2)?,
                    title: row.get(3)?,
                    heading: row.get(4)?,
                    body: row.get(5)?,
                    score: positive,
                })
            },
        ) else {
            return Vec::new();
        };
        let mut results: Vec<PassageRecord> = rows.filter_map(|r| r.ok()).collect();
        normalize_scores(&mut results);
        results
    }

    fn extract_bridge_terms(
        &self,
        seed_passages: &[PassageRecord],
        excluded_terms: &HashSet<String>,
        max_terms: usize,
    ) -> Vec<String> {
        let total_docs = self.passage_count().max(1) as f64;
        let Ok(conn) = self.conn.lock() else {
            return Vec::new();
        };
        let mut candidates: HashMap<String, f64> = HashMap::new();
        for p in seed_passages {
            let unique: HashSet<String> = tokenize_terms(&format!("{} {}", p.heading, p.body))
                .into_iter()
                .collect();
            for term in unique {
                if excluded_terms.contains(&term) || is_stopword(&term) || term.len() < 3 {
                    continue;
                }
                let df: i64 = conn
                    .query_row(
                        "SELECT doc_freq FROM term_df WHERE term = ?1",
                        params![term],
                        |r| r.get(0),
                    )
                    .unwrap_or(1);
                let df_f = (df.max(1)) as f64;
                let idf = ((total_docs + 1.0) / df_f).ln().max(0.0);
                // Prefer rare-but-meaningful bridge terms (avoid ultra-common tokens).
                let entry = candidates.entry(term).or_insert(0.0);
                *entry += idf;
            }
        }
        let mut ranked: Vec<(String, f64)> = candidates.into_iter().collect();
        ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.0.cmp(&b.0)));
        ranked.into_iter().take(max_terms).map(|(t, _)| t).collect()
    }

    /// Executes the Core SAG2 search pipeline (BM25 → Jev → Bridge Expansion → Re-score).
    pub async fn search(
        &self,
        query: &str,
        top_k: usize,
        expansion_rounds: usize,
        scorer: Option<&dyn DecisionScorer>,
    ) -> Sag2SearchOutput {
        let mut telemetry = SearchTelemetry::default();
        let bm25_t0 = Instant::now();
        let mut pool = self.fetch_bm25_pool(query, self.cfg.initial_pool_size);
        telemetry.bm25_ms = bm25_t0.elapsed().as_millis() as u64;

        if pool.is_empty() {
            return Sag2SearchOutput {
                query_executed: query.to_string(),
                results: Vec::new(),
                telemetry,
            };
        }

        let mut protected_ids: HashSet<String> = pool
            .iter()
            .take(self.cfg.protected_top_k)
            .map(|p| p.passage_id.clone())
            .collect();
        let mut seen_ids: HashSet<String> = pool.iter().map(|p| p.passage_id.clone()).collect();
        let query_terms: HashSet<String> = tokenize_terms(query).into_iter().collect();
        let mut expanded_seed_ids: HashSet<String> = HashSet::new();

        // Initial Jev scoring (capped to max_jev_candidates for low latency)
        let mut jev_scored_ids: HashSet<String> = HashSet::new();
        if let Some(dec) = scorer {
            let cap = self.cfg.max_jev_candidates.max(1).min(pool.len());
            let initial_slice = &pool[..cap];
            let jev_t0 = Instant::now();
            match dec.score_passages(query, "", initial_slice).await {
                Ok(scores) => {
                    for p in initial_slice {
                        jev_scored_ids.insert(p.passage_id.clone());
                    }
                    apply_jev_scores(&mut pool, &scores);
                    sort_passages_desc(&mut pool);
                }
                Err(_) => {
                    telemetry.jev_degraded = true;
                }
            }
            telemetry.jev_ms += jev_t0.elapsed().as_millis() as u64;
        }

        // Dynamic bridge-term expansion loop (Spec §5.2 step 3)
        let mut used_bridge_terms = query_terms.clone();
        for _round in 0..expansion_rounds {
            let exp_step_t0 = Instant::now();
            let seeds: Vec<PassageRecord> = pool
                .iter()
                .filter(|p| !expanded_seed_ids.contains(&p.passage_id))
                .take(self.cfg.seed_passages_per_round)
                .cloned()
                .collect();
            if seeds.is_empty() {
                break;
            }
            for s in &seeds {
                expanded_seed_ids.insert(s.passage_id.clone());
            }
            let bridge_terms =
                self.extract_bridge_terms(&seeds, &used_bridge_terms, self.cfg.max_bridge_terms);
            if bridge_terms.is_empty() {
                telemetry.expansion_ms += exp_step_t0.elapsed().as_millis() as u64;
                break;
            }
            let mut newly_added: Vec<PassageRecord> = Vec::new();
            for bt in &bridge_terms {
                used_bridge_terms.insert(bt.clone());
                telemetry.bridge_terms_used.push(bt.clone());
                let new_hits = self.fetch_bm25_pool(bt, 12);
                for hit in new_hits {
                    if seen_ids.insert(hit.passage_id.clone()) {
                        newly_added.push(hit.clone());
                        pool.push(hit);
                    }
                }
            }
            telemetry.expansion_ms += exp_step_t0.elapsed().as_millis() as u64;

            if newly_added.is_empty() {
                continue;
            }
            // Keep pool bounded while NEVER evicting protected top-K hits.
            if pool.len() > self.cfg.initial_pool_size * 2 {
                let mut protected: Vec<PassageRecord> = Vec::new();
                let mut others: Vec<PassageRecord> = Vec::new();
                for p in pool.drain(..) {
                    if protected_ids.contains(&p.passage_id) {
                        protected.push(p);
                    } else {
                        others.push(p);
                    }
                }
                sort_passages_desc(&mut others);
                let keep = (self.cfg.initial_pool_size * 2).saturating_sub(protected.len());
                others.truncate(keep);
                protected.extend(others);
                pool = protected;
            }
            if let Some(dec) = scorer {
                // Score ONLY newly expanded unscored candidates (bounded to max_jev_candidates)
                // instead of re-scoring the entire pool from scratch.
                let mut to_score: Vec<PassageRecord> = newly_added
                    .into_iter()
                    .filter(|p| !jev_scored_ids.contains(&p.passage_id))
                    .collect();
                sort_passages_desc(&mut to_score);
                to_score.truncate(self.cfg.max_jev_candidates.max(1));
                if !to_score.is_empty() {
                    let shared_context = pool
                        .iter()
                        .take(3)
                        .map(|p| format!("[{}] {}", p.passage_id, truncate_chars(&p.body, 200)))
                        .collect::<Vec<_>>()
                        .join("\n");
                    let jev_t0 = Instant::now();
                    match dec.score_passages(query, &shared_context, &to_score).await {
                        Ok(scores) => {
                            for p in &to_score {
                                jev_scored_ids.insert(p.passage_id.clone());
                            }
                            apply_jev_scores(&mut pool, &scores);
                            sort_passages_desc(&mut pool);
                        }
                        Err(_) => {
                            telemetry.jev_degraded = true;
                        }
                    }
                    telemetry.jev_ms += jev_t0.elapsed().as_millis() as u64;
                }
            } else {
                sort_passages_desc(&mut pool);
            }
            // Keep top protected IDs updated only by appending
            for p in pool.iter().take(self.cfg.protected_top_k) {
                protected_ids.insert(p.passage_id.clone());
            }
        }
        telemetry.pool_size = pool.len();

        sort_passages_desc(&mut pool);
        pool.truncate(top_k);
        Sag2SearchOutput {
            query_executed: query.to_string(),
            results: pool,
            telemetry,
        }
    }
}

/// Programmatic post-validation enforcing Spec §6 invariants:
/// 1. Drops hallucinated IDs absent from `seen_passages`.
/// 2. Deduplicates preserving rank order.
/// 3. Reads raw passage text exclusively from `seen_passages`.
/// 4. Falls back to top `final_top_n` highest-scoring `seen_passages` if valid selection is empty.
pub fn validate_and_deduplicate_passages(
    selected_ids: &[String],
    seen_passages: &HashMap<String, PassageRecord>,
    final_top_n: usize,
) -> (Vec<PassageRecord>, usize) {
    let mut dropped = 0usize;
    let mut inserted = HashSet::new();
    let mut verified = Vec::new();

    for id in selected_ids {
        let trimmed = id.trim();
        let Some(record) = seen_passages.get(trimmed) else {
            dropped += 1;
            continue;
        };
        if inserted.insert(trimmed.to_string()) {
            verified.push(record.clone());
            if verified.len() >= final_top_n {
                break;
            }
        }
    }

    if verified.is_empty() && !seen_passages.is_empty() {
        let mut fallback: Vec<PassageRecord> = seen_passages.values().cloned().collect();
        sort_passages_desc(&mut fallback);
        fallback.truncate(final_top_n);
        verified = fallback;
    }

    (verified, dropped)
}

/// Runs the full bounded Agentic SAG2 state machine (Spec §5.3).
pub async fn run_agentic_sag2_query(
    store: &Sag2Store,
    question: &str,
    llm: Arc<dyn LlmClient>,
    cfg: &KanbanConfig,
    token: &str,
    scorer: Option<&dyn DecisionScorer>,
) -> AgenticSag2Output {
    let sag_cfg = store.config().clone();
    let max_calls = sag_cfg.max_tool_calls.max(1);

    let search_tool = serde_json::json!({
        "type": "function",
        "name": "sag2_search",
        "description": "Search the golden-source SAG2 FTS5 index with optional dynamic bridge-term expansion. Turn 1 MUST use the user's question verbatim. Follow-up turns isolate unresolved bridge entities and add synonyms, aliases, acronyms, or alternate spellings.",
        "parameters": {
            "type": "object",
            "properties": {
                "query": {"type": "string"},
                "rewrite_rationale": {"type": "string"},
                "expansion_rounds": {"type": "integer", "minimum": 0, "maximum": 3}
            },
            "required": ["query", "rewrite_rationale"]
        }
    });

    let system_prompt = format!(
        "You are an Agentic SAG2 retrieval orchestrator.\n\
         Rules:\n\
         1. On Turn 1, call `sag2_search` with `query` matching the user's question verbatim to capture lexical anchors.\n\
         2. On follow-up turns (if any relations remain unresolved), rewrite `query` isolating the unresolved bridge entity/attribute and appending synonyms, aliases, acronyms, or alternate spellings.\n\
         3. Never fabricate `passage_id` values — only cite IDs returned verbatim by `sag2_search`.\n\
         4. Budget ceiling: at most {max_calls} `sag2_search` tool call(s).\n\
         5. When finished (or when no tool calls remain), respond with STRICT JSON only:\n\
            {{\"intent_summary\": \"...\", \"confirmed_relations\": [{{\"relation\": \"...\", \"passage_id\": \"P-...\"}}], \"unresolved_relations\": [\"...\"], \"selected_passage_ids\": [\"P-...\"], \"reasoning\": \"...\"}}"
    );

    let mut items: Vec<Value> = vec![serde_json::json!({
        "type": "message",
        "role": "user",
        "content": format!("Question: {question}"),
    })];
    let mut seen_passages: HashMap<String, PassageRecord> = HashMap::new();
    let mut tool_calls_used = 0usize;
    let mut malformed_retries = 0usize;
    let mut budget_exhausted = false;
    let mut bm25_ms = 0u64;
    let mut expansion_ms = 0u64;
    let mut jev_ms = 0u64;
    let mut jev_degraded_count = 0usize;
    let mut search_trace = Vec::new();
    let mut final_text = String::new();

    // PLANNING / EXECUTING_SEARCH / EVALUATING loop
    loop {
        if tool_calls_used >= max_calls {
            budget_exhausted = true;
            // FORCING_STOP: disable tools and request final structured JSON payload
            items.push(serde_json::json!({
                "type": "message",
                "role": "user",
                "content": "Tool-call budget exhausted (0 calls remaining). Stop searching and output the final STRICT JSON payload selecting the best passage_ids from the tool results you already saw.",
            }));
            if let Ok(resp) = llm.invoke(cfg, token, &system_prompt, &items, &[]).await {
                final_text = extract_text_from_response(&resp);
            }
            break;
        }

        let resp = match llm
            .invoke(cfg, token, &system_prompt, &items, std::slice::from_ref(&search_tool))
            .await
        {
            Ok(r) => r,
            Err(err) => {
                search_trace.push(format!("LLM error: {err}"));
                break;
            }
        };

        let (text, calls) = extract_reply_and_tool_calls(&resp);
        if calls.is_empty() {
            // Check if the LLM emitted final JSON payload directly
            final_text = text;
            break;
        }

        // Preserve assistant function calls in transcript
        if let Some(arr) = resp.output.as_array() {
            for item in arr {
                items.push(item.clone());
            }
        }

        let mut force_stop = false;
        for (call_id, name, raw_args) in calls {
            if tool_calls_used >= max_calls {
                budget_exhausted = true;
                force_stop = true;
                break;
            }
            if name != "sag2_search" {
                items.push(serde_json::json!({
                    "type": "function_call_output",
                    "call_id": call_id,
                    "output": serde_json::json!({"error": format!("unknown tool: {name}")}).to_string(),
                }));
                continue;
            }
            let parsed: Result<Value, _> = serde_json::from_str(&raw_args);
            let Ok(args_val) = parsed else {
                if malformed_retries == 0 {
                    malformed_retries += 1;
                    items.push(serde_json::json!({
                        "type": "function_call_output",
                        "call_id": call_id,
                        "output": serde_json::json!({"error": "invalid JSON arguments for sag2_search; provide {query, rewrite_rationale}"}).to_string(),
                    }));
                    continue;
                } else {
                    force_stop = true;
                    break;
                }
            };
            let query_str = args_val
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let rationale = args_val
                .get("rewrite_rationale")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let expansion_rounds = args_val
                .get("expansion_rounds")
                .and_then(Value::as_u64)
                .map(|n| n as usize)
                .unwrap_or(sag_cfg.default_expansion_rounds)
                .min(3);
            if query_str.is_empty() {
                if malformed_retries == 0 {
                    malformed_retries += 1;
                    items.push(serde_json::json!({
                        "type": "function_call_output",
                        "call_id": call_id,
                        "output": serde_json::json!({"error": "sag2_search requires non-empty `query`"}).to_string(),
                    }));
                    continue;
                } else {
                    force_stop = true;
                    break;
                }
            }

            let out = store
                .search(&query_str, sag_cfg.top_k_per_call, expansion_rounds, scorer)
                .await;
            tool_calls_used += 1;
            bm25_ms += out.telemetry.bm25_ms;
            expansion_ms += out.telemetry.expansion_ms;
            jev_ms += out.telemetry.jev_ms;
            if out.telemetry.jev_degraded {
                jev_degraded_count += 1;
            }
            for rec in &out.results {
                let entry = seen_passages
                    .entry(rec.passage_id.clone())
                    .or_insert_with(|| rec.clone());
                if rec.score > entry.score {
                    entry.score = rec.score;
                }
            }
            let remaining = max_calls.saturating_sub(tool_calls_used);
            let ids_preview = out
                .results
                .iter()
                .take(8)
                .map(|r| r.passage_id.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let bridge_note = if out.telemetry.bridge_terms_used.is_empty() {
                String::new()
            } else {
                format!(
                    " | bridge: {}",
                    out.telemetry
                        .bridge_terms_used
                        .iter()
                        .take(6)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            };
            search_trace.push(format!(
                "Turn {}: `{}` ({} hits: [{}]){} | rationale: {}{}",
                tool_calls_used,
                query_str,
                out.results.len(),
                ids_preview,
                bridge_note,
                if rationale.is_empty() { "verbatim" } else { &rationale },
                if out.telemetry.jev_degraded { " [Jev degraded→BM25]" } else { "" }
            ));

            let tool_payload = serde_json::json!({
                "query_executed": out.query_executed,
                "calls_remaining": remaining,
                "results": out.results.iter().map(|r| serde_json::json!({
                    "passage_id": r.passage_id,
                    "title": r.title,
                    "heading": r.heading,
                    "rel_path": r.rel_path,
                    "score": (r.score * 1000.0).round() / 1000.0,
                    "text": r.body,
                })).collect::<Vec<_>>(),
            });
            items.push(serde_json::json!({
                "type": "function_call_output",
                "call_id": call_id,
                "output": tool_payload.to_string(),
            }));
        }

        if force_stop {
            items.push(serde_json::json!({
                "type": "message",
                "role": "user",
                "content": "Stop searching now and output the final STRICT JSON payload selecting passage_ids from the tool outputs above.",
            }));
            if let Ok(resp) = llm.invoke(cfg, token, &system_prompt, &items, &[]).await {
                final_text = extract_text_from_response(&resp);
            }
            break;
        }
    }

    // VALIDATING phase (Spec §6 programmatic invariants)
    let (intent_summary, confirmed_relations, unresolved_relations, selected_ids, reasoning) =
        parse_agent_final_payload(&final_text);
    let (verified_passages, hallucinated_ids_dropped) =
        validate_and_deduplicate_passages(&selected_ids, &seen_passages, sag_cfg.final_top_n);
    let valid_confirmed: Vec<ConfirmedRelation> = confirmed_relations
        .into_iter()
        .filter(|r| seen_passages.contains_key(r.passage_id.trim()))
        .collect();

    AgenticSag2Output {
        question: question.to_string(),
        intent_summary,
        confirmed_relations: valid_confirmed,
        unresolved_relations,
        reasoning,
        tool_calls_used,
        budget_exhausted,
        hallucinated_ids_dropped,
        jev_degraded_count,
        bm25_ms,
        expansion_ms,
        jev_ms,
        search_trace,
        verified_passages,
    }
}

fn parse_agent_final_payload(
    raw: &str,
) -> (String, Vec<ConfirmedRelation>, Vec<String>, Vec<String>, String) {
    let cleaned = strip_json_fence(raw);
    let v_opt = serde_json::from_str::<Value>(cleaned).ok().or_else(|| {
        let start = cleaned.find('{')?;
        let end = cleaned.rfind('}')?;
        if end > start {
            serde_json::from_str::<Value>(&cleaned[start..=end]).ok()
        } else {
            None
        }
    });
    let Some(v) = v_opt else {
        return (String::new(), Vec::new(), Vec::new(), Vec::new(), raw.trim().to_string());
    };
    let intent = v
        .get("intent_summary")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let confirmed = v
        .get("confirmed_relations")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let relation = item.get("relation")?.as_str()?.to_string();
                    let passage_id = item.get("passage_id")?.as_str()?.to_string();
                    Some(ConfirmedRelation {
                        relation,
                        passage_id,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let unresolved = v
        .get("unresolved_relations")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let selected = v
        .get("selected_passage_ids")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let reasoning = v
        .get("reasoning")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    (intent, confirmed, unresolved, selected, reasoning)
}

/// Splits Markdown into coherent passages grouped by heading and merged up to `max_chars`.
pub fn chunk_markdown_into_passages(
    document_id: &str,
    rel_path: &str,
    title: &str,
    markdown: &str,
    max_chars: usize,
) -> Vec<PassageRecord> {
    let max_chars = max_chars.max(200);
    let mut passages = Vec::new();
    let mut heading = title.to_string();
    let mut buf = String::new();
    let short_doc = document_id
        .strip_prefix("doc-")
        .unwrap_or(document_id);

    let flush = |passages: &mut Vec<PassageRecord>, heading: &str, buf: &mut String| {
        let body = buf.trim().to_string();
        buf.clear();
        if body.is_empty() {
            return;
        }
        let ix = passages.len() + 1;
        passages.push(PassageRecord {
            passage_id: format!("P-{short_doc}-{ix:04}"),
            document_id: document_id.to_string(),
            rel_path: rel_path.to_string(),
            title: title.to_string(),
            heading: heading.to_string(),
            body,
            score: 0.0,
        });
    };

    for raw_para in markdown.replace("\r\n", "\n").split("\n\n") {
        let para = raw_para.trim();
        if para.is_empty() {
            continue;
        }
        if let Some(first_line) = para.lines().next() {
            let trimmed_first = first_line.trim();
            if trimmed_first.starts_with('#') {
                let level = trimmed_first.bytes().take_while(|&b| b == b'#').count();
                if (1..=6).contains(&level) {
                    let h = trimmed_first[level..].trim();
                    if !h.is_empty() {
                        flush(&mut passages, &heading, &mut buf);
                        heading = h.to_string();
                        let rest = para[first_line.len()..].trim();
                        if !rest.is_empty() {
                            buf.push_str(rest);
                        }
                        continue;
                    }
                }
            }
        }
        if !buf.is_empty() && buf.chars().count() + para.chars().count() + 2 > max_chars {
            flush(&mut passages, &heading, &mut buf);
        }
        if para.chars().count() > max_chars {
            let chars: Vec<char> = para.chars().collect();
            for chunk in chars.chunks(max_chars) {
                let part: String = chunk.iter().collect();
                buf.push_str(&part);
                flush(&mut passages, &heading, &mut buf);
            }
        } else {
            if !buf.is_empty() {
                buf.push_str("\n\n");
            }
            buf.push_str(para);
        }
    }
    flush(&mut passages, &heading, &mut buf);
    passages
}

/// Sanitizes arbitrary query text into a safe SQLite FTS5 OR expression.
pub fn sanitize_fts5_query(raw: &str, max_tokens: usize) -> Option<String> {
    let mut seen = HashSet::new();
    let mut tokens = Vec::new();
    for tok in tokenize_terms(raw) {
        if is_stopword(&tok) || is_fts_keyword(&tok) {
            continue;
        }
        if seen.insert(tok.clone()) {
            tokens.push(format!("\"{tok}\""));
            if tokens.len() >= max_tokens {
                break;
            }
        }
    }
    if tokens.is_empty() {
        return None;
    }
    Some(tokens.join(" OR "))
}

pub fn tokenize_terms(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_alphanumeric() || ch == '_' {
            for lc in ch.to_lowercase() {
                cur.push(lc);
            }
        } else if !cur.is_empty() {
            if cur.len() >= 2 {
                out.push(std::mem::take(&mut cur));
            } else {
                cur.clear();
            }
        }
    }
    if cur.len() >= 2 {
        out.push(cur);
    }
    out
}

fn is_fts_keyword(tok: &str) -> bool {
    matches!(tok, "and" | "or" | "not" | "near")
}

fn is_stopword(tok: &str) -> bool {
    matches!(
        tok,
        "the"
            | "and"
            | "for"
            | "with"
            | "that"
            | "this"
            | "from"
            | "are"
            | "was"
            | "were"
            | "have"
            | "has"
            | "had"
            | "not"
            | "but"
            | "what"
            | "which"
            | "when"
            | "where"
            | "who"
            | "why"
            | "how"
            | "into"
            | "than"
            | "then"
            | "also"
            | "will"
            | "would"
            | "could"
            | "should"
            | "can"
            | "may"
            | "might"
            | "about"
            | "their"
            | "there"
            | "they"
            | "them"
            | "been"
            | "being"
            | "does"
            | "did"
            | "done"
            | "each"
            | "more"
            | "most"
            | "some"
            | "such"
            | "only"
            | "over"
            | "very"
            | "your"
            | "our"
            | "its"
    )
}

fn normalize_scores(passages: &mut [PassageRecord]) {
    let max_s = passages
        .iter()
        .map(|p| p.score)
        .fold(0.0f64, f64::max);
    if max_s > 0.0 {
        for p in passages {
            p.score /= max_s;
        }
    }
}

fn apply_jev_scores(pool: &mut [PassageRecord], scores: &HashMap<String, f64>) {
    for p in pool.iter_mut() {
        if let Some(&jev) = scores.get(&p.passage_id) {
            p.score = jev;
        }
    }
}

fn sort_passages_desc(pool: &mut [PassageRecord]) {
    pool.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.passage_id.cmp(&b.passage_id))
    });
}

fn strip_json_fence(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(after) = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```JSON"))
        .or_else(|| trimmed.strip_prefix("```"))
    {
        return after.trim_end_matches("```").trim();
    }
    trimmed
}

fn truncate_chars(s: &str, max: usize) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

fn extract_text_from_response(resp: &freehand_adapters::NormalizedResponse) -> String {
    let mut out = String::new();
    if let Some(arr) = resp.output.as_array() {
        for item in arr {
            if item.get("type").and_then(Value::as_str) == Some("message") {
                if let Some(parts) = item.get("content").and_then(Value::as_array) {
                    for part in parts {
                        if let Some(t) = part.get("text").and_then(Value::as_str) {
                            out.push_str(t);
                        }
                    }
                }
            }
        }
    }
    out
}

fn extract_reply_and_tool_calls(
    resp: &freehand_adapters::NormalizedResponse,
) -> (String, Vec<(String, String, String)>) {
    let text = extract_text_from_response(resp);
    let mut calls = Vec::new();
    if let Some(arr) = resp.output.as_array() {
        for item in arr {
            if item.get("type").and_then(Value::as_str) == Some("function_call") {
                let call_id = item
                    .get("call_id")
                    .and_then(Value::as_str)
                    .unwrap_or("call_0")
                    .to_string();
                let name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let args = item
                    .get("arguments")
                    .and_then(Value::as_str)
                    .unwrap_or("{}")
                    .to_string();
                calls.push((call_id, name, args));
            }
        }
    }
    (text, calls)
}

#[cfg(test)]
mod tests {
    use super::*;
    use freehand_adapters::{NormalizedResponse, NormalizedUsage};
    use std::collections::VecDeque;
    use std::sync::Mutex;

    fn empty_usage() -> NormalizedUsage {
        NormalizedUsage {
            input_tokens: 0,
            cached_tokens: 0,
            cache_write_tokens: 0,
            output_tokens: 0,
            reasoning_tokens: 0,
            reported_cost_micros: None,
        }
    }

    fn text_resp(text: &str) -> NormalizedResponse {
        NormalizedResponse {
            status: "completed".into(),
            model: "mock".into(),
            output: serde_json::json!([{
                "type": "message",
                "role": "assistant",
                "content": [{"type": "output_text", "text": text}],
            }]),
            usage: empty_usage(),
        }
    }

    fn search_call_resp(id: &str, query: &str, rationale: &str) -> NormalizedResponse {
        NormalizedResponse {
            status: "completed".into(),
            model: "mock".into(),
            output: serde_json::json!([{
                "type": "function_call",
                "call_id": id,
                "name": "sag2_search",
                "arguments": serde_json::json!({
                    "query": query,
                    "rewrite_rationale": rationale,
                    "expansion_rounds": 1
                }).to_string(),
            }]),
            usage: empty_usage(),
        }
    }

    struct MockLlm(Mutex<VecDeque<NormalizedResponse>>);
    impl LlmClient for MockLlm {
        fn invoke<'a>(
            &'a self,
            _cfg: &'a KanbanConfig,
            _token: &'a str,
            _instructions: &'a str,
            _items: &'a [Value],
            _tools: &'a [Value],
        ) -> Pin<Box<dyn Future<Output = Result<NormalizedResponse, String>> + Send + 'a>> {
            let next = self.0.lock().unwrap().pop_front();
            Box::pin(async move {
                Ok(next.unwrap_or_else(|| {
                    text_resp(
                        r#"{"intent_summary":"fallback","confirmed_relations":[],"unresolved_relations":[],"selected_passage_ids":[],"reasoning":"exhausted"}"#,
                    )
                }))
            })
        }
    }

    struct FailingScorer;
    impl DecisionScorer for FailingScorer {
        fn score_passages<'a>(
            &'a self,
            _q: &'a str,
            _ctx: &'a str,
            _c: &'a [PassageRecord],
        ) -> Pin<Box<dyn Future<Output = Result<HashMap<String, f64>, String>> + Send + 'a>>
        {
            Box::pin(async { Err("simulated timeout".to_string()) })
        }
    }

    fn sample_docs() -> Vec<IngestedDocument> {
        vec![
            IngestedDocument {
                document_id: "doc-alpha001".into(),
                rel_path: "alpha.md".into(),
                title: "Project Aurora".into(),
                source_format: "md".into(),
                converted_to_md: false,
                markdown_content: "# Overview\nProject Aurora uses codename ZephyrEngine for zero-embedding indexing.".into(),
            },
            IngestedDocument {
                document_id: "doc-beta0002".into(),
                rel_path: "beta.md".into(),
                title: "Latency Report".into(),
                source_format: "md".into(),
                converted_to_md: false,
                markdown_content: "# Benchmarks\nZephyrEngine achieves p99 latency of 14ms with deterministic recall.".into(),
            },
            IngestedDocument {
                document_id: "doc-gamma003".into(),
                rel_path: "gamma.md".into(),
                title: "Compensation Policy".into(),
                source_format: "md".into(),
                converted_to_md: false,
                markdown_content: "# Stipend\nAnnual remuneration for senior fellows is $185,000 USD.".into(),
            },
        ]
    }

    #[test]
    fn fts5_sanitizer_handles_special_chars_and_operators() {
        let q = sanitize_fts5_query("What is \"Aurora-2\" * NEAR/3 latency:p99?", 80).unwrap();
        assert!(!q.contains("NEAR"));
        assert!(!q.contains('*'));
        assert!(q.contains("\"aurora\""));
        assert!(q.contains("\"latency\""));
    }

    #[tokio::test]
    async fn single_hop_anchor_and_jev_degradation_work() {
        let mut store = Sag2Store::open_in_memory(Sag2Config::default()).unwrap();
        let stats = store.ingest_documents(&sample_docs()).unwrap();
        assert_eq!(stats.docs_indexed, 3);
        assert_eq!(stats.passages_indexed, 3);

        let llm: Arc<dyn LlmClient> = Arc::new(MockLlm(Mutex::new(VecDeque::from([
            search_call_resp("c1", "Project Aurora codename", "Turn 1 verbatim anchor"),
            text_resp(
                r#"{"intent_summary":"Find Aurora codename","confirmed_relations":[{"relation":"codename","passage_id":"P-alpha001-0001"}],"unresolved_relations":[],"selected_passage_ids":["P-alpha001-0001"],"reasoning":"Found directly"}"#,
            ),
        ]))));
        let out = run_agentic_sag2_query(
            &store,
            "Project Aurora codename",
            llm,
            &KanbanConfig::default(),
            "",
            Some(&FailingScorer),
        )
        .await;
        assert_eq!(out.tool_calls_used, 1);
        assert!(!out.budget_exhausted);
        assert!(out.jev_degraded_count >= 1);
        assert_eq!(out.verified_passages.len(), 1);
        assert_eq!(out.verified_passages[0].passage_id, "P-alpha001-0001");
    }

    #[tokio::test]
    async fn multi_hop_bridge_expansion_and_synonym_rewrite_work() {
        let mut store = Sag2Store::open_in_memory(Sag2Config::default()).unwrap();
        store.ingest_documents(&sample_docs()).unwrap();

        // Bridge expansion: querying Aurora should pull beta.md via rare bridge term "zephyrengine"
        let res = store.search("Project Aurora", 10, 1, None).await;
        let ids: Vec<&str> = res.results.iter().map(|r| r.passage_id.as_str()).collect();
        assert!(ids.contains(&"P-alpha001-0001"), "ids={ids:?}");
        assert!(ids.contains(&"P-beta0002-0001"), "expected bridge hop to beta.md; ids={ids:?}");

        // Synonym rewrite: original query "salary" has zero overlap with gamma.md ("remuneration"/"stipend")
        let llm: Arc<dyn LlmClient> = Arc::new(MockLlm(Mutex::new(VecDeque::from([
            search_call_resp("c1", "senior fellow salary", "Turn 1 verbatim"),
            search_call_resp(
                "c2",
                "remuneration stipend compensation",
                "Synonym rewrite for salary",
            ),
            text_resp(
                r#"{"intent_summary":"Find salary","confirmed_relations":[{"relation":"salary","passage_id":"P-gamma003-0001"}],"unresolved_relations":[],"selected_passage_ids":["P-gamma003-0001"],"reasoning":"Found via synonym rewrite"}"#,
            ),
        ]))));
        let out = run_agentic_sag2_query(
            &store,
            "senior fellow salary",
            llm,
            &KanbanConfig::default(),
            "",
            None,
        )
        .await;
        assert_eq!(out.tool_calls_used, 2);
        assert_eq!(out.verified_passages[0].passage_id, "P-gamma003-0001");
    }

    #[tokio::test]
    async fn enforces_budget_ceiling_and_drops_hallucinated_ids() {
        let mut store = Sag2Store::open_in_memory(Sag2Config {
            max_tool_calls: 2,
            ..Default::default()
        })
        .unwrap();
        store.ingest_documents(&sample_docs()).unwrap();

        let llm: Arc<dyn LlmClient> = Arc::new(MockLlm(Mutex::new(VecDeque::from([
            search_call_resp("c1", "Aurora", "t1"),
            search_call_resp("c2", "ZephyrEngine latency", "t2"),
            // Budget exhausted -> tools disabled, returns fabricated ID + duplicate real ID
            text_resp(
                r#"{"intent_summary":"Test validation","confirmed_relations":[],"unresolved_relations":["pending"],"selected_passage_ids":["P-FAKE-9999","P-alpha001-0001","P-alpha001-0001"],"reasoning":"forced stop"}"#,
            ),
        ]))));
        let out = run_agentic_sag2_query(
            &store,
            "Aurora",
            llm,
            &KanbanConfig::default(),
            "",
            None,
        )
        .await;
        assert_eq!(out.tool_calls_used, 2);
        assert!(out.budget_exhausted);
        assert_eq!(out.hallucinated_ids_dropped, 1);
        assert_eq!(out.verified_passages.len(), 1);
        assert_eq!(out.verified_passages[0].passage_id, "P-alpha001-0001");
    }
}
