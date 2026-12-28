use flate2::read::{DeflateDecoder, ZlibDecoder};
use roxmltree::{Document, Node};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const DEFAULT_MIN_QUALITY_SCORE: u8 = 70;
pub const DEFAULT_GEMINI_DECISION_MODEL: &str = "gemini-2.5-flash";
pub const DEFAULT_SOURCE_SUBFOLDER: &str = "docs";
pub const DEFAULT_OUTPUT_FOLDER: &str = "reports";
const MAX_DOC_BYTES: u64 = 32 * 1024 * 1024;
const MAX_TEMPLATE_CHARS: usize = 32_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionModelMode {
    #[default]
    SystemDefault,
    Gemini,
}

impl DecisionModelMode {
    pub const ALL: [DecisionModelMode; 2] = [
        DecisionModelMode::SystemDefault,
        DecisionModelMode::Gemini,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DecisionModelMode::SystemDefault => "System Default Model",
            DecisionModelMode::Gemini => "Gemini API",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            DecisionModelMode::SystemDefault => "System Default",
            DecisionModelMode::Gemini => "Gemini",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SampleReportTemplate {
    pub file_name: String,
    #[serde(default)]
    pub source_path: Option<PathBuf>,
    pub markdown_content: String,
    #[serde(default)]
    pub outline_headings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResearchTicketConfig {
    pub source_docs_subfolder: String,
    pub output_folder: String,
    #[serde(default)]
    pub output_filename: Option<String>,
    #[serde(default)]
    pub sample_template: Option<SampleReportTemplate>,
    #[serde(default = "default_true")]
    pub match_sample_format: bool,
    #[serde(default = "default_min_quality_score")]
    pub min_quality_score: u8,
}

fn default_true() -> bool {
    true
}

fn default_min_quality_score() -> u8 {
    DEFAULT_MIN_QUALITY_SCORE
}

impl Default for ResearchTicketConfig {
    fn default() -> Self {
        Self {
            source_docs_subfolder: DEFAULT_SOURCE_SUBFOLDER.into(),
            output_folder: DEFAULT_OUTPUT_FOLDER.into(),
            output_filename: None,
            sample_template: None,
            match_sample_format: true,
            min_quality_score: DEFAULT_MIN_QUALITY_SCORE,
        }
    }
}

impl ResearchTicketConfig {
    pub fn resolve_source_dir(&self, workspace_dir: &Path) -> PathBuf {
        resolve_workspace_subdir(workspace_dir, &self.source_docs_subfolder)
    }

    pub fn resolve_output_dir(&self, workspace_dir: &Path) -> PathBuf {
        resolve_workspace_subdir(workspace_dir, &self.output_folder)
    }

    pub fn resolve_report_filename(&self, objective: &str) -> String {
        if let Some(custom) = self.output_filename.as_deref() {
            let trimmed = custom.trim();
            if !trimmed.is_empty() {
                if trimmed.ends_with(".md") || trimmed.ends_with(".markdown") {
                    return trimmed.to_string();
                }
                return format!("{trimmed}.md");
            }
        }
        format!("{}.md", slugify_filename(objective))
    }

    pub fn resolve_report_rel_path(&self, objective: &str) -> String {
        let fname = self.resolve_report_filename(objective);
        let out = self.output_folder.trim().trim_matches('/').trim_matches('\\');
        if out.is_empty() || out == "." {
            fname
        } else {
            format!("{out}/{fname}")
        }
    }
}

pub fn resolve_workspace_subdir(workspace_dir: &Path, raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "." {
        return workspace_dir.to_path_buf();
    }
    let candidate = Path::new(trimmed);
    if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        workspace_dir.join(candidate)
    }
}

/// Converts a path chosen in a folder picker into a workspace-relative subfolder string
/// when it resides inside `workspace_dir`; otherwise returns the full path string.
pub fn relativize_to_workspace(workspace_dir: &Path, picked: &Path) -> String {
    let ws_canon = workspace_dir
        .canonicalize()
        .unwrap_or_else(|_| workspace_dir.to_path_buf());
    let picked_canon = picked
        .canonicalize()
        .unwrap_or_else(|_| picked.to_path_buf());
    if let Ok(rel) = picked_canon.strip_prefix(&ws_canon) {
        let s = rel.to_string_lossy().replace('\\', "/");
        if s.is_empty() {
            ".".to_string()
        } else {
            s
        }
    } else {
        picked.to_string_lossy().to_string()
    }
}

pub fn slugify_filename(objective: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in objective.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
        if slug.len() >= 48 {
            break;
        }
    }
    let trimmed = slug.trim_matches('-');
    if trimmed.is_empty() {
        "research-report".to_string()
    } else {
        trimmed.to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResearchQualityScores {
    pub relevancy: u8,
    #[serde(default)]
    pub relevancy_notes: String,
    pub completeness: u8,
    #[serde(default)]
    pub completeness_notes: String,
    pub accuracy: u8,
    #[serde(default)]
    pub accuracy_notes: String,
    #[serde(default)]
    pub format_adherence: Option<u8>,
    #[serde(default)]
    pub format_notes: String,
    pub overall: u8,
    pub passed: bool,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub gap_analysis: String,
    pub iteration: u32,
    pub timestamp_ms: u64,
}

impl ResearchQualityScores {
    pub fn compute_overall(
        relevancy: u8,
        completeness: u8,
        accuracy: u8,
        format_adherence: Option<u8>,
    ) -> u8 {
        match format_adherence {
            Some(fmt) => {
                ((relevancy as u16 + completeness as u16 + accuracy as u16 + fmt as u16 + 2) / 4)
                    as u8
            }
            None => ((relevancy as u16 + completeness as u16 + accuracy as u16 + 1) / 3) as u8,
        }
    }

    pub fn meets_threshold(&self, min_score: u8) -> bool {
        self.relevancy >= min_score && self.completeness >= min_score && self.accuracy >= min_score
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResearchRunMetrics {
    pub ingest_duration_ms: u64,
    pub docs_ingested: usize,
    pub docs_converted: usize,
    pub passages_indexed: usize,
    pub queries_planned: usize,
    pub tool_calls_used: usize,
    pub bm25_ms: u64,
    pub expansion_ms: u64,
    pub jev_ms: u64,
    pub jev_degraded_count: usize,
    pub hallucinated_ids_dropped: usize,
    pub budget_exhausted_count: usize,
    pub verified_passages_count: usize,
    #[serde(default)]
    pub report_rel_path: Option<String>,
    #[serde(default)]
    pub shallow_corpus_warning: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceDocsSummary {
    pub exists: bool,
    pub is_dir: bool,
    pub md_txt_count: usize,
    pub pdf_count: usize,
    pub docx_count: usize,
    pub html_count: usize,
    pub other_supported_count: usize,
    pub sample_files: Vec<String>,
    pub shallow_warning: Option<String>,
}

impl SourceDocsSummary {
    pub fn total_supported(&self) -> usize {
        self.md_txt_count
            + self.pdf_count
            + self.docx_count
            + self.html_count
            + self.other_supported_count
    }

    pub fn format_badge(&self) -> String {
        if !self.exists {
            return "Folder does not exist".to_string();
        }
        if !self.is_dir {
            return "Path is not a directory".to_string();
        }
        let total = self.total_supported();
        if total == 0 {
            return "No supported docs found (.md, .txt, .pdf, .docx, .csv, .html)".to_string();
        }
        let mut parts = Vec::new();
        if self.md_txt_count > 0 {
            parts.push(format!("{} .md/.txt", self.md_txt_count));
        }
        if self.pdf_count > 0 {
            parts.push(format!("{} .pdf", self.pdf_count));
        }
        if self.docx_count > 0 {
            parts.push(format!("{} .docx", self.docx_count));
        }
        if self.html_count > 0 {
            parts.push(format!("{} .html", self.html_count));
        }
        if self.other_supported_count > 0 {
            parts.push(format!("{} other", self.other_supported_count));
        }
        format!("{total} doc(s): {}", parts.join(", "))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedSourceFile {
    pub file_name: String,
    pub rel_path: String,
    pub bytes: u64,
    pub shallow_html_hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePreviewContent {
    pub rel_path: String,
    pub content: String,
    pub is_markdown: bool,
    pub extension: String,
    pub total_bytes: u64,
    pub line_count: usize,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IngestedDocument {
    pub document_id: String,
    pub rel_path: String,
    pub title: String,
    pub source_format: String,
    pub converted_to_md: bool,
    pub markdown_content: String,
}

fn is_supported_doc_ext(ext: &str) -> bool {
    matches!(
        ext,
        "md" | "markdown" | "txt" | "pdf" | "docx" | "csv" | "html" | "htm"
    )
}

fn should_skip_dir(name: &str) -> bool {
    name.starts_with('.')
        || matches!(
            name,
            "target" | "node_modules" | "__pycache__" | ".git" | ".freehand-sag2"
        )
}

fn collect_doc_files_recursive(
    _root: &Path,
    dir: &Path,
    exclude_dir: Option<&Path>,
    out: &mut Vec<PathBuf>,
) {
    if let Some(ex) = exclude_dir {
        if dir == ex {
            return;
        }
        if let (Ok(dc), Ok(ec)) = (dir.canonicalize(), ex.canonicalize()) {
            if dc == ec {
                return;
            }
        }
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|x| x.path())).collect();
    paths.sort();
    for path in paths {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if path.is_dir() {
            if should_skip_dir(name) {
                continue;
            }
            collect_doc_files_recursive(_root, &path, exclude_dir, out);
        } else if path.is_file() {
            if name.starts_with('.') {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if is_supported_doc_ext(&ext) {
                out.push(path);
            }
        }
    }
}

/// Performs a fast non-converting scan of the source docs subfolder for live UI feedback.
pub fn scan_source_docs_summary(
    workspace_dir: &Path,
    source_subfolder: &str,
    output_folder: Option<&str>,
) -> SourceDocsSummary {
    let dir = resolve_workspace_subdir(workspace_dir, source_subfolder);
    let mut summary = SourceDocsSummary::default();
    if !dir.exists() {
        return summary;
    }
    summary.exists = true;
    if !dir.is_dir() {
        return summary;
    }
    summary.is_dir = true;
    let exclude = output_folder
        .filter(|s| !s.trim().is_empty())
        .map(|s| resolve_workspace_subdir(workspace_dir, s))
        // Do not exclude the source dir itself if user points output == source
        .filter(|out_dir| {
            out_dir.canonicalize().ok() != dir.canonicalize().ok()
        });

    let mut files = Vec::new();
    collect_doc_files_recursive(&dir, &dir, exclude.as_deref(), &mut files);
    let mut html_paths = Vec::new();
    for path in files {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "md" | "markdown" | "txt" => summary.md_txt_count += 1,
            "pdf" => summary.pdf_count += 1,
            "docx" => summary.docx_count += 1,
            "html" | "htm" => {
                summary.html_count += 1;
                if html_paths.len() < 8 {
                    html_paths.push(path.clone());
                }
            }
            _ => summary.other_supported_count += 1,
        }
        if summary.sample_files.len() < 8 {
            let rel = path
                .strip_prefix(&dir)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| path.to_string_lossy().to_string());
            summary.sample_files.push(rel);
        }
    }
    // Lightweight shallow-source check: flag when HTML landing pages appear sparse and no PDF/DOCX is present
    if summary.html_count > 0 && summary.pdf_count == 0 && summary.docx_count == 0 {
        let mut thin_html = 0usize;
        for hp in &html_paths {
            if let Ok(raw) = std::fs::read_to_string(hp) {
                let text = convert_html_to_markdown(&raw);
                if text.trim().chars().count() < 2_500 {
                    thin_html += 1;
                }
            }
        }
        if thin_html > 0 {
            summary.shallow_warning = Some(format!(
                "{} of {} HTML file(s) look like short web/landing pages (< 2.5k chars extracted). Add or import full PDFs/Markdown for deeper evidence.",
                thin_html, summary.html_count
            ));
        }
    }
    summary
}

/// Evaluates whether the ingested golden-source corpus is too thin/shallow (e.g., landing-page HTML
/// with minimal body text) and returns an actionable warning when so.
pub fn assess_shallow_corpus(docs: &[IngestedDocument], passages_indexed: usize) -> Option<String> {
    if docs.is_empty() {
        return None;
    }
    let html_count = docs.iter().filter(|d| d.source_format == "html").count();
    let total_chars: usize = docs.iter().map(|d| d.markdown_content.trim().chars().count()).sum();
    let avg_chars = total_chars / docs.len().max(1);

    if html_count > 0 && passages_indexed <= docs.len().saturating_mul(8) && avg_chars < 6_000 {
        return Some(format!(
            "Shallow corpus: {passages_indexed} passage(s) from {} doc(s) ({html_count} HTML, avg ~{avg_chars} chars/doc) — landing pages often lack full body text. Add full PDFs or detailed docs for deeper analysis.",
            docs.len()
        ));
    }
    if passages_indexed <= docs.len().saturating_mul(2) && avg_chars < 1_500 {
        return Some(format!(
            "Thin corpus: {passages_indexed} passage(s) from {} doc(s) (avg ~{avg_chars} chars/doc) — consider adding fuller source documents.",
            docs.len()
        ));
    }
    None
}

/// Derives a safe local filename + extension from a source URL and optional HTTP `Content-Type`.
pub fn resolve_url_filename(url: &str, content_type: Option<&str>) -> String {
    let trimmed = url.trim();
    let without_query = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    let without_scheme = without_query
        .strip_prefix("https://")
        .or_else(|| without_query.strip_prefix("http://"))
        .unwrap_or(without_query);

    let segments: Vec<&str> = without_scheme
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    let last_seg = segments.last().copied().unwrap_or("source");

    let mut stem = last_seg.to_string();
    let mut url_ext: Option<String> = None;
    if let Some((base, ext)) = last_seg.rsplit_once('.') {
        let lower_ext = ext.to_ascii_lowercase();
        if is_supported_doc_ext(&lower_ext) && !base.is_empty() {
            stem = base.to_string();
            url_ext = Some(if lower_ext == "htm" {
                "html".to_string()
            } else {
                lower_ext
            });
        }
    }
    // If URL ends in a generic segment like "final" / "index" or short nested path segment, include parent path segment (not bare host)
    if segments.len() >= 3
        && (stem.len() <= 5
            || stem.eq_ignore_ascii_case("final")
            || stem.eq_ignore_ascii_case("index"))
    {
        let parent = segments[segments.len() - 2];
        stem = format!("{parent}-{stem}");
    }
    let clean_stem = slugify_filename(&stem);

    let ct_ext = content_type.and_then(|ct| {
        let lower = ct.to_ascii_lowercase();
        if lower.contains("application/pdf") {
            Some("pdf")
        } else if lower.contains("wordprocessingml.document") {
            Some("docx")
        } else if lower.contains("text/markdown") {
            Some("md")
        } else if lower.contains("text/csv") {
            Some("csv")
        } else if lower.contains("text/plain") {
            Some("txt")
        } else if lower.contains("text/html") {
            Some("html")
        } else {
            None
        }
    });

    let final_ext = ct_ext
        .map(str::to_string)
        .or(url_ext)
        .unwrap_or_else(|| "html".to_string());
    format!("{clean_stem}.{final_ext}")
}

/// Downloads a document from an `http://` or `https://` URL directly into the ticket's
/// `source_docs_subfolder` using `curl`, returning metadata and an optional shallow-HTML hint.
pub fn import_source_url_to_folder(
    workspace_dir: &Path,
    source_subfolder: &str,
    raw_url: &str,
) -> Result<ImportedSourceFile, String> {
    let url = raw_url.trim();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("URL must start with https:// or http://".into());
    }
    if url.chars().any(char::is_whitespace) {
        return Err("URL must not contain whitespace.".into());
    }

    let source_dir = resolve_workspace_subdir(workspace_dir, source_subfolder);
    std::fs::create_dir_all(&source_dir)
        .map_err(|e| format!("Failed to create source folder {}: {e}", source_dir.display()))?;

    let nonce = format!(
        "{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let tmp_body = source_dir.join(format!(".freehand-import-{nonce}.part"));
    let tmp_hdr = source_dir.join(format!(".freehand-import-{nonce}.hdr"));

    let out = Command::new("curl")
        .args([
            "-sS",
            "-L",
            "--fail",
            "--max-time",
            "45",
            "--max-filesize",
            &MAX_DOC_BYTES.to_string(),
            "-A",
            "FreeHand-Research-Importer/1.0",
            "-D",
            &tmp_hdr.to_string_lossy(),
            "-o",
            &tmp_body.to_string_lossy(),
            url,
        ])
        .output();

    let out = match out {
        Ok(o) => o,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp_body);
            let _ = std::fs::remove_file(&tmp_hdr);
            return Err(format!("Failed to invoke curl: {e}"));
        }
    };

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let _ = std::fs::remove_file(&tmp_body);
        let _ = std::fs::remove_file(&tmp_hdr);
        return Err(if stderr.is_empty() {
            format!("Download failed (curl exit {}).", out.status.code().unwrap_or(-1))
        } else {
            format!("Download failed: {stderr}")
        });
    }

    let content_type = std::fs::read_to_string(&tmp_hdr).ok().and_then(|hdrs| {
        // Use the last Content-Type header (after any redirects)
        hdrs.lines()
            .filter_map(|line| {
                let (k, v) = line.split_once(':')?;
                if k.trim().eq_ignore_ascii_case("content-type") {
                    Some(v.trim().to_string())
                } else {
                    None
                }
            })
            .next_back()
    });
    let _ = std::fs::remove_file(&tmp_hdr);

    let base_name = resolve_url_filename(url, content_type.as_deref());
    let mut final_name = base_name.clone();
    let mut dest_path = source_dir.join(&final_name);
    if dest_path.exists() {
        let (stem, ext) = base_name.rsplit_once('.').unwrap_or((&base_name, "html"));
        for suffix in 2..=99 {
            let candidate = format!("{stem}-{suffix}.{ext}");
            let cand_path = source_dir.join(&candidate);
            if !cand_path.exists() {
                final_name = candidate;
                dest_path = cand_path;
                break;
            }
        }
    }

    if let Err(e) = std::fs::rename(&tmp_body, &dest_path) {
        let _ = std::fs::remove_file(&tmp_body);
        return Err(format!("Failed to save downloaded file: {e}"));
    }

    let bytes = std::fs::metadata(&dest_path).map(|m| m.len()).unwrap_or(0);
    let shallow_html_hint = if final_name.ends_with(".html") || final_name.ends_with(".htm") {
        std::fs::read_to_string(&dest_path).ok().and_then(|raw| {
            let extracted = convert_html_to_markdown(&raw);
            let chars = extracted.trim().chars().count();
            if chars < 2_500 {
                Some(format!(
                    "Only ~{chars} chars extracted — if this is a landing page, paste the direct PDF link for full text."
                ))
            } else {
                None
            }
        })
    } else {
        None
    };

    let rel_path = format!(
        "{}/{}",
        source_subfolder.trim().trim_end_matches('/'),
        final_name
    );

    Ok(ImportedSourceFile {
        file_name: final_name,
        rel_path,
        bytes,
        shallow_html_hint,
    })
}

const MAX_PREVIEW_BYTES: usize = 256 * 1024;

/// Safely loads a workspace-relative file for in-app preview (Markdown report or text/code artifact).
pub fn load_workspace_file_preview(
    workspace_dir: &Path,
    rel_path: &str,
) -> Result<FilePreviewContent, String> {
    let trimmed = rel_path.trim().trim_start_matches("./");
    if trimmed.is_empty() {
        return Err("Empty file path.".into());
    }
    let rel = Path::new(trimmed);
    if rel.is_absolute()
        || rel
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(format!("Refusing to preview path outside workspace: {rel_path}"));
    }
    let full = workspace_dir.join(rel);
    if !full.exists() {
        return Err(format!("File not found: {}", full.display()));
    }
    if !full.is_file() {
        return Err(format!("Not a regular file: {}", full.display()));
    }
    if let (Ok(ws_canon), Ok(file_canon)) = (workspace_dir.canonicalize(), full.canonicalize()) {
        if !file_canon.starts_with(&ws_canon) {
            return Err(format!("File escapes workspace boundary: {rel_path}"));
        }
    }

    let meta = std::fs::metadata(&full).map_err(|e| format!("Cannot read file metadata: {e}"))?;
    let total_bytes = meta.len();
    let mut file = std::fs::File::open(&full).map_err(|e| format!("Cannot open file: {e}"))?;
    let mut buf = Vec::with_capacity((total_bytes as usize).min(MAX_PREVIEW_BYTES));
    file.by_ref()
        .take(MAX_PREVIEW_BYTES as u64)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Cannot read file: {e}"))?;
    let truncated = total_bytes as usize > MAX_PREVIEW_BYTES;
    let content = String::from_utf8_lossy(&buf).to_string();
    let line_count = content.lines().count();
    let extension = full
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let is_markdown = matches!(extension.as_str(), "md" | "markdown");

    Ok(FilePreviewContent {
        rel_path: trimmed.replace('\\', "/"),
        content,
        is_markdown,
        extension,
        total_bytes,
        line_count,
        truncated,
    })
}

/// Recursively discovers and converts all supported source documents into Markdown.
/// Returns `(ingested_docs, skipped_warnings)`.
pub fn discover_and_convert_docs(
    workspace_dir: &Path,
    cfg: &ResearchTicketConfig,
) -> Result<(Vec<IngestedDocument>, Vec<String>), String> {
    let source_dir = cfg.resolve_source_dir(workspace_dir);
    if !source_dir.exists() {
        return Err(format!(
            "Source docs folder does not exist: {}",
            source_dir.display()
        ));
    }
    if !source_dir.is_dir() {
        return Err(format!(
            "Source docs path is not a directory: {}",
            source_dir.display()
        ));
    }
    let output_dir = cfg.resolve_output_dir(workspace_dir);
    let exclude = if output_dir.canonicalize().ok() != source_dir.canonicalize().ok() {
        Some(output_dir)
    } else {
        None
    };

    let mut files = Vec::new();
    collect_doc_files_recursive(&source_dir, &source_dir, exclude.as_deref(), &mut files);
    if files.is_empty() {
        return Err(format!(
            "No supported documents (.md, .txt, .pdf, .docx, .csv, .html) found in {}",
            source_dir.display()
        ));
    }

    let mut ingested = Vec::new();
    let mut warnings = Vec::new();
    for path in files {
        let meta = match std::fs::metadata(&path) {
            Ok(m) => m,
            Err(e) => {
                warnings.push(format!("{}: {e}", path.display()));
                continue;
            }
        };
        if meta.len() > MAX_DOC_BYTES {
            warnings.push(format!(
                "{}: skipped ({} MB exceeds 32 MB limit)",
                path.display(),
                meta.len() / (1024 * 1024)
            ));
            continue;
        }
        let rel_path = path
            .strip_prefix(&source_dir)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| path.to_string_lossy().to_string());
        match convert_file_to_markdown(&path) {
            Ok((md, format_label, converted)) => {
                if md.trim().is_empty() {
                    warnings.push(format!("{rel_path}: extracted empty text (skipped)"));
                    continue;
                }
                let title = extract_doc_title(&path, &md);
                let mut hasher = Sha256::new();
                hasher.update(rel_path.as_bytes());
                let digest = hasher.finalize();
                let doc_id = format!(
                    "doc-{:02x}{:02x}{:02x}{:02x}",
                    digest[0], digest[1], digest[2], digest[3]
                );
                ingested.push(IngestedDocument {
                    document_id: doc_id,
                    rel_path,
                    title,
                    source_format: format_label.to_string(),
                    converted_to_md: converted,
                    markdown_content: md,
                });
            }
            Err(err) => {
                warnings.push(format!("{rel_path}: {err}"));
            }
        }
    }

    if ingested.is_empty() {
        return Err(format!(
            "Failed to extract readable text from any document in {} ({})",
            source_dir.display(),
            warnings.join("; ")
        ));
    }
    Ok((ingested, warnings))
}

/// Loads a user-uploaded sample report template (`.md`, `.txt`, `.docx`, `.pdf`, `.html`).
pub fn load_sample_report_template(path: &Path) -> Result<SampleReportTemplate, String> {
    if !path.is_file() {
        return Err(format!(
            "Sample report file does not exist: {}",
            path.display()
        ));
    }
    let (raw_md, _, _) = convert_file_to_markdown(path)?;
    if raw_md.trim().is_empty() {
        return Err("Sample report file appears empty.".to_string());
    }
    let truncated = if raw_md.chars().count() > MAX_TEMPLATE_CHARS {
        raw_md.chars().take(MAX_TEMPLATE_CHARS).collect::<String>()
    } else {
        raw_md
    };
    let outline_headings = extract_markdown_headings(&truncated);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("sample-report.md")
        .to_string();
    Ok(SampleReportTemplate {
        file_name,
        source_path: Some(path.to_path_buf()),
        markdown_content: truncated,
        outline_headings,
    })
}

pub fn extract_markdown_headings(md: &str) -> Vec<String> {
    md.lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.starts_with('#') {
                let level = trimmed.bytes().take_while(|&b| b == b'#').count();
                if (1..=6).contains(&level) {
                    let rest = trimmed[level..].trim();
                    if !rest.is_empty() {
                        return Some(format!("{} {}", "#".repeat(level), rest));
                    }
                }
            }
            None
        })
        .take(30)
        .collect()
}

fn extract_doc_title(path: &Path, md: &str) -> String {
    for line in md.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("# ") {
            let title = rest.trim();
            if !title.is_empty() {
                return title.to_string();
            }
        }
    }
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Document")
        .to_string()
}

