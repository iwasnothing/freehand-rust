use crate::coding::{
    detect_test_command, detect_workspace_language, normalize_repo_url, resolve_clone_target,
    GitHubRepoSummary, ProgrammingLanguage, TaskType,
};
use crate::research::{
    scan_source_docs_summary, DecisionModelMode, SampleReportTemplate, DEFAULT_OUTPUT_FOLDER,
    DEFAULT_SOURCE_SUBFOLDER,
};
use crate::skills::{
    default_coding_skill_for_language, discover_workspace_skills, preset_skills_for_task,
    InstalledSkill, SkillSource,
};
use crate::ui::board::KanbanApp;
use crate::ui::markdown::{render_markdown, summarize_one_line};
use crate::ui::scrollbar::render_vertical_scrollbar;
use crate::ui::text_input::TextInput;
use gpui::{
    div, prelude::*, px, rgb, rgba, Context, Entity, FontWeight, MouseButton, PathPromptOptions,
    ScrollHandle,
};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub fn objective_placeholder_for(task_type: TaskType) -> &'static str {
    match task_type {
        TaskType::Coding => "e.g. Add rate limiter with unit tests",
        TaskType::Research => "e.g. Synthesize Q4 market trends and risks from source docs",
        TaskType::General => "e.g. Summarize quarterly metrics into report.md",
    }
}

pub fn description_placeholder_for(task_type: TaskType) -> &'static str {
    match task_type {
        TaskType::Coding => "Detailed coding instructions, files, and constraints...",
        TaskType::Research => {
            "Content details, required sections, key questions, audience, and citations..."
        }
        TaskType::General => "Detailed task instructions and context...",
    }
}

pub fn acceptance_placeholder_for(task_type: TaskType) -> &'static str {
    match task_type {
        TaskType::Coding => {
            "- Feature implemented cleanly\n- Unit & integration tests added and all tests pass"
        }
        TaskType::Research => {
            "- Every claim grounded in source docs with inline citations\n- All requested sections covered completely\n- Output saved to the configured report folder"
        }
        TaskType::General => "- Output file created in workspace\n- Meets all requirements cleanly",
    }
}

pub fn skill_search_placeholder_for(task_type: TaskType) -> &'static str {
    match task_type {
        TaskType::Coding => "Filter best-practice or workspace skills...",
        TaskType::Research => "Filter research report or workspace skills...",
        TaskType::General => "Filter preset or workspace skills...",
    }
}

