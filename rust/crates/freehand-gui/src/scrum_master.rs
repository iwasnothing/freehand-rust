use crate::agent::{
    generate_ticket_draft, run_chat_turn, run_data_transform_direct_rerun, run_done_consolidation,
    run_execution_agent, run_human_comment_distillation, run_review_agent, LlmClient, TicketDraft,
    TicketDraftRequest,
};
use crate::data_transform::DataTransformRunMetrics;
use crate::model::{now_ms, BoardStore, ChatRole, Column};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot, Notify};
use tokio::task::JoinHandle;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WorkerRole {
    Execution,
    Review,
}

struct ActiveWorker {
    run_id: String,
    role: WorkerRole,
    handle: JoinHandle<()>,
}

#[derive(Debug, Clone)]
pub enum MemoryJob {
    ConsolidateDone {
        ticket_id: String,
    },
    DistillHumanComment {
        ticket_id: String,
        comment_body: String,
    },
}

struct DraftJob {
    request: TicketDraftRequest,
    reply_tx: oneshot::Sender<std::result::Result<TicketDraft, String>>,
}

struct DbtRerunJob {
    ticket_id: String,
    promote_to_done_on_pass: bool,
    reply_tx: oneshot::Sender<std::result::Result<DataTransformRunMetrics, String>>,
}

#[derive(Clone)]
pub struct ScrumMasterHandle {
    wake: Arc<Notify>,
    cancel_tx: mpsc::UnboundedSender<String>,
    chat_tx: mpsc::UnboundedSender<(String, String)>,
    memory_tx: mpsc::UnboundedSender<MemoryJob>,
    draft_tx: mpsc::UnboundedSender<DraftJob>,
    dbt_rerun_tx: mpsc::UnboundedSender<DbtRerunJob>,
    shutdown: Arc<AtomicBool>,
    active_workers: Arc<AtomicUsize>,
}

impl ScrumMasterHandle {
    pub fn wake(&self) {
        self.wake.notify_one();
    }

    pub fn cancel_ticket(&self, ticket_id: &str) {
        let _ = self.cancel_tx.send(ticket_id.to_string());
        self.wake.notify_one();
    }

    pub fn send_chat(&self, ticket_id: &str, message: String) {
        let _ = self.chat_tx.send((ticket_id.to_string(), message));
        self.wake.notify_one();
    }

    pub fn consolidate_done(&self, ticket_id: &str) {
        let _ = self.memory_tx.send(MemoryJob::ConsolidateDone {
            ticket_id: ticket_id.to_string(),
        });
        self.wake.notify_one();
    }

    pub fn distill_human_comment(&self, ticket_id: &str, comment_body: String) {
        let _ = self.memory_tx.send(MemoryJob::DistillHumanComment {
            ticket_id: ticket_id.to_string(),
            comment_body,
        });
        self.wake.notify_one();
    }

    pub fn generate_ticket_draft(
        &self,
        request: TicketDraftRequest,
    ) -> oneshot::Receiver<std::result::Result<TicketDraft, String>> {
        let (reply_tx, reply_rx) = oneshot::channel();
        if self.draft_tx.send(DraftJob { request, reply_tx }).is_ok() {
            self.wake.notify_one();
        }
        reply_rx
    }

    pub fn rerun_dbt_build(
        &self,
        ticket_id: &str,
        promote_to_done_on_pass: bool,
    ) -> oneshot::Receiver<std::result::Result<DataTransformRunMetrics, String>> {
        let (reply_tx, reply_rx) = oneshot::channel();
        if self
            .dbt_rerun_tx
            .send(DbtRerunJob {
                ticket_id: ticket_id.to_string(),
                promote_to_done_on_pass,
                reply_tx,
            })
            .is_ok()
        {
            self.wake.notify_one();
        }
        reply_rx
    }

    pub fn shutdown(&self) {
        self.shutdown.store(true, Ordering::Release);
        self.wake.notify_one();
    }

    pub fn active_count(&self) -> usize {
        self.active_workers.load(Ordering::Acquire)
    }
}

