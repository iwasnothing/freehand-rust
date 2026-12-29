use crate::coding::{
    CodingTicketConfig, ProgrammingLanguage, TaskType, TestEvaluationResult,
};
use crate::data_transform::{
    DataTransformRunMetrics, DataTransformTicketConfig, DatasetSchemaPreview,
};
use crate::memory::{ticket_group, MemoryStore};
use crate::research::{
    DecisionModelMode, ResearchQualityScores, ResearchRunMetrics, ResearchTicketConfig,
    DEFAULT_GEMINI_DECISION_MODEL,
};
use crate::skills::InstalledSkill;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

pub const DEFAULT_ENDPOINT_URL: &str = "http://localhost:30008/v1";
pub const DEFAULT_MODEL_ID: &str = "RadixArk/Qwen4-35B-A3B-NVFP4";
pub const DEFAULT_PROVIDER: &str = "openai-chat";
pub const DEFAULT_STALL_TIMEOUT_SECS: u64 = 120;
pub const DEFAULT_SCAN_INTERVAL_SECS: u64 = 5;
pub const DEFAULT_MAX_ITERATIONS: u32 = 5;
pub const DEFAULT_MAX_CONCURRENT_AGENTS: usize = 2;
pub const DEFAULT_MAX_REVIEW_REJECTIONS: u32 = 3;

#[derive(Debug, Error)]
pub enum GuiError {
    #[error("io error: {0}")]
    Io(String),
    #[error("{0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, GuiError>;

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Column {
    ToDo,
    InProgress,
    Blocked,
    AgentReview,
    HumanReview,
    Done,
}

impl Column {
    pub const ALL: [Column; 6] = [
        Column::ToDo,
        Column::InProgress,
        Column::Blocked,
        Column::AgentReview,
        Column::HumanReview,
        Column::Done,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Column::ToDo => "To-Do",
            Column::InProgress => "In Progress",
            Column::Blocked => "Blocked",
            Column::AgentReview => "Agent Review",
            Column::HumanReview => "Human Review",
            Column::Done => "Done",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Column::ToDo => "to-do",
            Column::InProgress => "in-progress",
            Column::Blocked => "blocked",
            Column::AgentReview => "agent-review",
            Column::HumanReview => "human-review",
            Column::Done => "done",
        }
    }

