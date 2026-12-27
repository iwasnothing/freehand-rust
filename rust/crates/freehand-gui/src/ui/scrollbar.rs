use gpui::{
    div, point, prelude::*, px, rgb, rgba, AnyElement, Context, ElementId, MouseButton,
    MouseDownEvent, MouseMoveEvent, Pixels, ScrollHandle,
};

fn jump_scroll_to_pointer(handle: &ScrollHandle, pointer_y: Pixels) -> bool {
    let bounds = handle.bounds();
    let cur_max_y = handle.max_offset().y;
    if cur_max_y <= px(1.0) || bounds.size.height <= px(1.0) {
        return false;
    }
    let rel_y = (pointer_y - bounds.top()).clamp(px(0.0), bounds.size.height);
    let frac = (rel_y / bounds.size.height).clamp(0.0, 1.0);
    let cur_x = handle.offset().x;
    handle.set_offset(point(cur_x, -(cur_max_y * frac)));
    true
}

/// Scrolls a `ScrollHandle` vertically by one page (`direction`: `+1.0` = PageDown, `-1.0` = PageUp).
/// Returns `true` if the scroll offset changed.
pub fn scroll_by_page(handle: &ScrollHandle, direction: f32) -> bool {
    let viewport_h = handle.bounds().size.height;
    let max_y = handle.max_offset().y;
    if viewport_h <= px(1.0) || max_y <= px(1.0) {
        return false;
    }
    let step = (viewport_h * 0.8).max(px(80.0));
    let cur = handle.offset();
    // Scroll offsets are negative as the user scrolls down (`0` = top, `-max_y` = bottom).
    let next_y = (cur.y - step * direction).clamp(-max_y, px(0.0));
    if (next_y - cur.y).abs() <= px(0.5) {
        return false;
    }
    handle.set_offset(point(cur.x, next_y));
    true
}

/// Renders a visible vertical scrollbar overlay tracked by `handle`.
///
/// The parent container must be `.relative()` (with `.overflow_hidden().flex().flex_col()`) and
/// the scrollable child must attach `.track_scroll(&handle)`. Returns a zero-size element when all
/// content fits within the viewport. Clicking or dragging anywhere along the track updates the
/// scroll offset proportionally.
pub fn render_vertical_scrollbar<V: 'static>(
    id: impl Into<ElementId>,
    handle: &ScrollHandle,
    cx: &mut Context<V>,
) -> AnyElement {
    let viewport_h = handle.bounds().size.height;
    let max_y = handle.max_offset().y;
    if viewport_h <= px(1.0) || max_y <= px(1.0) {
        return div().w(px(0.0)).h(px(0.0)).into_any_element();
    }

    let content_h = viewport_h + max_y;
    let track_pad = px(4.0);
    let track_h = (viewport_h - track_pad * 2.0).max(px(24.0));
    let thumb_h = ((viewport_h / content_h) * track_h)
        .max(px(32.0))
        .min(track_h);
    let scrolled = (-handle.offset().y).clamp(px(0.0), max_y);
    let progress = (scrolled / max_y).clamp(0.0, 1.0);
    let thumb_top = (track_h - thumb_h) * progress;

    let handle_down = handle.clone();
    let handle_drag = handle.clone();
    div()
        .id(id.into())
        .absolute()
        .top(track_pad)
        .bottom(track_pad)
        .right(px(2.0))
        .w(px(10.0))
        .rounded_full()
        .bg(rgba(0x020617bb))
        .border_1()
        .border_color(rgba(0x47556988))
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |_this, ev: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
                if jump_scroll_to_pointer(&handle_down, ev.position.y) {
                    cx.notify();
                }
            }),
        )
        .on_mouse_move(cx.listener(move |_this, ev: &MouseMoveEvent, _window, cx| {
            if ev.dragging() && jump_scroll_to_pointer(&handle_drag, ev.position.y) {
                cx.notify();
            }
        }))
        .child(
            div()
                .absolute()
                .left(px(1.0))
                .right(px(1.0))
                .top(thumb_top)
                .h(thumb_h)
                .rounded_full()
                .bg(rgb(0x64748b))
                .hover(|s| s.bg(rgb(0x94a3b8))),
        )
        .into_any_element()
}

