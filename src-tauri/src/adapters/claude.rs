use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::adapters::{
    home_dir, read_json_or_empty, session_id_from_path, str_field, truncate_preview,
    write_json_with_backup, AgentAdapter,
};
use crate::core::event::{AgentEvent, AgentKind, EventKind};

pub struct ClaudeCodeAdapter;

const CLAUDE_HOOK_EVENTS: &[&str] = &[
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "Notification",
    "Stop",
];

impl AgentAdapter for ClaudeCodeAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::ClaudeCode
    }

    fn description(&self) -> &'static str {
        "原生 HTTP Webhook Hooks + ~/.claude/projects JSONL 增量监听（零子进程开销）"
    }

    fn stream_mode(&self) -> &'static str {
        "HTTP Hook + Transcript 增量"
    }

    fn capabilities(&self) -> Vec<&'static str> {
        vec!["Thinking", "回答", "工具入参 & 结果", "授权提醒", "Token & Cache"]
    }

    fn config_path(&self) -> PathBuf {
        home_dir().join(".claude").join("settings.json")
    }

    fn watch_dirs(&self) -> Vec<PathBuf> {
        vec![home_dir().join(".claude").join("projects")]
    }

    fn detect(&self) -> bool {
        home_dir().join(".claude").exists()
    }

    fn is_hook_installed(&self) -> bool {
        let path = self.config_path();
        let Ok(text) = fs::read_to_string(path) else {
            return false;
        };
        text.contains("/ingest/hook/claude_code")
    }

    fn install_hook(&self, port: u16, _shim_path: &Path) -> Result<(), String> {
        let path = self.config_path();
        let mut root = read_json_or_empty(&path)?;
        if !root.is_object() {
            root = json!({});
        }
        let hooks = root
            .as_object_mut()
            .unwrap()
            .entry("hooks")
            .or_insert_with(|| json!({}));
        if !hooks.is_object() {
            *hooks = json!({});
        }
        let hooks_obj = hooks.as_object_mut().unwrap();

        for event in CLAUDE_HOOK_EVENTS {
            let arr = hooks_obj
                .entry((*event).to_string())
                .or_insert_with(|| json!([]));
            if !arr.is_array() {
                *arr = json!([]);
            }
            let list = arr.as_array_mut().unwrap();
            // Remove existing CC Look entries first for idempotency
            list.retain(|entry| !entry.to_string().contains("/ingest/hook/claude_code"));

            let url = format!("http://127.0.0.1:{port}/ingest/hook/claude_code/{event}");
            let is_matcher_event = matches!(*event, "PreToolUse" | "PostToolUse" | "Notification");
            let entry = if is_matcher_event {
                json!({
                    "matcher": ".*",
                    "hooks": [
                        {
                            "type": "http",
                            "url": url,
                            "timeout": 3
                        }
                    ]
                })
            } else {
                json!({
                    "hooks": [
                        {
                            "type": "http",
                            "url": url,
                            "timeout": 3
                        }
                    ]
                })
            };
            list.push(entry);
        }

        write_json_with_backup(&path, &root)
    }

    fn uninstall_hook(&self) -> Result<(), String> {
        let path = self.config_path();
        if !path.exists() {
            return Ok(());
        }
        let mut root = read_json_or_empty(&path)?;
        if let Some(hooks_obj) = root.get_mut("hooks").and_then(|v| v.as_object_mut()) {
            for (_, val) in hooks_obj.iter_mut() {
                if let Some(list) = val.as_array_mut() {
                    list.retain(|entry| !entry.to_string().contains("/ingest/hook/claude_code"));
                }
            }
            hooks_obj.retain(|_, v| v.as_array().map(|a| !a.is_empty()).unwrap_or(true));
        }
        write_json_with_backup(&path, &root)
    }

    fn parse_hook(&self, event_name: &str, payload: &Value) -> Vec<AgentEvent> {
        let hook_event = str_field(payload, &["hook_event_name", "event"])
            .unwrap_or_else(|| event_name.to_string());
        let session_id = str_field(payload, &["session_id", "sessionId"])
            .map(|s| format!("claude:{s}"))
            .unwrap_or_else(|| "claude:live".to_string());
        let project_dir = str_field(payload, &["cwd", "project_dir", "working_directory"]);

        let mut events = Vec::new();
        let make = |kind: EventKind| {
            let mut ev = AgentEvent::new(AgentKind::ClaudeCode, session_id.clone(), kind, "hook");
            ev.project_dir = project_dir.clone();
            ev
        };

        match hook_event.as_str() {
            "SessionStart" => {
                events.push(make(EventKind::SessionStart));
            }
            "UserPromptSubmit" => {
                let mut ev = make(EventKind::UserPrompt);
                ev.content = str_field(payload, &["prompt", "user_prompt", "message"]);
                events.push(ev);
            }
            "PreToolUse" => {
                let mut ev = make(EventKind::ToolStart);
                let tname = str_field(payload, &["tool_name", "toolName", "name"]);
                ev.tool_name = tname.clone();
                ev.tool_call_id = str_field(payload, &["tool_use_id", "toolCallId"]);
                ev.content = payload
                    .get("tool_input")
                    .or_else(|| payload.get("input"))
                    .map(|v| format_claude_tool_input(tname.as_deref(), v));
                events.push(ev);
            }
            "PostToolUse" => {
                let mut ev = make(EventKind::ToolEnd);
                ev.tool_name = str_field(payload, &["tool_name", "toolName", "name"]);
                ev.tool_call_id = str_field(payload, &["tool_use_id", "toolCallId"]);
                ev.content = payload
                    .get("tool_response")
                    .or_else(|| payload.get("tool_output"))
                    .or_else(|| payload.get("output"))
                    .map(|v| truncate_preview(v, 1500));
                events.push(ev);
            }
            "Notification" => {
                let mut ev = make(EventKind::ApprovalNeeded);
                ev.content = str_field(payload, &["message", "title", "notification_type"]);
                events.push(ev);
            }
            "Stop" | "SubagentStop" => {
                if let Some(last_msg) = str_field(payload, &["last_assistant_message", "assistant_message"]) {
                    let mut text_ev = make(EventKind::Text);
                    text_ev.content = Some(last_msg);
                    events.push(text_ev);
                }
                events.push(make(EventKind::SessionEnd));
            }
            _ => {}
        }

        events
    }

    fn parse_transcript_line(&self, file_path: &Path, line: &str) -> Vec<AgentEvent> {
        let Ok(val) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };

        let session_id = str_field(&val, &["sessionId", "session_id"])
            .map(|s| format!("claude:{s}"))
            .unwrap_or_else(|| session_id_from_path(file_path, "claude"));
        let project_dir = str_field(&val, &["cwd"]);

        let mut events = Vec::new();
        let entry_type = val.get("type").and_then(|v| v.as_str()).unwrap_or_default();

        if entry_type == "user" {
            if let Some(content) = val.pointer("/message/content") {
                if let Some(text) = content.as_str() {
                    let mut ev = AgentEvent::new(
                        AgentKind::ClaudeCode,
                        session_id.clone(),
                        EventKind::UserPrompt,
                        "transcript",
                    );
                    ev.project_dir = project_dir.clone();
                    ev.content = Some(text.to_string());
                    events.push(ev);
                } else if let Some(blocks) = content.as_array() {
                    for b in blocks {
                        if b.get("type").and_then(|t| t.as_str()) == Some("tool_result") {
                            let mut ev = AgentEvent::new(
                                AgentKind::ClaudeCode,
                                session_id.clone(),
                                EventKind::ToolEnd,
                                "transcript",
                            );
                            ev.project_dir = project_dir.clone();
                            ev.tool_call_id = str_field(b, &["tool_use_id"]);
                            ev.is_error = b.get("is_error").and_then(|v| v.as_bool()).unwrap_or(false);
                            ev.content = b.get("content").map(|v| truncate_preview(v, 1500));
                            events.push(ev);
                        }
                    }
                }
            }
            return events;
        }

        if entry_type == "assistant" {
            let model = val
                .pointer("/message/model")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());

            if let Some(usage) = val.pointer("/message/usage") {
                let mut ev = AgentEvent::new(
                    AgentKind::ClaudeCode,
                    session_id.clone(),
                    EventKind::Usage,
                    "transcript",
                );
                ev.project_dir = project_dir.clone();
                ev.model = model.clone();
                ev.input_tokens = usage.get("input_tokens").and_then(|v| v.as_i64());
                ev.output_tokens = usage.get("output_tokens").and_then(|v| v.as_i64());
                ev.cache_read_tokens = usage.get("cache_read_input_tokens").and_then(|v| v.as_i64());
                ev.cache_write_tokens =
                    usage.get("cache_creation_input_tokens").and_then(|v| v.as_i64());
                if ev.input_tokens.is_some() || ev.output_tokens.is_some() {
                    events.push(ev);
                }
            }

            if let Some(blocks) = val.pointer("/message/content").and_then(|v| v.as_array()) {
                for block in blocks {
                    let btype = block.get("type").and_then(|v| v.as_str()).unwrap_or_default();
                    match btype {
                        "thinking" => {
                            if let Some(t) = block.get("thinking").and_then(|v| v.as_str()) {
                                let mut ev = AgentEvent::new(
                                    AgentKind::ClaudeCode,
                                    session_id.clone(),
                                    EventKind::Thinking,
                                    "transcript",
                                );
                                ev.project_dir = project_dir.clone();
                                ev.model = model.clone();
                                ev.content = Some(t.to_string());
                                events.push(ev);
                            }
                        }
                        "text" => {
                            if let Some(t) = block.get("text").and_then(|v| v.as_str()) {
                                let mut ev = AgentEvent::new(
                                    AgentKind::ClaudeCode,
                                    session_id.clone(),
                                    EventKind::Text,
                                    "transcript",
                                );
                                ev.project_dir = project_dir.clone();
                                ev.model = model.clone();
                                ev.content = Some(t.to_string());
                                events.push(ev);
                            }
                        }
                        "tool_use" => {
                            let mut ev = AgentEvent::new(
                                AgentKind::ClaudeCode,
                                session_id.clone(),
                                EventKind::ToolStart,
                                "transcript",
                            );
                            ev.project_dir = project_dir.clone();
                            ev.model = model.clone();
                            let tname = str_field(block, &["name"]);
                            ev.tool_name = tname.clone();
                            ev.tool_call_id = str_field(block, &["id"]);
                            ev.content = block
                                .get("input")
                                .map(|v| format_claude_tool_input(tname.as_deref(), v));
                            events.push(ev);
                        }
                        _ => {}
                    }
                }
            }
        }

        events
    }
}

fn format_claude_tool_input(tool_name: Option<&str>, input: &Value) -> String {
    if let Some(obj) = input.as_object() {
        if let Some(cmd) = obj.get("command").and_then(|v| v.as_str()) {
            return format!("$ {cmd}");
        }
        if let Some(path) = obj
            .get("file_path")
            .or_else(|| obj.get("path"))
            .and_then(|v| v.as_str())
        {
            return match tool_name {
                Some(t) => format!("{t} {path}"),
                None => path.to_string(),
            };
        }
        if let Some(pattern) = obj.get("pattern").and_then(|v| v.as_str()) {
            return format!("pattern: {pattern}");
        }
        if let Some(query) = obj.get("query").and_then(|v| v.as_str()) {
            return query.to_string();
        }
    }
    truncate_preview(input, 1200)
}
