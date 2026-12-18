import { useState, type FormEvent, type ReactNode } from 'react'

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Link, useNavigate } from '@tanstack/react-router'
import { AlertTriangle, CheckCircle2, Copy, Info, Laptop, Power, Stethoscope, UserRound, XCircle, type LucideIcon } from 'lucide-react'
import { toast } from 'sonner'

import { PageHeader } from '@/components/page-header'
import { ErrorState } from '@/components/query-states'
import { StatusBadge } from '@/components/status-badge'
import { Button, buttonVariants } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Dialog } from '@/components/ui/dialog'
import { Field } from '@/components/ui/field'
import { Skeleton } from '@/components/ui/skeleton'
import { Spinner } from '@/components/ui/spinner'
import { Switch } from '@/components/ui/switch'
import {
  ApiError,
  changePassword,
  getDoctor,
  getSettings,
  installService,
  uninstallService,
  type Session,
} from '@/lib/api'
import i18n from '@/lib/i18n'
import { useSession } from '@/lib/session'
import { toastError, toastMessage } from '@/lib/toast'

function SettingsPage() {
  const session = useSession()
  const settings = useQuery({ queryKey: ['settings'], queryFn: getSettings, retry: false })

  return (
    <div className="space-y-6">
      <PageHeader page="/settings" />
      <Section icon={UserRound} title={i18n.t('settings.account')}>
        <dl className="grid grid-cols-[auto_1fr] items-baseline gap-x-6 gap-y-2 text-[13px]">
          <dt className="text-muted-foreground">{i18n.t('settings.name')}</dt>
          <dd>{session.data?.name ?? '—'}</dd>
          <dt className="text-muted-foreground">{i18n.t('settings.email')}</dt>
          <dd className="font-mono">{session.data?.email ?? i18n.t('settings.notReported')}</dd>
        </dl>
      </Section>

      <ChangePasswordCard />

      <Section icon={Laptop} title={i18n.t('settings.localDaemon')}>
        {settings.isPending ? (
          <div className="space-y-2" aria-busy="true">
            <Skeleton className="h-4 w-2/3" />
            <Skeleton className="h-4 w-1/3" />
          </div>
        ) : settings.data ? (
          <dl className="grid grid-cols-[auto_1fr] items-baseline gap-x-6 gap-y-2 text-[13px]">
            <dt className="text-muted-foreground">{i18n.t('settings.homeFolder')}</dt>
            <dd className="flex min-w-0 items-center gap-2">
              <span className="truncate font-mono">{settings.data.home}</span>
              <Button
                variant="ghost"
                size="icon"
                className="size-8 shrink-0"
                aria-label={i18n.t('common.copy')}
                title={i18n.t('common.copy')}
                onClick={() => {
                  void navigator.clipboard
                    .writeText(settings.data?.home ?? '')
                    .then(() => toast.success(i18n.t('common.copied')))
                    .catch(() => toast.error(i18n.t('errors.requestFailed')))
                }}
              >
                <Copy className="size-3.5" />
              </Button>
            </dd>
            <dt className="text-muted-foreground">{i18n.t('settings.daemonVersion')}</dt>
            <dd className="font-mono text-xs">{settings.data.version ? `v${settings.data.version}` : '—'}</dd>
          </dl>
        ) : (
          <ErrorState error={settings.error} subject="settings" onRetry={() => void settings.refetch()} />
        )}
      </Section>

      <BootServiceCard
        service={settings.data?.service}
        loading={settings.isPending}
        error={settings.isError && !settings.data ? settings.error : null}
        onRetry={() => void settings.refetch()}
      />

      <DiagnosticsCard />
    </div>
  )
}

const doctorLevels: Record<string, { icon: LucideIcon; tone: string; labelKey: string }> = {
  ok: { icon: CheckCircle2, tone: 'text-success', labelKey: 'doctor.level.ok' },
  warn: { icon: AlertTriangle, tone: 'text-warning', labelKey: 'doctor.level.warn' },
  problem: { icon: XCircle, tone: 'text-danger', labelKey: 'doctor.level.problem' },
  info: { icon: Info, tone: 'text-muted-foreground', labelKey: 'doctor.level.info' },
}

function Section({ icon: Icon, title, children }: { icon: LucideIcon; title: string; children: ReactNode }) {
  return (
    <Card>
      <CardContent className="space-y-4">
        <h2 className="flex items-center gap-2 text-base font-semibold">
          <Icon className="size-4 text-muted-foreground" aria-hidden="true" />
          {title}
        </h2>
        {children}
      </CardContent>
    </Card>
  )
}

