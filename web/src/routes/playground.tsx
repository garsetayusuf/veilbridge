import { useEffect, useRef, useState, type ReactNode } from 'react'

import { useMutation } from '@tanstack/react-query'
import { Check, Copy, Download, Trash2 } from 'lucide-react'
import { toast } from 'sonner'

import { PageHeader } from '@/components/page-header'
import { StatusBadge } from '@/components/status-badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { Textarea } from '@/components/ui/textarea'
import { displayText, sanitizeText, scanText, type Detection, type Replacement, type SanitizeResponse } from '@/lib/api'
import i18n from '@/lib/i18n'
import { toastError } from '@/lib/toast'
import { useLocalStorageState } from '@/lib/use-local-storage'
import { cn } from '@/lib/utils'

// Fake values on purpose, but well-formed: they exercise the detectors.
const example = [
  '# Example - every value here is fake.',
  'OPENAI_API_KEY=sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP',
  'IBAN: DE89 3704 0044 0532 0130 00',
  'EMAIL: jane.doe@example.com',
].join('\n')

const examples = {
  openai: { labelKey: 'playground.examples.openai', text: 'OPENAI_API_KEY=sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP' },
  iban: { labelKey: 'playground.examples.iban', text: 'IBAN: DE89 3704 0044 0532 0130 00' },
  email: { labelKey: 'playground.examples.email', text: 'EMAIL: jane.doe@example.com' },
  jwt: {
    labelKey: 'playground.examples.jwt',
    text: 'Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJleGFtcGxlIn0.ZmFrZS1zaWduYXR1cmU',
  },
  pem: {
    labelKey: 'playground.examples.pem',
    text: '-----BEGIN PRIVATE KEY-----\nZXhhbXBsZS1ub3QtYS1yZWFsLWtleQ==\n-----END PRIVATE KEY-----',
  },
  env: {
    labelKey: 'playground.examples.env',
    text: [
      '# fake values',
      'OPENAI_API_KEY=sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP',
      'IBAN=DE89 3704 0044 0532 0130 00',
      'EMAIL=jane.doe@example.com',
    ].join('\n'),
  },
} as const

type Mode = 'scan' | 'sanitize'
type ResultView = 'output' | 'diff'

interface HistoryEntry {
  id: string
  mode: Mode
  summary: string
  at: number
  /** Absent on entries saved before the text was stored. */
  text?: string
}

interface Snippet {
  id: string
  name: string
  text: string
  at: number
}

const historyKey = 'vb-playground-history-v1'
const snippetsKey = 'vb-playground-snippets-v1'

const headClass = 'px-4 text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase'

