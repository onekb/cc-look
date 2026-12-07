pub mod antigravity;
pub mod claude;
pub mod codex;
pub mod opencode;
pub mod zcode;

#[cfg(test)]
mod tests;

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::core::event::{AdapterStatus, AgentEvent, AgentKind};
use crate::ingest::antigravity_live::AntigravityLiveStatus;
use crate::ingest::watcher::TranscriptWatcher;

pub trait AgentAdapter: Send + Sync {
    fn kind(&self) -> AgentKind;
    fn description(&self) -> &'static str;
    fn stream_mode(&self) -> &'static str;
    fn capabilities(&self) -> Vec<&'static str>;
    fn config_path(&self) -> PathBuf;
    fn watch_dirs(&self) -> Vec<PathBuf>;
    fn detect(&self) -> bool;
    fn is_hook_installed(&self) -> bool;
    fn install_hook(&self, port: u16, shim_path: &Path) -> Result<(), String>;
    fn uninstall_hook(&self) -> Result<(), String>;
    fn parse_hook(&self, event_name: &str, payload: &Value) -> Vec<AgentEvent>;
    fn parse_transcript_line(&self, file_path: &Path, line: &str) -> Vec<AgentEvent>;
}

pub fn all_adapters() -> Vec<Box<dyn AgentAdapter>> {
    vec![
        Box::new(claude::ClaudeCodeAdapter),
        Box::new(codex::CodexAdapter),
        Box::new(antigravity::AntigravityAdapter),
        Box::new(zcode::ZCodeAdapter),
        Box::new(opencode::OpenCodeAdapter),
    ]
}

pub fn get_adapter(kind: AgentKind) -> Box<dyn AgentAdapter> {
    match kind {
        AgentKind::ClaudeCode => Box::new(claude::ClaudeCodeAdapter),
        AgentKind::Codex => Box::new(codex::CodexAdapter),
        AgentKind::Antigravity => Box::new(antigravity::AntigravityAdapter),
        AgentKind::Zcode => Box::new(zcode::ZCodeAdapter),
        AgentKind::Opencode => Box::new(opencode::OpenCodeAdapter),
    }
}

pub fn list_adapter_statuses(
    watcher: Option<&TranscriptWatcher>,
    live: Option<&AntigravityLiveStatus>,
) -> Vec<AdapterStatus> {
    all_adapters()
        .into_iter()
        .map(|a| {
            let kind = a.kind();
            let (live_active, live_endpoint, live_conversations, live_error) =
                if kind == AgentKind::Antigravity {
                    let endpoint = live
                        .map(|s| {
                            s.hubs
                                .iter()
                                .find(|h| h.alive)
                                .map(|h| format!("http://127.0.0.1:{}", h.port))
                        })
                        .flatten();
                    (
                        live.map(|s| !s.hubs.is_empty()).unwrap_or(false),
                        endpoint,
                        live.map(|s| s.subscribed).unwrap_or(0),
                        live.and_then(|s| s.last_error.clone()),
                    )
                } else {
                    (false, None, 0, None)
                };
            AdapterStatus {
                agent: kind,
                name: kind.display_name().to_string(),
                description: a.description().to_string(),
                detected: a.detect(),
                hook_installed: a.is_hook_installed(),
                watcher_active: watcher.map(|w| w.is_watching(kind)).unwrap_or(false),
                stream_mode: a.stream_mode().to_string(),
                config_path: a.config_path().to_string_lossy().to_string(),
                watch_paths: a
                    .watch_dirs()
                    .into_iter()
                    .map(|p| p.to_string_lossy().to_string())
                    .collect(),
                capabilities: a
                    .capabilities()
                    .into_iter()
                    .map(|s| s.to_string())
                    .collect(),
                live_stream_active: live_active,
                live_stream_endpoint: live_endpoint,
                live_stream_conversations: live_conversations,
                live_stream_error: live_error,
            }
        })
        .collect()
}

pub fn parse_hook_payload(agent: AgentKind, event_name: &str, payload: &Value) -> Vec<AgentEvent> {
    get_adapter(agent).parse_hook(event_name, payload)
}

pub fn parse_transcript_line(agent: AgentKind, file_path: &Path, line: &str) -> Vec<AgentEvent> {
    get_adapter(agent).parse_transcript_line(file_path, line)
}

/// Resolve the `cclook-hook` helper binary path next to the current executable.
pub fn resolve_shim_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let bin_name = if cfg!(windows) {
                "cclook-hook.exe"
            } else {
                "cclook-hook"
            };
            let sibling = dir.join(bin_name);
            if sibling.exists() {
                return sibling;
            }
        }
    }
    PathBuf::from(if cfg!(windows) {
        "cclook-hook.exe"
    } else {
        "cclook-hook"
    })
}

pub(crate) fn home_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

pub(crate) fn read_json_or_empty(path: &Path) -> Result<Value, String> {
    if !path.exists() {
        return Ok(json!({}));
    }
    let content = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
    if content.trim().is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_str(&content)
        .map_err(|e| format!("Invalid JSON in {}: {e}", path.display()))
}

pub(crate) fn write_json_with_backup(path: &Path, value: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create dir {}: {e}", parent.display()))?;
    }
    if path.exists() {
        let backup = path.with_extension("json.cclook.bak");
        if !backup.exists() {
            let _ = fs::copy(path, &backup);
        }
    }
    let formatted = serde_json::to_string_pretty(value)
        .map_err(|e| format!("Failed to serialize JSON: {e}"))?;
    fs::write(path, format!("{formatted}\n"))
        .map_err(|e| format!("Failed to write {}: {e}", path.display()))
}

pub(crate) fn str_field(val: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(s) = val.get(*key).and_then(|v| v.as_str()) {
            if !s.is_empty() {
                return Some(s.to_string());
            }
        }
    }
    None
}

pub(crate) fn truncate_preview(input: &Value, max_chars: usize) -> String {
    let raw = match input {
        Value::String(s) => s.clone(),
        other => serde_json::to_string_pretty(other).unwrap_or_else(|_| other.to_string()),
    };
    let count = raw.chars().count();
    if count <= max_chars {
        raw
    } else {
        let cut: String = raw.chars().take(max_chars).collect();
        format!("{cut}…")
    }
}

pub(crate) fn session_id_from_path(path: &Path, prefix: &str) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .map(|s| format!("{prefix}:{s}"))
        .unwrap_or_else(|| format!("{prefix}:unknown"))
}
