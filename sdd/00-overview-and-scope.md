# 00 — Overview, Architecture Map & Scope Cutline

## 1. Upstream Pin & Extraction Summary

- **Upstream Repository**: `https://github.com/microsoft/FreeHand`
- **Pinned Commit**: `200c7d95865d81901c6dc2d9a33a64de433e7803` (`2026-12-20T22:49:35-08:00`, `Write the checkpoint index atomically under the snapshot lock (#488)`)
- **Upstream Version**: `0.1.6`
- **Primary Upstream Language**: Python (`>=3.10` CLI/web; `>=3.9` stdlib-only `src/freehand/runtime/`), vanilla HTML/CSS/JS (`src/freehand/web/`), Electron shell (`desktop/`).
- **Graphify Knowledge Graph** (`graphify-out/graph.json`, `graphify-out/GRAPH_REPORT.md`):
  - **Nodes**: `6,478`
  - **Edges**: `18,427` (`92% EXTRACTED`, `8% INFERRED`, `0% AMBIGUOUS`)
  - **Leiden Communities**: `246` (`0..245`)
  - **Extraction Mode**: `graphify extract . --code-only` + `graphify cluster-only . --no-label --no-viz` (offline deterministic AST extraction; doc invariants from `README.md`, `AGENTS.md`, and `docs/*.md` manually verified and cross-referenced in every slice spec).

## 2. Core Product Invariants (Doc-to-Code)

From `README.md`, `AGENTS.md`, `docs/config.md`, `docs/security.md`, `docs/usage.md`, `docs/acp.md`, `docs/web-ui.md`, and `docs/workbench.md`:

1. **Minimal Model Surface**: The model receives only `assets/prompt.md` (~200 words) and a single `bash` tool. No plan mode, todo tool, sub-agent tool, approval prompt, or default-on automatic compaction.
2. **Self-Managed Context**: The model edits `transcript.json` directly via `bash`; optional compaction is `enabled: false` by default, with a last-resort overflow fallback when context exceeds the model window.
3. **Zero Sandbox / Explicit Trust Boundary**: Commands run with the user's permissions. Repository content (`AGENTS.md`, `instruction_fallbacks`, project skills, project commands) loads **only** in user-trusted folders (`config.json["projects"]`). Hooks, MCP servers, and Workbench scripts come **exclusively** from `~/.freehand/config.json`, never from a repository.
4. **Key-Stays-With-Its-Service & No Redirects**: Provider API keys never leak to non-default `api_base` endpoints; HTTP redirects are disabled on API and MCP clients; third-party error bodies are never echoed in discovery/check diagnostics.
5. **Verbatim Static Assets**: `prompt.md`, `model-icons.json`, `model-metadata.json`, `runtime/run.sh`, and the entire zero-build `web/` frontend are copied verbatim into `assets/` and embedded in the Rust build.

## 3. God Nodes (Core Abstractions)

Top production `src/freehand/` God Nodes from `graphify-out/graph.json`:

