import {
  ArrowRight,
  CheckCircle2,
  FolderOpen,
  RefreshCw,
  ShieldCheck,
} from 'lucide-react'
import { Toggle } from '@/components/Toggle'
import { useTelemetryStore } from '@/stores/telemetry'
import { AGENT_META } from '@/types/telemetry'

export function Adapters() {
  const { adapters, busyAdapter, settings, fetchAdapters, toggleAdapterHook } =
    useTelemetryStore()

  return (
    <div className="flex h-full flex-col overflow-hidden">
      {/* Top Command Header */}
      <header
        data-tauri-drag-region
        className="flex h-12 shrink-0 items-center justify-between border-b border-line bg-bg-surface/65 px-6 backdrop-blur-md"
      >
        <div className="flex items-center gap-2.5">
          <h1 className="text-[13.5px] font-semibold tracking-tight text-text-primary">
            Agent 接入中心
          </h1>
          <span className="rounded-full bg-emerald-500/12 px-2 py-0.5 font-mono text-[10px] font-medium text-emerald-400">
            ZERO-PROXY
          </span>
        </div>

        <button
          onClick={() => fetchAdapters()}
          className="inline-flex items-center gap-1.5 rounded-lg border border-line bg-bg-surface px-2.5 py-1 text-xs font-medium text-text-secondary transition-colors hover:border-line-strong hover:text-text-primary"
        >
          <RefreshCw className="h-3 w-3" />
          重新探测
        </button>
      </header>

      <div className="cockpit-glow flex-1 overflow-y-auto px-6 py-6">
        <div className="mx-auto max-w-4xl space-y-5">
          {/* Compact Pipeline Diagram */}
          <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-line bg-bg-surface/85 px-4 py-3 text-xs">
            <div className="flex items-center gap-2 text-emerald-400">
              <ShieldCheck className="h-4 w-4 shrink-0" />
              <span className="font-medium">免代理、免 CA 证书、自动备份原配置</span>
            </div>
            <div className="flex items-center gap-2 font-mono text-[10.5px] text-text-muted">
              <span className="rounded bg-bg-elevated px-2 py-0.5 text-text-secondary">
                Agent Hooks / JSONL
              </span>
              <ArrowRight className="h-3 w-3" />
              <span className="rounded bg-bg-elevated px-2 py-0.5 text-amber-400">
                127.0.0.1:{settings?.ingestPort ?? 5055}
              </span>
              <ArrowRight className="h-3 w-3" />
              <span className="rounded bg-bg-elevated px-2 py-0.5 text-emerald-400">
                Desktop HUD
              </span>
            </div>
          </div>

          {/* Adapter Extension Cards */}
          <div className="grid gap-3">
            {adapters.map((adapter) => {
              const meta = AGENT_META[adapter.agent]
              const isBusy = busyAdapter === adapter.agent
              return (
                <div
                  key={adapter.agent}
                  className="relative overflow-hidden rounded-xl border border-line bg-bg-surface/90 p-4 transition-all hover:border-line-strong"
                >
                  {/* Brand color left accent */}
                  <div
                    className="absolute inset-y-0 left-0 w-[3px] transition-opacity"
                    style={{
                      backgroundColor: meta.accent,
                      opacity: adapter.hookInstalled ? 0.95 : 0.25,
                    }}
                  />

                  <div className="flex items-start justify-between gap-4 pl-2">
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span
                          className="inline-flex h-6 w-6 items-center justify-center rounded-md font-mono text-[10.5px] font-bold"
                          style={{
                            backgroundColor: `${meta.accent}1f`,
                            color: meta.accent,
                          }}
                        >
                          {meta.short}
                        </span>
                        <h3 className="text-[13.5px] font-semibold text-text-primary">
                          {adapter.name}
                        </h3>
                        <span className="rounded bg-bg-elevated px-1.5 py-0.5 font-mono text-[10px] text-text-secondary">
                          {adapter.streamMode}
                        </span>
                        {adapter.detected && (
                          <span className="inline-flex items-center gap-1 text-[11px] text-emerald-400">
                            <CheckCircle2 className="h-3 w-3" />
                            已安装
                          </span>
                        )}
                        {adapter.watcherActive && (
                          <span className="font-mono text-[10px] text-cyan-400">
                            · 监听中
                          </span>
                        )}
                        {adapter.liveStreamActive && (
                          <span
                            className="font-mono text-[10px] text-emerald-400"
                            title={
                              adapter.liveStreamError ??
                              adapter.liveStreamEndpoint ??
                              undefined
                            }
                          >
                            · 实时流
                            {adapter.liveStreamEndpoint
                              ? ` ${adapter.liveStreamEndpoint.replace(/^https?:\/\//, '')}`
                              : ''}
                            {` · ${adapter.liveStreamConversations} 会话`}
                          </span>
                        )}
                        {!adapter.liveStreamActive && adapter.liveStreamError && (
                          <span
                            className="font-mono text-[10px] text-amber-400/80"
                            title={adapter.liveStreamError}
                          >
                            · 流异常
                          </span>
                        )}
                      </div>

                      <p className="mt-1.5 text-xs text-text-secondary">
                        {adapter.description}
                      </p>

                      <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
                        {adapter.capabilities.map((cap) => (
                          <span
                            key={cap}
                            className="rounded-md bg-bg-elevated px-2 py-0.5 text-[10.5px] text-text-muted"
                          >
                            {cap}
                          </span>
                        ))}
                      </div>

                      <div className="mt-2.5 flex items-center gap-1.5 font-mono text-[10.5px] text-text-muted/85">
                        <FolderOpen className="h-3 w-3 shrink-0" />
                        <span className="truncate">{adapter.configPath}</span>
                      </div>
                    </div>

                    {/* Clean Native Switch */}
                    <div className="flex shrink-0 flex-col items-end gap-1.5 pt-0.5">
                      <Toggle
                        checked={adapter.hookInstalled}
                        disabled={isBusy}
                        onChange={() =>
                          toggleAdapterHook(adapter.agent, adapter.hookInstalled)
                        }
                      />
                      <span className="font-mono text-[10px] text-text-muted">
                        {isBusy
                          ? '处理中…'
                          : adapter.hookInstalled
                            ? 'Hook 已开启'
                            : '未写入 Hook'}
                      </span>
                    </div>
                  </div>
                </div>
              )
            })}
          </div>
        </div>
      </div>
    </div>
  )
}