function PlaygroundPage() {
  const [text, setText] = useState(example)
  const [mode, setMode] = useState<Mode>('scan')
  const [exampleKey, setExampleKey] = useState<keyof typeof examples | ''>('')
  const [sessionName, setSessionName] = useState('dashboard')
  const [view, setView] = useState<ResultView>('output')
  const [history, setHistory] = useLocalStorageState<HistoryEntry[]>(historyKey, [])
  const [snippets, setSnippets] = useLocalStorageState<Snippet[]>(snippetsKey, [])

  const record = (entry: Omit<HistoryEntry, 'id' | 'at'>) => {
    setHistory((current) => [{ ...entry, id: newId(), at: Date.now() }, ...current].slice(0, 20))
  }

  const scan = useMutation({
    mutationFn: (text: string) => scanText(text),
    gcTime: 0,
    onSuccess: (data, input) => {
      record({
        mode: 'scan',
        summary: detectionSummary(data.detections.length),
        text: input,
      })
    },
    onError: (error, input) => toastError(error, () => scan.mutate(input)),
  })

  const sanitize = useMutation({
    mutationFn: (input: { text: string; session: string }) => sanitizeText(input.text, input.session),
    gcTime: 0,
    onSuccess: (data, input) => {
      record({
        mode: 'sanitize',
        summary: replacementSummary(data.replacements.length),
        text: input.text,
      })
    },
    onError: (error, input) => toastError(error, () => sanitize.mutate(input)),
  })

  const display = useMutation({
    mutationFn: (input: { text: string; session: string }) => displayText(input.text, input.session),
    gcTime: 0,
    onError: (error, input) => toastError(error, () => display.mutate(input)),
  })

  const active = mode === 'scan' ? scan : sanitize

  const run = () => {
    if (!text.trim() || active.isPending) return
    display.reset()
    if (mode === 'scan') scan.mutate(text)
    else sanitize.mutate({ text, session: sessionName.trim() || 'dashboard' })
  }

  const restore = (entry: HistoryEntry) => {
    setMode(entry.mode)
    if (entry.text !== undefined) setText(entry.text)
    setView('output')
    scan.reset()
    sanitize.reset()
    display.reset()
  }

  const lines = text ? text.split('\n').length : 0

  return (
    <div className="space-y-6">
      <PageHeader page="/playground" />

      <Card>
        <CardContent className="space-y-3">
          <div className="flex items-center justify-between gap-4">
            <label htmlFor="playground-text" className="text-[13px] leading-none font-medium">
              {i18n.t('playground.text')}
            </label>
            <p className="font-mono text-xs text-faint">
              {i18n.t('playground.textStats', { lines, chars: text.length })}
            </p>
          </div>
          <Textarea
            id="playground-text"
            className="min-h-48 font-mono text-[13px] leading-5"
            value={text}
            onChange={(event) => setText(event.target.value)}
            onKeyDown={(event) => {
              if ((event.metaKey || event.ctrlKey) && event.key === 'Enter') {
                event.preventDefault()
                run()
              }
            }}
            placeholder={i18n.t('playground.textPlaceholder')}
            spellCheck={false}
          />
          <p className="text-xs text-faint">{i18n.t('playground.fakeCaption')}</p>

          <div className="flex flex-wrap items-center gap-3">
            <Select
              value={exampleKey || undefined}
              onValueChange={(value) => {
                const key = value as keyof typeof examples
                setExampleKey(key)
                setText(examples[key].text)
                display.reset()
                toast.success(i18n.t('toast.exampleLoaded'))
              }}
            >
              <SelectTrigger aria-label={i18n.t('playground.loadExampleLabel')} className="h-9 w-auto min-w-44">
                <SelectValue placeholder={i18n.t('playground.loadExample')} />
              </SelectTrigger>
              <SelectContent>
                {(Object.keys(examples) as Array<keyof typeof examples>).map((key) => (
                  <SelectItem key={key} value={key}>
                    {i18n.t(examples[key].labelKey)}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>

            <Segmented
              label={i18n.t('playground.mode')}
              value={mode}
              onChange={(next) => {
                setMode(next)
                setView('output')
                scan.reset()
                sanitize.reset()
                display.reset()
              }}
              options={[
                { value: 'scan', label: i18n.t('playground.scan') },
                { value: 'sanitize', label: i18n.t('playground.sanitize') },
              ]}
            />

            <Button onClick={run} disabled={!text.trim()} loading={active.isPending}>
              {active.isPending ? i18n.t('playground.running') : i18n.t('playground.run')}
            </Button>
            <p className="text-xs text-faint">Ctrl/Cmd+Enter</p>

            {mode === 'sanitize' ? (
              <div className="flex items-center gap-2">
                <label htmlFor="sanitize-session" className="text-[13px] text-muted-foreground">
                  {i18n.t('playground.session')}
                </label>
                <Input
                  id="sanitize-session"
                  className="h-9 w-40"
                  value={sessionName}
                  placeholder="dashboard"
                  onChange={(event) => setSessionName(event.target.value)}
                />
              </div>
            ) : null}
          </div>
        </CardContent>
      </Card>

      {mode === 'scan' ? (
        scan.data ? (
          <ScanResults
            detections={scan.data.detections}
            onSave={() =>
              download(`veilbridge-scan-${stamp()}.txt`, JSON.stringify(scan.data?.detections ?? [], null, 2))
            }
          />
        ) : (
          <IdleState />
        )
      ) : sanitize.data ? (
        <SanitizeResults
          result={sanitize.data}
          original={sanitize.variables?.text ?? ''}
          view={view}
          onViewChange={setView}
          onSave={() => download(`veilbridge-sanitize-${stamp()}.txt`, sanitize.data?.text ?? '')}
          displayed={display.data?.text}
          onShowReversible={() =>
            display.mutate({
              text: sanitize.data?.text ?? '',
              session: sanitize.variables?.session ?? (sessionName.trim() || 'dashboard'),
            })
          }
          revealing={display.isPending}
        />
      ) : (
        <IdleState />
      )}

      <div className="grid gap-4 lg:grid-cols-2">
        <HistoryPanel
          entries={history}
          onRestore={restore}
          onDelete={(id) => setHistory((current) => current.filter((entry) => entry.id !== id))}
          onClear={() => setHistory([])}
        />
        <SnippetsPanel
          snippets={snippets}
          canSave={text.trim().length > 0}
          onSave={(name) => {
            setSnippets((current) => [{ id: newId(), name, text, at: Date.now() }, ...current])
            toast.success(i18n.t('toast.snippetSaved', { name }))
          }}
          onLoad={(snippet) => {
            setText(snippet.text)
            toast.success(i18n.t('toast.snippetLoaded'))
          }}
          onDelete={(id) => setSnippets((current) => current.filter((snippet) => snippet.id !== id))}
          onClear={() => setSnippets([])}
        />
      </div>
    </div>
  )
}

function Segmented<T extends string>({
  label,
  value,
  options,
  onChange,
}: {
  label: string
  value: T
  options: Array<{ value: T; label: string }>
  onChange: (value: T) => void
}) {
  return (
    <div role="group" aria-label={label} className="inline-flex rounded-md border border-border bg-surface p-0.5">
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          aria-pressed={value === option.value}
          onClick={() => onChange(option.value)}
          className={cn(
            'h-8 rounded-sm border border-transparent px-3 text-[13px] font-medium transition-colors duration-[120ms]',
            value === option.value
              ? 'border-border-strong bg-surface-hover text-foreground'
              : 'text-muted-foreground hover:text-foreground',
          )}
        >
          {option.label}
        </button>
      ))}
    </div>
  )
}

