import type { ReactNode } from 'react'

import type { PagePath } from '@/lib/pages'

/** Page-level actions only: the top bar owns the page's one h1 (DESIGN 7.2). */
function PageHeader({ actions }: { page: PagePath; actions?: ReactNode }) {
  if (!actions) return null

  return <div className="flex flex-wrap items-center justify-end gap-2">{actions}</div>
}

export { PageHeader }
