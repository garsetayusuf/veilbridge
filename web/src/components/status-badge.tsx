import type { ReactNode } from 'react'

import { cn } from '@/lib/utils'

export type Tone = 'success' | 'warning' | 'danger' | 'neutral'

const tones: Record<Tone, string> = {
  success: 'border-[#1F5C3E] bg-[#0E2A1D] text-[#5BE49B]',
  warning: 'border-[#5C431C] bg-[#2A1F0E] text-[#F5B94A]',
  danger: 'border-[#5C2430] bg-[#2C1416] text-[#FF6B6B]',
  neutral: 'border-border-strong bg-surface-raised text-muted-foreground',
}

function StatusBadge({ tone, children, className }: { tone: Tone; children: ReactNode; className?: string }) {
  return (
    <span
      className={cn(
        'inline-flex h-5 items-center gap-1.5 rounded-sm border px-2 text-xs font-medium whitespace-nowrap',
        tones[tone],
        className,
      )}
    >
      <span aria-hidden="true" className="size-1.5 shrink-0 rounded-full bg-current" />
      {children}
    </span>
  )
}

export { StatusBadge }
