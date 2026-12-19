import type { ReactNode } from 'react'
import { Copy } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { toast } from 'sonner'

import { Button } from './ui/button'
import { Dialog } from './ui/dialog'

/** Pretty-printed JSON in a wide dialog with its own scroll area and a copy action. */
function JsonDialog({
  open,
  onClose,
  title,
  meta,
  data,
}: {
  open: boolean
  onClose: () => void
  title: string
  meta?: ReactNode
  data: unknown
}) {
  const { t } = useTranslation()
  const text = JSON.stringify(data, null, 2) ?? ''

  const copy = () => {
    void navigator.clipboard
      .writeText(text)
      .then(() => toast.success(t('common.copied')))
      .catch(() => toast.error(t('errors.requestFailed')))
  }

  return (
    <Dialog open={open} onClose={onClose} title={title} meta={meta} className="max-w-[720px]">
      <div className="overflow-hidden rounded-lg border border-border bg-background">
        <div className="flex items-center justify-end border-b border-border/70 px-2 py-1.5">
          <Button variant="ghost" size="sm" onClick={copy}>
            <Copy aria-hidden="true" />
            {t('common.copy')}
          </Button>
        </div>
        <pre className="max-h-[60vh] overflow-auto p-4 font-mono text-[13px] leading-5 break-words whitespace-pre-wrap">
          {text}
        </pre>
      </div>
    </Dialog>
  )
}

export { JsonDialog }
