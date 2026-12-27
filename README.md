# freehand-rust

An idiomatic Rust port of [`microsoft/FreeHand`](https://github.com/microsoft/FreeHand) built with **Graphify** knowledge graphs, **Spec-Driven Development (SDD)**, **black-box golden conformance fixtures**, **property-based testing**, and a native **GPUI Kanban Agent Desktop UI** (`freehand-gui`).

> **Upstream Pin**: [`microsoft/FreeHand`](https://github.com/microsoft/FreeHand) `v0.1.6` @ `200c7d95865d81901c6dc2d9a33a64de433e7803` (see [`UPSTREAM_PIN.json`](UPSTREAM_PIN.json)).

## Overview

Freehand is an agent harness that leaves the decisions to the model—exposing a minimal system prompt (`assets/prompt.md`), a single `bash` tool, and direct model-managed context (`transcript.json`). `freehand-rust` preserves Freehand's external behavioral contracts (on-disk state/auth schemas, provider wire protocols, MCP client/daemon, loopback web server, CLI, and ACP v1 JSON-RPC) in a modular Rust Cargo workspace, and extends it with an autonomous multi-agent **Kanban Desktop UI** (`freehand-gui`) featuring long-term memory (`grit-core`), independent agent review, per-ticket skills, and AI-assisted ticket authoring.

## Architecture & Workspace Layout

```text
freehand-rust/
├── UPSTREAM_PIN.json        # Pinned upstream repo, commit SHA, version, and graph stats
├── UI-design.md             # Kanban Agent UI architecture & workflow design
├── memory-design.md         # Persistent bitemporal long-term memory design (grit-core)
├── skills/                  # Local reusable agent skills (e.g. gpui-skills.md)
├── graphify-out/            # Graphify knowledge graph (GRAPH_REPORT.md, graph.json)
├── assets/                  # Verbatim static assets (prompt.md, model metadata/icons, web/*)
├── sdd/                     # Modular SDD specifications (00–05), JSON schemas, test specs & tasks
│   ├── 00-overview-and-scope.md
│   ├── 01-schemas-auth-session-metadata.md
│   ├── 02-agent-loop-bash-compaction-snapshots.md
│   ├── 03-providers-mcp-workbench-io.md
│   ├── 04-controller-server-cli-acp.md
│   ├── 05-optional-surfaces.md
│   ├── schemas/             # JSON Schemas (auth, config, session-meta, transcript, acp-rpc)
│   ├── tests/               # Structured TC-* specs & REQ->TC traceability matrix
│   └── tasks.md             # Ordered vertical-slice checklist
├── fixtures/                # 50 sanitized, 100% offline golden conformance fixtures
│   ├── data/                # Auth, config, compaction, pricing, calltrace, metadata cases
│   ├── wire/                # Responses SSE, Anthropic, Chat, WS, MCP, ACP, HTTP/CSRF cases
│   ├── io/                  # SafePath, permissions, shellenv, hooks, snapshots, PTY, daemon cases
│   └── api/                 # Tool specs, turn lifecycle, controller, CLI, desktop contract cases
└── rust/                    # Cargo workspace
    ├── Cargo.toml
    └── crates/
        ├── freehand-core/      # Slice 01: Schemas, auth/OAuth, config, safepath, metadata, SQLite state
        ├── freehand-engine/    # Slice 02: Agent loop, bash runner, compaction, hooks, snapshots, export
        ├── freehand-adapters/  # Slice 03: Providers (Responses/Anthropic/OpenAI Chat), WS, MCP, gitflow, PTY
        ├── freehand-app/       # Slice 04: Controller, loopback HTTP/SSE server, daemon, CLI, ACP v1
        ├── freehand-tui/       # Slice 05: Optional feature-gated terminal UI (--features tui)
        ├── freehand-gui/       # Native GPUI Kanban Agent Desktop UI (--features gui)
        └── conformance-tests/  # Offline mocks (fakes.rs), slice conformance tests & differential harness
```

## Kanban Agent Desktop UI (`freehand-gui`)

Built with **GPUI** (`gpui` + `gpui_platform`), `freehand-gui` turns Freehand into a visual multi-agent Kanban workbench:

### Autonomous 6-Column Workflow & Scrum Master
- **Columns**: `To-Do` → `In Progress` → `Blocked` → `Agent Review` → `Human Review` → `Done`.
- **Scrum Master (`scrum_master.rs`)**: Background coordinator with configurable concurrency caps (`max_concurrent_agents`), automatic orphan recovery across restarts, stall watchdog (`stall_timeout_secs`), drag-and-drop cancellation, and instant wakeup on worker completion.
- **Two-Stage Verification**: Execution agents run a `Plan → Execute → Self-Review` loop (with gap-driven re-planning up to `max_iterations`), followed by an **Independent Review Agent** that verifies workspace output read-only against all Acceptance Criteria before moving tickets to `Human Review`.
- **Board Cards**: Show live active heartbeats, compact `✓ Review Pass` / `✗ Review Fail` pills, installed skill counts (`⚡N`), iteration/trace/comment/chat counters, and Markdown-cleaned blocker previews.

### Create Task Ticket Modal
- **Task Type Selection**: Choose between **💻 Coding** (first option, extending the base form) and **📋 General** (base task ticket form).
- **Coding Ticket Workflow**:
  - **GitHub Repository Cloning**: Paste any GitHub URL (`https://github.com/owner/repo`, SSH, or `owner/repo`) or pick directly from your GitHub account (`🐙 Choose from GitHub…` via `gh`), specify an optional branch, and either click **Clone Now** to clone locally immediately (auto-detecting language, workspace skills, and test command) or submit to auto-clone when the execution agent starts.
  - **Programming Language & Best-Practice Skill Library**: Auto-detects or lets you pick the language (`Rust`, `TypeScript / JS`, `Python`, `Go`, `Java / Kotlin`, `C / C++`, `C# / .NET`), automatically attaching the matching **Best Coding Practices** preset skill and tailoring the Preset Library to that language's best-practice and testing skills.
  - **Automated Full Test-Suite Evaluation**: Enabled by default on Coding tickets (with auto-detected or custom test command), executing all tests during both execution self-review and independent agent review and gating progression on passing tests.
- **✨ Generate with AI**: Drafts a structured **Task Description** and verifiable **Acceptance Criteria** checklist from the Objective, grounded in the selected task type, repository/language/test policy, workspace directory listing, recalled long-term memory lessons, and any installed skills.
- **Per-Ticket Agent Skills**:
  - **Context-Aware Preset Library**: Shows curated language best-practice & testing presets for **Coding** tickets and general engineering skills for **General** tickets, searchable and filterable inside an inline 2-column picker.
  - **Workspace Auto-Discovery**: Automatically detects skills in `<workspace>/.agents/skills/`, `<workspace>/.freehand/skills/`, and `<workspace>/skills/`.
  - **Local File & Folder Import**: Select individual `SKILL.md` / `skills.md` / `*.md` files or skill folders (automatically indexing companion `scripts/` and `references/` files, or loading all skills from a collection folder).
  - **Rendered Preview & Prompt Injection**: Click any installed skill chip to preview its rendered Markdown instructions; installed skills are snapshotted on the ticket and injected into Plan, Execute, Review, Chat, and AI Draft prompts.

### Ticket Detail Panel
- **Header & Per-Ticket Telemetry**: Displays ticket ID, status pill, Coding language & GitHub repo badges (`💻 Coding • Rust`, `🐙 owner/repo`), workspace path, action buttons (`Approve -> Done`, `Move -> To-Do`, `Delete`), model badge (`🤖`), relative Created/Updated timestamps, accumulated runtime, and a 4-tile KPI strip (`ITERATION & TIME`, `REVIEW & PLAN` with top-level step counts, `TRACE`, and `USAGE & COST` with token totals and estimated USD cost).
- **Overview Tab**:
  - **Outcome Card**: Always surfaced at the top with color-coded **Files Changed** chips (`+ created`, `~ modified`, `- deleted` captured via workspace snapshot diffing), **🧪 Automated Test Suite** output box (PASS/FAIL, exit code, duration, command output), full untruncated rendered-Markdown **Review Verdict** (PASS/FAIL + Gap Analysis), and full **Task Completion Summary**.
  - **Brief & Acceptance Criteria**: Auto-expanded in `To-Do` and `Human Review` with Coding ticket repository/language/test configuration metadata so you can compare Outcome vs. Acceptance Criteria side-by-side without extra clicks.
  - **Installed Agent Skills**: Clickable chips to inspect snapshotted skill instructions and companion file paths.
  - **Latest Execution Plan**, **Recent Activity**, and **Review Comments & Rework** (`Comment & Move to To-Do`).
- **Execution Trace Tab**: Filterable (`All`, `Plans`, `Steps`, `Bash`, `Tests`, `Reviews`, `Memory`, `Errors`), timestamped (`+offset`), with collapsible terminal code boxes and rendered Markdown.
- **Memory Tab & Global Memory Explorer**: Persistent bitemporal long-term memory backed by `grit-core` (`memory.db`) across `global`, `workspace:{hash}`, and `ticket:{id}` namespaces, with automatic consolidation on `Done`, human-comment lesson distillation/supersession, and deduplicated `status_change` entries.
- **Agent Chat Tab**: Interactive per-ticket chat grounded in ticket state, memory, and workspace without moving the ticket column, with full Markdown rendering (headings, nested inline code, task checkboxes `☑`/`☐`, tables, fenced code blocks, and formatted tool summaries).

### Scope Cutline
- **Ported natively to Rust**: Core state/auth/config, agent loop/bash/compaction/hooks/snapshots, wire providers/WS/MCP/workbench/gitflow/PTY/HTML preview, controller/server/daemon/CLI/ACP v1, optional TUI (`--features tui`), and native GPUI Kanban GUI (`--features gui`).
- **Embedded verbatim**: `assets/prompt.md`, `assets/model-icons.json`, `assets/model-metadata.json`, `assets/runtime/run.sh`, and all 25 zero-build frontend files under `assets/web/`.
- **Thin external adapters / out-of-scope**:
  - **Electron Desktop Shell**: Upstream `desktop/` remains unchanged and interoperates via `freehand web --background`.
  - **GitHub Copilot SDK**: Communicates over the existing NDJSON subprocess IPC bridge (`freehand.copilot_bridge`).
  - **Native Windows (`win32`)**: Matches upstream's POSIX-only (`macOS`, `Linux`, `WSL2`) boundary.

## Quick Start

Requires Rust (Edition 2021). On Linux, building/testing `freehand-gui` also requires XKB development headers (`sudo apt-get install libxkbcommon-dev libxkbcommon-x11-dev`).

```bash
cd rust

# Run the full offline workspace test suite (zero external network calls)
cargo test --workspace

# Run the Kanban GUI unit + workflow integration tests
cargo test -p freehand-gui --lib --test kanban_workflow

# Launch the native GPUI Kanban Agent Desktop UI
cargo run -p freehand-app --features gui -- gui

# Build/test the lean CLI binary without optional UI features
cargo test -p freehand-app --no-default-features

# Build with the optional TUI feature enabled
cargo build -p freehand-app --features tui

# Lint and format checks
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

## Verification & Traceability

- **Graphify Structural Coverage**: `246/246` Leiden communities and `51/51` upstream Python modules mapped with zero silent omissions (`sdd/00-overview-and-scope.md`).
- **Requirement Coverage**: `46/46` (`100%`) `REQ-*` clauses mapped to `50` `TC-*` test cases in [`sdd/tests/traceability.md`](sdd/tests/traceability.md).
- **Test Status**:
  - Core & Conformance: `54 passed, 0 failed` (`46` slice conformance tests + `3` `proptest` suites + `5` real-binary end-to-end tests in `e2e_workflows.rs`) + `1` `#[ignore]` differential parity test (`TC-04-009`).
  - Kanban GUI (`freehand-gui`): `45 passed, 0 failed` (`21` unit tests covering coding repo cloning/detection/testing, language best-practice skills, Markdown rendering, text input, and `grit-core` memory + `24` end-to-end Kanban workflow integration tests).

## License

MIT — see upstream [`microsoft/FreeHand`](https://github.com/microsoft/FreeHand/blob/main/LICENSE) and bundled asset licenses under `assets/`.
