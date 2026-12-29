use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const TEST_OUTPUT_MAX_CHARS: usize = 24_000;
pub const DEFAULT_TEST_TIMEOUT_SECS: u64 = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskType {
    Coding,
    Research,
    DataTransform,
    #[default]
    General,
}

impl TaskType {
    /// Ordered list of task types shown in the Create Task Ticket UI.
    pub const ALL: [TaskType; 4] = [
        TaskType::Coding,
        TaskType::Research,
        TaskType::DataTransform,
        TaskType::General,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TaskType::Coding => "Coding",
            TaskType::Research => "Research",
            TaskType::DataTransform => "Data Transform",
            TaskType::General => "General",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            TaskType::Coding => "💻",
            TaskType::Research => "🔬",
            TaskType::DataTransform => "🔄",
            TaskType::General => "📋",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            TaskType::Coding => {
                "Clone a GitHub repo, load language best-practice skills, and run all tests on evaluation."
            }
            TaskType::Research => {
                "Analyze local docs & web sources, generate a cited report, and score quality."
            }
            TaskType::DataTransform => {
                "Transform Parquet/CSV/JSON data with dbt v2.0 & DuckDB into a tested Parquet lake."
            }
            TaskType::General => {
                "Base ticket form for general workspace tasks, documentation, or custom flows."
            }
        }
    }

    pub fn accent_hex(self) -> u32 {
        match self {
            TaskType::Coding => 0x10b981,
            TaskType::Research => 0xa855f7,
            TaskType::DataTransform => 0xf59e0b,
            TaskType::General => 0x38bdf8,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgrammingLanguage {
    #[default]
    Auto,
    Rust,
    TypeScript,
    Python,
    Go,
    Java,
    Cpp,
    CSharp,
}

impl ProgrammingLanguage {
    pub const ALL: [ProgrammingLanguage; 8] = [
        ProgrammingLanguage::Auto,
        ProgrammingLanguage::Rust,
        ProgrammingLanguage::TypeScript,
        ProgrammingLanguage::Python,
        ProgrammingLanguage::Go,
        ProgrammingLanguage::Java,
        ProgrammingLanguage::Cpp,
        ProgrammingLanguage::CSharp,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ProgrammingLanguage::Auto => "Auto-detect",
            ProgrammingLanguage::Rust => "Rust",
            ProgrammingLanguage::TypeScript => "TypeScript / JS",
            ProgrammingLanguage::Python => "Python",
            ProgrammingLanguage::Go => "Go",
            ProgrammingLanguage::Java => "Java / Kotlin",
            ProgrammingLanguage::Cpp => "C / C++",
            ProgrammingLanguage::CSharp => "C# / .NET",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            ProgrammingLanguage::Auto => "Auto",
            ProgrammingLanguage::Rust => "Rust",
            ProgrammingLanguage::TypeScript => "TS/JS",
            ProgrammingLanguage::Python => "Python",
            ProgrammingLanguage::Go => "Go",
            ProgrammingLanguage::Java => "Java",
            ProgrammingLanguage::Cpp => "C/C++",
            ProgrammingLanguage::CSharp => "C#",
        }
    }

    pub fn from_github_language(name: &str) -> Option<Self> {
        let lower = name.trim().to_ascii_lowercase();
        match lower.as_str() {
            "rust" => Some(Self::Rust),
            "typescript" | "javascript" | "tsx" | "jsx" | "vue" | "svelte" => {
                Some(Self::TypeScript)
            }
            "python" | "jupyter notebook" => Some(Self::Python),
            "go" | "golang" => Some(Self::Go),
            "java" | "kotlin" | "scala" => Some(Self::Java),
            "c" | "c++" | "cpp" | "objective-c" | "objective-c++" => Some(Self::Cpp),
            "c#" | "csharp" | "f#" => Some(Self::CSharp),
            _ => None,
        }
    }

    pub fn default_test_command(self) -> Option<&'static str> {
        match self {
            ProgrammingLanguage::Auto => None,
            ProgrammingLanguage::Rust => Some("cargo test"),
            ProgrammingLanguage::TypeScript => Some("npm test"),
            ProgrammingLanguage::Python => Some("pytest"),
            ProgrammingLanguage::Go => Some("go test ./..."),
            ProgrammingLanguage::Java => Some("mvn test"),
            ProgrammingLanguage::Cpp => Some("ctest --test-dir build --output-on-failure"),
            ProgrammingLanguage::CSharp => Some("dotnet test"),
        }
    }
}

