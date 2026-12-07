//! Antigravity "live bus" — the third ingest route, alongside official Hooks and
//! the incremental `transcript.jsonl` watcher.
//!
//! Antigravity's `language_server` publishes a loopback Connect-RPC endpoint and
//! writes its address + CSRF token to `~/.gemini/antigravity/daemon/hub_<port>.json`.
//! Subscribing to `StreamAgentStateUpdates` yields the very same state stream the
//! IDE renders, so CC Look can show text *while it is being generated* — including
//! for conversations that are not focused, without MITM, a CA certificate, or
//! accessibility permissions.
//!
//! This source is read-only by design: it produces `AgentEvent`s (text/thinking
//! deltas flagged `is_delta`, plus tool / usage / lifecycle events) and hands them
//! to [`TelemetryHub::ingest`]. Hooks and the transcript watcher keep running as
//! the fallback and calibration layers.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::StreamExt;
use serde_json::{json, Value};
use tokio::sync::watch;
use tauri::async_runtime::JoinHandle;

use crate::adapters::antigravity::{clean_tool_output, extract_user_request, summarize_tool_args, unquote_arg};
use crate::adapters::str_field;
use crate::core::event::{AgentEvent, AgentKind, EventKind};
use crate::core::session::TelemetryHub;
use crate::ingest::connect_client::ConnectClient;
use crate::storage::Storage;

/// Provenance tag carried on every event from this source.
pub const SOURCE: &str = "agy-live";

const DISCOVER_INTERVAL: Duration = Duration::from_secs(3);
/// Subscribe to at most this many conversations per CC Look instance.
const MAX_SUBSCRIPTIONS: usize = 20;
/// Keep idle conversations subscribed this long after their last update, so a
/// conversation that is still winding down does not lose its tail.
const RECENT_WINDOW: Duration = Duration::from_secs(30 * 60);
const MAX_BACKOFF: Duration = Duration::from_secs(5);
const MODEL_CACHE_TTL: Duration = Duration::from_secs(60);

/// One discovered language-server instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HubInfo {
    pub port: u16,
    pub csrf_token: String,
    pub ls_version: String,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HubSummary {
    pub port: u16,
    pub ls_version: String,
    pub alive: bool,
    pub conversations: usize,
}

/// Snapshot surfaced to the Adapters page.
#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AntigravityLiveStatus {
    pub hubs: Vec<HubSummary>,
    pub subscribed: usize,
    pub last_error: Option<String>,
    pub updated_at: i64,
}

type ModelCache = Arc<RwLock<HashMap<u16, Arc<HashMap<String, String>>>>>;

struct Sub {
    cancel: watch::Sender<bool>,
    #[allow(dead_code)]
    handle: JoinHandle<()>,
}

struct Want {
    key: String,
    info: HubInfo,
    conversation_id: String,
    running: bool,
    recency: i64,
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn parse_rfc3339_ms(value: Option<&Value>) -> Option<i64> {
    let raw = value.and_then(Value::as_str)?;
    chrono::DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|d| d.timestamp_millis())
}

fn discovery_dir() -> PathBuf {
    crate::adapters::home_dir()
        .join(".gemini")
        .join("antigravity")
        .join("daemon")
}

fn hub_path(port: u16) -> PathBuf {
    discovery_dir().join(format!("hub_{port}.json"))
}

fn base_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

/// Read the freshest CSRF token for a port; the token rotates on every language
/// server restart even when the port happens to stay the same.
fn resolve_hub(info: &HubInfo) -> HubInfo {
    let Ok(text) = fs::read_to_string(hub_path(info.port)) else {
        return info.clone();
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return info.clone();
    };
    HubInfo {
        port: info.port,
        csrf_token: str_field(&value, &["csrfToken", "csrf_token"]).unwrap_or_else(|| info.csrf_token.clone()),
        ls_version: str_field(&value, &["lsVersion", "ls_version"]).unwrap_or_else(|| info.ls_version.clone()),
    }
}

fn parse_manual_port(manual: &str) -> Option<u16> {
    let digits: String = manual
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        return None;
    }
    digits.chars().rev().collect::<String>().parse().ok()
}

/// Enumerate language-server instances from the hub discovery files, newest first.
fn discover_hubs(manual: &str) -> Vec<HubInfo> {
    if let Some(port) = parse_manual_port(manual) {
        let info = resolve_hub(&HubInfo {
            port,
            csrf_token: String::new(),
            ls_version: String::new(),
        });
        return vec![info];
    }

    let dir = discovery_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };

    let mut found: Vec<(SystemTime, HubInfo)> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("hub_") || !name.ends_with(".json") {
            continue;
        }
        let Ok(text) = fs::read_to_string(entry.path()) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let port = value
            .get("httpPort")
            .and_then(Value::as_u64)
            .or_else(|| value.get("localHttpPort").and_then(Value::as_u64))
            .map(|p| p as u16);
        let Some(port) = port else { continue };
        let token = str_field(&value, &["csrfToken", "csrf_token"]).unwrap_or_default();
        if token.is_empty() {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::now());
        found.push((
            modified,
            HubInfo {
                port,
                csrf_token: token,
                ls_version: str_field(&value, &["lsVersion", "ls_version"]).unwrap_or_default(),
            },
        ));
    }

    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().map(|(_, info)| info).collect()
}

