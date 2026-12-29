use crate::memory::{MemoryEdgeView, MemoryItemView, TicketMemoryView};
use crate::model::{now_ms, ArtifactKind, ChatRole, Column, RunStage, Ticket, TraceEntry, TraceKind};
use crate::ui::board::KanbanApp;
use crate::ui::markdown::{
    count_plan_steps, render_code_box, render_inline_markdown, render_markdown, summarize_one_line,
};
use crate::ui::memory_explorer::{edge_rel_hex, item_kind_hex};
use crate::ui::scrollbar::render_vertical_scrollbar;
use crate::ui::text_input::TextInput;
use gpui::{
    div, prelude::*, px, rgb, rgba, AnyElement, Context, Entity, FontWeight, MouseButton,
    ScrollHandle,
};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetailTab {
    Overview,
    Trace,
    Memory,
    Chat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TicketMemoryScope {
    All,
    Ticket,
    Workspace,
    Global,
}

impl TicketMemoryScope {
    pub const ALL: [TicketMemoryScope; 4] = [
        TicketMemoryScope::All,
        TicketMemoryScope::Ticket,
        TicketMemoryScope::Workspace,
        TicketMemoryScope::Global,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TicketMemoryScope::All => "All Scopes",
            TicketMemoryScope::Ticket => "Ticket",
            TicketMemoryScope::Workspace => "Workspace",
            TicketMemoryScope::Global => "Global",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraceFilter {
    All,
    Plans,
    Steps,
    Tools,
    SagSearch,
    DataTransform,
    Tests,
    Reviews,
    Memory,
    Errors,
}

impl TraceFilter {
    pub const ALL: [TraceFilter; 10] = [
        TraceFilter::All,
        TraceFilter::Plans,
        TraceFilter::Steps,
        TraceFilter::Tools,
        TraceFilter::SagSearch,
        TraceFilter::DataTransform,
        TraceFilter::Tests,
        TraceFilter::Reviews,
        TraceFilter::Memory,
        TraceFilter::Errors,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TraceFilter::All => "All",
            TraceFilter::Plans => "Plans",
            TraceFilter::Steps => "Steps",
            TraceFilter::Tools => "Bash",
            TraceFilter::SagSearch => "SAG2",
            TraceFilter::DataTransform => "DBT",
            TraceFilter::Tests => "Tests",
            TraceFilter::Reviews => "Reviews",
            TraceFilter::Memory => "Memory",
            TraceFilter::Errors => "Errors",
        }
    }

    pub fn matches(self, kind: &TraceKind) -> bool {
        match self {
            TraceFilter::All => true,
            TraceFilter::Plans => matches!(kind, TraceKind::Plan),
            TraceFilter::Steps => matches!(kind, TraceKind::Step | TraceKind::StatusChange),
            TraceFilter::Tools => matches!(kind, TraceKind::ToolCall | TraceKind::ToolOutput),
            TraceFilter::SagSearch => matches!(kind, TraceKind::SagSearch),
            TraceFilter::DataTransform => matches!(kind, TraceKind::DataTransform),
            TraceFilter::Tests => matches!(kind, TraceKind::TestRun),
            TraceFilter::Reviews => matches!(
                kind,
                TraceKind::SelfReview
                    | TraceKind::AgentReview
                    | TraceKind::GapAnalysis
                    | TraceKind::TestRun
            ),
            TraceFilter::Memory => matches!(kind, TraceKind::Memory),
            TraceFilter::Errors => matches!(kind, TraceKind::Error),
        }
    }
}

pub struct DetailPanelState {
    pub ticket_id: String,
    pub active_tab: DetailTab,
    pub overview_scroll: ScrollHandle,
    pub trace_scroll: ScrollHandle,
    pub memory_scroll: ScrollHandle,
    pub chat_scroll: ScrollHandle,
    pub outcome_expanded: bool,
    pub brief_expanded: bool,
    pub plan_expanded: bool,
    pub gap_expanded: bool,
    pub scorecard_notes_expanded: bool,
    pub preview_file_rel_path: Option<String>,
    pub preview_file_content: Option<Result<crate::research::FilePreviewContent, String>>,
    pub preview_scroll: ScrollHandle,
    // In-app editable dbt Config / YAML / SQL file editor state
    pub editing_file_rel_path: Option<String>,
    pub file_editor_input: Entity<TextInput>,
    pub file_editor_original: String,
    pub file_editor_notice: Option<String>,
    pub file_editor_error: Option<String>,
    pub file_editor_show_diff: bool,
    pub dbt_rerun_busy: bool,
    pub expanded_skill_id: Option<String>,
    pub expanded_traces: HashSet<usize>,
    pub expanded_chat_tools: HashSet<String>,
    pub trace_filter: TraceFilter,
    pub comment_input: Entity<TextInput>,
    pub chat_input: Entity<TextInput>,
    pub memory_search_input: Entity<TextInput>,
    pub memory_scope: TicketMemoryScope,
    pub memory_view: Option<TicketMemoryView>,
    pub memory_loading: bool,
    pub error: Option<String>,
    pub chat_error: Option<String>,
}

impl DetailPanelState {
    pub fn new(ticket_id: String, initial_column: Column, cx: &mut Context<KanbanApp>) -> Self {
        let comment_input = cx.new(|cx| {
            TextInput::new(
                cx,
                "Add human review feedback or rework instructions...",
                true,
                3,
            )
            .with_fixed_lines(3)
        });
        let chat_input = cx.new(|cx| {
            TextInput::new(
                cx,
                "Ask the agent about this ticket, plan, or workspace files...",
                true,
                2,
            )
            .with_fixed_lines(2)
        });
        let memory_search_input = cx.new(|cx| {
            TextInput::new(
                cx,
                "Filter ticket, workspace, or global memory...",
                false,
                1,
            )
        });
        let file_editor_input = cx.new(|cx| {
            TextInput::new(
                cx,
                "Select a dbt config, YAML, policy, or SQL file above to review & edit...",
                true,
                16,
            )
            .with_fixed_lines(16)
        });
        Self {
            ticket_id,
            active_tab: DetailTab::Overview,
            overview_scroll: ScrollHandle::new(),
            trace_scroll: ScrollHandle::new(),
            memory_scroll: ScrollHandle::new(),
            chat_scroll: ScrollHandle::new(),
            outcome_expanded: true,
            brief_expanded: matches!(
                initial_column,
                Column::ToDo | Column::InProgress | Column::HumanReview
            ),
            plan_expanded: false,
            gap_expanded: false,
            scorecard_notes_expanded: false,
            preview_file_rel_path: None,
            preview_file_content: None,
            preview_scroll: ScrollHandle::new(),
            editing_file_rel_path: None,
            file_editor_input,
            file_editor_original: String::new(),
            file_editor_notice: None,
            file_editor_error: None,
            file_editor_show_diff: false,
            dbt_rerun_busy: false,
            expanded_skill_id: None,
            expanded_traces: HashSet::new(),
            expanded_chat_tools: HashSet::new(),
            trace_filter: TraceFilter::All,
            comment_input,
            chat_input,
            memory_search_input,
            memory_scope: TicketMemoryScope::All,
            memory_view: None,
            memory_loading: false,
            error: None,
            chat_error: None,
        }
    }
}

pub fn render_detail_panel(
    panel: &DetailPanelState,
    ticket: &Ticket,
    chat_busy: bool,
    cx: &mut Context<KanbanApp>,
) -> impl IntoElement {
    let tid = ticket.id.clone();
    let tid_approve = tid.clone();
    let tid_retry = tid.clone();
    let tid_delete = tid.clone();

    let accent = rgb(ticket.column.accent_hex());
    let plan_steps = ticket
        .latest_plan
        .as_deref()
        .map(count_plan_steps)
        .unwrap_or(0);
    let bash_count = ticket
        .trace
        .iter()
        .filter(|e| matches!(e.kind, TraceKind::ToolCall))
        .count();

    div()
        .id("detail-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .bg(rgba(0x020617bb))
        .flex()
        .justify_end()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|app, _, _, cx| {
                cx.stop_propagation();
                app.close_detail_panel(cx);
            }),
        )
        .child(
            div()
                .id("detail-drawer")
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .w(px(920.0))
                .max_w_full()
                .h_full()
                .bg(rgb(0x0f172a))
                .border_l_1()
                .border_color(rgb(0x334155))
                .shadow_lg()
                .flex()
                .flex_col()
                // 1. Top Header
                .child(
                    div()
                        .px_6()
                        .py_4()
                        .border_b_1()
                        .border_color(rgb(0x1e293b))
                        .flex()
                        .flex_col()
                        .gap_2p5()
                        // Row 1: badges + action buttons (top-aligned so action buttons stay at fixed Y across Coding/General)
                        .child(
                            div()
                                .flex()
                                .items_start()
                                .justify_between()
                                .gap_3()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .px_2()
                                                .py_0p5()
                                                .rounded_md()
                                                .bg(rgb(0x1e293b))
                                                .text_xs()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(rgb(0x94a3b8))
                                                .child(ticket.id.clone()),
                                        )
                                        .child(
                                            div()
                                                .px_2p5()
                                                .py_0p5()
                                                .rounded_md()
                                                .bg(rgb(0x1e293b))
                                                .border_1()
                                                .border_color(accent)
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(accent)
                                                .child(ticket.column.label()),
                                        )
                                        .when_some(ticket.coding_config(), |row, coding| {
                                            let type_lbl = match coding.effective_language() {
                                                Some(lang) => {
                                                    format!("💻 Coding • {}", lang.short_label())
                                                }
                                                None => "💻 Coding".to_string(),
                                            };
                                            let repo_badge = coding.repo_display_label().map(|s| {
                                                match coding
                                                    .branch
                                                    .as_deref()
                                                    .filter(|b| !b.trim().is_empty())
                                                {
                                                    Some(b) => format!("🐙 {s} ({b})"),
                                                    None => format!("🐙 {s}"),
                                                }
                                            });
                                            row.child(
                                                div()
                                                    .px_2()
                                                    .py_0p5()
                                                    .rounded_md()
                                                    .bg(rgba(0x10b98122))
                                                    .border_1()
                                                    .border_color(rgba(0x10b98166))
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(rgb(0x6ee7b7))
                                                    .child(type_lbl),
                                            )
                                            .when_some(repo_badge, |r, lbl| {
                                                r.child(
                                                    div()
                                                        .px_2()
                                                        .py_0p5()
                                                        .rounded_md()
                                                        .bg(rgba(0x38bdf81a))
                                                        .border_1()
                                                        .border_color(rgba(0x38bdf855))
                                                        .text_xs()
                                                        .text_color(rgb(0x7dd3fc))
                                                        .child(lbl),
                                                )
                                            })
                                        })
                                        .when_some(ticket.research_config(), |row, research| {
                                            let paths_badge = format!(
                                                "📚 {} → {}",
                                                research.source_docs_subfolder,
                                                research.output_folder
                                            );
                                            row.child(
                                                div()
                                                    .px_2()
                                                    .py_0p5()
                                                    .rounded_md()
                                                    .bg(rgba(0xa855f722))
                                                    .border_1()
                                                    .border_color(rgba(0xa855f766))
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(rgb(0xd8b4fe))
                                                    .child("🔬 Research"),
                                            )
                                            .child(
                                                div()
                                                    .px_2()
                                                    .py_0p5()
                                                    .rounded_md()
                                                    .bg(rgba(0xa855f714))
                                                    .border_1()
                                                    .border_color(rgba(0xa855f744))
                                                    .text_xs()
                                                    .text_color(rgb(0xe9d5ff))
                                                    .child(paths_badge),
                                            )
                                        })
                                        .when_some(ticket.data_transform_config(), |row, dt| {
                                            let paths_badge = format!(
                                                "🗄 {} → {} ({})",
                                                dt.data_source,
                                                dt.catalog_name,
                                                dt.dbt_target.label()
                                            );
                                            let gated = ticket.requires_prod_approval();
                                            row.child(
                                                div()
                                                    .px_2()
                                                    .py_0p5()
                                                    .rounded_md()
                                                    .bg(rgba(0xf59e0b22))
                                                    .border_1()
                                                    .border_color(rgba(0xf59e0b66))
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(rgb(0xfcd34d))
                                                    .child("🔄 Data Transform"),
                                            )
                                            .child(
                                                div()
                                                    .px_2()
                                                    .py_0p5()
                                                    .rounded_md()
                                                    .bg(rgba(0xf59e0b14))
                                                    .border_1()
                                                    .border_color(rgba(0xf59e0b44))
                                                    .text_xs()
                                                    .text_color(rgb(0xfde68a))
                                                    .child(paths_badge),
                                            )
                                            .when(gated, |r| {
                                                r.child(
                                                    div()
                                                        .px_2()
                                                        .py_0p5()
                                                        .rounded_md()
                                                        .bg(rgba(0xf59e0b33))
                                                        .border_1()
                                                        .border_color(rgb(0xf59e0b))
                                                        .text_xs()
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(rgb(0xfde68a))
                                                        .child("🛡 Policy Gate"),
                                                )
                                            })
                                        })
                                        .child(
                                            div()
                                                .max_w(px(360.0))
                                                .truncate()
                                                .px_2()
                                                .py_0p5()
                                                .rounded_md()
                                                .bg(rgb(0x020617))
                                                .border_1()
                                                .border_color(rgb(0x1e293b))
                                                .text_xs()
                                                .text_color(rgb(0x94a3b8))
                                                .child(format!(
                                                    "📁 {}",
                                                    ticket.workspace_dir.display()
                                                )),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .when(ticket.column == Column::HumanReview, |this| {
                                            if ticket.requires_prod_approval() {
                                                let tid_prod = tid_approve.clone();
                                                let busy = panel.dbt_rerun_busy;
                                                this.child(action_btn(
                                                    "approve-prod-build-btn",
                                                    if busy {
                                                        "Building prod…"
                                                    } else {
                                                        "Approve & Build (prod) -> Done"
                                                    },
                                                    0xd97706,
                                                    cx.listener(move |app, _, _, cx| {
                                                        app.save_and_rerun_dbt_build(
                                                            tid_prod.clone(),
                                                            true,
                                                            cx,
                                                        );
                                                    }),
                                                ))
                                            } else {
                                                this.child(action_btn(
                                                    "approve-done-btn",
                                                    "Approve -> Done",
                                                    0x059669,
                                                    cx.listener(move |app, _, _, cx| {
                                                        app.move_ticket_and_sync(
                                                            &tid_approve,
                                                            Column::Done,
                                                            cx,
                                                        );
                                                    }),
                                                ))
                                            }
                                        })
                                        .when(
                                            matches!(
                                                ticket.column,
                                                Column::Blocked
                                                    | Column::HumanReview
                                                    | Column::Done
                                            ),
                                            |this| {
                                                this.child(action_btn(
                                                    "retry-todo-btn",
                                                    "Move -> To-Do",
                                                    0x0284c7,
                                                    cx.listener(move |app, _, _, cx| {
                                                        app.move_ticket_and_sync(
                                                            &tid_retry,
                                                            Column::ToDo,
                                                            cx,
                                                        );
                                                    }),
                                                ))
                                            },
                                        )
                                        .child(action_btn(
                                            "delete-ticket-btn",
                                            "Delete",
                                            0x7f1d1d,
                                            cx.listener(move |app, _, _, cx| {
                                                app.delete_ticket_and_close(&tid_delete, cx);
                                            }),
                                        ))
                                        .child(
                                            div()
                                                .id("close-detail-btn")
                                                .px_2()
                                                .py_1()
                                                .rounded_md()
                                                .text_sm()
                                                .text_color(rgb(0x94a3b8))
                                                .hover(|s| {
                                                    s.bg(rgb(0x1e293b)).text_color(rgb(0xf8fafc))
                                                })
                                                .cursor_pointer()
                                                .child("✕")
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|app, _, _, cx| {
                                                        cx.stop_propagation();
                                                        app.close_detail_panel(cx);
                                                    }),
                                                ),
                                        ),
                                ),
                        )
                        // Row 2: Objective title + Run Telemetry Metadata strip
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_lg()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(0xf8fafc))
                                        .child(ticket.objective.clone()),
                                )
                                .child({
                                    let now = now_ms();
                                    let created_rel = format_relative_ago(ticket.created_at_ms, now);
                                    let updated_rel = format_relative_ago(ticket.updated_at_ms, now);
                                    let elapsed_ms = ticket_effective_duration_ms(ticket, now);
                                    let model_label = ticket
                                        .last_model_id
                                        .as_deref()
                                        .map(short_model_name);
                                    div()
                                        .flex()
                                        .items_center()
                                        .flex_wrap()
                                        .gap_2()
                                        .text_xs()
                                        .text_color(rgb(0x94a3b8))
                                        .when_some(model_label, |this, m| {
                                            this.child(
                                                div()
                                                    .px_1p5()
                                                    .py_0p5()
                                                    .rounded_sm()
                                                    .bg(rgb(0x1e293b))
                                                    .border_1()
                                                    .border_color(rgb(0x334155))
                                                    .text_color(rgb(0x7dd3fc))
                                                    .child(format!("🤖 {m}")),
                                            )
                                        })
                                        .child(format!(
                                            "Created {created_rel} • Updated {updated_rel}"
                                        ))
                                        .when(elapsed_ms > 0, |this| {
                                            this.child(format!(
                                                "• Runtime {}",
                                                format_duration_ms(elapsed_ms)
                                            ))
                                        })
                                }),
                        )
                        // Row 3: Compact KPI Dashboard Strip
                        .child({
                            let now = now_ms();
                            let elapsed_ms = ticket_effective_duration_ms(ticket, now);
                            let iter_val = if elapsed_ms > 0 {
                                format!(
                                    "Iter {} • {}",
                                    ticket.current_iteration,
                                    format_duration_ms(elapsed_ms)
                                )
                            } else {
                                format!("Iter {}", ticket.current_iteration)
                            };
                            let iter_sub_owned = if let Some(stage) = ticket.active_stage {
                                match ticket.active_stage_detail.as_deref() {
                                    Some(detail) if !detail.is_empty() => {
                                        format!("{} • {detail}", stage.label())
                                    }
                                    _ => stage.label().to_string(),
                                }
                            } else if ticket.active_run_id.is_some() {
                                "Agent running".to_string()
                            } else {
                                ticket.column.label().to_string()
                            };
                            let iter_sub = iter_sub_owned.as_str();
                            let total_tok = ticket.usage.total_tokens();
                            let usage_title = if ticket.usage.cost_known {
                                "USAGE & COST"
                            } else {
                                "TOKEN USAGE"
                            };
                            let usage_val = if total_tok > 0 {
                                format_tokens(total_tok)
                            } else if ticket.usage.llm_calls > 0 {
                                format!("{} calls", ticket.usage.llm_calls)
                            } else {
                                "0 tok".to_string()
                            };
                            let usage_sub = if ticket.usage.cost_known {
                                format!(
                                    "${:.4} • {} calls",
                                    ticket.usage.estimated_cost_micros as f64 / 1_000_000.0,
                                    ticket.usage.llm_calls
                                )
                            } else if total_tok > 0 {
                                format!(
                                    "{} in • {} out • {} calls",
                                    format_tokens(ticket.usage.input_tokens),
                                    format_tokens(ticket.usage.output_tokens),
                                    ticket.usage.llm_calls
                                )
                            } else {
                                "No LLM usage yet".to_string()
                            };
                            div()
                                .flex()
                                .gap_2p5()
                                .pt_1()
                                .child(kpi_tile(
                                    "ITERATION & TIME",
                                    iter_val,
                                    iter_sub,
                                    ticket.column.accent_hex(),
                                ))
                                .child(kpi_tile(
                                    "REVIEW & PLAN",
                                    match &ticket.latest_review_result {
                                        Some(r) if r.passed => "PASS".to_string(),
                                        Some(_) => "FAIL".to_string(),
                                        None if plan_steps > 0 => format!("{plan_steps} steps"),
                                        None => "Pending".to_string(),
                                    },
                                    match &ticket.latest_review_result {
                                        Some(r) if r.passed => "Independent review passed",
                                        Some(_) => "Needs rework",
                                        None if ticket.completion_summary.is_some() => {
                                            "Summary ready"
                                        }
                                        None if ticket.latest_gap_analysis.is_some() => {
                                            "Has gap notes"
                                        }
                                        None => "Awaiting review",
                                    },
                                    match &ticket.latest_review_result {
                                        Some(r) if r.passed => 0x34d399,
                                        Some(_) => 0xf87171,
                                        None => 0x38bdf8,
                                    },
                                ))
                                .child(kpi_tile(
                                    "TRACE",
                                    format!("{} events", ticket.trace.len()),
                                    &format!("{bash_count} bash calls"),
                                    0x818cf8,
                                ))
                                .child(kpi_tile(
                                    usage_title,
                                    usage_val,
                                    &usage_sub,
                                    if ticket.usage.cost_known {
                                        0xfbbf24
                                    } else {
                                        0x34d399
                                    },
                                ))
                        })
                        // Row 3.5: Live Execution Pipeline Stepper (while an agent is actively running)
                        .when_some(ticket.active_stage, |this, stage| {
                            let show_clone = stage == RunStage::Cloning
                                || ticket
                                    .coding_config()
                                    .is_some_and(|c| c.repo_url.is_some());
                            let show_tests = stage == RunStage::Testing
                                || ticket
                                    .coding_config()
                                    .is_some_and(|c| c.run_all_tests);
                            this.child(render_live_pipeline_stepper(
                                stage,
                                ticket.active_stage_detail.as_deref(),
                                ticket.is_research(),
                                ticket.is_data_transform(),
                                show_clone,
                                show_tests,
                            ))
                        })
                        // Blocked Banner (rendered Markdown)
                        .when_some(ticket.blocked_reason.clone(), |this, reason| {
                            this.child(
                                div()
                                    .px_3()
                                    .py_2()
                                    .rounded_md()
                                    .bg(rgba(0xef444422))
                                    .border_1()
                                    .border_color(rgb(0xef4444))
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(0xfca5a5))
                                            .child("⚠ Blocked"),
                                    )
                                    .child(render_markdown(&reason)),
                            )
                        }),
                )
                // 2. Dashboard Tab Bar
                .child(
                    div()
                        .px_6()
                        .py_2()
                        .bg(rgb(0x0b1222))
                        .border_b_1()
                        .border_color(rgb(0x1e293b))
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(tab_btn(
                            "tab-overview",
                            "Overview".to_string(),
                            panel.active_tab == DetailTab::Overview,
                            cx.listener(|app, _, _, cx| {
                                app.set_detail_tab(DetailTab::Overview, cx);
                            }),
                        ))
                        .child(tab_btn(
                            "tab-trace",
                            format!("Execution Trace ({})", ticket.trace.len()),
                            panel.active_tab == DetailTab::Trace,
                            cx.listener(|app, _, _, cx| {
                                app.set_detail_tab(DetailTab::Trace, cx);
                            }),
                        ))
                        .child(tab_btn(
                            "tab-memory",
                            match &panel.memory_view {
                                Some(v) => format!(
                                    "Memory ({})",
                                    v.ticket_items.len()
                                        + v.workspace_items.len()
                                        + v.global_items.len()
                                ),
                                None => "Memory".to_string(),
                            },
                            panel.active_tab == DetailTab::Memory,
                            cx.listener(|app, _, _, cx| {
                                app.set_detail_tab(DetailTab::Memory, cx);
                            }),
                        ))
                        .child(tab_btn(
                            "tab-chat",
                            if chat_busy {
                                format!("Agent Chat ({}) • …", ticket.chat_history.len())
                            } else {
                                format!("Agent Chat ({})", ticket.chat_history.len())
                            },
                            panel.active_tab == DetailTab::Chat,
                            cx.listener(|app, _, _, cx| {
                                app.set_detail_tab(DetailTab::Chat, cx);
                            }),
                        )),
                )
                // 3. Active Tab Content
                .child(match panel.active_tab {
                    DetailTab::Overview => {
                        render_overview_tab(panel, ticket, cx).into_any_element()
                    }
                    DetailTab::Trace => render_trace_tab(panel, ticket, cx).into_any_element(),
                    DetailTab::Memory => render_memory_tab(panel, cx).into_any_element(),
                    DetailTab::Chat => {
                        render_chat_tab(panel, ticket, chat_busy, cx).into_any_element()
                    }
                }),
        )
}

