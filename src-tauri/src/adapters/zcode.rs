use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::adapters::{
    home_dir, read_json_or_empty, session_id_from_path, str_field, truncate_preview,
    write_json_with_backup, AgentAdapter,
};
use crate::core::event::{AgentEvent, AgentKind, EventKind};

pub struct ZCodeAdapter;

const ZCODE_HOOK_EVENTS: &[&str] = &[
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "Stop",
];

impl AgentAdapter for ZCodeAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::Zcode
    }

    fn description(&self) -> &'static str {
        "智谱 ZCode ~/.zcode/hooks.json 生命周期 Hook + 本地会话监听"
    }

    fn stream_mode(&self) -> &'static str {
        "Hooks + 会话增量"
    }

    fn capabilities(&self) -> Vec<&'static str> {
        vec!["Thinking", "回答", "工具调用 & 结果", "生命周期追踪"]
    }

    fn config_path(&self) -> PathBuf {
        home_dir().join(".zcode").join("hooks.json")
    }

    fn watch_dirs(&self) -> Vec<PathBuf> {
        vec![home_dir().join(".zcode").join("sessions")]
    }

    fn detect(&self) -> bool {
        home_dir().join(".zcode").exists()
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

        for event in ZCODE_HOOK_EVENTS {
            let arr = hooks_obj
                .entry((*event).to_string())
                .or_insert_with(|| json!([]));
            if !arr.is_array() {
                *arr = json!([]);
            }
            let list = arr.as_array_mut().unwrap();
            list.retain(|entry| !entry.to_string().contains("cclook-hook"));
            list.push(json!({
                "matcher": ".*",
                "hooks": [
                    {
                        "type": "command",
                        "command": format!("\"{shim_str}\" zcode {event} {port}"),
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
        let session_id = str_field(payload, &["session_id", "sessionId"])
            .map(|s| format!("zcode:{s}"))
            .unwrap_or_else(|| "zcode:live".to_string());
        let project_dir = str_field(payload, &["cwd", "project_dir", "workspace"]);

        let make = |kind: EventKind| {
            let mut ev = AgentEvent::new(AgentKind::Zcode, session_id.clone(), kind, "hook");
            ev.project_dir = project_dir.clone();
            ev
        };

        let mut events = Vec::new();
        match hook_event.as_str() {
            "SessionStart" => events.push(make(EventKind::SessionStart)),
            "UserPromptSubmit" => {
                let mut ev = make(EventKind::UserPrompt);
                ev.content = str_field(payload, &["prompt", "message"]);
                events.push(ev);
            }
            "PreToolUse" => {
                let mut ev = make(EventKind::ToolStart);
                ev.tool_name = str_field(payload, &["tool_name", "name"]);
                ev.content = payload
                    .get("tool_input")
                    .or_else(|| payload.get("input"))
                    .map(|v| truncate_preview(v, 1500));
                events.push(ev);
            }
            "PostToolUse" => {
                let mut ev = make(EventKind::ToolEnd);
                ev.tool_name = str_field(payload, &["tool_name", "name"]);
                ev.content = payload
                    .get("tool_output")
                    .or_else(|| payload.get("output"))
                    .map(|v| truncate_preview(v, 1500));
                events.push(ev);
            }
            "Stop" => events.push(make(EventKind::SessionEnd)),
            _ => {}
        }
        events
    }

    fn parse_transcript_line(&self, file_path: &Path, line: &str) -> Vec<AgentEvent> {
        let Ok(val) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        let session_id = str_field(&val, &["sessionId", "session_id"])
            .map(|s| format!("zcode:{s}"))
            .unwrap_or_else(|| session_id_from_path(file_path, "zcode"));

        let mut events = Vec::new();
        if let Some(thinking) = str_field(&val, &["reasoning_content", "thinking"]) {
            let mut ev = AgentEvent::new(
                AgentKind::Zcode,
                session_id.clone(),
                EventKind::Thinking,
                "transcript",
            );
            ev.content = Some(thinking);
            events.push(ev);
        }
        if let Some(content) = str_field(&val, &["content", "text"]) {
            let role = val.get("role").and_then(|v| v.as_str()).unwrap_or("assistant");
            let kind = if role == "user" {
                EventKind::UserPrompt
            } else {
                EventKind::Text
            };
            let mut ev = AgentEvent::new(AgentKind::Zcode, session_id, kind, "transcript");
            ev.content = Some(content);
            events.push(ev);
        }
        events
    }
}
