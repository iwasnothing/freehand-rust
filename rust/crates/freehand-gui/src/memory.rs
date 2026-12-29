use crate::model::{now_ms, GuiError, Result, Ticket};
use grit_core::{Budget, Edge, Episode, GraphOp, Grit, Options, Query, SearchTarget, WriteItem};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

pub const GLOBAL_GROUP: &str = "global";

pub const KIND_TICKET: &str = "Ticket";
pub const KIND_LESSON: &str = "Lesson";
pub const KIND_WORKSPACE_FACT: &str = "WorkspaceFact";
pub const KIND_BLOCKER: &str = "Blocker";
pub const KIND_ANCHOR: &str = "Anchor";
pub const KIND_SCOPE_REGISTRY: &str = "ScopeRegistry";

pub const REL_LEARNED_FROM: &str = "LEARNED_FROM";
pub const REL_APPLIES_TO: &str = "APPLIES_TO";
pub const REL_SUPERSEDES: &str = "SUPERSEDES";
pub const REL_BLOCKED_BY: &str = "BLOCKED_BY";

/// Computes the deterministic workspace namespace `workspace:{16-hex}`.
pub fn workspace_group(workspace_dir: &Path) -> String {
    let canonical =
        std::fs::canonicalize(workspace_dir).unwrap_or_else(|_| workspace_dir.to_path_buf());
    let normalized = canonical.to_string_lossy();
    let mut hasher = Sha256::new();
    hasher.update(normalized.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(16);
    for b in &digest[..8] {
        hex.push_str(&format!("{b:02x}"));
    }
    format!("workspace:{hex}")
}

/// Computes the ticket namespace `ticket:{ticket_id}`.
pub fn ticket_group(ticket_id: &str) -> String {
    format!("ticket:{ticket_id}")
}

fn now_ts() -> i64 {
    now_ms() as i64
}

fn truncate_str(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let cut = s.floor_char_boundary(max_bytes);
    format!("{}...", &s[..cut])
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemorySnippet {
    pub id: String,
    pub group_id: String,
    pub kind: String,
    pub title: String,
    pub content: String,
    pub score: f64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Default)]
pub struct RecalledMemory {
    pub global_items: Vec<MemorySnippet>,
    pub workspace_items: Vec<MemorySnippet>,
    pub ticket_items: Vec<MemorySnippet>,
}

impl RecalledMemory {
    pub fn total_count(&self) -> usize {
        self.global_items.len() + self.workspace_items.len() + self.ticket_items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.total_count() == 0
    }

    pub fn summary_line(&self) -> String {
        format!(
            "Recalled {} global, {} workspace, {} ticket memory item(s)",
            self.global_items.len(),
            self.workspace_items.len(),
            self.ticket_items.len()
        )
    }

    pub fn format_prompt_block(&self) -> String {
        if self.is_empty() {
            return "None".to_string();
        }
        let mut sections = Vec::new();
        if !self.global_items.is_empty() {
            let lines: Vec<String> = self
                .global_items
                .iter()
                .map(|m| {
                    format!(
                        "- [{}] {}: {}",
                        m.kind,
                        m.title,
                        truncate_str(&m.content, 360)
                    )
                })
                .collect();
            sections.push(format!("### Global Rules & Lessons\n{}", lines.join("\n")));
        }
        if !self.workspace_items.is_empty() {
            let lines: Vec<String> = self
                .workspace_items
                .iter()
                .map(|m| {
                    format!(
                        "- [{}] {}: {}",
                        m.kind,
                        m.title,
                        truncate_str(&m.content, 360)
                    )
                })
                .collect();
            sections.push(format!("### Workspace Knowledge\n{}", lines.join("\n")));
        }
        if !self.ticket_items.is_empty() {
            let lines: Vec<String> = self
                .ticket_items
                .iter()
                .map(|m| {
                    format!(
                        "- [{}] {}: {}",
                        m.kind,
                        m.title,
                        truncate_str(&m.content, 360)
                    )
                })
                .collect();
            sections.push(format!("### Ticket Episodic History\n{}", lines.join("\n")));
        }
        sections.join("\n\n")
    }
}

#[derive(Debug, Clone)]
pub struct StoredLesson {
    pub id: Uuid,
    pub group_id: String,
    pub text: String,
    pub active: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemoryItemKind {
    Node(String),
    Episode(String),
}

impl MemoryItemKind {
    pub fn label(&self) -> &str {
        match self {
            MemoryItemKind::Node(k) => k.as_str(),
            MemoryItemKind::Episode(k) => {
                if k.is_empty() {
                    "Episode"
                } else {
                    k.as_str()
                }
            }
        }
    }

    pub fn is_episode(&self) -> bool {
        matches!(self, MemoryItemKind::Episode(_))
    }
}

#[derive(Debug, Clone)]
pub struct MemoryEdgeView {
    pub id: Uuid,
    pub src: Uuid,
    pub dst: Uuid,
    pub src_label: String,
    pub dst_label: String,
    pub rel: String,
    pub fact: String,
    pub group_id: String,
    pub valid_at: Option<i64>,
    pub invalid_at: Option<i64>,
    pub created_at: i64,
}

impl MemoryEdgeView {
    pub fn is_active(&self) -> bool {
        self.invalid_at.is_none()
    }
}

#[derive(Debug, Clone)]
pub struct MemoryItemView {
    pub id: Uuid,
    pub group_id: String,
    pub kind: MemoryItemKind,
    pub title: String,
    pub content: String,
    pub created_at: i64,
    pub active: bool,
    pub superseded_at: Option<i64>,
    pub edge_count: usize,
    pub attrs_preview: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct MemoryStatsView {
    pub total_nodes: usize,
    pub total_edges: usize,
    pub total_episodes: usize,
    pub active_lessons: usize,
    pub superseded_lessons: usize,
    pub workspace_facts: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplorerScopeFilter {
    All,
    Global,
    Workspaces,
    Tickets,
}

impl ExplorerScopeFilter {
    pub const ALL: [ExplorerScopeFilter; 4] = [
        ExplorerScopeFilter::All,
        ExplorerScopeFilter::Global,
        ExplorerScopeFilter::Workspaces,
        ExplorerScopeFilter::Tickets,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ExplorerScopeFilter::All => "All Scopes",
            ExplorerScopeFilter::Global => "Global",
            ExplorerScopeFilter::Workspaces => "Workspaces",
            ExplorerScopeFilter::Tickets => "Tickets",
        }
    }

    pub fn matches_group(self, group_id: &str) -> bool {
        match self {
            ExplorerScopeFilter::All => true,
            ExplorerScopeFilter::Global => group_id == GLOBAL_GROUP,
            ExplorerScopeFilter::Workspaces => group_id.starts_with("workspace:"),
            ExplorerScopeFilter::Tickets => group_id.starts_with("ticket:"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplorerTypeFilter {
    All,
    Lessons,
    WorkspaceFacts,
    Tickets,
    Blockers,
    Episodes,
}

impl ExplorerTypeFilter {
    pub const ALL: [ExplorerTypeFilter; 6] = [
        ExplorerTypeFilter::All,
        ExplorerTypeFilter::Lessons,
        ExplorerTypeFilter::WorkspaceFacts,
        ExplorerTypeFilter::Tickets,
        ExplorerTypeFilter::Blockers,
        ExplorerTypeFilter::Episodes,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ExplorerTypeFilter::All => "All Types",
            ExplorerTypeFilter::Lessons => "Lessons",
            ExplorerTypeFilter::WorkspaceFacts => "Workspace Facts",
            ExplorerTypeFilter::Tickets => "Tickets",
            ExplorerTypeFilter::Blockers => "Blockers",
            ExplorerTypeFilter::Episodes => "Episodes",
        }
    }

    pub fn matches_item(self, kind: &MemoryItemKind) -> bool {
        match self {
            ExplorerTypeFilter::All => true,
            ExplorerTypeFilter::Lessons => {
                matches!(kind, MemoryItemKind::Node(k) if k == KIND_LESSON)
            }
            ExplorerTypeFilter::WorkspaceFacts => {
                matches!(kind, MemoryItemKind::Node(k) if k == KIND_WORKSPACE_FACT)
            }
            ExplorerTypeFilter::Tickets => {
                matches!(kind, MemoryItemKind::Node(k) if k == KIND_TICKET)
            }
            ExplorerTypeFilter::Blockers => {
                matches!(kind, MemoryItemKind::Node(k) if k == KIND_BLOCKER)
            }
            ExplorerTypeFilter::Episodes => matches!(kind, MemoryItemKind::Episode(_)),
        }
    }
}

#[derive(Debug, Clone)]
pub struct MemoryExplorerFilter {
    pub query: String,
    pub scope: ExplorerScopeFilter,
    pub exact_group: Option<String>,
    pub item_type: ExplorerTypeFilter,
    pub include_superseded: bool,
}

impl Default for MemoryExplorerFilter {
    fn default() -> Self {
        Self {
            query: String::new(),
            scope: ExplorerScopeFilter::All,
            exact_group: None,
            item_type: ExplorerTypeFilter::All,
            include_superseded: false,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct MemoryExplorerResult {
    pub stats: MemoryStatsView,
    pub groups: Vec<(String, String)>, // (group_id, human_label)
    pub items: Vec<MemoryItemView>,
    pub edges_by_node: HashMap<Uuid, Vec<MemoryEdgeView>>,
}

#[derive(Debug, Clone, Default)]
pub struct TicketMemoryView {
    pub ticket_group: String,
    pub workspace_group: String,
    pub ticket_items: Vec<MemoryItemView>,
    pub workspace_items: Vec<MemoryItemView>,
    pub global_items: Vec<MemoryItemView>,
    pub edges_by_node: HashMap<Uuid, Vec<MemoryEdgeView>>,
}

struct MemoryInner {
    grit: Arc<Grit>,
    /// Cache of deterministic logical keys (e.g. "anchor:global", "ticket:FH-001") -> Uuid
    key_cache: Mutex<HashMap<String, Uuid>>,
}

#[derive(Clone)]
pub struct MemoryStore {
    inner: Arc<MemoryInner>,
}

impl MemoryStore {
    pub fn open(db_path: &Path, device_id: &str) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| GuiError::Io(e.to_string()))?;
        }
        let grit = Grit::open(db_path, Options::new(device_id))
            .map_err(|e| GuiError::Io(format!("failed to open grit-core memory.db: {e}")))?;
        let store = Self {
            inner: Arc::new(MemoryInner {
                grit: Arc::new(grit),
                key_cache: Mutex::new(HashMap::new()),
            }),
        };
        let _ = store.ensure_global_anchor();
        Ok(store)
    }

    pub fn grit(&self) -> Arc<Grit> {
        Arc::clone(&self.inner.grit)
    }

    fn ensure_scope_registered(&self, group_id: &str, label: &str) {
        if group_id == GLOBAL_GROUP {
            return;
        }
        let cache_key = format!("reg:{group_id}");
        if self
            .inner
            .key_cache
            .lock()
            .unwrap()
            .contains_key(&cache_key)
        {
            return;
        }
        if let Ok(nodes) = self.inner.grit.nodes_in_group(GLOBAL_GROUP) {
            if let Some(existing) = nodes.into_iter().find(|n| {
                n.kind == KIND_SCOPE_REGISTRY
                    && n.expired_at.is_none()
                    && n.attrs.get("target_group").and_then(|v| v.as_str()) == Some(group_id)
            }) {
                self.inner
                    .key_cache
                    .lock()
                    .unwrap()
                    .insert(cache_key, existing.id);
                return;
            }
        }
        let id = self.inner.grit.new_id();
        let _ = self.inner.grit.apply(GraphOp::AddNode {
            id,
            kind: KIND_SCOPE_REGISTRY.into(),
            name: label.to_string(),
            summary: format!("Registered memory namespace {group_id}"),
            attrs: serde_json::json!({
                "target_group": group_id,
                "label": label,
            }),
            group_id: GLOBAL_GROUP.into(),
        });
        self.inner.key_cache.lock().unwrap().insert(cache_key, id);
    }

    fn ensure_global_anchor(&self) -> Result<Uuid> {
        let cache_key = "anchor:global".to_string();
        if let Some(id) = self
            .inner
            .key_cache
            .lock()
            .unwrap()
            .get(&cache_key)
            .copied()
        {
            return Ok(id);
        }
        if let Ok(nodes) = self.inner.grit.nodes_in_group(GLOBAL_GROUP) {
            if let Some(existing) = nodes
                .into_iter()
                .find(|n| n.kind == KIND_ANCHOR && n.expired_at.is_none() && n.name == GLOBAL_GROUP)
            {
                self.inner
                    .key_cache
                    .lock()
                    .unwrap()
                    .insert(cache_key, existing.id);
                return Ok(existing.id);
            }
        }
        let id = self.inner.grit.new_id();
        self.inner
            .grit
            .apply(GraphOp::AddNode {
                id,
                kind: KIND_ANCHOR.into(),
                name: GLOBAL_GROUP.into(),
                summary: "Global long-term memory scope".into(),
                attrs: serde_json::json!({"scope": GLOBAL_GROUP}),
                group_id: GLOBAL_GROUP.into(),
            })
            .map_err(|e| GuiError::Io(e.to_string()))?;
        self.inner.key_cache.lock().unwrap().insert(cache_key, id);
        Ok(id)
    }

    fn ensure_workspace_anchor(
        &self,
        ws_group: &str,
        workspace_dir: Option<&Path>,
    ) -> Result<Uuid> {
        let label = workspace_dir
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| ws_group.to_string());
        let ws_path_str = workspace_dir
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| ws_group.to_string());
        self.ensure_scope_registered(ws_group, &format!("Workspace: {label}"));

        let cache_key = format!("anchor:{ws_group}");
        if let Some(id) = self
            .inner
            .key_cache
            .lock()
            .unwrap()
            .get(&cache_key)
            .copied()
        {
            return Ok(id);
        }
        if let Ok(nodes) = self.inner.grit.nodes_in_group(ws_group) {
            if let Some(existing) = nodes
                .into_iter()
                .find(|n| n.kind == KIND_ANCHOR && n.expired_at.is_none())
            {
                self.inner
                    .key_cache
                    .lock()
                    .unwrap()
                    .insert(cache_key, existing.id);
                return Ok(existing.id);
            }
        }
        let id = self.inner.grit.new_id();
        self.inner
            .grit
            .apply(GraphOp::AddNode {
                id,
                kind: KIND_ANCHOR.into(),
                name: label,
                summary: format!("Workspace scope for {ws_path_str}"),
                attrs: serde_json::json!({
                    "scope": ws_group,
                    "workspace_dir": ws_path_str,
                }),
                group_id: ws_group.into(),
            })
            .map_err(|e| GuiError::Io(e.to_string()))?;
        self.inner.key_cache.lock().unwrap().insert(cache_key, id);
        Ok(id)
    }

    fn find_ticket_node_id(&self, ticket_id: &str) -> Option<Uuid> {
        let cache_key = format!("ticket:{ticket_id}");
        if let Some(id) = self
            .inner
            .key_cache
            .lock()
            .unwrap()
            .get(&cache_key)
            .copied()
        {
            return Some(id);
        }
        let tg = ticket_group(ticket_id);
        if let Ok(nodes) = self.inner.grit.nodes_in_group(&tg) {
            if let Some(existing) = nodes.into_iter().find(|n| {
                n.kind == KIND_TICKET
                    && n.expired_at.is_none()
                    && n.attrs.get("ticket_id").and_then(|v| v.as_str()) == Some(ticket_id)
            }) {
                self.inner
                    .key_cache
                    .lock()
                    .unwrap()
                    .insert(cache_key, existing.id);
                return Some(existing.id);
            }
        }
        None
    }

    fn ensure_ticket_node(&self, ticket: &Ticket) -> Result<Uuid> {
        let tg = ticket_group(&ticket.id);
        let wg = workspace_group(&ticket.workspace_dir);
        self.ensure_scope_registered(&tg, &format!("Ticket: {}", ticket.id));
        let _ = self.ensure_workspace_anchor(&wg, Some(&ticket.workspace_dir));

        if let Some(id) = self.find_ticket_node_id(&ticket.id) {
            return Ok(id);
        }
        let id = self.inner.grit.new_id();
        let summary = format!(
            "{} | Status: {} | Criteria: {}",
            ticket.objective,
            ticket.column.slug(),
            truncate_str(&ticket.acceptance_criteria, 300)
        );
        self.inner
            .grit
            .apply(GraphOp::AddNode {
                id,
                kind: KIND_TICKET.into(),
                name: format!("{}: {}", ticket.id, truncate_str(&ticket.objective, 80)),
                summary,
                attrs: serde_json::json!({
                    "ticket_id": ticket.id,
                    "objective": ticket.objective,
                    "description": ticket.description,
                    "acceptance_criteria": ticket.acceptance_criteria,
                    "workspace_dir": ticket.workspace_dir.display().to_string(),
                    "workspace_group": wg,
                    "status": ticket.column.slug(),
                }),
                group_id: tg,
            })
            .map_err(|e| GuiError::Io(e.to_string()))?;
        self.inner
            .key_cache
            .lock()
            .unwrap()
            .insert(format!("ticket:{}", ticket.id), id);
        Ok(id)
    }

    /// 6.1 Ticket Creation: save Ticket node and initial TraceEpisode in `ticket:{id}`.
    pub fn record_ticket_created(&self, ticket: &Ticket) -> Result<()> {
        let ticket_node_id = self.ensure_ticket_node(ticket)?;
        let tg = ticket_group(&ticket.id);
        let ep_id = self.inner.grit.new_id();
        let content = format!(
            "Ticket {} created in To-Do.\nObjective: {}\nDescription: {}\nAcceptance Criteria: {}\nWorkspace: {}",
            ticket.id,
            ticket.objective,
            ticket.description,
            ticket.acceptance_criteria,
            ticket.workspace_dir.display()
        );
        self.inner
            .grit
            .apply(GraphOp::AddEpisode {
                id: ep_id,
                source: format!("ticket:{}", ticket.id),
                kind: "ticket_created".into(),
                content,
                occurred_at: now_ts(),
                group_id: tg,
                metadata: Some(
                    serde_json::json!({
                        "title": "Ticket created",
                        "ticket_id": ticket.id,
                        "status": ticket.column.slug(),
                    })
                    .to_string(),
                ),
                mentions: vec![ticket_node_id],
            })
            .map_err(|e| GuiError::Io(e.to_string()))?;
        Ok(())
    }

    /// Appends a TraceEpisode in `ticket:{ticket_id}` linked to the Ticket node if present.
    pub fn record_episode(
        &self,
        ticket_id: &str,
        source: &str,
        kind: &str,
        title: &str,
        body: &str,
    ) -> Result<Uuid> {
        let tg = ticket_group(ticket_id);
        self.ensure_scope_registered(&tg, &format!("Ticket: {ticket_id}"));
        let mentions = self
            .find_ticket_node_id(ticket_id)
            .into_iter()
            .collect::<Vec<_>>();
        let ep_id = self.inner.grit.new_id();
        self.inner
            .grit
            .apply(GraphOp::AddEpisode {
                id: ep_id,
                source: source.to_string(),
                kind: kind.to_string(),
                content: format!("{title}\n{body}"),
                occurred_at: now_ts(),
                group_id: tg,
                metadata: Some(
                    serde_json::json!({
                        "title": title,
                        "ticket_id": ticket_id,
                    })
                    .to_string(),
                ),
                mentions,
            })
            .map_err(|e| GuiError::Io(e.to_string()))?;
        Ok(ep_id)
    }

    /// Updates Ticket node status metadata and appends a transition episode when status changes.
    pub fn record_ticket_status(&self, ticket: &Ticket, note: &str) -> Result<()> {
        let ticket_node_id = self.ensure_ticket_node(ticket)?;
        let wg = workspace_group(&ticket.workspace_dir);
        let tg = ticket_group(&ticket.id);
        let new_status = ticket.column.slug();
        let status_unchanged = self
            .inner
            .grit
            .node(ticket_node_id)
            .ok()
            .flatten()
            .and_then(|n| n.attrs.get("status").and_then(|v| v.as_str()).map(str::to_string))
            .is_some_and(|prev| prev == new_status);

        let summary = format!(
            "{} | Status: {} | Criteria: {}",
            ticket.objective,
            new_status,
            truncate_str(&ticket.acceptance_criteria, 300)
        );
        let mut ops = vec![WriteItem::Op(GraphOp::UpdateNode {
            id: ticket_node_id,
            name: None,
            summary: Some(summary),
            kind: None,
            attrs: Some(serde_json::json!({
                "ticket_id": ticket.id,
                "objective": ticket.objective,
                "description": ticket.description,
                "acceptance_criteria": ticket.acceptance_criteria,
                "workspace_dir": ticket.workspace_dir.display().to_string(),
                "workspace_group": wg,
                "status": new_status,
            })),
        })];
        if !status_unchanged {
            let ep_id = self.inner.grit.new_id();
            ops.push(WriteItem::Op(GraphOp::AddEpisode {
                id: ep_id,
                source: "status_transition".into(),
                kind: "status_change".into(),
                content: format!(
                    "Ticket {} -> {}: {}",
                    ticket.id,
                    ticket.column.label(),
                    note
                ),
                occurred_at: now_ts(),
                group_id: tg,
                metadata: Some(
                    serde_json::json!({
                        "title": format!("Moved to {}", ticket.column.label()),
                        "ticket_id": ticket.id,
                        "status": new_status,
                    })
                    .to_string(),
                ),
                mentions: vec![ticket_node_id],
            }));
        }
        self.inner
            .grit
            .apply_batch(ops)
            .map_err(|e| GuiError::Io(e.to_string()))?;
        Ok(())
    }

    /// Records a stall or error blocker node + `BLOCKED_BY` edge + episode in `ticket:{id}`.
    pub fn record_blocker(&self, ticket: &Ticket, reason: &str) -> Result<Uuid> {
        let ticket_node_id = self.ensure_ticket_node(ticket)?;
        let tg = ticket_group(&ticket.id);
        let blocker_id = self.inner.grit.new_id();
        let edge_id = self.inner.grit.new_id();
        let ep_id = self.inner.grit.new_id();
        let ts = now_ts();
        self.inner
            .grit
            .apply_batch(vec![
                WriteItem::Op(GraphOp::AddNode {
                    id: blocker_id,
                    kind: KIND_BLOCKER.into(),
                    name: format!("Blocker: {}", truncate_str(reason, 64)),
                    summary: reason.to_string(),
                    attrs: serde_json::json!({
                        "ticket_id": ticket.id,
                        "reason": reason,
                    }),
                    group_id: tg.clone(),
                }),
                WriteItem::Op(GraphOp::AddEdge {
                    id: edge_id,
                    src: ticket_node_id,
                    dst: blocker_id,
                    rel: REL_BLOCKED_BY.into(),
                    fact: format!("Ticket {} blocked by: {}", ticket.id, reason),
                    attrs: serde_json::json!({"ticket_id": ticket.id}),
                    group_id: tg.clone(),
                    valid_at: Some(ts),
                    invalid_at: None,
                }),
                WriteItem::Op(GraphOp::AddEpisode {
                    id: ep_id,
                    source: "blocker".into(),
                    kind: "blocker".into(),
                    content: format!("Ticket {} blocked: {}", ticket.id, reason),
                    occurred_at: ts,
                    group_id: tg,
                    metadata: Some(
                        serde_json::json!({
                            "title": "Ticket Blocked",
                            "ticket_id": ticket.id,
                        })
                        .to_string(),
                    ),
                    mentions: vec![ticket_node_id, blocker_id, edge_id],
                }),
            ])
            .map_err(|e| GuiError::Io(e.to_string()))?;
        Ok(blocker_id)
    }

    /// Records a `Lesson` node in `scope_group` (`global`, `workspace:{hash}`, or `ticket:{id}`),
    /// connects `APPLIES_TO` and `LEARNED_FROM`, and supersedes any contradicted lesson IDs
    /// using `SUPERSEDES` + `GraphOp::InvalidateEdge` (preserving bi-temporal history).
    pub fn record_lesson(
        &self,
        scope_group: &str,
        workspace_dir: Option<&Path>,
        ticket_id: &str,
        lesson_text: &str,
        category: &str,
        supersedes_lesson_ids: &[Uuid],
    ) -> Result<Uuid> {
        let trimmed = lesson_text.trim();
        if trimmed.is_empty() {
            return Err(GuiError::Invalid("Lesson text cannot be empty".into()));
        }

        // Deduplicate identical active lesson in the same scope when not explicitly superseding.
        if supersedes_lesson_ids.is_empty() {
            let existing = self.list_active_lessons(scope_group);
            if let Some(found) = existing
                .into_iter()
                .find(|l| l.text.eq_ignore_ascii_case(trimmed))
            {
                return Ok(found.id);
            }
        }

        let anchor_id = if scope_group == GLOBAL_GROUP {
            self.ensure_global_anchor()?
        } else if scope_group.starts_with("workspace:") {
            self.ensure_workspace_anchor(scope_group, workspace_dir)?
        } else {
            self.ensure_scope_registered(scope_group, &format!("Ticket: {ticket_id}"));
            self.find_ticket_node_id(ticket_id).unwrap_or_else(|| {
                self.ensure_global_anchor()
                    .unwrap_or_else(|_| self.inner.grit.new_id())
            })
        };

        let ts = now_ts();
        let lesson_id = self.inner.grit.new_id();
        let mut batch = vec![
            WriteItem::Op(GraphOp::AddNode {
                id: lesson_id,
                kind: KIND_LESSON.into(),
                name: truncate_str(trimmed, 72),
                summary: trimmed.to_string(),
                attrs: serde_json::json!({
                    "scope": scope_group,
                    "source_ticket_id": ticket_id,
                    "category": category,
                }),
                group_id: scope_group.to_string(),
            }),
            WriteItem::Op(GraphOp::AddEdge {
                id: self.inner.grit.new_id(),
                src: lesson_id,
                dst: anchor_id,
                rel: REL_APPLIES_TO.into(),
                fact: format!("Lesson applies to {scope_group}: {trimmed}"),
                attrs: serde_json::json!({
                    "scope": scope_group,
                    "category": category,
                }),
                group_id: scope_group.to_string(),
                valid_at: Some(ts),
                invalid_at: None,
            }),
        ];

        if let Some(ticket_node_id) = self.find_ticket_node_id(ticket_id) {
            batch.push(WriteItem::Op(GraphOp::AddEdge {
                id: self.inner.grit.new_id(),
                src: lesson_id,
                dst: ticket_node_id,
                rel: REL_LEARNED_FROM.into(),
                fact: format!("Lesson learned from ticket {ticket_id}: {trimmed}"),
                attrs: serde_json::json!({"ticket_id": ticket_id}),
                group_id: scope_group.to_string(),
                valid_at: Some(ts),
                invalid_at: None,
            }));
        }

        // Bi-temporal supersession: add SUPERSEDES edge & invalidate old APPLIES_TO edges
        for &old_id in supersedes_lesson_ids {
            if old_id == lesson_id {
                continue;
            }
            batch.push(WriteItem::Op(GraphOp::AddEdge {
                id: self.inner.grit.new_id(),
                src: lesson_id,
                dst: old_id,
                rel: REL_SUPERSEDES.into(),
                fact: format!("New lesson supersedes previous rule ({old_id}): {trimmed}"),
                attrs: serde_json::json!({"superseded_by": lesson_id.to_string()}),
                group_id: scope_group.to_string(),
                valid_at: Some(ts),
                invalid_at: None,
            }));

            if let Ok(history) = self.inner.grit.node_history(old_id) {
                for edge in history.edges {
                    if edge.src == old_id && edge.rel == REL_APPLIES_TO && edge.invalid_at.is_none()
                    {
                        batch.push(WriteItem::Op(GraphOp::InvalidateEdge {
                            edge_id: edge.id,
                            invalid_at: ts,
                        }));
                    }
                }
            }
        }

        self.inner
            .grit
            .apply_batch(batch)
            .map_err(|e| GuiError::Io(e.to_string()))?;
        Ok(lesson_id)
    }

    /// Records a `WorkspaceFact` node in `workspace:{hash}` with `APPLIES_TO` and `LEARNED_FROM`.
    pub fn record_workspace_fact(
        &self,
        workspace_dir: &Path,
        ticket_id: &str,
        fact_text: &str,
    ) -> Result<Uuid> {
        let trimmed = fact_text.trim();
        if trimmed.is_empty() {
            return Err(GuiError::Invalid("Workspace fact cannot be empty".into()));
        }
        let wg = workspace_group(workspace_dir);
        let anchor_id = self.ensure_workspace_anchor(&wg, Some(workspace_dir))?;

        // Deduplicate identical active workspace fact
        if let Ok(nodes) = self.inner.grit.nodes_in_group(&wg) {
            if let Some(existing) = nodes.into_iter().find(|n| {
                n.kind == KIND_WORKSPACE_FACT
                    && n.expired_at.is_none()
                    && n.summary.eq_ignore_ascii_case(trimmed)
            }) {
                return Ok(existing.id);
            }
        }

        let ts = now_ts();
        let fact_id = self.inner.grit.new_id();
        let mut batch = vec![
            WriteItem::Op(GraphOp::AddNode {
                id: fact_id,
                kind: KIND_WORKSPACE_FACT.into(),
                name: truncate_str(trimmed, 72),
                summary: trimmed.to_string(),
                attrs: serde_json::json!({
                    "workspace_dir": workspace_dir.display().to_string(),
                    "source_ticket_id": ticket_id,
                }),
                group_id: wg.clone(),
            }),
            WriteItem::Op(GraphOp::AddEdge {
                id: self.inner.grit.new_id(),
                src: fact_id,
                dst: anchor_id,
                rel: REL_APPLIES_TO.into(),
                fact: format!("Workspace fact for {}: {trimmed}", workspace_dir.display()),
                attrs: serde_json::json!({"workspace_group": wg}),
                group_id: wg.clone(),
                valid_at: Some(ts),
                invalid_at: None,
            }),
        ];

        if let Some(ticket_node_id) = self.find_ticket_node_id(ticket_id) {
            batch.push(WriteItem::Op(GraphOp::AddEdge {
                id: self.inner.grit.new_id(),
                src: fact_id,
                dst: ticket_node_id,
                rel: REL_LEARNED_FROM.into(),
                fact: format!("Workspace fact discovered in ticket {ticket_id}: {trimmed}"),
                attrs: serde_json::json!({"ticket_id": ticket_id}),
                group_id: wg,
                valid_at: Some(ts),
                invalid_at: None,
            }));
        }

        self.inner
            .grit
            .apply_batch(batch)
            .map_err(|e| GuiError::Io(e.to_string()))?;
        Ok(fact_id)
    }

    /// Lists all active (non-superseded) `Lesson` nodes in a scope group.
    pub fn list_active_lessons(&self, scope_group: &str) -> Vec<StoredLesson> {
        let Ok(nodes) = self.inner.grit.nodes_in_group(scope_group) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for node in nodes {
            if node.kind != KIND_LESSON || node.expired_at.is_some() {
                continue;
            }
            let (active, _) = self.node_active_status(node.id);
            if active {
                out.push(StoredLesson {
                    id: node.id,
                    group_id: node.group_id,
                    text: node.summary,
                    active,
                    created_at: node.created_at,
                });
            }
        }
        out.sort_by_key(|a| std::cmp::Reverse(a.created_at));
        out
    }

    /// Checks if a node has any active `APPLIES_TO` edge (or no `APPLIES_TO` edges at all).
    /// Returns `(is_active, Option<invalidated_at>)`.
    fn node_active_status(&self, node_id: Uuid) -> (bool, Option<i64>) {
        let Ok(history) = self.inner.grit.node_history(node_id) else {
            return (true, None);
        };
        let applies_edges: Vec<&Edge> = history
            .edges
            .iter()
            .filter(|e| e.src == node_id && e.rel == REL_APPLIES_TO)
            .collect();
        if applies_edges.is_empty() {
            return (true, None);
        }
        let has_active = applies_edges.iter().any(|e| e.invalid_at.is_none());
        if has_active {
            (true, None)
        } else {
            let latest_invalid = applies_edges.iter().filter_map(|e| e.invalid_at).max();
            (false, latest_invalid)
        }
    }

    fn search_scope_snippets(
        &self,
        group_id: &str,
        query_text: &str,
        max_items: usize,
        include_recent_active_fallback: bool,
    ) -> Vec<MemorySnippet> {
        let mut results: Vec<MemorySnippet> = Vec::new();
        let mut seen_ids: HashSet<String> = HashSet::new();

        let trimmed_q = query_text.trim();
        if !trimmed_q.is_empty() {
            if let Ok(hits) = self.inner.grit.search(
                Query::text(trimmed_q)
                    .group(group_id)
                    .budget(Budget::items(max_items * 2)),
            ) {
                for hit in hits {
                    if results.len() >= max_items {
                        break;
                    }
                    match hit.target {
                        SearchTarget::Node(n) => {
                            if n.kind == KIND_ANCHOR
                                || n.kind == KIND_SCOPE_REGISTRY
                                || n.expired_at.is_some()
                            {
                                continue;
                            }
                            let (active, _) = self.node_active_status(n.id);
                            if !active {
                                continue;
                            }
                            let id_str = n.id.to_string();
                            if seen_ids.insert(id_str.clone()) {
                                results.push(MemorySnippet {
                                    id: id_str,
                                    group_id: n.group_id,
                                    kind: n.kind,
                                    title: n.name,
                                    content: n.summary,
                                    score: hit.score,
                                    created_at: n.created_at,
                                });
                            }
                        }
                        SearchTarget::Episode(ep) => {
                            let id_str = ep.id.to_string();
                            if seen_ids.insert(id_str.clone()) {
                                let title = episode_title(&ep);
                                results.push(MemorySnippet {
                                    id: id_str,
                                    group_id: ep.group_id,
                                    kind: if ep.kind.is_empty() {
                                        "Episode".into()
                                    } else {
                                        ep.kind
                                    },
                                    title,
                                    content: ep.content,
                                    score: hit.score,
                                    created_at: ep.occurred_at,
                                });
                            }
                        }
                        SearchTarget::Edge(e) => {
                            if e.invalid_at.is_some() || e.expired_at.is_some() {
                                continue;
                            }
                            let id_str = e.id.to_string();
                            if seen_ids.insert(id_str.clone()) {
                                results.push(MemorySnippet {
                                    id: id_str,
                                    group_id: e.group_id,
                                    kind: e.rel,
                                    title: "Fact".into(),
                                    content: e.fact,
                                    score: hit.score,
                                    created_at: e.created_at,
                                });
                            }
                        }
                    }
                }
            }
        }

        // Pure-graph fallback: ensure recent active Lessons / WorkspaceFacts in global or workspace
        // are recalled even when the ticket objective uses different keywords than the rule.
        if include_recent_active_fallback && results.len() < max_items {
            if let Ok(mut nodes) = self.inner.grit.nodes_in_group(group_id) {
                nodes.sort_by_key(|a| std::cmp::Reverse(a.created_at));
                for n in nodes {
                    if results.len() >= max_items {
                        break;
                    }
                    if n.expired_at.is_some()
                        || !matches!(n.kind.as_str(), KIND_LESSON | KIND_WORKSPACE_FACT)
                    {
                        continue;
                    }
                    let (active, _) = self.node_active_status(n.id);
                    if !active {
                        continue;
                    }
                    let id_str = n.id.to_string();
                    if seen_ids.insert(id_str.clone()) {
                        results.push(MemorySnippet {
                            id: id_str,
                            group_id: n.group_id,
                            kind: n.kind,
                            title: n.name,
                            content: n.summary,
                            score: 0.0,
                            created_at: n.created_at,
                        });
                    }
                }
            }
        }

        results
    }

    /// 6.2 Execution Agent Pre-Plan Recall across `global`, `workspace:{hash}`, and `ticket:{id}`.
    pub fn recall_for_execution(&self, ticket: &Ticket) -> RecalledMemory {
        let global_q = format!("{} {}", ticket.objective, ticket.acceptance_criteria);
        let ws_q = format!("{} {}", ticket.objective, ticket.description);
        let mut ticket_q = format!(
            "{} {}",
            ticket.objective,
            ticket.latest_gap_analysis.as_deref().unwrap_or("")
        );
        for c in &ticket.comments {
            ticket_q.push(' ');
            ticket_q.push_str(&c.body);
        }

        let wg = workspace_group(&ticket.workspace_dir);
        let tg = ticket_group(&ticket.id);

        let global_items = self.search_scope_snippets(GLOBAL_GROUP, &global_q, 6, true);
        let workspace_items = self.search_scope_snippets(&wg, &ws_q, 6, true);
        let mut ticket_items = self.search_scope_snippets(&tg, &ticket_q, 8, false);

        // Also include the most recent ticket episodes for crash-safe orphan recovery
        if ticket_items.len() < 6 {
            if let Ok(mut eps) = self.inner.grit.episodes_in_group(&tg) {
                eps.reverse();
                let seen: HashSet<String> = ticket_items.iter().map(|s| s.id.clone()).collect();
                for ep in eps {
                    if ticket_items.len() >= 6 {
                        break;
                    }
                    let id_str = ep.id.to_string();
                    if !seen.contains(&id_str) && ep.kind != "ticket_created" {
                        ticket_items.push(MemorySnippet {
                            id: id_str,
                            group_id: ep.group_id.clone(),
                            kind: if ep.kind.is_empty() {
                                "Episode".into()
                            } else {
                                ep.kind.clone()
                            },
                            title: episode_title(&ep),
                            content: ep.content,
                            score: 0.0,
                            created_at: ep.occurred_at,
                        });
                    }
                }
            }
        }

        RecalledMemory {
            global_items,
            workspace_items,
            ticket_items,
        }
    }

    /// 6.4 Review Agent Context Recall across `ticket:{id}`, `global`, and `workspace:{hash}`.
    pub fn recall_for_review(&self, ticket: &Ticket) -> RecalledMemory {
        self.recall_for_execution(ticket)
    }

    /// Async non-blocking wrapper for execution/review recall.
    pub async fn recall_for_execution_async(&self, ticket: Ticket) -> RecalledMemory {
        let mem = self.clone();
        tokio::task::spawn_blocking(move || mem.recall_for_execution(&ticket))
            .await
            .unwrap_or_default()
    }

    pub async fn record_episode_async(
        &self,
        ticket_id: String,
        source: String,
        kind: String,
        title: String,
        body: String,
    ) {
        let mem = self.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let _ = mem.record_episode(&ticket_id, &source, &kind, &title, &body);
        })
        .await;
    }

    pub async fn record_ticket_status_async(&self, ticket: Ticket, note: String) {
        let mem = self.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let _ = mem.record_ticket_status(&ticket, &note);
        })
        .await;
    }

    pub async fn record_blocker_async(&self, ticket: Ticket, reason: String) {
        let mem = self.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let _ = mem.record_blocker(&ticket, &reason);
        })
        .await;
    }

    /// Discovers all known memory namespaces `(group_id, human_label)`.
    pub fn list_groups(&self) -> Vec<(String, String)> {
        let mut groups: BTreeMap<String, String> = BTreeMap::new();
        groups.insert(GLOBAL_GROUP.to_string(), "Global".to_string());
        if let Ok(nodes) = self.inner.grit.nodes_in_group(GLOBAL_GROUP) {
            for n in nodes {
                if n.kind == KIND_SCOPE_REGISTRY && n.expired_at.is_none() {
                    if let Some(g) = n.attrs.get("target_group").and_then(|v| v.as_str()) {
                        let label = n
                            .attrs
                            .get("label")
                            .and_then(|v| v.as_str())
                            .unwrap_or(g)
                            .to_string();
                        groups.insert(g.to_string(), label);
                    }
                }
            }
        }
        groups.into_iter().collect()
    }

    fn build_node_labels(&self, groups: &[(String, String)]) -> HashMap<Uuid, String> {
        let mut labels = HashMap::new();
        for (gid, _) in groups {
            if let Ok(nodes) = self.inner.grit.nodes_in_group(gid) {
                for n in nodes {
                    labels.insert(n.id, format!("[{}] {}", n.kind, truncate_str(&n.name, 48)));
                }
            }
        }
        labels
    }

    fn collect_edges_for_nodes(
        &self,
        node_ids: &HashSet<Uuid>,
        labels: &HashMap<Uuid, String>,
        include_superseded: bool,
    ) -> HashMap<Uuid, Vec<MemoryEdgeView>> {
        let mut map: HashMap<Uuid, Vec<MemoryEdgeView>> = HashMap::new();
        for &nid in node_ids {
            let Ok(history) = self.inner.grit.node_history(nid) else {
                continue;
            };
            let mut views = Vec::new();
            for e in history.edges {
                if e.expired_at.is_some() {
                    continue;
                }
                if !include_superseded && e.invalid_at.is_some() {
                    continue;
                }
                let src_label = labels
                    .get(&e.src)
                    .cloned()
                    .unwrap_or_else(|| e.src.to_string()[..8].to_string());
                let dst_label = labels
                    .get(&e.dst)
                    .cloned()
                    .unwrap_or_else(|| e.dst.to_string()[..8].to_string());
                views.push(MemoryEdgeView {
                    id: e.id,
                    src: e.src,
                    dst: e.dst,
                    src_label,
                    dst_label,
                    rel: e.rel,
                    fact: e.fact,
                    group_id: e.group_id,
                    valid_at: e.valid_at,
                    invalid_at: e.invalid_at,
                    created_at: e.created_at,
                });
            }
            map.insert(nid, views);
        }
        map
    }

    /// Queries per-ticket memory across `ticket:{id}`, `workspace:{hash}`, and `global` for the Detail Panel UI.
    pub fn query_ticket_memory(
        &self,
        ticket: &Ticket,
        query_text: Option<&str>,
    ) -> TicketMemoryView {
        let tg = ticket_group(&ticket.id);
        let wg = workspace_group(&ticket.workspace_dir);
        let q = query_text.unwrap_or("").trim().to_lowercase();

        let groups = vec![
            (GLOBAL_GROUP.to_string(), "Global".to_string()),
            (wg.clone(), "Workspace".to_string()),
            (tg.clone(), format!("Ticket: {}", ticket.id)),
        ];
        let labels = self.build_node_labels(&groups);

        let mut all_node_ids: HashSet<Uuid> = HashSet::new();
        let collect_group = |gid: &str, include_episodes: bool| -> Vec<MemoryItemView> {
            let mut items = Vec::new();
            if let Ok(nodes) = self.inner.grit.nodes_in_group(gid) {
                for n in nodes {
                    if n.expired_at.is_some()
                        || matches!(n.kind.as_str(), KIND_ANCHOR | KIND_SCOPE_REGISTRY)
                    {
                        continue;
                    }
                    if !q.is_empty()
                        && !n.name.to_lowercase().contains(&q)
                        && !n.summary.to_lowercase().contains(&q)
                        && !n.kind.to_lowercase().contains(&q)
                    {
                        continue;
                    }
                    let (active, superseded_at) = self.node_active_status(n.id);
                    let edge_count = self
                        .inner
                        .grit
                        .node_history(n.id)
                        .map(|h| h.edges.len())
                        .unwrap_or(0);
                    items.push(MemoryItemView {
                        id: n.id,
                        group_id: n.group_id,
                        kind: MemoryItemKind::Node(n.kind),
                        title: n.name,
                        content: n.summary,
                        created_at: n.created_at,
                        active,
                        superseded_at,
                        edge_count,
                        attrs_preview: format_attrs_preview(&n.attrs),
                    });
                }
            }
            if include_episodes {
                if let Ok(eps) = self.inner.grit.episodes_in_group(gid) {
                    for ep in eps {
                        let title = episode_title(&ep);
                        if !q.is_empty()
                            && !title.to_lowercase().contains(&q)
                            && !ep.content.to_lowercase().contains(&q)
                            && !ep.kind.to_lowercase().contains(&q)
                        {
                            continue;
                        }
                        items.push(MemoryItemView {
                            id: ep.id,
                            group_id: ep.group_id,
                            kind: MemoryItemKind::Episode(ep.kind),
                            title,
                            content: ep.content,
                            created_at: ep.occurred_at,
                            active: true,
                            superseded_at: None,
                            edge_count: 0,
                            attrs_preview: None,
                        });
                    }
                }
            }
            items.sort_by_key(|a| std::cmp::Reverse(a.created_at));
            dedupe_status_episodes(items)
        };

        let ticket_items = collect_group(&tg, true);
        let workspace_items = collect_group(&wg, false);
        let global_items = collect_group(GLOBAL_GROUP, false);

        for item in ticket_items
            .iter()
            .chain(workspace_items.iter())
            .chain(global_items.iter())
        {
            if !item.kind.is_episode() {
                all_node_ids.insert(item.id);
            }
        }
        let edges_by_node = self.collect_edges_for_nodes(&all_node_ids, &labels, true);

        TicketMemoryView {
            ticket_group: tg,
            workspace_group: wg,
            ticket_items,
            workspace_items,
            global_items,
            edges_by_node,
        }
    }

    /// Global Memory Explorer query with free-text search, scope, type, and bi-temporal filtering.
    pub fn explore_memory(&self, filter: &MemoryExplorerFilter) -> MemoryExplorerResult {
        let groups = self.list_groups();
        let labels = self.build_node_labels(&groups);

        // Compute aggregate stats across all known groups
        let raw_stats = self.inner.grit.stats().unwrap_or_default();
        let mut active_lessons = 0usize;
        let mut superseded_lessons = 0usize;
        let mut workspace_facts = 0usize;
        let mut visible_nodes_total = 0usize;

        for (gid, _) in &groups {
            if let Ok(nodes) = self.inner.grit.nodes_in_group(gid) {
                for n in nodes {
                    if n.expired_at.is_some()
                        || matches!(n.kind.as_str(), KIND_ANCHOR | KIND_SCOPE_REGISTRY)
                    {
                        continue;
                    }
                    visible_nodes_total += 1;
                    if n.kind == KIND_LESSON {
                        let (active, _) = self.node_active_status(n.id);
                        if active {
                            active_lessons += 1;
                        } else {
                            superseded_lessons += 1;
                        }
                    } else if n.kind == KIND_WORKSPACE_FACT {
                        workspace_facts += 1;
                    }
                }
            }
        }

        let stats = MemoryStatsView {
            total_nodes: visible_nodes_total,
            total_edges: raw_stats.edges,
            total_episodes: raw_stats.episodes,
            active_lessons,
            superseded_lessons,
            workspace_facts,
        };

        let matching_groups: Vec<String> = groups
            .iter()
            .map(|(gid, _)| gid.clone())
            .filter(|gid| {
                if let Some(exact) = &filter.exact_group {
                    gid == exact
                } else {
                    filter.scope.matches_group(gid)
                }
            })
            .collect();

        let trimmed_q = filter.query.trim();
        let mut items: Vec<MemoryItemView> = Vec::new();
        let mut seen_ids: BTreeSet<Uuid> = BTreeSet::new();

        if !trimmed_q.is_empty() {
            // Use grit-core's native BM25 + trigram + graph expansion search!
            for gid in &matching_groups {
                if let Ok(hits) = self
                    .inner
                    .grit
                    .search(Query::text(trimmed_q).group(gid).budget(Budget::items(40)))
                {
                    for hit in hits {
                        match hit.target {
                            SearchTarget::Node(n) => {
                                if n.expired_at.is_some()
                                    || matches!(n.kind.as_str(), KIND_ANCHOR | KIND_SCOPE_REGISTRY)
                                {
                                    continue;
                                }
                                let kind = MemoryItemKind::Node(n.kind.clone());
                                if !filter.item_type.matches_item(&kind) {
                                    continue;
                                }
                                let (active, superseded_at) = self.node_active_status(n.id);
                                if !filter.include_superseded && !active {
                                    continue;
                                }
                                if seen_ids.insert(n.id) {
                                    let edge_count = self
                                        .inner
                                        .grit
                                        .node_history(n.id)
                                        .map(|h| h.edges.len())
                                        .unwrap_or(0);
                                    items.push(MemoryItemView {
                                        id: n.id,
                                        group_id: n.group_id,
                                        kind,
                                        title: n.name,
                                        content: n.summary,
                                        created_at: n.created_at,
                                        active,
                                        superseded_at,
                                        edge_count,
                                        attrs_preview: format_attrs_preview(&n.attrs),
                                    });
                                }
                            }
                            SearchTarget::Episode(ep) => {
                                let kind = MemoryItemKind::Episode(ep.kind.clone());
                                if !filter.item_type.matches_item(&kind) {
                                    continue;
                                }
                                if seen_ids.insert(ep.id) {
                                    items.push(MemoryItemView {
                                        id: ep.id,
                                        group_id: ep.group_id.clone(),
                                        kind,
                                        title: episode_title(&ep),
                                        content: ep.content,
                                        created_at: ep.occurred_at,
                                        active: true,
                                        superseded_at: None,
                                        edge_count: 0,
                                        attrs_preview: None,
                                    });
                                }
                            }
                            SearchTarget::Edge(e) => {
                                // Pull in the source node if it matches filters
                                if let Ok(Some(n)) = self.inner.grit.node(e.src) {
                                    if n.expired_at.is_none()
                                        && !matches!(
                                            n.kind.as_str(),
                                            KIND_ANCHOR | KIND_SCOPE_REGISTRY
                                        )
                                    {
                                        let kind = MemoryItemKind::Node(n.kind.clone());
                                        if filter.item_type.matches_item(&kind) {
                                            let (active, superseded_at) =
                                                self.node_active_status(n.id);
                                            if (filter.include_superseded || active)
                                                && seen_ids.insert(n.id)
                                            {
                                                let edge_count = self
                                                    .inner
                                                    .grit
                                                    .node_history(n.id)
                                                    .map(|h| h.edges.len())
                                                    .unwrap_or(0);
                                                items.push(MemoryItemView {
                                                    id: n.id,
                                                    group_id: n.group_id,
                                                    kind,
                                                    title: n.name,
                                                    content: n.summary,
                                                    created_at: n.created_at,
                                                    active,
                                                    superseded_at,
                                                    edge_count,
                                                    attrs_preview: format_attrs_preview(&n.attrs),
                                                });
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        } else {
            // Browse mode: list all matching nodes & episodes across selected groups
            for gid in &matching_groups {
                if let Ok(nodes) = self.inner.grit.nodes_in_group(gid) {
                    for n in nodes {
                        if n.expired_at.is_some()
                            || matches!(n.kind.as_str(), KIND_ANCHOR | KIND_SCOPE_REGISTRY)
                        {
                            continue;
                        }
                        let kind = MemoryItemKind::Node(n.kind.clone());
                        if !filter.item_type.matches_item(&kind) {
                            continue;
                        }
                        let (active, superseded_at) = self.node_active_status(n.id);
                        if !filter.include_superseded && !active {
                            continue;
                        }
                        if seen_ids.insert(n.id) {
                            let edge_count = self
                                .inner
                                .grit
                                .node_history(n.id)
                                .map(|h| h.edges.len())
                                .unwrap_or(0);
                            items.push(MemoryItemView {
                                id: n.id,
                                group_id: n.group_id,
                                kind,
                                title: n.name,
                                content: n.summary,
                                created_at: n.created_at,
                                active,
                                superseded_at,
                                edge_count,
                                attrs_preview: format_attrs_preview(&n.attrs),
                            });
                        }
                    }
                }
                if matches!(
                    filter.item_type,
                    ExplorerTypeFilter::All | ExplorerTypeFilter::Episodes
                ) {
                    if let Ok(eps) = self.inner.grit.episodes_in_group(gid) {
                        for ep in eps {
                            let kind = MemoryItemKind::Episode(ep.kind.clone());
                            if seen_ids.insert(ep.id) {
                                items.push(MemoryItemView {
                                    id: ep.id,
                                    group_id: ep.group_id.clone(),
                                    kind,
                                    title: episode_title(&ep),
                                    content: ep.content,
                                    created_at: ep.occurred_at,
                                    active: true,
                                    superseded_at: None,
                                    edge_count: 0,
                                    attrs_preview: None,
                                });
                            }
                        }
                    }
                }
            }
            items.sort_by_key(|a| std::cmp::Reverse(a.created_at));
        }

        let items = dedupe_status_episodes(items);

        let node_ids: HashSet<Uuid> = items
            .iter()
            .filter(|i| !i.kind.is_episode())
            .map(|i| i.id)
            .collect();
        let edges_by_node =
            self.collect_edges_for_nodes(&node_ids, &labels, filter.include_superseded);

        MemoryExplorerResult {
            stats,
            groups,
            items,
            edges_by_node,
        }
    }
}

/// Collapses consecutive duplicate `status_change` episodes with the same `(group_id, title)`
/// (keeping the most recent entry in descending timestamp order) so pre-existing histories stay clean.
fn dedupe_status_episodes(items: Vec<MemoryItemView>) -> Vec<MemoryItemView> {
    let mut out: Vec<MemoryItemView> = Vec::with_capacity(items.len());
    let mut last_status_key: Option<(String, String)> = None;
    for item in items {
        let is_status = matches!(&item.kind, MemoryItemKind::Episode(k) if k == "status_change");
        if is_status {
            let key = (item.group_id.clone(), item.title.clone());
            if last_status_key.as_ref() == Some(&key) {
                continue;
            }
            last_status_key = Some(key);
        } else {
            last_status_key = None;
        }
        out.push(item);
    }
    out
}

fn episode_title(ep: &Episode) -> String {
    if let Some(meta) = &ep.metadata {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(meta) {
            if let Some(t) = v.get("title").and_then(|v| v.as_str()) {
                if !t.trim().is_empty() {
                    return t.to_string();
                }
            }
        }
    }
    ep.content
        .lines()
        .next()
        .map(|l| truncate_str(l.trim(), 72))
        .unwrap_or_else(|| ep.source.clone())
}

fn format_attrs_preview(attrs: &serde_json::Value) -> Option<String> {
    let obj = attrs.as_object()?;
    if obj.is_empty() {
        return None;
    }
    let parts: Vec<String> = obj
        .iter()
        .filter(|(k, _)| {
            !matches!(
                k.as_str(),
                "description" | "acceptance_criteria" | "objective"
            )
        })
        .map(|(k, v)| match v.as_str() {
            Some(s) => format!("{k}: {}", truncate_str(s, 64)),
            None => format!("{k}: {v}"),
        })
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" • "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Column;
    use std::path::PathBuf;
    use tempfile::tempdir;

    fn sample_ticket(id: &str, ws: PathBuf, obj: &str) -> Ticket {
        Ticket {
            id: id.into(),
            objective: obj.into(),
            description: "Test description".into(),
            acceptance_criteria: "All checks pass".into(),
            workspace_dir: ws,
            column: Column::ToDo,
            created_at_ms: 1000,
            updated_at_ms: 1000,
            last_heartbeat_ms: None,
            current_iteration: 0,
            review_rejections: 0,
            active_run_id: None,
            active_stage: None,
            active_stage_detail: None,
            blocked_reason: None,
            latest_plan: None,
            latest_gap_analysis: None,
            completion_summary: None,
            latest_review_result: None,
            artifacts: Vec::new(),
            started_at_ms: None,
            completed_at_ms: None,
            total_duration_ms: 0,
            active_run_started_ms: None,
            last_model_id: None,
            usage: crate::model::TicketUsage::default(),
            task_type: crate::coding::TaskType::General,
            coding: None,
            latest_test_evaluation: None,
            research: None,
            latest_research_quality: None,
            latest_research_metrics: None,
            data_transform: None,
            latest_data_transform_metrics: None,
            skills: Vec::new(),
            trace: Vec::new(),
            comments: Vec::new(),
            chat_history: Vec::new(),
        }
    }

    #[test]
    fn memory_namespaces_persist_across_reopen_and_isolate_workspaces() {
        let tmp = tempdir().unwrap();
        let db = tmp.path().join("memory.db");
        let ws_a = tmp.path().join("ws_a");
        let ws_b = tmp.path().join("ws_b");
        std::fs::create_dir_all(&ws_a).unwrap();
        std::fs::create_dir_all(&ws_b).unwrap();

        let t1 = sample_ticket("FH-001", ws_a.clone(), "Build Rust CLI");
        {
            let mem = MemoryStore::open(&db, "test-dev").unwrap();
            mem.record_ticket_created(&t1).unwrap();
            mem.record_lesson(
                GLOBAL_GROUP,
                None,
                &t1.id,
                "Always run cargo clippy before agent-review",
                "quality",
                &[],
            )
            .unwrap();
            mem.record_workspace_fact(
                &ws_a,
                &t1.id,
                "Workspace A uses Makefile target `make verify`",
            )
            .unwrap();
        }

        // Reopen from disk and check cross-session recall & workspace isolation
        let reopened = MemoryStore::open(&db, "test-dev").unwrap();
        let t2_same_ws = sample_ticket("FH-002", ws_a.clone(), "Add subcommand to Rust CLI");
        let recalled_a = reopened.recall_for_execution(&t2_same_ws);
        assert!(recalled_a
            .global_items
            .iter()
            .any(|m| m.content.contains("cargo clippy")));
        assert!(recalled_a
            .workspace_items
            .iter()
            .any(|m| m.content.contains("make verify")));

        let t3_other_ws = sample_ticket("FH-003", ws_b.clone(), "Build Python script");
        let recalled_b = reopened.recall_for_execution(&t3_other_ws);
        assert!(recalled_b
            .global_items
            .iter()
            .any(|m| m.content.contains("cargo clippy")));
        assert!(
            recalled_b.workspace_items.is_empty(),
            "workspace B must not leak workspace A facts"
        );
    }

    #[test]
    fn bitemporal_lesson_supersession_invalidates_old_edge_and_preserves_history() {
        let tmp = tempdir().unwrap();
        let db = tmp.path().join("memory.db");
        let ws = tmp.path().join("ws");
        std::fs::create_dir_all(&ws).unwrap();

        let mem = MemoryStore::open(&db, "test-dev").unwrap();
        let t1 = sample_ticket("FH-001", ws.clone(), "Format output");
        mem.record_ticket_created(&t1).unwrap();

        let old_id = mem
            .record_lesson(
                GLOBAL_GROUP,
                None,
                &t1.id,
                "Format reports as plain text",
                "style",
                &[],
            )
            .unwrap();

        let new_id = mem
            .record_lesson(
                GLOBAL_GROUP,
                None,
                &t1.id,
                "Format reports as Markdown tables",
                "style",
                &[old_id],
            )
            .unwrap();

        // Active lessons should only include the new rule
        let active = mem.list_active_lessons(GLOBAL_GROUP);
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].id, new_id);

        // Explorer with active-only hides old rule; with include_superseded shows both
        let active_res = mem.explore_memory(&MemoryExplorerFilter {
            scope: ExplorerScopeFilter::Global,
            item_type: ExplorerTypeFilter::Lessons,
            include_superseded: false,
            ..Default::default()
        });
        assert_eq!(active_res.items.len(), 1);
        assert_eq!(active_res.items[0].id, new_id);

        let full_res = mem.explore_memory(&MemoryExplorerFilter {
            scope: ExplorerScopeFilter::Global,
            item_type: ExplorerTypeFilter::Lessons,
            include_superseded: true,
            ..Default::default()
        });
        assert_eq!(full_res.items.len(), 2);
        assert_eq!(full_res.stats.active_lessons, 1);
        assert_eq!(full_res.stats.superseded_lessons, 1);
        assert!(full_res
            .edges_by_node
            .get(&new_id)
            .unwrap()
            .iter()
            .any(|e| e.rel == REL_SUPERSEDES && e.dst == old_id));
    }

    #[test]
    fn blocker_and_ticket_memory_query_work() {
        let tmp = tempdir().unwrap();
        let db = tmp.path().join("memory.db");
        let ws = tmp.path().join("ws");
        std::fs::create_dir_all(&ws).unwrap();

        let mem = MemoryStore::open(&db, "test-dev").unwrap();
        let t1 = sample_ticket("FH-001", ws.clone(), "Compile app");
        mem.record_ticket_created(&t1).unwrap();
        mem.record_blocker(&t1, "Agent stalled after 120s").unwrap();

        let view = mem.query_ticket_memory(&t1, None);
        assert!(view
            .ticket_items
            .iter()
            .any(|i| i.kind == MemoryItemKind::Node(KIND_BLOCKER.into())));
        assert!(view
            .edges_by_node
            .values()
            .flatten()
            .any(|e| e.rel == REL_BLOCKED_BY));
    }
}
