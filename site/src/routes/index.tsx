import { Link, createFileRoute } from '@tanstack/react-router'
import { ArrowRight, ArrowUpRight, Ban, Check, EyeOff, Gauge, OctagonX, ShieldCheck } from 'lucide-react'
import { motion, useReducedMotion } from 'motion/react'
import { useTranslation } from 'react-i18next'
import { useEffect, useState } from 'react'

import { AgentMark } from '@/components/agent-mark'
import { AgentMatrix } from '@/components/agent-matrix'
import { Tok } from '@/components/code-tokens'
import { PageTransition } from '@/components/page-transition'
import { Reveal } from '@/components/reveal'
import { PlaceholderChip } from '@/components/placeholder-chip'
import { RequestPath } from '@/components/request-path'
import { SiteFooter } from '@/components/site-footer'
import { SiteHeader } from '@/components/site-header'
import { SkipLink } from '@/components/skip-link'
import { TerminalDemo } from '@/components/terminal-demo'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import {
  CodeBlock,
  CodeBlockActions,
  CodeBlockContent,
  CodeBlockCopyButton,
  CodeBlockHeader,
  CodeBlockTitle,
} from '@/components/ui/code-block'
import { CONTAINER } from '@/lib/layout'
import { EASE } from '@/lib/motion'
import { cn } from '@/lib/utils'

const REPO_URL = 'https://github.com/garsetayusuf/veilbridge'
const CLONE_COMMAND = `git clone ${REPO_URL}`
// Release placeholder: no installer exists yet. Swap the URL when the first release ships.
const INSTALL_URL = 'https://veilbridge.dev/install.sh'

const AGENTS = [
  { name: 'Claude Code', mechanism: 'settings.json hooks' },
  { name: 'Codex', mechanism: 'hooks.json' },
  { name: 'Gemini CLI', mechanism: 'settings.json hooks' },
  { name: 'Copilot CLI', mechanism: '~/.copilot/hooks/' },
  { name: 'Cursor', mechanism: 'hooks.json, failClosed' },
  { name: 'OpenCode', mechanism: 'plugin script' },
  { name: 'oh-my-pi', mechanism: 'extension script' },
] as const

const STEPS = [
  {
    title: 'Install the hooks',
    command: 'veilbridge hooks install claude-code',
    body: 'Hooks ask the daemon before anything is sent.',
  },
  {
    title: 'Teach the daemon your secrets',
    command: 'veilbridge secret import .env',
    body: 'Names and values stay on your machine.',
  },
  {
    title: 'Run the agent',
    command: 'veilbridge run claude',
    body: 'The environment is scrubbed and the model only sees placeholders.',
  },
] as const

const STATUSES = [
  { label: 'Protected', icon: ShieldCheck, meaning: 'checked and clean', variant: 'protected' },
  { label: 'Blocked', icon: Ban, meaning: 'refused before it left', variant: 'blocked' },
  { label: 'Withheld', icon: EyeOff, meaning: 'output replaced when it could not be checked', variant: 'withheld' },
] as const

const h2Class = 'text-[28px] font-semibold leading-9 tracking-[-0.01em] text-balance'
const leadClass = 'mt-2 max-w-[65ch] text-sm leading-[22px] text-muted-foreground text-pretty'
const featureTitle = 'text-xl font-semibold leading-7'
const featureBody = 'mt-1 text-sm leading-5 text-muted-foreground'
const chipClass = 'rounded-sm border border-border bg-surface-raised px-1.5 py-0.5 text-xs text-muted-foreground'
const captionClass = 'mt-2 text-xs leading-4 text-faint'
const hoverSpring = { type: 'spring', stiffness: 400, damping: 30 } as const

const CHIP_LABELS = ['S1', 'S2', 'S3'] as const

export const Route = createFileRoute('/')({
  component: LandingPage,
  head: () => ({
    meta: [
      { title: 'Veilbridge' },
      { name: 'description', content: 'A local privacy boundary for AI coding agents.' },
    ],
  }),
})

