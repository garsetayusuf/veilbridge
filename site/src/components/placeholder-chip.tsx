import { cn } from '@/lib/utils'

export function PlaceholderChip({ label = 'S1', className }: { label?: string; className?: string }) {
  return (
    <span
      role="img"
      aria-label={`${label}, secret placeholder`}
      className={cn(
        'inline-block rounded-[6px] border border-[var(--vb-chip-border)] bg-accent-subtle px-1.5 py-0.5 align-baseline font-mono text-[13px] leading-5 text-[var(--vb-chip-text)]',
        className,
      )}
    >
      <span aria-hidden="true">
        &lt;{label}&gt;
      </span>
    </span>
  )
}
