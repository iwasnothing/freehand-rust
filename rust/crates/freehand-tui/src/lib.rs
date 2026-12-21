use std::collections::VecDeque;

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

pub fn parse_slash_command(input: &str) -> Option<SlashCommand> {
    let head = input.split_whitespace().next()?;
    match head {
        "/diff" => Some(SlashCommand::Diff),
        "/undo" => Some(SlashCommand::Undo),
        "/copy" => Some(SlashCommand::Copy),
        "/fork" | "/branch" => Some(SlashCommand::Fork),
        "/context" => Some(SlashCommand::Context),
        "/thinking" => Some(SlashCommand::Thinking),
        "/export" => Some(SlashCommand::Export),
        "/new" | "/clear" => Some(SlashCommand::New),
        "/resume" => Some(SlashCommand::Resume),
        "/rename" => Some(SlashCommand::Rename),
        "/status" => Some(SlashCommand::Status),
        "/quit" | "/exit" => Some(SlashCommand::Quit),
        "/model" => Some(SlashCommand::Model),
        "/effort" => Some(SlashCommand::Effort),
        "/usage" => Some(SlashCommand::Usage),
        "/login" => Some(SlashCommand::Login),
        "/logout" => Some(SlashCommand::Logout),
        "/mcp" => Some(SlashCommand::Mcp),
        "/skills" => Some(SlashCommand::Skills),
        "/theme" => Some(SlashCommand::Theme),
        "/vim" => Some(SlashCommand::Vim),
        "/mouse" => Some(SlashCommand::Mouse),
        "/help" => Some(SlashCommand::Help),
        _ => None,
    }
}

#[derive(Debug, Default)]
pub struct ScreenLog {
    lines: VecDeque<String>,
}

impl ScreenLog {
    pub fn new() -> Self {
        Self {
            lines: VecDeque::with_capacity(SCROLLBACK_LINES),
        }
    }

    pub fn push(&mut self, line: String) {
        if self.lines.len() >= SCROLLBACK_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}
