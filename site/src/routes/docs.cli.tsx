import { createFileRoute } from '@tanstack/react-router'

import { DocH2, DocP, DocTitle, DocUl, InlineCode } from '@/components/docs-blocks'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { slugify } from '@/lib/docs'

export const Route = createFileRoute('/docs/cli')({
  component: CliReference,
  head: () => ({ meta: [{ title: 'CLI reference - Veilbridge' }, { name: 'description', content: 'Every Veilbridge command, agent ids and exit codes.' }] }),
})

const AGENTS = ['claude-code', 'codex', 'gemini-cli', 'copilot-cli', 'opencode', 'omp', 'cursor'] as const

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
      ['veilbridge status', 'Is the daemon running, and how many secrets it holds.'],
    ],
  },
  {
    title: 'Secrets',
    commands: [
      [
        'veilbridge secret add NAME',
        'Add a secret. The value is read from standard input, never from the command line, so it stays out of your shell history and the process list.',
      ],
      [
        'veilbridge secret import FILE...',
        'Read credential files (.env, .npmrc, .pypirc, AWS, Docker, Kubernetes, git, Terraform) and record their secrets.',
      ],
      ['veilbridge secret list', 'List the secrets and where each came from. Values are never shown.'],
      ['veilbridge secret remove NAME', 'Remove a secret from the vault by name.'],
      ['veilbridge discover [DIR]', 'List credential files without reading them. --include-home also looks in your home folder.'],
    ],
  },
  {
    title: 'Scanning and sanitizing',
    commands: [
      [
        'veilbridge scan [FILE]',
        'Find secrets in a file or standard input. Exits 1 if any are found, so it works in CI. --json for machine output.',
      ],
      [
        'veilbridge sanitize [FILE]',
        'Print the text with every secret replaced by a placeholder. --session NAME picks the session.',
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
      ['veilbridge hooks uninstall AGENT', 'Remove exactly the hooks it added (--managed for the system-wide ones).'],
      [
        'veilbridge hooks check AGENT',
        "Check that an agent's hooks are installed, intact and not switched off. Exits 1 if not.",
      ],
      [
        'veilbridge run AGENT [-- ARGS]',
        'Start the agent with secrets taken out of its environment, after checking its hooks, and keep checking while it runs.',
      ],
      ['veilbridge shell', 'The same for a shell, for agents Veilbridge has no hooks for.'],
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
        'Register the MCP server with an agent (all seven; mcp remove AGENT undoes it). Also takes claude-desktop and vscode.',
      ],
      [
        'veilbridge skill install AGENT',
        'Tell an agent to use the MCP tool for files that may hold credentials (a skill for Claude Code, a rule for Cursor, a marked block for the others). AGENT may also be agents or all.',
      ],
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
        'Broker exec: resolves placeholder arguments and environment for this session inside the child process only; output returns sanitized.',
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

      <DocH2>Agent ids</DocH2>
      <DocP>
        <InlineCode>AGENT</InlineCode> is one of:
      </DocP>
      <ul className="mt-3 flex flex-wrap gap-2">
        {AGENTS.map((agent) => (
          <li key={agent}>
            <InlineCode>{agent}</InlineCode>
          </li>
        ))}
      </ul>
      <DocP>
        <InlineCode>run</InlineCode> also takes the program name (<InlineCode>claude</InlineCode>,{' '}
        <InlineCode>gemini</InlineCode>, <InlineCode>copilot</InlineCode>, <InlineCode>cursor-agent</InlineCode>) or any
        other program, whose environment it scrubs but whose hooks it cannot check.{' '}
        <InlineCode>--managed</InlineCode> works for all seven agents.
      </DocP>

      <DocH2>Exit codes</DocH2>
      <DocUl>
        <li>
          <InlineCode>0</InlineCode> success.
        </li>
        <li>
          <InlineCode>1</InlineCode> scan found secrets, or hooks check / doctor found a problem.
        </li>
        <li>
          <InlineCode>2</InlineCode> any error, including run refusing to start (hooks missing, or a secret in the
          agent&apos;s arguments).
        </li>
        <li>
          <InlineCode>3</InlineCode> run stopped the agent because its hooks changed.
        </li>
      </DocUl>
    </article>
  )
}
