import { Pause, Play } from 'lucide-react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import { useEffect, useRef, useState } from 'react'

import { EASE } from '@/lib/motion'
import { cn } from '@/lib/utils'

type Hop = {
  id: string
  short: string
  title: string
  detail: string
  dataAtHop: string
}

const HOPS: Hop[] = [
  {
    id: 'prompt',
    short: 'Agent',
    title: 'Agent prompt',
    detail:
      'The coding agent reads your files, runs commands and sends prompts, mentioned files and tool results toward the model.',
    dataAtHop: 'full text: the raw prompt, file or tool result',
  },
  {
    id: 'hook',
    short: 'Hook',
    title: 'Veilbridge hook',
    detail:
      'Asks the daemon before anything is sent on. A prompt, file or tool call that holds a secret is stopped; a tool result is rewritten to a placeholder.',
    dataAtHop: 'sanitized text: <S1>',
  },
  {
    id: 'daemon',
    short: 'Daemon',
    title: 'Daemon + vault',
    detail:
      'A local process that holds your secrets in an encrypted vault with per-session placeholders. It answers over a private Unix socket, and it fails closed: no answer means no.',
    dataAtHop: 'placeholders only: <S1>, <S2>',
  },
  {
    id: 'gateway',
    short: 'Gateway',
    title: 'Gateway or broker',
    detail:
      'The gateway sanitizes whole model requests and blocks any that still look secret-shaped. The broker restores an alias only inside one child command, and sanitizes its output.',
    dataAtHop: 'request: placeholders; broker: the real value inside one command',
  },
  {
    id: 'provider',
    short: 'Provider',
    title: 'Provider or command',
    detail:
      'The model provider sees placeholders such as <S1>, never the secret, and responses stream back untouched. A brokered command sees the real value only inside itself.',
    dataAtHop: 'model: <S1>; command output: sanitized',
  },
]

const AUTO_ADVANCE_MS = 3000

// Remembered for the page visit, across route changes.
let rememberedPlaying: boolean | null = null
const spring = { type: 'spring', stiffness: 500, damping: 35 } as const

