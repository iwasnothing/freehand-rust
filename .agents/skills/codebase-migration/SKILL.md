---
name: codebase-migration
description: Extract any source codebase into modular Spec-Driven Development (SDD) specifications, golden conformance fixtures, traceable unit and end-to-end test cases, and phased Rust implementation tasks using Graphify for structural mapping, then build, wire, and sync an idiomatic Rust port slice-by-slice.
---
# Codebase-to-Rust SDD Port

A reusable agent skill for migrating any existing codebase (library, CLI, web service, daemon, or desktop/app backend in Python, TypeScript, JavaScript, Go, Ruby, etc.) into an idiomatic Rust workspace using **Graphify** knowledge graphs, **Spec-Driven Development (SDD)**, **automated unit + end-to-end test generation**, and **black-box golden conformance fixtures**.

## When to Use

Use this skill when:
- Extracting a pinned commit of any upstream repository into language-agnostic SDD specs, schemas, and golden fixtures (`extract-spec`).
- Generating traceable slice test suites, offline mocks, property tests, and full end-to-end integration tests before coding (`generate-tests`).
- Implementing each vertical slice, wiring all crates into the real entry point, and verifying end-to-end behavior (`implement-rust`).
- Syncing an existing Rust port against newer upstream commits (`sync-upstream`).

Do **not** use this skill for blind line-by-line translation into Rust without a behavioral spec, or for trivial single-file scripts where a full SDD pipeline adds unnecessary overhead.

## Core Principles

Every extracted spec, generated test suite, and Rust crate MUST follow these rules:

1. **Behavior Parity Over Syntax Parity**: Preserve external contracts (public library APIs, CLI flags, exit codes, HTTP/gRPC/wire protocols, and on-disk file formats), not the source language's internal class hierarchy or dynamic idioms.
2. **Graph as Map, Source as Truth**: Use Graphify to guarantee structural completeness (no missed callers, subsystems, or doc-to-code links), then always read the exact source and test files before writing `REQ-*` clauses or `TC-*` test cases. Static AST graphs cannot capture untyped dict/JSON keys, runtime reflection, lazy imports, concurrency races, or OS signal semantics.
3. **Spec-Driven TDD (Red-to-Green)**: Generate executable, initially failing test cases (`TC-*` and `TC-E2E-*`) directly from approved `REQ-*` specs and golden fixtures *before* writing implementation code. Never weaken or delete a generated test assertion during implementation; if a test contradicts upstream, update the spec and test case explicitly with justification.
4. **No Unwired Islands (End-to-End Wiring Mandatory)**: Passing isolated per-crate unit tests is never sufficient. Every slice MUST be wired into the real composition root (`<project>-app` binary, server, or public library façade) and exercised through real end-to-end integration tests with zero mocks between internal crates.
5. **Explicit Scope Cutline**: Identify source-language-only SDKs, native C/Python/Node plugins, or heavy UI shells up front. Decide explicitly whether each is ported natively, embedded verbatim (e.g., static web assets), wrapped via a thin adapter, or deferred.
6. **Secret & PII Hygiene**: Never copy credentials, API keys, tokens, or real user data into `graphify-out/`, `sdd/`, `fixtures/`, generated tests, or logs. Sanitize all captured fixtures with deterministic placeholders.

## Prerequisite: Installing & Using Graphify

Before running `extract-spec`, `generate-tests`, or `sync-upstream`, verify Graphify is installed in the environment (requires Python 3.11.5–3.14 and `uv` or `pipx`; Apache-2.0 licensed).

### Installation

```bash
# Install the official PyPI package (note the double-y: graphifyy)
uv tool install graphifyy
# Alternative: pipx install graphifyy

# Verify CLI
graphify --version

# Register Graphify skill/hooks for your coding agent (optional, run once in repo)
graphify install --project
# Or target a specific platform: --platform claude | codex | opencode | cursor | gemini
```

### Core Graphify Commands Used by This Skill

