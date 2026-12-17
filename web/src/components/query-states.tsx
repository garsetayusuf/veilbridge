import type { ReactNode } from 'react'

import { classifyError, type ApiFailure } from '@/lib/api'

import { Alert } from './ui/alert'
import { Button } from './ui/button'
import { Skeleton } from './ui/skeleton'

const codeChip =
  'inline-block rounded-sm border border-border bg-background px-1.5 py-0.5 font-mono text-[13px] text-foreground'

function failureTitle(failure: ApiFailure): string {
  switch (failure) {
    case 'unauthorized':
      return 'Unauthorized'
    case 'forbidden':
      return 'Forbidden'
    case 'offline':
      return 'Daemon not running'
    case 'unreachable':
      return 'Dashboard unreachable'
    case 'error':
      return 'Connection error'
  }
}

function failureMessage(failure: ApiFailure, error: unknown): ReactNode {
  switch (failure) {
    case 'unauthorized':
      return (
        <>
          Token missing or wrong. Open the URL printed by <code className={codeChip}>veilbridge run</code> - it contains{' '}
          <code className={codeChip}>#token=...</code> - or sign in with the local account.
        </>
      )
    case 'forbidden':
      return (
        <>
          This page is not allowed to talk to the dashboard API (cross-origin request refused). Open the dashboard at
          the address it printed on this machine.
        </>
      )
    case 'offline':
      return (
        <>
          The dashboard cannot reach the daemon. Start it and retry:{' '}
          <code className={codeChip}>veilbridge serve daemon</code>
        </>
      )
    case 'unreachable':
      return <>The dashboard API did not answer. Check that the dashboard is still running at this address, then retry.</>
    case 'error':
      return error instanceof Error ? error.message : 'The daemon returned an unexpected response.'
  }
}

function FailureAlert({ error }: { error: unknown }) {
  const failure = classifyError(error)

  return (
    <Alert tone={failure === 'unauthorized' ? 'warning' : 'danger'} title={failureTitle(failure)}>
      {failureMessage(failure, error)}
    </Alert>
  )
}

function LoadingRows({ label }: { label: string }) {
  return (
    <div className="space-y-2 p-5 md:p-6" aria-busy="true">
      <p role="status" className="sr-only">
        Loading {label}
      </p>
      {Array.from({ length: 6 }, (_, index) => (
        <Skeleton key={index} className="h-10 w-full" />
      ))}
    </div>
  )
}

function ErrorState({ error, subject, onRetry }: { error: unknown; subject: string; onRetry: () => void }) {
  const failure = classifyError(error)
  const title = failure === 'error' ? `Could not load ${subject}` : failureTitle(failure)

  return (
    <div className="p-5 md:p-6">
      <Alert tone={failure === 'unauthorized' ? 'warning' : 'danger'} title={title}>
        <p>{failureMessage(failure, error)}</p>
        <Button variant="outline" size="sm" className="mt-3" onClick={onRetry}>
          Retry
        </Button>
      </Alert>
    </div>
  )
}

export { ErrorState, FailureAlert, failureMessage, failureTitle, LoadingRows }
