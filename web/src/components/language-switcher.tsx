import { Globe } from 'lucide-react'
import { useTranslation } from 'react-i18next'

import { languages, setLang, type Lang } from '@/lib/i18n'

import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from './ui/select'

/** Compact globe dropdown; names are shown in their own language. */
function LanguageSwitcher() {
  const { i18n, t } = useTranslation()
  const current = languages.find((language) => language.code === i18n.language)?.code ?? 'en'

  return (
    <Select value={current} onValueChange={(value) => setLang(value as Lang)}>
      <SelectTrigger aria-label={t('shell.language')} className="h-8 w-auto gap-1.5 border-border px-2 text-xs max-sm:w-8 max-sm:justify-center">
        <Globe className="size-3.5 shrink-0" aria-hidden="true" />
        <SelectValue className="max-sm:hidden" />
      </SelectTrigger>
      <SelectContent align="end">
        {languages.map((language) => (
          <SelectItem key={language.code} value={language.code}>
            {language.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  )
}

export { LanguageSwitcher }
