import { ChevronDown, Globe } from 'lucide-react'
import { useId } from 'react'
import { useTranslation } from 'react-i18next'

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
  const selectId = useId()
  const current = LANGUAGES.find((language) => language.code === i18n.language)
  const currentCode = current?.code ?? 'en'
  const shortCode = currentCode.split('-')[0].toUpperCase()

  return (
    <div
      className={cn(
        'relative flex h-11 items-center rounded-md text-muted-foreground transition-colors duration-[120ms] ease-vb hover:bg-surface-hover hover:text-foreground',
        compact ? 'w-[72px] border border-input' : 'w-full',
        className,
      )}
    >
      <label htmlFor={selectId} className="sr-only">
        Language
      </label>
      <Globe
        aria-hidden="true"
        className={cn('pointer-events-none absolute top-1/2 size-4 -translate-y-1/2', compact ? 'left-2.5' : 'left-3')}
      />
      <select
        id={selectId}
        title="Language"
        value={currentCode}
        onChange={(event) => {
          changeLanguage(event.target.value)
          onLanguageChange?.()
        }}
        className={cn(
          'h-11 w-full cursor-pointer appearance-none rounded-md bg-transparent text-sm text-inherit outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring',
          compact ? 'pl-8 pr-8 text-transparent' : 'pl-10 pr-8',
        )}
      >
        {LANGUAGES.map((language) => (
          <option key={language.code} value={language.code}>
            {language.label}
          </option>
        ))}
      </select>
      {compact ? (
        <span
          aria-hidden="true"
          className="pointer-events-none absolute left-8 font-mono text-[13px] leading-none text-inherit"
        >
          {shortCode}
        </span>
      ) : null}
      <ChevronDown
        aria-hidden="true"
        className={cn(
          'pointer-events-none absolute top-1/2 size-3.5 -translate-y-1/2',
          compact ? 'right-2' : 'right-3',
        )}
      />
    </div>
  )
}
