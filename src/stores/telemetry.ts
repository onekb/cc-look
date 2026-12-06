import { create } from 'zustand'
import { api } from '@/lib/api'
import type {
  AdapterStatus,
  AgentKind,
  AppSettings,
  DashboardStats,
  HudCardSnapshot,
  SessionDetail,
  SessionSummary,
} from '@/types/telemetry'

interface TelemetryStore {
  settings: AppSettings | null
  adapters: AdapterStatus[]
  sessions: SessionSummary[]
  selectedSessionId: string | null
  selectedDetail: SessionDetail | null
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
        scheduleRefresh(ev.sessionId)
      }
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

function applyThemeClass(theme: 'dark' | 'light') {
  const root = document.documentElement
  if (theme === 'dark') {
    root.classList.add('dark')
  } else {
    root.classList.remove('dark')
  }
}
