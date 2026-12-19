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
      </DocUl>

      <DocH2>What it does not cover</DocH2>
      <DocP>These are the limits as stated by the project, not a complete threat model.</DocP>
      <DocUl>
        <li>
          <span className="font-medium text-foreground">No network control.</span> An agent can still send a file to
          another host by a route the command-line check does not catch.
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
          <span className="font-medium text-foreground">Agent transcripts on disk</span> may still hold what the agent
          saw before a hook rewrote it.
        </li>
        <li>
          <span className="font-medium text-foreground">Same-user trust.</span> Any process running as you can use the
          daemon.
        </li>
        <li>
          <span className="font-medium text-foreground">Cursor&apos;s pasted prompt.</span> A secret typed into an
          interactive Cursor prompt reaches its backend before any hook runs; Cursor also cannot use the gateway. A
          prompt passed in the arguments is covered: <InlineCode>veilbridge run cursor -- -p &quot;...&quot;</InlineCode>{' '}
          reads the arguments first and refuses to start (prompts read from stdin or a script are not scanned).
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
          <span className="font-medium text-foreground">No restore command, on purpose.</span> Originals are never
          handed back to the command line. A secret typed into a terminal is visible as you type it; pipe it in
          instead.
        </li>
      </DocUl>

      <Callout tone="warning" title="Egress sealing is a Linux network namespace with documented edges">
        On Linux, a launched agent runs in a loopback-only user + network namespace whose gateway and egress-proxy
        ports are bridged through private Unix sockets, so TCP, UDP, DNS, QUIC and ICMP have no route out. Where user
        namespaces are restricted it falls back to Landlock ABI 4+ TCP port pinning (port-scoped; no UDP/DNS). Host
        Unix sockets remain reachable from inside the namespace, so a local daemon such as a container runtime socket
        can still reach the network; Cursor gets no gateway/egress wiring and therefore no namespace.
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
