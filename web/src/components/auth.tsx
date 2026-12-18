import { useEffect, type ReactNode } from 'react'

import { Wordmark } from './wordmark'

/** The centered card every unauthenticated screen sits in. */
function AuthLayout({ title, description, children }: { title: string; description: string; children: ReactNode }) {
  useEffect(() => {
    document.title = `${title} - Veilbridge Console`
  }, [title])

  return (
    <main className="flex min-h-dvh flex-col items-center justify-center bg-background px-6 py-12 text-foreground">
      <div className="w-full max-w-sm space-y-6">
        <div className="flex flex-col items-center gap-2 text-center">
          <Wordmark className="text-base" />
          <h1 className="text-xl leading-7 font-semibold">{title}</h1>
          <p className="text-[13px] text-muted-foreground">{description}</p>
        </div>
        {children}
      </div>
    </main>
  )
}

export { AuthLayout }
