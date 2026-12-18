import { HeadContent, Link, Scripts, createRootRoute, type ErrorComponentProps } from '@tanstack/react-router'

import { NotFound } from '@/components/not-found'
import { SiteFooter } from '@/components/site-footer'
import { SiteHeader } from '@/components/site-header'
import { SkipLink } from '@/components/skip-link'
import { Button } from '@/components/ui/button'

import { useLanguageSync } from '@/hooks/use-language'
import '@/lib/i18n'

import appCss from '../styles.css?url'

export const Route = createRootRoute({
  head: () => ({
    meta: [
      {
        charSet: 'utf-8',
      },
      {
        name: 'viewport',
        content: 'width=device-width, initial-scale=1',
      },
      {
        title: 'Veilbridge',
      },
      {
        name: 'description',
        content: 'A local privacy boundary for AI coding agents.',
      },
      {
        name: 'theme-color',
        content: '#0A0B0E',
      },
      { property: 'og:title', content: 'Veilbridge' },
      { property: 'og:description', content: 'A local privacy boundary for AI coding agents.' },
      { property: 'og:type', content: 'website' },
      { name: 'twitter:card', content: 'summary' },
      { name: 'twitter:title', content: 'Veilbridge' },
      { name: 'twitter:description', content: 'A local privacy boundary for AI coding agents.' },
    ],
    links: [
      {
        rel: 'stylesheet',
        href: appCss,
      },
      {
        rel: 'icon',
        href: '/favicon.svg',
        type: 'image/svg+xml',
      },
    ],
  }),
  shellComponent: RootDocument,
  notFoundComponent: NotFound,
  errorComponent: RootError,
})

function RootDocument({ children }: { children: React.ReactNode }) {
  useLanguageSync()

  return (
    <html lang="en" className="dark">
      <head>
        <HeadContent />
      </head>
      <body>
        <div aria-hidden="true" className="pointer-events-none fixed inset-0 -z-10">
          <div className="absolute inset-0 bg-[linear-gradient(to_right,rgba(231,233,239,0.03)_1px,transparent_1px),linear-gradient(to_bottom,rgba(231,233,239,0.03)_1px,transparent_1px)] bg-[size:56px_56px] [mask-image:radial-gradient(ellipse_70%_60%_at_50%_0%,black,transparent)]" />
          <div className="absolute inset-0 bg-[radial-gradient(600px_circle_at_50%_-10%,rgba(0,229,255,0.08),transparent)]" />
        </div>
        {children}

        <Scripts />
      </body>
    </html>
  )
}


function RootError({ error }: ErrorComponentProps) {
  const message = error instanceof Error ? error.message : ''
  return (
    <>
      <SkipLink />
      <SiteHeader />
      <main
        id="content"
        className="mx-auto flex w-full max-w-[1152px] flex-col items-center px-4 py-24 text-center sm:px-5 md:py-32 lg:px-6"
      >
        <title>Error - Veilbridge</title>
        <p className="font-mono text-sm text-danger">error</p>
        <h1 className="mt-3 text-4xl font-semibold tracking-[-0.02em]">Something went wrong</h1>
        <p className="mt-3 max-w-[48ch] text-base leading-[26px] text-muted-foreground text-pretty">
          {message || 'An unexpected error stopped this page from rendering.'}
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
