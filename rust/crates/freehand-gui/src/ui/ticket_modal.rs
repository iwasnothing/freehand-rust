use crate::skills::{
    discover_workspace_skills, preset_skills, InstalledSkill, SkillSource,
};
use crate::ui::board::KanbanApp;
use crate::ui::markdown::{render_markdown, summarize_one_line};
use crate::ui::text_input::TextInput;
use gpui::{
    div, prelude::*, px, rgb, rgba, Context, Entity, FontWeight, MouseButton, PathPromptOptions,
};
use std::collections::HashSet;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillCategoryFilter {
    All,
    Workspace,
    Language,
    Ui,
    Quality,
    Workflow,
    Docs,
}

impl SkillCategoryFilter {
    pub const ALL: [SkillCategoryFilter; 7] = [
        SkillCategoryFilter::All,
        SkillCategoryFilter::Workspace,
        SkillCategoryFilter::Language,
        SkillCategoryFilter::Ui,
        SkillCategoryFilter::Quality,
        SkillCategoryFilter::Workflow,
        SkillCategoryFilter::Docs,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SkillCategoryFilter::All => "All",
            SkillCategoryFilter::Workspace => "Workspace",
            SkillCategoryFilter::Language => "Language",
            SkillCategoryFilter::Ui => "UI",
            SkillCategoryFilter::Quality => "Quality",
            SkillCategoryFilter::Workflow => "Workflow",
            SkillCategoryFilter::Docs => "Docs",
        }
    }

    pub fn matches(self, skill: &InstalledSkill) -> bool {
        match self {
            SkillCategoryFilter::All => true,
            SkillCategoryFilter::Workspace => {
                matches!(skill.source, SkillSource::Workspace { .. })
            }
            SkillCategoryFilter::Language => skill.category.eq_ignore_ascii_case("Language"),
            SkillCategoryFilter::Ui => skill.category.eq_ignore_ascii_case("UI"),
            SkillCategoryFilter::Quality => skill.category.eq_ignore_ascii_case("Quality"),
            SkillCategoryFilter::Workflow => skill.category.eq_ignore_ascii_case("Workflow"),
            SkillCategoryFilter::Docs => skill.category.eq_ignore_ascii_case("Docs"),
        }
    }
}

