import { useState, type FormEvent } from 'react'

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useNavigate } from '@tanstack/react-router'
import { toast } from 'sonner'

import { PageHeader } from '@/components/page-header'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Field } from '@/components/ui/field'
import { ApiError, changePassword, getStatus, type Session } from '@/lib/api'
import { useSession } from '@/lib/session'
import { toastError, toastMessage } from '@/lib/toast'
import i18n from '@/lib/i18n'

function SettingsPage() {
  const session = useSession()
  const status = useQuery({ queryKey: ['status'], queryFn: getStatus, retry: false })

  return (
    <div className="space-y-6">
      <PageHeader page="/settings" />
      <AccountCard name={session.data?.name} email={session.data?.email} version={status.data?.version} />
      <ChangePasswordCard />
    </div>
  )
}

function AccountCard({ name, email, version }: { name?: string | null; email?: string | null; version?: string }) {
  return (
    <Card>
      <CardContent className="space-y-4">
        <h2 className="text-base font-semibold">{i18n.t('settings.account')}</h2>
        <dl className="grid grid-cols-[auto_1fr] items-baseline gap-x-6 gap-y-2 text-[13px]">
          <dt className="text-muted-foreground">{i18n.t('settings.name')}</dt>
          <dd>{name ?? '—'}</dd>
          <dt className="text-muted-foreground">{i18n.t('settings.email')}</dt>
          <dd className="font-mono">{email ?? 'not reported'}</dd>
          <dt className="text-muted-foreground">{i18n.t('settings.dashboard')}</dt>
          <dd className="font-mono">{version ? `v${version}` : '—'}</dd>
        </dl>
        <p className="text-xs text-muted-foreground">{i18n.t('settings.localNote')}</p>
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
    current: current ? '' : 'Current password is required.',
    next: nextPassword.length >= 8 ? '' : 'Use at least 8 characters.',
    confirm: confirm === nextPassword ? '' : 'Passwords do not match.',
  }

  const submit = (event: FormEvent) => {
    event.preventDefault()
    setSubmitted(true)
    if (Object.values(errors).some(Boolean)) return
    change.mutate({ current, next: nextPassword })
  }

  return (
    <Card>
      <CardContent className="space-y-4">
        <div className="space-y-1">
          <h2 className="text-base font-semibold">{i18n.t('settings.changePassword')}</h2>
          <p className="text-[13px] text-muted-foreground">
            Changing it ends every session, so you sign in again with the new one.
          </p>
        </div>
        <form className="max-w-md space-y-4" onSubmit={submit} noValidate>
          <Field
            id="current-password"
            label="Current password"
            type="password"
            placeholder={i18n.t('settings.currentPasswordPlaceholder')}
            autoComplete="current-password"
            value={current}
            onChange={(event) => setCurrent(event.target.value)}
            error={submitted ? errors.current : ''}
          />
          <Field
            id="new-password"
            label="New password"
            type="password"
            placeholder={i18n.t('auth.passwordPlaceholder')}
            autoComplete="new-password"
            value={nextPassword}
            onChange={(event) => setNextPassword(event.target.value)}
            hint="At least 8 characters."
            error={submitted ? errors.next : ''}
          />
          <Field
            id="confirm-password"
            label="Confirm new password"
            type="password"
            placeholder={i18n.t('auth.confirmPlaceholder')}
            autoComplete="new-password"
            value={confirm}
            onChange={(event) => setConfirm(event.target.value)}
            error={submitted ? errors.confirm : ''}
          />
          <Button type="submit" loading={change.isPending}>
            {change.isPending ? 'Changing...' : 'Change password'}
          </Button>
        </form>
      </CardContent>
    </Card>
  )
}

export { SettingsPage }
