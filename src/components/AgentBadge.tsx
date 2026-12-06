import { AGENT_META, STATUS_META, type AgentKind, type SessionStatus } from '@/types/telemetry'

export function AgentBadge({
  agent,
  compact = false,
}: {
  agent: AgentKind
  compact?: boolean
}) {
  const meta = AGENT_META[agent]
  return (
    <span
      className={`inline-flex items-center gap-1.5 rounded-md px-2 py-0.5 font-mono text-[11px] font-semibold ring-1 ${meta.badgeBg} ${meta.badgeText} ${meta.ring}`}
    >
      <span
        className="h-1.5 w-1.5 rounded-full"
        style={{ backgroundColor: meta.accent }}
      />
      {compact ? meta.short : meta.label}
    </span>
  )
}

export function StatusPill({ status }: { status: SessionStatus }) {
  const meta = STATUS_META[status]
  return (
    <span className={`inline-flex items-center gap-1.5 text-xs font-medium ${meta.textColor}`}>
      <span
        className={`h-2 w-2 rounded-full ${meta.dotColor} ${
          meta.pulse ? 'animate-pulse' : ''
        } ${status === 'waiting_approval' ? 'approval-pulse' : ''}`}
      />
      {meta.label}
    </span>
  )
}