| Rank | Node ID | Label | Source File | Degree | Community | Target Slice |
| :--- | :--- | :--- | :--- | ---: | :---: | :--- |
| 1 | `src_freehand_init` | `freehand/__init__.py` | `src/freehand/__init__.py` | 143 | C39 | Slice 01 |
| 2 | `src_freehand_runtime_agent_agent` | `Agent` | `src/freehand/runtime/agent.py` | 117 | C7 | Slice 02 |
| 3 | `src_freehand_ui` | `ui.py` | `src/freehand/ui.py` | 116 | C23 | Slice 05 |
| 4 | `src_freehand_session` | `session.py` | `src/freehand/session.py` | 105 | C9 | Slice 01 |
| 5 | `src_freehand_ui_interactive` | `Interactive` | `src/freehand/ui.py` | 92 | C1 | Slice 05 |
| 6 | `src_freehand_runtime_agent` | `agent.py` | `src/freehand/runtime/agent.py` | 92 | C26 | Slice 02 |
| 7 | `src_freehand_runtime_providers` | `providers.py` | `src/freehand/runtime/providers.py` | 80 | C69 | Slice 03 |
| 8 | `src_freehand_cli` | `cli.py` | `src/freehand/cli.py` | 74 | C12 | Slice 04 |
| 9 | `src_freehand_control_controller` | `Controller` | `src/freehand/control.py` | 68 | C5 | Slice 04 |
| 10 | `src_freehand_tui` | `tui.py` | `src/freehand/tui.py` | 62 | C61 | Slice 05 |
| 11 | `src_freehand_snapshots_snapshots` | `Snapshots` | `src/freehand/snapshots.py` | 62 | C34 | Slice 02 |
| 12 | `src_freehand_runtime_init` | `runtime/__init__.py` | `src/freehand/runtime/__init__.py` | 61 | C22 | Slice 01 |
| 13 | `src_freehand_runtime_auth` | `auth.py` | `src/freehand/runtime/auth.py` | 61 | C8 | Slice 01 |
| 14 | `src_freehand_workbench` | `workbench.py` | `src/freehand/workbench.py` | 59 | C97 | Slice 03 |
| 15 | `src_freehand_server` | `server.py` | `src/freehand/server.py` | 58 | C4 | Slice 04 |
| 16 | `src_freehand_control` | `control.py` | `src/freehand/control.py` | 50 | C38 | Slice 04 |
| 17 | `src_freehand_ui_renderer` | `Renderer` | `src/freehand/ui.py` | 47 | C16 | Slice 05 |
| 18 | `src_freehand_mcp` | `mcp.py` | `src/freehand/mcp.py` | 46 | C14 | Slice 03 |
| 19 | `src_freehand_runtime_auth_home` | `home()` | `src/freehand/runtime/auth.py` | 42 | C9 | Slice 01 |
| 20 | `src_freehand_connections` | `connections.py` | `src/freehand/connections.py` | 41 | C40 | Slice 01 |
| 21 | `src_freehand_server_hub` | `Hub` | `src/freehand/server.py` | 40 | C4 | Slice 04 |
| 22 | `src_freehand_gitflow` | `gitflow.py` | `src/freehand/gitflow.py` | 40 | C68 | Slice 03 |

*(Note: Overall top-10 Graphify God Nodes also include test helpers `say()`, `FakeResponses`, `create()`, `make_session()`, `load_runtime()`, `start()`, `wait_until()`, `call()`, `click()` located in `tests/`; these belong to the test-harness communities and inform Mode 2 `conformance-tests/` fakes.)*

## 4. Vertical Slices & Target Cargo Workspace (Topological Order)

To eliminate upstream Python import cycles reported by Graphify (`cli <-> ui`, `connections <-> session <-> workbench <-> ui`, `export <-> session`, `gitflow <-> workbench`), the Rust workspace strictly separates shared types/traits into lower crates and uses dependency inversion (traits) across slice boundaries:

```mermaid
flowchart TD
    S1["Slice 01: freehand-core<br/>Schemas, Auth, Config, Session, Metadata, SafePath"]
    S2["Slice 02: freehand-engine<br/>Agent Loop, Bash, Compaction, Hooks, Snapshots, Export"]
    S3["Slice 03: freehand-adapters<br/>Providers, WS, Copilot Bridge, MCP, Workbench, Gitflow, PTY, Preview"]
    S4["Slice 04: freehand-app<br/>Controller, HTTP/SSE Server, Daemon, CLI, ACP v1"]
    S5["Slice 05: Optional / Deferred Surfaces<br/>TUI (feature-gated), Embedded assets/web, Desktop Shell, Harbor"]

    S2 --> S1
    S3 --> S1
    S3 --> S2
    S4 --> S1
    S4 --> S2
    S4 --> S3
    S5 --> S4
```