| Task | Command | Purpose |
| :--- | :--- | :--- |
| Initial full map | `graphify .` (or `/graphify .` in agent) | Runs local deterministic tree-sitter AST parsing on code plus semantic extraction on Markdown docs, configs, and PDFs; writes `graphify-out/`. |
| Deep cross-link pass | `graphify . --mode deep` | Extracts denser inferred relationships between docs, architecture notes, and code symbols. |
| Incremental refresh | `graphify . --update` | Re-indexes only SHA256-changed files during `sync-upstream`. |
| Scoped subgraph query | `graphify query "<question>" --budget 1500` | Retrieves a token-bounded subgraph for a subsystem, test coverage gap, or cross-cutting concern. |
| Dependency path trace | `graphify path "<NodeA>" "<NodeB>"` | Traces shortest path and weakest-hop confidence (`EXTRACTED` vs `INFERRED`) between two components or from entry point to sink. |
| MCP server (optional) | `graphify . --mcp` | Exposes the persisted `graphify-out/graph.json` over stdio MCP for live agent queries. |

## Target Output Layout

All four modes operate on a deterministic workspace layout:

```text
<workspace>/
├── UPSTREAM_PIN.json             # Upstream repo URL, commit SHA, language/version, extraction date
├── graphify-out/                 # Generated by Graphify (GRAPH_REPORT.md, graph.json, graph.html)
├── assets/                       # Verbatim copied static assets (templates, SQL migrations, static web assets, icons)
├── sdd/                          # Modular Spec-Driven Development bundle
│   ├── 00-overview-and-scope.md  # Architecture map, Leiden communities, crate cutline, non-goals
│   ├── 01-<slice-name>.md        # Leaf layer: core types, state schemas, serialization contracts
│   ├── 02-<slice-name>.md        # Pure domain logic / core engine
│   ├── 03-<slice-name>.md        # External I/O, protocols, storage, process/network adapters
│   ├── 04-<slice-name>.md        # Orchestration and primary surface (library API, CLI, server, or daemon)
│   ├── 05-<slice-name>.md        # Optional surfaces, plugins, or deferred adapters
│   ├── schemas/                  # JSON Schemas / Protobuf / OpenAPI contracts extracted from upstream
│   ├── tests/                    # Generated language-agnostic test specs & traceability
│   │   ├── traceability.md       # REQ-* -> TC-* / TC-E2E-* -> fixture -> Rust test function matrix
│   │   ├── e2e-test-cases.md     # Cross-slice end-to-end integration test specifications
│   │   └── <slice>-test-cases.md # Structured per-slice test case definitions
│   └── tasks.md                  # Ordered slice + wiring/integration implementation checklist
├── fixtures/                     # Sanitized offline golden conformance fixtures (zero live network calls)
│   ├── data/                     # Valid, edge-case, and malformed state/config/serialization payloads
│   ├── wire/                     # Recorded HTTP/SSE/WebSocket/RPC request-response pairs
│   ├── io/                       # Filesystem, subprocess, timeout, signal, and env-policy cases
│   └── api/                      # Public API calls, HTTP requests, or CLI invocations with expected outputs
└── rust/                         # Phased Cargo workspace
    ├── Cargo.toml
    └── crates/
        ├── <project>-core/       # Pure types, schemas, domain logic (no OS/network I/O; WASM-friendly)
        ├── <project>-<adapter>/  # One crate per major I/O, storage, or protocol boundary
        ├── <project>-app/        # Composition root (wires all crates into lib façade, CLI, or server)
        └── conformance-tests/    # Black-box slice, property, E2E (`e2e_*.rs`), and differential tests
```

## Mode 1: `extract-spec`

Run this mode against a local clone of the target upstream repository.

### Steps

1. **Pin Upstream & Copy Verbatim Static Assets**:
   - Record `git rev-parse HEAD`, remote URL, upstream version, primary language/runtime, and UTC timestamp in `UPSTREAM_PIN.json`.
   - Copy language-agnostic static assets (e.g., static HTML/JS/CSS frontends with no build step, templates, SQL migrations, static JSON/YAML metadata, localization files) verbatim into `assets/`.
