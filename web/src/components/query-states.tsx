import type { ReactNode } from 'react'

import { classifyError, type ApiFailure } from '@/lib/api'
import i18n from '@/lib/i18n'

import { Alert } from './ui/alert'
import { Button } from './ui/button'
import { Skeleton } from './ui/skeleton'

const codeChip =
  'inline-block rounded-sm border border-border bg-background px-1.5 py-0.5 font-mono text-[13px] text-foreground'

function failureTitle(failure: ApiFailure): string {
  return i18n.t(`connection.${failure}`)
}

function failureMessage(failure: ApiFailure, error: unknown): ReactNode {
  switch (failure) {
    case 'unauthorized':
      return i18n.t('errors.sessionExpired')
    case 'forbidden':
      return i18n.t('errors.forbiddenHint')
    case 'offline':
      return (
        <>
          {i18n.t('errors.daemonDownHint')}{' '}
          <code className={codeChip}>veilbridge serve daemon</code>
        </>
      )
    case 'unreachable':
      return i18n.t('errors.unreachableHint')
    case 'error':
      return error instanceof Error ? error.message : i18n.t('errors.requestFailed')
  }
}

function LoadingRows({ label }: { label: string }) {
  return (
    <div className="space-y-2 p-5 md:p-6" aria-busy="true">
      <p role="status" className="sr-only">
        {i18n.t('common.loading', { what: label })}
      </p>
      {Array.from({ length: 6 }, (_, index) => (
        <Skeleton key={index} className="h-10 w-full" />
      ))}
    </div>
  )
}

function ErrorState({ error, subject, onRetry }: { error: unknown; subject: string; onRetry: () => void }) {
  const failure = classifyError(error)
  const title = failure === 'error' ? i18n.t('errors.couldNotLoad', { what: subject }) : failureTitle(failure)

  return (
    <div className="p-5 md:p-6">
      <Alert tone={failure === 'unauthorized' ? 'warning' : 'danger'} title={title}>
        <p>{failureMessage(failure, error)}</p>
        <Button variant="secondary" size="sm" className="mt-3" onClick={onRetry}>
          {i18n.t('common.retry')}
        </Button>
      </Alert>
    </div>
  )
}

export { ErrorState, failureMessage, failureTitle, LoadingRows }
