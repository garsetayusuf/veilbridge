import { Link, useRouterState } from '@tanstack/react-router'
import { useState } from 'react'
import { useTranslation } from 'react-i18next'

import { DocsSearch } from '@/components/docs-search'
import { LanguageSwitcher } from '@/components/language-switcher'
import { Button } from '@/components/ui/button'
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
  SheetTrigger,
} from '@/components/ui/sheet'
import { Wordmark } from '@/components/wordmark'
import { CONTAINER } from '@/lib/layout'
import { cn } from '@/lib/utils'

const NAV = [
  { key: 'nav.howItWorks', to: '/' as const, hash: 'how-it-works' },
  { key: 'nav.agents', to: '/' as const, hash: 'agents' },
  { key: 'nav.docs', to: '/docs' as const },
  { key: 'nav.github', href: 'https://github.com/garsetayusuf/veilbridge' },
] as const

const navLinkClass =
  'relative inline-flex h-11 items-center text-sm text-muted-foreground transition-colors duration-[120ms] ease-vb after:absolute after:bottom-2 after:left-0 after:h-px after:w-full after:origin-left after:scale-x-0 after:bg-foreground after:transition-transform after:duration-[240ms] after:ease-vb hover:text-foreground hover:after:scale-x-100 focus-visible:text-foreground focus-visible:after:scale-x-100'

export function SiteHeader() {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  const pathname = useRouterState({ select: (state) => state.location.pathname })
  const showSearch = pathname.startsWith('/docs') || pathname === '/changelog'

  return (
    <header
      id="top"
      className="sticky top-0 z-50 border-b border-border bg-background/80 backdrop-blur-[8px]"
    >
      <div className={cn(showSearch ? 'w-full px-4' : CONTAINER, 'flex h-16 items-center gap-6')}>
        <Link to="/" className="rounded-sm" aria-label="Veilbridge home">
          <Wordmark className="text-xl" />
        </Link>
        <nav aria-label="Main" className="ml-auto hidden items-center gap-6 md:flex">
          {NAV.map((item) =>
            'href' in item ? (
              <a key={item.key} href={item.href} className={navLinkClass}>
                {t(item.key)}
              </a>
            ) : (
              <Link
                key={item.key}
                to={item.to}
                hash={'hash' in item ? item.hash : undefined}
                className={navLinkClass}
              >
                {t(item.key)}
              </Link>
            ),
          )}
        </nav>
        <div className="ml-auto flex items-center gap-2 md:ml-2">
          {showSearch ? <DocsSearch /> : null}
          <LanguageSwitcher compact className="hidden md:flex" />
          <Button asChild size="sm" className="hidden h-11 px-4 sm:inline-flex">
            <Link to="/" hash="install">
              {t('nav.install')}
            </Link>
          </Button>
          <Sheet open={open} onOpenChange={setOpen}>
            <SheetTrigger asChild>
              <button
                type="button"
                aria-label={open ? 'Close menu' : 'Open menu'}
                className="flex size-11 items-center justify-center rounded-md text-muted-foreground transition-colors duration-[120ms] ease-vb hover:bg-surface-hover hover:text-foreground md:hidden"
              >
                <span className="relative block h-4 w-5" aria-hidden="true">
                  <span
                    className={cn(
                      'absolute left-0 top-0.5 h-px w-5 bg-current transition-transform duration-[240ms] ease-vb',
                      open && 'translate-y-[6px] rotate-45',
                    )}
                  />
                  <span
                    className={cn(
                      'absolute left-0 top-[7px] h-px w-5 bg-current transition-opacity duration-[180ms] ease-vb',
                      open && 'opacity-0',
                    )}
                  />
                  <span
                    className={cn(
                      'absolute left-0 top-[13px] h-px w-5 bg-current transition-transform duration-[240ms] ease-vb',
                      open && '-translate-y-[6px] -rotate-45',
                    )}
                  />
                </span>
              </button>
            </SheetTrigger>
            <SheetContent
              side="top"
              showCloseButton={false}
              className="border-t border-border p-0 data-[side=top]:top-16 data-[side=top]:h-[calc(100dvh-4rem)] data-[side=top]:border-b-0"
            >
              <SheetHeader className="sr-only">
                <SheetTitle>Menu</SheetTitle>
                <SheetDescription>Site navigation</SheetDescription>
              </SheetHeader>
              <nav aria-label="Main" className="p-6">
                <ul className="space-y-1">
                {NAV.map((item, index) => (
                  <li
                    key={item.key}
                    className="vb-menu-item"
                    style={{ animationDelay: `${80 + index * 40}ms` }}
                  >
                    {'href' in item ? (
                      <a
                        href={item.href}
                        onClick={() => setOpen(false)}
                        className="flex h-12 items-center rounded-md px-3 text-xl font-medium text-foreground transition-colors duration-[120ms] ease-vb hover:bg-surface-hover"
                      >
                        {t(item.key)}
                      </a>
                    ) : (
                      <Link
                        to={item.to}
                        hash={'hash' in item ? item.hash : undefined}
                        onClick={() => setOpen(false)}
                        className="flex h-12 items-center rounded-md px-3 text-xl font-medium text-foreground transition-colors duration-[120ms] ease-vb hover:bg-surface-hover"
                      >
                        {t(item.key)}
                      </Link>
                    )}
                  </li>
                ))}
              </ul>
                </nav>
              <div className="vb-menu-item border-t border-border px-6 py-4" style={{ animationDelay: '240ms' }}>
                <LanguageSwitcher onLanguageChange={() => setOpen(false)} />
              </div>
            </SheetContent>
          </Sheet>
        </div>
      </div>
    </header>
  )
}