/// Converts a single file into `(markdown, source_format_label, was_converted)`.
pub fn convert_file_to_markdown(path: &Path) -> Result<(String, &'static str, bool), String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "md" | "markdown" => {
            let bytes = std::fs::read(path).map_err(|e| format!("read failed: {e}"))?;
            Ok((String::from_utf8_lossy(&bytes).replace("\r\n", "\n"), "md", false))
        }
        "txt" => {
            let bytes = std::fs::read(path).map_err(|e| format!("read failed: {e}"))?;
            Ok((String::from_utf8_lossy(&bytes).replace("\r\n", "\n"), "txt", false))
        }
        "docx" => {
            let md = convert_docx_to_markdown(path)?;
            Ok((md, "docx", true))
        }
        "pdf" => {
            let md = convert_pdf_to_markdown(path)?;
            Ok((md, "pdf", true))
        }
        "csv" => {
            let bytes = std::fs::read(path).map_err(|e| format!("read failed: {e}"))?;
            let text = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
            Ok((convert_csv_to_markdown(&text), "csv", true))
        }
        "html" | "htm" => {
            let bytes = std::fs::read(path).map_err(|e| format!("read failed: {e}"))?;
            let text = String::from_utf8_lossy(&bytes);
            Ok((convert_html_to_markdown(&text), "html", true))
        }
        other => Err(format!("unsupported document extension: .{other}")),
    }
}

