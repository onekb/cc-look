# CC Look v2 无代理采集引擎与 Adapter 设计

## 1. 三大旁路采集源

### 1.1 本地旁路 HTTP 接收器 (`src-tauri/src/ingest/server.rs`)
- 默认监听 `127.0.0.1:5055`（可在设置修改），**不做任何流量代理或转发**。
- 接口：
  - `GET /health`：健康检查与活跃会话数
  - `POST /ingest/hook/{agent}/{event_name}`：接收 Claude Code 原生 HTTP Hook 或 `cclook-hook` 上报的 JSON
  - `POST /ingest/event`：直接接收标准 `AgentEvent`（供 OpenCode 插件或第三方集成使用）

### 1.2 超轻 Hook 转发器 (`src-tauri/src/bin/cclook-hook.rs`)
- 仅使用 Rust 标准库 (`std::net::TcpStream`)，冷启动 **< 3ms**。
- 读取 `stdin` JSON，带 250ms 连接/写入超时发送给本地接收器。
- **永远输出 `{}` 并以退出码 `0` 结束**，即使 CC Look 未运行也绝不阻塞或中断 Agent。

### 1.3 原生增量文件监听 (`src-tauri/src/ingest/watcher.rs`)
- 启动时对已存在的 `.jsonl` 文件记录文件尾偏移量（`byte_offset`），避免把历史旧日志误当成实时事件弹出。
- 收到文件修改通知后仅 `seek` 到上次偏移处读取新增完整行，交给对应 `AgentAdapter::parse_transcript_line` 解析。

## 2. 首批支持的五大 Agent Adapter

| Agent | 配置文件 | Hook 方式 | 会话监听 / 实时流 |
|-------|---------|-----------|------------------|
| **Claude Code** | `~/.claude/settings.json` | 原生 `http` Webhook | `~/.claude/projects/**/*.jsonl` |
| **Codex CLI** | `~/.codex/hooks.json` | `cclook-hook codex ...` | `~/.codex/sessions/**/*.jsonl` |
| **Antigravity** | `~/.gemini/config/hooks.json` | `cclook-hook antigravity ...` | `~/.gemini/antigravity/brain/**/transcript.jsonl` |
| **ZCode** | `~/.zcode/hooks.json` | `cclook-hook zcode ...` | `~/.zcode/sessions/**/*.jsonl` |
| **OpenCode** | `~/.config/opencode/plugins/cc-look.ts` | 官方 TS Plugin | 原生 SSE `/event` + Plugin（真·逐字流式） |

所有配置文件写入前都会自动创建 `.json.cclook.bak` 备份，且安装/卸载完全幂等，只增删带 CC Look 标识的条目。