/// Validates the Workspace Folder input live so task text or missing folders are caught
/// before the user attempts to submit.
pub fn validate_workspace_input(raw: &str, will_auto_clone: bool) -> Result<(), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Workspace folder is required.".into());
    }
    if trimmed.contains('\n')
        || trimmed.contains('\r')
        || trimmed.starts_with("- ")
        || trimmed.starts_with("* ")
        || trimmed.starts_with("# ")
        || trimmed.contains("pub fn ")
        || trimmed.contains("def ")
        || trimmed.contains("function ")
    {
        return Err(
            "Looks like task text rather than a folder path — enter or browse for a local directory."
                .into(),
        );
    }

    let path = Path::new(trimmed);
    if !will_auto_clone {
        if !path.exists() {
            return Err(format!(
                "Folder does not exist: {} — browse or enter a valid directory.",
                path.display()
            ));
        }
        if !path.is_dir() {
            return Err(format!(
                "Path is not a directory: {}",
                path.display()
            ));
        }
    } else if path.exists() && !path.is_dir() {
        return Err(format!("Path is not a directory: {}", path.display()));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillCategoryFilter {
    All,
    BestPractice,
    Testing,
    Research,
    Workspace,
    Language,
    Ui,
    Quality,
    Workflow,
    Docs,
}

impl SkillCategoryFilter {
    pub const GENERAL_ALL: [SkillCategoryFilter; 7] = [
        SkillCategoryFilter::All,
        SkillCategoryFilter::Workspace,
        SkillCategoryFilter::Language,
        SkillCategoryFilter::Ui,
        SkillCategoryFilter::Quality,
        SkillCategoryFilter::Workflow,
        SkillCategoryFilter::Docs,
    ];

    pub const CODING_ALL: [SkillCategoryFilter; 6] = [
        SkillCategoryFilter::All,
        SkillCategoryFilter::BestPractice,
        SkillCategoryFilter::Testing,
        SkillCategoryFilter::Workspace,
        SkillCategoryFilter::Quality,
        SkillCategoryFilter::Workflow,
    ];

    pub const RESEARCH_ALL: [SkillCategoryFilter; 5] = [
        SkillCategoryFilter::All,
        SkillCategoryFilter::Research,
        SkillCategoryFilter::Workspace,
        SkillCategoryFilter::Quality,
        SkillCategoryFilter::Docs,
    ];

    pub fn for_task_type(task_type: TaskType) -> &'static [SkillCategoryFilter] {
        match task_type {
            TaskType::Coding => &Self::CODING_ALL,
            TaskType::Research => &Self::RESEARCH_ALL,
            TaskType::General => &Self::GENERAL_ALL,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SkillCategoryFilter::All => "All",
            SkillCategoryFilter::BestPractice => "Best Practice",
            SkillCategoryFilter::Testing => "Testing",
            SkillCategoryFilter::Research => "Research",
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
            SkillCategoryFilter::BestPractice => {
                skill.category.eq_ignore_ascii_case("Best Practice")
            }
            SkillCategoryFilter::Testing => skill.category.eq_ignore_ascii_case("Testing"),
            SkillCategoryFilter::Research => skill.category.eq_ignore_ascii_case("Research"),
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
    pub task_type: TaskType,
    pub scroll_handle: ScrollHandle,
    // Coding ticket fields
    pub repo_url: Entity<TextInput>,
    pub repo_branch: Entity<TextInput>,
    pub language: ProgrammingLanguage,
    pub detected_language: Option<ProgrammingLanguage>,
    pub run_all_tests: bool,
    pub test_command: Entity<TextInput>,
    pub repo_cloned: bool,
    pub cloning: bool,
    pub clone_seq: u64,
    pub clone_notice: Option<String>,
    pub clone_error: Option<String>,
    pub gh_picker_open: bool,
    pub gh_loading: bool,
    pub gh_repos: Vec<GitHubRepoSummary>,
    pub gh_error: Option<String>,
    // Research ticket fields
    pub source_docs_subfolder: Entity<TextInput>,
    pub source_url_input: Entity<TextInput>,
    pub importing_url: bool,
    pub url_import_notice: Option<String>,
    pub url_import_error: Option<String>,
    pub output_folder: Entity<TextInput>,
    pub output_filename: Entity<TextInput>,
    pub sample_template: Option<SampleReportTemplate>,
    pub match_sample_format: bool,
    pub sample_template_preview_open: bool,
    pub template_error: Option<String>,
    // Base ticket fields
    pub objective: Entity<TextInput>,
    pub description: Entity<TextInput>,
    pub acceptance_criteria: Entity<TextInput>,
    pub workspace: Entity<TextInput>,
    // Agent Skills
    pub skills: Vec<InstalledSkill>,
    pub available_workspace_skills: Vec<InstalledSkill>,
    pub library_open: bool,
    pub skill_search: Entity<TextInput>,
    pub skill_category: SkillCategoryFilter,
    pub preview_skill_id: Option<String>,
    pub skill_notice: Option<String>,
    // AI draft & error state
    pub generating: bool,
    pub generation_seq: u64,
    pub ai_draft_applied: bool,
    pub error: Option<String>,
}

impl CreateTicketModalState {
    pub fn new(default_workspace: &Path, cx: &mut Context<KanbanApp>) -> Self {
        let initial_type = TaskType::Coding;
        let repo_url = cx.new(|cx| {
            TextInput::new(
                cx,
                "https://github.com/owner/repo or owner/repo (optional)",
                false,
                1,
            )
        });
        let repo_branch = cx.new(|cx| TextInput::new(cx, "branch (default)", false, 1));
        let test_command = cx.new(|cx| {
            TextInput::new(
                cx,
                "Auto-detect (e.g. cargo test, npm test, pytest, go test ./...)",
                false,
                1,
            )
        });
        let source_docs_subfolder = cx.new(|cx| {
            let mut input = TextInput::new(cx, DEFAULT_SOURCE_SUBFOLDER, false, 1);
            input.set_text(DEFAULT_SOURCE_SUBFOLDER.to_string(), cx);
            input
        });
        let source_url_input = cx.new(|cx| {
            TextInput::new(
                cx,
                "https://example.com/report.pdf or webpage URL to download into source folder",
                false,
                1,
            )
        });
        let output_folder = cx.new(|cx| {
            let mut input = TextInput::new(cx, DEFAULT_OUTPUT_FOLDER, false, 1);
            input.set_text(DEFAULT_OUTPUT_FOLDER.to_string(), cx);
            input
        });
        let output_filename = cx.new(|cx| {
            TextInput::new(cx, "Optional (auto-named from objective, e.g. q4-report.md)", false, 1)
        });
        let objective =
            cx.new(|cx| TextInput::new(cx, objective_placeholder_for(initial_type), false, 1));
        let description = cx.new(|cx| {
            TextInput::new(cx, description_placeholder_for(initial_type), true, 5)
                .with_fixed_lines(5)
        });
        let acceptance_criteria = cx.new(|cx| {
            TextInput::new(cx, acceptance_placeholder_for(initial_type), true, 5)
                .with_fixed_lines(5)
        });
        let ws_str = default_workspace.to_string_lossy().to_string();
        let workspace = cx.new(|cx| {
            let mut input = TextInput::new(cx, "/path/to/workspace", false, 1);
            input.set_text(ws_str, cx);
            input
        });
        let skill_search = cx.new(|cx| {
            TextInput::new(cx, skill_search_placeholder_for(initial_type), false, 1)
        });

        let available_workspace_skills = discover_workspace_skills(default_workspace);
        let detected_language = detect_workspace_language(default_workspace);
        let mut skills = Vec::new();
        let mut skill_notice = None;
        if let Some(lang) = detected_language {
            if let Some(bp) = default_coding_skill_for_language(lang) {
                skill_notice = Some(format!(
                    "Auto-loaded {} for detected {} workspace.",
                    bp.name,
                    lang.label()
                ));
                skills.push(bp);
            }
        }

        Self {
            task_type: initial_type,
            scroll_handle: ScrollHandle::new(),
            repo_url,
            repo_branch,
            language: ProgrammingLanguage::Auto,
            detected_language,
            run_all_tests: true,
            test_command,
            repo_cloned: false,
            cloning: false,
            clone_seq: 0,
            clone_notice: None,
            clone_error: None,
            gh_picker_open: false,
            gh_loading: false,
            gh_repos: Vec::new(),
            gh_error: None,
            source_docs_subfolder,
            source_url_input,
            importing_url: false,
            url_import_notice: None,
            url_import_error: None,
            output_folder,
            output_filename,
            sample_template: None,
            match_sample_format: false,
            sample_template_preview_open: false,
            template_error: None,
            objective,
            description,
            acceptance_criteria,
            workspace,
            skills,
            available_workspace_skills,
            library_open: false,
            skill_search,
            skill_category: SkillCategoryFilter::All,
            preview_skill_id: None,
            skill_notice,
            generating: false,
            generation_seq: 0,
            ai_draft_applied: false,
            error: None,
        }
    }

    pub fn effective_language(&self) -> Option<ProgrammingLanguage> {
        if self.language != ProgrammingLanguage::Auto {
            Some(self.language)
        } else {
            self.detected_language
        }
    }
}

pub fn render_create_ticket_modal(
    modal: &CreateTicketModalState,
    decision_model_mode: DecisionModelMode,
    gemini_decision_model: &str,
    gemini_key_ready: bool,
    cx: &mut Context<KanbanApp>,
) -> impl IntoElement {
    let is_coding = modal.task_type == TaskType::Coding;
    let is_research = modal.task_type == TaskType::Research;
    let error = modal.error.clone();
    let generating = modal.generating;
    let objective = modal.objective.clone();
    let description = modal.description.clone();
    let acceptance_criteria = modal.acceptance_criteria.clone();
    let workspace = modal.workspace.clone();
    let repo_url_input = modal.repo_url.clone();
    let repo_branch_input = modal.repo_branch.clone();
    let test_command_input = modal.test_command.clone();
    let source_docs_input = modal.source_docs_subfolder.clone();
    let output_folder_input = modal.output_folder.clone();
    let output_filename_input = modal.output_filename.clone();
    let skill_search = modal.skill_search.clone();
    let search_query = modal.skill_search.read(cx).text().trim().to_lowercase();

    let obj_text = modal.objective.read(cx).text();
    let ac_text = modal.acceptance_criteria.read(cx).text();
    let ws_raw = modal.workspace.read(cx).text();
    let ws_path = PathBuf::from(ws_raw.trim());
    let repo_url_text = modal.repo_url.read(cx).text();
    let source_sub_text = modal.source_docs_subfolder.read(cx).text();
    let output_sub_text = modal.output_folder.read(cx).text();
    let output_file_text = modal.output_filename.read(cx).text();
    let effective_lang = modal.effective_language();
    let detected_test_cmd = detect_test_command(&ws_path, effective_lang);

    let repo_url_err = if is_coding && !repo_url_text.trim().is_empty() {
        normalize_repo_url(&repo_url_text).err()
    } else {
        None
    };
    let will_auto_clone = is_coding
        && !repo_url_text.trim().is_empty()
        && repo_url_err.is_none()
        && !modal.repo_cloned;
    let workspace_validation = validate_workspace_input(&ws_raw, will_auto_clone);
    let workspace_err = workspace_validation.as_ref().err().cloned();

    let research_docs_summary = if is_research && workspace_validation.is_ok() {
        Some(scan_source_docs_summary(
            &ws_path,
            source_sub_text.trim(),
            if output_sub_text.trim().is_empty() {
                None
            } else {
                Some(output_sub_text.trim())
            },
        ))
    } else {
        None
    };
    let research_source_err: Option<String> = if is_research {
        if source_sub_text.trim().is_empty() {
            Some("Source docs subfolder is required.".into())
        } else if let Some(ref summary) = research_docs_summary {
            if !summary.exists {
                let resolved =
                    crate::research::resolve_workspace_subdir(&ws_path, source_sub_text.trim());
                Some(format!(
                    "Folder does not exist: {} — create it or browse to an existing subfolder.",
                    resolved.display()
                ))
            } else if summary.total_supported() == 0 {
                Some(
                    "No supported documents (.md, .txt, .pdf, .docx, .csv, .html) found in source folder."
                        .into(),
                )
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };
    let research_output_err: Option<String> = if is_research && output_sub_text.trim().is_empty() {
        Some("Output report folder is required.".into())
    } else {
        None
    };

    let can_submit = !modal.cloning
        && repo_url_err.is_none()
        && research_source_err.is_none()
        && research_output_err.is_none()
        && !obj_text.trim().is_empty()
        && !ac_text.trim().is_empty()
        && workspace_validation.is_ok();
    let submit_block_hint: Option<&'static str> = if modal.cloning {
        Some("Waiting for repository clone…")
    } else if repo_url_err.is_some() {
        Some("Fix GitHub repository URL to create ticket")
    } else if workspace_err.is_some() {
        Some("Fix workspace folder path to create ticket")
    } else if research_source_err.is_some() {
        Some("Select a source docs subfolder containing at least 1 supported document")
    } else if research_output_err.is_some() {
        Some("Specify an output report folder to create ticket")
    } else if obj_text.trim().is_empty() {
        Some(if is_research {
            "Enter a Research Objective / Goal to create ticket"
        } else {
            "Enter an Objective to create ticket"
        })
    } else if ac_text.trim().is_empty() {
        Some("Enter Acceptance Criteria to create ticket")
    } else {
        None
    };

    let clone_dest_preview = if !repo_url_text.trim().is_empty() && !modal.repo_cloned {
        normalize_repo_url(&repo_url_text)
            .ok()
            .map(|n| resolve_clone_target(&ws_path, &n.repo_name).display().to_string())
    } else {
        None
    };

    let installed_ids: HashSet<String> = modal.skills.iter().map(|s| s.id.clone()).collect();
    let preview_skill = modal
        .preview_skill_id
        .as_deref()
        .and_then(|pid| modal.skills.iter().find(|s| s.id == pid))
        .cloned();
    let ws_skill_count = modal.available_workspace_skills.len();

    // Build combined catalog: for Coding/Research tickets, task presets lead the library
    let mut catalog: Vec<InstalledSkill> = Vec::new();
    let presets = preset_skills_for_task(modal.task_type, effective_lang);
    if is_coding || is_research {
        catalog.extend(presets);
        catalog.extend(modal.available_workspace_skills.iter().cloned());
    } else {
        catalog.extend(modal.available_workspace_skills.iter().cloned());
        catalog.extend(presets);
    }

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

    let skill_section_title = if is_coding {
        match effective_lang {
            Some(lang) => format!("Coding Best-Practice Skills ({})", lang.label()),
            None => "Coding Best-Practice Skills".to_string(),
        }
    } else if is_research {
        "Research Report Skills".to_string()
    } else {
        "Agent Skills (Optional)".to_string()
    };

    let preset_btn_label = if modal.library_open {
        if is_coding {
            "▾ Best-Practice Library"
        } else if is_research {
            "▾ Research Skill Library"
        } else {
            "▾ Preset Library"
        }
    } else if is_coding {
        "+ Best-Practice Library"
    } else if is_research {
        "+ Research Skill Library"
    } else {
        "+ Preset Library"
    };

    let submit_label = if is_coding {
        "Create Coding Ticket -> To-Do"
    } else if is_research {
        "Create Research Ticket -> To-Do"
    } else {
        "Create Ticket -> To-Do"
    };

    div()
        .id("create-ticket-backdrop")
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
                this.close_create_modal(cx);
            }),
        )
        .child(
            div()
                .id("create-ticket-dialog")
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .w(px(760.0))
                .max_w_full()
                .h_full()
                .max_h(px(840.0))
                .overflow_hidden()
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
                        .bg(rgb(0x1e293b))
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
                                .flex()
                                .items_center()
                                .gap_2p5()
                                .child(
                                    div()
                                        .text_lg()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(0xf8fafc))
                                        .child("Create Task Ticket"),
                                )
                                .child(
                                    div()
                                        .px_2()
                                        .py_0p5()
                                        .rounded_full()
                                        .bg(if is_coding {
                                            rgba(0x10b98122)
                                        } else if is_research {
                                            rgba(0xa855f722)
                                        } else {
                                            rgba(0x38bdf822)
                                        })
                                        .border_1()
                                        .border_color(rgb(modal.task_type.accent_hex()))
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(if is_coding {
                                            rgb(0x6ee7b7)
                                        } else if is_research {
                                            rgb(0xd8b4fe)
                                        } else {
                                            rgb(0x7dd3fc)
                                        })
                                        .child(format!(
                                            "{} {}",
                                            modal.task_type.icon(),
                                            modal.task_type.label()
                                        )),
                                ),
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
                // 2. Scrollable Form Body (with visible vertical scrollbar)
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
                                .id("create-ticket-scroll-body")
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
                                // Step 1: Task Type Selector (Coding | Research | General)
                                .child(
                                    div()
                                        .flex_shrink_0()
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
                                                        .text_color(rgb(0xcbd5e1))
                                                        .child("Task Type"),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(rgb(0x64748b))
                                                        .child("Select a task workflow (extends base form)"),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_row()
                                                .gap_2p5()
                                                .children(TaskType::ALL.into_iter().enumerate().map(
                                                    |(ix, tt)| {
                                                        let active = modal.task_type == tt;
                                                        let accent = rgb(tt.accent_hex());
                                                        div()
                                                            .id(("task-type-card", ix))
                                                            .flex_1()
                                                            .min_w_0()
                                                            .p_2p5()
                                                            .rounded_lg()
                                                            .bg(if active {
                                                                match tt {
                                                                    TaskType::Coding => {
                                                                        rgba(0x10b9811a)
                                                                    }
                                                                    TaskType::Research => {
                                                                        rgba(0xa855f71a)
                                                                    }
                                                                    TaskType::General => {
                                                                        rgba(0x38bdf81a)
                                                                    }
                                                                }
                                                            } else {
                                                                rgb(0x0f172a)
                                                            })
                                                    .border_1()
                                                    .border_color(if active {
                                                        accent
                                                    } else {
                                                        rgb(0x334155)
                                                    })
                                                    .hover(|s| s.border_color(accent))
                                                    .cursor_pointer()
                                                    .flex()
                                                    .flex_col()
                                                    .gap_1()
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(move |app, _, _, cx| {
                                                            cx.stop_propagation();
                                                            app.set_create_task_type(tt, cx);
                                                        }),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .justify_between()
                                                            .child(
                                                                div()
                                                                    .text_sm()
                                                                    .font_weight(FontWeight::SEMIBOLD)
                                                                    .text_color(rgb(0xf8fafc))
                                                                    .child(format!(
                                                                        "{} {}",
                                                                        tt.icon(),
                                                                        tt.label()
                                                                    )),
                                                            )
                                                            .when(active, |d| {
                                                                d.child(
                                                                    div()
                                                                        .px_1p5()
                                                                        .py_0p5()
                                                                        .rounded_sm()
                                                                        .bg(accent)
                                                                        .text_xs()
                                                                        .font_weight(
                                                                            FontWeight::BOLD,
                                                                        )
                                                                        .text_color(rgb(0x020617))
                                                                        .child("Selected"),
                                                                )
                                                            }),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(rgb(0x94a3b8))
                                                            .child(tt.subtitle()),
                                                    )
                                            },
                                        )),
                                ),
                        )
                        // Step 2 (Coding only): GitHub Repo Clone + Language + Test Evaluation Setup
                        .when(is_coding, |body| {
                            body.child(render_coding_setup_card(
                                modal,
                                repo_url_input,
                                repo_branch_input,
                                test_command_input,
                                !repo_url_text.trim().is_empty(),
                                repo_url_err,
                                clone_dest_preview,
                                detected_test_cmd,
                                cx,
                            ))
                        })
                        // Step 2 (Research only): Source Docs + Output Folder + Sample Format Template + Decision Model indicator
                        .when(is_research, |body| {
                            body.child(render_research_setup_card(
                                modal,
                                source_docs_input,
                                output_folder_input,
                                output_filename_input,
                                &ws_path,
                                &obj_text,
                                &source_sub_text,
                                &output_sub_text,
                                &output_file_text,
                                research_docs_summary,
                                research_source_err,
                                research_output_err,
                                decision_model_mode,
                                gemini_decision_model,
                                gemini_key_ready,
                                cx,
                            ))
                        })
                        // Base Form Fields: Objective, AI Draft, Description, Acceptance Criteria, Workspace
                        .child(div().flex_shrink_0().child(field_block(
                            if is_research {
                                "Research Objective / Goal *"
                            } else {
                                "Objective *"
                            },
                            objective,
                        )))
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
                                        .child(if is_coding {
                                            "Use AI to draft Coding Description & Test-Verified Acceptance Criteria"
                                        } else if is_research {
                                            "Use AI to draft Content Details & Grounded Research Acceptance Criteria"
                                        } else {
                                            "Use AI to draft Task Description & Acceptance Criteria (uses installed skills too)"
                                        }),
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
                        .when(modal.ai_draft_applied, |body| {
                            body.child(
                                div()
                                    .flex_shrink_0()
                                    .px_2p5()
                                    .py_1()
                                    .rounded_md()
                                    .bg(rgba(0x8b5cf61a))
                                    .border_1()
                                    .border_color(rgba(0x8b5cf655))
                                    .text_xs()
                                    .text_color(rgb(0xc4b5fd))
                                    .child("✨ AI draft applied — review and trim scope if needed."),
                            )
                        })
                        .child(div().flex_shrink_0().child(field_block(
                            if is_research {
                                "Content Details & Required Sections"
                            } else {
                                "Task Description"
                            },
                            description,
                        )))
                        .child(
                            div()
                                .flex_shrink_0()
                                .child(field_block("Acceptance Criteria *", acceptance_criteria)),
                        )
                        // Workspace Folder (Local folder or clone base/destination)
                        .child(
                            div()
                                .flex_shrink_0()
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
                                                .child(if is_coding {
                                                    "Local Workspace Folder *"
                                                } else {
                                                    "Workspace Folder *"
                                                }),
                                        )
                                        .when(is_coding && modal.repo_cloned, |d| {
                                            d.child(
                                                div()
                                                    .text_xs()
                                                    .text_color(rgb(0x6ee7b7))
                                                    .child("✓ Linked to cloned repository"),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .gap_2()
                                        .items_center()
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .rounded_md()
                                                .when(workspace_err.is_some(), |d| {
                                                    d.border_1().border_color(rgb(0xef4444))
                                                })
                                                .child(workspace),
                                        )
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
                                )
                                .when_some(workspace_err, |d, err| {
                                    d.child(
                                        div()
                                            .px_2p5()
                                            .py_1()
                                            .rounded_md()
                                            .bg(rgba(0xef44441a))
                                            .border_1()
                                            .border_color(rgba(0xef444466))
                                            .text_xs()
                                            .text_color(rgb(0xfca5a5))
                                            .child(format!("⚠ {err}")),
                                    )
                                }),
                        )
                        // Agent Skills Section (Language Best-Practice Library when Coding)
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
                                                        .child(skill_section_title),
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
                                            .when_some(
                                                skill.source.path().map(|p| p.display().to_string()),
                                                |d, path_str| {
                                                    d.child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(rgb(0x64748b))
                                                            .child(format!("Path: {path_str}")),
                                                    )
                                                },
                                            )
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
                                                .child(preset_btn_label)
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
                                // Notice banner (import feedback or auto-loaded language skill)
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
                                    let categories =
                                        SkillCategoryFilter::for_task_type(modal.task_type);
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
                                                        categories
                                                            .iter()
                                                            .copied()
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
                        .child(render_vertical_scrollbar(
                            "create-modal-sb",
                            &modal.scroll_handle,
                            cx,
                        )),
                )
                // 3. Sticky Footer
                .child(
                    div()
                        .flex_shrink_0()
                        .bg(rgb(0x1e293b))
                        .px_6()
                        .py_3p5()
                        .border_t_1()
                        .border_color(rgb(0x334155))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .text_color(if submit_block_hint.is_some() {
                                    rgb(0xfbbf24)
                                } else {
                                    rgb(0x64748b)
                                })
                                .child(
                                    submit_block_hint
                                        .unwrap_or("Ready to enqueue ticket in To-Do"),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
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
                                        .bg(if !can_submit {
                                            rgb(0x334155)
                                        } else if is_coding {
                                            rgb(0x059669)
                                        } else if is_research {
                                            rgb(0x7c3aed)
                                        } else {
                                            rgb(0x0284c7)
                                        })
                                        .hover(|s| {
                                            if !can_submit {
                                                s
                                            } else if is_coding {
                                                s.bg(rgb(0x047857))
                                            } else if is_research {
                                                s.bg(rgb(0x6d28d9))
                                            } else {
                                                s.bg(rgb(0x0369a1))
                                            }
                                        })
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(if can_submit {
                                            rgb(0xffffff)
                                        } else {
                                            rgb(0x94a3b8)
                                        })
                                        .when(can_submit, |d| {
                                            d.cursor_pointer().on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.submit_create_ticket(cx);
                                                }),
                                            )
                                        })
                                        .child(submit_label),
                                ),
                        ),
                ),
        )
}