| Slice | Spec File | Target Rust Crate | Upstream Modules | Primary Leiden Communities |
| :--- | :--- | :--- | :--- | :--- |
| **01** | `sdd/01-schemas-auth-session-metadata.md` | `crates/freehand-core` | `__init__.py`, `runtime/__init__.py`, `safepath.py`, `runtime/tcp.py`, `runtime/shellenv.py`, `runtime/pylaunch.py`, `runtime/imagefiles.py`, `runtime/calltrace.py`, `runtime/auth.py`, `modelmetadata.py`, `modelicons.py`, `meter.py`, `brand.py`, `style.py`, `terminal_theme.py`, `attachments.py`, `inputs.py`, `usercommands.py`, `stats.py`, `session.py`, `connections.py`, `workbench_state.py`, `limits.py` | C8, C9, C18, C22, C27, C28, C29, C32, C39, C40, C47, C62, C77, C84, C92, C116, C124, C125, C128, C139, C171, C174, C189, C201 |
| **02** | `sdd/02-agent-loop-bash-compaction-snapshots.md` | `crates/freehand-engine` | `runtime/agent.py`, `prompt.md`, `runtime/run.sh`, `runtime/compaction.py`, `runtime/progress.py`, `hooks.py`, `snapshots.py`, `suggestions.py`, `export.py` | C7, C26, C34, C38, C55, C70, C76, C109, C113, C130, C143, C196, C233 |
| **03** | `sdd/03-providers-mcp-workbench-io.md` | `crates/freehand-adapters` | `runtime/providers.py`, `runtime/wsclient.py`, `runtime/copilot.py`, `copilot_bridge.py`, `mcp.py`, `workbench.py`, `gitflow.py`, `terminals.py`, `terminal_child.py`, `html_preview.py` | C10, C14, C28, C32, C37, C68, C69, C78, C79, C89, C97, C110, C140, C181, C197, C215, C216, C218 |
| **04** | `sdd/04-controller-server-cli-acp.md` | `crates/freehand-app` | `control.py`, `server.py`, `daemon.py`, `cli.py`, `__main__.py`, `acp.py`, `acp_mcp.py` | C4, C5, C12, C32, C38, C51, C75, C181 |
| **05** | `sdd/05-optional-surfaces.md` | `crates/freehand-tui` (feature-gated) + `assets/web` (verbatim) + deferred adapters | `ui.py`, `tui.py`, `web/*`, `desktop/*`, `integrations/harbor.py`, `integrations/__init__.py` | C1, C16, C23, C42, C43, C44, C61, C74, C118, C135, C150, C232 + web-only & desktop-only communities |

## 5. Complete Mapping of All 246 Leiden Communities

Every Leiden community in `graphify-out/graph.json` (`0..245`) is mapped below with zero silent omissions:

- **Active Rust Port Slices (79 `src_py` communities + `C233` `runtime/run.sh`)**:
  - **Slice 01**: `8, 9, 18, 22, 27, 28, 29, 32, 39, 40, 47, 62, 77, 84, 92, 116, 124, 125, 128, 139, 171, 174, 189, 201`
  - **Slice 02**: `7, 26, 34, 38, 55, 70, 76, 109, 113, 130, 143, 196, 223, 233` (and shared `158` with Slice 03)
  - **Slice 03**: `10, 14, 37, 68, 69, 78, 79, 89, 97, 110, 140, 141, 158, 175, 197, 215, 216, 218` (and shared `28, 32, 181`)
  - **Slice 04**: `4, 5, 12, 51, 75, 181` (and shared `32, 38`)
  - **Slice 05 (TUI / Harbor)**: `1, 16, 23, 42, 43, 44, 61, 74, 94, 118, 135, 150, 179, 195, 206, 207, 208, 232`
- **Embedded Verbatim Assets (24 `web_only` communities — NOT ported to Rust, embedded from `assets/web/`)**:
  - `11, 13, 46, 50, 53, 63, 72, 85, 90, 96, 103, 131, 151, 209, 217, 224, 228, 234, 235, 240, 241, 242, 243, 244`
