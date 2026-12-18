import { useQuery } from '@tanstack/react-query'
import { AlertTriangle, CheckCircle2, Copy, Info, XCircle, type LucideIcon } from 'lucide-react'
import { toast } from 'sonner'

import { PageHeader } from '@/components/page-header'
import { ErrorState, LoadingRows } from '@/components/query-states'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { getDoctor, type DoctorLevel, type DoctorLine } from '@/lib/api'
import i18n from '@/lib/i18n'

const levels: Record<DoctorLevel, { icon: LucideIcon; tone: string; labelKey: string }> = {
  ok: { icon: CheckCircle2, tone: 'text-success', labelKey: 'doctor.level.ok' },
  warn: { icon: AlertTriangle, tone: 'text-warning', labelKey: 'doctor.level.warn' },
  problem: { icon: XCircle, tone: 'text-danger', labelKey: 'doctor.level.problem' },
  info: { icon: Info, tone: 'text-muted-foreground', labelKey: 'doctor.level.info' },
}

// Problems first, then warnings, info, and the passing checks.
const order: Record<DoctorLevel, number> = { problem: 0, warn: 1, info: 2, ok: 3 }

function DoctorPage() {
  const doctor = useQuery({ queryKey: ['doctor'], queryFn: getDoctor, retry: false })

  const lines = [...(doctor.data?.lines ?? [])].sort((a, b) => order[a.level] - order[b.level])
  const problems = lines.filter((line) => line.level === 'problem').length
  const warnings = lines.filter((line) => line.level === 'warn').length

  return (
    <div className="space-y-6">
      <PageHeader
        page="/doctor"
        actions={
          <Button variant="outline" onClick={() => void doctor.refetch()} loading={doctor.isFetching}>
            {doctor.isFetching ? i18n.t('overview.runningDoctor') : i18n.t('doctor.runAgain')}
          </Button>
        }
      />

      <Card className="overflow-hidden">
        {doctor.isPending ? (
          <LoadingRows label="doctor" />
        ) : doctor.isError && !doctor.data ? (
          <ErrorState error={doctor.error} subject="the doctor" onRetry={() => void doctor.refetch()} />
        ) : doctor.data ? (
          <>
            <p className="border-b border-border px-4 py-3 text-[13px] font-medium">
              {problems === 0 && warnings === 0
                ? i18n.t('doctor.allPass')
                : i18n.t('doctor.summary', { problems, warnings })}
            </p>
            {lines.length === 0 ? (
              <p className="px-4 py-10 text-center text-[13px] text-muted-foreground">{i18n.t('doctor.empty')}</p>
            ) : (
              <ul className="divide-y divide-border">
                {lines.map((line, index) => (
                  <DoctorRow key={index} line={line} />
                ))}
              </ul>
            )}
          </>
        ) : (
          <p className="px-4 py-10 text-center text-[13px] text-muted-foreground">{i18n.t('doctor.empty')}</p>
        )}
      </Card>
    </div>
  )
}

function DoctorRow({ line }: { line: DoctorLine }) {
  const level = levels[line.level] ?? levels.info
  const Icon = level.icon

  return (
    <li className="flex gap-3 px-4 py-2.5">
      <span className={`flex shrink-0 items-center gap-1.5 text-xs ${level.tone}`}>
        <Icon className="size-4" aria-hidden="true" />
        {i18n.t(level.labelKey)}
      </span>
      <div className="min-w-0 flex-1 space-y-0.5">
        <p className="text-[13px] font-medium">{line.what}</p>
        {line.detail ? <p className="text-[13px] text-muted-foreground">{line.detail}</p> : null}
        {line.fix ? (
          <span className="mt-1 flex flex-wrap items-center gap-2">
            <code className="rounded-sm border border-border bg-background px-1.5 py-0.5 font-mono text-xs">
              {line.fix}
            </code>
            <Button
              variant="ghost"
              size="icon"
              className="size-7"
              aria-label={i18n.t('common.copy')}
              title={i18n.t('common.copy')}
              onClick={() => {
                void navigator.clipboard
                  .writeText(line.fix)
                  .then(() => toast.success(i18n.t('common.copied')))
                  .catch(() => toast.error(i18n.t('errors.requestFailed')))
              }}
            >
              <Copy className="size-3.5" />
            </Button>
          </span>
        ) : null}
      </div>
    </li>
  )
}

export { DoctorPage }
