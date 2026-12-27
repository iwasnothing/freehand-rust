use crate::agent::TicketDraftRequest;
use crate::memory::{ExplorerScopeFilter, ExplorerTypeFilter};
use crate::model::{now_ms, BoardSnapshot, BoardStore, Column, NewTicketInput, Ticket};
use crate::scrum_master::ScrumMasterHandle;
use crate::skills::{discover_workspace_skills, load_skills_from_path, InstalledSkill};
use crate::ui::config_modal::{render_config_modal, ConfigModalState};
use crate::ui::detail_panel::{
    render_detail_panel, DetailPanelState, DetailTab, TicketMemoryScope, TraceFilter,
};
use crate::ui::memory_explorer::{render_memory_explorer, MemoryExplorerState};
use crate::ui::ticket_modal::{
    render_create_ticket_modal, CreateTicketModalState, SkillCategoryFilter,
};
use gpui::{
    actions, div, prelude::*, px, rgb, rgba, size, App, AsyncApp, Context, FocusHandle, Focusable,
    Half, KeyBinding, MouseButton, Pixels, Point, Render, WeakEntity, Window,
};
use std::path::PathBuf;
use std::time::Duration;
use uuid::Uuid;

actions!(kanban_board, [CloseOverlay]);

pub fn bind_board_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", CloseOverlay, None)]);
}

#[derive(Clone)]
pub struct TicketDrag {
    pub ticket_id: String,
    pub objective: String,
    pub from_column: Column,
    pub position: Point<Pixels>,
}

impl TicketDrag {
    fn with_position(&self, position: Point<Pixels>) -> Self {
        let mut copy = self.clone();
        copy.position = position;
        copy
    }
}

impl Render for TicketDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let card_size = size(px(220.0), px(64.0));
        div()
            .pl(self.position.x - card_size.width.half())
            .pt(self.position.y - card_size.height.half())
            .child(
                div()
                    .w(card_size.width)
                    .p_3()
                    .rounded_lg()
                    .bg(rgba(0x1e293bee))
                    .border_2()
                    .border_color(rgb(0x38bdf8))
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(rgb(0x38bdf8))
                            .child(self.ticket_id.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0xf8fafc))
                            .overflow_hidden()
                            .child(truncate_label(&self.objective, 48)),
                    ),
            )
    }
}

pub struct KanbanApp {
    focus_handle: FocusHandle,
    store: BoardStore,
    scrum: ScrumMasterHandle,
    default_workspace: PathBuf,
    snapshot: BoardSnapshot,
    create_modal: Option<CreateTicketModalState>,
    config_modal: Option<ConfigModalState>,
    detail_panel: Option<DetailPanelState>,
    memory_explorer: Option<MemoryExplorerState>,
}

impl Focusable for KanbanApp {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl KanbanApp {
    pub fn new(
        store: BoardStore,
        scrum: ScrumMasterHandle,
        default_workspace: PathBuf,
        cx: &mut Context<Self>,
    ) -> Self {
        let snapshot = store.snapshot();
        let sync_store = store.clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let mut last_rev = sync_store.revision();
            let mut last_active = 0usize;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                let cur_rev = sync_store.revision();
                let updated = this.update(cx, |app, cx| {
                    let cur_active = app.scrum.active_count();
                    let active_changed = cur_active != last_active;
                    last_active = cur_active;
                    if cur_rev != last_rev {
                        last_rev = cur_rev;
                        app.snapshot = app.store.snapshot();
                        cx.notify();
                    } else if active_changed || cur_active > 0 {
                        // Refresh active badge when workers finish and elapsed timers while active.
                        cx.notify();
                    }
                });
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            focus_handle: cx.focus_handle(),
            store,
            scrum,
            default_workspace,
            snapshot,
            create_modal: None,
            config_modal: None,
            detail_panel: None,
            memory_explorer: None,
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.snapshot = self.store.snapshot();
        cx.notify();
    }

    pub fn open_create_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.config_modal = None;
        self.detail_panel = None;
        self.memory_explorer = None;
        self.create_modal = Some(CreateTicketModalState::new(&self.default_workspace, cx));
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub fn close_create_modal(&mut self, cx: &mut Context<Self>) {
        self.create_modal = None;
        cx.notify();
    }

    pub fn close_active_overlay(&mut self, cx: &mut Context<Self>) {
        if self.create_modal.is_some()
            || self.config_modal.is_some()
            || self.detail_panel.is_some()
            || self.memory_explorer.is_some()
        {
            self.create_modal = None;
            self.config_modal = None;
            self.detail_panel = None;
            self.memory_explorer = None;
            cx.notify();
        }
    }

