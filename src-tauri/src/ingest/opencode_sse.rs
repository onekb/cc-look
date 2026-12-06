use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use serde_json::Value;

use crate::core::event::{AgentEvent, AgentKind, EventKind};
use crate::core::session::TelemetryHub;
use crate::storage::Storage;

/// Connects to OpenCode's native local SSE event bus (`/event`) when running,
/// delivering true zero-proxy, token-by-token streaming updates.
pub fn spawn_opencode_sse_listener(storage: Arc<Storage>, hub: Arc<TelemetryHub>) {
    tauri::async_runtime::spawn(async move {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .build()
            .unwrap_or_default();

        loop {
            let base_url = storage.get_settings().opencode_server_url;
            let trimmed = base_url.trim_end_matches('/');
            if trimmed.is_empty() {
                tokio::time::sleep(Duration::from_secs(10)).await;
                continue;
            }

            let sse_url = format!("{trimmed}/event");
            match client
                .get(&sse_url)
                .header("Accept", "text/event-stream")
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => {
                    tracing::info!("Connected to OpenCode native SSE stream at {sse_url}");
                    let mut stream = resp.bytes_stream();
                    let mut buf = String::new();

                    while let Some(chunk_res) = stream.next().await {
                        let Ok(chunk) = chunk_res else { break };
                        let text = String::from_utf8_lossy(&chunk);
                        buf.push_str(&text);

                        while let Some(pos) = buf.find('\n') {
                            let line = buf[..pos].trim().to_string();
                            buf.drain(..=pos);
                            if let Some(data) = line.strip_prefix("data:") {
                                let json_str = data.trim();
                                if !json_str.is_empty() && json_str != "[DONE]" {
                                    handle_opencode_sse_payload(json_str, &hub);
                                }
                            }
                        }
                    }
                    tracing::info!("OpenCode SSE stream disconnected, will retry");
                }
                _ => {
                    // OpenCode server not running; quietly poll every 8 seconds
                }
            }

            tokio::time::sleep(Duration::from_secs(8)).await;
        }
    });
}

fn handle_opencode_sse_payload(json_str: &str, hub: &Arc<TelemetryHub>) {
    let Ok(val) = serde_json::from_str::<Value>(json_str) else {
        return;
    };

    let ev_type = val
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let props = val
        .get("properties")
        .or_else(|| val.get("data"))
        .unwrap_or(&val);

    let session_id = props
        .get("sessionID")
        .or_else(|| props.get("session_id"))
        .or_else(|| props.pointer("/part/sessionID"))
        .or_else(|| props.pointer("/info/id"))
        .and_then(|v| v.as_str())
        .unwrap_or("opencode-live")
        .to_string();

    match ev_type {
        "message.part.updated" | "session.text.delta" => {
            let part = props.get("part").unwrap_or(props);
            let part_type = part.get("type").and_then(|v| v.as_str()).unwrap_or("text");
            let delta = props
                .get("delta")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());

            match part_type {
                "reasoning" | "thinking" => {
                    let mut ev =
                        AgentEvent::new(AgentKind::Opencode, session_id, EventKind::Thinking, "sse");
                    if let Some(d) = delta {
                        ev.is_delta = true;
                        ev.content = Some(d);
                    } else {
                        ev.content = part.get("text").and_then(|v| v.as_str()).map(|s| s.to_string());
                    }
                    if ev.content.is_some() {
                        hub.ingest(ev);
                    }
                }
                "tool" | "tool-invocation" => {
                    let tool_name = part
                        .get("tool")
                        .or_else(|| part.get("name"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("tool")
                        .to_string();
                    let status = part
                        .pointer("/state/status")
                        .and_then(|v| v.as_str())
                        .unwrap_or("running");
                    let kind = if status == "completed" || status == "error" {
                        EventKind::ToolEnd
                    } else {
                        EventKind::ToolStart
                    };
                    let mut ev = AgentEvent::new(AgentKind::Opencode, session_id, kind, "sse");
                    ev.tool_name = Some(tool_name);
                    ev.is_error = status == "error";
                    ev.content = part
                        .pointer("/state/input")
                        .or_else(|| part.pointer("/state/output"))
                        .map(|v| v.to_string());
                    hub.ingest(ev);
                }
                _ => {
                    let mut ev =
                        AgentEvent::new(AgentKind::Opencode, session_id, EventKind::Text, "sse");
                    if let Some(d) = delta {
                        ev.is_delta = true;
                        ev.content = Some(d);
                    } else {
                        ev.content = part.get("text").and_then(|v| v.as_str()).map(|s| s.to_string());
                    }
                    if ev.content.is_some() {
                        hub.ingest(ev);
                    }
                }
            }
        }
        "session.idle" | "session.completed" => {
            let ev = AgentEvent::new(AgentKind::Opencode, session_id, EventKind::SessionEnd, "sse");
            hub.ingest(ev);
        }
        "permission.updated" | "permission.asked" => {
            let mut ev =
                AgentEvent::new(AgentKind::Opencode, session_id, EventKind::ApprovalNeeded, "sse");
            ev.content = props
                .get("title")
                .or_else(|| props.get("message"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            hub.ingest(ev);
        }
        _ => {}
    }
}
