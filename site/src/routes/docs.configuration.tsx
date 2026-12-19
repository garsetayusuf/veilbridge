import { createFileRoute } from '@tanstack/react-router'

import { Callout, CommandBlock, DocH2, DocP, DocTitle, DocUl, InlineCode } from '@/components/docs-blocks'

export const Route = createFileRoute('/docs/configuration')({
  component: ConfigurationPage,
  head: () => ({ meta: [{ title: 'Configuration - Veilbridge' }, { name: 'description', content: 'Home directory, hook installs, MCP and skills, environment.' }] }),
})

function ConfigurationPage() {
  return (
    <article>
      <DocTitle
        title="Configuration"
        intro="Where Veilbridge keeps its state, how hooks are installed, and what the launcher does to an agent's environment."
      />

      <DocH2>Home directory</DocH2>
      <DocP>
        Every command is <InlineCode>veilbridge &lt;command&gt; [--home DIR]</InlineCode>.{' '}
        <InlineCode>--home</InlineCode>, or <InlineCode>$VEILBRIDGE_HOME</InlineCode>, defaults to{' '}
        <InlineCode>~/.veilbridge</InlineCode> and is where the daemon keeps its key, vault and socket.
      </DocP>
      <CommandBlock command={'export VEILBRIDGE_HOME=/tmp/vb\nveilbridge status'} />
      <DocP>
        The daemon and the commands must share that folder: they talk over a Unix socket inside it, so they have to
        run in the same container or shell session. The root key is a file there, owner-only, not in the OS keychain,
        which also means any process running as you can use the daemon.
      </DocP>

      <DocH2>Hook installs: user-level and managed</DocH2>
      <DocP>
        By default the hooks live in the agent&apos;s own settings in your folder:
      </DocP>
      <CommandBlock command="veilbridge hooks install claude-code" />
      <DocP>
        The install is merged and idempotent, and the original file is backed up once.{' '}
        <InlineCode>--config-dir DIR</InlineCode> picks another folder. But a coding agent runs as you, so it can
        switch user-level hooks off.
      </DocP>
      <DocP>For a setup the agent cannot undo, install them system-wide as root:</DocP>
      <CommandBlock command="sudo veilbridge hooks install claude-code --managed" />
      <DocP>
        Managed hooks are declared where the agent reads system policy, so no user, project or command-line setting
        overrides them. That holds only while the system folders and <InlineCode>/opt/veilbridge/managed</InlineCode>{' '}
        are owned by root; the installer refuses a managed folder other users can write.
      </DocP>
      <DocUl>
        <li>Where each agent reads the managed layer differs: a settings drop-in for Claude Code, requirements.toml for Codex, a system settings file for Gemini CLI, a policy hook file for Copilot CLI, enterprise hooks.json for Cursor, a root-owned plugin in /etc/opencode, and a root-owned wrapper on PATH for oh-my-pi.</li>
        <li>
          <InlineCode>veilbridge hooks uninstall AGENT</InlineCode> removes exactly what was installed (
          <InlineCode>--managed</InlineCode> for the system-wide ones);{' '}
          <InlineCode>veilbridge hooks check AGENT</InlineCode> exits 1 if the hooks are missing, changed or switched
          off.
        </li>
      </DocUl>
      <Callout title="oh-my-pi's managed layer is a wrapper" tone="info">
        Running the real <InlineCode>omp</InlineCode> by its full path skips the wrapper;{' '}
        <InlineCode>veilbridge run omp</InlineCode> is the way to be sure.
      </Callout>

      <DocH2>MCP and skill registration</DocH2>
      <DocP>
        <InlineCode>veilbridge mcp install AGENT</InlineCode> registers <InlineCode>veilbridge serve mcp</InlineCode>{' '}
        in the file each agent reads for MCP servers (<InlineCode>mcp remove AGENT</InlineCode> undoes it). It works
        for all seven agents, and also takes <InlineCode>claude-desktop</InlineCode> and{' '}
        <InlineCode>vscode</InlineCode>, whose apps are unmeasured. The server exposes three tools:
      </DocP>
      <DocUl>
        <li>
          <InlineCode>read_file</InlineCode> returns a file with every secret replaced by a placeholder.
        </li>
        <li>
          <InlineCode>list_secrets</InlineCode> lists names and sources, never values.
        </li>
        <li>
          <InlineCode>exec</InlineCode> runs a command with placeholder arguments restored only inside that command,
          with its output sanitized on the way back.
        </li>
      </DocUl>
      <DocP>
        <InlineCode>veilbridge skill install AGENT</InlineCode> is optional and cooperative: it writes standing
        instructions telling the agent to use that tool for files that may hold credentials. The hooks enforce either
        way; the skill just saves wasted turns. Instructions go to{' '}
        <InlineCode>~/.claude/skills/veilbridge/SKILL.md</InlineCode> for Claude Code,{' '}
        <InlineCode>rules/veilbridge.mdc</InlineCode> for Cursor, and a marked block in the instructions file of the
        others: <InlineCode>AGENTS.md</InlineCode> for Codex, OpenCode and oh-my-pi,{' '}
        <InlineCode>GEMINI.md</InlineCode> for Gemini CLI and{' '}
        <InlineCode>copilot-instructions.md</InlineCode> for Copilot CLI. Whether each agent loads them was not
        tested.
      </DocP>

      <DocH2>Environment the launcher handles</DocH2>
      <DocP>
        <InlineCode>veilbridge run AGENT</InlineCode> scrubs the environment before starting the agent. Every
        variable whose name and value look like a credential, or whose value is a known or recognizable secret, is
        registered with the daemon and replaced by a placeholder such as <InlineCode>&lt;S1&gt;</InlineCode>.
      </DocP>
      <DocUl>
        <li>
          <InlineCode>--remove</InlineCode> drops those variables instead of replacing them;{' '}
          <InlineCode>--keep NAME</InlineCode> adds one to keep; <InlineCode>--dry-run</InlineCode> lists what would
          be scrubbed, by name and never by value.
        </li>
        <li>
          The agent&apos;s own provider credentials (for example <InlineCode>ANTHROPIC_*</InlineCode> for Claude Code)
          are left alone, because it cannot reach its model without them.
        </li>
        <li>
          The run also starts the gateway (for agents whose provider can be pointed at it; Cursor and non-BYOK Copilot
          skip it) and the egress proxy: <InlineCode>HTTP_PROXY</InlineCode> and{' '}
          <InlineCode>HTTPS_PROXY</InlineCode> point at the proxy (localhost exempt).{' '}
          <InlineCode>--no-gateway</InlineCode> and <InlineCode>--egress-allow HOST</InlineCode> change that; the egress proxy
          and the gateway chain to an <InlineCode>http://</InlineCode> proxy from <InlineCode>HTTPS_PROXY</InlineCode>/
          <InlineCode>HTTP_PROXY</InlineCode> when one is set (<InlineCode>NO_PROXY</InlineCode> respected; the egress proxy
          does not support SOCKS or proxy authentication).
        </li>
        <li>
          On Linux the sealed run enters a loopback-only user + network namespace whose gateway and egress-proxy ports
          are bridged through private Unix sockets, so TCP, UDP, DNS, QUIC and ICMP have no route out.{' '}
          <InlineCode>--net-allow PORT</InlineCode> adds a host-loopback forwarder for a local service;{' '}
          <InlineCode>--no-net-seal</InlineCode> opts out. Where user namespaces are restricted it falls back to
          Landlock ABI 4+ TCP port pinning (port-scoped; no UDP/DNS), and <InlineCode>--require-seal</InlineCode>{' '}
          refuses when neither works. Host Unix sockets (for example a container runtime socket) remain reachable.
        </li>
        <li>
          <InlineCode>veilbridge shell</InlineCode> does the same scrubbing for a shell, for agents that have no
          hooks.
        </li>
      </DocUl>

      <DocH2>Display-only restoration</DocH2>
      <DocP>
        The display policy is your own file, <InlineCode>~/.veilbridge/display-policy.toml</InlineCode> (mode 0600),
        toggled from the dashboard&apos;s Policies page. It is read from the daemon home, not from a project: a
        project folder is agent-writable, so a <InlineCode>.veilbridge.toml</InlineCode> there cannot opt itself in.
        If <InlineCode>policy.toml</InlineCode> or a managed policy file sets <InlineCode>restore_in_responses</InlineCode>{' '}
        explicitly, that value wins and the dashboard switch becomes read-only.
      </DocP>
      <DocP>
        When it is on, Claude Code&apos;s MessageDisplay hook may show reversible values on your screen. It is
        display-only: the model never receives the originals, secrets and redactions are never restored, and there is
        no restore command on purpose.
      </DocP>

      <DocH2>Policy layers</DocH2>
      <DocP>
        Separately from the display policy, the daemon merges three policy layers for a project, lowest precedence
        first:
      </DocP>
      <DocUl>
        <li>
          project: <InlineCode>&lt;project&gt;/.veilbridge.toml</InlineCode>, committed and agent-writable;
        </li>
        <li>
          user: <InlineCode>&lt;daemon home&gt;/policy.toml</InlineCode>;
        </li>
        <li>
          managed: <InlineCode>/etc/veilbridge/policy.d/*.toml</InlineCode>, root-owned, sorted with later files
          winning.
        </li>
      </DocUl>
      <DocP>
        The highest layer that defines a key wins, and a key set by the managed layer is locked. Every key is
        enforced from the user and managed layers only; the project file is agent-writable and never enforced as a
        control:
      </DocP>
      <DocUl>
        <li>
          <InlineCode>egress_allow</InlineCode>: a non-empty list replaces the agent&apos;s default egress hosts (plus{' '}
          <InlineCode>--egress-allow</InlineCode>, loopback and a bring-your-own-key host).
        </li>
        <li>
          <InlineCode>providers_allow</InlineCode>: a non-empty list restricts the gateway to those provider routes.
        </li>
        <li>
          <InlineCode>classes.&lt;name&gt;</InlineCode>: overrides the value class during sanitization. Names are vault
          entity types (<InlineCode>DATABASE_URL</InlineCode>, <InlineCode>pii_email</InlineCode>, ...) and{' '}
          <InlineCode>*</InlineCode> matches any run of characters. A <InlineCode>redact</InlineCode> override wins even
          for a value tokenized earlier; the broker and display path honor the effective class.
        </li>
        <li>
          <InlineCode>mode = &quot;human_only&quot;</InlineCode>: the broker refuses automatic restoration of aliases
          (<InlineCode>not_permitted</InlineCode>); commands that reference no alias still run.
        </li>
        <li>
          <InlineCode>restore_in_responses</InlineCode>: when set explicitly by a policy layer, controls screen
          restoration and wins over <InlineCode>display-policy.toml</InlineCode>.
        </li>
        <li>
          <InlineCode>strict</InlineCode>: <InlineCode>off</InlineCode> leaves the launcher flags alone;{' '}
          <InlineCode>preferred</InlineCode> warns when hooks are user-level or sealing is unavailable;{' '}
          <InlineCode>required</InlineCode> demands managed hooks and a gateway-mediated sealed run, refusing{' '}
          <InlineCode>--allow-unprotected</InlineCode>, <InlineCode>--no-landlock</InlineCode>,{' '}
          <InlineCode>--no-net-seal</InlineCode> and targets with no gateway (including Cursor).
        </li>
      </DocUl>
      <DocP>
        Any policy error makes the launcher (every agent, Cursor included), gateway, egress proxy and daemon
        sanitization refuse to run (fail closed). A file that cannot be read, parsed or validated is reported by file
        and key, and its entries must not be trusted.
      </DocP>
    </article>
  )
}