fn render_overview_tab(
    panel: &DetailPanelState,
    ticket: &Ticket,
    cx: &mut Context<KanbanApp>,
) -> impl IntoElement {
    let tid_comment = ticket.id.clone();
    let tid_rework = ticket.id.clone();
    let comment_input = panel.comment_input.clone();
    let error = panel.error.clone();

    let brief_summary = summarize_one_line(
        if ticket.description.is_empty() {
            &ticket.acceptance_criteria
        } else {
            &ticket.description
        },
        92,
    );

    let recent_start = ticket.trace.len().saturating_sub(3);
    let recent_traces: Vec<(usize, &TraceEntry)> = ticket
        .trace
        .iter()
        .enumerate()
        .skip(recent_start)
        .rev()
        .collect();

    let has_outcome = !ticket.artifacts.is_empty()
        || ticket.completion_summary.is_some()
        || ticket.latest_review_result.is_some()
        || ticket.latest_test_evaluation.is_some()
        || ticket.latest_research_quality.is_some()
        || ticket.latest_research_metrics.is_some()
        || ticket.latest_data_transform_metrics.is_some();

    div()
        .relative()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .id("overview-scroll-body")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .track_scroll(&panel.overview_scroll)
                .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                .pl_6()
                .pr_7()
                .py_6()
                .flex()
                .flex_col()
                .gap_4()
        // 0. Data Transformation Verification, Lineage & In-App Editable dbt Config/YAML/SQL Workbench
        .when(ticket.is_data_transform(), |this| {
            this.child(render_data_transform_workbench(panel, ticket, cx))
        })
        // 1. Unified Outcome Hero Card (Files Changed + Automated Tests + Full Review Verdict + Full Completion Summary)
        .when(has_outcome, |this| {
            let (accent_hex, badge) = match &ticket.latest_review_result {
                Some(r) if r.passed => (
                    0x34d399,
                    Some(format!("REVIEW PASS • Iter {}", r.iteration)),
                ),
                Some(r) => (
                    0xf87171,
                    Some(format!("REVIEW FAIL • Iter {}", r.iteration)),
                ),
                None => match &ticket.latest_test_evaluation {
                    Some(ev) if ev.passed => (
                        0x34d399,
                        Some(format!("TESTS PASS • Iter {}", ev.iteration)),
                    ),
                    Some(ev) => (
                        0xf87171,
                        Some(format!("TESTS FAIL • Iter {}", ev.iteration)),
                    ),
                    None => (
                        0x38bdf8,
                        if !ticket.artifacts.is_empty() {
                            Some(format!("{} file(s) changed", ticket.artifacts.len()))
                        } else if ticket.current_iteration > 0 {
                            Some(format!("Iter {}", ticket.current_iteration))
                        } else {
                            None
                        },
                    ),
                },
            };
            let one_line = if let Some(r) = &ticket.latest_review_result {
                summarize_one_line(
                    if !r.summary.trim().is_empty() {
                        &r.summary
                    } else {
                        &r.gap_analysis
                    },
                    96,
                )
            } else if let Some(ev) = &ticket.latest_test_evaluation {
                format!(
                    "{}: `{}` (exit {}, {:.1}s)",
                    if ev.passed { "Tests passed" } else { "Tests failed" },
                    ev.command,
                    ev.exit_code,
                    ev.duration_ms as f64 / 1000.0
                )
            } else if let Some(s) = &ticket.completion_summary {
                summarize_one_line(s, 96)
            } else {
                format!("{} workspace file(s) changed", ticket.artifacts.len())
            };
            this.child(collapsible_card(
                "outcome-card",
                "Outcome",
                badge,
                &one_line,
                accent_hex,
                panel.outcome_expanded,
                cx.listener(|app, _, _, cx| app.toggle_outcome_expanded(cx)),
                || {
                    let has_artifacts = !ticket.artifacts.is_empty();
                    let has_tests = ticket.latest_test_evaluation.is_some();
                    let has_review = ticket.latest_review_result.is_some();
                    let has_summary = ticket.completion_summary.is_some();
                    let report_rel_path = ticket
                        .latest_research_metrics
                        .as_ref()
                        .and_then(|m| m.report_rel_path.clone())
                        .or_else(|| {
                            ticket.research_config().map(|r| {
                                r.resolve_report_rel_path(&ticket.objective)
                            })
                        });
                    let report_exists = report_rel_path
                        .as_deref()
                        .is_some_and(|rel| ticket.workspace_dir.join(rel).is_file());
                    let is_report_preview_open = report_rel_path.as_deref().is_some_and(|rel| {
                        panel.preview_file_rel_path.as_deref() == Some(rel)
                    });
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        // Primary In-App Research Report CTA (when generated report exists)
                        .when(report_exists, |body| {
                            let rel_for_btn = report_rel_path.clone().unwrap_or_default();
                            let ws_for_btn = ticket.workspace_dir.clone();
                            body.child(
                                div()
                                    .p_2p5()
                                    .rounded_md()
                                    .bg(rgba(0xa855f714))
                                    .border_1()
                                    .border_color(rgba(0xa855f755))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(0xe9d5ff))
                                            .child(format!("📄 Generated Report: {rel_for_btn}")),
                                    )
                                    .child(
                                        div()
                                            .id("toggle-research-report-preview-btn")
                                            .flex_shrink_0()
                                            .px_3()
                                            .py_1()
                                            .rounded_md()
                                            .bg(if is_report_preview_open {
                                                rgb(0x475569)
                                            } else {
                                                rgb(0x7c3aed)
                                            })
                                            .hover(|s| {
                                                if is_report_preview_open {
                                                    s.bg(rgb(0x64748b))
                                                } else {
                                                    s.bg(rgb(0x6d28d9))
                                                }
                                            })
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(0xffffff))
                                            .cursor_pointer()
                                            .child(if is_report_preview_open {
                                                "▾ Hide Report Preview"
                                            } else {
                                                "👁 Read Report In-App"
                                            })
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |app, _, _, cx| {
                                                    cx.stop_propagation();
                                                    app.toggle_detail_file_preview(
                                                        ws_for_btn.clone(),
                                                        rel_for_btn.clone(),
                                                        cx,
                                                    );
                                                }),
                                            ),
                                    ),
                            )
                        })
                        // Files Changed chip strip (clickable to preview any file in-app)
                        .when(has_artifacts, |body| {
                            body.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(rgb(0x94a3b8))
                                                    .child(format!(
                                                        "Files Changed ({})",
                                                        ticket.artifacts.len()
                                                    )),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(rgb(0x64748b))
                                                    .child("Click a file to preview in-app"),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_wrap()
                                            .gap_1p5()
                                            .children(ticket.artifacts.iter().enumerate().map(|(ix, art)| {
                                                let (prefix, bg, fg) = match art.kind {
                                                    ArtifactKind::Created => {
                                                        ("+", rgba(0x10b98122), rgb(0x6ee7b7))
                                                    }
                                                    ArtifactKind::Modified => {
                                                        ("~", rgba(0x38bdf822), rgb(0x7dd3fc))
                                                    }
                                                    ArtifactKind::Deleted => {
                                                        ("-", rgba(0xef444422), rgb(0xfca5a5))
                                                    }
                                                };
                                                let is_previewed = panel
                                                    .preview_file_rel_path
                                                    .as_deref()
                                                    == Some(art.path.as_str());
                                                let can_preview = art.kind != ArtifactKind::Deleted;
                                                let ws_click = ticket.workspace_dir.clone();
                                                let rel_click = art.path.clone();
                                                div()
                                                    .id(("artifact-chip", ix))
                                                    .px_2()
                                                    .py_0p5()
                                                    .rounded_sm()
                                                    .bg(bg)
                                                    .border_1()
                                                    .border_color(if is_previewed {
                                                        rgb(0xf8fafc)
                                                    } else {
                                                        rgb(0x334155)
                                                    })
                                                    .when(can_preview, |d| {
                                                        d.hover(|s| s.border_color(rgb(0x7dd3fc)))
                                                            .cursor_pointer()
                                                            .on_mouse_down(
                                                                MouseButton::Left,
                                                                cx.listener(move |app, _, _, cx| {
                                                                    cx.stop_propagation();
                                                                    app.toggle_detail_file_preview(
                                                                        ws_click.clone(),
                                                                        rel_click.clone(),
                                                                        cx,
                                                                    );
                                                                }),
                                                            )
                                                    })
                                                    .text_xs()
                                                    .text_color(fg)
                                                    .child(if is_previewed {
                                                        format!("👁 {prefix} {}", art.path)
                                                    } else {
                                                        format!("{prefix} {}", art.path)
                                                    })
                                            })),
                                    ),
                            )
                        })
                        // Inline In-App File / Report Preview Viewer
                        .when_some(panel.preview_file_rel_path.clone(), |body, rel_path| {
                            let preview_res = panel.preview_file_content.as_ref();
                            let meta_str = match preview_res {
                                Some(Ok(p)) => {
                                    let kb = (p.total_bytes as f64 / 1024.0).max(0.1);
                                    format!(
                                        "{} lines • {:.1} KB{}",
                                        p.line_count,
                                        kb,
                                        if p.truncated { " (first 256 KB shown)" } else { "" }
                                    )
                                }
                                _ => String::new(),
                            };
                            body.child(
                                div()
                                    .rounded_md()
                                    .bg(rgb(0x020617))
                                    .border_1()
                                    .border_color(rgb(0x475569))
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .px_3()
                                            .py_2()
                                            .bg(rgb(0x0f172a))
                                            .border_b_1()
                                            .border_color(rgb(0x334155))
                                            .rounded_t_md()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        div()
                                                            .truncate()
                                                            .text_xs()
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(rgb(0xf8fafc))
                                                            .child(format!("📄 {rel_path}")),
                                                    )
                                                    .when(!meta_str.is_empty(), |r| {
                                                        r.child(
                                                            div()
                                                                .flex_shrink_0()
                                                                .text_xs()
                                                                .text_color(rgb(0x94a3b8))
                                                                .child(meta_str),
                                                        )
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .id("close-file-preview-btn")
                                                    .flex_shrink_0()
                                                    .px_2()
                                                    .py_0p5()
                                                    .rounded_sm()
                                                    .bg(rgb(0x1e293b))
                                                    .hover(|s| s.bg(rgb(0x334155)))
                                                    .text_xs()
                                                    .text_color(rgb(0xcbd5e1))
                                                    .cursor_pointer()
                                                    .child("Hide Preview ✕")
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(|app, _, _, cx| {
                                                            cx.stop_propagation();
                                                            app.close_detail_file_preview(cx);
                                                        }),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .relative()
                                            .h(px(420.0))
                                            .overflow_hidden()
                                            .flex()
                                            .flex_col()
                                            .child(
                                                div()
                                                    .id("detail-file-preview-scroll")
                                                    .flex_1()
                                                    .min_h_0()
                                                    .w_full()
                                                    .overflow_y_scroll()
                                                    .track_scroll(&panel.preview_scroll)
                                                    .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                                                    .pl_4()
                                                    .pr_6()
                                                    .py_3()
                                                    .child(match preview_res {
                                                        Some(Ok(p)) if p.is_markdown => {
                                                            render_markdown(&p.content)
                                                                .into_any_element()
                                                        }
                                                        Some(Ok(p)) => render_code_box(
                                                            if p.extension.is_empty() {
                                                                None
                                                            } else {
                                                                Some(&p.extension)
                                                            },
                                                            &p.content,
                                                        )
                                                        .into_any_element(),
                                                        Some(Err(err)) => div()
                                                            .text_xs()
                                                            .text_color(rgb(0xfca5a5))
                                                            .child(format!("⚠ {err}"))
                                                            .into_any_element(),
                                                        None => div()
                                                            .text_xs()
                                                            .text_color(rgb(0x94a3b8))
                                                            .child("Loading file preview…")
                                                            .into_any_element(),
                                                    }),
                                            )
                                            .child(render_vertical_scrollbar(
                                                "file-preview-sb",
                                                &panel.preview_scroll,
                                                cx,
                                            )),
                                    ),
                            )
                        })
                        // Automated Full Test Suite Evaluation (Coding tickets)
                        .when_some(ticket.latest_test_evaluation.as_ref(), |body, eval| {
                            let test_color = if eval.passed { 0x34d399 } else { 0xf87171 };
                            let header_lbl = format!(
                                "🧪 Automated Test Suite — {} (exit {}, {:.1}s)",
                                if eval.passed { "PASS" } else { "FAIL" },
                                eval.exit_code,
                                eval.duration_ms as f64 / 1000.0
                            );
                            let code_preview = if eval.output.trim().is_empty() {
                                format!("$ {}\n(no output)", eval.command)
                            } else {
                                format!("$ {}\n\n{}", eval.command, eval.output.trim())
                            };
                            body.child(
                                div()
                                    .when(has_artifacts, |d| {
                                        d.pt_2p5().border_t_1().border_color(rgb(0x334155))
                                    })
                                    .flex()
                                    .flex_col()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(test_color))
                                            .child(header_lbl),
                                    )
                                    .child(
                                        div()
                                            .id("test-eval-output-box")
                                            .max_h(px(220.0))
                                            .overflow_y_scroll()
                                            .child(render_code_box(Some("sh"), &code_preview)),
                                    ),
                            )
                        })
                        // Research Quality Evaluation Scorecard (bars/scores always visible; detailed notes collapsible)
                        .when_some(ticket.latest_research_quality.as_ref(), |body, q| {
                            let threshold = ticket
                                .research_config()
                                .map(|c| c.min_quality_score)
                                .unwrap_or(crate::research::DEFAULT_MIN_QUALITY_SCORE);
                            let overall_color = if q.passed { 0x34d399 } else { 0xf87171 };
                            let notes_expanded = panel.scorecard_notes_expanded;
                            let has_any_notes = !q.relevancy_notes.trim().is_empty()
                                || !q.completeness_notes.trim().is_empty()
                                || !q.accuracy_notes.trim().is_empty()
                                || !q.format_notes.trim().is_empty();
                            body.child(
                                div()
                                    .when(has_artifacts || has_tests, |d| {
                                        d.pt_2p5().border_t_1().border_color(rgb(0x334155))
                                    })
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(rgb(0xd8b4fe))
                                                    .child(format!(
                                                        "📊 Research Quality Scorecard — Iter {} • Overall {}/100 (min ≥ {threshold})",
                                                        q.iteration, q.overall
                                                    )),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2()
                                                    .when(has_any_notes, |r| {
                                                        r.child(
                                                            div()
                                                                .id("toggle-scorecard-notes-btn")
                                                                .px_2()
                                                                .py_0p5()
                                                                .rounded_sm()
                                                                .bg(rgb(0x1e293b))
                                                                .border_1()
                                                                .border_color(rgb(0x334155))
                                                                .hover(|s| {
                                                                    s.border_color(rgb(0xa855f7))
                                                                        .text_color(rgb(0xf8fafc))
                                                                })
                                                                .text_xs()
                                                                .text_color(rgb(0xc4b5fd))
                                                                .cursor_pointer()
                                                                .child(if notes_expanded {
                                                                    "▾ Hide detailed notes"
                                                                } else {
                                                                    "▸ Detailed notes"
                                                                })
                                                                .on_mouse_down(
                                                                    MouseButton::Left,
                                                                    cx.listener(|app, _, _, cx| {
                                                                        cx.stop_propagation();
                                                                        app.toggle_scorecard_notes(
                                                                            cx,
                                                                        );
                                                                    }),
                                                                ),
                                                        )
                                                    })
                                                    .child(
                                                        div()
                                                            .px_2()
                                                            .py_0p5()
                                                            .rounded_sm()
                                                            .bg(if q.passed {
                                                                rgba(0x10b98122)
                                                            } else {
                                                                rgba(0xef444422)
                                                            })
                                                            .text_xs()
                                                            .font_weight(FontWeight::BOLD)
                                                            .text_color(rgb(overall_color))
                                                            .child(if q.passed {
                                                                "PASS"
                                                            } else {
                                                                "FAIL"
                                                            }),
                                                    ),
                                            ),
                                    )
                                    .child(score_bar_row(
                                        "Content Relevancy",
                                        q.relevancy,
                                        threshold,
                                        &q.relevancy_notes,
                                        notes_expanded,
                                    ))
                                    .child(score_bar_row(
                                        "Completeness",
                                        q.completeness,
                                        threshold,
                                        &q.completeness_notes,
                                        notes_expanded,
                                    ))
                                    .child(score_bar_row(
                                        "Accuracy",
                                        q.accuracy,
                                        threshold,
                                        &q.accuracy_notes,
                                        notes_expanded,
                                    ))
                                    .when_some(q.format_adherence, |d, fscore| {
                                        d.child(score_bar_row(
                                            "Format Adherence",
                                            fscore,
                                            threshold,
                                            &q.format_notes,
                                            notes_expanded,
                                        ))
                                    }),
                            )
                        })
                        // SAG v2 Ingestion & Retrieval Telemetry Strip (+ shallow-corpus guidance banner)
                        .when_some(ticket.latest_research_metrics.as_ref(), |body, m| {
                            body.child(
                                div()
                                    .pt_2()
                                    .border_t_1()
                                    .border_color(rgb(0x1e293b))
                                    .p_2p5()
                                    .rounded_md()
                                    .bg(rgb(0x0b1222))
                                    .border_1()
                                    .border_color(rgba(0xa855f744))
                                    .flex()
                                    .flex_col()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(rgb(0xc4b5fd))
                                                    .child("🔬 Research Retrieval Telemetry (SAG v2)"),
                                            )
                                            .when_some(m.report_rel_path.clone(), |d, path| {
                                                let ws_click = ticket.workspace_dir.clone();
                                                let rel_click = path.clone();
                                                d.child(
                                                    div()
                                                        .id("telemetry-open-report-link")
                                                        .text_xs()
                                                        .text_color(rgb(0x6ee7b7))
                                                        .hover(|s| s.text_color(rgb(0xa7f3d0)))
                                                        .cursor_pointer()
                                                        .child(format!("📄 {path}"))
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            cx.listener(move |app, _, _, cx| {
                                                                cx.stop_propagation();
                                                                app.toggle_detail_file_preview(
                                                                    ws_click.clone(),
                                                                    rel_click.clone(),
                                                                    cx,
                                                                );
                                                            }),
                                                        ),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_wrap()
                                            .gap_3()
                                            .text_xs()
                                            .text_color(rgb(0xcbd5e1))
                                            .child(format!(
                                                "Docs: {} ({} converted)",
                                                m.docs_ingested, m.docs_converted
                                            ))
                                            .child(format!("Passages: {}", m.passages_indexed))
                                            .child(format!("Search Calls: {}", m.tool_calls_used))
                                            .child(format!(
                                                "Verified: {}",
                                                m.verified_passages_count
                                            ))
                                            .when(m.hallucinated_ids_dropped > 0, |r| {
                                                r.child(
                                                    div()
                                                        .text_color(rgb(0xfbbf24))
                                                        .child(format!(
                                                            "Hallucinated IDs dropped: {}",
                                                            m.hallucinated_ids_dropped
                                                        )),
                                                )
                                            }),
                                    )
                                    .when_some(m.shallow_corpus_warning.clone(), |d, warn| {
                                        d.child(
                                            div()
                                                .px_2p5()
                                                .py_1()
                                                .rounded_md()
                                                .bg(rgba(0xf59e0b1a))
                                                .border_1()
                                                .border_color(rgba(0xf59e0b66))
                                                .text_xs()
                                                .text_color(rgb(0xfde68a))
                                                .child(format!("⚠ {warn}")),
                                        )
                                    }),
                            )
                        })
                        // Full Independent Review Verdict (untruncated Markdown)
                        .when_some(ticket.latest_review_result.as_ref(), |body, review| {
                            let rev_color = if review.passed { 0x34d399 } else { 0xf87171 };
                            let has_gap = !review.gap_analysis.trim().is_empty();
                            body.child(
                                div()
                                    .when(has_artifacts || has_tests, |d| {
                                        d.pt_2p5().border_t_1().border_color(rgb(0x334155))
                                    })
                                    .flex()
                                    .flex_col()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(rev_color))
                                            .child(if review.passed {
                                                "Review Verdict — PASS"
                                            } else {
                                                "Review Verdict — FAIL"
                                            }),
                                    )
                                    .child(render_markdown(if review.summary.trim().is_empty() {
                                        "_(No review summary provided)_"
                                    } else {
                                        &review.summary
                                    }))
                                    .when(has_gap, |d| {
                                        d.child(
                                            div()
                                                .pt_2()
                                                .border_t_1()
                                                .border_color(rgb(0x1e293b))
                                                .flex()
                                                .flex_col()
                                                .gap_1()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(rgb(0xf59e0b))
                                                        .child("Gap Analysis"),
                                                )
                                                .child(render_markdown(&review.gap_analysis)),
                                        )
                                    }),
                            )
                        })
                        // Full Task Completion Summary (untruncated Markdown)
                        .when_some(ticket.completion_summary.as_ref(), |body, summary_text| {
                            body.child(
                                div()
                                    .when(has_artifacts || has_tests || has_review, |d| {
                                        d.pt_2p5().border_t_1().border_color(rgb(0x334155))
                                    })
                                    .flex()
                                    .flex_col()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(0x94a3b8))
                                            .child("Task Completion Summary"),
                                    )
                                    .child(render_markdown(summary_text)),
                            )
                        })
                        .when(!has_artifacts && !has_tests && !has_review && !has_summary, |body| {
                            body.child(render_markdown("_(No outcome recorded yet)_"))
                        })
                        .into_any_element()
                },
            ))
        })
        // 2. Collapsible Brief & Acceptance Criteria (open by default in To-Do and Human Review)
        .child(collapsible_card(
            "brief-card",
            "Brief & Acceptance Criteria",
            ticket
                .coding_config()
                .map(|c| match c.effective_language() {
                    Some(lang) => format!("Coding • {}", lang.short_label()),
                    None => "Coding".to_string(),
                })
                .or_else(|| ticket.research_config().map(|_| "Research • SAG v2".to_string()))
                .or_else(|| {
                    ticket
                        .data_transform_config()
                        .map(|dt| format!("Data Transform • {}", dt.catalog_backend.short_label()))
                }),
            &brief_summary,
            if ticket.is_coding() {
                0x10b981
            } else if ticket.is_research() {
                0xa855f7
            } else if ticket.is_data_transform() {
                0xf59e0b
            } else {
                0x94a3b8
            },
            panel.brief_expanded,
            cx.listener(|app, _, _, cx| app.toggle_brief_expanded(cx)),
            || {
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .when_some(ticket.data_transform_config(), |body, dt| {
                        body.child(
                            div()
                                .p_2p5()
                                .rounded_md()
                                .bg(rgb(0x0f172a))
                                .border_1()
                                .border_color(rgba(0xf59e0b55))
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(0xfcd34d))
                                        .child("🔄 Data Transformation Configuration (dbt v2.0 + DuckDB)"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(0xcbd5e1))
                                        .child(format!(
                                            "Source (read-only): {}  •  dbt Project: {} (`{}`)",
                                            dt.data_source, dt.project_name, dt.dbt_project_dir
                                        )),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(0xcbd5e1))
                                        .child(format!(
                                            "Catalog: {} ({})  •  Lake Output: {}  •  Target: {}",
                                            dt.catalog_backend.short_label(),
                                            dt.catalog_name,
                                            dt.output_lake_dir,
                                            dt.dbt_target.label()
                                        )),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(0x94a3b8))
                                        .child(format!(
                                            "Kind: {}  •  Layer: {}  •  Materialization: {}  •  Tests: {}",
                                            dt.task_kind.label(),
                                            dt.layer.label(),
                                            dt.materialization.label(),
                                            if dt.required_tests.is_empty() {
                                                "none".to_string()
                                            } else {
                                                dt.required_tests.join(", ")
                                            }
                                        )),
                                ),
                        )
                    })
                    .when_some(ticket.coding_config(), |body, coding| {
                        let lang_label = coding
                            .effective_language()
                            .map(|l| l.label())
                            .unwrap_or("Auto-detect");
                        let repo_label = coding
                            .repo_url
                            .as_deref()
                            .filter(|s| !s.trim().is_empty())
                            .map(|u| match coding.branch.as_deref().filter(|b| !b.trim().is_empty()) {
                                Some(b) => format!("{u} (branch: {b})"),
                                None => u.to_string(),
                            })
                            .unwrap_or_else(|| "Local workspace".to_string());
                        let eval_label = if coding.run_all_tests {
                            match crate::coding::resolve_coding_test_command(
                                &ticket.workspace_dir,
                                coding,
                            ) {
                                Some(cmd) => format!("Runs all tests (`{cmd}`)"),
                                None => "Runs all tests (auto-discover)".to_string(),
                            }
                        } else {
                            "Standard review (test gate disabled)".to_string()
                        };
                        body.child(
                            div()
                                .p_2p5()
                                .rounded_md()
                                .bg(rgb(0x0f172a))
                                .border_1()
                                .border_color(rgba(0x10b98144))
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(0x6ee7b7))
                                        .child("💻 Coding Ticket Configuration"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(0xcbd5e1))
                                        .child(format!("Repository: {repo_label}")),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(0xcbd5e1))
                                        .child(format!(
                                            "Language: {lang_label}  •  Evaluation: {eval_label}"
                                        )),
                                ),
                        )
                    })
                    .when_some(ticket.research_config(), |body, research| {
                        let out_target = format!(
                            "{}/{}",
                            research.output_folder.trim_end_matches('/'),
                            research
                                .output_filename
                                .as_deref()
                                .unwrap_or("(auto-named from objective)")
                        );
                        let tmpl_label = match research.sample_template.as_ref() {
                            Some(t) if research.match_sample_format => format!(
                                "{} ({} headings • format matching ON)",
                                t.file_name,
                                t.outline_headings.len()
                            ),
                            Some(t) => format!("{} (attached • format matching OFF)", t.file_name),
                            None => "None".to_string(),
                        };
                        body.child(
                            div()
                                .p_2p5()
                                .rounded_md()
                                .bg(rgb(0x0f172a))
                                .border_1()
                                .border_color(rgba(0xa855f755))
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(0xd8b4fe))
                                        .child("🔬 Research Ticket Configuration (Agentic SAG v2)"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(0xcbd5e1))
                                        .child(format!(
                                            "Source Docs: {}  •  Output: {}",
                                            research.source_docs_subfolder, out_target
                                        )),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(0xcbd5e1))
                                        .child(format!(
                                            "Sample Template: {tmpl_label}  •  Min Quality: {}/100",
                                            research.min_quality_score
                                        )),
                                ),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0x94a3b8))
                                    .child("Task Description"),
                            )
                            .child(render_markdown(if ticket.description.is_empty() {
                                "_(No description provided)_"
                            } else {
                                &ticket.description
                            })),
                    )
                    .child(
                        div()
                            .pt_2()
                            .border_t_1()
                            .border_color(rgb(0x334155))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0x94a3b8))
                                    .child("Acceptance Criteria"),
                            )
                            .child(render_markdown(&ticket.acceptance_criteria)),
                    )
                    .into_any_element()
            },
        ))
        // 3. Installed Skills (click any chip to inspect rendered Markdown instructions)
        .when(!ticket.skills.is_empty(), |this| {
            let expanded_skill = panel
                .expanded_skill_id
                .as_deref()
                .and_then(|sid| ticket.skills.iter().find(|s| s.id == sid))
                .cloned();
            this.child(
                div()
                    .p_4()
                    .rounded_lg()
                    .bg(rgb(0x1e293b))
                    .border_1()
                    .border_color(rgb(0x334155))
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0xc4b5fd))
                                    .child(format!("Installed Agent Skills ({})", ticket.skills.len())),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(0x64748b))
                                    .child("Click a skill to inspect instructions"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_1p5()
                            .children(ticket.skills.iter().enumerate().map(|(ix, skill)| {
                                let sid = skill.id.clone();
                                let active = panel.expanded_skill_id.as_deref()
                                    == Some(skill.id.as_str());
                                let (bg, border, fg) =
                                    crate::ui::ticket_modal::skill_source_colors(&skill.source);
                                div()
                                    .id(("detail-skill-chip", ix))
                                    .px_2p5()
                                    .py_1()
                                    .rounded_md()
                                    .bg(bg)
                                    .border_1()
                                    .border_color(if active { rgb(0xf8fafc) } else { border })
                                    .cursor_pointer()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(fg)
                                    .child(format!(
                                        "{} {} ({})",
                                        skill.source.icon(),
                                        skill.name,
                                        skill.source.badge_label()
                                    ))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |app, _, _, cx| {
                                            cx.stop_propagation();
                                            app.toggle_detail_skill(sid.clone(), cx);
                                        }),
                                    )
                            })),
                    )
                    .when_some(expanded_skill, |d, skill| {
                        d.child(
                            div()
                                .p_3()
                                .rounded_md()
                                .bg(rgb(0x0f172a))
                                .border_1()
                                .border_color(rgb(0x334155))
                                .flex()
                                .flex_col()
                                .gap_1p5()
                                .when_some(
                                    skill.source.path().map(|p| p.display().to_string()),
                                    |b, p| {
                                        b.child(
                                            div()
                                                .text_xs()
                                                .text_color(rgb(0x64748b))
                                                .child(format!("Source: {p}")),
                                        )
                                    },
                                )
                                .when(!skill.resource_files.is_empty(), |b| {
                                    b.child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(0x7dd3fc))
                                            .child(format!(
                                                "Companion files: {}",
                                                skill.resource_files.join(", ")
                                            )),
                                    )
                                })
                                .child(render_markdown(&skill.content)),
                        )
                    }),
            )
        })
        // 4. Collapsible Latest Execution Plan
        .when_some(ticket.latest_plan.as_ref(), |this, plan| {
            let steps = count_plan_steps(plan);
            let badge = if steps > 0 {
                Some(format!("{steps} steps"))
            } else {
                None
            };
            let summary = summarize_one_line(plan, 96);
            this.child(collapsible_card(
                "plan-card",
                "Latest Execution Plan",
                badge,
                &summary,
                0x38bdf8,
                panel.plan_expanded,
                cx.listener(|app, _, _, cx| app.toggle_plan_expanded(cx)),
                || render_markdown(plan).into_any_element(),
            ))
        })
        // Collapsible Latest Gap Analysis
        .when_some(ticket.latest_gap_analysis.as_ref(), |this, gap| {
            let summary = summarize_one_line(gap, 96);
            this.child(collapsible_card(
                "gap-card",
                "Latest Gap Analysis",
                Some("Needs attention".to_string()),
                &summary,
                0xf59e0b,
                panel.gap_expanded,
                cx.listener(|app, _, _, cx| app.toggle_gap_expanded(cx)),
                || render_markdown(gap).into_any_element(),
            ))
        })
        // Recent Activity Preview (last 3 trace entries, collapsible)
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(0x94a3b8))
                                .child("Recent Activity"),
                        )
                        .child(
                            div()
                                .id("view-all-trace-link")
                                .text_xs()
                                .text_color(rgb(0x38bdf8))
                                .hover(|s| s.text_color(rgb(0x7dd3fc)))
                                .cursor_pointer()
                                .child(format!("View all {} events ->", ticket.trace.len()))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|app, _, _, cx| {
                                        cx.stop_propagation();
                                        app.set_detail_tab(DetailTab::Trace, cx);
                                    }),
                                ),
                        ),
                )
                .children(recent_traces.into_iter().map(|(ix, entry)| {
                    render_trace_card(
                        ix,
                        entry,
                        ticket.created_at_ms,
                        panel.expanded_traces.contains(&ix),
                        "recent-trace",
                        cx,
                    )
                })),
        )
        // Review Comments & Rework Controls
        .child(
            div()
                .p_4()
                .rounded_lg()
                .bg(rgb(0x1e293b))
                .border_1()
                .border_color(rgb(0x334155))
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(0xfbbf24))
                                .child(format!("Review Comments ({})", ticket.comments.len())),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x64748b))
                                .child("Fed into next execution run on rework"),
                        ),
                )
                .children(ticket.comments.iter().map(|c| {
                    div()
                        .p_3()
                        .rounded_md()
                        .bg(rgb(0x0f172a))
                        .border_1()
                        .border_color(rgb(0x334155))
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if c.author == "human" {
                                    rgb(0xfbbf24)
                                } else {
                                    rgb(0xc084fc)
                                })
                                .child(c.author.clone()),
                        )
                        .child(render_markdown(&c.body))
                }))
                .child(comment_input)
                .when_some(error, |this, err| {
                    this.child(div().text_xs().text_color(rgb(0xfca5a5)).child(err))
                })
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .justify_end()
                        .child(action_btn(
                            "add-comment-btn",
                            "Add Comment",
                            0x334155,
                            cx.listener(move |app, _, _, cx| {
                                app.submit_comment(&tid_comment, false, cx);
                            }),
                        ))
                        .child(action_btn(
                            "comment-and-redo-btn",
                            "Comment & Move to To-Do",
                            0xd97706,
                            cx.listener(move |app, _, _, cx| {
                                app.submit_comment(&tid_rework, true, cx);
                            }),
                        )),
                ),
        )
        )
        .child(render_vertical_scrollbar(
            "overview-sb",
            &panel.overview_scroll,
            cx,
        ))
}

