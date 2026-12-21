import { useState, type ChangeEvent, type FormEvent } from 'react'

import { useTranslation } from 'react-i18next'

import { AuthLayout } from '@/components/auth'
import { LoadingScreen, SessionError, useRedirectOnce } from '@/components/session-gate'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Field } from '@/components/ui/field'
import { classifyError } from '@/lib/api'
import { useLogin, useSession } from '@/lib/session'

function LoginPage() {
  const { t } = useTranslation()
  const session = useSession()
  const login = useLogin()
  const [email, setEmail] = useState('')
  const [password, setPassword] = useState('')
  const [submitted, setSubmitted] = useState(false)

  const registered = session.data?.registered
  const authenticated = session.data?.authenticated

  useRedirectOnce(registered === false, '/setup')
  useRedirectOnce(authenticated === true, '/')

  if (session.isPending) return <LoadingScreen label={t('auth.checkingSession')} />
  if (session.isError && classifyError(session.error) !== 'unauthorized')
    return <SessionError error={session.error} onRetry={() => void session.refetch()} />
  if (registered === false || authenticated === true) return <LoadingScreen label={t('auth.redirecting')} />

  const errors = {
    email: email.trim() ? '' : 'auth.requiredEmail',
    password: password ? '' : 'auth.requiredPassword',
  }
  const errorText = (key: string) => (key ? t(key) : '')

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
    <AuthLayout title={t('auth.loginTitle')} description={t('auth.loginDescription')}>
      <Card>
        <CardContent>
          <form className="space-y-4" onSubmit={submit} noValidate>
            <Field
              id="email"
              label={t('auth.email')}
              type="email"
              placeholder={t('auth.emailPlaceholder')}
              autoComplete="username"
              value={email}
              onChange={set('email')}
              error={submitted ? errorText(errors.email) : ''}
            />
            <Field
              id="password"
              label={t('auth.password')}
              type="password"
              placeholder={t('auth.passwordPlaceholder')}
              autoComplete="current-password"
              value={password}
              onChange={set('password')}
              error={submitted ? errorText(errors.password) : ''}
            />
            <Button type="submit" className="w-full" loading={login.isPending}>
              {login.isPending ? t('auth.signingIn') : t('auth.signIn')}
            </Button>
          </form>
        </CardContent>
      </Card>
    </AuthLayout>
  )
}

export { LoginPage }