pub struct ScrumMaster {
    store: BoardStore,
    client: Arc<dyn LlmClient>,
    workers: HashMap<String, ActiveWorker>,
    chat_workers: HashMap<String, JoinHandle<()>>,
    memory_workers: Vec<JoinHandle<()>>,
    draft_workers: Vec<JoinHandle<()>>,
    dbt_rerun_workers: Vec<JoinHandle<()>>,
    wake: Arc<Notify>,
    cancel_rx: mpsc::UnboundedReceiver<String>,
    chat_rx: mpsc::UnboundedReceiver<(String, String)>,
    memory_rx: mpsc::UnboundedReceiver<MemoryJob>,
    draft_rx: mpsc::UnboundedReceiver<DraftJob>,
    dbt_rerun_rx: mpsc::UnboundedReceiver<DbtRerunJob>,
    shutdown: Arc<AtomicBool>,
    active_workers: Arc<AtomicUsize>,
    override_interval: Option<Duration>,
}

impl ScrumMaster {
    pub fn new(store: BoardStore, client: Arc<dyn LlmClient>) -> (Self, ScrumMasterHandle) {
        let wake = Arc::new(Notify::new());
        let (cancel_tx, cancel_rx) = mpsc::unbounded_channel();
        let (chat_tx, chat_rx) = mpsc::unbounded_channel();
        let (memory_tx, memory_rx) = mpsc::unbounded_channel();
        let (draft_tx, draft_rx) = mpsc::unbounded_channel();
        let (dbt_rerun_tx, dbt_rerun_rx) = mpsc::unbounded_channel();
        let shutdown = Arc::new(AtomicBool::new(false));
        let active_workers = Arc::new(AtomicUsize::new(0));
        let handle = ScrumMasterHandle {
            wake: wake.clone(),
            cancel_tx,
            chat_tx,
            memory_tx,
            draft_tx,
            dbt_rerun_tx,
            shutdown: shutdown.clone(),
            active_workers: active_workers.clone(),
        };
        let sm = Self {
            store,
            client,
            workers: HashMap::new(),
            chat_workers: HashMap::new(),
            memory_workers: Vec::new(),
            draft_workers: Vec::new(),
            dbt_rerun_workers: Vec::new(),
            wake,
            cancel_rx,
            chat_rx,
            memory_rx,
            draft_rx,
            dbt_rerun_rx,
            shutdown,
            active_workers,
            override_interval: None,
        };
        (sm, handle)
    }

    pub fn with_scan_interval(mut self, interval: Duration) -> Self {
        self.override_interval = Some(interval);
        self
    }

    pub async fn run_loop(mut self) {
        // Immediate initial scan to recover orphans or pick up queued work.
        self.tick().await;

        while !self.shutdown.load(Ordering::Acquire) {
            let interval = self
                .override_interval
                .unwrap_or_else(|| Duration::from_secs(self.store.config().scan_interval_secs));
            tokio::select! {
                _ = tokio::time::sleep(interval) => {}
                _ = self.wake.notified() => {}
            }
            if self.shutdown.load(Ordering::Acquire) {
                break;
            }
            self.tick().await;
        }

        for (_, worker) in self.workers.drain() {
            worker.handle.abort();
        }
        for (_, handle) in self.chat_workers.drain() {
            handle.abort();
        }
        for handle in self.memory_workers.drain(..) {
            handle.abort();
        }
        for handle in self.draft_workers.drain(..) {
            handle.abort();
        }
        for handle in self.dbt_rerun_workers.drain(..) {
            handle.abort();
        }
        self.active_workers.store(0, Ordering::Release);
    }

