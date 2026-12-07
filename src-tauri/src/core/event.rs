use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    ClaudeCode,
    Codex,
    Antigravity,
    Zcode,
    Opencode,
}

impl AgentKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            AgentKind::ClaudeCode => "claude_code",
            AgentKind::Codex => "codex",
            AgentKind::Antigravity => "antigravity",
            AgentKind::Zcode => "zcode",
            AgentKind::Opencode => "opencode",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "claude" | "claude_code" | "claude-code" => Some(AgentKind::ClaudeCode),
            "codex" | "openai_codex" | "openai-codex" => Some(AgentKind::Codex),
            "antigravity" | "agy" => Some(AgentKind::Antigravity),
            "zcode" | "z-code" | "z_code" => Some(AgentKind::Zcode),
            "opencode" | "open-code" | "open_code" => Some(AgentKind::Opencode),
            _ => None,
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            AgentKind::ClaudeCode => "Claude Code",
            AgentKind::Codex => "Codex CLI",
            AgentKind::Antigravity => "Antigravity",
            AgentKind::Zcode => "ZCode",
            AgentKind::Opencode => "OpenCode",
        }
    }

    pub fn all() -> &'static [AgentKind] {
        &[
            AgentKind::ClaudeCode,
            AgentKind::Codex,
            AgentKind::Antigravity,
            AgentKind::Zcode,
            AgentKind::Opencode,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    Thinking,
    Responding,
    ToolRunning,
    WaitingApproval,
    Idle,
    Completed,
    Error,
}

impl SessionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            SessionStatus::Thinking => "thinking",
            SessionStatus::Responding => "responding",
            SessionStatus::ToolRunning => "tool_running",
            SessionStatus::WaitingApproval => "waiting_approval",
            SessionStatus::Idle => "idle",
            SessionStatus::Completed => "completed",
            SessionStatus::Error => "error",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "thinking" => SessionStatus::Thinking,
            "responding" => SessionStatus::Responding,
            "tool_running" => SessionStatus::ToolRunning,
            "waiting_approval" => SessionStatus::WaitingApproval,
            "idle" => SessionStatus::Idle,
            "completed" => SessionStatus::Completed,
            "error" => SessionStatus::Error,
            _ => SessionStatus::Idle,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    SessionStart,
    UserPrompt,
    Thinking,
    Text,
    ToolStart,
    ToolEnd,
    ApprovalNeeded,
    Usage,
    SessionEnd,
    Error,
}

impl EventKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            EventKind::SessionStart => "session_start",
            EventKind::UserPrompt => "user_prompt",
            EventKind::Thinking => "thinking",
            EventKind::Text => "text",
            EventKind::ToolStart => "tool_start",
            EventKind::ToolEnd => "tool_end",
            EventKind::ApprovalNeeded => "approval_needed",
            EventKind::Usage => "usage",
            EventKind::SessionEnd => "session_end",
            EventKind::Error => "error",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "session_start" => EventKind::SessionStart,
            "user_prompt" => EventKind::UserPrompt,
            "thinking" => EventKind::Thinking,
            "text" => EventKind::Text,
            "tool_start" => EventKind::ToolStart,
            "tool_end" => EventKind::ToolEnd,
            "approval_needed" => EventKind::ApprovalNeeded,
            "usage" => EventKind::Usage,
            "session_end" => EventKind::SessionEnd,
            "error" => EventKind::Error,
            _ => EventKind::Text,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentEvent {
    pub id: String,
    pub agent: AgentKind,
    pub session_id: String,
    pub project_dir: Option<String>,
    pub kind: EventKind,
    pub content: Option<String>,
    pub tool_name: Option<String>,
    pub tool_call_id: Option<String>,
    pub is_delta: bool,
    /// Groups deltas that belong to the same upstream message (Antigravity's
    /// `messageId`, …) so consumers can keep interleaved streams apart. Also the
    /// seam a future token-level producer would fill in.
    pub delta_key: Option<String>,
    pub is_error: bool,
    pub model: Option<String>,
    pub input_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    pub cache_read_tokens: Option<i64>,
    pub cache_write_tokens: Option<i64>,
    pub source: String,
    pub timestamp: i64,
}