/// Converts a `.docx` file to Markdown using pure-Rust ZIP parsing + `roxmltree`,
/// falling back to `pandoc` if needed.
pub fn convert_docx_to_markdown(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("read docx failed: {e}"))?;
    if let Ok(xml_bytes) = read_zip_entry(&bytes, "word/document.xml") {
        let xml_str = String::from_utf8_lossy(&xml_bytes);
        if let Ok(md) = docx_xml_to_markdown(&xml_str) {
            if !md.trim().is_empty() {
                return Ok(md);
            }
        }
    }
    if let Some(md) = try_pandoc_to_markdown(path) {
        return Ok(md);
    }
    Err("could not extract Markdown text from DOCX (invalid archive or empty body)".into())
}

/// Parses WordprocessingML (`word/document.xml`) into structured Markdown preserving
/// headings, paragraphs, bullet items, and tables.
pub fn docx_xml_to_markdown(xml: &str) -> Result<String, String> {
    let doc = Document::parse(xml).map_err(|e| format!("docx XML parse error: {e}"))?;
    let mut blocks: Vec<String> = Vec::new();
    let body = doc
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "body")
        .unwrap_or_else(|| doc.root_element());

    for child in body.children().filter(|n| n.is_element()) {
        match child.tag_name().name() {
            "p" => {
                let text = extract_docx_paragraph_text(child);
                if text.trim().is_empty() {
                    continue;
                }
                let style = extract_docx_paragraph_style(child);
                let is_list = child.descendants().any(|n| n.is_element() && n.tag_name().name() == "numPr");
                if let Some(heading_level) = docx_heading_level(style.as_deref()) {
                    blocks.push(format!("{} {}", "#".repeat(heading_level), text.trim()));
                } else if is_list {
                    blocks.push(format!("- {}", text.trim()));
                } else {
                    blocks.push(text.trim().to_string());
                }
            }
            "tbl" => {
                let table_md = extract_docx_table_markdown(child);
                if !table_md.is_empty() {
                    blocks.push(table_md);
                }
            }
            _ => {}
        }
    }
    Ok(blocks.join("\n\n"))
}

