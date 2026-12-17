import { toast } from 'sonner'

import { ApiError } from './api'

/**
 * One place for mutation errors: the server's own message. A 401 is skipped - the session
 * handler routes to /login with "Your session expired", or the form shows its own message.
 */
export function toastError(error: unknown): void {
  if (error instanceof ApiError && error.status === 401) return
  toast.error(error instanceof Error ? error.message : 'The request failed.')
}
