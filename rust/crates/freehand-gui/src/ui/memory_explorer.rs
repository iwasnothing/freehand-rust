use crate::memory::{
    ExplorerScopeFilter, ExplorerTypeFilter, MemoryEdgeView, MemoryExplorerFilter,
    MemoryExplorerResult, MemoryItemKind, MemoryItemView, KIND_BLOCKER, KIND_LESSON, KIND_TICKET,
    KIND_WORKSPACE_FACT, REL_APPLIES_TO, REL_BLOCKED_BY, REL_LEARNED_FROM, REL_SUPERSEDES,
};
use crate::ui::board::KanbanApp;
use crate::ui::markdown::{render_markdown, summarize_one_line};
use crate::ui::text_input::TextInput;
use gpui::{div, prelude::*, px, rgb, rgba, Context, Entity, FontWeight, MouseButton};
use uuid::Uuid;

pub struct MemoryExplorerState {
    pub search_input: Entity<TextInput>,
    pub filter: MemoryExplorerFilter,
    pub result: MemoryExplorerResult,
    pub selected_id: Option<Uuid>,
    pub loading: bool,
}

impl MemoryExplorerState {
    pub fn new(cx: &mut Context<KanbanApp>) -> Self {
        let search_input = cx.new(|cx| {
            TextInput::new(
                cx,
                "Search memory graph (lessons, workspace facts, tickets, episodes)...",
                false,
                1,
            )
        });
        Self {
            search_input,
            filter: MemoryExplorerFilter::default(),
            result: MemoryExplorerResult::default(),
            selected_id: None,
            loading: true,
        }
    }
}

pub fn item_kind_hex(kind: &MemoryItemKind) -> u32 {
    match kind {
        MemoryItemKind::Node(k) => match k.as_str() {
            KIND_LESSON => 0x22d3ee,
            KIND_WORKSPACE_FACT => 0x34d399,
            KIND_TICKET => 0x38bdf8,
            KIND_BLOCKER => 0xf87171,
            _ => 0x94a3b8,
        },
        MemoryItemKind::Episode(_) => 0xa78bfa,
    }
}

pub fn edge_rel_hex(rel: &str) -> u32 {
    match rel {
        REL_LEARNED_FROM => 0x38bdf8,
        REL_APPLIES_TO => 0x34d399,
        REL_SUPERSEDES => 0xfbbf24,
        REL_BLOCKED_BY => 0xf87171,
        _ => 0x94a3b8,
    }
}

