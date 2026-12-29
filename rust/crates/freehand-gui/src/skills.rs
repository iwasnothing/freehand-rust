use crate::coding::{ProgrammingLanguage, TaskType};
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

fn make_preset(
    slug: &str,
    name: &str,
    description: &str,
    category: &str,
    content: &str,
) -> InstalledSkill {
    InstalledSkill {
        id: format!("preset:{slug}"),
        name: name.to_string(),
        description: description.to_string(),
        category: category.to_string(),
        source: SkillSource::Preset {
            id: slug.to_string(),
        },
        content: content.to_string(),
        resource_files: Vec::new(),
    }
}

/// Returns `true` if `skill_id` is a language-specific primary best-practice preset skill
/// (auto-managed when switching programming language in a Coding ticket).
pub fn is_language_best_practice_preset(skill_id: &str) -> bool {
    skill_id.starts_with("preset:coding-") && skill_id.ends_with("-best-practices")
}

/// Returns the primary Best Coding Practices preset skill for a specific programming language.
pub fn default_coding_skill_for_language(language: ProgrammingLanguage) -> Option<InstalledSkill> {
    match language {
        ProgrammingLanguage::Auto => None,
        ProgrammingLanguage::Rust => Some(make_preset(
            "coding-rust-best-practices",
            "Rust Best Practices",
            "Idiomatic ownership, explicit Result/thiserror error handling, zero warnings, clippy/fmt hygiene, and full cargo test coverage.",
            "Best Practice",
            "\
# Rust Best Coding Practices

- **Ownership & Borrowing**: Prefer borrowing (`&T`, `&mut T`, `&str`, `&[T]`) over unnecessary `.clone()`; keep lifetimes simple and idiomatic.
- **Error Handling**: Use `Result<T, E>` with `thiserror` or domain enums; avoid `.unwrap()` / `.expect()` in production paths (handle or propagate errors cleanly).
- **API & Persistence Safety**: Preserve existing docstrings/comments, derive standard traits (`Debug`, `Clone`, `PartialEq`, `Eq`), and use `#[serde(default)]` when adding fields to persisted structs.
- **Code Quality**: Keep functions cohesive, eliminate compiler warnings (`cargo check --tests`), and verify formatting/lints (`cargo clippy` where available).
- **Testing**: Write isolated, deterministic unit and integration tests using `tempfile` and run the full `cargo test` suite before completing.",
        )),
        ProgrammingLanguage::TypeScript => Some(make_preset(
            "coding-ts-best-practices",
            "TypeScript / JS Best Practices",
            "Strict typing without `any`, discriminated unions, explicit async error handling, clean module boundaries, and full test/typecheck verification.",
            "Best Practice",
            "\
# TypeScript / JavaScript Best Coding Practices

- **Strict Type Safety**: Avoid `any`; model state with discriminated unions, `readonly` properties, and narrow types at module boundaries.
- **Async & Error Handling**: Always handle rejected promises, validate external/parsed payloads, and avoid swallowing errors silently.
- **Modularity**: Keep pure domain logic separated from UI/I/O side effects so functions remain small, readable, and easy to unit test.
- **Verification**: Run typechecking (`tsc --noEmit`), linter if configured, and the full test suite (`npm test` / `pnpm test` / `yarn test`) with zero failing or skipped tests.",
        )),
        ProgrammingLanguage::Python => Some(make_preset(
            "coding-python-best-practices",
            "Python Best Practices",
            "PEP 8 style, full type annotations, pathlib/context-manager safety, explicit exceptions, and deterministic pytest verification.",
            "Best Practice",
            "\
# Python Best Coding Practices

- **Type Hints & Clarity**: Annotate public functions, parameters, and return types; follow PEP 8 naming and clean modular structure.
- **Resource & I/O Safety**: Use `pathlib.Path`, `with` context managers, and explicit UTF-8 encoding for all file I/O.
- **Error Handling**: Raise and catch specific exception types (never bare `except:`); validate edge cases (empty inputs, `None`, malformed records).
- **Verification**: Write isolated `pytest` / `unittest` tests using `tmp_path` fixtures and run the full test suite before completing.",
        )),
        ProgrammingLanguage::Go => Some(make_preset(
            "coding-go-best-practices",
            "Go Best Practices",
            "Idiomatic error wrapping (%w), context propagation, small interfaces, race-free concurrency, go vet, and table-driven tests.",
            "Best Practice",
            "\
# Go Best Coding Practices

- **Explicit Error Handling**: Always check and wrap returned errors with context (`fmt.Errorf(\"...: %w\", err)`); never silently ignore errors.
- **Interfaces & Packages**: Keep interfaces small and consumer-defined; avoid circular package dependencies and global mutable state.
- **Concurrency & Context**: Propagate `context.Context` for cancellation/timeouts and prevent goroutine leaks or data races.
- **Verification**: Format with `gofmt`, run `go vet ./...`, and pass the full `go test ./...` (and `-race` when supported) suite with table-driven tests.",
        )),
        ProgrammingLanguage::Java => Some(make_preset(
            "coding-java-best-practices",
            "Java / Kotlin Best Practices",
            "Immutability, null safety, clean SOLID boundaries, structured exceptions, and JUnit test suite verification.",
            "Best Practice",
            "\
# Java / Kotlin Best Coding Practices

- **Immutability & Null Safety**: Prefer `final` / `val`, `record` / `data class`, and `Optional` or nullable types instead of unchecked nulls.
- **Clean Architecture**: Keep classes cohesive with clear constructor injection and well-defined domain exceptions.
- **Resource Management**: Always use `try-with-resources` / `.use {}` for streams, files, and database connections.
- **Verification**: Write JUnit 5 unit and integration tests covering happy paths and edge cases, and pass the full `./gradlew test` or `mvn test` suite.",
        )),
        ProgrammingLanguage::Cpp => Some(make_preset(
            "coding-cpp-best-practices",
            "Modern C / C++ Best Practices",
            "RAII ownership, smart pointers, const-correctness, bounds safety, warning-free builds, and CTest/GTest verification.",
            "Best Practice",
            "\
# Modern C / C++ Best Coding Practices

- **RAII & Memory Safety**: Manage resources with RAII (`std::unique_ptr`, `std::vector`, `std::string`); avoid raw owning `new`/`delete` and buffer overflows.
- **Correctness**: Mark methods and references `const` wherever possible, check bounds/sizes, and eliminate undefined behavior and compiler warnings (`-Wall -Wextra`).
- **Build & Test Hygiene**: Keep CMake/build targets clean and self-contained, add targeted unit tests, and run the full CTest/test suite.",
        )),
        ProgrammingLanguage::CSharp => Some(make_preset(
            "coding-csharp-best-practices",
            "C# / .NET Best Practices",
            "Nullable reference safety, async/await with CancellationToken, clean DI, LINQ clarity, and dotnet test verification.",
            "Best Practice",
            "\
# C# / .NET Best Coding Practices

- **Nullability & Types**: Respect nullable reference types, use `record` types for immutable models, and validate inputs explicitly.
- **Async Hygiene**: Use `async`/`await` end-to-end (avoid `.Result` / `.Wait()` deadlocks) and pass `CancellationToken` through I/O operations.
- **Testing & Build**: Keep builds warning-free, write xUnit/NUnit/MSTest tests for new logic and edge cases, and verify `dotnet test` passes completely.",
        )),
    }
}

