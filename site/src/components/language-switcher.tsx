import { Globe } from 'lucide-react'
import { useTranslation } from 'react-i18next'

import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { changeLanguage } from '@/hooks/use-language'
import { LANGUAGES } from '@/lib/i18n'
import { cn } from '@/lib/utils'

export function LanguageSwitcher({ compact = false, className }: { compact?: boolean; className?: string }) {
  const { i18n } = useTranslation()

  return (
    <Select value={i18n.language} onValueChange={changeLanguage}>
      <SelectTrigger
        aria-label="Language"
        className={cn(
          'h-11 gap-2 border-transparent bg-transparent text-muted-foreground shadow-none transition-colors duration-[120ms] ease-vb hover:bg-surface-hover hover:text-foreground',
          compact ? 'w-11 justify-center px-0 [&>span]:hidden' : 'w-full px-3',
          className,
        )}
      >
        <Globe aria-hidden="true" className="size-4 shrink-0" />
        <SelectValue />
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
