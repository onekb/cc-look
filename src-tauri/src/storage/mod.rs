use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use chrono::{Duration, TimeZone, Utc};
use rusqlite::{params, Connection, OptionalExtension};

use crate::core::event::{
    AgentBreakdown, AgentEvent, AgentKind, AppSettings, DailyMetric, DashboardStats, EventKind,
    SessionDetail, SessionStatus, SessionSummary,
};

pub struct Storage {
    conn: Mutex<Connection>,
    db_path: PathBuf,
}

impl Storage {
    pub fn new(app_data_dir: PathBuf) -> Result<Self, String> {
        fs::create_dir_all(&app_data_dir)
            .map_err(|e| format!("Failed to create app data dir: {e}"))?;
        let db_path = app_data_dir.join("cc-look-v2.db");
        let conn = Connection::open(&db_path)
            .map_err(|e| format!("Failed to open sqlite db: {e}"))?;

        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;
            PRAGMA busy_timeout = 5000;

            CREATE TABLE IF NOT EXISTS sessions (
                id TEXT PRIMARY KEY,
                agent TEXT NOT NULL,
                project_dir TEXT,
                project_name TEXT NOT NULL,
                title TEXT NOT NULL,
                status TEXT NOT NULL,
                model TEXT,
                input_tokens INTEGER NOT NULL DEFAULT 0,
                output_tokens INTEGER NOT NULL DEFAULT 0,
                cache_read_tokens INTEGER NOT NULL DEFAULT 0,
                cache_write_tokens INTEGER NOT NULL DEFAULT 0,
                tool_call_count INTEGER NOT NULL DEFAULT 0,
                started_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS events (
                id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL,
                agent TEXT NOT NULL,
                kind TEXT NOT NULL,
                content TEXT,
                tool_name TEXT,
                tool_call_id TEXT,
                is_error INTEGER NOT NULL DEFAULT 0,
                model TEXT,
                input_tokens INTEGER,
                output_tokens INTEGER,
                cache_read_tokens INTEGER,
                cache_write_tokens INTEGER,
                source TEXT NOT NULL,
                timestamp INTEGER NOT NULL,
                FOREIGN KEY (session_id) REFERENCES sessions(id) ON DELETE CASCADE
            );

            CREATE INDEX IF NOT EXISTS idx_sessions_updated_at ON sessions(updated_at DESC);
            CREATE INDEX IF NOT EXISTS idx_sessions_agent ON sessions(agent);
            CREATE INDEX IF NOT EXISTS idx_events_session_ts ON events(session_id, timestamp ASC);
            CREATE INDEX IF NOT EXISTS idx_events_timestamp ON events(timestamp DESC);

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            ",
        )
        .map_err(|e| format!("Failed to initialize schema: {e}"))?;

        let storage = Self {
            conn: Mutex::new(conn),
            db_path,
        };

        // Ensure default settings exist
        let _ = storage.get_settings();
        Ok(storage)
    }

    pub fn get_settings(&self) -> AppSettings {
        let conn = self.conn.lock().unwrap();
        let raw: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'app_settings'",
                [],
                |row| row.get(0),
            )
            .optional()
            .unwrap_or(None);

        if let Some(json) = raw {
            if let Ok(parsed) = serde_json::from_str::<AppSettings>(&json) {
                return parsed;
            }
        }

