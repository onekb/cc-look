import { useTelemetryStore } from '@/stores/telemetry'
import { AGENT_META, formatBytes, formatTokens } from '@/types/telemetry'

export function Analytics() {
  const { stats } = useTelemetryStore()

  if (!stats) {
    return (
      <div className="flex h-full items-center justify-center text-xs text-text-muted">
        加载遥测统计中…
      </div>
    )
  }

  const totalTokens = stats.totalInputTokens + stats.totalOutputTokens
  const cacheRate =
    stats.totalInputTokens + stats.totalCacheReadTokens > 0
      ? Math.round(
          (stats.totalCacheReadTokens /
            (stats.totalInputTokens + stats.totalCacheReadTokens)) *
            100
        )
      : 0

  const maxDailyTokens = Math.max(
    1,
    ...stats.daily.map((d) => d.inputTokens + d.outputTokens)
  )

  const ringRadius = 32
  const ringCircumference = 2 * Math.PI * ringRadius
  const ringDashOffset = ringCircumference * (1 - cacheRate / 100)

  return (
    <div className="flex h-full flex-col overflow-hidden">
      <header
        data-tauri-drag-region
        className="flex h-12 shrink-0 items-center justify-between border-b border-line bg-bg-surface/65 px-6 backdrop-blur-md"
      >
        <h1 className="text-[13.5px] font-semibold tracking-tight text-text-primary">
          用量遥测
        </h1>
        <span className="font-mono text-[11px] text-text-muted">
          SQLite WAL · {formatBytes(stats.dbSizeBytes)}
        </span>
      </header>

      <div className="cockpit-glow flex-1 overflow-y-auto px-6 py-6">
        <div className="mx-auto max-w-4xl space-y-5">
          {/* Unified Telemetry Strip */}
          <div className="grid grid-cols-2 divide-x divide-[var(--border-subtle)] overflow-hidden rounded-xl border border-line bg-bg-surface lg:grid-cols-4">
            <div className="p-4">
              <div className="font-mono text-[10px] uppercase tracking-wider text-text-muted">
                Sessions
              </div>
              <div className="mt-1.5 font-mono text-2xl font-bold tabular-nums text-text-primary">
                {stats.totalSessions}
                <span className="ml-1.5 text-xs font-medium text-emerald-400">
                  {stats.activeSessions} live
                </span>
              </div>
            </div>

            <div className="p-4">
              <div className="font-mono text-[10px] uppercase tracking-wider text-text-muted">
                Total Tokens
              </div>
              <div className="mt-1.5 font-mono text-2xl font-bold tabular-nums text-text-primary">
                {formatTokens(totalTokens)}
              </div>
              <div className="mt-0.5 font-mono text-[10px] text-text-muted">
                {formatTokens(stats.totalInputTokens)} in · {formatTokens(stats.totalOutputTokens)} out
              </div>
            </div>

            <div className="p-4">
              <div className="font-mono text-[10px] uppercase tracking-wider text-text-muted">
                Tool Invocations
              </div>
              <div className="mt-1.5 font-mono text-2xl font-bold tabular-nums text-cyan-400">
                {stats.totalToolCalls}
              </div>
              <div className="mt-0.5 font-mono text-[10px] text-text-muted">
                跨 Agent 累计执行
              </div>
            </div>

            <div className="flex items-center justify-between p-4">
              <div>
                <div className="font-mono text-[10px] uppercase tracking-wider text-text-muted">
                  Cache Hit
                </div>
                <div className="mt-1.5 font-mono text-2xl font-bold tabular-nums text-emerald-400">
                  {cacheRate}%
                </div>
                <div className="mt-0.5 font-mono text-[10px] text-text-muted">
                  {formatTokens(stats.totalCacheReadTokens)} saved
                </div>
              </div>
              <svg className="h-16 w-16 -rotate-90" viewBox="0 0 80 80">
                <circle
                  cx="40"
                  cy="40"
                  r={ringRadius}
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="6"
                  className="text-bg-subtle"
                />
                <circle
                  cx="40"
                  cy="40"
                  r={ringRadius}
                  fill="none"
                  stroke="#10B981"
                  strokeWidth="6"
                  strokeLinecap="round"
                  strokeDasharray={ringCircumference}
                  strokeDashoffset={ringDashOffset}
                />
              </svg>
            </div>
          </div>

          {/* 7-Day Telemetry Chart */}
          <div className="rounded-xl border border-line bg-bg-surface p-5">
            <div className="mb-4 flex items-center justify-between">
              <h2 className="text-[13px] font-semibold text-text-primary">
                近 7 天 Token 趋势
              </h2>
              <span className="font-mono text-[10.5px] text-text-muted">
                INPUT + OUTPUT
              </span>
            </div>
            <div className="grid h-44 grid-cols-7 items-end gap-3 pt-4">
              {stats.daily.map((day) => {
                const total = day.inputTokens + day.outputTokens
                const pct = Math.max(4, Math.round((total / maxDailyTokens) * 100))
                return (
                  <div
                    key={day.date}
                    className="group flex h-full flex-col items-center justify-end gap-2"
                  >
                    <span className="font-mono text-[10px] tabular-nums text-text-muted transition-colors group-hover:text-amber-400">
                      {total > 0 ? formatTokens(total) : '0'}
                    </span>
                    <div className="flex w-full flex-1 items-end justify-center">
                      <div
                        className="w-full max-w-[34px] rounded-t-md bg-gradient-to-t from-amber-500/70 to-amber-300/90 transition-all group-hover:from-amber-400 group-hover:to-amber-200"
                        style={{ height: `${total === 0 ? 4 : pct}%` }}
                        title={`${day.date}: ${day.sessions} 会话, ${formatTokens(total)} tokens`}
                      />
                    </div>
                    <span className="font-mono text-[10.5px] text-text-secondary">
                      {day.date}
                    </span>
                  </div>
                )
              })}
            </div>
          </div>

          {/* Agent Breakdown */}
          <div className="rounded-xl border border-line bg-bg-surface p-5">
            <h2 className="mb-4 text-[13px] font-semibold text-text-primary">
              各 Agent 分布
            </h2>
            {stats.byAgent.length === 0 ? (
              <div className="py-8 text-center text-xs text-text-muted">
                暂无分布数据
              </div>
            ) : (
              <div className="space-y-3.5">
                {stats.byAgent.map((item) => {
                  const meta = AGENT_META[item.agent]
                  const tok = item.inputTokens + item.outputTokens
                  const ratio = totalTokens > 0 ? Math.round((tok / totalTokens) * 100) : 0
                  return (
                    <div key={item.agent}>
                      <div className="flex items-center justify-between text-xs">
                        <span className="flex items-center gap-2 font-medium text-text-primary">
                          <span
                            className="h-2 w-2 rounded-full"
                            style={{ backgroundColor: meta.accent }}
                          />
                          {meta.label}
                        </span>
                        <span className="font-mono text-[11px] tabular-nums text-text-muted">
                          {item.sessions} 会话 · {item.toolCalls} 工具 ·{' '}
                          <strong className="text-text-secondary">{formatTokens(tok)}</strong> ({ratio}%)
                        </span>
                      </div>
                      <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-bg-subtle">
                        <div
                          className="h-full rounded-full transition-all"
                          style={{
                            width: `${Math.max(3, ratio)}%`,
                            backgroundColor: meta.accent,
                          }}
                        />
                      </div>
                    </div>
                  )
                })}
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  )
}
