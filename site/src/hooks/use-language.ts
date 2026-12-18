import { useEffect } from 'react'

import i18n, { LANGUAGES, LANGUAGE_STORAGE_KEY } from '@/lib/i18n'

function resolveLanguage(): string {
  const stored = window.localStorage.getItem(LANGUAGE_STORAGE_KEY)
  if (stored && LANGUAGES.some((language) => language.code === stored)) return stored

  const preferred = navigator.languages?.[0] ?? navigator.language ?? ''
  const exact = LANGUAGES.find((language) => language.code.toLowerCase() === preferred.toLowerCase())
  if (exact) return exact.code

  const base = preferred.split('-')[0].toLowerCase()
  return LANGUAGES.find((language) => language.code.split('-')[0].toLowerCase() === base)?.code ?? 'en'
}

export function changeLanguage(code: string) {
  window.localStorage.setItem(LANGUAGE_STORAGE_KEY, code)
  document.documentElement.lang = code
  void i18n.changeLanguage(code)
}

// Runs after mount only: nothing translated comes from storage during SSR.
export function useLanguageSync() {
  useEffect(() => {
    const language = resolveLanguage()
    document.documentElement.lang = language
    if (language !== i18n.language) void i18n.changeLanguage(language)
  }, [])
}
