import { Link, Outlet, useRouterState } from '@tanstack/react-router'
import { Activity, Bot, FlaskConical, Gauge, KeyRound, Settings, SlidersHorizontal } from 'lucide-react'

import { useLogout, useSession } from '@/lib/session'
import { cn } from '@/lib/utils'

import { ConnectionBadge, DaemonRow } from './connection'
import { Button } from './ui/button'
import { Wordmark } from './wordmark'

const navGroups = [
  {
    label: 'Console',
    items: [
      { to: '/', label: 'Overview', icon: Gauge },
      { to: '/secrets', label: 'Secrets', icon: KeyRound },
      { to: '/policies', label: 'Policies', icon: SlidersHorizontal },
      { to: '/agents', label: 'Agents', icon: Bot },
      { to: '/activity', label: 'Activity', icon: Activity },
      { to: '/playground', label: 'Playground', icon: FlaskConical },
    ],
  },
  {
    label: 'System',
    items: [{ to: '/settings', label: 'Settings', icon: Settings }],
  },
] as const

const pages: Record<string, { title: string; description: string }> = {
  '/': { title: 'Overview', description: 'Daemon status at a glance.' },
  '/secrets': { title: 'Secrets', description: 'Names and sources only. Values are never shown.' },
  '/policies': { title: 'Policies', description: 'What the daemon restores, and where.' },
  '/agents': { title: 'Agents', description: 'Hook health per agent, as the daemon reports it.' },
  '/activity': { title: 'Activity', description: 'Recent refusals. Lines are sanitized by the daemon.' },
  '/playground': { title: 'Playground', description: 'Scan or sanitize text locally - nothing leaves the machine.' },
  '/settings': { title: 'Settings', description: 'Account, password and the dashboard itself.' },
}

function Shell() {
  const pathname = useRouterState({ select: (state) => state.location.pathname })
  const page = pages[pathname]

  return (
    <div className="flex min-h-dvh bg-background text-foreground">
      <a
        href="#main"
        className="sr-only focus:not-sr-only focus:absolute focus:top-3 focus:left-3 focus:z-50 focus:rounded-md focus:border focus:border-border-strong focus:bg-surface-raised focus:px-3 focus:py-2 focus:text-sm"
      >
        Skip to content
      </a>

      {/* shortcut: the sidebar stays fixed below lg, upgrade to the slide-over Sheet (DESIGN 5.8) when mobile use matters */}
      <aside className="sticky top-0 flex h-dvh w-60 shrink-0 flex-col border-r border-border bg-surface">
        <div className="flex h-14 shrink-0 items-center px-4">
          <Wordmark className="text-[15px]" />
        </div>
        <nav aria-label="Dashboard" className="flex-1 overflow-y-auto px-3 py-4">
          {navGroups.map((group, index) => (
            <div key={group.label} className={index > 0 ? 'mt-6' : undefined}>
              <p className="px-3 pb-2 text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase">
                {group.label}
              </p>
              <ul className="space-y-1">
                {group.items.map((item) => (
                  <li key={item.to}>
                    <Link
                      to={item.to}
                      className={cn(
                        'relative flex h-9 items-center gap-2 rounded-md px-3 text-sm font-medium text-muted-foreground transition-colors duration-150 hover:bg-surface-hover hover:text-foreground',
                        pathname === item.to &&
                          'bg-surface-hover text-foreground before:absolute before:inset-y-2 before:left-0 before:w-0.5 before:rounded-full before:bg-primary',
                      )}
                    >
                      <item.icon className="size-4" aria-hidden="true" />
                      {item.label}
                    </Link>
                  </li>
                ))}
              </ul>
            </div>
          ))}
        </nav>
        <DaemonRow />
      </aside>

      <div className="flex min-w-0 flex-1 flex-col">
        <header className="flex h-14 shrink-0 items-center justify-between gap-4 border-b border-border px-6 lg:px-8">
          <div className="flex min-w-0 items-baseline gap-3">
            <h1 className="truncate text-xl leading-7 font-semibold">{page?.title ?? 'Not found'}</h1>
            {page ? (
              <p className="hidden truncate text-[13px] text-muted-foreground md:block">{page.description}</p>
            ) : null}
          </div>
          <div className="flex shrink-0 items-center gap-3">
            <LocalOnlyChip />
            <ConnectionBadge />
            <AccountMenu />
          </div>
        </header>
        <main id="main" className="mx-auto w-full max-w-[1280px] flex-1 px-6 py-6 lg:px-8 lg:py-8">
          <Outlet />
        </main>
      </div>
    </div>
  )
}

function LocalOnlyChip() {
  return (
    <span className="hidden items-center gap-2 sm:flex">
      <span className="flex items-center gap-1.5 rounded-sm border border-border bg-surface px-2 py-1 font-mono text-xs text-muted-foreground">
        <span aria-hidden="true" className="size-1.5 rounded-full bg-success" />
        127.0.0.1
      </span>
      <span className="text-xs font-medium tracking-[0.04em] text-faint uppercase">local only</span>
    </span>
  )
}

function AccountMenu() {
  const session = useSession()
  const logout = useLogout()

  return (
    <div className="flex items-center gap-2">
      {session.data?.name ? (
        <span className="hidden max-w-40 truncate text-[13px] text-muted-foreground md:inline">{session.data.name}</span>
      ) : null}
      <Button variant="ghost" size="sm" onClick={() => logout.mutate()} disabled={logout.isPending}>
        Log out
      </Button>
    </div>
  )
}

export { Shell }
