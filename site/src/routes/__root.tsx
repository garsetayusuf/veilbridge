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
      { rel: 'icon', href: '/favicon-32.png', type: 'image/png', sizes: '32x32' },
      { rel: 'icon', href: '/favicon-16.png', type: 'image/png', sizes: '16x16' },
      { rel: 'icon', href: '/favicon.ico', sizes: 'any' },
      { rel: 'apple-touch-icon', href: '/apple-touch-icon.png', sizes: '180x180' },
      { rel: 'icon', href: '/icon-192.png', type: 'image/png', sizes: '192x192' },
      { rel: 'icon', href: '/icon-512.png', type: 'image/png', sizes: '512x512' },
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
