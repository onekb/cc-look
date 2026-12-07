use std::path::Path;

use serde_json::json;

use crate::adapters::{parse_hook_payload, parse_transcript_line};
use crate::core::event::{AgentKind, EventKind};
use crate::storage::Storage;

#[test]
fn parses_claude_hook_and_transcript_events() {
    let hook_payload = json!({
        "hook_event_name": "PreToolUse",
        "session_id": "abc-123",
        "cwd": "/tmp/demo-repo",
        "tool_name": "Bash",
        "tool_use_id": "tu_1",
        "tool_input": { "command": "cargo test" }
    });
    let events = parse_hook_payload(AgentKind::ClaudeCode, "PreToolUse", &hook_payload);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, EventKind::ToolStart);
    assert_eq!(events[0].tool_name.as_deref(), Some("Bash"));
    assert_eq!(events[0].session_id, "claude:abc-123");

    let transcript_line = json!({
        "type": "assistant",
        "sessionId": "abc-123",
        "cwd": "/tmp/demo-repo",
        "message": {
            "model": "claude-sonnet-4-6",
            "usage": {
                "input_tokens": 1200,
                "output_tokens": 340,
                "cache_read_input_tokens": 900
            },
            "content": [
                { "type": "thinking", "thinking": "Inspecting workspace..." },
                { "type": "text", "text": "All checks passed." }
            ]
        }
    })
    .to_string();

    let t_events = parse_transcript_line(
        AgentKind::ClaudeCode,
        Path::new("/tmp/abc-123.jsonl"),
        &transcript_line,
    );
    assert_eq!(t_events.len(), 3);
    assert_eq!(t_events[0].kind, EventKind::Usage);
    assert_eq!(t_events[0].cache_read_tokens, Some(900));
    assert_eq!(t_events[1].kind, EventKind::Thinking);
    assert_eq!(t_events[2].kind, EventKind::Text);
}

#[test]
fn parses_codex_and_antigravity_events() {
    let codex_perm = json!({
        "hook_event_name": "PermissionRequest",
        "session_id": "cx-9",
        "cwd": "/tmp/proj",
        "tool_name": "shell",
        "message": "Run rm -rf dist?"
    });
    let evs = parse_hook_payload(AgentKind::Codex, "PermissionRequest", &codex_perm);
    assert_eq!(evs.len(), 1);
    assert_eq!(evs[0].kind, EventKind::ApprovalNeeded);

    let agy_user = json!({
        "step_index": 0,
        "source": "USER_EXPLICIT",
        "type": "USER_INPUT",
        "content": "<USER_REQUEST>\n帮我重构监控引擎\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nnow\n</ADDITIONAL_METADATA>"
    })
    .to_string();
    let agy_u_evs = parse_transcript_line(
        AgentKind::Antigravity,
        Path::new("/Users/me/.gemini/antigravity/brain/conv-42/.system_generated/logs/transcript.jsonl"),
        &agy_user,
    );
    assert_eq!(agy_u_evs.len(), 1);
    assert_eq!(agy_u_evs[0].kind, EventKind::UserPrompt);
    assert_eq!(agy_u_evs[0].content.as_deref(), Some("帮我重构监控引擎"));

    let agy_plan = json!({
        "step_index": 1,
        "source": "MODEL",
        "type": "PLANNER_RESPONSE",
        "model": "gemini-4-neon-high",
        "input_tokens": 1200,
        "cache_read_tokens": 500,
        "output_tokens": 180,
        "thinking": "Analyzing diff",
        "content": "Updated the adapter.",
        "tool_calls": [
            { "name": "run_command", "args": { "CommandLine": "\"cargo test\"" } }
        ]
    })
    .to_string();
    let agy_evs = parse_transcript_line(
        AgentKind::Antigravity,
        Path::new("/Users/me/.gemini/antigravity/brain/conv-42/.system_generated/logs/transcript.jsonl"),
        &agy_plan,
    );
    assert_eq!(agy_evs.len(), 4);
    assert_eq!(agy_evs[0].session_id, "agy:conv-42");
    assert_eq!(agy_evs[0].kind, EventKind::Usage);
    assert_eq!(agy_evs[1].kind, EventKind::Thinking);
    assert_eq!(agy_evs[2].kind, EventKind::ToolStart);
    assert_eq!(agy_evs[2].content.as_deref(), Some("$ cargo test"));
    assert_eq!(agy_evs[3].kind, EventKind::Text);
}

#[test]
fn antigravity_chunk_files_resolve_to_the_same_conversation() {
    // `logs/chunks/transcript/00000000.jsonl` sits one level deeper than
    // `logs/transcript.jsonl`; both must map to `agy:conv-42`, never `agy:logs`.
    let line = json!({
        "step_index": 1,
        "source": "MODEL",
        "type": "PLANNER_RESPONSE",
        "model": "gemini-4-neon-high",
        "content": "Updated the adapter."
    })
    .to_string();

    for path in [
        "/Users/me/.gemini/antigravity/brain/conv-42/.system_generated/logs/transcript.jsonl",
        "/Users/me/.gemini/antigravity/brain/conv-42/.system_generated/logs/chunks/transcript/00000000.jsonl",
        "/Users/me/.gemini/antigravity/brain/conv-42/.system_generated/logs/chunks/transcript_full/00000000.jsonl",
    ] {
        let events = parse_transcript_line(AgentKind::Antigravity, Path::new(path), &line);
        assert_eq!(events.len(), 1, "expected one event for {path}");
        assert_eq!(events[0].session_id, "agy:conv-42", "wrong id for {path}");
    }
}

#[test]
fn sqlite_wal_storage_roundtrip() {
    let temp_dir = std::env::temp_dir().join(format!("cclook-test-{}", uuid::Uuid::new_v4()));
    let storage = Storage::new(temp_dir.clone()).expect("init sqlite");

    let mut ev = crate::core::event::AgentEvent::new(
        AgentKind::ClaudeCode,
        "claude:test-1".to_string(),
        EventKind::Text,
        "test",
    );
    ev.content = Some("Hello CC Look v2".to_string());

    let summary = crate::core::event::SessionSummary {
        id: "claude:test-1".to_string(),
        agent: AgentKind::ClaudeCode,
        project_dir: Some("/tmp/demo".to_string()),
        project_name: "demo".to_string(),
        title: "Test Session".to_string(),
        status: crate::core::event::SessionStatus::Completed,
        model: Some("claude-sonnet-4-6".to_string()),
        input_tokens: 1000,
        output_tokens: 250,
        cache_read_tokens: 600,
        cache_write_tokens: 0,
        tool_call_count: 2,
        started_at: ev.timestamp,
        updated_at: ev.timestamp,
    };

    storage.upsert_session(&summary).expect("upsert session");
    storage.insert_event(&ev).expect("insert event");

    let list = storage.list_sessions(None, None, 10, 0).expect("list");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].project_name, "demo");

    let detail = storage
        .get_session_detail("claude:test-1")
        .expect("detail")
        .expect("exists");
    assert_eq!(detail.events.len(), 1);

    let stats = storage.get_dashboard_stats(0).expect("stats");
    assert_eq!(stats.total_sessions, 1);
    assert_eq!(stats.total_input_tokens, 1000);

    let _ = std::fs::remove_dir_all(temp_dir);
}
