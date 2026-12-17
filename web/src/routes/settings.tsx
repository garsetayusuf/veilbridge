import { useState, type FormEvent } from 'react'

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useNavigate } from '@tanstack/react-router'
import { toast } from 'sonner'

import { FailureAlert } from '@/components/query-states'
import { Alert } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Field } from '@/components/ui/field'
import { ApiError, changePassword, getStatus, type Session } from '@/lib/api'
import { useSession } from '@/lib/session'
import { toastError } from '@/lib/toast'

function SettingsPage() {
  const session = useSession()
  const status = useQuery({ queryKey: ['status'], queryFn: getStatus, retry: false })

  return (
    <div className="space-y-6">
      <AccountCard name={session.data?.name} email={session.data?.email} version={status.data?.version} />
      <ChangePasswordCard />
    </div>
  )
}

function AccountCard({ name, email, version }: { name?: string | null; email?: string | null; version?: string }) {
  return (
    <Card>
      <CardContent className="space-y-4">
        <h2 className="text-base font-semibold">Account</h2>
        <dl className="grid grid-cols-[auto_1fr] items-baseline gap-x-6 gap-y-2 text-[13px]">
          <dt className="text-muted-foreground">Name</dt>
          <dd>{name ?? '—'}</dd>
          <dt className="text-muted-foreground">Email</dt>
          <dd className="font-mono">{email ?? 'not reported'}</dd>
          <dt className="text-muted-foreground">Dashboard</dt>
          <dd className="font-mono">{version ? `v${version}` : '—'}</dd>
        </dl>
        <p className="text-xs text-muted-foreground">One local account. It never leaves this machine.</p>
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
      toast.success('Password changed.')
      // The server ends every session; mark it here and send the user to sign in.
      client.setQueryData<Session>(['session'], (old) => (old ? { ...old, authenticated: false } : old))
      void navigate({ to: '/login', state: { passwordChanged: true } })
    },
    onError: (error) => toastError(error),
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
          <h2 className="text-base font-semibold">Change password</h2>
          <p className="text-[13px] text-muted-foreground">
            Changing it ends every session, so you sign in again with the new one.
          </p>
        </div>
        <form className="max-w-md space-y-4" onSubmit={submit} noValidate>
          <Field
            id="current-password"
            label="Current password"
            type="password"
            placeholder="Your current password"
            autoComplete="current-password"
            value={current}
            onChange={(event) => setCurrent(event.target.value)}
            error={submitted ? errors.current : ''}
          />
          <Field
            id="new-password"
            label="New password"
            type="password"
            placeholder="At least 8 characters"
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
            placeholder="Repeat the password"
            autoComplete="new-password"
            value={confirm}
            onChange={(event) => setConfirm(event.target.value)}
            error={submitted ? errors.confirm : ''}
          />
          {change.isError ? <PasswordError error={change.error} /> : null}
          <Button type="submit" loading={change.isPending}>
            {change.isPending ? 'Changing...' : 'Change password'}
          </Button>
        </form>
      </CardContent>
    </Card>
  )
}

function PasswordError({ error }: { error: unknown }) {
  if (error instanceof ApiError && error.status === 401) {
    return (
      <Alert tone="danger" title="Password not changed">
        Current password is incorrect.
      </Alert>
    )
  }
  if (error instanceof ApiError && error.status === 400) {
    return (
      <Alert tone="danger" title="Password not changed">
        {error.message}
      </Alert>
    )
  }
  return <FailureAlert error={error} />
}

export { SettingsPage }