fn render_memory_tab(panel: &DetailPanelState, cx: &mut Context<KanbanApp>) -> impl IntoElement {
    let view = panel.memory_view.as_ref();
    let scope = panel.memory_scope;

    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        // Toolbar: search + scope pills + refresh
        .child(
            div()
                .px_6()
                .py_3()
                .border_b_1()
                .border_color(rgb(0x1e293b))
                .flex()
                .flex_col()
                .gap_2p5()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().child(panel.memory_search_input.clone()))
                        .child(action_btn(
                            "ticket-mem-filter-btn",
                            "Filter",
                            0x0284c7,
                            cx.listener(|app, _, _, cx| {
                                app.refresh_ticket_memory(cx);
                            }),
                        ))
                        .child(action_btn(
                            "ticket-mem-refresh-btn",
                            if panel.memory_loading {
                                "Loading…"
                            } else {
                                "Refresh"
                            },
                            0x334155,
                            cx.listener(|app, _, _, cx| {
                                app.refresh_ticket_memory(cx);
                            }),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div().flex().items_center().gap_1p5().children(
                                TicketMemoryScope::ALL
                                    .into_iter()
                                    .enumerate()
                                    .map(|(i, s)| {
                                        let active = scope == s;
                                        div()
                                            .id(("ticket-mem-scope", i))
                                            .px_2p5()
                                            .py_1()
                                            .rounded_full()
                                            .bg(if active {
                                                rgba(0x22d3ee22)
                                            } else {
                                                rgb(0x1e293b)
                                            })
                                            .border_1()
                                            .border_color(if active {
                                                rgb(0x22d3ee)
                                            } else {
                                                rgb(0x334155)
                                            })
                                            .text_xs()
                                            .font_weight(if active {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .text_color(if active {
                                                rgb(0x67e8f9)
                                            } else {
                                                rgb(0x94a3b8)
                                            })
                                            .cursor_pointer()
                                            .child(s.label())
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |app, _, _, cx| {
                                                    cx.stop_propagation();
                                                    app.set_ticket_memory_scope(s, cx);
                                                }),
                                            )
                                    }),
                            ),
                        )
                        .when_some(view, |this, v| {
                            this.child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(0x64748b))
                                    .child(format!("{} • {}", v.ticket_group, v.workspace_group)),
                            )
                        }),
                ),
        )
        // Scrollable Memory Sections
        .child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(
                    div()
                        .id("ticket-memory-scroll-body")
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .overflow_y_scroll()
                        .track_scroll(&panel.memory_scroll)
                        .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                        .pl_6()
                        .pr_7()
                        .py_6()
                        .flex()
                        .flex_col()
                        .gap_4()
                        .when(view.is_none(), |this| {
                            this.child(
                                div()
                                    .p_4()
                                    .rounded_lg()
                                    .bg(rgb(0x1e293b))
                                    .border_1()
                                    .border_color(rgb(0x334155))
                                    .text_xs()
                                    .text_color(rgb(0x94a3b8))
                                    .child("Loading ticket memory from grit-core…"),
                            )
                        })
                        .when_some(view, |this, v| {
                            let show_ticket =
                                matches!(scope, TicketMemoryScope::All | TicketMemoryScope::Ticket);
                            let show_ws = matches!(
                                scope,
                                TicketMemoryScope::All | TicketMemoryScope::Workspace
                            );
                            let show_global =
                                matches!(scope, TicketMemoryScope::All | TicketMemoryScope::Global);
                            this.when(show_ticket, |el| {
                                el.child(render_ticket_memory_section(
                                    "Ticket Episodic Memory",
                                    &v.ticket_group,
                                    0xa78bfa,
                                    &v.ticket_items,
                                    &v.edges_by_node,
                                ))
                            })
                            .when(show_ws, |el| {
                                el.child(render_ticket_memory_section(
                                    "Workspace Knowledge",
                                    &v.workspace_group,
                                    0x34d399,
                                    &v.workspace_items,
                                    &v.edges_by_node,
                                ))
                            })
                            .when(show_global, |el| {
                                el.child(render_ticket_memory_section(
                                    "Global Rules & Lessons",
                                    "global",
                                    0x22d3ee,
                                    &v.global_items,
                                    &v.edges_by_node,
                                ))
                            })
                        }),
                )
                .child(render_vertical_scrollbar(
                    "ticket-memory-sb",
                    &panel.memory_scroll,
                    cx,
                )),
        )
}