fn default_run_all_tests() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodingTicketConfig {
    #[serde(default)]
    pub repo_url: Option<String>,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub language: ProgrammingLanguage,
    #[serde(default)]
    pub detected_language: Option<ProgrammingLanguage>,
    #[serde(default = "default_run_all_tests")]
    pub run_all_tests: bool,
    #[serde(default)]
    pub test_command: Option<String>,
    #[serde(default)]
    pub repo_cloned: bool,
}

impl Default for CodingTicketConfig {
    fn default() -> Self {
        Self {
            repo_url: None,
            branch: None,
            language: ProgrammingLanguage::Auto,
            detected_language: None,
            run_all_tests: true,
            test_command: None,
            repo_cloned: false,
        }
    }
}

impl CodingTicketConfig {
    /// Returns the explicit language if chosen, otherwise the detected language (if any).
    pub fn effective_language(&self) -> Option<ProgrammingLanguage> {
        if self.language != ProgrammingLanguage::Auto {
            Some(self.language)
        } else {
            self.detected_language
        }
    }

    /// Compact `owner/repo` or repo display label for badges.
    pub fn repo_display_label(&self) -> Option<String> {
        let raw = self.repo_url.as_deref()?.trim();
        if raw.is_empty() {
            return None;
        }
        if let Ok(norm) = normalize_repo_url(raw) {
            Some(norm.display_slug)
        } else {
            Some(raw.to_string())
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestEvaluationResult {
    pub command: String,
    pub passed: bool,
    pub exit_code: i32,
    pub output: String,
    pub duration_ms: u64,
    pub timestamp_ms: u64,
    pub iteration: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedRepo {
    pub clone_url: String,
    pub display_slug: String,
    pub repo_name: String,
}

/// Validates and normalizes a GitHub repo link (HTTPS URL, SSH URL, `owner/repo` shorthand,
/// or local `file://` / git directory path) into a safe clone URL and folder name.
pub fn normalize_repo_url(raw: &str) -> Result<NormalizedRepo, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("GitHub repository URL cannot be empty.".into());
    }
    if trimmed.chars().any(|c| c.is_whitespace()) {
        return Err("Repository URL must not contain whitespace.".into());
    }
    if trimmed.starts_with('-') {
        return Err("Repository URL cannot start with '-'.".into());
    }

    // 1. Local file:// URL or existing local git path (useful for local clones & tests)
    if let Some(path_part) = trimmed.strip_prefix("file://") {
        let repo_name = extract_repo_name(path_part)?;
        return Ok(NormalizedRepo {
            clone_url: trimmed.to_string(),
            display_slug: repo_name.clone(),
            repo_name,
        });
    }
    let as_path = Path::new(trimmed);
    if (trimmed.starts_with('/') || trimmed.starts_with("./") || trimmed.starts_with("../"))
        && as_path.exists()
    {
        let repo_name = extract_repo_name(trimmed)?;
        return Ok(NormalizedRepo {
            clone_url: trimmed.to_string(),
            display_slug: repo_name.clone(),
            repo_name,
        });
    }

    // 2. SSH URL: git@github.com:owner/repo(.git)?
    if let Some(rest) = trimmed.strip_prefix("git@") {
        let Some((host, path)) = rest.split_once(':') else {
            return Err("Invalid SSH repository URL; expected git@github.com:owner/repo.git".into());
        };
        if host.is_empty() || path.is_empty() {
            return Err("Invalid SSH repository URL.".into());
        }
        let clean_path = path.trim_start_matches('/').trim_end_matches('/');
        let slug = clean_path.trim_end_matches(".git").to_string();
        let repo_name = extract_repo_name(&slug)?;
        return Ok(NormalizedRepo {
            clone_url: trimmed.to_string(),
            display_slug: slug,
            repo_name,
        });
    }

    // 3. HTTP(S) URL: https://github.com/owner/repo(.git)?
    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        let without_scheme = trimmed
            .strip_prefix("https://")
            .or_else(|| trimmed.strip_prefix("http://"))
            .unwrap_or(trimmed);
        let parts: Vec<&str> = without_scheme.split('/').filter(|s| !s.is_empty()).collect();
        if parts.len() < 3 {
            return Err(
                "Repository URL must include host, owner, and repo (e.g. https://github.com/owner/repo)."
                    .into(),
            );
        }
        let owner = parts[1];
        let raw_repo = parts[2].trim_end_matches(".git");
        let repo_name = sanitize_repo_folder_name(raw_repo)?;
        let display_slug = format!("{owner}/{repo_name}");
        // Strip extra GitHub web segments like `/tree/main` if user pasted a browser URL.
        let scheme = if trimmed.starts_with("http://") {
            "http://"
        } else {
            "https://"
        };
        let host = parts[0];
        let clone_url = if host.eq_ignore_ascii_case("github.com") {
            format!("{scheme}{host}/{owner}/{repo_name}.git")
        } else {
            trimmed.to_string()
        };
        return Ok(NormalizedRepo {
            clone_url,
            display_slug,
            repo_name,
        });
    }

    // 4. Shorthand: owner/repo
    let parts: Vec<&str> = trimmed.split('/').filter(|s| !s.is_empty()).collect();
    if parts.len() == 2 && !trimmed.contains(':') {
        let owner = parts[0];
        let raw_repo = parts[1].trim_end_matches(".git");
        if !is_valid_gh_segment(owner) {
            return Err(format!("Invalid GitHub owner name: '{owner}'"));
        }
        let repo_name = sanitize_repo_folder_name(raw_repo)?;
        return Ok(NormalizedRepo {
            clone_url: format!("https://github.com/{owner}/{repo_name}.git"),
            display_slug: format!("{owner}/{repo_name}"),
            repo_name,
        });
    }

    Err(
        "Enter a valid GitHub URL (https://github.com/owner/repo), SSH URL, or owner/repo shorthand."
            .into(),
    )
}

fn is_valid_gh_segment(seg: &str) -> bool {
    !seg.is_empty()
        && seg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn extract_repo_name(path_like: &str) -> Result<String, String> {
    let trimmed = path_like.trim_end_matches('/');
    let last = trimmed.rsplit('/').next().unwrap_or("");
    let stem = last.trim_end_matches(".git");
    sanitize_repo_folder_name(stem)
}

fn sanitize_repo_folder_name(raw: &str) -> Result<String, String> {
    let cleaned = raw.trim();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        return Err("Could not determine repository folder name from URL.".into());
    }
    if !is_valid_gh_segment(cleaned) {
        return Err(format!("Invalid repository name: '{cleaned}'"));
    }
    Ok(cleaned.to_string())
}

/// Computes the target local directory for cloning `repo_name` given the user's `base_workspace`.
///
/// - If `base_workspace` already ends with `repo_name` and is either non-existent, empty, or already a `.git` repo,
///   returns `base_workspace` directly.
/// - Otherwise returns `base_workspace.join(repo_name)`.
pub fn resolve_clone_target(base_workspace: &Path, repo_name: &str) -> PathBuf {
    let same_name = base_workspace
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case(repo_name));
    if same_name {
        return base_workspace.to_path_buf();
    }
    if base_workspace.is_dir() && is_dir_empty(base_workspace) {
        // Still nest under repo_name unless user explicitly named the folder after the repo.
        return base_workspace.join(repo_name);
    }
    base_workspace.join(repo_name)
}

