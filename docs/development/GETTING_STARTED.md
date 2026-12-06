# 快速开始 (CC Look v2)

## 环境要求

- **Node.js 20+** 与 **pnpm**
- **Rust 1.80+**（`cargo` / `rustc`）
- macOS Xcode Command Line Tools 或 Windows MSVC Build Tools

## 本地开发

```bash
# 1. 安装前端依赖
pnpm install

# 2. 启动 Tauri 桌面开发模式（自动编译 Rust 并热重载前端）
pnpm tauri:dev
```

> **提示**：首次启动后，点击左侧栏底部「**模拟 Agent 演示**」即可在未配置任何 Agent 的情况下直接预览桌面流式 HUD 浮窗与结构化时间线。

## 一键接入真实 Agent

进入「**Agent 接入**」页面，点击对应 Agent 的「**一键接入**」即可自动备份原配置并写入官方 Hooks / Plugin：
- **Claude Code**：写入 `~/.claude/settings.json`（原生 HTTP Hook）
- **Codex CLI**：写入 `~/.codex/hooks.json`
- **Antigravity**：写入 `~/.gemini/config/hooks.json`
- **ZCode**：写入 `~/.zcode/hooks.json`
- **OpenCode**：生成 `~/.config/opencode/plugins/cc-look.ts`（同时后台自动连接本地 SSE `/event`）

## 编译与测试

```bash
# 前端类型检查与构建
pnpm build

# Rust 单元测试
cargo test --manifest-path src-tauri/Cargo.toml

# 单独构建超轻 Hook 转发器
cargo build --manifest-path src-tauri/Cargo.toml --bin cclook-hook --release

# 生产打包
pnpm tauri:build
```
