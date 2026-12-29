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
- **Scrum Master (`scrum_master.rs`)**: Background coordinator with configurable concurrency caps (`max_concurrent_agents`), automatic orphan recovery across restarts, stall watchdog (`stall_timeout_secs`), drag-and-drop cancellation, async AI ticket drafting, direct post-completion `dbt build` reruns, and instant wakeup on worker completion.
- **Two-Stage Verification**: Execution agents run task-specific autonomous pipelines (with gap-driven re-planning up to `max_iterations`), followed by an **Independent Review Agent** that verifies workspace output read-only against all Acceptance Criteria before moving tickets to `Human Review`.
- **Board Cards**: Show task-type badges (`💻 Coding`, `🔬 Research`, `🔄 Data • dev/prod`, `🛡 Gate`), live stage progress strips with sub-stage detail & elapsed runtime, status pills (`🧪 Tests Pass/Fail`, `📊 Rel • Comp • Acc`, `✓ dbt PASS / ✗ dbt FAIL`, `✓ Review Pass/Fail`), installed skill counts (`⚡N`), and Markdown-cleaned blocker previews.

### Create Task Ticket Modal & Task Type User Journeys

The Create Task Ticket modal opens with a **2×2 Task Type selector** (`💻 Coding`, `🔬 Research`, `🔄 Data Transform`, `📋 General`) that extends the shared base form (**Objective**, **✨ Generate with AI**, **Description**, **Acceptance Criteria**, **Workspace Folder**, and **Per-Ticket Agent Skills**):

```mermaid
flowchart LR
    Create["+ New Ticket (2×2 Task Type Grid)"] --> ToDo["To-Do"]
    ToDo --> InProg["In Progress (Task-Specific Pipeline)"]
    InProg --> AgentRev["Agent Review (Programmatic Gates + Independent LLM Review)"]
    AgentRev -->|Fail| ToDo
    AgentRev -->|Pass| HumanRev["Human Review (Preview / Edit / Rerun / Approve)"]
    HumanRev -->|Approve / Prod Build| Done["Done (+ Memory Consolidation & Audit Journal)"]
```

#### 1. 💻 Coding User Journey
1. **Configure**: Select `💻 Coding`, optionally paste a GitHub URL (`https://github.com/owner/repo`, SSH, or `owner/repo`) or pick from **`🐙 Choose from GitHub…`** (`gh`), choose an optional branch, and pick/auto-detect the programming language (`Rust`, `TypeScript / JS`, `Python`, `Go`, `Java / Kotlin`, `C / C++`, `C# / .NET`). Click **Clone Now** to clone locally immediately or let the agent auto-clone on start.
2. **Skills & Draft**: The matching **Best Coding Practices** preset skill auto-loads, and **`✨ Generate with AI`** drafts a scoped Coding description & test-verified acceptance criteria.
3. **Autonomous Execution (`Cloning → Plan → Execute → Tests → Self-Review`)**: Agent edits code, runs the full test suite (`cargo test`, `pytest`, `npm test`, `go test ./...`, or custom command), and loops on failures.
4. **Independent Review & Human Approval**: Review agent re-runs the full test suite read-only (gating pass on 0 test failures) and records Git-aware `Files Changed` (excluding `.gitignore`d artifacts like `Cargo.lock`) before moving to `Human Review` → `Done`.

#### 2. 🔬 Research User Journey (Agentic SAG v2)
1. **Configure Sources & Output**: Select `🔬 Research`, pick the **Source Docs Subfolder** (live scan badge shows `.md`, `.txt`, `.pdf`, `.docx`, `.csv`, `.html` counts + shallow-corpus warnings), optionally download web pages/PDFs inline with **`🌐 Fetch URL`**, set **Output Report Folder** + optional filename, and optionally upload a **Sample Report Template** with **`☑ Match sample report format`**.
2. **Decision Model Config**: In Settings (`⚙`), choose between **`System Default`** (main configured LLM) or **`Gemini API`** (`gemini-2.5-flash` + private API key stored in `AuthStore`) for SAG v2 passage reranking/expansion.
3. **Autonomous Execution (`Ingest → Plan → Retrieve → Write → Evaluate`)**:
   - Recursively ingests source docs (`.txt`/`.md` directly; `.pdf`, `.docx`, `.csv`, `.html` converted to Markdown) into a per-ticket SQLite FTS5 **SAG v2** database.
   - Plans search queries, expands them with synonyms, runs parallel batched SAG v2 retrieval & reranking, drafts the cited Markdown report (`[P-xxxx | filename]`), and self-evaluates completeness/accuracy (looping back to planning if gaps remain).
4. **Quality Evaluation Scorecard & In-App Preview**: Independent Review scores **Relevancy**, **Completeness**, and **Accuracy** (0–100 with collapsible reviewer notes), gating pass on minimum quality thresholds. Open the report directly in-app from the Detail Panel with full Markdown rendering.

