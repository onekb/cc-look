# CC Look v2

多 AI Agent 实时监控与桌面 HUD 浮窗中控台（**零代理、零 MITM、零 CA 证书**）。

通过各主流 Agent 的**官方 Hooks + 本地会话文件增量监听 + 原生事件流（OpenCode SSE）**实现实时监控。

**技术栈**: Tauri v2 (Rust) + React 19 + TypeScript + Vite 6 + TailwindCSS v4 + Zustand v5 + SQLite (`rusqlite` WAL) + `axum` + `notify`

## 文档位置

所有技术细节和开发文档都在 `docs/` 目录：

- **文档索引**: `docs/README.md`
- **架构设计**: `docs/development/ARCHITECTURE.md`
- **Tauri Command & Event API**: `docs/technical/API.md`
- **数据库设计**: `docs/technical/DATABASE.md`
- **无代理采集引擎与 Adapter 设计**: `docs/technical/INGEST.md`
- **快速开始**: `docs/development/GETTING_STARTED.md`

## 文档维护

**修改代码后请同步更新对应文档**：

| 修改内容 | 需更新的文档 |
|---------|-------------|
| Tauri Commands / Events 变更 | `docs/technical/API.md` |
| SQLite 表结构变更 | `docs/technical/DATABASE.md` |
| Agent Adapter / Hooks / Watcher 逻辑变更 | `docs/technical/INGEST.md` |
| 项目结构/架构变更 | `docs/development/ARCHITECTURE.md` |
| 新版本发布 | `CHANGELOG.md` |

## 快速命令

```bash
pnpm install              # 安装前端依赖
pnpm tauri:dev            # 启动桌面端开发模式（含热重载）
pnpm build                # 前端 TypeScript 检查 + Vite 构建
pnpm tauri:build          # 打包生产版本（macOS / Windows）
cargo test --manifest-path src-tauri/Cargo.toml  # 运行 Rust 单元测试
```

> 注：旧版 v1.3.11（Electron + MITM 代理版）代码完整归档在 `v1-legacy` Git 分支中。
