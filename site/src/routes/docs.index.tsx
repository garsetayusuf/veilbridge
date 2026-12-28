import { Link, createFileRoute } from '@tanstack/react-router'
import { Plus } from 'lucide-react'

import { Callout, CommandBlock, DocH2, DocLink, DocP, DocTitle, DocUl, InlineCode } from '@/components/docs-blocks'
import { FlowStrip } from '@/components/flow-strip'

export const Route = createFileRoute('/docs/')({
  component: DocsOverview,
  head: () => ({ meta: [{ title: 'Docs - Veilbridge' }, { name: 'description', content: 'Veilbridge documentation: what it is, quick start and common questions.' }] }),
})

const INSTALL_URL = 'https://veilbridge.seri.my.id/install.sh'
const PRERELEASE = 'v0.1.0-beta.1'
const INSTALL_COMMAND = `curl -fsSL ${INSTALL_URL} | sh`

const NEXT_PAGES = [
  { to: '/docs/cli', title: 'CLI reference', body: 'Every command, the agent ids and the exit codes.' },
  { to: '/docs/agents', title: 'Agents', body: 'The seven supported agents and what each integration gets.' },
  { to: '/docs/configuration', title: 'Configuration', body: 'Home directory, hook installs, MCP and skills, environment.' },
  { to: '/docs/security', title: 'Security', body: 'How the boundary works, and the limits it does not hide.' },
  { to: '/changelog', title: 'Changelog', body: 'What has changed so far.' },
] as const

const FAQ = [
  {
    question: 'Is it ready for real secrets?',
    answer:
      'No. It is early development: do not rely on it with real secrets yet. Only the command-line agents on Linux have been measured; desktop apps, macOS and Windows are not covered.',
  },
  {
    question: 'Which agents are supported?',
    answer:
      'Seven command-line agents: Claude Code, Codex, Gemini CLI, Copilot CLI, Cursor, OpenCode and oh-my-pi. Each one gets its own hook protocol.',
  },
  {
    question: 'Does it ever show my secret values?',
    answer:
      'Not to the model, and not in the dashboard\u2019s secret lists: those lists show names and sources only, and the model sees placeholders such as <S1>, never the value. Your screen can show reversible values, and only when display-only restoration is on: Claude Code\u2019s MessageDisplay hook, the display-only veilbridge display command, or the dashboard Playground\u2019s Show reversible values reveal (POST /api/display) can show them, enabled by the user + managed policy layers\u2019 restore_in_responses or your own private ~/.veilbridge/display-policy.toml. The broker also resolves placeholders inside a child command\u2019s environment when it runs one. Secrets and redactions are never restored on any path, all display output is display-only and must never be fed back into agent context, and there is still no restore command for agents.',
  },
  {
    question: 'What happens when the daemon is down?',
    answer: 'It fails closed: the answer is no, so the agent is blocked rather than let through.',
  },
  {
    question: 'Why does a pasted Cursor prompt still get through?',
    answer:
      "Cursor's CLI sends the prompt to its backend before any hook runs, so a hook cannot stop it. A prompt given on the command line through veilbridge run is checked first.",
  },
] as const