function IdleState() {
  return (
    <Card>
      <p className="px-6 py-10 text-center text-[13px] text-muted-foreground">{i18n.t('playground.idle')}</p>
    </Card>
  )
}

function ScanResults({ detections, onSave }: { detections: Detection[]; onSave: () => void }) {
  if (detections.length === 0) {
    return (
      <Card>
        <div className="flex flex-col items-center px-6 py-10 text-center">
          <p className="text-sm font-semibold text-success">{i18n.t('playground.noDetections')}</p>
          <p className="mt-1 text-[13px] text-muted-foreground">{i18n.t('playground.noDetectionsBody')}</p>
          <Button variant="outline" size="sm" className="mt-4" onClick={onSave}>
            <Download aria-hidden="true" />
            {i18n.t('playground.saveResult')}
          </Button>
        </div>
      </Card>
    )
  }

  return (
    <Card className="overflow-hidden">
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border px-4 py-3">
        <div className="flex items-center gap-3">
          <p className="text-[13px] font-medium">{detectionSummary(detections.length)}</p>
          <p className="text-xs text-faint">{i18n.t('playground.detectionsNote')}</p>
        </div>
        <Button variant="outline" size="sm" onClick={onSave}>
          <Download aria-hidden="true" />
          {i18n.t('playground.saveResult')}
        </Button>
      </div>
      <Table className="min-w-[640px]">
        <TableHeader>
          <TableRow className="hover:bg-transparent">
            <TableHead className={`${headClass} sticky left-0 z-20 bg-card`}>{i18n.t('playground.kind')}</TableHead>
            <TableHead className={headClass}>{i18n.t('playground.detail')}</TableHead>
            <TableHead className={headClass}>{i18n.t('playground.region')}</TableHead>
            <TableHead className={`${headClass} text-right`}>{i18n.t('playground.confidence')}</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {detections.map((detection, index) => (
            <TableRow key={`${index}-${detection.start}-${detection.kind}`} className="group hover:bg-surface-raised">
              <TableCell className="sticky left-0 z-10 bg-card px-4 font-mono text-[13px] group-hover:bg-surface-raised">{detection.kind}</TableCell>
              <TableCell className="max-w-72 px-4 font-mono text-[13px] whitespace-normal text-muted-foreground">
                {detection.detail}
              </TableCell>
              <TableCell className="px-4 font-mono text-[13px] text-muted-foreground">{detection.region}</TableCell>
              <TableCell className="px-4 text-right font-mono text-[13px] tabular-nums">
                {detection.confidence.toFixed(2)}
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </Card>
  )
}

function SanitizeResults({
  result,
  original,
  view,
  onViewChange,
  onSave,
  displayed,
  onShowReversible,
  revealing,
}: {
  result: SanitizeResponse
  original: string
  view: ResultView
  onViewChange: (view: ResultView) => void
  onSave: () => void
  displayed?: string
  onShowReversible: () => void
  revealing: boolean
}) {
  const count = result.replacements.length

  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-3">
          <p className="text-[13px] font-medium">{replacementSummary(count)}</p>
          <Segmented
            label={i18n.t('playground.resultView')}
            value={view}
            onChange={onViewChange}
            options={[
              { value: 'output', label: i18n.t('playground.output') },
              { value: 'diff', label: i18n.t('playground.diff') },
            ]}
          />
        </div>
        <div className="flex items-center gap-2">
          {count > 0 ? (
            <Button variant="outline" size="sm" onClick={onShowReversible} loading={revealing}>
              {i18n.t('playground.showReversible')}
            </Button>
          ) : null}
          <Button variant="outline" size="sm" onClick={onSave}>
            <Download aria-hidden="true" />
            {i18n.t('playground.saveResult')}
          </Button>
          <CopyButton text={displayed ?? result.text} />
        </div>
      </div>

      {view === 'diff' ? (
        <div className="grid gap-3 md:grid-cols-2">
          <CodePanel label={i18n.t('playground.originalMarked')}>
            {original ? markedText(original, result.replacements) : <span className="text-faint">{i18n.t('playground.noOriginal')}</span>}
          </CodePanel>
          <CodePanel label={i18n.t('playground.sanitized')}>{result.text}</CodePanel>
        </div>
      ) : (
        <CodePanel label={i18n.t('playground.sanitized')}>{result.text}</CodePanel>
      )}

      {displayed !== undefined ? (
        <div className="space-y-1">
          <CodePanel label={i18n.t('playground.displayLabel')}>{displayed}</CodePanel>
          <p className="text-xs text-muted-foreground">{i18n.t('playground.displayNote')}</p>
        </div>
      ) : null}

      <p className="text-xs text-muted-foreground">{i18n.t('playground.checkedLocally')}</p>
    </div>
  )
}

function CodePanel({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="rounded-lg border border-border bg-background">
      <p className="border-b border-border px-3 py-1.5 text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase">
        {label}
      </p>
      <pre className="overflow-x-auto p-3 font-mono text-[13px] leading-[22px] break-words whitespace-pre-wrap">
        {children}
      </pre>
    </div>
  )
}

/** The original text with each replaced span shown as its placeholder - the value itself is never rendered. */
function markedText(text: string, replacements: Replacement[]): ReactNode[] {
  const parts: ReactNode[] = []
  let cursor = 0

  replacements.forEach((replacement, index) => {
    if (replacement.start < cursor || replacement.end > text.length) return
    if (replacement.start > cursor) parts.push(text.slice(cursor, replacement.start))
    parts.push(
      <mark
        key={index}
        title={i18n.t('playground.replacedWith', { placeholder: replacement.placeholder })}
        aria-label={i18n.t('playground.secretPlaceholder', { placeholder: replacement.placeholder })}
        className="rounded-sm border border-chip-border bg-accent-subtle px-1 text-chip-text"
      >
        {replacement.placeholder}
      </mark>,
    )
    cursor = replacement.end
  })

  parts.push(text.slice(cursor))
  return parts
}

function CopyButton({ text }: { text: string }) {
  const [copied, setCopied] = useState(false)
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null)

  useEffect(
    () => () => {
      if (timer.current) clearTimeout(timer.current)
    },
    [],
  )

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(text)
      setCopied(true)
      if (timer.current) clearTimeout(timer.current)
      timer.current = setTimeout(() => setCopied(false), 1200)
    } catch {
      // The clipboard can be denied; the text stays selectable in the block.
    }
  }

  return (
    <Button variant="ghost" size="sm" onClick={() => void copy()} aria-label={copied ? i18n.t('common.copied') : i18n.t('playground.copySanitized')}>
      {copied ? <Check aria-hidden="true" /> : <Copy aria-hidden="true" />}
      {copied ? i18n.t('common.copied') : i18n.t('common.copy')}
    </Button>
  )
}

