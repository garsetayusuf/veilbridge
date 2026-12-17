import { useRouterState } from '@tanstack/react-router'
import type { ReactNode } from 'react'

export function PageTransition({ children }: { children: ReactNode }) {
  const pathname = useRouterState({ select: (state) => state.location.pathname })

  // CSS animation: it runs without JS and ends visible, so prerendered pages
  // are never blank before hydration.
  return (
    <div key={pathname} className="vb-page-in">
      {children}
    </div>
  )
}
