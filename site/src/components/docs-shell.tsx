import { Link, useRouterState } from '@tanstack/react-router'
import { ArrowLeft, ArrowRight, ChevronRight } from 'lucide-react'
import { useEffect, useId, useRef, useState, type ReactNode } from 'react'

import { DocsToc } from '@/components/docs-toc'
import { PageTransition } from '@/components/page-transition'
import { SiteFooter } from '@/components/site-footer'
import { SiteHeader } from '@/components/site-header'
import { SkipLink } from '@/components/skip-link'
import {
  Sidebar,
  SidebarContent,
  SidebarGroup,
  SidebarGroupContent,
  SidebarInset,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarProvider,
  SidebarTrigger,
} from '@/components/ui/sidebar'
import { DOCS_GROUPS, AGENT_SECTIONS, DOCS_PAGES } from '@/lib/docs'

const activeButtonClass =
  'relative h-8 data-[active=true]:bg-surface-hover data-[active=true]:font-medium data-[active=true]:text-foreground'

function CollapsibleGroup({
  label,
  defaultOpen,
  children,
}: {
  label: string
  defaultOpen: boolean
  children: ReactNode
}) {
  const [open, setOpen] = useState(defaultOpen)
  const contentId = useId()

  return (
    <div>
      <button
        type="button"
        aria-expanded={open}
        aria-controls={contentId}
        onClick={() => setOpen((value) => !value)}
        className="flex w-full items-center justify-between gap-2 rounded-md px-2 py-1.5 text-left text-xs font-medium uppercase tracking-[0.04em] text-muted-foreground transition-colors duration-[120ms] ease-vb hover:text-foreground"
      >
        {label}
        <ChevronRight
          aria-hidden="true"
          className={`size-3.5 transition-transform duration-[180ms] ease-vb ${open ? 'rotate-90' : ''}`}
        />
      </button>
      <div id={contentId} hidden={!open}>
        <div className="ml-2 mt-1 border-l border-border pl-2">{children}</div>
      </div>
    </div>
  )
}

