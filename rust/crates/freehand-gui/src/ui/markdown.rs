use gpui::{
    div, prelude::*, px, rgb, rgba, AnyElement, FontStyle, FontWeight, HighlightStyle,
    StrikethroughStyle, StyledText, UnderlineStyle,
};
use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MdBlock {
    Heading {
        level: u8,
        text: String,
    },
    Paragraph(String),
    BulletList(Vec<(usize, String)>),
    NumberedList(Vec<(usize, String, String)>),
    CodeBlock {
        lang: Option<String>,
        code: String,
    },
    Blockquote(Vec<String>),
    Table {
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    HorizontalRule,
}

/// Parses a Markdown document into structured blocks.
pub fn parse_markdown(input: &str) -> Vec<MdBlock> {
    let normalized = input.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.lines().collect();
    let mut blocks = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // Fenced code block (``` or ~~~)
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let fence = if trimmed.starts_with("```") {
                "```"
            } else {
                "~~~"
            };
            let lang = trimmed[fence.len()..].trim();
            let lang = if lang.is_empty() {
                None
            } else {
                Some(lang.to_string())
            };
            i += 1;
            let mut code_lines = Vec::new();
            while i < lines.len() && !lines[i].trim().starts_with(fence) {
                code_lines.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1; // consume closing fence
            }
            blocks.push(MdBlock::CodeBlock {
                lang,
                code: code_lines.join("\n"),
            });
            continue;
        }

        // Horizontal rule
        if is_horizontal_rule(trimmed) {
            blocks.push(MdBlock::HorizontalRule);
            i += 1;
            continue;
        }

        // Heading (# .. ####)
        if let Some((level, text)) = parse_heading(trimmed) {
            blocks.push(MdBlock::Heading {
                level,
                text: text.to_string(),
            });
            i += 1;
            continue;
        }

        // Markdown table (header row + separator row)
        if i + 1 < lines.len()
            && looks_like_table_row(trimmed)
            && is_table_separator(lines[i + 1].trim())
        {
            let headers = split_table_row(trimmed);
            i += 2;
            let mut rows = Vec::new();
            while i < lines.len() {
                let r = lines[i].trim();
                if r.is_empty() || !looks_like_table_row(r) {
                    break;
                }
                rows.push(split_table_row(r));
                i += 1;
            }
            blocks.push(MdBlock::Table { headers, rows });
            continue;
        }

        // Blockquote
        if trimmed.starts_with('>') {
            let mut quote_lines = Vec::new();
            while i < lines.len() && lines[i].trim().starts_with('>') {
                let q = lines[i].trim().strip_prefix('>').unwrap_or("").trim_start();
                quote_lines.push(q.to_string());
                i += 1;
            }
            blocks.push(MdBlock::Blockquote(quote_lines));
            continue;
        }

        // Unordered list
        if parse_bullet_item(line).is_some() {
            let mut items = Vec::new();
            while i < lines.len() {
                if let Some((indent, text)) = parse_bullet_item(lines[i]) {
                    items.push((indent, text.to_string()));
                    i += 1;
                } else {
                    break;
                }
            }
            blocks.push(MdBlock::BulletList(items));
            continue;
        }

        // Ordered list
        if parse_numbered_item(line).is_some() {
            let mut items = Vec::new();
            while i < lines.len() {
                if let Some((indent, marker, text)) = parse_numbered_item(lines[i]) {
                    items.push((indent, marker.to_string(), text.to_string()));
                    i += 1;
                } else {
                    break;
                }
            }
            blocks.push(MdBlock::NumberedList(items));
            continue;
        }

        // Paragraph: collect contiguous normal text lines
        let mut para_lines = Vec::new();
        while i < lines.len() {
            let cur = lines[i];
            let ct = cur.trim();
            if ct.is_empty()
                || ct.starts_with("```")
                || ct.starts_with("~~~")
                || is_horizontal_rule(ct)
                || parse_heading(ct).is_some()
                || ct.starts_with('>')
                || parse_bullet_item(cur).is_some()
                || parse_numbered_item(cur).is_some()
                || (i + 1 < lines.len()
                    && looks_like_table_row(ct)
                    && is_table_separator(lines[i + 1].trim()))
            {
                break;
            }
            para_lines.push(ct);
            i += 1;
        }
        if !para_lines.is_empty() {
            blocks.push(MdBlock::Paragraph(para_lines.join(" ")));
        } else {
            // Fallback safety so loop always advances
            blocks.push(MdBlock::Paragraph(trimmed.to_string()));
            i += 1;
        }
    }

    blocks
}