pub struct CreateTicketModalState {
    pub objective: Entity<TextInput>,
    pub description: Entity<TextInput>,
    pub acceptance_criteria: Entity<TextInput>,
    pub workspace: Entity<TextInput>,
    pub skills: Vec<InstalledSkill>,
    pub available_workspace_skills: Vec<InstalledSkill>,
    pub library_open: bool,
    pub skill_search: Entity<TextInput>,
    pub skill_category: SkillCategoryFilter,
    pub preview_skill_id: Option<String>,
    pub skill_notice: Option<String>,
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
        let skill_search = cx.new(|cx| {
            TextInput::new(cx, "Filter preset or workspace skills...", false, 1)
        });
        let available_workspace_skills = discover_workspace_skills(default_workspace);
        Self {
            objective,
            description,
            acceptance_criteria,
            workspace,
            skills: Vec::new(),
            available_workspace_skills,
            library_open: false,
            skill_search,
            skill_category: SkillCategoryFilter::All,
            preview_skill_id: None,
            skill_notice: None,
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
    let skill_search = modal.skill_search.clone();
    let search_query = modal.skill_search.read(cx).text().trim().to_lowercase();

    let installed_ids: HashSet<String> = modal.skills.iter().map(|s| s.id.clone()).collect();
    let preview_skill = modal
        .preview_skill_id
        .as_deref()
        .and_then(|pid| modal.skills.iter().find(|s| s.id == pid))
        .cloned();
    let ws_skill_count = modal.available_workspace_skills.len();

    // Build combined catalog (workspace skills first, then built-in presets)
    let mut catalog: Vec<InstalledSkill> = Vec::new();
    catalog.extend(modal.available_workspace_skills.iter().cloned());
    catalog.extend(preset_skills());
    let filtered_catalog: Vec<InstalledSkill> = catalog
        .into_iter()
        .filter(|s| modal.skill_category.matches(s))
        .filter(|s| {
            search_query.is_empty()
                || s.name.to_lowercase().contains(&search_query)
                || s.description.to_lowercase().contains(&search_query)
                || s.category.to_lowercase().contains(&search_query)
        })
        .collect();

    // Group catalog items into 2-column rows
    let mut catalog_rows: Vec<(InstalledSkill, Option<InstalledSkill>)> = Vec::new();
    let mut iter = filtered_catalog.into_iter();
    while let Some(left) = iter.next() {
        let right = iter.next();
        catalog_rows.push((left, right));
    }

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
                .w(px(700.0))
                .max_w_full()
                .max_h(px(820.0))
                .bg(rgb(0x1e293b))
                .border_1()
                .border_color(rgb(0x334155))
                .rounded_xl()
                .shadow_lg()
                .flex()
                .flex_col()
                // 1. Sticky Header
                .child(
                    div()
                        .flex_shrink_0()
                        .px_6()
                        .pt_5()
                        .pb_3p5()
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
                // 2. Scrollable Form Body
                .child(
                    div()
                        .id("create-ticket-scroll-body")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .px_6()
                        .py_4()
                        .flex()
                        .flex_col()
                        .gap_4()
                        .child(div().flex_shrink_0().child(field_block("Objective *", objective)))
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(0x94a3b8))
                                        .child("Use AI to draft Task Description & Acceptance Criteria (uses installed skills too)"),
                                )
                                .child(
                                    div()
                                        .id("generate-ticket-ai-btn")
                                        .flex_shrink_0()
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
                                        .font_weight(FontWeight::SEMIBOLD)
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
                        .child(div().flex_shrink_0().child(field_block("Task Description", description)))
                        .child(
                            div()
                                .flex_shrink_0()
                                .child(field_block("Acceptance Criteria *", acceptance_criteria)),
                        )
                        // Workspace Folder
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
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(0xf1f5f9))
                                                .cursor_pointer()
                                                .child("Browse...")
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|_this, _, _, cx| {
                                                        cx.stop_propagation();
                                                        let rx = cx.prompt_for_paths(
                                                            PathPromptOptions {
                                                                files: false,
                                                                directories: true,
                                                                multiple: false,
                                                                prompt: Some(
                                                                    "Select Workspace Folder"
                                                                        .into(),
                                                                ),
                                                            },
                                                        );
                                                        cx.spawn(async move |weak, cx| {
                                                            if let Ok(Ok(Some(paths))) = rx.await {
                                                                if let Some(first) =
                                                                    paths.into_iter().next()
                                                                {
                                                                    let _ =
                                                                        weak.update(cx, |app, cx| {
                                                                            app.set_create_workspace(
                                                                                first, cx,
                                                                            );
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
                        // Agent Skills Section
                        .child(
                            div()
                                .flex_shrink_0()
                                .p_3p5()
                                .rounded_lg()
                                .bg(rgb(0x0f172a))
                                .border_1()
                                .border_color(rgb(0x334155))
                                .flex()
                                .flex_col()
                                .gap_2p5()
                                // Section header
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
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(rgb(0xe2e8f0))
                                                        .child("Agent Skills (Optional)"),
                                                )
                                                .child(
                                                    div()
                                                        .px_1p5()
                                                        .py_0p5()
                                                        .rounded_sm()
                                                        .bg(if modal.skills.is_empty() {
                                                            rgb(0x1e293b)
                                                        } else {
                                                            rgba(0x8b5cf622)
                                                        })
                                                        .text_xs()
                                                        .text_color(if modal.skills.is_empty() {
                                                            rgb(0x64748b)
                                                        } else {
                                                            rgb(0xc4b5fd)
                                                        })
                                                        .child(if modal.skills.is_empty() {
                                                            "None installed".to_string()
                                                        } else {
                                                            format!("{} installed", modal.skills.len())
                                                        }),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(rgb(0x64748b))
                                                .child("Injected into executing agent"),
                                        ),
                                )
                                // Installed skill chips
                                .when(!modal.skills.is_empty(), |this| {
                                    this.child(
                                        div()
                                            .flex()
                                            .flex_wrap()
                                            .gap_1p5()
                                            .children(modal.skills.iter().enumerate().map(
                                                |(ix, skill)| {
                                                    let sid_preview = skill.id.clone();
                                                    let sid_remove = skill.id.clone();
                                                    let is_preview = modal
                                                        .preview_skill_id
                                                        .as_deref()
                                                        == Some(skill.id.as_str());
                                                    let (bg, border, fg) =
                                                        skill_source_colors(&skill.source);
                                                    div()
                                                        .id(("installed-skill-chip", ix))
                                                        .px_2()
                                                        .py_1()
                                                        .rounded_md()
                                                        .bg(bg)
                                                        .border_1()
                                                        .border_color(if is_preview {
                                                            rgb(0xf8fafc)
                                                        } else {
                                                            border
                                                        })
                                                        .flex()
                                                        .items_center()
                                                        .gap_1p5()
                                                        .cursor_pointer()
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            cx.listener(move |app, _, _, cx| {
                                                                cx.stop_propagation();
                                                                app.toggle_preview_skill(
                                                                    sid_preview.clone(),
                                                                    cx,
                                                                );
                                                            }),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .font_weight(FontWeight::MEDIUM)
                                                                .text_color(fg)
                                                                .child(format!(
                                                                    "{} {}",
                                                                    skill.source.icon(),
                                                                    skill.name
                                                                )),
                                                        )
                                                        .child(
                                                            div()
                                                                .id(("remove-skill-chip", ix))
                                                                .px_1()
                                                                .rounded_sm()
                                                                .text_xs()
                                                                .text_color(rgb(0x94a3b8))
                                                                .hover(|s| {
                                                                    s.bg(rgb(0x334155))
                                                                        .text_color(rgb(0xf8fafc))
                                                                })
                                                                .cursor_pointer()
                                                                .child("✕")
                                                                .on_mouse_down(
                                                                    MouseButton::Left,
                                                                    cx.listener(
                                                                        move |app, _, _, cx| {
                                                                            cx.stop_propagation();
                                                                            app.remove_installed_skill(
                                                                                &sid_remove,
                                                                                cx,
                                                                            );
                                                                        },
                                                                    ),
                                                                ),
                                                        )
                                                },
                                            )),
                                    )
                                })
                                // Optional rendered-Markdown preview of clicked installed skill
                                .when_some(preview_skill, |this, skill| {
                                    this.child(
                                        div()
                                            .p_3()
                                            .rounded_md()
                                            .bg(rgb(0x020617))
                                            .border_1()
                                            .border_color(rgb(0x475569))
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
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(rgb(0xf1f5f9))
                                                            .child(format!(
                                                                "{} {} ({})",
                                                                skill.source.icon(),
                                                                skill.name,
                                                                skill.source.badge_label()
                                                            )),
                                                    )
                                                    .child(
                                                        div()
                                                            .id("close-skill-preview")
                                                            .text_xs()
                                                            .text_color(rgb(0x94a3b8))
                                                            .hover(|s| s.text_color(rgb(0xf8fafc)))
                                                            .cursor_pointer()
                                                            .child("Hide preview")
                                                            .on_mouse_down(
                                                                MouseButton::Left,
                                                                cx.listener(|app, _, _, cx| {
                                                                    cx.stop_propagation();
                                                                    app.clear_preview_skill(cx);
                                                                }),
                                                            ),
                                                    ),
                                            )
                                            .when_some(skill.source.path().map(|p| p.display().to_string()), |d, path_str| {
                                                d.child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(rgb(0x64748b))
                                                        .child(format!("Path: {path_str}")),
                                                )
                                            })
                                            .when(!skill.resource_files.is_empty(), |d| {
                                                d.child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(rgb(0x7dd3fc))
                                                        .child(format!(
                                                            "Companion files: {}",
                                                            skill.resource_files.join(", ")
                                                        )),
                                                )
                                            })
                                            .child(
                                                div()
                                                    .id("skill-preview-body")
                                                    .max_h(px(160.0))
                                                    .overflow_y_scroll()
                                                    .pt_1()
                                                    .border_t_1()
                                                    .border_color(rgb(0x1e293b))
                                                    .child(render_markdown(&skill.content)),
                                            ),
                                    )
                                })
                                // Action buttons: Preset Library, Add Skill File, Add Skill Folder
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .id("toggle-preset-library-btn")
                                                .px_3()
                                                .py_1p5()
                                                .rounded_md()
                                                .bg(if modal.library_open {
                                                    rgb(0x5b21b6)
                                                } else {
                                                    rgb(0x334155)
                                                })
                                                .hover(|s| s.bg(rgb(0x6d28d9)))
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(0xf8fafc))
                                                .cursor_pointer()
                                                .child(if modal.library_open {
                                                    "▾ Preset Library"
                                                } else {
                                                    "+ Preset Library"
                                                })
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|app, _, _, cx| {
                                                        cx.stop_propagation();
                                                        app.toggle_skill_library(cx);
                                                    }),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .id("add-skill-file-btn")
                                                .px_3()
                                                .py_1p5()
                                                .rounded_md()
                                                .bg(rgb(0x1e293b))
                                                .border_1()
                                                .border_color(rgb(0x334155))
                                                .hover(|s| {
                                                    s.bg(rgb(0x334155))
                                                        .border_color(rgb(0x34d399))
                                                })
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(0xe2e8f0))
                                                .cursor_pointer()
                                                .child("📄 Add Skill File…")
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|_app, _, _, cx| {
                                                        cx.stop_propagation();
                                                        let rx = cx.prompt_for_paths(
                                                            PathPromptOptions {
                                                                files: true,
                                                                directories: false,
                                                                multiple: true,
                                                                prompt: Some(
                                                                    "Select Skill Markdown File (SKILL.md / skills.md)"
                                                                        .into(),
                                                                ),
                                                            },
                                                        );
                                                        cx.spawn(async move |weak, cx| {
                                                            if let Ok(Ok(Some(paths))) = rx.await {
                                                                let _ =
                                                                    weak.update(cx, |app, cx| {
                                                                        app.install_skills_from_paths(
                                                                            paths, cx,
                                                                        );
                                                                    });
                                                            }
                                                        })
                                                        .detach();
                                                    }),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .id("add-skill-folder-btn")
                                                .px_3()
                                                .py_1p5()
                                                .rounded_md()
                                                .bg(rgb(0x1e293b))
                                                .border_1()
                                                .border_color(rgb(0x334155))
                                                .hover(|s| {
                                                    s.bg(rgb(0x334155))
                                                        .border_color(rgb(0x34d399))
                                                })
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(0xe2e8f0))
                                                .cursor_pointer()
                                                .child("📁 Add Skill Folder…")
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|_app, _, _, cx| {
                                                        cx.stop_propagation();
                                                        let rx = cx.prompt_for_paths(
                                                            PathPromptOptions {
                                                                files: false,
                                                                directories: true,
                                                                multiple: true,
                                                                prompt: Some(
                                                                    "Select Skill Folder"
                                                                        .into(),
                                                                ),
                                                            },
                                                        );
                                                        cx.spawn(async move |weak, cx| {
                                                            if let Ok(Ok(Some(paths))) = rx.await {
                                                                let _ =
                                                                    weak.update(cx, |app, cx| {
                                                                        app.install_skills_from_paths(
                                                                            paths, cx,
                                                                        );
                                                                    });
                                                            }
                                                        })
                                                        .detach();
                                                    }),
                                                ),
                                        ),
                                )
                                // Notice banner (import feedback or error)
                                .when_some(modal.skill_notice.clone(), |this, note| {
                                    let is_err = note.starts_with("Failed")
                                        || note.starts_with("No ")
                                        || note.starts_with("Skill ");
                                    this.child(
                                        div()
                                            .px_2p5()
                                            .py_1p5()
                                            .rounded_md()
                                            .bg(if is_err {
                                                rgba(0xef444422)
                                            } else {
                                                rgba(0x10b98122)
                                            })
                                            .text_xs()
                                            .text_color(if is_err {
                                                rgb(0xfca5a5)
                                            } else {
                                                rgb(0x6ee7b7)
                                            })
                                            .child(note),
                                    )
                                })
                                // Collapsible Preset & Workspace Skill Library Picker
                                .when(modal.library_open, |this| {
                                    this.child(
                                        div()
                                            .pt_2p5()
                                            .border_t_1()
                                            .border_color(rgb(0x1e293b))
                                            .flex()
                                            .flex_col()
                                            .gap_2p5()
                                            .child(skill_search)
                                            // Category filter pills
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_wrap()
                                                    .gap_1p5()
                                                    .children(
                                                        SkillCategoryFilter::ALL
                                                            .into_iter()
                                                            .enumerate()
                                                            .map(|(i, cat)| {
                                                                let active =
                                                                    modal.skill_category == cat;
                                                                let label = if cat
                                                                    == SkillCategoryFilter::Workspace
                                                                    && ws_skill_count > 0
                                                                {
                                                                    format!(
                                                                        "Workspace ({ws_skill_count})"
                                                                    )
                                                                } else {
                                                                    cat.label().to_string()
                                                                };
                                                                div()
                                                                    .id(("skill-cat-pill", i))
                                                                    .px_2()
                                                                    .py_0p5()
                                                                    .rounded_full()
                                                                    .bg(if active {
                                                                        rgba(0x8b5cf633)
                                                                    } else {
                                                                        rgb(0x1e293b)
                                                                    })
                                                                    .border_1()
                                                                    .border_color(if active {
                                                                        rgb(0x8b5cf6)
                                                                    } else {
                                                                        rgb(0x334155)
                                                                    })
                                                                    .text_xs()
                                                                    .text_color(if active {
                                                                        rgb(0xddd6fe)
                                                                    } else {
                                                                        rgb(0x94a3b8)
                                                                    })
                                                                    .cursor_pointer()
                                                                    .child(label)
                                                                    .on_mouse_down(
                                                                        MouseButton::Left,
                                                                        cx.listener(
                                                                            move |app, _, _, cx| {
                                                                                cx.stop_propagation();
                                                                                app.set_skill_category(
                                                                                    cat, cx,
                                                                                );
                                                                            },
                                                                        ),
                                                                    )
                                                            }),
                                                    ),
                                            )
                                            // 2-column grid of toggleable skill cards
                                            .when(catalog_rows.is_empty(), |d| {
                                                d.child(
                                                    div()
                                                        .py_3()
                                                        .text_xs()
                                                        .text_color(rgb(0x64748b))
                                                        .child("No skills match this filter."),
                                                )
                                            })
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap_2()
                                                    .children(catalog_rows.into_iter().enumerate().map(
                                                        |(row_ix, (left, right))| {
                                                            let left_installed =
                                                                installed_ids.contains(&left.id);
                                                            let right_pair = right.map(|r| {
                                                                let inst =
                                                                    installed_ids.contains(&r.id);
                                                                (r, inst)
                                                            });
                                                            div()
                                                                .flex()
                                                                .gap_2()
                                                                .child(render_library_card(
                                                                    row_ix * 2,
                                                                    left,
                                                                    left_installed,
                                                                    cx,
                                                                ))
                                                                .child(match right_pair {
                                                                    Some((r, inst)) => {
                                                                        render_library_card(
                                                                            row_ix * 2 + 1,
                                                                            r,
                                                                            inst,
                                                                            cx,
                                                                        )
                                                                        .into_any_element()
                                                                    }
                                                                    None => div()
                                                                        .flex_1()
                                                                        .into_any_element(),
                                                                })
                                                        },
                                                    )),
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
                // 3. Sticky Footer
                .child(
                    div()
                        .flex_shrink_0()
                        .px_6()
                        .py_3p5()
                        .border_t_1()
                        .border_color(rgb(0x334155))
                        .flex()
                        .justify_end()
                        .gap_2()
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
                                .font_weight(FontWeight::SEMIBOLD)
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

fn render_library_card(
    ix: usize,
    skill: InstalledSkill,
    installed: bool,
    cx: &mut Context<KanbanApp>,
) -> impl IntoElement {
    let skill_for_click = skill.clone();
    let desc_line = summarize_one_line(&skill.description, 88);
    div()
        .id(("skill-lib-card", ix))
        .flex_1()
        .min_w_0()
        .p_2p5()
        .rounded_md()
        .bg(if installed {
            rgba(0x8b5cf622)
        } else {
            rgb(0x1e293b)
        })
        .border_1()
        .border_color(if installed {
            rgb(0x8b5cf6)
        } else {
            rgb(0x334155)
        })
        .hover(|s| s.border_color(rgb(0xa78bfa)))
        .cursor_pointer()
        .flex()
        .flex_col()
        .gap_1()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |app, _, _, cx| {
                cx.stop_propagation();
                app.toggle_catalog_skill(skill_for_click.clone(), cx);
            }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_1p5()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(0xf8fafc))
                        .child(format!("{} {}", skill.source.icon(), skill.name)),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .px_1p5()
                        .py_0p5()
                        .rounded_sm()
                        .bg(if installed {
                            rgb(0x5b21b6)
                        } else {
                            rgb(0x0f172a)
                        })
                        .text_xs()
                        .text_color(if installed {
                            rgb(0xf5f3ff)
                        } else {
                            rgb(0x94a3b8)
                        })
                        .child(if installed { "✓ Added" } else { "+ Add" }),
                ),
        )
        .child(
            div()
                .text_xs()
                .text_color(rgb(0x94a3b8))
                .child(desc_line),
        )
}

pub fn skill_source_colors(source: &SkillSource) -> (gpui::Rgba, gpui::Rgba, gpui::Rgba) {
    match source {
        SkillSource::Preset { .. } => (rgba(0x8b5cf622), rgb(0x7c3aed), rgb(0xddd6fe)),
        SkillSource::Workspace { .. } => (rgba(0x38bdf822), rgb(0x0284c7), rgb(0x7dd3fc)),
        SkillSource::LocalFile { .. } | SkillSource::LocalFolder { .. } => {
            (rgba(0x10b98122), rgb(0x059669), rgb(0x6ee7b7))
        }
    }
}

fn field_block(label: &'static str, input: Entity<TextInput>) -> impl IntoElement {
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