#[allow(clippy::too_many_arguments)]
fn render_coding_setup_card(
    modal: &CreateTicketModalState,
    repo_url_input: Entity<TextInput>,
    repo_branch_input: Entity<TextInput>,
    test_command_input: Entity<TextInput>,
    has_repo_url: bool,
    repo_url_err: Option<String>,
    clone_dest_preview: Option<String>,
    detected_test_cmd: Option<String>,
    cx: &mut Context<KanbanApp>,
) -> impl IntoElement {
    let cloning = modal.cloning;
    let gh_loading = modal.gh_loading;
    let can_clone_now = !cloning && has_repo_url && repo_url_err.is_none();

    div()
        .flex_shrink_0()
        .p_3()
        .rounded_lg()
        .bg(rgb(0x0f172a))
        .border_1()
        .border_color(rgba(0x10b98166))
        .flex()
        .flex_col()
        .gap_2p5()
        // Card Header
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
                                .text_color(rgb(0x6ee7b7))
                                .child("💻 Coding Ticket Setup"),
                        )
                        .when(modal.repo_cloned, |d| {
                            d.child(
                                div()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded_sm()
                                    .bg(rgba(0x10b98122))
                                    .text_xs()
                                    .text_color(rgb(0x6ee7b7))
                                    .child("✓ Repo Cloned"),
                            )
                        }),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(0x64748b))
                        .child("GitHub clone • language skills • full test gate"),
                ),
        )
        // Sub-section A: GitHub Repository URL + Branch + Browse GitHub + Clone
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
                                .child("GitHub Repository (Clone to Local)"),
                        )
                        .child(
                            div()
                                .id("browse-github-repos-btn")
                                .px_2()
                                .py_0p5()
                                .rounded_md()
                                .bg(if modal.gh_picker_open {
                                    rgb(0x334155)
                                } else {
                                    rgb(0x1e293b)
                                })
                                .border_1()
                                .border_color(rgb(0x334155))
                                .hover(|s| s.border_color(rgb(0x38bdf8)))
                                .text_xs()
                                .text_color(rgb(0x7dd3fc))
                                .cursor_pointer()
                                .child(if gh_loading {
                                    "Loading GitHub repos…"
                                } else if modal.gh_picker_open {
                                    "▾ Hide GitHub Repos"
                                } else {
                                    "🐙 Choose from GitHub…"
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|app, _, _, cx| {
                                        cx.stop_propagation();
                                        app.toggle_github_repo_picker(cx);
                                    }),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .rounded_md()
                                .when(repo_url_err.is_some(), |d| {
                                    d.border_1().border_color(rgb(0xef4444))
                                })
                                .child(repo_url_input),
                        )
                        .child(div().w(px(136.0)).flex_shrink_0().child(repo_branch_input))
                        .child(
                            div()
                                .id("clone-github-repo-btn")
                                .flex_shrink_0()
                                .px_3()
                                .py_2()
                                .rounded_md()
                                .bg(if can_clone_now {
                                    rgb(0x059669)
                                } else {
                                    rgb(0x334155)
                                })
                                .hover(|s| {
                                    if can_clone_now {
                                        s.bg(rgb(0x047857))
                                    } else {
                                        s
                                    }
                                })
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if can_clone_now {
                                    rgb(0xffffff)
                                } else {
                                    rgb(0x94a3b8)
                                })
                                .when(can_clone_now, |d| {
                                    d.cursor_pointer().on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|app, _, _, cx| {
                                            cx.stop_propagation();
                                            app.clone_create_github_repo(cx);
                                        }),
                                    )
                                })
                                .child(if cloning { "Cloning…" } else { "Clone Now" }),
                        ),
                )
                .when_some(repo_url_err, |d, err| {
                    d.child(
                        div()
                            .px_2p5()
                            .py_1()
                            .rounded_md()
                            .bg(rgba(0xef44441a))
                            .border_1()
                            .border_color(rgba(0xef444466))
                            .text_xs()
                            .text_color(rgb(0xfca5a5))
                            .child(format!("⚠ {err}")),
                    )
                })
                // Optional inline GitHub Repo Picker (from `gh repo list`)
                .when(modal.gh_picker_open, |d| {
                    d.child(
                        div()
                            .p_2p5()
                            .rounded_md()
                            .bg(rgb(0x020617))
                            .border_1()
                            .border_color(rgb(0x334155))
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .when(gh_loading, |box_div| {
                                box_div.child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(0x94a3b8))
                                        .child("Fetching your GitHub repositories via `gh`…"),
                                )
                            })
                            .when_some(modal.gh_error.clone(), |box_div, err| {
                                box_div.child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(0xfbbf24))
                                        .child(err),
                                )
                            })
                            .when(!gh_loading && modal.gh_error.is_none() && modal.gh_repos.is_empty(), |box_div| {
                                box_div.child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(0x64748b))
                                        .child("No GitHub repositories found for this account."),
                                )
                            })
                            .when(!modal.gh_repos.is_empty(), |box_div| {
                                box_div.child(
                                    div()
                                        .id("gh-repo-list-scroll")
                                        .max_h(px(150.0))
                                        .overflow_y_scroll()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .children(modal.gh_repos.iter().enumerate().map(
                                            |(ix, repo)| {
                                                let repo_clone = repo.clone();
                                                let desc = summarize_one_line(&repo.description, 68);
                                                div()
                                                    .id(("gh-repo-option", ix))
                                                    .flex_shrink_0()
                                                    .px_2p5()
                                                    .py_1p5()
                                                    .rounded_md()
                                                    .bg(rgb(0x0f172a))
                                                    .border_1()
                                                    .border_color(rgb(0x1e293b))
                                                    .hover(|s| {
                                                        s.bg(rgb(0x1e293b))
                                                            .border_color(rgb(0x38bdf8))
                                                    })
                                                    .cursor_pointer()
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap_2()
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(move |app, _, _, cx| {
                                                            cx.stop_propagation();
                                                            app.select_github_repo(
                                                                repo_clone.clone(),
                                                                cx,
                                                            );
                                                        }),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .flex()
                                                            .flex_col()
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .font_weight(
                                                                        FontWeight::SEMIBOLD,
                                                                    )
                                                                    .text_color(rgb(0xf8fafc))
                                                                    .child(
                                                                        repo.name_with_owner.clone(),
                                                                    ),
                                                            )
                                                            .when(!desc.is_empty(), |sub| {
                                                                sub.child(
                                                                    div()
                                                                        .text_xs()
                                                                        .text_color(rgb(0x94a3b8))
                                                                        .child(desc),
                                                                )
                                                            }),
                                                    )
                                                    .when_some(
                                                        repo.primary_language.clone(),
                                                        |row, lang_name| {
                                                            row.child(
                                                                div()
                                                                    .flex_shrink_0()
                                                                    .px_1p5()
                                                                    .py_0p5()
                                                                    .rounded_sm()
                                                                    .bg(rgba(0x10b98122))
                                                                    .text_xs()
                                                                    .text_color(rgb(0x6ee7b7))
                                                                    .child(lang_name),
                                                            )
                                                        },
                                                    )
                                            },
                                        )),
                                )
                            }),
                    )
                })
                // Clone target hint / notice / error
                .when_some(clone_dest_preview, |d, dest| {
                    d.child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x64748b))
                            .child(format!(
                                "Target folder: {dest} (click Clone Now to inspect immediately, or submit to auto-clone when agent starts)"
                            )),
                    )
                })
                .when_some(modal.clone_notice.clone(), |d, note| {
                    d.child(
                        div()
                            .px_2p5()
                            .py_1()
                            .rounded_md()
                            .bg(rgba(0x10b98122))
                            .text_xs()
                            .text_color(rgb(0x6ee7b7))
                            .child(note),
                    )
                })
                .when_some(modal.clone_error.clone(), |d, err| {
                    d.child(
                        div()
                            .px_2p5()
                            .py_1()
                            .rounded_md()
                            .bg(rgba(0xef444422))
                            .text_xs()
                            .text_color(rgb(0xfca5a5))
                            .child(err),
                    )
                }),
        )
        // Sub-section B: Programming Language Selector (Drives Best-Practice Preset Skills)
        .child(
            div()
                .pt_2()
                .border_t_1()
                .border_color(rgb(0x1e293b))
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
                                .child("Programming Language"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x64748b))
                                .child("Sets language best-practice presets & test runner"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1p5()
                        .children(ProgrammingLanguage::ALL.into_iter().enumerate().map(
                            |(ix, lang)| {
                                let active = modal.language == lang;
                                let label = if lang == ProgrammingLanguage::Auto {
                                    match modal.detected_language {
                                        Some(det) => format!("Auto ({})", det.short_label()),
                                        None => "Auto-detect".to_string(),
                                    }
                                } else {
                                    lang.label().to_string()
                                };
                                div()
                                    .id(("coding-lang-pill", ix))
                                    .px_2p5()
                                    .py_1()
                                    .rounded_full()
                                    .bg(if active {
                                        rgba(0x10b98133)
                                    } else {
                                        rgb(0x1e293b)
                                    })
                                    .border_1()
                                    .border_color(if active {
                                        rgb(0x10b981)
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
                                        rgb(0xa7f3d0)
                                    } else {
                                        rgb(0x94a3b8)
                                    })
                                    .cursor_pointer()
                                    .child(label)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |app, _, _, cx| {
                                            cx.stop_propagation();
                                            app.set_create_coding_language(lang, cx);
                                        }),
                                    )
                            },
                        )),
                ),
        )
        // Sub-section C: Automated Test Suite Evaluation Gate
        .child(
            div()
                .pt_2()
                .border_t_1()
                .border_color(rgb(0x1e293b))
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
                                .id("toggle-run-all-tests")
                                .px_2p5()
                                .py_1()
                                .rounded_md()
                                .bg(if modal.run_all_tests {
                                    rgba(0x10b98122)
                                } else {
                                    rgb(0x1e293b)
                                })
                                .border_1()
                                .border_color(if modal.run_all_tests {
                                    rgb(0x10b981)
                                } else {
                                    rgb(0x334155)
                                })
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if modal.run_all_tests {
                                    rgb(0x6ee7b7)
                                } else {
                                    rgb(0x94a3b8)
                                })
                                .cursor_pointer()
                                .child(if modal.run_all_tests {
                                    "☑ Evaluation runs all tests (Required to pass)"
                                } else {
                                    "☐ Evaluation runs all tests (Disabled)"
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|app, _, _, cx| {
                                        cx.stop_propagation();
                                        app.toggle_create_run_all_tests(cx);
                                    }),
                                ),
                        )
                        .when_some(detected_test_cmd, |d, cmd| {
                            d.child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(0x94a3b8))
                                    .child(format!("Default: {}", summarize_one_line(&cmd, 34))),
                            )
                        }),
                )
                .when(modal.run_all_tests, |d| {
                    d.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(0x94a3b8))
                                    .child("Test Command Override (optional — leave blank to auto-detect)"),
                            )
                            .child(test_command_input),
                    )
                }),
        )
}