function AgentSubmenu({ pathname, hash }: { pathname: string; hash: string }) {
  const activeRef = useRef<HTMLLIElement | null>(null)
  const activeHash = hash.replace(/^#/, '')

  useEffect(() => {
    activeRef.current?.scrollIntoView({ block: 'nearest' })
  }, [])

  return (
    <ul className="ml-4 mt-1 space-y-0.5 border-l border-border pl-2">
      {AGENT_SECTIONS.map((agent) => {
        const isActive = pathname === '/docs/agents' && activeHash === agent.id
        return (
          <li key={agent.id} ref={isActive ? activeRef : undefined}>
            <Link
              to="/docs/agents"
              hash={agent.id}
              aria-current={isActive ? 'location' : undefined}
              className={`relative flex h-8 items-center rounded-md px-2 text-[13px] transition-colors duration-[120ms] ease-vb ${
                isActive
                  ? 'bg-surface-hover font-medium text-foreground'
                  : 'text-muted-foreground hover:bg-surface-hover hover:text-foreground'
              }`}
            >
              {agent.label}
            </Link>
          </li>
        )
      })}
    </ul>
  )
}

function DocsSidebar() {
  const { pathname, hash } = useRouterState({
    select: (state) => ({ pathname: state.location.pathname, hash: state.location.hash }),
  })

  return (
    <Sidebar
      collapsible="offcanvas"
      className="md:sticky md:top-16 md:bottom-auto md:h-[calc(100dvh-4rem)] md:rounded-none"
    >
      <SidebarContent className="scrollbar-thin pt-3">
        <nav aria-label="Documentation" className="flex flex-col gap-2">
          {DOCS_GROUPS.map((group) => {
          const pages = DOCS_PAGES.filter((page) => page.group === group)
          return (
            <SidebarGroup key={group}>
              <SidebarGroupContent>
                <CollapsibleGroup label={group} defaultOpen>
                  <SidebarMenu>
                    {pages.map((page) => (
                      <SidebarMenuItem key={page.to}>
                        <SidebarMenuButton
                          asChild
                          isActive={pathname === page.to}
                          className={activeButtonClass}
                        >
                          <Link to={page.to}>{page.label}</Link>
                        </SidebarMenuButton>
                        {page.to === '/docs/agents' ? <AgentSubmenu pathname={pathname} hash={hash} /> : null}
                      </SidebarMenuItem>
                    ))}
                  </SidebarMenu>
                </CollapsibleGroup>
              </SidebarGroupContent>
            </SidebarGroup>
          )
        })}
        </nav>
      </SidebarContent>
    </Sidebar>
  )
}

export function DocsShell({ children }: { children: ReactNode }) {
  const pathname = useRouterState({ select: (state) => state.location.pathname })
  const currentIndex = DOCS_PAGES.findIndex((page) => page.to === pathname)
  const current = currentIndex >= 0 ? DOCS_PAGES[currentIndex] : undefined
  const previous = currentIndex > 0 ? DOCS_PAGES[currentIndex - 1] : undefined
  const next = currentIndex >= 0 && currentIndex < DOCS_PAGES.length - 1 ? DOCS_PAGES[currentIndex + 1] : undefined

  return (
    <>
      <SkipLink />
      <div className="flex min-h-[100dvh] flex-col">
        <SiteHeader />
        <div className="flex-1">
          <SidebarProvider
          style={{ '--sidebar-width': '15rem' } as React.CSSProperties}
          className="min-h-0 [&_[data-slot=sidebar-gap]]:hidden"
        >
            <DocsSidebar />
            <SidebarInset id="content" className="min-w-0 bg-transparent">
              <div className="flex items-center gap-2 px-4 pb-4 lg:hidden">
                <SidebarTrigger className="size-11" />
                <span className="text-sm font-medium text-muted-foreground">Documentation</span>
              </div>
              <PageTransition>
                <div className="grid gap-8 xl:min-h-[calc(100dvh-8rem)] xl:grid-cols-[minmax(0,1fr)_220px]">
                  <div className="mx-auto w-full min-w-0 max-w-[720px] break-words px-4 py-6 lg:px-5 md:px-6">
                    <nav aria-label="Breadcrumb" className="mb-5">
                    <ol className="flex items-center gap-2 text-xs text-faint">
                      <li>
                        <a href="/docs" className="transition-colors duration-[120ms] ease-vb hover:text-foreground">
                          Docs
                        </a>
                      </li>
                      {current ? (
                        <>
                          <li aria-hidden="true">/</li>
                          <li aria-current="page" className="text-muted-foreground">
                            {current.label}
                          </li>
                        </>
                      ) : null}
                    </ol>
                  </nav>
                  <div id="doc-content">{children}</div>

                  <nav aria-label="Documentation pagination" className="mt-14 border-t border-border pt-6">
                    <p className="text-xs font-medium uppercase tracking-[0.04em] text-muted-foreground">
                      Next steps
                    </p>
                    <div className="mt-3 grid gap-3 sm:grid-cols-2">
                      {previous ? (
                        <Link
                          to={previous.to}
                          className="group flex items-center gap-3 rounded-lg border border-border bg-surface px-5 py-3 transition-colors duration-[120ms] ease-vb hover:border-border-strong hover:bg-surface-raised"
                        >
                          <ArrowLeft
                            aria-hidden="true"
                            className="size-4 shrink-0 text-muted-foreground transition-transform duration-[240ms] ease-vb group-hover:-translate-x-0.5"
                          />
                          <span className="min-w-0">
                            <span className="block text-[11px] font-medium uppercase tracking-[0.04em] text-faint">
                              Previous
                            </span>
                            <span className="block truncate text-sm text-foreground">{previous.label}</span>
                          </span>
                        </Link>
                      ) : (
                        <span className="hidden sm:block" />
                      )}
                      {next ? (
                        <Link
                          to={next.to}
                          className="group flex items-center justify-end gap-3 rounded-lg border border-border bg-surface px-5 py-3 text-right transition-colors duration-[120ms] ease-vb hover:border-border-strong hover:bg-surface-raised sm:ml-auto"
                        >
                          <span className="min-w-0">
                            <span className="block text-[11px] font-medium uppercase tracking-[0.04em] text-faint">
                              Next
                            </span>
                            <span className="block truncate text-sm text-foreground">{next.label}</span>
                          </span>
                          <ArrowRight
                            aria-hidden="true"
                            className="size-4 shrink-0 text-muted-foreground transition-transform duration-[240ms] ease-vb group-hover:translate-x-0.5"
                          />
                        </Link>
                      ) : null}
                    </div>
                    <p className="mt-6 text-sm text-muted-foreground">
                      Something wrong on this page?{' '}
                      <a
                        href="https://github.com/garsetayusuf/veilbridge/issues"
                        className="text-primary underline decoration-primary/40 underline-offset-4 transition-colors duration-[120ms] ease-vb hover:text-primary-hover hover:decoration-primary"
                      >
                        Open an issue
                      </a>
                    </p>
                  </nav>
                </div>
                <DocsToc key={pathname} containerId="doc-content" />
              </div>
            </PageTransition>
          </SidebarInset>
        </SidebarProvider>
        </div>
        <SiteFooter />
      </div>
    </>
  )
}