#### 3. 🔄 Data Transform User Journey (`dbt v2.0 + DuckDB + DuckLake/Parquet`)
1. **Toolchain & Source Discovery**: Select `🔄 Data Transform`. Click **`⬇ Install dbt v2 & DuckDB (~420 MB)`** (or keep **`☑ Auto-install if missing`** — uses a disk-backed `TMPDIR` at `~/.cache/freehand-tmp`, verifies binary + `--version`, and never silently degrades). Point to a read-only **Data Source** (folder, file(s), or remote URI), optionally download datasets via **`🌐 Fetch URL`**, and click **`🔍 Inspect Schema`** to inspect live column names & DuckDB types.
2. **dbt v2.0 & Policy Config**: Configure Project Name, Profile Name, dbt Project Folder, Catalog Backend (`DuckLake (Local Parquet)`, `Iceberg REST (S3/GCS)`, `DuckDB Local`), Catalog Name, Output Lake Path, Metadata/REST URI, Task Kind (`New Model`, `Refactor`, `Add Tests`, `Schema Migration`), Layer, Materialization, Target Models, Primary/Grain Keys, Target Env (`dev` / `prod` with amber Policy Gate warning), Required Tests (`unique`, `not_null`, `accepted_values`, `relationships`), Extra Constraints, and optional **`☐ Pause for Config Review`**. Clicking **`✨ Generate with AI`** auto-inspects DuckDB schemas so drafts only reference real columns.
3. **Autonomous Execution (`Install → Discover → Generate → Compile → Review`)**:
   - Auto-installs/verifies `dbt v2.0` & `duckdb`, discovers schemas, and prompts the LLM agent to generate **all** dbt v2.0 files (`dbt_project.yml`, `profiles.yml`, `catalogs.yml`, `models/staging/_sources.yml` with `config: { external_location: ... }`, staging/mart `.sql`, `models/**/schema.yml`, and `freehand-config/policy_gates.toml`).
   - Enforces heredoc-aware policy guardrails (blocks mutations to read-only raw data, protects human-locked files, and blocks `--target prod` prior to approval).
   - If **`Pause for Config Review`** is enabled, runs `dbt parse` and pauses in `Human Review` before the first `dbt build`. Otherwise runs `dbt parse --write-index --no-write-json`, `dbt compile`, and `dbt build --target dev`, parses Fusion model/test counts, extracts DAG lineage, and queries materialized Parquet outputs via DuckDB.
4. **Post-Completion In-App Review, Edit, Data Preview & Rerun**:
   - Inside the Detail Panel workbench, inspect **Parse/Compile/Build** status, **DAG Lineage**, **📊 Data Output Preview** (row counts + sample rows + persistence drift warnings), and click any file under **`📁 dbt Config, YAML & SQL Files`** to edit in-app.
   - Includes **pre-save YAML & dbt v2.0 linting**, **inline ANSI-stripped dbt errors**, **`± Diff`** vs agent snapshots, **`🔒 Locked` / `🔓 Unlock`** human-edit protection, **`▶ Save & Rerun dbt Build`** (direct `dbt parse → compile → build` without LLM cost — promotes `Blocked` → `Human Review` on pass), **`🔁 Save & Rerun Agent -> To-Do`**, and **`Approve & Build (prod) -> Done`** (runs `--target prod` and appends `.freehand/audit/journal.jsonl`).

#### 4. 📋 General User Journey
1. **Configure**: Select `📋 General`, enter an **Objective**, **Task Description** (or click **`✨ Generate with AI`**), **Acceptance Criteria**, **Workspace Folder**, and any optional **Agent Skills** (from Preset Library, workspace `.agents/skills` / `.freehand/skills` / `skills/`, or local file/folder import).
2. **Execute & Approve**: Agent runs `Plan → Execute → Self-Review`, then Independent Agent Review verifies acceptance criteria and moves the ticket to `Human Review` where you can inspect artifacts, leave rework comments, chat with the agent, or click **`Approve -> Done`**.

### Ticket Detail Panel
- **Header & Per-Ticket Telemetry**: Displays ticket ID, status pill, task-type & path/repo/policy-gate badges, workspace path, action buttons (`Approve -> Done` or `Approve & Build (prod) -> Done`, `Move -> To-Do`, `Delete`), live execution pipeline stepper, model badge (`🤖`), timestamps, runtime, and a 4-tile KPI strip (`ITERATION & TIME`, `REVIEW & PLAN`, `TRACE`, `USAGE & COST`).
- **Overview Tab**:
  - **Data Transform Workbench** *(Data Transform tickets)*: Verification summary, DAG lineage, **📊 Data Output Preview**, persistence warnings, and in-app editable dbt Config/YAML/SQL file browser with YAML lint, Diff, Locks, and direct dbt rerun.
  - **Outcome Card**: Color-coded **Files Changed** chips (with clickable in-app file/report preview), **🧪 Automated Test Suite** output, **📊 Research Quality Scorecard** (`Relevancy`, `Completeness`, `Accuracy`), full rendered-Markdown **Review Verdict** + Gap Analysis, and **Task Completion Summary**.
  - **Brief & Acceptance Criteria**, **Installed Agent Skills**, **Latest Execution Plan**, **Recent Activity**, and **Review Comments & Rework**.
- **Execution Trace Tab**: Filterable (`All`, `Plans`, `Steps`, `Bash`, `SAG2`, `DBT`, `Tests`, `Reviews`, `Memory`, `Errors`), timestamped (`+offset`), with collapsible terminal boxes and rendered Markdown.
- **Memory Tab & Global Memory Explorer**: Persistent bitemporal long-term memory backed by `grit-core` (`memory.db`) across `global`, `workspace:{hash}`, and `ticket:{id}` namespaces, with automatic consolidation on `Done`, human-comment lesson distillation/supersession, and deduplicated `status_change` entries.
- **Agent Chat Tab**: Interactive per-ticket chat grounded in ticket state, memory, and workspace without moving the ticket column, with full Markdown rendering.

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
  - Kanban GUI (`freehand-gui`): `82 passed, 0 failed` (`48` unit tests covering Coding repo cloning/testing, Research doc ingestion/SAG v2/scoring, Data Transform dbt v2.0 Fusion parsing/YAML lint/policy gates/diff/locks, skills, Markdown, text input, and `grit-core` memory + `34` end-to-end Kanban workflow integration tests across all 4 task types).

## License

MIT — see upstream [`microsoft/FreeHand`](https://github.com/microsoft/FreeHand/blob/main/LICENSE) and bundled asset licenses under `assets/`.
