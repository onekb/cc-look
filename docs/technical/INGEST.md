# CC Look v2 无代理采集引擎与 Adapter 设计

## 1. 四大旁路采集源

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

### 1.4 Antigravity LS 实时流 / 「外挂注入」 (`src-tauri/src/ingest/antigravity_live.rs`)
直连 Antigravity `language_server` 进程在 loopback 上暴露的 **Connect-RPC** 服务，订阅与 IDE 渲染同源的会话状态流，从而在正文生成的**当下**拿到文本，而不是等 `transcript.jsonl` 按步落盘。

**发现与鉴权**
- `~/.gemini/antigravity/daemon/hub_<httpPort>.json`（`hub_%d.json`，每个 LS 实例一个，多窗口=多 hub）：
  `{ pid, httpsPort, httpPort, lsVersion, csrfToken }`，0600 权限。
- 请求头 `x-antigravity-csrf-token: <csrfToken>`；地址 `http://127.0.0.1:<httpPort>`（`httpsPort` 为 TLS 口）。
- 设置项 `antigravityLsAddress` 可手动覆盖，留空则自动发现。

**两种编码并存**（`src-tauri/src/ingest/connect_client.rs`，手搓 5 字节 envelope，未引入 `tonic`/`prost`）
- 流式 RPC（`StreamAgentStateUpdates` 等）：`Content-Type: application/connect+json`，请求/响应均为 `1 flag + 4 BE length + payload` 信封。
- REST 风格 RPC（`SearchConversations` / `GetConversationMetadata` / `GetAvailableModels` / `GetAllCascadeTrajectories`）：plain `application/json`，发信封会返回 `415`。

**订阅策略**（supervisor 每 3s 一轮）
1. `GetAllCascadeTrajectories` 取全部会话的 `status`（`CASCADE_RUN_STATUS_RUNNING` / `IDLE`）与 `lastModifiedTime`；
2. 「运行中」或「30 分钟内更新过」的会话进入订阅集合，按运行中优先 + 时间倒序，封顶 **20 路**；
3. 每路一个 task 订阅 `StreamAgentStateUpdates {"conversationId"}`，断线按 1s→2s→5s 退避重连，令牌每次重连重新读取（覆盖 LS 重启与 token 轮转）；
4. 退出集合（不再运行且超过窗口）即 cancel。

**流字段 → `AgentEvent` 映射**（`source = "agy-live"`，会话键 `agy:<conversationId>`，与 hooks / transcript 同键归并）

| 流字段 | EventKind | `isDelta` |
|-------|-----------|-----------|
| `steps[].userInput.userResponse` | `UserPrompt` | false |
| `plannerResponse.response` / `modifiedResponse`（逐步变长） | `Text` | **true**（按 `messageId` 切尾增量；非前缀则整段替换） |
| `plannerResponse.thinking` / `thought*` | `Thinking` | **true** |
| `plannerResponse.toolCalls[]`（`id`/`name`/`argumentsJson`） | `ToolStart` | false（`update_focus`→Thinking，`update_steps`→丢弃） |
| 工具执行步骤（`CORTEX_STEP_TYPE_RUN_COMMAND` 等，`metadata.toolCall.id` 回指同一次调用） | `ToolEnd` | false |
| `metadata.modelUsage`（token 为字符串） | `Usage` | false |
| `status` RUNNING→IDLE 或 `executorMetadatasUpdate.terminationReason` | `SessionEnd` | false |

**实测粒度**：服务端按 chunk 推送，约 **~100 字符 / ~180ms** 一批（与 IDE 渲染同源，因此是"跟屏幕同步"而非"比屏幕快"）。`AgentEvent.deltaKey`（= `messageId`）为将来接 token 级通道预留，生产者换、模型与前端零改动。

**重放与幂等**：重连（或 CC Look 重启）时服务端会把整条 trajectory **重放**一遍。因此流事件的 `AgentEvent.id` 是**确定性**的 `agy-event:<session>:<stepIndex>:<kind>[:<messageId|callId>]`，配合 `events` 表的 `INSERT OR IGNORE`，重放只会撞上已有主键而被忽略（实测连续两次重启后事件数不变）。`text` / `thinking` 的 chunk 增量始终标 `isDelta = true`，不落库，最终文本由 transcript 源补齐。

**降级**：Antigravity 未运行、令牌失效或字段变更时，该源静默失败，Hooks + transcript 照常工作；`AdapterStatus.liveStream*` 暴露端点、订阅数与最近错误。

> 注意：此路线依赖**未公开**的本地接口（discovery 文件、方法名、字段名均由二进制探测得出），Antigravity 升级后可能变化——映射层因此全部采用多键容忍写法。

## 2. 首批支持的五大 Agent Adapter

| Agent | 配置文件 | Hook 方式 | 会话监听 / 实时流 |
|-------|---------|-----------|------------------|
| **Claude Code** | `~/.claude/settings.json` | 原生 `http` Webhook | `~/.claude/projects/**/*.jsonl` |
| **Codex CLI** | `~/.codex/hooks.json` | `cclook-hook codex ...` | `~/.codex/sessions/**/*.jsonl` |
| **Antigravity** | `~/.gemini/config/hooks.json` | `cclook-hook antigravity ...` | `~/.gemini/antigravity/brain/**/transcript.jsonl` + **LS 实时流**（`daemon/hub_*.json` → `StreamAgentStateUpdates`，逐字） |
| **ZCode** | `~/.zcode/hooks.json` | `cclook-hook zcode ...` | `~/.zcode/sessions/**/*.jsonl` |
| **OpenCode** | `~/.config/opencode/plugins/cc-look.ts` | 官方 TS Plugin | 原生 SSE `/event` + Plugin（真·逐字流式） |

所有配置文件写入前都会自动创建 `.json.cclook.bak` 备份，且安装/卸载完全幂等，只增删带 CC Look 标识的条目。
