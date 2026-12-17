import { cn } from '@/lib/utils'

function IrisI() {
  return (
    <span className="relative inline-block leading-none">
      ı
      <span
        aria-hidden="true"
        className="absolute top-[0.16em] left-1/2 size-[0.16em] -translate-x-1/2 rounded-full bg-primary"
      />
    </span>
  )
}

function Wordmark({ className }: { className?: string }) {
  return (
    <span className={cn('inline-flex items-baseline font-semibold tracking-tight text-foreground', className)}>
      <span aria-hidden="true">
        ve
        <IrisI />
        lbr
        <IrisI />
        dge
      </span>
      <span className="sr-only">veilbridge</span>
    </span>
  )
}

export { Wordmark }
