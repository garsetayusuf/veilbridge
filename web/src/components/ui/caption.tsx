import * as React from 'react'

import { cn } from '@/lib/utils'

function Caption({ className, ...props }: React.ComponentProps<'p'>) {
  return (
    <p
      data-slot="caption"
      className={cn('text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase', className)}
      {...props}
    />
  )
}

export { Caption }
