import { ChevronDown, Globe } from 'lucide-react'
import { useTranslation } from 'react-i18next'

import { languages, setLang, type Lang } from '@/lib/i18n'

const shortCodes: Record<Lang, string> = {
  en: 'EN',
  id: 'ID',
  'zh-CN': 'ZH',
  ja: 'JA',
  es: 'ES',
  de: 'DE',
  fr: 'FR',
  'pt-BR': 'PT',
}

// The popup lists each language by its own name.
const names: Record<Lang, string> = {
  en: 'English',
  id: 'Bahasa Indonesia',
  'zh-CN': '中文',
  ja: '日本語',
  es: 'Español',
  de: 'Deutsch',
  fr: 'Français',
  'pt-BR': 'Português (BR)',
}

/**
 * Globe + uppercase code + chevron, with a full-size transparent native select on top:
 * the platform handles the popup and the mouse works everywhere. The code label is the
 * overlay; the select is the interactive layer.
 */
function LanguageSwitcher() {
  const { i18n, t } = useTranslation()
  const current = languages.find((language) => language.code === i18n.language)?.code ?? 'en'

  return (
    <span className="relative flex h-8 items-center gap-1.5 rounded-md border border-input bg-surface px-2 text-muted-foreground transition-colors duration-[120ms] focus-within:outline-2 focus-within:outline-offset-2 focus-within:outline-ring hover:bg-surface-hover">
      <Globe className="size-3.5 shrink-0" aria-hidden="true" />
      <span aria-hidden="true" className="text-xs font-medium text-foreground">
        {shortCodes[current]}
      </span>
      <ChevronDown className="size-3 shrink-0" aria-hidden="true" />
      <select
        value={current}
        onChange={(event) => setLang(event.target.value as Lang)}
        aria-label={t('shell.language')}
        className="absolute inset-0 size-full cursor-pointer appearance-none bg-transparent text-transparent opacity-0 focus:outline-none"
      >
        {languages.map((language) => (
          <option key={language.code} value={language.code}>
            {names[language.code]}
          </option>
        ))}
      </select>
    </span>
  )
}

export { LanguageSwitcher }
