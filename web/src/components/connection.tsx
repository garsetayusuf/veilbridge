import { useSession } from '@/lib/session'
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

function DaemonRow({ collapsed = false }: { collapsed?: boolean }) {
  const { state, status } = useConnection()
  const session = useSession()

  if (collapsed) {
    return (
      <div className="flex shrink-0 justify-center border-t border-border py-3">
        <span
          title={labels[state]}
          className={cn('size-1.5 rounded-full', dots[tones[state]])}
        />
        <span className="sr-only">{labels[state]}</span>
      </div>
    )
  }

  return (
    <div className="shrink-0 border-t border-border px-4 py-3">
      <div className="flex items-center gap-2 text-[13px] text-muted-foreground">
        <span aria-hidden="true" className={cn('size-1.5 shrink-0 rounded-full', dots[tones[state]])} />
        <span className="truncate">{labels[state]}</span>
      </div>
      <div className="mt-1 flex items-center justify-between gap-2 pl-3.5 text-xs text-faint">
        <span className="truncate">{session.data?.name ?? 'local account'}</span>
        {status ? <span className="shrink-0 font-mono">v{status.version}</span> : null}
      </div>
    </div>
  )
}

export { ConnectionBadge, DaemonRow }
