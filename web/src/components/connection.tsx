import { useConnection, type ConnectionState } from '@/lib/connection'
import { cn } from '@/lib/utils'

import { StatusBadge, type Tone } from './status-badge'

const labels: Record<ConnectionState, string> = {
  connecting: 'Connecting',
  connected: 'Daemon running',
  unauthorized: 'Unauthorized',
  forbidden: 'Forbidden',
  offline: 'Daemon not running',
  unreachable: 'Dashboard unreachable',
  error: 'Connection error',
}

const tones: Record<ConnectionState, Tone> = {
  connecting: 'neutral',
  connected: 'success',
  unauthorized: 'warning',
  forbidden: 'danger',
  offline: 'danger',
  unreachable: 'danger',
  error: 'danger',
}

const dots: Record<Tone, string> = {
  success: 'bg-success',
  warning: 'bg-warning',
  danger: 'bg-danger',
  neutral: 'bg-muted-foreground',
}

function ConnectionBadge() {
  const { state } = useConnection()

  return (
    <span aria-live="polite">
      <StatusBadge tone={tones[state]}>{labels[state]}</StatusBadge>
    </span>
  )
}

function DaemonRow() {
  const { state, status } = useConnection()

  return (
    <div className="shrink-0 border-t border-border px-4 py-3">
      <div className="flex items-center gap-2 text-[13px] text-muted-foreground">
        <span aria-hidden="true" className={cn('size-1.5 shrink-0 rounded-full', dots[tones[state]])} />
        <span className="truncate">{labels[state]}</span>
      </div>
      {status ? <p className="mt-1 pl-3.5 font-mono text-xs text-faint">v{status.version}</p> : null}
    </div>
  )
}

export { ConnectionBadge, DaemonRow }