        let defaults = AppSettings::default();
        if let Ok(serialized) = serde_json::to_string(&defaults) {
            let _ = conn.execute(
                "INSERT OR REPLACE INTO settings (key, value) VALUES ('app_settings', ?1)",
                params![serialized],
            );
        }
        defaults
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<AppSettings, String> {
        let conn = self.conn.lock().unwrap();
        let serialized =
            serde_json::to_string(settings).map_err(|e| format!("Serialize error: {e}"))?;
        conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('app_settings', ?1)",
            params![serialized],
        )
        .map_err(|e| format!("Save settings error: {e}"))?;
        Ok(settings.clone())
    }

    pub fn upsert_session(&self, summary: &SessionSummary) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "
            INSERT INTO sessions (
                id, agent, project_dir, project_name, title, status, model,
                input_tokens, output_tokens, cache_read_tokens, cache_write_tokens,
                tool_call_count, started_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
            ON CONFLICT(id) DO UPDATE SET
                project_dir = COALESCE(excluded.project_dir, sessions.project_dir),
                project_name = CASE WHEN excluded.project_name != '' AND excluded.project_name != 'workspace' THEN excluded.project_name ELSE sessions.project_name END,
                title = CASE WHEN excluded.title != '' AND excluded.title != 'New Session' THEN excluded.title ELSE sessions.title END,
                status = excluded.status,
                model = COALESCE(excluded.model, sessions.model),
                input_tokens = MAX(sessions.input_tokens, excluded.input_tokens),
                output_tokens = MAX(sessions.output_tokens, excluded.output_tokens),
                cache_read_tokens = MAX(sessions.cache_read_tokens, excluded.cache_read_tokens),
                cache_write_tokens = MAX(sessions.cache_write_tokens, excluded.cache_write_tokens),
                tool_call_count = MAX(sessions.tool_call_count, excluded.tool_call_count),
                updated_at = MAX(sessions.updated_at, excluded.updated_at)
            ",
            params![
                summary.id,
                summary.agent.as_str(),
                summary.project_dir,
                summary.project_name,
                summary.title,
                summary.status.as_str(),
                summary.model,
                summary.input_tokens,
                summary.output_tokens,
                summary.cache_read_tokens,
                summary.cache_write_tokens,
                summary.tool_call_count,
                summary.started_at,
                summary.updated_at,
            ],
        )
        .map_err(|e| format!("Upsert session error: {e}"))?;
        Ok(())
    }

    pub fn insert_event(&self, event: &AgentEvent) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "
            INSERT OR IGNORE INTO events (
                id, session_id, agent, kind, content, tool_name, tool_call_id,
                is_error, model, input_tokens, output_tokens, cache_read_tokens,
                cache_write_tokens, source, timestamp
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
            ",
            params![
                event.id,
                event.session_id,
                event.agent.as_str(),
                event.kind.as_str(),
                event.content,
                event.tool_name,
                event.tool_call_id,
                if event.is_error { 1 } else { 0 },
                event.model,
                event.input_tokens,
                event.output_tokens,
                event.cache_read_tokens,
                event.cache_write_tokens,
                event.source,
                event.timestamp,
            ],
        )
        .map_err(|e| format!("Insert event error: {e}"))?;
        Ok(())
    }

    pub fn list_sessions(
        &self,
        agent_filter: Option<AgentKind>,
        search: Option<String>,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<SessionSummary>, String> {
        let conn = self.conn.lock().unwrap();
        let mut sql = String::from(
            "SELECT id, agent, project_dir, project_name, title, status, model,
                    input_tokens, output_tokens, cache_read_tokens, cache_write_tokens,
                    tool_call_count, started_at, updated_at
             FROM sessions WHERE 1=1",
        );

        let mut bind_values: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(agent) = agent_filter {
            sql.push_str(" AND agent = ?");
            bind_values.push(rusqlite::types::Value::Text(agent.as_str().to_string()));
        }
        if let Some(q) = search {
            let trimmed = q.trim();
            if !trimmed.is_empty() {
                sql.push_str(" AND (title LIKE ? OR project_name LIKE ? OR model LIKE ?)");
                let pattern = format!("%{trimmed}%");
                bind_values.push(rusqlite::types::Value::Text(pattern.clone()));
                bind_values.push(rusqlite::types::Value::Text(pattern.clone()));
                bind_values.push(rusqlite::types::Value::Text(pattern));
            }
        }
        sql.push_str(" ORDER BY updated_at DESC LIMIT ? OFFSET ?");
        bind_values.push(rusqlite::types::Value::Integer(limit));
        bind_values.push(rusqlite::types::Value::Integer(offset));

        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| format!("Prepare list_sessions error: {e}"))?;

        let rows = stmt
            .query_map(rusqlite::params_from_iter(bind_values), |row| {
                let agent_str: String = row.get(1)?;
                let status_str: String = row.get(5)?;
                Ok(SessionSummary {
                    id: row.get(0)?,
                    agent: AgentKind::from_str(&agent_str).unwrap_or(AgentKind::ClaudeCode),
                    project_dir: row.get(2)?,
                    project_name: row.get(3)?,
                    title: row.get(4)?,
                    status: SessionStatus::from_str(&status_str),
                    model: row.get(6)?,
                    input_tokens: row.get(7)?,
                    output_tokens: row.get(8)?,
                    cache_read_tokens: row.get(9)?,
                    cache_write_tokens: row.get(10)?,
                    tool_call_count: row.get(11)?,
                    started_at: row.get(12)?,
                    updated_at: row.get(13)?,
                })
            })
            .map_err(|e| format!("Query list_sessions error: {e}"))?;

        let mut list = Vec::new();
        for item in rows.flatten() {
            list.push(item);
        }
        Ok(list)
    }

    pub fn get_session_detail(&self, session_id: &str) -> Result<Option<SessionDetail>, String> {
        let conn = self.conn.lock().unwrap();
        let summary: Option<SessionSummary> = conn
            .query_row(
                "SELECT id, agent, project_dir, project_name, title, status, model,
                        input_tokens, output_tokens, cache_read_tokens, cache_write_tokens,
                        tool_call_count, started_at, updated_at
                 FROM sessions WHERE id = ?1",
                params![session_id],
                |row| {
                    let agent_str: String = row.get(1)?;
                    let status_str: String = row.get(5)?;
                    Ok(SessionSummary {
                        id: row.get(0)?,
                        agent: AgentKind::from_str(&agent_str).unwrap_or(AgentKind::ClaudeCode),
                        project_dir: row.get(2)?,
                        project_name: row.get(3)?,
                        title: row.get(4)?,
                        status: SessionStatus::from_str(&status_str),
                        model: row.get(6)?,
                        input_tokens: row.get(7)?,
                        output_tokens: row.get(8)?,
                        cache_read_tokens: row.get(9)?,
                        cache_write_tokens: row.get(10)?,
                        tool_call_count: row.get(11)?,
                        started_at: row.get(12)?,
                        updated_at: row.get(13)?,
                    })
                },
            )
            .optional()
            .map_err(|e| format!("Get session error: {e}"))?;

        let Some(summary) = summary else {
            return Ok(None);
        };

        let mut stmt = conn
            .prepare(
                "SELECT id, session_id, agent, kind, content, tool_name, tool_call_id,
                        is_error, model, input_tokens, output_tokens, cache_read_tokens,
                        cache_write_tokens, source, timestamp
                 FROM events WHERE session_id = ?1 ORDER BY timestamp ASC LIMIT 500",
            )
            .map_err(|e| format!("Prepare events error: {e}"))?;

        let rows = stmt
            .query_map(params![session_id], |row| {
                let agent_str: String = row.get(2)?;
                let kind_str: String = row.get(3)?;
                let is_err: i64 = row.get(7)?;
                Ok(AgentEvent {
                    id: row.get(0)?,
                    session_id: row.get(1)?,
                    agent: AgentKind::from_str(&agent_str).unwrap_or(AgentKind::ClaudeCode),
                    project_dir: summary.project_dir.clone(),
                    kind: EventKind::from_str(&kind_str),
                    content: row.get(4)?,
                    tool_name: row.get(5)?,
                    tool_call_id: row.get(6)?,
                    is_delta: false,
                    delta_key: None,
                    is_error: is_err != 0,
                    model: row.get(8)?,
                    input_tokens: row.get(9)?,
                    output_tokens: row.get(10)?,
                    cache_read_tokens: row.get(11)?,
                    cache_write_tokens: row.get(12)?,
                    source: row.get(13)?,
                    timestamp: row.get(14)?,
                })
            })
            .map_err(|e| format!("Query events error: {e}"))?;

        let mut events = Vec::new();
        for ev in rows.flatten() {
            events.push(ev);
        }

        Ok(Some(SessionDetail { summary, events }))
    }

    pub fn delete_session(&self, session_id: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM sessions WHERE id = ?1", params![session_id])
            .map_err(|e| format!("Delete session error: {e}"))?;
        Ok(())
    }

    pub fn clear_all_sessions(&self) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        conn.execute_batch("DELETE FROM events; DELETE FROM sessions; VACUUM;")
            .map_err(|e| format!("Clear sessions error: {e}"))?;
        Ok(())
    }

    pub fn prune_old_sessions(&self, retention_days: i64) -> Result<usize, String> {
        if retention_days <= 0 {
            return Ok(0);
        }
        let cutoff = (Utc::now() - Duration::days(retention_days)).timestamp_millis();
        let conn = self.conn.lock().unwrap();
        let deleted = conn
            .execute("DELETE FROM sessions WHERE updated_at < ?1", params![cutoff])
            .map_err(|e| format!("Prune error: {e}"))?;
        Ok(deleted)
    }

    pub fn get_dashboard_stats(&self, active_sessions: i64) -> Result<DashboardStats, String> {
        let conn = self.conn.lock().unwrap();

        let (total_sessions, total_input, total_output, total_cache, total_tools): (
            i64,
            i64,
            i64,
            i64,
            i64,
        ) = conn
            .query_row(
                "SELECT COUNT(*),
                        COALESCE(SUM(input_tokens), 0),
                        COALESCE(SUM(output_tokens), 0),
                        COALESCE(SUM(cache_read_tokens), 0),
                        COALESCE(SUM(tool_call_count), 0)
                 FROM sessions",
                [],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .unwrap_or((0, 0, 0, 0, 0));

        let mut by_agent_stmt = conn
            .prepare(
                "SELECT agent, COUNT(*), COALESCE(SUM(input_tokens), 0),
                        COALESCE(SUM(output_tokens), 0), COALESCE(SUM(cache_read_tokens), 0),
                        COALESCE(SUM(tool_call_count), 0)
                 FROM sessions GROUP BY agent",
            )
            .map_err(|e| format!("Prepare by_agent error: {e}"))?;

        let by_agent = by_agent_stmt
            .query_map([], |row| {
                let agent_str: String = row.get(0)?;
                Ok(AgentBreakdown {
                    agent: AgentKind::from_str(&agent_str).unwrap_or(AgentKind::ClaudeCode),
                    sessions: row.get(1)?,
                    input_tokens: row.get(2)?,
                    output_tokens: row.get(3)?,
                    cache_read_tokens: row.get(4)?,
                    tool_calls: row.get(5)?,
                })
            })
            .map_err(|e| format!("Query by_agent error: {e}"))?
            .flatten()
            .collect();

        // Last 7 days daily breakdown
        let seven_days_ago = (Utc::now() - Duration::days(6)).timestamp_millis();
        let mut daily_stmt = conn
            .prepare(
                "SELECT started_at, input_tokens, output_tokens, tool_call_count
                 FROM sessions WHERE started_at >= ?1",
            )
            .map_err(|e| format!("Prepare daily error: {e}"))?;

        let mut daily_map: std::collections::BTreeMap<String, DailyMetric> =
            std::collections::BTreeMap::new();
        for offset in (0..7).rev() {
            let day = (Utc::now() - Duration::days(offset))
                .format("%m-%d")
                .to_string();
            daily_map.insert(
                day.clone(),
                DailyMetric {
                    date: day,
                    sessions: 0,
                    input_tokens: 0,
                    output_tokens: 0,
                    tool_calls: 0,
                },
            );
        }

        let daily_rows = daily_stmt
            .query_map(params![seven_days_ago], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            })
            .map_err(|e| format!("Query daily error: {e}"))?;

        for row in daily_rows.flatten() {
            if let Some(dt) = Utc.timestamp_millis_opt(row.0).single() {
                let key = dt.format("%m-%d").to_string();
                if let Some(metric) = daily_map.get_mut(&key) {
                    metric.sessions += 1;
                    metric.input_tokens += row.1;
                    metric.output_tokens += row.2;
                    metric.tool_calls += row.3;
                }
            }
        }

        let db_size_bytes = fs::metadata(&self.db_path).map(|m| m.len()).unwrap_or(0);

        Ok(DashboardStats {
            total_sessions,
            active_sessions,
            total_input_tokens: total_input,
            total_output_tokens: total_output,
            total_cache_read_tokens: total_cache,
            total_tool_calls: total_tools,
            db_size_bytes,
            by_agent,
            daily: daily_map.into_values().collect(),
        })
    }
}
