import { createFileRoute } from '@tanstack/react-router'

import { DocH2, DocP, DocTitle } from '@/components/docs-blocks'
import { SitePage } from '@/components/site-page'

export const Route = createFileRoute('/privacy')({
  component: PrivacyPage,
  head: () => ({ meta: [{ title: 'Privacy - Veilbridge' }, { name: 'description', content: 'Veilbridge is local by design; this site collects nothing.' }] }),
})

function PrivacyPage() {
  return (
    <SitePage>
      <article>
        <DocTitle title="Privacy" intro="Veilbridge keeps your data local. This site collects nothing." />

        <DocH2>Your secrets</DocH2>
        <DocP>
          The daemon, the vault and your secrets run on your own machine. Secret values are not sent to any
          Veilbridge service. The traffic that exists is between your agent, the local daemon and the model provider
          the agent already talks to.
        </DocP>

        <DocH2>This website</DocH2>
        <DocP>
          This site is static. It has no analytics, no tracking, no cookies and no forms, and it does not collect
          personal data. Fonts are self-hosted, so no third-party font or script is loaded.
        </DocP>

        <DocH2>Links</DocH2>
        <DocP>
          Links to GitHub take you to GitHub, where GitHub&apos;s own privacy policy applies.
        </DocP>
      </article>
    </SitePage>
  )
}
