import { Info, Lightbulb, ShieldAlert, ShieldCheck, TriangleAlert } from 'lucide-react'
import { Highlight, type PrismTheme } from 'prism-react-renderer'
import type { ReactNode } from 'react'

import {
  CodeBlock,
  CodeBlockActions,
  CodeBlockContent,
  CodeBlockCopyButton,
  CodeBlockHeader,
  CodeBlockTitle,
} from '@/components/ui/code-block'
import { slugify } from '@/lib/docs'
import { cn } from '@/lib/utils'

export function DocTitle({ eyebrow, title, intro }: { eyebrow?: string; title: string; intro?: ReactNode }) {
  return (
    <header>
      {eyebrow ? (
        <p className="text-xs font-medium uppercase tracking-[0.04em] text-muted-foreground">{eyebrow}</p>
      ) : null}
      <h1
        className={cn(
          'text-4xl font-semibold leading-[44px] tracking-[-0.02em] text-balance',
          eyebrow ? 'mt-2' : undefined,
        )}
      >
        {title}
      </h1>
      {intro ? (
        <div className="mt-4 max-w-[65ch] text-base leading-[27px] text-foreground text-pretty">{intro}</div>
      ) : null}
    </header>
  )
}

export function DocH2({ id, children }: { id?: string; children: ReactNode }) {
  const headingId = id ?? (typeof children === 'string' ? slugify(children) : undefined)
  return (
    <div className="group mt-12 mb-4 border-t border-border pt-6">
      <div className="flex items-baseline gap-2">
        <h2
          id={headingId}
          className="scroll-mt-24 text-[28px] font-semibold leading-9 tracking-[-0.01em] text-foreground"
        >
          {children}
        </h2>
        {headingId ? (
          <a
            href={`#${headingId}`}
            aria-label={typeof children === 'string' ? `Link to the ${children} section` : 'Link to this section'}
            className="text-faint opacity-0 transition-opacity duration-[120ms] ease-vb group-hover:opacity-100 hover:text-foreground focus-visible:opacity-100"
          >
            #
          </a>
        ) : null}
      </div>
    </div>
  )
}

export function DocH3({ id, children }: { id?: string; children: ReactNode }) {
  const headingId = id ?? (typeof children === 'string' ? slugify(children) : undefined)
  return (
    <h3 id={headingId} className="mt-10 mb-3 scroll-mt-24 text-lg font-semibold leading-7 text-foreground">
      {children}
    </h3>
  )
}

export function DocP({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <p className={cn('mt-4 max-w-[65ch] text-base leading-[27px] text-foreground text-pretty', className)}>
      {children}
    </p>
  )
}

export function DocUl({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <ul
      className={cn(
        'mt-4 max-w-[65ch] list-disc space-y-3 pl-5 text-base leading-[27px] text-foreground marker:text-muted-foreground',
        className,
      )}
    >
      {children}
    </ul>
  )
}

export function InlineCode({ children }: { children: ReactNode }) {
  return (
    <code className="rounded-[6px] border border-border bg-surface-raised px-1.5 py-0.5 font-mono text-[13px] text-foreground">
      {children}
    </code>
  )
}

export function DocLink({ href, children }: { href: string; children: ReactNode }) {
  return (
    <a
      href={href}
      className="font-medium text-primary underline decoration-primary/40 underline-offset-4 transition-colors duration-[120ms] ease-vb hover:text-primary-hover hover:decoration-primary"
    >
      {children}
    </a>
  )
}

const codeTheme: PrismTheme = {
  plain: { color: 'var(--vb-text)', backgroundColor: 'transparent' },
  styles: [
    { types: ['comment', 'prolog'], style: { color: 'var(--vb-faint)' } },
    { types: ['keyword', 'selector', 'important'], style: { color: 'var(--vb-accent)' } },
    { types: ['string', 'attr-value', 'url'], style: { color: 'var(--vb-chip-text)' } },
    { types: ['function', 'class-name', 'command'], style: { color: 'var(--vb-text)' } },
    { types: ['punctuation', 'operator'], style: { color: 'var(--vb-muted)' } },
    { types: ['number', 'boolean', 'constant'], style: { color: 'var(--vb-muted)' } },
  ],
}

export function CommandBlock({ command, label = 'bash' }: { command: string; label?: string }) {
  return (
    <CodeBlock className="mt-4 border-border bg-surface-raised">
      <CodeBlockHeader className="border-b border-border pb-2">
        <CodeBlockTitle className="font-mono text-xs text-faint">{label}</CodeBlockTitle>
        <CodeBlockActions className="opacity-100">
          <CodeBlockCopyButton value={command} className="[&_svg]:size-4" />
        </CodeBlockActions>
      </CodeBlockHeader>
      <CodeBlockContent className="text-[13px] leading-[22px]">
        <Highlight theme={codeTheme} code={command} language="bash">
          {({ tokens, getTokenProps }) => (
            <>
              {tokens.map((line, lineIndex) => (
                <span key={lineIndex} className="block">
                  {lineIndex === 0 ? <span className="text-faint">$ </span> : null}
                  {line.map((token, tokenIndex) => (
                    <span key={tokenIndex} {...getTokenProps({ token })} />
                  ))}
                </span>
              ))}
            </>
          )}
        </Highlight>
      </CodeBlockContent>
    </CodeBlock>
  )
}

const CALLOUTS = {
  info: { icon: Info, container: 'border-l-primary bg-surface', title: 'text-foreground', iconClass: 'text-primary' },
  tip: {
    icon: Lightbulb,
    container: 'border-l-primary bg-surface',
    title: 'text-foreground',
    iconClass: 'text-primary',
  },
  warning: {
    icon: TriangleAlert,
    container: 'border-l-[var(--vb-withheld)] bg-[var(--vb-withheld-bg)]',
    title: 'text-[var(--vb-withheld)]',
    iconClass: 'text-[var(--vb-withheld)]',
  },
  danger: {
    icon: ShieldAlert,
    container: 'border-l-[var(--vb-blocked)] bg-[var(--vb-blocked-bg)]',
    title: 'text-[var(--vb-blocked)]',
    iconClass: 'text-[var(--vb-blocked)]',
  },
  success: {
    icon: ShieldCheck,
    container: 'border-l-[var(--vb-protected)] bg-[var(--vb-protected-bg)]',
    title: 'text-[var(--vb-protected)]',
    iconClass: 'text-[var(--vb-protected)]',
  },
} as const

export function Callout({
  title,
  tone = 'info',
  children,
}: {
  title: string
  tone?: keyof typeof CALLOUTS
  children?: ReactNode
}) {
  const { icon: Icon, container, title: titleClass, iconClass } = CALLOUTS[tone]
  return (
    <div
      role="note"
      className={cn('mt-6 max-w-[65ch] rounded-md border border-border border-l-[3px] px-4 py-3', container)}
    >
      <p className={cn('flex items-center gap-2 text-sm font-semibold', titleClass)}>
        <Icon aria-hidden="true" className={cn('size-4 shrink-0', iconClass)} />
        {title}
      </p>
      {children ? <div className="mt-1.5 pl-6 text-sm leading-[22px] text-foreground">{children}</div> : null}
    </div>
  )
}
