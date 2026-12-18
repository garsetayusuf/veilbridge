import { useEffect, useRef } from 'react'

import { useNavigate } from '@tanstack/react-router'

import { useSession } from '@/lib/session'
import i18n from '@/lib/i18n'

import { classifyError } from '@/lib/api'

import { ErrorState } from './query-states'
import { Shell } from './shell'
import { Card } from './ui/card'
import { Skeleton } from './ui/skeleton'

function LoadingScreen({ label }: { label: string }) {
  return (
    <main aria-busy="true" className="flex min-h-dvh items-center justify-center bg-background px-6">
      <p role="status" className="sr-only">
        {label}
      </p>
      <div className="w-full max-w-sm space-y-3">
        <Skeleton className="h-5 w-32" />
        <Skeleton className="h-24 w-full" />
        <Skeleton className="h-8 w-24" />
      </div>
    </main>
  )
}

function SessionError({ error, onRetry }: { error: unknown; onRetry: () => void }) {
  return (
    <main className="flex min-h-dvh items-center justify-center bg-background px-6">
      <Card className="w-full max-w-md">
        <ErrorState error={error} subject="the session" onRetry={onRetry} />
      </Card>
    </main>
  )
}

/**
 * Navigates at most once per mount. The declarative <Navigate> re-fires on every
 * render (its props object is new each time), which can spin forever when a
 * navigation causes renders before it commits.
 */
function useRedirectOnce(when: boolean, to: string): void {
  const navigate = useNavigate()
  const done = useRef(false)

  useEffect(() => {
    if (!when || done.current) return
    done.current = true
    void navigate({ to, replace: true })
  }, [when, to, navigate])
}

/** The console: a registered and authenticated account, or a bearer token, gets the shell. */
function ConsoleLayout() {
  const session = useSession()
  const registered = session.data?.registered
  const authenticated = session.data?.authenticated

  useRedirectOnce(registered === false, '/setup')
  useRedirectOnce(registered === true && authenticated === false, '/login')

  if (session.isPending) return <LoadingScreen label={i18n.t('auth.checkingSession')} />
  if (session.isError) {
    if (classifyError(session.error) === 'unauthorized') return <LoadingScreen label={i18n.t('auth.redirecting')} />
    return <SessionError error={session.error} onRetry={() => void session.refetch()} />
  }
  if (registered !== true || authenticated !== true) return <LoadingScreen label={i18n.t('auth.redirecting')} />
  return <Shell />
}

export { ConsoleLayout, LoadingScreen, SessionError, useRedirectOnce }
