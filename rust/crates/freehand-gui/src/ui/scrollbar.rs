use gpui::{
    div, point, prelude::*, px, rgb, rgba, AnyElement, Context, ElementId, MouseButton,
    MouseDownEvent, ScrollHandle,
};

/// Renders a visible vertical scrollbar overlay tracked by `handle`.
///
/// The parent container must be `.relative()` and the scrollable child must attach
/// `.track_scroll(&handle)`. Returns a zero-size element when all content fits within the viewport.
/// Clicking anywhere along the track jumps the scroll position proportionally.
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
        .max(px(28.0))
        .min(track_h);
    let scrolled = (-handle.offset().y).clamp(px(0.0), max_y);
    let progress = (scrolled / max_y).clamp(0.0, 1.0);
    let thumb_top = (track_h - thumb_h) * progress;

    let handle_click = handle.clone();
    div()
        .id(id.into())
        .absolute()
        .top(track_pad)
        .bottom(track_pad)
        .right(px(3.0))
        .w(px(8.0))
        .rounded_full()
        .bg(rgba(0x02061799))
        .border_1()
        .border_color(rgba(0x33415566))
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |_this, ev: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
                let bounds = handle_click.bounds();
                let cur_max_y = handle_click.max_offset().y;
                if cur_max_y <= px(1.0) || bounds.size.height <= px(1.0) {
                    return;
                }
                let rel_y = (ev.position.y - bounds.top()).clamp(px(0.0), bounds.size.height);
                let frac = (rel_y / bounds.size.height).clamp(0.0, 1.0);
                let cur_x = handle_click.offset().x;
                handle_click.set_offset(point(cur_x, -(cur_max_y * frac)));
                cx.notify();
            }),
        )
        .child(
            div()
                .absolute()
                .left(px(1.0))
                .right(px(1.0))
                .top(thumb_top)
                .h(thumb_h)
                .rounded_full()
                .bg(rgb(0x475569))
                .hover(|s| s.bg(rgb(0x64748b))),
        )
        .into_any_element()
}
