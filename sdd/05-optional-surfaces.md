# 05 — Optional & Deferred Surfaces (TUI, Embedded Web UI, Electron Desktop, Harbor)

## 1. Scope & Upstream Traceability

- **Pinned Commit**: `200c7d95865d81901c6dc2d9a33a64de433e7803` (`0.1.6`)
- **Upstream Source Files & Graphify Node IDs**:
  - **Interactive Terminal TUI (feature-gated `--features tui`)**:
    - `src/freehand/ui.py` (`src_freehand_ui` [C23], `src_freehand_ui_interactive` [C1], `src_freehand_ui_renderer` [C16], `src_freehand_ui_interactive_command` [C1], plus C43, C62, C94, C208)
    - `src/freehand/tui.py` (`src_freehand_tui` [C61], `src_freehand_tui_screenlog` [C42], `src_freehand_tui_inputarea` [C44], `src_freehand_tui_fit` [C1], plus C74, C118, C150, C179, C195, C206, C207, C208)
    - `src/freehand/meter.py` (`src_freehand_meter`, `src_freehand_meter_slam` [C47]), `src/freehand/brand.py` (`src_freehand_brand` [C171]), `src/freehand/style.py` (`src_freehand_style` [C139]), `src/freehand/terminal_theme.py` (`src_freehand_terminal_theme_terminaltheme` [C124])
  - **Static Web Frontend (embedded verbatim from `assets/web/`)**:
    - `src/freehand/web/*` (25 static files; 24 `web_only` communities: `C11, C13, C46, C50, C53, C63, C72, C85, C90, C96, C103, C131, C151, C209, C217, C224, C228, C234, C235, C240, C241, C242, C243, C244`)
  - **Electron Desktop Shell (kept as-is / out-of-scope for Rust port)**:
    - `desktop/*` (9 `desktop_only` communities: `C57, C58, C67, C86, C119, C136, C178, C199, C230`)
  - **Harbor Benchmark Adapter (deferred Python adapter)**:
    - `src/freehand/integrations/harbor.py` (`src_freehand_integrations_harbor` [C18], `src_freehand_integrations_harbor_freehandagent` [C135]), `src/freehand/integrations/__init__.py` (`src_freehand_integrations_init` [C232])
- **Upstream Docs Covered**: `docs/usage.md`, `docs/web-ui.md`, `docs/benchmarks.md`, `desktop/README.md`

## 2. Behavioral Requirements

- **`REQ-05-001` (Verbatim Embedded Web Frontend)**: The Rust `freehand-app` server MUST embed all 25 static files from `assets/web/` verbatim via `include_bytes!` / `rust-embed` and serve them at `/` and `/<filename>` with exact MIME types (`text/html`, `application/javascript`, `text/css`, `image/svg+xml`). On `GET /`, it MUST inject `data-theme="dark|light"` into `<html lang="en">` from user settings and preserve the `?token=` bootstrap contract expected by `assets/web/auth.js`.
- **`REQ-05-002` (Desktop Shell Interoperability Contract)**: `freehand web --background` MUST emit a single JSON line `{"url": "http://127.0.0.1:<port>/?token=<token>", "version": "<version>", "reused": bool, "stale": bool}` on stdout within `45s` so the existing Electron `desktop/` shell (`FREEHAND_BIN=/path/to/rust-freehand`) works without modification, including `/api/ping` health checks and `POST /api/workbench/state` draft recovery replay.
- **`REQ-05-003` (Feature-Gated Terminal TUI — Slash Commands & Keybindings)**: When compiled with `--features tui`, `freehand` (without `-p` or subcommand) MUST provide the interactive terminal interface supporting:
  - Slash commands: `/diff`, `/undo`, `/copy`, `/fork` (`/branch`), `/context`, `/thinking`, `/export`, `/new` (`/clear`), `/resume`, `/rename`, `/status`, `/quit` (`/exit`), `/model`, `/effort`, `/usage`, `/login`, `/logout`, `/mcp`, `/skills`, `/theme`, `/vim`, `/mouse`, `/help`.
  - Inline `!command` (shared output) and `!!command` (unshared output), `@file` completion, clipboard image paste (`Ctrl+V`), and external editor (`Ctrl+G` / `Ctrl+X Ctrl+E`).
  - Core keybindings: `Esc` interrupt / double-`Esc` (`<1s`) rewind, `Ctrl+C` interrupt / double-`Ctrl+C` (`<1.5s`) quit, `Up` on empty input while busy withdraws last queued steer, `Ctrl+F` scrollback find, `Alt+P` model picker, and terminal restoration on exit.
- **`REQ-05-004` (Lean Default Build)**: Building `freehand-app` with `--no-default-features` MUST compile cleanly without TUI crates while retaining full headless CLI (`-p`, `--json`), `freehand web`, `freehand mcp`, and `freehand acp` parity.

## 3. Data & Wire Contracts

- **Web Bootstrap Contract (`assets/web/auth.js`)**:
  - Reads `?token=` from `window.location.search`, stores in `localStorage`/`sessionStorage` (`freehandAuthToken`), strips query string via `history.replaceState`, sends `Authorization: Bearer <token>` on API calls, and fetches `/api/ticket?scope=/api/workbench/bootstrap.js` synchronously to load `window.freehandSavedState`.
- **Desktop Launch Contract (`desktop/main.js`)**:
  - `freehand web --background` stdout JSON: `{"url": string, "version": string, "reused": boolean, "stale": boolean}`
  - `GET /api/ping` response: `{"build": string, "version": string, "busy": boolean, "pid": integer}`
- **Cross-Slice Contracts Consumed (from Slice 04)**: `Controller`, `Hub`, `daemon::ensure`, `Cli`.

## 4. Runtime & Edge-Case Semantics

- **Terminal Restoration**: When `--features tui` is active, raw mode, alternate screen, mouse tracking, and bracketed paste MUST always be restored on normal exit, panic, or `SIGTERM`/`SIGINT`.
- **Scrollback Cap**: TUI scrollback is capped at `5,000` lines (`SCROLLBACK_LINES = 5000`).
- **Desktop Single-Instance & Security**: Handled entirely by Electron (`desktop/main.js`); Rust binary only needs to uphold the loopback HTTP + `web.json` daemon contract.

## 5. Explicit Non-Goals

- **Electron Desktop Shell (`desktop/*`)**: Not ported to Rust; remains an Electron wrapper invoking the Rust `freehand` CLI.
- **Web Frontend JS Rewrite (`src/freehand/web/*`)**: Not rewritten in WASM/React/Leptos; embedded verbatim from `assets/web/`.
- **Harbor Benchmark Adapter (`src/freehand/integrations/harbor.py`)**: Deferred (Python `harbor` SDK integration; invokes the headless runtime inside containers).

## 6. Acceptance Criteria & Fixture Mapping

| Requirement | Golden Fixture(s) |
| :--- | :--- |
| `REQ-05-001` | `fixtures/wire/web_static_bootstrap.json` |
| `REQ-05-002` | `fixtures/api/desktop_background_contract.json` |
| `REQ-05-003` | `fixtures/api/tui_slash_commands.json` |
| `REQ-05-004` | `fixtures/api/lean_build_smoke.json` |