function LandingPage() {
  return (
    <>
      <SkipLink />
      <SiteHeader />
      <main id="content">
        <PageTransition>
          <Hero />
          <Reveal>
            <WhatItDoes />
          </Reveal>
          <Reveal>
            <HowItWorks />
          </Reveal>
          <Reveal>
            <Install />
          </Reveal>
          <Reveal>
            <AgentsSupported />
          </Reveal>
        </PageTransition>
      </main>
      <SiteFooter />
    </>
  )
}

function Band({
  id,
  labelledBy,
  className,
  children,
}: {
  id?: string
  labelledBy?: string
  className?: string
  children: React.ReactNode
}) {
  return (
    <section id={id} aria-labelledby={labelledBy} className={cn('scroll-mt-24', className)}>
      <div className={CONTAINER}>{children}</div>
    </section>
  )
}

function DynamicPlaceholderChip() {
  const reduceMotion = useReducedMotion() ?? false
  const [index, setIndex] = useState(0)
  const [hovered, setHovered] = useState(false)

  useEffect(() => {
    if (reduceMotion || hovered || index >= CHIP_LABELS.length * 2) return
    const timer = setInterval(() => setIndex((value) => value + 1), 3200)
    return () => clearInterval(timer)
  }, [reduceMotion, index, hovered])

  return (
    <span
      aria-hidden="true"
      onPointerEnter={() => setHovered(true)}
      onPointerLeave={() => setHovered(false)}
      className="inline-block min-w-[calc(4ch+1rem)] rounded-md border border-[var(--vb-chip-border)] bg-accent-subtle px-2 py-1 text-center align-[0.06em] font-mono text-[0.5em] leading-none text-[var(--vb-chip-text)] tabular-nums [perspective:200px]"
    >
      <motion.span
        key={CHIP_LABELS[index % CHIP_LABELS.length]}
        initial={reduceMotion ? false : { opacity: 0, y: 4, rotateX: -60 }}
        animate={{ opacity: 1, y: 0, rotateX: 0 }}
        transition={{ duration: 0.25, ease: EASE }}
        className="inline-block"
      >
        &lt;{CHIP_LABELS[index % CHIP_LABELS.length]}&gt;
      </motion.span>
    </span>
  )
}

function Hero() {
  const { t } = useTranslation()

  return (
    <section aria-labelledby="hero-title" className="pb-16 pt-16 md:pb-24 md:pt-24">
      <div className={cn(CONTAINER, 'grid items-center gap-10 lg:grid-cols-12 lg:gap-16')}>
        <div className="max-w-[640px] lg:col-span-6">
          <p className="vb-reveal flex items-center gap-2 text-xs font-medium uppercase tracking-[0.04em] text-muted-foreground">
            <span aria-hidden="true" className="size-1.5 rounded-full bg-success" />
            {t('hero.eyebrow')}
          </p>
          <h1
            id="hero-title"
            className="vb-reveal mt-4 text-[36px] font-semibold leading-[44px] tracking-[-0.02em] [animation-delay:60ms] md:text-display"
          >
            <span aria-hidden="true">
              {t('hero.headlineBefore')}{' '}
              <span className="whitespace-nowrap"><DynamicPlaceholderChip /><span aria-hidden="true" className="ml-[0.15em]">.</span></span>
              <br />
              {t('hero.headlineAfter')}
            </span>
            <span className="sr-only">
              {t('hero.headlineBefore')} S1. {t('hero.headlineAfter')}
            </span>
          </h1>
          <div className="vb-reveal [animation-delay:120ms]">
            <p className="mt-5 max-w-[65ch] text-base leading-[26px] text-muted-foreground text-pretty">
              {t('hero.subline')}
            </p>
            <div className="mt-6 flex flex-wrap items-center gap-3">
              <Button asChild className="h-11 w-full px-5 text-sm sm:w-auto">
                <a href="#install">{t('hero.installCta')}</a>
              </Button>
              <Button asChild variant="ghost" className="h-11 w-full px-5 text-sm sm:w-auto">
                <Link to="/docs">{t('hero.docsCta')}</Link>
              </Button>
            </div>
            <p className="mt-6 text-[13px] leading-5 text-faint">{t('hero.limits')}</p>
          </div>
        </div>
        <div className="relative overflow-x-clip lg:col-span-6">
          <div
            aria-hidden="true"
            className="pointer-events-none absolute -inset-4 bg-[radial-gradient(closest-side,rgba(0,229,255,0.06),transparent)] xl:-inset-8"
          />
          <div className="vb-reveal relative [animation-delay:120ms]">
            <TerminalDemo />
          </div>
        </div>
      </div>
    </section>
  )
}

