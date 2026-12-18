import { createFileRoute } from '@tanstack/react-router'

import { DocH2, DocLink, DocP, DocTitle, DocUl } from '@/components/docs-blocks'
import { SitePage } from '@/components/site-page'

export const Route = createFileRoute('/license')({
  component: LicensePage,
  head: () => ({ meta: [{ title: 'License - Veilbridge' }, { name: 'description', content: 'Veilbridge is released under the Apache License 2.0.' }] }),
})

const LICENSE_URL = 'https://github.com/garsetayusuf/veilbridge/blob/main/LICENSE'

function LicensePage() {
  return (
    <SitePage>
      <article>
        <DocTitle title="License" intro="Veilbridge is released under the Apache License 2.0." />

        <DocH2>What it allows</DocH2>
        <DocUl>
          <li>Use, copy, modify, merge, publish, distribute, sublicense and sell copies of the software.</li>
          <li>An express patent grant from contributors for their contributions.</li>
          <li>Private or commercial use, with no fee and no requirement to publish your changes.</li>
        </DocUl>

        <DocH2>What it requires</DocH2>
        <DocUl>
          <li>Keep the license and copyright notices with any copy you distribute.</li>
          <li>State significant changes when you modify the files.</li>
          <li>Do not use the project&apos;s trademarks or names to imply endorsement.</li>
        </DocUl>

        <DocH2>No warranty</DocH2>
        <DocP>
          The software is provided on an &quot;as is&quot; basis, without warranties or conditions of any kind. The
          license limits the liability of the authors and contributors.
        </DocP>

        <DocP>
          <DocLink href={LICENSE_URL}>Read the full license on GitHub</DocLink>
        </DocP>
      </article>
    </SitePage>
  )
}
