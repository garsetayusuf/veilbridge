import { createFileRoute } from '@tanstack/react-router'

import { DocH2, DocP, DocTitle, DocUl, InlineCode } from '@/components/docs-blocks'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { slugify } from '@/lib/docs'

export const Route = createFileRoute('/docs/cli')({
  component: CliReference,
  head: () => ({ meta: [{ title: 'CLI reference - Veilbridge' }, { name: 'description', content: 'Every Veilbridge command, agent ids and exit codes.' }] }),
})

const AGENTS = [
  { name: 'Claude Code', id: 'claude-code', aliases: 'claude' },
  { name: 'Codex', id: 'codex', aliases: 'none' },
  { name: 'Gemini CLI', id: 'gemini-cli', aliases: 'gemini' },
  { name: 'Copilot CLI', id: 'copilot-cli', aliases: 'copilot' },
  { name: 'Cursor', id: 'cursor', aliases: 'cursor-agent' },
  { name: 'OpenCode', id: 'opencode', aliases: 'none' },
  { name: 'oh-my-pi', id: 'omp', aliases: 'none' },
] as const

const GROUPS: { title: string; commands: [command: string, description: string][] }[] = [
  {
    title: 'Daemon and status',
    commands: [
      [
        'veilbridge serve daemon',
        'Run the daemon in the foreground. Stop it with Ctrl-C or SIGTERM. It also finds personal data.',
      ],
      [
        'veilbridge serve dashboard',
        'The local web console and its API, bound to 127.0.0.1 only. --port N (default 8666); --no-open keeps it from opening a browser. veilbridge run starts one per run.',
      ],
      ['veilbridge status [--json]', 'A fast, read-only snapshot: daemon, boot service, dashboard, vault counts, sessions, policy, approvals, refusals and each agent\u2019s hooks. --json prints one object (schema 1). Status reports; doctor fixes.'],
    ],
  },
  {
    title: 'Secrets',
    commands: [
      [
        'veilbridge secret add NAME [--class C]',
        'Add a secret. The value is read from standard input, never from the command line, so it stays out of your shell history and the process list. --class is use_only (default), reversible or redact.',
      ],
      [
        'veilbridge secret import FILE...',
        'Read credential files (.env, .npmrc, .pypirc, AWS, Docker, Kubernetes, git, Terraform) and record their secrets.',
      ],
      ['veilbridge secret list', 'List the secrets and where each came from. Values are never shown.'],
      ['veilbridge secret remove NAME', 'Remove a secret from the vault by name.'],
      ['veilbridge secret discover [DIR]', 'List credential files without reading them. --include-home also looks in your home folder.'],
    ],
  },
  {
    title: 'Scanning and sanitizing',
    commands: [
      [
        'veilbridge scan [FILE]',
        'Find secrets in a file or standard input. Exits 1 if any are found, so it works in CI. --json for machine output; --scope and --countries filter regional personal data. Detection is deterministic (no model, no NER): passport beside a keyword, street-address shapes and names only after an honorific or explicit label can be found, while arbitrary names and addresses in prose are not.',
      ],
      [
        'veilbridge sanitize [FILE]',
        'Print the text with every secret replaced by a placeholder. --session NAME picks the session.',
      ],
      [
        'veilbridge display [--project P] --session S [FILE]',
        'Display-only restoration: print the text with reversible session aliases shown only when the effective display policy (user + managed policy layers\u2019 restore_in_responses or the 0600 display-policy.toml) is display_only. Honors policy class overrides; secrets and redactions are never restored. Standard input by default; its output must never be fed back into agent context, and there is still no restore command for agents. The dashboard Playground\u2019s "Show reversible values" button is the same display-only path via POST /api/display {text, session} (daemon project dashboard; same auth/same-origin/CSRF rules as other writes), and Claude Code\u2019s MessageDisplay hook is the third display path.',
      ],
      [
        'veilbridge scrub [--project P] [--session S] [FILE]',
        'Replace only registered secret values (raw and known encodings: base64, hex, URL/JSON, truncated, split) with placeholders; pattern and PII detectors do not run, so ordinary text is untouched. A policy class override still applies; a broken policy falls back to the stored class. Standard input by default.',
      ],
    ],
  },
  {
    title: 'Agents, hooks and launching',
    commands: [
      [
        'veilbridge hooks install AGENT',
        'Install the hooks for an agent. Merged, idempotent, backed up once. --config-dir DIR picks another folder; --managed installs them system-wide, as root.',
      ],
      ['veilbridge hooks uninstall AGENT', 'Remove exactly the hooks it added (--managed for the system-wide ones), plus its backup and an emptied settings file; on a terminal it asks first whether to keep them.'],
      [
        'veilbridge hooks check AGENT',
        "Check that an agent's hooks are installed, intact and not switched off. Exits 1 if not.",
      ],
      [
        'veilbridge run AGENT [-- ARGS]',
        'Start the agent with secrets taken out of its environment, after checking its hooks, with a gateway, egress proxy and dashboard for the run where the agent supports them, and keep checking while it runs. After the agent exits, scrub registered secrets from recent plain-text transcript files in the agent\u2019s known folders (at-exit cleanup only; database-backed stores, files over 16 MiB and unregistered secrets are not covered). Flags shared with shell are grouped by purpose in --help: Environment (--keep, --remove, --dry-run), Protection (--strict, --allow-unprotected, --require-managed, --require-seal, --no-landlock), Services (--no-gateway, --no-dashboard, --egress-allow, --keep-daemon), Locations (--config-dir, --system-dir, --managed-dir) and Tuning (--check-secs); -h shows the everyday ones only. --strict is the same as strict = "required" for this run.',
      ],
      [
        'veilbridge shell',
        'The same for a shell, for agents Veilbridge has no hooks for. --no-gateway and --no-dashboard turn off those siblings; the egress proxy stays on except for Cursor.',
      ],
      [
        'veilbridge hook AGENT [EVENT]',
        'What an agent runs for each event. You do not call it yourself. Every refusal is appended to denials.log in the home folder (agent, event, reason by kind, never a value).',
      ],
    ],
  },
  {
    title: 'MCP and skills',
    commands: [
      [
        'veilbridge mcp install AGENT',
        'Register the MCP server with an agent (all seven). Also takes claude-desktop and vscode, whose apps are unmeasured.',
      ],
      ['veilbridge mcp remove AGENT', 'Remove the MCP registration from an agent\u2019s file, leaving everything else in it as it was (no empty maps).'],
      [
        'veilbridge skill install AGENT',
        'Tell an agent to use the MCP tool for files that may hold credentials (a skill for Claude Code, a rule for Cursor, a marked block for the others). AGENT may also be agents or all.',
      ],
      ['veilbridge skill remove AGENT', 'Remove those standing instructions (AGENT may also be agents or all).'],
      ['veilbridge serve mcp', 'The MCP server itself: read_file, list_secrets and exec. The agent starts it.'],
    ],
  },
  {
    title: 'Gateway, broker and egress',
    commands: [
      [
        'veilbridge serve gateway [--port N] [--upstream-anthropic URL] [--upstream-openai URL] [--upstream-google URL]',
        'The provider gateway itself. veilbridge run starts one per run and points the agent at it.',
      ],
      [
        'veilbridge exec [--session S] [--env NAME=VALUE]... -- CMD...',
        'Broker exec: resolves placeholder arguments and environment for this session inside the child process only; output returns sanitized. Under mode = "human_only" an exec that references a session alias queues an approval request and waits up to VEILBRIDGE_APPROVAL_TIMEOUT_SECS (default 120 s); timeout, deny or expiry runs nothing.',
      ],
      [
        'veilbridge approvals list|approve ID|deny ID',
        'List human_only restore requests and decide them. Views show the command as submitted (normally placeholders) and environment variable names only, never secret values; requests survive a daemon restart in a private file, TTL 600 s, max 64, single-use, and bound to the exact project/session/cwd/argv/env. The dashboard Approvals page (/approvals) uses GET /api/approvals and POST /api/approvals/decide {id, approve} under the same auth/CSRF rules as other writes.',
      ],
      [
        'veilbridge serve egress [--port N] [--allow HOST]...',
        'The egress proxy itself. veilbridge run starts one per run.',
      ],
    ],
  },
  {
    title: 'Service and diagnostics',
    commands: [
      [
        'veilbridge doctor',
        "Check the whole setup: home folder permissions, daemon, boot service and every agent's hooks, with the command that fixes each problem. Exits 1 on a failure.",
      ],
      [
        'veilbridge service install|uninstall|status',
        'Start the daemon at login or boot: a systemd user service on Linux, a launchd agent on macOS.',
      ],
      [
        'veilbridge dashboard reset-password',
        'Reset the dashboard account password. The new password is read twice from standard input, never from the command line.',
      ],
      [
        'veilbridge update [--check] [--version TAG] [--base-url URL] [--dest PATH] [--restart]',
        'Replace this program with a published GitHub release binary, verified against the release\u2019s SHASUMS256.txt, without reinstalling through install.sh. Linux only (x86_64/aarch64). --check downloads and verifies the release, prints the available version and changes nothing; --version pins a tag (pre-releases must be named; VEILBRIDGE_VERSION is honored when absent); --base-url (or VEILBRIDGE_BASE_URL) selects a mirror; --dest PATH installs elsewhere (it compares against the destination\u2019s own version when that holds a runnable binary). The new binary is proven to run in place before the old one is dropped, so a bad release is rolled back; --restart restarts the installed daemon service after updating. A running daemon or dashboard keeps the old version until it is restarted.',
      ],
    ],
  },
]

