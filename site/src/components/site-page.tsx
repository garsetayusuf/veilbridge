import type { ReactNode } from 'react'

import { PageTransition } from '@/components/page-transition'
import { SiteFooter } from '@/components/site-footer'
import { SiteHeader } from '@/components/site-header'
import { SkipLink } from '@/components/skip-link'
import { CONTAINER } from '@/lib/layout'
import { cn } from '@/lib/utils'

export function SitePage({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <>
      <SkipLink />
      <SiteHeader />
      <main id="content">
        <PageTransition>
          <div className={cn(CONTAINER, 'py-10 md:py-16', className)}>{children}</div>
        </PageTransition>
      </main>
      <SiteFooter />
    </>
  )
}