function ChangePasswordCard() {
  const client = useQueryClient()
  const navigate = useNavigate()
  const [current, setCurrent] = useState('')
  const [nextPassword, setNextPassword] = useState('')
  const [confirm, setConfirm] = useState('')
  const [submitted, setSubmitted] = useState(false)

  const change = useMutation({
    mutationFn: ({ current, next }: { current: string; next: string }) => changePassword(current, next),
    // The passwords must not outlive this card in the mutation cache.
    gcTime: 0,
    onSuccess: () => {
      toast.success(i18n.t('toast.passwordChanged'))
      // The server ends every session; mark it here and send the user to sign in.
      client.setQueryData<Session>(['session'], (old) => (old ? { ...old, authenticated: false } : old))
      void navigate({ to: '/login' })
    },
    onError: (error) => {
      // A 401 here is the wrong current password, not an expired session.
      if (error instanceof ApiError && error.status === 401) toastMessage('errors.wrongCurrentPassword')
      else toastError(error)
    },
  })

  const errors = {
    current: current ? '' : i18n.t('settings.currentPasswordRequired'),
    next: nextPassword.length >= 8 ? '' : i18n.t('auth.shortPassword'),
    confirm: confirm === nextPassword ? '' : i18n.t('auth.passwordMismatch'),
  }

  const submit = (event: FormEvent) => {
    event.preventDefault()
    setSubmitted(true)
    if (Object.values(errors).some(Boolean)) return
    change.mutate({ current, next: nextPassword })
  }

  return (
    <Section icon={Power} title={i18n.t('settings.changePassword')}>
      <p className="text-[13px] text-muted-foreground">{i18n.t('settings.changePasswordHint')}</p>
      <form className="max-w-md space-y-4" onSubmit={submit} noValidate>
        <Field
          id="current-password"
          label={i18n.t('settings.currentPassword')}
          type="password"
          placeholder={i18n.t('settings.currentPasswordPlaceholder')}
          autoComplete="current-password"
          value={current}
          onChange={(event) => setCurrent(event.target.value)}
          error={submitted ? errors.current : ''}
        />
        <Field
          id="new-password"
          label={i18n.t('settings.newPassword')}
          type="password"
          placeholder={i18n.t('auth.passwordPlaceholder')}
          autoComplete="new-password"
          value={nextPassword}
          onChange={(event) => setNextPassword(event.target.value)}
          hint={i18n.t('auth.passwordHint')}
          error={submitted ? errors.next : ''}
        />
        <Field
          id="confirm-password"
          label={i18n.t('settings.confirmPassword')}
          type="password"
          placeholder={i18n.t('auth.confirmPlaceholder')}
          autoComplete="new-password"
          value={confirm}
          onChange={(event) => setConfirm(event.target.value)}
          error={submitted ? errors.confirm : ''}
        />
        <Button type="submit" className="w-full sm:w-auto" loading={change.isPending}>
          {change.isPending ? i18n.t('settings.changing') : i18n.t('settings.changePassword')}
        </Button>
      </form>
    </Section>
  )
}

