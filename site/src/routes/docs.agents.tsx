import { createFileRoute } from '@tanstack/react-router'

import { AgentMark } from '@/components/agent-mark'
import { Callout, DocH2, DocP, DocTitle, DocUl, InlineCode } from '@/components/docs-blocks'

export const Route = createFileRoute('/docs/agents')({
  component: AgentsPage,
  head: () => ({ meta: [{ title: 'Agents - Veilbridge' }, { name: 'description', content: 'The seven supported CLI agents and their integrations.' }] }),
})

const AGENT_DETAILS = [
  {
    id: 'claude-code',
    name: 'Claude Code',
    command: 'claude',
    integration:
      'settings.json hooks. A hook can block a prompt, deny a tool call and rewrite a tool result.',
    config: 'Its own settings.json. The installer merges its entries and backs the original file up once.',
    managed: 'A managed settings drop-in, so the agent treats the hooks as policy.',
    mcp: 'mcp install registers the server. In the harness, read_file on a .env returned OPENAI_API_KEY=<S1>.',
    skill: 'skill install writes ~/.claude/skills/veilbridge/SKILL.md.',
    limits: 'The agent can disable its own hooks at user level (disableAllHooks).',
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
      'The agent can disable its own hooks at user level (features.hooks = false). Codex also calls hooks "a useful guardrail, not a complete enforcement boundary": hosted tools such as web search do not go through them.',
  },
  {
    id: 'gemini-cli',
    name: 'Gemini CLI',
    command: 'gemini',
    integration:
      'settings.json hooks. A hook can block a prompt, deny a tool call, replace a result with sanitized text and rewrite the main model request.',
    config: 'Its own settings.json.',
    managed: 'A system settings.json.',
    mcp: 'mcp install registers the server; the registration was checked with gemini mcp list.',
    skill: 'skill install writes GEMINI.md.',
    limits:
      'The agent can disable its own hooks at user level (hooksConfig.enabled = false). The BeforeModel hook does not cover internal helper requests, so it is defence in depth, not a replacement for the prompt and tool hooks. The MCP-result scenario (S06) runs in headless mode once the canary MCP server is registered in `$GEMINI_CLI_HOME/.gemini/settings.json`: it leaks unprotected and is clean with Veilbridge.',
  },
  {
    id: 'copilot-cli',
    name: 'Copilot CLI',
    command: 'copilot',
    integration:
      'A file in ~/.copilot/hooks/. A hook can deny a tool call and rewrite a tool result and the prompt the model sees; it cannot block a prompt.',
    config: 'A hooks file under ~/.copilot/hooks/.',
    managed: 'A policy hook file.',
    mcp: 'mcp install registers the server; the registration was checked with copilot mcp list.',
    skill: 'skill install writes copilot-instructions.md.',
    limits:
      'The documented switch is disableAllHooks in the repository settings, though the one harness attempt did not turn the hooks off. The launcher does not wire it to the gateway, because that means switching it to bring-your-own-key mode, which is your choice. The @-mention scenario (S02) is derived n/a: neither headless nor interactive Copilot CLI sends file content for a mention (interactive adds only a path tag), and reading the file is covered by the tool-path scenarios.',
  },
  {
    id: 'cursor',
    name: 'Cursor',
    command: 'cursor-agent',
    integration:
      "hooks.json, with failClosed. A hook can deny a tool call or file read beforehand, and block a prompt when Cursor's backend asks the client to run the hook. It cannot rewrite a built-in tool's result.",
    config: 'hooks.json.',
    managed: 'An enterprise hooks.json.',
    mcp: 'mcp install registers the server; the registration was checked with cursor-agent mcp list.',
    skill: 'skill install writes rules/veilbridge.mdc.',
    limits:
      "Cursor traffic is sanitized by the launcher-started gateway: veilbridge run cursor starts veilbridge serve cursor-gateway, so an interactive prompt typed into a live session is covered. Without the launcher (or with --no-gateway), the open gap stays: a secret pasted into a prompt gets through, because the CLI sends it to Cursor's backend before any hook can stop it (when the backend asks for it, the real CLI runs the beforeSubmitPrompt hook and Veilbridge answers continue:false, but the prompt is already in the run request). Start Cursor through veilbridge run (the supported path): the launcher reads the command-line prompt before launch and refuses to start if it holds a secret. Cursor has no egress proxy, because its traffic goes to a private backend protocol. The MCP-result (S06), subagent (S07) and follow-up (S10) scenarios run through the backend stand-in and are clean with Veilbridge (they leak unprotected); the @-mention (S02) is derived n/a because Cursor CLI never expands mentions client-side against the stand-in.",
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
        intro={
          <>
            Seven command-line agents are supported today. Each one gets its own hook protocol, and all of them fail
            closed. Canonical ids are <InlineCode>claude-code</InlineCode>, <InlineCode>codex</InlineCode>,{' '}
            <InlineCode>gemini-cli</InlineCode>, <InlineCode>copilot-cli</InlineCode>,{' '}
            <InlineCode>opencode</InlineCode>, <InlineCode>omp</InlineCode> and <InlineCode>cursor</InlineCode>; the
            aliases <InlineCode>claude</InlineCode>, <InlineCode>gemini</InlineCode>, <InlineCode>copilot</InlineCode>{' '}
            and <InlineCode>cursor-agent</InlineCode> resolve to them.
          </>
        }
      />

      <Callout title="User-level hooks can be switched off by the agent" tone="warning">
        Install system-wide as root with{' '}
        <InlineCode>sudo veilbridge hooks install &lt;agent&gt; --managed</InlineCode>. That holds only while the
        system folders and <InlineCode>/opt/veilbridge/managed</InlineCode> are owned by root.
      </Callout>

      <nav aria-label="Agents on this page" className="mt-6 flex flex-wrap gap-2">
        {AGENT_DETAILS.map((agent) => (
          <a
            key={agent.id}
            href={`#${agent.id}`}
            className="inline-flex items-center gap-1.5 rounded-sm border border-border bg-surface px-2 py-1 font-mono text-xs text-muted-foreground transition-colors duration-[120ms] ease-vb hover:border-border-strong hover:text-foreground"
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
            Agent id: {agent.id} · launcher: veilbridge run {agent.command}
          </p>
        </section>
      ))}

      <DocH2>The measured baseline</DocH2>
      <DocP>
        Each agent ran the same planted-secret scenarios without Veilbridge and with its hooks, in Linux Docker with
        scripted tool calls. Without protection every agent leaked on most paths; with the hooks, no planted secret got
        through in any scenario that ran, except a secret pasted into a Cursor prompt. That is a statement about these
        tests, not a guarantee.
      </DocP>
      <DocP>
        Measured versions: Claude Code 2.1.347 (baseline 2.1.346), Codex 0.177.4, Gemini CLI 0.73.0, Copilot CLI
        1.0.126, OpenCode 1.19.6 and 2.5.1, oh-my-pi 19.6.1, and Cursor CLI 2026.12.10. Counts are scenarios that ran:
        a skipped, inconclusive or derived n/a cell is not a pass. Newer agent releases were checked for install,
        doctor and hooks only.
      </DocP>

      <DocH2>What was not measured</DocH2>
      <DocUl>
        <li>
          Skill instructions are cooperative: whether each agent loads them was not tested. The hooks enforce either
          way.
        </li>
        <li>
          An agent&apos;s transcript on disk can keep what the agent saw before a hook rewrote it.{' '}
          <InlineCode>veilbridge run</InlineCode> mitigates this after the agent exits by scrubbing registered secrets
          from recent plain-text transcript files in the agent&apos;s known folders; this is at-exit cleanup only, so
          in-flight content is not prevented, and database-backed stores, files over 16 MiB and unregistered secrets
          are not covered (unreadable or unwritable paths are counted and reported).
        </li>
      </DocUl>
    </article>
  )
}
