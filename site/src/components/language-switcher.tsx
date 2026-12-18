import { Globe } from 'lucide-react'
import { useTranslation } from 'react-i18next'

import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { changeLanguage } from '@/hooks/use-language'
import { LANGUAGES } from '@/lib/i18n'
import { cn } from '@/lib/utils'

export function LanguageSwitcher({
  compact = false,
  className,
  onLanguageChange,
}: {
  compact?: boolean
  className?: string
  onLanguageChange?: () => void
}) {
  const { i18n } = useTranslation()
  const current = LANGUAGES.find((language) => language.code === i18n.language)
  const currentCode = current?.code ?? 'en'

  return (
    <Select value={currentCode} onValueChange={(code) => {
        changeLanguage(code)
        onLanguageChange?.()
      }}>
      <SelectTrigger
        aria-label={`Language, ${current?.label ?? 'English'}`}
        title="Language"
        className={cn(
          'h-11 shrink-0 gap-2 rounded-md border-transparent bg-transparent text-muted-foreground shadow-none transition-colors duration-[120ms] ease-vb hover:bg-surface-hover hover:text-foreground',
          compact ? 'size-11 justify-center px-0 data-[size=default]:size-11 [&_.lucide-chevron-down]:hidden' : 'w-full px-3',
          className,
        )}
      >
        <Globe aria-hidden="true" className="size-4 shrink-0" />
        {compact ? <span className="sr-only">{current?.label ?? 'English'}</span> : <SelectValue />}
      </SelectTrigger>
      <SelectContent align={compact ? 'end' : 'start'}>
        {LANGUAGES.map((language) => (
          <SelectItem key={language.code} value={language.code}>
            {language.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  )
}
