import { Play, Radio, Search, Terminal } from 'lucide-react'
import { AgentBadge, StatusPill } from '@/components/AgentBadge'
import { BrandLogo } from '@/components/BrandLogo'
import { TimelineView } from '@/components/TimelineView'
import { useTelemetryStore } from '@/stores/telemetry'
import {
  AGENT_META,
  STATUS_META,
  formatRelativeTime,
  formatTokens,
  type AgentKind,
} from '@/types/telemetry'

const ALL_AGENTS: AgentKind[] = [
  'claude_code',
  'codex',
  'antigravity',
  'zcode',
  'opencode',
]

export function LiveMonitor() {
  const {
    sessions,
    hudCards,
    adapters,
    selectedSessionId,
    selectedDetail,
    liveTail,
    agentFilter,
    searchQuery,
    setAgentFilter,
    setSearchQuery,
    selectSession,
    deleteSession,
    simulateDemo,
    showToast,
  } = useTelemetryStore()

  const activeCards = hudCards.filter(
    (c) => c.status !== 'completed' && c.status !== 'idle'
  )
  const watchedCount = adapters.filter(
    (a) => a.watcherActive || a.hookInstalled || a.liveStreamActive
  ).length

  return (
    <div className="flex h-full flex-col overflow-hidden">
      {/* Unified Top Command Bar */}
      <header
        data-tauri-drag-region
        className="flex h-12 shrink-0 items-center justify-between gap-3 border-b border-line bg-bg-surface/65 px-5 backdrop-blur-md"
      >
        <div className="flex items-center gap-3">
          <h1 className="text-[13.5px] font-semibold tracking-tight text-text-primary">
            会话监控
          </h1>
          <span className="h-3.5 w-px bg-bg-subtle" />
          <div className="flex items-center gap-1">
            <button
              onClick={() => setAgentFilter(null)}
              className={`rounded-md px-2 py-1 text-[11px] font-medium transition-colors ${
                agentFilter === null
                  ? 'bg-bg-subtle text-text-primary'
                  : 'text-text-muted hover:text-text-secondary'
              }`}
            >
              全部
            </button>
            {ALL_AGENTS.map((kind) => (
              <button
                key={kind}
                onClick={() => setAgentFilter(kind)}
                className={`rounded-md px-2 py-1 font-mono text-[11px] font-medium transition-colors ${
                  agentFilter === kind
                    ? 'bg-amber-500/15 text-amber-400'
                    : 'text-text-muted hover:text-text-secondary'
                }`}
              >
                {AGENT_META[kind].short}
              </button>
            ))}
          </div>
        </div>

        <div className="relative">
          <Search className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-text-muted" />
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder="搜索会话 / 项目 / 模型…"
            className="w-52 rounded-lg border border-line bg-bg-base/80 py-1 pl-8 pr-3 text-xs text-text-primary placeholder:text-text-muted focus:w-64 focus:border-amber-500/45 focus:outline-none transition-all"
          />
        </div>
      </header>

      {/* Active Running Banner Strip */}
      {activeCards.length > 0 && (
        <div className="flex shrink-0 items-center gap-2 overflow-x-auto border-b border-amber-500/20 bg-amber-500/[0.04] px-5 py-2">
          <span className="flex shrink-0 items-center gap-1.5 font-mono text-[10px] font-semibold uppercase tracking-wider text-amber-400">
            <Radio className="h-3 w-3 animate-pulse" />
            LIVE ({activeCards.length})
          </span>
          {activeCards.map((card) => (
            <button
              key={card.sessionId}
              onClick={() => selectSession(card.sessionId)}
              className="flex shrink-0 items-center gap-2 rounded-lg border border-amber-500/25 bg-bg-surface/90 px-2.5 py-1 text-xs transition-colors hover:border-amber-400/60"
            >
              <AgentBadge agent={card.agent} compact />
              <span className="max-w-[110px] truncate font-medium text-text-primary">
                {card.projectName}
              </span>
              {card.currentTool ? (
                <span className="inline-flex items-center gap-1 font-mono text-[11px] text-cyan-400">
                  <Terminal className="h-3 w-3" />
                  {card.currentTool}
                </span>
              ) : (
                <StatusPill status={card.status} />
              )}
            </button>
          ))}
        </div>
      )}

      {/* Seamless Edge-to-Edge Split Pane */}
      <div className="flex min-h-0 flex-1">
        {/* Left Session Feed */}
        <div className="flex w-[320px] shrink-0 flex-col border-r border-line bg-bg-surface/35 lg:w-[356px]">
          <div className="flex items-center justify-between border-b border-line px-4 py-2 font-mono text-[10.5px] text-text-muted">
            <span>RECENT SESSIONS</span>
            <span className="tabular-nums">{sessions.length}</span>
          </div>

          <div className="flex-1 divide-y divide-[var(--border-subtle)] overflow-y-auto">
            {sessions.length === 0 ? (
              <div className="flex h-full flex-col items-center justify-center px-6 text-center">
                <div className="mb-3 flex h-10 w-10 items-center justify-center rounded-full border border-line bg-bg-surface">
                  <Radio className="h-4 w-4 text-amber-400 animate-pulse" />
                </div>
                <p className="text-[13px] font-medium text-text-primary">
                  正在静默监听 {watchedCount} 个 Agent
                </p>
                <p className="mt-1 text-xs leading-relaxed text-text-muted">
                  你在终端或 IDE 里向 Agent 提问时，会话和桌面半透明浮窗会自动浮现。
                </p>
                <button
                  onClick={() => simulateDemo('claude_code')}
                  className="mt-4 inline-flex items-center gap-1.5 rounded-lg bg-amber-500 px-3.5 py-1.5 text-xs font-semibold text-zinc-950 transition-colors hover:bg-amber-400"
                >
                  <Play className="h-3 w-3 fill-current" />
                  运行一次模拟演示
                </button>
              </div>
            ) : (
              sessions.map((session) => {
                const selected = selectedSessionId === session.id
                const status = STATUS_META[session.status]
                const meta = AGENT_META[session.agent]
                return (
                  <button
                    key={session.id}
                    onClick={() => selectSession(session.id)}
                    className={`relative block w-full px-4 py-3 text-left transition-colors ${
                      selected
                        ? 'bg-bg-elevated/90'
                        : 'hover:bg-bg-surface/65'
                    }`}
                  >
                    {selected && (
                      <span className="absolute inset-y-0 left-0 w-[2.5px] bg-amber-400" />
                    )}

                    <div className="flex items-center justify-between gap-2">
                      <div className="flex min-w-0 items-center gap-2">
                        <span
                          className={`h-1.5 w-1.5 shrink-0 rounded-full ${status.dotColor} ${
                            status.pulse ? 'animate-pulse' : ''
                          }`}
                        />
                        <span
                          className="font-mono text-[10.5px] font-semibold"
                          style={{ color: meta.accent }}
                        >
                          {meta.short}
                        </span>
                        <span className="truncate text-[12.5px] font-medium text-text-primary">
                          {session.projectName}
                        </span>
                      </div>
                      <span className="shrink-0 font-mono text-[10px] text-text-muted">
                        {formatRelativeTime(session.updatedAt)}
                      </span>
                    </div>

                    <p className="mt-1 line-clamp-1 text-xs text-text-secondary">
                      {session.title}
                    </p>

                    <div className="mt-1.5 flex items-center justify-between font-mono text-[10px] tabular-nums text-text-muted">
                      <span className={status.textColor}>{status.label}</span>
                      <span>
                        {formatTokens(session.inputTokens + session.outputTokens)} tok ·{' '}
                        {session.toolCallCount} tools
                      </span>
                    </div>
                  </button>
                )
              })
            )}
          </div>
        </div>

        {/* Right Detail Stage */}
        <div className="min-w-0 flex-1">
          {selectedDetail ? (
            <TimelineView
              detail={selectedDetail}
              liveTail={liveTail}
              onDelete={deleteSession}
              onCopySuccess={(msg) => showToast(msg)}
            />
          ) : (
            <div className="cockpit-glow telemetry-grid flex h-full flex-col items-center justify-center p-10 text-center">
              <div className="max-w-md space-y-4">
                <div className="mx-auto flex justify-center">
                  <BrandLogo size={54} className="drop-shadow-[0_10px_28px_rgba(245,158,11,0.22)]" />
                </div>
                <div>
                  <h2 className="text-base font-semibold tracking-tight text-text-primary">
                    多 Agent 实时测控台就绪
                  </h2>
                  <p className="mt-1.5 text-xs leading-relaxed text-text-muted">
                    从左侧选择任意会话查看结构化 Thinking、合并后的工具调用与结果、以及 Prompt Cache 命中统计。
                  </p>
                </div>

                <div className="flex flex-wrap justify-center gap-2 pt-1">
                  {adapters.map((a) => {
                    const meta = AGENT_META[a.agent]
                    const active = a.hookInstalled || a.watcherActive
                    return (
                      <span
                        key={a.agent}
                        className="inline-flex items-center gap-1.5 rounded-full border border-line bg-bg-surface/90 px-2.5 py-1 text-[11px] text-text-secondary"
                      >
                        <span
                          className="h-1.5 w-1.5 rounded-full"
                          style={{
                            backgroundColor: active ? meta.accent : 'rgba(148,163,184,0.3)',
                          }}
                        />
                        {meta.label}
                      </span>
                    )
                  })}
                </div>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  )
}
