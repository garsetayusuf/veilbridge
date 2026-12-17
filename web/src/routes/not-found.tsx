import { Link } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'

function NotFoundPage() {
  const { t } = useTranslation()

  return (
    <div className="flex flex-col items-center px-6 py-24 text-center">
      <h1 className="text-2xl font-semibold">{t('page.notFound')}</h1>
      <p className="mt-1 max-w-sm text-[13px] text-muted-foreground">
        This address does not exist in the dashboard.
      </p>
      <Link to="/" className="mt-4 text-[13px] font-medium text-primary hover:underline">
        Go to the console
      </Link>
    </div>
  )
}

export { NotFoundPage }
