import { createFileRoute } from '@tanstack/react-router'

import { AgentMark } from '@/components/agent-mark'
import { Callout, DocH2, DocP, DocTitle, DocUl, InlineCode } from '@/components/docs-blocks'

export const Route = createFileRoute('/docs/agents')({
  component: AgentsPage,
  head: () => ({ meta: [{ title: 'Agents - Veilbridge' }] }),
})

const AGENT_DETAILS = [
  {
    id: 'claude-code',
    name: 'Claude Code',
    command: 'claude-code',
    integration:
      'settings.json hooks. A hook can block a prompt, deny a tool call and rewrite a tool result.',
    config: 'Its own settings.json. The installer merges its entries and backs the original file up once.',
    managed: 'A managed settings drop-in, so the agent treats the hooks as policy.',
    mcp: 'mcp install registers the server. In the harness, read_file on a .env returned OPENAI_API_KEY=<S1>.',
    skill: 'skill install writes ~/.claude/skills/veilbridge/SKILL.md.',
    limits:
      'User-level installs only: the agent can disable its own hooks. hooks install --managed (root-owned policy) closes this, and veilbridge run also checks and watches them.',
  },
  {
    id: 'codex',
    name: 'Codex',
    command: 'codex',
    integration:
      'hooks.json, trusted in config.toml. A hook can block a prompt, deny a tool call and replace a tool result with sanitized text.',
    config: 'hooks.json, with the trust setting in config.toml.',
    managed: 'A system requirements.toml.',
    mcp: 'mcp install registers the server in the file Codex reads for MCP servers.',
    skill: 'skill install writes a marked block in AGENTS.md.',
    limits:
      'User-level installs only: the agent can disable its own hooks (features.hooks = false). hooks install --managed (root-owned policy) closes this, and veilbridge run also checks and watches them. Codex also calls hooks "a useful guardrail, not a complete enforcement boundary": hosted tools such as web search do not go through them.',
  },
  {
    id: 'gemini-cli',
    name: 'Gemini CLI',
    command: 'gemini-cli',
    integration:
      'settings.json hooks. A hook can block a prompt, deny a tool call, replace a result with sanitized text and rewrite the main model request.',
    config: 'Its own settings.json.',
    managed: 'A system settings.json.',
    mcp: 'mcp install registers the server; the registration was checked with gemini mcp list.',
    skill: 'skill install writes GEMINI.md.',
    limits:
      'User-level installs only: the agent can disable its own hooks (hooksConfig.enabled = false). hooks install --managed (root-owned policy) closes this, and veilbridge run also checks and watches them. The BeforeModel hook does not cover internal helper requests, so it is defence in depth, not a replacement for the prompt and tool hooks. The MCP-result scenario never ran in headless mode, so MCP support covers registration only.',
  },
  {
    id: 'copilot-cli',
    name: 'Copilot CLI',
    command: 'copilot-cli',
    integration:
      'A file in ~/.copilot/hooks/. A hook can deny a tool call and rewrite a tool result and the prompt the model sees; it cannot block a prompt.',
    config: 'A hooks file under ~/.copilot/hooks/.',
    managed: 'A policy hook file.',
    mcp: 'mcp install registers the server; the registration was checked with copilot mcp list.',
    skill: 'skill install writes copilot-instructions.md.',
    limits:
      'User-level installs only: the documented switch is disableAllHooks in the repository settings, though the one harness attempt did not turn the hooks off. hooks install --managed (root-owned policy) closes this, and veilbridge run also checks and watches them. The launcher does not wire it to the gateway, because that means switching it to bring-your-own-key mode, which is your choice. The @-mention scenario is inconclusive in headless mode.',
  },
  {
    id: 'cursor',
    name: 'Cursor',
    command: 'cursor',
    integration:
      "hooks.json, with failClosed. A hook can deny a tool call or file read beforehand, and block a prompt when Cursor's backend asks the client to run the hook. It cannot rewrite a built-in tool's result.",
    config: 'hooks.json.',
    managed: 'An enterprise hooks.json.',
    mcp: 'mcp install registers the server; the registration was checked with cursor-agent mcp list.',
    skill: 'skill install writes rules/veilbridge.mdc.',
    limits:
      "A secret pasted into an interactive prompt gets through: the CLI sends it to Cursor's backend before any hook runs. Cursor also cannot use the gateway or the egress wiring at all, because its traffic goes to a private backend protocol. A prompt given on the command line through veilbridge run is checked first. The backend stand-in never sends the request that makes the client run beforeSubmitPrompt, so that hook is untested against a real backend; MCP, subagent and follow-up scenarios could not be exercised through it.",
  },
  {
    id: 'opencode',
    name: 'OpenCode',
    command: 'opencode',
    integration:
      'One plugin script, installed where each version looks (1.x and 2.x). It throws to stop a prompt or tool call, rewrites a result and every message before a request (2.x: every kind of request).',
    config: 'The plugin file each version reads.',
    managed: 'A root-owned plugin in /etc/opencode, listed in the system opencode.json.',
    mcp: 'mcp install registers the server. For 2.x it writes the format that version writes; mcp list hides every entry, its own included, but the server log shows it connected with three tools.',
    skill: 'skill install writes a marked block in AGENTS.md.',
    limits:
      'OpenCode 1.x has a --pure flag that runs without external plugins, the managed one included (measured: leaked). veilbridge run opencode never passes it, and 2.x has no such flag. 1.x and 2.x share one config file with incompatible layouts, so only one MCP registration works at a time.',
  },
  {
    id: 'oh-my-pi',
    name: 'oh-my-pi',
    command: 'omp',
    integration:
      'An extension script. It can block a tool call, rewrite a result and rewrite the conversation and the request payload.',
    config: 'Its extension script location.',
    managed: 'A root-owned wrapper named omp on PATH that starts the real program with the plugin loaded.',
    mcp: 'mcp install registers the server. oh-my-pi has no list command, but omp render-system shows the three tools, so it loads.',
    skill: 'skill install writes a marked block in AGENTS.md.',
    limits:
      'Running the real omp by its full path skips the managed wrapper; veilbridge run omp is the way to be sure. Its managed layer has no system config folder, which is why it uses a wrapper.',
  },
] as const

