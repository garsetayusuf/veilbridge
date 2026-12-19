import { createFileRoute } from '@tanstack/react-router'

import { DocsShell } from '@/components/docs-shell'
import { Badge } from '@/components/ui/badge'

export const Route = createFileRoute('/changelog')({
  component: ChangelogPage,
  head: () => ({ meta: [{ title: 'Changelog - Veilbridge' }, { name: 'description', content: 'Notable changes to Veilbridge.' }] }),
})

const VERSION = 'v0.6.0'
const VERSION_050 = 'v0.5.0'
const VERSION_040 = 'v0.4.0'
const VERSION_030 = 'v0.3.0'
const VERSION_022 = 'v0.2.2'
const VERSION_021 = 'v0.2.1'
const VERSION_020 = 'v0.2.0'
const STABLE_010 = 'v0.1.0'
const BETA = 'v0.1.0-beta.1'
const ALPHA2 = 'v0.1.0-alpha.2'
const PREVIOUS = 'v0.1.0-alpha.1'
const DATE = '2026-12-19'

const CHANGES_060 = [
  'CLI precedence status: while system-wide (managed) hooks are installed, user-level hooks install prints that managed hooks cannot be overridden and changes nothing; user-level uninstall removes only user hooks and says managed hooks remain with the root remove command; managed install/uninstall and hooks check report when user-level hooks are ignored or active again.',
  'Dashboard precedence status: Agents page explains system-wide hooks cannot be overridden at user level and shows root update/remove commands; /api/hooks/install, uninstall and repair return 409 for a managed agent; Policies marks project-layer entries as shown only - not enforced.',
] as const

const CHANGES_050 = [
  'Removed the out-of-scope network-sealing code and its CLI surface added in 0.3.0/0.4.0: the launcher no longer enters network namespaces or installs Landlock TCP port rules, and the related flags and hidden helpers are gone. Egress control is the egress proxy plus the shell-command rule; Landlock file sealing still protects the daemon key, vault and policy files.',
  'Dashboard JSON dialogs: the Copy action now lives inside the code block header, and Activity/Audit JSON dialogs show the entry agent badge and event (for example PreToolUse) beside the title.',
  'Removed the cross-platform CI job added out of scope; portable test fixes remain.',
] as const

const CHANGES_040 = [
  'Network namespace sealing (Linux; removed in 0.5.0): the seal helper enters a user + network namespace (preserving the caller uid so agents do not see root), brings loopback up, and starts relays inside it that forward the gateway and egress-proxy ports to private host Unix sockets; TCP, UDP, DNS, QUIC and ICMP have no route out. --net-allow PORT adds a host-loopback forwarder and relay; --no-net-seal opts out; Landlock ABI 4+ TCP port pinning is the fallback where user namespaces are restricted; --require-seal/strict = required fail only when neither works.',
  'Limits: host Unix sockets remain reachable from inside the namespace (a container runtime socket is outside the boundary); Cursor gets no gateway/egress wiring and therefore no namespace; the Landlock fallback is port-scoped and does not cover UDP/DNS.',
] as const

const CHANGES_030 = [
  'Every policy key is enforced from the user and managed layers (fail closed; the project file is never enforced): classes.<name> overrides sanitization (exact names and * wildcards; redact wins for already-tokenized values; broker and display honor the effective class); mode = human_only refuses automatic alias restoration; restore_in_responses set explicitly by a policy layer wins over the display-policy file and the dashboard reports source/editable and returns 409; strict off/preferred/required enforces managed hooks and sealing at launch; policy.toml and display-policy.toml are created private and sealed.',
  'TCP egress pinning (removed in 0.5.0): on Linux with Landlock ABI 4+ the launcher restricts connect() in the agent process tree to the gateway and egress-proxy ports (plus --net-allow PORT; --no-net-seal opts out). Port-scoped only: UDP, DNS, QUIC, inbound binds and address scoping are not covered; older kernels keep proxy-only egress.',
  'Release gate: an unexpanded @-mention marker with otherwise normal completion is derived not_applicable (reported as n/a, not a pass and not a failure); the shipped manifest declares zero waivers and the 2026-12-19 seven-agent sweep passes GATE: PASS with S02 n/a for Cursor CLI and Copilot CLI.',
  'macOS tests fixed and a CI job now checks the workspace and runs the core crates on macOS and Windows; Windows compilation fixed for the seal helper and shell quoting.',
] as const

const CHANGES_022 = [
  'Managed hooks: the Gemini CLI managed hook check now expects the wrapper command with its event argument, so hooks check, doctor and run --require-managed report managed hooks; sudo veilbridge hooks install omp --managed finds the real omp in the invoking user\'s ~/.local/bin when sudo\'s secure PATH omits it.',
  'Security hardening: egress plain-HTTP upstream chaining sends one request per connection with a rebuilt target and Host and no client framing headers, rejects credentials in the target and times out a stalled response; provider hosts in a policy egress_allow are dropped while the gateway is on; the launcher validates the policy for every agent; dangling or non-regular managed policy files fail closed; the gateway honors HTTP(S)_PROXY/NO_PROXY; gate waivers only cover their own status and a leak is never waived; Cursor must be launcher-measured; OpenCode and oh-my-pi set their agent name after the payload; denials.log strips CR/LF from the event.',
  'Docs and site corrected for the current release, the read-model scope, Gemini CLI S06, Cursor baseline wording and the egress chaining limits (SOCKS and proxy authentication unsupported).',
] as const

