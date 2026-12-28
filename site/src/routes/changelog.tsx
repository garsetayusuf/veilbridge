import { createFileRoute } from '@tanstack/react-router'

import { DocsShell } from '@/components/docs-shell'
import { Badge } from '@/components/ui/badge'

export const Route = createFileRoute('/changelog')({
  component: ChangelogPage,
  head: () => ({ meta: [{ title: 'Changelog - Veilbridge' }, { name: 'description', content: 'Notable changes to Veilbridge.' }] }),
})

const VERSION_090 = 'v0.9.0'
const VERSION_088 = 'v0.8.8'
const VERSION_087 = 'v0.8.7'
const VERSION_071 = 'v0.7.1'
const VERSION_086 = 'v0.8.6'
const VERSION_085 = 'v0.8.5'
const VERSION_084 = 'v0.8.4'
const VERSION_083 = 'v0.8.3'
const VERSION_082 = 'v0.8.2'
const VERSION_081 = 'v0.8.1'
const VERSION_080 = 'v0.8.0'
const VERSION_078 = 'v0.7.8'
const VERSION_077 = 'v0.7.7'
const VERSION_076 = 'v0.7.6'
const VERSION_075 = 'v0.7.5'
const VERSION_074 = 'v0.7.4'
const VERSION_073 = 'v0.7.3'
const VERSION_072 = 'v0.7.2'
const VERSION_070 = 'v0.7.0'
const VERSION_060 = 'v0.6.0'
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

const CHANGES_071_ADDED = [
  'veilbridge update [--check] [--version TAG] [--base-url URL] [--dest PATH]: replaces the running program with a published GitHub release binary, verified against the release\u2019s SHASUMS256.txt, without reinstalling through install.sh. The release layout is the installer\u2019s (veilbridge-<target>.tar.gz plus SHASUMS256.txt); --version pins a tag (pre-releases must be named; VEILBRIDGE_VERSION is honored when the flag is absent), --base-url (or VEILBRIDGE_BASE_URL) selects a mirror, and --dest PATH installs elsewhere instead of replacing the running binary. The archive is verified before anything is written (a mismatch refuses with exit 2 and leaves the old binary); --check downloads and verifies the release, prints the available version and changes nothing; a release that is already the running version is not reinstalled. Otherwise the new binary is written beside the destination and atomically renamed into place, keeping the destination\u2019s mode (and making it executable if it was not). Linux only (x86_64/aarch64), the same platform rule as install.sh. A running daemon or dashboard keeps the old version until it is restarted.',
] as const

const CHANGES_070_ADDED = [
  'mode = "human_only" asks for approval: a broker exec that references a session alias answers approval_required with an approval id and queues an in-memory request (TTL 600 s, max 64, single-use, bound to the exact project/session/cwd/argv/env); views show the command as submitted (normally placeholders) and environment variable names only, never secret values. CLI exec polls up to VEILBRIDGE_APPROVAL_TIMEOUT_SECS (default 120 s), veilbridge approvals list|approve ID|deny ID decide, timeout/deny/expiry runs nothing, and commands with no alias still run. Dashboard Approvals page (/approvals, 8 locales) with GET /api/approvals and POST /api/approvals/decide {id, approve} under the same auth/CSRF rules; MCP exec polls the same way and retries the approved command once.',
  'veilbridge display [--project P] --session S [FILE] (stdin default): prints text with reversible session aliases shown only when the effective display policy (user + managed policy layers\u2019 restore_in_responses, or the 0600 display-policy.toml) is display_only. Honors policy class overrides; secrets and redactions are never restored. Display-only and never to be fed back into agent context; still no restore command for agents. The dashboard Playground\u2019s "Show reversible values" button is the same display path via POST /api/display {text, session} -> {text, restored} (daemon project dashboard, same auth/same-origin/CSRF rules as other writes); the Sessions page remains metadata only.',
  'veilbridge scrub [--project P] [--session S] [FILE] (stdin default): replaces only registered secret values (raw and known encodings: base64, hex, URL/JSON, truncated, split) with placeholders; pattern and PII detectors do not run, so ordinary text is untouched. veilbridge run scrubs regular UTF-8 transcript files (\u226416 MiB, depth \u22648, symlinks skipped, atomic rewrite preserving permissions) modified during the run in each agent\u2019s known plain-text folders after exit and reports occurrences/files or errors, never failing the launch.',
  'Deterministic detection (no NER, no model): new PII kinds passport (beside a passport keyword within 40 bytes before or 20 bytes after, 6\u20139 digits, confidence 0.8), address (1\u20135 digit house number, capitalized street tokens, suffix, optional directional/unit, 0.75) and name (only after an honorific or an explicit name label followed by : or =, 0.75); 7 new unknown-secret formats (gitlab-token, npm-token, pypi-token, huggingface-token, sendgrid-key, slack-webhook, databricks-token) added to pattern_recall (each 0 of 2,000 missed when run). The new PII rules are covered by unit tests.',
] as const

