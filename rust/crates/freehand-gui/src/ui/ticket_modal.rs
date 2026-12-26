use crate::ui::board::KanbanApp;
use crate::ui::text_input::TextInput;
use gpui::{div, prelude::*, px, rgb, rgba, Context, Entity, MouseButton, PathPromptOptions};
use std::path::Path;

pub struct CreateTicketModalState {
    pub objective: Entity<TextInput>,
    pub description: Entity<TextInput>,
    pub acceptance_criteria: Entity<TextInput>,
    pub workspace: Entity<TextInput>,
    pub generating: bool,
    pub generation_seq: u64,
    pub error: Option<String>,
}

impl CreateTicketModalState {
    pub fn new(default_workspace: &Path, cx: &mut Context<KanbanApp>) -> Self {
        let objective = cx.new(|cx| TextInput::new(cx, "e.g. Build CSV summary CLI", false, 1));
        let description = cx.new(|cx| {
            TextInput::new(
                cx,
                "Detailed task instructions and implementation context...",
                true,
                3,
            )
        });
        let acceptance_criteria = cx.new(|cx| {
            TextInput::new(
                cx,
                "- File X exists\n- Script exits 0 and passes tests",
                true,
                3,
            )
        });
        let ws_str = default_workspace.to_string_lossy().to_string();
        let workspace = cx.new(|cx| {
            let mut input = TextInput::new(cx, "/path/to/workspace", false, 1);
            input.set_text(ws_str, cx);
            input
        });
        Self {
            objective,
            description,
            acceptance_criteria,
            workspace,
            generating: false,
            generation_seq: 0,
            error: None,
        }
    }
}

pub fn render_create_ticket_modal(
    modal: &CreateTicketModalState,
    cx: &mut Context<KanbanApp>,
) -> impl IntoElement {
    let error = modal.error.clone();
    let generating = modal.generating;
    let objective = modal.objective.clone();
    let description = modal.description.clone();
    let acceptance_criteria = modal.acceptance_criteria.clone();
    let workspace = modal.workspace.clone();

    div()
        .id("create-ticket-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .bg(rgba(0x020617cc))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_create_modal(cx);
            }),
        )
        .child(
            div()
                .id("create-ticket-dialog")
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .w(px(640.0))
                .max_w_full()
                .max_h(px(760.0))
                .bg(rgb(0x1e293b))
                .border_1()
                .border_color(rgb(0x334155))
                .rounded_xl()
                .shadow_lg()
                .p_6()
                .flex()
                .flex_col()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_lg()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(0xf8fafc))
                                .child("Create Task Ticket"),
                        )
                        .child(
                            div()
                                .id("close-create-modal")
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .text_sm()
                                .text_color(rgb(0x94a3b8))
                                .hover(|s| s.bg(rgb(0x334155)).text_color(rgb(0xf8fafc)))
                                .cursor_pointer()
                                .child("✕")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.close_create_modal(cx);
                                    }),
                                ),
                        ),
                )
                .child(field_block("Objective *", objective))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x94a3b8))
                                .child("Use AI to draft Task Description & Acceptance Criteria from the Objective"),
                        )
                        .child(
                            div()
                                .id("generate-ticket-ai-btn")
                                .px_3()
                                .py_1p5()
                                .rounded_md()
                                .bg(if generating {
                                    rgb(0x475569)
                                } else {
                                    rgb(0x6d28d9)
                                })
                                .hover(|s| {
                                    if generating {
                                        s
                                    } else {
                                        s.bg(rgb(0x7c3aed))
                                    }
                                })
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(0xffffff))
                                .cursor_pointer()
                                .child(if generating {
                                    "Generating…"
                                } else {
                                    "✨ Generate with AI"
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.generate_ticket_fields_with_ai(cx);
                                    }),
                                ),
                        ),
                )
                .child(field_block("Task Description", description))
                .child(field_block("Acceptance Criteria *", acceptance_criteria))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(rgb(0xcbd5e1))
                                .child("Workspace Folder *"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap_2()
                                .items_center()
                                .child(div().flex_1().child(workspace))
                                .child(
                                    div()
                                        .id("browse-workspace-btn")
                                        .px_3()
                                        .py_2()
                                        .rounded_md()
                                        .bg(rgb(0x334155))
                                        .hover(|s| s.bg(rgb(0x475569)))
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(rgb(0xf1f5f9))
                                        .cursor_pointer()
                                        .child("Browse...")
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|_this, _, _, cx| {
                                                cx.stop_propagation();
                                                let rx = cx.prompt_for_paths(PathPromptOptions {
                                                    files: false,
                                                    directories: true,
                                                    multiple: false,
                                                    prompt: Some("Select Workspace Folder".into()),
                                                });
                                                cx.spawn(async move |weak, cx| {
                                                    if let Ok(Ok(Some(paths))) = rx.await {
                                                        if let Some(first) =
                                                            paths.into_iter().next()
                                                        {
                                                            let _ = weak.update(cx, |app, cx| {
                                                                app.set_create_workspace(first, cx);
                                                            });
                                                        }
                                                    }
                                                })
                                                .detach();
                                            }),
                                        ),
                                ),
                        ),
                )
                .when_some(error, |this, msg| {
                    this.child(
                        div()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .bg(rgba(0xef444422))
                            .border_1()
                            .border_color(rgb(0xef4444))
                            .text_xs()
                            .text_color(rgb(0xfca5a5))
                            .child(msg),
                    )
                })
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .pt_2()
                        .child(
                            div()
                                .id("cancel-create-ticket")
                                .px_4()
                                .py_2()
                                .rounded_md()
                                .bg(rgb(0x334155))
                                .hover(|s| s.bg(rgb(0x475569)))
                                .text_sm()
                                .text_color(rgb(0xe2e8f0))
                                .cursor_pointer()
                                .child("Cancel")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.close_create_modal(cx);
                                    }),
                                ),
                        )
                        .child(
                            div()
                                .id("submit-create-ticket")
                                .px_4()
                                .py_2()
                                .rounded_md()
                                .bg(rgb(0x0284c7))
                                .hover(|s| s.bg(rgb(0x0369a1)))
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(0xffffff))
                                .cursor_pointer()
                                .child("Create Ticket -> To-Do")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.submit_create_ticket(cx);
                                    }),
                                ),
                        ),
                ),
        )
}

fn field_block(label: &'static str, input: Entity<TextInput>) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .child(
            div()
                .text_xs()
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(rgb(0xcbd5e1))
                .child(label),
        )
        .child(input)
}