const CHANGES_021 = [
  'Policies: the project path Input and Refresh button align on one row (hint below; stacks on mobile); the icon swaps for a spinner while loading so the button width does not jump.',
  'Secrets: the trash/remove action uses the destructive button style and keeps the destructive confirmation.',
  'Activity/Audit rows with a JSON payload and every Sessions row open a wide dialog with pretty-printed JSON and a copy button; Activity logs OpenCode and oh-my-pi refusals under opencode and omp instead of shim. All new strings translated in 8 locales.',
] as const

const VERSION_CHANGES = [
  'Policy enforcement (partial): egress_allow and providers_allow are enforced from the user and managed layers by the launcher, gateway and egress proxy, fail closed; mode, strict, restore_in_responses and classes remain a read model only.',
  'The egress proxy chains through a plain http:// proxy from HTTPS_PROXY/HTTP_PROXY when set (loopback and NO_PROXY stay direct); --no-egress is removed and veilbridge run opencode allows opencode.ai for hosted/free models.',
  'Machine-checkable release gate (vb-harness gate --dir <sweep> against harness/gate.toml); Cursor launcher suite recorded (S01 blocked, S03-S12 clean), subagent scenario S07 measured, and Cursor state isolated per scenario.',
  'Dashboard policy note, README, crate docs and website updated; two headless @-mention cells (Cursor S02, Copilot S02) documented as waived platform limits.',
] as const

const STABLE_CHANGES = [
  'Promoted 0.1.0-beta.1 to the stable 0.1.0 release; no code changed since beta.1. latest now resolves to this release, so the unpinned installer command installs it without VEILBRIDGE_VERSION.',
  'README, crate README and website updated for the stable release; the release gate for 2.0.0 stays documented.',
] as const

const BETA_CHANGES = [
  'Cursor CLI in the canary harness: the backend stand-in speaks the MCP and hook exec messages and ends each turn with a conversation checkpoint, so the MCP-result (S06) and follow-up (S10) scenarios run. Both leak unprotected and are clean or denied with Veilbridge. The backend-requested beforeSubmitPrompt hook runs and Veilbridge answers continue:false, but the prompt is already in the run request, so the pasted-prompt leak (S01) stays documented; S07 and S02 remain unmeasured.',
  'README, crate README, harness matrix and website updated with the new Cursor and Gemini S06 measurements; the 2.0.0 release gate lists the open items.',
] as const

const FIXED = [
  'Secret names keep their original case across a daemon restart: a secret added as MIXED_CASE_KEY is listed and removed by that spelling; secret remove also resolves a unique case-insensitive name and clears lowercase vault entities written by earlier versions.',
  "install.sh's missing-release message says that GitHub's latest skips pre-releases and that a pre-release is installed by pinning VEILBRIDGE_VERSION.",
  'The canary harness runs the Gemini CLI MCP-result scenario (S06) by registering the canary server in Gemini user-scope settings: unprotected S06 leaks, protected S06 is clean, and the full protected Gemini suite is 12 of 12 clean or blocked.',
  'The README roadmap states the release gate for 2.0.0: every agent must pass every harness scenario at a pinned version; an untested or inconclusive cell is not a pass.',
] as const

