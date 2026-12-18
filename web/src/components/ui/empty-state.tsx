import type { ReactNode } from 'react'

import { cn } from '@/lib/utils'

/** The one empty state: icon, a title, one explanation and the relevant action. */
function EmptyState({
  icon,
  title,
  body,
  action,
  className,
}: {
  icon: ReactNode
  title: string
  body: string
  action?: ReactNode
  className?: string
}) {
  return (
    <div className={cn('flex flex-col items-center px-6 py-16 text-center animate-[vb-fade-in_180ms_cubic-bezier(0.2,0,0,1)]', className)}>
      {icon}
      <p className="mt-3 text-base font-semibold">{title}</p>
      <p className="mt-1 max-w-sm text-[13px] text-muted-foreground">{body}</p>
      {action ? <div className="mt-4">{action}</div> : null}
    </div>
  )
}

export { EmptyState }