fn is_dir_empty(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .map(|mut it| it.next().is_none())
        .unwrap_or(false)
}

#[derive(Debug, Clone)]
pub struct CloneOutcome {
    pub local_path: PathBuf,
    pub already_existed: bool,
    pub detected_language: Option<ProgrammingLanguage>,
    pub detected_test_command: Option<String>,
    pub summary: String,
}

/// Clones a GitHub/git repository into a local folder using safe argument-vector invocation
/// (never via a shell string). If the target folder is already a git repository, reuses it safely.
pub fn clone_repository_to_local(
    repo_url: &str,
    branch: Option<&str>,
    base_workspace: &Path,
) -> Result<CloneOutcome, String> {
    let norm = normalize_repo_url(repo_url)?;
    let target = resolve_clone_target(base_workspace, &norm.repo_name);

    let branch_clean = branch
        .map(str::trim)
        .filter(|b| !b.is_empty());
    if let Some(b) = branch_clean {
        if b.starts_with('-') || b.chars().any(|c| c.is_whitespace()) {
            return Err(format!("Invalid branch name: '{b}'"));
        }
    }

    if target.join(".git").exists() {
        let detected_language = detect_workspace_language(&target);
        let detected_test_command = detect_test_command(&target, detected_language);
        return Ok(CloneOutcome {
            local_path: target.clone(),
            already_existed: true,
            detected_language,
            detected_test_command,
            summary: format!("Using existing cloned repo at {}", target.display()),
        });
    }

    if target.exists() && !is_dir_empty(&target) {
        return Err(format!(
            "Target directory already exists and is not a git repo: {}",
            target.display()
        ));
    }

    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create parent directory {}: {e}", parent.display()))?;
    }

    let mut cmd = Command::new("git");
    cmd.arg("clone");
    if let Some(b) = branch_clean {
        cmd.arg("--branch").arg(b);
    }
    cmd.arg("--").arg(&norm.clone_url).arg(&target);
    cmd.env("GIT_TERMINAL_PROMPT", "0");

    let output = cmd
        .output()
        .map_err(|e| format!("Failed to run `git clone`: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let detail = if !stderr.is_empty() { stderr } else { stdout };
        return Err(format!(
            "git clone failed (exit {}): {}",
            output.status.code().unwrap_or(-1),
            truncate_chars(&detail, 400)
        ));
    }

    let detected_language = detect_workspace_language(&target);
    let detected_test_command = detect_test_command(&target, detected_language);
    Ok(CloneOutcome {
        local_path: target.clone(),
        already_existed: false,
        detected_language,
        detected_test_command,
        summary: format!("Cloned {} to {}", norm.display_slug, target.display()),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitHubRepoSummary {
    pub name_with_owner: String,
    pub url: String,
    pub description: String,
    pub primary_language: Option<String>,
}

/// Fetches the signed-in user's GitHub repositories via the `gh` CLI (if available and authenticated).
pub fn list_github_repos(limit: usize) -> Result<Vec<GitHubRepoSummary>, String> {
    let limit_str = limit.clamp(1, 50).to_string();
    let output = Command::new("gh")
        .args([
            "repo",
            "list",
            "--limit",
            &limit_str,
            "--json",
            "nameWithOwner,url,description,primaryLanguage",
        ])
        .output()
        .map_err(|e| {
            format!(
                "GitHub CLI (`gh`) not available ({e}). Paste any GitHub URL directly above."
            )
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "Could not list GitHub repos (run `gh auth login` or paste any GitHub URL above)."
                .into()
        } else {
            format!(
                "Could not list GitHub repos: {}. You can still paste any GitHub URL above.",
                truncate_chars(&stderr, 180)
            )
        });
    }

    let raw = String::from_utf8_lossy(&output.stdout);
    let arr: Vec<serde_json::Value> = serde_json::from_str(&raw)
        .map_err(|e| format!("Failed to parse `gh repo list` JSON: {e}"))?;

    let mut repos = Vec::with_capacity(arr.len());
    for item in arr {
        let name_with_owner = item
            .get("nameWithOwner")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let url = item
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if name_with_owner.is_empty() || url.is_empty() {
            continue;
        }
        let description = item
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let primary_language = item
            .get("primaryLanguage")
            .and_then(|v| v.get("name"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        repos.push(GitHubRepoSummary {
            name_with_owner,
            url,
            description,
            primary_language,
        });
    }
    Ok(repos)
}

/// Detects the primary programming language of a workspace directory (root and 1-level subdirs).
pub fn detect_workspace_language(workspace_dir: &Path) -> Option<ProgrammingLanguage> {
    if !workspace_dir.is_dir() {
        return None;
    }
    if let Some(lang) = detect_language_in_dir(workspace_dir) {
        return Some(lang);
    }

    // Check 1 level deep (e.g. monorepos like `./rust/Cargo.toml` or `./frontend/package.json`)
    let Ok(entries) = std::fs::read_dir(workspace_dir) else {
        return None;
    };
    let mut subdirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && !p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with('.') || n == "target" || n == "node_modules")
        })
        .collect();
    subdirs.sort();
    for dir in subdirs {
        if let Some(lang) = detect_language_in_dir(&dir) {
            return Some(lang);
        }
    }
    None
}

fn detect_language_in_dir(dir: &Path) -> Option<ProgrammingLanguage> {
    if dir.join("Cargo.toml").is_file() {
        return Some(ProgrammingLanguage::Rust);
    }
    if dir.join("go.mod").is_file() {
        return Some(ProgrammingLanguage::Go);
    }
    if dir.join("tsconfig.json").is_file() || dir.join("package.json").is_file() {
        return Some(ProgrammingLanguage::TypeScript);
    }
    if dir.join("pyproject.toml").is_file()
        || dir.join("setup.py").is_file()
        || dir.join("requirements.txt").is_file()
        || dir.join("pytest.ini").is_file()
    {
        return Some(ProgrammingLanguage::Python);
    }
    if dir.join("pom.xml").is_file()
        || dir.join("build.gradle").is_file()
        || dir.join("build.gradle.kts").is_file()
    {
        return Some(ProgrammingLanguage::Java);
    }
    if dir.join("CMakeLists.txt").is_file() || dir.join("meson.build").is_file() {
        return Some(ProgrammingLanguage::Cpp);
    }
    if has_extension_in_dir(dir, &["csproj", "sln", "fsproj"]) {
        return Some(ProgrammingLanguage::CSharp);
    }
    None
}

fn has_extension_in_dir(dir: &Path, exts: &[&str]) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        if let Some(ext) = entry.path().extension().and_then(|e| e.to_str()) {
            if exts.iter().any(|wanted| ext.eq_ignore_ascii_case(wanted)) {
                return true;
            }
        }
    }
    false
}