function WhatItDoes() {
  return (
    <Band labelledBy="what-title" className="py-16 md:py-24">
      <h2 id="what-title" className={h2Class}>
        What it does
      </h2>
      <p className={leadClass}>What the hooks do on every path, and how each agent is measured.</p>
      <div className="mt-8 grid gap-3 sm:grid-cols-2 md:grid-cols-6">
        <Card className={cn('h-full sm:col-span-2 md:col-span-3 [--card-spacing:--spacing(4)]')}>
          <CardContent className="flex h-full flex-col gap-3">
            <FeatureIcon icon={ShieldCheck} />
            <div>
              <h3 className={featureTitle}>Stops secrets before they leave</h3>
              <p className={featureBody}>Prompts, files and tool calls are checked before anything goes out.</p>
            </div>
            <div className="mt-auto overflow-x-auto rounded-md border border-border bg-background px-3 py-2 font-mono text-[12px] leading-5">
              <p className="whitespace-nowrap">
                <Tok kind="prompt">$ </Tok>
                <Tok kind="command">veilbridge</Tok> <Tok kind="flag">sanitize</Tok> <Tok kind="url">.env</Tok>
              </p>
              <p className="whitespace-nowrap">
                <Tok kind="command">OPENAI_API_KEY</Tok>=<PlaceholderChip />
              </p>
            </div>
            <ul className="space-y-1">
              {['prompt', 'mentioned file', 'tool result'].map((item) => (
                <li key={item} className="flex items-center gap-1.5 text-xs text-muted-foreground">
                  <Check aria-hidden="true" className="size-3 text-[var(--vb-protected)]" />
                  {item}
                </li>
              ))}
            </ul>
          </CardContent>
        </Card>

        <Card className={cn('h-full sm:col-span-1 md:col-span-3 [--card-spacing:--spacing(4)]')}>
          <CardContent className="flex h-full flex-col gap-3">
            <FeatureIcon icon={OctagonX} />
            <div>
              <h3 className={featureTitle}>Fails closed</h3>
              <p className={featureBody}>Daemon down, hook unreadable, timeout: the answer is no.</p>
            </div>
            <div className="mt-auto flex flex-wrap items-center gap-2">
              <Badge variant="blocked" className="gap-1.5">
                <Ban aria-hidden="true" className="size-3.5" />
                Blocked
              </Badge>
              <PlaceholderChip />
            </div>
            <div className="space-y-1 font-mono text-[11px] leading-4 text-muted-foreground">
              {['daemon down', 'hook timeout', 'event unreadable'].map((cause) => (
                <p key={cause}>
                  <span className="text-foreground">{cause}</span>
                  <span className="text-faint"> → </span>
                  <span className="text-[var(--vb-blocked)]">block</span>
                </p>
              ))}
            </div>
          </CardContent>
        </Card>

        <Card className={cn('h-full sm:col-span-1 md:col-span-2 [--card-spacing:--spacing(4)]')}>
          <CardContent className="flex h-full flex-col justify-between gap-2">
            <ul className="space-y-2">
              {STATUSES.map(({ label, icon: Icon, meaning, variant }) => (
                <li key={label} className="flex items-start gap-2">
                  <Badge variant={variant} className="h-5 shrink-0 gap-1 px-1.5 text-[11px] font-medium">
                    <Icon aria-hidden="true" className="size-3" />
                    {label}
                  </Badge>
                  <span className="pt-0.5 text-[11px] leading-4 text-muted-foreground">{meaning}</span>
                </li>
              ))}
            </ul>
          </CardContent>
        </Card>

        <Card className={cn('h-full sm:col-span-1 md:col-span-2 [--card-spacing:--spacing(4)]')}>
          <CardContent className="flex h-full flex-col justify-between gap-2">
            <div className="flex flex-wrap gap-1.5">
              {AGENTS.map((agent) => (
                <span key={agent.name} className={chipClass}>
                  {agent.name}
                </span>
              ))}
            </div>
            <Link
              to="/docs/agents"
              className="mt-3 inline-flex items-center gap-1 text-xs font-medium text-primary underline-offset-4 hover:underline"
            >
              Agent notes
              <ArrowRight aria-hidden="true" className="size-3.5" />
            </Link>
          </CardContent>
        </Card>

        <Card className={cn('h-full sm:col-span-2 md:col-span-2 [--card-spacing:--spacing(4)]')}>
          <CardContent className="flex h-full flex-col justify-between gap-2">
            <div className="flex flex-wrap items-center gap-1.5">
              <PlaceholderChip label="S1" />
              <span title="Stand-in for a personal value" className="inline-block rounded-[6px] border border-border-strong bg-surface-raised px-1.5 py-0.5 font-mono text-[13px] leading-5 text-foreground underline decoration-dotted underline-offset-2">E1</span>
              <span className="rounded-[6px] border border-border-strong bg-surface-raised px-1.5 py-0.5 font-mono text-[13px] leading-5 text-foreground underline decoration-dotted underline-offset-2">
                user-xxxx@vb.invalid
              </span>
              <span className="rounded-[6px] border border-border bg-surface-raised px-1.5 py-0.5 font-mono text-[13px] leading-5 text-muted-foreground">
                &lt;VB:REDACTED:KEY&gt;
              </span>
            </div>
            <p className={captionClass}>Every form is a label, never a value.</p>
          </CardContent>
        </Card>

        <div className="sm:col-span-2 md:col-span-6">
          <Link to="/docs/security" className="group block rounded-lg">
            <Card className="h-full [--card-spacing:--spacing(4)] transition-colors duration-[120ms] hover:bg-surface-raised">
              <CardContent className="flex flex-col gap-3 md:flex-row md:items-center md:gap-6">
                <FeatureIcon icon={Gauge} />
                <div>
                  <h3 className={featureTitle}>Measured, not claimed</h3>
                  <p className={featureBody}>
                    Every supported agent is run against planted fake secrets with and without Veilbridge. One
                    exception: a prompt pasted into Cursor.
                  </p>
                </div>
                <span className="inline-flex items-center gap-1.5 text-sm font-medium text-primary md:ml-auto">
                  Read the security notes
                  <ArrowRight
                    aria-hidden="true"
                    className="size-4 transition-transform duration-[240ms] ease-vb group-hover:translate-x-0.5"
                  />
                </span>
              </CardContent>
            </Card>
          </Link>
        </div>
      </div>
    </Band>
  )
}