fn extract_docx_paragraph_style<'a>(p: Node<'a, 'a>) -> Option<String> {
    for n in p.descendants() {
        if n.is_element() && n.tag_name().name() == "pStyle" {
            for attr in n.attributes() {
                if attr.name() == "val" {
                    return Some(attr.value().to_string());
                }
            }
        }
    }
    None
}

fn docx_heading_level(style: Option<&str>) -> Option<usize> {
    let s = style?.to_ascii_lowercase();
    if s == "title" {
        return Some(1);
    }
    if s == "subtitle" {
        return Some(2);
    }
    if let Some(rest) = s.strip_prefix("heading") {
        let digit = rest.trim().parse::<usize>().ok()?;
        return Some(digit.clamp(1, 6));
    }
    None
}

fn extract_docx_paragraph_text(p: Node<'_, '_>) -> String {
    let mut out = String::new();
    for n in p.descendants() {
        if !n.is_element() {
            continue;
        }
        match n.tag_name().name() {
            "t" => {
                if let Some(t) = n.text() {
                    out.push_str(t);
                }
            }
            "tab" => out.push(' '),
            "br" | "cr" => out.push('\n'),
            _ => {}
        }
    }
    out
}

fn extract_docx_table_markdown(tbl: Node<'_, '_>) -> String {
    let mut rows: Vec<Vec<String>> = Vec::new();
    for tr in tbl.children().filter(|n| n.is_element() && n.tag_name().name() == "tr") {
        let mut cells = Vec::new();
        for tc in tr.children().filter(|n| n.is_element() && n.tag_name().name() == "tc") {
            let cell_text = tc
                .children()
                .filter(|n| n.is_element() && n.tag_name().name() == "p")
                .map(extract_docx_paragraph_text)
                .map(|s| s.trim().replace('|', "\\|").replace('\n', " "))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            cells.push(cell_text);
        }
        if !cells.is_empty() {
            rows.push(cells);
        }
    }
    if rows.is_empty() {
        return String::new();
    }
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    if cols == 0 {
        return String::new();
    }
    let mut lines = Vec::new();
    let header = &rows[0];
    let header_padded: Vec<String> = (0..cols)
        .map(|i| header.get(i).cloned().unwrap_or_default())
        .collect();
    lines.push(format!("| {} |", header_padded.join(" | ")));
    lines.push(format!("| {} |", vec!["---"; cols].join(" | ")));
    for row in rows.iter().skip(1) {
        let padded: Vec<String> = (0..cols)
            .map(|i| row.get(i).cloned().unwrap_or_default())
            .collect();
        lines.push(format!("| {} |", padded.join(" | ")));
    }
    lines.join("\n")
}

