import { useState, type ChangeEvent, type FormEvent } from 'react'

import { useTranslation } from 'react-i18next'

import { AuthLayout } from '@/components/auth'
import { LoadingScreen, SessionError, useRedirectOnce } from '@/components/session-gate'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Field } from '@/components/ui/field'
import { classifyError } from '@/lib/api'
import { useSession, useSetupAccount } from '@/lib/session'

const emailShape = /^[^\s@]+@[^\s@]+\.[^\s@]+$/

function SetupPage() {
  const { t } = useTranslation()
  const session = useSession()
  const setup = useSetupAccount()
  const [form, setForm] = useState({ name: '', email: '', password: '', confirm: '' })
  const [submitted, setSubmitted] = useState(false)

  useRedirectOnce(session.data?.registered === true, '/')

  if (session.isPending) return <LoadingScreen label={t('auth.checkingSession')} />
  if (session.isError && classifyError(session.error) !== 'unauthorized')
    return <SessionError error={session.error} onRetry={() => void session.refetch()} />
  if (session.data?.registered) return <LoadingScreen label={t('auth.redirecting')} />

  const errors = {
    name: form.name.trim() ? '' : 'auth.requiredName',
    email: !form.email.trim()
      ? 'auth.requiredEmail'
      : emailShape.test(form.email.trim())
        ? ''
        : 'auth.invalidEmail',
    password: form.password.length >= 8 ? '' : 'auth.shortPassword',
    confirm: form.confirm === form.password ? '' : 'auth.passwordMismatch',
  }
  const errorText = (key: string) => (key ? t(key) : '')

  const submit = (event: FormEvent) => {
    event.preventDefault()
    setSubmitted(true)
    if (Object.values(errors).some(Boolean)) return
    setup.mutate({ name: form.name.trim(), email: form.email.trim(), password: form.password })
  }

  const set = (key: keyof typeof form) => (event: ChangeEvent<HTMLInputElement>) =>
    setForm((current) => ({ ...current, [key]: event.target.value }))

  return (
    <AuthLayout title={t('auth.setupTitle')} description={t('auth.setupDescription')}>
      <Card>
        <CardContent>
          <form className="space-y-4" onSubmit={submit} noValidate>
            <Field
              id="name"
              label={t('auth.name')}
              placeholder={t('auth.namePlaceholder')}
              autoComplete="name"
              value={form.name}
              onChange={set('name')}
              error={submitted ? errorText(errors.name) : ''}
            />
            <Field
              id="email"
              label={t('auth.email')}
              type="email"
              placeholder={t('auth.emailPlaceholder')}
              autoComplete="username"
              value={form.email}
              onChange={set('email')}
              error={submitted ? errorText(errors.email) : ''}
            />
            <Field
              id="password"
              label={t('auth.password')}
              type="password"
              placeholder={t('auth.passwordPlaceholder')}
              autoComplete="new-password"
              value={form.password}
              onChange={set('password')}
              hint={t('auth.passwordHint')}
              error={submitted ? errorText(errors.password) : ''}
            />
            <Field
              id="confirm"
              label={t('auth.confirmPassword')}
              type="password"
              placeholder={t('auth.confirmPlaceholder')}
              autoComplete="new-password"
              value={form.confirm}
              onChange={set('confirm')}
              error={submitted ? errorText(errors.confirm) : ''}
            />
            <Button type="submit" className="w-full" loading={setup.isPending}>
              {setup.isPending ? t('auth.creatingAccount') : t('auth.createAccount')}
            </Button>
          </form>
        </CardContent>
      </Card>
    </AuthLayout>
  )
}

export { SetupPage }
