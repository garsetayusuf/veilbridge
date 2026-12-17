import { useTranslation } from 'react-i18next'

import { useConnection, type ConnectionState } from '@/lib/connection'
import { useSession } from '@/lib/session'
import { cn } from '@/lib/utils'

import { StatusBadge, type Tone } from './status-badge'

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
  const { t } = useTranslation()

  return (
    <span aria-live="polite">
      <StatusBadge tone={tones[state]}>
        {/* Below sm the badge is its dot plus an accessible label. */}
        <span className="sr-only sm:not-sr-only">{t(`connection.${state}`)}</span>
      </StatusBadge>
    </span>
  )
}

function DaemonRow({ collapsed = false }: { collapsed?: boolean }) {
  const { state, status } = useConnection()
  const session = useSession()
  const { t } = useTranslation()
  const label = t(`connection.${state}`)

  if (collapsed) {
    return (
      <div className="flex shrink-0 justify-center border-t border-border py-3">
        <span title={label}>
          <StatusBadge tone={tones[state]}>
            <span className="sr-only">{label}</span>
          </StatusBadge>
        </span>
      </div>
    )
  }

  return (
    <div className="shrink-0 space-y-2 border-t border-border px-4 py-3">
      <div className="flex items-center gap-2 text-[13px] text-muted-foreground">
        <span aria-hidden="true" className={cn('size-1.5 shrink-0 rounded-full', dots[tones[state]])} />
        <span className="truncate">{label}</span>
      </div>
      <div className="flex items-center justify-between gap-2 pl-3.5 text-xs text-faint">
        <span className="truncate">{session.data?.name ?? t('shell.localAccount')}</span>
        {status ? <span className="shrink-0 font-mono">v{status.version}</span> : null}
      </div>
      <div className="flex items-center gap-1.5 pl-3.5 font-mono text-xs text-faint">
        <span aria-hidden="true" className="size-1 rounded-full bg-success" />
        <span>127.0.0.1</span>
        <span className="font-sans font-medium tracking-[0.04em] uppercase">{t('shell.localOnly')}</span>
      </div>
    </div>
  )
}

export { ConnectionBadge, DaemonRow }