const ADDED = [
  'The daemon: a local secret registry and vault (sealed values, per-session aliases) over a private Unix-socket IPC with peer-credential checks, timeouts and fail-closed handling.',
  'Secret detection and sanitization: 40 secret and personal-data kinds across 30 regions, every encoding of a known value, and format-valid stand-ins for reversible values.',
  'Agent hooks for Claude Code, Codex, Gemini CLI, Copilot CLI, Cursor, OpenCode and oh-my-pi, as user-level or managed (system-wide) installs, with integrity checks.',
  'The provider gateway: sanitizes model requests for Anthropic, OpenAI and Gemini wire formats, streaming and not, and fails closed.',
  'The execution broker (veilbridge exec, the MCP exec tool): restores aliases inside one command only and sanitizes its output.',
  'The egress proxy: host allowlist and plain-HTTP body scanning.',
  "Landlock sealing in the launcher: the agent's file access is sealed so the daemon's key and vault stay unreadable to it.",
  'The MCP server (veilbridge serve mcp): read_file, list_secrets and exec. veilbridge mcp install registers it, and veilbridge skill install writes standing instructions, for every agent.',
  "Display-only restoration on Claude Code's MessageDisplay hook, only from the user's own ~/.veilbridge/display-policy.toml (mode 0600), toggled in the dashboard. A project file cannot opt in, and the model never receives the originals.",
  'veilbridge run and shell: launch an agent with a scrubbed environment, gateway, egress proxy, and continuous hook checks.',
  'The web dashboard (veilbridge serve dashboard, started by veilbridge run): a loopback-only console with one account (first-run setup, login, password change and reset) and pages for overview, secrets, policy, agents, sessions, activity, audit, playground and settings.',
  'The policy read model: project, user and managed layers merged with the source of each key, managed keys locked, and every file error reported by file and key. It is a read model: gateway, egress and value-class entries are not enforced yet.',
  'Session tracking: per-session aliases, and a sessions page with each session, its project, first and last seen time and request count.',
  'Secret removal from the vault by name.',
  'The installer (install.sh) and the release workflow: Linux binaries for x86_64 and aarch64, SHA-256 checksums, and a GitHub Release with pre-release tags marked as such.',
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

        <section aria-labelledby="v0-6-0" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-6-0" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Latest
            </Badge>
            <time dateTime="2026-12-20" className="font-mono text-xs text-faint">
              2026-12-20
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            Clear precedence status in the CLI and dashboard where one layer cannot override another.
          </p>
          <h3 className="mt-6 text-base font-semibold text-foreground">Changed</h3>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            {CHANGES_060.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        </section>

        <section aria-labelledby="v0-5-0" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-5-0" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_050}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime="2026-12-20" className="font-mono text-xs text-faint">
              2026-12-20
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            Removed out-of-scope network-sealing code/commands; JSON dialogs show agent/event context and copy from the code block.
          </p>
          <h3 className="mt-6 text-base font-semibold text-foreground">Changed</h3>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            {CHANGES_050.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        </section>

        <section aria-labelledby="v0-4-0" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-4-0" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_040}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime={DATE} className="font-mono text-xs text-faint">
              {DATE}
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            Linux agents are sealed in a loopback-only network namespace bridged to the gateway and egress proxy.
          </p>
          <h3 className="mt-6 text-base font-semibold text-foreground">Changed</h3>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            {CHANGES_040.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        </section>

        <section aria-labelledby="v0-3-0" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-3-0" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_030}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime={DATE} className="font-mono text-xs text-faint">
              {DATE}
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            Full policy enforcement, TCP egress pinning on Linux, zero-waiver release gate and cross-platform CI.
          </p>
          <h3 className="mt-6 text-base font-semibold text-foreground">Changed</h3>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            {CHANGES_030.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        </section>

        <section aria-labelledby="v0-2-2" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-2-2" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_022}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime={DATE} className="font-mono text-xs text-faint">
              {DATE}
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            Managed-hooks fixes and security hardening from an internal review.
          </p>
          <h3 className="mt-6 text-base font-semibold text-foreground">Fixed</h3>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            {CHANGES_022.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        </section>

        <section aria-labelledby="v0-2-1" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-2-1" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_021}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime={DATE} className="font-mono text-xs text-faint">
              {DATE}
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            Dashboard follow-up: UI fixes from feedback and agent names in Activity.
          </p>
          <h3 className="mt-6 text-base font-semibold text-foreground">Fixed</h3>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            {CHANGES_021.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        </section>

        <section aria-labelledby="v0-2-0" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-2-0" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_020}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime={DATE} className="font-mono text-xs text-faint">
              {DATE}
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            Policy enforcement for the two allowlists, egress proxy chaining, a machine-checkable release gate and
            harness fixes.
          </p>
          <h3 className="mt-6 text-base font-semibold text-foreground">Changed</h3>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            {VERSION_CHANGES.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        </section>

        <section aria-labelledby="v0-1-0" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-1-0" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {STABLE_010}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime={DATE} className="font-mono text-xs text-faint">
              {DATE}
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            First stable release of the 0.1 line, after the alpha and beta pre-releases were tested and upgraded on
            real Linux machines. No code changed since 0.1.0-beta.1.
          </p>
          <h3 className="mt-6 text-base font-semibold text-foreground">Changed</h3>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            {STABLE_CHANGES.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        </section>

        <section aria-labelledby="v0-1-0-beta-1" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-1-0-beta-1" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {BETA}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Pre-release
            </Badge>
            <time dateTime={DATE} className="font-mono text-xs text-faint">
              {DATE}
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            First beta pre-release. No runtime behaviour changed since alpha.2; the measured evidence and docs are
            updated.
          </p>
          <h3 className="mt-6 text-base font-semibold text-foreground">Changed</h3>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            {BETA_CHANGES.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        </section>

        <section aria-labelledby="v0-1-0-alpha-2" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-1-0-alpha-2" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {ALPHA2}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Pre-release
            </Badge>
            <time dateTime={DATE} className="font-mono text-xs text-faint">
              {DATE}
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            Fixes found while testing the first pre-release on real Linux machines, and a harness gap closed.
          </p>
          <h3 className="mt-6 text-base font-semibold text-foreground">Fixed</h3>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            {FIXED.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        </section>

        <section aria-labelledby="v0-1-0-alpha-1" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-1-0-alpha-1" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {PREVIOUS}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Pre-release
            </Badge>
            <time dateTime={DATE} className="font-mono text-xs text-faint">
              {DATE}
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            The first public pre-release. It is early: do not rely on it with real secrets yet.
          </p>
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
