import { create } from 'zustand'
import { api } from '@/lib/api'
import type {
  AdapterStatus,
  AgentEvent,
  AgentKind,
  AppSettings,
  DashboardStats,
  HudCardSnapshot,
  LiveTail,
  SessionDetail,
  SessionSummary,
} from '@/types/telemetry'

interface TelemetryStore {
  settings: AppSettings | null
  adapters: AdapterStatus[]
  sessions: SessionSummary[]
  selectedSessionId: string | null
  selectedDetail: SessionDetail | null
  /** Ephemeral tail of a native stream for the selected session (deltas only). */
  liveTail: LiveTail | null
  hudCards: HudCardSnapshot[]
  stats: DashboardStats | null
  agentFilter: AgentKind | null
  searchQuery: string
  loadingSessions: boolean
  busyAdapter: AgentKind | null
  toast: { message: string; type: 'ok' | 'err' } | null

  init: () => Promise<() => void>
  showToast: (message: string, type?: 'ok' | 'err') => void
  fetchSettings: () => Promise<void>
  updateSettings: (next: AppSettings) => Promise<void>
  fetchAdapters: () => Promise<void>
  toggleAdapterHook: (agent: AgentKind, currentlyInstalled: boolean) => Promise<void>
  fetchSessions: () => Promise<void>
  selectSession: (sessionId: string | null) => Promise<void>
  deleteSession: (sessionId: string) => Promise<void>
  clearAllSessions: () => Promise<void>
  fetchStats: () => Promise<void>
  setAgentFilter: (agent: AgentKind | null) => void
  setSearchQuery: (q: string) => void
  simulateDemo: (agent?: AgentKind) => Promise<void>
}

export const useTelemetryStore = create<TelemetryStore>((set, get) => ({
  settings: null,
  adapters: [],
  sessions: [],
  selectedSessionId: null,
  selectedDetail: null,
  liveTail: null,
  hudCards: [],
  stats: null,
  agentFilter: null,
  searchQuery: '',
  loadingSessions: false,
  busyAdapter: null,
  toast: null,

  showToast: (message, type = 'ok') => {
    set({ toast: { message, type } })
    setTimeout(() => {
      if (get().toast?.message === message) {
        set({ toast: null })
      }
    }, 3200)
  },

  init: async () => {
    await Promise.all([
      get().fetchSettings(),
      get().fetchAdapters(),
      get().fetchSessions(),
      get().fetchStats(),
      api.getActiveHudCards().then((cards) => set({ hudCards: cards })).catch(() => {}),
    ])

    let refreshTimer: ReturnType<typeof setTimeout> | null = null
    const scheduleRefresh = (sessionId?: string) => {
      if (refreshTimer) return
      refreshTimer = setTimeout(async () => {
        refreshTimer = null
        await get().fetchSessions()
        await get().fetchStats()
        const activeId = get().selectedSessionId
        if (activeId && (!sessionId || sessionId === activeId)) {
          const detail = await api.getSessionDetail(activeId).catch(() => null)
          if (detail) set({ selectedDetail: detail })
        }
      }, 280)
    }

    const unlistenHud = await api.onHudUpdate((cards) => {
      set({ hudCards: cards })
    })

    const unlistenEvent = await api.onTelemetryEvent((ev) => {
      if (!ev.isDelta) {
        // A landed full event supersedes the ephemeral tail for that session.
        if (
          (ev.kind === 'text' || ev.kind === 'thinking') &&
          liveBuf?.sessionId === ev.sessionId
        ) {
          clearLiveTail()
        }
        scheduleRefresh(ev.sessionId)
        return
      }
      absorbDelta(ev)
    })

    return () => {
      if (refreshTimer) clearTimeout(refreshTimer)
      unlistenHud()
      unlistenEvent()
    }
  },

  fetchSettings: async () => {
    const settings = await api.getSettings()
    applyThemeClass(settings.theme)
    set({ settings })
  },

  updateSettings: async (next) => {
    const saved = await api.saveSettings(next)
    applyThemeClass(saved.theme)
    set({ settings: saved })
    get().showToast('设置已保存并生效')
  },

  fetchAdapters: async () => {
    const adapters = await api.listAdapters()
    set({ adapters })
  },

  toggleAdapterHook: async (agent, currentlyInstalled) => {
    set({ busyAdapter: agent })
    try {
      const updated = currentlyInstalled
        ? await api.uninstallAdapterHook(agent)
        : await api.installAdapterHook(agent)
      set((state) => ({
        adapters: state.adapters.map((a) => (a.agent === agent ? updated : a)),
      }))
      get().showToast(
        currentlyInstalled
          ? `已卸载 ${updated.name} 的 CC Look Hook`
          : `已一键接入 ${updated.name}（零代理无损配置）`
      )
    } catch (err) {
      get().showToast(`操作失败: ${String(err)}`, 'err')
    } finally {
      set({ busyAdapter: null })
    }
  },

  fetchSessions: async () => {
    set({ loadingSessions: true })
    try {
      const { agentFilter, searchQuery } = get()
      const sessions = await api.listSessions({
        agent: agentFilter,
        search: searchQuery || null,
        limit: 120,
      })
      set({ sessions })
    } finally {
      set({ loadingSessions: false })
    }
  },

  selectSession: async (sessionId) => {
    set({ selectedSessionId: sessionId })
    clearLiveTail()
    if (!sessionId) {
      set({ selectedDetail: null })
      return
    }
    const detail = await api.getSessionDetail(sessionId)
    set({ selectedDetail: detail })
  },

  deleteSession: async (sessionId) => {
    await api.deleteSession(sessionId)
    set((state) => ({
      sessions: state.sessions.filter((s) => s.id !== sessionId),
      selectedSessionId:
        state.selectedSessionId === sessionId ? null : state.selectedSessionId,
      selectedDetail:
        state.selectedSessionId === sessionId ? null : state.selectedDetail,
    }))
    await get().fetchStats()
  },

  clearAllSessions: async () => {
    await api.clearAllSessions()
    set({ sessions: [], selectedSessionId: null, selectedDetail: null })
    await get().fetchStats()
    get().showToast('已清空所有历史会话并压缩数据库')
  },

  fetchStats: async () => {
    const stats = await api.getDashboardStats()
    set({ stats })
  },

  setAgentFilter: (agent) => {
    set({ agentFilter: agent })
    get().fetchSessions()
  },

  setSearchQuery: (q) => {
    set({ searchQuery: q })
    get().fetchSessions()
  },

  simulateDemo: async (agent) => {
    const sessionId = await api.simulateDemoSession(agent)
    get().showToast('已启动模拟 Agent 流程，观察桌面 HUD 浮窗')
    setTimeout(() => {
      get().selectSession(sessionId)
    }, 400)
  },
}))

