# Persistent Long-Term Cross-Session Memory Design (`grit-core` + Rust Kanban Agent)

## 1. Overview

This document describes how to embed **`grit-core`** (a Rust-native, single-file, bi-temporal property graph built on SQLite with FTS5 and `sqlite-vec`) inside a 6-column Kanban AI agent application to provide persistent, cross-session, long-term memory.

Because `grit-core` runs in-process with a writer actor and a deterministic hybrid search engine (BM25 + exact vector cosine + graph expansion), all threads in the Rust binary—the UI, the Scrum Master scheduler, execution agents, and review agents—can safely share a single `Arc<Grit>` handle without Docker, external servers, or Python sidecars.

---

## 2. Kanban Board & System Workflow

### 2.1 The 6 Columns
1. **`to-do`**: Newly created tickets (from the lower-right `+` button) or tickets bounced back from `agent-review` / `human-review` with gap analysis or human comments.
2. **`in-progress`**: Tickets actively being executed by an agent running a plan–execute–review loop within the ticket's workspace folder.
3. **`blocked`**: Tickets whose executing agent stalled (no heartbeat update within the configured `stall_timeout`) or were manually dragged here.
4. **`agent-review`**: Tickets whose execution agent believes the acceptance criteria are met, awaiting verification by an independent review agent.
5. **`human-review`**: Tickets approved by the review agent, awaiting human inspection, comments, or drag-and-drop approval/rework.
6. **`done`**: Completed tickets whose episodic traces are consolidated into permanent memory.

### 2.2 User Inputs & Config
- **Ticket Creation (`+` icon, lower-right):**
  - `objective`
  - `description`
  - `acceptance_criteria`
  - `workspace_dir` (folder used by the agent for reading/writing files)
- **Runtime Configuration (Hot-Reloadable):**
  - `llm_endpoint_url` (e.g., `http://localhost:8000/v1`)
  - `model_id` (e.g., `Qwen3.6-35B-A3B-FP8`)
  - `stall_timeout` (timeout duration before moving a stalled ticket to `blocked`)
  - `max_iterations` (maximum plan–execute–review cycles)

---

## 3. Memory Scoping Strategy (`group_id` Namespaces)

Partition `grit-core` using `group_id` namespaces so retrieval stays precise and noisy execution logs do not drown out reusable lessons:

| `group_id` | Purpose | Retention / Lifecycle |
| :--- | :--- | :--- |
| **`global`** | User preferences, coding standards, architecture rules, and recurring human review feedback that apply to *every* task. | Permanent; updated when humans leave review comments or approve patterns. |
| **`workspace:{hash}`** | Repo-specific conventions, file paths, build commands, and past bugs tied to a ticket's `workspace_dir`. | Persistent across all tickets targeting the same workspace folder. |
| **`ticket:{ticket_id}`** | Short-term episodic trace: plans, step logs, tool outputs, and iteration gap analyses for a single ticket. | Active during execution/review; summarized into `workspace:*` or `global` when moved to `done`. |

---

## 4. Recommended Graph Schema (Convention-Level Ontology)

`grit-core` does not enforce a rigid schema or upfront ontology migration. Define a small Rust enum/convention that your agents use when emitting `GraphOp`s:

### 4.1 Nodes
- **`Ticket`**: `id`, `objective`, `workspace_dir`, `status`, `acceptance_criteria`
- **`Lesson`**: Distilled rule from a failed review or human comment (e.g., *"Always run `cargo clippy` before moving to agent-review"*)
- **`WorkspaceFact`**: Discovered structure, dependencies, or quirks in the workspace folder
- **`TraceEpisode`**: An `AddEpisode` record capturing a single plan/execute/review iteration or human comment

