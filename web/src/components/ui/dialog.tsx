import { useEffect, useId, useRef, type ReactNode } from 'react'
import { X } from 'lucide-react'

import i18n from '@/lib/i18n'
import { cn } from '@/lib/utils'

import { Button } from './button'

/**
 * A native <dialog> opened with showModal(): focus trap, Escape and the top layer
 * come from the platform - DESIGN.md 5.7 governs the look, not the behavior.
 */
function Dialog({
  open,
  onClose,
  title,
  description,
  meta,
  children,
  className,
}: {
  open: boolean
  onClose: () => void
  title: string
  description?: string
  /** Badges or context shown beside the title, before the close button. */
  meta?: ReactNode
  children: ReactNode
  className?: string
}) {
  const ref = useRef<HTMLDialogElement>(null)
  const titleId = useId()
  const descriptionId = useId()

  useEffect(() => {
    const dialog = ref.current
    if (!dialog) return
    if (open && !dialog.open) {
      dialog.showModal()
      dialog.querySelector<HTMLElement>('[data-autofocus]')?.focus()
    }
    if (!open && dialog.open) dialog.close()
  }, [open])

  return (
    <dialog
      ref={ref}
      data-slot="dialog"
      aria-labelledby={titleId}
      aria-describedby={description ? descriptionId : undefined}
      onClose={onClose}
      onClick={(event) => {
        if (event.target === ref.current) onClose()
      }}
      className={cn(
        'm-auto w-[calc(100%-2rem)] max-w-[480px] rounded-xl border border-border-strong bg-popover p-0 text-foreground shadow-[0_24px_64px_rgba(0,0,0,.6)] backdrop:bg-[rgba(4,5,8,.72)]',
        className,
      )}
    >
      <div className="space-y-4 p-6">
        <div className="flex items-start justify-between gap-4">
          <div className="min-w-0 space-y-1">
            <div className="flex flex-wrap items-center gap-2">
              <h2 id={titleId} className="text-base font-semibold">
                {title}
              </h2>
              {meta}
            </div>
            {description ? (
              <p id={descriptionId} className="text-sm text-muted-foreground">
                {description}
              </p>
            ) : null}
          </div>
          <Button variant="ghost" size="icon" aria-label={i18n.t('common.close')} onClick={onClose}>
            <X />
          </Button>
        </div>
        {children}
      </div>
    </dialog>
  )
}

export { Dialog }
