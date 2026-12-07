use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Manager, State};
use tauri_plugin_autostart::ManagerExt;
use uuid::Uuid;

use crate::adapters;
use crate::core::event::{
    AdapterStatus, AgentEvent, AgentKind, AppSettings, DashboardStats, EventKind, HudCardSnapshot,
    SessionDetail, SessionSummary,
};
use crate::core::session::TelemetryHub;
use crate::ingest::antigravity_live::AntigravityLiveStatus;
use crate::ingest::watcher::TranscriptWatcher;
use crate::storage::Storage;

pub struct AppState {
    pub storage: Arc<Storage>,
    pub hub: Arc<TelemetryHub>,
    pub watcher: Mutex<Option<TranscriptWatcher>>,
    /// Live snapshot of the Antigravity language-server stream supervisor.
    pub agy_live: Arc<Mutex<AntigravityLiveStatus>>,
}

/// Snapshot the adapter list plus the Antigravity live-stream status.
fn adapter_statuses(state: &AppState, watcher: Option<&TranscriptWatcher>) -> Vec<AdapterStatus> {
    let live = state.agy_live.lock().ok().map(|guard| guard.clone());
    adapters::list_adapter_statuses(watcher, live.as_ref())
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> AppSettings {
    state.storage.get_settings()
}

#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    let saved = state.storage.save_settings(&settings)?;

    // Apply autostart setting immediately
    let autostart = app.autolaunch();
    if saved.auto_start {
        let _ = autostart.enable();
    } else {
        let _ = autostart.disable();
    }

    // Apply retention cleanup
    let _ = state.storage.prune_old_sessions(saved.log_retention_days);
    state.hub.sync_hud_window();

    Ok(saved)
}

#[tauri::command]
pub fn list_adapters(state: State<'_, AppState>) -> Vec<AdapterStatus> {
    let guard = state.watcher.lock().unwrap();
    adapter_statuses(&state, guard.as_ref())
}

#[tauri::command]
pub fn install_adapter_hook(
    state: State<'_, AppState>,
    agent: AgentKind,
) -> Result<AdapterStatus, String> {
    let settings = state.storage.get_settings();
    let shim = adapters::resolve_shim_path();
    let adapter = adapters::get_adapter(agent);
    adapter.install_hook(settings.ingest_port, &shim)?;

    // Restart watcher to pick up any newly created config/session directories
    let mut guard = state.watcher.lock().unwrap();
    *guard = Some(TranscriptWatcher::start(Arc::clone(&state.hub)));
    let list = adapter_statuses(&state, guard.as_ref());
    list.into_iter()
        .find(|s| s.agent == agent)
        .ok_or_else(|| "Adapter not found".to_string())
}

#[tauri::command]
pub fn uninstall_adapter_hook(
    state: State<'_, AppState>,
    agent: AgentKind,
) -> Result<AdapterStatus, String> {
    let adapter = adapters::get_adapter(agent);
    adapter.uninstall_hook()?;
    let guard = state.watcher.lock().unwrap();
    let list = adapter_statuses(&state, guard.as_ref());
    list.into_iter()
        .find(|s| s.agent == agent)
        .ok_or_else(|| "Adapter not found".to_string())
}

