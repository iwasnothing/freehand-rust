use crate::model::KanbanConfig;
use crate::ui::board::KanbanApp;
use crate::ui::text_input::TextInput;
use gpui::{div, prelude::*, px, rgb, rgba, Context, Entity, MouseButton};

pub struct ConfigModalState {
    pub provider: String,
    pub endpoint_url: Entity<TextInput>,
    pub model_id: Entity<TextInput>,
    pub api_key_env: Entity<TextInput>,
    pub stall_timeout_secs: Entity<TextInput>,
    pub max_iterations: Entity<TextInput>,
    pub max_concurrent_agents: Entity<TextInput>,
    pub error: Option<String>,
}

impl ConfigModalState {
    pub fn from_config(cfg: &KanbanConfig, cx: &mut Context<KanbanApp>) -> Self {
        let ep = cfg.endpoint_url.clone();
        let endpoint_url = cx.new(|cx| {
            let mut t = TextInput::new(cx, "http://localhost:30008/v1", false, 1);
            t.set_text(ep, cx);
            t
        });
        let model = cfg.model_id.clone();
        let model_id = cx.new(|cx| {
            let mut t = TextInput::new(cx, "RadixArk/Qwen4-35B-A3B-NVFP4", false, 1);
            t.set_text(model, cx);
            t
        });
        let key_env = cfg.api_key_env.clone().unwrap_or_default();
        let api_key_env = cx.new(|cx| {
            let mut t = TextInput::new(cx, "(optional, e.g. OPENAI_API_KEY)", false, 1);
            t.set_text(key_env, cx);
            t
        });
        let stall = cfg.stall_timeout_secs.to_string();
        let stall_timeout_secs = cx.new(|cx| {
            let mut t = TextInput::new(cx, "120", false, 1);
            t.set_text(stall, cx);
            t
        });
        let max_iter = cfg.max_iterations.to_string();
        let max_iterations = cx.new(|cx| {
            let mut t = TextInput::new(cx, "5", false, 1);
            t.set_text(max_iter, cx);
            t
        });
        let max_conc = cfg.max_concurrent_agents.to_string();
        let max_concurrent_agents = cx.new(|cx| {
            let mut t = TextInput::new(cx, "2", false, 1);
            t.set_text(max_conc, cx);
            t
        });
        Self {
            provider: cfg.provider.clone(),
            endpoint_url,
            model_id,
            api_key_env,
            stall_timeout_secs,
            max_iterations,
            max_concurrent_agents,
            error: None,
        }
    }
}

pub fn render_config_modal(
    modal: &ConfigModalState,
    cx: &mut Context<KanbanApp>,
) -> impl IntoElement {
    let provider = modal.provider.clone();
    let error = modal.error.clone();
    let providers = ["openai-chat", "openai-responses", "anthropic"];

    div()
        .id("config-backdrop")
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
                this.close_config_modal(cx);
            }),
        )
        .child(
            div()
                .id("config-dialog")
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .w(px(580.0))
                .max_w_full()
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
                                .child("Agent & LLM Configuration"),
                        )
                        .child(
                            div()
                                .id("close-config-modal")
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
                                        this.close_config_modal(cx);
                                    }),
                                ),
                        ),
                )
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
                                .child("Provider Protocol"),
                        )
                        .child(div().flex().gap_2().children(
                            providers.into_iter().enumerate().map(|(ix, p)| {
                                let active = provider == p;
                                let p_str = p.to_string();
                                div()
                                    .id(("prov-btn", ix))
                                    .px_3()
                                    .py_1p5()
                                    .rounded_md()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .cursor_pointer()
                                    .bg(if active { rgb(0x0284c7) } else { rgb(0x0f172a) })
                                    .border_1()
                                    .border_color(if active {
                                        rgb(0x38bdf8)
                                    } else {
                                        rgb(0x334155)
                                    })
                                    .text_color(if active { rgb(0xffffff) } else { rgb(0x94a3b8) })
                                    .child(p)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.set_config_provider(p_str.clone(), cx);
                                        }),
                                    )
                            }),
                        )),
                )
                .child(cfg_field(
                    "LLM Provider Endpoint URL *",
                    modal.endpoint_url.clone(),
                ))
                .child(cfg_field("Model ID *", modal.model_id.clone()))
                .child(cfg_field(
                    "API Key Env Var (optional)",
                    modal.api_key_env.clone(),
                ))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_3()
                        .child(div().flex_1().child(cfg_field(
                            "Stall Timeout (sec) *",
                            modal.stall_timeout_secs.clone(),
                        )))
                        .child(
                            div()
                                .flex_1()
                                .child(cfg_field("Max Iterations", modal.max_iterations.clone())),
                        )
                        .child(div().flex_1().child(cfg_field(
                            "Max Concurrent Agents",
                            modal.max_concurrent_agents.clone(),
                        ))),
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
                                .id("cancel-config")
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
                                        this.close_config_modal(cx);
                                    }),
                                ),
                        )
                        .child(
                            div()
                                .id("save-config")
                                .px_4()
                                .py_2()
                                .rounded_md()
                                .bg(rgb(0x0284c7))
                                .hover(|s| s.bg(rgb(0x0369a1)))
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(0xffffff))
                                .cursor_pointer()
                                .child("Save Configuration")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.submit_config(cx);
                                    }),
                                ),
                        ),
                ),
        )
}

fn cfg_field(label: &'static str, input: Entity<TextInput>) -> impl IntoElement {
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
