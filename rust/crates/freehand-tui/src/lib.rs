pub const SCROLLBACK_LINES: usize = 5_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlashCommand {
    Diff,
    Undo,
    Copy,
    Fork,
    Context,
    Thinking,
    Export,
    New,
    Resume,
    Rename,
    Status,
    Quit,
    Model,
    Effort,
    Usage,
    Login,
    Logout,
    Mcp,
    Skills,
    Theme,
    Vim,
    Mouse,
    Help,
}

pub fn parse_slash_command(_input: &str) -> Option<SlashCommand> {
    todo!("REQ-05-003")
}

#[derive(Debug, Default)]
pub struct ScreenLog;

impl ScreenLog {
    pub fn new() -> Self {
        todo!("REQ-05-003")
    }
    pub fn push(&mut self, _line: String) {
        todo!("REQ-05-003")
    }
    pub fn len(&self) -> usize {
        todo!("REQ-05-003")
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