fn render_ticket_memory_section(
    heading: &'static str,
    group_label: &str,
    accent_hex: u32,
    items: &[MemoryItemView],
    edges_by_node: &std::collections::HashMap<uuid::Uuid, Vec<MemoryEdgeView>>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div().flex().items_center().justify_between().child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(accent_hex))
                            .child(format!("{heading} ({})", items.len())),
                    )
                    .child(
                        div()
                            .px_1p5()
                            .py_0p5()
                            .rounded_sm()
                            .bg(rgb(0x1e293b))
                            .text_xs()
                            .text_color(rgb(0x64748b))
                            .child(group_label.to_string()),
                    ),
            ),
        )
        .when(items.is_empty(), |this| {
            this.child(
                div()
                    .p_3()
                    .rounded_md()
                    .bg(rgb(0x1e293b))
                    .border_1()
                    .border_color(rgb(0x334155))
                    .text_xs()
                    .text_color(rgb(0x64748b))
                    .child("No memory items in this scope yet."),
            )
        })
        .children(items.iter().map(|item| {
            let kind_color = item_kind_hex(&item.kind);
            let edges = edges_by_node
                .get(&item.id)
                .map(|v| v.as_slice())
                .unwrap_or(&[]);
            div()
                .p_3()
                .rounded_lg()
                .bg(rgb(0x1e293b))
                .border_1()
                .border_color(if item.active {
                    rgb(0x334155)
                } else {
                    rgb(0x92400e)
                })
                .flex()
                .flex_col()
                .gap_1p5()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .px_1p5()
                                .py_0p5()
                                .rounded_sm()
                                .bg(rgb(kind_color))
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(0x020617))
                                .child(item.kind.label().to_string()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(0xf8fafc))
                                .child(item.title.clone()),
                        )
                        .when(!item.active, |el| {
                            el.child(
                                div()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded_sm()
                                    .bg(rgba(0xfbbf2422))
                                    .text_xs()
                                    .text_color(rgb(0xfde68a))
                                    .child("SUPERSEDED"),
                            )
                        }),
                )
                .child(render_markdown(&item.content))
                .when(!edges.is_empty(), |el| {
                    el.child(
                        div()
                            .pt_1p5()
                            .border_t_1()
                            .border_color(rgb(0x334155))
                            .flex()
                            .flex_wrap()
                            .gap_1p5()
                            .children(edges.iter().take(6).map(|e| {
                                let rc = edge_rel_hex(&e.rel);
                                div()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded_sm()
                                    .bg(rgb(0x0f172a))
                                    .border_1()
                                    .border_color(rgb(rc))
                                    .text_xs()
                                    .text_color(rgb(0xcbd5e1))
                                    .child(format!(
                                        "{} -> {}{}",
                                        e.rel,
                                        e.dst_label,
                                        if e.is_active() { "" } else { " (invalidated)" }
                                    ))
                            })),
                    )
                })
        }))
}

