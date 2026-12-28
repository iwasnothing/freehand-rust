use crate::model::KanbanConfig;
use crate::research::{DecisionModelMode, DEFAULT_GEMINI_DECISION_MODEL};
use crate::ui::board::KanbanApp;
use crate::ui::scrollbar::render_vertical_scrollbar;
use crate::ui::text_input::TextInput;
use gpui::{div, prelude::*, px, rgb, rgba, Context, Entity, FontWeight, MouseButton, ScrollHandle};

pub struct ConfigModalState {
    pub scroll_handle: ScrollHandle,
    pub provider: String,
    pub endpoint_url: Entity<TextInput>,
    pub model_id: Entity<TextInput>,
    pub api_key_env: Entity<TextInput>,
    pub stall_timeout_secs: Entity<TextInput>,
    pub max_iterations: Entity<TextInput>,
    pub max_concurrent_agents: Entity<TextInput>,
    // SAG v2 Decision Model (Jev)
    pub decision_model_mode: DecisionModelMode,
    pub gemini_decision_model: Entity<TextInput>,
    pub gemini_api_key_input: Entity<TextInput>,
    pub gemini_key_saved: bool,
    pub gemini_env_present: bool,
    pub error: Option<String>,
}

impl ConfigModalState {
    pub fn from_config(
        cfg: &KanbanConfig,
        gemini_key_saved: bool,
        gemini_env_present: bool,
        cx: &mut Context<KanbanApp>,
    ) -> Self {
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
        let gmodel = cfg.gemini_decision_model.clone();
        let gemini_decision_model = cx.new(|cx| {
            let mut t = TextInput::new(cx, DEFAULT_GEMINI_DECISION_MODEL, false, 1);
            t.set_text(gmodel, cx);
            t
        });
        let gemini_api_key_input = cx.new(|cx| {
            TextInput::new(
                cx,
                if gemini_key_saved {
                    "Key saved privately — enter new key to replace"
                } else {
                    "Paste Gemini API key (saved privately) or use GEMINI_API_KEY"
                },
                false,
                1,
            )
        });
        Self {
            scroll_handle: ScrollHandle::new(),
            provider: cfg.provider.clone(),
            endpoint_url,
            model_id,
            api_key_env,
            stall_timeout_secs,
            max_iterations,
            max_concurrent_agents,
            decision_model_mode: cfg.decision_model_mode,
            gemini_decision_model,
            gemini_api_key_input,
            gemini_key_saved,
            gemini_env_present,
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
    let is_gemini = modal.decision_model_mode == DecisionModelMode::Gemini;

    div()
        .id("config-backdrop")
        .absolute()
        .inset_0()
        .p_5()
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
                .w(px(620.0))
                .max_w_full()
                .h_full()
                .max_h(px(740.0))
                .overflow_hidden()
                .bg(rgb(0x1e293b))
                .border_1()
                .border_color(rgb(0x334155))
                .rounded_xl()
                .shadow_lg()
                .flex()
                .flex_col()
                // Sticky Header
                .child(
                    div()
                        .flex_shrink_0()
                        .bg(rgb(0x1e293b))
                        .px_6()
                        .py_4()
                        .border_b_1()
                        .border_color(rgb(0x334155))
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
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
                // Scrollable Body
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
                                .id("config-scroll-body")
                                .flex_1()
                                .min_h_0()
                                .w_full()
                                .overflow_y_scroll()
                                .track_scroll(&modal.scroll_handle)
                                .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                                .pl_6()
                                .pr_7()
                                .py_4()
                                .flex()
                                .flex_col()
                                .gap_3p5()
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .flex()
                                        .flex_col()
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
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
                                                    .font_weight(FontWeight::MEDIUM)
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
                                .child(div().flex_shrink_0().child(cfg_field(
                                    "LLM Provider Endpoint URL *",
                                    modal.endpoint_url.clone(),
                                )))
                                .child(div().flex_shrink_0().child(cfg_field(
                                    "Model ID *",
                                    modal.model_id.clone(),
                                )))
                                .child(div().flex_shrink_0().child(cfg_field(
                                    "API Key Env Var (optional)",
                                    modal.api_key_env.clone(),
                                )))
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .flex()
                                        .flex_row()
                                        .gap_3()
                                        .child(div().flex_1().child(cfg_field(
                                            "Stall Timeout (sec) *",
                                            modal.stall_timeout_secs.clone(),
                                        )))
                                        .child(div().flex_1().child(cfg_field(
                                            "Max Iterations",
                                            modal.max_iterations.clone(),
                                        )))
                                        .child(div().flex_1().child(cfg_field(
                                            "Max Concurrent Agents",
                                            modal.max_concurrent_agents.clone(),
                                        ))),
                                )
                                // SAG v2 Decision Model (Jev) Card
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .p_3p5()
                                        .rounded_lg()
                                        .bg(rgb(0x0f172a))
                                        .border_1()
                                        .border_color(rgba(0xa855f766))
                                        .flex()
                                        .flex_col()
                                        .gap_2p5()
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
                                                        .child("🔬 Research Passage Scorer (SAG v2 / Jev)"),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(rgb(0x64748b))
                                                        .child("Ranks retrieved passages during Research searches"),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .gap_2()
                                                .children(DecisionModelMode::ALL.into_iter().enumerate().map(|(ix, mode)| {
                                                    let active = modal.decision_model_mode == mode;
                                                    div()
                                                        .id(("decision-mode-btn", ix))
                                                        .flex_1()
                                                        .px_3()
                                                        .py_1p5()
                                                        .rounded_md()
                                                        .bg(if active {
                                                            rgba(0xa855f733)
                                                        } else {
                                                            rgb(0x1e293b)
                                                        })
                                                        .border_1()
                                                        .border_color(if active {
                                                            rgb(0xa855f7)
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
                                                            rgb(0xf3e8ff)
                                                        } else {
                                                            rgb(0x94a3b8)
                                                        })
                                                        .cursor_pointer()
                                                        .child(mode.label())
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            cx.listener(move |this, _, _, cx| {
                                                                cx.stop_propagation();
                                                                this.set_config_decision_mode(mode, cx);
                                                            }),
                                                        )
                                                })),
                                        )
                                        .when(!is_gemini, |d| {
                                            d.child(
                                                div()
                                                    .text_xs()
                                                    .text_color(rgb(0x94a3b8))
                                                    .child("Works out of the box using your primary model above to rank search hits (falls back to keyword BM25 on error). Switch to Gemini API for a faster dedicated scorer."),
                                            )
                                        })
                                        .when(is_gemini, |d| {
                                            let key_status = if modal.gemini_key_saved {
                                                ("✓ API key saved privately (auth.json, 0600)", rgb(0x6ee7b7))
                                            } else if modal.gemini_env_present {
                                                ("✓ GEMINI_API_KEY detected in environment", rgb(0x7dd3fc))
                                            } else {
                                                ("⚠ Enter a Gemini API key or set GEMINI_API_KEY (falls back to System Default if unset)", rgb(0xfbbf24))
                                            };
                                            d.child(cfg_field(
                                                "Gemini Decision Model",
                                                modal.gemini_decision_model.clone(),
                                            ))
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap_1p5()
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .justify_between()
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .font_weight(FontWeight::MEDIUM)
                                                                    .text_color(rgb(0xcbd5e1))
                                                                    .child("Gemini API Key (stored privately)"),
                                                            )
                                                            .when(modal.gemini_key_saved, |r| {
                                                                r.child(
                                                                    div()
                                                                        .id("clear-gemini-key-btn")
                                                                        .px_2()
                                                                        .py_0p5()
                                                                        .rounded_sm()
                                                                        .bg(rgb(0x334155))
                                                                        .hover(|s| s.bg(rgb(0x7f1d1d)))
                                                                        .text_xs()
                                                                        .text_color(rgb(0xfca5a5))
                                                                        .cursor_pointer()
                                                                        .child("Clear Key")
                                                                        .on_mouse_down(
                                                                            MouseButton::Left,
                                                                            cx.listener(|this, _, _, cx| {
                                                                                cx.stop_propagation();
                                                                                this.clear_gemini_api_key(cx);
                                                                            }),
                                                                        ),
                                                                )
                                                            }),
                                                    )
                                                    .child(modal.gemini_api_key_input.clone())
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(key_status.1)
                                                            .child(key_status.0),
                                                    ),
                                            )
                                        }),
                                )
                                .when_some(error, |this, msg| {
                                    this.child(
                                        div()
                                            .flex_shrink_0()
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
                                }),
                        )
                        .child(render_vertical_scrollbar(
                            "config-modal-sb",
                            &modal.scroll_handle,
                            cx,
                        )),
                )
                // Sticky Footer
                .child(
                    div()
                        .flex_shrink_0()
                        .bg(rgb(0x1e293b))
                        .px_6()
                        .py_3p5()
                        .border_t_1()
                        .border_color(rgb(0x334155))
                        .flex()
                        .justify_end()
                        .gap_2()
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
                                .font_weight(FontWeight::SEMIBOLD)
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
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(0xcbd5e1))
                .child(label),
        )
        .child(input)
}
