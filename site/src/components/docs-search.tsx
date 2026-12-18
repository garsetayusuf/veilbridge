import { useNavigate } from '@tanstack/react-router'
import { Hash, Search } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'

import {
  Command,
  CommandDialog,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
} from '@/components/ui/command'
import { DOCS_PAGES, slugify } from '@/lib/docs'

type DocsPage = (typeof DOCS_PAGES)[number]
type Match = { page: DocsPage; pageMatch: boolean; headings: string[] }

export function DocsSearch() {
  const navigate = useNavigate()
  const [open, setOpen] = useState(false)
  const [query, setQuery] = useState('')
  const [isMac, setIsMac] = useState<boolean | null>(null)
  const triggerRef = useRef<HTMLButtonElement>(null)
  const wasOpen = useRef(false)

  // Return focus to the trigger however the dialog closes (Escape, select, shortcut).
  useEffect(() => {
    if (wasOpen.current && !open) triggerRef.current?.focus()
    wasOpen.current = open
  }, [open])

  useEffect(() => {
    setIsMac(/mac/i.test(navigator.platform || navigator.userAgent))
  }, [])

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key.toLowerCase() === 'k' && (event.metaKey || event.ctrlKey)) {
        event.preventDefault()
        setOpen((value) => !value)
      }
    }
    document.addEventListener('keydown', onKeyDown)
    return () => document.removeEventListener('keydown', onKeyDown)
  }, [])

  function select(to: DocsPage['to'], heading?: string) {
    setOpen(false)
    navigate({ to, hash: heading ? slugify(heading) : undefined })
  }

  const normalized = query.trim().toLowerCase()
  const matches: Match[] = []
  for (const page of DOCS_PAGES) {
    const pageMatch =
      normalized.length === 0 ||
      page.title.toLowerCase().includes(normalized) ||
      page.snippet.toLowerCase().includes(normalized)
    const headings = page.headings.filter(
      (heading) => normalized.length > 0 && heading.toLowerCase().includes(normalized),
    )
    if (!pageMatch && headings.length === 0) continue
    matches.push({ page, pageMatch, headings })
  }

  const shown: Match[] = []
  let resultCount = 0
  for (const match of matches) {
    if (resultCount >= 8) break
    shown.push(match)
    resultCount += (match.pageMatch ? 1 : 0) + match.headings.length
  }

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        onClick={() => setOpen(true)}
        aria-label="Search docs"
        aria-keyshortcuts="Control+K Meta+K"
        className="flex h-11 w-11 shrink-0 items-center justify-center gap-2 rounded-md border border-input bg-background text-sm text-muted-foreground transition-colors duration-[120ms] ease-vb hover:border-border-strong hover:text-foreground lg:w-auto lg:justify-start lg:px-3"
      >
        <Search aria-hidden="true" className="size-4 text-faint" />
        <span className="hidden lg:inline">Search docs</span>
        {isMac === null ? null : (
          <kbd className="ml-2 hidden items-center rounded-sm border border-border bg-surface-raised px-1.5 font-mono text-[11px] leading-5 text-faint lg:inline-flex">
            {isMac ? '⌘K' : 'Ctrl K'}
          </kbd>
        )}
      </button>

      <CommandDialog
        open={open}
        onOpenChange={setOpen}
        title="Search docs"
        description="Search documentation pages and sections"
        className="max-sm:inset-0 max-sm:top-0 max-sm:left-0 max-sm:h-dvh max-sm:max-w-none max-sm:translate-x-0 max-sm:translate-y-0 max-sm:rounded-none"
      >
        <Command shouldFilter={false}>
          <CommandInput
            placeholder="Search documentation"
            aria-label="Search documentation"
            value={query}
            onValueChange={setQuery}
          />
          <CommandList>
            <CommandEmpty>
              No results for {query.trim() ? <span className="font-mono">{query.trim()}</span> : 'that'}.
            </CommandEmpty>
            {shown.map(({ page, pageMatch, headings }) => (
              <CommandGroup key={page.to} heading={page.to}>
                {pageMatch ? (
                  <CommandItem
                    value={`page ${page.title} ${page.snippet}`}
                    onSelect={() => select(page.to)}
                    className="font-medium text-foreground"
                  >
                    <Highlight text={page.title} query={query} />
                  </CommandItem>
                ) : null}
                {headings.length > 0 ? (
                  <div className="ml-1.5 border-l border-border pl-2">
                    {headings.map((heading) => (
                      <CommandItem
                        key={heading}
                        value={`heading ${page.title} ${heading}`}
                        onSelect={() => select(page.to, heading)}
                        className="text-muted-foreground"
                      >
                        <Hash aria-hidden="true" className="size-3.5 text-faint" />
                        <Highlight text={heading} query={query} />
                      </CommandItem>
                    ))}
                  </div>
                ) : null}
              </CommandGroup>
            ))}
            <span aria-live="polite" className="sr-only">
              {resultCount === 0 ? 'No results' : `${resultCount} results`}
            </span>
          </CommandList>
        </Command>
      </CommandDialog>
    </>
  )
}

function Highlight({ text, query }: { text: string; query: string }) {
  const needle = query.trim().toLowerCase()
  if (!needle) return <>{text}</>
  const index = text.toLowerCase().indexOf(needle)
  if (index === -1) return <>{text}</>
  return (
    <>
      {text.slice(0, index)}
      <mark className="bg-transparent font-semibold text-primary">
        {text.slice(index, index + needle.length)}
      </mark>
      {text.slice(index + needle.length)}
    </>
  )
}
