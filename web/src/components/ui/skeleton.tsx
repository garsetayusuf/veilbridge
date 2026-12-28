import * as React from 'react'

import { cn } from '@/lib/utils'

function Skeleton({ className, ...props }: React.ComponentProps<'div'>) {
  return <div data-slot="skeleton" className={cn('animate-pulse [animation-duration:1.5s] rounded-md bg-surface-raised', className)} {...props} />
}

export { Skeleton }
