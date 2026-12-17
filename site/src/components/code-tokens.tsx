import type { ReactNode } from 'react'

// One palette for inline code tokens: prompt muted, command foreground,
// flags iris, strings green, URLs/aliases iris-tinted secondary, comments faint.
const TOKEN_STYLES = {
  prompt: 'text-faint',
  command: 'text-foreground',
  flag: 'text-primary',
  string: 'text-[var(--vb-protected)]',
  url: 'text-[var(--vb-chip-text)]',
  alias: 'text-[var(--vb-chip-text)]',
  comment: 'text-faint',
} as const

export function Tok({ kind, children }: { kind: keyof typeof TOKEN_STYLES; children: ReactNode }) {
  return <span className={TOKEN_STYLES[kind]}>{children}</span>
}
