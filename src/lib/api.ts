import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type {
  AdapterStatus,
  AgentEvent,
  AgentKind,
  AppSettings,
  DashboardStats,
  HudCardSnapshot,
  SessionDetail,
  SessionSummary,
} from '@/types/telemetry'

export const api = {
  getSettings: () => invoke<AppSettings>('get_settings'),
  saveSettings: (settings: AppSettings) =>
    invoke<AppSettings>('save_settings', { settings }),

  listAdapters: () => invoke<AdapterStatus[]>('list_adapters'),
  installAdapterHook: (agent: AgentKind) =>
    invoke<AdapterStatus>('install_adapter_hook', { agent }),
  uninstallAdapterHook: (agent: AgentKind) =>
    invoke<AdapterStatus>('uninstall_adapter_hook', { agent }),

  listSessions: (params?: {
    agent?: AgentKind | null
    search?: string | null
    limit?: number
    offset?: number
  }) =>
    invoke<SessionSummary[]>('list_sessions', {
      agent: params?.agent ?? null,
      search: params?.search ?? null,
      limit: params?.limit ?? 100,
      offset: params?.offset ?? 0,
    }),

  getSessionDetail: (sessionId: string) =>
    invoke<SessionDetail | null>('get_session_detail', { sessionId }),

  deleteSession: (sessionId: string) =>
    invoke<void>('delete_session', { sessionId }),

  clearAllSessions: () => invoke<void>('clear_all_sessions'),

  getDashboardStats: () => invoke<DashboardStats>('get_dashboard_stats'),

  getActiveHudCards: () => invoke<HudCardSnapshot[]>('get_active_hud_cards'),
  dismissHudCard: (sessionId: string) =>
    invoke<void>('dismiss_hud_card', { sessionId }),
  setHudPinned: (pinned: boolean) => invoke<void>('set_hud_pinned', { pinned }),
  toggleHudWindow: () => invoke<boolean>('toggle_hud_window'),

  simulateDemoSession: (agent?: AgentKind) =>
    invoke<string>('simulate_demo_session', { agent: agent ?? null }),

  onHudUpdate: (cb: (cards: HudCardSnapshot[]) => void): Promise<UnlistenFn> =>
    listen<HudCardSnapshot[]>('telemetry:hud-update', (ev) => cb(ev.payload)),

  onTelemetryEvent: (cb: (event: AgentEvent) => void): Promise<UnlistenFn> =>
    listen<AgentEvent>('telemetry:event', (ev) => cb(ev.payload)),
}
