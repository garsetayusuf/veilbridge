import { Check, Minus, X } from 'lucide-react'

import { AgentMark } from '@/components/agent-mark'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { cn } from '@/lib/utils'

type Value = 'yes' | 'no' | 'partial'

const COLUMNS = [
  { key: 'hooks', label: 'Hooks' },
  { key: 'rewrite', label: 'Rewrites results' },
  { key: 'failClosed', label: 'Fail-closed' },
  { key: 'managed', label: 'Managed install' },
  { key: 'mcp', label: 'MCP' },
  { key: 'skill', label: 'Skill' },
] as const

type ColumnKey = (typeof COLUMNS)[number]['key']

const MATRIX: { name: string; values: Record<ColumnKey, Value> }[] = [
  {
    name: 'Claude Code',
    values: { hooks: 'yes', rewrite: 'yes', failClosed: 'yes', managed: 'yes', mcp: 'yes', skill: 'yes' },
  },
  {
    name: 'Codex',
    values: { hooks: 'yes', rewrite: 'yes', failClosed: 'yes', managed: 'yes', mcp: 'yes', skill: 'yes' },
  },
  {
    name: 'Gemini CLI',
    values: { hooks: 'yes', rewrite: 'yes', failClosed: 'yes', managed: 'yes', mcp: 'yes', skill: 'yes' },
  },
  {
    name: 'Copilot CLI',
    values: { hooks: 'yes', rewrite: 'yes', failClosed: 'yes', managed: 'yes', mcp: 'yes', skill: 'yes' },
  },
  {
    name: 'Cursor',
    values: { hooks: 'yes', rewrite: 'partial', failClosed: 'yes', managed: 'yes', mcp: 'yes', skill: 'yes' },
  },
  {
    name: 'OpenCode',
    values: { hooks: 'yes', rewrite: 'yes', failClosed: 'yes', managed: 'yes', mcp: 'yes', skill: 'yes' },
  },
  {
    name: 'oh-my-pi',
    values: { hooks: 'yes', rewrite: 'yes', failClosed: 'yes', managed: 'yes', mcp: 'yes', skill: 'yes' },
  },
]

const NOTES: Record<string, string> = {
  'Cursor-rewrite':
    'MCP results are rewritten; shell commands are rerouted through the broker so their output is sanitized; a built-in read result cannot be rewritten, so reads are blocked beforehand.',
  'Gemini CLI-mcp': 'registration only: the MCP-result scenario never ran in headless mode.',
  'Claude Code-skill': 'native skill (~/.claude/skills/veilbridge/SKILL.md).',
  'Cursor-skill': 'always-applied rule (rules/veilbridge.mdc).',
  'Codex-skill': 'AGENTS.md instructions block.',
  'OpenCode-skill': 'AGENTS.md instructions block.',
  'oh-my-pi-skill': 'AGENTS.md instructions block.',
  'Gemini CLI-skill': 'GEMINI.md instructions.',
  'Copilot CLI-skill': 'copilot-instructions.md instructions.',
}

function Cell({ value, note }: { value: Value; note?: string }) {
  const Icon = value === 'yes' ? Check : value === 'no' ? X : Minus
  const label = value === 'yes' ? 'Yes' : value === 'no' ? 'No' : 'Partial'
  return (
    <span
      role="img"
      aria-label={note ? `${label}: ${note}` : label}
      title={note ?? label}
      tabIndex={note ? 0 : undefined}
      className={cn(
        'inline-flex',
        value === 'yes' && 'text-[var(--vb-protected)]',
        value === 'no' && 'text-[var(--vb-blocked)]',
        value === 'partial' && 'text-[var(--vb-withheld)]',
      )}
    >
      <Icon aria-hidden="true" className="size-4" />
    </span>
  )
}

export function AgentMatrix() {
  return (
    <div
      role="region"
      aria-label="Agent support matrix"
      tabIndex={0}
      className="overflow-x-auto rounded-lg border border-border"
    >
      <Table containerLabel="Agent support matrix" className="min-w-[720px]">
        <TableHeader>
          <TableRow className="hover:bg-transparent">
            <TableHead className="sticky left-0 z-10 bg-background text-xs font-medium uppercase tracking-[0.04em] text-muted-foreground">
              Agent
            </TableHead>
            {COLUMNS.map((column) => (
              <TableHead
                key={column.key}
                className="text-xs font-medium uppercase tracking-[0.04em] text-muted-foreground"
              >
                {column.label}
              </TableHead>
            ))}
          </TableRow>
        </TableHeader>
        <TableBody>
          {MATRIX.map((agent) => (
            <TableRow key={agent.name} className="group/row hover:bg-surface-raised">
              <TableCell className="sticky left-0 z-10 bg-background transition-colors group-hover/row:bg-surface-raised">
                <span className="flex items-center gap-2 font-mono text-[13px] text-foreground">
                  <AgentMark name={agent.name} className="size-3.5 text-muted-foreground" />
                  {agent.name}
                </span>
              </TableCell>
              {COLUMNS.map((column) => (
                <TableCell key={column.key}>
                  <Cell
                    value={agent.values[column.key]}
                    note={NOTES[`${agent.name}-${column.key}`] ?? NOTES[column.key]}
                  />
                </TableCell>
              ))}
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </div>
  )
}