/// Pure-Rust ZIP single-entry reader (supports STORE method 0 and DEFLATE method 8).
fn read_zip_entry(zip_bytes: &[u8], target_name: &str) -> Result<Vec<u8>, String> {
    // Locate End of Central Directory record (0x06054b50) scanning backwards.
    let eocd_sig = [0x50, 0x4b, 0x05, 0x06];
    let min_eocd_pos = zip_bytes.len().saturating_sub(65_557);
    let mut eocd_pos = None;
    let mut i = zip_bytes.len().saturating_sub(22);
    while i >= min_eocd_pos {
        if zip_bytes.get(i..i + 4) == Some(&eocd_sig) {
            eocd_pos = Some(i);
            break;
        }
        if i == 0 {
            break;
        }
        i -= 1;
    }
    let eocd = eocd_pos.ok_or("ZIP EOCD record not found")?;
    if eocd + 20 > zip_bytes.len() {
        return Err("ZIP EOCD record truncated".into());
    }
    let cd_offset = u32::from_le_bytes(zip_bytes[eocd + 16..eocd + 20].try_into().unwrap()) as usize;
    let cd_count = u16::from_le_bytes(zip_bytes[eocd + 10..eocd + 12].try_into().unwrap()) as usize;

    let cd_sig = [0x50, 0x4b, 0x01, 0x02];
    let mut pos = cd_offset;
    for _ in 0..cd_count {
        if pos + 46 > zip_bytes.len() || zip_bytes.get(pos..pos + 4) != Some(&cd_sig) {
            break;
        }
        let method = u16::from_le_bytes(zip_bytes[pos + 10..pos + 12].try_into().unwrap());
        let comp_size = u32::from_le_bytes(zip_bytes[pos + 20..pos + 24].try_into().unwrap()) as usize;
        let name_len = u16::from_le_bytes(zip_bytes[pos + 28..pos + 30].try_into().unwrap()) as usize;
        let extra_len = u16::from_le_bytes(zip_bytes[pos + 30..pos + 32].try_into().unwrap()) as usize;
        let comment_len = u16::from_le_bytes(zip_bytes[pos + 32..pos + 34].try_into().unwrap()) as usize;
        let local_offset = u32::from_le_bytes(zip_bytes[pos + 42..pos + 46].try_into().unwrap()) as usize;

        let name_end = pos + 46 + name_len;
        if name_end > zip_bytes.len() {
            return Err("ZIP central dir name truncated".into());
        }
        let entry_name = std::str::from_utf8(&zip_bytes[pos + 46..name_end]).unwrap_or("");
        if entry_name == target_name {
            if local_offset + 30 > zip_bytes.len() {
                return Err("ZIP local header truncated".into());
            }
            let l_name_len =
                u16::from_le_bytes(zip_bytes[local_offset + 26..local_offset + 28].try_into().unwrap())
                    as usize;
            let l_extra_len =
                u16::from_le_bytes(zip_bytes[local_offset + 28..local_offset + 30].try_into().unwrap())
                    as usize;
            let data_start = local_offset + 30 + l_name_len + l_extra_len;
            let data_end = data_start + comp_size;
            if data_end > zip_bytes.len() {
                return Err("ZIP entry data truncated".into());
            }
            let raw = &zip_bytes[data_start..data_end];
            return match method {
                0 => Ok(raw.to_vec()),
                8 => {
                    let mut dec = DeflateDecoder::new(raw);
                    let mut out = Vec::new();
                    dec.read_to_end(&mut out)
                        .map_err(|e| format!("ZIP deflate error: {e}"))?;
                    Ok(out)
                }
                other => Err(format!("unsupported ZIP compression method: {other}")),
            };
        }
        pos = name_end + extra_len + comment_len;
    }
    Err(format!("ZIP entry `{target_name}` not found"))
}

