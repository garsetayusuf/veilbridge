import type { ReactNode } from 'react'

import { useTranslation } from 'react-i18next'

import { pageMeta, type PagePath } from '@/lib/pages'

/** The one page header: icon, title, description, right-aligned actions - on every page. */
function PageHeader({ page, actions }: { page: PagePath; actions?: ReactNode }) {
  const { t } = useTranslation()
  const { titleKey, descriptionKey, icon: Icon } = pageMeta[page]

  return (
    <div className="flex flex-wrap items-end justify-between gap-3">
      <div className="flex min-w-0 items-start gap-3">
        <span className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-md border border-border bg-surface">
          <Icon className="size-5 text-muted-foreground" aria-hidden="true" />
        </span>
        <div className="min-w-0 space-y-1">
          <h1 className="text-xl leading-7 font-semibold">{t(titleKey)}</h1>
          <p className="max-w-2xl text-[13px] text-muted-foreground">{t(descriptionKey)}</p>
        </div>
      </div>
      {actions ? <div className="flex flex-wrap items-center gap-2">{actions}</div> : null}
    </div>
  )
}

export { PageHeader }