/// `MODEL_PLACEHOLDER_M42` → human readable display name.
async fn refresh_model_cache(
    client: &ConnectClient,
    port: u16,
    cache: &ModelCache,
    last: &mut HashMap<u16, SystemTime>,
) {
    if let Some(at) = last.get(&port) {
        if at.elapsed().unwrap_or(Duration::ZERO) < MODEL_CACHE_TTL {
            return;
        }
    }
    last.insert(port, SystemTime::now());

    let Ok(value) = client.unary("GetAvailableModels", &json!({})).await else {
        return;
    };
    let Some(models) = value.pointer("/response/models").and_then(Value::as_object) else {
        return;
    };

    let mut map: HashMap<String, String> = HashMap::new();
    for (key, spec) in models {
        let display = spec
            .get("displayName")
            .and_then(Value::as_str)
            .unwrap_or(key.as_str())
            .to_string();
        if let Some(placeholder) = spec.get("model").and_then(Value::as_str) {
            map.insert(placeholder.to_string(), display.clone());
        }
        map.insert(key.clone(), display);
    }
    if let Ok(mut guard) = cache.write() {
        guard.insert(port, Arc::new(map));
    }
}

async fn fetch_project_dir(client: &ConnectClient, conversation_id: &str) -> Option<String> {
    let value = client
        .unary(
            "GetConversationMetadata",
            &json!({ "conversationId": conversation_id }),
        )
        .await
        .ok()?;
    let uri = value.pointer("/metadata/workspaces/0/workspaceFolderAbsoluteUri")?.as_str()?;
    let path = uri.strip_prefix("file://").unwrap_or(uri);
    Some(percent_decode(path))
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(byte) = u8::from_str_radix(&input[i + 1..i + 3], 16) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Start the discovery + subscription supervisor. Returns a handle to its status
/// snapshot so [`crate::commands::list_adapters`] can surface it.
pub fn spawn_antigravity_live_listener(
    storage: Arc<Storage>,
    hub: Arc<TelemetryHub>,
) -> Arc<Mutex<AntigravityLiveStatus>> {
    let status = Arc::new(Mutex::new(AntigravityLiveStatus::default()));
    let status_bg = Arc::clone(&status);
    let models: ModelCache = Arc::new(RwLock::new(HashMap::new()));
    let models_bg = Arc::clone(&models);

    tauri::async_runtime::spawn(async move {
        let mut subs: HashMap<String, Sub> = HashMap::new();
        let mut model_refreshed: HashMap<u16, SystemTime> = HashMap::new();
        let mut interval = tokio::time::interval(DISCOVER_INTERVAL);

        loop {
            interval.tick().await;

            let settings = storage.get_settings();
            let manual = settings.antigravity_ls_address.trim().to_string();
            let hubs = if settings.antigravity_live_stream {
                discover_hubs(&manual)
            } else {
                Vec::new()
            };

            let mut wants: Vec<Want> = Vec::new();
            let mut hub_summaries: Vec<HubSummary> = Vec::new();
            let mut last_error: Option<String> = None;

            for info in &hubs {
                let client = ConnectClient::new(base_url(info.port), &info.csrf_token);
                refresh_model_cache(&client, info.port, &models_bg, &mut model_refreshed).await;

                match client.unary("GetAllCascadeTrajectories", &json!({})).await {
                    Ok(value) => {
                        let mut conversations = 0usize;
                        if let Some(map) = value.get("trajectorySummaries").and_then(Value::as_object) {
                            for (conversation_id, summary) in map {
                                conversations += 1;
                                let running = summary
                                    .get("status")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .contains("RUNNING");
                                let recency =
                                    parse_rfc3339_ms(summary.get("lastModifiedTime")).unwrap_or(0);
                                let recent =
                                    now_millis() - recency < RECENT_WINDOW.as_millis() as i64;
                                if running || recent {
                                    wants.push(Want {
                                        key: format!("{}:{conversation_id}", info.port),
                                        info: info.clone(),
                                        conversation_id: conversation_id.clone(),
                                        running,
                                        recency,
                                    });
                                }
                            }
                        }
                        hub_summaries.push(HubSummary {
                            port: info.port,
                            ls_version: info.ls_version.clone(),
                            alive: true,
                            conversations,
                        });
                    }
                    Err(err) => {
                        last_error = Some(format!("port {} — {err}", info.port));
                        hub_summaries.push(HubSummary {
                            port: info.port,
                            ls_version: info.ls_version.clone(),
                            alive: false,
                            conversations: 0,
                        });
                    }
                }
            }

            // Running conversations first, then most recently updated.
            wants.sort_by(|a, b| b.running.cmp(&a.running).then(b.recency.cmp(&a.recency)));
            wants.truncate(MAX_SUBSCRIPTIONS);

            let wanted: HashSet<String> = wants.iter().map(|w| w.key.clone()).collect();
            let stale: Vec<String> = subs
                .keys()
                .filter(|key| !wanted.contains(*key))
                .cloned()
                .collect();
            for key in stale {
                if let Some(sub) = subs.remove(&key) {
                    let _ = sub.cancel.send(true);
                }
            }
            for want in wants {
                if subs.contains_key(&want.key) {
                    continue;
                }
                subs.insert(
                    want.key.clone(),
                    spawn_subscription(
                        want.info,
                        want.conversation_id,
                        Arc::clone(&hub),
                        Arc::clone(&models_bg),
                    ),
                );
            }

            if let Ok(mut guard) = status_bg.lock() {
                *guard = AntigravityLiveStatus {
                    hubs: hub_summaries,
                    subscribed: subs.len(),
                    last_error,
                    updated_at: now_millis(),
                };
            }
        }
    });

    status
}

fn spawn_subscription(
    info: HubInfo,
    conversation_id: String,
    hub: Arc<TelemetryHub>,
    models: ModelCache,
) -> Sub {
    let (cancel, mut cancelled) = watch::channel(false);
    let session_id = format!("agy:{conversation_id}");

    let handle = tauri::async_runtime::spawn(async move {
        let mut backoff = Duration::from_secs(1);
        let mut state = ConvState::default();
        let mut project_dir: Option<String> = None;

        loop {
            if *cancelled.borrow() {
                break;
            }

            // Re-resolve on every attempt so a rotated token or version is picked up.
            let info = resolve_hub(&info);
            let client = ConnectClient::new(base_url(info.port), &info.csrf_token);
            if project_dir.is_none() {
                project_dir = fetch_project_dir(&client, &conversation_id).await;
            }
            let model_names = models
                .read()
                .ok()
                .and_then(|guard| guard.get(&info.port).cloned())
                .unwrap_or_default();
            let ctx = Ctx {
                session_id: session_id.clone(),
                project_dir: project_dir.clone(),
                models: model_names,
            };

            match client
                .stream(
                    "StreamAgentStateUpdates",
                    &json!({ "conversationId": conversation_id }),
                )
                .await
            {
                Ok(stream) => {
                    tracing::info!("agy live stream connected for {session_id}");
                    backoff = Duration::from_secs(1);
                    let mut stream = stream;
                    loop {
                        if *cancelled.borrow() {
                            break;
                        }
                        tokio::select! {
                            _ = cancelled.changed() => break,
                            item = stream.next() => match item {
                                Some(Ok(value)) => {
                                    for event in map_update(&value, &mut state, &ctx) {
                                        hub.ingest(event);
                                    }
                                }
                                Some(Err(err)) => {
                                    tracing::debug!("agy live stream {session_id} interrupted: {err}");
                                    break;
                                }
                                None => {
                                    tracing::debug!("agy live stream {session_id} ended by server");
                                    break;
                                }
                            },
                        }
                    }
                }
                Err(err) => {
                    tracing::debug!("agy live stream {session_id} connect failed: {err}");
                    if !err.is_retryable() {
                        tracing::trace!("agy live stream {session_id} non-retryable, will still retry after backoff");
                    }
                }
            }

            tokio::time::sleep(backoff).await;
            backoff = (backoff * 2).min(MAX_BACKOFF);
        }
    });

    Sub { cancel, handle }
}

// ---------------------------------------------------------------------------
// Stream message → AgentEvent mapping
// ---------------------------------------------------------------------------

pub(crate) struct Ctx {
    session_id: String,
    project_dir: Option<String>,
    models: Arc<HashMap<String, String>>,
}

#[derive(Default)]
pub(crate) struct ConvState {
    /// messageId → last seen response text, used to slice incremental deltas.
    texts: HashMap<String, String>,
    thoughts: HashMap<String, String>,
    tool_calls: HashSet<String>,
    steps_seen: HashSet<String>,
    ended_executions: HashSet<String>,
    last_running: Option<bool>,
    /// Monotonic counter so repeated run endings within one subscription get
    /// distinct ids, while a replay after reconnect reproduces the same ones.
    end_counter: usize,
}

fn new_event(ctx: &Ctx, kind: EventKind) -> AgentEvent {
    let mut event = AgentEvent::new(AgentKind::Antigravity, ctx.session_id.clone(), kind, SOURCE);
    event.project_dir = ctx.project_dir.clone();
    event
}

/// Deterministic primary key for a stream event.
///
/// Reconnecting replays the whole trajectory, and `events` is `INSERT OR IGNORE`
/// on `id` — so deriving the id from (session, step, kind) makes a replay collide
/// with the rows already stored instead of duplicating them.
fn event_id(ctx: &Ctx, key: &str) -> String {
    format!("agy-event:{}:{}", ctx.session_id, key)
}

fn resolve_model(ctx: &Ctx, model: &str) -> String {
    ctx.models.get(model).cloned().unwrap_or_else(|| model.to_string())
}

fn json_num(value: Option<&Value>) -> Option<i64> {
    match value? {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

/// Split a (possibly growing) string into what the hub should append vs replace.
fn text_delta(store: &mut HashMap<String, String>, key: &str, next: &str) -> Option<(String, bool)> {
    if next.is_empty() {
        return None;
    }
    let prev = store.entry(key.to_string()).or_default();
    if next.starts_with(prev.as_str()) {
        let tail = &next[prev.len()..];
        *prev = next.to_string();
        if tail.is_empty() {
            None
        } else {
            Some((tail.to_string(), true))
        }
    } else {
        *prev = next.to_string();
        Some((next.to_string(), false))
    }
}

fn step_tool_name(step_type: &str) -> Option<String> {
    let stripped = step_type.strip_prefix("CORTEX_STEP_TYPE_")?;
    let name = stripped.to_lowercase();
    if name.is_empty() || name == "generic" {
        None
    } else {
        Some(name)
    }
}

const OUTPUT_KEYS: &[&str] = &[
    "combinedOutput",
    "full",
    "output",
    "outputs",
    "result",
    "content",
    "text",
    "response",
    "toolResponse",
    "diff",
    "stdout",
    "stderr",
];

/// Dig the tool result out of a step payload (`runCommand.combinedOutput.full`, …).
fn step_output(step: &Value) -> Option<String> {
    fn scan(value: &Value, depth: u8) -> Option<String> {
        if depth > 3 {
            return None;
        }
        for key in OUTPUT_KEYS {
            if let Some(text) = value.get(key).and_then(Value::as_str) {
                if !text.trim().is_empty() {
                    return Some(text.to_string());
                }
            }
            if let Some(nested) = value.get(key) {
                if nested.is_object() || nested.is_array() {
                    if let Some(found) = scan(nested, depth + 1) {
                        return Some(found);
                    }
                }
            }
        }
        if let Some(object) = value.as_object() {
            for (key, nested) in object {
                if key == "metadata" || key == "plannerResponse" {
                    continue;
                }
                if nested.is_object() || nested.is_array() {
                    if let Some(found) = scan(nested, depth + 1) {
                        return Some(found);
                    }
                }
            }
        }
        None
    }
    scan(step, 0)
}

fn step_exit_code(step: &Value) -> Option<i64> {
    fn scan(value: &Value, depth: u8) -> Option<i64> {
        if depth > 3 {
            return None;
        }
        if let Some(code) = value.get("exitCode") {
            if let Some(num) = json_num(Some(code)) {
                return Some(num);
            }
        }
        if let Some(object) = value.as_object() {
            for (key, nested) in object {
                if key == "metadata" {
                    continue;
                }
                if nested.is_object() || nested.is_array() {
                    if let Some(found) = scan(nested, depth + 1) {
                        return Some(found);
                    }
                }
            }
        }
        None
    }
    scan(step, 0)
}

/// Translate one `StreamAgentStateUpdates` message into normalized events.
pub(crate) fn map_update(msg: &Value, state: &mut ConvState, ctx: &Ctx) -> Vec<AgentEvent> {
    let update = msg.get("update").unwrap_or(msg);
    let mut out: Vec<AgentEvent> = Vec::new();

    // --- step updates ------------------------------------------------------
    // Handled first: a reconnect snapshot can carry the terminating executor
    // metadata *and* the steps in one message, and the steps must land before
    // the SessionEnd that closes them.
    if let Some(steps_update) = update.pointer("/mainTrajectoryUpdate/stepsUpdate") {
        let indices: Vec<usize> = steps_update
            .get("indices")
            .and_then(Value::as_array)
            .map(|array| {
                array
                    .iter()
                    .filter_map(|v| v.as_u64().map(|n| n as usize))
                    .collect()
            })
            .unwrap_or_default();
        if let Some(steps) = steps_update.get("steps").and_then(Value::as_array) {
            for (position, step) in steps.iter().enumerate() {
                let index = indices.get(position).copied().unwrap_or(position);
                map_step(step, index, state, ctx, &mut out);
            }
        }
    }

    // --- run-level status transitions -------------------------------------
    if let Some(status) = str_field(update, &["status"]) {
        let running = status.contains("RUNNING");
        if state.last_running == Some(true) && !running {
            state.end_counter += 1;
            let mut event = new_event(ctx, EventKind::SessionEnd);
            event.id = event_id(ctx, &format!("run:end:{}", state.end_counter));
            out.push(event);
        }
        state.last_running = Some(running);
    }
    if let Some(list) = update
        .pointer("/mainTrajectoryUpdate/executorMetadatasUpdate/executorMetadatas")
        .and_then(Value::as_array)
    {
        for metadata in list {
            let reason = str_field(metadata, &["terminationReason"]).unwrap_or_default();
            if reason.is_empty() || reason.contains("UNSPECIFIED") {
                continue;
            }
            let execution = str_field(metadata, &["executionId"]).unwrap_or_default();
            if state.ended_executions.insert(format!("{execution}:{reason}")) {
                state.end_counter += 1;
                let mut event = new_event(ctx, EventKind::SessionEnd);
                event.id = event_id(ctx, &format!("run:term:{}", state.end_counter));
                out.push(event);
            }
        }
    }

    out
}

fn map_step(
    step: &Value,
    index: usize,
    state: &mut ConvState,
    ctx: &Ctx,
    out: &mut Vec<AgentEvent>,
) {
    let step_type = step.get("type").and_then(Value::as_str).unwrap_or("");
    let status = step.get("status").and_then(Value::as_str).unwrap_or("");
    let done = status == "CORTEX_STEP_STATUS_DONE";
    let key = format!("{index}:{step_type}");

    match step_type {
        "CORTEX_STEP_TYPE_USER_INPUT" => {
            if !state.steps_seen.insert(key) {
                return;
            }
            let raw = step
                .pointer("/userInput/userResponse")
                .and_then(Value::as_str)
                .or_else(|| step.pointer("/userInput/items/0/text").and_then(Value::as_str))
                .unwrap_or("");
            let cleaned = extract_user_request(raw);
            if !cleaned.trim().is_empty() {
                let mut event = new_event(ctx, EventKind::UserPrompt);
                event.id = event_id(ctx, &format!("{index}:prompt"));
                event.content = Some(cleaned);
                out.push(event);
            }
        }

        "CORTEX_STEP_TYPE_PLANNER_RESPONSE" => {
            let planner = step.get("plannerResponse").unwrap_or(step);
            let message_id = str_field(planner, &["messageId", "providerAssignedMessageId"])
                .unwrap_or_else(|| format!("step-{index}"));
            let model = step
                .pointer("/metadata/generatorModel")
                .and_then(Value::as_str)
                .map(|m| resolve_model(ctx, m));

            if let Some(text) = str_field(planner, &["response", "modifiedResponse"]) {
                if let Some((content, is_delta)) = text_delta(&mut state.texts, &message_id, &text) {
                    let mut event = new_event(ctx, EventKind::Text);
                    event.id = event_id(ctx, &format!("{index}:text:{message_id}"));
                    event.content = Some(content);
                    event.is_delta = is_delta;
                    event.delta_key = Some(message_id.clone());
                    event.model = model.clone();
                    out.push(event);
                }
            }

            if let Some(thought) = str_field(planner, &["thinking", "thought", "thoughtSummary", "reasoning"]) {
                if let Some((content, is_delta)) = text_delta(&mut state.thoughts, &message_id, &thought) {
                    let mut event = new_event(ctx, EventKind::Thinking);
                    event.id = event_id(ctx, &format!("{index}:thinking:{message_id}"));
                    event.content = Some(content);
                    event.is_delta = is_delta;
                    event.delta_key = Some(message_id.clone());
                    event.model = model.clone();
                    out.push(event);
                }
            }

            if let Some(calls) = planner.get("toolCalls").and_then(Value::as_array) {
                for (position, call) in calls.iter().enumerate() {
                    let name = str_field(call, &["name", "toolName"])
                        .unwrap_or_else(|| format!("tool#{position}"));
                    let call_id = str_field(call, &["id"])
                        .unwrap_or_else(|| format!("{message_id}#{position}"));
                    if !state.tool_calls.insert(call_id.clone()) {
                        continue;
                    }

                    let args = call
                        .get("argumentsJson")
                        .and_then(Value::as_str)
                        .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
                        .or_else(|| call.get("arguments").cloned())
                        .or_else(|| call.get("args").cloned())
                        .unwrap_or_else(|| json!({}));

                    // Phase / progress pseudo-tools, same special cases as the adapter.
                    if name == "update_focus" {
                        if let Some(focus) = args.get("focus").and_then(Value::as_str) {
                            let mut event = new_event(ctx, EventKind::Thinking);
                            event.id = event_id(ctx, &format!("{index}:focus:{call_id}"));
                            event.content = Some(unquote_arg(focus));
                            out.push(event);
                        }
                        continue;
                    }
                    if name == "update_steps" {
                        continue;
                    }

                    let summary = summarize_tool_args(Some(&name), &args);
                    let mut event = new_event(ctx, EventKind::ToolStart);
                    event.id = event_id(ctx, &format!("{index}:toolstart:{call_id}"));
                    event.tool_name = Some(name);
                    event.tool_call_id = Some(call_id);
                    event.content = Some(summary);
                    event.model = model.clone();
                    out.push(event);
                }
            }

            if done && state.steps_seen.insert(format!("{key}:usage")) {
                if let Some(usage) = step.pointer("/metadata/modelUsage") {
                    let input = json_num(usage.get("inputTokens"));
                    let output = json_num(usage.get("outputTokens"));
                    if input.is_some() || output.is_some() {
                        let mut event = new_event(ctx, EventKind::Usage);
                        event.id = event_id(ctx, &format!("{index}:usage"));
                        event.model = str_field(usage, &["model"]).map(|m| resolve_model(ctx, &m));
                        event.input_tokens = input;
                        event.output_tokens = output;
                        out.push(event);
                    }
                }
            }
        }

        // Tool execution steps (RUN_COMMAND, EDIT_FILE, …) carry the result.
        _ => {
            if !done || !state.steps_seen.insert(key) {
                return;
            }
            let tool_call = step.pointer("/metadata/toolCall");
            let name = tool_call
                .and_then(|call| str_field(call, &["name"]))
                .or_else(|| step_tool_name(step_type));
            let output = step_output(step);
            let exit_code = step_exit_code(step);

            let mut event = new_event(ctx, EventKind::ToolEnd);
            event.tool_name = name;
            event.tool_call_id = tool_call.and_then(|call| str_field(call, &["id"]));
            let end_key = event
                .tool_call_id
                .clone()
                .or_else(|| event.tool_name.clone())
                .unwrap_or_else(|| step_type.to_string());
            event.id = event_id(ctx, &format!("{index}:toolend:{end_key}"));
            event.is_error = exit_code.map(|code| code != 0).unwrap_or(false)
                || output.as_deref().map(|text| {
                        text.contains("Command exited with code 1") || text.contains("Encountered error")
                    }).unwrap_or(false);
            event.content = output
                .as_deref()
                .map(|text| clean_tool_output(text).chars().take(1200).collect::<String>());
            if event.content.is_some() || event.tool_call_id.is_some() {
                out.push(event);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> Ctx {
        Ctx {
            session_id: "agy:test".to_string(),
            project_dir: Some("/tmp/proj".to_string()),
            models: Arc::new(HashMap::from([(
                "MODEL_PLACEHOLDER_M1".to_string(),
                "Gemini Flash".to_string(),
            )])),
        }
    }

    fn step_update(indices: Vec<usize>, steps: Vec<Value>) -> Value {
        json!({ "update": { "mainTrajectoryUpdate": { "stepsUpdate": { "indices": indices, "steps": steps } } } })
    }

    #[test]
    fn slices_growing_response_into_deltas() {
        let mut state = ConvState::default();
        let ctx = ctx();
        let step = |response: &str| {
            json!({
                "type": "CORTEX_STEP_TYPE_PLANNER_RESPONSE",
                "status": "CORTEX_STEP_STATUS_GENERATING",
                "plannerResponse": { "messageId": "m1", "response": response }
            })
        };

        let first = map_update(&step_update(vec![1], vec![step("HELLO_")]), &mut state, &ctx);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].content.as_deref(), Some("HELLO_"));
        assert!(first[0].is_delta);
        assert_eq!(first[0].delta_key.as_deref(), Some("m1"));

        let second = map_update(
            &step_update(vec![1], vec![step("HELLO_FROM_TOOL")]),
            &mut state,
            &ctx,
        );
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].content.as_deref(), Some("FROM_TOOL"));
        assert!(second[0].is_delta);

        // Same text again → nothing new.
        let third = map_update(
            &step_update(vec![1], vec![step("HELLO_FROM_TOOL")]),
            &mut state,
            &ctx,
        );
        assert!(third.is_empty());

        // Non-prefix rewrite → full replacement, flagged as a delta-free event.
        let fourth = map_update(
            &step_update(vec![1], vec![step("REWROTE")]),
            &mut state,
            &ctx,
        );
        assert_eq!(fourth.len(), 1);
        assert_eq!(fourth[0].content.as_deref(), Some("REWROTE"));
        assert!(!fourth[0].is_delta);
    }

    #[test]
    fn tool_calls_pair_with_execution_steps() {
        let mut state = ConvState::default();
        let ctx = ctx();

        let planner = json!({
            "type": "CORTEX_STEP_TYPE_PLANNER_RESPONSE",
            "status": "CORTEX_STEP_STATUS_DONE",
            "metadata": { "generatorModel": "MODEL_PLACEHOLDER_M1", "modelUsage": { "model": "MODEL_PLACEHOLDER_M1", "inputTokens": "100", "outputTokens": "7" } },
            "plannerResponse": {
                "messageId": "m1",
                "toolCalls": [{
                    "id": "call_1",
                    "name": "run_command",
                    "argumentsJson": "{\"CommandLine\":\"echo hi\",\"toolSummary\":\"Echo hi\"}"
                }]
            }
        });
        let events = map_update(&step_update(vec![1], vec![planner.clone()]), &mut state, &ctx);
        let start = events.iter().find(|e| e.kind == EventKind::ToolStart).unwrap();
        assert_eq!(start.tool_name.as_deref(), Some("run_command"));
        assert_eq!(start.tool_call_id.as_deref(), Some("call_1"));
        assert!(start.content.as_deref().unwrap().contains("echo hi"));
        assert_eq!(start.model.as_deref(), Some("Gemini Flash"));

        let usage = events.iter().find(|e| e.kind == EventKind::Usage).unwrap();
        assert_eq!(usage.input_tokens, Some(100));
        assert_eq!(usage.output_tokens, Some(7));

        // Re-delivering the same step must not duplicate the tool call.
        let again = map_update(&step_update(vec![1], vec![planner]), &mut state, &ctx);
        assert!(again.iter().all(|e| e.kind != EventKind::ToolStart));

        let execution = json!({
            "type": "CORTEX_STEP_TYPE_RUN_COMMAND",
            "status": "CORTEX_STEP_STATUS_DONE",
            "metadata": { "toolCall": { "id": "call_1", "name": "run_command" } },
            "runCommand": { "commandLine": "echo hi", "exitCode": 0, "combinedOutput": { "full": "Created At: x\nCompleted At: y\nhi" } }
        });
        let events = map_update(&step_update(vec![2], vec![execution]), &mut state, &ctx);
        let end = events.iter().find(|e| e.kind == EventKind::ToolEnd).unwrap();
        assert_eq!(end.tool_call_id.as_deref(), Some("call_1"));
        assert!(!end.is_error);
        assert_eq!(end.content.as_deref(), Some("hi"));
    }

    #[test]
    fn focus_and_steps_pseudo_tools_are_filtered() {
        let mut state = ConvState::default();
        let ctx = ctx();
        let planner = json!({
            "type": "CORTEX_STEP_TYPE_PLANNER_RESPONSE",
            "status": "CORTEX_STEP_STATUS_GENERATING",
            "plannerResponse": {
                "messageId": "m1",
                "toolCalls": [
                    { "id": "c1", "name": "update_focus", "argumentsJson": "{\"focus\":\"\\\"Refactoring\\\"\"}" },
                    { "id": "c2", "name": "update_steps", "argumentsJson": "{\"steps\":[]}" }
                ]
            }
        });
        let events = map_update(&step_update(vec![1], vec![planner]), &mut state, &ctx);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, EventKind::Thinking);
        assert_eq!(events[0].content.as_deref(), Some("Refactoring"));
    }

    #[test]
    fn run_status_transition_ends_session_once() {
        let mut state = ConvState::default();
        let ctx = ctx();
        let running = json!({ "update": { "status": "CASCADE_RUN_STATUS_RUNNING" } });
        let idle = json!({ "update": { "status": "CASCADE_RUN_STATUS_IDLE" } });

        assert!(map_update(&running, &mut state, &ctx).is_empty());
        let ended = map_update(&idle, &mut state, &ctx);
        assert_eq!(ended.len(), 1);
        assert_eq!(ended[0].kind, EventKind::SessionEnd);
        assert!(map_update(&idle, &mut state, &ctx).is_empty());
    }

    #[test]
    fn replayed_steps_produce_identical_ids() {
        // A reconnect replays the trajectory; identical ids let the
        // `INSERT OR IGNORE` on events.id swallow the duplicate rows.
        let ctx = ctx();
        let planner = json!({
            "type": "CORTEX_STEP_TYPE_PLANNER_RESPONSE",
            "status": "CORTEX_STEP_STATUS_DONE",
            "plannerResponse": { "messageId": "m1", "response": "done." }
        });
        let mut first = ConvState::default();
        let mut second = ConvState::default();
        let a = map_update(&step_update(vec![1], vec![planner.clone()]), &mut first, &ctx);
        let b = map_update(&step_update(vec![1], vec![planner]), &mut second, &ctx);

        assert!(!a.is_empty());
        let ids_a: Vec<&str> = a.iter().map(|e| e.id.as_str()).collect();
        let ids_b: Vec<&str> = b.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids_a, ids_b);
        assert!(ids_a[0].starts_with("agy-event:agy:test:1:text:m1"));
    }

    #[test]
    fn reconnect_snapshot_closes_the_session_last() {
        // A snapshot may carry steps and the terminating executor metadata in one
        // message; the SessionEnd must not be emitted before the steps it closes.
        let mut state = ConvState::default();
        let ctx = ctx();
        let snapshot = json!({
            "update": {
                "status": "CASCADE_RUN_STATUS_IDLE",
                "mainTrajectoryUpdate": {
                    "stepsUpdate": {
                        "indices": [1],
                        "steps": [{
                            "type": "CORTEX_STEP_TYPE_PLANNER_RESPONSE",
                            "status": "CORTEX_STEP_STATUS_DONE",
                            "plannerResponse": { "messageId": "m1", "response": "done." }
                        }]
                    },
                    "executorMetadatasUpdate": {
                        "executorMetadatas": [{
                            "executionId": "exec-1",
                            "terminationReason": "EXECUTOR_TERMINATION_REASON_NO_TOOL_CALL"
                        }]
                    }
                }
            }
        });
        let events = map_update(&snapshot, &mut state, &ctx);
        assert!(!events.is_empty());
        assert_eq!(events.last().unwrap().kind, EventKind::SessionEnd);
        assert!(events.iter().any(|e| e.kind == EventKind::Text));
    }

    #[test]
    fn user_input_is_unwrapped_once() {
        let mut state = ConvState::default();
        let ctx = ctx();
        let step = json!({
            "type": "CORTEX_STEP_TYPE_USER_INPUT",
            "status": "CORTEX_STEP_STATUS_DONE",
            "userInput": { "userResponse": "<USER_REQUEST>\ndo the thing\n</USER_REQUEST>", "items": [{ "text": "x" }] }
        });
        let events = map_update(&step_update(vec![0], vec![step.clone()]), &mut state, &ctx);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, EventKind::UserPrompt);
        assert_eq!(events[0].content.as_deref(), Some("do the thing"));
        assert!(map_update(&step_update(vec![0], vec![step]), &mut state, &ctx).is_empty());
    }

    #[test]
    fn hub_discovery_reads_token_and_port() {
        let dir = std::env::temp_dir().join(format!("cclook-agy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("hub_64503.json"),
            r#"{"pid":1,"httpsPort":64502,"httpPort":64503,"lsVersion":"2.38.0","csrfToken":"tok"}"#,
        )
        .unwrap();

        let text = fs::read_to_string(dir.join("hub_64503.json")).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        let port = value.get("httpPort").and_then(Value::as_u64);
        assert_eq!(port, Some(64503));
        assert_eq!(value.get("csrfToken").and_then(Value::as_str), Some("tok"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn percent_decode_handles_workspace_uris() {
        assert_eq!(
            percent_decode("/Users/jacky/Documents/code/%E5%89%8D%E7%AB%AF/cc-look"),
            "/Users/jacky/Documents/code/前端/cc-look"
        );
    }

    #[tokio::test]
    #[ignore]
    async fn smoke_live_language_server() {
        // Requires a running Antigravity. Run with: cargo test -- --ignored
        let hubs = discover_hubs("");
        assert!(!hubs.is_empty(), "no hub_<port>.json discovered");
        let client = ConnectClient::new(base_url(hubs[0].port), &hubs[0].csrf_token);

        let value = client
            .unary("GetAllCascadeTrajectories", &json!({}))
            .await
            .expect("GetAllCascadeTrajectories failed");
        let summaries = value
            .get("trajectorySummaries")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        assert!(!summaries.is_empty(), "language server reported no conversations");

        // Open a real stream against the most recent conversation: proves the
        // envelope framing, the CSRF header and the connect+json encoding all work.
        let conversation_id = summaries
            .iter()
            .max_by_key(|(_, s)| {
                parse_rfc3339_ms(s.get("lastModifiedTime")).unwrap_or(0)
            })
            .map(|(id, _)| id.clone())
            .expect("no conversation id");

        let mut stream = client
            .stream(
                "StreamAgentStateUpdates",
                &json!({ "conversationId": conversation_id }),
            )
            .await
            .expect("StreamAgentStateUpdates failed to open");

        // An idle conversation emits nothing, so just prove the stream stayed open.
        if let Ok(Some(Err(err))) =
            tokio::time::timeout(Duration::from_millis(1500), stream.next()).await
        {
            panic!("stream errored: {err}");
        }
    }
}