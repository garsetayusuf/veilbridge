import { Link } from '@tanstack/react-router'

import { SiteFooter } from '@/components/site-footer'
import { SiteHeader } from '@/components/site-header'
import { SkipLink } from '@/components/skip-link'
import { Button } from '@/components/ui/button'
import { CONTAINER } from '@/lib/layout'
import { cn } from '@/lib/utils'

export function NotFound() {
  return (
    <>
      <SkipLink />
      <SiteHeader />
      <main
        id="content"
        className={cn(CONTAINER, 'flex flex-col items-center py-24 text-center md:py-32')}
      >
        <title>Page not found - Veilbridge</title>
        <p className="font-mono text-sm text-primary">404</p>
        <h1 className="mt-3 text-4xl font-semibold tracking-[-0.02em]">Page not found</h1>
        <p className="mt-3 max-w-[48ch] text-base leading-[26px] text-muted-foreground text-pretty">
          That page does not exist, or it has moved. The documentation index is the fastest way back.
        </p>
        <div className="mt-8 flex flex-wrap items-center justify-center gap-3">
          <Button asChild className="h-11 px-5">
            <Link to="/">Back home</Link>
          </Button>
          <Button asChild variant="outline" className="h-11 px-5">
            <Link to="/docs">Browse docs</Link>
          </Button>
        </div>
      </main>
      <SiteFooter />
    </>
  )
}
