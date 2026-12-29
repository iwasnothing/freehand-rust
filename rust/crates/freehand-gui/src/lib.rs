pub mod agent;
pub mod coding;
pub mod data_transform;
pub mod memory;
pub mod model;
pub mod research;
pub mod sag2;
pub mod scrum_master;
pub mod skills;
pub mod ui;

use crate::agent::LiveLlmClient;
use crate::model::{BoardStore, GuiError, Result};
use crate::scrum_master::ScrumMaster;
use std::path::PathBuf;
use std::sync::Arc;

/// Launches the FreeHand GPUI Kanban desktop application.
/// Must be called on the main OS thread.
pub fn run(home: PathBuf, default_workspace: PathBuf) -> Result<()> {
    let store = BoardStore::open(&home)?;
    let client = Arc::new(LiveLlmClient);
    let (scrum_master, scrum_handle) = ScrumMaster::new(store.clone(), client);

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("freehand-scrum-master")
        .build()
        .map_err(|e| GuiError::Io(format!("failed to start tokio runtime: {e}")))?;

    let bg_handle = rt.spawn(async move {
        scrum_master.run_loop().await;
    });

    ui::launch_window(store, scrum_handle.clone(), default_workspace);

    scrum_handle.shutdown();
    bg_handle.abort();
    rt.shutdown_background();
    Ok(())
}
