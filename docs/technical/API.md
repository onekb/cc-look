# CC Look v2 Tauri Commands & Events API

## 1. Tauri Commands (`invoke`)

| Command | 参数 | 返回值 | 说明 |
|---------|------|--------|------|
| `get_settings` | - | `AppSettings` | 获取应用配置 |
| `save_settings` | `{ settings }` | `AppSettings` | 保存配置并立即应用开机自启/清理策略 |
| `list_adapters` | - | `AdapterStatus[]` | 探测并返回所有 Agent 适配器状态 |
| `install_adapter_hook` | `{ agent }` | `AdapterStatus` | 一键无损写入对应 Agent 的 Hook/Plugin |
| `uninstall_adapter_hook` | `{ agent }` | `AdapterStatus` | 安全卸载 CC Look 的 Hook/Plugin |
| `list_sessions` | `{ agent?, search?, limit?, offset? }` | `SessionSummary[]` | 分页/筛选查询会话摘要列表 |
| `get_session_detail` | `{ sessionId }` | `SessionDetail \| null` | 获取完整结构化事件时间线 |
| `delete_session` | `{ sessionId }` | `void` | 删除单个会话 |
| `clear_all_sessions` | - | `void` | 清空所有历史会话并 `VACUUM` |
| `get_dashboard_stats` | - | `DashboardStats` | 获取用量、Cache 命中率与 7 天趋势 |
| `get_active_hud_cards` | - | `HudCardSnapshot[]` | 获取当前活跃 HUD 卡片 |
| `dismiss_hud_card` | `{ sessionId }` | `void` | 收起单张 HUD 卡片 |
| `set_hud_pinned` | `{ pinned }` | `void` | 固定 / 取消固定 HUD 浮窗 |
| `toggle_hud_window` | - | `boolean` | 切换 HUD 浮窗显示状态 |
| `simulate_demo_session` | `{ agent? }` | `string` | 运行一次全流程模拟演示 |

## 2. Tauri Events (`listen`)

| Event 名称 | Payload | 说明 |
|-----------|---------|------|
| `telemetry:hud-update` | `HudCardSnapshot[]` | 活跃 HUD 卡片快照列表实时推送 |
| `telemetry:event` | `AgentEvent` | 单条归一化 Agent 事件推送 |
