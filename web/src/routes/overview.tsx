import { failureMessage, failureTitle } from '@/components/query-states'
import { Alert } from '@/components/ui/alert'
import { Card, CardContent } from '@/components/ui/card'
import { useConnection } from '@/lib/connection'
import { formatUptime } from '@/lib/uptime'

function OverviewPage() {
  const { state, status, error } = useConnection()
  const failure = state === 'connecting' || state === 'connected' ? null : state

  return (
    <div className="space-y-6">
      <section aria-label="Daemon status" className="grid gap-4 sm:grid-cols-2 xl:grid-cols-5">
        <Stat label="Version" value={status?.version ?? '—'} hint="local daemon" />
        <Stat label="Uptime" value={status ? formatUptime(status.uptime_secs) : '—'} hint="since last restart" />
        <Stat label="Secrets" value={status?.secrets ?? '—'} hint="names only" />
        <Stat label="Tokens" value={status?.tokens ?? '—'} hint="vault tokens" />
        <Stat label="Requests" value={status?.requests ?? '—'} hint="served by the daemon" />
      </section>

      {failure ? (
        <Alert tone={failure === 'unauthorized' ? 'warning' : 'danger'} title={failureTitle(failure)}>
          {failureMessage(failure, error)}
        </Alert>
      ) : null}
    </div>
  )
}

function Stat({ label, value, hint }: { label: string; value: string | number; hint: string }) {
  return (
    <Card>
      <CardContent className="space-y-1">
        <p className="text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase">{label}</p>
        <p className="font-mono text-[32px] leading-10 font-semibold tabular-nums">{value}</p>
        <p className="text-[13px] text-muted-foreground">{hint}</p>
      </CardContent>
    </Card>
  )
}

export { OverviewPage }
