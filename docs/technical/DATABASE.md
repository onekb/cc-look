# CC Look v2 数据库设计

使用 `rusqlite`（内置静态编译 SQLite）并开启 **WAL 模式**（`PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON;`）。

数据库文件路径：`<app_data_dir>/cc-look-v2.db`。

## 表结构

### 1. `sessions`（会话摘要表）
用于列表页快速查询与统计聚合，不包含大体积事件正文：
- `id TEXT PRIMARY KEY`（格式如 `claude:<session_id>`, `codex:<file>`, `agy:<conv_id>`）
- `agent TEXT NOT NULL`
- `project_dir TEXT`, `project_name TEXT NOT NULL`
- `title TEXT NOT NULL`, `status TEXT NOT NULL`, `model TEXT`
- `input_tokens`, `output_tokens`, `cache_read_tokens`, `cache_write_tokens`, `tool_call_count`
- `started_at INTEGER NOT NULL`, `updated_at INTEGER NOT NULL`

### 2. `events`（结构化事件表）
按需在点击会话详情时加载，外键级联删除：
- `id TEXT PRIMARY KEY`
- `session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE`
- `agent TEXT NOT NULL`, `kind TEXT NOT NULL`
- `content TEXT`, `tool_name TEXT`, `tool_call_id TEXT`, `is_error INTEGER`
- `model TEXT`, `input_tokens`, `output_tokens`, `cache_read_tokens`, `cache_write_tokens`
- `source TEXT NOT NULL` (`hook` / `transcript` / `sse` / `agy-live` / `plugin` / `demo`)
- `timestamp INTEGER NOT NULL`
- 注：`isDelta = true` 的流式增量事件**不落库**（只经 `telemetry:event` 推给前端），所以表里没有 `delta_key` 列；落盘后的完整文本由 `transcript` / `hook` 源补齐。

### 3. `settings`（键值配置表）
- `key TEXT PRIMARY KEY`
- `value TEXT NOT NULL`（JSON 序列化的 `AppSettings`）

## 自动清理机制
应用启动及修改 `logRetentionDays` 时会自动执行 `DELETE FROM sessions WHERE updated_at < cutoff`（级联清理 `events`）。