    /// Executes one full Scrum Master reconciliation scan across all columns.
    pub async fn tick(&mut self) {
        // 1. Drain explicit cancellations (e.g. user dragged an active ticket away or deleted it).
        while let Ok(ticket_id) = self.cancel_rx.try_recv() {
            if let Some(worker) = self.workers.remove(&ticket_id) {
                worker.handle.abort();
            }
            if self.store.get_ticket(&ticket_id).is_none() {
                if let Some(chat_handle) = self.chat_workers.remove(&ticket_id) {
                    chat_handle.abort();
                }
                self.store.set_chat_busy(&ticket_id, false);
            }
        }

        // 1b. Prune finished chat workers and dispatch pending ticket chat turns.
        self.chat_workers.retain(|_, h| !h.is_finished());
        while let Ok((ticket_id, message)) = self.chat_rx.try_recv() {
            if self.chat_workers.contains_key(&ticket_id) || self.store.is_chat_busy(&ticket_id) {
                continue;
            }
            if self
                .store
                .append_chat_message(&ticket_id, ChatRole::User, message, Vec::new())
                .ok()
                .flatten()
                .is_some()
            {
                self.store.set_chat_busy(&ticket_id, true);
                let handle = tokio::spawn(run_chat_turn(
                    self.store.clone(),
                    self.client.clone(),
                    ticket_id.clone(),
                ));
                self.chat_workers.insert(ticket_id, handle);
            }
        }

        // 1c. Prune finished background memory distillation jobs and dispatch new ones.
        self.memory_workers.retain(|h| !h.is_finished());
        while let Ok(job) = self.memory_rx.try_recv() {
            let store = self.store.clone();
            let client = self.client.clone();
            let handle = match job {
                MemoryJob::ConsolidateDone { ticket_id } => {
                    tokio::spawn(run_done_consolidation(store, client, ticket_id))
                }
                MemoryJob::DistillHumanComment {
                    ticket_id,
                    comment_body,
                } => tokio::spawn(run_human_comment_distillation(
                    store,
                    client,
                    ticket_id,
                    comment_body,
                )),
            };
            self.memory_workers.push(handle);
        }

        // 1d. Prune finished AI ticket draft generation workers and dispatch new requests.
        self.draft_workers.retain(|h| !h.is_finished());
        while let Ok(job) = self.draft_rx.try_recv() {
            let store = self.store.clone();
            let client = self.client.clone();
            let handle = tokio::spawn(async move {
                let res = generate_ticket_draft(store, client, job.request).await;
                let _ = job.reply_tx.send(res);
            });
            self.draft_workers.push(handle);
        }

        // 1e. Prune finished direct dbt rerun workers and dispatch new requests.
        self.dbt_rerun_workers.retain(|h| !h.is_finished());
        while let Ok(job) = self.dbt_rerun_rx.try_recv() {
            let store = self.store.clone();
            let handle = tokio::spawn(async move {
                let res = run_data_transform_direct_rerun(
                    store,
                    job.ticket_id,
                    job.promote_to_done_on_pass,
                )
                .await;
                let _ = job.reply_tx.send(res);
            });
            self.dbt_rerun_workers.push(handle);
        }

        // 2. Prune finished worker handles.
        self.workers.retain(|_, w| !w.handle.is_finished());

        let snap = self.store.snapshot();
        let cfg = snap.config;
        let now = now_ms();
        let stall_ms = cfg.stall_timeout_secs.saturating_mul(1_000);

        // 3. Reconcile active workers against current board state (abort stale/mismatched runs).
        let ticket_map: HashMap<&str, &crate::model::Ticket> =
            snap.tickets.iter().map(|t| (t.id.as_str(), t)).collect();

        let mut stale_ids = Vec::new();
        for (tid, worker) in &self.workers {
            let still_valid = ticket_map.get(tid.as_str()).is_some_and(|t| {
                let expected_col = match worker.role {
                    WorkerRole::Execution => Column::InProgress,
                    WorkerRole::Review => Column::AgentReview,
                };
                t.column == expected_col
                    && t.active_run_id.as_deref() == Some(worker.run_id.as_str())
            });
            if !still_valid {
                stale_ids.push(tid.clone());
            }
        }
        for tid in stale_ids {
            if let Some(worker) = self.workers.remove(&tid) {
                worker.handle.abort();
            }
        }

        // 4. Stall watchdog for InProgress and AgentReview tickets.
        for ticket in &snap.tickets {
            if matches!(ticket.column, Column::InProgress | Column::AgentReview) {
                if let Some(hb) = ticket.last_heartbeat_ms {
                    if self.workers.contains_key(&ticket.id) && now.saturating_sub(hb) > stall_ms {
                        if let Some(worker) = self.workers.remove(&ticket.id) {
                            worker.handle.abort();
                        }
                        let _ = self.store.mark_stalled(&ticket.id, cfg.stall_timeout_secs);
                    }
                }
            }
        }

        // Refresh snapshot after stall handling.
        let snap = self.store.snapshot();

        let mut active_exec = self
            .workers
            .values()
            .filter(|w| w.role == WorkerRole::Execution)
            .count();

        // 5. Orphan detection & recovery in InProgress.
        for ticket in &snap.tickets {
            if ticket.column == Column::InProgress && !self.workers.contains_key(&ticket.id) {
                if active_exec >= cfg.max_concurrent_agents {
                    break;
                }
                let run_id = new_run_id();
                if self
                    .store
                    .start_agent_run(
                        &ticket.id,
                        Column::InProgress,
                        Column::InProgress,
                        &run_id,
                        "Orphaned ticket detected without active agent; re-creating execution agent.",
                    )
                    .unwrap_or(false)
                {
                    let store = self.store.clone();
                    let client = self.client.clone();
                    let tid = ticket.id.clone();
                    let rid = run_id.clone();
                    let wake = self.wake.clone();
                    let handle = tokio::spawn(async move {
                        let _guard = WakeOnDrop(wake);
                        run_execution_agent(store, client, tid, rid).await;
                    });
                    self.workers.insert(
                        ticket.id.clone(),
                        ActiveWorker {
                            run_id,
                            role: WorkerRole::Execution,
                            handle,
                        },
                    );
                    active_exec += 1;
                }
            }
        }

        // 6. AgentReview dispatch & orphan recovery.
        for ticket in &snap.tickets {
            if ticket.column == Column::AgentReview && !self.workers.contains_key(&ticket.id) {
                let run_id = new_run_id();
                if self
                    .store
                    .start_agent_run(
                        &ticket.id,
                        Column::AgentReview,
                        Column::AgentReview,
                        &run_id,
                        "Scrum Master dispatched independent review agent.",
                    )
                    .unwrap_or(false)
                {
                    let store = self.store.clone();
                    let client = self.client.clone();
                    let tid = ticket.id.clone();
                    let rid = run_id.clone();
                    let wake = self.wake.clone();
                    let handle = tokio::spawn(async move {
                        let _guard = WakeOnDrop(wake);
                        run_review_agent(store, client, tid, rid).await;
                    });
                    self.workers.insert(
                        ticket.id.clone(),
                        ActiveWorker {
                            run_id,
                            role: WorkerRole::Review,
                            handle,
                        },
                    );
                }
            }
        }

        // 7. To-Do dispatch (respecting max_concurrent_agents).
        for ticket in &snap.tickets {
            if active_exec >= cfg.max_concurrent_agents {
                break;
            }
            if ticket.column == Column::ToDo && !self.workers.contains_key(&ticket.id) {
                let run_id = new_run_id();
                if self
                    .store
                    .start_agent_run(
                        &ticket.id,
                        Column::ToDo,
                        Column::InProgress,
                        &run_id,
                        "Scrum Master started execution agent for To-Do ticket.",
                    )
                    .unwrap_or(false)
                {
                    let store = self.store.clone();
                    let client = self.client.clone();
                    let tid = ticket.id.clone();
                    let rid = run_id.clone();
                    let wake = self.wake.clone();
                    let handle = tokio::spawn(async move {
                        let _guard = WakeOnDrop(wake);
                        run_execution_agent(store, client, tid, rid).await;
                    });
                    self.workers.insert(
                        ticket.id.clone(),
                        ActiveWorker {
                            run_id,
                            role: WorkerRole::Execution,
                            handle,
                        },
                    );
                    active_exec += 1;
                }
            }
        }

        self.active_workers
            .store(self.workers.len(), Ordering::Release);
    }
}

struct WakeOnDrop(Arc<Notify>);

impl Drop for WakeOnDrop {
    fn drop(&mut self) {
        self.0.notify_one();
    }
}

fn new_run_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..12].to_string()
}