pub fn render_memory_explorer(
    explorer: &MemoryExplorerState,
    cx: &mut Context<KanbanApp>,
) -> impl IntoElement {
    let stats = &explorer.result.stats;
    let selected_item = explorer
        .selected_id
        .and_then(|sid| explorer.result.items.iter().find(|i| i.id == sid))
        .or_else(|| explorer.result.items.first());
    let selected_edges: Vec<&MemoryEdgeView> = selected_item
        .and_then(|item| explorer.result.edges_by_node.get(&item.id))
        .map(|v| v.iter().collect())
        .unwrap_or_default();

    div()
        .id("memory-explorer-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .bg(rgba(0x020617cc))
        .flex()
        .items_center()
        .justify_center()
        .p_6()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|app, _, _, cx| {
                cx.stop_propagation();
                app.close_memory_explorer(cx);
            }),
        )
        .child(
            div()
                .id("memory-explorer-dialog")
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .w(px(1160.0))
                .h(px(760.0))
                .max_w_full()
                .max_h_full()
                .bg(rgb(0x0f172a))
                .border_1()
                .border_color(rgb(0x334155))
                .rounded_xl()
                .shadow_lg()
                .flex()
                .flex_col()
                .overflow_hidden()
                // 1. Header + Stats
                .child(
                    div()
                        .px_6()
                        .py_4()
                        .border_b_1()
                        .border_color(rgb(0x1e293b))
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
                                        .flex()
                                        .items_center()
                                        .gap_2p5()
                                        .child(
                                            div()
                                                .text_lg()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(rgb(0xf8fafc))
                                                .child("Memory Graph Explorer"),
                                        )
                                        .child(
                                            div()
                                                .px_2()
                                                .py_0p5()
                                                .rounded_full()
                                                .bg(rgba(0x22d3ee22))
                                                .border_1()
                                                .border_color(rgb(0x22d3ee))
                                                .text_xs()
                                                .text_color(rgb(0x67e8f9))
                                                .child("grit-core • pure graph"),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(explorer_btn(
                                            "refresh-memory-explorer-btn",
                                            if explorer.loading {
                                                "Loading…"
                                            } else {
                                                "Refresh"
                                            },
                                            0x1e293b,
                                            cx.listener(|app, _, _, cx| {
                                                app.refresh_memory_explorer(cx);
                                            }),
                                        ))
                                        .child(
                                            div()
                                                .id("close-memory-explorer-btn")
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
                                                        app.close_memory_explorer(cx);
                                                    }),
                                                ),
                                        ),
                                ),
                        )
                        // Stats Strip
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_2()
                                .child(stat_chip("Nodes", stats.total_nodes, 0x38bdf8))
                                .child(stat_chip("Edges", stats.total_edges, 0x818cf8))
                                .child(stat_chip("Episodes", stats.total_episodes, 0xa78bfa))
                                .child(stat_chip("Active Lessons", stats.active_lessons, 0x22d3ee))
                                .child(stat_chip("Workspace Facts", stats.workspace_facts, 0x34d399))
                                .child(stat_chip("Superseded", stats.superseded_lessons, 0xfbbf24)),
                        ),
                )
                // 2. Search & Filter Toolbar
                .child(
                    div()
                        .px_6()
                        .py_3()
                        .bg(rgb(0x0b1222))
                        .border_b_1()
                        .border_color(rgb(0x1e293b))
                        .flex()
                        .flex_col()
                        .gap_2p5()
                        // Search Row
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().flex_1().child(explorer.search_input.clone()))
                                .child(explorer_btn(
                                    "memory-search-submit-btn",
                                    "Search",
                                    0x0284c7,
                                    cx.listener(|app, _, _, cx| {
                                        app.apply_memory_explorer_search(cx);
                                    }),
                                ))
                                .child(explorer_btn(
                                    "memory-search-clear-btn",
                                    "Clear",
                                    0x334155,
                                    cx.listener(|app, _, _, cx| {
                                        app.clear_memory_explorer_search(cx);
                                    }),
                                )),
                        )
                        // Scope + Type + Bi-temporal Filter Row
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
                                        .flex_wrap()
                                        .items_center()
                                        .gap_1p5()
                                        .children(
                                            ExplorerScopeFilter::ALL.into_iter().enumerate().map(
                                                |(i, scope)| {
                                                    let active = explorer.filter.exact_group.is_none()
                                                        && explorer.filter.scope == scope;
                                                    filter_pill(
                                                        ("mem-scope", i),
                                                        scope.label(),
                                                        active,
                                                        0x22d3ee,
                                                        cx.listener(move |app, _, _, cx| {
                                                            app.set_memory_explorer_scope(scope, cx);
                                                        }),
                                                    )
                                                },
                                            ),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_1p5()
                                        .children(
                                            ExplorerTypeFilter::ALL.into_iter().enumerate().map(
                                                |(i, ty)| {
                                                    let active = explorer.filter.item_type == ty;
                                                    filter_pill(
                                                        ("mem-type", i),
                                                        ty.label(),
                                                        active,
                                                        0x38bdf8,
                                                        cx.listener(move |app, _, _, cx| {
                                                            app.set_memory_explorer_type(ty, cx);
                                                        }),
                                                    )
                                                },
                                            ),
                                        )
                                        .child(filter_pill(
                                            ("mem-superseded", 0),
                                            if explorer.filter.include_superseded {
                                                "Showing Superseded"
                                            } else {
                                                "Active Only"
                                            },
                                            explorer.filter.include_superseded,
                                            0xfbbf24,
                                            cx.listener(|app, _, _, cx| {
                                                app.toggle_memory_explorer_superseded(cx);
                                            }),
                                        )),
                                ),
                        )
                        // Discovered Namespaces Row (if > 1 group)
                        .when(explorer.result.groups.len() > 1, |this| {
                            let exact_group = explorer.filter.exact_group.clone();
                            this.child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(0x64748b))
                                            .child("Namespaces:"),
                                    )
                                    .children(
                                        explorer.result.groups.iter().take(12).enumerate().map(
                                            |(i, (gid, label))| {
                                                let active = exact_group.as_deref() == Some(gid.as_str());
                                                let gid_clone = gid.clone();
                                                let lbl = label.clone();
                                                div()
                                                    .id(("mem-ns", i))
                                                    .px_2()
                                                    .py_0p5()
                                                    .rounded_md()
                                                    .bg(if active {
                                                        rgba(0x34d39922)
                                                    } else {
                                                        rgb(0x1e293b)
                                                    })
                                                    .border_1()
                                                    .border_color(if active {
                                                        rgb(0x34d399)
                                                    } else {
                                                        rgb(0x334155)
                                                    })
                                                    .text_xs()
                                                    .text_color(if active {
                                                        rgb(0x6ee7b7)
                                                    } else {
                                                        rgb(0x94a3b8)
                                                    })
                                                    .cursor_pointer()
                                                    .child(lbl)
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(move |app, _, _, cx| {
                                                            cx.stop_propagation();
                                                            app.toggle_memory_explorer_exact_group(
                                                                gid_clone.clone(),
                                                                cx,
                                                            );
                                                        }),
                                                    )
                                            },
                                        ),
                                    ),
                            )
                        }),
                )
                // 3. Split Graph View: Left Results List + Right Node/Edge Inspector
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_row()
                        // Left Pane: Nodes & Episodes List
                        .child(
                            div()
                                .id("memory-results-scroll")
                                .w(px(480.0))
                                .h_full()
                                .overflow_y_scroll()
                                .border_r_1()
                                .border_color(rgb(0x1e293b))
                                .p_4()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(0x64748b))
                                        .child(format!(
                                            "{} item(s) matched",
                                            explorer.result.items.len()
                                        )),
                                )
                                .when(explorer.result.items.is_empty(), |this| {
                                    this.child(
                                        div()
                                            .p_4()
                                            .rounded_lg()
                                            .bg(rgb(0x1e293b))
                                            .border_1()
                                            .border_color(rgb(0x334155))
                                            .text_xs()
                                            .text_color(rgb(0x94a3b8))
                                            .child("No memory nodes or episodes match the current search and filters."),
                                    )
                                })
                                .children(explorer.result.items.iter().enumerate().map(
                                    |(ix, item)| {
                                        let is_selected =
                                            selected_item.is_some_and(|s| s.id == item.id);
                                        render_memory_list_card(ix, item, is_selected, cx)
                                    },
                                )),
                        )
                        // Right Pane: Graph Node & Edge Inspector
                        .child(
                            div()
                                .id("memory-inspector-scroll")
                                .flex_1()
                                .h_full()
                                .overflow_y_scroll()
                                .p_5()
                                .flex()
                                .flex_col()
                                .gap_4()
                                .child(render_inspector_pane(selected_item, &selected_edges, cx)),
                        ),
                ),
        )
}