/// Converts a `.pdf` file to Markdown using available host converters (`pdftotext`, `pandoc`,
/// `python3` pypdf/fitz), falling back to a built-in pure-Rust PDF text-stream extractor.
pub fn convert_pdf_to_markdown(path: &Path) -> Result<String, String> {
    if let Ok(output) = Command::new("pdftotext").arg("-layout").arg(path).arg("-").output() {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
            if !text.trim().is_empty() {
                return Ok(text);
            }
        }
    }
    if let Some(md) = try_pandoc_to_markdown(path) {
        return Ok(md);
    }
    if let Ok(output) = Command::new("python3")
        .arg("-c")
        .arg(
            "import sys\np = sys.argv[1]\ntry:\n import fitz\n doc = fitz.open(p)\n print('\\n\\n'.join(page.get_text('text') for page in doc))\nexcept Exception:\n import pypdf\n r = pypdf.PdfReader(p)\n print('\\n\\n'.join((page.extract_text() or '') for page in r.pages))\n",
        )
        .arg(path)
        .output()
    {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
            if !text.trim().is_empty() {
                return Ok(text);
            }
        }
    }
    let bytes = std::fs::read(path).map_err(|e| format!("read pdf failed: {e}"))?;
    let extracted = extract_pdf_text_pure_rust(&bytes);
    if !extracted.trim().is_empty() {
        return Ok(extracted);
    }
    Err("could not extract text from PDF (install `pdftotext` or ensure text layer exists)".into())
}

fn try_pandoc_to_markdown(path: &Path) -> Option<String> {
    let output = Command::new("pandoc")
        .arg(path)
        .arg("-t")
        .arg("gfm")
        .output()
        .ok()?;
    if output.status.success() {
        let text = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
        if !text.trim().is_empty() {
            return Some(text);
        }
    }
    None
}

/// Lightweight pure-Rust PDF text extractor handling uncompressed and `FlateDecode` streams
/// with `BT ... ET` blocks and `Tj` / `TJ` string operators.
pub fn extract_pdf_text_pure_rust(bytes: &[u8]) -> String {
    let mut chunks: Vec<String> = Vec::new();
    let stream_marker = b"stream";
    let end_marker = b"endstream";
    let mut pos = 0;

    while let Some(rel) = bytes[pos..]
        .windows(stream_marker.len())
        .position(|w| w == stream_marker)
    {
        let start_kw = pos + rel;
        let dict_start = start_kw.saturating_sub(256);
        let dict_slice = &bytes[dict_start..start_kw];
        let is_flate = dict_slice
            .windows(b"FlateDecode".len())
            .any(|w| w == b"FlateDecode");

        let mut data_start = start_kw + stream_marker.len();
        if bytes.get(data_start) == Some(&b'\r') {
            data_start += 1;
        }
        if bytes.get(data_start) == Some(&b'\n') {
            data_start += 1;
        }
        let Some(end_rel) = bytes[data_start..]
            .windows(end_marker.len())
            .position(|w| w == end_marker)
        else {
            break;
        };
        let mut data_end = data_start + end_rel;
        while data_end > data_start && matches!(bytes[data_end - 1], b'\r' | b'\n') {
            data_end -= 1;
        }
        let raw_stream = &bytes[data_start..data_end];
        let decoded = if is_flate {
            let mut z = ZlibDecoder::new(raw_stream);
            let mut out = Vec::new();
            if z.read_to_end(&mut out).is_ok() {
                out
            } else {
                let mut d = DeflateDecoder::new(raw_stream);
                let mut out2 = Vec::new();
                let _ = d.read_to_end(&mut out2);
                out2
            }
        } else {
            raw_stream.to_vec()
        };
        let stream_text = String::from_utf8_lossy(&decoded);
        let extracted = parse_pdf_content_stream_text(&stream_text);
        if !extracted.trim().is_empty() {
            chunks.push(extracted);
        }
        pos = data_start + end_rel + end_marker.len();
    }

    chunks.join("\n\n")
}