function BootServiceCard({
  service,
  loading,
  error,
  onRetry,
}: {
  service?: { installed: boolean; active?: boolean | null; manager: string }
  loading: boolean
  error: unknown
  onRetry: () => void
}) {
  const client = useQueryClient()
  const [confirmOpen, setConfirmOpen] = useState(false)
  const pending = (mutation: { isPending: boolean }) => mutation.isPending

  const install = useMutation({
    mutationFn: installService,
    onSuccess: () => {
      toast.success(i18n.t('toast.serviceInstalled'))
      return client.invalidateQueries({ queryKey: ['settings'] })
    },
    onError: (error) => toastError(error),
  })

  const uninstall = useMutation({
    mutationFn: uninstallService,
    onSuccess: () => {
      toast.success(i18n.t('toast.serviceRemoved'))
      return client.invalidateQueries({ queryKey: ['settings'] })
    },
    onError: (error) => toastError(error),
  })

  return (
    <Section icon={Power} title={i18n.t('settings.bootService')}>
      {loading ? (
        <Skeleton className="h-8 w-2/3" />
      ) : error ? (
        <ErrorState error={error} subject="the boot service" onRetry={onRetry} />
      ) : !service ? (
        <p className="text-[13px] text-muted-foreground">{i18n.t('settings.notReported')}</p>
      ) : (
        <>
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex flex-wrap items-center gap-2">
              <StatusBadge tone={service.installed ? 'success' : 'neutral'}>
                {service.installed ? i18n.t('settings.serviceInstalled') : i18n.t('settings.serviceNotInstalled')}
              </StatusBadge>
              <StatusBadge
                tone={service.active === true ? 'success' : service.active === false ? 'neutral' : 'warning'}
              >
                {service.active === true
                  ? i18n.t('settings.serviceActive')
                  : service.active === false
                    ? i18n.t('settings.serviceInactive')
                    : i18n.t('settings.serviceUnknown')}
              </StatusBadge>
              {service.manager ? (
                <span className="font-mono text-xs text-muted-foreground">{service.manager}</span>
              ) : null}
            </div>

            <div className="flex items-center gap-2">
              {pending(install) || pending(uninstall) ? <Spinner className="size-3" /> : null}
              <label htmlFor="boot-service" className="text-[13px] text-muted-foreground">
                {i18n.t('settings.bootServiceToggle')}
              </label>
              <Switch
                id="boot-service"
                checked={service.installed}
                onCheckedChange={(next) => (next ? install.mutate() : setConfirmOpen(true))}
                disabled={install.isPending || uninstall.isPending}
              />
            </div>
          </div>

          <Dialog
            open={confirmOpen}
            onClose={() => setConfirmOpen(false)}
            title={i18n.t('settings.confirmRemoveTitle')}
            description={i18n.t('settings.confirmRemoveBody')}
          >
            <div className="flex justify-end gap-2">
              <Button
                type="button"
                variant="outline"
                data-autofocus
                onClick={() => setConfirmOpen(false)}
              >
                {i18n.t('common.cancel')}
              </Button>
              <Button
                variant="destructive"
                onClick={() => {
                  setConfirmOpen(false)
                  uninstall.mutate()
                }}
              >
                {i18n.t('settings.removeService')}
              </Button>
            </div>
          </Dialog>
        </>
      )}
    </Section>
  )
}

function DiagnosticsCard() {
  const doctor = useQuery({ queryKey: ['doctor'], queryFn: getDoctor, retry: false })
  const lines = doctor.data?.lines ?? []
  const problems = lines.filter((line) => line.level === 'problem').length
  const warnings = lines.filter((line) => line.level === 'warn').length

  return (
    <Section icon={Stethoscope} title={i18n.t('settings.diagnostics')}>
      {doctor.isPending ? (
        <Skeleton className="h-5 w-56" />
      ) : doctor.data ? (
        <div className="space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <p className="text-[13px] font-medium">
              {problems === 0 && warnings === 0
                ? i18n.t('doctor.allPass')
                : i18n.t('doctor.summary', { problems, warnings })}
            </p>
            <Link to="/doctor" className={buttonVariants({ variant: 'outline', size: 'sm' })}>
              {i18n.t('settings.openDoctor')}
            </Link>
          </div>
          {lines.length === 0 ? (
            <p className="text-[13px] text-muted-foreground">{i18n.t('doctor.empty')}</p>
          ) : (
            <ul className="divide-y divide-border rounded-md border border-border">
              {lines.map((line, index) => {
                const level = doctorLevels[line.level] ?? doctorLevels.info
                const Icon = level.icon
                return (
                  <li key={index} className="flex gap-3 px-3 py-2">
                    <span className={`flex shrink-0 items-center gap-1.5 text-xs ${level.tone}`}>
                      <Icon className="size-4" aria-hidden="true" />
                      {i18n.t(level.labelKey)}
                    </span>
                    <div className="min-w-0 space-y-0.5">
                      <p className="text-[13px] font-medium">{line.what}</p>
                      {line.detail ? <p className="text-[13px] text-muted-foreground">{line.detail}</p> : null}
                    </div>
                  </li>
                )
              })}
            </ul>
          )}
        </div>
      ) : (
        <div className="flex flex-wrap items-center justify-between gap-3">
          <p className="text-[13px] text-muted-foreground">{i18n.t('settings.doctorUnavailable')}</p>
          <Link to="/doctor" className={buttonVariants({ variant: 'outline', size: 'sm' })}>
            {i18n.t('settings.openDoctor')}
          </Link>
        </div>
      )}
    </Section>
  )
}

export { SettingsPage }
