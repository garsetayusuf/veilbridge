import { useEffect, useRef, useState, type ReactNode } from 'react'

import { Link, Outlet, useNavigate, useRouterState } from '@tanstack/react-router'
import { LogOut, Menu, PanelLeftClose, PanelLeftOpen, Settings, UserRound } from 'lucide-react'
import { useTranslation } from 'react-i18next'

import { useLiveSync } from '@/lib/live-sync'
import { pageMeta, type PageMeta } from '@/lib/pages'
import { useLogout, useSession } from '@/lib/session'
import { cn } from '@/lib/utils'

import { ConnectionBadge, DaemonRow } from './connection'
import { LanguageSwitcher } from './language-switcher'
import { Avatar, AvatarFallback } from './ui/avatar'
import { Button } from './ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from './ui/dropdown-menu'
import { Spinner } from './ui/spinner'
import { Wordmark } from './wordmark'

const navGroups = [
  {
    section: 'console',
    paths: ['/', '/secrets', '/policies', '/agents', '/activity', '/sessions', '/approvals', '/playground'],
  },
  { section: 'system', paths: ['/settings', '/audit', '/status', '/doctor'] },
] as const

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
  const meta = (pageMeta as Record<string, PageMeta | undefined>)[pathname]
  const { t } = useTranslation()
  useLiveSync()
  const [collapsed, setCollapsed] = useState(readCollapsed)
  const [menuOpen, setMenuOpen] = useState(false)

  useEffect(() => setMenuOpen(false), [pathname])

  useEffect(() => {
    document.title = meta ? `${t(meta.titleKey)} - Veilbridge Console` : 'Veilbridge Console'
  }, [meta, t])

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
        {t('shell.skipToContent')}
      </a>

      <aside
        id="app-sidebar"
        className={cn(
          'sticky top-0 hidden h-dvh shrink-0 flex-col overflow-hidden border-r border-border bg-surface transition-[width] duration-[180ms] ease-out motion-reduce:transition-none lg:flex',
          collapsed ? 'w-14' : 'w-60',
        )}
      >
        <SidebarContent pathname={pathname} collapsed={collapsed} onToggleCollapsed={toggleCollapsed} />
      </aside>

      <SidebarSheet open={menuOpen} onClose={() => setMenuOpen(false)}>
        <SidebarContent pathname={pathname} collapsed={false} onClose={() => setMenuOpen(false)} />
      </SidebarSheet>

      <div className="flex min-w-0 flex-1 flex-col">
        <header className="sticky top-0 z-30 flex h-14 shrink-0 items-center justify-between gap-3 border-b border-border bg-background/80 px-4 backdrop-blur-[8px] lg:px-5">
          <div className="flex min-w-0 items-center gap-2">
            <Button
              variant="ghost"
              size="icon"
              className="-ml-2 size-8 lg:hidden"
              aria-label={t('shell.openMenu')}
              title={t('shell.openMenu')}
              onClick={() => setMenuOpen(true)}
            >
              <Menu />
            </Button>
            <p className="truncate text-[13px] text-muted-foreground">
              <span className="text-faint">{t(`shell.nav.${meta?.section ?? 'console'}`)}</span>
              <span aria-hidden="true" className="px-1.5 text-faint">
                /
              </span>
              <span>{meta ? t(meta.titleKey) : t('page.notFound')}</span>
            </p>
          </div>
          <div className="flex shrink-0 items-center gap-2 sm:gap-3">
            <span className="hidden items-center gap-1.5 rounded-sm border border-border bg-surface px-2 py-1 font-mono text-xs text-muted-foreground sm:flex">
              <span aria-hidden="true" className="size-1.5 rounded-full bg-success" />
              127.0.0.1
            </span>
            <span className="hidden text-xs font-medium tracking-[0.04em] text-faint uppercase md:inline">
              {t('shell.localOnly')}
            </span>
            <ConnectionBadge />
            <LanguageSwitcher />
            <AccountMenu />
          </div>
        </header>
        <main id="main" tabIndex={-1} className="mx-auto w-full max-w-[1280px] flex-1 scroll-mt-16 px-6 py-6 focus-visible:outline-none lg:px-8 lg:py-8">
          <div key={pathname} >
            <Outlet />
          </div>
        </main>
      </div>
    </div>
  )
}

