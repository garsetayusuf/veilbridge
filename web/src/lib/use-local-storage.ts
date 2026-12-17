import { useEffect, useState } from 'react'

/** JSON state backed by localStorage: survives reloads and can be cleared like any state. */
export function useLocalStorageState<T>(key: string, initial: T) {
  const [value, setValue] = useState<T>(() => {
    try {
      const raw = localStorage.getItem(key)
      return raw === null ? initial : (JSON.parse(raw) as T)
    } catch {
      return initial
    }
  })

  useEffect(() => {
    try {
      localStorage.setItem(key, JSON.stringify(value))
    } catch {
      // Private mode can deny storage; the panel still works for this visit.
    }
  }, [key, value])

  return [value, setValue] as const
}