export function RequestPath() {
  const reduceMotion = useReducedMotion() ?? false
  const [playing, setPlayingState] = useState<boolean | null>(rememberedPlaying)
  const isPlaying = playing ?? !reduceMotion
  const [active, setActive] = useState<string | null>(HOPS[0].id)
  const [userDriven, setUserDriven] = useState(false)
  const [cycleKey, setCycleKey] = useState(0)
  const rootRef = useRef<HTMLDivElement>(null)
  const [held, setHeld] = useState(false)
  const heldRef = useRef(false)
  function setHold(value: boolean) {
    heldRef.current = value
    setHeld(value)
  }
  const visibleRef = useRef(true)
  const buttonRefs = useRef<(HTMLButtonElement | null)[]>([])
  const activeIndex = HOPS.findIndex((hop) => hop.id === active)
  const current = activeIndex >= 0 ? HOPS[activeIndex] : null
  const fraction = activeIndex > 0 ? activeIndex / (HOPS.length - 1) : 0

  // Stop the cycle when the section is off-screen.
  useEffect(() => {
    const element = rootRef.current
    if (!element) return
    const observer = new IntersectionObserver(
      ([entry]) => {
        visibleRef.current = entry.isIntersecting
      },
      { threshold: 0.2 },
    )
    observer.observe(element)
    return () => observer.disconnect()
  }, [])

  // One stable interval: gates are read at tick time, so toggling hover,
  // focus, visibility or tab state can never keep resetting the countdown.
  useEffect(() => {
    if (!isPlaying) return
    const timer = setInterval(() => {
      const element = rootRef.current
      const hovered = element?.matches(':hover') ?? false
      const focused = element?.contains(document.activeElement) ?? false
      if (heldRef.current || hovered || focused || !visibleRef.current) return
      if (document.visibilityState === 'hidden') return
      setActive((value) => {
        const index = HOPS.findIndex((hop) => hop.id === value)
        return HOPS[(index + 1) % HOPS.length].id
      })
      // Autoplay changes are not announced; only a manual pick is.
      setUserDriven(false)
    }, AUTO_ADVANCE_MS)
    return () => clearInterval(timer)
  }, [isPlaying, cycleKey])

  function setPlaying(value: boolean) {
    rememberedPlaying = value
    setPlayingState(value)
  }

  function select(hop: Hop, manual: boolean) {
    setActive(hop.id)
    if (manual) {
      setUserDriven(true)
      // Restart the cycle from this hop once the pointer or focus leaves.
      setCycleKey((key) => key + 1)
    }
  }

  function focusHop(index: number) {
    const hop = HOPS[Math.min(Math.max(index, 0), HOPS.length - 1)]
    select(hop, true)
    buttonRefs.current[HOPS.indexOf(hop)]?.focus()
  }

  return (
    <div
      ref={rootRef}
      data-paused={held ? 'true' : undefined}
      onPointerEnter={() => setHold(true)}
      onPointerLeave={() => setHold(false)}
      onFocusCapture={() => setHold(true)}
      onBlurCapture={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget as Node | null)) setHold(false)
      }}
    >
      <div className="mb-3 flex justify-end">
        <button
          type="button"
          aria-label={isPlaying ? 'Pause the request path animation' : 'Play the request path animation'}
          onClick={() => setPlaying(!isPlaying)}
          className="flex h-11 items-center gap-1.5 rounded-md border border-border bg-surface px-2.5 text-xs text-muted-foreground transition-colors duration-[120ms] ease-vb hover:border-border-strong hover:text-foreground"
        >
          {isPlaying ? (
            <Pause aria-hidden="true" className="size-3.5" />
          ) : (
            <Play aria-hidden="true" className="size-3.5" />
          )}
          {isPlaying ? 'Pause' : 'Play'}
        </button>
      </div>
      <ol aria-label="Request path" className="relative flex flex-col md:mt-4 md:flex-row">
        <span aria-hidden="true" className="absolute bottom-6 left-[5px] top-6 w-px bg-border md:hidden">
          <motion.span
            className="absolute inset-0 origin-top bg-primary/40"
            animate={{ scaleY: fraction }}
            transition={reduceMotion ? { duration: 0 } : { duration: 0.25, ease: EASE }}
          />
        </span>
        <span aria-hidden="true" className="absolute left-[10%] right-[10%] top-[65px] hidden h-px bg-border md:block">
          <motion.span
            className="absolute inset-0 origin-left bg-primary/40"
            animate={{ scaleX: fraction }}
            transition={reduceMotion ? { duration: 0 } : { duration: 0.25, ease: EASE }}
          />
        </span>

        {HOPS.map((hop, index) => {
          const isActive = active === hop.id
          return (
            <li
              key={hop.id}
              className="relative flex min-h-12 items-center pl-8 md:min-h-0 md:flex-1 md:flex-col md:items-center md:pl-0"
            >
              <motion.button
                ref={(element) => {
                  buttonRefs.current[index] = element
                }}
                type="button"
                aria-pressed={isActive}
                aria-current={isActive ? 'step' : undefined}
                aria-controls="hop-detail"
                onMouseEnter={() => select(hop, false)}
                onFocus={() => select(hop, true)}
                onClick={() => select(hop, true)}
                onKeyDown={(event) => {
                  if (event.key === 'ArrowRight' || event.key === 'ArrowDown') {
                    event.preventDefault()
                    focusHop(activeIndex + 1)
                  } else if (event.key === 'ArrowLeft' || event.key === 'ArrowUp') {
                    event.preventDefault()
                    focusHop(activeIndex - 1)
                  } else if (event.key === 'Home') {
                    event.preventDefault()
                    focusHop(0)
                  } else if (event.key === 'End') {
                    event.preventDefault()
                    focusHop(HOPS.length - 1)
                  } else if (event.key === 'Escape') {
                    setActive(null)
                    setUserDriven(false)
                  }
                }}
                animate={{
                  scale: isActive ? 1.05 : 1,
                }}
                transition={reduceMotion ? { duration: 0 } : spring}
                className={cn(
                  'box-border h-11 rounded-md border px-2.5 font-mono text-xs transition-colors duration-[120ms] ease-vb',
                  isActive
                    ? 'border-primary/60 bg-accent-subtle text-foreground'
                    : 'border-border bg-surface text-muted-foreground hover:border-border-strong hover:text-foreground',
                )}
              >
                {hop.short}
              </motion.button>
              <span className="absolute left-0 top-1/2 -translate-y-1/2 md:static md:mt-4 md:translate-y-0">
                {isActive ? (
                  <motion.span
                    layoutId="hop-packet"
                    transition={reduceMotion ? { duration: 0 } : spring}
                    className="block size-2.5 rounded-full border border-primary bg-primary shadow-[0_0_0_3px_rgba(0,229,255,0.15)]"
                  />
                ) : (
                  <span className="block size-2.5 rounded-full border border-border bg-surface" />
                )}
              </span>
            </li>
          )
        })}
      </ol>

      <div
        id="hop-detail"
        aria-live={userDriven ? 'polite' : 'off'}
        className="mt-6 min-h-[150px] rounded-md border border-border bg-surface px-4 py-3 md:min-h-[132px]"
      >
        {current ? (
          <AnimatePresence mode="wait" initial={false}>
            <motion.div
              key={current.id}
              initial={reduceMotion ? false : { opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={reduceMotion ? undefined : { opacity: 0 }}
              transition={{ duration: reduceMotion ? 0 : 0.15, ease: EASE }}
            >
              <p className="text-sm font-medium text-foreground">{current.title}</p>
              <p className="mt-1 max-w-[65ch] text-sm leading-[22px] text-muted-foreground">{current.detail}</p>
              <p className="mt-2 font-mono text-xs leading-5 text-faint">
                data here: <span className="text-foreground">{current.dataAtHop}</span>
              </p>
            </motion.div>
          </AnimatePresence>
        ) : (
          <p className="text-sm leading-[22px] text-muted-foreground">
            Hover, focus or tap a hop to see what data is visible there. Press Escape to clear.
          </p>
        )}
      </div>
    </div>
  )
}
