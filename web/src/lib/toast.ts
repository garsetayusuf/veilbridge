import { toast } from 'sonner'

import { ApiError } from './api'
import i18n from './i18n'

const dedupeWindow = 2_500
const recent = new Map<string, number>()

/** One toast per distinct message in a short window: polls and double clicks do not stack. */
function shouldShow(message: string): boolean {
  const now = Date.now()
  const last = recent.get(message)
  if (last !== undefined && now - last < dedupeWindow) return false
  recent.set(message, now)
  for (const [key, at] of recent) if (now - at >= dedupeWindow) recent.delete(key)
  return true
}

/**
 * The one error router for API and mutation failures: every status maps to translated
 * text, and the raw server message is only a secondary line. A 401 is left to the
 * session handler (one toast plus the redirect), so a caller never double-reports it.
 */
export function toastError(error: unknown, retry?: () => void): void {
  if (error instanceof ApiError && error.status === 401) return
  const { title, description } = errorToast(error)
  show(title, retry, description)
}

/** A translated message for a form-specific failure (login, password change, session). */
export function toastMessage(key: string, retry?: () => void, vars?: Record<string, string | number>): void {
  show(vars ? i18n.t(key, vars) : i18n.t(key), retry)
}

function show(message: string, retry?: () => void, description?: string): void {
  if (!shouldShow(message)) return
  toast.error(message, {
    ...(description ? { description } : {}),
    ...(retry ? { action: { label: i18n.t('common.retry'), onClick: retry } } : {}),
  })
}

function errorToast(error: unknown): { title: string; description?: string } {
  if (error instanceof ApiError) {
    const description = error.message
    switch (error.status) {
      case 400:
        return { title: i18n.t('errors.invalidInput'), description }
      case 403:
        return { title: i18n.t('errors.forbidden'), description }
      case 409:
        return { title: i18n.t('errors.alreadyExists'), description }
      case 503:
        return { title: i18n.t('errors.daemonDown') }
      default:
        return error.status >= 500
          ? { title: i18n.t('errors.internal'), description }
          : { title: i18n.t('errors.requestFailed'), description }
    }
  }
  if (error instanceof TypeError) return { title: i18n.t('errors.unreachable') }
  return {
    title: i18n.t('errors.requestFailed'),
    ...(error instanceof Error ? { description: error.message } : {}),
  }
}