/// Auto-detects the most appropriate command to run all tests in `workspace_dir`.
pub fn detect_test_command(
    workspace_dir: &Path,
    preferred_language: Option<ProgrammingLanguage>,
) -> Option<String> {
    if !workspace_dir.is_dir() {
        return preferred_language
            .and_then(|l| l.default_test_command())
            .map(str::to_string);
    }

    let lang = preferred_language
        .filter(|l| *l != ProgrammingLanguage::Auto)
        .or_else(|| detect_workspace_language(workspace_dir));

    match lang {
        Some(ProgrammingLanguage::Rust) => {
            if workspace_dir.join("Cargo.toml").is_file() {
                return Some("cargo test".to_string());
            }
            if let Some(sub) = find_subdir_with_file(workspace_dir, "Cargo.toml") {
                return Some(format!("cargo test --manifest-path {sub}/Cargo.toml"));
            }
            Some("cargo test".to_string())
        }
        Some(ProgrammingLanguage::TypeScript) => {
            if workspace_dir.join("package.json").is_file() {
                return Some(detect_js_test_cmd(workspace_dir));
            }
            if let Some(sub) = find_subdir_with_file(workspace_dir, "package.json") {
                let cmd = detect_js_test_cmd(&workspace_dir.join(&sub));
                return Some(format!("cd {sub} && {cmd}"));
            }
            Some("npm test".to_string())
        }
        Some(ProgrammingLanguage::Python) => {
            if workspace_dir.join("pytest.ini").is_file()
                || workspace_dir.join("pyproject.toml").is_file()
                || workspace_dir.join("tests").is_dir()
            {
                Some(
                    "if command -v pytest >/dev/null 2>&1; then pytest; else python3 -m unittest discover; fi"
                        .to_string(),
                )
            } else {
                Some("python3 -m unittest discover".to_string())
            }
        }
        Some(ProgrammingLanguage::Go) => {
            if workspace_dir.join("go.mod").is_file() {
                Some("go test ./...".to_string())
            } else if let Some(sub) = find_subdir_with_file(workspace_dir, "go.mod") {
                Some(format!("cd {sub} && go test ./..."))
            } else {
                Some("go test ./...".to_string())
            }
        }
        Some(ProgrammingLanguage::Java) => {
            if workspace_dir.join("gradlew").is_file() {
                Some("./gradlew test".to_string())
            } else if workspace_dir.join("mvnw").is_file() {
                Some("./mvnw test".to_string())
            } else if workspace_dir.join("build.gradle").is_file()
                || workspace_dir.join("build.gradle.kts").is_file()
            {
                Some("gradle test".to_string())
            } else {
                Some("mvn test".to_string())
            }
        }
        Some(ProgrammingLanguage::Cpp) => {
            if workspace_dir.join("build").is_dir() {
                Some("ctest --test-dir build --output-on-failure".to_string())
            } else {
                Some(
                    "cmake -S . -B build && cmake --build build && ctest --test-dir build --output-on-failure"
                        .to_string(),
                )
            }
        }
        Some(ProgrammingLanguage::CSharp) => Some("dotnet test".to_string()),
        Some(ProgrammingLanguage::Auto) | None => None,
    }
}

