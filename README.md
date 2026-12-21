# freehand-rust

An idiomatic Rust port of [`microsoft/FreeHand`](https://github.com/microsoft/FreeHand) built with **Graphify** knowledge graphs, **Spec-Driven Development (SDD)**, **black-box golden conformance fixtures**, and **property-based testing**.

> **Upstream Pin**: [`microsoft/FreeHand`](https://github.com/microsoft/FreeHand) `v0.1.6` @ `200c7d95865d81901c6dc2d9a33a64de433e7803` (see [`UPSTREAM_PIN.json`](UPSTREAM_PIN.json)).

## Overview

Freehand is an agent harness that leaves the decisions to the model—exposing a minimal system prompt (`assets/prompt.md`), a single `bash` tool, and direct model-managed context (`transcript.json`). `freehand-rust` preserves Freehand's external behavioral contracts (on-disk state/auth schemas, provider wire protocols, MCP client/daemon, loopback web server, CLI, and ACP v1 JSON-RPC) in a modular Rust Cargo workspace.

## Architecture & Workspace Layout

```text
freehand-rust/
├── UPSTREAM_PIN.json        # Pinned upstream repo, commit SHA, version, and graph stats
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
        ├── freehand-adapters/  # Slice 03: Providers, WS, Copilot IPC, MCP, workbench, gitflow, PTY, preview
        ├── freehand-app/       # Slice 04: Controller, loopback HTTP/SSE server, daemon, CLI, ACP v1
        ├── freehand-tui/       # Slice 05: Optional feature-gated terminal UI (--features tui)
        └── conformance-tests/  # Offline mocks (fakes.rs), slice conformance tests & differential harness
```

### Scope Cutline
- **Ported natively to Rust**: Core state/auth/config, agent loop/bash/compaction/hooks/snapshots, wire providers/WS/MCP/workbench/gitflow/PTY/HTML preview, controller/server/daemon/CLI/ACP v1, and optional TUI (`--features tui`).
- **Embedded verbatim**: `assets/prompt.md`, `assets/model-icons.json`, `assets/model-metadata.json`, `assets/runtime/run.sh`, and all 25 zero-build frontend files under `assets/web/`.
- **Thin external adapters / out-of-scope**:
  - **Electron Desktop Shell**: Upstream `desktop/` remains unchanged and interoperates via `freehand web --background`.
  - **GitHub Copilot SDK**: Communicates over the existing NDJSON subprocess IPC bridge (`freehand.copilot_bridge`).
  - **Native Windows (`win32`)**: Matches upstream's POSIX-only (`macOS`, `Linux`, `WSL2`) boundary.

## Quick Start

Requires Rust (Edition 2021; verified with `rustc 1.100.0` / `cargo 1.100.0`).

```bash
cd rust

# Run the full offline test suite (conformance + proptest; zero external network calls)
cargo test --workspace

# Build/test the lean binary without the optional TUI feature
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
- **Test Status**: `54 passed, 0 failed` (`46` slice conformance tests + `3` `proptest` suites + `5` real-binary end-to-end tests in `e2e_workflows.rs`) + `1` `#[ignore]` differential parity test (`TC-04-009`). Verified with `cargo clippy --workspace --all-targets -- -D warnings -D dead_code`.

## License

MIT — see upstream [`microsoft/FreeHand`](https://github.com/microsoft/FreeHand/blob/main/LICENSE) and bundled asset licenses under `assets/`.
