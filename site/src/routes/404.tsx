import { createFileRoute } from '@tanstack/react-router'

import { NotFound } from '@/components/not-found'

export const Route = createFileRoute('/404')({
  component: NotFound,
  head: () => ({ meta: [{ title: 'Page not found - Veilbridge' }, { name: 'description', content: 'Page not found.' }] }),
})
