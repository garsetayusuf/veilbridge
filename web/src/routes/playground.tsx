import { useEffect, useRef, useState } from 'react'

import { useMutation } from '@tanstack/react-query'
import { Check, Copy } from 'lucide-react'

import { FailureAlert } from '@/components/query-states'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { Label } from '@/components/ui/label'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { Textarea } from '@/components/ui/textarea'
import { sanitizeText, scanText, type Detection, type SanitizeResponse } from '@/lib/api'
import { cn } from '@/lib/utils'

// Fake values on purpose, but well-formed: they exercise the detectors.
const example = [
  '# Example - every value here is fake.',
  'OPENAI_API_KEY=sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP',
  'IBAN: DE89 3704 0044 0532 0130 00',
  'EMAIL: jane.doe@example.com',
].join('\n')

type Mode = 'scan' | 'sanitize'

const headClass = 'px-4 text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase'

function PlaygroundPage() {
  const [text, setText] = useState(example)
  const [mode, setMode] = useState<Mode>('scan')

  const scan = useMutation({ mutationFn: (text: string) => scanText(text) })
  const sanitize = useMutation({ mutationFn: (text: string) => sanitizeText(text) })
  const active = mode === 'scan' ? scan : sanitize

  const run = () => {
    if (!text.trim() || active.isPending) return
    if (mode === 'scan') scan.mutate(text)
    else sanitize.mutate(text)
  }

  const lines = text ? text.split('\n').length : 0

  return (
    <div className="space-y-6">
      <Card>
        <div className="space-y-3 p-5 md:p-6">
          <div className="flex items-center justify-between gap-4">
            <Label htmlFor="playground-text">Text</Label>
            <p className="font-mono text-xs text-faint">
              {lines} lines · {text.length} chars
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
            placeholder="Paste a prompt, a file or a tool result..."
            spellCheck={false}
          />
          <p className="text-xs text-faint">The prefilled values are fake test data - replace them with your own text.</p>
          <div className="flex flex-wrap items-center gap-3">
            <ModeToggle
              mode={mode}
              onChange={(next) => {
                setMode(next)
                scan.reset()
                sanitize.reset()
              }}
            />
            <Button onClick={run} disabled={!text.trim()} loading={active.isPending}>
              {active.isPending ? 'Running...' : 'Run'}
            </Button>
            <p className="text-xs text-faint">Ctrl/Cmd+Enter</p>
          </div>
        </div>
      </Card>

      {mode === 'scan' ? (
        scan.isError ? (
          <FailureAlert error={scan.error} />
        ) : scan.data ? (
          <ScanResults detections={scan.data.detections} />
        ) : (
          <IdleState />
        )
      ) : sanitize.isError ? (
        <FailureAlert error={sanitize.error} />
      ) : sanitize.data ? (
        <SanitizeResults result={sanitize.data} />
      ) : (
        <IdleState />
      )}
    </div>
  )
}

function ModeToggle({ mode, onChange }: { mode: Mode; onChange: (mode: Mode) => void }) {
  return (
    <div role="group" aria-label="Mode" className="inline-flex rounded-md border border-border bg-surface p-0.5">
      {(['scan', 'sanitize'] as const).map((option) => (
        <button
          key={option}
          type="button"
          aria-pressed={mode === option}
          onClick={() => onChange(option)}
          className={cn(
            'h-7 rounded-sm px-3 text-[13px] font-medium transition-colors duration-150',
            mode === option ? 'bg-surface-hover text-foreground' : 'text-muted-foreground hover:text-foreground',
          )}
        >
          {option === 'scan' ? 'Scan' : 'Sanitize'}
        </button>
      ))}
    </div>
  )
}

function IdleState() {
  return (
    <Card>
      <p className="px-6 py-10 text-center text-[13px] text-muted-foreground">
        Nothing checked yet. Run to scan or sanitize the text above.
      </p>
    </Card>
  )
}

function ScanResults({ detections }: { detections: Detection[] }) {
  if (detections.length === 0) {
    return (
      <Card>
        <div className="px-6 py-10 text-center">
          <p className="text-sm font-semibold text-success">No detections</p>
          <p className="mt-1 text-[13px] text-muted-foreground">
            Nothing secret-shaped or personal was found. Values are never shown - found or not.
          </p>
        </div>
      </Card>
    )
  }

  return (
    <Card className="overflow-hidden">
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border px-4 py-3">
        <p className="text-[13px] font-medium">
          {detections.length} {detections.length === 1 ? 'detection' : 'detections'}
        </p>
        <p className="text-xs text-faint">descriptions only - never a value</p>
      </div>
      <Table className="min-w-[640px]">
        <TableHeader>
          <TableRow className="hover:bg-transparent">
            <TableHead className={headClass}>Kind</TableHead>
            <TableHead className={headClass}>Detail</TableHead>
            <TableHead className={headClass}>Region</TableHead>
            <TableHead className={`${headClass} text-right`}>Confidence</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {detections.map((detection, index) => (
            <TableRow key={`${index}-${detection.start}-${detection.kind}`} className="hover:bg-surface-raised">
              <TableCell className="px-4 font-mono text-[13px]">{detection.kind}</TableCell>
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

function SanitizeResults({ result }: { result: SanitizeResponse }) {
  const count = result.replacements.length

  return (
    <div className="space-y-3">
      <p className="text-[13px] font-medium">
        {count} {count === 1 ? 'replacement' : 'replacements'}
      </p>
      <div className="relative rounded-lg border border-border bg-background">
        <div className="absolute top-2 right-2">
          <CopyButton text={result.text} />
        </div>
        <pre className="overflow-x-auto p-4 pr-28 font-mono text-[13px] leading-[22px] break-words whitespace-pre-wrap">
          {result.text}
        </pre>
      </div>
      <p className="text-xs text-muted-foreground">
        Checked locally by the daemon - nothing leaves this machine.
      </p>
    </div>
  )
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
    <Button
      variant="ghost"
      size="sm"
      onClick={() => void copy()}
      aria-label={copied ? 'Copied' : 'Copy sanitized text'}
    >
      {copied ? <Check aria-hidden="true" /> : <Copy aria-hidden="true" />}
      {copied ? 'Copied' : 'Copy'}
    </Button>
  )
}

export { PlaygroundPage }