fn is_horizontal_rule(trimmed: &str) -> bool {
    if trimmed.len() < 3 {
        return false;
    }
    let non_space: Vec<char> = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    if non_space.len() < 3 {
        return false;
    }
    let first = non_space[0];
    matches!(first, '-' | '*' | '_') && non_space.iter().all(|&c| c == first)
}

fn parse_heading(trimmed: &str) -> Option<(u8, &str)> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) {
        let rest = &trimmed[hashes..];
        if rest.is_empty() || rest.starts_with(' ') || rest.starts_with('\t') {
            return Some((hashes.min(4) as u8, rest.trim()));
        }
    }
    None
}

fn parse_bullet_item(line: &str) -> Option<(usize, &str)> {
    let leading_spaces = line
        .bytes()
        .take_while(|&b| b == b' ' || b == b'\t')
        .count();
    let rest = &line[leading_spaces..];
    for prefix in ["- ", "* ", "+ "] {
        if let Some(after) = rest.strip_prefix(prefix) {
            return Some((leading_spaces / 2, after.trim()));
        }
    }
    None
}

fn parse_numbered_item(line: &str) -> Option<(usize, &str, &str)> {
    let leading_spaces = line
        .bytes()
        .take_while(|&b| b == b' ' || b == b'\t')
        .count();
    let rest = &line[leading_spaces..];
    let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits == 0 || digits > 4 {
        return None;
    }
    let after_digits = &rest[digits..];
    if let Some(after) = after_digits
        .strip_prefix(". ")
        .or_else(|| after_digits.strip_prefix(") "))
    {
        return Some((leading_spaces / 2, &rest[..digits + 1], after.trim()));
    }
    None
}

fn looks_like_table_row(trimmed: &str) -> bool {
    trimmed.contains('|') && trimmed.split('|').count() >= 3
}

