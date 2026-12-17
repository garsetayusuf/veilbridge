import { useState } from 'react'
import { Search } from 'lucide-react'
import { useTranslation } from 'react-i18next'

import { usePagination } from '@/lib/pagination'
import { useDebouncedValue } from '@/lib/use-debounced'

import { PaginationBar } from './pagination-bar'
import { StatusBadge, type Tone } from './status-badge'
import { Button } from './ui/button'
import { EmptyState } from './ui/empty-state'
import { Input } from './ui/input'
import { Select } from './ui/select'

interface ParsedLine {
  line: string
  unix: string | null
  agent: string | null
  event: string | null
  reason: string
}

const eventTones: Record<string, Tone> = {
  protected: 'success',
  blocked: 'danger',
  withheld: 'warning',
}

/**
 * A filterable, paginated monospace list of daemon-sanitized lines. Lines are
 * "<unix> <agent> <event> <reason>", so the agent and event filters come from the data.
 */
function LinesList({
  lines,
  listLabel,
  searchPlaceholder,
  emptyTitle,
  emptyBody,
  emptyAction,
  icon,
}: {
  lines: string[]
  listLabel: string
  searchPlaceholder: string
  emptyTitle: string
  emptyBody: string
  emptyAction?: React.ReactNode
  icon: React.ReactNode
}) {
  const { t } = useTranslation()
  const [text, setText] = useState('')
  const search = useDebouncedValue(text, 150)
  const [agent, setAgent] = useState('all')
  const [event, setEvent] = useState('all')
  const [pageSize, setPageSize] = useState(20)

  const parsed = lines.map(parseLine)
  const agents = unique(parsed.map((entry) => entry.agent))
  const events = unique(parsed.map((entry) => entry.event))

  const needle = search.trim().toLowerCase()
  const shown = parsed.filter((entry) => {
    if (needle && !entry.line.toLowerCase().includes(needle)) return false
    if (agent !== 'all' && entry.agent !== agent) return false
    if (event !== 'all' && entry.event !== event) return false
    return true
  })

  const pagination = usePagination(shown.length, pageSize, `${search}|${agent}|${event}`)
  const rows = shown.slice(pagination.start, pagination.end)
  const filtered = search !== '' || agent !== 'all' || event !== 'all'
  const clear = () => {
    setText('')
    setAgent('all')
    setEvent('all')
  }

  return (
    <>
      {lines.length > 0 ? (
        <div className="flex flex-wrap items-center gap-2 border-b border-border px-4 py-3">
          <div className="relative w-full max-w-sm">
            <Search
              aria-hidden="true"
              className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-faint"
            />
            <Input
              aria-label={searchPlaceholder}
              placeholder={searchPlaceholder}
              className="pl-9"
              value={text}
              onChange={(changeEvent) => setText(changeEvent.target.value)}
            />
          </div>
          {agents.length > 0 ? (
            <Select
              aria-label={t('common.filterByAgent')}
              className="h-9 w-auto min-w-32"
              value={agent}
              onChange={(changeEvent) => setAgent(changeEvent.target.value)}
            >
              <option value="all">{t('common.allAgents')}</option>
              {agents.map((value) => (
                <option key={value} value={value}>
                  {value}
                </option>
              ))}
            </Select>
          ) : null}
          {events.length > 0 ? (
            <Select
              aria-label={t('common.filterByEvent')}
              className="h-9 w-auto min-w-32"
              value={event}
              onChange={(changeEvent) => setEvent(changeEvent.target.value)}
            >
              <option value="all">{t('common.allEvents')}</option>
              {events.map((value) => (
                <option key={value} value={value}>
                  {value}
                </option>
              ))}
            </Select>
          ) : null}
          <p className="text-[13px] text-muted-foreground">
            {t('common.ofLines', { shown: shown.length, total: lines.length })}
          </p>
        </div>
      ) : null}

      {lines.length === 0 ? (
        <EmptyState icon={icon} title={emptyTitle} body={emptyBody} action={emptyAction} />
      ) : shown.length === 0 ? (
        <EmptyState
          icon={<Search className="size-5 text-muted-foreground" aria-hidden="true" />}
          title={t('common.noMatch')}
          body={t('common.noMatchBody')}
          action={
            <Button variant="outline" size="sm" onClick={clear}>
              {t('common.clearFilters')}
            </Button>
          }
        />
      ) : (
        <>
          <ul aria-label={listLabel} className="divide-y divide-border">
            {rows.map((entry, index) => (
              <LineRow key={`${pagination.start + index}-${entry.line}`} entry={entry} />
            ))}
          </ul>
          <PaginationBar
            total={shown.length}
            pagination={pagination}
            pageSize={pageSize}
            onPageSizeChange={setPageSize}
          />
        </>
      )}

      {filtered && shown.length > 0 ? (
        <div className="border-t border-border px-4 py-2">
          <Button variant="ghost" size="sm" onClick={clear}>
            {t('common.clearFilters')}
          </Button>
        </div>
      ) : null}
    </>
  )
}

/** Structured, never a raw wall: time, agent, event and reason - no hover on non-clickable rows. */
function LineRow({ entry }: { entry: ParsedLine }) {
  if (!entry.unix) {
    return (
      <li className="px-4 py-2 font-mono text-[13px] leading-5 break-words whitespace-pre-wrap text-muted-foreground">
        {entry.line}
      </li>
    )
  }

  return (
    <li className="flex flex-wrap items-baseline gap-x-3 gap-y-1 px-4 py-2 text-[13px]">
      <span className="shrink-0 font-mono text-xs text-faint">{formatUnix(entry.unix)}</span>
      {entry.agent ? (
        <span className="shrink-0 rounded-sm border border-border bg-surface-raised px-1.5 py-0.5 font-mono text-xs">
          {entry.agent}
        </span>
      ) : null}
      {entry.event ? <StatusBadge tone={eventTones[entry.event] ?? 'neutral'}>{entry.event}</StatusBadge> : null}
      {entry.reason ? <span className="min-w-0 break-words text-muted-foreground">{entry.reason}</span> : null}
    </li>
  )
}

function parseLine(line: string): ParsedLine {
  const [unix, agent, event, ...rest] = line.trim().split(/\s+/)
  if (!/^\d+$/.test(unix ?? '')) return { line, unix: null, agent: null, event: null, reason: '' }
  return { line, unix, agent: agent ?? null, event: event ?? null, reason: rest.join(' ') }
}

function formatUnix(unix: string): string {
  const seconds = Number(unix)
  if (!Number.isFinite(seconds)) return unix
  return new Date(seconds * 1000).toLocaleString()
}

function unique(values: Array<string | null>): string[] {
  return [...new Set(values.filter((value): value is string => Boolean(value)))].sort()
}

export { LinesList }
