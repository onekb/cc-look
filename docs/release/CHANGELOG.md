# 更新日志 (CHANGELOG)

所有重要的更改都会记录在此文件中。

格式基于 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.0.0/)，
版本号遵循 [语义化版本](https://semver.org/lang/zh-CN/)。

---

## [Unreleased]

### 新增
- **Antigravity 实时流（第三条采集路线 / 「外挂注入」）**：直连 `language_server` 在 loopback 上的 Connect-RPC 服务，订阅 `StreamAgentStateUpdates`，正文与 Thinking 在生成当下即逐批推送到 HUD 与主窗口时间线（实测 ~100 字符 / ~180ms，与 IDE 渲染同源）。**后台、未打开、子代理会话同样覆盖**，无需 MITM / CA 证书 / 辅助功能权限。
  - 新增 `src-tauri/src/ingest/connect_client.rs`：手搓 Connect `connect+json` 信封客户端（未引入 `tonic`/`prost`），同时支持流式 RPC 的 envelope 编码与 REST 风格 RPC 的 plain JSON。
  - 新增 `src-tauri/src/ingest/antigravity_live.rs`：`daemon/hub_*.json` 发现 + 令牌轮转重读 + 多会话订阅 supervisor（运行中优先、封顶 20 路、退避重连）+ 流字段 → `AgentEvent` 映射。
  - `AgentEvent.deltaKey`：按上游 `messageId` 归组 delta，为将来接 token 级通道预留接缝。
  - 主窗口时间线新增 in-flight 流式块（`streaming` 标记）与自动跟随滚动；`TypewriterText` 上移至 `src/components/` 供主窗口与 HUD 共用。
  - 设置页新增「Antigravity 实时流」开关与「Antigravity LS 地址」手动覆盖；Adapters 页显示实时流端点、订阅会话数与最近错误。

### 优化
- `TelemetryHub` 增加跨源去重窗口（文本/工具 3s、Usage/SessionEnd 10s），避免三层并存时同一次工具调用被重复计数。
- `AppSettings` 补 `#[serde(default)]`，旧库缺少新字段时回落默认值而非整体失效。

---

## [1.3.11] - 2026-04-28

### 修复
- 修正应用内版本展示和更新检查使用的当前版本为 v1.3.11。

---

## [1.3.7] - 2026-04-10

### 修复
- MITM 证书检测改为直接读取系统证书配置，避免 CONNECT 404 误判
- 工具调用浮窗滚动优化，延迟到下一帧确保 DOM 已渲染

### 优化
- README 补充 CC Look HTTP Proxy 通用代理使用说明

---

## [1.3.5] - 2026-04-10

### 新增
- 调用日志列表（包括进行中请求）显示请求的 host
- 浮动窗口支持滚轮上下滑动
- 工具调用浮窗内容超出时自动滚动到底部
- 移除浮动窗顶部拖拽条，窗口整体可直接拖动
- 鼠标悬停浮动窗时暂停自动隐藏，离开后重新计时 3 秒

---

## [1.3.0] - 2026-04-10

### 新增
- 版本号更新至 v1.3.0

---

## [1.2.1] - 2026-04-10

### 新增
- 浮动窗口支持工具调用详情面板
  - 主浮窗右侧自动弹出工具详情浮窗，实时显示工具名称和输入参数
  - 参数随 SSE 流式增量更新
- 浮动窗口底部新增实时 token 统计（in / out）

### 修复
- 修复右侧工具详情浮窗布局截断问题，卡片占满窗口且支持滚动

---

## [1.2.0] - 2026-04-10

### 新增
- 调用日志详情面板支持自由拖动调整宽度
- 请求体、响应体、汇总内容支持上下拖动调整高度
- 面板大小记忆：切换不同请求时保持自定义的大小不变

### 修复
- 修复请求详情面板内滚动时背景色丢失的问题
- 修复详情面板内容区域上下拖拽不跟手、突然断开的问题

### 优化
- 实时请求原始数据（SSE）区域也支持高度调整

---

## [1.0.1] - 2026-03-09

### 修复
- 添加 `resources/icon.png` 修复 README 图标显示

---

## [1.0.0] - 2026-03-08

### 新增
- 初始版本发布
- 平台管理功能
  - 支持添加多个 AI 平台配置
  - 支持 OpenAI 协议和 Anthropic Claude 协议
  - 自定义 API Base URL
  - 单端口多路径代理架构
- 本地代理服务
  - 一键启动/停止代理
  - 自动处理 API 认证头
  - 支持 SSE 流式响应
  - 请求/响应自动记录
- 实时监控
  - 每个平台独立的输出窗口
  - 实时显示流式响应内容
  - Token 统计功能
  - 首 Token 延迟统计
  - 输出速度 (tokens/s) 监控
- 日志系统
  - 完整的请求/响应记录
  - 流式数据汇总
  - 支持按平台筛选
  - 日志导出（JSON/CSV）
  - 工具调用 (tool_calls) 汇总记录
- 设置中心
  - 主题切换（浅色/深色/跟随系统）
  - 日志保留策略
  - 代理端口配置
  - 开机自启动
- 浮动窗口
  - 桌面歌词式输出窗口
  - 实时显示 AI 输出内容
  - 支持文本、思考、工具调用等内容类型
- 自动发布
  - GitHub Actions 自动构建
  - 支持 macOS 和 Windows
  - 自动创建 Release

### 技术栈
- Electron 33.2.1
- React 19.0.0
- TypeScript 5.7.2
- Vite 5.4.11
- TailwindCSS 3.4.17
- Zustand 5.0.2
- Express 4.21.2
- sql.js 1.14.1

---

## 版本规划

### [1.1.0] - 计划中

- [ ] 支持 Linux 平台
- [ ] 日志搜索功能
- [ ] 请求重放功能
- [ ] 自定义请求头编辑
- [ ] 性能优化

### [1.2.0] - 计划中

- [ ] 多语言支持
- [ ] 深色主题优化
- [ ] 快捷键支持
- [ ] 系统托盘菜单增强

---

## 版本说明

- **主版本号 (Major)**: 不兼容的 API 修改
- **次版本号 (Minor)**: 向下兼容的功能性新增
- **修订号 (Patch)**: 向下兼容的问题修正

---

## 贡献

如果您发现了 bug 或有新功能建议，请在 [GitHub Issues](https://github.com/onekb/cc-look/issues) 中提交。
