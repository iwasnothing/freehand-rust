# Slice 05 Test Cases — Optional & Deferred Surfaces (Embedded Web UI, Desktop Interop & TUI)

## `TC-05-001` — Verbatim Embedded Static Web Assets & Theme Injection
- **ID**: `TC-05-001`
- **Covers**: `REQ-05-001`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_web_ui.py`, `tests/test_brand_assets.py`
- **Preconditions & Fixtures**: `fixtures/wire/web_static_bootstrap.json`, `assets/web/*`
- **Input / Action**: Request `GET /` with `web_theme="dark"` and request all 25 embedded assets from the Rust server.
- **Expected Outcome**: All 25 files return `200` with exact MIME types (`text/html`, `application/javascript`, `text/css`, `image/svg+xml`); `GET /` injects `data-theme="dark"` into `<html lang="en">` and matches `assets/web/` bytes.

## `TC-05-002` — Desktop Shell `freehand web --background` JSON Contract
- **ID**: `TC-05-002`
- **Covers**: `REQ-05-002`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_desktop_service_ui.py`, `tests/test_daemon.py`
- **Preconditions & Fixtures**: `fixtures/api/desktop_background_contract.json`
- **Input / Action**: Execute `freehand web --background` in an isolated `$FREEHAND_HOME` and query `/api/ping` on the returned URL.
- **Expected Outcome**: Stdout emits a single valid JSON line containing `url`, `version`, `reused`, `stale`; `/api/ping` returns `build`, `version`, `busy`, `pid`.

## `TC-05-003` — Feature-Gated TUI Slash Command Dispatch & Scrollback Cap
- **ID**: `TC-05-003`
- **Covers**: `REQ-05-003`
- **Category**: `parity`
- **Upstream Reference**: `tests/test_tui.py`, `tests/test_interactive.py`
- **Preconditions & Fixtures**: `fixtures/api/tui_slash_commands.json`
- **Input / Action**: Dispatch every documented slash command (`/diff`, `/undo`, `/model`, `/effort`, `/fork`, `/quit`, etc.) and push 6,000 lines into `ScreenLog`.
- **Expected Outcome**: All 23 slash commands resolve to their typed command variants (including aliases `/branch`, `/clear`, `/exit`); `ScreenLog` retains at most `5,000` lines.

## `TC-05-004` — Lean Default Build Without TUI Feature
- **ID**: `TC-05-004`
- **Covers**: `REQ-05-004`
- **Category**: `boundary`
- **Upstream Reference**: `tests/test_packaging.py`
- **Preconditions & Fixtures**: `fixtures/api/lean_build_smoke.json`
- **Input / Action**: Verify `freehand-app` compiles and parses `-p`, `web`, `mcp`, `acp`, `login`, `models`, `sessions`, `doctor`, `gc` with `--no-default-features`.
- **Expected Outcome**: All headless/server/protocol subcommands remain functional with zero TUI crate dependency.
