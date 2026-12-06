use std::net::SocketAddr;
use std::sync::Arc;

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};

use crate::adapters;
use crate::core::event::{AgentEvent, AgentKind};
use crate::core::session::TelemetryHub;

#[derive(Clone)]
struct ServerState {
    hub: Arc<TelemetryHub>,
}

pub fn spawn_ingest_server(port: u16, hub: Arc<TelemetryHub>) {
    tauri::async_runtime::spawn(async move {
        let state = ServerState { hub };
        let app = Router::new()
            .route("/health", get(health_handler))
            .route("/ingest/hook/{agent}", post(hook_no_event_handler))
            .route("/ingest/hook/{agent}/{event_name}", post(hook_handler))
            .route("/ingest/event", post(direct_event_handler))
            .with_state(state);

        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        match tokio::net::TcpListener::bind(addr).await {
            Ok(listener) => {
                tracing::info!("CC Look sidecar ingest server listening on http://{addr}");
                if let Err(e) = axum::serve(listener, app).await {
                    tracing::error!("Ingest server error: {e}");
                }
            }
            Err(e) => {
                tracing::error!("Failed to bind ingest server on {addr}: {e}");
            }
        }
    });
}

async fn health_handler(State(state): State<ServerState>) -> impl IntoResponse {
    Json(json!({
        "status": "ok",
        "service": "cc-look-v2",
        "mode": "sidecar-hooks-watcher",
        "activeSessions": state.hub.active_count(),
    }))
}

async fn hook_no_event_handler(
    State(state): State<ServerState>,
    Path(agent_raw): Path<String>,
    Json(payload): Json<Value>,
) -> impl IntoResponse {
    process_hook(&state.hub, &agent_raw, "auto", payload);
    (StatusCode::OK, Json(json!({})))
}

async fn hook_handler(
    State(state): State<ServerState>,
    Path((agent_raw, event_name)): Path<(String, String)>,
    Json(payload): Json<Value>,
) -> impl IntoResponse {
    process_hook(&state.hub, &agent_raw, &event_name, payload);
    (StatusCode::OK, Json(json!({})))
}

async fn direct_event_handler(
    State(state): State<ServerState>,
    Json(event): Json<AgentEvent>,
) -> impl IntoResponse {
    state.hub.ingest(event);
    (StatusCode::OK, Json(json!({ "ok": true })))
}

fn process_hook(hub: &Arc<TelemetryHub>, agent_raw: &str, event_name: &str, payload: Value) {
    let Some(agent) = AgentKind::from_str(agent_raw) else {
        tracing::warn!("Unknown agent in hook request: {agent_raw}");
        return;
    };

    let keys: Vec<&str> = payload
        .as_object()
        .map(|m| m.keys().map(|k| k.as_str()).collect())
        .unwrap_or_default();
    let events = adapters::parse_hook_payload(agent, event_name, &payload);
    tracing::info!(
        "Hook received: agent={} event={} keys={:?} -> {} normalized event(s)",
        agent.as_str(),
        event_name,
        keys,
        events.len()
    );
    for ev in events {
        hub.ingest(ev);
    }
}