fn render_trace_tab(
    panel: &DetailPanelState,
    ticket: &Ticket,
    cx: &mut Context<KanbanApp>,
) -> impl IntoElement {
    let filtered: Vec<(usize, &TraceEntry)> = ticket
        .trace
        .iter()
        .enumerate()
        .filter(|(_, e)| panel.trace_filter.matches(&e.kind))
        .collect();
    let total_visible = filtered.len();
    let all_expanded = total_visible > 0
        && filtered
            .iter()
            .all(|(ix, _)| panel.expanded_traces.contains(ix));

    let show_tests_filter = ticket.is_coding()
        || panel.trace_filter == TraceFilter::Tests
        || ticket
            .trace
            .iter()
            .any(|e| matches!(e.kind, TraceKind::TestRun));
    let show_sag2_filter = ticket.is_research()
        || panel.trace_filter == TraceFilter::SagSearch
        || ticket
            .trace
            .iter()
            .any(|e| matches!(e.kind, TraceKind::SagSearch));
    let show_dbt_filter = ticket.is_data_transform()
        || panel.trace_filter == TraceFilter::DataTransform
        || ticket
            .trace
            .iter()
            .any(|e| matches!(e.kind, TraceKind::DataTransform));

    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        // Filter & Expand/Collapse toolbar
        .child(
            div()
                .px_6()
                .py_2p5()
                .border_b_1()
                .border_color(rgb(0x1e293b))
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(div().flex().items_center().gap_1p5().children(
                    TraceFilter::ALL
                        .into_iter()
                        .filter(|f| *f != TraceFilter::Tests || show_tests_filter)
                        .filter(|f| *f != TraceFilter::SagSearch || show_sag2_filter)
                        .filter(|f| *f != TraceFilter::DataTransform || show_dbt_filter)
                        .enumerate()
                        .map(|(i, f)| {
                        let active = panel.trace_filter == f;
                        div()
                            .id(("trace-filter", i))
                            .px_2p5()
                            .py_1()
                            .rounded_full()
                            .bg(if active {
                                rgba(0x38bdf822)
                            } else {
                                rgb(0x1e293b)
                            })
                            .border_1()
                            .border_color(if active { rgb(0x38bdf8) } else { rgb(0x334155) })
                            .text_xs()
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if active { rgb(0x7dd3fc) } else { rgb(0x94a3b8) })
                            .cursor_pointer()
                            .child(f.label())
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |app, _, _, cx| {
                                    cx.stop_propagation();
                                    app.set_trace_filter(f, cx);
                                }),
                            )
                    }),
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x64748b))
                                .child(format!("{total_visible} shown")),
                        )
                        .child(action_btn(
                            "toggle-all-traces-btn",
                            if all_expanded {
                                "Collapse All"
                            } else {
                                "Expand All"
                            },
                            0x334155,
                            cx.listener(move |app, _, _, cx| {
                                if all_expanded {
                                    app.collapse_all_traces(cx);
                                } else {
                                    app.expand_all_traces(cx);
                                }
                            }),
                        )),
                ),
        )
        // Scrollable Trace List
        .child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(
                    div()
                        .id("trace-scroll-body")
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .overflow_y_scroll()
                        .track_scroll(&panel.trace_scroll)
                        .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                        .pl_6()
                        .pr_7()
                        .py_6()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .when(filtered.is_empty(), |this| {
                            this.child(
                                div()
                                    .p_6()
                                    .rounded_lg()
                                    .bg(rgb(0x1e293b))
                                    .border_1()
                                    .border_color(rgb(0x334155))
                                    .text_xs()
                                    .text_color(rgb(0x94a3b8))
                                    .child("No trace entries match this filter."),
                            )
                        })
                        .children(filtered.into_iter().map(|(ix, entry)| {
                            render_trace_card(
                                ix,
                                entry,
                                ticket.created_at_ms,
                                panel.expanded_traces.contains(&ix),
                                "trace-row",
                                cx,
                            )
                        })),
                )
                .child(render_vertical_scrollbar(
                    "trace-sb",
                    &panel.trace_scroll,
                    cx,
                )),
        )
}