fn parse_pdf_content_stream_text(stream: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    let bytes = stream.as_bytes();
    let mut i = 0;
    let mut current = String::new();
    let mut in_bt = false;

    while i < bytes.len() {
        if !in_bt {
            if bytes[i..].starts_with(b"BT")
                && (i == 0 || bytes[i - 1].is_ascii_whitespace())
                && bytes.get(i + 2).is_some_and(|b| b.is_ascii_whitespace())
            {
                in_bt = true;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if bytes[i..].starts_with(b"ET")
            && (bytes[i - 1].is_ascii_whitespace())
            && bytes.get(i + 2).is_none_or(|b| b.is_ascii_whitespace())
        {
            if !current.trim().is_empty() {
                lines.push(current.trim().to_string());
                current.clear();
            }
            in_bt = false;
            i += 2;
            continue;
        }
        if bytes[i] == b'(' {
            i += 1;
            let mut depth = 1usize;
            while i < bytes.len() && depth > 0 {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    let next = bytes[i + 1];
                    match next {
                        b'n' => current.push('\n'),
                        b'r' => current.push(' '),
                        b't' => current.push(' '),
                        b'(' | b')' | b'\\' => current.push(next as char),
                        _ => current.push(next as char),
                    }
                    i += 2;
                } else if bytes[i] == b'(' {
                    depth += 1;
                    current.push('(');
                    i += 1;
                } else if bytes[i] == b')' {
                    depth -= 1;
                    if depth > 0 {
                        current.push(')');
                    }
                    i += 1;
                } else {
                    let ch = bytes[i];
                    if ch >= 0x20 || ch == b'\n' || ch == b'\t' {
                        current.push(ch as char);
                    }
                    i += 1;
                }
            }
            continue;
        }
        if bytes[i..].starts_with(b"Td") || bytes[i..].starts_with(b"TD") || bytes[i..].starts_with(b"T*") {
            if !current.trim().is_empty() {
                lines.push(current.trim().to_string());
                current.clear();
            }
            i += 2;
            continue;
        }
        i += 1;
    }
    if !current.trim().is_empty() {
        lines.push(current.trim().to_string());
    }
    lines.join("\n")
}

fn convert_csv_to_markdown(csv: &str) -> String {
    let mut rows: Vec<Vec<String>> = Vec::new();
    for line in csv.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        rows.push(
            trimmed
                .split(',')
                .map(|c| c.trim().trim_matches('"').replace('|', "\\|"))
                .collect(),
        );
    }
    if rows.is_empty() {
        return String::new();
    }
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    let mut out = Vec::new();
    let header: Vec<String> = (0..cols)
        .map(|i| rows[0].get(i).cloned().unwrap_or_default())
        .collect();
    out.push(format!("| {} |", header.join(" | ")));
    out.push(format!("| {} |", vec!["---"; cols].join(" | ")));
    for row in rows.iter().skip(1) {
        let padded: Vec<String> = (0..cols)
            .map(|i| row.get(i).cloned().unwrap_or_default())
            .collect();
        out.push(format!("| {} |", padded.join(" | ")));
    }
    out.join("\n")
}

