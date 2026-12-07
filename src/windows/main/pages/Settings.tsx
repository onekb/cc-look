import { useEffect, useState } from 'react'
import { Moon, Sun, Trash2 } from 'lucide-react'
import { Toggle } from '@/components/Toggle'
import { useTelemetryStore } from '@/stores/telemetry'
import { formatBytes, type AppSettings } from '@/types/telemetry'

export function Settings() {
  const { settings, stats, updateSettings, clearAllSessions } = useTelemetryStore()
  const [form, setForm] = useState<AppSettings | null>(settings)
  const [confirmClear, setConfirmClear] = useState(false)

  useEffect(() => {
    if (settings) setForm(settings)
  }, [settings])

  if (!form) {
    return (
      <div className="flex h-full items-center justify-center text-xs text-text-muted">
        加载配置中…
      </div>
    )
  }

  const patchAndSave = (partial: Partial<AppSettings>) => {
    const next = { ...form, ...partial }
    setForm(next)
    updateSettings(next)
  }

  return (
    <div className="flex h-full flex-col overflow-hidden">
      <header
        data-tauri-drag-region
        className="flex h-12 shrink-0 items-center justify-between border-b border-line bg-bg-surface/65 px-6 backdrop-blur-md"
      >
        <h1 className="text-[13.5px] font-semibold tracking-tight text-text-primary">
          偏好设置
        </h1>
        <span className="font-mono text-[10.5px] text-text-muted">
          更改即自动生效
        </span>
      </header>

      <div className="flex-1 overflow-y-auto px-6 py-6">
        <div className="mx-auto max-w-2xl space-y-6">
          {/* Appearance */}
          <section>
            <h2 className="mb-2 px-1 font-mono text-[10.5px] font-semibold uppercase tracking-widest text-text-muted">
              外观
            </h2>
            <div className="flex items-center justify-between rounded-xl border border-line bg-bg-surface px-4 py-3">
              <div>
                <div className="text-[13px] font-medium text-text-primary">主题模式</div>
                <div className="text-[11px] text-text-muted">
                  主控制台配色（桌面 HUD 始终保持磨砂半透明）
                </div>
              </div>
              <div className="flex items-center gap-1 rounded-lg border border-line bg-bg-base p-0.5">
                <button
                  onClick={() => patchAndSave({ theme: 'dark' })}
                  className={`inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-xs font-medium transition-colors ${
                    form.theme === 'dark'
                      ? 'bg-bg-elevated text-amber-400 shadow-xs'
                      : 'text-text-muted hover:text-text-primary'
                  }`}
                >
                  <Moon className="h-3 w-3" />
                  深色
                </button>
                <button
                  onClick={() => patchAndSave({ theme: 'light' })}
                  className={`inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-xs font-medium transition-colors ${
                    form.theme === 'light'
                      ? 'bg-bg-surface text-amber-500 shadow-xs'
                      : 'text-text-muted hover:text-text-primary'
                  }`}
                >
                  <Sun className="h-3 w-3" />
                  浅色
                </button>
              </div>
            </div>
          </section>

          {/* Desktop HUD */}
          <section>
            <h2 className="mb-2 px-1 font-mono text-[10.5px] font-semibold uppercase tracking-widest text-text-muted">
              桌面流式 HUD 浮窗
            </h2>
            <div className="divide-y divide-[var(--border-subtle)] overflow-hidden rounded-xl border border-line bg-bg-surface">
              <div className="flex items-center justify-between px-4 py-3">
                <div>
                  <div className="text-[13px] font-medium text-text-primary">
                    Agent 活动时自动弹出浮窗
                  </div>
                  <div className="text-[11px] text-text-muted">
                    结束后自动按倒计时淡出隐藏
                  </div>
                </div>
                <Toggle
                  checked={form.hudEnabled}
                  onChange={(v) => patchAndSave({ hudEnabled: v })}
                />
              </div>

              <div className="flex items-center justify-between gap-4 px-4 py-3">
                <div>
                  <div className="text-[13px] font-medium text-text-primary">
                    浮窗整体不透明度
                  </div>
                  <div className="font-mono text-[11px] text-text-muted">
                    {Math.round(form.hudOpacity * 100)}%
                  </div>
                </div>
                <input
                  type="range"
                  min={0.5}
                  max={1}
                  step={0.02}
                  value={form.hudOpacity}
                  onChange={(e) => setForm({ ...form, hudOpacity: Number(e.target.value) })}
                  onMouseUp={() => updateSettings(form)}
                  onTouchEnd={() => updateSettings(form)}
                  className="w-40 accent-amber-500"
                />
              </div>

              <div className="flex items-center justify-between gap-4 px-4 py-3">
                <div>
                  <div className="text-[13px] font-medium text-text-primary">
                    打字机吐字基准速度
                  </div>
                  <div className="font-mono text-[11px] text-text-muted">
                    {form.hudTypewriterSpeed} 字 / 秒（长文本自动平滑加速）
                  </div>
                </div>
                <input
                  type="range"
                  min={15}
                  max={120}
                  step={5}
                  value={form.hudTypewriterSpeed}
                  onChange={(e) =>
                    setForm({ ...form, hudTypewriterSpeed: Number(e.target.value) })
                  }
                  onMouseUp={() => updateSettings(form)}
                  onTouchEnd={() => updateSettings(form)}
                  className="w-40 accent-amber-500"
                />
              </div>

              <div className="flex items-center justify-between px-4 py-3">
                <div>
                  <div className="text-[13px] font-medium text-text-primary">
                    完成后停留时间（秒）
                  </div>
                </div>
                <input
                  type="number"
                  min={2}
                  max={120}
                  value={form.hudAutoHideSeconds}
                  onChange={(e) =>
                    setForm({ ...form, hudAutoHideSeconds: Number(e.target.value) || 8 })
                  }
                  onBlur={() => updateSettings(form)}
                  className="w-20 rounded-lg border border-line bg-bg-base px-2.5 py-1 text-right font-mono text-xs text-text-primary focus:border-amber-500/50 focus:outline-none"
                />
              </div>
            </div>
          </section>

          {/* Notifications & System */}
          <section>
            <h2 className="mb-2 px-1 font-mono text-[10.5px] font-semibold uppercase tracking-widest text-text-muted">
              通知与系统
            </h2>
            <div className="divide-y divide-[var(--border-subtle)] overflow-hidden rounded-xl border border-line bg-bg-surface">
              {(
                [
                  ['notifyOnApproval', '等待授权时推送系统通知', 'Agent 卡在权限审批时立即提醒'],
                  ['notifyOnComplete', '任务完成时推送系统通知', '后台长任务完成时通知回来查看'],
                  ['minimizeToTray', '关闭主窗时最小化到托盘', '保持后台监听与桌面 HUD 在线'],
                  ['autoStart', '开机自动启动', '登录系统时静默启动 CC Look'],
                ] as const
              ).map(([key, title, desc]) => (
                <div key={key} className="flex items-center justify-between px-4 py-3">
                  <div>
                    <div className="text-[13px] font-medium text-text-primary">{title}</div>
                    <div className="text-[11px] text-text-muted">{desc}</div>
                  </div>
                  <Toggle
                    checked={form[key]}
                    onChange={(v) => patchAndSave({ [key]: v })}
                  />
                </div>
              ))}
            </div>
          </section>

          {/* Sidecar & Storage */}
          <section>
            <h2 className="mb-2 px-1 font-mono text-[10.5px] font-semibold uppercase tracking-widest text-text-muted">
              旁路端口与存储
            </h2>
            <div className="divide-y divide-[var(--border-subtle)] overflow-hidden rounded-xl border border-line bg-bg-surface">
              <div className="flex items-center justify-between px-4 py-3">
                <div>
                  <div className="text-[13px] font-medium text-text-primary">
                    本地 Hook 接收端口
                  </div>
                  <div className="text-[11px] text-text-muted">修改后重启应用生效</div>
                </div>
                <input
                  type="number"
                  min={1024}
                  max={65535}
                  value={form.ingestPort}
                  onChange={(e) =>
                    setForm({ ...form, ingestPort: Number(e.target.value) || 5055 })
                  }
                  onBlur={() => updateSettings(form)}
                  className="w-24 rounded-lg border border-line bg-bg-base px-2.5 py-1 text-right font-mono text-xs text-text-primary focus:border-amber-500/50 focus:outline-none"
                />
              </div>

              <div className="flex items-center justify-between gap-4 px-4 py-3">
                <div>
                  <div className="text-[13px] font-medium text-text-primary">
                    OpenCode SSE 地址
                  </div>
                </div>
                <input
                  type="text"
                  value={form.opencodeServerUrl}
                  onChange={(e) => setForm({ ...form, opencodeServerUrl: e.target.value })}
                  onBlur={() => updateSettings(form)}
                  className="w-56 rounded-lg border border-line bg-bg-base px-2.5 py-1 font-mono text-xs text-text-primary focus:border-amber-500/50 focus:outline-none"
                />
              </div>

              <div className="flex items-center justify-between gap-4 px-4 py-3">
                <div>
                  <div className="text-[13px] font-medium text-text-primary">
                    Antigravity 实时流
                  </div>
                  <div className="text-[11px] text-text-muted">
                    直连本地 language server 的状态流，逐字同步 IDE 输出
                  </div>
                </div>
                <Toggle
                  checked={form.antigravityLiveStream}
                  onChange={(v) => patchAndSave({ antigravityLiveStream: v })}
                />
              </div>

              <div className="flex items-center justify-between gap-4 px-4 py-3">
                <div>
                  <div className="text-[13px] font-medium text-text-primary">
                    Antigravity LS 地址
                  </div>
                  <div className="text-[11px] text-text-muted">
                    留空则自动发现 daemon/hub_*.json
                  </div>
                </div>
                <input
                  type="text"
                  placeholder="自动发现"
                  value={form.antigravityLsAddress}
                  onChange={(e) =>
                    setForm({ ...form, antigravityLsAddress: e.target.value })
                  }
                  onBlur={() => updateSettings(form)}
                  className="w-56 rounded-lg border border-line bg-bg-base px-2.5 py-1 font-mono text-xs text-text-primary placeholder:text-text-muted/60 focus:border-amber-500/50 focus:outline-none"
                />
              </div>

              <div className="flex items-center justify-between px-4 py-3">
                <div>
                  <div className="text-[13px] font-medium text-text-primary">
                    历史会话保留天数
                  </div>
                </div>
                <input
                  type="number"
                  min={1}
                  max={365}
                  value={form.logRetentionDays}
                  onChange={(e) =>
                    setForm({ ...form, logRetentionDays: Number(e.target.value) || 14 })
                  }
                  onBlur={() => updateSettings(form)}
                  className="w-20 rounded-lg border border-line bg-bg-base px-2.5 py-1 text-right font-mono text-xs text-text-primary focus:border-amber-500/50 focus:outline-none"
                />
              </div>

              <div className="flex items-center justify-between px-4 py-3">
                <div>
                  <div className="text-[13px] font-medium text-text-primary">
                    本地数据库清理
                  </div>
                  <div className="font-mono text-[11px] text-text-muted">
                    {stats
                      ? `${stats.totalSessions} 条会话 · ${formatBytes(stats.dbSizeBytes)}`
                      : '读取中…'}
                  </div>
                </div>

                {confirmClear ? (
                  <div className="flex items-center gap-2">
                    <button
                      onClick={() => setConfirmClear(false)}
                      className="rounded-lg px-2.5 py-1 text-xs text-text-secondary hover:bg-bg-elevated"
                    >
                      取消
                    </button>
                    <button
                      onClick={async () => {
                        await clearAllSessions()
                        setConfirmClear(false)
                      }}
                      className="rounded-lg bg-red-500 px-3 py-1 text-xs font-semibold text-white hover:bg-red-600"
                    >
                      确认清空
                    </button>
                  </div>
                ) : (
                  <button
                    onClick={() => setConfirmClear(true)}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-red-500/25 bg-red-500/10 px-3 py-1 text-xs font-medium text-red-400 transition-colors hover:bg-red-500/20"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                    清空
                  </button>
                )}
              </div>
            </div>
          </section>
        </div>
      </div>
    </div>
  )
}