fn render_chat_tab(
    panel: &DetailPanelState,
    ticket: &Ticket,
    chat_busy: bool,
    cx: &mut Context<KanbanApp>,
) -> impl IntoElement {
    let tid_send = ticket.id.clone();
    let chat_input = panel.chat_input.clone();
    let chat_error = panel.chat_error.clone();

    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        // Info strip
        .child(
            div()
                .px_6()
                .py_2()
                .bg(rgba(0x38bdf811))
                .border_b_1()
                .border_color(rgb(0x1e293b))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(0x94a3b8))
                        .child("Chat directly with the agent using this ticket's conversation history & workspace — without moving it to To-Do."),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(ticket.column.accent_hex()))
                        .child(format!("Stays in {}", ticket.column.label())),
                ),
        )
        // Scrollable chat messages
        .child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(
                    div()
                        .id("chat-scroll-body")
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .overflow_y_scroll()
                        .track_scroll(&panel.chat_scroll)
                        .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                        .pl_6()
                        .pr_7()
                        .pt_6()
                        .pb_10()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .when(ticket.chat_history.is_empty() && !chat_busy, |this| {
                            this.child(
                                div()
                                    .flex_shrink_0()
                                    .p_5()
                                    .rounded_lg()
                                    .bg(rgb(0x1e293b))
                                    .border_1()
                                    .border_color(rgb(0x334155))
                                    .flex()
                                    .flex_col()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(0xf1f5f9))
                                            .child("Start a conversation about this ticket"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(0x94a3b8))
                                            .child("Ask why a decision was made, inspect workspace files or diffs, clarify acceptance criteria, or discuss next steps. The agent stays read-only unless you explicitly ask it to edit files."),
                                    ),
                            )
                        })
                        .children(ticket.chat_history.iter().enumerate().map(|(ix, msg)| {
                            let is_user = msg.role == ChatRole::User;
                            let msg_id = msg.id.clone();
                            let tools_expanded = panel.expanded_chat_tools.contains(&msg.id);
                            let tool_count = msg.tool_summary.len();

                            div()
                                .id(("chat-msg", ix))
                                .w_full()
                                .flex_shrink_0()
                                .flex()
                                .justify_start()
                                .when(is_user, |this| this.justify_end())
                                .child(
                                    div()
                                        .w(if is_user { px(640.0) } else { px(780.0) })
                                        .max_w_full()
                                        .p_3p5()
                                        .rounded_lg()
                                        .bg(if is_user {
                                            rgba(0x0284c722)
                                        } else {
                                            rgb(0x1e293b)
                                        })
                                        .border_1()
                                        .border_color(if is_user {
                                            rgb(0x0284c7)
                                        } else {
                                            rgb(0x334155)
                                        })
                                        .flex()
                                        .flex_col()
                                        .gap_2()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(FontWeight::BOLD)
                                                        .text_color(if is_user {
                                                            rgb(0x7dd3fc)
                                                        } else {
                                                            rgb(0x34d399)
                                                        })
                                                        .child(if is_user { "You" } else { "Agent" }),
                                                )
                                                .when(tool_count > 0, |this| {
                                                    this.child(
                                                        div()
                                                            .id(("chat-tools-toggle", ix))
                                                            .px_2()
                                                            .py_0p5()
                                                            .rounded_sm()
                                                            .bg(rgb(0x0f172a))
                                                            .border_1()
                                                            .border_color(rgb(0x334155))
                                                            .text_xs()
                                                            .text_color(rgb(0x94a3b8))
                                                            .hover(|s| s.text_color(rgb(0xf1f5f9)))
                                                            .cursor_pointer()
                                                            .child(format!(
                                                                "{} {} workspace cmd{}",
                                                                if tools_expanded { "▾" } else { "▸" },
                                                                tool_count,
                                                                if tool_count == 1 { "" } else { "s" }
                                                            ))
                                                            .on_mouse_down(
                                                                MouseButton::Left,
                                                                cx.listener(move |app, _, _, cx| {
                                                                    cx.stop_propagation();
                                                                    app.toggle_chat_tools(
                                                                        msg_id.clone(),
                                                                        cx,
                                                                    );
                                                                }),
                                                            ),
                                                    )
                                                }),
                                        )
                                        .when(tool_count > 0 && tools_expanded, |this| {
                                            this.child(
                                                div()
                                                    .p_2()
                                                    .rounded_md()
                                                    .bg(rgb(0x020617))
                                                    .border_1()
                                                    .border_color(rgb(0x1e293b))
                                                    .flex()
                                                    .flex_col()
                                                    .gap_1()
                                                    .children(msg.tool_summary.iter().map(|line| {
                                                        div()
                                                            .text_xs()
                                                            .text_color(rgb(0x93c5fd))
                                                            .child(render_inline_markdown(line))
                                                    })),
                                            )
                                        })
                                        .child(render_markdown(&msg.content)),
                                )
                        }))
                        .when(chat_busy, |this| {
                            this.child(
                                div()
                                    .flex_shrink_0()
                                    .px_3p5()
                                    .py_2p5()
                                    .rounded_lg()
                                    .bg(rgba(0x38bdf81a))
                                    .border_1()
                                    .border_color(rgb(0x38bdf8))
                                    .text_xs()
                                    .text_color(rgb(0x7dd3fc))
                                    .child("● Agent is inspecting workspace & thinking…"),
                            )
                        })
                        .child(div().h(px(16.0)).flex_shrink_0()),
                )
                .child(render_vertical_scrollbar(
                    "chat-sb",
                    &panel.chat_scroll,
                    cx,
                )),
        )
        // Sticky Chat Composer
        .child(
            div()
                .flex_shrink_0()
                .occlude()
                .px_6()
                .py_3p5()
                .bg(rgb(0x0b1222))
                .border_t_1()
                .border_color(rgb(0x1e293b))
                .flex()
                .flex_col()
                .gap_2()
                .when_some(chat_error, |this, err| {
                    this.child(div().text_xs().text_color(rgb(0xfca5a5)).child(err))
                })
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap_2p5()
                        .child(div().flex_1().min_w_0().child(chat_input))
                        .child(if chat_busy {
                            div()
                                .px_4()
                                .py_2()
                                .rounded_md()
                                .bg(rgb(0x1e293b))
                                .border_1()
                                .border_color(rgb(0x334155))
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(0x64748b))
                                .child("Sending…")
                                .into_any_element()
                        } else {
                            action_btn(
                                "send-chat-btn",
                                "Send",
                                0x0284c7,
                                cx.listener(move |app, _, _, cx| {
                                    app.submit_chat_message(&tid_send, cx);
                                }),
                            )
                            .into_any_element()
                        }),
                ),
        )
}

fn render_trace_card(
    ix: usize,
    entry: &TraceEntry,
    origin_ms: u64,
    expanded: bool,
    id_prefix: &'static str,
    cx: &mut Context<KanbanApp>,
) -> impl IntoElement {
    let badge_color = rgb(entry.kind.badge_hex());
    let has_detail = !entry.detail.trim().is_empty();
    let one_line = if has_detail {
        summarize_one_line(&entry.detail, 88)
    } else {
        String::new()
    };
    let offset_ms = entry.timestamp_ms.saturating_sub(origin_ms);
    let offset_label = format!("+{}", format_duration_ms(offset_ms));

    div()
        .id((id_prefix, ix))
        .w_full()
        .rounded_lg()
        .bg(rgb(0x1e293b))
        .border_1()
        .border_color(if expanded {
            rgb(0x475569)
        } else {
            rgb(0x334155)
        })
        .flex()
        .flex_col()
        // Compact 1-line clickable header
        .child(
            div()
                .id(("trace-hdr", ix))
                .px_3()
                .py_2()
                .hover(|s| s.bg(rgb(0x263449)))
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |app, _, _, cx| {
                        cx.stop_propagation();
                        app.toggle_trace_row(ix, cx);
                    }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap_2()
                        .overflow_hidden()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x94a3b8))
                                .child(if !has_detail {
                                    "•"
                                } else if expanded {
                                    "▾"
                                } else {
                                    "▸"
                                }),
                        )
                        .child(
                            div()
                                .px_1p5()
                                .py_0p5()
                                .rounded_sm()
                                .bg(rgb(0x0f172a))
                                .border_1()
                                .border_color(badge_color)
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(badge_color)
                                .child(entry.kind.label()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(0xf1f5f9))
                                .child(entry.title.clone()),
                        )
                        .when(!expanded && !one_line.is_empty(), |this| {
                            this.child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_xs()
                                    .text_color(rgb(0x94a3b8))
                                    .child(format!("— {one_line}")),
                            )
                        }),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_xs()
                        .text_color(rgb(0x64748b))
                        .child(format!("{offset_label} • i{}", entry.iteration)),
                ),
        )
        // Expanded Body (Markdown or Terminal Code Box)
        .when(expanded && has_detail, |this| {
            this.child(
                div()
                    .px_3p5()
                    .py_3()
                    .border_t_1()
                    .border_color(rgb(0x334155))
                    .bg(rgb(0x0f172a))
                    .rounded_b_lg()
                    .child(match entry.kind {
                        TraceKind::ToolCall => {
                            render_code_box(Some("bash"), &entry.detail).into_any_element()
                        }
                        TraceKind::ToolOutput => {
                            render_code_box(Some("output"), &entry.detail).into_any_element()
                        }
                        TraceKind::TestRun => div()
                            .id(("test-trace-output", ix))
                            .max_h(px(320.0))
                            .overflow_y_scroll()
                            .child(render_code_box(Some("tests"), &entry.detail))
                            .into_any_element(),
                        _ => render_markdown(&entry.detail).into_any_element(),
                    }),
            )
        })
}

