import { memo, useCallback, useEffect, useRef, useState } from 'react'
import {
  AlertTriangle,
  Check,
  Pin,
  PinOff,
  Terminal,
  X,
} from 'lucide-react'
import { api } from '@/lib/api'
import {
  AGENT_META,
  STATUS_META,
  formatElapsed,
  formatTokens,
  type AppSettings,
  type HudCardSnapshot,
  type SessionStatus,
} from '@/types/telemetry'
import { TypewriterText } from '@/components/TypewriterText'

/** Isolated leaf timer updated at 100ms via direct DOM write (zero React re-renders) */
const ElapsedTimer = memo(function ElapsedTimer({
  startedAt,
  completedAt,
  status,
}: {
  startedAt: number
  completedAt?: number | null
  status: SessionStatus
}) {
  const spanRef = useRef<HTMLSpanElement>(null)

  useEffect(() => {
    const update = () => {
      if (spanRef.current) {
        spanRef.current.textContent = formatElapsed(startedAt, completedAt)
      }
    }
    update()

    if (status === 'completed' || status === 'error' || status === 'idle') {
      return
    }
    const id = setInterval(update, 100)
    return () => clearInterval(id)
  }, [startedAt, completedAt, status])

  return (
    <span ref={spanRef} className="font-mono text-[10px] tabular-nums text-white/40">
      {formatElapsed(startedAt, completedAt)}
    </span>
  )
})

const FloatingCard = memo(function FloatingCard({
  card,
  typewriterSpeed,
  pinned,
  showPin,
  onTogglePin,
  onDismiss,
}: {
  card: HudCardSnapshot
  typewriterSpeed: number
  pinned: boolean
  showPin: boolean
  onTogglePin: () => void
  onDismiss: (id: string) => void
}) {
  const agent = AGENT_META[card.agent]
  const status = STATUS_META[card.status]
  const scrollRef = useRef<HTMLDivElement>(null)
  const userScrolledUpRef = useRef(false)

  const handleScroll = useCallback(() => {
    const el = scrollRef.current
    if (!el) return
    const distFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight
    userScrolledUpRef.current = distFromBottom > 28
  }, [])

  const scrollToBottom = useCallback(() => {
    const el = scrollRef.current
    if (!el || userScrolledUpRef.current) return
    el.scrollTop = el.scrollHeight
  }, [])

  useEffect(() => {
    scrollToBottom()
  }, [card.currentTool, card.currentToolInput, card.status, scrollToBottom])

  const isWaiting = card.status === 'waiting_approval'
  const isRunning =
    card.status === 'thinking' ||
    card.status === 'responding' ||
    card.status === 'tool_running'

  return (
    <div
      className={`group animate-card-in relative flex flex-col overflow-hidden rounded-2xl transition-colors duration-300 ${
        isWaiting ? 'hud-glass-alert' : 'hud-glass'
      }`}
    >
      {/* Top Drag Header */}
      <div
        data-tauri-drag-region
        className="flex cursor-grab items-center justify-between gap-2 px-3.5 pt-2.5 pb-1.5 active:cursor-grabbing"
      >
        <div data-tauri-drag-region className="flex min-w-0 items-center gap-2">
          <span
            className={`h-2 w-2 shrink-0 rounded-full ${status.dotColor} ${
              status.pulse ? 'animate-pulse' : ''
            } ${isWaiting ? 'approval-pulse' : ''}`}
          />
          <span
            data-tauri-drag-region
            className="font-mono text-[11px] font-semibold tracking-tight"
            style={{ color: agent.accent }}
          >
            {agent.label}
          </span>
          <span data-tauri-drag-region className="text-white/25">·</span>
          <span
            data-tauri-drag-region
            className="truncate text-[11.5px] font-medium text-white/85"
          >
            {card.projectName}
          </span>
        </div>

        <div className="flex shrink-0 items-center gap-1.5">
          <span className={`text-[10.5px] font-medium ${status.textColor}`}>
            {status.label}
          </span>
          <ElapsedTimer
            startedAt={card.startedAt}
            completedAt={card.completedAt}
            status={card.status}
          />

          <div className="ml-0.5 flex items-center gap-0.5 opacity-0 transition-opacity duration-150 group-hover:opacity-100">
            {showPin && (
              <button
                onClick={onTogglePin}
                className={`rounded-md p-1 transition-colors ${
                  pinned
                    ? 'text-amber-300 hover:bg-white/10'
                    : 'text-white/50 hover:bg-white/10 hover:text-white/90'
                }`}
                title={pinned ? '取消固定' : '固定浮窗'}
              >
                {pinned ? <Pin className="h-3 w-3" /> : <PinOff className="h-3 w-3" />}
              </button>
            )}
            <button
              onClick={() => onDismiss(card.sessionId)}
              className="rounded-md p-1 text-white/50 transition-colors hover:bg-white/10 hover:text-white/90"
              title="收起"
            >
              <X className="h-3 w-3" />
            </button>
          </div>
        </div>
      </div>

      {/* Waiting Approval Strip */}
      {isWaiting && (
        <div className="mx-3 mb-1.5 flex items-center gap-2 rounded-lg bg-rose-500/20 px-2.5 py-1.5 text-[11.5px] text-rose-100">
          <AlertTriangle className="h-3.5 w-3.5 shrink-0 text-rose-300" />
          <span className="truncate font-medium">
            {card.approvalMessage || '等待你确认操作权限'}
          </span>
        </div>
      )}

      {/* Lyric-like Async Stream Body */}
      <div
        ref={scrollRef}
        onScroll={handleScroll}
        className="max-h-36 space-y-2 overflow-y-auto px-3.5 py-1.5 text-[12.5px] leading-[1.6]"
      >
        {card.currentTool && (
          <div className="rounded-xl bg-cyan-400/[0.11] px-2.5 py-1.5 backdrop-blur-sm">
            <div className="flex items-center gap-1.5 font-mono text-[11px] font-semibold text-cyan-200">
              <Terminal className="h-3 w-3 shrink-0 text-cyan-300" />
              <span>{card.currentTool}</span>
            </div>
            {card.currentToolInput && (
              <pre className="mt-1 max-h-12 overflow-hidden whitespace-pre-wrap break-all font-mono text-[10.5px] leading-snug text-cyan-50/75">
                {card.currentToolInput.slice(0, 180)}
              </pre>
            )}
          </div>
        )}

        {card.thinkingText && (
          <div className="border-l-2 border-amber-300/45 pl-2.5 text-[12px] italic text-amber-100/80 whitespace-pre-wrap break-words">
            <TypewriterText
              text={card.thinkingText}
              instant={card.isNativeStream}
              speedCps={typewriterSpeed}
              active={card.status === 'thinking'}
              onAdvance={scrollToBottom}
            />
          </div>
        )}

        {card.responseText && (
          <div className="whitespace-pre-wrap break-words text-[12.5px] text-white/95 drop-shadow-[0_1px_2px_rgba(0,0,0,0.45)]">
            <TypewriterText
              text={card.responseText}
              instant={card.isNativeStream}
              speedCps={typewriterSpeed}
              active={card.status === 'responding'}
              onAdvance={scrollToBottom}
            />
          </div>
        )}

        {!card.thinkingText && !card.responseText && !card.currentTool && (
          <div className="flex items-center gap-2 py-1 text-[12px] text-white/75">
            {card.status === 'completed' && (
              <Check className="h-3.5 w-3.5 shrink-0 text-emerald-300" />
            )}
            <span className="truncate">{card.title || '等待输出…'}</span>
            {isRunning && <span className="typewriter-cursor" />}
          </div>
        )}
      </div>

      {/* Translucent Token Footer */}
      <div
        data-tauri-drag-region
        className="flex cursor-grab items-center justify-between px-3.5 pt-1 pb-2 font-mono text-[10px] tabular-nums text-white/45 active:cursor-grabbing"
      >
        <div data-tauri-drag-region className="flex items-center gap-2.5">
          <span>
            in <span className="text-white/80">{formatTokens(card.inputTokens)}</span>
          </span>
          <span>
            out <span className="text-white/80">{formatTokens(card.outputTokens)}</span>
          </span>
          {card.cacheReadTokens > 0 && (
            <span className="text-emerald-300/80">
              cache {formatTokens(card.cacheReadTokens)}
            </span>
          )}
        </div>
        {card.model && (
          <span
            data-tauri-drag-region
            className="max-w-[140px] truncate text-[9.5px] text-white/35"
          >
            {card.model}
          </span>
        )}
      </div>
    </div>
  )
})

