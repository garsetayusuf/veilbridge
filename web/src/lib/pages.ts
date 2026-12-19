import {
  Activity,
  Bot,
  FlaskConical,
  Gauge,
  KeyRound,
  ScrollText,
  Server,
  Settings,
  ShieldCheck,
  SlidersHorizontal,
  Stethoscope,
  Users,
  type LucideIcon,
} from 'lucide-react'

export interface PageMeta {
  titleKey: string
  descriptionKey: string
  icon: LucideIcon
  section: 'console' | 'system'
}

/** One source for the breadcrumb, the page header and the sidebar labels. */
export const pageMeta = {
  '/': {
    titleKey: 'page.overview.title',
    descriptionKey: 'page.overview.description',
    icon: Gauge,
    section: 'console',
  },
  '/secrets': {
    titleKey: 'page.secrets.title',
    descriptionKey: 'page.secrets.description',
    icon: KeyRound,
    section: 'console',
  },
  '/policies': {
    titleKey: 'page.policies.title',
    descriptionKey: 'page.policies.description',
    icon: SlidersHorizontal,
    section: 'console',
  },
  '/agents': {
    titleKey: 'page.agents.title',
    descriptionKey: 'page.agents.description',
    icon: Bot,
    section: 'console',
  },
  '/activity': {
    titleKey: 'page.activity.title',
    descriptionKey: 'page.activity.description',
    icon: Activity,
    section: 'console',
  },
  '/sessions': {
    titleKey: 'page.sessions.title',
    descriptionKey: 'page.sessions.description',
    icon: Users,
    section: 'console',
  },
  '/approvals': {
    titleKey: 'page.approvals.title',
    descriptionKey: 'page.approvals.description',
    icon: ShieldCheck,
    section: 'console',
  },
  '/playground': {
    titleKey: 'page.playground.title',
    descriptionKey: 'page.playground.description',
    icon: FlaskConical,
    section: 'console',
  },
  '/settings': {
    titleKey: 'page.settings.title',
    descriptionKey: 'page.settings.description',
    icon: Settings,
    section: 'system',
  },
  '/audit': {
    titleKey: 'page.audit.title',
    descriptionKey: 'page.audit.description',
    icon: ScrollText,
    section: 'system',
  },
  '/status': {
    titleKey: 'page.status.title',
    descriptionKey: 'page.status.description',
    icon: Server,
    section: 'system',
  },
  '/doctor': {
    titleKey: 'page.doctor.title',
    descriptionKey: 'page.doctor.description',
    icon: Stethoscope,
    section: 'system',
  },
} satisfies Record<string, PageMeta>

export type PagePath = keyof typeof pageMeta
