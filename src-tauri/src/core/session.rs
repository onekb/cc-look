use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, RwLock};

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::core::event::{
    AgentEvent, AppSettings, EventKind, HudCardSnapshot, SessionStatus, SessionSummary,
};
use crate::storage::Storage;

struct ActiveSessionState {
    summary: SessionSummary,
    card: HudCardSnapshot,
}

pub struct TelemetryHub {
    storage: Arc<Storage>,
    app: AppHandle,
    active: RwLock<HashMap<String, ActiveSessionState>>,
    aliases: RwLock<HashMap<String, String>>,
    hud_pinned: RwLock<bool>,
    /// Cross-source duplicate filter: `fingerprint -> last seen timestamp (ms)`.
    /// The same tool call / usage line can reach the hub from the live stream,
    /// the hook shim and the transcript watcher within seconds of each other.
    dedup: RwLock<HashMap<String, i64>>,
}

impl TelemetryHub {
    pub fn new(storage: Arc<Storage>, app: AppHandle) -> Arc<Self> {
        let hub = Arc::new(Self {
            storage,
            app,
            active: RwLock::new(HashMap::new()),
            aliases: RwLock::new(HashMap::new()),
            hud_pinned: RwLock::new(false),
            dedup: RwLock::new(HashMap::new()),
        });

        // Start background reaper to auto-hide finished HUD cards
        let hub_clone = Arc::clone(&hub);
        tauri::async_runtime::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(2));
            loop {
                interval.tick().await;
                hub_clone.reap_finished_cards();
            }
        });

        hub
    }

    pub fn set_hud_pinned(&self, pinned: bool) {
        if let Ok(mut guard) = self.hud_pinned.write() {
            *guard = pinned;
        }
        self.sync_hud_window();
    }

    pub fn get_active_cards(&self) -> Vec<HudCardSnapshot> {
        let guard = self.active.read().unwrap();
        let mut cards: Vec<HudCardSnapshot> = guard.values().map(|s| s.card.clone()).collect();
        cards.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        cards
    }

    pub fn active_count(&self) -> i64 {
        let guard = self.active.read().unwrap();
        guard
            .values()
            .filter(|s| {
                !matches!(
                    s.card.status,
                    SessionStatus::Completed | SessionStatus::Idle | SessionStatus::Error
                )
            })
            .count() as i64
    }

    pub fn dismiss_card(&self, session_id: &str) {
        {
            let mut guard = self.active.write().unwrap();
            guard.remove(session_id);
        }
        self.broadcast_hud();
        self.sync_hud_window();
    }

    pub fn ingest(&self, mut event: AgentEvent) {
        // Don't pop up an empty "New Session" HUD card on bare SessionStart before any prompt/action arrives
        if event.kind == EventKind::SessionStart {
            let already_active = self.active.read().unwrap().contains_key(&event.session_id);
            if !already_active {
                return;
            }
        }

        // Resolve dual-source session aliases so Hook events and Transcript events merge into ONE card
        let merged_ephemeral_id = self.canonicalize_session_id(&mut event);

        // Drop cross-source duplicates: with the Antigravity live stream online,
        // one tool call / usage line can arrive from three sources at once.
        if self.is_duplicate(&event) {
            return;
        }

        let settings = self.storage.get_settings();
        let project_name = event
            .project_dir
            .as_deref()
            .and_then(|p| Path::new(p).file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("workspace")
            .to_string();

        let mut should_notify_approval = None;
        let mut should_notify_complete = None;
        let should_persist_event = !event.is_delta;

        let summary_to_save: SessionSummary = {
            let mut guard = self.active.write().unwrap();

            // If we just upgraded an ephemeral `:live` card to a canonical transcript session ID,
            // absorb its project_dir / metadata and remove the duplicate card.
            let absorbed = merged_ephemeral_id.as_deref().and_then(|old_id| guard.remove(old_id));

            let entry = guard
                .entry(event.session_id.clone())
                .or_insert_with(|| ActiveSessionState {
                    summary: SessionSummary {
                        id: event.session_id.clone(),
                        agent: event.agent,
                        project_dir: event.project_dir.clone(),
                        project_name: project_name.clone(),
                        title: "New Session".to_string(),
                        status: SessionStatus::Thinking,
                        model: event.model.clone(),
                        input_tokens: 0,
                        output_tokens: 0,
                        cache_read_tokens: 0,
                        cache_write_tokens: 0,
                        tool_call_count: 0,
                        started_at: event.timestamp,
                        updated_at: event.timestamp,
                    },
                    card: HudCardSnapshot {
                        session_id: event.session_id.clone(),
                        agent: event.agent,
                        project_name: project_name.clone(),
                        title: "New Session".to_string(),
                        status: SessionStatus::Thinking,
                        model: event.model.clone(),
                        current_tool: None,
                        current_tool_input: None,
                        approval_message: None,
                        thinking_text: String::new(),
                        response_text: String::new(),
                        last_tool_result: None,
                        input_tokens: 0,
                        output_tokens: 0,
                        cache_read_tokens: 0,
                        started_at: event.timestamp,
                        updated_at: event.timestamp,
                        completed_at: None,
                        is_native_stream: event.is_delta,
                    },
                });

            if let Some(old_state) = absorbed {
                if entry.summary.project_dir.is_none() && old_state.summary.project_dir.is_some() {
                    entry.summary.project_dir = old_state.summary.project_dir;
                }
                if entry.card.project_name == "workspace" && old_state.card.project_name != "workspace" {
                    entry.summary.project_name = old_state.card.project_name.clone();
                    entry.card.project_name = old_state.card.project_name;
                }
                if entry.card.current_tool.is_none() {
                    entry.card.current_tool = old_state.card.current_tool;
                    entry.card.current_tool_input = old_state.card.current_tool_input;
                }
                entry.summary.tool_call_count =
                    entry.summary.tool_call_count.max(old_state.summary.tool_call_count);
            }

            if event.project_dir.is_some() {
                entry.summary.project_dir = event.project_dir.clone();
                if project_name != "workspace" {
                    entry.summary.project_name = project_name.clone();
                    entry.card.project_name = project_name.clone();
                }
            }
            if let Some(model) = &event.model {
                entry.summary.model = Some(model.clone());
                entry.card.model = Some(model.clone());
            }

            entry.summary.updated_at = event.timestamp;
            entry.card.updated_at = event.timestamp;
            if event.is_delta {
                entry.card.is_native_stream = true;
            }

            match event.kind {
                EventKind::SessionStart => {
                    entry.summary.status = SessionStatus::Thinking;
                    entry.card.status = SessionStatus::Thinking;
                    entry.card.completed_at = None;
                }
                EventKind::UserPrompt => {
                    let snippet = event
                        .content
                        .as_deref()
                        .map(|p| {
                            p.trim()
                                .lines()
                                .next()
                                .unwrap_or("New Session")
                                .chars()
                                .take(64)
                                .collect::<String>()
                        })
                        .unwrap_or_default();

                    // Only reset turn timer & buffers when this is genuinely a new prompt
                    // (not the duplicate UserPrompt echoed from the second source within a few seconds)
                    let is_same_turn_echo = !snippet.is_empty()
                        && entry.card.title == snippet
                        && (event.timestamp - entry.card.started_at).abs() < 15_000;

                    entry.summary.status = SessionStatus::Thinking;
                    entry.card.status = SessionStatus::Thinking;
                    entry.card.completed_at = None;
                    entry.card.approval_message = None;

                    if !is_same_turn_echo {
                        entry.card.started_at = event.timestamp;
                        entry.card.thinking_text.clear();
                        entry.card.response_text.clear();
                        entry.card.current_tool = None;
                        entry.card.current_tool_input = None;
                    }
                    if !snippet.is_empty() {
                        entry.summary.title = snippet.clone();
                        entry.card.title = snippet;
                    }
                }
                EventKind::Thinking => {
                    entry.summary.status = SessionStatus::Thinking;
                    entry.card.status = SessionStatus::Thinking;
                    entry.card.completed_at = None;
                    entry.card.approval_message = None;
                    if let Some(text) = &event.content {
                        if event.is_delta {
                            entry.card.thinking_text.push_str(text);
                        } else {
                            entry.card.thinking_text = text.clone();
                        }
                        trim_tail_chars(&mut entry.card.thinking_text, 4000);
                    }
                }
                EventKind::Text => {
                    entry.summary.status = SessionStatus::Responding;
                    entry.card.status = SessionStatus::Responding;
                    entry.card.completed_at = None;
                    entry.card.approval_message = None;
                    if let Some(text) = &event.content {
                        if event.is_delta {
                            entry.card.response_text.push_str(text);
                        } else {
                            entry.card.response_text = text.clone();
                        }
                        trim_tail_chars(&mut entry.card.response_text, 6000);
                    }
                }
                EventKind::ToolStart => {
                    entry.summary.status = SessionStatus::ToolRunning;
                    entry.summary.tool_call_count += 1;
                    entry.card.status = SessionStatus::ToolRunning;
                    entry.card.completed_at = None;
                    entry.card.approval_message = None;
                    entry.card.current_tool = event.tool_name.clone();
                    entry.card.current_tool_input = event.content.clone();
                }
                EventKind::ToolEnd => {
                    entry.summary.status = SessionStatus::Thinking;
                    entry.card.status = SessionStatus::Thinking;
                    entry.card.current_tool = None;
                    entry.card.current_tool_input = None;
                    entry.card.last_tool_result = event.content.as_ref().map(|c| {
                        let s: String = c.chars().take(320).collect();
                        s
                    });
                }
                EventKind::ApprovalNeeded => {
                    entry.summary.status = SessionStatus::WaitingApproval;
                    entry.card.status = SessionStatus::WaitingApproval;
                    entry.card.completed_at = None;
                    let msg = event
                        .content
                        .clone()
                        .or_else(|| event.tool_name.clone().map(|t| format!("等待授权执行 {t}")))
                        .unwrap_or_else(|| "需要你确认操作权限".to_string());
                    entry.card.approval_message = Some(msg.clone());
                    if settings.notify_on_approval {
                        should_notify_approval = Some((
                            format!("{} 需要授权", event.agent.display_name()),
                            format!("{} · {}", entry.card.project_name, msg),
                        ));
                    }
                }
                EventKind::Usage => {
                    if let Some(inp) = event.input_tokens {
                        entry.summary.input_tokens += inp;
                        entry.card.input_tokens = entry.summary.input_tokens;
                    }
                    if let Some(out) = event.output_tokens {
                        entry.summary.output_tokens += out;
                        entry.card.output_tokens = entry.summary.output_tokens;
                    }
                    if let Some(cr) = event.cache_read_tokens {
                        entry.summary.cache_read_tokens += cr;
                        entry.card.cache_read_tokens = entry.summary.cache_read_tokens;
                    }
                    if let Some(cw) = event.cache_write_tokens {
                        entry.summary.cache_write_tokens += cw;
                    }
                }
                EventKind::SessionEnd => {
                    entry.summary.status = SessionStatus::Completed;
                    entry.card.status = SessionStatus::Completed;
                    entry.card.current_tool = None;
                    entry.card.approval_message = None;
                    entry.card.completed_at = Some(event.timestamp);
                    if settings.notify_on_complete {
                        should_notify_complete = Some((
                            format!("{} 已完成", event.agent.display_name()),
                            format!("{} · {}", entry.card.project_name, entry.card.title),
                        ));
                    }
                }
                EventKind::Error => {
                    entry.summary.status = SessionStatus::Error;
                    entry.card.status = SessionStatus::Error;
                    entry.card.completed_at = Some(event.timestamp);
                    if let Some(msg) = &event.content {
                        entry.card.last_tool_result = Some(msg.clone());
                    }
                }
            }

            // Also pick up inline usage tokens attached to non-Usage events
            if event.kind != EventKind::Usage {
                if let Some(inp) = event.input_tokens {
                    entry.summary.input_tokens = entry.summary.input_tokens.max(inp);
                    entry.card.input_tokens = entry.summary.input_tokens;
                }
                if let Some(out) = event.output_tokens {
                    entry.summary.output_tokens = entry.summary.output_tokens.max(out);
                    entry.card.output_tokens = entry.summary.output_tokens;
                }
                if let Some(cr) = event.cache_read_tokens {
                    entry.summary.cache_read_tokens = entry.summary.cache_read_tokens.max(cr);
                    entry.card.cache_read_tokens = entry.summary.cache_read_tokens;
                }
            }

            entry.summary.clone()
        };

        // Broadcast to HUD & UI windows FIRST for zero-latency updates
        let _ = self.app.emit("telemetry:event", &event);
        self.broadcast_hud();
        self.sync_hud_window_with_settings(&settings);

        // Persist to SQLite asynchronously off the hot path
        let storage_bg = Arc::clone(&self.storage);
        let event_bg = event;
        tauri::async_runtime::spawn_blocking(move || {
            if let Some(old_id) = merged_ephemeral_id {
                let _ = storage_bg.delete_session(&old_id);
            }
            if let Err(e) = storage_bg.upsert_session(&summary_to_save) {
                tracing::warn!("upsert_session failed: {e}");
            }
            if should_persist_event {
                if let Err(e) = storage_bg.insert_event(&event_bg) {
                    tracing::warn!("insert_event failed: {e}");
                }
            }
        });

        // Native OS notifications (non-blocking)
        if let Some((title, body)) = should_notify_approval {
            let app_bg = self.app.clone();
            tauri::async_runtime::spawn(async move {
                let _ = app_bg.notification().builder().title(title).body(body).show();
            });
        }
        if let Some((title, body)) = should_notify_complete {
            let app_bg = self.app.clone();
            tauri::async_runtime::spawn(async move {
                let _ = app_bg.notification().builder().title(title).body(body).show();
            });
        }
    }

    /// True when an equivalent event was already ingested moments ago.
    ///
    /// Text/tool events dedupe within 3s, usage and session-end within 10s —
    /// long enough to collapse the live stream / hook / transcript triple, short
    /// enough to let a genuinely repeated tool call through.
    fn is_duplicate(&self, event: &AgentEvent) -> bool {
        let ttl_ms: i64 = match event.kind {
            EventKind::Usage | EventKind::SessionEnd => 10_000,
            _ => 3_000,
        };

        let key = format!(
            "{}|{}|{}|{}|{}|{}|{}|{}",
            event.agent.as_str(),
            event.session_id,
            event.kind.as_str(),
            event.tool_name.as_deref().unwrap_or(""),
            event.delta_key.as_deref().unwrap_or(""),
            content_fingerprint(event.content.as_deref().unwrap_or("")),
            event.input_tokens.unwrap_or(0),
            event.output_tokens.unwrap_or(0),
        );

        let now = event.timestamp;
        let mut guard = self.dedup.write().unwrap();
        if let Some(&seen_at) = guard.get(&key) {
            if now - seen_at < ttl_ms {
                return true;
            }
        }
        guard.insert(key, now);
        if guard.len() > 512 {
            guard.retain(|_, seen_at| now - *seen_at < 30_000);
        }
        false
    }

    fn canonicalize_session_id(&self, event: &mut AgentEvent) -> Option<String> {
        let is_live_fallback = event.session_id.ends_with(":live");

        // 1. Check existing alias map first
        if let Some(mapped) = self.aliases.read().unwrap().get(&event.session_id).cloned() {
            if self.active.read().unwrap().contains_key(&mapped) {
                event.session_id = mapped;
                return None;
            }
        }

        let active_guard = self.active.read().unwrap();

        // 2. If incoming event is a `:live` fallback (from a hook lacking conversation_id),
        //    bind it to the most recently active real session of the same agent.
        if is_live_fallback {
            let best_real = active_guard
                .values()
                .filter(|s| {
                    s.card.agent == event.agent
                        && !s.card.session_id.ends_with(":live")
                        && (event.timestamp - s.card.updated_at).abs() < 120_000
                })
                .max_by_key(|s| s.card.updated_at)
                .map(|s| s.card.session_id.clone());

            if let Some(real_id) = best_real {
                drop(active_guard);
                self.aliases
                    .write()
                    .unwrap()
                    .insert(event.session_id.clone(), real_id.clone());
                event.session_id = real_id;
                return None;
            }
            return None;
        }

        // 3. If incoming event has a real ID (e.g. from transcript), check whether an ephemeral
        //    `:live` session OR another session with the exact same recent UserPrompt exists.
        let mut duplicate_id: Option<String> = None;

        // 3a. Ephemeral `:live` for same agent
        if let Some(live_state) = active_guard.values().find(|s| {
            s.card.agent == event.agent
                && s.card.session_id.ends_with(":live")
                && (event.timestamp - s.card.updated_at).abs() < 60_000
        }) {
            duplicate_id = Some(live_state.card.session_id.clone());
        }

        // 3b. Same agent + identical UserPrompt within 20 seconds under a different session ID
        if duplicate_id.is_none() && event.kind == EventKind::UserPrompt {
            if let Some(prompt) = &event.content {
                let snippet: String = prompt
                    .trim()
                    .lines()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(64)
                    .collect();
                if !snippet.is_empty() {
                    if let Some(dup) = active_guard.values().find(|s| {
                        s.card.agent == event.agent
                            && s.card.session_id != event.session_id
                            && s.card.title == snippet
                            && (event.timestamp - s.card.updated_at).abs() < 20_000
                    }) {
                        // Prefer keeping the richer/older transcript session as canonical if the incoming is hook
                        if event.source == "hook" {
                            let canonical = dup.card.session_id.clone();
                            drop(active_guard);
                            self.aliases
                                .write()
                                .unwrap()
                                .insert(event.session_id.clone(), canonical.clone());
                            event.session_id = canonical;
                            return None;
                        } else {
                            duplicate_id = Some(dup.card.session_id.clone());
                        }
                    }
                }
            }
        }

        drop(active_guard);

        if let Some(old_id) = duplicate_id {
            self.aliases
                .write()
                .unwrap()
                .insert(old_id.clone(), event.session_id.clone());
            return Some(old_id);
        }

        None
    }

    fn reap_finished_cards(&self) {
        let settings = self.storage.get_settings();
        if *self.hud_pinned.read().unwrap() {
            return;
        }
        let now = chrono::Utc::now().timestamp_millis();
        let hide_ms = (settings.hud_auto_hide_seconds.max(2) as i64) * 1000;
        let stale_ms = 180_000_i64; // 3 minutes idle timeout

        let removed_any = {
            let mut guard = self.active.write().unwrap();
            let before = guard.len();
            guard.retain(|_, state| {
                if let Some(done_at) = state.card.completed_at {
                    now - done_at < hide_ms
                } else {
                    now - state.card.updated_at < stale_ms
                }
            });
            guard.len() != before
        };

        if removed_any {
            self.broadcast_hud();
            self.sync_hud_window_with_settings(&settings);
        }
    }

    pub fn broadcast_hud(&self) {
        let cards = self.get_active_cards();
        let _ = self.app.emit("telemetry:hud-update", &cards);
    }

    pub fn sync_hud_window(&self) {
        let settings = self.storage.get_settings();
        self.sync_hud_window_with_settings(&settings);
    }

    fn sync_hud_window_with_settings(&self, settings: &AppSettings) {
        let Some(hud_win) = self.app.get_webview_window("hud") else {
            return;
        };

        let cards_count = self.active.read().unwrap().len();
        let pinned = *self.hud_pinned.read().unwrap();

        if (settings.hud_enabled && cards_count > 0) || pinned {
            let desired_height = if cards_count == 0 {
                86.0
            } else {
                (cards_count as f64 * 224.0 + 16.0).clamp(210.0, 660.0)
            };
            let _ = hud_win.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
                404.0,
                desired_height,
            )));
            if !hud_win.is_visible().unwrap_or(false) {
                let _ = hud_win.show();
            }
        } else if hud_win.is_visible().unwrap_or(false) {
            let _ = hud_win.hide();
        }
    }
}

fn trim_tail_chars(s: &mut String, max_chars: usize) {
    let count = s.chars().count();
    if count > max_chars {
        let drop_n = count - max_chars;
        if let Some((idx, _)) = s.char_indices().nth(drop_n) {
            s.drain(..idx);
        }
    }
}

/// Cheap content fingerprint for the dedup window: length plus head and tail,
/// so two sources reporting the same payload collide without hashing.
fn content_fingerprint(content: &str) -> String {
    let chars: Vec<char> = content.chars().collect();
    let head: String = chars.iter().take(32).collect();
    let tail_start = chars.len().saturating_sub(32);
    let tail: String = chars[tail_start..].iter().collect();
    format!("{}#{head}#{tail}", chars.len())
}