    pub fn accent_hex(self) -> u32 {
        match self {
            Column::ToDo => 0x94a3b8,
            Column::InProgress => 0x38bdf8,
            Column::Blocked => 0xf87171,
            Column::AgentReview => 0xc084fc,
            Column::HumanReview => 0xfbbf24,
            Column::Done => 0x34d399,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TraceKind {
    StatusChange,
    Plan,
    Step,
    ToolCall,
    ToolOutput,
    TestRun,
    SagSearch,
    DataTransform,
    SelfReview,
    AgentReview,
    GapAnalysis,
    Memory,
    Error,
    System,
}

impl TraceKind {
    pub fn label(&self) -> &'static str {
        match self {
            TraceKind::StatusChange => "STATUS",
            TraceKind::Plan => "PLAN",
            TraceKind::Step => "STEP",
            TraceKind::ToolCall => "BASH",
            TraceKind::ToolOutput => "OUTPUT",
            TraceKind::TestRun => "TESTS",
            TraceKind::SagSearch => "SAG2",
            TraceKind::DataTransform => "DBT",
            TraceKind::SelfReview => "SELF-REVIEW",
            TraceKind::AgentReview => "AGENT-REVIEW",
            TraceKind::GapAnalysis => "GAP ANALYSIS",
            TraceKind::Memory => "MEMORY",
            TraceKind::Error => "ERROR",
            TraceKind::System => "SYSTEM",
        }
    }

    pub fn badge_hex(&self) -> u32 {
        match self {
            TraceKind::StatusChange => 0x64748b,
            TraceKind::Plan => 0x38bdf8,
            TraceKind::Step => 0x818cf8,
            TraceKind::ToolCall => 0x2dd4bf,
            TraceKind::ToolOutput => 0x475569,
            TraceKind::TestRun => 0x10b981,
            TraceKind::SagSearch => 0xa855f7,
            TraceKind::DataTransform => 0xf59e0b,
            TraceKind::SelfReview => 0xa78bfa,
            TraceKind::AgentReview => 0xc084fc,
            TraceKind::GapAnalysis => 0xf59e0b,
            TraceKind::Memory => 0x22d3ee,
            TraceKind::Error => 0xef4444,
            TraceKind::System => 0x64748b,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceEntry {
    pub timestamp_ms: u64,
    pub iteration: u32,
    pub kind: TraceKind,
    pub title: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewComment {
    pub id: String,
    pub author: String,
    pub timestamp_ms: u64,
    pub body: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatRole {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: String,
    pub role: ChatRole,
    pub timestamp_ms: u64,
    pub content: String,
    #[serde(default)]
    pub tool_summary: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    Created,
    Modified,
    Deleted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactChange {
    pub kind: ArtifactKind,
    pub path: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketUsage {
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub cache_write_tokens: u64,
    pub output_tokens: u64,
    pub reasoning_tokens: u64,
    pub llm_calls: u32,
    /// Estimated cost in micro-USD (1_000_000 = $1.00) to preserve `Eq`.
    pub estimated_cost_micros: u64,
    pub cost_known: bool,
}

impl TicketUsage {
    pub fn total_tokens(&self) -> u64 {
        self.input_tokens.saturating_add(self.output_tokens)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewResult {
    pub passed: bool,
    pub summary: String,
    pub gap_analysis: String,
    pub iteration: u32,
    pub timestamp_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStage {
    Cloning,
    Ingesting,
    Installing,
    Discovering,
    Planning,
    Executing,
    Generating,
    Retrieving,
    Drafting,
    Testing,
    Compiling,
    SelfReviewing,
    AgentReviewing,
    Building,
}

impl RunStage {
    pub fn label(self) -> &'static str {
        match self {
            RunStage::Cloning => "Cloning Repo",
            RunStage::Ingesting => "Ingesting Docs",
            RunStage::Installing => "Installing Tools",
            RunStage::Discovering => "Discovering Schemas",
            RunStage::Planning => "Planning",
            RunStage::Executing => "Executing",
            RunStage::Generating => "Generating dbt Files",
            RunStage::Retrieving => "SAG2 Retrieval",
            RunStage::Drafting => "Writing Report",
            RunStage::Testing => "Running Tests",
            RunStage::Compiling => "Compiling & Testing",
            RunStage::SelfReviewing => "Self-Review",
            RunStage::AgentReviewing => "Agent Review",
            RunStage::Building => "Building Lake",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            RunStage::Cloning => "Cloning",
            RunStage::Ingesting => "Ingesting",
            RunStage::Installing => "Install",
            RunStage::Discovering => "Discover",
            RunStage::Planning => "Planning",
            RunStage::Executing => "Executing",
            RunStage::Generating => "Generate",
            RunStage::Retrieving => "Retrieving",
            RunStage::Drafting => "Writing",
            RunStage::Testing => "Testing",
            RunStage::Compiling => "Compile",
            RunStage::SelfReviewing => "Self-Review",
            RunStage::AgentReviewing => "Review",
            RunStage::Building => "Build",
        }
    }

    pub fn step_index(self) -> usize {
        match self {
            RunStage::Cloning | RunStage::Ingesting | RunStage::Installing => 0,
            RunStage::Planning | RunStage::Discovering => 1,
            RunStage::Executing | RunStage::Retrieving | RunStage::Generating => 2,
            RunStage::Drafting | RunStage::Testing | RunStage::Compiling => 3,
            RunStage::SelfReviewing => 4,
            RunStage::AgentReviewing | RunStage::Building => 5,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ticket {
    pub id: String,
    pub objective: String,
    pub description: String,
    pub acceptance_criteria: String,
    pub workspace_dir: PathBuf,
    pub column: Column,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub last_heartbeat_ms: Option<u64>,
    pub current_iteration: u32,
    pub review_rejections: u32,
    pub active_run_id: Option<String>,
    #[serde(default)]
    pub active_stage: Option<RunStage>,
    #[serde(default)]
    pub active_stage_detail: Option<String>,
    pub blocked_reason: Option<String>,
    pub latest_plan: Option<String>,
    pub latest_gap_analysis: Option<String>,
    #[serde(default)]
    pub completion_summary: Option<String>,
    #[serde(default)]
    pub latest_review_result: Option<ReviewResult>,
    #[serde(default)]
    pub artifacts: Vec<ArtifactChange>,
    #[serde(default)]
    pub started_at_ms: Option<u64>,
    #[serde(default)]
    pub completed_at_ms: Option<u64>,
    #[serde(default)]
    pub total_duration_ms: u64,
    #[serde(default)]
    pub active_run_started_ms: Option<u64>,
    #[serde(default)]
    pub last_model_id: Option<String>,
    #[serde(default)]
    pub usage: TicketUsage,
    #[serde(default)]
    pub task_type: TaskType,
    #[serde(default)]
    pub coding: Option<CodingTicketConfig>,
    #[serde(default)]
    pub latest_test_evaluation: Option<TestEvaluationResult>,
    #[serde(default)]
    pub research: Option<ResearchTicketConfig>,
    #[serde(default)]
    pub latest_research_quality: Option<ResearchQualityScores>,
    #[serde(default)]
    pub latest_research_metrics: Option<ResearchRunMetrics>,
    #[serde(default)]
    pub data_transform: Option<DataTransformTicketConfig>,
    #[serde(default)]
    pub latest_data_transform_metrics: Option<DataTransformRunMetrics>,
    #[serde(default)]
    pub skills: Vec<InstalledSkill>,
    #[serde(default)]
    pub trace: Vec<TraceEntry>,
    #[serde(default)]
    pub comments: Vec<ReviewComment>,
    #[serde(default)]
    pub chat_history: Vec<ChatMessage>,
}

impl Ticket {
    pub fn is_coding(&self) -> bool {
        self.task_type == TaskType::Coding
    }

    pub fn is_research(&self) -> bool {
        self.task_type == TaskType::Research
    }

    pub fn is_data_transform(&self) -> bool {
        self.task_type == TaskType::DataTransform
    }

    pub fn coding_config(&self) -> Option<&CodingTicketConfig> {
        if self.is_coding() {
            self.coding.as_ref()
        } else {
            None
        }
    }

    pub fn research_config(&self) -> Option<&ResearchTicketConfig> {
        if self.is_research() {
            self.research.as_ref()
        } else {
            None
        }
    }

    pub fn data_transform_config(&self) -> Option<&DataTransformTicketConfig> {
        if self.is_data_transform() {
            self.data_transform.as_ref()
        } else {
            None
        }
    }

    pub fn requires_prod_approval(&self) -> bool {
        if !self.is_data_transform() {
            return false;
        }
        let cfg_requires = self
            .data_transform
            .as_ref()
            .is_some_and(|c| c.requires_human_approval());
        let metrics_requires = self
            .latest_data_transform_metrics
            .as_ref()
            .is_some_and(|m| m.requires_human_approval && !m.prod_build_executed);
        let prod_done = self
            .latest_data_transform_metrics
            .as_ref()
            .is_some_and(|m| m.prod_build_executed);
        (cfg_requires || metrics_requires) && !prod_done
    }

    pub fn is_coding_with_tests(&self) -> bool {
        self.coding_config()
            .map(|c| c.run_all_tests)
            .unwrap_or(self.is_coding())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KanbanConfig {
    #[serde(default = "default_provider")]
    pub provider: String,
    #[serde(default = "default_endpoint_url")]
    pub endpoint_url: String,
    #[serde(default = "default_model_id")]
    pub model_id: String,
    #[serde(default)]
    pub api_key_env: Option<String>,
    #[serde(default = "default_stall_timeout")]
    pub stall_timeout_secs: u64,
    #[serde(default = "default_scan_interval")]
    pub scan_interval_secs: u64,
    #[serde(default = "default_max_iterations")]
    pub max_iterations: u32,
    #[serde(default = "default_max_concurrent")]
    pub max_concurrent_agents: usize,
    #[serde(default = "default_max_rejections")]
    pub max_review_rejections: u32,
    #[serde(default)]
    pub decision_model_mode: DecisionModelMode,
    #[serde(default = "default_gemini_decision_model")]
    pub gemini_decision_model: String,
    #[serde(default = "default_gemini_api_key_env")]
    pub gemini_api_key_env: Option<String>,
}

fn default_provider() -> String {
    DEFAULT_PROVIDER.to_string()
}
fn default_endpoint_url() -> String {
    std::env::var("LOCAL_LLM_API_BASE").unwrap_or_else(|_| DEFAULT_ENDPOINT_URL.to_string())
}
fn default_model_id() -> String {
    std::env::var("LOCAL_LLM_MODEL").unwrap_or_else(|_| DEFAULT_MODEL_ID.to_string())
}
fn default_stall_timeout() -> u64 {
    DEFAULT_STALL_TIMEOUT_SECS
}
fn default_scan_interval() -> u64 {
    DEFAULT_SCAN_INTERVAL_SECS
}
fn default_max_iterations() -> u32 {
    DEFAULT_MAX_ITERATIONS
}
fn default_max_concurrent() -> usize {
    DEFAULT_MAX_CONCURRENT_AGENTS
}
fn default_max_rejections() -> u32 {
    DEFAULT_MAX_REVIEW_REJECTIONS
}
fn default_gemini_decision_model() -> String {
    DEFAULT_GEMINI_DECISION_MODEL.to_string()
}
fn default_gemini_api_key_env() -> Option<String> {
    Some("GEMINI_API_KEY".to_string())
}

impl Default for KanbanConfig {
    fn default() -> Self {
        Self {
            provider: default_provider(),
            endpoint_url: default_endpoint_url(),
            model_id: default_model_id(),
            api_key_env: None,
            stall_timeout_secs: DEFAULT_STALL_TIMEOUT_SECS,
            scan_interval_secs: DEFAULT_SCAN_INTERVAL_SECS,
            max_iterations: DEFAULT_MAX_ITERATIONS,
            max_concurrent_agents: DEFAULT_MAX_CONCURRENT_AGENTS,
            max_review_rejections: DEFAULT_MAX_REVIEW_REJECTIONS,
            decision_model_mode: DecisionModelMode::SystemDefault,
            gemini_decision_model: default_gemini_decision_model(),
            gemini_api_key_env: default_gemini_api_key_env(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BoardState {
    pub next_seq: u64,
    pub tickets: Vec<Ticket>,
}

#[derive(Debug, Clone)]
pub struct BoardSnapshot {
    pub revision: u64,
    pub tickets: Vec<Ticket>,
    pub config: KanbanConfig,
    pub load_warnings: Vec<String>,
    pub chat_busy_tickets: HashSet<String>,
}

#[derive(Debug, Clone)]
pub struct RunOutcome {
    pub target_column: Column,
    pub blocked_reason: Option<String>,
    pub increment_rejections: bool,
    pub reset_rejections: bool,
    pub summary_title: String,
    pub summary_detail: String,
}

#[derive(Debug, Clone)]
pub struct NewTicketInput {
    pub objective: String,
    pub description: String,
    pub acceptance_criteria: String,
    pub workspace_dir: PathBuf,
}

struct StoreInner {
    home: PathBuf,
    kanban_dir: PathBuf,
    memory: MemoryStore,
    state: Mutex<BoardState>,
    config: Mutex<KanbanConfig>,
    load_warnings: Mutex<Vec<String>>,
    chat_busy: Mutex<HashSet<String>>,
    revision: AtomicU64,
}

#[derive(Clone)]
pub struct BoardStore {
    inner: Arc<StoreInner>,
}

impl BoardStore {
    pub fn open(home: &Path) -> Result<Self> {
        let kanban_dir = home.join("kanban");
        std::fs::create_dir_all(&kanban_dir).map_err(|e| GuiError::Io(e.to_string()))?;

        let mut load_warnings = Vec::new();

        let board_path = kanban_dir.join("board.json");
        let state = if board_path.exists() {
            let raw =
                std::fs::read_to_string(&board_path).map_err(|e| GuiError::Io(e.to_string()))?;
            match serde_json::from_str::<BoardState>(&raw) {
                Ok(parsed) => parsed,
                Err(err) => {
                    let backup = backup_corrupt_file(&board_path)?;
                    let backup_name = backup
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| backup.display().to_string());
                    load_warnings.push(format!(
                        "Corrupt board.json could not be parsed ({err}); backed up to {backup_name} and started with an empty board."
                    ));
                    BoardState::default()
                }
            }
        } else {
            BoardState::default()
        };

        let cfg_path = kanban_dir.join("config.json");
        let config = if cfg_path.exists() {
            let raw =
                std::fs::read_to_string(&cfg_path).map_err(|e| GuiError::Io(e.to_string()))?;
            match serde_json::from_str::<KanbanConfig>(&raw) {
                Ok(parsed) => parsed,
                Err(err) => {
                    let backup = backup_corrupt_file(&cfg_path)?;
                    let backup_name = backup
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| backup.display().to_string());
                    load_warnings.push(format!(
                        "Corrupt config.json could not be parsed ({err}); backed up to {backup_name} and restored defaults."
                    ));
                    seed_config_from_user_home(home)
                }
            }
        } else {
            seed_config_from_user_home(home)
        };

        let memory_db_path = kanban_dir.join("memory.db");
        let device_id = format!(
            "freehand-{}",
            std::env::var("USER").unwrap_or_else(|_| "local".into())
        );
        let memory = MemoryStore::open(&memory_db_path, &device_id)?;

        let store = Self {
            inner: Arc::new(StoreInner {
                home: home.to_path_buf(),
                kanban_dir,
                memory,
                state: Mutex::new(state),
                config: Mutex::new(config),
                load_warnings: Mutex::new(load_warnings),
                chat_busy: Mutex::new(HashSet::new()),
                revision: AtomicU64::new(1),
            }),
        };
        store.persist_config()?;
        Ok(store)
    }

    pub fn memory(&self) -> MemoryStore {
        self.inner.memory.clone()
    }

    pub fn home(&self) -> &Path {
        &self.inner.home
    }

    pub fn kanban_dir(&self) -> &Path {
        &self.inner.kanban_dir
    }

    pub fn revision(&self) -> u64 {
        self.inner.revision.load(Ordering::Acquire)
    }

    fn bump(&self) {
        self.inner.revision.fetch_add(1, Ordering::Release);
    }

    fn persist_state_locked(&self, state: &BoardState) -> Result<()> {
        let path = self.inner.kanban_dir.join("board.json");
        let encoded =
            serde_json::to_string_pretty(state).map_err(|e| GuiError::Io(e.to_string()))?;
        atomic_write(&path, encoded.as_bytes())
    }

    fn persist_config(&self) -> Result<()> {
        let cfg = self.inner.config.lock().unwrap().clone();
        let path = self.inner.kanban_dir.join("config.json");
        let encoded =
            serde_json::to_string_pretty(&cfg).map_err(|e| GuiError::Io(e.to_string()))?;
        atomic_write(&path, encoded.as_bytes())
    }

    pub fn snapshot(&self) -> BoardSnapshot {
        let tickets = self.inner.state.lock().unwrap().tickets.clone();
        let config = self.inner.config.lock().unwrap().clone();
        let load_warnings = self.inner.load_warnings.lock().unwrap().clone();
        let chat_busy_tickets = self.inner.chat_busy.lock().unwrap().clone();
        BoardSnapshot {
            revision: self.revision(),
            tickets,
            config,
            load_warnings,
            chat_busy_tickets,
        }
    }

    pub fn load_warnings(&self) -> Vec<String> {
        self.inner.load_warnings.lock().unwrap().clone()
    }

    pub fn dismiss_load_warnings(&self) {
        self.inner.load_warnings.lock().unwrap().clear();
        self.bump();
    }

    pub fn config(&self) -> KanbanConfig {
        self.inner.config.lock().unwrap().clone()
    }

    pub fn update_config(&self, mut cfg: KanbanConfig) -> Result<()> {
        cfg.endpoint_url = cfg.endpoint_url.trim().to_string();
        cfg.model_id = cfg.model_id.trim().to_string();
        if cfg.endpoint_url.is_empty() {
            return Err(GuiError::Invalid(
                "LLM provider endpoint URL cannot be empty".into(),
            ));
        }
        if cfg.model_id.is_empty() {
            return Err(GuiError::Invalid("Model ID cannot be empty".into()));
        }
        if cfg.stall_timeout_secs < 1 {
            return Err(GuiError::Invalid(
                "Stall timeout must be at least 1 second".into(),
            ));
        }
        if cfg.max_iterations == 0 {
            cfg.max_iterations = 1;
        }
        if cfg.max_concurrent_agents == 0 {
            cfg.max_concurrent_agents = 1;
        }
        if cfg.scan_interval_secs == 0 {
            cfg.scan_interval_secs = 1;
        }
        if cfg
            .api_key_env
            .as_deref()
            .is_some_and(|s| s.trim().is_empty())
        {
            cfg.api_key_env = None;
        }
        {
            let mut guard = self.inner.config.lock().unwrap();
            *guard = cfg;
        }
        self.persist_config()?;
        self.bump();
        Ok(())
    }

    pub fn create_ticket(&self, input: NewTicketInput) -> Result<Ticket> {
        self.create_ticket_with_skills(input, Vec::new())
    }

    pub fn create_ticket_with_skills(
        &self,
        input: NewTicketInput,
        skills: Vec<InstalledSkill>,
    ) -> Result<Ticket> {
        self.create_ticket_with_options(input, TaskType::General, None, skills)
    }

    pub fn create_ticket_with_options(
        &self,
        input: NewTicketInput,
        task_type: TaskType,
        coding: Option<CodingTicketConfig>,
        skills: Vec<InstalledSkill>,
    ) -> Result<Ticket> {
        let objective = input.objective.trim().to_string();
        let _description = input.description.trim().to_string();
        let acceptance_criteria = input.acceptance_criteria.trim().to_string();
        if objective.is_empty() {
            return Err(GuiError::Invalid("Objective is required".into()));
        }
        if acceptance_criteria.is_empty() {
            return Err(GuiError::Invalid("Acceptance criteria is required".into()));
        }
        if input.workspace_dir.as_os_str().is_empty() {
            return Err(GuiError::Invalid("Workspace folder is required".into()));
        }

        let coding = match task_type {
            TaskType::Coding => Some(coding.unwrap_or_default()),
            TaskType::Research | TaskType::DataTransform | TaskType::General => None,
        };
        let research = match task_type {
            TaskType::Research => Some(ResearchTicketConfig::default()),
            TaskType::Coding | TaskType::DataTransform | TaskType::General => None,
        };
        let data_transform = match task_type {
            TaskType::DataTransform => Some(DataTransformTicketConfig::default()),
            TaskType::Coding | TaskType::Research | TaskType::General => None,
        };
        self.create_ticket_internal(input, task_type, coding, research, data_transform, skills)
    }

    pub fn create_ticket_full(
        &self,
        input: NewTicketInput,
        task_type: TaskType,
        coding: Option<CodingTicketConfig>,
        research: Option<ResearchTicketConfig>,
        skills: Vec<InstalledSkill>,
    ) -> Result<Ticket> {
        let coding = match task_type {
            TaskType::Coding => Some(coding.unwrap_or_default()),
            TaskType::Research | TaskType::DataTransform | TaskType::General => None,
        };
        let research = match task_type {
            TaskType::Research => Some(research.unwrap_or_default()),
            TaskType::Coding | TaskType::DataTransform | TaskType::General => None,
        };
        let data_transform = match task_type {
            TaskType::DataTransform => Some(DataTransformTicketConfig::default()),
            TaskType::Coding | TaskType::Research | TaskType::General => None,
        };
        self.create_ticket_internal(input, task_type, coding, research, data_transform, skills)
    }

    pub fn create_ticket_with_data_transform(
        &self,
        input: NewTicketInput,
        data_transform: DataTransformTicketConfig,
        skills: Vec<InstalledSkill>,
    ) -> Result<Ticket> {
        self.create_ticket_internal(
            input,
            TaskType::DataTransform,
            None,
            None,
            Some(data_transform),
            skills,
        )
    }

    fn create_ticket_internal(
        &self,
        input: NewTicketInput,
        task_type: TaskType,
        coding: Option<CodingTicketConfig>,
        research: Option<ResearchTicketConfig>,
        data_transform: Option<DataTransformTicketConfig>,
        skills: Vec<InstalledSkill>,
    ) -> Result<Ticket> {
        let objective = input.objective.trim().to_string();
        let description = input.description.trim().to_string();
        let acceptance_criteria = input.acceptance_criteria.trim().to_string();
        if objective.is_empty() {
            return Err(GuiError::Invalid("Objective is required".into()));
        }
        if acceptance_criteria.is_empty() {
            return Err(GuiError::Invalid("Acceptance criteria is required".into()));
        }
        if input.workspace_dir.as_os_str().is_empty() {
            return Err(GuiError::Invalid("Workspace folder is required".into()));
        }

        let mut detail_parts = vec![format!(
            "Added {} ticket to To-Do queue.",
            task_type.label()
        )];
        if let Some(c) = &coding {
            if let Some(repo) = c.repo_display_label() {
                detail_parts.push(format!(
                    "GitHub repo: {repo}{}.",
                    if c.repo_cloned {
                        " (cloned)"
                    } else {
                        " (will auto-clone on start)"
                    }
                ));
            }
            if let Some(lang) = c.effective_language() {
                detail_parts.push(format!("Language: {}.", lang.label()));
            }
            if c.run_all_tests {
                detail_parts.push("Evaluation: runs full test suite.".into());
            }
        }
        if let Some(r) = &research {
            detail_parts.push(format!(
                "Source docs: `{}` -> Output: `{}`.",
                r.source_docs_subfolder,
                r.resolve_report_rel_path(&objective)
            ));
            if let Some(tmpl) = &r.sample_template {
                detail_parts.push(format!(
                    "Template: `{}` (match format: {}).",
                    tmpl.file_name,
                    if r.match_sample_format { "on" } else { "off" }
                ));
            }
        }
        if let Some(dt) = &data_transform {
            detail_parts.push(format!(
                "Data source: `{}` -> dbt project `{}` ({}, target: `{}`).",
                dt.data_source,
                dt.dbt_project_dir,
                dt.catalog_backend.short_label(),
                dt.dbt_target.label()
            ));
            if dt.requires_human_approval() {
                detail_parts.push("Policy gate: requires human approval before prod/migration promotion.".into());
            }
        }
        if !skills.is_empty() {
            let names: Vec<&str> = skills.iter().map(|s| s.name.as_str()).collect();
            detail_parts.push(format!(
                "Installed {} skill(s): {}.",
                skills.len(),
                names.join(", ")
            ));
        }
        let created_detail = detail_parts.join(" ");

        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        guard.next_seq += 1;
        let id = format!("FH-{:03}", guard.next_seq);
        let ticket = Ticket {
            id,
            objective,
            description,
            acceptance_criteria,
            workspace_dir: input.workspace_dir,
            column: Column::ToDo,
            created_at_ms: ts,
            updated_at_ms: ts,
            last_heartbeat_ms: None,
            current_iteration: 0,
            review_rejections: 0,
            active_run_id: None,
            active_stage: None,
            active_stage_detail: None,
            blocked_reason: None,
            latest_plan: None,
            latest_gap_analysis: None,
            completion_summary: None,
            latest_review_result: None,
            artifacts: Vec::new(),
            started_at_ms: None,
            completed_at_ms: None,
            total_duration_ms: 0,
            active_run_started_ms: None,
            last_model_id: None,
            usage: TicketUsage::default(),
            task_type,
            coding,
            latest_test_evaluation: None,
            research,
            latest_research_quality: None,
            latest_research_metrics: None,
            data_transform,
            latest_data_transform_metrics: None,
            skills,
            trace: vec![TraceEntry {
                timestamp_ms: ts,
                iteration: 0,
                kind: TraceKind::StatusChange,
                title: "Ticket created".into(),
                detail: created_detail,
            }],
            comments: Vec::new(),
            chat_history: Vec::new(),
        };
        guard.tickets.push(ticket.clone());
        self.persist_state_locked(&guard)?;
        drop(guard);
        let _ = self.inner.memory.record_ticket_created(&ticket);
        self.bump();
        Ok(ticket)
    }

    pub fn get_ticket(&self, ticket_id: &str) -> Option<Ticket> {
        self.inner
            .state
            .lock()
            .unwrap()
            .tickets
            .iter()
            .find(|t| t.id == ticket_id)
            .cloned()
    }

    pub fn delete_ticket(&self, ticket_id: &str) -> Result<bool> {
        let mut guard = self.inner.state.lock().unwrap();
        let before = guard.tickets.len();
        guard.tickets.retain(|t| t.id != ticket_id);
        let removed = guard.tickets.len() < before;
        if removed {
            self.persist_state_locked(&guard)?;
            drop(guard);
            self.bump();
        }
        Ok(removed)
    }

    /// Moves a ticket manually (from UI drag-and-drop or quick action).
    /// Returns `true` if the column changed and any active worker should be cancelled.
    pub fn move_ticket_manual(&self, ticket_id: &str, target: Column) -> Result<bool> {
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) else {
            return Ok(false);
        };
        if ticket.column == target {
            return Ok(false);
        }
        let from = ticket.column;
        if let Some(run_start) = ticket.active_run_started_ms.take() {
            ticket.total_duration_ms = ticket
                .total_duration_ms
                .saturating_add(ts.saturating_sub(run_start));
        }
        ticket.column = target;
        ticket.updated_at_ms = ts;
        ticket.active_run_id = None;
        ticket.active_stage = None;
        ticket.active_stage_detail = None;
        ticket.last_heartbeat_ms = None;
        if target != Column::Blocked {
            ticket.blocked_reason = None;
        }
        if target == Column::ToDo {
            ticket.review_rejections = 0;
        }
        if target == Column::Done {
            ticket.completed_at_ms.get_or_insert(ts);
        }
        ticket.trace.push(TraceEntry {
            timestamp_ms: ts,
            iteration: ticket.current_iteration,
            kind: TraceKind::StatusChange,
            title: format!("Moved {} -> {}", from.label(), target.label()),
            detail: "Manual move by user.".into(),
        });
        let updated_ticket = ticket.clone();
        self.persist_state_locked(&guard)?;
        drop(guard);
        let _ = self.inner.memory.record_ticket_status(
            &updated_ticket,
            &format!("Manual move {} -> {}", from.label(), target.label()),
        );
        self.bump();
        Ok(true)
    }

    /// Assigns an agent run to a ticket (transitioning ToDo -> InProgress, or attaching to an orphan).
    pub fn start_agent_run(
        &self,
        ticket_id: &str,
        expected_column: Column,
        target_column: Column,
        run_id: &str,
        system_note: &str,
    ) -> Result<bool> {
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) else {
            return Ok(false);
        };
        if ticket.column != expected_column {
            return Ok(false);
        }
        ticket.column = target_column;
        ticket.active_run_id = Some(run_id.to_string());
        ticket.active_stage = Some(match target_column {
            Column::AgentReview => RunStage::AgentReviewing,
            _ => RunStage::Planning,
        });
        ticket.active_stage_detail = None;
        ticket.last_heartbeat_ms = Some(ts);
        ticket.started_at_ms.get_or_insert(ts);
        ticket.active_run_started_ms = Some(ts);
        ticket.updated_at_ms = ts;
        ticket.blocked_reason = None;
        ticket.trace.push(TraceEntry {
            timestamp_ms: ts,
            iteration: ticket.current_iteration,
            kind: TraceKind::StatusChange,
            title: format!("Queue -> {}", target_column.label()),
            detail: system_note.to_string(),
        });
        let updated_ticket = ticket.clone();
        self.persist_state_locked(&guard)?;
        drop(guard);
        if expected_column != target_column {
            let _ = self.inner.memory.record_ticket_status(
                &updated_ticket,
                &format!("Queue -> {}", target_column.label()),
            );
        }
        self.bump();
        Ok(true)
    }

    /// Transitions a ticket on behalf of an active run, guarding against stale/cancelled runs.
    pub fn complete_agent_run(
        &self,
        ticket_id: &str,
        run_id: &str,
        outcome: RunOutcome,
    ) -> Result<bool> {
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) else {
            return Ok(false);
        };
        if ticket.active_run_id.as_deref() != Some(run_id) {
            return Ok(false);
        }
        if let Some(run_start) = ticket.active_run_started_ms.take() {
            ticket.total_duration_ms = ticket
                .total_duration_ms
                .saturating_add(ts.saturating_sub(run_start));
        }
        let summary_title = outcome.summary_title.clone();
        ticket.column = outcome.target_column;
        ticket.active_run_id = None;
        ticket.active_stage = None;
        ticket.active_stage_detail = None;
        ticket.last_heartbeat_ms = None;
        ticket.updated_at_ms = ts;
        ticket.blocked_reason = outcome.blocked_reason;
        if matches!(outcome.target_column, Column::HumanReview | Column::Done) {
            ticket.completed_at_ms = Some(ts);
        }
        if outcome.increment_rejections {
            ticket.review_rejections += 1;
        }
        if outcome.reset_rejections {
            ticket.review_rejections = 0;
        }
        ticket.trace.push(TraceEntry {
            timestamp_ms: ts,
            iteration: ticket.current_iteration,
            kind: TraceKind::StatusChange,
            title: outcome.summary_title,
            detail: outcome.summary_detail,
        });
        let updated_ticket = ticket.clone();
        self.persist_state_locked(&guard)?;
        drop(guard);
        let _ = self
            .inner
            .memory
            .record_ticket_status(&updated_ticket, &summary_title);
        self.bump();
        Ok(true)
    }

    pub fn mark_stalled(&self, ticket_id: &str, timeout_secs: u64) -> Result<bool> {
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) else {
            return Ok(false);
        };
        if let Some(run_start) = ticket.active_run_started_ms.take() {
            ticket.total_duration_ms = ticket
                .total_duration_ms
                .saturating_add(ts.saturating_sub(run_start));
        }
        let reason = format!("Agent stalled (no update for >{timeout_secs}s)");
        ticket.column = Column::Blocked;
        ticket.active_run_id = None;
        ticket.active_stage = None;
        ticket.active_stage_detail = None;
        ticket.last_heartbeat_ms = None;
        ticket.updated_at_ms = ts;
        ticket.blocked_reason = Some(reason.clone());
        ticket.trace.push(TraceEntry {
            timestamp_ms: ts,
            iteration: ticket.current_iteration,
            kind: TraceKind::Error,
            title: "Moved to Blocked (stalled)".into(),
            detail: reason.clone(),
        });
        let stalled_ticket = ticket.clone();
        self.persist_state_locked(&guard)?;
        drop(guard);
        let _ = self
            .inner
            .memory
            .record_ticket_status(&stalled_ticket, "Moved to Blocked (stalled)");
        let _ = self.inner.memory.record_blocker(&stalled_ticket, &reason);
        self.bump();
        Ok(true)
    }

    pub fn is_run_active(&self, ticket_id: &str, run_id: &str) -> bool {
        self.inner
            .state
            .lock()
            .unwrap()
            .tickets
            .iter()
            .find(|t| t.id == ticket_id)
            .is_some_and(|t| t.active_run_id.as_deref() == Some(run_id))
    }

    pub fn touch_heartbeat(&self, ticket_id: &str, run_id: &str) -> Result<()> {
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        if let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) {
            if ticket.active_run_id.as_deref() == Some(run_id) {
                ticket.last_heartbeat_ms = Some(ts);
                ticket.updated_at_ms = ts;
            }
        }
        drop(guard);
        self.bump();
        Ok(())
    }

    pub fn set_active_stage(
        &self,
        ticket_id: &str,
        run_id: &str,
        stage: RunStage,
    ) -> Result<()> {
        self.set_active_stage_with_detail(ticket_id, run_id, stage, None)
    }

    pub fn set_active_stage_with_detail(
        &self,
        ticket_id: &str,
        run_id: &str,
        stage: RunStage,
        detail: Option<String>,
    ) -> Result<()> {
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        if let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) {
            if ticket.active_run_id.as_deref() == Some(run_id) {
                ticket.active_stage = Some(stage);
                ticket.active_stage_detail = detail;
                ticket.last_heartbeat_ms = Some(ts);
                ticket.updated_at_ms = ts;
            }
        }
        drop(guard);
        self.bump();
        Ok(())
    }

    pub fn set_iteration(&self, ticket_id: &str, run_id: &str, iteration: u32) -> Result<()> {
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        if let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) {
            if ticket.active_run_id.as_deref() == Some(run_id) {
                ticket.current_iteration = iteration;
                ticket.last_heartbeat_ms = Some(ts);
                ticket.updated_at_ms = ts;
                self.persist_state_locked(&guard)?;
            }
        }
        drop(guard);
        self.bump();
        Ok(())
    }

    pub fn set_latest_plan(&self, ticket_id: &str, run_id: &str, plan: String) -> Result<()> {
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        if let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) {
            if ticket.active_run_id.as_deref() == Some(run_id) {
                ticket.latest_plan = Some(plan);
                ticket.last_heartbeat_ms = Some(ts);
                ticket.updated_at_ms = ts;
                self.persist_state_locked(&guard)?;
            }
        }
        drop(guard);
        self.bump();
        Ok(())
    }

    pub fn set_latest_gap(&self, ticket_id: &str, run_id: &str, gap: String) -> Result<()> {
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        if let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) {
            if ticket.active_run_id.as_deref() == Some(run_id) {
                ticket.latest_gap_analysis = Some(gap);
                ticket.last_heartbeat_ms = Some(ts);
                ticket.updated_at_ms = ts;
                self.persist_state_locked(&guard)?;
            }
        }
        drop(guard);
        self.bump();
        Ok(())
    }

    pub fn set_completion_summary(
        &self,
        ticket_id: &str,
        run_id: &str,
        summary: String,
    ) -> Result<()> {
        let trimmed = summary.trim().to_string();
        if trimmed.is_empty() {
            return Ok(());
        }
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        if let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) {
            if ticket.active_run_id.as_deref() == Some(run_id) {
                ticket.completion_summary = Some(trimmed);
                ticket.last_heartbeat_ms = Some(ts);
                ticket.updated_at_ms = ts;
                self.persist_state_locked(&guard)?;
            }
        }
        drop(guard);
        self.bump();
        Ok(())
    }

    pub fn set_latest_review_result(
        &self,
        ticket_id: &str,
        run_id: &str,
        result: ReviewResult,
    ) -> Result<()> {
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        if let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) {
            if ticket.active_run_id.as_deref() == Some(run_id) {
                ticket.latest_review_result = Some(result);
                ticket.last_heartbeat_ms = Some(ts);
                ticket.updated_at_ms = ts;
                self.persist_state_locked(&guard)?;
            }
        }
        drop(guard);
        self.bump();
        Ok(())
    }

    pub fn set_latest_test_evaluation(
        &self,
        ticket_id: &str,
        run_id: &str,
        result: TestEvaluationResult,
    ) -> Result<()> {
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        if let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) {
            if ticket.active_run_id.as_deref() == Some(run_id) {
                ticket.latest_test_evaluation = Some(result);
                ticket.last_heartbeat_ms = Some(ts);
                ticket.updated_at_ms = ts;
                self.persist_state_locked(&guard)?;
            }
        }
        drop(guard);
        self.bump();
        Ok(())
    }

    /// Updates a coding ticket's workspace, detected language, clone state, and auto-attached
    /// language best-practice skills after automatic repository cloning or workspace inspection.
    pub fn update_coding_after_setup(
        &self,
        ticket_id: &str,
        run_id: &str,
        new_workspace: Option<PathBuf>,
        detected_language: Option<ProgrammingLanguage>,
        repo_cloned: Option<bool>,
        auto_skills: Vec<InstalledSkill>,
    ) -> Result<Option<Ticket>> {
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        let updated = if let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) {
            if ticket.active_run_id.as_deref() == Some(run_id) {
                if let Some(ws) = new_workspace {
                    ticket.workspace_dir = ws;
                }
                if let Some(coding) = ticket.coding.as_mut() {
                    if let Some(lang) = detected_language {
                        coding.detected_language = Some(lang);
                    }
                    if let Some(cloned) = repo_cloned {
                        coding.repo_cloned = cloned;
                    }
                }
                for skill in auto_skills {
                    if !ticket.skills.iter().any(|s| s.id == skill.id) {
                        ticket.skills.push(skill);
                    }
                }
                ticket.last_heartbeat_ms = Some(ts);
                ticket.updated_at_ms = ts;
                let snapshot = ticket.clone();
                self.persist_state_locked(&guard)?;
                Some(snapshot)
            } else {
                None
            }
        } else {
            None
        };
        drop(guard);
        if updated.is_some() {
            self.bump();
        }
        Ok(updated)
    }

    pub fn set_artifacts(
        &self,
        ticket_id: &str,
        run_id: &str,
        artifacts: Vec<ArtifactChange>,
    ) -> Result<()> {
        if artifacts.is_empty() {
            return Ok(());
        }
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        if let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) {
            if ticket.active_run_id.as_deref() == Some(run_id) {
                ticket.artifacts = artifacts;
                ticket.last_heartbeat_ms = Some(ts);
                ticket.updated_at_ms = ts;
                self.persist_state_locked(&guard)?;
            }
        }
        drop(guard);
        self.bump();
        Ok(())
    }

    pub fn record_llm_usage(
        &self,
        ticket_id: &str,
        model_id: &str,
        usage: &freehand_adapters::NormalizedUsage,
        cost_micros: Option<u64>,
    ) -> Result<()> {
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        if let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) {
            if !model_id.trim().is_empty() {
                ticket.last_model_id = Some(model_id.trim().to_string());
            }
            ticket.usage.input_tokens = ticket.usage.input_tokens.saturating_add(usage.input_tokens);
            ticket.usage.cached_tokens = ticket
                .usage
                .cached_tokens
                .saturating_add(usage.cached_tokens);
            ticket.usage.cache_write_tokens = ticket
                .usage
                .cache_write_tokens
                .saturating_add(usage.cache_write_tokens);
            ticket.usage.output_tokens = ticket
                .usage
                .output_tokens
                .saturating_add(usage.output_tokens);
            ticket.usage.reasoning_tokens = ticket
                .usage
                .reasoning_tokens
                .saturating_add(usage.reasoning_tokens);
            ticket.usage.llm_calls = ticket.usage.llm_calls.saturating_add(1);
            if let Some(micros) = cost_micros {
                ticket.usage.estimated_cost_micros = ticket
                    .usage
                    .estimated_cost_micros
                    .saturating_add(micros);
                ticket.usage.cost_known = true;
            }
            ticket.updated_at_ms = ts;
            self.persist_state_locked(&guard)?;
            drop(guard);
            self.bump();
        }
        Ok(())
    }

    /// Path to the per-ticket SQLite FTS5 SAG2 retrieval database.
    pub fn sag2_db_path(&self, ticket_id: &str) -> PathBuf {
        self.inner.kanban_dir.join("sag2").join(format!("{ticket_id}.db"))
    }

    pub fn set_research_metrics(
        &self,
        ticket_id: &str,
        run_id: &str,
        metrics: ResearchRunMetrics,
    ) -> Result<()> {
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        if let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) {
            if ticket.active_run_id.as_deref() != Some(run_id) {
                return Ok(());
            }
            ticket.latest_research_metrics = Some(metrics);
            ticket.last_heartbeat_ms = Some(ts);
            ticket.updated_at_ms = ts;
            self.persist_state_locked(&guard)?;
            drop(guard);
            self.bump();
        }
        Ok(())
    }

    pub fn set_research_quality(
        &self,
        ticket_id: &str,
        run_id: &str,
        quality: ResearchQualityScores,
    ) -> Result<()> {
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        if let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) {
            if ticket.active_run_id.as_deref() != Some(run_id) {
                return Ok(());
            }
            ticket.latest_research_quality = Some(quality);
            ticket.last_heartbeat_ms = Some(ts);
            ticket.updated_at_ms = ts;
            self.persist_state_locked(&guard)?;
            drop(guard);
            self.bump();
        }
        Ok(())
    }

    pub fn set_data_transform_metrics(
        &self,
        ticket_id: &str,
        run_id: &str,
        metrics: DataTransformRunMetrics,
    ) -> Result<()> {
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        if let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) {
            if ticket.active_run_id.as_deref() != Some(run_id) {
                return Ok(());
            }
            ticket.latest_data_transform_metrics = Some(metrics);
            ticket.last_heartbeat_ms = Some(ts);
            ticket.updated_at_ms = ts;
            self.persist_state_locked(&guard)?;
            drop(guard);
            self.bump();
        }
        Ok(())
    }