export default function HudApp() {
  const [cards, setCards] = useState<HudCardSnapshot[]>([])
  const [pinned, setPinned] = useState(false)
  const [settings, setSettings] = useState<AppSettings | null>(null)

  useEffect(() => {
    api.getSettings().then(setSettings).catch(() => {})
    api.getActiveHudCards().then(setCards).catch(() => {})

    let unlisten: (() => void) | undefined
    api.onHudUpdate((next) => setCards(next)).then((fn) => {
      unlisten = fn
    })
    return () => {
      unlisten?.()
    }
  }, [])

  const togglePin = useCallback(async () => {
    setPinned((prev) => {
      const next = !prev
      api.setHudPinned(next)
      return next
    })
  }, [])

  const handleDismiss = useCallback(async (sessionId: string) => {
    await api.dismissHudCard(sessionId)
  }, [])

  const opacity = settings?.hudOpacity ?? 0.96
  const speed = settings?.hudTypewriterSpeed ?? 42

  return (
    <div
      className="flex h-screen w-screen flex-col gap-2.5 p-2"
      style={{ opacity }}
    >
      {cards.length === 0 ? (
        <div
          data-tauri-drag-region
          className="group hud-glass animate-card-in flex cursor-grab items-center justify-between rounded-2xl px-4 py-3 active:cursor-grabbing"
        >
          <div data-tauri-drag-region className="flex items-center gap-2.5">
            <span className="h-2 w-2 rounded-full bg-amber-400/80 animate-pulse" />
            <div>
              <p className="text-xs font-medium text-white/90">CC Look 监听中</p>
              <p className="text-[10.5px] text-white/45">
                Agent 开始工作时将自动浮现思考与回答
              </p>
            </div>
          </div>

          <button
            onClick={togglePin}
            className="rounded-lg p-1.5 text-white/45 transition-colors hover:bg-white/10 hover:text-white/90"
            title="隐藏浮窗"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      ) : (
        <div className="flex-1 space-y-2.5 overflow-y-auto">
          {cards.map((card, idx) => (
            <FloatingCard
              key={card.sessionId}
              card={card}
              typewriterSpeed={speed}
              pinned={pinned}
              showPin={idx === 0}
              onTogglePin={togglePin}
              onDismiss={handleDismiss}
            />
          ))}
        </div>
      )}
    </div>
  )
}