function DocsOverview() {
  return (
    <article>
      <DocTitle title="What Veilbridge is" />

      <DocP>
        Coding agents read your files, run your commands and send what they find to a model provider. A{' '}
        <InlineCode>.env</InlineCode> file, a database URL or a customer record can end up in a prompt, a transcript
        or a vendor&apos;s logs.
      </DocP>
      <DocP>
        Veilbridge runs a small daemon on your machine that knows your secrets, and puts hooks in each agent that ask
        the daemon before anything is sent on.
      </DocP>

      <div className="mt-6">
        <FlowStrip />
      </div>

      <DocUl>
        <li>A prompt, an @-mentioned file or a tool call that holds a secret is stopped.</li>
        <li>
          A tool result that holds a secret is rewritten so the model sees <InlineCode>&lt;S1&gt;</InlineCode> (or
          withheld, for agents that cannot rewrite one).
        </li>
        <li>
          The agent&apos;s environment is scrubbed by a launcher, and its own settings and Veilbridge&apos;s key are off
          limits to it.
        </li>
        <li>Everything fails closed: with the daemon down, the answer is no.</li>
        <li>
          Protection is measured, not claimed: planted fake secrets are run through each agent with and without
          Veilbridge.
        </li>
      </DocUl>

      <Callout title="Early development. Do not rely on it with real secrets yet." tone="warning">
        The command-line versions of seven coding agents on Linux have been measured. Desktop apps, macOS and Windows
        are not covered. One known hole: a secret typed or pasted into an interactive Cursor prompt gets through,
        because Cursor&apos;s hooks run after its backend has the prompt.
      </Callout>

      <DocH2 id="quick-start">Quick start</DocH2>
      <DocP>
        <InlineCode>v0.8.6</InlineCode> is out on GitHub Releases and installs on Linux and macOS (x86_64 or aarch64):
      </DocP>
      <CommandBlock label="install" command={INSTALL_COMMAND} />
      <DocP>
        It installs into <InlineCode>~/.veilbridge/bin</InlineCode>, adds that absolute path to PATH in the shell files
        it finds (zsh, bash, fish) and prints the command to reload your shell. It downloads a checksum-verified
        release binary for Linux or macOS (x86_64 or aarch64); the Linux binaries need glibc 2.35 or newer.
        GitHub&apos;s latest skips pre-releases; pin one with{' '}
        <InlineCode>VEILBRIDGE_VERSION</InlineCode> (for example <InlineCode>VEILBRIDGE_VERSION={PRERELEASE}</InlineCode>).
      </DocP>
      <DocP>
        To update an installed copy in place, run <InlineCode>veilbridge update</InlineCode>: it downloads the release,
        verifies its checksum and replaces the binary atomically (published for Linux and macOS, x86_64 and
        aarch64).{' '}
        <InlineCode>veilbridge update --check</InlineCode> only reports the available version, and{' '}
        <InlineCode>--version TAG</InlineCode> pins a release (pre-releases must be named).
      </DocP>
      <DocP>
        Start the daemon in one shell. It is the long-lived process that holds your secrets, and every other command
        talks to it over a private local socket.
      </DocP>
      <CommandBlock command="veilbridge serve daemon" />

      <DocP>Then put the hooks in an agent and start it through the launcher:</DocP>
      <CommandBlock
        label="agent setup"
        command={'veilbridge hooks install claude-code\nveilbridge secret import .env\nveilbridge run claude-code'}
      />

      <DocP>
        The daemon and the commands must run in the same container or shell session, because they talk over a Unix
        socket in the daemon&apos;s home folder (<InlineCode>~/.veilbridge</InlineCode> by default).
      </DocP>
      <DocP>
        Docker is for development and the canary harness; for a release, the installer gives you the binary.
        Building from source needs the repository, and the workspace builds and tests in Docker, so no local Rust
        toolchain is required.
      </DocP>

      <Callout title="For a setup the agent cannot undo" tone="info">
        Install the hooks system-wide, as root: <InlineCode>sudo veilbridge hooks install claude-code --managed</InlineCode>
      </Callout>

      <DocH2>Questions</DocH2>
      <div className="mt-4 max-w-[65ch] divide-y divide-border border-y border-border">
        {FAQ.map((item) => (
          <details key={item.question} className="group">
            <summary className="flex cursor-pointer items-center justify-between gap-4 py-4 text-base font-medium text-foreground">
              {item.question}
              <Plus
                aria-hidden="true"
                className="size-4 shrink-0 text-muted-foreground transition-transform duration-[240ms] ease-vb group-open:rotate-45"
              />
            </summary>
            <p className="pb-4 text-sm leading-[22px] text-muted-foreground">{item.answer}</p>
          </details>
        ))}
      </div>
      <DocP>
        Still stuck?{' '}
        <DocLink href="https://github.com/garsetayusuf/veilbridge/issues">Open an issue on GitHub</DocLink>.
      </DocP>

      <DocH2>Where to go next</DocH2>
      <nav aria-label="Documentation pages" className="mt-4 grid gap-4 sm:grid-cols-2">
        {NEXT_PAGES.map((page) => (
          <Link
            key={page.to}
            to={page.to}
            className="rounded-lg border border-border bg-surface p-5 transition-colors duration-[120ms] hover:border-border-strong hover:bg-surface-raised"
          >
            <span className="font-medium text-foreground">{page.title}</span>
            <span className="mt-1 block text-sm leading-[22px] text-muted-foreground">{page.body}</span>
          </Link>
        ))}
      </nav>
    </article>
  )
}
