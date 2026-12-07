export type AgentKind =
  | 'claude_code'
  | 'codex'
  | 'antigravity'
  | 'zcode'
  | 'opencode'

export type SessionStatus =
  | 'thinking'
  | 'responding'
  | 'tool_running'
  | 'waiting_approval'
  | 'idle'
  | 'completed'
  | 'error'

export type EventKind =
  | 'session_start'
  | 'user_prompt'
  | 'thinking'
  | 'text'
  | 'tool_start'
  | 'tool_end'
  | 'approval_needed'
  | 'usage'
  | 'session_end'
  | 'error'

export interface AgentEvent {
  id: string
  agent: AgentKind
  sessionId: string
  projectDir?: string | null
  kind: EventKind
  content?: string | null
  toolName?: string | null
  toolCallId?: string | null
  isDelta: boolean
  /** Groups deltas of the same upstream message (Antigravity messageId, …). */
  deltaKey?: string | null
  isError: boolean
  model?: string | null
  inputTokens?: number | null
  outputTokens?: number | null
  cacheReadTokens?: number | null
  cacheWriteTokens?: number | null
  source: string
  timestamp: number
}

export interface SessionSummary {
  id: string
  agent: AgentKind
  projectDir?: string | null
  projectName: string
  title: string
  status: SessionStatus
  model?: string | null
  inputTokens: number
  outputTokens: number
  cacheReadTokens: number
  cacheWriteTokens: number
  toolCallCount: number
  startedAt: number
  updatedAt: number
}

export interface SessionDetail {
  summary: SessionSummary
  events: AgentEvent[]
}

export interface HudCardSnapshot {
  sessionId: string
  agent: AgentKind
  projectName: string
  title: string
  status: SessionStatus
  model?: string | null
  currentTool?: string | null
  currentToolInput?: string | null
  approvalMessage?: string | null
  thinkingText: string
  responseText: string
  lastToolResult?: string | null
  inputTokens: number
  outputTokens: number
  cacheReadTokens: number
  startedAt: number
  updatedAt: number
  completedAt?: number | null
  isNativeStream: boolean
}

export interface AppSettings {
  theme: 'dark' | 'light'
  ingestPort: number
  hudEnabled: boolean
  hudAutoHideSeconds: number
  hudOpacity: number
  hudTypewriterSpeed: number
  notifyOnApproval: boolean
  notifyOnComplete: boolean
  logRetentionDays: number
  autoStart: boolean
  minimizeToTray: boolean
  opencodeServerUrl: string
  /** Subscribe to Antigravity's local language-server state stream. */
  antigravityLiveStream: boolean
  /** Manual override, e.g. `http://127.0.0.1:64503`; empty = auto-discover. */
  antigravityLsAddress: string
}

export interface AdapterStatus {
  agent: AgentKind
  name: string
  description: string
  detected: boolean
  hookInstalled: boolean
  watcherActive: boolean
  streamMode: string
  configPath: string
  watchPaths: string[]
  capabilities: string[]
  /** Antigravity only: language-server live stream health. */
  liveStreamActive: boolean
  liveStreamEndpoint?: string | null
  liveStreamConversations: number
  liveStreamError?: string | null
}

/** Ephemeral tail of a native stream, accumulated client-side from deltas. */
export interface LiveTail {
  sessionId: string
  deltaKey?: string | null
  thinking: string
  text: string
  source: string
  updatedAt: number
}

export interface AgentBreakdown {
  agent: AgentKind
  sessions: number
  inputTokens: number
  outputTokens: number
  cacheReadTokens: number
  toolCalls: number
}

export interface DailyMetric {
  date: string
  sessions: number
  inputTokens: number
  outputTokens: number
  toolCalls: number
}

export interface DashboardStats {
  totalSessions: number
  activeSessions: number
  totalInputTokens: number
  totalOutputTokens: number
  totalCacheReadTokens: number
  totalToolCalls: number
  dbSizeBytes: number
  byAgent: AgentBreakdown[]
  daily: DailyMetric[]
}

