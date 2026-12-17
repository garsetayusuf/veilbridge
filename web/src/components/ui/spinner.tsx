import { Loader2 } from 'lucide-react'

import { cn } from '@/lib/utils'

/** A pending indicator for buttons - never a spinner alone in empty space. */
function Spinner({ className }: { className?: string }) {
  return <Loader2 data-slot="spinner" aria-hidden="true" className={cn('size-4 animate-spin', className)} />
}

export { Spinner }