impl AgentEvent {
    pub fn new(agent: AgentKind, session_id: String, kind: EventKind, source: &str) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            agent,
            session_id,
            project_dir: None,
            kind,
            content: None,
            tool_name: None,
            tool_call_id: None,
            is_delta: false,
            delta_key: None,
            is_error: false,
            model: None,
            input_tokens: None,
            output_tokens: None,
            cache_read_tokens: None,
            cache_write_tokens: None,
            source: source.to_string(),
            timestamp: chrono::Utc::now().timestamp_millis(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    pub id: String,
    pub agent: AgentKind,
    pub project_dir: Option<String>,
    pub project_name: String,
    pub title: String,
    pub status: SessionStatus,
    pub model: Option<String>,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_write_tokens: i64,
    pub tool_call_count: i64,
    pub started_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionDetail {
    pub summary: SessionSummary,
    pub events: Vec<AgentEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HudCardSnapshot {
    pub session_id: String,
    pub agent: AgentKind,
    pub project_name: String,
    pub title: String,
    pub status: SessionStatus,
    pub model: Option<String>,
    pub current_tool: Option<String>,
    pub current_tool_input: Option<String>,
    pub approval_message: Option<String>,
    pub thinking_text: String,
    pub response_text: String,
    pub last_tool_result: Option<String>,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub started_at: i64,
    pub updated_at: i64,
    pub completed_at: Option<i64>,
    pub is_native_stream: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub theme: String,
    pub ingest_port: u16,
    pub hud_enabled: bool,
    pub hud_auto_hide_seconds: u64,
    pub hud_opacity: f64,
    pub hud_typewriter_speed: u32,
    pub notify_on_approval: bool,
    pub notify_on_complete: bool,
    pub log_retention_days: i64,
    pub auto_start: bool,
    pub minimize_to_tray: bool,
    pub opencode_server_url: String,
    /// Subscribe to Antigravity's local language-server state stream (the
    /// "live bus" route) for true typewriter output.
    pub antigravity_live_stream: bool,
    /// Manual override for the language server, e.g. `http://127.0.0.1:64503`.
    /// Empty means auto-discover from `~/.gemini/antigravity/daemon/hub_*.json`.
    pub antigravity_ls_address: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: "dark".to_string(),
            ingest_port: 5055,
            hud_enabled: true,
            hud_auto_hide_seconds: 8,
            hud_opacity: 0.92,
            hud_typewriter_speed: 35,
            notify_on_approval: true,
            notify_on_complete: false,
            log_retention_days: 14,
            auto_start: false,
            minimize_to_tray: true,
            opencode_server_url: "http://127.0.0.1:4096".to_string(),
            antigravity_live_stream: true,
            antigravity_ls_address: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdapterStatus {
    pub agent: AgentKind,
    pub name: String,
    pub description: String,
    pub detected: bool,
    pub hook_installed: bool,
    pub watcher_active: bool,
    pub stream_mode: String,
    pub config_path: String,
    pub watch_paths: Vec<String>,
    pub capabilities: Vec<String>,
    /// Antigravity only: whether the language-server live stream is connected.
    pub live_stream_active: bool,
    pub live_stream_endpoint: Option<String>,
    pub live_stream_conversations: usize,
    pub live_stream_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentBreakdown {
    pub agent: AgentKind,
    pub sessions: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub tool_calls: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyMetric {
    pub date: String,
    pub sessions: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub tool_calls: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardStats {
    pub total_sessions: i64,
    pub active_sessions: i64,
    pub total_input_tokens: i64,
    pub total_output_tokens: i64,
    pub total_cache_read_tokens: i64,
    pub total_tool_calls: i64,
    pub db_size_bytes: u64,
    pub by_agent: Vec<AgentBreakdown>,
    pub daily: Vec<DailyMetric>,
}
