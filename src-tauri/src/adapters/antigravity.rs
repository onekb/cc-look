use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::adapters::{
    home_dir, read_json_or_empty, str_field, truncate_preview, write_json_with_backup,
    AgentAdapter,
};
use crate::core::event::{AgentEvent, AgentKind, EventKind};

pub struct AntigravityAdapter;

impl AgentAdapter for AntigravityAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::Antigravity
    }

    fn description(&self) -> &'static str {
        "~/.gemini/config/hooks.json 官方 Hook + brain transcript.jsonl 增量监听"
    }

    fn stream_mode(&self) -> &'static str {
        "Hooks + Transcript + LS 实时流"
    }

    fn capabilities(&self) -> Vec<&'static str> {
        vec![
            "Thinking",
            "回答",
            "工具调用 & 结果",
            "实时阶段 Focus",
            "Token & Cache",
            "逐字流式（LS chunk 流）",
        ]
    }

    fn config_path(&self) -> PathBuf {
        home_dir().join(".gemini").join("config").join("hooks.json")
    }

    fn watch_dirs(&self) -> Vec<PathBuf> {
        vec![home_dir().join(".gemini").join("antigravity").join("brain")]
    }

    fn detect(&self) -> bool {
        home_dir().join(".gemini").join("antigravity").exists()
            || home_dir().join(".gemini").join("config").exists()
    }

    fn is_hook_installed(&self) -> bool {
        let Ok(text) = fs::read_to_string(self.config_path()) else {
            return false;
        };
        text.contains("\"cc-look\"") && text.contains("cclook-hook")
    }

    fn install_hook(&self, port: u16, shim_path: &Path) -> Result<(), String> {
        let path = self.config_path();
        let mut root = read_json_or_empty(&path)?;
        if !root.is_object() {
            root = json!({});
        }
        let shim_str = shim_path.to_string_lossy();

        // Antigravity schema requires PreToolUse/PostToolUse nested with matcher + hooks,
        // while PreInvocation/PostInvocation/Stop are flat handler arrays.
        root.as_object_mut().unwrap().insert(
            "cc-look".to_string(),
            json!({
                "PreInvocation": [
                    {
                        "type": "command",
                        "command": format!("\"{shim_str}\" antigravity PreInvocation {port}"),
                        "timeout": 5
                    }
                ],
                "PreToolUse": [
                    {
                        "matcher": ".*",
                        "hooks": [
                            {
                                "type": "command",
                                "command": format!("\"{shim_str}\" antigravity PreToolUse {port}"),
                                "timeout": 5
                            }
                        ]
                    }
                ],
                "PostToolUse": [
                    {
                        "matcher": ".*",
                        "hooks": [
                            {
                                "type": "command",
                                "command": format!("\"{shim_str}\" antigravity PostToolUse {port}"),
                                "timeout": 5
                            }
                        ]
                    }
                ],
                "PostInvocation": [
                    {
                        "type": "command",
                        "command": format!("\"{shim_str}\" antigravity PostInvocation {port}"),
                        "timeout": 5
                    }
                ],
                "Stop": [
                    {
                        "type": "command",
                        "command": format!("\"{shim_str}\" antigravity Stop {port}"),
                        "timeout": 5
                    }
                ]
            }),
        );

        write_json_with_backup(&path, &root)
    }

    fn uninstall_hook(&self) -> Result<(), String> {
        let path = self.config_path();
        if !path.exists() {
            return Ok(());
        }
        let mut root = read_json_or_empty(&path)?;
        if let Some(obj) = root.as_object_mut() {
            obj.remove("cc-look");
        }
        write_json_with_backup(&path, &root)
    }

    fn parse_hook(&self, event_name: &str, payload: &Value) -> Vec<AgentEvent> {
        let hook_event = str_field(payload, &["hookEventName", "event", "hook_event_name"])
            .unwrap_or_else(|| event_name.to_string());
        let session_id = str_field(
            payload,
            &[
                "conversationId",
                "conversation_id",
                "rootConversationId",
                "trajectory_id",
                "trajectoryId",
                "cascade_id",
                "cascadeId",
                "session_id",
                "sessionId",
            ],
        )
        .map(|s| format!("agy:{s}"))
        .unwrap_or_else(|| "agy:live".to_string());

        let project_dir = str_field(payload, &["cwd", "workspace", "project_dir"]).or_else(|| {
            payload
                .get("workspacePaths")
                .and_then(|v| v.as_array())
                .and_then(|arr| arr.first())
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        });
        let model = str_field(payload, &["modelName", "model"]);

        let make = |kind: EventKind| {
            let mut ev = AgentEvent::new(AgentKind::Antigravity, session_id.clone(), kind, "hook");
            ev.project_dir = project_dir.clone();
            ev.model = model.clone();
            ev
        };

        let tool_obj = payload.get("toolCall");
        let tool_name = tool_obj
            .and_then(|t| str_field(t, &["name", "toolName", "tool_name"]))
            .or_else(|| str_field(payload, &["toolName", "tool_name", "name"]));
        let tool_args = tool_obj
            .and_then(|t| t.get("args").or_else(|| t.get("arguments")).or_else(|| t.get("input")))
            .or_else(|| payload.get("tool_input"))
            .or_else(|| payload.get("args"))
            .or_else(|| payload.get("parameters"));

        let mut events = Vec::new();
        match hook_event.as_str() {
            "PreInvocation" => {
                let mut ev = make(EventKind::UserPrompt);
                ev.content = str_field(payload, &["lastUserInput", "prompt", "message", "user_input"])
                    .map(|s| extract_user_request(&s));
                events.push(ev);
            }
            "PreToolUse" => {
                if tool_name.as_deref() == Some("update_focus") {
                    if let Some(focus) = tool_args
                        .and_then(|a| a.get("focus"))
                        .and_then(|v| v.as_str())
                        .map(unquote_arg)
                    {
                        let mut ev = make(EventKind::Thinking);
                        ev.content = Some(focus);
                        events.push(ev);
                    }
                    return events;
                }
                if tool_name.as_deref() == Some("update_steps") {
                    return events;
                }
                let mut ev = make(EventKind::ToolStart);
                ev.tool_name = tool_name.clone();
                ev.content = tool_args.map(|v| summarize_tool_args(tool_name.as_deref(), v));
                events.push(ev);
            }
            "PostToolUse" => {
                if matches!(tool_name.as_deref(), Some("update_focus" | "update_steps")) {
                    return events;
                }
                let mut ev = make(EventKind::ToolEnd);
                ev.tool_name = tool_name;
                ev.content = payload
                    .get("toolResponse")
                    .or_else(|| payload.get("tool_output"))
                    .or_else(|| payload.get("result"))
                    .map(|v| truncate_preview(v, 1500));
                events.push(ev);
            }
            "PostInvocation" | "Stop" => {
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

        // Conversation id = the directory directly under `brain/`. It has to be
        // located structurally, because logs live at two depths:
        //   .../<conv>/.system_generated/logs/transcript.jsonl
        //   .../<conv>/.system_generated/logs/chunks/transcript/00000000.jsonl
        // A positional `nth(3)` would yield "logs" for the chunk files and spawn
        // a bogus `agy:logs` session that then absorbs the real one.
        let conv_id = file_path
            .ancestors()
            .find(|p| p.file_name().and_then(|n| n.to_str()) == Some(".system_generated"))
            .and_then(|p| p.parent())
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .or_else(|| {
                file_path
                    .ancestors()
                    .nth(3)
                    .and_then(|p| p.file_name())
                    .and_then(|n| n.to_str())
            })
            .unwrap_or("live");
        let session_id = format!("agy:{conv_id}");

        let mut events = Vec::new();
        let rec_type = val.get("type").and_then(|v| v.as_str()).unwrap_or_default();
        let model = str_field(&val, &["model"]);

        match rec_type {
            "USER_INPUT" => {
                if let Some(raw) = str_field(&val, &["content", "text", "message"]) {
                    let cleaned = extract_user_request(&raw);
                    if !cleaned.is_empty() {
                        let mut ev = AgentEvent::new(
                            AgentKind::Antigravity,
                            session_id,
                            EventKind::UserPrompt,
                            "transcript",
                        );
                        ev.content = Some(cleaned);
                        events.push(ev);
                    }
                }
            }
            "PLANNER_RESPONSE" => {
                // 1. Token usage
                let inp = val.get("input_tokens").and_then(|v| v.as_i64());
                let out = val.get("output_tokens").and_then(|v| v.as_i64());
                let cache_read = val.get("cache_read_tokens").and_then(|v| v.as_i64());
                if inp.is_some() || out.is_some() || cache_read.is_some() {
                    let mut usage_ev = AgentEvent::new(
                        AgentKind::Antigravity,
                        session_id.clone(),
                        EventKind::Usage,
                        "transcript",
                    );
                    usage_ev.model = model.clone();
                    usage_ev.input_tokens = inp;
                    usage_ev.output_tokens = out;
                    usage_ev.cache_read_tokens = cache_read;
                    events.push(usage_ev);
                }

                // 2. Thinking block
                if let Some(thinking) = str_field(&val, &["thinking", "thought", "reasoning"]) {
                    let trimmed = thinking.trim();
                    if !trimmed.is_empty() {
                        let mut ev = AgentEvent::new(
                            AgentKind::Antigravity,
                            session_id.clone(),
                            EventKind::Thinking,
                            "transcript",
                        );
                        ev.model = model.clone();
                        ev.content = Some(trimmed.to_string());
                        events.push(ev);
                    }
                }

                // 3. Tool calls array
                if let Some(calls) = val.get("tool_calls").and_then(|v| v.as_array()) {
                    for tc in calls {
                        let Some(name) = str_field(tc, &["name", "tool_name"]) else {
                            continue;
                        };
                        let args = tc.get("args").or_else(|| tc.get("input"));
                        // Extract workspace dir hint if a Path arg is present
                        let project_hint = args
                            .and_then(|a| a.get("Path").or_else(|| a.get("Cwd")))
                            .and_then(|v| v.as_str())
                            .map(unquote_arg)
                            .and_then(|p| {
                                Path::new(&p)
                                    .parent()
                                    .map(|dir| dir.to_string_lossy().to_string())
                            });

                        if name == "update_focus" {
                            if let Some(focus) = args
                                .and_then(|a| a.get("focus"))
                                .and_then(|v| v.as_str())
                                .map(unquote_arg)
                            {
                                let mut ev = AgentEvent::new(
                                    AgentKind::Antigravity,
                                    session_id.clone(),
                                    EventKind::Thinking,
                                    "transcript",
                                );
                                ev.model = model.clone();
                                ev.content = Some(focus);
                                events.push(ev);
                            }
                            continue;
                        }

                        if name == "update_steps" {
                            continue;
                        }

                        let mut ev = AgentEvent::new(
                            AgentKind::Antigravity,
                            session_id.clone(),
                            EventKind::ToolStart,
                            "transcript",
                        );
                        ev.model = model.clone();
                        ev.project_dir = project_hint;
                        ev.tool_name = Some(name.clone());
                        ev.content = args.map(|a| summarize_tool_args(Some(&name), a));
                        events.push(ev);
                    }
                }

                // 4. Final response text
                if let Some(content) = str_field(&val, &["content", "text", "response"]) {
                    let trimmed = content.trim();
                    if !trimmed.is_empty() {
                        let mut ev = AgentEvent::new(
                            AgentKind::Antigravity,
                            session_id.clone(),
                            EventKind::Text,
                            "transcript",
                        );
                        ev.model = model.clone();
                        ev.content = Some(trimmed.to_string());
                        events.push(ev);
                    }
                }
            }
            "GENERIC" => {
                // Tool execution result
                if let Some(content) = str_field(&val, &["content"]) {
                    // Strip noisy Created At / Completed At boilerplate lines
                    let cleaned = clean_tool_output(&content);
                    if !cleaned.is_empty() && cleaned != "OK" {
                        let mut ev = AgentEvent::new(
                            AgentKind::Antigravity,
                            session_id,
                            EventKind::ToolEnd,
                            "transcript",
                        );
                        ev.is_error = cleaned.contains("Command exited with code 1")
                            || cleaned.contains("Encountered error");
                        ev.content = Some(cleaned.chars().take(1200).collect());
                        events.push(ev);
                    }
                }
            }
            _ => {
                // Fallback for simplified/custom Antigravity JSONL lines
                if let Some(thought) = str_field(&val, &["thought", "thinking", "reasoning"]) {
                    let mut ev = AgentEvent::new(
                        AgentKind::Antigravity,
                        session_id.clone(),
                        EventKind::Thinking,
                        "transcript",
                    );
                    ev.content = Some(thought);
                    events.push(ev);
                }
                if let Some(text) = str_field(&val, &["text", "response", "content"]) {
                    let mut ev = AgentEvent::new(
                        AgentKind::Antigravity,
                        session_id,
                        EventKind::Text,
                        "transcript",
                    );
                    ev.content = Some(text);
                    events.push(ev);
                }
            }
        }

        events
    }
}

pub(crate) fn extract_user_request(raw: &str) -> String {
    if let (Some(start), Some(end)) = (raw.find("<USER_REQUEST>"), raw.find("</USER_REQUEST>")) {
        let inner = &raw[start + "<USER_REQUEST>".len()..end];
        let trimmed = inner.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    raw.trim().to_string()
}

pub(crate) fn unquote_arg(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        serde_json::from_str::<String>(trimmed).unwrap_or_else(|_| trimmed[1..trimmed.len() - 1].to_string())
    } else {
        trimmed.to_string()
    }
}

pub(crate) fn summarize_tool_args(tool_name: Option<&str>, args: &Value) -> String {
    if let Some(obj) = args.as_object() {
        for key in ["CommandLine", "command", "cmd", "query", "Path", "file_path", "path", "toolSummary"] {
            if let Some(v) = obj.get(key).and_then(|v| v.as_str()) {
                let clean = unquote_arg(v);
                if !clean.is_empty() {
                    if matches!(tool_name, Some("run_command" | "Bash" | "shell")) && key != "toolSummary" {
                        return format!("$ {clean}");
                    }
                    return clean;
                }
            }
        }
    }
    truncate_preview(args, 600)
}

pub(crate) fn clean_tool_output(raw: &str) -> String {
    raw.lines()
        .filter(|l| {
            let t = l.trim();
            !t.starts_with("Created At:") && !t.starts_with("Completed At:")
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}
