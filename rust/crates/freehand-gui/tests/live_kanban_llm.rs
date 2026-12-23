use freehand_gui::agent::LiveLlmClient;
use freehand_gui::model::{BoardStore, Column, NewTicketInput};
use freehand_gui::scrum_master::ScrumMaster;
use std::sync::Arc;
use std::time::Duration;
use tempfile::tempdir;

#[tokio::test]
#[ignore = "requires live local LLM at http://localhost:30008/v1"]
async fn live_kanban_end_to_end_ticket_workflow() {
    let tmp = tempdir().unwrap();
    let ws = tmp.path().join("workspace");
    std::fs::create_dir_all(&ws).unwrap();

    let store = BoardStore::open(tmp.path()).unwrap();
    let ticket = store
        .create_ticket(NewTicketInput {
            objective: "Create a greeting script".into(),
            description: "Write an executable bash script hello.sh that prints HELLO_KANBAN and run it to write its output into hello.out.".into(),
            acceptance_criteria: "1. hello.sh exists and is executable.\n2. hello.out exists and contains HELLO_KANBAN.".into(),
            workspace_dir: ws.clone(),
        })
        .unwrap();

    let (sm, handle) = ScrumMaster::new(store.clone(), Arc::new(LiveLlmClient));
    let sm = sm.with_scan_interval(Duration::from_secs(2));
    let bg = tokio::spawn(sm.run_loop());

    let deadline = tokio::time::Instant::now() + Duration::from_secs(180);
    loop {
        let cur = store.get_ticket(&ticket.id).unwrap();
        if matches!(cur.column, Column::HumanReview | Column::Blocked) {
            println!("Final column: {:?}", cur.column);
            for entry in &cur.trace {
                println!(
                    "[iter {}][{:?}] {}: {}",
                    entry.iteration, entry.kind, entry.title, entry.detail
                );
            }
            assert_eq!(cur.column, Column::HumanReview);
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for live LLM ticket"
        );
        tokio::time::sleep(Duration::from_secs(1)).await;
    }

    handle.shutdown();
    let _ = bg.await;

    let out = std::fs::read_to_string(ws.join("hello.out")).unwrap();
    assert!(out.contains("HELLO_KANBAN"));
}
