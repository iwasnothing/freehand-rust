use crate::model::{Column, Ticket};
use crate::ui::board::KanbanApp;
use crate::ui::text_input::TextInput;
use gpui::{div, prelude::*, px, rgb, rgba, Context, Entity, MouseButton};

pub struct DetailPanelState {
    pub ticket_id: String,
    pub comment_input: Entity<TextInput>,
    pub error: Option<String>,
}

impl DetailPanelState {
    pub fn new(ticket_id: String, cx: &mut Context<KanbanApp>) -> Self {
        let comment_input = cx.new(|cx| {
            TextInput::new(
                cx,
                "Add human review feedback or rework instructions...",
                true,
                3,
            )
        });
        Self {
            ticket_id,
            comment_input,
            error: None,
        }
    }
}

pub fn render_detail_panel(
    panel: &DetailPanelState,
    ticket: &Ticket,
    cx: &mut Context<KanbanApp>,
) -> impl IntoElement {
    let tid = ticket.id.clone();
    let tid_approve = tid.clone();
    let tid_retry = tid.clone();
    let tid_delete = tid.clone();
    let tid_comment = tid.clone();
    let tid_rework = tid.clone();

    let accent = rgb(ticket.column.accent_hex());
    let comment_input = panel.comment_input.clone();
    let error = panel.error.clone();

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
                .w(px(760.0))
                .max_w_full()
                .h_full()
                .bg(rgb(0x0f172a))
                .border_l_1()
                .border_color(rgb(0x334155))
                .shadow_lg()
                .flex()
                .flex_col()
                // Header
                .child(
                    div()
                        .px_6()
                        .py_4()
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
                                        .px_2()
                                        .py_0p5()
                                        .rounded_md()
                                        .bg(rgb(0x1e293b))
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::BOLD)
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
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(accent)
                                        .child(ticket.column.label()),
                                )
                                .child(div().text_xs().text_color(rgb(0x94a3b8)).child(format!(
                                    "iter {} • {} trace entries",
                                    ticket.current_iteration,
                                    ticket.trace.len()
                                ))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .when(ticket.column == Column::HumanReview, |this| {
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
                                })
                                .when(
                                    matches!(
                                        ticket.column,
                                        Column::Blocked | Column::HumanReview | Column::Done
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
                                        .hover(|s| s.bg(rgb(0x1e293b)).text_color(rgb(0xf8fafc)))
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
                // Scrollable Body
                .child(
                    div()
                        .id("detail-scroll-body")
                        .flex_1()
                        .overflow_y_scroll()
                        .p_6()
                        .flex()
                        .flex_col()
                        .gap_5()
                        // Objective + workspace
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(
                                    div()
                                        .text_lg()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(0xf8fafc))
                                        .child(ticket.objective.clone()),
                                )
                                .child(div().text_xs().text_color(rgb(0x94a3b8)).child(format!(
                                    "Workspace: {}",
                                    ticket.workspace_dir.display()
                                ))),
                        )
                        // Blocked banner if present
                        .when_some(ticket.blocked_reason.clone(), |this, reason| {
                            this.child(
                                div()
                                    .p_3()
                                    .rounded_lg()
                                    .bg(rgba(0xef444422))
                                    .border_1()
                                    .border_color(rgb(0xef4444))
                                    .text_xs()
                                    .text_color(rgb(0xfecaca))
                                    .child(format!("Blocked: {reason}")),
                            )
                        })
                        // Description & Acceptance Criteria
                        .child(section_box(
                            "Task Description",
                            if ticket.description.is_empty() {
                                "(none)".to_string()
                            } else {
                                ticket.description.clone()
                            },
                        ))
                        .child(section_box(
                            "Acceptance Criteria",
                            ticket.acceptance_criteria.clone(),
                        ))
                        // Latest Plan
                        .when_some(ticket.latest_plan.clone(), |this, plan| {
                            this.child(section_box("Latest Plan", plan))
                        })
                        // Latest Gap Analysis
                        .when_some(ticket.latest_gap_analysis.clone(), |this, gap| {
                            this.child(
                                div()
                                    .p_3()
                                    .rounded_lg()
                                    .bg(rgba(0xf59e0b1a))
                                    .border_1()
                                    .border_color(rgb(0xf59e0b))
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(rgb(0xfbbf24))
                                            .child("Latest Gap Analysis"),
                                    )
                                    .child(div().text_xs().text_color(rgb(0xfef3c7)).child(gap)),
                            )
                        })
                        // Review Comments & Input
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
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(0xfbbf24))
                                        .child(format!(
                                            "Review Comments ({})",
                                            ticket.comments.len()
                                        )),
                                )
                                .children(ticket.comments.iter().map(|c| {
                                    div()
                                        .p_2p5()
                                        .rounded_md()
                                        .bg(rgb(0x0f172a))
                                        .border_1()
                                        .border_color(rgb(0x334155))
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(if c.author == "human" {
                                                    rgb(0xfbbf24)
                                                } else {
                                                    rgb(0xc084fc)
                                                })
                                                .child(c.author.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(rgb(0xe2e8f0))
                                                .child(c.body.clone()),
                                        )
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
                        // Execution Trace
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(0x94a3b8))
                                        .child(format!(
                                            "Execution & Review Trace ({} events)",
                                            ticket.trace.len()
                                        )),
                                )
                                .children(ticket.trace.iter().enumerate().map(|(ix, entry)| {
                                    let badge_color = rgb(entry.kind.badge_hex());
                                    div()
                                        .id(("trace-row", ix))
                                        .p_3()
                                        .rounded_md()
                                        .bg(rgb(0x1e293b))
                                        .border_1()
                                        .border_color(rgb(0x334155))
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .px_1p5()
                                                        .py_0p5()
                                                        .rounded_sm()
                                                        .bg(rgb(0x0f172a))
                                                        .border_1()
                                                        .border_color(badge_color)
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::BOLD)
                                                        .text_color(badge_color)
                                                        .child(entry.kind.label()),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(rgb(0xf1f5f9))
                                                        .child(entry.title.clone()),
                                                ),
                                        )
                                        .when(!entry.detail.is_empty(), |this| {
                                            this.child(
                                                div()
                                                    .text_xs()
                                                    .text_color(rgb(0xcbd5e1))
                                                    .child(entry.detail.clone()),
                                            )
                                        })
                                })),
                        ),
                ),
        )
}

fn section_box(title: &'static str, body: String) -> impl IntoElement {
    div()
        .p_3()
        .rounded_lg()
        .bg(rgb(0x1e293b))
        .border_1()
        .border_color(rgb(0x334155))
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(0x94a3b8))
                .child(title),
        )
        .child(div().text_xs().text_color(rgb(0xe2e8f0)).child(body))
}

fn action_btn(
    id: &'static str,
    label: &'static str,
    bg_hex: u32,
    on_click: impl Fn(&gpui::MouseDownEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .px_2p5()
        .py_1()
        .rounded_md()
        .bg(rgb(bg_hex))
        .hover(|s| s.opacity(0.85))
        .text_xs()
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(rgb(0xffffff))
        .cursor_pointer()
        .child(label)
        .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
            cx.stop_propagation();
            on_click(ev, window, cx);
        })
}