fn render_data_transform_workbench(
    panel: &DetailPanelState,
    ticket: &Ticket,
    cx: &mut Context<KanbanApp>,
) -> impl IntoElement {
    let dt_cfg = ticket.data_transform.clone().unwrap_or_default();
    let dbt_files = crate::data_transform::list_dbt_workspace_files(&ticket.workspace_dir, &dt_cfg);
    let metrics = ticket.latest_data_transform_metrics.as_ref();
    let tid_save = ticket.id.clone();
    let tid_rerun_dbt = ticket.id.clone();
    let tid_rerun_agent = ticket.id.clone();
    let ws_for_files = ticket.workspace_dir.clone();

    let is_dirty = panel.editing_file_rel_path.is_some()
        && panel.file_editor_input.read(cx).text() != panel.file_editor_original;
    let busy = panel.dbt_rerun_busy;

    let config_files: Vec<_> = dbt_files
        .iter()
        .filter(|f| f.kind == crate::data_transform::DbtProjectFileKind::ConfigAndPolicy)
        .cloned()
        .collect();
    let yaml_files: Vec<_> = dbt_files
        .iter()
        .filter(|f| f.kind == crate::data_transform::DbtProjectFileKind::YamlSourceOrTest)
        .cloned()
        .collect();
    let sql_files: Vec<_> = dbt_files
        .iter()
        .filter(|f| f.kind == crate::data_transform::DbtProjectFileKind::SqlModel)
        .cloned()
        .collect();

    div()
        .flex_shrink_0()
        .p_4()
        .rounded_lg()
        .bg(rgb(0x1e293b))
        .border_1()
        .border_color(rgba(0xf59e0b66))
        .flex()
        .flex_col()
        .gap_3()
        // Header + Verification Badges
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(0xfcd34d))
                        .child("🔄 dbt v2.0 Verification, Lineage & Config Editor"),
                )
                .when_some(metrics, |row, m| {
                    let ok = m.all_checks_passed();
                    row.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .px_2()
                                    .py_0p5()
                                    .rounded_sm()
                                    .bg(if ok { rgba(0x10b98122) } else { rgba(0xef444422) })
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if ok { rgb(0x6ee7b7) } else { rgb(0xfca5a5) })
                                    .child(if ok {
                                        format!(
                                            "✓ dbt {} PASS ({} models, {} tests)",
                                            m.target_executed, m.models_built, m.tests_passed
                                        )
                                    } else {
                                        format!(
                                            "✗ dbt {} FAIL ({} err)",
                                            m.target_executed, m.tests_failed
                                        )
                                    }),
                            ),
                    )
                }),
        )
        // Metrics & Lineage summary
        .when_some(metrics, |card, m| {
            let stages_line = format!(
                "Parse: {}  •  Compile: {}  •  Build: {}  •  dbt: {}  •  DuckDB: {}",
                if m.parse_passed { "✓" } else { "✗" },
                if m.compile_passed { "✓" } else { "✗" },
                if m.build_passed { "✓" } else { "✗" },
                m.dbt_version.as_deref().unwrap_or("—"),
                m.duckdb_version.as_deref().unwrap_or("—"),
            );
            card.child(
                div()
                    .p_2p5()
                    .rounded_md()
                    .bg(rgb(0x0f172a))
                    .border_1()
                    .border_color(rgb(0x334155))
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(div().text_xs().text_color(rgb(0xcbd5e1)).child(stages_line))
                    .when(!m.policy_gate_reasons.is_empty(), |box_d| {
                        box_d.child(
                            div()
                                .px_2()
                                .py_1()
                                .rounded_sm()
                                .bg(rgba(0xf59e0b22))
                                .text_xs()
                                .text_color(rgb(0xfde68a))
                                .child(format!(
                                    "🛡 Policy Gate: {}",
                                    m.policy_gate_reasons.join(" | ")
                                )),
                        )
                    })
                    .when(!m.lineage_edges.is_empty(), |box_d| {
                        let lineage_preview = m
                            .lineage_edges
                            .iter()
                            .take(8)
                            .map(|e| format!("{} → {}", e.upstream, e.downstream))
                            .collect::<Vec<_>>()
                            .join("   |   ");
                        box_d.child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x7dd3fc))
                                .child(format!("DAG Lineage: {lineage_preview}")),
                        )
                    })
                    .when(!m.output_parquet_files.is_empty(), |box_d| {
                        box_d.child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x6ee7b7))
                                .child(format!(
                                    "Parquet Outputs ({}): {}",
                                    m.output_parquet_files.len(),
                                    m.output_parquet_files
                                        .iter()
                                        .take(6)
                                        .cloned()
                                        .collect::<Vec<_>>()
                                        .join(", ")
                                )),
                        )
                    })
                    .when_some(m.output_persistence_warning.clone(), |box_d, warn| {
                        box_d.child(
                            div()
                                .px_2()
                                .py_1()
                                .rounded_sm()
                                .bg(rgba(0xf59e0b22))
                                .border_1()
                                .border_color(rgba(0xf59e0b66))
                                .text_xs()
                                .text_color(rgb(0xfde68a))
                                .child(format!("⚠ Persistence Warning: {warn}")),
                        )
                    })
                    .when_some(m.inline_error_summary.clone(), |box_d, err_lines| {
                        box_d.child(
                            div()
                                .px_2()
                                .py_1p5()
                                .rounded_sm()
                                .bg(rgba(0xef444422))
                                .border_1()
                                .border_color(rgba(0xef444466))
                                .text_xs()
                                .text_color(rgb(0xfca5a5))
                                .child(format!("dbt Error Details:\n{err_lines}")),
                        )
                    })
                    .when_some(m.audit_log_ref.clone(), |box_d, audit_ref| {
                        box_d.child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x94a3b8))
                                .child(format!("Audit Journal: {audit_ref}")),
                        )
                    }),
            )
        })
        // Data Output Preview (row counts + sample rows from materialized Parquet)
        .when_some(
            metrics.filter(|m| !m.model_previews.is_empty()),
            |card, m| {
                card.child(
                    div()
                        .p_2p5()
                        .rounded_md()
                        .bg(rgb(0x0f172a))
                        .border_1()
                        .border_color(rgba(0x10b98155))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(0x6ee7b7))
                                .child(format!(
                                    "📊 Data Output Preview ({} materialized model(s))",
                                    m.model_previews.len()
                                )),
                        )
                        .children(m.model_previews.iter().map(|mp| {
                            let header = mp.columns.join(" | ");
                            div()
                                .p_2()
                                .rounded_sm()
                                .bg(rgb(0x020617))
                                .border_1()
                                .border_color(rgb(0x1e293b))
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(0xf8fafc))
                                        .child(format!(
                                            "{} — {} rows ({})",
                                            mp.model_name, mp.row_count, mp.source_path
                                        )),
                                )
                                .when(!header.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(0x7dd3fc))
                                            .child(header),
                                    )
                                })
                                .children(mp.sample_rows.iter().map(|r| {
                                    div()
                                        .text_xs()
                                        .text_color(rgb(0xcbd5e1))
                                        .child(r.join(" | "))
                                }))
                        })),
                )
            },
        )
        // File Browser: Config & Policy, YAML Sources & Tests, SQL Models
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(0xe2e8f0))
                        .child(format!(
                            "📁 dbt Config, YAML & SQL Files ({}) — click any file to review, edit & rerun",
                            dbt_files.len()
                        )),
                )
                .when(dbt_files.is_empty(), |d| {
                    d.child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x64748b))
                            .child("No dbt config/YAML/SQL files generated yet."),
                    )
                })
                .when(!config_files.is_empty(), |d| {
                    d.child(render_dbt_file_chip_group(
                        "Config & Policy",
                        &config_files,
                        panel.editing_file_rel_path.as_deref(),
                        &dt_cfg.human_edited_files,
                        &ws_for_files,
                        0xf59e0b,
                        cx,
                    ))
                })
                .when(!yaml_files.is_empty(), |d| {
                    d.child(render_dbt_file_chip_group(
                        "YAML Sources & Tests",
                        &yaml_files,
                        panel.editing_file_rel_path.as_deref(),
                        &dt_cfg.human_edited_files,
                        &ws_for_files,
                        0xa855f7,
                        cx,
                    ))
                })
                .when(!sql_files.is_empty(), |d| {
                    d.child(render_dbt_file_chip_group(
                        "SQL Models",
                        &sql_files,
                        panel.editing_file_rel_path.as_deref(),
                        &dt_cfg.human_edited_files,
                        &ws_for_files,
                        0x38bdf8,
                        cx,
                    ))
                }),
        )
        // In-App Editable File Editor (with YAML Lint, Diff vs Agent, and Human-Edited Lock)
        .when_some(panel.editing_file_rel_path.clone(), |card, rel_path| {
            let current_text = panel.file_editor_input.read(cx).text();
            let lint_issues = crate::data_transform::lint_dbt_file(&rel_path, &current_text);
            let is_locked = dt_cfg.human_edited_files.iter().any(|p| p == &rel_path);
            let agent_baseline = dt_cfg.agent_file_snapshots.get(&rel_path).cloned();
            let show_diff = panel.file_editor_show_diff;
            let tid_lock = ticket.id.clone();
            let rel_lock = rel_path.clone();
            let diff_lines = if show_diff {
                agent_baseline
                    .as_deref()
                    .map(|orig| crate::data_transform::compute_simple_diff(orig, &current_text))
                    .unwrap_or_default()
            } else {
                Vec::new()
            };

            card.child(
                div()
                    .p_3()
                    .rounded_md()
                    .bg(rgb(0x0f172a))
                    .border_1()
                    .border_color(if is_dirty { rgb(0xf59e0b) } else { rgb(0x334155) })
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(0xf8fafc))
                                            .child(format!("Editing: {rel_path}")),
                                    )
                                    .when(is_dirty, |r| {
                                        r.child(
                                            div()
                                                .px_1p5()
                                                .py_0p5()
                                                .rounded_sm()
                                                .bg(rgba(0xf59e0b22))
                                                .text_xs()
                                                .text_color(rgb(0xfcd34d))
                                                .child("● Unsaved changes"),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_1p5()
                                    .child(action_btn(
                                        "dt-editor-lock-btn",
                                        if is_locked { "🔒 Locked" } else { "🔓 Unlock" },
                                        if is_locked { 0xb45309 } else { 0x334155 },
                                        cx.listener(move |app, _, _, cx| {
                                            app.toggle_human_file_lock(
                                                tid_lock.clone(),
                                                rel_lock.clone(),
                                                cx,
                                            );
                                        }),
                                    ))
                                    .when(agent_baseline.is_some(), |r| {
                                        r.child(action_btn(
                                            "dt-editor-diff-btn",
                                            if show_diff { "✎ Edit" } else { "± Diff" },
                                            0x334155,
                                            cx.listener(|app, _, _, cx| {
                                                app.toggle_detail_file_diff(cx);
                                            }),
                                        ))
                                    })
                                    .child(action_btn(
                                        "dt-editor-save-btn",
                                        "💾 Save",
                                        0x0284c7,
                                        cx.listener(move |app, _, _, cx| {
                                            app.save_detail_file_edits(tid_save.clone(), cx);
                                        }),
                                    ))
                                    .child(action_btn(
                                        "dt-editor-revert-btn",
                                        "↩ Revert",
                                        0x334155,
                                        cx.listener(|app, _, _, cx| {
                                            app.revert_detail_file_edits(cx);
                                        }),
                                    ))
                                    .child(action_btn(
                                        "dt-editor-rerun-dbt-btn",
                                        if busy {
                                            "Running dbt…"
                                        } else {
                                            "▶ Save & Rerun dbt Build"
                                        },
                                        0x059669,
                                        cx.listener(move |app, _, _, cx| {
                                            app.save_and_rerun_dbt_build(
                                                tid_rerun_dbt.clone(),
                                                false,
                                                cx,
                                            );
                                        }),
                                    ))
                                    .child(action_btn(
                                        "dt-editor-rerun-agent-btn",
                                        "🔁 Save & Rerun Agent -> To-Do",
                                        0x6d28d9,
                                        cx.listener(move |app, _, _, cx| {
                                            app.save_and_rerun_agent_with_edits(
                                                tid_rerun_agent.clone(),
                                                cx,
                                            );
                                        }),
                                    )),
                            ),
                    )
                    .when(show_diff && agent_baseline.is_some(), |ed| {
                        ed.child(
                            div()
                                .p_2()
                                .rounded_sm()
                                .bg(rgb(0x020617))
                                .border_1()
                                .border_color(rgb(0x1e293b))
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .children(diff_lines.into_iter().take(120).map(|(sig, line)| {
                                    let (bg, fg) = match sig {
                                        '+' => (rgba(0x10b98122), rgb(0x6ee7b7)),
                                        '-' => (rgba(0xef444422), rgb(0xfca5a5)),
                                        _ => (rgba(0x00000000), rgb(0x94a3b8)),
                                    };
                                    div()
                                        .px_1()
                                        .bg(bg)
                                        .text_xs()
                                        .text_color(fg)
                                        .child(format!("{sig} {line}"))
                                })),
                        )
                    })
                    .when(!show_diff || agent_baseline.is_none(), |ed| {
                        ed.child(
                            div()
                                .on_scroll(|_, _, cx| cx.stop_propagation())
                                .child(panel.file_editor_input.clone()),
                        )
                    })
                    .when(!lint_issues.is_empty(), |ed| {
                        ed.child(
                            div()
                                .p_2()
                                .rounded_sm()
                                .bg(rgba(0xf59e0b18))
                                .border_1()
                                .border_color(rgba(0xf59e0b55))
                                .flex()
                                .flex_col()
                                .gap_1()
                                .children(lint_issues.into_iter().take(6).map(|issue| {
                                    div()
                                        .text_xs()
                                        .text_color(if issue.is_error {
                                            rgb(0xfca5a5)
                                        } else {
                                            rgb(0xfde68a)
                                        })
                                        .child(format!(
                                            "{} Line {}: {}",
                                            if issue.is_error { "✗" } else { "⚠" },
                                            issue.line,
                                            issue.message
                                        ))
                                })),
                        )
                    }),
            )
        })
        .when_some(panel.file_editor_notice.clone(), |d, note| {
            d.child(div().text_xs().text_color(rgb(0x6ee7b7)).child(note))
        })
        .when_some(panel.file_editor_error.clone(), |d, err| {
            d.child(
                div()
                    .p_2()
                    .rounded_sm()
                    .bg(rgba(0xef44441a))
                    .border_1()
                    .border_color(rgba(0xef444455))
                    .text_xs()
                    .text_color(rgb(0xfca5a5))
                    .child(err),
            )
        })
}