fn render_memory_list_card(
    ix: usize,
    item: &MemoryItemView,
    selected: bool,
    cx: &mut Context<KanbanApp>,
) -> impl IntoElement {
    let accent = item_kind_hex(&item.kind);
    let item_id = item.id;
    let preview = summarize_one_line(&item.content, 110);

    div()
        .id(("mem-item-card", ix))
        .p_3()
        .rounded_lg()
        .bg(if selected {
            rgb(0x172554)
        } else {
            rgb(0x1e293b)
        })
        .border_1()
        .border_color(if selected {
            rgb(0x22d3ee)
        } else {
            rgb(0x334155)
        })
        .hover(|s| s.border_color(rgb(accent)))
        .cursor_pointer()
        .flex()
        .flex_col()
        .gap_1p5()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |app, _, _, cx| {
                cx.stop_propagation();
                app.select_memory_explorer_item(item_id, cx);
            }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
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
                                .bg(rgb(accent))
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(0x020617))
                                .child(item.kind.label().to_string()),
                        )
                        .child(
                            div()
                                .px_1p5()
                                .py_0p5()
                                .rounded_sm()
                                .bg(rgb(0x0f172a))
                                .text_xs()
                                .text_color(rgb(0x94a3b8))
                                .child(item.group_id.clone()),
                        )
                        .when(!item.active, |this| {
                            this.child(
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
                .when(item.edge_count > 0, |this| {
                    this.child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x64748b))
                            .child(format!("{} edges", item.edge_count)),
                    )
                }),
        )
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(0xf8fafc))
                .child(item.title.clone()),
        )
        .when(!preview.is_empty(), |this| {
            this.child(div().text_xs().text_color(rgb(0x94a3b8)).child(preview))
        })
}

