import { useEffect, useRef, useState, type ReactNode } from 'react'

import { Link, Outlet, useRouterState } from '@tanstack/react-router'
import {
  Activity,
  Bot,
  FlaskConical,
  Gauge,
  KeyRound,
  Menu,
  PanelLeftClose,
  PanelLeftOpen,
  ScrollText,
  Settings,
  SlidersHorizontal,
} from 'lucide-react'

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
    items: [
      { to: '/settings', label: 'Settings', icon: Settings },
      { to: '/audit', label: 'Audit', icon: ScrollText },
    ],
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
  '/audit': { title: 'Audit', description: 'Auth events and refusals. Lines are sanitized by the daemon.' },
}

const sidebarKey = 'vb-sidebar'

function readCollapsed(): boolean {
  try {
    return localStorage.getItem(sidebarKey) === 'collapsed'
  } catch {
    return false
  }
}

function Shell() {
  const pathname = useRouterState({ select: (state) => state.location.pathname })
  const page = pages[pathname]
  const section = navGroups.find((group) => group.items.some((item) => item.to === pathname))?.label ?? 'Console'
  const [collapsed, setCollapsed] = useState(readCollapsed)
  const [menuOpen, setMenuOpen] = useState(false)

  useEffect(() => setMenuOpen(false), [pathname])

  const toggleCollapsed = () => {
    setCollapsed((current) => {
      const next = !current
      try {
        localStorage.setItem(sidebarKey, next ? 'collapsed' : 'expanded')
      } catch {
        // Private mode can deny storage; the toggle still works for this visit.
      }
      return next
    })
  }

  return (
    <div className="flex min-h-dvh bg-background text-foreground">
      <a
        href="#main"
        className="sr-only focus:not-sr-only focus:absolute focus:top-3 focus:left-3 focus:z-50 focus:rounded-md focus:border focus:border-border-strong focus:bg-surface-raised focus:px-3 focus:py-2 focus:text-sm"
      >
        Skip to content
      </a>

      <aside
        className={cn(
          'sticky top-0 hidden h-dvh shrink-0 flex-col overflow-hidden border-r border-border bg-surface transition-[width] duration-200 ease-out motion-reduce:transition-none lg:flex',
          collapsed ? 'w-14' : 'w-60',
        )}
      >
        <SidebarContent pathname={pathname} collapsed={collapsed} onToggleCollapsed={toggleCollapsed} />
      </aside>

      <SidebarSheet open={menuOpen} onClose={() => setMenuOpen(false)}>
        <SidebarContent pathname={pathname} collapsed={false} />
      </SidebarSheet>

      <div className="flex min-w-0 flex-1 flex-col">
        <header className="flex h-14 shrink-0 items-center justify-between gap-4 border-b border-border px-4 sm:px-6 lg:px-8">
          <div className="flex min-w-0 items-center gap-2 sm:gap-3">
            <Button
              variant="ghost"
              size="icon"
              className="lg:hidden"
              aria-label="Open menu"
              onClick={() => setMenuOpen(true)}
            >
              <Menu />
            </Button>
            <div className="flex min-w-0 items-baseline gap-3">
              <span className="hidden text-[13px] text-faint md:inline">{section} /</span>
              <h1 className="truncate text-xl leading-7 font-semibold">{page?.title ?? 'Not found'}</h1>
              {page ? (
                <p className="hidden truncate text-[13px] text-muted-foreground xl:block">{page.description}</p>
              ) : null}
            </div>
          </div>
          <div className="flex shrink-0 items-center gap-2 sm:gap-3">
            <LocalOnlyChip />
            <span className="hidden sm:block">
              <ConnectionBadge />
            </span>
            <AccountMenu />
          </div>
        </header>
        <main
          id="main"
          className="mx-auto w-full max-w-[1280px] flex-1 px-4 py-6 sm:px-6 lg:px-8 lg:py-8"
        >
          <Outlet />
        </main>
      </div>
    </div>
  )
}

function SidebarContent({
  pathname,
  collapsed,
  onToggleCollapsed,
}: {
  pathname: string
  collapsed: boolean
  onToggleCollapsed?: () => void
}) {
  return (
    <>
      <div
        className={cn(
          'flex h-14 shrink-0 items-center',
          collapsed ? 'justify-center px-2' : 'justify-between px-4',
        )}
      >
        {collapsed ? null : <Wordmark className="text-[15px]" />}
        {onToggleCollapsed ? (
          <Button
            variant="ghost"
            size="icon"
            aria-label={collapsed ? 'Expand sidebar' : 'Collapse sidebar'}
            aria-expanded={!collapsed}
            onClick={onToggleCollapsed}
          >
            {collapsed ? <PanelLeftOpen /> : <PanelLeftClose />}
          </Button>
        ) : null}
      </div>

      <nav aria-label="Dashboard" className="flex-1 overflow-x-hidden overflow-y-auto px-2 py-4">
        {navGroups.map((group, index) => (
          <div
            key={group.label}
            className={cn(index > 0 && (collapsed ? 'mt-2 border-t border-border pt-2' : 'mt-6'))}
          >
            {collapsed ? null : (
              <p className="px-3 pb-2 text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase">
                {group.label}
              </p>
            )}
            <ul className="space-y-1">
              {group.items.map((item) => (
                <li key={item.to}>
                  <Link
                    to={item.to}
                    title={collapsed ? item.label : undefined}
                    className={cn(
                      'relative flex h-9 items-center gap-2 rounded-md text-sm text-muted-foreground transition-colors duration-150 hover:bg-surface-hover hover:text-foreground',
                      collapsed ? 'justify-center' : 'px-3',
                      pathname === item.to &&
                        'bg-surface-hover font-medium text-foreground before:absolute before:inset-y-2 before:left-0 before:w-0.5 before:rounded-full before:bg-primary',
                    )}
                  >
                    <item.icon className="size-4 shrink-0" aria-hidden="true" strokeWidth={1.75} />
                    <span className={collapsed ? 'sr-only' : undefined}>{item.label}</span>
                  </Link>
                </li>
              ))}
            </ul>
          </div>
        ))}
      </nav>

      <DaemonRow collapsed={collapsed} />
    </>
  )
}

/** Below lg the same sidebar slides in as a sheet from the header trigger. */
function SidebarSheet({ open, onClose, children }: { open: boolean; onClose: () => void; children: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null)

  useEffect(() => {
    const dialog = ref.current
    if (!dialog) return
    if (open && !dialog.open) dialog.showModal()
    if (!open && dialog.open) dialog.close()
  }, [open])

  return (
    <dialog
      ref={ref}
      aria-label="Dashboard navigation"
      onClose={onClose}
      onClick={(event) => {
        if (event.target === ref.current) onClose()
      }}
      className="m-0 h-dvh max-h-none w-60 max-w-none rounded-none border-r border-border bg-surface p-0 text-foreground backdrop:bg-[rgba(4,5,8,.72)]"
    >
      <div className="flex h-dvh flex-col">{children}</div>
    </dialog>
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
      <Button variant="ghost" size="sm" onClick={() => logout.mutate()} loading={logout.isPending}>
        {logout.isPending ? 'Signing out...' : 'Log out'}
      </Button>
    </div>
  )
}

export { Shell }
