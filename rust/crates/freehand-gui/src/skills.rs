use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const MAX_SKILL_BYTES: usize = 128 * 1024;
const MAX_RESOURCE_FILES: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillSource {
    Preset { id: String },
    Workspace { path: PathBuf },
    LocalFile { path: PathBuf },
    LocalFolder { path: PathBuf },
}

impl SkillSource {
    pub fn badge_label(&self) -> &'static str {
        match self {
            SkillSource::Preset { .. } => "Preset",
            SkillSource::Workspace { .. } => "Workspace",
            SkillSource::LocalFile { .. } => "File",
            SkillSource::LocalFolder { .. } => "Folder",
        }
    }

    pub fn icon(&self) -> &'static str {
        match self {
            SkillSource::Preset { .. } => "⚡",
            SkillSource::Workspace { .. } => "📦",
            SkillSource::LocalFile { .. } => "📄",
            SkillSource::LocalFolder { .. } => "📁",
        }
    }

    pub fn path(&self) -> Option<&Path> {
        match self {
            SkillSource::Preset { .. } => None,
            SkillSource::Workspace { path }
            | SkillSource::LocalFile { path }
            | SkillSource::LocalFolder { path } => Some(path.as_path()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledSkill {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub source: SkillSource,
    /// Full Markdown instructions (with frontmatter stripped) snapshotted at creation time.
    pub content: String,
    /// Companion resource paths (e.g., `scripts/run.sh`, `references/guide.md`) for folder skills.
    #[serde(default)]
    pub resource_files: Vec<String>,
}

/// Curated built-in preset skill library ready for 1-click installation.
pub fn preset_skills() -> Vec<InstalledSkill> {
    vec![
        InstalledSkill {
            id: "preset:rust-engineering".into(),
            name: "Rust Engineering".into(),
            description: "Idiomatic Rust, cargo check/clippy/test verification, clean error handling, and zero warnings.".into(),
            category: "Language".into(),
            source: SkillSource::Preset {
                id: "rust-engineering".into(),
            },
            content: "\
# Rust Engineering Skill

- Write idiomatic, safe Rust using explicit error handling (`Result`, `thiserror` / `anyhow`) and avoid unnecessary `.unwrap()` in production paths.
- Keep public APIs clean, preserve existing docstrings/comments, and maintain backwards-compatible `serde` deserialization (`#[serde(default)]`) when extending persisted structs.
- Always verify changes with `cargo test` and `cargo check --tests` (and fix all compiler warnings before finishing).
- Add focused unit or integration tests for new logic and edge cases."
                .into(),
            resource_files: Vec::new(),
        },
        InstalledSkill {
            id: "preset:rust-gpui-ui".into(),
            name: "Rust GPUI Desktop UI".into(),
            description: "Idiomatic GPUI desktop views using Render, Entity<T>, cx.notify(), Tailwind-style div() builders, and scroll-safe flex layouts.".into(),
            category: "UI".into(),
            source: SkillSource::Preset {
                id: "rust-gpui-ui".into(),
            },
            content: "\
# Rust GPUI Desktop UI Skill

- Use current `gpui` APIs (`Render::render(&mut self, window: &mut Window, cx: &mut Context<Self>)`, `Entity<T>`, `cx.new(...)`, `cx.notify()`, `cx.listener(...)`).
- Never use deprecated `ViewContext` / `WindowContext` patterns.
- Compose layouts with GPUI Tailwind-style `div()` builders; add `.min_h_0()` on scrollable flex children and `.flex_shrink_0()` on headers, footers, and rows inside `overflow_y_scroll()` containers so content never clips or overlaps.
- Call `cx.stop_propagation()` and `.occlude()` on modal dialogs/overlays to prevent click-through to elements behind them.
- Render Markdown content via `render_markdown` / `render_inline_markdown` rather than raw text."
                .into(),
            resource_files: Vec::new(),
        },
        InstalledSkill {
            id: "preset:frontend-web-ui".into(),
            name: "Frontend & Web UI".into(),
            description: "Semantic HTML/CSS/TypeScript, responsive layouts, accessible controls, and clean visual hierarchy.".into(),
            category: "UI".into(),
            source: SkillSource::Preset {
                id: "frontend-web-ui".into(),
            },
            content: "\
# Frontend & Web UI Skill

- Use semantic HTML elements, clear visual hierarchy, consistent spacing, and accessible labels/focus states.
- Ensure responsive behavior across desktop and narrow viewports without horizontal overflow or overlapping controls.
- Keep state transitions predictable, handle loading/empty/error states explicitly, and verify build/lint/tests pass cleanly."
                .into(),
            resource_files: Vec::new(),
        },
        InstalledSkill {
            id: "preset:python-data-cli".into(),
            name: "Python & Data CLI".into(),
            description: "Clean Python 3 with type hints, safe CSV/JSON/file I/O, deterministic CLI flags, and pytest verification.".into(),
            category: "Language".into(),
            source: SkillSource::Preset {
                id: "python-data-cli".into(),
            },
            content: "\
# Python & Data CLI Skill

- Write clean Python 3 with type annotations, clear CLI argument parsing (`argparse` / `click`), and proper non-zero exit codes on errors.
- Handle UTF-8 encoding, empty inputs, malformed rows, and missing files gracefully with actionable error messages.
- Verify behavior with automated `pytest` or `unittest` checks covering both happy paths and edge cases."
                .into(),
            resource_files: Vec::new(),
        },
        InstalledSkill {
            id: "preset:tdd-test-hardening".into(),
            name: "TDD & Test Hardening".into(),
            description: "Write failing tests first, cover boundary/error cases, and verify deterministic regression coverage.".into(),
            category: "Quality".into(),
            source: SkillSource::Preset {
                id: "tdd-test-hardening".into(),
            },
            content: "\
# TDD & Test Hardening Skill

- Start by writing or updating tests that capture every acceptance criterion and key edge cases (empty inputs, invalid data, persistence/reopen, error paths).
- Make tests fast, isolated (using temporary directories), and deterministic with no flaky sleeps or external network dependencies.
- Run the full relevant test suite and report exact pass/fail counts in your completion summary."
                .into(),
            resource_files: Vec::new(),
        },
        InstalledSkill {
            id: "preset:code-review-refactor".into(),
            name: "Code Review & Refactoring".into(),
            description: "Small, behavior-preserving refactors with clear separation of concerns and before/after test verification.".into(),
            category: "Quality".into(),
            source: SkillSource::Preset {
                id: "code-review-refactor".into(),
            },
            content: "\
# Code Review & Refactoring Skill

- Inspect existing callers and tests before modifying any signature or module boundary.
- Keep refactors minimal, cohesive, and behavior-preserving unless a bug fix is explicitly requested.
- Eliminate dead code and duplication without introducing speculative abstractions; run tests before and after refactoring."
                .into(),
            resource_files: Vec::new(),
        },
        InstalledSkill {
            id: "preset:root-cause-debugging".into(),
            name: "Root Cause Debugging".into(),
            description: "Reproduce first, isolate the true root cause, fix cleanly, and lock in a regression test.".into(),
            category: "Workflow".into(),
            source: SkillSource::Preset {
                id: "root-cause-debugging".into(),
            },
            content: "\
# Root Cause Debugging Skill

- Reproduce the bug deterministically before editing code.
- Trace the exact data/control flow to identify the root cause rather than applying a superficial workaround.
- Implement the minimal fix at the source of the bug and add a regression test that would have failed before the fix."
                .into(),
            resource_files: Vec::new(),
        },
        InstalledSkill {
            id: "preset:technical-docs".into(),
            name: "Technical Docs & API Spec".into(),
            description: "Concise, accurate README, architecture, and API documentation grounded in actual code symbols.".into(),
            category: "Docs".into(),
            source: SkillSource::Preset {
                id: "technical-docs".into(),
            },
            content: "\
# Technical Docs & API Spec Skill

- Ground every file path, CLI flag, config key, and symbol name in the actual codebase (never guess or invent APIs).
- Structure docs with a brief overview, quick-start/usage examples, configuration reference, and troubleshooting notes.
- Keep Markdown well-formatted with fenced code blocks, tables where helpful, and clear headings."
                .into(),
            resource_files: Vec::new(),
        },
    ]
}

/// Discovers skills inside standard workspace skill directories:
/// `<ws>/skills`, `<ws>/.agents/skills`, and `<ws>/.freehand/skills`.
pub fn discover_workspace_skills(workspace_dir: &Path) -> Vec<InstalledSkill> {
    if !workspace_dir.is_dir() {
        return Vec::new();
    }
    let mut found = Vec::new();
    let mut seen_ids = HashSet::new();

    for rel in [".agents/skills", ".freehand/skills", "skills"] {
        let dir = workspace_dir.join(rel);
        if !dir.is_dir() {
            continue;
        }
        if let Ok(skills) = load_skills_from_dir(&dir, true) {
            for mut s in skills {
                if seen_ids.insert(s.id.clone()) {
                    let p = s
                        .source
                        .path()
                        .map(Path::to_path_buf)
                        .unwrap_or_else(|| dir.clone());
                    s.source = SkillSource::Workspace { path: p };
                    if s.category.is_empty() || s.category == "Custom" {
                        s.category = "Workspace".into();
                    }
                    found.push(s);
                }
            }
        }
    }
    found.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    found
}

/// Loads one or more skills from a local file (`SKILL.md`, `skills.md`, `*.md`) or folder.
///
/// - If `path` is a file, loads it as a single `SkillSource::LocalFile`.
/// - If `path` is a folder containing a primary `SKILL.md` / `skills.md`, loads it as a single
///   `SkillSource::LocalFolder` and indexes companion resource files.
/// - If `path` is a parent folder containing multiple skill subdirectories or `.md` files, loads all
///   discovered skills inside it.
pub fn load_skills_from_path(path: &Path) -> Result<Vec<InstalledSkill>, String> {
    if !path.exists() {
        return Err(format!("Skill path does not exist: {}", path.display()));
    }
    if path.is_file() {
        let skill = load_single_skill_file(path, SkillSource::LocalFile { path: path.to_path_buf() }, Vec::new())?;
        return Ok(vec![skill]);
    }
    if path.is_dir() {
        return load_skills_from_dir(path, false);
    }
    Err(format!(
        "Unsupported skill path (not a file or directory): {}",
        path.display()
    ))
}

fn load_skills_from_dir(dir: &Path, is_workspace: bool) -> Result<Vec<InstalledSkill>, String> {
    // Case 1: Single skill folder containing SKILL.md / skills.md at root
    if let Some(primary) = find_primary_skill_file(dir) {
        let resources = collect_companion_resources(dir, &primary);
        let source = if is_workspace {
            SkillSource::Workspace {
                path: dir.to_path_buf(),
            }
        } else {
            SkillSource::LocalFolder {
                path: dir.to_path_buf(),
            }
        };
        let skill = load_single_skill_file(&primary, source, resources)?;
        return Ok(vec![skill]);
    }

    // Case 2: Collection folder containing child skill folders or standalone .md files
    let entries = std::fs::read_dir(dir)
        .map_err(|e| format!("Failed to read folder {}: {e}", dir.display()))?;
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();

    let mut skills = Vec::new();
    for p in paths {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if name.starts_with('.') {
            continue;
        }
        if p.is_dir() {
            if let Some(primary) = find_primary_skill_file(&p) {
                let resources = collect_companion_resources(&p, &primary);
                let source = if is_workspace {
                    SkillSource::Workspace { path: p.clone() }
                } else {
                    SkillSource::LocalFolder { path: p.clone() }
                };
                if let Ok(skill) = load_single_skill_file(&primary, source, resources) {
                    skills.push(skill);
                }
            }
        } else if p.is_file() && is_markdown_file(&p) {
            let source = if is_workspace {
                SkillSource::Workspace { path: p.clone() }
            } else {
                SkillSource::LocalFile { path: p.clone() }
            };
            if let Ok(skill) = load_single_skill_file(&p, source, Vec::new()) {
                skills.push(skill);
            }
        }
    }

    if skills.is_empty() {
        return Err(format!(
            "No SKILL.md, skills.md, or Markdown skill files found in {}",
            dir.display()
        ));
    }
    Ok(skills)
}

fn find_primary_skill_file(dir: &Path) -> Option<PathBuf> {
    let candidates = ["SKILL.md", "skill.md", "skills.md", "SKILLS.md"];
    for name in candidates {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn is_markdown_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "md" | "markdown" | "txt"))
}

fn collect_companion_resources(dir: &Path, primary_file: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&cur) else {
            continue;
        };
        let mut children: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        children.sort();
        for p in children {
            if out.len() >= MAX_RESOURCE_FILES {
                return out;
            }
            if p == primary_file {
                continue;
            }
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if name.starts_with('.') {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
            } else if p.is_file() {
                if let Ok(rel) = p.strip_prefix(dir) {
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
    }
    out.sort();
    out
}

fn load_single_skill_file(
    file_path: &Path,
    source: SkillSource,
    resource_files: Vec<String>,
) -> Result<InstalledSkill, String> {
    let meta = std::fs::metadata(file_path)
        .map_err(|e| format!("Failed to read {}: {e}", file_path.display()))?;
    if meta.len() as usize > MAX_SKILL_BYTES {
        return Err(format!(
            "Skill file {} is too large ({} bytes; max {} KB)",
            file_path.display(),
            meta.len(),
            MAX_SKILL_BYTES / 1024
        ));
    }
    let raw = std::fs::read_to_string(file_path)
        .map_err(|e| format!("Failed to read {}: {e}", file_path.display()))?;
    if raw.trim().is_empty() {
        return Err(format!("Skill file {} is empty", file_path.display()));
    }

    let (fm, body) = parse_frontmatter(&raw);
    let fallback_name = fallback_skill_name(file_path, &source, &body);
    let name = fm.name.filter(|s| !s.is_empty()).unwrap_or(fallback_name);
    let description = fm
        .description
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| first_summary_line(&body));
    let category = fm
        .category
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Custom".into());

    let canonical_key = source
        .path()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| name.clone());
    let id = format!("local:{canonical_key}");

    Ok(InstalledSkill {
        id,
        name,
        description,
        category,
        source,
        content: body.trim().to_string(),
        resource_files,
    })
}

#[derive(Debug, Default)]
pub struct SkillFrontmatter {
    pub name: Option<String>,
    pub description: Option<String>,
    pub category: Option<String>,
}

/// Parses lightweight YAML frontmatter (`--- ... ---`) at the top of a Markdown skill file.
pub fn parse_frontmatter(raw: &str) -> (SkillFrontmatter, String) {
    let normalized = raw.replace("\r\n", "\n");
    let Some(rest) = normalized.strip_prefix("---\n") else {
        return (SkillFrontmatter::default(), normalized);
    };
    let Some(end_idx) = rest.find("\n---\n").or_else(|| {
        rest.strip_suffix("\n---")
            .map(|prefix| prefix.len())
    }) else {
        return (SkillFrontmatter::default(), normalized);
    };

    let header = &rest[..end_idx];
    let body_start = (end_idx + "\n---\n".len()).min(rest.len());
    let body = rest[body_start..].to_string();

    let mut fm = SkillFrontmatter::default();
    for line in header.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .trim()
                .to_string();
            if val.is_empty() {
                continue;
            }
            match key.as_str() {
                "name" | "title" => fm.name = Some(val),
                "description" | "summary" => fm.description = Some(val),
                "category" | "tag" => fm.category = Some(val),
                _ => {}
            }
        }
    }
    (fm, body)
}