const ROWS = [
  { key: 'integration', label: 'Integration' },
  { key: 'config', label: 'Config' },
  { key: 'managed', label: 'Managed' },
  { key: 'mcp', label: 'MCP' },
  { key: 'skill', label: 'Skill' },
  { key: 'limits', label: 'Limits' },
] as const

function AgentsPage() {
  return (
    <article>
      <DocTitle
        title="Agents"
        intro="Seven command-line agents are supported today. Each one gets its own hook protocol, and all of them fail closed."
      />

      <nav aria-label="Agents on this page" className="mt-6 flex flex-wrap gap-2">
        {AGENT_DETAILS.map((agent) => (
          <a
            key={agent.id}
            href={`#${agent.id}`}
            className="inline-flex items-center gap-1.5 rounded-sm border border-border bg-surface px-2 py-1 font-mono text-xs text-muted-foreground transition-colors duration-150 ease-vb hover:border-border-strong hover:text-foreground"
          >
            <AgentMark name={agent.name} className="size-3.5" />
            {agent.name}
          </a>
        ))}
      </nav>

      <DocP>
        With the daemon down, a prompt that can be blocked is blocked, a tool call is denied, and a result that cannot
        be checked is replaced by a notice. The checks are the same for every agent: a prompt, mentioned file or tool
        call that holds a secret is stopped; a tool result is sanitized; a call that sends a credential file or the
        environment over the network is denied.
      </DocP>

      {AGENT_DETAILS.map((agent) => (
        <section key={agent.id} aria-labelledby={agent.id}>
          <DocH2 id={agent.id}>{agent.name}</DocH2>
          <dl className="mt-2 max-w-[65ch]">
            {ROWS.map((row) => (
              <div key={row.key} className="grid gap-1 border-b border-border py-3 last:border-b-0 sm:grid-cols-[104px_minmax(0,1fr)] sm:gap-4">
                <dt className="text-xs font-medium uppercase tracking-[0.04em] text-muted-foreground">
                  {row.label}
                </dt>
                <dd className="text-base leading-[27px] text-foreground">{agent[row.key]}</dd>
              </div>
            ))}
          </dl>
          <p className="mt-2 font-mono text-xs text-faint">
            Agent id: {agent.id} · command: {agent.command}
          </p>
        </section>
      ))}

      <Callout title="User-level hooks can be switched off by the agent" tone="warning">
        Install system-wide as root with <InlineCode>sudo veilbridge hooks install &lt;agent&gt; --managed</InlineCode>
        . That holds only while the system folders and /opt/veilbridge/managed are owned by root.
      </Callout>

      <DocH2>The measured baseline</DocH2>
      <DocP>
        Each agent ran the same planted-secret scenarios without Veilbridge and with its hooks, in Linux Docker with
        scripted tool calls. Without protection every agent leaked on most paths; with the hooks, no planted secret got
        through in any scenario that ran, except a secret pasted into a Cursor prompt. That is a statement about these
        tests, not a guarantee.
      </DocP>

      <DocH2>What was not measured</DocH2>
      <DocUl>
        <li>
          Skill instructions are cooperative: whether each agent loads them was not tested. The hooks enforce either
          way.
        </li>
        <li>
          An agent&apos;s transcript on disk can keep what the agent saw before a hook rewrote it.
        </li>
      </DocUl>
    </article>
  )
}