fn is_table_separator(trimmed: &str) -> bool {
    if !trimmed.contains('|') || !trimmed.contains('-') {
        return false;
    }
    trimmed
        .chars()
        .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn split_table_row(trimmed: &str) -> Vec<String> {
    let inner = trimmed
        .strip_prefix('|')
        .unwrap_or(trimmed)
        .strip_suffix('|')
        .unwrap_or(trimmed);
    inner
        .split('|')
        .map(|cell| cell.trim().to_string())
        .collect()
}

fn push_styled_inner(
    inner: &str,
    base_style: HighlightStyle,
    out: &mut String,
    highlights: &mut Vec<(Range<usize>, HighlightStyle)>,
) {
    let bytes = inner.as_bytes();
    let mut i = 0;
    let mut seg_start = out.len();

    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            let next = bytes[i + 1];
            if matches!(next, b'*' | b'`' | b'_' | b'[' | b']' | b'~' | b'\\') {
                out.push(next as char);
                i += 2;
                continue;
            }
        }
        if bytes[i] == b'`' {
            if let Some(rel_end) = inner[i + 1..].find('`') {
                let code = &inner[i + 1..i + 1 + rel_end];
                if !code.is_empty() {
                    if out.len() > seg_start {
                        highlights.push((seg_start..out.len(), base_style));
                    }
                    let code_start = out.len();
                    out.push_str(code);
                    let code_end = out.len();
                    let mut code_style = base_style;
                    code_style.color = Some(rgb(0x7dd3fc).into());
                    code_style.background_color = Some(rgba(0x0f172acc).into());
                    highlights.push((code_start..code_end, code_style));
                    i += rel_end + 2;
                    seg_start = out.len();
                    continue;
                }
            }
        }
        let ch = inner[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    if out.len() > seg_start {
        highlights.push((seg_start..out.len(), base_style));
    }
}

/// Parses inline Markdown syntax (`***bold italic***`, `**bold**`, `*italic*`, `` `code` ``,
/// `~~strike~~`, `[label](url)`, nested `` **`code`** ``, and backslash escapes) into plain
/// display text plus non-overlapping, sorted GPUI `HighlightStyle` byte ranges.
pub fn parse_inline_styled(input: &str) -> (String, Vec<(Range<usize>, HighlightStyle)>) {
    let mut out = String::with_capacity(input.len());
    let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        // Backslash escape: \* \` \_ \[ \] \~ \\
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            let next = bytes[i + 1];
            if matches!(next, b'*' | b'`' | b'_' | b'[' | b']' | b'~' | b'\\') {
                out.push(next as char);
                i += 2;
                continue;
            }
        }

        // Inline code: `...`
        if bytes[i] == b'`' {
            if let Some(rel_end) = input[i + 1..].find('`') {
                let code = &input[i + 1..i + 1 + rel_end];
                if !code.is_empty() {
                    let start = out.len();
                    out.push_str(code);
                    let end = out.len();
                    highlights.push((
                        start..end,
                        HighlightStyle {
                            color: Some(rgb(0x7dd3fc).into()),
                            background_color: Some(rgba(0x0f172acc).into()),
                            ..Default::default()
                        },
                    ));
                    i += rel_end + 2;
                    continue;
                }
            }
        }

        // Bold + Italic: ***...***
        if input[i..].starts_with("***") && i + 3 < bytes.len() {
            if let Some(rel_end) = input[i + 3..].find("***") {
                let inner = &input[i + 3..i + 3 + rel_end];
                if !inner.is_empty() {
                    push_styled_inner(
                        inner,
                        HighlightStyle {
                            color: Some(rgb(0xffffff).into()),
                            font_weight: Some(FontWeight::BOLD),
                            font_style: Some(FontStyle::Italic),
                            ..Default::default()
                        },
                        &mut out,
                        &mut highlights,
                    );
                    i += rel_end + 6;
                    continue;
                }
            }
        }

        // Bold: **...** or __...__
        if (input[i..].starts_with("**") || input[i..].starts_with("__")) && i + 2 < bytes.len() {
            let delim = &input[i..i + 2];
            if let Some(rel_end) = input[i + 2..].find(delim) {
                let inner = &input[i + 2..i + 2 + rel_end];
                if !inner.is_empty() {
                    push_styled_inner(
                        inner,
                        HighlightStyle {
                            color: Some(rgb(0xffffff).into()),
                            font_weight: Some(FontWeight::BOLD),
                            ..Default::default()
                        },
                        &mut out,
                        &mut highlights,
                    );
                    i += rel_end + 4;
                    continue;
                }
            }
        }

        // Strikethrough: ~~...~~
        if input[i..].starts_with("~~") && i + 2 < bytes.len() {
            if let Some(rel_end) = input[i + 2..].find("~~") {
                let inner = &input[i + 2..i + 2 + rel_end];
                if !inner.is_empty() {
                    push_styled_inner(
                        inner,
                        HighlightStyle {
                            color: Some(rgb(0x94a3b8).into()),
                            strikethrough: Some(StrikethroughStyle {
                                thickness: px(1.0),
                                color: Some(rgb(0x94a3b8).into()),
                            }),
                            ..Default::default()
                        },
                        &mut out,
                        &mut highlights,
                    );
                    i += rel_end + 4;
                    continue;
                }
            }
        }

        // Link: [label](url)
        if bytes[i] == b'[' {
            if let Some(close_bracket) = input[i + 1..].find("](") {
                let after_open_paren = i + 1 + close_bracket + 2;
                if let Some(close_paren) = input[after_open_paren..].find(')') {
                    let label = &input[i + 1..i + 1 + close_bracket];
                    if !label.is_empty() {
                        push_styled_inner(
                            label,
                            HighlightStyle {
                                color: Some(rgb(0x38bdf8).into()),
                                underline: Some(UnderlineStyle {
                                    thickness: px(1.0),
                                    color: Some(rgb(0x38bdf8).into()),
                                    wavy: false,
                                }),
                                ..Default::default()
                            },
                            &mut out,
                            &mut highlights,
                        );
                        i = after_open_paren + close_paren + 1;
                        continue;
                    }
                }
            }
        }

        // Italic: *...*
        if bytes[i] == b'*' && !input[i..].starts_with("**") && i + 1 < bytes.len() {
            if let Some(rel_end) = input[i + 1..].find('*') {
                let inner = &input[i + 1..i + 1 + rel_end];
                if !inner.is_empty() && !inner.starts_with(' ') && !inner.ends_with(' ') {
                    push_styled_inner(
                        inner,
                        HighlightStyle {
                            font_style: Some(FontStyle::Italic),
                            ..Default::default()
                        },
                        &mut out,
                        &mut highlights,
                    );
                    i += rel_end + 2;
                    continue;
                }
            }
        }

        // Normal UTF-8 char
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    (out, highlights)
}

