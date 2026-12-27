use std::ops::Range;

use crate::ui::scrollbar::render_vertical_scrollbar;
use gpui::{
    actions, div, fill, point, prelude::*, px, relative, rgb, rgba, size, App, Bounds,
    ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, FocusHandle, Focusable, GlobalElementId, KeyBinding, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point, ScrollHandle,
    SharedString, Style, TextAlign, TextRun, UTF16Selection, UnderlineStyle, Window, WrappedLine,
};

const LINE_HEIGHT_PX: f32 = 20.0;

actions!(
    kanban_text_input,
    [
        Backspace,
        Delete,
        Enter,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        SelectAll,
        Home,
        End,
        Paste,
        Cut,
        Copy,
    ]
);

pub fn bind_text_input_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, Some("KanbanTextInput")),
        KeyBinding::new("delete", Delete, Some("KanbanTextInput")),
        KeyBinding::new("enter", Enter, Some("KanbanTextInput")),
        KeyBinding::new("left", Left, Some("KanbanTextInput")),
        KeyBinding::new("right", Right, Some("KanbanTextInput")),
        KeyBinding::new("shift-left", SelectLeft, Some("KanbanTextInput")),
        KeyBinding::new("shift-right", SelectRight, Some("KanbanTextInput")),
        KeyBinding::new("ctrl-a", SelectAll, Some("KanbanTextInput")),
        KeyBinding::new("cmd-a", SelectAll, Some("KanbanTextInput")),
        KeyBinding::new("ctrl-v", Paste, Some("KanbanTextInput")),
        KeyBinding::new("cmd-v", Paste, Some("KanbanTextInput")),
        KeyBinding::new("ctrl-c", Copy, Some("KanbanTextInput")),
        KeyBinding::new("cmd-c", Copy, Some("KanbanTextInput")),
        KeyBinding::new("ctrl-x", Cut, Some("KanbanTextInput")),
        KeyBinding::new("cmd-x", Cut, Some("KanbanTextInput")),
        KeyBinding::new("home", Home, Some("KanbanTextInput")),
        KeyBinding::new("end", End, Some("KanbanTextInput")),
    ]);
}

struct LineLayout {
    start: usize,
    end: usize,
    y_offset: Pixels,
    height: Pixels,
    wrapped: WrappedLine,
}

pub struct TextInput {
    focus_handle: FocusHandle,
    scroll_handle: ScrollHandle,
    content: String,
    placeholder: SharedString,
    multiline: bool,
    min_lines: usize,
    fixed_lines: Option<usize>,
    invalid: bool,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    last_lines: Vec<LineLayout>,
    last_bounds: Option<Bounds<Pixels>>,
    last_line_height: Pixels,
    last_wrap_width: Pixels,
    last_content_height: Pixels,
    is_selecting: bool,
    pending_scroll_to_cursor: bool,
}