function FeatureIcon({ icon: Icon }: { icon: typeof ShieldCheck }) {
  return (
    <span className="flex size-9 items-center justify-center rounded-md border border-border bg-surface-raised">
      <Icon aria-hidden="true" className="size-4 text-muted-foreground" />
    </span>
  )
}

function HowItWorks() {
  return (
    <Band id="how-it-works" labelledBy="how-title" className="py-16 md:py-24">
      <h2 id="how-title" className={h2Class}>
        How it works
      </h2>
      <p className={leadClass}>A request follows this path. Hover, focus or tap a hop to see what it does.</p>
      <div className="mt-6">
        <RequestPath />
      </div>
      <ol className="mt-10 grid gap-8 border-t border-border md:grid-cols-3 md:gap-0">
        {STEPS.map((step, index) => (
          <li
            key={step.title}
            className={cn(
              'flex h-full flex-col pt-6',
              index > 0 && 'md:border-l md:border-border md:pl-8',
              index < STEPS.length - 1 && 'md:pr-8',
            )}
          >
            <h3 className="text-lg font-semibold leading-6">{step.title}</h3>
            <p className="mt-2 max-w-[65ch] text-sm leading-[22px] text-muted-foreground">{step.body}</p>
            <code className="mt-auto inline-block self-start rounded-sm border border-border bg-surface px-2 py-1 font-mono text-[13px] leading-5 text-foreground">
              {step.command}
            </code>
          </li>
        ))}
      </ol>
    </Band>
  )
}