fn fallback_skill_name(file_path: &Path, source: &SkillSource, body: &str) -> String {
    // 1. Prefer first Markdown H1 heading if present
    for line in body.lines() {
        let trimmed = line.trim();
        if let Some(h) = trimmed.strip_prefix("# ") {
            let h = h.trim();
            if !h.is_empty() {
                return h.to_string();
            }
        }
    }
    // 2. If loaded from a folder, use folder name
    if let SkillSource::LocalFolder { path } | SkillSource::Workspace { path } = source {
        if path.is_dir() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                return name.to_string();
            }
        }
    }
    // 3. Fallback to file stem
    file_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("custom-skill")
        .to_string()
}

fn first_summary_line(body: &str) -> String {
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("```") {
            continue;
        }
        let clean = trimmed
            .trim_start_matches("- ")
            .trim_start_matches("* ")
            .trim();
        if !clean.is_empty() {
            let mut chars = clean.chars();
            let short: String = chars.by_ref().take(140).collect();
            return if chars.next().is_some() {
                format!("{short}…")
            } else {
                short
            };
        }
    }
    "Custom local skill instructions.".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn preset_library_is_valid_and_unique() {
        let presets = preset_skills();
        assert!(presets.len() >= 6);
        let mut ids = HashSet::new();
        for s in &presets {
            assert!(ids.insert(s.id.clone()), "duplicate preset id {}", s.id);
            assert!(!s.name.trim().is_empty());
            assert!(!s.description.trim().is_empty());
            assert!(!s.content.trim().is_empty());
            assert!(!s.category.trim().is_empty());
        }
    }

    #[test]
    fn loads_single_markdown_file_with_frontmatter() {
        let tmp = tempdir().unwrap();
        let file = tmp.path().join("skills.md");
        std::fs::write(
            &file,
            "---\nname: sql-migration\ndescription: Safe SQLite migrations\ncategory: Database\n---\n# SQL Migration\nAlways wrap DDL in transactions.\n",
        )
        .unwrap();

        let loaded = load_skills_from_path(&file).unwrap();
        assert_eq!(loaded.len(), 1);
        let s = &loaded[0];
        assert_eq!(s.name, "sql-migration");
        assert_eq!(s.description, "Safe SQLite migrations");
        assert_eq!(s.category, "Database");
        assert!(matches!(s.source, SkillSource::LocalFile { .. }));
        assert!(s.content.contains("Always wrap DDL in transactions."));
        assert!(!s.content.contains("name: sql-migration"));
    }

    #[test]
    fn loads_skill_folder_with_companion_resources() {
        let tmp = tempdir().unwrap();
        let skill_dir = tmp.path().join("deploy-helper");
        std::fs::create_dir_all(skill_dir.join("scripts")).unwrap();
        std::fs::create_dir_all(skill_dir.join("references")).unwrap();
        std::fs::write(
            skill_dir.join("SKILL.md"),
            "# Deploy Helper\nRun `scripts/check.sh` before deploying.\n",
        )
        .unwrap();
        std::fs::write(skill_dir.join("scripts/check.sh"), "#!/bin/sh\necho ok\n").unwrap();
        std::fs::write(skill_dir.join("references/checklist.md"), "- Verify staging\n").unwrap();

        let loaded = load_skills_from_path(&skill_dir).unwrap();
        assert_eq!(loaded.len(), 1);
        let s = &loaded[0];
        assert_eq!(s.name, "Deploy Helper");
        assert!(matches!(s.source, SkillSource::LocalFolder { .. }));
        assert_eq!(
            s.resource_files,
            vec!["references/checklist.md", "scripts/check.sh"]
        );
    }

    #[test]
    fn loads_multi_skill_collection_folder_and_workspace_discovery() {
        let tmp = tempdir().unwrap();
        let ws = tmp.path().join("repo");
        std::fs::create_dir_all(ws.join(".agents/skills/alpha")).unwrap();
        std::fs::create_dir_all(ws.join("skills")).unwrap();
        std::fs::write(
            ws.join(".agents/skills/alpha/SKILL.md"),
            "---\nname: alpha-skill\ndescription: Alpha workflow\n---\nDo alpha.\n",
        )
        .unwrap();
        std::fs::write(
            ws.join("skills/beta.md"),
            "# Beta Guide\nFollow beta rules.\n",
        )
        .unwrap();

        let discovered = discover_workspace_skills(&ws);
        assert_eq!(discovered.len(), 2);
        assert!(discovered.iter().any(|s| s.name == "alpha-skill"));
        assert!(discovered.iter().any(|s| s.name == "Beta Guide"));

        // Direct load of parent folder also finds all skills inside it
        let from_parent = load_skills_from_path(&ws.join(".agents/skills")).unwrap();
        assert_eq!(from_parent.len(), 1);
        assert_eq!(from_parent[0].name, "alpha-skill");
    }
}
