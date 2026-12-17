import { Navigate } from '@tanstack/react-router'

import { useSession } from '@/lib/session'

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

/** The console: a registered and authenticated account, or a bearer token, gets the shell. */
function ConsoleLayout() {
  const session = useSession()

  if (session.isPending) return <LoadingScreen label="Connecting to the dashboard" />
  if (session.isError) return <SessionError error={session.error} onRetry={() => void session.refetch()} />
  if (!session.data.registered) return <Navigate to="/setup" />
  if (!session.data.authenticated) return <Navigate to="/login" />
  return <Shell />
}

export { ConsoleLayout, LoadingScreen, SessionError }