2. **Build & Verify the Graphify Knowledge Graph (HARD BLOCKING GATE)**:
   - Run `graphify .` (or `graphify . --mode deep` if the repository relies heavily on architecture docs, RFCs, or PDFs) **synchronously** and wait for full completion (exit code `0`). Do **not** run it in the background or start analyzing/writing any `sdd/*.md` file while node extraction, edge resolution, or Leiden clustering is still in progress.
   - Verify the generated graph artifacts before proceeding:
     - Confirm both `graphify-out/graph.json` and `graphify-out/GRAPH_REPORT.md` exist and are non-empty.
     - Confirm `graphify-out/graph.json` contains populated nodes, edges, and community assignments (non-zero node and edge counts).
   - **Fail closed**: If Graphify is not installed, exits non-zero, or produces an empty/incomplete graph, **STOP and report the error to the user**—do not silently fall back to raw directory greps or begin spec generation without explicit user override.
   - Only **after** the gate passes, read `graphify-out/GRAPH_REPORT.md` and run `graphify query` / `graphify path` to identify:
     - **God Nodes** (highest-degree hubs that become core types or traits in `<project>-core`).
     - **Leiden Communities** (natural subsystems that guide your modular SDD slices and Cargo crates).
     - **Doc-to-Code Edges** (invariants stated in `README.md`, `AGENTS.md`, `docs/`, or specs that bind to concrete code symbols).
3. **Define Vertical Slices in Topological Order**:
   - Using the verified Graphify communities and dependency paths from Step 2, order slices from lowest dependency depth to highest so each Rust crate can be compiled and tested independently:
     1. **Schemas & State** (on-disk formats, configs, wire/API types).
     2. **Pure Domain & Execution Primitives** (algorithms, parsers, state machines, core engines).
     3. **I/O & Protocol Adapters** (HTTP/gRPC/SSE/WS/DB/storage clients, auth/signing, OS/process wrappers).
     4. **Orchestration & Primary Interface** (public library API, CLI, HTTP/gRPC server, or daemon loop).
     5. **Optional Surfaces** (optional UIs, plugins, secondary bindings, or heavy adapters—feature-gated or deferred).
   - Document the slice map, Graphify community IDs, **composition-root wiring diagram** (how slices connect at runtime), explicit non-goals, and any kept source-language adapters in `sdd/00-overview-and-scope.md`.
4. **Analyze via Graph + Raw Source, Then Author Modular SDD Specs (`sdd/01-*.md` ...)**:
   - For each slice, first query `graphify query` and `graphify path` to enumerate every symbol, caller, callee, and edge (`EXTRACTED` vs `INFERRED`), then **read the actual source and test files directly** to capture dynamic behavior and edge cases.
   - Every spec file MUST include these exact sections:
     - **Scope & Upstream Traceability**: Source file paths, commit SHA, and Graphify community/node IDs.
     - **Behavioral Requirements**: Numbered `REQ-<SLICE>-<NNN>` statements using RFC 2119 verbs (`MUST`, `SHOULD`, `MAY`).
     - **Data & Wire Contracts**: Exact field names, types, defaults, error codes, headers, and links to `sdd/schemas/*`.
     - **Runtime & Edge-Case Semantics**: Concurrency, cancellation, timeouts, atomic file I/O, encoding, signals, and OS differences (macOS / Linux / Windows).
     - **Explicit Non-Goals**: Out-of-scope features or deferred adapters.
     - **Acceptance Criteria & Fixture Mapping**: 1-to-1 mapping from each `REQ-*` ID to files in `fixtures/`.
5. **Spec-vs-Graph Validation Gate (Audit & Auto-Fix)**:
   - Before exporting final tasks or handing off to review, cross-check the drafted `sdd/*.md` files against `graphify-out/graph.json` and `graphify-out/GRAPH_REPORT.md`:
     - **Community & God-Node Coverage**: Every Leiden community and God Node in the graph MUST be mapped to an active slice or explicitly listed under **Explicit Non-Goals** (zero silent omissions).
     - **Cross-Slice Edge Integrity**: Every `EXTRACTED` call/import edge crossing between two communities MUST have its contract specified in the provider slice's **Data & Wire Contracts** and referenced in the consumer slice, with no undocumented circular crate dependencies.
     - **Doc-to-Code Invariant Coverage**: Every doc-to-code edge extracted by Graphify (`README.md`, `AGENTS.md`, `docs/`, configs) MUST map to at least one `REQ-<SLICE>-<NNN>` clause or an explicit Non-Goal.
     - **Symbol & File Traceability**: Every upstream file path, symbol name, and Graphify node ID cited in `sdd/*.md` MUST exist in `graphify-out/graph.json` and the pinned checkout.
   - **Fix & Re-Verify**: If any discrepancy, unmapped node/community, missing cross-slice edge, or invalid reference is found, re-read the relevant raw source files, **fix the affected `sdd/*.md` files directly**, and re-run the validation check until zero unresolved discrepancies remain. Log any remaining `AMBIGUOUS` or `INFERRED` graph edges for human review in Step 7.