- **Explicit Non-Goals (142 communities)**:
  - **Electron Desktop Shell (9 `desktop_only` communities — kept as-is, launches Rust `freehand web --background` via `FREEHAND_BIN`)**: `57, 58, 67, 86, 119, 136, 178, 199, 230`
  - **Upstream Python/JS Test Suite & Test Harnesses (101 `tests_only` communities — used as reference/fixture source for Mode 2 `conformance-tests/`, not shipped in production binary)**: `0, 2, 3, 6, 15, 17, 19, 20, 21, 24, 25, 30, 31, 33, 35, 36, 41, 45, 48, 49, 52, 54, 56, 60, 64, 65, 66, 71, 73, 80, 81, 82, 83, 87, 91, 93, 95, 98, 99, 100, 101, 102, 104, 105, 106, 107, 108, 111, 112, 114, 115, 117, 121, 122, 123, 126, 127, 129, 132, 133, 134, 137, 138, 142, 145, 147, 152, 153, 154, 157, 159, 160, 161, 162, 163, 166, 167, 168, 169, 172, 173, 176, 177, 180, 182, 183, 190, 191, 198, 200, 210, 219, 220, 225, 226, 227, 229, 236, 237, 238, 245`
  - **CI, Release & Metadata Generation Scripts (30 `ci_scripts_only` communities + `C231` benchmark chart script + `C239` `pyproject.toml`)**: `59, 88, 120, 144, 146, 148, 149, 155, 156, 164, 165, 170, 184, 185, 186, 187, 188, 192, 193, 194, 202, 203, 204, 205, 211, 212, 213, 214, 221, 222, 231, 239`

## 6. Explicit Scope Cutline & Retained Source-Language Adapters

1. **Ported Natively to Rust**:
   - Core state, schemas, auth/OAuth, path safety, model metadata/icons, calltrace (`freehand-core`).
   - Agent loop, bash execution, compaction, hooks, git snapshots, suggestions, HTML export (`freehand-engine`).
   - All 4 wire providers (Responses HTTP+WS, Chat Completions, Anthropic Messages, Copilot IPC client), MCP client + Unix socket daemon, Workbench, Gitflow, POSIX PTY terminals, HTML preview sandbox (`freehand-adapters`).
   - Controller, HTTP/SSE server, background daemon, CLI (`freehand`), ACP v1 server + MCP broker (`freehand-app`).
2. **Embedded Verbatim (`assets/`)**:
   - `assets/prompt.md`, `assets/model-icons.json`, `assets/model-icons.LICENSE`, `assets/model-metadata.json`, `assets/runtime/run.sh`, and `assets/web/*` (25 files).
3. **Wrapped via Thin External Process Adapter**:
   - **GitHub Copilot SDK (`copilot_bridge.py`)**: Upstream depends on closed/pinned `microsoft-copilot-sdk==2.0.6` (Python 3.11+). The Rust port implements the NDJSON IPC client (`Bridge`) identically and delegates to `FREEHAND_COPILOT_PYTHON` / `freehand.copilot_bridge` when installed.
   - **ChatGPT Plan Limits (`limits.py`)**: Shells out to `codex app-server` JSON-RPC when available.
4. **Feature-Gated or Deferred**:
   - **Interactive Terminal TUI (`ui.py`, `tui.py`)**: Feature-gated behind `--features tui` in `freehand-app` (Slice 05). Headless CLI (`-p`), Web UI (`freehand web`), and ACP (`freehand acp`) compile without TUI dependencies.
   - **Electron Desktop Shell (`desktop/*`)**: Out of scope for Rust port; remains unchanged and interoperates with the Rust `freehand` binary via `freehand web --background`.
   - **Harbor Benchmark Adapter (`src/freehand/integrations/harbor.py`)**: Deferred Python integration (interoperates with Rust binary or Python runtime inside benchmark containers).
   - **Native Windows Support**: Upstream explicitly exits with code `2` on native `win32` (WSL2/macOS/Linux only). The Rust port preserves this platform boundary.
