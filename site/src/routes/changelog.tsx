import { createFileRoute } from '@tanstack/react-router'

import { DocsShell } from '@/components/docs-shell'
import { Badge } from '@/components/ui/badge'

export const Route = createFileRoute('/changelog')({
  component: ChangelogPage,
  head: () => ({ meta: [{ title: 'Changelog - Veilbridge' }, { name: 'description', content: 'Notable changes to Veilbridge.' }] }),
})

const ADDED = [
  'The daemon: a local secret registry and vault (sealed values, per-session aliases) over a private Unix-socket IPC with peer-credential checks, timeouts and fail-closed handling.',
  'Secret detection and sanitization across 30 regions, every encoding of a known value, and format-valid stand-ins for reversible values.',
  'Agent hooks for Claude Code, Codex, Gemini CLI, Copilot CLI, Cursor, OpenCode and oh-my-pi, as user-level or managed (system-wide) installs, with integrity checks.',
  'The provider gateway: sanitizes model requests for Anthropic, OpenAI and Gemini wire formats, streaming and not, and fails closed.',
  'The execution broker (veilbridge exec, the MCP exec tool): restores aliases inside one command only and sanitizes its output.',
  'The egress proxy: host allowlist and plain-HTTP body scanning.',
  "Landlock sealing in the launcher: the agent's file access is sealed so the daemon's key and vault stay unreadable to it.",
  'The MCP server (veilbridge serve mcp): read_file, list_secrets and exec.',
  "Display-only restoration on Claude Code's MessageDisplay hook, for projects that opt in.",
  'veilbridge run and shell: launch an agent with a scrubbed environment, gateway, egress proxy, and continuous hook checks.',
  'The canary harness (vb-harness) and its committed baselines for measuring what an agent leaks.',
] as const

function ChangelogPage() {
  return (
    <DocsShell>
      <article>
        <h1 className="text-4xl font-semibold leading-[44px] tracking-[-0.02em]">Changelog</h1>
        <p className="mt-4 max-w-[65ch] text-base leading-[26px] text-muted-foreground text-pretty">
          All notable changes to this project are documented here. The format is Keep a Changelog, and this project
          uses Semantic Versioning.
        </p>

        <section aria-labelledby="unreleased" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="unreleased" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              Unreleased
            </h2>
            <Badge variant="outline" className="px-1.5 text-[11px] uppercase tracking-[0.04em]">
              No release yet
            </Badge>
          </div>
          <h3 className="mt-6 text-base font-semibold text-foreground">Added</h3>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            {ADDED.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        </section>
      </article>
    </DocsShell>
  )
}
