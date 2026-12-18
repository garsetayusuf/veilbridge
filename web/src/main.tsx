import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { RouterProvider } from '@tanstack/react-router'
import { Toaster } from 'sonner'

import { clearToken, initSession, setUnauthorizedHandler, type Session } from './lib/api'
import { toastMessage } from './lib/toast'
import { router } from './router'
import './lib/i18n'
import './styles.css'

const queryClient = new QueryClient({
  defaultOptions: { queries: { retry: false } },
})

// Any session-authenticated call that answers 401 means the session is gone:
// one toast, then the redirect.
setUnauthorizedHandler(() => {
  clearToken()
  queryClient.removeQueries({ predicate: (query) => query.queryKey[0] !== 'session' })
  try {
    // A dead session must not leave pasted text behind.
    localStorage.removeItem('vb-playground-history-v1')
    localStorage.removeItem('vb-playground-snippets-v1')
  } catch {
    // Private mode can deny storage.
  }
  queryClient.setQueryData<Session>(['session'], (old) => (old ? { ...old, authenticated: false } : old))
  toastMessage('errors.sessionExpired')
  void router.navigate({ to: '/login' })
})

// The fragment token is exchanged for a session cookie before the first render, so the
// session probe already sees the result.
void initSession().then(() => {
  createRoot(document.getElementById('root')!).render(
    <StrictMode>
      <QueryClientProvider client={queryClient}>
        <RouterProvider router={router} />
        <Toaster
          theme="dark"
          position="bottom-right"
          toastOptions={{
            duration: 4000,
            classNames: {
              toast: 'text-sm text-foreground',
              success: '!border-[#1F5C3E] !bg-[#0E2A1D]',
              error: '!border-[#5C2430] !bg-[#2C1416]',
              warning: '!border-[#5C431C] !bg-[#2A1F0E]',
              info: '!border-chip-border !bg-accent-subtle',
              title: 'font-medium',
              description: 'text-muted-foreground',
              actionButton:
                '!h-7 !rounded-sm !border !border-border-strong !bg-surface-hover !px-2 !text-xs !font-medium !text-foreground',
            },
          }}
        />
      </QueryClientProvider>
    </StrictMode>,
  )
})