export const AGENT_META: Record<
  AgentKind,
  {
    label: string
    short: string
    accent: string
    badgeBg: string
    badgeText: string
    ring: string
  }
> = {
  claude_code: {
    label: 'Claude Code',
    short: 'CC',
    accent: '#D97757',
    badgeBg: 'bg-orange-500/12',
    badgeText: 'text-orange-400',
    ring: 'ring-orange-500/25',
  },
  codex: {
    label: 'Codex CLI',
    short: 'CX',
    accent: '#10B981',
    badgeBg: 'bg-emerald-500/12',
    badgeText: 'text-emerald-400',
    ring: 'ring-emerald-500/25',
  },
  antigravity: {
    label: 'Antigravity',
    short: 'AG',
    accent: '#38BDF8',
    badgeBg: 'bg-sky-500/12',
    badgeText: 'text-sky-400',
    ring: 'ring-sky-500/25',
  },
  zcode: {
    label: 'ZCode',
    short: 'ZC',
    accent: '#F59E0B',
    badgeBg: 'bg-amber-500/12',
    badgeText: 'text-amber-400',
    ring: 'ring-amber-500/25',
  },
  opencode: {
    label: 'OpenCode',
    short: 'OC',
    accent: '#2DD4BF',
    badgeBg: 'bg-teal-500/12',
    badgeText: 'text-teal-400',
    ring: 'ring-teal-500/25',
  },
}

export const STATUS_META: Record<
  SessionStatus,
  {
    label: string
    barColor: string
    dotColor: string
    textColor: string
    pulse?: boolean
  }
> = {
  thinking: {
    label: '思考中',
    barColor: 'bg-amber-400',
    dotColor: 'bg-amber-400',
    textColor: 'text-amber-400',
    pulse: true,
  },
  responding: {
    label: '输出回答',
    barColor: 'bg-emerald-400',
    dotColor: 'bg-emerald-400',
    textColor: 'text-emerald-400',
    pulse: true,
  },
  tool_running: {
    label: '执行工具',
    barColor: 'bg-cyan-400',
    dotColor: 'bg-cyan-400',
    textColor: 'text-cyan-400',
    pulse: true,
  },
  waiting_approval: {
    label: '等待授权',
    barColor: 'bg-rose-500',
    dotColor: 'bg-rose-500',
    textColor: 'text-rose-400',
    pulse: true,
  },
  idle: {
    label: '空闲',
    barColor: 'bg-zinc-500',
    dotColor: 'bg-zinc-500',
    textColor: 'text-zinc-400',
  },
  completed: {
    label: '已完成',
    barColor: 'bg-emerald-500/70',
    dotColor: 'bg-emerald-500',
    textColor: 'text-emerald-400',
  },
  error: {
    label: '异常',
    barColor: 'bg-red-500',
    dotColor: 'bg-red-500',
    textColor: 'text-red-400',
  },
}

export function formatTokens(n?: number | null): string {
  if (!n) return '0'
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(2)}M`
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}k`
  return String(n)
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`
}

export function formatRelativeTime(ts: number): string {
  const diff = Math.max(0, Date.now() - ts)
  const sec = Math.floor(diff / 1000)
  if (sec < 5) return '刚刚'
  if (sec < 60) return `${sec}s 前`
  const min = Math.floor(sec / 60)
  if (min < 60) return `${min}m 前`
  const hr = Math.floor(min / 60)
  if (hr < 24) return `${hr}h 前`
  return new Date(ts).toLocaleDateString('zh-CN', { month: '2-digit', day: '2-digit' })
}

export function formatElapsed(startedAt: number, endAt?: number | null): string {
  const ms = Math.max(0, (endAt ?? Date.now()) - startedAt)
  const sec = ms / 1000
  if (sec < 60) return `${sec.toFixed(1)}s`
  const m = Math.floor(sec / 60)
  const s = Math.floor(sec % 60)
  return `${m}m ${s}s`
}
