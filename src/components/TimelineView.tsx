import { useEffect, useMemo, useRef, useState } from 'react'
import {
  AlertTriangle,
  Brain,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Copy,
  Download,
  Loader2,
  Sparkles,
  Terminal,
  Trash2,
  XCircle,
} from 'lucide-react'
import {
  formatElapsed,
  formatTokens,
  type AgentEvent,
  type LiveTail,
  type SessionDetail,
} from '@/types/telemetry'
import { AgentBadge, StatusPill } from './AgentBadge'
import { TypewriterText } from './TypewriterText'

type TimelineItem =
  | { type: 'event'; event: AgentEvent }
  | {
      type: 'tool_pair'
      id: string
      toolName: string
      call?: AgentEvent
      result?: AgentEvent
    }

function groupTimelineEvents(events: AgentEvent[]): TimelineItem[] {
  const items: TimelineItem[] = []
  const pendingTools = new Map<string, number>()

  for (const ev of events) {
    if (ev.kind === 'usage' || ev.kind === 'session_start') continue

    if (ev.kind === 'tool_start') {
      const idx = items.length
      items.push({
        type: 'tool_pair',
        id: ev.id,
        toolName: ev.toolName || 'tool',
        call: ev,
      })
      const key = ev.toolCallId || `anon:${ev.toolName || 'tool'}`
      pendingTools.set(key, idx)
      continue
    }

    if (ev.kind === 'tool_end') {
      const key = ev.toolCallId || `anon:${ev.toolName || 'tool'}`
      const matchIdx = pendingTools.get(key)
      if (matchIdx !== undefined) {
        const existing = items[matchIdx]
        if (existing && existing.type === 'tool_pair') {
          existing.result = ev
          pendingTools.delete(key)
          continue
        }
      }
      items.push({
        type: 'tool_pair',
        id: ev.id,
        toolName: ev.toolName || 'tool',
        result: ev,
      })
      continue
    }

    items.push({ type: 'event', event: ev })
  }

  return items
}

function prettyJson(raw?: string | null): string {
  if (!raw) return ''
  const trimmed = raw.trim()
  if (trimmed.startsWith('{') || trimmed.startsWith('[')) {
    try {
      return JSON.stringify(JSON.parse(trimmed), null, 2)
    } catch {
      return raw
    }
  }
  return raw
}

function ThinkingRow({ event }: { event: AgentEvent }) {
  const [open, setOpen] = useState(true)
  return (
    <div className="group">
      <button
        onClick={() => setOpen((v) => !v)}
        className="flex items-center gap-2 py-1 text-left font-mono text-[11px] text-amber-400/90 transition-colors hover:text-amber-300"
      >
        {open ? (
          <ChevronDown className="h-3 w-3 opacity-75" />
        ) : (
          <ChevronRight className="h-3 w-3 opacity-75" />
        )}
        <Brain className="h-3.5 w-3.5" />
        <span className="font-medium">Thinking</span>
        <span className="text-[10px] text-text-muted">
          · {event.content?.length ?? 0} chars
        </span>
      </button>
      {open && event.content && (
        <div className="ml-2 mt-1 border-l-2 border-amber-500/30 pl-4 text-[12.5px] leading-relaxed italic whitespace-pre-wrap break-words text-text-secondary">
          {event.content}
        </div>
      )}
    </div>
  )
}