fn render_inspector_pane(
    selected: Option<&MemoryItemView>,
    edges: &[&MemoryEdgeView],
    cx: &mut Context<KanbanApp>,
) -> impl IntoElement {
    let Some(item) = selected else {
        return div()
            .p_6()
            .rounded_lg()
            .bg(rgb(0x1e293b))
            .border_1()
            .border_color(rgb(0x334155))
            .text_xs()
            .text_color(rgb(0x94a3b8))
            .child("Select a node or episode on the left to inspect its details and bi-temporal graph edges.")
            .into_any_element();
    };

    let accent = item_kind_hex(&item.kind);
    let outgoing: Vec<&&MemoryEdgeView> = edges.iter().filter(|e| e.src == item.id).collect();
    let incoming: Vec<&&MemoryEdgeView> = edges.iter().filter(|e| e.dst == item.id).collect();

    div()
        .flex()
        .flex_col()
        .gap_4()
        // Selected Node Card
        .child(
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
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .px_2()
                                .py_0p5()
                                .rounded_sm()
                                .bg(rgb(accent))
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(0x020617))
                                .child(item.kind.label().to_string()),
                        )
                        .child(
                            div()
                                .px_2()
                                .py_0p5()
                                .rounded_sm()
                                .bg(rgb(0x0f172a))
                                .border_1()
                                .border_color(rgb(0x334155))
                                .text_xs()
                                .text_color(rgb(0x94a3b8))
                                .child(format!("group: {}", item.group_id)),
                        )
                        .child(
                            div()
                                .px_2()
                                .py_0p5()
                                .rounded_sm()
                                .bg(if item.active {
                                    rgba(0x34d39922)
                                } else {
                                    rgba(0xfbbf2422)
                                })
                                .text_xs()
                                .text_color(if item.active {
                                    rgb(0x6ee7b7)
                                } else {
                                    rgb(0xfde68a)
                                })
                                .child(if item.active {
                                    "Active".to_string()
                                } else {
                                    format!(
                                        "Superseded (invalid_at={})",
                                        item.superseded_at.unwrap_or(0)
                                    )
                                }),
                        ),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(0xf8fafc))
                        .child(item.title.clone()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(0x64748b))
                        .child(format!("ID: {}", item.id)),
                )
                .when_some(item.attrs_preview.clone(), |this, attrs| {
                    this.child(
                        div()
                            .px_2p5()
                            .py_1p5()
                            .rounded_md()
                            .bg(rgb(0x0f172a))
                            .text_xs()
                            .text_color(rgb(0x94a3b8))
                            .child(attrs),
                    )
                })
                .child(
                    div()
                        .pt_2()
                        .border_t_1()
                        .border_color(rgb(0x334155))
                        .child(render_markdown(&item.content)),
                ),
        )
        // Outgoing Edges
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(0x94a3b8))
                        .child(format!("Outgoing Edges ({})", outgoing.len())),
                )
                .when(outgoing.is_empty(), |this| {
                    this.child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x64748b))
                            .child("No outgoing edges."),
                    )
                })
                .children(outgoing.into_iter().enumerate().map(|(i, e)| {
                    render_edge_row(("out-edge", i), e, e.dst, &e.dst_label, "->", cx)
                })),
        )
        // Incoming Edges
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(0x94a3b8))
                        .child(format!("Incoming Edges ({})", incoming.len())),
                )
                .when(incoming.is_empty(), |this| {
                    this.child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x64748b))
                            .child("No incoming edges."),
                    )
                })
                .children(incoming.into_iter().enumerate().map(|(i, e)| {
                    render_edge_row(("in-edge", i), e, e.src, &e.src_label, "<-", cx)
                })),
        )
        .into_any_element()
}