    pub fn set_data_transform_cached_schemas(
        &self,
        ticket_id: &str,
        run_id: &str,
        schemas: Vec<DatasetSchemaPreview>,
    ) -> Result<()> {
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        if let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) {
            if ticket.active_run_id.as_deref() != Some(run_id) {
                return Ok(());
            }
            if let Some(dt) = ticket.data_transform.as_mut() {
                dt.cached_schemas = schemas;
            }
            ticket.last_heartbeat_ms = Some(ts);
            ticket.updated_at_ms = ts;
            self.persist_state_locked(&guard)?;
            drop(guard);
            self.bump();
        }
        Ok(())
    }

    /// Updates DataTransform metrics and appends a trace entry outside of an active agent run
    /// (used for post-completion direct `dbt build` reruns and `Approve & Build (prod) -> Done`).
    pub fn update_data_transform_metrics_manual(
        &self,
        ticket_id: &str,
        metrics: DataTransformRunMetrics,
        trace_title: String,
        trace_detail: String,
        promote_to_done: bool,
    ) -> Result<()> {
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        if let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) {
            let iter = ticket.current_iteration;
            let passed = metrics.all_checks_passed();
            ticket.latest_data_transform_metrics = Some(metrics);
            ticket.trace.push(TraceEntry {
                timestamp_ms: ts,
                iteration: iter,
                kind: if passed {
                    TraceKind::DataTransform
                } else {
                    TraceKind::Error
                },
                title: trace_title,
                detail: trace_detail,
            });
            if passed {
                ticket.blocked_reason = None;
                ticket.latest_gap_analysis = None;
                if promote_to_done && ticket.column != Column::Done {
                    ticket.column = Column::Done;
                    ticket.completed_at_ms = Some(ts);
                    ticket.trace.push(TraceEntry {
                        timestamp_ms: ts,
                        iteration: iter,
                        kind: TraceKind::StatusChange,
                        title: "Promoted to Done after dbt prod build".into(),
                        detail: "Approved and verified dbt build --target prod passed.".into(),
                    });
                } else if matches!(ticket.column, Column::Blocked | Column::ToDo) {
                    ticket.column = Column::HumanReview;
                    ticket.trace.push(TraceEntry {
                        timestamp_ms: ts,
                        iteration: iter,
                        kind: TraceKind::StatusChange,
                        title: "Manual dbt rerun passed -> Human Review".into(),
                        detail: "Cleared blocked state after direct dbt parse/compile/build passed."
                            .into(),
                    });
                }
            }
            ticket.updated_at_ms = ts;
            self.persist_state_locked(&guard)?;
            drop(guard);
            self.bump();
        }
        Ok(())
    }

    pub fn record_human_edited_dbt_file(&self, ticket_id: &str, rel_path: &str) -> Result<()> {
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        if let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) {
            if let Some(dt) = ticket.data_transform.as_mut() {
                if !dt.human_edited_files.iter().any(|p| p == rel_path) {
                    dt.human_edited_files.push(rel_path.to_string());
                    ticket.updated_at_ms = ts;
                    self.persist_state_locked(&guard)?;
                    drop(guard);
                    self.bump();
                }
            }
        }
        Ok(())
    }

    pub fn toggle_human_edited_file_lock(&self, ticket_id: &str, rel_path: &str) -> Result<bool> {
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        let mut now_locked = false;
        if let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) {
            if let Some(dt) = ticket.data_transform.as_mut() {
                if let Some(pos) = dt.human_edited_files.iter().position(|p| p == rel_path) {
                    dt.human_edited_files.remove(pos);
                    now_locked = false;
                } else {
                    dt.human_edited_files.push(rel_path.to_string());
                    now_locked = true;
                }
                ticket.updated_at_ms = ts;
                self.persist_state_locked(&guard)?;
                drop(guard);
                self.bump();
            }
        }
        Ok(now_locked)
    }

    pub fn set_data_transform_agent_snapshots(
        &self,
        ticket_id: &str,
        run_id: &str,
        snapshots: std::collections::BTreeMap<String, String>,
    ) -> Result<()> {
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        if let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) {
            if ticket.active_run_id.as_deref() != Some(run_id) {
                return Ok(());
            }
            if let Some(dt) = ticket.data_transform.as_mut() {
                dt.agent_file_snapshots = snapshots;
                ticket.last_heartbeat_ms = Some(ts);
                ticket.updated_at_ms = ts;
                self.persist_state_locked(&guard)?;
                drop(guard);
                self.bump();
            }
        }
        Ok(())
    }

    pub fn save_gemini_api_key(&self, api_key: &str) -> Result<()> {
        let trimmed = api_key.trim();
        let auth = freehand_core::auth::AuthStore::open(&self.inner.home);
        let mut data = auth.load().unwrap_or_default();
        if trimmed.is_empty() {
            data.api_keys.remove("gemini");
        } else {
            data.api_keys.insert("gemini".into(), trimmed.to_string());
        }
        auth.save(&data)
            .map_err(|e| GuiError::Io(format!("failed to save Gemini API key: {e}")))?;
        self.bump();
        Ok(())
    }

    pub fn has_saved_gemini_api_key(&self) -> bool {
        freehand_core::auth::AuthStore::open(&self.inner.home)
            .load()
            .ok()
            .and_then(|d| d.api_keys.get("gemini").cloned())
            .is_some_and(|k| !k.trim().is_empty())
    }

    pub fn resolve_gemini_api_key(&self) -> Option<String> {
        let cfg = self.config();
        if let Some(saved) = freehand_core::auth::AuthStore::open(&self.inner.home)
            .load()
            .ok()
            .and_then(|d| d.api_keys.get("gemini").cloned())
            .filter(|k| !k.trim().is_empty())
        {
            return Some(saved);
        }
        let env_name = cfg
            .gemini_api_key_env
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("GEMINI_API_KEY");
        std::env::var(env_name)
            .ok()
            .filter(|k| !k.trim().is_empty())
    }

    pub fn append_trace(
        &self,
        ticket_id: &str,
        run_id: Option<&str>,
        iteration: u32,
        kind: TraceKind,
        title: impl Into<String>,
        detail: impl Into<String>,
    ) -> Result<()> {
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        if let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) {
            if let Some(rid) = run_id {
                if ticket.active_run_id.as_deref() != Some(rid) {
                    return Ok(());
                }
                ticket.last_heartbeat_ms = Some(ts);
            }
            ticket.updated_at_ms = ts;
            ticket.trace.push(TraceEntry {
                timestamp_ms: ts,
                iteration,
                kind,
                title: title.into(),
                detail: detail.into(),
            });
            self.persist_state_locked(&guard)?;
            drop(guard);
            self.bump();
        }
        Ok(())
    }

    pub fn add_comment(
        &self,
        ticket_id: &str,
        author: impl Into<String>,
        body: impl Into<String>,
    ) -> Result<Option<ReviewComment>> {
        let body = body.into().trim().to_string();
        if body.is_empty() {
            return Err(GuiError::Invalid("Comment cannot be empty".into()));
        }
        let author = author.into();
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) else {
            return Ok(None);
        };
        let comment = ReviewComment {
            id: uuid::Uuid::new_v4().simple().to_string()[..8].to_string(),
            author: author.clone(),
            timestamp_ms: ts,
            body: body.clone(),
        };
        ticket.comments.push(comment.clone());
        ticket.updated_at_ms = ts;
        ticket.trace.push(TraceEntry {
            timestamp_ms: ts,
            iteration: ticket.current_iteration,
            kind: if author == "human" {
                TraceKind::System
            } else {
                TraceKind::GapAnalysis
            },
            title: format!("Comment from {author}"),
            detail: body.clone(),
        });
        let ticket_snapshot = ticket.clone();
        self.persist_state_locked(&guard)?;
        drop(guard);
        let _ = self.inner.memory.record_episode(
            &ticket_snapshot.id,
            &format!("comment:{author}"),
            if author == "human" {
                "human_comment"
            } else {
                "review_comment"
            },
            &format!("Comment from {author}"),
            &body,
        );
        if author != "human" {
            let tg = ticket_group(&ticket_snapshot.id);
            let _ = self.inner.memory.record_lesson(
                &tg,
                Some(&ticket_snapshot.workspace_dir),
                &ticket_snapshot.id,
                &body,
                "review_gap_candidate",
                &[],
            );
        }
        self.bump();
        Ok(Some(comment))
    }

    pub fn append_chat_message(
        &self,
        ticket_id: &str,
        role: ChatRole,
        content: impl Into<String>,
        tool_summary: Vec<String>,
    ) -> Result<Option<ChatMessage>> {
        let content = content.into().trim().to_string();
        if content.is_empty() {
            return Err(GuiError::Invalid("Chat message cannot be empty".into()));
        }
        let ts = now_ms();
        let mut guard = self.inner.state.lock().unwrap();
        let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) else {
            return Ok(None);
        };
        let msg = ChatMessage {
            id: uuid::Uuid::new_v4().simple().to_string()[..8].to_string(),
            role,
            timestamp_ms: ts,
            content,
            tool_summary,
        };
        ticket.chat_history.push(msg.clone());
        ticket.updated_at_ms = ts;
        self.persist_state_locked(&guard)?;
        drop(guard);
        self.bump();
        Ok(Some(msg))
    }

    pub fn set_chat_busy(&self, ticket_id: &str, busy: bool) {
        let mut guard = self.inner.chat_busy.lock().unwrap();
        let changed = if busy {
            guard.insert(ticket_id.to_string())
        } else {
            guard.remove(ticket_id)
        };
        drop(guard);
        if changed {
            self.bump();
        }
    }

    pub fn is_chat_busy(&self, ticket_id: &str) -> bool {
        self.inner.chat_busy.lock().unwrap().contains(ticket_id)
    }

    /// Test helper: force a ticket's heartbeat timestamp backwards in time.
    pub fn force_heartbeat_ms(&self, ticket_id: &str, heartbeat_ms: u64) {
        let mut guard = self.inner.state.lock().unwrap();
        if let Some(ticket) = guard.tickets.iter_mut().find(|t| t.id == ticket_id) {
            ticket.last_heartbeat_ms = Some(heartbeat_ms);
        }
        drop(guard);
        self.bump();
    }
}

