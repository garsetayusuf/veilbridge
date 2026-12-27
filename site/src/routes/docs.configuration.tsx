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
        intro="Where Veilbridge keeps its state, how hooks are installed, what the launcher does to an agent's environment, and how policy, approvals, updates and status work."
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
          skip it) and the egress proxy (Cursor gets neither): <InlineCode>HTTP_PROXY</InlineCode> and{' '}
          <InlineCode>HTTPS_PROXY</InlineCode> point at the proxy (localhost exempt).{' '}
          <InlineCode>--no-gateway</InlineCode> and <InlineCode>--egress-allow HOST</InlineCode> change that; the egress proxy
          and the gateway chain to an <InlineCode>http://</InlineCode> proxy from <InlineCode>HTTPS_PROXY</InlineCode>/
          <InlineCode>HTTP_PROXY</InlineCode> when one is set (<InlineCode>NO_PROXY</InlineCode> respected; the egress proxy
          does not support SOCKS or proxy authentication).
        </li>
        <li>
          On Linux, Landlock file sealing makes the daemon&apos;s key, vault and policy files unreadable to the
          launched agent; <InlineCode>--require-seal</InlineCode> refuses to start when file sealing is unavailable.{' '}
          <InlineCode>--no-landlock</InlineCode> turns it off.
        </li>
        <li>
          <InlineCode>VEILBRIDGE_APPROVAL_TIMEOUT_SECS</InlineCode> sets how long CLI or MCP{' '}
          <InlineCode>exec</InlineCode> waits for a <InlineCode>human_only</InlineCode> approval decision (default
          120 s); timeout, deny or expiry runs nothing.
        </li>
        <li>
          After the agent exits, the launcher scrubs registered secrets from recent plain-text transcript files in
          that agent&apos;s known folders (at-exit only; see Transcript scrubbing).
        </li>
        <li>
          <InlineCode>veilbridge shell</InlineCode> does the same scrubbing for a shell, for agents that have no
          hooks.
        </li>
      </DocUl>

      <DocH2 id="transcript-scrubbing">Transcript scrubbing</DocH2>
      <DocP>
        <InlineCode>veilbridge scrub [--project P] [--session S] [FILE]</InlineCode> (standard input by default)
        replaces only registered secret values — raw and known encodings (base64, hex, URL/JSON, truncated, split) —
        with placeholders. Pattern and PII detectors do not run, so ordinary text is untouched. A policy class
        override still applies, and a broken policy falls back to the stored class so a scrub never leaves a value
        behind.
      </DocP>
      <DocP>
        <InlineCode>veilbridge run</InlineCode> does the same after the agent exits: in each agent&apos;s known
        plain-text transcript folders it rewrites regular UTF-8 files (≤16 MiB, depth ≤8, symlinks skipped, atomic
        rewrite preserving permissions) modified during the run (2 s timestamp slack) with the run&apos;s
        project/session, and prints how many occurrences/files were scrubbed or the error count. It never fails the
        launch. Folders scanned only if they exist:
      </DocP>
      <DocUl>
        <li>
          Claude Code: <InlineCode>~/.claude/projects</InlineCode>, <InlineCode>~/.claude/sessions</InlineCode>
        </li>
        <li>
          Codex: <InlineCode>~/.codex/sessions</InlineCode>, <InlineCode>~/.codex/archived_sessions</InlineCode>
        </li>
        <li>
          Gemini CLI: <InlineCode>~/.gemini/tmp</InlineCode>, <InlineCode>~/.gemini/sessions</InlineCode>
        </li>
        <li>
          Cursor: <InlineCode>~/.cursor/projects</InlineCode>
        </li>
        <li>
          Copilot CLI: <InlineCode>~/.copilot/session-state</InlineCode>,{' '}
          <InlineCode>~/.copilot/logs</InlineCode>, <InlineCode>~/.copilot/history</InlineCode>
        </li>
        <li>
          OpenCode: <InlineCode>~/.local/share/opencode/storage</InlineCode>,{' '}
          <InlineCode>~/.local/share/opencode/session</InlineCode>
        </li>
        <li>
          oh-my-pi: <InlineCode>~/.omp/agent/sessions</InlineCode>, <InlineCode>~/.omp/sessions</InlineCode>,{' '}
          <InlineCode>~/.omp/agent/history</InlineCode>
        </li>
      </DocUl>
      <DocP>
        Limits: this is at-exit cleanup only, so in-flight content is not prevented. Database-backed stores, files
        over 16 MiB and unregistered secrets are not covered, and paths that cannot be read or rewritten are counted
        and reported.
      </DocP>

      <DocH2>Display-only restoration</DocH2>
      <DocP>
        The display policy is your own file, <InlineCode>~/.veilbridge/display-policy.toml</InlineCode> (mode 0600),
        toggled from the dashboard&apos;s Policies page. It is read from the daemon home, not from a project: a
        project folder is agent-writable, so a <InlineCode>.veilbridge.toml</InlineCode> there cannot opt itself in.
        If <InlineCode>policy.toml</InlineCode> or a managed policy file sets <InlineCode>restore_in_responses</InlineCode>{' '}
        explicitly, that value wins and the dashboard switch becomes read-only; the effective display policy is{' '}
        <InlineCode>display_only</InlineCode> only when one of those layers says so or, when no layer sets it, the
        0600 file does (a missing, invalid or not-private file means <InlineCode>never</InlineCode>).
      </DocP>
      <DocP>
        When it is on, display-only restoration has three paths: Claude Code&apos;s MessageDisplay hook,{' '}
        <InlineCode>veilbridge display [--project P] --session S [FILE]</InlineCode> (standard input by default), and
        the dashboard Playground&apos;s &quot;Show reversible values&quot; button (which posts{' '}
        <InlineCode>{'{text, session}'}</InlineCode> to <InlineCode>POST /api/display</InlineCode> and shows{' '}
        <InlineCode>{'{text, restored}'}</InlineCode> under daemon project <InlineCode>dashboard</InlineCode>, with
        the same auth, same-origin and CSRF rules as other writes). All three may show reversible session aliases on
        your screen; policy class overrides are honored. It is display-only: the model never receives the originals,
        secrets and redactions are never restored, and display output must never be fed back into agent context.
        There is still no restore command for agents, and the Sessions page remains metadata only (no conversation
        reveal from stored sessions).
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
          <InlineCode>*</InlineCode> matches any run of characters. When the class of a value already tokenized in the
          vault changes, sanitizing that value again reclassifies the stored token in place (re-sealed under the new
          class, old session aliases cleared), so placeholders, broker and display all follow the policy layer (
          <InlineCode>use_only</InlineCode> ↔ <InlineCode>reversible</InlineCode>). A{' '}
          <InlineCode>redact</InlineCode> override still returns a redaction marker and the broker and display honor
          it; revoked tokens stay redacted.
        </li>
        <li>
          <InlineCode>mode = &quot;human_only&quot;</InlineCode>: asks for approval instead of restoring aliases
          automatically (see Approvals below).
        </li>
        <li>
          <InlineCode>restore_in_responses</InlineCode>: when set explicitly by a policy layer, controls screen
          restoration and wins over <InlineCode>display-policy.toml</InlineCode>.
        </li>
        <li>
          <InlineCode>strict</InlineCode>: <InlineCode>off</InlineCode> leaves the launcher flags alone;{' '}
          <InlineCode>preferred</InlineCode> warns when hooks are user-level or file sealing is unavailable;{' '}
          <InlineCode>required</InlineCode> demands managed hooks and a gateway-mediated file-sealed run, refusing{' '}
          <InlineCode>--allow-unprotected</InlineCode>, <InlineCode>--no-landlock</InlineCode> and targets with no
          gateway (including Cursor).
        </li>
      </DocUl>
      <DocP>
        Any policy error makes the launcher (every agent, Cursor included), gateway, egress proxy and daemon
        sanitization refuse to run (fail closed). A file that cannot be read, parsed or validated is reported by file
        and key, and its entries must not be trusted.
      </DocP>

      <DocH2>Approvals</DocH2>
      <DocP>
        Under <InlineCode>mode = &quot;human_only&quot;</InlineCode>, a broker <InlineCode>exec</InlineCode> that
        references a session alias answers <InlineCode>approval_required</InlineCode> with an approval id and queues a
        pending request instead of restoring the value. Requests are kept in a private{' '}
        <InlineCode>approvals.json</InlineCode> in the daemon home (0600, sealed from a launched agent, best effort),
        so they survive a daemon restart; they expire after 10 minutes (TTL 600 s), are capped at 64, are single-use
        and are bound to the exact project/session/cwd/argv/env. Commands that reference no alias still run.
      </DocP>
      <DocP>
        Approval views never expose secret values: the command is shown as submitted (normally placeholders) and
        environment variable names only. Decide a request with <InlineCode>veilbridge approvals list</InlineCode>,{' '}
        <InlineCode>veilbridge approvals approve ID</InlineCode> or{' '}
        <InlineCode>veilbridge approvals deny ID</InlineCode>;{' '}
        <InlineCode>veilbridge exec</InlineCode> polls for a decision up to{' '}
        <InlineCode>VEILBRIDGE_APPROVAL_TIMEOUT_SECS</InlineCode> (default 120 s) and prints the request and approve
        instructions. The dashboard&apos;s Approvals page (<InlineCode>/approvals</InlineCode>) lists pending and
        decided requests with Approve/Deny for pending rows, backed by <InlineCode>GET /api/approvals</InlineCode> and{' '}
        <InlineCode>POST /api/approvals/decide</InlineCode> <InlineCode>{'{id, approve}'}</InlineCode> under the same
        auth, same-origin and CSRF rules as other writes. MCP <InlineCode>exec</InlineCode> polls the same queue and
        retries the approved command once. Timeout, deny or expiry runs nothing (fail closed).
      </DocP>

      <DocH2>Updating</DocH2>
      <DocP>
        <InlineCode>veilbridge update</InlineCode> replaces an installed binary with a published release,
        checksum-verified against the release&apos;s <InlineCode>SHASUMS256.txt</InlineCode>, without rerunning the
        installer. The published binaries are Linux x86_64 and aarch64; on macOS build from source instead
        (<InlineCode>cargo build --release -p veilbridge</InlineCode>).
      </DocP>
      <DocUl>
        <li>
          <InlineCode>--check</InlineCode> downloads and verifies the release, prints the available version and
          changes nothing; without it, a release that is already the running version is not reinstalled.
        </li>
        <li>
          <InlineCode>--version TAG</InlineCode> pins a release (pre-releases must be named;{' '}
          <InlineCode>VEILBRIDGE_VERSION</InlineCode> is honored when the flag is absent),{' '}
          <InlineCode>--base-url URL</InlineCode> (or <InlineCode>VEILBRIDGE_BASE_URL</InlineCode>) selects a mirror,
          and <InlineCode>--dest PATH</InlineCode> installs elsewhere instead of replacing the running binary (it
          compares against the destination&apos;s own version when that holds a runnable binary).
        </li>
        <li>
          The new binary is proven to run in place before the old one is dropped, so a bad release is rolled back;{' '}
          <InlineCode>--restart</InlineCode> restarts the installed daemon service after updating.
        </li>
        <li>A running daemon or dashboard keeps the old version until it is restarted.</li>
      </DocUl>
      <DocP>
        A write to a folder you cannot write to fails with a hint to run with sudo or use{' '}
        <InlineCode>install.sh</InlineCode>.
      </DocP>

      <DocH2>Status and diagnostics</DocH2>
      <DocP>
        <InlineCode>veilbridge status</InlineCode> prints a fast, read-only snapshot: daemon state, version and
        uptime; the boot service; the dashboard on port 8666; vault counts; active sessions; policy mode, strictness
        and error state; pending <InlineCode>human_only</InlineCode> approvals; refusals by kind for the last 24
        hours; and each agent&apos;s hook state and scope. <InlineCode>--json</InlineCode> prints one object with{' '}
        <InlineCode>&quot;schema&quot;: 1</InlineCode>; unknown values are null. It exits 0 when the daemon answers
        and 2 when it does not, and it never starts, stops or repairs anything or checks for updates.
      </DocP>
      <DocP>
        <InlineCode>veilbridge doctor</InlineCode> is the diagnose-and-fix command: it checks the home folder&apos;s
        permissions, the daemon, the boot service and every agent&apos;s hooks, and prints the command that fixes
        each problem. It exits 1 on a failure.
      </DocP>
    </article>
  )
}