fn convert_html_to_markdown(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    let mut tag_buf = String::new();
    let mut skip_block = false;
    for ch in html.chars() {
        if ch == '<' {
            in_tag = true;
            tag_buf.clear();
            continue;
        }
        if ch == '>' && in_tag {
            in_tag = false;
            let tag = tag_buf.trim().to_ascii_lowercase();
            if tag.starts_with("script") || tag.starts_with("style") {
                skip_block = true;
            } else if tag.starts_with("/script") || tag.starts_with("/style") {
                skip_block = false;
            } else if !skip_block {
                if tag.starts_with("h1") {
                    out.push_str("\n\n# ");
                } else if tag.starts_with("h2") {
                    out.push_str("\n\n## ");
                } else if tag.starts_with("h3") {
                    out.push_str("\n\n### ");
                } else if tag.starts_with("li") {
                    out.push_str("\n- ");
                } else if tag.starts_with("p")
                    || tag.starts_with("/p")
                    || tag.starts_with("br")
                    || tag.starts_with("/div")
                    || tag.starts_with("/h")
                {
                    out.push('\n');
                }
            }
            continue;
        }
        if in_tag {
            tag_buf.push(ch);
        } else if !skip_block {
            out.push(ch);
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::{DeflateEncoder, ZlibEncoder};
    use flate2::Compression;
    use std::io::Write;

    fn build_single_file_zip(name: &str, data: &[u8]) -> Vec<u8> {
        let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
        enc.write_all(data).unwrap();
        let comp = enc.finish().unwrap();

        let mut zip = Vec::new();
        let name_b = name.as_bytes();
        // Local file header
        zip.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04]);
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&8u16.to_le_bytes()); // deflate
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u32.to_le_bytes()); // crc
        zip.extend_from_slice(&(comp.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(data.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(name_b);
        zip.extend_from_slice(&comp);

        let cd_offset = zip.len() as u32;
        // Central directory header
        zip.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02]);
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&8u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u32.to_le_bytes());
        zip.extend_from_slice(&(comp.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(data.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u32.to_le_bytes());
        zip.extend_from_slice(&0u32.to_le_bytes()); // local offset
        zip.extend_from_slice(name_b);
        let cd_size = (zip.len() as u32) - cd_offset;

        // EOCD
        zip.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&1u16.to_le_bytes());
        zip.extend_from_slice(&1u16.to_le_bytes());
        zip.extend_from_slice(&cd_size.to_le_bytes());
        zip.extend_from_slice(&cd_offset.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip
    }

    #[test]
    fn converts_docx_with_headings_bullets_and_table() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
        <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
          <w:body>
            <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Architecture Report</w:t></w:r></w:p>
            <w:p><w:r><w:t>Zero-embedding retrieval.</w:t></w:r></w:p>
            <w:p><w:pPr><w:numPr/></w:pPr><w:r><w:t>Bridge terms expand recall</w:t></w:r></w:p>
            <w:tbl>
              <w:tr><w:tc><w:p><w:r><w:t>Metric</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Value</w:t></w:r></w:p></w:tc></w:tr>
              <w:tr><w:tc><w:p><w:r><w:t>Latency</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>12ms</w:t></w:r></w:p></w:tc></w:tr>
            </w:tbl>
          </w:body>
        </w:document>"#;
        let zip = build_single_file_zip("word/document.xml", xml.as_bytes());
        let tmp = tempfile::tempdir().unwrap();
        let docx_path = tmp.path().join("spec.docx");
        std::fs::write(&docx_path, zip).unwrap();

        let md = convert_docx_to_markdown(&docx_path).unwrap();
        assert!(md.contains("# Architecture Report"));
        assert!(md.contains("Zero-embedding retrieval."));
        assert!(md.contains("- Bridge terms expand recall"));
        assert!(md.contains("| Metric | Value |"));
        assert!(md.contains("| Latency | 12ms |"));
    }

    #[test]
    fn extracts_flatedecode_pdf_text_stream() {
        let content = b"BT /F1 12 Tf 72 720 Td (Quarterly Revenue Grew 24%) Tj ET";
        let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
        z.write_all(content).unwrap();
        let compressed = z.finish().unwrap();

        let mut pdf = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.4\n1 0 obj\n<< /Filter /FlateDecode >>\nstream\n");
        pdf.extend_from_slice(&compressed);
        pdf.extend_from_slice(b"\nendstream\nendobj\n%%EOF");

        let text = extract_pdf_text_pure_rust(&pdf);
        assert!(text.contains("Quarterly Revenue Grew 24%"), "got: {text}");
    }

    #[test]
    fn scans_and_ingests_nested_source_docs_excluding_output_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path();
        std::fs::create_dir_all(ws.join("docs/sub")).unwrap();
        std::fs::create_dir_all(ws.join("reports")).unwrap();
        std::fs::write(ws.join("docs/overview.md"), "# Overview\nMain golden source.").unwrap();
        std::fs::write(ws.join("docs/sub/notes.txt"), "Supporting fact 42.").unwrap();
        std::fs::write(ws.join("reports/old-report.md"), "Ignore me").unwrap();

        let summary = scan_source_docs_summary(ws, "docs", Some("reports"));
        assert_eq!(summary.md_txt_count, 2);
        assert_eq!(summary.total_supported(), 2);

        let cfg = ResearchTicketConfig::default();
        let (docs, warnings) = discover_and_convert_docs(ws, &cfg).unwrap();
        assert!(warnings.is_empty());
        assert_eq!(docs.len(), 2);
        assert!(docs.iter().any(|d| d.rel_path == "overview.md"));
        assert!(docs.iter().any(|d| d.rel_path == "sub/notes.txt"));
        assert!(!docs.iter().any(|d| d.rel_path.contains("old-report")));
    }

    #[test]
    fn loads_sample_report_template_and_extracts_headings() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("template.md");
        std::fs::write(
            &p,
            "# Executive Summary\nBrief overview.\n## Key Findings\n- Bullet\n## Recommendations\nNext steps.\n",
        )
        .unwrap();
        let tmpl = load_sample_report_template(&p).unwrap();
        assert_eq!(tmpl.file_name, "template.md");
        assert_eq!(
            tmpl.outline_headings,
            vec!["# Executive Summary", "## Key Findings", "## Recommendations"]
        );
    }

    #[test]
    fn quality_score_threshold_and_slugify_work() {
        assert_eq!(slugify_filename("Q4 Security Audit & Roadmap!"), "q4-security-audit-roadmap");
        assert_eq!(
            ResearchQualityScores::compute_overall(90, 80, 70, Some(100)),
            85
        );
        let s = ResearchQualityScores {
            relevancy: 85,
            relevancy_notes: String::new(),
            completeness: 72,
            completeness_notes: String::new(),
            accuracy: 90,
            accuracy_notes: String::new(),
            format_adherence: None,
            format_notes: String::new(),
            overall: 82,
            passed: true,
            summary: String::new(),
            gap_analysis: String::new(),
            iteration: 1,
            timestamp_ms: 0,
        };
        assert!(s.meets_threshold(70));
        assert!(!s.meets_threshold(75));
    }

    #[test]
    fn detects_shallow_html_landing_pages_in_scan_and_ingest() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path();
        std::fs::create_dir_all(ws.join("docs")).unwrap();
        std::fs::write(
            ws.join("docs/nist-csf.html"),
            "<html><body><h1>NIST CSF</h1><p>Landing page overview link to PDF.</p></body></html>",
        )
        .unwrap();
        std::fs::write(
            ws.join("docs/sources.md"),
            "# Sources\n- https://www.nist.gov/cyberframework\n",
        )
        .unwrap();

        let summary = scan_source_docs_summary(ws, "docs", Some("reports"));
        assert_eq!(summary.html_count, 1);
        assert_eq!(summary.md_txt_count, 1);
        assert!(summary.format_badge().contains("1 .html"));
        assert!(
            summary.shallow_warning.is_some(),
            "expected shallow HTML warning during pre-submit scan"
        );

        let cfg = ResearchTicketConfig::default();
        let (docs, _) = discover_and_convert_docs(ws, &cfg).unwrap();
        let warn = assess_shallow_corpus(&docs, 4);
        assert!(
            warn.as_deref()
                .is_some_and(|w| w.contains("Shallow corpus") && w.contains("1 HTML")),
            "expected shallow corpus assessment warning, got {warn:?}"
        );

        // Rich Markdown corpus without HTML should NOT trigger a warning
        let rich_docs = vec![IngestedDocument {
            document_id: "D-1".into(),
            rel_path: "full-spec.md".into(),
            title: "Full Spec".into(),
            source_format: "md".into(),
            converted_to_md: false,
            markdown_content: "Detailed specification content. ".repeat(300),
        }];
        assert!(assess_shallow_corpus(&rich_docs, 12).is_none());
    }

    #[test]
    fn resolves_url_filenames_from_path_and_content_type() {
        assert_eq!(
            resolve_url_filename("https://example.org/docs/NIST.CSWP.29.pdf", Some("application/pdf")),
            "nist-cswp-29.pdf"
        );
        assert_eq!(
            resolve_url_filename("https://csrc.nist.gov/pubs/sp/800/30/r1/final", Some("text/html; charset=utf-8")),
            "r1-final.html"
        );
        assert_eq!(
            resolve_url_filename("https://example.org/download?id=42", Some("application/pdf")),
            "download.pdf"
        );
        assert_eq!(
            resolve_url_filename("https://example.org/spec.md", None),
            "spec.md"
        );
    }

    #[test]
    fn loads_workspace_file_preview_safely_and_blocks_traversal() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path();
        std::fs::create_dir_all(ws.join("reports")).unwrap();
        std::fs::write(
            ws.join("reports/final.md"),
            "# Executive Summary\n\nAll claims cited [P-0001].\n",
        )
        .unwrap();

        let preview = load_workspace_file_preview(ws, "reports/final.md").unwrap();
        assert!(preview.is_markdown);
        assert_eq!(preview.line_count, 3);
        assert!(!preview.truncated);
        assert!(preview.content.contains("Executive Summary"));

        assert!(load_workspace_file_preview(ws, "../etc/passwd").is_err());
        assert!(load_workspace_file_preview(ws, "/etc/passwd").is_err());
        assert!(load_workspace_file_preview(ws, "reports/missing.md").is_err());
    }
}