### 4.2 Bi-Temporal Edges
Every edge tracks **event time** (`valid_at` / `invalid_at`) and **system time** (`created_at` / `expired_at`):
- **`LEARNED_FROM`**: `Lesson` → `Ticket` or `TraceEpisode`
- **`APPLIES_TO`**: `Lesson` → `WorkspaceFact` or `global`
- **`SUPERSEDES`**: `Lesson` → older `Lesson` (invalidating the old edge's `invalid_at` timestamp when requirements change)
- **`BLOCKED_BY`**: `Ticket` → `WorkspaceFact` or error cause

---

## 5. Shared Rust State

Wrap `Grit` alongside your Kanban state and user-configurable runtime settings inside a shared `AppState`:

```rust
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use grit_core::{Grit, Options};
use tokio::task::JoinHandle;

#[derive(Clone, Debug)]
pub enum TicketColumn {
    ToDo,
    InProgress,
    Blocked,
    AgentReview,
    HumanReview,
    Done,
}

#[derive(Clone, Debug)]
pub struct AgentConfig {
    pub llm_endpoint_url: String,   // e.g., http://localhost:8000/v1
    pub model_id: String,           // e.g., Qwen3.6-35B-A3B-FP8
    pub stall_timeout: Duration,    // configurable timeout period
    pub max_iterations: usize,
}

#[derive(Clone, Debug)]
pub struct Ticket {
    pub id: String,
    pub objective: String,
    pub description: String,
    pub acceptance_criteria: String,
    pub workspace_dir: PathBuf,
    pub column: TicketColumn,
    pub trace_log: Vec<String>,
    pub gap_analysis: Vec<String>,
    pub human_comments: Vec<String>,
    pub last_heartbeat: Instant,
}

pub struct AppState {
    pub memory: Arc<Grit>,
    pub config: Arc<Mutex<AgentConfig>>,
    pub tickets: Arc<Mutex<HashMap<String, Ticket>>>,
    // Tracks active Tokio tasks so the Scrum Master can detect orphans/stalls
    pub running_agents: Arc<Mutex<HashMap<String, JoinHandle<()>>>>,
}

impl AppState {
    pub fn init(db_path: &str, device_id: &str, config: AgentConfig) -> grit_core::Result<Self> {
        let memory = Arc::new(Grit::open(db_path, Options::new(device_id))?);
        Ok(Self {
            memory,
            config: Arc::new(Mutex::new(config)),
            tickets: Arc::new(Mutex::new(HashMap::new())),
            running_agents: Arc::new(Mutex::new(HashMap::new())),
        })
    }
}
```

---

## 6. Memory Read/Write Lifecycle Across the 6 Columns

### 6.1 Ticket Creation (`+` icon → `to-do`)
- **Write:** Save the ticket metadata as a `Ticket` node and initial `TraceEpisode` in `group_id = "ticket:{id}"`.

### 6.2 Execution Agent (`to-do` → `in-progress` → `agent-review`)
When the Scrum Master spawns an execution agent for a ticket in `to-do`:
1. **Recall (Pre-Plan):** Run `memory.search(...)` across three scopes before generating the initial plan:
   - `global` (using `objective` + `acceptance_criteria`) to pull user rules and past review lessons.
   - `workspace:{hash}` to pull prior knowledge about the workspace folder.
   - `ticket:{id}` to pull any **previous gap analyses** or **human review comments** if this ticket was bounced back to `to-do`.
2. **Plan → Execute → Review Loop:**
   - Update `ticket.last_heartbeat = Instant::now()` on every step so the Scrum Master does not mark it stalled.
   - Append every plan and step trace to `ticket.trace_log` (for live UI display) and write major iteration outcomes as `TraceEpisode` entries in `ticket:{id}`.
   - When internal review finds gaps, write the gap analysis to `ticket.gap_analysis`, revise the plan, and iterate until acceptance criteria pass or `max_iterations` is reached.
   - On success, update the ticket status and move it to `agent-review`.

### 6.3 Scrum Master Background Thread (Every 5 Seconds)
Runs a `tokio::time::interval(Duration::from_secs(5))` loop performing four checks:
1. **Orphan Recovery (`in-progress` / `agent-review`):** If a ticket is in an active queue and `running_agents` has no live `JoinHandle` (or `handle.is_finished()` is `true`), re-spawn the agent. The restarted agent reads `ticket:{id}` from `grit-core` to resume with full context of what already happened.
2. **Stall Detection (`in-progress`):** If `Instant::now().duration_since(ticket.last_heartbeat) > config.stall_timeout`, abort the `JoinHandle`, log a timeout episode into `ticket:{id}`, and move the ticket to `blocked`.
3. **Dispatch (`to-do`):** For any ticket in `to-do` with no running agent, move it to `in-progress` and spawn the execution agent.
4. **Auto-Review (`agent-review`):** Spawn a review agent for any unreviewed ticket in `agent-review`.

### 6.4 Review Agent (`agent-review` → `human-review` or `to-do`)
1. **Context Recall:** Query `ticket:{id}` (execution traces + acceptance criteria) and `global` (quality standards), and inspect workspace outputs.
2. **If PASS:** Move the ticket to `human-review` and write a short summary episode to `ticket:{id}`.
3. **If FAIL:** Generate a gap analysis, log it to `ticket.gap_analysis`, record it as a `TraceEpisode` + `Lesson` candidate in `ticket:{id}`, and move the ticket back to `to-do`. When the execution agent picks it up again, it automatically recalls that gap analysis.

### 6.5 Human Actions (Drag-and-Drop & `human-review` Comments)
- **Moving `human-review` → `to-do` with comments:**
  - Store the human comment as a high-priority `TraceEpisode` in `ticket:{id}` **and** extract a reusable `Lesson` node into `global` or `workspace:{hash}` (with an `APPLIES_TO` edge).
  - If a new human comment contradicts an older rule, invalidate the old edge's `invalid_at` timestamp rather than deleting it—preserving bi-temporal history of why preferences changed.
- **Moving to `done` (Memory Consolidation):**
  - Trigger a lightweight distillation step that reads `ticket:{id}` traces, extracts reusable `WorkspaceFact` and `Lesson` nodes into `workspace:{hash}` and `global`, and links them via `LEARNED_FROM` edges.
- **Manual Drag to `blocked` or `to-do`:**
  - Abort any running `JoinHandle` if dragged out of `in-progress` / `agent-review`, and log the state transition in `ticket:{id}`.

---

## 7. Practical Implementation Notes

- **Non-blocking UI:** Run `grit-core` calls (`search`, `apply`) off the main UI render thread (e.g., via `tokio::task::spawn_blocking`) if your UI framework uses a synchronous render loop.
- **Crash-Safe Orphan Recovery:** Because `grit-core` commits ops into SQLite in the same transaction, if the application crashes mid-ticket, the Scrum Master detects the orphan on next startup and the agent resumes with its prior `trace_log` and `gap_analysis`.
- **Embeddings:** `grit-core` does not compute embeddings itself. If you want vector recall alongside BM25, call a local embedding model (e.g., via Ollama or your OpenAI-compatible endpoint) and attach vectors to `TraceEpisode` and `Lesson` nodes before searching. Without embeddings, `grit-core` still supports deterministic BM25 + graph expansion.
- **Hot-Reloading Config:** Since the Scrum Master reads `Arc<Mutex<AgentConfig>>` when spawning each new execution or review agent, changes to `llm_endpoint_url`, `model_id`, or `stall_timeout` take effect immediately for the next agent cycle without restarting the app or reopening `grit-core`.