function Install() {
  return (
    <section id="install" aria-labelledby="install-title" className="scroll-mt-24 border-y border-border bg-surface">
      <div className={cn(CONTAINER, 'py-16 text-center md:py-24')}>
        <h2 id="install-title" className={h2Class}>
          Install
        </h2>
        <p className="mx-auto mt-2 max-w-[65ch] text-sm leading-[22px] text-muted-foreground">
          There is no release yet. Clone the source and follow the quick start.
        </p>
        <CodeBlock className="mx-auto mt-6 max-w-[640px] text-left">
          <CodeBlockHeader className="border-b border-border pb-2">
            <CodeBlockTitle className="font-mono text-xs text-faint">source</CodeBlockTitle>
            <CodeBlockActions className="opacity-100">
              <CodeBlockCopyButton value={CLONE_COMMAND} className="[&_svg]:size-4" />
            </CodeBlockActions>
          </CodeBlockHeader>
          <CodeBlockContent wrap className="text-[13px] leading-[22px]">
            <span>
              <Tok kind="prompt">$ </Tok>
              <Tok kind="command">git</Tok> <Tok kind="flag">clone</Tok> <Tok kind="url">{REPO_URL}</Tok>
            </span>
          </CodeBlockContent>
        </CodeBlock>
        <p className="mt-3 font-mono text-xs leading-5 text-faint">
          planned installer, not released yet: curl -fsSL {INSTALL_URL} | sh
        </p>
        <div className="mt-5">
          <Button asChild variant="outline" className="h-11 px-5">
            <Link to="/docs">
              Read the docs
              <ArrowRight aria-hidden="true" className="size-4" />
            </Link>
          </Button>
        </div>
        <p className="mt-6 text-xs leading-4 text-faint">Early development: Linux and the CLI agents first.</p>
      </div>
    </section>
  )
}

function AgentsSupported() {
  return (
    <Band id="agents" labelledBy="agents-title" className="py-16 md:py-24">
      <h2 id="agents-title" className={h2Class}>
        Agents supported
      </h2>
      <p className="mt-2 text-sm text-muted-foreground">Seven agents today. Each one gets its own hook protocol.</p>
      <div className="mt-8">
        <AgentMatrix />
      </div>
      <ul className="mt-10 grid list-none gap-x-12 border-t border-border p-0 sm:grid-cols-2">
        {AGENTS.map((agent) => (
          <AgentRow key={agent.name} {...agent} />
        ))}
      </ul>
      <p className="mt-6 text-sm text-muted-foreground">Desktop apps are not covered yet.</p>
    </Band>
  )
}

function AgentRow({ name, mechanism }: { name: string; mechanism: string }) {
  const reduceMotion = useReducedMotion() ?? false

  return (
    <motion.li
      className="border-b border-border"
      whileHover={reduceMotion ? undefined : { y: -1, transition: hoverSpring }}
    >
      <Link
        to="/docs/agents"
        className="group flex items-center justify-between gap-4 px-2 py-3.5 transition-colors duration-[120ms] ease-vb hover:bg-surface-raised/60"
      >
        <span className="flex items-center gap-2 text-base font-medium">
          <AgentMark name={name} className="text-muted-foreground" />
          {name}
        </span>
        <span className="ml-auto flex min-w-0 items-center gap-3">
          <span className="truncate font-mono text-xs text-faint">{mechanism}</span>
          <ArrowUpRight
            aria-hidden="true"
            className="size-3.5 shrink-0 text-faint transition-transform duration-[240ms] ease-vb group-hover:-translate-y-0.5 group-hover:translate-x-0.5"
          />
        </span>
      </Link>
    </motion.li>
  )
}
