# CC Look v2 架构设计

## 1. 设计理念（从 v1 代理模式到 v2 零代理模式）

CC Look v2 彻底放弃了 v1 的 HTTPS MITM 代理与自签名 CA 证书路线，改用**纯旁路、零网络侵入**的多源采集架构：

1. **官方 Hooks（毫秒级生命周期状态）**：通过各 Agent 官方 `hooks.json` / `settings.json` 推送 `SessionStart`、`UserPromptSubmit`、`PreToolUse`、`PostToolUse`、`PermissionRequest`、`Stop` 等事件。
2. **本地会话增量监听（File Watcher）**：使用 Rust `notify` crate + 按文件 `byte_offset` 增量读取 JSONL，补齐完整 Thinking、正文回答、工具输出与 Token / Cache 指标。
3. **原生事件流（OpenCode SSE / Plugin）**：直连 OpenCode 官方 Plugin Event Bus 与本地 `/event` SSE 流，实现零代理真·逐字流式。
4. **Antigravity LS 实时流（外挂注入）**：直连 Antigravity `language_server` 在 loopback 上的 Connect-RPC 服务（地址与 CSRF 令牌来自 `~/.gemini/antigravity/daemon/hub_*.json`），订阅 `StreamAgentStateUpdates`，拿到与 IDE 渲染同源的会话状态流——**后台会话也能逐字**，无需 MITM / CA 证书 / 辅助功能权限。详见 `docs/technical/INGEST.md` §1.4。

## 2. 技术栈

| 层次 | 选型 | 说明 |
|------|------|------|
| 桌面框架 | Tauri v2 | 系统原生 WebView，常驻内存 ~40MB，内置托盘、通知、开机自启 |
| 核心引擎 | Rust (`tokio` + `axum` + `notify`) | 高性能异步旁路服务与跨平台原生文件监听 |
| Hook 转发器 | `cclook-hook` (纯 stdlib Rust CLI) | < 3ms 冷启动，读 stdin 转发到本地端口，永不阻塞 Agent |
| 数据存储 | SQLite (`rusqlite` bundled + WAL) | 支持并发读写、列表摘要/详情分离、按天数自动清理 |
| 前端界面 | React 19 + TypeScript + Vite 6 + TailwindCSS v4 + Zustand v5 | 双入口架构（主控制台 `index.html` + 透明桌面浮窗 `hud.html`） |

## 3. 目录结构

```text
cc-look/
├── index.html                        # 主控制台入口
├── hud.html                          # 桌面流式 HUD 浮窗入口
├── src/                              # React 19 前端
│   ├── types/telemetry.ts            # 前后端对齐的数据类型与视觉元数据
│   ├── lib/api.ts                    # Tauri invoke / listen 封装
│   ├── stores/telemetry.ts           # 全局 Zustand 状态与根级事件订阅
│   ├── components/                   # AgentBadge, TimelineView, TypewriterText 等可复用组件
│   └── windows/
│       ├── main/                     # 主控制台（LiveMonitor / Adapters / Analytics / Settings）
│       └── hud/                      # 桌面浮窗（HudApp，打字机复用 components/TypewriterText）
└── src-tauri/                        # Rust 核心
    ├── src/
    │   ├── main.rs / lib.rs          # Tauri 初始化、窗口、系统托盘
    │   ├── commands.rs               # 暴露给前端的 Tauri Commands + 模拟演示
    │   ├── core/
    │   │   ├── event.rs              # 统一 AgentEvent / Session / HUD 数据模型
    │   │   └── session.rs            # TelemetryHub 状态机、通知与 HUD 调度
│   ├── ingest/
│   │   ├── server.rs             # axum 本地旁路 HTTP 接收器（默认 :5055）
│   │   ├── watcher.rs            # notify 文件增量 tail 监听器
│   │   ├── opencode_sse.rs       # OpenCode 原生 SSE 订阅器
│   │   ├── antigravity_live.rs   # Antigravity LS 实时流订阅器（发现 + 多会话订阅）
│   │   └── connect_client.rs     # 手搓 Connect-RPC (connect+json) loopback 客户端
    │   ├── adapters/                 # 插件化 AgentAdapter Trait
    │   │   ├── claude.rs             # Claude Code
    │   │   ├── codex.rs              # Codex CLI
    │   │   ├── antigravity.rs        # Antigravity
    │   │   ├── zcode.rs              # ZCode
    │   │   └── opencode.rs           # OpenCode
    │   ├── storage/mod.rs            # rusqlite WAL 持久化层
    │   └── bin/cclook-hook.rs        # 超轻 Hook 转发二进制
    └── tauri.conf.json
```
