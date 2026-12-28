import type { ReactNode } from 'react'

import { Ban, EyeOff, MinusCircle, ShieldCheck, type LucideIcon } from 'lucide-react'

import { cn } from '@/lib/utils'

export type Tone = 'success' | 'warning' | 'danger' | 'neutral'

const icons: Record<Tone, LucideIcon> = {
  success: ShieldCheck,
  danger: Ban,
  warning: EyeOff,
  neutral: MinusCircle,
}

/** A verdict's badge; unknown verdicts stay neutral and keep their raw text. */
export const verdictBadges: Record<string, { tone: Tone; labelKey: string }> = {
  protected: { tone: 'success', labelKey: 'common.protected' },
  blocked: { tone: 'danger', labelKey: 'common.blocked' },
  withheld: { tone: 'warning', labelKey: 'common.withheld' },
}

const tones: Record<Tone, string> = {
  success: 'border-[#1F5C3E] bg-[#0E2A1D] text-[#5BE49B]',
  warning: 'border-[#5C431C] bg-[#2A1F0E] text-[#F5B94A]',
  danger: 'border-[#5C2430] bg-[#2C1416] text-[#FF6B6B]',
  neutral: 'border-border-strong bg-surface-raised text-muted-foreground',
}

function StatusBadge({ tone, children, className }: { tone: Tone; children: ReactNode; className?: string }) {
  const Icon = icons[tone]

  return (
    <span
      className={cn(
        'inline-flex h-5 items-center gap-1.5 rounded-sm border px-2 text-xs font-medium whitespace-nowrap transition-colors duration-[120ms]',
        tones[tone],
        className,
      )}
    >
      <Icon aria-hidden="true" className="size-3 shrink-0" />
      {children}
    </span>
  )
}

export { StatusBadge }
