import { Link, useRouterState } from '@tanstack/react-router'
import { ArrowUpRight } from 'lucide-react'
import { motion, useReducedMotion } from 'motion/react'
import { useState } from 'react'

import { DocsSearch } from '@/components/docs-search'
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
import { EASE } from '@/lib/motion'
import { cn } from '@/lib/utils'

const NAV = [
  { label: 'How it works', href: '/#how-it-works' },
  { label: 'Agents', href: '/#agents' },
  { label: 'Docs', to: '/docs' as const },
  { label: 'GitHub', href: 'https://github.com/garsetayusuf/veilbridge' },
] as const

const navLinkClass =
  'relative inline-flex h-11 items-center text-sm text-muted-foreground transition-colors duration-150 ease-vb after:absolute after:bottom-2 after:left-0 after:h-px after:w-full after:origin-left after:scale-x-0 after:bg-foreground after:transition-transform after:duration-300 after:ease-vb hover:text-foreground hover:after:scale-x-100 data-[status=active]:text-foreground data-[status=active]:after:scale-x-100'

const menuList = { visible: { transition: { staggerChildren: 0.04, delayChildren: 0.08 } } }
const menuItem = {
  hidden: { opacity: 0, y: 8 },
  visible: { opacity: 1, y: 0, transition: { duration: 0.4, ease: EASE } },
}

export function SiteHeader() {
  const [open, setOpen] = useState(false)
  const reduceMotion = useReducedMotion() ?? false
  const pathname = useRouterState({ select: (state) => state.location.pathname })
  const showSearch = pathname.startsWith('/docs') || pathname === '/changelog'

  return (
    <header
      id="top"
      className="sticky top-0 z-50 border-b border-border bg-background/80 backdrop-blur-[8px]"
    >
      <div className={cn(CONTAINER, 'flex h-16 items-center gap-6')}>
        <Link to="/" className="rounded-sm" aria-label="Veilbridge home">
          <Wordmark className="text-lg" />
        </Link>
        <nav aria-label="Main" className="ml-auto hidden items-center gap-6 md:flex">
          {NAV.map((item) =>
            'to' in item ? (
              <Link key={item.label} to={item.to} className={navLinkClass}>
                {item.label}
              </Link>
            ) : (
              <a key={item.label} href={item.href} className={navLinkClass}>
                {item.label}
              </a>
            ),
          )}
        </nav>
        <div className="ml-auto flex items-center gap-1 md:ml-2">
          {showSearch ? <DocsSearch /> : null}
          <Button asChild size="sm" className="h-11 pl-4 pr-1.5">
            <Link to="/" hash="install">
              Install
              <span className="flex size-7 items-center justify-center rounded-full bg-primary-foreground/10 transition-transform duration-300 ease-vb group-hover/button:translate-x-0.5">
                <ArrowUpRight aria-hidden="true" className="size-4" />
              </span>
            </Link>
          </Button>
          <Sheet open={open} onOpenChange={setOpen}>
            <SheetTrigger asChild>
              <button
                type="button"
                aria-label={open ? 'Close menu' : 'Open menu'}
                className="flex size-11 items-center justify-center rounded-md text-muted-foreground transition-colors duration-150 ease-vb hover:bg-surface-hover hover:text-foreground md:hidden"
              >
                <span className="relative block h-4 w-5" aria-hidden="true">
                  <span
                    className={cn(
                      'absolute left-0 top-0.5 h-px w-5 bg-current transition-transform duration-300 ease-vb',
                      open && 'translate-y-[6px] rotate-45',
                    )}
                  />
                  <span
                    className={cn(
                      'absolute left-0 top-[7px] h-px w-5 bg-current transition-opacity duration-200 ease-vb',
                      open && 'opacity-0',
                    )}
                  />
                  <span
                    className={cn(
                      'absolute left-0 top-[13px] h-px w-5 bg-current transition-transform duration-300 ease-vb',
                      open && '-translate-y-[6px] -rotate-45',
                    )}
                  />
                </span>
              </button>
            </SheetTrigger>
            <SheetContent
              side="top"
              showCloseButton={false}
              overlayClassName="bg-transparent"
              className="border-t border-border bg-background/80 p-0 backdrop-blur-xl data-[side=top]:top-16 data-[side=top]:h-[calc(100dvh-4rem)] data-[side=top]:border-b-0"
            >
              <SheetHeader className="sr-only">
                <SheetTitle>Menu</SheetTitle>
                <SheetDescription>Site navigation</SheetDescription>
              </SheetHeader>
              <motion.ul
                initial={reduceMotion ? false : 'hidden'}
                animate="visible"
                variants={menuList}
                className="space-y-1 p-6"
              >
                {NAV.map((item) => (
                  <motion.li key={item.label} variants={menuItem}>
                    {'to' in item ? (
                      <Link
                        to={item.to}
                        onClick={() => setOpen(false)}
                        className="flex h-12 items-center rounded-md px-3 text-lg font-medium text-foreground transition-colors duration-150 ease-vb hover:bg-surface-hover"
                      >
                        {item.label}
                      </Link>
                    ) : (
                      <a
                        href={item.href}
                        onClick={() => setOpen(false)}
                        className="flex h-12 items-center rounded-md px-3 text-lg font-medium text-foreground transition-colors duration-150 ease-vb hover:bg-surface-hover"
                      >
                        {item.label}
                      </a>
                    )}
                  </motion.li>
                ))}
              </motion.ul>
            </SheetContent>
          </Sheet>
        </div>
      </div>
    </header>
  )
}
