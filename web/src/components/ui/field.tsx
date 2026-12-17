import type { ComponentProps } from 'react'

import { Input } from './input'
import { Label } from './label'

/** Label above the input, helper or error below - DESIGN.md 5.6. */
function Field({
  id,
  label,
  error,
  hint,
  className,
  ...props
}: { id: string; label: string; error?: string; hint?: string } & ComponentProps<'input'>) {
  return (
    <div className="space-y-1.5">
      <Label htmlFor={id}>{label}</Label>
      <Input
        id={id}
        className={className}
        aria-invalid={error ? true : undefined}
        aria-describedby={error ? `${id}-error` : hint ? `${id}-hint` : undefined}
        {...props}
      />
      {error ? (
        <p id={`${id}-error`} className="text-xs text-danger">
          {error}
        </p>
      ) : hint ? (
        <p id={`${id}-hint`} className="text-xs text-muted-foreground">
          {hint}
        </p>
      ) : null}
    </div>
  )
}

export { Field }