const CHANGES_070_CHANGED = [
  'Policy class changes apply in place: when classes.<name> changes the class of a value already tokenized in the vault, sanitizing that value again reclassifies the stored token (re-sealed under the new class, old session aliases cleared) so placeholders, broker and display follow the policy layer (use_only \u2194 reversible). A redact override still returns a redaction marker and revoked tokens stay redacted.',
  'Docs and evidence: new EVIDENCE.md maps claims and limits to evidence and test commands; README, crate READMEs, web README and site docs updated for the new commands, approvals, display path, transcript scrub limits and detection caveats; current-release strings say v0.7.0.',
] as const

const CHANGES_070_FIXED = [
  'README current-release line said v0.5.0; it and the site current-release strings now say v0.7.0.',
  'The hook/MCP/launcher IPC client reconnects once when the daemon closes an idle connection, so a long-running MCP server and the launcher\u2019s at-exit transcript scrub keep working after idle gaps.',
] as const

const LIMITS_070 = [
  'Open-vocabulary free-text NER (arbitrary names/addresses in prose) is still not built and was explicitly skipped for this release; the new passport/address/name rules are heuristics and can false-positive (first_name: String, capitalized prose, a date after a passport keyword).',
  'Cursor was explicitly skipped for this release: no gateway/egress wiring was added and its interactive-prompt leak is unchanged. Transcript scrub is at-exit cleanup only (in-flight content is not prevented; database-backed stores, files over 16 MiB and unregistered secrets are not covered).',
] as const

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

        <section aria-labelledby="v0-9-0" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-9-0" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_090}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Latest
            </Badge>
            <time dateTime="2026-12-29" className="font-mono text-xs text-faint">
              2026-12-29
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            A smaller CLI: one agent command, fewer flags and no hidden options. Old commands and flags stop with the exact replacement.
          </p>
        </section>

        <section aria-labelledby="v0-8-8" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-8-8" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_088}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime="2026-12-28" className="font-mono text-xs text-faint">
              2026-12-28
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            One table for every agent, readable release asset names, and an installer that works in the shell that ran it.
          </p>
        </section>

        <section aria-labelledby="v0-8-7" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-8-7" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_087}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime="2026-12-28" className="font-mono text-xs text-faint">
              2026-12-28
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            A guided CLI, a dashboard that stays in step with it, and a design pass on the console.
          </p>
        </section>

        <section aria-labelledby="v0-8-6" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-8-6" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_086}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime="2026-12-28" className="font-mono text-xs text-faint">
              2026-12-28
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            Prebuilt binaries for Linux and macOS, a verified check before installing, and smoke-tested releases.
          </p>
        </section>

        <section aria-labelledby="v0-8-5" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-8-5" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_085}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime="2026-12-28" className="font-mono text-xs text-faint">
              2026-12-28
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            Installer reliability: re-run, Ctrl-C, honest download errors, truncated pipes, and tests in CI.
          </p>
        </section>

        <section aria-labelledby="v0-8-4" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-8-4" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_084}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime="2026-12-28" className="font-mono text-xs text-faint">
              2026-12-28
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            One-command install on Linux and macOS, a progress bar, and an install folder of its own.
          </p>
        </section>

        <section aria-labelledby="v0-8-3" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-8-3" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_083}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime="2026-12-24" className="font-mono text-xs text-faint">
              2026-12-24
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            A global uninstall, exact cleanup, and docs that stop explaining exit codes.
          </p>
        </section>

        <section aria-labelledby="v0-8-2" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-8-2" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_082}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime="2026-12-21" className="font-mono text-xs text-faint">
              2026-12-21
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            A global uninstall, and nothing left behind by uninstall or mcp remove.
          </p>
        </section>

        <section aria-labelledby="v0-8-1" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-8-1" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_081}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime="2026-12-21" className="font-mono text-xs text-faint">
              2026-12-21
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            A rewritten broker command is allowed only where no one can be asked to confirm.
          </p>
        </section>

        <section aria-labelledby="v0-8-0" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-8-0" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_080}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime="2026-12-21" className="font-mono text-xs text-faint">
              2026-12-21
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            Rule-based recognition for unknown secrets, names and addresses, with gated enforcement, plus the audit and
            localization fixes.
          </p>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            <li>scan --explain names the rule behind each detection, and the pii_sensitivity policy key selects per-kind thresholds (never from the project layer).</li>
            <li>Report-only keyword, header, Basic-auth, flag and AWS-proximity rules; Basic auth, password flags and the AWS key are enforced where the gate is met, with a per-rule kill switch.</li>
            <li>Credential files can be registered at hooks install and run (project by default, names-only preview, secret remove as undo).</li>
            <li>Rule-based name and address recognition in English, Indonesian and German, shadow by default until the precision gate passes; evasion-resistant (zero-width, homoglyphs, wrapping, base64).</li>
            <li>Dashboard pages fully localized, Secrets rows use a menu, and the audit's factual and prose findings are fixed.</li>
          </ul>
        </section>

        <section aria-labelledby="v0-7-8" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-7-8" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_078}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime="2026-12-20" className="font-mono text-xs text-faint">
              2026-12-20
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">The pattern scanner is about twice as fast.</p>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            <li>Keyword matching runs on a lowercased copy (0.172 to 0.013 ms per 100 KB); the fold is ASCII-only now.</li>
            <li>Joined literals are streamed without allocating (0.117 to 0.047 ms); end-to-end p99 0.56 to 0.37-0.38 ms with identical hits.</li>
          </ul>
        </section>

        <section aria-labelledby="v0-7-7" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-7-7" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_077}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime="2026-12-20" className="font-mono text-xs text-faint">
              2026-12-20
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            Cursor traffic is sanitized by the launcher, and the known-value scan is faster.
          </p>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            <li>veilbridge run cursor starts a local Cursor gateway that sanitizes its protobuf text through the daemon and fails closed; it covers the interactive pasted prompt hooks cannot. --no-gateway keeps the old path and says so.</li>
            <li>Known-value matching is faster (table-driven normalize, branchless no-hit path): 0.35 to 0.25 ms on the 10k-secrets 100 KB scan, same hits.</li>
          </ul>
        </section>

        <section aria-labelledby="v0-7-6" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-7-6" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_076}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime="2026-12-20" className="font-mono text-xs text-faint">
              2026-12-20
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            Security fixes from an independent review, a hardened Cursor gateway, and faster PII scanning.
          </p>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            <li>Security: broker children sealed (no reading the daemon home), approvals need the sealed key or a terminal, Gemini hook failures block, rewritten tool calls ask first, JSON keys checked, dashboard setup gated on the terminal credential, Landlock seals resolved paths and fails closed.</li>
            <li>The Cursor gateway fails closed on unclassifiable traffic, bounds its buffering, strips Connection-listed headers, keeps query strings out of logs and cleans up its child (13 Node tests).</li>
            <li>PII scanning runs in parallel and fuses the letter-mixed shapes: 3.28 to about 0.8 ms per 100 KB with identical hits.</li>
          </ul>
        </section>

        <section aria-labelledby="v0-7-5" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-7-5" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_075}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime="2026-12-20" className="font-mono text-xs text-faint">
              2026-12-20
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            Faster, leaner and more robust detection, and a quicker daemon.
          </p>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            <li>PII detection shares one digit-run scan instead of 11 regex passes: 5.67 to 3.33 ms per 100 KB, same hits; PII joins the parallel path.</li>
            <li>Known-value matching returns early when the vault is empty (0.21 to 0.00 ms per 100 KB).</li>
            <li>Vault writes are one transaction with cached statements (core bench p99 18.35 to 1.51 ms).</li>
            <li>Overlap resolution is O(n log n) instead of O(n&sup2;), removing an algorithmic DoS with identical output.</li>
            <li>The PII detectors are fuzzed, and the docs now carry the re-measured latency tail and PII speed.</li>
          </ul>
        </section>

        <section aria-labelledby="v0-7-4" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-7-4" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_074}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime="2026-12-20" className="font-mono text-xs text-faint">
              2026-12-20
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            Two dashboard fixes found in the box UI walk.
          </p>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            <li>The Overview Requests card showed the raw key OVERVIEW.REQUESTS; the label now exists in all eight locales.</li>
            <li>The JSON expand icon on Activity and Audit rows is pinned to the top right instead of wrapping to the bottom right.</li>
          </ul>
        </section>

        <section aria-labelledby="v0-7-3" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-7-3" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_073}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime="2026-12-20" className="font-mono text-xs text-faint">
              2026-12-20
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            A smaller CLI: one agent resolver, grouped help, a read-only status snapshot, a self-update that rolls
            back and can restart the daemon, and a sanitizing Cursor gateway spike.
          </p>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            <li>Removed the top-level discover command (use secret discover); one agent resolver for run, hooks, mcp and skill (the resolved name is printed when an alias is used); sectioned --help with a four-line quick start and the exit codes.</li>
            <li>run/shell flags grouped by purpose, -h shows the everyday ones, and the new --strict is the policy&apos;s required mode for one run.</li>
            <li>status is a fast read-only snapshot of the daemon, service, dashboard, vault, sessions, policy, approvals, refusals and each agent&apos;s hooks, with --json; doctor still fixes.</li>
            <li>update proves the new binary runs before dropping the old one (rollback) and takes --restart; pending human_only approvals survive a daemon restart.</li>
            <li>The oh-my-pi managed install warns when another omp shadows its wrapper; name detection ignores type words.</li>
            <li>Cursor gateway spike: a local hop sanitizes the CLI&apos;s protobuf text fields through the daemon and fails closed, exercised in the harness against the stand-in; the walker&apos;s shape heuristics are its documented limit.</li>
          </ul>
        </section>

        <section aria-labelledby="v0-7-2" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-7-2" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_072}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime="2026-12-20" className="font-mono text-xs text-faint">
              2026-12-20
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            veilbridge update --dest compares against the destination&apos;s own version.
          </p>
          <h3 className="mt-6 text-base font-semibold text-foreground">Fixed</h3>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            <li>
              veilbridge update --dest PATH decided whether an install was current by comparing the release with the
              running binary&apos;s version, so pointing it at an older installation reported &quot;already up to
              date&quot; and changed nothing. It now reads the destination&apos;s version (when it holds a runnable
              binary) and updates or reports against that; a fresh destination says &quot;installed&quot; instead of
              claiming an earlier version was replaced.
            </li>
          </ul>
        </section>

        <section aria-labelledby="v0-7-1" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-7-1" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_071}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime="2026-12-20" className="font-mono text-xs text-faint">
              2026-12-20
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            Self-update: veilbridge update replaces the binary with a published release after verifying its checksum.
          </p>
          <h3 className="mt-6 text-base font-semibold text-foreground">Added</h3>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            {CHANGES_071_ADDED.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        </section>

        <section aria-labelledby="v0-7-0" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-7-0" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_070}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
            </Badge>
            <time dateTime="2026-12-20" className="font-mono text-xs text-faint">
              2026-12-20
            </time>
          </div>
          <p className="mt-3 text-base leading-[26px] text-muted-foreground">
            Policy class changes apply in place, human_only asks for approval, a display-only CLI, at-rest transcript
            scrubbing, and deterministic PII and pattern additions.
          </p>
          <h3 className="mt-6 text-base font-semibold text-foreground">Added</h3>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            {CHANGES_070_ADDED.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
          <h3 className="mt-6 text-base font-semibold text-foreground">Changed</h3>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            {CHANGES_070_CHANGED.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
          <h3 className="mt-6 text-base font-semibold text-foreground">Fixed</h3>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            {CHANGES_070_FIXED.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
          <h3 className="mt-6 text-base font-semibold text-foreground">Limits</h3>
          <ul className="mt-3 list-disc space-y-2 pl-5 text-base leading-[26px] text-muted-foreground marker:text-faint">
            {LIMITS_070.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        </section>

        <section aria-labelledby="v0-6-0" className="mt-12 max-w-[65ch] border-t border-border pt-8">
          <div className="flex flex-wrap items-center gap-3">
            <h2 id="v0-6-0" className="scroll-mt-24 text-[28px] font-semibold leading-9 text-foreground">
              {VERSION_060}
            </h2>
            <Badge variant="outline" className="px-1.5 text-xs uppercase tracking-[0.04em]">
              Stable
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