fn language_testing_skill(language: ProgrammingLanguage) -> Option<InstalledSkill> {
    match language {
        ProgrammingLanguage::Auto => None,
        ProgrammingLanguage::Rust => Some(make_preset(
            "coding-rust-testing",
            "Rust Testing & Verification",
            "Unit & integration tests with tempfile isolation, error-path assertions, and full `cargo test` verification.",
            "Testing",
            "\
# Rust Testing & Verification

- Add focused `#[test]` unit tests near new logic and integration tests under `tests/` for end-to-end flows.
- Use `tempfile::tempdir()` for filesystem isolation so tests never leak state or depend on host directories.
- Test both happy paths and failure modes (invalid input, persistence reopen, boundary values).
- Run `cargo test` across all affected crates and ensure zero warnings and zero ignored/failing tests.",
        )),
        ProgrammingLanguage::TypeScript => Some(make_preset(
            "coding-ts-testing",
            "TypeScript Testing & Verification",
            "Deterministic Vitest/Jest unit & integration tests, mocked network boundaries, and zero skipped specs.",
            "Testing",
            "\
# TypeScript / JavaScript Testing & Verification

- Cover every acceptance criterion with deterministic unit/integration tests (Vitest, Jest, or Node test runner).
- Mock external HTTP/clock dependencies cleanly and avoid flaky timeouts or `.skip`/`.only` left in test files.
- Verify typecheck and the entire test suite exit with status 0.",
        )),
        ProgrammingLanguage::Python => Some(make_preset(
            "coding-python-testing",
            "Python Testing (pytest)",
            "Parametrized pytest cases, tmp_path fixtures, CLI exit code assertions, and edge-case coverage.",
            "Testing",
            "\
# Python Testing (pytest)

- Use `@pytest.mark.parametrize` for boundary cases and `tmp_path` / `monkeypatch` for clean test isolation.
- Assert both return values/outputs and expected error types or non-zero CLI exit codes.
- Run the entire test suite (`pytest` or `python3 -m unittest discover`) and ensure all tests pass.",
        )),
        ProgrammingLanguage::Go => Some(make_preset(
            "coding-go-testing",
            "Go Testing & Race Detection",
            "Table-driven tests, t.TempDir() isolation, subtests, and `go test -race ./...` verification.",
            "Testing",
            "\
# Go Testing & Race Detection

- Structure unit tests as table-driven subtests (`t.Run`) covering normal, boundary, and error cases.
- Use `t.TempDir()` for temporary files and `t.Helper()` for assertion helpers.
- Run `go test ./...` (and `go test -race ./...` for concurrent code) and confirm every package passes.",
        )),
        ProgrammingLanguage::Java => Some(make_preset(
            "coding-java-testing",
            "JVM Testing (JUnit)",
            "JUnit 5 parameterized tests, isolated fixtures, and full Gradle/Maven test execution.",
            "Testing",
            "\
# JVM Testing (JUnit)

- Write JUnit 5 tests with `@ParameterizedTest` and `@TempDir` for deterministic isolation.
- Cover exception paths and contract invariants in addition to happy-path behavior.
- Run the full test suite (`./gradlew test` or `mvn test`) before finishing.",
        )),
        ProgrammingLanguage::Cpp => Some(make_preset(
            "coding-cpp-testing",
            "C / C++ Testing (CTest / GTest)",
            "Isolated CTest/GoogleTest assertions, edge-case coverage, and clean rebuild verification.",
            "Testing",
            "\
# C / C++ Testing (CTest / GTest)

- Add deterministic unit tests for each new function or class and register them in CTest / test targets.
- Check boundary sizes, null/empty inputs, and error return values.
- Rebuild cleanly and pass `ctest --output-on-failure`.",
        )),
        ProgrammingLanguage::CSharp => Some(make_preset(
            "coding-csharp-testing",
            ".NET Testing (xUnit / NUnit)",
            "Theory/Fact test coverage, async exception tests, and full `dotnet test` execution.",
            "Testing",
            "\
# .NET Testing (xUnit / NUnit)

- Add focused `[Fact]` / `[Theory]` tests covering normal behavior, null/invalid inputs, and async paths.
- Use isolated temporary paths and in-memory doubles rather than external services.
- Run `dotnet test` and confirm 100% pass rate.",
        )),
    }
}

