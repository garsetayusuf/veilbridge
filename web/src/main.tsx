import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { RouterProvider } from '@tanstack/react-router'
import { Toaster } from 'sonner'

import { clearToken, initSession, setUnauthorizedHandler, type Session } from './lib/api'
import { router } from './router'
import './styles.css'

const queryClient = new QueryClient({
  defaultOptions: { queries: { retry: false } },
})

// Any session-authenticated call that answers 401 means the session is gone.
setUnauthorizedHandler(() => {
  clearToken()
  queryClient.setQueryData<Session>(['session'], (old) => (old ? { ...old, authenticated: false } : old))
  void router.navigate({ to: '/login', state: { sessionExpired: true } })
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
            className: 'rounded-md border border-border-strong bg-surface-raised text-sm text-foreground',
          }}
        />
      </QueryClientProvider>
    </StrictMode>,
  )
})
