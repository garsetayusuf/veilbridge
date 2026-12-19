import { createRootRoute, createRoute, createRouter, Link } from '@tanstack/react-router'

import i18n from '@/lib/i18n'

import { ConsoleLayout } from './components/session-gate'
import { ActivityPage } from './routes/activity'
import { AgentsPage } from './routes/agents'
import { ApprovalsPage } from './routes/approvals'
import { AuditPage } from './routes/audit'
import { DoctorPage } from './routes/doctor'
import { LoginPage } from './routes/login'
import { NotFoundPage } from './routes/not-found'
import { OverviewPage } from './routes/overview'
import { PlaygroundPage } from './routes/playground'
import { PoliciesPage } from './routes/policies'
import { SecretsPage } from './routes/secrets'
import { SessionsPage } from './routes/sessions'
import { SettingsPage } from './routes/settings'
import { SetupPage } from './routes/setup'
import { StatusPage } from './routes/status'

const rootRoute = createRootRoute({
  notFoundComponent: () => (
    <main className="flex min-h-dvh flex-col items-center justify-center gap-2 bg-background px-6 text-sm text-muted-foreground">
      <p>{i18n.t('page.notFound')}</p>
      <Link to="/" className="text-primary hover:underline">
        {i18n.t('page.notFoundAction')}
      </Link>
    </main>
  ),
})

const consoleRoute = createRoute({
  getParentRoute: () => rootRoute,
  id: 'console',
  component: ConsoleLayout,
})

const overviewRoute = createRoute({
  getParentRoute: () => consoleRoute,
  path: '/',
  component: OverviewPage,
})

const secretsRoute = createRoute({
  getParentRoute: () => consoleRoute,
  path: '/secrets',
  component: SecretsPage,
})

const agentsRoute = createRoute({
  getParentRoute: () => consoleRoute,
  path: '/agents',
  component: AgentsPage,
})

const policiesRoute = createRoute({
  getParentRoute: () => consoleRoute,
  path: '/policies',
  component: PoliciesPage,
})

const playgroundRoute = createRoute({
  getParentRoute: () => consoleRoute,
  path: '/playground',
  component: PlaygroundPage,
})

const settingsRoute = createRoute({
  getParentRoute: () => consoleRoute,
  path: '/settings',
  component: SettingsPage,
})

const auditRoute = createRoute({
  getParentRoute: () => consoleRoute,
  path: '/audit',
  component: AuditPage,
})

const statusRoute = createRoute({
  getParentRoute: () => consoleRoute,
  path: '/status',
  component: StatusPage,
})

const doctorRoute = createRoute({
  getParentRoute: () => consoleRoute,
  path: '/doctor',
  component: DoctorPage,
})

const activityRoute = createRoute({
  getParentRoute: () => consoleRoute,
  path: '/activity',
  component: ActivityPage,
})

const sessionsRoute = createRoute({
  getParentRoute: () => consoleRoute,
  path: '/sessions',
  component: SessionsPage,
})

const approvalsRoute = createRoute({
  getParentRoute: () => consoleRoute,
  path: '/approvals',
  component: ApprovalsPage,
})

const setupRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/setup',
  component: SetupPage,
})

const loginRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/login',
  component: LoginPage,
})

// Anything else renders inside the console shell (and its guard) with a real 404 page.
const notFoundRoute = createRoute({
  getParentRoute: () => consoleRoute,
  path: '$',
  component: NotFoundPage,
})

const routeTree = rootRoute.addChildren([
  consoleRoute.addChildren([
    overviewRoute,
    secretsRoute,
    policiesRoute,
    playgroundRoute,
    settingsRoute,
    auditRoute,
    statusRoute,
    doctorRoute,
    agentsRoute,
    activityRoute,
    sessionsRoute,
    approvalsRoute,
    notFoundRoute,
  ]),
  setupRoute,
  loginRoute,
])

const router = createRouter({
  routeTree,
  defaultErrorComponent: ({ error }) => (
    <main className="flex min-h-dvh flex-col items-center justify-center gap-2 bg-background px-6 text-center text-sm text-muted-foreground">
      <h1 className="text-xl font-semibold text-foreground">veilbridge</h1>
      <p className="max-w-md">{error instanceof Error ? error.message : i18n.t('errors.requestFailed')}</p>
    </main>
  ),
})

declare module '@tanstack/react-router' {
  interface Register {
    router: typeof router
  }
}

export { router }