/// Curated preset skill library for **Coding** tickets, tailored to the ticket's programming
/// language (language best practices + testing first, followed by universal coding quality skills).
pub fn coding_best_practice_presets(language: Option<ProgrammingLanguage>) -> Vec<InstalledSkill> {
    let mut skills = Vec::new();
    let mut seen = HashSet::new();
    let mut push_unique = |s: InstalledSkill| {
        if seen.insert(s.id.clone()) {
            skills.push(s);
        }
    };

    let specific = language.filter(|l| *l != ProgrammingLanguage::Auto);
    if let Some(lang) = specific {
        if let Some(bp) = default_coding_skill_for_language(lang) {
            push_unique(bp);
        }
        if let Some(ts) = language_testing_skill(lang) {
            push_unique(ts);
        }
        // Include relevant framework preset when matching the language
        for base in preset_skills() {
            let include = match lang {
                ProgrammingLanguage::Rust => base.id == "preset:rust-gpui-ui",
                ProgrammingLanguage::TypeScript => base.id == "preset:frontend-web-ui",
                _ => false,
            };
            if include {
                push_unique(base);
            }
        }
    } else {
        // Auto-detect with no detected language yet: showcase best practices for every language
        for lang in [
            ProgrammingLanguage::Rust,
            ProgrammingLanguage::TypeScript,
            ProgrammingLanguage::Python,
            ProgrammingLanguage::Go,
            ProgrammingLanguage::Java,
            ProgrammingLanguage::Cpp,
            ProgrammingLanguage::CSharp,
        ] {
            if let Some(bp) = default_coding_skill_for_language(lang) {
                push_unique(bp);
            }
        }
    }

    // Always include cross-language coding quality & workflow presets
    for base in preset_skills() {
        if matches!(
            base.id.as_str(),
            "preset:tdd-test-hardening"
                | "preset:code-review-refactor"
                | "preset:root-cause-debugging"
        ) {
            push_unique(base);
        }
    }

    skills
}

