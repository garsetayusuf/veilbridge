import { Link } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'

import { Reveal } from '@/components/reveal'
import { Wordmark } from '@/components/wordmark'
import { CONTAINER } from '@/lib/layout'

type FooterLink = {
  label: string
  to?: '/' | '/docs' | '/docs/configuration' | '/changelog' | '/docs/security' | '/license' | '/privacy'
  href?: string
}

const GITHUB = 'https://github.com/garsetayusuf/veilbridge'

const FOOTER_GROUPS: { titleKey: string; links: FooterLink[] }[] = [
  {
    titleKey: 'footer.product',
    links: [
      { label: 'Docs', to: '/docs' },
      { label: 'Configuration', to: '/docs/configuration' },
      { label: 'Changelog', to: '/changelog' },
    ],
  },
  {
    titleKey: 'footer.developers',
    links: [
      { label: 'GitHub', href: GITHUB },
      { label: 'Harness reports', href: `${GITHUB}/tree/main/harness/baselines` },
      { label: 'Security', to: '/docs/security' },
    ],
  },
  {
    titleKey: 'footer.legal',
    links: [
      { label: 'Privacy', to: '/privacy' },
      { label: 'License', to: '/license' },
    ],
  },
]

const linkClass =
  'inline-flex min-h-9 items-center text-[13px] text-muted-foreground underline-offset-2 transition-[color,text-underline-offset] duration-[120ms] ease-vb hover:text-foreground hover:underline hover:underline-offset-4'

export function SiteFooter() {
  const { t } = useTranslation()

  return (
    <footer className="border-t border-border">
      <Reveal>
      <div className={`${CONTAINER} py-6 md:py-8`}>
        <div className="border-b border-border pb-5 md:pb-6">
          <Wordmark className="text-4xl leading-none tracking-[-0.03em] sm:text-5xl md:text-[56px] md:leading-[60px]" />
        </div>
        <div className="grid gap-8 pt-6 md:grid-cols-[1.5fr_1fr_1fr_1fr] md:pt-8">
          <div>
            <p className="max-w-[32ch] text-sm leading-[22px] text-muted-foreground">
              A local privacy boundary for AI coding agents.
            </p>
          </div>
          {FOOTER_GROUPS.map((group) => (
            <nav key={group.titleKey} aria-label={t(group.titleKey)}>
              <p className="text-xs font-medium uppercase tracking-[0.04em] text-muted-foreground">{t(group.titleKey)}</p>
              <ul className="mt-4 space-y-2">
                {group.links.map((link) => (
                  <li key={link.label}>
                    {link.to ? (
                      <Link to={link.to} className={linkClass}>
                        {link.label}
                      </Link>
                    ) : (
                      <a href={link.href} className={linkClass}>
                        {link.label}
                      </a>
                    )}
                  </li>
                ))}
              </ul>
            </nav>
          ))}
        </div>
        <div className="mt-6 flex flex-col gap-2 border-t border-border pt-4 text-xs leading-5 text-faint md:flex-row md:items-center md:justify-between">
          <p>© 2026 Veilbridge</p>
          <p>Built for people who read the report</p>
        </div>
      </div>
      </Reveal>
    </footer>
  )
}