/// Parses a GitHub-flavored task list checkbox prefix (`[x] `, `[X] `, `[ ] `).
pub fn parse_task_checkbox(text: &str) -> Option<(bool, &str)> {
    if let Some(rest) = text.strip_prefix("[x] ").or_else(|| text.strip_prefix("[X] ")) {
        Some((true, rest.trim()))
    } else if let Some(rest) = text.strip_prefix("[ ] ") {
        Some((false, rest.trim()))
    } else {
        None
    }
}

/// Strips Markdown syntax from an inline string, returning clean plain text.
pub fn strip_markdown_inline(input: &str) -> String {
    parse_inline_styled(input).0
}

/// Extracts a clean, single-line plain-text summary from arbitrary Markdown text.
pub fn summarize_one_line(input: &str, max_chars: usize) -> String {
    let mut candidate = String::new();
    let mut in_fence = false;

    for raw_line in input.replace("\r\n", "\n").lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if trimmed.is_empty() || is_horizontal_rule(trimmed) || is_table_separator(trimmed) {
            continue;
        }
        let cleaned = if let Some((_, h)) = parse_heading(trimmed) {
            h.to_string()
        } else if let Some((_, b)) = parse_bullet_item(raw_line) {
            if let Some((_, rest)) = parse_task_checkbox(b) {
                rest.to_string()
            } else {
                b.to_string()
            }
        } else if let Some((_, num, t)) = parse_numbered_item(raw_line) {
            format!("{num} {t}")
        } else if let Some(q) = trimmed.strip_prefix('>') {
            q.trim().to_string()
        } else {
            trimmed.to_string()
        };
        let stripped = if in_fence {
            cleaned
        } else {
            strip_markdown_inline(&cleaned)
        };
        let collapsed = stripped.split_whitespace().collect::<Vec<_>>().join(" ");
        if !collapsed.is_empty() {
            candidate = collapsed;
            break;
        }
    }

    if candidate.is_empty() {
        return "(empty)".to_string();
    }
    truncate_chars(&candidate, max_chars)
}

/// Counts top-level plan steps for dashboard KPI badges.
/// Prefers top-level numbered steps (`indent == 0`) when present so nested sub-bullets
/// do not inflate the step count; falls back to top-level bullet items if no numbered list exists.
pub fn count_plan_steps(plan: &str) -> usize {
    let mut top_numbered = 0usize;
    let mut top_bullets = 0usize;
    for block in parse_markdown(plan) {
        match block {
            MdBlock::NumberedList(items) => {
                top_numbered += items.iter().filter(|(indent, _, _)| *indent == 0).count();
            }
            MdBlock::BulletList(items) => {
                top_bullets += items.iter().filter(|(indent, _)| *indent == 0).count();
            }
            _ => {}
        }
    }
    if top_numbered > 0 {
        top_numbered
    } else {
        top_bullets
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}

/// Renders inline Markdown syntax (`**bold**`, `*italic*`, `` `code` ``, `[link](url)`, etc.)
/// into a GPUI `StyledText` for single-line / inline contexts.
pub fn render_inline_markdown(text: &str) -> StyledText {
    let (plain, highlights) = parse_inline_styled(text);
    if highlights.is_empty() {
        StyledText::new(plain)
    } else {
        StyledText::new(plain).with_highlights(highlights)
    }
}

fn render_inline(text: &str) -> StyledText {
    render_inline_markdown(text)
}

/// Renders a styled code/terminal block (used by Markdown fenced code blocks and Bash traces).
pub fn render_code_box(lang: Option<&str>, code: &str) -> impl IntoElement {
    let lang_label = lang.map(|l| l.to_string());
    div()
        .w_full()
        .rounded_md()
        .bg(rgb(0x020617))
        .border_1()
        .border_color(rgb(0x1e293b))
        .flex()
        .flex_col()
        .when_some(lang_label, |this, l| {
            this.child(
                div()
                    .px_2p5()
                    .py_1()
                    .border_b_1()
                    .border_color(rgb(0x1e293b))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(0x64748b))
                    .child(l),
            )
        })
        .child(
            div()
                .px_3()
                .py_2()
                .text_xs()
                .text_color(rgb(0x93c5fd))
                .child(code.to_string()),
        )
}