/// Resolves the final test command for a Coding ticket (custom override wins over auto-detection).
pub fn resolve_coding_test_command(
    workspace_dir: &Path,
    coding: &CodingTicketConfig,
) -> Option<String> {
    if let Some(custom) = coding.test_command.as_deref() {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    detect_test_command(workspace_dir, coding.effective_language())
}

fn find_subdir_with_file(root: &Path, file_name: &str) -> Option<String> {
    let entries = std::fs::read_dir(root).ok()?;
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.is_dir() && p.join(file_name).is_file() {
                let name = p.file_name()?.to_string_lossy().to_string();
                if !name.starts_with('.') && name != "target" && name != "node_modules" {
                    return Some(name);
                }
            }
            None
        })
        .collect();
    names.sort();
    names.into_iter().next()
}

fn detect_js_test_cmd(dir: &Path) -> String {
    if dir.join("pnpm-lock.yaml").is_file() {
        "pnpm test".to_string()
    } else if dir.join("yarn.lock").is_file() {
        "yarn test".to_string()
    } else {
        "npm test".to_string()
    }
}

/// Executes the full test suite command inside `workspace_dir` and returns a structured
/// `TestEvaluationResult` with exact exit code, pass/fail status, duration, and captured output.
pub fn run_test_suite(
    workspace_dir: &Path,
    command: &str,
    timeout_secs: u64,
    out_file: &Path,
    iteration: u32,
) -> TestEvaluationResult {
    let ts = crate::model::now_ms();
    let start = Instant::now();

    if let Some(parent) = out_file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let file = match File::create(out_file) {
        Ok(mut f) => {
            let _ = writeln!(f, "$ {command}");
            let _ = f.flush();
            f
        }
        Err(err) => {
            return TestEvaluationResult {
                command: command.to_string(),
                passed: false,
                exit_code: -1,
                output: format!("Failed to create test output log: {err}"),
                duration_ms: start.elapsed().as_millis() as u64,
                timestamp_ms: ts,
                iteration,
            };
        }
    };
    let stderr_file = match file.try_clone() {
        Ok(f) => f,
        Err(err) => {
            return TestEvaluationResult {
                command: command.to_string(),
                passed: false,
                exit_code: -1,
                output: format!("Failed to clone output handle: {err}"),
                duration_ms: start.elapsed().as_millis() as u64,
                timestamp_ms: ts,
                iteration,
            };
        }
    };

    let mut cmd = Command::new("bash");
    cmd.arg("-lc")
        .arg(command)
        .current_dir(workspace_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::from(file))
        .stderr(Stdio::from(stderr_file));

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => {
            return TestEvaluationResult {
                command: command.to_string(),
                passed: false,
                exit_code: -1,
                output: format!("Failed to spawn test runner: {err}"),
                duration_ms: start.elapsed().as_millis() as u64,
                timestamp_ms: ts,
                iteration,
            };
        }
    };

    let deadline = Duration::from_secs(timeout_secs.max(1));
    let mut timed_out = false;
    let exit_code = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code().unwrap_or(-1),
            Ok(None) => {
                if start.elapsed() >= deadline {
                    timed_out = true;
                    #[cfg(unix)]
                    unsafe {
                        libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL);
                    }
                    #[cfg(not(unix))]
                    let _ = child.kill();
                    let _ = child.wait();
                    break -9;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => break -1,
        }
    };

    let duration_ms = start.elapsed().as_millis() as u64;
    let raw = std::fs::read(out_file).unwrap_or_default();
    let text = String::from_utf8_lossy(&raw);
    let header = format!("$ {command}\n");
    let body = text.strip_prefix(&header).unwrap_or(&text).trim();
    let mut shown = truncate_chars(body, TEST_OUTPUT_MAX_CHARS);
    if timed_out {
        if !shown.is_empty() {
            shown.push('\n');
        }
        shown.push_str(&format!("[test suite timed out after {timeout_secs}s]"));
    }

    TestEvaluationResult {
        command: command.to_string(),
        passed: !timed_out && exit_code == 0,
        exit_code,
        output: shown,
        duration_ms,
        timestamp_ms: ts,
        iteration,
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}… [truncated]")
    } else {
        head
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn normalizes_github_urls_and_shorthand() {
        let https = normalize_repo_url("https://github.com/octocat/hello-world").unwrap();
        assert_eq!(https.clone_url, "https://github.com/octocat/hello-world.git");
        assert_eq!(https.display_slug, "octocat/hello-world");
        assert_eq!(https.repo_name, "hello-world");

        let browser_url =
            normalize_repo_url("https://github.com/octocat/hello-world/tree/main").unwrap();
        assert_eq!(
            browser_url.clone_url,
            "https://github.com/octocat/hello-world.git"
        );
        assert_eq!(browser_url.repo_name, "hello-world");

        let short = normalize_repo_url("iwasnothing/freehand-rust").unwrap();
        assert_eq!(
            short.clone_url,
            "https://github.com/iwasnothing/freehand-rust.git"
        );
        assert_eq!(short.display_slug, "iwasnothing/freehand-rust");
        assert_eq!(short.repo_name, "freehand-rust");

        let ssh = normalize_repo_url("git@github.com:rust-lang/cargo.git").unwrap();
        assert_eq!(ssh.clone_url, "git@github.com:rust-lang/cargo.git");
        assert_eq!(ssh.display_slug, "rust-lang/cargo");
        assert_eq!(ssh.repo_name, "cargo");

        assert!(normalize_repo_url("not a valid url").is_err());
        assert!(normalize_repo_url("--upload-pack=evil").is_err());
        assert!(normalize_repo_url("https://github.com/only-owner").is_err());
    }

    #[test]
    fn detects_workspace_language_and_test_commands() {
        let tmp = tempdir().unwrap();

        let rust_ws = tmp.path().join("rust-app");
        std::fs::create_dir_all(&rust_ws).unwrap();
        std::fs::write(rust_ws.join("Cargo.toml"), "[package]\nname = \"app\"\n").unwrap();
        assert_eq!(
            detect_workspace_language(&rust_ws),
            Some(ProgrammingLanguage::Rust)
        );
        assert_eq!(
            detect_test_command(&rust_ws, None).as_deref(),
            Some("cargo test")
        );

        let nested_rust = tmp.path().join("monorepo");
        std::fs::create_dir_all(nested_rust.join("rust")).unwrap();
        std::fs::write(nested_rust.join("rust/Cargo.toml"), "[workspace]\n").unwrap();
        assert_eq!(
            detect_workspace_language(&nested_rust),
            Some(ProgrammingLanguage::Rust)
        );
        assert_eq!(
            detect_test_command(&nested_rust, None).as_deref(),
            Some("cargo test --manifest-path rust/Cargo.toml")
        );

        let py_ws = tmp.path().join("py-app");
        std::fs::create_dir_all(&py_ws).unwrap();
        std::fs::write(py_ws.join("pyproject.toml"), "[project]\nname='x'\n").unwrap();
        assert_eq!(
            detect_workspace_language(&py_ws),
            Some(ProgrammingLanguage::Python)
        );
        assert!(detect_test_command(&py_ws, None)
            .unwrap()
            .contains("pytest"));

        let go_ws = tmp.path().join("go-app");
        std::fs::create_dir_all(&go_ws).unwrap();
        std::fs::write(go_ws.join("go.mod"), "module example.com/app\n").unwrap();
        assert_eq!(
            detect_workspace_language(&go_ws),
            Some(ProgrammingLanguage::Go)
        );
        assert_eq!(
            detect_test_command(&go_ws, None).as_deref(),
            Some("go test ./...")
        );

        let ts_ws = tmp.path().join("ts-app");
        std::fs::create_dir_all(&ts_ws).unwrap();
        std::fs::write(ts_ws.join("package.json"), "{}").unwrap();
        std::fs::write(ts_ws.join("pnpm-lock.yaml"), "").unwrap();
        assert_eq!(
            detect_workspace_language(&ts_ws),
            Some(ProgrammingLanguage::TypeScript)
        );
        assert_eq!(
            detect_test_command(&ts_ws, None).as_deref(),
            Some("pnpm test")
        );
    }

    #[test]
    fn clones_real_local_git_repository_and_detects_language() {
        let tmp = tempdir().unwrap();
        let origin = tmp.path().join("sample-go-repo");
        std::fs::create_dir_all(&origin).unwrap();
        std::fs::write(origin.join("go.mod"), "module example.com/sample\n\ngo 1.21\n").unwrap();

        let status = Command::new("git")
            .args(["init", "-q"])
            .current_dir(&origin)
            .status()
            .unwrap();
        assert!(status.success());
        Command::new("git")
            .args(["config", "user.email", "test@example.com"])
            .current_dir(&origin)
            .status()
            .unwrap();
        Command::new("git")
            .args(["config", "user.name", "Test User"])
            .current_dir(&origin)
            .status()
            .unwrap();
        Command::new("git")
            .args(["add", "."])
            .current_dir(&origin)
            .status()
            .unwrap();
        Command::new("git")
            .args(["commit", "-q", "-m", "initial"])
            .current_dir(&origin)
            .status()
            .unwrap();

        let dest_parent = tmp.path().join("workspaces");
        std::fs::create_dir_all(&dest_parent).unwrap();
        let url = format!("file://{}", origin.display());
        let outcome = clone_repository_to_local(&url, None, &dest_parent).unwrap();
        assert!(!outcome.already_existed);
        assert_eq!(outcome.local_path, dest_parent.join("sample-go-repo"));
        assert!(outcome.local_path.join(".git").exists());
        assert_eq!(outcome.detected_language, Some(ProgrammingLanguage::Go));
        assert_eq!(
            outcome.detected_test_command.as_deref(),
            Some("go test ./...")
        );

        // Second clone call reuses existing repo cleanly
        let reused = clone_repository_to_local(&url, None, &dest_parent).unwrap();
        assert!(reused.already_existed);
        assert_eq!(reused.local_path, outcome.local_path);
    }

    #[test]
    fn runs_test_suite_and_captures_pass_and_fail() {
        let tmp = tempdir().unwrap();
        let log_pass = tmp.path().join("pass.log");
        let res_pass = run_test_suite(tmp.path(), "echo 'all 5 tests passed'", 15, &log_pass, 1);
        assert!(res_pass.passed);
        assert_eq!(res_pass.exit_code, 0);
        assert!(res_pass.output.contains("all 5 tests passed"));

        let log_fail = tmp.path().join("fail.log");
        let res_fail = run_test_suite(
            tmp.path(),
            "echo 'FAIL: test_edge_case' >&2; exit 2",
            15,
            &log_fail,
            2,
        );
        assert!(!res_fail.passed);
        assert_eq!(res_fail.exit_code, 2);
        assert!(res_fail.output.contains("FAIL: test_edge_case"));
    }
}
