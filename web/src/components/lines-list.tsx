import { useState, type ReactNode } from 'react'
import { Maximize2, Search } from 'lucide-react'
import { useTranslation } from 'react-i18next'

import { usePagination } from '@/lib/pagination'
import { useDebouncedValue } from '@/lib/use-debounced'

import { JsonDialog } from './json-dialog'
import { PaginationBar } from './pagination-bar'
import { StatusBadge, type Tone } from './status-badge'
import { Button } from './ui/button'
import { EmptyState } from './ui/empty-state'
import { SearchInput } from './ui/search-input'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from './ui/select'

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
  emptyAction?: ReactNode
  icon: ReactNode
}) {
  const { t } = useTranslation()
  const [text, setText] = useState('')
  const search = useDebouncedValue(text, 150)
  const [agent, setAgent] = useState('all')
  const [event, setEvent] = useState('all')
  const [pageSize, setPageSize] = useState(20)
  const [inspect, setInspect] = useState<{ value: unknown; agent: string | null; event: string | null } | null>(null)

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
          <SearchInput
            value={text}
            onChange={setText}
            label={searchPlaceholder}
            placeholder={searchPlaceholder}
          />
          {agents.length > 0 ? (
            <Select value={agent} onValueChange={setAgent}>
              <SelectTrigger aria-label={t('common.filterByAgent')} className="w-40">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="all">{t('common.allAgents')}</SelectItem>
                {agents.map((value) => (
                  <SelectItem key={value} value={value}>
                    {value}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          ) : null}
          {events.length > 0 ? (
            <Select value={event} onValueChange={setEvent}>
              <SelectTrigger aria-label={t('common.filterByEvent')} className="w-40">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="all">{t('common.allEvents')}</SelectItem>
                {events.map((value) => (
                  <SelectItem key={value} value={value}>
                    {value}
                  </SelectItem>
                ))}
              </SelectContent>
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
          <ul key={pagination.page} aria-label={listLabel} className="divide-y divide-border">
            {rows.map((entry, index) => (
              <LineRow
                key={`${pagination.start + index}-${entry.line}`}
                entry={entry}
                onInspect={(value, agent, event) => setInspect({ value, agent, event })}
              />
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
          <Button variant="outline" size="sm" onClick={clear}>
            {t('common.clearFilters')}
          </Button>
        </div>
      ) : null}

      <JsonDialog
        open={inspect !== null}
        onClose={() => setInspect(null)}
        title={t('common.jsonPayload')}
        meta={
          inspect ? (
            <>
              {inspect.agent ? (
                <span className="rounded-sm border border-border bg-surface-raised px-1.5 py-0.5 font-mono text-xs">
                  {inspect.agent}
                </span>
              ) : null}
              {inspect.event ? (
                <StatusBadge tone={eventTones[inspect.event] ?? 'neutral'}>{inspect.event}</StatusBadge>
              ) : null}
            </>
          ) : null
        }
        data={inspect?.value ?? null}
      />
    </>
  )
}

/** Structured, never a raw wall: time, agent, event and reason - hover only when the row opens JSON. */
function LineRow({
  entry,
  onInspect,
}: {
  entry: ParsedLine
  onInspect: (value: unknown, agent: string | null, event: string | null) => void
}) {
  const { t } = useTranslation()
  const payload = jsonPayload(entry)

  const body = entry.unix ? (
    <>
      <span className="shrink-0 font-mono text-xs text-faint">{formatUnix(entry.unix)}</span>
      {entry.agent ? (
        <span className="shrink-0 rounded-sm border border-border bg-surface-raised px-1.5 py-0.5 font-mono text-xs">
          {entry.agent}
        </span>
      ) : null}
      {entry.event ? <StatusBadge tone={eventTones[entry.event] ?? 'neutral'}>{entry.event}</StatusBadge> : null}
      {entry.reason ? <span className="min-w-0 break-words text-muted-foreground">{entry.reason}</span> : null}
    </>
  ) : (
    <span className="font-mono text-[13px] leading-5 break-words whitespace-pre-wrap text-muted-foreground">
      {entry.line}
    </span>
  )

  if (!payload) {
    return (
      <li className={`flex flex-wrap items-baseline gap-x-3 gap-y-1 px-4 py-2 ${entry.unix ? 'text-[13px]' : ''}`}>
        {body}
      </li>
    )
  }

  return (
    <li>
      <button
        type="button"
        aria-label={t('common.viewJson')}
        title={t('common.viewJson')}
        onClick={() => onInspect(payload, entry.agent, entry.event)}
        className="relative flex w-full flex-wrap items-baseline gap-x-3 gap-y-1 px-4 py-2 pr-10 text-left text-[13px] transition-colors duration-[120ms] hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none focus-visible:ring-inset"
      >
        {body}
        <Maximize2 className="absolute top-2 right-4 size-3.5 text-faint" aria-hidden="true" />
      </button>
    </li>
  )
}

/** The row's reason, or the whole line when it was not structured, parsed as a JSON object/array. */
function jsonPayload(entry: ParsedLine): unknown | null {
  const text = entry.unix ? entry.reason : entry.line
  const trimmed = text.trim()
  if (!trimmed.startsWith('{') && !trimmed.startsWith('[')) return null
  try {
    const value: unknown = JSON.parse(trimmed)
    return typeof value === 'object' && value !== null ? value : null
  } catch {
    return null
  }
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
