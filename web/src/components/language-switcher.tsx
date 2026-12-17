import { Globe } from 'lucide-react'
import { useTranslation } from 'react-i18next'

import { languages, setLang, type Lang } from '@/lib/i18n'

/** Compact globe dropdown; the fixed width means switching never moves the layout. */
function LanguageSwitcher() {
  const { i18n, t } = useTranslation()
  const current = languages.find((language) => language.code === i18n.language)?.code ?? 'en'

  return (
    <label className="flex h-8 items-center gap-1.5 rounded-md border border-border bg-surface px-2 text-muted-foreground transition-colors duration-150 focus-within:border-ring focus-within:ring-2 focus-within:ring-ring/50">
      <Globe className="size-3.5 shrink-0" aria-hidden="true" />
      <span className="sr-only">{t('shell.language')}</span>
      <select
        value={current}
        onChange={(event) => setLang(event.target.value as Lang)}
        aria-label={t('shell.language')}
        className="h-full w-28 appearance-none bg-transparent text-xs font-medium text-foreground focus:outline-none"
      >
        {languages.map((language) => (
          <option key={language.code} value={language.code}>
            {language.label}
          </option>
        ))}
      </select>
    </label>
  )
}

export { LanguageSwitcher }