6. **Export Golden Conformance Fixtures (`fixtures/`)**:
   - Derive offline, deterministic fixtures from upstream tests and recorded I/O (never call live external APIs).
   - Sanitize all secrets, tokens, and machine-specific paths with placeholders (`<FAKE_TOKEN>`, `$TEST_HOME`).
7. **Generate `sdd/tasks.md` & Stop for Human Review Gate**:
   - Write an ordered task checklist covering each slice **plus an explicit Final Integration & Wiring milestone** referencing exact spec sections, fixtures, and `cargo test` commands.
   - Present a summary of the Graphify node/edge/community counts, Spec-vs-Graph Validation Gate results (including fixes applied), slice plan, fixture counts, and any `AMBIGUOUS` or `INFERRED` edges that need human confirmation. Do **not** proceed to `generate-tests` or `implement-rust` until the user approves the spec bundle (unless end-to-end execution was explicitly requested).

## Mode 2: `generate-tests`

Run this mode for one approved slice at a time (e.g., `generate-tests slice=02`) or across all approved slices **before** `implement-rust`. Always generate **both** slice-level tests and cross-slice **End-to-End (E2E) integration tests**.

### Test Coverage Taxonomy

For every `REQ-<SLICE>-<NNN>` in the target spec and every primary cross-slice workflow in `sdd/00-overview-and-scope.md`, generate test cases covering all applicable categories:

| Category | What to Generate | Target Location |
| :--- | :--- | :--- |
| **1. Upstream Parity (Harvested)** | Port existing upstream unit/integration assertions mapped via Graphify from upstream `tests/` to the slice's symbols. | `sdd/tests/<slice>-test-cases.md` + `conformance-tests/` |
| **2. Boundary & Malformed Inputs** | Empty inputs, max-size payloads, invalid UTF-8, unknown/missing JSON keys, partial/truncated streams, duplicate arguments/headers. | `fixtures/data/`, `fixtures/wire/` + crate unit tests |
| **3. Error, Timeout & Cancellation** | Non-zero exit codes / error variants, mid-stream disconnects, HTTP 4xx/5xx retries, deadline expiration, signal/process teardown, atomic write rollback. | `fixtures/io/`, `fixtures/wire/` + `conformance-tests/` |
| **4. Property & Round-Trip Invariants** | `proptest` generators verifying serialize/deserialize round-trips, parser panic-freedom on arbitrary input, and idempotent state transitions. | `crates/<crate>/tests/proptests.rs` |
| **5. End-to-End Integration (`e2e`)** | Full vertical-flow tests exercising the real compiled `<project>-app` binary, server, or public library façade across **all wired slices** (config/state load -> core domain -> real I/O adapters -> output/persistence), mocking *only* external third-party network boundaries. | `sdd/tests/e2e-test-cases.md` + `conformance-tests/tests/e2e_*.rs` |
| **6. Differential Parity (Optional)** | Black-box harness running identical inputs (fixture payloads, serialized API calls, HTTP requests, or CLI invocations) against both the upstream runtime and Rust build in isolated temp dirs, diffing normalized outputs, status/exit codes, and on-disk state. | `conformance-tests/tests/differential_*.rs` (gated behind `#[ignore]` or `--features diff-upstream` when upstream isn't installed) |

### Steps

1. **Harvest Upstream Tests via Graphify**:
   - Query `graphify query "tests covering <slice symbols>"` and read the matched upstream test files verbatim so no edge-case regression test from upstream is lost.
2. **Author Per-Slice Test Specs (`sdd/tests/<slice>-test-cases.md`)**:
   - Define each test case using a uniform structured block:
     - `ID`: `TC-<SLICE>-<NNN>`
     - `Covers`: `REQ-<SLICE>-<NNN>` (one or more)
     - `Category`: `parity | boundary | error | property | differential`
     - `Preconditions & Fixtures`: Exact fixture path(s) in `fixtures/` or mock server scenario
     - `Input / Action`: Exact function call, wire payload, HTTP request, or CLI invocation
     - `Expected Outcome`: Exact return type/error variant, normalized output, status/exit code, and side-effect assertions
3. **Author Cross-Slice End-to-End Test Specs (`sdd/tests/e2e-test-cases.md`)**:
   - Use `graphify path "<EntryPoint>" "<TerminalSink>"` to trace every primary user/API workflow from entry point to final side effect across all slices.
   - Define `TC-E2E-<NNN>` cases covering:
     - Primary happy-path workflows from cold start to final output/state persistence.
     - Multi-step stateful flows (e.g., create -> resume/reload -> mutate -> verify on-disk state).
     - End-to-end error propagation (external boundary failure -> adapter error -> core handling -> user-facing exit code/HTTP status/error message).
     - Config/env loading + embedded `assets/` serving + graceful shutdown.
   - **No internal mocking rule**: `e2e_*.rs` tests MUST invoke the real wired `<project>-app` entry point (e.g., spawning the compiled binary via `assert_cmd` / `std::process::Command`, booting the real local server on an ephemeral port, or calling the public library façade) and MUST NOT substitute mock implementations for internal crates. Only external third-party endpoints may be backed by local test servers.
4. **Generate Missing Fixtures & Offline Mocks**:
   - Add any missing sanitized fixtures to `fixtures/` required by the new boundary, error, timeout, or E2E cases.
   - Build reusable offline external-boundary test doubles inside `conformance-tests/src/fakes.rs` (e.g., local HTTP/SSE/WS mock servers via `wiremock` or `axum`, fake clock/temp-dir helpers) so tests remain 100% offline and deterministic.
5. **Scaffold Executable Rust Tests (Slice + E2E)**:
   - Emit Rust test files (`#[test]`, `#[tokio::test]`, `proptest!`) for both per-slice tests and `conformance-tests/tests/e2e_*.rs`, containing exact `TC-*` / `TC-E2E-*` and `REQ-*` IDs in doc comments or test names.
   - If target crate APIs or `<project>-app` wiring do not exist yet, define minimal trait/struct/entry-point stubs (`todo!()`) so `cargo test --no-run` compiles cleanly and running `cargo test` fails cleanly (Red state).
6. **Update Traceability Matrix (`sdd/tests/traceability.md`)**:
   - Maintain a table mapping every `REQ-*` -> `TC-*` / `TC-E2E-*` -> `fixtures/*` -> Rust test path -> status (`RED | GREEN | DIFFERENTIAL`).
   - Verify **100% requirement coverage** AND at least one `TC-E2E-*` test covering every primary workflow before handing off to `implement-rust`.

## Mode 3: `implement-rust`

Run this mode slice-by-slice after `generate-tests` has produced its Red test suite (e.g., `implement-rust slice=02`), followed by the mandatory **Integration & Wiring Pass** (`implement-rust integrate`).

### Idiomatic Rust Generation Rules

- **Design for Rust, don't transliterate**: Use algebraic `enum`s with `#[serde(tag = ...)]`, typed error enums (`thiserror` in libraries, `anyhow` only at binary/app boundaries), trait abstractions for external I/O boundaries, and `tokio` structured concurrency where async is needed.
- **Keep `<project>-core` pure**: Isolate data models, serialization, and core logic from OS processes, filesystem globals, and network clients so the core crate stays fast to test and portable (including to `wasm32` targets if desired).
- **Embed verbatim static assets**: Use `include_str!` / `include_bytes!` or `rust-embed` for `assets/` when building self-contained libraries or binaries.
- **Feature-gate optional surfaces**: Keep the default or `--no-default-features` build lean (core library or headless entry point) and gate optional UIs, extra protocols, or heavy integrations behind Cargo features.
- **Protect generated assertions**: Do not weaken, skip (`#[ignore]`), or delete generated `TC-*` or `TC-E2E-*` tests to make CI pass. If a generated test is genuinely wrong, fix `sdd/<slice>.md` and `sdd/tests/*-test-cases.md` first and log the reason.

### Part A: Per-Slice Implementation & Incremental Wiring

1. Read `sdd/00-overview-and-scope.md`, the active `sdd/<slice>.md`, `sdd/tests/<slice>-test-cases.md`, its referenced `sdd/schemas/*`, and its `fixtures/`.
2. Implement the target crate and immediately connect its real types/traits to already-completed dependency crates (do not leave parallel duplicate types or disconnected stubs).
3. Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test -p <crate> -p conformance-tests`.
4. Update slice rows in `sdd/tests/traceability.md` (`RED` -> `GREEN`) and check off the slice task in `sdd/tasks.md`.

### Part B: Full System Integration & Wiring Pass (MANDATORY)

Do **not** declare the port complete until all slices are wired together and verified end-to-end:

1. **Wire the Composition Root (`<project>-app`)**:
   - Connect every implemented crate (`<project>-core`, every `<project>-<adapter>`, embedded `assets/`, config/env bootstrap, error formatting, logging/telemetry, and graceful shutdown) inside `<project>-app` according to the wiring diagram in `sdd/00-overview-and-scope.md`.
   - Remove all temporary `todo!()`, `unimplemented!()`, and placeholder stubs across the workspace.
2. **Dead-Code & Unwired-Slice Audit**:
   - Run `cargo clippy --workspace --all-targets -- -D warnings -D dead_code` and inspect crate exports to confirm every implemented slice and adapter is genuinely invoked along real execution paths from `<project>-app` (not only from unit tests).
3. **Execute the Full End-to-End Integration Suite**:
   - Run `cargo test --workspace` including all `conformance-tests/tests/e2e_*.rs` tests against the real compiled binary, server, or public library façade.
   - Fix any cross-slice serialization, lifecycle, config, or error-propagation mismatches discovered during real wiring—never bypass them by adding internal mocks.
4. **Run Differential Parity (When Upstream Is Installed)**:
   - Run `cargo test --features diff-upstream -- --ignored` and resolve any behavioral drift between upstream and the wired Rust build.
5. **Finalize Traceability & Tasks**:
   - Mark all `TC-E2E-*` rows `GREEN` in `sdd/tests/traceability.md` and check off the Final Integration & Wiring milestone in `sdd/tasks.md`.

## Mode 4: `sync-upstream`

Run this mode when the upstream repository advances beyond `UPSTREAM_PIN.json`.

1. Run `git diff <pinned_sha>..<target_sha> --stat` in the upstream checkout.
2. Refresh the Graphify index **synchronously** with `graphify . --update` and wait for exit code `0` (verify `graphify-out/graph.json` updated cleanly before querying).
3. Use `graphify query` and `graphify path` on changed symbols to identify affected Leiden communities, downstream callers, and end-to-end entry-to-sink paths (blast radius).
4. Update verbatim files in `assets/` if any copied static assets changed.
5. Update **only** the impacted `sdd/<slice>.md` files (and `sdd/00-overview-and-scope.md` if cross-crate wiring changed), re-run the Mode 1 Step 5 Spec-vs-Graph Validation Gate on those slices, and run `generate-tests` in delta mode to add regression `TC-*` **and** `TC-E2E-*` cases plus `fixtures/`.
6. Append targeted delta + re-wiring tasks to `sdd/tasks.md`, implement the crate updates via Mode 3 Part A, **re-wire any changed cross-crate interfaces and `<project>-app` composition root** via Mode 3 Part B, and update `UPSTREAM_PIN.json` only after `cargo clippy --workspace --all-targets -- -D warnings -D dead_code` and the full workspace + `e2e_*` test suite pass.

## Verification Checklist

Before declaring any phase or full port complete, verify:
- [ ] `graphify-out/GRAPH_REPORT.md` and `graph.json` completed synchronously, contain non-zero nodes/edges/communities, and match `UPSTREAM_PIN.json`.
- [ ] The Mode 1 Step 5 Spec-vs-Graph Validation Gate passed with zero unmapped communities, missing cross-slice edges, or invalid symbol references.
- [ ] Every `REQ-*` ID has at least one `TC-*` case in `sdd/tests/traceability.md`, and every primary workflow has a `TC-E2E-*` end-to-end test in `conformance-tests/tests/e2e_*.rs`.
- [ ] All slices and adapters are wired through `<project>-app` with zero `todo!()` / `unimplemented!()` stubs and zero dead/unreachable slice implementations (`-D dead_code` clean).
- [ ] All `TC-E2E-*` integration tests pass against the real compiled binary/server/façade with zero mocks between internal crates and zero real external network calls.
- [ ] No credentials, secrets, or personal paths exist in `graphify-out/`, `sdd/`, `fixtures/`, or test logs.
- [ ] On-disk state, config, or wire payloads produced by the wired Rust build round-trip cleanly with the upstream implementation (and differential parity tests pass when upstream is installed locally).