#[tauri::command]
pub fn list_sessions(
    state: State<'_, AppState>,
    agent: Option<AgentKind>,
    search: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<Vec<SessionSummary>, String> {
    state
        .storage
        .list_sessions(agent, search, limit.unwrap_or(100), offset.unwrap_or(0))
}

#[tauri::command]
pub fn get_session_detail(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Option<SessionDetail>, String> {
    state.storage.get_session_detail(&session_id)
}

#[tauri::command]
pub fn delete_session(state: State<'_, AppState>, session_id: String) -> Result<(), String> {
    state.hub.dismiss_card(&session_id);
    state.storage.delete_session(&session_id)
}

#[tauri::command]
pub fn clear_all_sessions(state: State<'_, AppState>) -> Result<(), String> {
    state.storage.clear_all_sessions()
}

#[tauri::command]
pub fn get_dashboard_stats(state: State<'_, AppState>) -> Result<DashboardStats, String> {
    let active = state.hub.active_count();
    state.storage.get_dashboard_stats(active)
}

#[tauri::command]
pub fn get_active_hud_cards(state: State<'_, AppState>) -> Vec<HudCardSnapshot> {
    state.hub.get_active_cards()
}

#[tauri::command]
pub fn dismiss_hud_card(state: State<'_, AppState>, session_id: String) {
    state.hub.dismiss_card(&session_id);
}

#[tauri::command]
pub fn set_hud_pinned(state: State<'_, AppState>, pinned: bool) {
    state.hub.set_hud_pinned(pinned);
}

#[tauri::command]
pub fn toggle_hud_window(app: AppHandle, state: State<'_, AppState>) -> bool {
    if let Some(win) = app.get_webview_window("hud") {
        let visible = win.is_visible().unwrap_or(false);
        if visible {
            state.hub.set_hud_pinned(false);
            let _ = win.hide();
            return false;
        } else {
            state.hub.set_hud_pinned(true);
            let _ = win.show();
            return true;
        }
    }
    false
}

/// Simulates a realistic multi-step agent workflow to test the HUD & timeline immediately.
#[tauri::command]
pub fn simulate_demo_session(state: State<'_, AppState>, agent: Option<AgentKind>) -> String {
    let kind = agent.unwrap_or(AgentKind::ClaudeCode);
    let session_id = format!("demo:{}", &Uuid::new_v4().to_string()[..8]);
    let hub = Arc::clone(&state.hub);
    let sid = session_id.clone();

    tauri::async_runtime::spawn(async move {
        let project = Some("/Users/dev/cc-look".to_string());
        let model = match kind {
            AgentKind::ClaudeCode => "claude-sonnet-4-6",
            AgentKind::Codex => "gpt-5.3-codex",
            AgentKind::Antigravity => "gemini-3.5-pro",
            AgentKind::Zcode => "glm-5.4",
            AgentKind::Opencode => "claude-opus-4-6",
        };

        let mut start = AgentEvent::new(kind, sid.clone(), EventKind::UserPrompt, "demo");
        start.project_dir = project.clone();
        start.model = Some(model.to_string());
        start.content = Some("重构本地采集引擎，移除 MITM 代理并接入官方 Hooks".to_string());
        hub.ingest(start);

        tokio::time::sleep(std::time::Duration::from_millis(650)).await;

        let mut think = AgentEvent::new(kind, sid.clone(), EventKind::Thinking, "demo");
        think.project_dir = project.clone();
        think.model = Some(model.to_string());
        think.content = Some(
            "检查当前项目结构：旧版代理引擎与 sql.js 存在全量落盘阻塞。改用 Rust 旁路接收器 + SQLite WAL + 增量 JSONL 监听器，先定位现有模块并验证编译依赖。"
                .to_string(),
        );
        hub.ingest(think);

        tokio::time::sleep(std::time::Duration::from_millis(1400)).await;

        let mut tool = AgentEvent::new(kind, sid.clone(), EventKind::ToolStart, "demo");
        tool.project_dir = project.clone();
        tool.tool_name = Some("Bash".to_string());
        tool.tool_call_id = Some("call_demo_1".to_string());
        tool.content = Some("{\"command\": \"cargo test --workspace && pnpm typecheck\"}".to_string());
        hub.ingest(tool);

        tokio::time::sleep(std::time::Duration::from_millis(1200)).await;

        let mut approval = AgentEvent::new(kind, sid.clone(), EventKind::ApprovalNeeded, "demo");
        approval.project_dir = project.clone();
        approval.tool_name = Some("Bash".to_string());
        approval.content = Some("允许执行 `cargo test --workspace` 吗？".to_string());
        hub.ingest(approval);

        tokio::time::sleep(std::time::Duration::from_millis(1800)).await;

        let mut tool_end = AgentEvent::new(kind, sid.clone(), EventKind::ToolEnd, "demo");
        tool_end.project_dir = project.clone();
        tool_end.tool_name = Some("Bash".to_string());
        tool_end.tool_call_id = Some("call_demo_1".to_string());
        tool_end.content = Some("test result: ok. 18 passed; 0 failed; finished in 0.42s".to_string());
        hub.ingest(tool_end);

        tokio::time::sleep(std::time::Duration::from_millis(700)).await;

        let mut text = AgentEvent::new(kind, sid.clone(), EventKind::Text, "demo");
        text.project_dir = project.clone();
        text.model = Some(model.to_string());
        text.content = Some(
            "已完成无代理采集层重构：Hooks 毫秒级上报生命周期事件，File Watcher 按字节偏移增量同步会话文本，桌面 HUD 浮窗已接入平滑打字机渲染。"
                .to_string(),
        );
        hub.ingest(text);

        let mut usage = AgentEvent::new(kind, sid.clone(), EventKind::Usage, "demo");
        usage.project_dir = project.clone();
        usage.model = Some(model.to_string());
        usage.input_tokens = Some(14820);
        usage.output_tokens = Some(892);
        usage.cache_read_tokens = Some(11200);
        hub.ingest(usage);

        tokio::time::sleep(std::time::Duration::from_millis(900)).await;

        let mut done = AgentEvent::new(kind, sid, EventKind::SessionEnd, "demo");
        done.project_dir = project;
        hub.ingest(done);
    });

    session_id
}