function HistoryPanel({
  entries,
  onRestore,
  onDelete,
  onClear,
}: {
  entries: HistoryEntry[]
  onRestore: (entry: HistoryEntry) => void
  onDelete: (id: string) => void
  onClear: () => void
}) {
  return (
    <Card className="h-full">
      <CardContent className="flex h-full flex-col gap-3">
        <div className="flex items-center justify-between gap-3">
          <h2 className="text-base font-semibold">{i18n.t('playground.history')}</h2>
          {entries.length > 0 ? (
            <Button variant="outline" size="sm" onClick={onClear}>
              {i18n.t('playground.clearHistory')}
            </Button>
          ) : null}
        </div>
        {entries.length === 0 ? (
          <p className="text-[13px] text-muted-foreground">{i18n.t('playground.historyEmpty')}</p>
        ) : (
          <ul className="divide-y divide-border">
            {entries.map((entry) => (
              <li key={entry.id} className="flex items-center gap-1 py-1">
                <button
                  type="button"
                  onClick={() => onRestore(entry)}
                  className="min-w-0 flex-1 rounded-sm px-2 py-1.5 text-left hover:bg-surface-hover"
                >
                  <span className="flex items-center gap-2">
                    <StatusBadge tone={entry.mode === 'scan' ? 'neutral' : 'warning'}>{entry.mode}</StatusBadge>
                    <span className="truncate text-[13px]">{entry.summary}</span>
                    <span className="ml-auto shrink-0 text-xs text-faint">{formatTime(entry.at)}</span>
                  </span>
                </button>
                <Button
                  variant="ghost"
                  size="icon"
                  aria-label={i18n.t('playground.deleteHistoryEntry', { time: formatTime(entry.at) })}
                  onClick={() => onDelete(entry.id)}
                >
                  <Trash2 />
                </Button>
              </li>
            ))}
          </ul>
        )}
      </CardContent>
    </Card>
  )
}