fn seed_config_from_user_home(home: &Path) -> KanbanConfig {
    let mut cfg = KanbanConfig::default();
    let user_cfg_path = home.join("config.json");
    if let Ok(raw) = std::fs::read_to_string(&user_cfg_path) {
        if let Ok(uc) = freehand_core::config::parse_user_config(&raw) {
            if let Some(p) = uc.provider {
                cfg.provider = p;
            }
            if let Some(u) = uc.api_base {
                cfg.endpoint_url = u;
            }
            if let Some(m) = uc.model {
                cfg.model_id = m;
            }
            if uc.api_key_env.is_some() {
                cfg.api_key_env = uc.api_key_env;
            }
        }
    }
    cfg
}

fn backup_corrupt_file(path: &Path) -> Result<PathBuf> {
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".to_string());
    let backup = path.with_file_name(format!("{file_name}.corrupt.{}.bak", now_ms()));
    std::fs::copy(path, &backup).map_err(|e| GuiError::Io(e.to_string()))?;
    Ok(backup)
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension(format!("tmp.{}", uuid::Uuid::new_v4().simple()));
    let mut f = std::fs::File::create(&tmp).map_err(|e| GuiError::Io(e.to_string()))?;
    f.write_all(bytes)
        .map_err(|e| GuiError::Io(e.to_string()))?;
    f.sync_all().map_err(|e| GuiError::Io(e.to_string()))?;
    drop(f);
    std::fs::rename(&tmp, path).map_err(|e| GuiError::Io(e.to_string()))?;
    Ok(())
}
