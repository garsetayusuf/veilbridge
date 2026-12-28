import { useEffect, useRef } from 'react'

import { useQuery, useQueryClient } from '@tanstack/react-query'

import { getChanges } from './api'

/**
 * Keeps every page in step with the terminal: asks once a second whether anything
 * changed and reloads the data on screen only when it did. Pauses in a hidden tab.
 */
export function useLiveSync(): void {
  const client = useQueryClient()
  const { data } = useQuery({ queryKey: ['changes'], queryFn: getChanges, retry: false, refetchInterval: 1_000 })
  const last = useRef<string | undefined>(undefined)

  useEffect(() => {
    const revision = data?.revision
    if (!revision) return
    if (last.current !== undefined && last.current !== revision) {
      void client.invalidateQueries({ predicate: (query) => query.queryKey[0] !== 'changes' && query.queryKey[0] !== 'session' })
    }
    last.current = revision
  }, [data?.revision, client])
}
