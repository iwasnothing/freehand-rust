use crate::agent::TicketDraftRequest;
use crate::coding::{
    clone_repository_to_local, detect_workspace_language, list_github_repos, normalize_repo_url,
    CodingTicketConfig, GitHubRepoSummary, ProgrammingLanguage, TaskType,
};
use crate::data_transform::{
    ensure_data_toolchain, import_data_source_url, inspect_data_source_schemas, parse_csv_tokens,
    save_workspace_file_safe, CatalogBackend, DataTransformTicketConfig, DbtLayer,
    DbtMaterialization, DbtTarget, DbtTaskKind,
};
use crate::memory::{ExplorerScopeFilter, ExplorerTypeFilter};
use crate::model::{now_ms, BoardSnapshot, BoardStore, Column, NewTicketInput, Ticket};
use crate::research::{
    load_sample_report_template, relativize_to_workspace, DecisionModelMode,
    ResearchTicketConfig,
};
use crate::scrum_master::ScrumMasterHandle;
use crate::skills::{
    default_coding_skill_for_language, default_data_transform_skill, default_research_skill,
    discover_workspace_skills, is_data_transform_preset, is_language_best_practice_preset,
    is_research_preset, load_skills_from_path, InstalledSkill,
};
use crate::ui::config_modal::{render_config_modal, ConfigModalState};
use crate::ui::detail_panel::{
    render_detail_panel, DetailPanelState, DetailTab, TicketMemoryScope, TraceFilter,
};
use crate::ui::memory_explorer::{render_memory_explorer, MemoryExplorerState};
use crate::ui::scrollbar::scroll_by_page;
use crate::ui::ticket_modal::{
    acceptance_placeholder_for, description_placeholder_for, objective_placeholder_for,
    render_create_ticket_modal, skill_search_placeholder_for, validate_workspace_input,
    CreateTicketModalState, SkillCategoryFilter,
};
use gpui::{
    actions, div, prelude::*, px, rgb, rgba, size, App, AsyncApp, Context, FocusHandle, Focusable,
    Half, KeyBinding, MouseButton, Pixels, Point, Render, WeakEntity, Window,
};
use std::path::PathBuf;
use std::time::Duration;
use uuid::Uuid;

actions!(
    kanban_board,
    [CloseOverlay, ScrollOverlayPageUp, ScrollOverlayPageDown]
);