#[allow(clippy::too_many_arguments)]
fn render_research_setup_card(
    modal: &CreateTicketModalState,
    source_docs_input: Entity<TextInput>,
    output_folder_input: Entity<TextInput>,
    output_filename_input: Entity<TextInput>,
    ws_path: &Path,
    obj_text: &str,
    source_sub_text: &str,
    output_sub_text: &str,
    output_file_text: &str,
    docs_summary: Option<crate::research::SourceDocsSummary>,
    source_err: Option<String>,
    output_err: Option<String>,
    decision_model_mode: DecisionModelMode,
    gemini_decision_model: &str,
    gemini_key_ready: bool,
    cx: &mut Context<KanbanApp>,
) -> impl IntoElement {
    let target_name = if !output_file_text.trim().is_empty() {
        let mut s = output_file_text.trim().to_string();
        if !s.to_lowercase().ends_with(".md") {
            s.push_str(".md");
        }
        s
    } else if !obj_text.trim().is_empty() {
        format!("{}.md", crate::research::slugify_filename(obj_text))
    } else {
        "research-report.md".to_string()
    };
    let out_dir_display = if output_sub_text.trim().is_empty() {
        DEFAULT_OUTPUT_FOLDER.to_string()
    } else {
        output_sub_text.trim().to_string()
    };
    let target_preview = format!(
        "{}/{}",
        out_dir_display.trim_end_matches('/'),
        target_name
    );

    let ws_for_src = ws_path.to_path_buf();
    let ws_for_out = ws_path.to_path_buf();
    let has_template = modal.sample_template.is_some();
    let decision_label = match decision_model_mode {
        DecisionModelMode::SystemDefault => "System Default Model".to_string(),
        DecisionModelMode::Gemini => {
            let model = if gemini_decision_model.trim().is_empty() {
                crate::research::DEFAULT_GEMINI_DECISION_MODEL
            } else {
                gemini_decision_model.trim()
            };
            if gemini_key_ready {
                format!("Gemini API ({model}) • ✓ Key configured")
            } else {
                format!("Gemini API ({model}) • ⚠ No API key set")
            }
        }
    };
    let gemini_missing_key =
        decision_model_mode == DecisionModelMode::Gemini && !gemini_key_ready;
    let shallow_warning = docs_summary
        .as_ref()
        .and_then(|s| s.shallow_warning.clone());
    let src_badge = docs_summary.as_ref().map(|s| {
        if !s.exists {
            (false, "Folder not found".to_string())
        } else if s.total_supported() == 0 {
            (false, "0 supported docs found".to_string())
        } else {
            (true, format!("✓ {}", s.format_badge()))
        }
    });
    let source_url_input = modal.source_url_input.clone();
    let source_url_non_empty = !modal.source_url_input.read(cx).text().trim().is_empty();
    let can_import_url = source_url_non_empty && !modal.importing_url;
    let _ = source_sub_text;

    div()
        .flex_shrink_0()
        .p_3p5()
        .rounded_lg()
        .bg(rgb(0x0f172a))
        .border_1()
        .border_color(rgba(0xa855f766))
        .flex()
        .flex_col()
        .gap_3()
        // Header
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
                        .child("🔬 Research Report Setup"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(0x64748b))
                        .child("Reads docs → searches passages → writes cited report → scores quality"),
                ),
        )
        // A. Source Docs Subfolder (relative to workspace) + Direct URL Import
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
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(0xcbd5e1))
                                .child("Source Docs Subfolder *"),
                        )
                        .when_some(src_badge, |d, (ok, text)| {
                            d.child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if ok {
                                        rgb(0x6ee7b7)
                                    } else {
                                        rgb(0xfbbf24)
                                    })
                                    .child(text),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .rounded_md()
                                .when(source_err.is_some(), |d| {
                                    d.border_1().border_color(rgb(0xef4444))
                                })
                                .child(source_docs_input),
                        )
                        .child(
                            div()
                                .id("browse-research-source-btn")
                                .flex_shrink_0()
                                .px_3()
                                .py_2()
                                .rounded_md()
                                .bg(rgb(0x334155))
                                .hover(|s| s.bg(rgb(0x475569)))
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(0xf1f5f9))
                                .cursor_pointer()
                                .child("Browse…")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |_this, _, _, cx| {
                                        cx.stop_propagation();
                                        let ws = ws_for_src.clone();
                                        let rx = cx.prompt_for_paths(PathPromptOptions {
                                            files: false,
                                            directories: true,
                                            multiple: false,
                                            prompt: Some(
                                                "Select Source Docs Subfolder in Workspace".into(),
                                            ),
                                        });
                                        cx.spawn(async move |weak, cx| {
                                            if let Ok(Ok(Some(paths))) = rx.await {
                                                if let Some(first) = paths.into_iter().next() {
                                                    let _ = weak.update(cx, |app, cx| {
                                                        app.set_research_source_folder(
                                                            &ws, first, cx,
                                                        );
                                                    });
                                                }
                                            }
                                        })
                                        .detach();
                                    }),
                                ),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(0x64748b))
                        .child("Place files (.md, .txt, .pdf, .docx, .csv, .html) in this subfolder, or paste a PDF/web URL below to download directly into it."),
                )
                // Inline URL Import Row
                .child(
                    div()
                        .pt_1()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().min_w_0().child(source_url_input))
                        .child(
                            div()
                                .id("import-source-url-btn")
                                .flex_shrink_0()
                                .px_3()
                                .py_2()
                                .rounded_md()
                                .bg(if can_import_url {
                                    rgb(0x6d28d9)
                                } else {
                                    rgb(0x334155)
                                })
                                .hover(|s| {
                                    if can_import_url {
                                        s.bg(rgb(0x7c3aed))
                                    } else {
                                        s
                                    }
                                })
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if can_import_url {
                                    rgb(0xffffff)
                                } else {
                                    rgb(0x94a3b8)
                                })
                                .when(can_import_url, |d| {
                                    d.cursor_pointer().on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|app, _, _, cx| {
                                            cx.stop_propagation();
                                            app.import_research_source_url(cx);
                                        }),
                                    )
                                })
                                .child(if modal.importing_url {
                                    "Downloading…"
                                } else {
                                    "🌐 Fetch URL"
                                }),
                        ),
                )
                .when_some(modal.url_import_notice.clone(), |d, note| {
                    let is_hint = note.contains('⚠');
                    d.child(
                        div()
                            .px_2p5()
                            .py_1()
                            .rounded_md()
                            .bg(if is_hint {
                                rgba(0xf59e0b1a)
                            } else {
                                rgba(0x10b98122)
                            })
                            .border_1()
                            .border_color(if is_hint {
                                rgba(0xf59e0b66)
                            } else {
                                rgba(0x10b98155)
                            })
                            .text_xs()
                            .text_color(if is_hint {
                                rgb(0xfde68a)
                            } else {
                                rgb(0x6ee7b7)
                            })
                            .child(note),
                    )
                })
                .when_some(modal.url_import_error.clone(), |d, err| {
                    d.child(
                        div()
                            .px_2p5()
                            .py_1()
                            .rounded_md()
                            .bg(rgba(0xef44441a))
                            .border_1()
                            .border_color(rgba(0xef444466))
                            .text_xs()
                            .text_color(rgb(0xfca5a5))
                            .child(format!("⚠ {err}")),
                    )
                })
                .when_some(shallow_warning, |d, warn| {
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
                })
                .when_some(source_err, |d, err| {
                    d.child(
                        div()
                            .px_2p5()
                            .py_1()
                            .rounded_md()
                            .bg(rgba(0xef44441a))
                            .border_1()
                            .border_color(rgba(0xef444466))
                            .text_xs()
                            .text_color(rgb(0xfca5a5))
                            .child(format!("⚠ {err}")),
                    )
                }),
        )
        // B. Output Report Folder + Optional Filename
        .child(
            div()
                .pt_2()
                .border_t_1()
                .border_color(rgb(0x1e293b))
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
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(0xcbd5e1))
                                .child("Output Report Folder *"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0xc4b5fd))
                                .child(format!("→ {target_preview}")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .rounded_md()
                                .when(output_err.is_some(), |d| {
                                    d.border_1().border_color(rgb(0xef4444))
                                })
                                .child(output_folder_input),
                        )
                        .child(
                            div()
                                .id("browse-research-output-btn")
                                .flex_shrink_0()
                                .px_3()
                                .py_2()
                                .rounded_md()
                                .bg(rgb(0x334155))
                                .hover(|s| s.bg(rgb(0x475569)))
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(0xf1f5f9))
                                .cursor_pointer()
                                .child("Browse…")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |_this, _, _, cx| {
                                        cx.stop_propagation();
                                        let ws = ws_for_out.clone();
                                        let rx = cx.prompt_for_paths(PathPromptOptions {
                                            files: false,
                                            directories: true,
                                            multiple: false,
                                            prompt: Some("Select Output Report Folder".into()),
                                        });
                                        cx.spawn(async move |weak, cx| {
                                            if let Ok(Ok(Some(paths))) = rx.await {
                                                if let Some(first) = paths.into_iter().next() {
                                                    let _ = weak.update(cx, |app, cx| {
                                                        app.set_research_output_folder(
                                                            &ws, first, cx,
                                                        );
                                                    });
                                                }
                                            }
                                        })
                                        .detach();
                                    }),
                                ),
                        ),
                )
                .child(output_filename_input)
                .when_some(output_err, |d, err| {
                    d.child(
                        div()
                            .px_2p5()
                            .py_1()
                            .rounded_md()
                            .bg(rgba(0xef44441a))
                            .border_1()
                            .border_color(rgba(0xef444466))
                            .text_xs()
                            .text_color(rgb(0xfca5a5))
                            .child(format!("⚠ {err}")),
                    )
                }),
        )
        // C. Sample Report Format Template (Optional)
        .child(
            div()
                .pt_2()
                .border_t_1()
                .border_color(rgb(0x1e293b))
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
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(0xcbd5e1))
                                .child("Sample Report Format Template (Optional)"),
                        )
                        .child(
                            div()
                                .id("upload-sample-report-btn")
                                .flex_shrink_0()
                                .px_2p5()
                                .py_1()
                                .rounded_md()
                                .bg(rgb(0x1e293b))
                                .border_1()
                                .border_color(rgba(0xa855f766))
                                .hover(|s| s.bg(rgb(0x334155)))
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(0xd8b4fe))
                                .cursor_pointer()
                                .child("📄 Upload Sample Report…")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|_this, _, _, cx| {
                                        cx.stop_propagation();
                                        let rx = cx.prompt_for_paths(PathPromptOptions {
                                            files: true,
                                            directories: false,
                                            multiple: false,
                                            prompt: Some(
                                                "Select Sample Report Template (.md, .txt, .docx, .pdf)"
                                                    .into(),
                                            ),
                                        });
                                        cx.spawn(async move |weak, cx| {
                                            if let Ok(Ok(Some(paths))) = rx.await {
                                                if let Some(first) = paths.into_iter().next() {
                                                    let _ = weak.update(cx, |app, cx| {
                                                        app.upload_sample_report_template(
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
                )
                .when_some(modal.sample_template.clone(), |d, tmpl| {
                    d.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(
                                div()
                                    .px_2p5()
                                    .py_1p5()
                                    .rounded_md()
                                    .bg(rgba(0xa855f71a))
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
                                            .text_color(rgb(0xe9d5ff))
                                            .child(format!(
                                                "📄 {} ({} headings detected)",
                                                tmpl.file_name,
                                                tmpl.outline_headings.len()
                                            )),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .id("toggle-sample-preview-btn")
                                                    .text_xs()
                                                    .text_color(rgb(0xc4b5fd))
                                                    .hover(|s| s.text_color(rgb(0xffffff)))
                                                    .cursor_pointer()
                                                    .child(if modal.sample_template_preview_open {
                                                        "Hide"
                                                    } else {
                                                        "Preview"
                                                    })
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(|app, _, _, cx| {
                                                            cx.stop_propagation();
                                                            app.toggle_sample_template_preview(cx);
                                                        }),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .id("clear-sample-template-btn")
                                                    .text_xs()
                                                    .text_color(rgb(0x94a3b8))
                                                    .hover(|s| s.text_color(rgb(0xfca5a5)))
                                                    .cursor_pointer()
                                                    .child("✕")
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(|app, _, _, cx| {
                                                            cx.stop_propagation();
                                                            app.clear_sample_report_template(cx);
                                                        }),
                                                    ),
                                            ),
                                    ),
                            )
                            .when(modal.sample_template_preview_open, |b| {
                                b.child(
                                    div()
                                        .id("sample-template-preview-body")
                                        .max_h(px(140.0))
                                        .overflow_y_scroll()
                                        .p_2p5()
                                        .rounded_md()
                                        .bg(rgb(0x020617))
                                        .border_1()
                                        .border_color(rgb(0x334155))
                                        .child(render_markdown(&tmpl.markdown_content)),
                                )
                            }),
                    )
                })
                .when(has_template, |d| {
                    d.child(
                        div()
                            .id("toggle-match-sample-format")
                            .px_2p5()
                            .py_1()
                            .rounded_md()
                            .bg(if modal.match_sample_format {
                                rgba(0xa855f722)
                            } else {
                                rgb(0x1e293b)
                            })
                            .border_1()
                            .border_color(if modal.match_sample_format {
                                rgb(0xa855f7)
                            } else {
                                rgb(0x334155)
                            })
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if modal.match_sample_format {
                                rgb(0xe9d5ff)
                            } else {
                                rgb(0x94a3b8)
                            })
                            .cursor_pointer()
                            .child(if modal.match_sample_format {
                                "☑ Format generated report according to sample template"
                            } else {
                                "☐ Format generated report according to sample template"
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|app, _, _, cx| {
                                    cx.stop_propagation();
                                    app.toggle_match_sample_format(cx);
                                }),
                            ),
                    )
                })
                .when_some(modal.template_error.clone(), |d, err| {
                    d.child(
                        div()
                            .px_2p5()
                            .py_1()
                            .rounded_md()
                            .bg(rgba(0xef44441a))
                            .border_1()
                            .border_color(rgba(0xef444466))
                            .text_xs()
                            .text_color(rgb(0xfca5a5))
                            .child(format!("⚠ {err}")),
                    )
                }),
        )
        // D. Compact read-only Decision Model indicator strip
        .child(
            div()
                .pt_2()
                .border_t_1()
                .border_color(rgb(0x1e293b))
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .text_color(if gemini_missing_key {
                            rgb(0xfbbf24)
                        } else {
                            rgb(0x94a3b8)
                        })
                        .child(format!(
                            "Passage Relevance Scorer (Jev): {decision_label} — ranks search hits"
                        )),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(0x64748b))
                        .child("Configure in ⚙ Config"),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_validation_rejects_task_text_and_empty_paths() {
        assert!(validate_workspace_input("", false).is_err());
        assert!(validate_workspace_input("   ", true).is_err());
        assert!(
            validate_workspace_input("- pub fn truncate_to_width(s: &str, max: usize)", false)
                .is_err()
        );
        assert!(
            validate_workspace_input("- pub fn truncate_to_width(s: &str, max: usize)", true)
                .is_err()
        );
        assert!(validate_workspace_input("line1\nline2", true).is_err());
    }

    #[test]
    fn workspace_validation_checks_directory_existence() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir_str = tmp.path().to_string_lossy().to_string();
        assert!(validate_workspace_input(&dir_str, false).is_ok());

        let missing = tmp.path().join("does-not-exist-subdir");
        let missing_str = missing.to_string_lossy().to_string();
        assert!(validate_workspace_input(&missing_str, false).is_err());
        assert!(validate_workspace_input(&missing_str, true).is_ok());

        let file_path = tmp.path().join("README.md");
        std::fs::write(&file_path, "hi").unwrap();
        let file_str = file_path.to_string_lossy().to_string();
        assert!(validate_workspace_input(&file_str, false).is_err());
        assert!(validate_workspace_input(&file_str, true).is_err());
    }
}

