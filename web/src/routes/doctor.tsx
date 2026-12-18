import { Fragment } from 'react'

import { useQuery } from '@tanstack/react-query'
import { AlertTriangle, CheckCircle2, Copy, Info, XCircle, type LucideIcon } from 'lucide-react'
import { toast } from 'sonner'

import { PageHeader } from '@/components/page-header'
import { ErrorState, LoadingRows } from '@/components/query-states'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { getDoctor, type DoctorLevel, type DoctorLine } from '@/lib/api'
import i18n from '@/lib/i18n'

const caption = 'px-4 text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase'

const levels: Record<DoctorLevel, { icon: LucideIcon; tone: string; labelKey: string }> = {
  ok: { icon: CheckCircle2, tone: 'text-success', labelKey: 'doctor.level.ok' },
  warn: { icon: AlertTriangle, tone: 'text-warning', labelKey: 'doctor.level.warn' },
  problem: { icon: XCircle, tone: 'text-danger', labelKey: 'doctor.level.problem' },
  info: { icon: Info, tone: 'text-muted-foreground', labelKey: 'doctor.level.info' },
}

// Problems first, then warnings, info, and the passing checks.
const levelOrder: DoctorLevel[] = ['problem', 'warn', 'info', 'ok']

function DoctorPage() {
  const doctor = useQuery({ queryKey: ['doctor'], queryFn: getDoctor, retry: false })

  const lines = doctor.data?.lines ?? []
  const problems = lines.filter((line) => line.level === 'problem').length
  const warnings = lines.filter((line) => line.level === 'warn').length
  const groups = levelOrder
    .map((level) => ({ level, lines: lines.filter((line) => line.level === level) }))
    .filter((group) => group.lines.length > 0)

  return (
    <div className="space-y-6">
      <PageHeader
        page="/doctor"
        actions={
          <Button variant="secondary" onClick={() => void doctor.refetch()} loading={doctor.isFetching}>
            {doctor.isFetching ? i18n.t('overview.runningDoctor') : i18n.t('doctor.runAgain')}
          </Button>
        }
      />

      <Card className="overflow-hidden">
        {doctor.isPending ? (
          <LoadingRows label="doctor" />
        ) : doctor.isError && !doctor.data ? (
          <ErrorState error={doctor.error} subject={i18n.t('page.doctor.title')} onRetry={() => void doctor.refetch()} />
        ) : doctor.data ? (
          <>
            <p className="border-b border-border px-4 py-3 text-[13px] font-medium">
              {problems === 0 && warnings === 0
                ? i18n.t('doctor.allPass')
                : i18n.t('doctor.summary', { problems, warnings })}
            </p>

            {groups.length === 0 ? (
              <p className="px-4 py-10 text-center text-[13px] text-muted-foreground">{i18n.t('doctor.empty')}</p>
            ) : (
              <>
                {/* Desktop: one baseline grid, sticky header, scrollable. */}
                <div className="hidden md:block">
                  <Table className="min-w-[720px]">
                    <TableHeader>
                      <TableRow className="hover:bg-transparent">
                        <TableHead className={caption}>{i18n.t('doctor.status')}</TableHead>
                        <TableHead className={caption}>{i18n.t('doctor.check')}</TableHead>
                        <TableHead className={caption}>{i18n.t('doctor.detail')}</TableHead>
                        <TableHead className={caption}>{i18n.t('doctor.fix')}</TableHead>
                      </TableRow>
                    </TableHeader>
                    <TableBody>
                      {groups.map((group) => (
                        <Fragment key={group.level}>
                          <TableRow className="hover:bg-transparent">
                            <TableCell
                              colSpan={4}
                              className="px-4 py-1.5 text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase"
                            >
                              {i18n.t(levels[group.level].labelKey)}
                            </TableCell>
                          </TableRow>
                          {group.lines.map((line, index) => (
                            <DoctorRow key={`${group.level}-${index}`} line={line} />
                          ))}
                        </Fragment>
                      ))}
                    </TableBody>
                  </Table>
                </div>

                {/* Narrow screens: the same fields as stacked cards. */}
                <ul className="divide-y divide-border md:hidden">
                  {groups.map((group) => (
                    <Fragment key={group.level}>
                      <li className="px-4 py-1.5 text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase">
                        {i18n.t(levels[group.level].labelKey)}
                      </li>
                      {group.lines.map((line, index) => (
                        <DoctorCard key={`${group.level}-${index}`} line={line} />
                      ))}
                    </Fragment>
                  ))}
                </ul>
              </>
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
    <TableRow className="hover:bg-surface-raised">
      <TableCell className="px-4 align-top">
        <span className={`flex items-center gap-1.5 text-xs ${level.tone}`}>
          <Icon className="size-4 shrink-0" aria-hidden="true" />
          {i18n.t(level.labelKey)}
        </span>
      </TableCell>
      <TableCell className={`px-4 align-top text-[13px] font-medium ${isAgentId(line.what) ? 'font-mono' : ''}`}>
        {line.what}
      </TableCell>
      <TableCell className="max-w-80 px-4 align-top text-[13px] whitespace-normal text-muted-foreground">
        {line.detail || '—'}
      </TableCell>
      <TableCell className="px-4 align-top">{line.fix ? <FixChip fix={line.fix} /> : null}</TableCell>
    </TableRow>
  )
}

function DoctorCard({ line }: { line: DoctorLine }) {
  const level = levels[line.level] ?? levels.info
  const Icon = level.icon

  return (
    <li className="space-y-1 px-4 py-3">
      <span className={`flex items-center gap-1.5 text-xs ${level.tone}`}>
        <Icon className="size-4 shrink-0" aria-hidden="true" />
        {i18n.t(level.labelKey)}
      </span>
      <p className={`text-[13px] font-medium ${isAgentId(line.what) ? 'font-mono' : ''}`}>{line.what}</p>
      {line.detail ? <p className="text-[13px] text-muted-foreground">{line.detail}</p> : null}
      {line.fix ? <FixChip fix={line.fix} /> : null}
    </li>
  )
}

function FixChip({ fix }: { fix: string }) {
  return (
    <span className="flex flex-wrap items-center gap-1.5">
      <code className="rounded-sm border border-border bg-background px-1.5 py-0.5 font-mono text-xs">{fix}</code>
      <Button
        variant="ghost"
        size="icon"
        className="size-7"
        aria-label={i18n.t('common.copy')}
        title={i18n.t('common.copy')}
        onClick={() => {
          void navigator.clipboard
            .writeText(fix)
            .then(() => toast.success(i18n.t('common.copied')))
            .catch(() => toast.error(i18n.t('errors.requestFailed')))
        }}
      >
        <Copy className="size-3.5" />
      </Button>
    </span>
  )
}

/** Short, lowercase tokens are agent ids (`omp`, `cursor`): those get mono. */
function isAgentId(value: string): boolean {
  return /^[a-z0-9_-]{1,20}$/.test(value)
}

export { DoctorPage }