function SnippetsPanel({
  snippets,
  canSave,
  onSave,
  onLoad,
  onDelete,
  onClear,
}: {
  snippets: Snippet[]
  canSave: boolean
  onSave: (name: string) => void
  onLoad: (snippet: Snippet) => void
  onDelete: (id: string) => void
  onClear: () => void
}) {
  const [name, setName] = useState('')

  return (
    <Card className="h-full">
      <CardContent className="flex h-full flex-col gap-3">
        <div className="flex items-center justify-between gap-3">
          <h2 className="text-base font-semibold">{i18n.t('playground.savedSnippets')}</h2>
        <p className="text-xs text-muted-foreground">{i18n.t('playground.snippetWarning')}</p>
          {snippets.length > 0 ? (
            <Button variant="outline" size="sm" onClick={onClear}>
              {i18n.t('playground.clearLibrary')}
            </Button>
          ) : null}
        </div>
        <form
          className="flex items-center gap-2"
          onSubmit={(event) => {
            event.preventDefault()
            const trimmed = name.trim()
            if (!trimmed || !canSave) return
            onSave(trimmed)
            setName('')
          }}
        >
          <Input
            aria-label={i18n.t('playground.snippetName')}
            placeholder={i18n.t('playground.snippetName')}
            value={name}
            onChange={(event) => setName(event.target.value)}
          />
          <Button type="submit" variant="outline" size="sm" disabled={!name.trim() || !canSave}>
            {i18n.t('playground.saveSnippet')}
          </Button>
        </form>
        {snippets.length === 0 ? (
          <p className="text-[13px] text-muted-foreground">{i18n.t('playground.snippetsEmpty')}</p>
        ) : (
          <ul className="divide-y divide-border">
            {snippets.map((snippet) => (
              <li key={snippet.id} className="flex items-center gap-1 py-1">
                <div className="min-w-0 flex-1 px-2 py-1.5">
                  <p className="truncate text-[13px] font-medium">{snippet.name}</p>
                  <p className="truncate font-mono text-xs text-muted-foreground">
                    {snippet.text.length === 1
                      ? i18n.t('playground.charactersOne')
                      : i18n.t('playground.charactersMany', { count: snippet.text.length })}
                  </p>
                </div>
                <Button variant="outline" size="sm" onClick={() => onLoad(snippet)}>
                  {i18n.t('playground.load')}
                </Button>
                <Button
                  variant="ghost"
                  size="icon"
                  aria-label={i18n.t('playground.deleteSnippet', { name: snippet.name })}
                  onClick={() => onDelete(snippet.id)}
                >
                  <Trash2 />
                </Button>
              </li>
            ))}
          </ul>
        )}
      </CardContent>
    </Card>
  )
}

function detectionSummary(count: number): string {
  return count === 1 ? i18n.t('playground.detectionOne') : i18n.t('playground.detectionMany', { count })
}

function replacementSummary(count: number): string {
  return count === 1 ? i18n.t('playground.replacementOne') : i18n.t('playground.replacementMany', { count })
}

function newId(): string {
  return typeof crypto !== 'undefined' && crypto.randomUUID ? crypto.randomUUID() : String(Date.now() + Math.random())
}

function formatTime(at: number): string {
  return new Date(at).toLocaleString(undefined, {
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  })
}

function stamp(): string {
  return new Date().toISOString().replace(/[:.]/g, '-').slice(0, 19)
}

function download(filename: string, content: string): void {
  const url = URL.createObjectURL(new Blob([content], { type: 'text/plain' }))
  const anchor = document.createElement('a')
  anchor.href = url
  anchor.download = filename
  anchor.click()
  URL.revokeObjectURL(url)
}

export { PlaygroundPage }
