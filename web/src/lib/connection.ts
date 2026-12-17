import { useQuery } from '@tanstack/react-query'

import { classifyError, getStatus, type Status } from './api'

export type ConnectionState = 'connecting' | 'connected' | 'unauthorized' | 'forbidden' | 'offline' | 'unreachable' | 'error'

export function useConnection() {
  const query = useQuery({
    queryKey: ['status'],
    queryFn: getStatus,
    retry: false,
    refetchInterval: 5_000,
  })

  const failure = query.isError ? classifyError(query.error) : null
  const state: ConnectionState = failure ?? (query.data ? 'connected' : 'connecting')

  // Unknown is not zero: values are only surfaced while the daemon answers.
  const status: Status | undefined = state === 'connected' ? query.data : undefined

  return { state, status, error: query.error }
}