// ---------------------------------------------------------------------------
// Native-stream tail (Antigravity LS chunks, OpenCode SSE deltas)
// ---------------------------------------------------------------------------

interface TailBuf {
  sessionId: string
  deltaKey: string | null
  thinking: string
  text: string
  source: string
}

let liveBuf: TailBuf | null = null
let liveTimer: ReturnType<typeof setTimeout> | null = null

const LIVE_TAIL_CAP = 20_000

function scheduleLiveFlush() {
  if (liveTimer) return
  liveTimer = setTimeout(() => {
    liveTimer = null
    const buf = liveBuf
    if (!buf) return
    const tail: LiveTail = {
      sessionId: buf.sessionId,
      deltaKey: buf.deltaKey,
      thinking: buf.thinking,
      text: buf.text,
      source: buf.source,
      updatedAt: Date.now(),
    }
    useTelemetryStore.setState({ liveTail: tail })
  }, 60)
}

function clearLiveTail() {
  liveBuf = null
  if (liveTimer) {
    clearTimeout(liveTimer)
    liveTimer = null
  }
  if (useTelemetryStore.getState().liveTail) {
    useTelemetryStore.setState({ liveTail: null })
  }
}

/** Accumulate one delta into the selected session's ephemeral tail. */
function absorbDelta(ev: AgentEvent) {
  if (ev.kind !== 'text' && ev.kind !== 'thinking') return
  const activeId = useTelemetryStore.getState().selectedSessionId
  if (!activeId || ev.sessionId !== activeId) return

  if (!liveBuf || liveBuf.sessionId !== ev.sessionId) {
    liveBuf = {
      sessionId: ev.sessionId,
      deltaKey: ev.deltaKey ?? null,
      thinking: '',
      text: '',
      source: ev.source,
    }
  }
  if (ev.deltaKey) liveBuf.deltaKey = ev.deltaKey
  liveBuf.source = ev.source
  const piece = ev.content ?? ''
  if (ev.kind === 'thinking') {
    liveBuf.thinking = (liveBuf.thinking + piece).slice(-LIVE_TAIL_CAP)
  } else {
    liveBuf.text = (liveBuf.text + piece).slice(-LIVE_TAIL_CAP)
  }
  scheduleLiveFlush()
}

function applyThemeClass(theme: 'dark' | 'light') {
  const root = document.documentElement
  if (theme === 'dark') {
    root.classList.add('dark')
  } else {
    root.classList.remove('dark')
  }
}