/// Returns `true` if `skill_id` is a built-in Research preset skill.
pub fn is_research_preset(skill_id: &str) -> bool {
    skill_id.starts_with("preset:research-")
}

/// Returns the default Research preset skill auto-loaded when creating a Research ticket.
pub fn default_research_skill() -> InstalledSkill {
    make_preset(
        "research-grounded-synthesis",
        "Grounded Citation Synthesis",
        "Strict golden-source grounding, inline [P-xxxx] passage citations, conflict tracking, and zero unsupported claims.",
        "Research",
        "\
# Grounded Citation & Synthesis Skill

- **Golden-Source Grounding**: Base every factual claim, metric, date, and recommendation strictly on verified passages retrieved from the SAG2 database.
- **Inline Citations**: Cite supporting passages inline using `[P-xxxx | filename]` so reviewers can verify every statement directly against the golden source.
- **Gap & Conflict Honesty**: Explicitly call out missing evidence or contradictions across source documents instead of inventing or assuming facts.
- **Clarity & Precision**: Preserve exact terminology, units, and quantitative figures from the source passages.",
    )
}

/// Returns curated Research report preset skills (auto-loaded Grounded Citation first).
pub fn research_preset_skills() -> Vec<InstalledSkill> {
    let mut skills = vec![
        default_research_skill(),
        make_preset(
            "research-executive-report",
            "Executive Research Report",
            "Decision-ready executive summary, key findings table, evidence-backed sections, recommendations, and references.",
            "Research",
            "\
# Executive Research Report Skill

- Open with a concise **Executive Summary** stating the objective, top takeaways, and overall confidence level.
- Organize body sections around decision questions with Markdown tables summarizing comparative evidence or key metrics.
- Conclude with prioritized, actionable **Recommendations** and a **References** list mapping citations back to golden-source files.",
        ),
        make_preset(
            "research-comparative-analysis",
            "Comparative Matrix Analysis",
            "Structured side-by-side comparison tables, evaluation rubrics, pros/cons, and trade-off syntheses.",
            "Research",
            "\
# Comparative & Matrix Analysis Skill

- Define consistent evaluation criteria derived from the ticket's objective and content details.
- Present a side-by-side Markdown comparison matrix citing `[P-xxxx]` passages for each cell/claim.
- Explicitly highlight trade-offs, blind spots, and conditions under which each option excels.",
        ),
        make_preset(
            "research-technical-deep-dive",
            "Technical Deep-Dive Report",
            "Architecture/mechanism breakdown, quantitative extraction, edge cases, and complete source appendix.",
            "Research",
            "\
# Technical Deep-Dive Report Skill

- Break down mechanisms, data flows, constraints, and quantitative measurements in precise technical prose.
- Include exact parameters, thresholds, schemas, or formulas quoted accurately from verified source passages.
- Append a structured **Source Evidence Index** summarizing which golden-source documents support each section.",
        ),
    ];
    for base in preset_skills() {
        if matches!(base.id.as_str(), "preset:technical-docs") {
            skills.push(base);
        }
    }
    skills
}

/// Returns `true` if `skill_id` is a built-in Data Transform preset skill.
pub fn is_data_transform_preset(skill_id: &str) -> bool {
    skill_id.starts_with("preset:data-transform-")
}

/// Returns the default Data Transform preset skill auto-loaded when creating a Data Transform ticket.
pub fn default_data_transform_skill() -> InstalledSkill {
    make_preset(
        "data-transform-dbt-v2-ducklake",
        "dbt v2.0 + DuckLake Engineering",
        "dbt v2.0 (Fusion) YAML configs, DuckDB ADBC profiles, DuckLake/Parquet catalogs, CTE layering, and strict schema tests.",
        "Data",
        "\
# dbt v2.0 + DuckLake Engineering Skill

- **dbt v2.0 Source Declarations**: In `models/staging/_sources.yml`, NEVER put file paths in `identifier:` (dbt quotes identifiers as SQL table names). Use `config: { external_location: \"<abs_or_relative_path>\" }` (e.g. `external_location: \"../data/raw/{name}.csv\"` or absolute path) and NEVER use dbt v1 top-level `meta:` (always nest under `config: { meta: ... }`).
- **Workspace-Anchored Lake & Persistent Output**: Remember `dbt` runs with CWD inside `dbt_project_dir`, so relative paths like `data/lake` resolve inside `dbt_project/data/lake`! Always use `../<output_lake_dir>` or the absolute lake path so Parquet files land in `<workspace>/<output_lake_dir>`. Persist mart outputs to Parquet (via DuckLake `+catalog_name` or a mart `post_hook: \"COPY {{ this }} TO '<abs_lake_dir>/{{ this.name }}.parquet' (FORMAT PARQUET)\"` after creating the output directory) so built data is durable and previewable.
- **Staging -> Marts Layering**: Keep `models/staging/` as views/tables focused on casting, renaming, deduplication, and `{{ source(...) }}`; keep `models/marts/` focused on business joins, aggregations, and grain keys using `{{ ref(...) }}`.
- **Strict Verification & Read-Only Raw Data**: Always validate with `dbt parse --write-index --no-write-json`, `dbt compile`, and `dbt build --target dev`. Never mutate raw data or run `--target prod` without human approval.",
    )
}

