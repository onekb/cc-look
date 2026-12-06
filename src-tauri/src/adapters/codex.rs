use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::adapters::{
    home_dir, read_json_or_empty, session_id_from_path, str_field, truncate_preview,
    write_json_with_backup, AgentAdapter,
};
use crate::core::event::{AgentEvent, AgentKind, EventKind};

pub struct CodexAdapter;

const CODEX_HOOK_EVENTS: &[&str] = &[
    "SessionStart",
    "UserPromptSubmit",
    "PreModelRequest",
    "PostModelRequest",
    "PreToolUse",
    "PermissionRequest",
    "PostToolUse",
    "Stop",
];

impl AgentAdapter for CodexAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::Codex
    }

    fn description(&self) -> &'static str {
        "~/.codex/hooks.json 生命周期 Hook + rollout-*.jsonl 增量会话监听"
    }

    fn stream_mode(&self) -> &'static str {
        "Hooks + Rollout 增量"
    }

    fn capabilities(&self) -> Vec<&'static str> {
        vec!["推理摘要", "回答", "工具调用 & 输出", "权限审批提醒", "Token 统计"]
    }

    fn config_path(&self) -> PathBuf {
        home_dir().join(".codex").join("hooks.json")
    }

    fn watch_dirs(&self) -> Vec<PathBuf> {
        vec![home_dir().join(".codex").join("sessions")]
    }

    fn detect(&self) -> bool {
        home_dir().join(".codex").exists()
    }

    fn is_hook_installed(&self) -> bool {
        let Ok(text) = fs::read_to_string(self.config_path()) else {
            return false;
        };
        text.contains("cclook-hook")
    }

    fn install_hook(&self, port: u16, shim_path: &Path) -> Result<(), String> {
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
        let shim_str = shim_path.to_string_lossy();

        for event in CODEX_HOOK_EVENTS {
            let arr = hooks_obj
                .entry((*event).to_string())
                .or_insert_with(|| json!([]));
            if !arr.is_array() {
                *arr = json!([]);
            }
            let list = arr.as_array_mut().unwrap();
            list.retain(|entry| !entry.to_string().contains("cclook-hook"));

            let cmd = format!("\"{shim_str}\" codex {event} {port}");
            list.push(json!({
                "matcher": "*",
                "hooks": [
                    {
                        "type": "command",
                        "command": cmd,
                        "timeout": 5
                    }
                ]
            }));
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
                    list.retain(|entry| !entry.to_string().contains("cclook-hook"));
                }
            }
            hooks_obj.retain(|_, v| v.as_array().map(|a| !a.is_empty()).unwrap_or(true));
        }
        write_json_with_backup(&path, &root)
    }

    fn parse_hook(&self, event_name: &str, payload: &Value) -> Vec<AgentEvent> {
        let hook_event = str_field(payload, &["hook_event_name", "event"])
            .unwrap_or_else(|| event_name.to_string());
        let session_id = str_field(payload, &["session_id", "thread_id", "turn_id"])
            .map(|s| format!("codex:{s}"))
            .unwrap_or_else(|| "codex:live".to_string());
        let project_dir = str_field(payload, &["cwd", "workdir", "project_dir"]);

        let make = |kind: EventKind| {
            let mut ev = AgentEvent::new(AgentKind::Codex, session_id.clone(), kind, "hook");
            ev.project_dir = project_dir.clone();
            ev
        };

        let mut events = Vec::new();
        match hook_event.as_str() {
            "SessionStart" | "PreModelRequest" => {
                events.push(make(EventKind::SessionStart));
            }
            "UserPromptSubmit" => {
                let mut ev = make(EventKind::UserPrompt);
                ev.content = str_field(payload, &["prompt", "input", "message"]);
                events.push(ev);
            }
            "PreToolUse" => {
                let mut ev = make(EventKind::ToolStart);
                ev.tool_name = str_field(payload, &["tool_name", "name", "tool"]);
                ev.content = payload
                    .get("tool_input")
                    .or_else(|| payload.get("arguments"))
                    .map(|v| truncate_preview(v, 1500));
                events.push(ev);
            }
            "PostToolUse" => {
                let mut ev = make(EventKind::ToolEnd);
                ev.tool_name = str_field(payload, &["tool_name", "name", "tool"]);
                ev.content = payload
                    .get("tool_output")
                    .or_else(|| payload.get("output"))
                    .map(|v| truncate_preview(v, 1500));
                events.push(ev);
            }
            "PermissionRequest" => {
                let mut ev = make(EventKind::ApprovalNeeded);
                ev.tool_name = str_field(payload, &["tool_name", "command"]);
                ev.content = str_field(payload, &["message", "reason", "command"]);
                events.push(ev);
            }
            "Stop" | "SessionEnd" => {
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
        let session_id = session_id_from_path(file_path, "codex");
        let rec_type = val.get("type").and_then(|v| v.as_str()).unwrap_or_default();
        let payload = val.get("payload").unwrap_or(&val);

        let mut events = Vec::new();
        match rec_type {
            "session_meta" => {
                let mut ev =
                    AgentEvent::new(AgentKind::Codex, session_id, EventKind::SessionStart, "transcript");
                ev.project_dir = str_field(payload, &["cwd"]);
                ev.model = str_field(payload, &["model"]);
                events.push(ev);
            }
            "response_item" => {
                let item_type = payload.get("type").and_then(|v| v.as_str()).unwrap_or_default();
                match item_type {
                    "reasoning" => {
                        let summary = payload
                            .get("summary")
                            .and_then(|s| s.as_array())
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|x| x.get("text").and_then(|t| t.as_str()))
                                    .collect::<Vec<_>>()
                                    .join("\n")
                            })
                            .filter(|s| !s.is_empty());
                        if let Some(text) = summary {
                            let mut ev = AgentEvent::new(
                                AgentKind::Codex,
                                session_id,
                                EventKind::Thinking,
                                "transcript",
                            );
                            ev.content = Some(text);
                            events.push(ev);
                        }
                    }
                    "message" => {
                        let role = payload.get("role").and_then(|v| v.as_str()).unwrap_or("assistant");
                        let text = payload
                            .get("content")
                            .and_then(|c| c.as_array())
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|x| {
                                        x.get("text")
                                            .or_else(|| x.get("output_text"))
                                            .or_else(|| x.get("input_text"))
                                            .and_then(|t| t.as_str())
                                    })
                                    .collect::<Vec<_>>()
                                    .join("\n")
                            })
                            .filter(|s| !s.is_empty());
                        if let Some(t) = text {
                            let kind = if role == "user" {
                                EventKind::UserPrompt
                            } else {
                                EventKind::Text
                            };
                            let mut ev =
                                AgentEvent::new(AgentKind::Codex, session_id, kind, "transcript");
                            ev.content = Some(t);
                            events.push(ev);
                        }
                    }
                    "function_call" | "custom_tool_call" => {
                        let mut ev = AgentEvent::new(
                            AgentKind::Codex,
                            session_id,
                            EventKind::ToolStart,
                            "transcript",
                        );
                        ev.tool_name = str_field(payload, &["name"]);
                        ev.tool_call_id = str_field(payload, &["call_id", "id"]);
                        ev.content = payload
                            .get("arguments")
                            .or_else(|| payload.get("input"))
                            .map(|v| truncate_preview(v, 1500));
                        events.push(ev);
                    }
                    "function_call_output" | "custom_tool_call_output" => {
                        let mut ev = AgentEvent::new(
                            AgentKind::Codex,
                            session_id,
                            EventKind::ToolEnd,
                            "transcript",
                        );
                        ev.tool_call_id = str_field(payload, &["call_id", "id"]);
                        ev.content = payload.get("output").map(|v| truncate_preview(v, 1500));
                        events.push(ev);
                    }
                    _ => {}
                }
            }
            "event_msg" => {
                let msg_type = payload.get("type").and_then(|v| v.as_str()).unwrap_or_default();
                if msg_type == "token_count" {
                    if let Some(usage) = payload.pointer("/info/last_token_usage") {
                        let mut ev = AgentEvent::new(
                            AgentKind::Codex,
                            session_id,
                            EventKind::Usage,
                            "transcript",
                        );
                        ev.input_tokens = usage.get("input_tokens").and_then(|v| v.as_i64());
                        ev.output_tokens = usage.get("output_tokens").and_then(|v| v.as_i64());
                        ev.cache_read_tokens =
                            usage.get("cached_input_tokens").and_then(|v| v.as_i64());
                        events.push(ev);
                    }
                }
            }
            _ => {}
        }

        events
    }
}