function CliReference() {
  return (
    <article>
      <DocTitle
        title="CLI reference"
        intro={
          <>
            Every command is <InlineCode>veilbridge &lt;command&gt; [--home DIR]</InlineCode>.{' '}
            <InlineCode>--home DIR</InlineCode> (or <InlineCode>$VEILBRIDGE_HOME</InlineCode>, default{' '}
            <InlineCode>~/.veilbridge</InlineCode>) is where the daemon keeps its key, vault and socket.
          </>
        }
      />

      {GROUPS.map((group) => {
        const groupId = slugify(group.title)
        return (
          <section key={group.title} aria-labelledby={groupId}>
            <DocH2 id={groupId}>{group.title}</DocH2>
          <Table containerLabel="CLI commands" className="mt-4 min-w-[640px]">
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead className="text-xs font-medium uppercase tracking-[0.04em] text-muted-foreground sm:w-[320px]">
                  Command
                </TableHead>
                <TableHead className="text-xs font-medium uppercase tracking-[0.04em] text-muted-foreground">
                  What it does
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {group.commands.map(([command, description]) => (
                <TableRow key={command}>
                  <TableCell className="whitespace-normal break-words font-mono text-[13px] leading-5 text-foreground">
                    {command}
                  </TableCell>
                  <TableCell className="whitespace-normal text-sm leading-[22px] text-muted-foreground">
                    {description}
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </section>
        )
      })}

      <DocH2>Supported agents and aliases</DocH2>
      <DocP>
        <InlineCode>run</InlineCode>, <InlineCode>hooks</InlineCode>, <InlineCode>mcp</InlineCode> and{' '}
        <InlineCode>skill</InlineCode> share one resolver, so an alias means the same agent in all of them (the
        resolved name is printed when an alias is used).
      </DocP>
      <Table containerLabel="Supported agents" className="mt-4 min-w-[420px]">
        <TableHeader>
          <TableRow className="hover:bg-transparent">
            <TableHead className="text-xs font-medium uppercase tracking-[0.04em] text-muted-foreground">
              Agent
            </TableHead>
            <TableHead className="text-xs font-medium uppercase tracking-[0.04em] text-muted-foreground">
              Canonical id
            </TableHead>
            <TableHead className="text-xs font-medium uppercase tracking-[0.04em] text-muted-foreground">
              Aliases
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {AGENTS.map((agent) => (
            <TableRow key={agent.id}>
              <TableCell className="whitespace-normal text-sm text-foreground">{agent.name}</TableCell>
              <TableCell className="whitespace-normal font-mono text-[13px] text-muted-foreground">
                {agent.id}
              </TableCell>
              <TableCell className="whitespace-normal font-mono text-[13px] text-muted-foreground">
                {agent.aliases}
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
      <DocP>
        <InlineCode>mcp install</InlineCode> and <InlineCode>mcp remove</InlineCode> also take{' '}
        <InlineCode>claude-desktop</InlineCode> and <InlineCode>vscode</InlineCode>;{' '}
        <InlineCode>skill install</InlineCode> and <InlineCode>skill remove</InlineCode> also take{' '}
        <InlineCode>agents</InlineCode> (the shared <InlineCode>~/.agents</InlineCode> folder) and{' '}
        <InlineCode>all</InlineCode>. <InlineCode>run</InlineCode> also takes any other program, whose environment it
        scrubs but whose hooks it cannot check. <InlineCode>--managed</InlineCode> works for all seven agents.
      </DocP>

      <DocH2>Exit codes</DocH2>
      <DocP>Every command ends by saying what happened, and scripts can branch on it:</DocP>
      <DocUl>
        <li>
          <InlineCode>0</InlineCode>: it worked.
        </li>
        <li>
          <InlineCode>1</InlineCode>: it worked but found something. scan found secrets, or hooks check / doctor found
          a problem to fix.
        </li>
        <li>
          <InlineCode>2</InlineCode>: it did not work. Bad input, the daemon is not running, or run refused to start
          (hooks missing, or a secret in the agent&apos;s arguments). The message on stderr names the cause.
        </li>
        <li>
          <InlineCode>3</InlineCode>: run stopped the agent on purpose, because its hooks changed while it ran.
        </li>
      </DocUl>
      <DocP>
        <InlineCode>veilbridge hook</InlineCode> is not for humans: it answers in each agent&apos;s own protocol, an
        allow or a block (a JSON decision or exit 2, depending on the agent).
      </DocP>
    </article>
  )
}
