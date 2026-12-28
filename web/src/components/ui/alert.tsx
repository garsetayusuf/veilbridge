import type { ReactNode } from 'react'

import { cn } from '@/lib/utils'

type AlertTone = 'info' | 'warning' | 'danger' | 'success'

const tones: Record<AlertTone, { box: string; title: string }> = {
  info: { box: 'border-l-primary bg-surface', title: 'text-foreground' },
  warning: { box: 'border-l-warning bg-alert-warning', title: 'text-warning' },
  danger: { box: 'border-l-danger bg-alert-danger', title: 'text-danger' },
  success: { box: 'border-l-success bg-alert-success', title: 'text-success' },
}

function Alert({
  tone = 'info',
  title,
  children,
  className,
}: {
  tone?: AlertTone
  title: string
  children?: ReactNode
  className?: string
}) {
  return (
    <div
      role={tone === 'danger' ? 'alert' : undefined}
      data-slot="alert"
      className={cn('rounded-md border border-border border-l-[3px] px-4 py-3', tones[tone].box, className)}
    >
      <p className={cn('text-sm font-semibold', tones[tone].title)}>{title}</p>
      {children ? <div className="mt-1 text-[13px] leading-5 text-foreground">{children}</div> : null}
    </div>
  )
}

export { Alert }
