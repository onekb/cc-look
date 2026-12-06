import {
  Activity,
  BarChart3,
  Layers,
  Play,
  Plug,
  Settings,
} from 'lucide-react'
import { api } from '@/lib/api'
import { BrandLogo } from '@/components/BrandLogo'
import { useTelemetryStore } from '@/stores/telemetry'
import { AGENT_META } from '@/types/telemetry'

export type NavTab = 'live' | 'adapters' | 'analytics' | 'settings'

const NAV_ITEMS: { id: NavTab; label: string; icon: typeof Activity }[] = [
  { id: 'live', label: '会话监控', icon: Activity },
  { id: 'adapters', label: 'Agent 接入', icon: Plug },
  { id: 'analytics', label: '用量遥测', icon: BarChart3 },
  { id: 'settings', label: '偏好设置', icon: Settings },
]

export function Sidebar({
  activeTab,
  onSelect,
}: {
  activeTab: NavTab
  onSelect: (tab: NavTab) => void
}) {
  const { settings, hudCards, adapters, simulateDemo } = useTelemetryStore()
  const activeCount = hudCards.filter(
    (c) => c.status !== 'completed' && c.status !== 'idle'
  ).length
  const installedAdapters = adapters.filter((a) => a.hookInstalled)

  return (
    <aside className="flex h-full w-[212px] shrink-0 flex-col border-r border-line bg-bg-sidebar select-none">
      {/* macOS traffic-light clearance */}
      <div data-tauri-drag-region className="h-10 shrink-0" />

      {/* Minimal Brand Header */}
      <div data-tauri-drag-region className="flex items-center justify-between px-4 pb-4 pt-0.5">
        <div className="flex items-center gap-2.5">
          <BrandLogo size={30} className="shrink-0 drop-shadow-[0_2px_8px_rgba(245,158,11,0.18)]" />
          <div>
            <div className="flex items-center gap-1.5 leading-none">
              <span className="text-[13.5px] font-semibold tracking-tight text-text-primary">
                CC Look
              </span>
              <span className="rounded bg-amber-500/15 px-1 py-0.5 font-mono text-[9px] font-medium text-amber-400">
                2.0-beta
              </span>
            </div>
            <p className="mt-0.5 font-mono text-[9.5px] tracking-wider text-text-muted">
              AGENT HUD
            </p>
          </div>
        </div>
      </div>

      {/* Primary Nav */}
      <nav className="flex-1 space-y-0.5 px-2.5">
        <div className="px-2 pb-1.5 pt-1 font-mono text-[10px] font-medium uppercase tracking-widest text-text-muted/80">
          Workspace
        </div>
        {NAV_ITEMS.map((item) => {
          const Icon = item.icon
          const active = activeTab === item.id
          return (
            <button
              key={item.id}
              onClick={() => onSelect(item.id)}
              className={`group relative flex w-full items-center justify-between rounded-lg px-2.5 py-2 text-[13px] font-medium transition-all ${
                active
                  ? 'bg-bg-elevated text-text-primary shadow-[inset_0_1px_0_rgba(255,255,255,0.05)] ring-1 ring-white/[0.06]'
                  : 'text-text-secondary hover:bg-bg-elevated/55 hover:text-text-primary'
              }`}
            >
              {active && (
                <span className="absolute left-0 top-1.5 bottom-1.5 w-[2.5px] rounded-full bg-amber-400" />
              )}
              <span className="flex items-center gap-2.5">
                <Icon
                  className={`h-[15px] w-[15px] transition-colors ${
                    active
                      ? 'text-amber-400'
                      : 'text-text-muted group-hover:text-text-secondary'
                  }`}
                />
                {item.label}
              </span>
              {item.id === 'live' && activeCount > 0 && (
                <span className="flex h-4 min-w-4 items-center justify-center rounded-full bg-amber-500/20 px-1.5 font-mono text-[10px] font-semibold tabular-nums text-amber-400">
                  {activeCount}
                </span>
              )}
              {item.id === 'adapters' && (
                <span className="font-mono text-[10.5px] tabular-nums text-text-muted">
                  {installedAdapters.length}/{adapters.length || 5}
                </span>
              )}
            </button>
          )
        })}

        {/* Active Watchers Mini-Status */}
        <div className="pt-5">
          <div className="px-2 pb-2 font-mono text-[10px] font-medium uppercase tracking-widest text-text-muted/80">
            Watched Agents
          </div>
          <div className="space-y-1 px-1">
            {adapters.map((a) => {
              const meta = AGENT_META[a.agent]
              const online = a.hookInstalled || a.watcherActive
              return (
                <button
                  key={a.agent}
                  onClick={() => onSelect('adapters')}
                  className="flex w-full items-center justify-between rounded-md px-2 py-1 text-left transition-colors hover:bg-bg-elevated/55"
                >
                  <span className="flex items-center gap-2 truncate text-[12px] text-text-secondary">
                    <span
                      className="h-1.5 w-1.5 shrink-0 rounded-full"
                      style={{
                        backgroundColor: online ? meta.accent : 'rgba(148,163,184,0.28)',
                      }}
                    />
                    <span className="truncate">{meta.label}</span>
                  </span>
                  <span className="font-mono text-[9.5px] text-text-muted">
                    {a.hookInstalled ? 'HOOK' : a.watcherActive ? 'TAIL' : '—'}
                  </span>
                </button>
              )
            })}
          </div>
        </div>
      </nav>

      {/* Bottom Utility Dock */}
      <div className="space-y-2 border-t border-line p-3">
        <div className="grid grid-cols-2 gap-1.5">
          <button
            onClick={() => api.toggleHudWindow()}
            className="flex items-center justify-center gap-1.5 rounded-lg border border-line bg-bg-surface px-2 py-1.5 text-[11.5px] font-medium text-text-secondary transition-all hover:border-line-strong hover:text-text-primary"
            title="显示或隐藏桌面半透明浮窗"
          >
            <Layers className="h-3.5 w-3.5 text-text-muted" />
            HUD
          </button>
          <button
            onClick={() => simulateDemo('claude_code')}
            className="flex items-center justify-center gap-1.5 rounded-lg bg-amber-500/15 px-2 py-1.5 text-[11.5px] font-medium text-amber-400 ring-1 ring-amber-500/25 transition-all hover:bg-amber-500/25 active:scale-[0.98]"
            title="运行一次完整模拟流程"
          >
            <Play className="h-3 w-3 fill-current" />
            演示
          </button>
        </div>

        <div className="flex items-center justify-between px-1 font-mono text-[10px] text-text-muted">
          <span className="flex items-center gap-1.5">
            <span className="h-1.5 w-1.5 rounded-full bg-emerald-400 animate-pulse" />
            <span>Zero-Proxy</span>
          </span>
          <span className="tabular-nums text-text-secondary">
            127.0.0.1:{settings?.ingestPort ?? 5055}
          </span>
        </div>
      </div>
    </aside>
  )
}
