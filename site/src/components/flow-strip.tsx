const FLOW = ['Agent', 'Veilbridge hook', 'daemon + vault', 'Model provider'] as const

export function FlowStrip({ label = 'Request path' }: { label?: string }) {
  return (
    <ol aria-label={label} className="flex flex-wrap items-center gap-2">
      {FLOW.map((node, index) => (
        <li key={node} className="flex items-center gap-2">
          <span className="rounded-sm border border-border bg-surface px-2.5 py-1.5 font-mono text-xs text-foreground">
            {node}
          </span>
          {index < FLOW.length - 1 ? (
            <span aria-hidden="true" className="text-xs text-faint">
              →
            </span>
          ) : null}
        </li>
      ))}
    </ol>
  )
}
