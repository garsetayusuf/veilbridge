import { useState, type ChangeEvent, type FormEvent } from 'react'

import { Navigate, useLocation } from '@tanstack/react-router'

import { AuthLayout } from '@/components/auth'
import { failureMessage, failureTitle } from '@/components/query-states'
import { LoadingScreen, SessionError } from '@/components/session-gate'
import { Alert } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Field } from '@/components/ui/field'
import { ApiError, classifyError } from '@/lib/api'
import { useLogin, useSession } from '@/lib/session'

declare module '@tanstack/history' {
  interface HistoryState {
    /** Set by /settings after a password change ended every session. */
    passwordChanged?: boolean
    /** Set when a call answered 401 and the session was gone. */
    sessionExpired?: boolean
  }
}

function LoginPage() {
  const session = useSession()
  const login = useLogin()
  const location = useLocation()
  const [email, setEmail] = useState('')
  const [password, setPassword] = useState('')
  const [submitted, setSubmitted] = useState(false)

  // Set when /settings changed the password: the server ended every session.
  const passwordChanged = location.state.passwordChanged === true
  // Set when an API call answered 401 and the handler sent us here.
  const sessionExpired = location.state.sessionExpired === true

  if (session.isPending) return <LoadingScreen label="Checking the session" />
  if (session.isError) return <SessionError error={session.error} onRetry={() => void session.refetch()} />
  if (!session.data.registered) return <Navigate to="/setup" />
  if (session.data.authenticated) return <Navigate to="/" />

  const errors = {
    email: email.trim() ? '' : 'Email is required.',
    password: password ? '' : 'Password is required.',
  }

  const submit = (event: FormEvent) => {
    event.preventDefault()
    setSubmitted(true)
    if (Object.values(errors).some(Boolean)) return
    login.mutate({ email: email.trim(), password })
  }

  const set = (key: 'email' | 'password') => (event: ChangeEvent<HTMLInputElement>) => {
    if (key === 'email') setEmail(event.target.value)
    else setPassword(event.target.value)
  }

  return (
    <AuthLayout title="Sign in" description="One local account. It never leaves this machine.">
      <Card>
        <CardContent className="space-y-4">
          {sessionExpired ? (
            <Alert tone="warning" title="Session expired">
              Your session expired. Sign in again.
            </Alert>
          ) : null}
          {passwordChanged ? (
            <Alert tone="success" title="Password changed">
              Every session ended - sign in with the new password.
            </Alert>
          ) : null}
          <form className="space-y-4" onSubmit={submit} noValidate>
            <Field
              id="email"
              label="Email"
              type="email"
              placeholder="you@example.com"
              autoComplete="username"
              value={email}
              onChange={set('email')}
              error={submitted ? errors.email : ''}
            />
            <Field
              id="password"
              label="Password"
              type="password"
              placeholder="Your password"
              autoComplete="current-password"
              value={password}
              onChange={set('password')}
              error={submitted ? errors.password : ''}
            />
            {login.isError ? <LoginError error={login.error} /> : null}
            <Button type="submit" className="w-full" loading={login.isPending}>
              {login.isPending ? 'Signing in...' : 'Sign in'}
            </Button>
          </form>
        </CardContent>
      </Card>
    </AuthLayout>
  )
}

function LoginError({ error }: { error: unknown }) {
  if (error instanceof ApiError && error.status === 401) {
    return (
      <Alert tone="danger" title="Sign in failed">
        Email or password is incorrect.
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

export { LoginPage }
