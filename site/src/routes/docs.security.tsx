import { createFileRoute } from '@tanstack/react-router'

import { Callout, DocH2, DocP, DocTitle, DocUl, InlineCode } from '@/components/docs-blocks'
import { FlowStrip } from '@/components/flow-strip'

export const Route = createFileRoute('/docs/security')({
  component: SecurityPage,
  head: () => ({ meta: [{ title: 'Security - Veilbridge' }, { name: 'description', content: "How Veilbridge's boundary works and what it does not cover." }] }),
})

function SecurityPage() {
  return (
    <article>
      <DocTitle
        title="Security"
        intro="What Veilbridge checks, what it fails closed on, and what it does not cover yet."
      />

      <div className="mt-6">
        <FlowStrip />
      </div>

      <DocH2>The boundary</DocH2>
      <DocUl>
        <li>
          <span className="font-medium text-foreground">Daemon and vault.</span> A local daemon holds your secrets in
          an encrypted token store with per-session placeholders, revocation and key rotation. Its root key is a file
          in the home folder, owner-only, not in the OS keychain.
        </li>
        <li>
          <span className="font-medium text-foreground">Hooks.</span> Each agent asks before sending: a prompt, a
          mentioned file or a tool call that holds a secret is stopped; a tool result is rewritten to a placeholder
          such as <InlineCode>&lt;S1&gt;</InlineCode>. They fail closed: daemon down, unreadable event, or 8 seconds
          without an answer all mean block.
        </li>
        <li>
          <span className="font-medium text-foreground">Placeholders.</span> The model sees <InlineCode>&lt;S1&gt;</InlineCode>,
          never the value. Originals are not restored into model responses.
        </li>
        <li>
          <span className="font-medium text-foreground">Launcher.</span> <InlineCode>veilbridge run</InlineCode> checks
          the hooks, starts the daemon, scrubs the agent&apos;s environment, and keeps re-checking the hooks while the
          agent runs. On Linux it also seals the key and vault from the agent&apos;s process tree with Landlock.
        </li>
        <li>
          <span className="font-medium text-foreground">Broker.</span> <InlineCode>veilbridge exec</InlineCode> resolves
          placeholders only inside one child command, and sanitizes its output on the way back.
        </li>
        <li>
          <span className="font-medium text-foreground">Gateway.</span> A local provider gateway sanitizes whole model
          requests for the Anthropic, OpenAI and Gemini wire formats, then residual-scans the body and blocks it if
          anything secret-shaped remains. The agent&apos;s own provider credential passes through unchanged; the
          gateway never logs or stores it.
        </li>
        <li>
          <span className="font-medium text-foreground">Egress proxy.</span> Non-allowlisted hosts are denied and
          plain-HTTP request bodies are scanned before forwarding.
        </li>
        <li>
          <span className="font-medium text-foreground">Display-only restoration.</span> Three display paths exist:
          Claude Code&apos;s <InlineCode>MessageDisplay</InlineCode> hook, the display-only{' '}
          <InlineCode>veilbridge display</InlineCode> command, and the dashboard Playground&apos;s &quot;Show
          reversible values&quot; button (<InlineCode>POST /api/display</InlineCode> <InlineCode>{'{text, session}'}</InlineCode>{' '}
          under the same auth, same-origin and CSRF rules as other writes). They may show reversible session aliases
          on your screen only when the effective display policy (user + managed policy layers&apos;{' '}
          <InlineCode>restore_in_responses</InlineCode> or the 0600 <InlineCode>display-policy.toml</InlineCode>) is{' '}
          <InlineCode>display_only</InlineCode>. Policy class overrides are honored, secrets and redactions are never
          restored, and display output must never be fed back into agent context.
        </li>
        <li>
          <span className="font-medium text-foreground">Transcript cleanup.</span> After an agent exits,{' '}
          <InlineCode>veilbridge run</InlineCode> scrubs registered secret values (raw and known encodings) from
          recent plain-text transcript files in the agent&apos;s known folders; <InlineCode>veilbridge scrub</InlineCode>{' '}
          does the same for one file or standard input. This is a mitigation, not prevention: it runs at exit only.
        </li>
      </DocUl>

      <DocH2>What it does not cover</DocH2>
      <DocP>These are the limits as stated by the project, not a complete threat model.</DocP>
      <DocUl>
        <li>
          <span className="font-medium text-foreground">Network control is proxy- and rule-based, not OS-level.</span>{' '}
          <InlineCode>veilbridge run</InlineCode> starts an egress proxy that denies non-allowlisted hosts and scans
          plain-HTTP bodies, and hooks deny a shell command that visibly posts a credential file. A process that
          ignores proxy environment variables, connects by a raw IP or tunnels DNS bypasses the proxy, and an upload
          hidden in a script file or another interpreter is not caught by the shell rule. Cursor cannot use the
          gateway or the egress wiring at all.
        </li>
        <li>
          <span className="font-medium text-foreground">Desktop apps, macOS and Windows are untested.</span> Only the
          command-line agents on Linux have been measured; the code builds for Windows but the daemon and hooks do not
          run there yet.
        </li>
        <li>
          <span className="font-medium text-foreground">User-level hooks can be switched off by the agent.</span> A
          system-wide (<InlineCode>--managed</InlineCode>) install prevents that where the agent has a system layer and
          root owns the folders.
        </li>
        <li>
          <span className="font-medium text-foreground">Only registered or recognizable secrets.</span> A secret the
          daemon has never seen, and that looks like nothing in particular, may pass.
        </li>
        <li>
          <span className="font-medium text-foreground">Detection is deterministic and has no open-vocabulary NER.</span>{' '}
          Personal data covers checksummed/fixed-shape kinds (emails, cards, IBANs, phones, public IPs, Bitcoin
          addresses, 30 regions&apos; identity numbers) plus three deterministic heuristics: passport (only beside a
          passport keyword), street address, and a name only after an honorific or an explicit name label. Those
          heuristics can false-positive (a name label can flag code like <InlineCode>first_name: String</InlineCode>,
          the address rule can match capitalized prose, the passport rule can match a date after the keyword).
          Open-vocabulary free-text entity recognition (arbitrary names and addresses in prose) is not built and was
          explicitly skipped for this release; no NER is claimed.
        </li>
        <li>
          <span className="font-medium text-foreground">Policy limits.</span> Every key is enforced from the user and
          managed layers only; a project <InlineCode>.veilbridge.toml</InlineCode> is agent-writable and never
          enforced. <InlineCode>mode = human_only</InlineCode> approvals expire, and{' '}
          <InlineCode>strict = required</InlineCode> refuses gateway-less targets such as Cursor. A policy file that
          cannot be read or parsed is an error and none of its keys are applied; treat the read model as untrusted
          when any error is present.
        </li>
        <li>
          <span className="font-medium text-foreground">Agent transcripts on disk — mitigated at exit only.</span>{' '}
          They may still hold what the agent saw before a hook rewrote it, and in-flight content is not prevented.{' '}
          <InlineCode>veilbridge run</InlineCode> scrubs registered secret values from regular UTF-8 files (≤16 MiB,
          depth ≤8, symlinks skipped, atomic rewrite preserving permissions) modified during the run (2 s slack) in
          each agent&apos;s known plain-text transcript folders and reports occurrences/files or the error count;
          database-backed stores, files over 16 MiB and unregistered secrets are not covered, and paths that cannot
          be read or rewritten are counted and reported.
        </li>
        <li>
          <span className="font-medium text-foreground">Same-user trust — accepted boundary.</span> Any process
          running as you can use the daemon. The root key is an owner-only file, not in the OS keychain, and there is
          no privilege separation.
        </li>
        <li>
          <span className="font-medium text-foreground">Single-account loopback dashboard — accepted boundary.</span>{' '}
          The dashboard has one local account, binds to loopback only and keeps sessions in memory; it is not a
          multi-user or remote service. The Sessions page is metadata only; the Playground&apos;s &quot;Show reversible
          values&quot; reveal is display-only, gated by the display policy, never restores secrets or redactions, and
          uses the same write guards as other dashboard writes.
        </li>
        <li>
          <span className="font-medium text-foreground">
            Cursor&apos;s pasted prompt - sanitized by the launcher gateway; no egress proxy.
          </span>{' '}
          Cursor traffic is sanitized by the launcher-started gateway: <InlineCode>veilbridge run cursor</InlineCode>{' '}
          starts <InlineCode>veilbridge serve cursor-gateway</InlineCode>, a local hop that accepts the CLI&apos;s
          mixed HTTP/1.1 and HTTP/2 Connect-RPC traffic, walks each protobuf message, sends every text field through
          the daemon, rebuilds the lengths and forwards upstream, failing closed when the daemon is unreachable or
          refuses; it logs counts only, never bodies. An interactive prompt typed into a live session is covered by
          that gateway. Without the launcher (or with <InlineCode>--no-gateway</InlineCode>) a pasted prompt can
          still reach Cursor&apos;s backend before any hook runs. Cursor has no egress proxy: its private backend
          protocol cannot use the HTTP egress proxy, so traffic to other hosts is not pinned. The walker is
          shape-based (no schema), so exotic protobuf shapes fail closed rather than pass. A command-line prompt is
          covered too: <InlineCode>veilbridge run cursor -- -p &quot;...&quot;</InlineCode> reads the arguments first
          and refuses to start (prompts read from stdin or a script are not scanned).
        </li>
        <li>
          <span className="font-medium text-foreground">Copilot CLI is not wired to the gateway by the launcher,</span>{' '}
          because that means switching it to bring-your-own-key mode, which is your choice to make.
        </li>
        <li>
          <span className="font-medium text-foreground">Some requests bypass a model-request hook.</span> Gemini
          CLI&apos;s <InlineCode>BeforeModel</InlineCode> hook does not cover its internal helper requests, so it is
          defence in depth, not a replacement for the prompt and tool hooks.
        </li>
        <li>
          <span className="font-medium text-foreground">
            No restore command for agents, on purpose.
          </span>{' '}
          Originals are never handed back to the command line as an agent restore path.{' '}
          <InlineCode>veilbridge display</InlineCode> and the dashboard Playground&apos;s &quot;Show reversible
          values&quot; reveal are display-only: they show reversible session aliases only, under the display policy,
          honor policy class overrides, never restore secrets or redactions, and must never be fed back into agent
          context. A secret typed into a terminal is visible as you type it; pipe it in instead.
        </li>
      </DocUl>

      <Callout tone="warning" title="Egress sealing is proxy-based, not OS-level">
        A process that ignores proxy environment variables, connects by raw IP, or tunnels DNS still bypasses the
        egress proxy. OS-level pinning is not built.
      </Callout>

      <Callout tone="info" title="Fail closed is the default">
        With the daemon down, a prompt that can be blocked is blocked, a tool call is denied, and a result that
        cannot be checked is replaced by a notice. An unreadable event is treated the same way, and the hook blocks
        after 8 seconds.
      </Callout>

      <DocH2>Measured, not claimed</DocH2>
      <DocP>
        The harness runs real agents against planted fake secrets, with and without Veilbridge, and reports every
        canary that got out. The committed reports are the evidence, with their limits written down next to the
        numbers. A scenario that did not run is an untested path, not a pass.
      </DocP>
    </article>
  )
}
