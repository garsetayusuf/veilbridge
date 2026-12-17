import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { toast } from 'sonner'

import {
  clearToken,
  getSession,
  loginAccount,
  logoutAccount,
  setupAccount,
  type LoginInput,
  type SetupInput,
} from './api'
import { toastError } from './toast'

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
      toast.success('Account created.')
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
      toast.success('Signed in.')
      return client.invalidateQueries({ queryKey: sessionKey })
    },
    onError: (error) => toastError(error),
  })
}

export function useLogout() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: logoutAccount,
    onSuccess: () => {
      toast.success('Signed out.')
      clearToken()
      return client.invalidateQueries({ queryKey: sessionKey })
    },
    onError: (error) => toastError(error),
  })
}
