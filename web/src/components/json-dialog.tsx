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
  data,
}: {
  open: boolean
  onClose: () => void
  title: string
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
    <Dialog open={open} onClose={onClose} title={title} className="max-w-[720px]">
      <div className="space-y-3">
        <div className="flex justify-end">
          <Button variant="ghost" size="sm" onClick={copy}>
            <Copy aria-hidden="true" />
            {t('common.copy')}
          </Button>
        </div>
        <pre className="max-h-[60vh] overflow-auto rounded-lg border border-border bg-background p-4 font-mono text-[13px] leading-5 break-words whitespace-pre-wrap">
          {text}
        </pre>
      </div>
    </Dialog>
  )
}

export { JsonDialog }
