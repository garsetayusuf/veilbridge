import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { toast } from 'sonner'

import {
  clearToken,
  getSession,
  loginAccount,
  logoutAccount,
  setupAccount,
  ApiError,
  type LoginInput,
  type SetupInput,
} from './api'
import { toastError, toastMessage } from './toast'
import i18n from './i18n'

const sessionKey = ['session'] as const

/** Who is using the dashboard: one local account, or a bearer token from the URL fragment. */
export function useSession() {
  return useQuery({ queryKey: sessionKey, queryFn: getSession, retry: false })
}

export function useSetupAccount() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: (input: SetupInput) => setupAccount(input),
    gcTime: 0,
    onSuccess: () => {
      toast.success(i18n.t('toast.accountCreated'))
      return client.invalidateQueries({ queryKey: sessionKey })
    },
    onError: (error) => toastError(error),
  })
}

export function useLogin() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: (input: LoginInput) => loginAccount(input),
    gcTime: 0,
    onSuccess: () => {
      toast.success(i18n.t('toast.signedIn'))
      return client.invalidateQueries({ queryKey: sessionKey })
    },
    onError: (error) => {
      // One local account: never say which half was wrong.
      if (error instanceof ApiError && error.status === 401) toastMessage('errors.wrongCredentials')
      else toastError(error)
    },
  })
}

export function useLogout() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: logoutAccount,
    onSuccess: () => {
      toast.success(i18n.t('toast.signedOut'))
      clearToken()
      client.removeQueries({ predicate: (query) => query.queryKey[0] !== 'session' })
      try {
        // Pasted text must not outlive the session: both playground stores go.
        localStorage.removeItem('vb-playground-history-v1')
        localStorage.removeItem('vb-playground-snippets-v1')
      } catch {
        // Private mode can deny storage.
      }
      return client.invalidateQueries({ queryKey: sessionKey })
    },
    onError: (error) => toastError(error),
  })
}