function ToolPairRow({
  toolName,
  call,
  result,
}: {
  toolName: string
  call?: AgentEvent
  result?: AgentEvent
}) {
  const [open, setOpen] = useState(false)
  const isRunning = Boolean(call && !result)
  const isError = Boolean(result?.isError)
  const durationMs =
    call && result ? Math.max(0, result.timestamp - call.timestamp) : null

  const oneLineArg = call?.content
    ? call.content.replace(/\s+/g, ' ').slice(0, 72)
    : ''

  return (
    <div
      className={`overflow-hidden rounded-xl border transition-colors ${
        isError
          ? 'border-red-500/30 bg-red-500/[0.04]'
          : isRunning
            ? 'border-cyan-500/30 bg-cyan-500/[0.04]'
            : 'border-line bg-bg-surface/80 hover:border-line-strong'
      }`}
    >
      <button
        onClick={() => setOpen((v) => !v)}
        className="flex w-full items-center justify-between gap-3 px-3.5 py-2.5 text-left"
      >
        <div className="flex min-w-0 items-center gap-2.5">
          {isRunning ? (
            <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin text-cyan-400" />
          ) : isError ? (
            <XCircle className="h-3.5 w-3.5 shrink-0 text-red-400" />
          ) : (
            <CheckCircle2 className="h-3.5 w-3.5 shrink-0 text-emerald-400" />
          )}
          <Terminal className="h-3.5 w-3.5 shrink-0 text-text-muted" />
          <span className="shrink-0 font-mono text-xs font-semibold text-text-primary">
            {toolName}
          </span>
          {oneLineArg && (
            <span className="truncate font-mono text-[11px] text-text-muted">
              {oneLineArg}
            </span>
          )}
        </div>

        <div className="flex shrink-0 items-center gap-2 font-mono text-[10.5px] text-text-muted">
          {durationMs !== null && (
            <span className="tabular-nums">
              {durationMs < 1000
                ? `${durationMs}ms`
                : `${(durationMs / 1000).toFixed(2)}s`}
            </span>
          )}
          {open ? (
            <ChevronDown className="h-3.5 w-3.5" />
          ) : (
            <ChevronRight className="h-3.5 w-3.5" />
          )}
        </div>
      </button>

      {open && (
        <div className="space-y-2.5 border-t border-line bg-bg-base/60 p-3.5 font-mono text-[11.5px]">
          {call?.content && (
            <div>
              <div className="mb-1 text-[10px] uppercase tracking-wider text-cyan-400/80">
                Input
              </div>
              <pre className="max-h-48 overflow-auto rounded-lg bg-bg-surface p-2.5 leading-relaxed whitespace-pre-wrap break-all text-text-secondary ring-1 ring-inset ring-white/[0.04]">
                {prettyJson(call.content)}
              </pre>
            </div>
          )}
          {result?.content && (
            <div>
              <div
                className={`mb-1 text-[10px] uppercase tracking-wider ${
                  isError ? 'text-red-400' : 'text-emerald-400/80'
                }`}
              >
                {isError ? 'Error Output' : 'Output'}
              </div>
              <pre className="max-h-56 overflow-auto rounded-lg bg-bg-surface p-2.5 leading-relaxed whitespace-pre-wrap break-all text-text-secondary ring-1 ring-inset ring-white/[0.04]">
                {prettyJson(result.content)}
              </pre>
            </div>
          )}
        </div>
      )}
    </div>
  )
}