impl TextInput {
    pub fn new(
        cx: &mut Context<Self>,
        placeholder: impl Into<SharedString>,
        multiline: bool,
        min_lines: usize,
    ) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            scroll_handle: ScrollHandle::new(),
            content: String::new(),
            placeholder: placeholder.into(),
            multiline,
            min_lines: min_lines.max(1),
            fixed_lines: None,
            invalid: false,
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            last_lines: Vec::new(),
            last_bounds: None,
            last_line_height: px(LINE_HEIGHT_PX),
            last_wrap_width: px(0.0),
            last_content_height: px(min_lines.max(1) as f32 * LINE_HEIGHT_PX),
            is_selecting: false,
            pending_scroll_to_cursor: false,
        }
    }

    /// Locks a multiline input to a fixed visible height (in lines) with internal vertical
    /// scrolling and a visible scrollbar so editing or AI drafting never shifts surrounding fields.
    pub fn with_fixed_lines(mut self, lines: usize) -> Self {
        let clamped = lines.max(1);
        self.min_lines = clamped;
        self.fixed_lines = Some(clamped);
        self.last_content_height = px(clamped as f32 * LINE_HEIGHT_PX);
        self
    }

    pub fn text(&self) -> String {
        self.content.clone()
    }

    pub fn placeholder(&self) -> &str {
        self.placeholder.as_ref()
    }

    pub fn set_placeholder(
        &mut self,
        placeholder: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.placeholder = placeholder.into();
        cx.notify();
    }

    pub fn set_invalid(&mut self, invalid: bool, cx: &mut Context<Self>) {
        if self.invalid != invalid {
            self.invalid = invalid;
            cx.notify();
        }
    }

    pub fn set_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        let raw = text.into();
        self.content = if self.multiline {
            raw.replace("\r\n", "\n")
        } else {
            raw.replace(['\r', '\n'], " ")
        };
        let len = self.content.len();
        self.selected_range = len..len;
        self.selection_reversed = false;
        self.marked_range = None;
        // Reset scroll to top when programmatically setting new content (e.g. AI draft)
        // so the user immediately sees the beginning of the drafted text.
        self.scroll_handle.set_offset(point(px(0.0), px(0.0)));
        self.pending_scroll_to_cursor = false;
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.set_text(String::new(), cx);
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn prev_char_boundary(&self, offset: usize) -> usize {
        if offset == 0 {
            return 0;
        }
        self.content.floor_char_boundary(offset.saturating_sub(1))
    }

    fn next_char_boundary(&self, offset: usize) -> usize {
        if offset >= self.content.len() {
            return self.content.len();
        }
        self.content.ceil_char_boundary(offset + 1)
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        let clamped = self
            .content
            .floor_char_boundary(offset.min(self.content.len()));
        self.selected_range = clamped..clamped;
        self.selection_reversed = false;
        self.pending_scroll_to_cursor = true;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        let clamped = self
            .content
            .floor_char_boundary(offset.min(self.content.len()));
        if self.selection_reversed {
            self.selected_range.start = clamped;
        } else {
            self.selected_range.end = clamped;
        }
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        self.pending_scroll_to_cursor = true;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;
        for ch in self.content.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += ch.len_utf16();
            utf8_offset += ch.len_utf8();
        }
        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;
        for ch in self.content.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += ch.len_utf8();
            utf16_offset += ch.len_utf16();
        }
        utf16_offset
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range_utf16: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range_utf16.start)..self.offset_from_utf16(range_utf16.end)
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        if self.content.is_empty() || self.last_lines.is_empty() {
            return 0;
        }
        let Some(bounds) = self.last_bounds.as_ref() else {
            return 0;
        };
        if position.y < bounds.top() {
            return 0;
        }
        let lh = self.last_line_height.max(px(1.0));
        let rel_y = (position.y - bounds.top()).max(px(0.0));
        let rel_x = (position.x - bounds.left()).max(px(0.0));

        let line = self
            .last_lines
            .iter()
            .find(|l| rel_y < l.y_offset + l.height)
            .unwrap_or_else(|| self.last_lines.last().unwrap());

        let local_y = (rel_y - line.y_offset).max(px(0.0));
        let local_idx = match line
            .wrapped
            .closest_index_for_position(point(rel_x, local_y), lh)
        {
            Ok(idx) | Err(idx) => idx,
        };
        (line.start + local_idx).min(line.end)
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.prev_char_boundary(self.cursor_offset()), window, cx);
        } else {
            self.move_to(self.selected_range.start, window, cx);
        }
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.next_char_boundary(self.selected_range.end), window, cx);
        } else {
            self.move_to(self.selected_range.end, window, cx);
        }
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.prev_char_boundary(self.cursor_offset()), window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_char_boundary(self.cursor_offset()), window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
        self.select_to(self.content.len(), window, cx);
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.content.len(), window, cx);
    }

    fn enter(&mut self, _: &Enter, window: &mut Window, cx: &mut Context<Self>) {
        if self.multiline {
            self.replace_text_in_range(None, "\n", window, cx);
        }
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let prev = self.prev_char_boundary(self.cursor_offset());
            if prev == self.cursor_offset() {
                return;
            }
            self.select_to(prev, window, cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let next = self.next_char_boundary(self.cursor_offset());
            if next == self.cursor_offset() {
                return;
            }
            self.select_to(next, window, cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let clean = if self.multiline {
                text.replace("\r\n", "\n")
            } else {
                text.replace(['\r', '\n'], " ")
            };
            self.replace_text_in_range(None, &clean, window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
            self.replace_text_in_range(None, "", window, cx);
        }
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        window.focus(&self.focus_handle, cx);
        self.is_selecting = true;
        if event.modifiers.shift {
            self.select_to(self.index_for_mouse_position(event.position), window, cx);
        } else {
            self.move_to(self.index_for_mouse_position(event.position), window, cx);
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _window: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_selecting {
            self.select_to(self.index_for_mouse_position(event.position), window, cx);
        }
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_range = self.range_from_utf16(&range_utf16);
        self.selection_reversed = false;
        self.pending_scroll_to_cursor = true;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range.as_ref().map(|r| self.range_to_utf16(r))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let filtered = if self.multiline {
            new_text.replace("\r\n", "\n")
        } else {
            new_text.replace(['\r', '\n'], "")
        };
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        let start = self
            .content
            .floor_char_boundary(range.start.min(self.content.len()));
        let end = self
            .content
            .floor_char_boundary(range.end.min(self.content.len()));

        self.content.replace_range(start..end, &filtered);
        let new_pos = start + filtered.len();
        self.selected_range = new_pos..new_pos;
        self.selection_reversed = false;
        self.marked_range = None;
        self.pending_scroll_to_cursor = true;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        let start = self
            .content
            .floor_char_boundary(range.start.min(self.content.len()));
        let end = self
            .content
            .floor_char_boundary(range.end.min(self.content.len()));

        self.content.replace_range(start..end, new_text);
        if !new_text.is_empty() {
            self.marked_range = Some(start..start + new_text.len());
        } else {
            self.marked_range = None;
        }
        let insertion_start_utf16 = self.offset_to_utf16(start);
        let inserted_len_utf16 = new_text.encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|sel| {
                self.range_from_utf16(
                    &(insertion_start_utf16 + sel.start.min(inserted_len_utf16)
                        ..insertion_start_utf16 + sel.end.min(inserted_len_utf16)),
                )
            })
            .unwrap_or(start + new_text.len()..start + new_text.len());
        self.selection_reversed = false;
        self.pending_scroll_to_cursor = true;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range_from_utf16(&range_utf16);
        let lh = self.last_line_height;
        for line in &self.last_lines {
            if range.start >= line.start && range.start <= line.end {
                let p0 = line
                    .wrapped
                    .position_for_index(range.start - line.start, lh)
                    .unwrap_or(point(px(0.0), px(0.0)));
                let p1 = line
                    .wrapped
                    .position_for_index(range.end.min(line.end).saturating_sub(line.start), lh)
                    .unwrap_or(p0);
                return Some(Bounds::from_corners(
                    point(bounds.left() + p0.x, bounds.top() + line.y_offset + p0.y),
                    point(
                        bounds.left() + p1.x,
                        bounds.top() + line.y_offset + p1.y + lh,
                    ),
                ));
            }
        }
        None
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range_utf16, bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let utf8_idx = self.index_for_mouse_position(point);
        Some(self.offset_to_utf16(utf8_idx))
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

fn placeholder_lines(placeholder: &str, multiline: bool) -> Vec<String> {
    let normalized = placeholder.replace("\r\n", "\n");
    if multiline {
        normalized
            .split('\n')
            .map(|line| line.replace('\r', ""))
            .collect()
    } else {
        vec![normalized.replace(['\r', '\n'], " ")]
    }
}

fn shape_single_logical_line(
    text: SharedString,
    font_size: Pixels,
    runs: &[TextRun],
    wrap_width: Option<Pixels>,
    window: &Window,
) -> WrappedLine {
    let empty_fallback = || {
        window
            .text_system()
            .shape_text(SharedString::from(""), font_size, &[], None, None)
            .ok()
            .and_then(|mut v| v.pop())
            .expect("empty wrapped line")
    };
    if text.is_empty() {
        return empty_fallback();
    }
    window
        .text_system()
        .shape_text(text, font_size, runs, wrap_width, None)
        .ok()
        .and_then(|mut v| v.pop())
        .unwrap_or_else(empty_fallback)
}

struct MultiLineTextElement {
    input: Entity<TextInput>,
}

struct PrepaintState {
    lines: Vec<LineLayout>,
    cursor: Option<PaintQuad>,
    cursor_y_rel: Option<Pixels>,
    selections: Vec<PaintQuad>,
    line_height: Pixels,
    total_height: Pixels,
    wrap_width: Pixels,
}

impl Element for MultiLineTextElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let input = self.input.read(cx);
        let lh = window.line_height();
        let min_h = lh * (input.min_lines as f32);
        let target_h = if input.multiline {
            if input.last_wrap_width > px(24.0) {
                let style_text = window.text_style();
                let font_size = style_text.font_size.to_pixels(window.rem_size());
                let wrap_w = Some(input.last_wrap_width);
                let mut h = px(0.0);
                if input.content.is_empty() {
                    for line in placeholder_lines(&input.placeholder, true) {
                        let runs = if line.is_empty() {
                            Vec::new()
                        } else {
                            vec![TextRun {
                                len: line.len(),
                                font: style_text.font(),
                                color: rgba(0x94a3b888).into(),
                                background_color: None,
                                underline: None,
                                strikethrough: None,
                            }]
                        };
                        let w = shape_single_logical_line(line.into(), font_size, &runs, wrap_w, window);
                        h += w.size(lh).height.max(lh);
                    }
                } else {
                    for slice in input.content.split('\n') {
                        let runs = if slice.is_empty() {
                            Vec::new()
                        } else {
                            vec![TextRun {
                                len: slice.len(),
                                font: style_text.font(),
                                color: style_text.color,
                                background_color: None,
                                underline: None,
                                strikethrough: None,
                            }]
                        };
                        let w = shape_single_logical_line(
                            slice.to_string().into(),
                            font_size,
                            &runs,
                            wrap_w,
                            window,
                        );
                        h += w.size(lh).height.max(lh);
                    }
                }
                h.max(min_h)
            } else {
                let line_count = if input.content.is_empty() {
                    placeholder_lines(&input.placeholder, true)
                        .len()
                        .max(input.min_lines)
                } else {
                    input.content.split('\n').count().max(input.min_lines)
                };
                (lh * (line_count as f32)).max(min_h)
            }
        } else {
            lh
        };

        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = target_h.into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let input = self.input.read(cx);
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line_height = window.line_height();
        let selected_range = input.selected_range.clone();
        let cursor_offset = input.cursor_offset();
        let marked_range = input.marked_range.clone();
        let wrap_width_opt = if input.multiline && bounds.size.width > px(24.0) {
            Some(bounds.size.width)
        } else {
            None
        };

        let mut lines = Vec::new();
        let mut selections = Vec::new();
        let mut cursor = None;
        let mut cursor_y_rel = None;
        let mut cur_y = px(0.0);

        if input.content.is_empty() {
            for line in placeholder_lines(&input.placeholder, input.multiline) {
                let runs = if line.is_empty() {
                    Vec::new()
                } else {
                    vec![TextRun {
                        len: line.len(),
                        font: style.font(),
                        color: rgba(0x94a3b888).into(),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    }]
                };
                let wrapped = shape_single_logical_line(
                    line.into(),
                    font_size,
                    &runs,
                    wrap_width_opt,
                    window,
                );
                let h = wrapped.size(line_height).height.max(line_height);
                lines.push(LineLayout {
                    start: 0,
                    end: 0,
                    y_offset: cur_y,
                    height: h,
                    wrapped,
                });
                cur_y += h;
            }
            cursor = Some(fill(
                Bounds::new(
                    point(bounds.left() + px(1.0), bounds.top()),
                    size(px(2.0), line_height),
                ),
                rgb(0x38bdf8),
            ));
            cursor_y_rel = Some(px(0.0));
        } else {
            let mut byte_start = 0usize;
            for slice in input.content.split('\n') {
                let byte_end = byte_start + slice.len();
                let line_text: SharedString = slice.to_string().into();

                let base_run = TextRun {
                    len: slice.len(),
                    font: style.font(),
                    color: style.color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let runs = if slice.is_empty() {
                    Vec::new()
                } else if let Some(mr) = marked_range.as_ref() {
                    let ms = mr.start.clamp(byte_start, byte_end) - byte_start;
                    let me = mr.end.clamp(byte_start, byte_end) - byte_start;
                    if ms < me {
                        vec![
                            TextRun {
                                len: ms,
                                ..base_run.clone()
                            },
                            TextRun {
                                len: me - ms,
                                underline: Some(UnderlineStyle {
                                    color: Some(base_run.color),
                                    thickness: px(1.0),
                                    wavy: false,
                                }),
                                ..base_run.clone()
                            },
                            TextRun {
                                len: slice.len() - me,
                                ..base_run
                            },
                        ]
                        .into_iter()
                        .filter(|r| r.len > 0)
                        .collect()
                    } else {
                        vec![base_run]
                    }
                } else {
                    vec![base_run]
                };

                let wrapped = shape_single_logical_line(
                    line_text,
                    font_size,
                    &runs,
                    wrap_width_opt,
                    window,
                );
                let line_h = wrapped.size(line_height).height.max(line_height);
                let line_top = bounds.top() + cur_y;

                if selected_range.is_empty() {
                    if cursor_offset >= byte_start && cursor_offset <= byte_end && cursor.is_none()
                    {
                        let local_pos = wrapped
                            .position_for_index(cursor_offset - byte_start, line_height)
                            .unwrap_or(point(px(0.0), px(0.0)));
                        cursor = Some(fill(
                            Bounds::new(
                                point(bounds.left() + local_pos.x, line_top + local_pos.y),
                                size(px(2.0), line_height),
                            ),
                            rgb(0x38bdf8),
                        ));
                        cursor_y_rel = Some(cur_y + local_pos.y);
                    }
                } else {
                    let s0 = selected_range.start.max(byte_start);
                    let s1 = selected_range.end.min(byte_end);
                    if s0 < s1 {
                        let p0 = wrapped
                            .position_for_index(s0 - byte_start, line_height)
                            .unwrap_or(point(px(0.0), px(0.0)));
                        let p1 = wrapped
                            .position_for_index(s1 - byte_start, line_height)
                            .unwrap_or(point(bounds.size.width, line_h - line_height));
                        if (p0.y - p1.y).abs() < px(0.5) {
                            selections.push(fill(
                                Bounds::from_corners(
                                    point(bounds.left() + p0.x, line_top + p0.y),
                                    point(bounds.left() + p1.x, line_top + p0.y + line_height),
                                ),
                                rgba(0x38bdf844),
                            ));
                        } else {
                            // First visual row
                            selections.push(fill(
                                Bounds::from_corners(
                                    point(bounds.left() + p0.x, line_top + p0.y),
                                    point(bounds.right(), line_top + p0.y + line_height),
                                ),
                                rgba(0x38bdf844),
                            ));
                            // Full middle rows (if any)
                            let mut mid_y = p0.y + line_height;
                            while mid_y + px(0.5) < p1.y {
                                selections.push(fill(
                                    Bounds::from_corners(
                                        point(bounds.left(), line_top + mid_y),
                                        point(bounds.right(), line_top + mid_y + line_height),
                                    ),
                                    rgba(0x38bdf844),
                                ));
                                mid_y += line_height;
                            }
                            // Final visual row
                            selections.push(fill(
                                Bounds::from_corners(
                                    point(bounds.left(), line_top + p1.y),
                                    point(bounds.left() + p1.x, line_top + p1.y + line_height),
                                ),
                                rgba(0x38bdf844),
                            ));
                        }
                    }
                }

                lines.push(LineLayout {
                    start: byte_start,
                    end: byte_end,
                    y_offset: cur_y,
                    height: line_h,
                    wrapped,
                });
                cur_y += line_h;
                byte_start = byte_end + 1; // skip '\n'
            }
        }

        PrepaintState {
            lines,
            cursor,
            cursor_y_rel,
            selections,
            line_height,
            total_height: cur_y,
            wrap_width: bounds.size.width,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        for sel in prepaint.selections.drain(..) {
            window.paint_quad(sel);
        }
        let lh = prepaint.line_height;
        for line in &prepaint.lines {
            let origin = point(bounds.origin.x, bounds.origin.y + line.y_offset);
            let _ = line
                .wrapped
                .paint(origin, lh, TextAlign::Left, None, window, cx);
        }
        if focus_handle.is_focused(window) {
            if let Some(cursor) = prepaint.cursor.take() {
                window.paint_quad(cursor);
            }
        }
        let stored_lines = std::mem::take(&mut prepaint.lines);
        let new_wrap_width = prepaint.wrap_width;
        let new_total_h = prepaint.total_height;
        let cursor_y_rel = prepaint.cursor_y_rel;

        self.input.update(cx, |input, cx| {
            let wrap_changed = (input.last_wrap_width - new_wrap_width).abs() > px(1.0);
            let height_changed = (input.last_content_height - new_total_h).abs() > px(1.0);
            input.last_lines = stored_lines;
            input.last_bounds = Some(bounds);
            input.last_line_height = lh;
            input.last_wrap_width = new_wrap_width;
            input.last_content_height = new_total_h;

            // Keep cursor visible inside fixed-height scrollable multiline inputs
            if input.fixed_lines.is_some() && input.pending_scroll_to_cursor {
                input.pending_scroll_to_cursor = false;
                if let Some(cy) = cursor_y_rel {
                    let vp_h = input.scroll_handle.bounds().size.height;
                    let max_y = input.scroll_handle.max_offset().y;
                    if vp_h > px(1.0) && max_y > px(0.0) {
                        let cur_scrolled = (-input.scroll_handle.offset().y).clamp(px(0.0), max_y);
                        let pad = px(8.0);
                        let target = if cy < cur_scrolled {
                            cy.max(px(0.0))
                        } else if cy + lh + pad > cur_scrolled + vp_h {
                            (cy + lh + pad - vp_h).clamp(px(0.0), max_y)
                        } else {
                            cur_scrolled
                        };
                        if (target - cur_scrolled).abs() > px(0.5) {
                            let cur_x = input.scroll_handle.offset().x;
                            input.scroll_handle.set_offset(point(cur_x, -target));
                            cx.notify();
                        }
                    }
                }
            }

            // If wrapped width or wrapped height changed on first frame, notify once so
            // request_layout recomputes exact internal scroll height.
            if input.multiline && (wrap_changed || height_changed) {
                cx.notify();
            }
        });
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus_handle.is_focused(window);
        let border = if self.invalid {
            rgb(0xef4444)
        } else if focused {
            rgb(0x38bdf8)
        } else {
            rgb(0x334155)
        };

        let outer = div()
            .w_full()
            .min_w_0()
            .key_context("KanbanTextInput")
            .track_focus(&self.focus_handle)
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::enter))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .rounded_md()
            .bg(rgb(0x0f172a))
            .border_1()
            .border_color(border)
            .text_sm()
            .text_color(rgb(0xf1f5f9))
            .line_height(px(LINE_HEIGHT_PX))
            .overflow_hidden();

        if let Some(lines) = self.fixed_lines {
            let fixed_h = px(lines as f32 * LINE_HEIGHT_PX + 16.0);
            let scroll_handle = self.scroll_handle.clone();
            let sb = render_vertical_scrollbar("text-input-sb", &scroll_handle, cx);
            outer
                .h(fixed_h)
                .relative()
                .flex()
                .flex_col()
                .child(
                    div()
                        .id("text-input-scroll")
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .overflow_y_scroll()
                        .track_scroll(&scroll_handle)
                        .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                        .pl_3()
                        .pr_4()
                        .py_2()
                        .child(MultiLineTextElement { input: cx.entity() }),
                )
                .child(sb)
        } else {
            outer.child(
                div()
                    .w_full()
                    .min_w_0()
                    .px_3()
                    .py_2()
                    .child(MultiLineTextElement { input: cx.entity() }),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::placeholder_lines;

    #[test]
    fn multiline_placeholder_splits_without_newlines() {
        let lines = placeholder_lines("- File X exists\n- Script exits 0 and passes tests", true);
        assert_eq!(
            lines,
            vec!["- File X exists", "- Script exits 0 and passes tests"]
        );
        assert!(lines
            .iter()
            .all(|line| !line.contains('\n') && !line.contains('\r')));
    }

    #[test]
    fn multiline_placeholder_normalizes_crlf() {
        let lines = placeholder_lines("line 1\r\nline 2\r\n", true);
        assert_eq!(lines, vec!["line 1", "line 2", ""]);
        assert!(lines
            .iter()
            .all(|line| !line.contains('\n') && !line.contains('\r')));
    }

    #[test]
    fn single_line_placeholder_collapses_newlines() {
        let lines = placeholder_lines("first line\nsecond line\r\nthird", false);
        assert_eq!(lines, vec!["first line second line third"]);
        assert!(lines
            .iter()
            .all(|line| !line.contains('\n') && !line.contains('\r')));
    }

    #[test]
    fn empty_placeholder_produces_single_empty_line() {
        assert_eq!(placeholder_lines("", true), vec![""]);
        assert_eq!(placeholder_lines("", false), vec![""]);
    }
}