fn render_edge_row(
    id: (&'static str, usize),
    edge: &MemoryEdgeView,
    neighbor_id: Uuid,
    neighbor_label: &str,
    arrow: &'static str,
    cx: &mut Context<KanbanApp>,
) -> impl IntoElement {
    let rel_color = edge_rel_hex(&edge.rel);
    let active = edge.is_active();
    div()
        .id(id)
        .p_2p5()
        .rounded_md()
        .bg(rgb(0x1e293b))
        .border_1()
        .border_color(if active { rgb(0x334155) } else { rgb(0x92400e) })
        .hover(|s| s.border_color(rgb(rel_color)))
        .cursor_pointer()
        .flex()
        .flex_col()
        .gap_1()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |app, _, _, cx| {
                cx.stop_propagation();
                app.select_memory_explorer_item(neighbor_id, cx);
            }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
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
                                .bg(rgb(rel_color))
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(0x020617))
                                .child(edge.rel.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0xe2e8f0))
                                .child(format!("{arrow} {neighbor_label}")),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(if active { rgb(0x34d399) } else { rgb(0xfbbf24) })
                        .child(if active { "active" } else { "invalidated" }),
                ),
        )
        .when(!edge.fact.is_empty(), |this| {
            this.child(
                div()
                    .text_xs()
                    .text_color(rgb(0x94a3b8))
                    .child(edge.fact.clone()),
            )
        })
}

fn stat_chip(label: &'static str, value: usize, accent_hex: u32) -> impl IntoElement {
    div()
        .px_2p5()
        .py_1()
        .rounded_md()
        .bg(rgb(0x1e293b))
        .border_1()
        .border_color(rgb(0x334155))
        .flex()
        .items_center()
        .gap_1p5()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(accent_hex))
                .child(value.to_string()),
        )
        .child(div().text_xs().text_color(rgb(0x94a3b8)).child(label))
}

fn filter_pill(
    id: (&'static str, usize),
    label: &'static str,
    active: bool,
    accent_hex: u32,
    on_click: impl Fn(&gpui::MouseDownEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .px_2p5()
        .py_1()
        .rounded_full()
        .bg(if active {
            rgba((accent_hex << 8) | 0x22)
        } else {
            rgb(0x1e293b)
        })
        .border_1()
        .border_color(if active {
            rgb(accent_hex)
        } else {
            rgb(0x334155)
        })
        .text_xs()
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .text_color(if active { rgb(0xf8fafc) } else { rgb(0x94a3b8) })
        .cursor_pointer()
        .child(label)
        .on_mouse_down(MouseButton::Left, on_click)
}

fn explorer_btn(
    id: &'static str,
    label: &'static str,
    bg_hex: u32,
    on_click: impl Fn(&gpui::MouseDownEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .px_3()
        .py_1p5()
        .rounded_md()
        .bg(rgb(bg_hex))
        .hover(|s| s.opacity(0.9))
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(0xffffff))
        .cursor_pointer()
        .child(label)
        .on_mouse_down(MouseButton::Left, on_click)
}
