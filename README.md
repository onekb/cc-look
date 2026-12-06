# CC Look v2

> **多 AI Agent 实时监控与桌面 HUD 浮窗中控台**
>
> 彻底告别 MITM 代理与自签名 CA 证书 —— 基于 **Tauri v2 (Rust) + React 19** 重写，通过 **官方 Hooks + 本地会话增量监听 + 原生事件流** 一键监控主流 Coding Agent。

## 核心特性

- **彻底零代理 / 零证书**：不劫持 HTTPS，不改系统代理，CC Look 退出也绝不影响任何 Agent 联网与 OAuth 登录。
- **五大主流 Agent 首批支持**：
  - **Claude Code**：原生 HTTP Webhook Hooks + `~/.claude/projects` JSONL 增量监听
  - **Codex CLI**：`~/.codex/hooks.json` + `rollout-*.jsonl` 增量监听
  - **Antigravity**：`~/.gemini/config/hooks.json` + `transcript.jsonl` 增量监听
  - **ZCode**：`~/.zcode/hooks.json` + 本地会话监听
  - **OpenCode**：官方 TS Plugin + 本地 `/event` SSE 真·逐字流式
- **桌面流式 HUD 浮窗**：单容器多 Agent 并行卡片、自适应平滑打字机吐字（OpenCode 真逐字）、Thinking / 回答 / 工具调用实时显示、**等待人工授权高亮警示 + 系统通知**。
- **结构化会话时间线与用量统计**：Thinking 折叠卡、Tool Call & Result 配对、SQLite WAL 本地存储、Token 与 Prompt Cache 命中率统计。
- **极轻常驻体验**：Rust 核心引擎 + `< 3ms` 冷启动 `cclook-hook` 上报器，常驻内存 ~40MB。

## 快速开始

```bash
# 安装前端依赖
pnpm install

# 启动桌面开发模式（同时编译 Rust 核心与前端热重载）
pnpm tauri:dev

# 生产打包
pnpm tauri:build
```

> 旧版 v1.3.11（Electron + MITM 代理版本）完整代码已归档至 `v1-legacy` 分支。
