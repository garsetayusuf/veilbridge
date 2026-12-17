import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'

import {
  clearToken,
  getSession,
  loginAccount,
  logoutAccount,
  setupAccount,
  type LoginInput,
  type SetupInput,
} from './api'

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
    onSuccess: () => client.invalidateQueries({ queryKey: sessionKey }),
  })
}

export function useLogin() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: (input: LoginInput) => loginAccount(input),
    gcTime: 0,
    onSuccess: () => client.invalidateQueries({ queryKey: sessionKey }),
  })
}

export function useLogout() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: logoutAccount,
    onSuccess: () => {
      clearToken()
      return client.invalidateQueries({ queryKey: sessionKey })
    },
  })
}