fn render_dbt_file_chip_group(
    title: &'static str,
    files: &[crate::data_transform::DbtProjectFile],
    active_rel_path: Option<&str>,
    human_edited_files: &[String],
    workspace_dir: &std::path::Path,
    accent_hex: u32,
    cx: &mut Context<KanbanApp>,
) -> impl IntoElement {
    let ws = workspace_dir.to_path_buf();
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_xs().text_color(rgb(0x94a3b8)).child(title))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_1p5()
                .children(files.iter().enumerate().map(|(ix, file)| {
                    let is_open = active_rel_path == Some(file.rel_path.as_str());
                    let is_locked = human_edited_files.iter().any(|p| p == &file.rel_path);
                    let rel = file.rel_path.clone();
                    let ws_click = ws.clone();
                    let label = if is_locked {
                        format!("🔒 {}", file.display_name)
                    } else {
                        file.display_name.clone()
                    };
                    div()
                        .id(gpui::SharedString::from(format!("dbt-file-{title}-{ix}")))
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(if is_open { rgb(0x334155) } else { rgb(0x0f172a) })
                        .border_1()
                        .border_color(if is_open {
                            rgb(accent_hex)
                        } else if is_locked {
                            rgba(0xf59e0b88)
                        } else {
                            rgb(0x334155)
                        })
                        .hover(|s| s.border_color(rgb(accent_hex)))
                        .text_xs()
                        .text_color(if is_open {
                            rgb(0xf8fafc)
                        } else {
                            rgb(0xcbd5e1)
                        })
                        .cursor_pointer()
                        .child(label)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |app, _, _, cx| {
                                cx.stop_propagation();
                                app.open_detail_file_editor(ws_click.clone(), rel.clone(), cx);
                            }),
                        )
                })),
        )
}

fn render_live_pipeline_stepper(
    active: RunStage,
    stage_detail: Option<&str>,
    is_research: bool,
    is_data_transform: bool,
    show_clone: bool,
    show_tests: bool,
) -> impl IntoElement {
    let mut steps: Vec<(usize, &'static str)> = Vec::with_capacity(6);
    if is_research {
        steps.push((RunStage::Ingesting.step_index(), "Ingest"));
        steps.push((RunStage::Planning.step_index(), "Plan"));
        steps.push((RunStage::Retrieving.step_index(), "Retrieve"));
        steps.push((RunStage::Drafting.step_index(), "Write"));
        steps.push((RunStage::SelfReviewing.step_index(), "Evaluate"));
        steps.push((RunStage::AgentReviewing.step_index(), "Review"));
    } else if is_data_transform {
        steps.push((RunStage::Installing.step_index(), "Install"));
        steps.push((RunStage::Discovering.step_index(), "Discover"));
        steps.push((RunStage::Generating.step_index(), "Generate"));
        steps.push((RunStage::Compiling.step_index(), "Compile"));
        steps.push((RunStage::AgentReviewing.step_index(), "Review"));
    } else {
        if show_clone {
            steps.push((RunStage::Cloning.step_index(), "Clone"));
        }
        steps.push((RunStage::Planning.step_index(), "Plan"));
        steps.push((RunStage::Executing.step_index(), "Execute"));
        if show_tests {
            steps.push((RunStage::Testing.step_index(), "Tests"));
        }
        steps.push((RunStage::SelfReviewing.step_index(), "Self-Review"));
        steps.push((RunStage::AgentReviewing.step_index(), "Review"));
    }

    let active_idx = active.step_index();
    let total = steps.len();
    let right_label = match stage_detail {
        Some(d) if !d.is_empty() => format!("{} • {d}", active.label()),
        _ => active.label().to_string(),
    };

    div()
        .w_full()
        .px_3()
        .py_2()
        .rounded_md()
        .bg(rgb(0x0b1222))
        .border_1()
        .border_color(rgba(0x38bdf855))
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1p5()
                .children(steps.into_iter().enumerate().flat_map(|(pos, (step_ix, label))| {
                    let is_done = step_ix < active_idx;
                    let is_active = step_ix == active_idx;
                    let (bg, border, fg, prefix) = if is_done {
                        (
                            rgba(0x10b98122),
                            rgba(0x10b98166),
                            rgb(0x6ee7b7),
                            "✓ ",
                        )
                    } else if is_active {
                        (
                            rgba(0x38bdf828),
                            rgb(0x38bdf8),
                            rgb(0x7dd3fc),
                            "● ",
                        )
                    } else {
                        (rgb(0x1e293b), rgb(0x334155), rgb(0x64748b), "")
                    };
                    let mut els: Vec<AnyElement> = Vec::with_capacity(2);
                    els.push(
                        div()
                            .px_2()
                            .py_0p5()
                            .rounded_full()
                            .bg(bg)
                            .border_1()
                            .border_color(border)
                            .text_xs()
                            .font_weight(if is_active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(fg)
                            .child(format!("{prefix}{label}"))
                            .into_any_element(),
                    );
                    if pos + 1 < total {
                        els.push(
                            div()
                                .text_xs()
                                .text_color(rgb(0x475569))
                                .child("→")
                                .into_any_element(),
                        );
                    }
                    els
                })),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(0x7dd3fc))
                .child(right_label),
        )
}

fn score_bar_row(
    label: &'static str,
    score: u8,
    threshold: u8,
    note: &str,
    expanded: bool,
) -> impl IntoElement {
    let clamped = score.min(100);
    let color = if clamped >= threshold {
        0x34d399
    } else if clamped >= 50 {
        0xfbbf24
    } else {
        0xf87171
    };
    let trimmed = note.trim();
    div()
        .flex()
        .flex_col()
        .gap_0p5()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(0xe2e8f0))
                        .child(label),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(color))
                        .child(format!("{clamped}/100")),
                ),
        )
        .child(
            div()
                .w_full()
                .h(px(6.0))
                .rounded_full()
                .bg(rgb(0x1e293b))
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(gpui::relative(clamped as f32 / 100.0))
                        .rounded_full()
                        .bg(rgb(color)),
                ),
        )
        .when(!trimmed.is_empty(), |d| {
            if expanded {
                d.child(
                    div()
                        .pt_0p5()
                        .child(render_markdown(trimmed)),
                )
            } else {
                d.child(
                    div()
                        .text_xs()
                        .text_color(rgb(0x94a3b8))
                        .child(summarize_one_line(trimmed, 112)),
                )
            }
        })
}

#[allow(clippy::too_many_arguments)]
fn collapsible_card(
    id: &'static str,
    title: &'static str,
    badge: Option<String>,
    summary: &str,
    accent_hex: u32,
    expanded: bool,
    on_toggle: impl Fn(&gpui::MouseDownEvent, &mut gpui::Window, &mut gpui::App) + 'static,
    body_fn: impl FnOnce() -> AnyElement,
) -> impl IntoElement {
    let accent = rgb(accent_hex);
    div()
        .id(id)
        .w_full()
        .rounded_lg()
        .bg(rgb(0x1e293b))
        .border_1()
        .border_color(if expanded { accent } else { rgb(0x334155) })
        .flex()
        .flex_col()
        .child(
            div()
                .id(gpui::SharedString::from(format!("{id}-hdr")))
                .px_3p5()
                .py_2p5()
                .hover(|s| s.bg(rgb(0x263449)))
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
                    cx.stop_propagation();
                    on_toggle(ev, window, cx);
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap_2()
                        .overflow_hidden()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(accent)
                                .child(if expanded { "▾" } else { "▸" }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(0xf8fafc))
                                .child(title),
                        )
                        .when_some(badge, |this, b| {
                            this.child(
                                div()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded_sm()
                                    .bg(rgb(0x0f172a))
                                    .border_1()
                                    .border_color(accent)
                                    .text_xs()
                                    .text_color(accent)
                                    .child(b),
                            )
                        })
                        .when(!expanded, |this| {
                            this.child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_xs()
                                    .text_color(rgb(0x94a3b8))
                                    .child(format!("— {summary}")),
                            )
                        }),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(0x64748b))
                        .child(if expanded { "Collapse" } else { "Expand" }),
                ),
        )
        .when(expanded, |this| {
            this.child(
                div()
                    .px_4()
                    .py_3()
                    .border_t_1()
                    .border_color(rgb(0x334155))
                    .bg(rgb(0x0f172a))
                    .rounded_b_lg()
                    .child(body_fn()),
            )
        })
}

fn kpi_tile(label: &'static str, value: String, sub: &str, accent_hex: u32) -> impl IntoElement {
    div()
        .flex_1()
        .min_w_0()
        .px_3()
        .py_2()
        .rounded_lg()
        .bg(rgb(0x1e293b))
        .border_1()
        .border_color(rgb(0x334155))
        .flex()
        .flex_col()
        .gap_0p5()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(0x64748b))
                .child(label),
        )
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(accent_hex))
                .child(value),
        )
        .child(
            div()
                .text_xs()
                .text_color(rgb(0x94a3b8))
                .child(sub.to_string()),
        )
}

fn tab_btn(
    id: &'static str,
    label: String,
    active: bool,
    on_click: impl Fn(&gpui::MouseDownEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .px_3()
        .py_1p5()
        .rounded_md()
        .bg(if active {
            rgba(0x38bdf822)
        } else {
            rgb(0x0f172a)
        })
        .border_1()
        .border_color(if active { rgb(0x38bdf8) } else { rgb(0x1e293b) })
        .hover(|s| s.border_color(rgb(0x38bdf8)))
        .text_xs()
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(if active { rgb(0x7dd3fc) } else { rgb(0x94a3b8) })
        .cursor_pointer()
        .child(label)
        .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
            cx.stop_propagation();
            on_click(ev, window, cx);
        })
}

fn action_btn(
    id: &'static str,
    label: &'static str,
    bg_hex: u32,
    on_click: impl Fn(&gpui::MouseDownEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex_shrink_0()
        .whitespace_nowrap()
        .px_2p5()
        .py_1()
        .rounded_md()
        .bg(rgb(bg_hex))
        .hover(|s| s.opacity(0.85))
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(0xffffff))
        .cursor_pointer()
        .child(label)
        .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
            cx.stop_propagation();
            on_click(ev, window, cx);
        })
}

fn ticket_effective_duration_ms(ticket: &Ticket, now: u64) -> u64 {
    let active_extra = ticket
        .active_run_started_ms
        .map(|s| now.saturating_sub(s))
        .unwrap_or(0);
    ticket.total_duration_ms.saturating_add(active_extra)
}

fn format_duration_ms(ms: u64) -> String {
    let total_secs = ms / 1_000;
    if total_secs < 60 {
        format!("{total_secs}s")
    } else if total_secs < 3_600 {
        let m = total_secs / 60;
        let s = total_secs % 60;
        format!("{m}m {s:02}s")
    } else {
        let h = total_secs / 3_600;
        let m = (total_secs % 3_600) / 60;
        format!("{h}h {m:02}m")
    }
}

fn format_relative_ago(ts_ms: u64, now: u64) -> String {
    if ts_ms == 0 {
        return "—".to_string();
    }
    let diff_secs = now.saturating_sub(ts_ms) / 1_000;
    if diff_secs < 5 {
        "just now".to_string()
    } else if diff_secs < 60 {
        format!("{diff_secs}s ago")
    } else if diff_secs < 3_600 {
        format!("{}m ago", diff_secs / 60)
    } else if diff_secs < 86_400 {
        format!("{}h ago", diff_secs / 3_600)
    } else {
        format!("{}d ago", diff_secs / 86_400)
    }
}

fn format_tokens(tokens: u64) -> String {
    if tokens >= 1_000_000 {
        format!("{:.2}M tok", tokens as f64 / 1_000_000.0)
    } else if tokens >= 1_000 {
        format!("{:.1}k tok", tokens as f64 / 1_000.0)
    } else {
        format!("{tokens} tok")
    }
}

fn short_model_name(model_id: &str) -> String {
    let tail = model_id.rsplit('/').next().unwrap_or(model_id);
    if tail.chars().count() > 36 {
        let s: String = tail.chars().take(35).collect();
        format!("{s}…")
    } else {
        tail.to_string()
    }
}

