import { useState, type ChangeEvent, type FormEvent } from 'react'

import { Navigate } from '@tanstack/react-router'

import { AuthLayout } from '@/components/auth'
import { failureMessage, failureTitle } from '@/components/query-states'
import { LoadingScreen, SessionError } from '@/components/session-gate'
import { Alert } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Field } from '@/components/ui/field'
import { ApiError, classifyError } from '@/lib/api'
import { useSession, useSetupAccount } from '@/lib/session'

const emailShape = /^[^\s@]+@[^\s@]+\.[^\s@]+$/

function SetupPage() {
  const session = useSession()
  const setup = useSetupAccount()
  const [form, setForm] = useState({ name: '', email: '', password: '', confirm: '' })
  const [submitted, setSubmitted] = useState(false)

  if (session.isPending) return <LoadingScreen label="Checking the session" />
  if (session.isError) return <SessionError error={session.error} onRetry={() => void session.refetch()} />
  if (session.data.registered) return <Navigate to="/" />

  const errors = {
    name: form.name.trim() ? '' : 'Your name is required.',
    email: !form.email.trim()
      ? 'Email is required.'
      : emailShape.test(form.email.trim())
        ? ''
        : 'Enter an email address like you@example.com.',
    password: form.password.length >= 8 ? '' : 'Use at least 8 characters.',
    confirm: form.confirm === form.password ? '' : 'Passwords do not match.',
  }

  const submit = (event: FormEvent) => {
    event.preventDefault()
    setSubmitted(true)
    if (Object.values(errors).some(Boolean)) return
    setup.mutate({ name: form.name.trim(), email: form.email.trim(), password: form.password })
  }

  const set = (key: keyof typeof form) => (event: ChangeEvent<HTMLInputElement>) =>
    setForm((current) => ({ ...current, [key]: event.target.value }))

  return (
    <AuthLayout
      title="Set up the dashboard"
      description="One local account protects this console. It never leaves this machine."
    >
      <Card>
        <CardContent>
          <form className="space-y-4" onSubmit={submit} noValidate>
            <Field
              id="name"
              label="Name"
              placeholder="Ada Lovelace"
              autoComplete="name"
              value={form.name}
              onChange={set('name')}
              error={submitted ? errors.name : ''}
            />
            <Field
              id="email"
              label="Email"
              type="email"
              placeholder="you@example.com"
              autoComplete="username"
              value={form.email}
              onChange={set('email')}
              error={submitted ? errors.email : ''}
            />
            <Field
              id="password"
              label="Password"
              type="password"
              placeholder="At least 8 characters"
              autoComplete="new-password"
              value={form.password}
              onChange={set('password')}
              hint="At least 8 characters."
              error={submitted ? errors.password : ''}
            />
            <Field
              id="confirm"
              label="Confirm password"
              type="password"
              placeholder="Repeat the password"
              autoComplete="new-password"
              value={form.confirm}
              onChange={set('confirm')}
              error={submitted ? errors.confirm : ''}
            />
            {setup.isError ? <SetupError error={setup.error} /> : null}
            <Button type="submit" className="w-full" loading={setup.isPending}>
              {setup.isPending ? 'Creating account...' : 'Create account'}
            </Button>
          </form>
        </CardContent>
      </Card>
    </AuthLayout>
  )
}

function SetupError({ error }: { error: unknown }) {
  if (error instanceof ApiError && error.status === 409) {
    return (
      <Alert tone="warning" title="An account already exists">
        This machine already has its one local account. Sign in instead.
      </Alert>
    )
  }
  const failure = classifyError(error)
  return (
    <Alert tone="danger" title={failureTitle(failure)}>
      {failureMessage(failure, error)}
    </Alert>
  )
}

export { SetupPage }