    pub fn dismiss_load_warnings(&mut self, cx: &mut Context<Self>) {
        self.store.dismiss_load_warnings();
        self.refresh(cx);
    }

    pub fn set_create_workspace(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            let s = path.to_string_lossy().to_string();
            modal
                .workspace
                .update(cx, |input, cx| input.set_text(s, cx));
            modal.available_workspace_skills = discover_workspace_skills(&path);
        }
        cx.notify();
    }

    pub fn toggle_skill_library(&mut self, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            modal.library_open = !modal.library_open;
            if modal.library_open {
                let ws_raw = modal.workspace.read(cx).text();
                let ws_path = PathBuf::from(ws_raw.trim());
                if ws_path.is_dir() {
                    modal.available_workspace_skills = discover_workspace_skills(&ws_path);
                }
            }
            cx.notify();
        }
    }

    pub fn set_skill_category(&mut self, cat: SkillCategoryFilter, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            modal.skill_category = cat;
            cx.notify();
        }
    }

    pub fn toggle_catalog_skill(&mut self, skill: InstalledSkill, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            if let Some(pos) = modal.skills.iter().position(|s| s.id == skill.id) {
                let removed = modal.skills.remove(pos);
                if modal.preview_skill_id.as_deref() == Some(removed.id.as_str()) {
                    modal.preview_skill_id = None;
                }
            } else {
                modal.skills.push(skill);
            }
            modal.skill_notice = None;
            cx.notify();
        }
    }

    pub fn remove_installed_skill(&mut self, skill_id: &str, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            modal.skills.retain(|s| s.id != skill_id);
            if modal.preview_skill_id.as_deref() == Some(skill_id) {
                modal.preview_skill_id = None;
            }
            modal.skill_notice = None;
            cx.notify();
        }
    }

    pub fn toggle_preview_skill(&mut self, skill_id: String, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            if modal.preview_skill_id.as_deref() == Some(skill_id.as_str()) {
                modal.preview_skill_id = None;
            } else {
                modal.preview_skill_id = Some(skill_id);
            }
            cx.notify();
        }
    }

    pub fn clear_preview_skill(&mut self, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            modal.preview_skill_id = None;
            cx.notify();
        }
    }

    pub fn install_skills_from_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let Some(modal) = self.create_modal.as_mut() else {
            return;
        };
        let mut added = 0usize;
        let mut last_err: Option<String> = None;
        for path in paths {
            match load_skills_from_path(&path) {
                Ok(loaded) => {
                    for skill in loaded {
                        if let Some(existing) = modal.skills.iter_mut().find(|s| s.id == skill.id) {
                            *existing = skill;
                        } else {
                            modal.skills.push(skill);
                        }
                        added += 1;
                    }
                }
                Err(err) => {
                    last_err = Some(err);
                }
            }
        }
        modal.skill_notice = if let Some(err) = last_err {
            if added > 0 {
                Some(format!("Added {added} skill(s); warning: {err}"))
            } else {
                Some(err)
            }
        } else if added > 0 {
            Some(format!("Installed {added} local skill(s)."))
        } else {
            None
        };
        cx.notify();
    }

    pub fn submit_create_ticket(&mut self, cx: &mut Context<Self>) {
        let Some(modal) = self.create_modal.as_mut() else {
            return;
        };
        let objective = modal.objective.read(cx).text();
        let description = modal.description.read(cx).text();
        let acceptance_criteria = modal.acceptance_criteria.read(cx).text();
        let ws_raw = modal.workspace.read(cx).text();
        let workspace_dir = PathBuf::from(ws_raw.trim());
        let skills = modal.skills.clone();

        if !workspace_dir.exists() {
            modal.error = Some(format!(
                "Workspace directory does not exist: {}",
                workspace_dir.display()
            ));
            cx.notify();
            return;
        }
        if !workspace_dir.is_dir() {
            modal.error = Some(format!(
                "Workspace path is not a directory: {}",
                workspace_dir.display()
            ));
            cx.notify();
            return;
        }

        match self.store.create_ticket_with_skills(
            NewTicketInput {
                objective,
                description,
                acceptance_criteria,
                workspace_dir,
            },
            skills,
        ) {
            Ok(_) => {
                self.create_modal = None;
                self.scrum.wake();
                self.refresh(cx);
            }
            Err(err) => {
                modal.error = Some(err.to_string());
                cx.notify();
            }
        }
    }

    pub fn generate_ticket_fields_with_ai(&mut self, cx: &mut Context<Self>) {
        let Some(modal) = self.create_modal.as_mut() else {
            return;
        };
        if modal.generating {
            return;
        }
        let objective = modal.objective.read(cx).text();
        if objective.trim().is_empty() {
            modal.error = Some("Enter an Objective first to generate with AI.".into());
            cx.notify();
            return;
        }
        let existing_description = modal.description.read(cx).text();
        let existing_acceptance_criteria = modal.acceptance_criteria.read(cx).text();
        let ws_raw = modal.workspace.read(cx).text();
        let workspace_dir = PathBuf::from(ws_raw.trim());
        let skills = modal.skills.clone();

        modal.generating = true;
        modal.error = None;
        modal.generation_seq = modal.generation_seq.wrapping_add(1);
        let seq = modal.generation_seq;
        cx.notify();

        let rx = self.scrum.generate_ticket_draft(TicketDraftRequest {
            objective,
            workspace_dir,
            existing_description,
            existing_acceptance_criteria,
            skills,
        });

        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let outcome = match rx.await {
                Ok(res) => res,
                Err(_) => Err("AI draft request was cancelled.".to_string()),
            };
            let _ = this.update(cx, |app, cx| {
                let Some(modal) = app.create_modal.as_mut() else {
                    return;
                };
                if modal.generation_seq != seq {
                    return;
                }
                modal.generating = false;
                match outcome {
                    Ok(draft) => {
                        modal.error = None;
                        if !draft.description.is_empty() {
                            let desc = draft.description;
                            modal
                                .description
                                .update(cx, |input, cx| input.set_text(desc, cx));
                        }
                        if !draft.acceptance_criteria.is_empty() {
                            let ac = draft.acceptance_criteria;
                            modal
                                .acceptance_criteria
                                .update(cx, |input, cx| input.set_text(ac, cx));
                        }
                    }
                    Err(err) => {
                        modal.error = Some(format!("AI generation failed: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_config_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.create_modal = None;
        self.detail_panel = None;
        self.memory_explorer = None;
        let cfg = self.store.config();
        self.config_modal = Some(ConfigModalState::from_config(&cfg, cx));
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub fn close_config_modal(&mut self, cx: &mut Context<Self>) {
        self.config_modal = None;
        cx.notify();
    }

    pub fn set_config_provider(&mut self, provider: String, cx: &mut Context<Self>) {
        if let Some(modal) = self.config_modal.as_mut() {
            modal.provider = provider;
        }
        cx.notify();
    }

    pub fn submit_config(&mut self, cx: &mut Context<Self>) {
        let Some(modal) = self.config_modal.as_mut() else {
            return;
        };
        let mut cfg = self.store.config();
        cfg.provider = modal.provider.clone();
        cfg.endpoint_url = modal.endpoint_url.read(cx).text();
        cfg.model_id = modal.model_id.read(cx).text();
        let key_env = modal.api_key_env.read(cx).text();
        cfg.api_key_env = if key_env.trim().is_empty() {
            None
        } else {
            Some(key_env.trim().to_string())
        };

        let stall_raw = modal.stall_timeout_secs.read(cx).text();
        match stall_raw.trim().parse::<u64>() {
            Ok(v) if v >= 5 => cfg.stall_timeout_secs = v,
            _ => {
                modal.error = Some("Stall timeout must be an integer >= 5 seconds.".into());
                cx.notify();
                return;
            }
        }

        let iter_raw = modal.max_iterations.read(cx).text();
        match iter_raw.trim().parse::<u32>() {
            Ok(v) if v >= 1 => cfg.max_iterations = v,
            _ => {
                modal.error = Some("Max iterations must be an integer >= 1.".into());
                cx.notify();
                return;
            }
        }

        let conc_raw = modal.max_concurrent_agents.read(cx).text();
        match conc_raw.trim().parse::<usize>() {
            Ok(v) if v >= 1 => cfg.max_concurrent_agents = v,
            _ => {
                modal.error = Some("Max concurrent agents must be an integer >= 1.".into());
                cx.notify();
                return;
            }
        }

        match self.store.update_config(cfg) {
            Ok(()) => {
                self.config_modal = None;
                self.scrum.wake();
                self.refresh(cx);
            }
            Err(err) => {
                modal.error = Some(err.to_string());
                cx.notify();
            }
        }
    }

    pub fn open_detail_panel(
        &mut self,
        ticket_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.create_modal = None;
        self.config_modal = None;
        self.memory_explorer = None;
        let initial_col = self
            .snapshot
            .tickets
            .iter()
            .find(|t| t.id == ticket_id)
            .map(|t| t.column)
            .unwrap_or(Column::ToDo);
        self.detail_panel = Some(DetailPanelState::new(ticket_id, initial_col, cx));
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub fn close_detail_panel(&mut self, cx: &mut Context<Self>) {
        self.detail_panel = None;
        cx.notify();
    }

    pub fn set_detail_tab(&mut self, tab: DetailTab, cx: &mut Context<Self>) {
        if let Some(panel) = self.detail_panel.as_mut() {
            panel.active_tab = tab;
            cx.notify();
        }
        if tab == DetailTab::Memory {
            self.refresh_ticket_memory(cx);
        }
    }

    pub fn set_ticket_memory_scope(&mut self, scope: TicketMemoryScope, cx: &mut Context<Self>) {
        if let Some(panel) = self.detail_panel.as_mut() {
            panel.memory_scope = scope;
            cx.notify();
        }
    }

    pub fn refresh_ticket_memory(&mut self, cx: &mut Context<Self>) {
        let Some(panel) = self.detail_panel.as_mut() else {
            return;
        };
        let ticket_id = panel.ticket_id.clone();
        let query = panel.memory_search_input.read(cx).text();
        let Some(ticket) = self.store.get_ticket(&ticket_id) else {
            return;
        };
        panel.memory_loading = true;
        cx.notify();

        let mem = self.store.memory();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let view = cx
                .background_executor()
                .spawn(async move {
                    let q = if query.trim().is_empty() {
                        None
                    } else {
                        Some(query.as_str())
                    };
                    mem.query_ticket_memory(&ticket, q)
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                if let Some(panel) = app.detail_panel.as_mut() {
                    if panel.ticket_id == ticket_id {
                        panel.memory_view = Some(view);
                        panel.memory_loading = false;
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    // --- Global Memory Explorer Controls ---

    pub fn open_memory_explorer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.create_modal = None;
        self.config_modal = None;
        self.detail_panel = None;
        self.memory_explorer = Some(MemoryExplorerState::new(cx));
        window.focus(&self.focus_handle, cx);
        self.refresh_memory_explorer(cx);
    }

    pub fn close_memory_explorer(&mut self, cx: &mut Context<Self>) {
        self.memory_explorer = None;
        cx.notify();
    }

    pub fn apply_memory_explorer_search(&mut self, cx: &mut Context<Self>) {
        if let Some(exp) = self.memory_explorer.as_mut() {
            exp.filter.query = exp.search_input.read(cx).text();
        }
        self.refresh_memory_explorer(cx);
    }

    pub fn clear_memory_explorer_search(&mut self, cx: &mut Context<Self>) {
        if let Some(exp) = self.memory_explorer.as_mut() {
            exp.search_input.update(cx, |input, cx| input.clear(cx));
            exp.filter.query.clear();
            exp.filter.exact_group = None;
        }
        self.refresh_memory_explorer(cx);
    }

    pub fn set_memory_explorer_scope(
        &mut self,
        scope: ExplorerScopeFilter,
        cx: &mut Context<Self>,
    ) {
        if let Some(exp) = self.memory_explorer.as_mut() {
            exp.filter.scope = scope;
            exp.filter.exact_group = None;
        }
        self.refresh_memory_explorer(cx);
    }

    pub fn set_memory_explorer_type(&mut self, ty: ExplorerTypeFilter, cx: &mut Context<Self>) {
        if let Some(exp) = self.memory_explorer.as_mut() {
            exp.filter.item_type = ty;
        }
        self.refresh_memory_explorer(cx);
    }

    pub fn toggle_memory_explorer_superseded(&mut self, cx: &mut Context<Self>) {
        if let Some(exp) = self.memory_explorer.as_mut() {
            exp.filter.include_superseded = !exp.filter.include_superseded;
        }
        self.refresh_memory_explorer(cx);
    }

    pub fn toggle_memory_explorer_exact_group(&mut self, group_id: String, cx: &mut Context<Self>) {
        if let Some(exp) = self.memory_explorer.as_mut() {
            if exp.filter.exact_group.as_deref() == Some(group_id.as_str()) {
                exp.filter.exact_group = None;
            } else {
                exp.filter.exact_group = Some(group_id);
            }
        }
        self.refresh_memory_explorer(cx);
    }

    pub fn select_memory_explorer_item(&mut self, id: Uuid, cx: &mut Context<Self>) {
        if let Some(exp) = self.memory_explorer.as_mut() {
            exp.selected_id = Some(id);
            cx.notify();
        }
    }

    pub fn refresh_memory_explorer(&mut self, cx: &mut Context<Self>) {
        let Some(exp) = self.memory_explorer.as_mut() else {
            return;
        };
        exp.filter.query = exp.search_input.read(cx).text();
        let filter = exp.filter.clone();
        exp.loading = true;
        cx.notify();

        let mem = self.store.memory();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let result = cx
                .background_executor()
                .spawn(async move { mem.explore_memory(&filter) })
                .await;
            let _ = this.update(cx, |app, cx| {
                if let Some(exp) = app.memory_explorer.as_mut() {
                    exp.result = result;
                    exp.loading = false;
                    if let Some(sel) = exp.selected_id {
                        if !exp.result.items.iter().any(|i| i.id == sel) {
                            exp.selected_id = exp.result.items.first().map(|i| i.id);
                        }
                    } else {
                        exp.selected_id = exp.result.items.first().map(|i| i.id);
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn toggle_brief_expanded(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = self.detail_panel.as_mut() {
            panel.brief_expanded = !panel.brief_expanded;
            cx.notify();
        }
    }

    pub fn toggle_outcome_expanded(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = self.detail_panel.as_mut() {
            panel.outcome_expanded = !panel.outcome_expanded;
            cx.notify();
        }
    }

    pub fn toggle_detail_skill(&mut self, skill_id: String, cx: &mut Context<Self>) {
        if let Some(panel) = self.detail_panel.as_mut() {
            if panel.expanded_skill_id.as_deref() == Some(skill_id.as_str()) {
                panel.expanded_skill_id = None;
            } else {
                panel.expanded_skill_id = Some(skill_id);
            }
            cx.notify();
        }
    }

    pub fn toggle_plan_expanded(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = self.detail_panel.as_mut() {
            panel.plan_expanded = !panel.plan_expanded;
            cx.notify();
        }
    }

    pub fn toggle_gap_expanded(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = self.detail_panel.as_mut() {
            panel.gap_expanded = !panel.gap_expanded;
            cx.notify();
        }
    }

    pub fn toggle_trace_row(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(panel) = self.detail_panel.as_mut() {
            if !panel.expanded_traces.remove(&index) {
                panel.expanded_traces.insert(index);
            }
            cx.notify();
        }
    }

    pub fn set_trace_filter(&mut self, filter: TraceFilter, cx: &mut Context<Self>) {
        if let Some(panel) = self.detail_panel.as_mut() {
            panel.trace_filter = filter;
            cx.notify();
        }
    }

    pub fn expand_all_traces(&mut self, cx: &mut Context<Self>) {
        let Some(panel) = self.detail_panel.as_mut() else {
            return;
        };
        if let Some(ticket) = self
            .snapshot
            .tickets
            .iter()
            .find(|t| t.id == panel.ticket_id)
        {
            for (ix, entry) in ticket.trace.iter().enumerate() {
                if panel.trace_filter.matches(&entry.kind) {
                    panel.expanded_traces.insert(ix);
                }
            }
        }
        cx.notify();
    }

    pub fn collapse_all_traces(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = self.detail_panel.as_mut() {
            panel.expanded_traces.clear();
            cx.notify();
        }
    }

    pub fn toggle_chat_tools(&mut self, msg_id: String, cx: &mut Context<Self>) {
        if let Some(panel) = self.detail_panel.as_mut() {
            if !panel.expanded_chat_tools.remove(&msg_id) {
                panel.expanded_chat_tools.insert(msg_id);
            }
            cx.notify();
        }
    }

    pub fn submit_chat_message(&mut self, ticket_id: &str, cx: &mut Context<Self>) {
        let Some(panel) = self.detail_panel.as_mut() else {
            return;
        };
        let body = panel.chat_input.read(cx).text();
        let trimmed = body.trim().to_string();
        if trimmed.is_empty() {
            panel.chat_error = Some("Message cannot be empty.".into());
            cx.notify();
            return;
        }
        if self.store.is_chat_busy(ticket_id) {
            panel.chat_error = Some("Agent is still responding to the previous message.".into());
            cx.notify();
            return;
        }
        panel.chat_error = None;
        panel.chat_input.update(cx, |input, cx| input.clear(cx));
        self.scrum.send_chat(ticket_id, trimmed);
        cx.notify();
    }

    pub fn move_ticket_and_sync(
        &mut self,
        ticket_id: &str,
        target: Column,
        cx: &mut Context<Self>,
    ) {
        if self
            .store
            .move_ticket_manual(ticket_id, target)
            .unwrap_or(false)
        {
            self.scrum.cancel_ticket(ticket_id);
            if target == Column::Done {
                self.scrum.consolidate_done(ticket_id);
            }
            self.scrum.wake();
            self.refresh(cx);
        }
    }

    pub fn delete_ticket_and_close(&mut self, ticket_id: &str, cx: &mut Context<Self>) {
        self.scrum.cancel_ticket(ticket_id);
        let _ = self.store.delete_ticket(ticket_id);
        self.detail_panel = None;
        self.refresh(cx);
    }

    pub fn submit_comment(&mut self, ticket_id: &str, move_to_todo: bool, cx: &mut Context<Self>) {
        let Some(panel) = self.detail_panel.as_mut() else {
            return;
        };
        let body = panel.comment_input.read(cx).text();
        match self.store.add_comment(ticket_id, "human", body.clone()) {
            Ok(_) => {
                panel.error = None;
                panel.comment_input.update(cx, |input, cx| input.clear(cx));
                self.scrum.distill_human_comment(ticket_id, body);
                if move_to_todo {
                    let _ = self.store.move_ticket_manual(ticket_id, Column::ToDo);
                    self.scrum.cancel_ticket(ticket_id);
                    self.scrum.wake();
                }
                self.refresh(cx);
            }
            Err(err) => {
                panel.error = Some(err.to_string());
                cx.notify();
            }
        }
    }

    fn render_card(&self, ticket: &Ticket, cx: &mut Context<Self>) -> impl IntoElement {
        let tid = ticket.id.clone();
        let tid_click = tid.clone();
        let drag_payload = TicketDrag {
            ticket_id: ticket.id.clone(),
            objective: ticket.objective.clone(),
            from_column: ticket.column,
            position: Point::default(),
        };
        let ws_name = ticket
            .workspace_dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| ticket.workspace_dir.to_string_lossy().to_string());
        let accent = rgb(ticket.column.accent_hex());

        let heartbeat_label = ticket.last_heartbeat_ms.map(|hb| {
            let elapsed_s = now_ms().saturating_sub(hb) / 1_000;
            format!("active • {elapsed_s}s ago")
        });

        div()
            .id(gpui::SharedString::from(format!("card-{tid}")))
            .w_full()
            .p_3()
            .rounded_lg()
            .bg(rgb(0x1e293b))
            .border_1()
            .border_color(rgb(0x334155))
            .hover(|s| s.border_color(accent).bg(rgb(0x263449)))
            .cursor_pointer()
            .flex()
            .flex_col()
            .gap_2()
            .on_drag(drag_payload, |info: &TicketDrag, pos, _, cx| {
                cx.new(|_| info.with_position(pos))
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_detail_panel(tid_click.clone(), window, cx);
            }))
            // Top row: ID + live indicator
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(accent)
                            .child(ticket.id.clone()),
                    )
                    .when_some(heartbeat_label, |this, lbl| {
                        this.child(
                            div()
                                .px_1p5()
                                .py_0p5()
                                .rounded_sm()
                                .bg(rgba(0x38bdf822))
                                .text_xs()
                                .text_color(rgb(0x7dd3fc))
                                .child(lbl),
                        )
                    }),
            )
            // Objective
            .child(
                div()
                    .text_sm()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(rgb(0xf8fafc))
                    .child(truncate_label(&ticket.objective, 96)),
            )
            // Latest Review Result pill if present
            .when_some(ticket.latest_review_result.as_ref(), |this, review| {
                let (bg, fg, label) = if review.passed {
                    (
                        rgba(0x10b98122),
                        rgb(0x6ee7b7),
                        format!("✓ Review Pass • i{}", review.iteration),
                    )
                } else {
                    (
                        rgba(0xef444422),
                        rgb(0xfca5a5),
                        format!("✗ Review Fail • i{}", review.iteration),
                    )
                };
                this.child(
                    div()
                        .flex()
                        .items_center()
                        .child(
                            div()
                                .px_1p5()
                                .py_0p5()
                                .rounded_sm()
                                .bg(bg)
                                .text_xs()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(fg)
                                .child(label),
                        ),
                )
            })
            // Blocked reason if present
            .when_some(ticket.blocked_reason.clone(), |this, reason| {
                let preview = crate::ui::markdown::summarize_one_line(&reason, 80);
                this.child(
                    div()
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .bg(rgba(0xef444422))
                        .text_xs()
                        .text_color(rgb(0xfca5a5))
                        .child(preview),
                )
            })
            // Footer metadata
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .text_xs()
                    .text_color(rgb(0x94a3b8))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .child(format!("📁 {}", truncate_label(&ws_name, 18))),
                    )
                    .child(div().flex_shrink_0().child(format!(
                        "i{} • {}t{}{}{}",
                        ticket.current_iteration,
                        ticket.trace.len(),
                        if ticket.skills.is_empty() {
                            String::new()
                        } else {
                            format!(" • ⚡{}", ticket.skills.len())
                        },
                        if ticket.comments.is_empty() {
                            String::new()
                        } else {
                            format!(" • 📝{}", ticket.comments.len())
                        },
                        if ticket.chat_history.is_empty() {
                            String::new()
                        } else {
                            format!(" • 💬{}", ticket.chat_history.len())
                        }
                    ))),
            )
    }
}

impl Render for KanbanApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let active_workers = self.scrum.active_count();
        let cfg = &self.snapshot.config;
        let model_badge = truncate_label(&cfg.model_id, 36);
        let timeout_badge = format!(
            "scan {}s • stall {}s • max {} agents",
            cfg.scan_interval_secs, cfg.stall_timeout_secs, cfg.max_concurrent_agents
        );

        let selected_ticket = self.detail_panel.as_ref().and_then(|p| {
            self.snapshot
                .tickets
                .iter()
                .find(|t| t.id == p.ticket_id)
                .cloned()
        });

        div()
            .relative()
            .size_full()
            .key_context("KanbanBoard")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &CloseOverlay, _, cx| {
                this.close_active_overlay(cx);
            }))
            .bg(rgb(0x020617))
            .text_color(rgb(0xf8fafc))
            .flex()
            .flex_col()
            // Top Header
            .child(
                div()
                    .h(px(56.0))
                    .px_5()
                    .bg(rgb(0x0f172a))
                    .border_b_1()
                    .border_color(rgb(0x1e293b))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(rgb(0xf8fafc))
                                    .child("FreeHand Agent Kanban"),
                            )
                            .child(
                                div()
                                    .px_2p5()
                                    .py_1()
                                    .rounded_full()
                                    .bg(if active_workers > 0 {
                                        rgba(0x38bdf822)
                                    } else {
                                        rgb(0x1e293b)
                                    })
                                    .border_1()
                                    .border_color(if active_workers > 0 {
                                        rgb(0x38bdf8)
                                    } else {
                                        rgb(0x334155)
                                    })
                                    .text_xs()
                                    .text_color(if active_workers > 0 {
                                        rgb(0x7dd3fc)
                                    } else {
                                        rgb(0x94a3b8)
                                    })
                                    .child(format!("Scrum Master • {active_workers} active")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(0x94a3b8))
                                    .child(format!("{model_badge}  |  {timeout_badge}")),
                            )
                            .child(
                                div()
                                    .id("open-memory-explorer-btn")
                                    .px_3()
                                    .py_1p5()
                                    .rounded_md()
                                    .bg(rgba(0x22d3ee1a))
                                    .border_1()
                                    .border_color(rgb(0x0891b2))
                                    .hover(|s| s.bg(rgba(0x22d3ee33)))
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(rgb(0x67e8f9))
                                    .cursor_pointer()
                                    .child("🧠 Memory")
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, window, cx| {
                                            this.open_memory_explorer(window, cx)
                                        }),
                                    ),
                            )
                            .child(
                                div()
                                    .id("open-config-btn")
                                    .px_3()
                                    .py_1p5()
                                    .rounded_md()
                                    .bg(rgb(0x1e293b))
                                    .border_1()
                                    .border_color(rgb(0x334155))
                                    .hover(|s| s.bg(rgb(0x334155)))
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(rgb(0xf1f5f9))
                                    .cursor_pointer()
                                    .child("⚙ Config")
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, window, cx| {
                                            this.open_config_modal(window, cx)
                                        }),
                                    ),
                            ),
                    ),
            )
            // Load Warning Banner (e.g. corrupt board.json / config.json backed up)
            .when(!self.snapshot.load_warnings.is_empty(), |this| {
                let warnings = self.snapshot.load_warnings.clone();
                this.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .px_5()
                        .py_2()
                        .bg(rgba(0xf59e0b22))
                        .border_b_1()
                        .border_color(rgb(0xf59e0b))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .children(warnings.into_iter().map(|msg| {
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .text_xs()
                                        .text_color(rgb(0xfef3c7))
                                        .child(format!("⚠ {msg}"))
                                })),
                        )
                        .child(
                            div()
                                .id("dismiss-load-warnings-btn")
                                .flex_shrink_0()
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .text_xs()
                                .text_color(rgb(0xfde68a))
                                .hover(|s| s.bg(rgba(0xf59e0b33)))
                                .cursor_pointer()
                                .child("✕")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.dismiss_load_warnings(cx);
                                    }),
                                ),
                        ),
                )
            })
            // 6-Column Kanban Grid
            .child(
                div()
                    .id("kanban-columns-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_x_scroll()
                    .p_4()
                    .flex()
                    .flex_row()
                    .gap_3()
                    .children(Column::ALL.into_iter().enumerate().map(|(col_ix, col)| {
                        let col_tickets: Vec<Ticket> = self
                            .snapshot
                            .tickets
                            .iter()
                            .filter(|t| t.column == col)
                            .cloned()
                            .collect();
                        let accent = rgb(col.accent_hex());

                        div()
                            .id(("col-drop", col_ix))
                            .flex_1()
                            .min_w(px(180.0))
                            .h_full()
                            .rounded_xl()
                            .bg(rgb(0x0f172a))
                            .border_1()
                            .border_color(rgb(0x1e293b))
                            .drag_over::<TicketDrag>(|style, _, _, _| {
                                style
                                    .bg(rgb(0x172554))
                                    .border_2()
                                    .border_color(rgb(0x38bdf8))
                            })
                            .on_drop(cx.listener(move |this, drag: &TicketDrag, _, cx| {
                                this.move_ticket_and_sync(&drag.ticket_id, col, cx);
                            }))
                            .flex()
                            .flex_col()
                            // Column Header
                            .child(
                                div()
                                    .px_3()
                                    .py_2p5()
                                    .border_b_1()
                                    .border_color(rgb(0x1e293b))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .w(px(8.0))
                                                    .h(px(8.0))
                                                    .rounded_full()
                                                    .bg(accent),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(rgb(0xe2e8f0))
                                                    .child(col.label()),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .px_2()
                                            .py_0p5()
                                            .rounded_full()
                                            .bg(rgb(0x1e293b))
                                            .text_xs()
                                            .text_color(rgb(0x94a3b8))
                                            .child(col_tickets.len().to_string()),
                                    ),
                            )
                            // Scrollable Card List
                            .child(
                                div()
                                    .id(("col-scroll", col_ix))
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .p_2p5()
                                    .flex()
                                    .flex_col()
                                    .gap_2p5()
                                    .children(
                                        col_tickets
                                            .iter()
                                            .map(|ticket| self.render_card(ticket, cx)),
                                    ),
                            )
                    })),
            )
            // Floating '+' Action Button (Lower-Right Corner)
            .child(
                div()
                    .id("fab-create-ticket")
                    .absolute()
                    .right_6()
                    .bottom_6()
                    .w(px(56.0))
                    .h(px(56.0))
                    .rounded_full()
                    .bg(rgb(0x0284c7))
                    .hover(|s| s.bg(rgb(0x0ea5e9)))
                    .border_2()
                    .border_color(rgb(0x38bdf8))
                    .shadow_lg()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_2xl()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(0xffffff))
                    .cursor_pointer()
                    .child("+")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| this.open_create_modal(window, cx)),
                    ),
            )
            // Overlays / Modals
            .when_some(self.create_modal.as_ref(), |this, modal| {
                this.child(render_create_ticket_modal(modal, cx))
            })
            .when_some(self.config_modal.as_ref(), |this, modal| {
                this.child(render_config_modal(modal, cx))
            })
            .when_some(self.memory_explorer.as_ref(), |this, explorer| {
                this.child(render_memory_explorer(explorer, cx))
            })
            .when_some(
                self.detail_panel.as_ref().zip(selected_ticket.as_ref()),
                |this, (panel, ticket)| {
                    let chat_busy = self.snapshot.chat_busy_tickets.contains(&ticket.id);
                    this.child(render_detail_panel(panel, ticket, chat_busy, cx))
                },
            )
    }
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}