pub fn bind_board_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", CloseOverlay, None),
        KeyBinding::new("pageup", ScrollOverlayPageUp, None),
        KeyBinding::new("pagedown", ScrollOverlayPageDown, None),
    ]);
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

    fn schedule_scrollbar_refresh(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    pub fn open_create_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.config_modal = None;
        self.detail_panel = None;
        self.memory_explorer = None;
        self.create_modal = Some(CreateTicketModalState::new(&self.default_workspace, cx));
        window.focus(&self.focus_handle, cx);
        cx.notify();
        self.schedule_scrollbar_refresh(cx);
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

    pub fn scroll_active_overlay_page(&mut self, direction: f32, cx: &mut Context<Self>) {
        let changed = if let Some(modal) = self.create_modal.as_ref() {
            scroll_by_page(&modal.scroll_handle, direction)
        } else if let Some(panel) = self.detail_panel.as_ref() {
            let handle = match panel.active_tab {
                DetailTab::Overview => &panel.overview_scroll,
                DetailTab::Trace => &panel.trace_scroll,
                DetailTab::Memory => &panel.memory_scroll,
                DetailTab::Chat => &panel.chat_scroll,
            };
            scroll_by_page(handle, direction)
        } else {
            false
        };
        if changed {
            cx.notify();
        }
    }

    pub fn dismiss_load_warnings(&mut self, cx: &mut Context<Self>) {
        self.store.dismiss_load_warnings();
        self.refresh(cx);
    }

    fn sync_coding_language_skill(modal: &mut CreateTicketModalState) {
        let effective = modal.effective_language();
        let target_bp = if modal.task_type == TaskType::Coding {
            effective.and_then(default_coding_skill_for_language)
        } else {
            None
        };
        let target_id = target_bp.as_ref().map(|b| b.id.clone());
        let already_installed = target_id
            .as_deref()
            .is_some_and(|tid| modal.skills.iter().any(|s| s.id == tid));

        // Remove other auto-managed language best-practice presets (keep target if already installed)
        modal.skills.retain(|s| {
            !is_language_best_practice_preset(&s.id)
                || target_id.as_deref() == Some(s.id.as_str())
        });
        if let Some(pid) = modal.preview_skill_id.as_deref() {
            if !modal.skills.iter().any(|s| s.id == pid) {
                modal.preview_skill_id = None;
            }
        }
        if let (Some(lang), Some(bp)) = (effective, target_bp) {
            if already_installed {
                modal.skill_notice = Some(format!(
                    "✓ {} already installed (kept, no duplicate).",
                    bp.name
                ));
            } else {
                modal.skill_notice = Some(format!(
                    "Auto-loaded {} preset for {}.",
                    bp.name,
                    lang.label()
                ));
                modal.skills.insert(0, bp);
            }
        }
    }

    pub fn set_create_task_type(&mut self, task_type: TaskType, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            if modal.task_type == task_type {
                return;
            }
            modal.task_type = task_type;
            modal.skill_category = SkillCategoryFilter::All;
            modal.error = None;
            modal
                .objective
                .update(cx, |i, cx| i.set_placeholder(objective_placeholder_for(task_type), cx));
            modal.description.update(cx, |i, cx| {
                i.set_placeholder(description_placeholder_for(task_type), cx)
            });
            modal.acceptance_criteria.update(cx, |i, cx| {
                i.set_placeholder(acceptance_placeholder_for(task_type), cx)
            });
            modal.skill_search.update(cx, |i, cx| {
                i.set_placeholder(skill_search_placeholder_for(task_type), cx)
            });
            match task_type {
                TaskType::General => {
                    modal.gh_picker_open = false;
                    modal.clone_error = None;
                    modal.skills.retain(|s| {
                        !is_language_best_practice_preset(&s.id)
                            && !is_research_preset(&s.id)
                            && !is_data_transform_preset(&s.id)
                    });
                    modal.skill_notice = None;
                }
                TaskType::Coding => {
                    modal.skills.retain(|s| {
                        !is_research_preset(&s.id) && !is_data_transform_preset(&s.id)
                    });
                    let ws_raw = modal.workspace.read(cx).text();
                    let ws_path = PathBuf::from(ws_raw.trim());
                    if ws_path.is_dir() {
                        modal.detected_language = detect_workspace_language(&ws_path);
                    }
                    Self::sync_coding_language_skill(modal);
                }
                TaskType::Research => {
                    modal.gh_picker_open = false;
                    modal.clone_error = None;
                    modal.skills.retain(|s| {
                        !is_language_best_practice_preset(&s.id)
                            && !is_data_transform_preset(&s.id)
                    });
                    let research_skill = default_research_skill();
                    if !modal.skills.iter().any(|s| s.id == research_skill.id) {
                        modal.skill_notice = Some(format!(
                            "Auto-loaded {} preset for Research tickets.",
                            research_skill.name
                        ));
                        modal.skills.insert(0, research_skill);
                    } else {
                        modal.skill_notice = Some(format!(
                            "✓ {} already installed (kept, no duplicate).",
                            research_skill.name
                        ));
                    }
                }
                TaskType::DataTransform => {
                    modal.gh_picker_open = false;
                    modal.clone_error = None;
                    modal.skills.retain(|s| {
                        !is_language_best_practice_preset(&s.id) && !is_research_preset(&s.id)
                    });
                    let dt_skill = default_data_transform_skill();
                    if !modal.skills.iter().any(|s| s.id == dt_skill.id) {
                        modal.skill_notice = Some(format!(
                            "Auto-loaded {} preset for Data Transform tickets.",
                            dt_skill.name
                        ));
                        modal.skills.insert(0, dt_skill);
                    } else {
                        modal.skill_notice = Some(format!(
                            "✓ {} already installed (kept, no duplicate).",
                            dt_skill.name
                        ));
                    }
                }
            }
            cx.notify();
        }
    }

    pub fn toggle_dbt_auto_install(&mut self, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            modal.dt_auto_install_tools = !modal.dt_auto_install_tools;
            cx.notify();
        }
    }

    pub fn toggle_dbt_pause_for_config_review(&mut self, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            modal.dt_pause_for_config_review = !modal.dt_pause_for_config_review;
            cx.notify();
        }
    }

    pub fn install_data_toolchain_from_modal(&mut self, cx: &mut Context<Self>) {
        let Some(modal) = self.create_modal.as_mut() else {
            return;
        };
        if modal.dt_installing_tools {
            return;
        }
        modal.dt_installing_tools = true;
        modal.dt_install_notice = Some("Installing official dbt v2.0 & DuckDB CLI…".into());
        modal.dt_install_error = None;
        cx.notify();

        let bg = cx.background_executor().clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let res = bg.spawn(async move { ensure_data_toolchain() }).await;
            let _ = this.update(cx, |app, cx| {
                if let Some(modal) = app.create_modal.as_mut() {
                    modal.dt_installing_tools = false;
                    match res {
                        Ok(status) => {
                            let dbt_v = status.dbt_version.clone().unwrap_or_else(|| "dbt ready".into());
                            let duck_v = status.duckdb_version.clone().unwrap_or_else(|| "duckdb ready".into());
                            modal.dt_toolchain = status;
                            modal.dt_install_notice = Some(format!("✓ Ready: {dbt_v} | {duck_v}"));
                            modal.dt_install_error = None;
                        }
                        Err(err) => {
                            modal.dt_toolchain = crate::data_transform::detect_data_toolchain();
                            modal.dt_install_notice = None;
                            modal.dt_install_error = Some(err);
                        }
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn set_data_source_path(&mut self, selected: PathBuf, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            let ws_raw = modal.workspace.read(cx).text();
            let ws_path = PathBuf::from(ws_raw.trim());
            let rel = relativize_to_workspace(&ws_path, &selected);
            modal.dt_data_source.update(cx, |i, cx| i.set_text(rel, cx));
            modal.dt_schema_error = None;
            modal.error = None;
            cx.notify();
        }
    }

    pub fn import_data_source_url(&mut self, cx: &mut Context<Self>) {
        let Some(modal) = self.create_modal.as_mut() else {
            return;
        };
        if modal.dt_importing_url {
            return;
        }
        let url = modal.dt_data_url.read(cx).text().trim().to_string();
        if url.is_empty() {
            modal.dt_url_error = Some("Enter a dataset URL (http:// or https://) first.".into());
            cx.notify();
            return;
        }
        let ws_dir = PathBuf::from(modal.workspace.read(cx).text().trim());
        let target_folder = modal.dt_data_source.read(cx).text().trim().to_string();
        modal.dt_importing_url = true;
        modal.dt_url_notice = None;
        modal.dt_url_error = None;
        cx.notify();

        let bg = cx.background_executor().clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let res = bg
                .spawn(async move { import_data_source_url(&ws_dir, &target_folder, &url) })
                .await;
            let _ = this.update(cx, |app, cx| {
                if let Some(modal) = app.create_modal.as_mut() {
                    modal.dt_importing_url = false;
                    match res {
                        Ok(imported) => {
                            modal.dt_data_url.update(cx, |i, cx| i.set_text(String::new(), cx));
                            modal.dt_url_notice = Some(format!(
                                "✓ Downloaded `{}` ({} bytes)",
                                imported.saved_rel_path, imported.bytes_written
                            ));
                            modal.dt_url_error = None;
                        }
                        Err(err) => {
                            modal.dt_url_notice = None;
                            modal.dt_url_error = Some(err);
                        }
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn inspect_data_source_schema(&mut self, cx: &mut Context<Self>) {
        let Some(modal) = self.create_modal.as_mut() else {
            return;
        };
        if modal.dt_inspecting_schema {
            return;
        }
        let ws_dir = PathBuf::from(modal.workspace.read(cx).text().trim());
        let raw_source = modal.dt_data_source.read(cx).text();
        modal.dt_inspecting_schema = true;
        modal.dt_schema_error = None;
        cx.notify();

        let bg = cx.background_executor().clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let res = bg
                .spawn(async move { inspect_data_source_schemas(&ws_dir, &raw_source) })
                .await;
            let _ = this.update(cx, |app, cx| {
                if let Some(modal) = app.create_modal.as_mut() {
                    modal.dt_inspecting_schema = false;
                    match res {
                        Ok(schemas) => {
                            modal.dt_cached_schemas = schemas;
                            modal.dt_schema_preview_open = true;
                            modal.dt_schema_error = None;
                        }
                        Err(err) => {
                            modal.dt_schema_error = Some(err);
                        }
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn toggle_schema_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            modal.dt_schema_preview_open = !modal.dt_schema_preview_open;
            cx.notify();
        }
    }

    pub fn set_dbt_catalog_backend(&mut self, backend: CatalogBackend, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            modal.dt_catalog_backend = backend;
            cx.notify();
        }
    }

    pub fn set_dbt_task_kind(&mut self, kind: DbtTaskKind, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            modal.dt_task_kind = kind;
            cx.notify();
        }
    }

    pub fn set_dbt_layer(&mut self, layer: DbtLayer, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            modal.dt_layer = layer;
            cx.notify();
        }
    }

    pub fn set_dbt_materialization(&mut self, mat: DbtMaterialization, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            modal.dt_materialization = mat;
            cx.notify();
        }
    }

    pub fn set_dbt_target(&mut self, target: DbtTarget, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            modal.dt_target = target;
            cx.notify();
        }
    }

    pub fn toggle_dbt_required_test(&mut self, test_name: String, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            if let Some(pos) = modal.dt_required_tests.iter().position(|t| t == &test_name) {
                modal.dt_required_tests.remove(pos);
            } else {
                modal.dt_required_tests.push(test_name);
            }
            cx.notify();
        }
    }

    pub fn set_research_source_folder(
        &mut self,
        workspace_root: &std::path::Path,
        selected: PathBuf,
        cx: &mut Context<Self>,
    ) {
        if let Some(modal) = self.create_modal.as_mut() {
            let rel = relativize_to_workspace(workspace_root, &selected);
            modal
                .source_docs_subfolder
                .update(cx, |i, cx| i.set_text(rel, cx));
            modal.error = None;
            cx.notify();
        }
    }

    pub fn set_research_output_folder(
        &mut self,
        workspace_root: &std::path::Path,
        selected: PathBuf,
        cx: &mut Context<Self>,
    ) {
        if let Some(modal) = self.create_modal.as_mut() {
            let rel = relativize_to_workspace(workspace_root, &selected);
            modal
                .output_folder
                .update(cx, |i, cx| i.set_text(rel, cx));
            modal.error = None;
            cx.notify();
        }
    }

    pub fn upload_sample_report_template(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            match load_sample_report_template(&path) {
                Ok(tmpl) => {
                    modal.template_error = None;
                    modal.match_sample_format = true;
                    modal.sample_template = Some(tmpl);
                }
                Err(err) => {
                    modal.template_error = Some(err);
                }
            }
            cx.notify();
        }
    }

    pub fn clear_sample_report_template(&mut self, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            modal.sample_template = None;
            modal.match_sample_format = false;
            modal.sample_template_preview_open = false;
            modal.template_error = None;
            cx.notify();
        }
    }

    pub fn toggle_match_sample_format(&mut self, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            modal.match_sample_format = !modal.match_sample_format;
            cx.notify();
        }
    }

    pub fn toggle_sample_template_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            modal.sample_template_preview_open = !modal.sample_template_preview_open;
            cx.notify();
        }
    }

    pub fn import_research_source_url(&mut self, cx: &mut Context<Self>) {
        let Some(modal) = self.create_modal.as_mut() else {
            return;
        };
        if modal.importing_url {
            return;
        }
        let url = modal.source_url_input.read(cx).text().trim().to_string();
        if url.is_empty() {
            modal.url_import_error = Some("Enter an http:// or https:// URL first.".into());
            cx.notify();
            return;
        }
        let ws_raw = modal.workspace.read(cx).text();
        let ws_path = PathBuf::from(ws_raw.trim());
        if let Err(err) = validate_workspace_input(&ws_raw, false) {
            modal.url_import_error = Some(err);
            cx.notify();
            return;
        }
        let source_sub = modal.source_docs_subfolder.read(cx).text().trim().to_string();
        if source_sub.is_empty() {
            modal.url_import_error = Some("Enter a Source Docs Subfolder first.".into());
            cx.notify();
            return;
        }

        modal.importing_url = true;
        modal.url_import_error = None;
        modal.url_import_notice = None;
        cx.notify();

        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    crate::research::import_source_url_to_folder(&ws_path, &source_sub, &url)
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                if let Some(modal) = app.create_modal.as_mut() {
                    modal.importing_url = false;
                    match res {
                        Ok(imported) => {
                            let kb = (imported.bytes as f64 / 1024.0).max(0.1);
                            let mut note = format!(
                                "✓ Downloaded {} ({:.1} KB) into {}",
                                imported.file_name, kb, imported.rel_path
                            );
                            if let Some(hint) = imported.shallow_html_hint {
                                note.push_str(&format!(" — ⚠ {hint}"));
                            }
                            modal.url_import_notice = Some(note);
                            modal.url_import_error = None;
                            modal.source_url_input.update(cx, |i, cx| i.clear(cx));
                        }
                        Err(err) => {
                            modal.url_import_error = Some(err);
                        }
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn set_create_coding_language(
        &mut self,
        lang: ProgrammingLanguage,
        cx: &mut Context<Self>,
    ) {
        if let Some(modal) = self.create_modal.as_mut() {
            modal.language = lang;
            if lang == ProgrammingLanguage::Auto {
                let ws_raw = modal.workspace.read(cx).text();
                let ws_path = PathBuf::from(ws_raw.trim());
                if ws_path.is_dir() {
                    modal.detected_language = detect_workspace_language(&ws_path);
                }
            }
            Self::sync_coding_language_skill(modal);
            cx.notify();
        }
    }

    pub fn toggle_create_run_all_tests(&mut self, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            modal.run_all_tests = !modal.run_all_tests;
            cx.notify();
        }
    }

    pub fn toggle_github_repo_picker(&mut self, cx: &mut Context<Self>) {
        let Some(modal) = self.create_modal.as_mut() else {
            return;
        };
        modal.gh_picker_open = !modal.gh_picker_open;
        if modal.gh_picker_open && modal.gh_repos.is_empty() && !modal.gh_loading {
            modal.gh_loading = true;
            modal.gh_error = None;
            cx.notify();
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let res = cx
                    .background_executor()
                    .spawn(async move { list_github_repos(20) })
                    .await;
                let _ = this.update(cx, |app, cx| {
                    let Some(modal) = app.create_modal.as_mut() else {
                        return;
                    };
                    modal.gh_loading = false;
                    match res {
                        Ok(repos) => {
                            modal.gh_repos = repos;
                            modal.gh_error = None;
                        }
                        Err(err) => {
                            modal.gh_error = Some(err);
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        } else {
            cx.notify();
        }
    }

    pub fn select_github_repo(&mut self, repo: GitHubRepoSummary, cx: &mut Context<Self>) {
        let Some(modal) = self.create_modal.as_mut() else {
            return;
        };
        let url = repo.url.clone();
        modal
            .repo_url
            .update(cx, |input, cx| input.set_text(url, cx));
        modal.gh_picker_open = false;
        modal.repo_cloned = false;
        modal.clone_error = None;
        modal.clone_notice = Some(format!(
            "Selected {} — click Clone Now to clone locally, or create the ticket to auto-clone on start.",
            repo.name_with_owner
        ));
        if let Some(lang_str) = repo.primary_language.as_deref() {
            if let Some(parsed) = ProgrammingLanguage::from_github_language(lang_str) {
                modal.language = parsed;
                Self::sync_coding_language_skill(modal);
            }
        }
        cx.notify();
    }

    pub fn clone_create_github_repo(&mut self, cx: &mut Context<Self>) {
        let Some(modal) = self.create_modal.as_mut() else {
            return;
        };
        if modal.cloning {
            return;
        }
        let repo_url = modal.repo_url.read(cx).text();
        let repo_trimmed = repo_url.trim().to_string();
        if let Err(err) = normalize_repo_url(&repo_trimmed) {
            modal.clone_error = Some(err);
            modal.clone_notice = None;
            cx.notify();
            return;
        }
        let branch_raw = modal.repo_branch.read(cx).text();
        let branch = if branch_raw.trim().is_empty() {
            None
        } else {
            Some(branch_raw.trim().to_string())
        };
        let ws_raw = modal.workspace.read(cx).text();
        let base_ws = PathBuf::from(ws_raw.trim());
        if base_ws.as_os_str().is_empty() {
            modal.clone_error = Some("Enter a base Local Workspace Folder first.".into());
            cx.notify();
            return;
        }

        modal.cloning = true;
        modal.clone_error = None;
        modal.clone_notice = Some(format!("Cloning {repo_trimmed}…"));
        modal.clone_seq = modal.clone_seq.wrapping_add(1);
        let seq = modal.clone_seq;
        cx.notify();

        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let outcome = cx
                .background_executor()
                .spawn(async move {
                    clone_repository_to_local(&repo_trimmed, branch.as_deref(), &base_ws)
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                let Some(modal) = app.create_modal.as_mut() else {
                    return;
                };
                if modal.clone_seq != seq {
                    return;
                }
                modal.cloning = false;
                match outcome {
                    Ok(res) => {
                        let local_str = res.local_path.to_string_lossy().to_string();
                        modal
                            .workspace
                            .update(cx, |input, cx| input.set_text(local_str, cx));
                        modal.repo_cloned = true;
                        modal.clone_error = None;
                        modal.available_workspace_skills =
                            discover_workspace_skills(&res.local_path);
                        modal.detected_language = res.detected_language;
                        if modal.language == ProgrammingLanguage::Auto {
                            Self::sync_coding_language_skill(modal);
                        }
                        let lang_suffix = res
                            .detected_language
                            .map(|l| format!(" • Detected: {}", l.label()))
                            .unwrap_or_default();
                        modal.clone_notice = Some(format!("✓ {}{}", res.summary, lang_suffix));
                    }
                    Err(err) => {
                        modal.clone_notice = None;
                        modal.clone_error = Some(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn set_create_workspace(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if let Some(modal) = self.create_modal.as_mut() {
            let s = path.to_string_lossy().to_string();
            modal
                .workspace
                .update(cx, |input, cx| input.set_text(s, cx));
            modal.available_workspace_skills = discover_workspace_skills(&path);
            modal.detected_language = detect_workspace_language(&path);
            if modal.task_type == TaskType::Coding && modal.language == ProgrammingLanguage::Auto {
                Self::sync_coding_language_skill(modal);
            }
        }
        cx.notify();
    }

    pub fn toggle_skill_library(&mut self, cx: &mut Context<Self>) {
        let mut opened = false;
        if let Some(modal) = self.create_modal.as_mut() {
            modal.library_open = !modal.library_open;
            if modal.library_open {
                opened = true;
                let ws_raw = modal.workspace.read(cx).text();
                let ws_path = PathBuf::from(ws_raw.trim());
                if ws_path.is_dir() {
                    modal.available_workspace_skills = discover_workspace_skills(&ws_path);
                }
                modal.scroll_handle.scroll_to_bottom();
            }
            cx.notify();
        }
        if opened {
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                for delay_ms in [16u64, 48u64] {
                    cx.background_executor()
                        .timer(Duration::from_millis(delay_ms))
                        .await;
                    let _ = this.update(cx, |app, cx| {
                        if let Some(modal) = app.create_modal.as_mut() {
                            modal.scroll_handle.scroll_to_bottom();
                        }
                        cx.notify();
                    });
                }
            })
            .detach();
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

    fn build_coding_config_from_modal(
        modal: &CreateTicketModalState,
        cx: &Context<Self>,
    ) -> Result<Option<CodingTicketConfig>, String> {
        if modal.task_type != TaskType::Coding {
            return Ok(None);
        }
        let repo_raw = modal.repo_url.read(cx).text();
        let repo_url = if repo_raw.trim().is_empty() {
            None
        } else {
            normalize_repo_url(repo_raw.trim())?;
            Some(repo_raw.trim().to_string())
        };
        let branch_raw = modal.repo_branch.read(cx).text();
        let branch = if branch_raw.trim().is_empty() {
            None
        } else {
            Some(branch_raw.trim().to_string())
        };
        let test_raw = modal.test_command.read(cx).text();
        let test_command = if test_raw.trim().is_empty() {
            None
        } else {
            Some(test_raw.trim().to_string())
        };
        Ok(Some(CodingTicketConfig {
            repo_url,
            branch,
            language: modal.language,
            detected_language: modal.detected_language,
            run_all_tests: modal.run_all_tests,
            test_command,
            repo_cloned: modal.repo_cloned,
        }))
    }

    fn build_research_config_from_modal(
        modal: &CreateTicketModalState,
        workspace_dir: &std::path::Path,
        cx: &Context<Self>,
    ) -> Result<Option<ResearchTicketConfig>, String> {
        if modal.task_type != TaskType::Research {
            return Ok(None);
        }
        let source_raw = modal.source_docs_subfolder.read(cx).text();
        let output_raw = modal.output_folder.read(cx).text();
        let file_raw = modal.output_filename.read(cx).text();

        let source_docs_subfolder = source_raw.trim().to_string();
        let output_folder = output_raw.trim().to_string();
        if source_docs_subfolder.is_empty() {
            return Err("Source docs subfolder is required for Research tickets.".into());
        }
        if output_folder.is_empty() {
            return Err("Output report folder is required for Research tickets.".into());
        }
        let summary = crate::research::scan_source_docs_summary(
            workspace_dir,
            &source_docs_subfolder,
            Some(&output_folder),
        );
        if !summary.exists {
            let resolved =
                crate::research::resolve_workspace_subdir(workspace_dir, &source_docs_subfolder);
            return Err(format!(
                "Source docs subfolder does not exist: {}",
                resolved.display()
            ));
        }
        if summary.total_supported() == 0 {
            return Err(
                "Source docs subfolder contains no supported documents (.md, .txt, .pdf, .docx, .csv, .html)."
                    .into(),
            );
        }
        let output_filename = if file_raw.trim().is_empty() {
            None
        } else {
            let mut s = file_raw.trim().to_string();
            if !s.to_lowercase().ends_with(".md") {
                s.push_str(".md");
            }
            Some(s)
        };
        Ok(Some(ResearchTicketConfig {
            source_docs_subfolder,
            output_folder,
            output_filename,
            sample_template: modal.sample_template.clone(),
            match_sample_format: modal.sample_template.is_some() && modal.match_sample_format,
            min_quality_score: crate::research::DEFAULT_MIN_QUALITY_SCORE,
        }))
    }

    fn build_data_transform_config_from_modal(
        modal: &CreateTicketModalState,
        cx: &Context<Self>,
    ) -> Result<Option<DataTransformTicketConfig>, String> {
        if modal.task_type != TaskType::DataTransform {
            return Ok(None);
        }
        let data_source = modal.dt_data_source.read(cx).text().trim().to_string();
        if data_source.is_empty() {
            return Err("Data source folder, file path, or remote URI is required.".into());
        }
        let dbt_project_dir = modal.dt_dbt_project_dir.read(cx).text().trim().to_string();
        if dbt_project_dir.is_empty() {
            return Err("dbt project folder is required.".into());
        }
        let project_name = {
            let v = modal.dt_project_name.read(cx).text().trim().to_string();
            if v.is_empty() {
                "analytics_lake".to_string()
            } else {
                v
            }
        };
        let profile_name = {
            let v = modal.dt_profile_name.read(cx).text().trim().to_string();
            if v.is_empty() {
                format!("{project_name}_duckdb")
            } else {
                v
            }
        };
        let catalog_name = {
            let v = modal.dt_catalog_name.read(cx).text().trim().to_string();
            if v.is_empty() {
                crate::data_transform::DEFAULT_CATALOG_NAME.to_string()
            } else {
                v
            }
        };
        let output_lake_dir = {
            let v = modal.dt_output_lake_dir.read(cx).text().trim().to_string();
            if v.is_empty() {
                crate::data_transform::DEFAULT_OUTPUT_LAKE_DIR.to_string()
            } else {
                v
            }
        };
        let catalog_metadata_or_uri = {
            let v = modal
                .dt_catalog_metadata_or_uri
                .read(cx)
                .text()
                .trim()
                .to_string();
            if v.is_empty() {
                crate::data_transform::DEFAULT_CATALOG_METADATA_PATH.to_string()
            } else {
                v
            }
        };
        Ok(Some(DataTransformTicketConfig {
            data_source,
            project_name,
            profile_name,
            dbt_project_dir,
            catalog_backend: modal.dt_catalog_backend,
            catalog_name,
            output_lake_dir,
            catalog_metadata_or_uri,
            task_kind: modal.dt_task_kind,
            target_models: parse_csv_tokens(&modal.dt_target_models.read(cx).text()),
            layer: modal.dt_layer,
            materialization: modal.dt_materialization,
            primary_keys: parse_csv_tokens(&modal.dt_primary_keys.read(cx).text()),
            dbt_target: modal.dt_target,
            required_tests: modal.dt_required_tests.clone(),
            extra_constraints: modal.dt_extra_constraints.read(cx).text().trim().to_string(),
            auto_install_tools: modal.dt_auto_install_tools,
            pause_for_config_review: modal.dt_pause_for_config_review,
            human_edited_files: Vec::new(),
            agent_file_snapshots: std::collections::BTreeMap::new(),
            cached_schemas: modal.dt_cached_schemas.clone(),
        }))
    }

    pub fn submit_create_ticket(&mut self, cx: &mut Context<Self>) {
        let Some(modal) = self.create_modal.as_ref() else {
            return;
        };
        if modal.cloning {
            if let Some(m) = self.create_modal.as_mut() {
                m.error = Some("Wait for repository clone to finish before creating ticket.".into());
            }
            cx.notify();
            return;
        }
        let task_type = modal.task_type;
        let coding = match Self::build_coding_config_from_modal(modal, cx) {
            Ok(c) => c,
            Err(err) => {
                if let Some(m) = self.create_modal.as_mut() {
                    m.error = Some(err);
                }
                cx.notify();
                return;
            }
        };
        let objective = modal.objective.read(cx).text();
        let description = modal.description.read(cx).text();
        let acceptance_criteria = modal.acceptance_criteria.read(cx).text();
        let ws_raw = modal.workspace.read(cx).text();
        let workspace_dir = PathBuf::from(ws_raw.trim());
        let skills = modal.skills.clone();

        let will_auto_clone = coding
            .as_ref()
            .is_some_and(|c| c.repo_url.is_some() && !c.repo_cloned);

        if let Err(err) = validate_workspace_input(&ws_raw, will_auto_clone) {
            if let Some(m) = self.create_modal.as_mut() {
                m.error = Some(err);
                m.scroll_handle.scroll_to_bottom();
            }
            cx.notify();
            return;
        }

        let research = match Self::build_research_config_from_modal(modal, &workspace_dir, cx) {
            Ok(r) => r,
            Err(err) => {
                if let Some(m) = self.create_modal.as_mut() {
                    m.error = Some(err);
                    m.scroll_handle.scroll_to_bottom();
                }
                cx.notify();
                return;
            }
        };

        let data_transform = match Self::build_data_transform_config_from_modal(modal, cx) {
            Ok(dt) => dt,
            Err(err) => {
                if let Some(m) = self.create_modal.as_mut() {
                    m.error = Some(err);
                    m.scroll_handle.scroll_to_bottom();
                }
                cx.notify();
                return;
            }
        };

        let create_res = if let Some(dt_cfg) = data_transform {
            self.store.create_ticket_with_data_transform(
                NewTicketInput {
                    objective,
                    description,
                    acceptance_criteria,
                    workspace_dir,
                },
                dt_cfg,
                skills,
            )
        } else {
            self.store.create_ticket_full(
                NewTicketInput {
                    objective,
                    description,
                    acceptance_criteria,
                    workspace_dir,
                },
                task_type,
                coding,
                research,
                skills,
            )
        };

        match create_res {
            Ok(_) => {
                self.create_modal = None;
                self.scrum.wake();
                self.refresh(cx);
            }
            Err(err) => {
                if let Some(m) = self.create_modal.as_mut() {
                    m.error = Some(err.to_string());
                    m.scroll_handle.scroll_to_bottom();
                }
                cx.notify();
            }
        }
    }

    pub fn generate_ticket_fields_with_ai(&mut self, cx: &mut Context<Self>) {
        let Some(modal) = self.create_modal.as_ref() else {
            return;
        };
        if modal.generating {
            return;
        }
        let objective = modal.objective.read(cx).text();
        if objective.trim().is_empty() {
            if let Some(m) = self.create_modal.as_mut() {
                m.error = Some("Enter an Objective first to generate with AI.".into());
            }
            cx.notify();
            return;
        }
        let existing_description = modal.description.read(cx).text();
        let existing_acceptance_criteria = modal.acceptance_criteria.read(cx).text();
        let ws_raw = modal.workspace.read(cx).text();
        let workspace_dir = PathBuf::from(ws_raw.trim());
        let skills = modal.skills.clone();
        let task_type = modal.task_type;
        let coding = Self::build_coding_config_from_modal(modal, cx).ok().flatten();
        let data_transform = Self::build_data_transform_config_from_modal(modal, cx)
            .ok()
            .flatten();
        let research = if task_type == TaskType::Research {
            let src = modal.source_docs_subfolder.read(cx).text();
            let out = modal.output_folder.read(cx).text();
            let fname = modal.output_filename.read(cx).text();
            Some(ResearchTicketConfig {
                source_docs_subfolder: src.trim().to_string(),
                output_folder: out.trim().to_string(),
                output_filename: if fname.trim().is_empty() {
                    None
                } else {
                    Some(fname.trim().to_string())
                },
                sample_template: modal.sample_template.clone(),
                match_sample_format: modal.sample_template.is_some() && modal.match_sample_format,
                min_quality_score: crate::research::DEFAULT_MIN_QUALITY_SCORE,
            })
        } else {
            None
        };

        let seq = {
            let m = self.create_modal.as_mut().unwrap();
            m.generating = true;
            m.error = None;
            m.generation_seq = m.generation_seq.wrapping_add(1);
            m.generation_seq
        };
        cx.notify();

        let rx = self.scrum.generate_ticket_draft(TicketDraftRequest {
            objective,
            workspace_dir,
            existing_description,
            existing_acceptance_criteria,
            skills,
            task_type,
            coding,
            research,
            data_transform,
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
                        modal.ai_draft_applied = true;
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
        let gemini_key_saved = self.store.has_saved_gemini_api_key();
        let env_name = cfg
            .gemini_api_key_env
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("GEMINI_API_KEY");
        let gemini_env_present = std::env::var(env_name)
            .ok()
            .is_some_and(|v| !v.trim().is_empty());
        self.config_modal = Some(ConfigModalState::from_config(
            &cfg,
            gemini_key_saved,
            gemini_env_present,
            cx,
        ));
        window.focus(&self.focus_handle, cx);
        cx.notify();
        self.schedule_scrollbar_refresh(cx);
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

    pub fn set_config_decision_mode(
        &mut self,
        mode: DecisionModelMode,
        cx: &mut Context<Self>,
    ) {
        if let Some(modal) = self.config_modal.as_mut() {
            modal.decision_model_mode = mode;
        }
        cx.notify();
    }

    pub fn clear_gemini_api_key(&mut self, cx: &mut Context<Self>) {
        match self.store.save_gemini_api_key("") {
            Ok(()) => {
                if let Some(modal) = self.config_modal.as_mut() {
                    modal.gemini_key_saved = false;
                    modal.gemini_api_key_input.update(cx, |i, cx| i.clear(cx));
                }
            }
            Err(err) => {
                if let Some(modal) = self.config_modal.as_mut() {
                    modal.error = Some(format!("Failed to clear Gemini key: {err}"));
                }
            }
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

        cfg.decision_model_mode = modal.decision_model_mode;
        let gemini_model_raw = modal.gemini_decision_model.read(cx).text();
        cfg.gemini_decision_model = if gemini_model_raw.trim().is_empty() {
            crate::research::DEFAULT_GEMINI_DECISION_MODEL.to_string()
        } else {
            gemini_model_raw.trim().to_string()
        };
        let gemini_key_raw = modal.gemini_api_key_input.read(cx).text();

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

        if !gemini_key_raw.trim().is_empty() {
            if let Err(err) = self.store.save_gemini_api_key(gemini_key_raw.trim()) {
                modal.error = Some(format!("Failed to save Gemini API key: {err}"));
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
        self.schedule_scrollbar_refresh(cx);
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
        self.schedule_scrollbar_refresh(cx);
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

    pub fn toggle_scorecard_notes(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = self.detail_panel.as_mut() {
            panel.scorecard_notes_expanded = !panel.scorecard_notes_expanded;
            cx.notify();
        }
    }

    pub fn toggle_detail_file_preview(
        &mut self,
        workspace_dir: PathBuf,
        rel_path: String,
        cx: &mut Context<Self>,
    ) {
        if let Some(panel) = self.detail_panel.as_mut() {
            if panel.preview_file_rel_path.as_deref() == Some(rel_path.as_str()) {
                panel.preview_file_rel_path = None;
                panel.preview_file_content = None;
                cx.notify();
                return;
            }
            let loaded = crate::research::load_workspace_file_preview(&workspace_dir, &rel_path);
            panel.preview_file_rel_path = Some(rel_path);
            panel.preview_file_content = Some(loaded);
            panel.preview_scroll = gpui::ScrollHandle::new();
            cx.notify();
        }
        self.schedule_scrollbar_refresh(cx);
    }

    pub fn close_detail_file_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = self.detail_panel.as_mut() {
            panel.preview_file_rel_path = None;
            panel.preview_file_content = None;
            panel.editing_file_rel_path = None;
            panel.file_editor_original.clear();
            panel.file_editor_notice = None;
            panel.file_editor_error = None;
            cx.notify();
        }
    }

    pub fn open_detail_file_editor(
        &mut self,
        workspace_dir: PathBuf,
        rel_path: String,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = self.detail_panel.as_mut() else {
            return;
        };
        if panel.editing_file_rel_path.as_deref() == Some(rel_path.as_str()) {
            panel.editing_file_rel_path = None;
            panel.file_editor_notice = None;
            panel.file_editor_error = None;
            cx.notify();
            return;
        }
        let full = workspace_dir.join(&rel_path);
        match std::fs::read_to_string(&full) {
            Ok(content) => {
                panel.editing_file_rel_path = Some(rel_path);
                panel.file_editor_original = content.clone();
                panel.file_editor_input.update(cx, |i, cx| i.set_text(content, cx));
                panel.file_editor_notice = None;
                panel.file_editor_error = None;
                cx.notify();
            }
            Err(err) => {
                panel.file_editor_error = Some(format!("Failed to read `{rel_path}`: {err}"));
                cx.notify();
            }
        }
    }

    pub fn save_detail_file_edits(&mut self, ticket_id: String, cx: &mut Context<Self>) -> bool {
        let Some(ticket) = self.store.get_ticket(&ticket_id) else {
            return false;
        };
        let dt_cfg = ticket.data_transform.clone().unwrap_or_default();
        let Some(panel) = self.detail_panel.as_mut() else {
            return false;
        };
        let Some(rel_path) = panel.editing_file_rel_path.clone() else {
            return true;
        };
        let content = panel.file_editor_input.read(cx).text();
        match save_workspace_file_safe(&ticket.workspace_dir, &dt_cfg, &rel_path, &content) {
            Ok(()) => {
                panel.file_editor_original = content;
                panel.file_editor_notice =
                    Some(format!("✓ Saved & 🔒 locked `{rel_path}` against silent agent overwrite."));
                panel.file_editor_error = None;
                let _ = self.store.record_human_edited_dbt_file(&ticket_id, &rel_path);
                self.refresh(cx);
                true
            }
            Err(err) => {
                panel.file_editor_notice = None;
                panel.file_editor_error = Some(err);
                cx.notify();
                false
            }
        }
    }

    pub fn toggle_detail_file_diff(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = self.detail_panel.as_mut() {
            panel.file_editor_show_diff = !panel.file_editor_show_diff;
            cx.notify();
        }
    }

    pub fn toggle_human_file_lock(
        &mut self,
        ticket_id: String,
        rel_path: String,
        cx: &mut Context<Self>,
    ) {
        if let Ok(now_locked) = self.store.toggle_human_edited_file_lock(&ticket_id, &rel_path) {
            if let Some(panel) = self.detail_panel.as_mut() {
                panel.file_editor_notice = Some(if now_locked {
                    format!("🔒 Locked `{rel_path}` — agent reruns will not overwrite it.")
                } else {
                    format!("🔓 Unlocked `{rel_path}` — agent reruns may modify it.")
                });
            }
            self.refresh(cx);
        }
    }

    pub fn revert_detail_file_edits(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = self.detail_panel.as_mut() {
            let orig = panel.file_editor_original.clone();
            panel.file_editor_input.update(cx, |i, cx| i.set_text(orig, cx));
            panel.file_editor_notice = Some("Reverted unsaved edits.".into());
            panel.file_editor_error = None;
            cx.notify();
        }
    }

    pub fn save_and_rerun_dbt_build(
        &mut self,
        ticket_id: String,
        promote_to_done_on_pass: bool,
        cx: &mut Context<Self>,
    ) {
        if !self.save_detail_file_edits(ticket_id.clone(), cx) {
            return;
        }
        if let Some(panel) = self.detail_panel.as_mut() {
            if panel.dbt_rerun_busy {
                return;
            }
            panel.dbt_rerun_busy = true;
            panel.file_editor_notice = Some(if promote_to_done_on_pass {
                "Running approved `dbt build --target prod`…".into()
            } else {
                "Running `dbt parse` → `dbt compile` → `dbt build`…".into()
            });
            panel.file_editor_error = None;
        }
        cx.notify();

        let rx = self
            .scrum
            .rerun_dbt_build(&ticket_id, promote_to_done_on_pass);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let outcome = match rx.await {
                Ok(res) => res,
                Err(_) => Err("dbt rerun was cancelled.".to_string()),
            };
            let _ = this.update(cx, |app, cx| {
                if let Some(panel) = app.detail_panel.as_mut() {
                    panel.dbt_rerun_busy = false;
                    match outcome {
                        Ok(metrics) => {
                            panel.file_editor_notice = Some(format!(
                                "✓ dbt build --target {} passed ({} models, {} tests passed).",
                                metrics.target_executed,
                                metrics.models_built,
                                metrics.tests_passed
                            ));
                            panel.file_editor_error = None;
                        }
                        Err(err) => {
                            panel.file_editor_notice = None;
                            panel.file_editor_error = Some(err);
                        }
                    }
                }
                app.refresh(cx);
            });
        })
        .detach();
    }

    pub fn save_and_rerun_agent_with_edits(&mut self, ticket_id: String, cx: &mut Context<Self>) {
        if !self.save_detail_file_edits(ticket_id.clone(), cx) {
            return;
        }
        let edited_rel = self
            .detail_panel
            .as_ref()
            .and_then(|p| p.editing_file_rel_path.clone())
            .unwrap_or_else(|| "dbt config/YAML/SQL files".to_string());
        let note = format!(
            "Human revised `{edited_rel}` in-app. Please preserve these manual edits, update dependent dbt YAML/SQL if needed, and re-verify with `dbt parse`, `dbt compile`, and `dbt build --target dev`."
        );
        let _ = self.store.add_comment(&ticket_id, "Human", note);
        self.move_ticket_and_sync(&ticket_id, Column::ToDo, cx);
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

        let max_iters = self.snapshot.config.max_iterations.max(1);
        let live_stage_strip = if ticket.active_stage.is_some() || ticket.last_heartbeat_ms.is_some() {
            let stage_text = ticket
                .active_stage
                .map(|s| s.short_label())
                .unwrap_or("Working");
            let iter_prefix = if ticket.current_iteration > 0 {
                format!("Iter {}/{max_iters} • ", ticket.current_iteration)
            } else {
                String::new()
            };
            let detail_suffix = ticket
                .active_stage_detail
                .as_deref()
                .filter(|d| !d.is_empty())
                .map(|d| format!(" ({d})"))
                .unwrap_or_default();
            let elapsed_ms = ticket
                .active_run_started_ms
                .map(|start| {
                    ticket
                        .total_duration_ms
                        .saturating_add(now_ms().saturating_sub(start))
                })
                .or_else(|| {
                    ticket
                        .last_heartbeat_ms
                        .map(|hb| now_ms().saturating_sub(hb))
                })
                .unwrap_or(0);
            let elapsed_s = elapsed_ms / 1_000;
            let time_str = if elapsed_s >= 60 {
                format!("{}m {:02}s", elapsed_s / 60, elapsed_s % 60)
            } else {
                format!("{elapsed_s}s")
            };
            Some(format!(
                "● {iter_prefix}{stage_text}{detail_suffix} • {time_str}"
            ))
        } else {
            None
        };
        let coding_badge = ticket.coding_config().map(|c| match c.effective_language() {
            Some(lang) => format!("💻 {}", lang.short_label()),
            None => "💻 Coding".to_string(),
        });
        let repo_slug = ticket
            .coding_config()
            .and_then(|c| c.repo_display_label())
            .map(|s| truncate_label(&s, 28));
        let research_badge = if ticket.is_research() {
            Some("🔬 Research".to_string())
        } else {
            None
        };
        let research_path_label = ticket.research_config().map(|r| {
            format!(
                "📚 {} → {}",
                truncate_label(&r.source_docs_subfolder, 16),
                truncate_label(&r.output_folder, 16)
            )
        });
        let dt_badge = ticket.data_transform_config().map(|dt| {
            format!("🔄 Data • {}", dt.dbt_target.label())
        });
        let dt_gate_badge = ticket.requires_prod_approval();
        let dt_path_label = ticket.data_transform_config().map(|dt| {
            format!(
                "🗄 {} → {}",
                truncate_label(&dt.data_source, 16),
                truncate_label(&dt.catalog_name, 14)
            )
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
            // Top row: ID + Task Type badge
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(accent)
                                    .child(ticket.id.clone()),
                            )
                            .when_some(coding_badge, |row, badge| {
                                row.child(
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(rgba(0x10b98122))
                                        .border_1()
                                        .border_color(rgba(0x10b98155))
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(rgb(0x6ee7b7))
                                        .child(badge),
                                )
                            })
                            .when_some(research_badge, |row, badge| {
                                row.child(
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(rgba(0xa855f722))
                                        .border_1()
                                        .border_color(rgba(0xa855f755))
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(rgb(0xd8b4fe))
                                        .child(badge),
                                )
                            })
                            .when_some(dt_badge, |row, badge| {
                                row.child(
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(rgba(0xf59e0b22))
                                        .border_1()
                                        .border_color(rgba(0xf59e0b55))
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(rgb(0xfcd34d))
                                        .child(badge),
                                )
                            })
                            .when(dt_gate_badge, |row| {
                                row.child(
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(rgba(0xf59e0b33))
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(0xfde68a))
                                        .child("🛡 Gate"),
                                )
                            }),
                    ),
            )
            // Dedicated full-width unclipped live execution stage strip
            .when_some(live_stage_strip, |this, strip| {
                this.child(
                    div()
                        .w_full()
                        .px_2()
                        .py_0p5()
                        .rounded_sm()
                        .bg(rgba(0x38bdf81f))
                        .border_1()
                        .border_color(rgba(0x38bdf855))
                        .text_xs()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(rgb(0x7dd3fc))
                        .child(strip),
                )
            })
            // Objective
            .child(
                div()
                    .text_sm()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(rgb(0xf8fafc))
                    .child(truncate_label(&ticket.objective, 96)),
            )
            // GitHub repo chip for Coding tickets
            .when_some(repo_slug, |this, slug| {
                this.child(
                    div()
                        .text_xs()
                        .text_color(rgb(0x7dd3fc))
                        .child(format!("🐙 {slug}")),
                )
            })
            // Source -> Output chip for Research tickets
            .when_some(research_path_label, |this, lbl| {
                this.child(
                    div()
                        .text_xs()
                        .text_color(rgb(0xd8b4fe))
                        .child(lbl),
                )
            })
            // Source -> Catalog chip for Data Transform tickets
            .when_some(dt_path_label, |this, lbl| {
                this.child(
                    div()
                        .text_xs()
                        .text_color(rgb(0xfcd34d))
                        .child(lbl),
                )
            })
            // Evaluation status pills (Automated Test Suite + Research Quality Scores + dbt Build + Independent Review)
            .when(
                ticket.latest_test_evaluation.is_some()
                    || ticket.latest_research_quality.is_some()
                    || ticket.latest_data_transform_metrics.is_some()
                    || ticket.latest_review_result.is_some(),
                |this| {
                    this.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_1p5()
                            .when_some(ticket.latest_test_evaluation.as_ref(), |row, eval| {
                                let (bg, fg, label) = if eval.passed {
                                    (rgba(0x10b98122), rgb(0x6ee7b7), "🧪 Tests Pass")
                                } else {
                                    (rgba(0xef444422), rgb(0xfca5a5), "🧪 Tests Fail")
                                };
                                row.child(
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(bg)
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .child(label),
                                )
                            })
                            .when_some(ticket.latest_data_transform_metrics.as_ref(), |row, dt_m| {
                                let ok = dt_m.all_checks_passed();
                                let (bg, fg) = if ok {
                                    (rgba(0x10b98122), rgb(0x6ee7b7))
                                } else {
                                    (rgba(0xef444422), rgb(0xfca5a5))
                                };
                                let lbl = if ok {
                                    format!("✓ dbt PASS ({} tests)", dt_m.tests_passed)
                                } else {
                                    format!("✗ dbt FAIL ({} err)", dt_m.tests_failed)
                                };
                                row.child(
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(bg)
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .child(lbl),
                                )
                            })
                            .when_some(ticket.latest_research_quality.as_ref(), |row, q| {
                                let (bg, fg) = if q.passed {
                                    (rgba(0xa855f722), rgb(0xd8b4fe))
                                } else {
                                    (rgba(0xef444422), rgb(0xfca5a5))
                                };
                                row.child(
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(bg)
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .child(format!(
                                            "📊 Rel {} • Comp {} • Acc {}",
                                            q.relevancy,
                                            q.completeness,
                                            q.accuracy
                                        )),
                                )
                            })
                            .when_some(ticket.latest_review_result.as_ref(), |row, review| {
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
                                row.child(
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(bg)
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .child(label),
                                )
                            }),
                    )
                },
            )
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
                            .truncate()
                            .child(format!("📁 {}", truncate_label(&ws_name, 18))),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .child(format!(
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
                            )),
                    ),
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
            .on_action(cx.listener(|this, _: &ScrollOverlayPageUp, _, cx| {
                this.scroll_active_overlay_page(-1.0, cx);
            }))
            .on_action(cx.listener(|this, _: &ScrollOverlayPageDown, _, cx| {
                this.scroll_active_overlay_page(1.0, cx);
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
            // Floating '+ New Ticket' Action Pill (Lower-Right Corner)
            .child(
                div()
                    .id("fab-create-ticket")
                    .absolute()
                    .right_6()
                    .bottom_6()
                    .h(px(48.0))
                    .px_4()
                    .rounded_full()
                    .bg(rgb(0x0284c7))
                    .hover(|s| s.bg(rgb(0x0ea5e9)))
                    .border_2()
                    .border_color(rgb(0x38bdf8))
                    .shadow_lg()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .cursor_pointer()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(rgb(0xffffff))
                            .child("+"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(0xffffff))
                            .child("New Ticket"),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| this.open_create_modal(window, cx)),
                    ),
            )
            // Overlays / Modals
            .when_some(self.create_modal.as_ref(), |this, modal| {
                let gemini_key_ready = self.store.resolve_gemini_api_key().is_some();
                this.child(render_create_ticket_modal(
                    modal,
                    cfg.decision_model_mode,
                    &cfg.gemini_decision_model,
                    gemini_key_ready,
                    cx,
                ))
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