/// Returns curated Data Transform preset skills (auto-loaded dbt v2.0 + DuckLake first).
pub fn data_transform_preset_skills() -> Vec<InstalledSkill> {
    vec![
        default_data_transform_skill(),
        make_preset(
            "data-transform-sql-quality-tests",
            "SQL Data Quality & dbt Tests",
            "Generic tests (unique, not_null, accepted_values, relationships), singular assertions, and grain verification.",
            "Data",
            "\
# SQL Data Quality & dbt Tests Skill

- Define explicit primary/grain key tests (`unique` + `not_null`) on every staging and mart model in `schema.yml`.
- Encode domain constraints with `accepted_values`, foreign-key integrity with `relationships`, and custom numeric/date invariants as singular tests in `tests/`.
- Ensure every test passes under `dbt build --target dev` with zero failures.",
        ),
        make_preset(
            "data-transform-incremental-migration",
            "Incremental & Schema Migration",
            "Idempotent incremental models (`is_incremental()`, `unique_key`), safe schema evolution, and rollback-ready migrations.",
            "Data",
            "\
# Incremental & Schema Migration Skill

- For incremental models, configure `materialized='incremental'`, explicit `unique_key`, and deterministic `{% if is_incremental() %}` predicates.
- Preserve backwards compatibility on schema migrations; document any breaking column changes and flag DDL for human review.",
        ),
    ]
}

/// Returns the preset skill library appropriate for the chosen `TaskType` and programming language.
pub fn preset_skills_for_task(
    task_type: TaskType,
    language: Option<ProgrammingLanguage>,
) -> Vec<InstalledSkill> {
    match task_type {
        TaskType::Coding => coding_best_practice_presets(language),
        TaskType::Research => research_preset_skills(),
        TaskType::DataTransform => data_transform_preset_skills(),
        TaskType::General => preset_skills(),
    }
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
    found.sort_by_key(|a| a.name.to_lowercase());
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

    #[test]
    fn coding_preset_library_matches_programming_language() {
        let rust_presets = preset_skills_for_task(TaskType::Coding, Some(ProgrammingLanguage::Rust));
        assert_eq!(rust_presets[0].id, "preset:coding-rust-best-practices");
        assert!(is_language_best_practice_preset(&rust_presets[0].id));
        assert!(rust_presets.iter().any(|s| s.id == "preset:coding-rust-testing"));
        assert!(rust_presets.iter().any(|s| s.id == "preset:tdd-test-hardening"));

        let py_presets = preset_skills_for_task(TaskType::Coding, Some(ProgrammingLanguage::Python));
        assert_eq!(py_presets[0].id, "preset:coding-python-best-practices");
        assert!(py_presets.iter().any(|s| s.id == "preset:coding-python-testing"));

        let auto_presets = preset_skills_for_task(TaskType::Coding, None);
        assert!(auto_presets.iter().any(|s| s.id == "preset:coding-go-best-practices"));
        assert!(auto_presets.iter().any(|s| s.id == "preset:coding-ts-best-practices"));
        assert!(auto_presets.iter().any(|s| s.id == "preset:coding-csharp-best-practices"));

        let general_presets = preset_skills_for_task(TaskType::General, Some(ProgrammingLanguage::Rust));
        assert_eq!(general_presets, preset_skills());
    }

    #[test]
    fn data_transform_preset_skills_load_cleanly() {
        let presets = preset_skills_for_task(TaskType::DataTransform, None);
        assert!(presets.len() >= 3);
        assert_eq!(presets[0].id, "preset:data-transform-dbt-v2-ducklake");
        assert!(is_data_transform_preset(&presets[0].id));
        assert!(presets
            .iter()
            .any(|s| s.id == "preset:data-transform-sql-quality-tests"));
        assert!(presets
            .iter()
            .any(|s| s.id == "preset:data-transform-incremental-migration"));
    }
}