/// Renders Markdown content as native GPUI elements.
pub fn render_markdown(input: &str) -> impl IntoElement {
    let blocks = parse_markdown(input);
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap_2()
        .children(blocks.into_iter().map(render_block))
}

fn render_block(block: MdBlock) -> AnyElement {
    match block {
        MdBlock::Heading { level, text } => {
            let el = match level {
                1 => div()
                    .w_full()
                    .pt_1p5()
                    .pb_1()
                    .border_b_1()
                    .border_color(rgb(0x334155))
                    .text_base()
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_color(rgb(0xffffff))
                    .child(render_inline(&text)),
                2 => div()
                    .w_full()
                    .pt_1p5()
                    .pb_0p5()
                    .border_b_1()
                    .border_color(rgb(0x1e293b))
                    .text_sm()
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_color(rgb(0xf8fafc))
                    .child(render_inline(&text)),
                _ => div()
                    .pt_0p5()
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(0x7dd3fc))
                    .child(render_inline(&text)),
            };
            el.into_any_element()
        }
        MdBlock::Paragraph(text) => div()
            .w_full()
            .text_xs()
            .text_color(rgb(0xcbd5e1))
            .child(render_inline(&text))
            .into_any_element(),
        MdBlock::BulletList(items) => div()
            .w_full()
            .flex()
            .flex_col()
            .gap_1()
            .children(items.into_iter().map(|(indent, text)| {
                let pad = px((indent.min(4) * 14) as f32);
                let (marker, marker_color, body) = match parse_task_checkbox(&text) {
                    Some((true, rest)) => ("☑", rgb(0x34d399), rest.to_string()),
                    Some((false, rest)) => ("☐", rgb(0x64748b), rest.to_string()),
                    None => ("•", rgb(0x38bdf8), text),
                };
                div()
                    .w_full()
                    .pl(pad)
                    .flex()
                    .items_start()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(marker_color)
                            .child(marker),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(rgb(0xcbd5e1))
                            .child(render_inline(&body)),
                    )
            }))
            .into_any_element(),
        MdBlock::NumberedList(items) => div()
            .w_full()
            .flex()
            .flex_col()
            .gap_1()
            .children(items.into_iter().map(|(indent, marker, text)| {
                let pad = px((indent.min(4) * 14) as f32);
                div()
                    .w_full()
                    .pl(pad)
                    .flex()
                    .items_start()
                    .gap_2()
                    .child(
                        div()
                            .min_w(px(18.0))
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(0x38bdf8))
                            .child(marker),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(rgb(0xcbd5e1))
                            .child(render_inline(&text)),
                    )
            }))
            .into_any_element(),
        MdBlock::CodeBlock { lang, code } => {
            render_code_box(lang.as_deref(), &code).into_any_element()
        }
        MdBlock::Blockquote(lines) => div()
            .w_full()
            .pl_3()
            .py_1()
            .border_l_2()
            .border_color(rgb(0x38bdf8))
            .bg(rgba(0x1e293b88))
            .rounded_r_sm()
            .flex()
            .flex_col()
            .gap_1()
            .children(lines.into_iter().map(|l| {
                div()
                    .text_xs()
                    .text_color(rgb(0xcbd5e1))
                    .child(render_inline(&l))
            }))
            .into_any_element(),
        MdBlock::Table { headers, rows } => div()
            .w_full()
            .flex_shrink_0()
            .rounded_md()
            .border_1()
            .border_color(rgb(0x334155))
            .bg(rgb(0x0f172a))
            .flex()
            .flex_col()
            .child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .px_2p5()
                    .py_1p5()
                    .bg(rgb(0x1e293b))
                    .border_b_1()
                    .border_color(rgb(0x334155))
                    .flex()
                    .gap_2()
                    .children(headers.into_iter().map(|h| {
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(0xf1f5f9))
                            .child(render_inline(&h))
                    })),
            )
            .children(rows.into_iter().map(|row| {
                div()
                    .w_full()
                    .flex_shrink_0()
                    .px_2p5()
                    .py_1p5()
                    .border_b_1()
                    .border_color(rgb(0x1e293b))
                    .flex()
                    .gap_2()
                    .children(row.into_iter().map(|cell| {
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(rgb(0xcbd5e1))
                            .child(render_inline(&cell))
                    }))
            }))
            .into_any_element(),
        MdBlock::HorizontalRule => div()
            .w_full()
            .h(px(1.0))
            .my_1()
            .bg(rgb(0x334155))
            .into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_headings_lists_code_and_tables() {
        let md = "\
# Plan Title
## Details
Intro with **bold**, *italic*, and `cargo test`.

1. Inspect `src/main.rs`
2. Run verification

- First bullet
  - Nested bullet

```rust
fn main() {}
```

> Quoted note

| Col A | Col B |
| --- | --- |
| 1 | 2 |

---
";
        let blocks = parse_markdown(md);
        assert!(matches!(blocks[0], MdBlock::Heading { level: 1, .. }));
        assert!(matches!(blocks[1], MdBlock::Heading { level: 2, .. }));
        assert!(matches!(blocks[2], MdBlock::Paragraph(_)));
        assert!(matches!(blocks[3], MdBlock::NumberedList(ref v) if v.len() == 2));
        assert!(matches!(blocks[4], MdBlock::BulletList(ref v) if v.len() == 2 && v[1].0 == 1));
        assert!(
            matches!(blocks[5], MdBlock::CodeBlock { ref lang, ref code } if lang.as_deref() == Some("rust") && code == "fn main() {}")
        );
        assert!(matches!(blocks[6], MdBlock::Blockquote(ref v) if v == &["Quoted note"]));
        assert!(
            matches!(blocks[7], MdBlock::Table { ref headers, ref rows } if headers.len() == 2 && rows.len() == 1)
        );
        assert!(matches!(blocks[8], MdBlock::HorizontalRule));
        // Only counts top-level numbered steps when numbered steps exist (not nested bullets).
        assert_eq!(count_plan_steps(md), 2);
    }

    #[test]
    fn count_plan_steps_ignores_nested_sub_bullets() {
        let plan = "\
1. Create files
   - `hello.txt`
   - `summary.md`
   - verify permissions
2. Run checks
   - `ls -la`
   - `cat hello.txt`
3. Summarize outcome
   - list files
   - report verification
";
        assert_eq!(count_plan_steps(plan), 3);

        let bullet_only = "- Step A\n  - detail 1\n  - detail 2\n- Step B\n";
        assert_eq!(count_plan_steps(bullet_only), 2);
    }

    #[test]
    fn inline_parsing_strips_raw_tags_and_builds_sorted_highlights() {
        let (plain, highlights) = parse_inline_styled(
            "Run **bold** and `code` with [docs](https://example.com) and ~~old~~.",
        );
        assert_eq!(plain, "Run bold and code with docs and old.");
        assert_eq!(highlights.len(), 4);
        assert_eq!(&plain[highlights[0].0.clone()], "bold");
        assert_eq!(&plain[highlights[1].0.clone()], "code");
        assert_eq!(&plain[highlights[2].0.clone()], "docs");
        assert_eq!(&plain[highlights[3].0.clone()], "old");
        for pair in highlights.windows(2) {
            assert!(pair[0].0.end <= pair[1].0.start);
        }
    }

    #[test]
    fn inline_parsing_handles_nested_code_bold_italic_and_escapes() {
        let (plain, highlights) = parse_inline_styled(
            "Updated **`hello.txt`** and ***critical*** with \\*literal\\*.",
        );
        assert_eq!(plain, "Updated hello.txt and critical with *literal*.");
        assert!(!plain.contains('`'));
        for pair in highlights.windows(2) {
            assert!(pair[0].0.end <= pair[1].0.start);
        }
    }

    #[test]
    fn summarize_one_line_strips_markdown_and_task_checkboxes() {
        let md = "### **Step 1:** Implement `markdown.rs` renderer\nMore details below.";
        assert_eq!(
            summarize_one_line(md, 80),
            "Step 1: Implement markdown.rs renderer"
        );
        assert_eq!(summarize_one_line(md, 15), "Step 1: Impleme…");
        assert_eq!(
            summarize_one_line("- [x] Verified **`hello.txt`** exists", 80),
            "Verified hello.txt exists"
        );
    }
}
