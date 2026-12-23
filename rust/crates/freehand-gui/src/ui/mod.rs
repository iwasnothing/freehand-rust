pub mod board;
pub mod config_modal;
pub mod detail_panel;
pub mod text_input;
pub mod ticket_modal;

use crate::model::BoardStore;
use crate::scrum_master::ScrumMasterHandle;
use crate::ui::board::KanbanApp;
use crate::ui::text_input::bind_text_input_keys;
use gpui::{prelude::*, px, size, App, Bounds, TitlebarOptions, WindowBounds, WindowOptions};
use std::path::PathBuf;

pub fn launch_window(store: BoardStore, scrum: ScrumMasterHandle, default_workspace: PathBuf) {
    gpui_platform::application().run(move |cx: &mut App| {
        bind_text_input_keys(cx);
        let bounds = Bounds::centered(None, size(px(1440.0), px(880.0)), cx);
        let store_clone = store.clone();
        let scrum_clone = scrum.clone();
        let ws_clone = default_workspace.clone();

        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("FreeHand — Kanban Agent Board".into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                ..Default::default()
            },
            move |_, cx| cx.new(|cx| KanbanApp::new(store_clone, scrum_clone, ws_clone, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