export function TimelineView({
  detail,
  liveTail,
  onDelete,
  onCopySuccess,
}: {
  detail: SessionDetail
  /** Ephemeral in-flight text from a native stream (deltas), if any. */
  liveTail?: LiveTail | null
  onDelete: (id: string) => void
  onCopySuccess: (msg: string) => void
}) {
  const { summary, events } = detail
  const items = useMemo(() => groupTimelineEvents(events), [events])
  const tail = liveTail && liveTail.sessionId === summary.id ? liveTail : null

  // Auto-follow the stream unless the user scrolled up to read history.
  const scrollRef = useRef<HTMLDivElement>(null)
  const userScrolledUpRef = useRef(false)

  useEffect(() => {
    userScrolledUpRef.current = false
  }, [summary.id])

  useEffect(() => {
    const el = scrollRef.current
    if (!el || userScrolledUpRef.current) return
    el.scrollTop = el.scrollHeight
  }, [tail?.text, tail?.thinking, items.length])

  const handleScroll = () => {
    const el = scrollRef.current
    if (!el) return
    const distance = el.scrollHeight - el.scrollTop - el.clientHeight
    userScrolledUpRef.current = distance > 28
  }

  const cacheHitRate =
    summary.inputTokens + summary.cacheReadTokens > 0
      ? Math.round(
          (summary.cacheReadTokens / (summary.inputTokens + summary.cacheReadTokens)) * 100
        )
      : 0

  const handleExportJson = () => {
    const blob = new Blob([JSON.stringify(detail, null, 2)], { type: 'application/json' })
    const url = URL.createObjectURL(blob)
    const a = document.createElement('a')
    a.href = url
    a.download = `cclook-${summary.id.replace(/[^a-zA-Z0-9_-]/g, '_')}.json`
    a.click()
    URL.revokeObjectURL(url)
  }

  const handleCopyMarkdown = () => {
    const md = [
      `# ${summary.title}`,
      `- Agent: ${summary.agent}`,
      `- Project: ${summary.projectDir || summary.projectName}`,
      `- Tokens: IN ${summary.inputTokens} / OUT ${summary.outputTokens} / CACHE ${summary.cacheReadTokens}`,
      '',
      ...events
        .filter((e) => e.content)
        .map((e) => `### [${e.kind}] ${e.toolName ?? ''}\n${e.content}\n`),
    ].join('\n')
    navigator.clipboard.writeText(md)
    onCopySuccess('已复制结构化 Markdown 对话记录')
  }

  return (
    <div className="flex h-full flex-col overflow-hidden bg-bg-base">
      {/* Slim Inspector Header */}
      <div className="shrink-0 border-b border-line bg-bg-surface/70 px-6 py-4 backdrop-blur-md">
        <div className="flex items-start justify-between gap-4">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <AgentBadge agent={summary.agent} />
              <StatusPill status={summary.status} />
              {summary.model && (
                <span className="font-mono text-[11px] text-text-muted">
                  {summary.model}
                </span>
              )}
            </div>
            <h2 className="mt-2 truncate text-[15px] font-semibold tracking-tight text-text-primary">
              {summary.title}
            </h2>
            <div className="mt-1 flex flex-wrap items-center gap-x-4 gap-y-1 font-mono text-[11px] text-text-muted">
              <span className="truncate">{summary.projectDir || summary.projectName}</span>
              <span className="tabular-nums">
                耗时 {formatElapsed(summary.startedAt, summary.updatedAt)}
              </span>
              <span className="tabular-nums">
                IN <strong className="text-text-secondary">{formatTokens(summary.inputTokens)}</strong>
              </span>
              <span className="tabular-nums">
                OUT <strong className="text-text-secondary">{formatTokens(summary.outputTokens)}</strong>
              </span>
              {cacheHitRate > 0 && (
                <span className="tabular-nums text-emerald-400">
                  CACHE {cacheHitRate}%
                </span>
              )}
              <span className="tabular-nums text-cyan-400">
                {summary.toolCallCount} tools
              </span>
            </div>
          </div>

          <div className="flex shrink-0 items-center gap-1">
            <button
              onClick={handleCopyMarkdown}
              className="inline-flex items-center gap-1 rounded-lg px-2.5 py-1.5 text-[11.5px] font-medium text-text-secondary transition-colors hover:bg-bg-elevated hover:text-text-primary"
              title="复制 Markdown"
            >
              <Copy className="h-3.5 w-3.5" />
              MD
            </button>
            <button
              onClick={handleExportJson}
              className="inline-flex items-center gap-1 rounded-lg px-2.5 py-1.5 text-[11.5px] font-medium text-text-secondary transition-colors hover:bg-bg-elevated hover:text-text-primary"
              title="导出 JSON"
            >
              <Download className="h-3.5 w-3.5" />
              JSON
            </button>
            <button
              onClick={() => onDelete(summary.id)}
              className="rounded-lg p-1.5 text-text-muted transition-colors hover:bg-red-500/10 hover:text-red-400"
              title="删除此会话"
            >
              <Trash2 className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>
      </div>

      {/* Editorial Conversation Stream */}
      <div
        ref={scrollRef}
        onScroll={handleScroll}
        className="flex-1 overflow-y-auto px-6 py-5"
      >
        <div className="mx-auto max-w-3xl space-y-4">
          {items.length === 0 ? (
            <div className="py-16 text-center text-xs text-text-muted">
              暂无结构化事件内容
            </div>
          ) : (
            items.map((item) => {
              if (item.type === 'tool_pair') {
                return (
                  <ToolPairRow
                    key={item.id}
                    toolName={item.toolName}
                    call={item.call}
                    result={item.result}
                  />
                )
              }

              const ev = item.event
              if (ev.kind === 'user_prompt') {
                return (
                  <div
                    key={ev.id}
                    className="rounded-2xl border border-line bg-bg-surface px-4 py-3.5 shadow-[0_1px_0_rgba(255,255,255,0.03)]"
                  >
                    <div className="mb-1.5 flex items-center justify-between font-mono text-[10.5px] text-text-muted">
                      <span className="uppercase tracking-wider text-amber-400/90">Prompt</span>
                      <span>{new Date(ev.timestamp).toLocaleTimeString('zh-CN')}</span>
                    </div>
                    <div className="whitespace-pre-wrap break-words text-[13.5px] leading-relaxed text-text-primary">
                      {ev.content}
                    </div>
                  </div>
                )
              }

              if (ev.kind === 'thinking') {
                return <ThinkingRow key={ev.id} event={ev} />
              }

              if (ev.kind === 'approval_needed') {
                return (
                  <div
                    key={ev.id}
                    className="flex items-center gap-3 rounded-xl border border-rose-500/35 bg-rose-500/10 px-4 py-3 text-xs text-rose-200"
                  >
                    <AlertTriangle className="h-4 w-4 shrink-0 text-rose-400" />
                    <div className="min-w-0 flex-1">
                      <span className="font-semibold">需要人工授权</span>
                      {ev.content && <span className="ml-2 opacity-85">{ev.content}</span>}
                    </div>
                  </div>
                )
              }

              if (ev.kind === 'text') {
                return (
                  <div key={ev.id} className="space-y-1.5 py-1">
                    <div className="flex items-center justify-between font-mono text-[10.5px] text-text-muted">
                      <span className="flex items-center gap-1.5 text-emerald-400">
                        <Sparkles className="h-3 w-3" />
                        RESPONSE
                      </span>
                      <span>{new Date(ev.timestamp).toLocaleTimeString('zh-CN')}</span>
                    </div>
                    <div className="whitespace-pre-wrap break-words text-[13.5px] leading-[1.7] text-text-primary">
                      {ev.content}
                    </div>
                  </div>
                )
              }

              if (ev.kind === 'session_end') {
                return (
                  <div
                    key={ev.id}
                    className="flex items-center gap-3 py-2 font-mono text-[10px] tracking-widest text-text-muted"
                  >
                    <div className="h-px flex-1 bg-bg-subtle" />
                    <span>COMPLETED · {new Date(ev.timestamp).toLocaleTimeString('zh-CN')}</span>
                    <div className="h-px flex-1 bg-bg-subtle" />
                  </div>
                )
              }

              return (
                <div
                  key={ev.id}
                  className="rounded-xl border border-red-500/30 bg-red-500/10 px-4 py-2.5 text-xs text-red-300"
                >
                  {ev.content || '发生异常'}
                </div>
              )
            })
          )}

          {/* In-flight native stream tail — rendered before the persisted
              events catch up, so the timeline types along with the IDE. */}
          {tail && (tail.thinking || tail.text) && (
            <div className="space-y-4">
              {tail.thinking && (
                <div>
                  <div className="flex items-center gap-2 py-1 font-mono text-[11px] text-amber-400/90">
                    <Brain className="h-3.5 w-3.5" />
                    <span className="font-medium">Thinking</span>
                    <span className="text-[10px] text-text-muted">
                      · {tail.thinking.length} chars
                    </span>
                    <Loader2 className="h-3 w-3 animate-spin text-amber-400/70" />
                  </div>
                  <div className="ml-2 mt-1 border-l-2 border-amber-500/30 pl-4 text-[12.5px] leading-relaxed italic whitespace-pre-wrap break-words text-text-secondary">
                    {tail.thinking}
                  </div>
                </div>
              )}

              {tail.text && (
                <div className="space-y-1.5 py-1">
                  <div className="flex items-center justify-between font-mono text-[10.5px] text-text-muted">
                    <span className="flex items-center gap-1.5 text-emerald-400">
                      <Sparkles className="h-3 w-3" />
                      RESPONSE
                      <span className="rounded bg-emerald-500/10 px-1.5 py-0.5 text-[9.5px] tracking-wider text-emerald-300 uppercase">
                        streaming
                      </span>
                    </span>
                    <span className="tabular-nums">{tail.text.length} chars</span>
                  </div>
                  <div className="whitespace-pre-wrap break-words text-[13.5px] leading-[1.7] text-text-primary">
                    <TypewriterText text={tail.text} instant active />
                  </div>
                </div>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  )
}