function SidebarContent({
  pathname,
  collapsed,
  onToggleCollapsed,
  onClose,
}: {
  pathname: string
  collapsed: boolean
  onToggleCollapsed?: () => void
  onClose?: () => void
}) {
  const { t } = useTranslation()

  return (
    <>
      <div className={cn('flex h-14 shrink-0 items-center', collapsed ? 'justify-center px-2' : 'justify-between px-4')}>
        {collapsed ? null : <Wordmark className="text-base" />}
        {onToggleCollapsed ? (
          <Button
            variant="ghost"
            size="icon"
            aria-label={collapsed ? t('shell.expandSidebar') : t('shell.collapseSidebar')}
            aria-expanded={!collapsed}
            aria-controls="app-sidebar"
            onClick={onToggleCollapsed}
          >
            {collapsed ? <PanelLeftOpen /> : <PanelLeftClose />}
          </Button>
        ) : null}
        {onClose ? (
          <Button variant="ghost" size="icon" aria-label={t('common.close')} onClick={onClose}>
            <PanelLeftClose />
          </Button>
        ) : null}
      </div>

      <nav aria-label={t('shell.dashboardNav')} className="flex-1 overflow-x-hidden overflow-y-auto px-2 py-4">
        {navGroups.map((group, index) => (
          <div key={group.section} className={cn(index > 0 && (collapsed ? 'mt-2 border-t border-border pt-2' : 'mt-6'))}>
            {collapsed ? null : (
              <p className="px-3 pb-2 text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase">
                {t(`shell.nav.${group.section}`)}
              </p>
            )}
            <ul className="space-y-1">
              {group.paths.map((path) => {
                const { titleKey, icon: Icon } = pageMeta[path]
                const title = t(titleKey)
                return (
                  <li key={path}>
                    <Link
                      to={path}
                      title={collapsed ? title : undefined}
                      className={cn(
                        'relative flex h-9 items-center gap-2 rounded-md text-sm font-normal text-muted-foreground transition-colors duration-[120ms] hover:bg-surface-hover hover:text-foreground',
                        collapsed ? 'justify-center' : 'px-3',
                        pathname === path &&
                          'bg-surface-hover font-medium text-foreground before:absolute before:inset-y-2 before:left-0 before:w-0.5 before:rounded-full before:bg-primary',
                      )}
                    >
                      <Icon className="size-4 shrink-0" aria-hidden="true" strokeWidth={1.75} />
                      <span className={collapsed ? 'sr-only' : undefined}>{title}</span>
                    </Link>
                  </li>
                )
              })}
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
  const { t } = useTranslation()

  useEffect(() => {
    const dialog = ref.current
    if (!dialog) return
    if (open && !dialog.open) dialog.showModal()
    if (!open && dialog.open) dialog.close()
  }, [open])

  return (
    <dialog
      ref={ref}
      aria-label={t('shell.navigation')}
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

function AccountMenu() {
  const session = useSession()
  const logout = useLogout()
  const navigate = useNavigate()
  const { t } = useTranslation()

  const name = session.data?.name
  const email = session.data?.email

  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button variant="ghost" size="icon" className="size-8 rounded-md" aria-label={t('shell.accountMenu')}>
          <Avatar className="size-8 rounded-md">
            <AvatarFallback className="border border-border-strong bg-surface-raised text-xs font-semibold">
              {initials(name) ?? <UserRound className="size-4" aria-hidden="true" />}
            </AvatarFallback>
          </Avatar>
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-56">
        <DropdownMenuLabel className="font-normal">
          <p className="truncate text-[13px] font-medium">{name ?? t('shell.localAccount')}</p>
          {email ? <p className="truncate text-xs text-muted-foreground">{email}</p> : null}
        </DropdownMenuLabel>
        <DropdownMenuSeparator />
        <DropdownMenuItem onSelect={() => void navigate({ to: '/settings' })}>
          <Settings className="size-3.5" aria-hidden="true" />
          {t('shell.settings')}
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={() => logout.mutate()} disabled={logout.isPending}>
          {logout.isPending ? <Spinner className="size-3.5" /> : <LogOut className="size-3.5" aria-hidden="true" />}
          {logout.isPending ? t('shell.signingOut') : t('shell.logOut')}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

function initials(name?: string | null): string | null {
  if (!name) return null
  return name
    .trim()
    .split(/\s+/)
    .slice(0, 2)
    .map((part) => part[0]?.toUpperCase() ?? '')
    .join('')
}

export { Shell }
