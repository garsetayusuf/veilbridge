# Veilbridge Design Standard

The design standard for Veilbridge's two surfaces: the **local web dashboard** and the **landing page**.

- **Stack:** Vite + React + TypeScript + Tailwind CSS + shadcn/ui. Everything here is expressed as Tailwind-friendly tokens and shadcn/ui component variants.
- **Scope:** dark theme only in v1. No light mode until the dashboard ships.
- **Voice of the product:** a quiet security console. It shows what it checked, what it stopped, and what it does not know. It never shows a secret value.

The one-line rule everything else follows from: **show the boundary, not the secret.** The UI is about what crossed and what did not, never about what was hidden.

---

## 1. Brand direction

**Feel:** a security console, not a game or a social app. Calm, precise, local, honest. Dense where the data is dense, generous where a decision is being made. Dark, monochrome, with one iris accent that appears only where the user acts or the eye should land.

**Reference moods (two):**

1. **Linear** - near-black canvas, layered surface steps instead of heavy shadows, tight type hierarchy, a single accent used sparingly.
2. **Tailscale's admin console** - a developer tool that tells the truth about state: clear status, plain words, no marketing gloss inside the product.

**Brand ideas to express:**

- **The veil:** things pass through a boundary and come out changed (`sk-proj-...` becomes `<S1>`). Show it with the placeholder chip, not with padlocks.
- **The bridge:** one local hop between agent and model. Show it with a simple left-to-right flow, never a network diagram.
- **Local by construction:** `127.0.0.1` is part of the identity. It can appear as a quiet mono line, not a badge.

**Mark and wordmark:** until a logo exists, use the lowercase wordmark `veilbridge` in Inter 600 with the dot of the "i" in iris. A mark, when drawn, is a single-stroke arch (veil) over a small dot (the local daemon) - no shield-with-padlock, no wizard hat, no eye.

**Voice and copy:**

- Sentence case everywhere. No exclamation marks. No emoji.
- Say: "Fails closed." "Measured, not claimed." "Names only, never values." "Nothing leaves without a check."
- Never say: "bank-grade", "military-grade", "unhackable", "AI-powered", "zero risk". The README's honesty is the brand.
- Numbers and limits are stated plainly: "Linux CLI first", "early development".

---

## 2. Color

Dark-first. The canvas is near-black; hierarchy comes from **surface steps + 1px borders**, not from shadows or glows. One accent.

### 2.1 Core palette

| Token | Hex | Role |
| --- | --- | --- |
| `background` | `#0A0B0E` | Page canvas, app shell, code block fill |
| `surface` | `#111318` | Cards, sidebar, table panels |
| `surface-raised` | `#171A21` | Dialogs, popovers, dropdowns, table hover |
| `surface-hover` | `#1B1E26` | Ghost/outline hover, nav active, selected row |
| `border` | `#23262F` | Dividers, card outlines, table rules |
| `border-strong` | `#2E3340` | Popover/dialog outlines, outline buttons |
| `input` | `#5E6676` | Input and control boundaries (needs 3:1) |
| `text` | `#E7E9EF` | Primary text |
| `muted` | `#9AA0AC` | Secondary text, labels, table metadata |
| `faint` | `#7C8391` | Captions, timestamps, disabled-adjacent text |
| `accent` | `#9D8CFF` | Iris. Primary actions, links, focus ring, selection |
| `accent-hover` | `#B0A3FF` | Primary hover |
| `accent-pressed` | `#8877F0` | Primary pressed |
| `accent-subtle` | `#1D1A2E` | Placeholder chip and accent-tinted fills |
| `success` | `#3DD68C` | Protected, running, passed |
| `warning` | `#F5B94A` | Withheld, attention, unmanaged |
| `danger` | `#FF6B6B` | Blocked, offline, failed (text and icons) |
| `danger-solid` | `#D93A3F` | Destructive button fill (white text) |

### 2.2 Contrast (checked)

| Pair | Ratio | Use |
| --- | --- | --- |
| `text` on `background` | ~16.2:1 | Body and headings |
| `text` on `surface` | ~15.3:1 | Card content |
| `muted` on `background` | ~7.5:1 | Secondary text |
| `muted` on `surface` | ~7.2:1 | Table metadata |
| `faint` on `surface` | ~4.9:1 | Captions only (12-13px minimum) |
| `accent` on `background` | ~7.0:1 | Links, focus ring |
| `background` on `accent` | ~7.1:1 | Primary button label |
| `danger` on `background` | ~7.1:1 | Error text |
| `success` on `background` | ~10.5:1 | Status text |
| `warning` on `background` | ~11.2:1 | Status text |
| white on `danger-solid` | ~4.5:1 | Destructive button label |
| `input` vs `surface` | ~3.2:1 | Control boundary (non-text, meets 3:1) |

Status badges use tinted pairs, all above 6:1: protected `#5BE49B` on `#0E2A1D`; blocked `#FF6B6B` on `#2C1416`; withheld `#F5B94A` on `#2A1F0E`; neutral `#9AA0AC` on `#171A21`.

### 2.3 Rules

- **Accent budget:** iris covers at most ~5% of a screen. Primary button, focus ring, active nav, links, placeholder chips. Nothing decorative.
- **Never** use accent as a large background fill (except the hero's radial glow at ≤8% opacity).
- **Status is never color alone.** Every status color is paired with a label and an icon or dot.
- **Never render a secret value**, not even truncated or masked. See §5.3.
- Set `color-scheme: dark`, `<meta name="theme-color" content="#0A0B0E">`, and `::selection { background: #9D8CFF33; }`.

### 2.4 shadcn/ui mapping

Important naming clash: shadcn's `--accent` is a **hover fill**, not the brand accent. The brand accent maps to `--primary`.

```css
:root {
  color-scheme: dark;

  /* Semantic tokens (source of truth) */
  --vb-background: #0A0B0E;
  --vb-surface: #111318;
  --vb-surface-raised: #171A21;
  --vb-surface-hover: #1B1E26;
  --vb-border: #23262F;
  --vb-border-strong: #2E3340;
  --vb-input: #5E6676;
  --vb-text: #E7E9EF;
  --vb-muted: #9AA0AC;
  --vb-faint: #7C8391;
  --vb-accent: #9D8CFF;
  --vb-accent-hover: #B0A3FF;
  --vb-accent-pressed: #8877F0;
  --vb-accent-subtle: #1D1A2E;
  --vb-success: #3DD68C;
  --vb-warning: #F5B94A;
  --vb-danger: #FF6B6B;
  --vb-danger-solid: #D93A3F;

  /* shadcn/ui aliases */
  --background: var(--vb-background);
  --foreground: var(--vb-text);
  --card: var(--vb-surface);
  --card-foreground: var(--vb-text);
  --popover: var(--vb-surface-raised);
  --popover-foreground: var(--vb-text);
  --primary: var(--vb-accent);
  --primary-foreground: var(--vb-background);
  --secondary: var(--vb-surface-raised);
  --secondary-foreground: var(--vb-text);
  --muted: var(--vb-surface-raised);
  --muted-foreground: var(--vb-muted);
  --accent: var(--vb-surface-hover); /* shadcn --accent = hover fill */
  --accent-foreground: var(--vb-text);
  --destructive: var(--vb-danger-solid);
  --destructive-foreground: #FFFFFF;
  --border: var(--vb-border);
  --input: var(--vb-input);
  --ring: var(--vb-accent);
  --radius: 8px;
}
```

Expose `--vb-*` in Tailwind as `success`, `warning`, `danger`, `surface`, `surface-raised`, `surface-hover`, `border-strong`, `faint`.

---

## 3. Typography

**Families**

- **UI / sans:** `Inter` (variable), fallback `ui-sans-serif, system-ui, -apple-system, "Segoe UI", sans-serif`.
- **Mono:** `JetBrains Mono`, fallback `ui-monospace, SFMono-Regular, Menlo, Consolas, monospace`. Used for every value-like string: secret names, IDs, paths, ports, versions, commands, counts in tables, and placeholder tokens.

Self-host both as woff2 with `font-display: swap`. A privacy tool must not call a font CDN at runtime.

**Weights:** 400, 500, 600 only. No 700+.

**Scale**

| Token | Size / line height | Weight | Tracking | Tailwind | Use |
| --- | --- | --- | --- | --- | --- |
| `display` | 56 / 60 | 600 | -0.02em | `text-[56px] leading-[60px]` | Landing hero only |
| `h1` | 36 / 44 | 600 | -0.02em | `text-4xl` | Page titles |
| `h2` | 28 / 36 | 600 | -0.01em | `text-3xl` | Landing section titles |
| `h3` | 20 / 28 | 600 | 0 | `text-xl` | Card titles, dashboard page title |
| `title` | 16 / 24 | 600 | 0 | `text-base` | Card headers, dialog titles |
| `body-lg` | 16 / 26 | 400 | 0 | `text-base` | Landing paragraphs |
| `body` | 14 / 22 | 400 | 0 | `text-sm` | Default UI text |
| `small` | 13 / 20 | 400 | 0 | `text-[13px]` | Helper text, table cells |
| `caption` | 12 / 16 | 500 | 0.04em, uppercase | `text-xs uppercase` | Labels, table headers, eyebrows |
| `mono` | 13 / 20 | 400 | 0 | `font-mono text-[13px]` | Values, commands, placeholders |
| `mono-sm` | 12 / 16 | 400 | 0 | `font-mono text-xs` | IDs, timestamps, versions |
| `kpi` | 32 / 40 | 600 | 0 | `font-mono text-[32px]` | Dashboard stat numbers |

**Rules**

- Body measure: 72ch maximum. Hero headline: 20ch maximum per line.
- Numbers in tables and KPIs use `font-variant-numeric: tabular-nums`.
- Headings are sentence case. The only uppercase text is `caption`.
- Commands and paths are always mono, inline in a code chip (§5.9).

---

## 4. Shape and spacing

**Radius**

| Token | Value | Use |
| --- | --- | --- |
| `sm` | 6px | Badges, chips, placeholder tokens |
| `md` | 8px | Buttons, inputs, nav items |
| `lg` | 12px | Cards, code blocks, tables container |
| `xl` | 16px | Dialogs |
| `full` | 999px | Status dots only |

**Borders:** 1px everywhere. `border` for structure, `border-strong` for overlays, `input` for controls. Never 2px except focus rings.

**Elevation:** dark UI gets depth from surface steps, not shadows.

| Level | Treatment |
| --- | --- |
| `e0` | `background`, no border |
| `e1` | `surface` + 1px `border` (cards, sidebar) |
| `e2` | `surface-raised` + 1px `border-strong` (popover, dropdown) |
| `e3` | Dialog: `surface-raised`, `border-strong`, `0 24px 64px rgba(0,0,0,.6)` and overlay `rgba(4,5,8,.72)` |

**Spacing:** 8px grid. Tokens `4, 8, 12, 16, 24, 32, 48, 64, 96, 128`. 4px is allowed only for icon-to-label gaps and chip padding.

- Card padding: 20px (mobile) / 24px (desktop).
- Page padding: 24 / 32 / 48. Section rhythm on the landing page: 96px desktop, 64px mobile.
- Content widths: landing `max-w-[1152px]`; dashboard content `max-w-[1280px]`; dialog `max-w-[480px]` (confirm) / `640px` (forms).

---

## 5. Components (shadcn/ui)

Use shadcn/ui primitives as-is, styled with the tokens above. Variants named here are the only ones v1 needs.

### 5.1 Buttons (`Button`)

| Variant | Fill | Text | Border | Hover |
| --- | --- | --- | --- | --- |
| `default` (primary) | `accent` | `background` | none | `accent-hover`, pressed `accent-pressed` |
| `secondary` | `surface-raised` | `text` | `border` | `surface-hover` |
| `outline` | transparent | `text` | `border-strong` | `surface-hover` |
| `ghost` | transparent | `muted` | none | `surface-hover`, text `text` |
| `destructive` | `danger-solid` | white | none | darken ~8% |

- Heights: `sm` 32, `default` 36, `lg` 40. Horizontal padding 12 / 16 / 20. Font 14/500. Radius `md`.
- One primary button per view or section. Destructive actions are never primary-styled in a dialog; the confirm button in `AlertDialog` is `destructive`, the cancel is `outline`.
- Icons: 16px, 8px gap, never icon-only without `aria-label` and a tooltip.

### 5.2 Cards (`Card`)

- `surface`, 1px `border`, radius `lg`, padding 20/24. No shadow.
- Header: optional `caption` eyebrow in `muted`, then `title`.
- Stat card: `caption` label (`muted`), `kpi` value in mono, then an optional status badge or one line of `small` `muted` context.

### 5.3 Tables (`Table`) - secrets, agents, activity

- Container: card with radius `lg`, header row `caption` uppercase `muted`, 48px rows.
- Row rule: `border-b border`; hover `surface-raised`; selected `surface-hover`.
- Cells: `small`; identifiers (`secret name`, agent id, path) in `mono`; timestamps `faint`.
- **There is no value column.** A secret row shows: name, source (file, mono, muted), added, status, actions menu. The closest a value ever gets to the screen is a placeholder chip in a sanitize preview, and even there it is a placeholder, not the value.
- Empty state: centered, 20px muted icon, `title` line, one `small` muted sentence, one action.
- On narrow screens the table scrolls horizontally (`min-w-[640px]`) with the first column sticky.

### 5.4 Status badges (`Badge`)

Shape: radius `sm`, 12px text/500, 6px dot, 4px/8px padding, 1px border of the tinted color at 40%.

| Status | Text | Background | Border | Dot | Meaning |
| --- | --- | --- | --- | --- | --- |
| **Protected** | `#5BE49B` | `#0E2A1D` | `#1F5C3E` | `success` | Hooks installed and intact, daemon running, secret registered |
| **Blocked** | `#FF6B6B` | `#2C1416` | `#5C2430` | `danger` | A prompt or tool call was stopped; daemon offline; error |
| **Withheld** | `#F5B94A` | `#2A1F0E` | `#5C431C` | `warning` | Result replaced with a notice, unmanaged hooks, needs attention |
| **Neutral** | `#9AA0AC` | `#171A21` | `#2E3340` | `muted` | Not installed, unknown, off |

Icons: `shield-check` protected, `ban` blocked, `eye-off` withheld, `minus-circle` neutral. The label is always present - never a bare dot.

### 5.5 Alerts (`Alert`)

- `info`: `surface`, left border 3px `accent`, text `text`, icon `accent`.
- `warning`: background `#2A1F0E`, left border `warning`, text `warning` for the title, `text` for the body.
- `danger`: background `#2C1416`, left border `danger`, title `danger`.
- `success`: background `#0E2A1D`, left border `success`, title `success`.
- Radius `md`, padding 12/16, title 14/600, body 13/400. One action maximum (a link or a copy button).
- The daemon-offline alert is a `danger` alert with the command `veilbridge serve daemon` in a code chip and a copy button.

### 5.6 Inputs (`Input`, `Label`, `Switch`, `Select`)

- Height 36, radius `md`, background `background` (recessed), border 1px `input`, text 14, placeholder `faint`.
- Focus: border `accent` + ring 2px `accent/35` (see §9).
- Label above, 13/500 `text`, 6px gap. Helper text 12 `muted`. Error text 12 `danger` with `aria-describedby`.
- `Switch`: track `surface-hover` off / `accent` on, thumb `text`; always with a visible label and, where the consequence matters, a one-line description.
- Secret value fields are `type="password"` with `autoComplete="off"`, and the helper: "Read once and stored encrypted. It is never shown again."

### 5.7 Dialogs (`Dialog`, `AlertDialog`)

- `Dialog`: `surface-raised`, `border-strong`, radius `xl`, padding 24, title 16/600, description 14 `muted`, actions right-aligned (`outline` cancel, `default` confirm).
- `AlertDialog` for anything destructive (remove secret, turn off the gateway): title states the consequence, body names what stops being protected, confirm is `destructive`, focus starts on cancel.
- Overlay `rgba(4,5,8,.72)`, no blur. Enter: fade + scale 0.98→1, 180ms.

### 5.8 Navigation and sidebar (`Sidebar`)

- Dashboard sidebar: 240px, `surface`, right border, full height. Wordmark at top (56px row), nav items 36px height, radius `md`, 14/500, icon 16px, `muted` text.
- Active item: `surface-hover` background, `text` color, 2px `accent` left bar.
- Groups: `Console` (Overview, Secrets, Policy, Agents) and `System` (Settings), separated by a `caption` label and 24px gap.
- Bottom pinned: daemon status row - 6px dot, "Daemon running" 13px, version in `mono-sm` `faint`.
- Below `lg`, the sidebar becomes a slide-over (`Sheet`) opened from a top-bar menu button.
- Landing header: 64px, sticky, `background/80` with 8px backdrop blur, bottom border. Wordmark left, links 14 `muted` (hover `text`), one primary button right.

### 5.9 Code blocks and placeholder chips

**Placeholder chip (secret):**

```
<S1>
```

`mono` 13px, `#CFC7FF` text, `accent-subtle` background, 1px `#3B3266` border, radius 6px, padding 2px 6px, inline. Screen readers get `aria-label="S1, secret placeholder"` - never the underlying value. The chip is a label, not a button; if it ever needs a tooltip, it says "Placeholder for a secret held by the local daemon".

**Stand-in chip (personal data that keeps its shape: an email stays an email):** same geometry, neutral colors (`surface-raised` bg, `border-strong` border, `text` text) with a dotted underline and the tooltip "Stand-in for a personal value". This distinguishes "secret placeholder" (iris) from "shape-preserving stand-in" (neutral, dotted).

**Code block:**

- `background` fill, 1px `border`, radius `lg`, padding 16, `mono` 13/22, horizontal scroll, copy button (`ghost`, 16px icon) top-right that swaps to a check for 1.2s.
- Syntax is minimal: command text `text`, prompt `$` or comments `faint`, placeholder chips inline. No rainbow highlighting.
- The install block on the landing page is the only block that is allowed to be large: one line, centered, with copy.

### 5.10 Toasts (`Sonner`)

Bottom-right, `surface-raised`, `border-strong`, radius `md`, 14px text, one line, auto-dismiss 4s. Success shows a `success` icon, error `danger`. No toast for anything that deserves a dialog.

---

## 6. Motion

Short and functional. Motion explains a state change; it never entertains.

| Token | Value |
| --- | --- |
| `duration-fast` | 120ms (hover, press, color) |
| `duration-base` | 180ms (popover, dialog, toast, row update) |
| `duration-slow` | 240ms (landing section reveal, once) |
| `ease-out` | `cubic-bezier(0.2, 0, 0, 1)` |
| `ease-in-out` | `cubic-bezier(0.4, 0, 0.2, 1)` |

**Allowed:** color/opacity transitions on interactive elements; dialog/popover fade + 4px rise + scale 0.98→1; toast 8px slide; a single hero stagger on page load (3 elements, 40ms apart); one-shot section reveals on scroll (opacity + 8px rise) using IntersectionObserver; skeleton opacity pulse 1.5s.

**Forbidden:** parallax, marquee, typewriter, confetti, bouncing dots, pulsing glows, animated gradients, number count-ups.

**Reduced motion:** under `prefers-reduced-motion: reduce`, transforms are removed, durations drop to ≤120ms or zero, and the hero stagger is disabled. No state is ever conveyed by motion alone.

---

## 7. Layout

### 7.1 Landing page (one page)

Container `max-w-[1152px]`, 24/32px side padding. Sections in this order, separated by 96px (desktop) / 64px (mobile):

1. **Header (64px, sticky)** - wordmark left; links "How it works", "Agents", "GitHub" (14 `muted`); primary `sm` button "Install" right.
2. **Hero** - two columns at `lg` (text 6, demo 6), stacked below.
   - Eyebrow `caption`: `LOCAL-FIRST · FOR AI CODING AGENTS` with a small `success` dot.
   - `display` H1: "The model sees `<S1>`. Never the secret." (chip inline, hero is the one place the chip is large).
   - `body-lg` sub: "Veilbridge is a local privacy boundary for AI coding agents. A daemon on your machine holds your secrets, and hooks check every prompt, file and tool result before anything is sent."
   - CTAs: "Install Veilbridge" (`lg` primary), "How it works" (`lg` ghost).
   - Below CTAs, `small` `faint`: "Linux CLI first. Fails closed by default."
   - Demo card: a code block with a `sanitize` example (`export OPENAI_API_KEY=<S1>`) and a second line `daemon running · 12 secrets · 7 agents protected` with the status dot. Behind it, one radial iris glow at ≤8% opacity.
3. **What it does** - `h2` + three cards in a row (`md:grid-cols-3`):
   - **Stops secrets before they leave** (`shield-check`): "Prompts, mentioned files and tool calls are checked first. A secret is blocked; a tool result is rewritten to a placeholder."
   - **Fails closed** (`octagon-x`): "Daemon down, hook unreadable, timeout - the answer is no. The agent is blocked, not let through."
   - **Measured, not claimed** (`gauge`): "Every supported agent is run against planted fake secrets with and without Veilbridge. The reports are published."
4. **How it works** - a thin flow strip (`Agent → Veilbridge hook → daemon + vault → Model provider`, each node a bordered chip with `mono` labels, arrows `faint`), then three numbered steps (`01`, `02`, `03` in `mono` `accent`):
   - **01 Install the hooks** - `veilbridge hooks install claude-code`
   - **02 Teach the daemon your secrets** - `veilbridge secret import .env` ("names and values stay on your machine")
   - **03 Run the agent** - `veilbridge run claude` ("the environment is scrubbed and the model only sees placeholders")
5. **Install** - centered `h2`, one-line sub "One command, then point your agent at it.", the code block `curl -fsSL https://veilbridge.dev/install.sh | sh` with copy (the URL is a placeholder until the first release exists), then two mono lines `veilbridge hooks install claude-code` / `veilbridge run claude`, and a `small` `faint` note: "Early development: Linux and the CLI agents first."
6. **Agents supported** - `h2` + `small` muted "Seven agents today. Each one gets its own hook protocol." Grid of seven bordered tiles (`sm:grid-cols-2 lg:grid-cols-4`), each with the agent name (16/500) and a `caption` "CLI": Claude Code, Codex, Gemini CLI, Copilot CLI, Cursor, OpenCode, oh-my-pi. One muted line under the grid: "Desktop apps are not covered yet."
7. **Footer** - top border. Four columns: brand block (wordmark, one-liner, `mono-sm` `127.0.0.1` line), Product (Dashboard, Docs, Changelog), Developers (GitHub, Harness reports, Security), Legal (Privacy, License). Bottom row: "© 2026 Veilbridge" left, "Built for people who read the report" right, both `faint` `small`.

### 7.2 Web dashboard (local console)

Local console at `127.0.0.1`. Desktop-first, still usable at 768px. Shell:

- **Sidebar 240px** (see §5.8) + **main**.
- **Top bar 56px:** page title `h3` left with an optional `small` muted description; right: mono chip `127.0.0.1` with a `success` dot and "local only" `caption`, then the daemon status badge.
- **Content:** padding 32, `max-w-[1280px]`, cards on a 12-column grid.

**Pages**

1. **Overview**
   - Four stat cards: Daemon (Running + uptime / Offline), Secrets known (count, "names only"), Vault tokens (count), Agents protected (n of 7).
   - Daemon offline: stat values show an em dash `-` (unknown is not zero), and a `danger` alert with `veilbridge serve daemon` + copy.
   - Recent activity table (8 rows): time, agent, event, decision badge (Protected / Blocked / Withheld). Kinds and counts only - never a value or a matched string.
   - Setup card: three checklist rows (hooks installed, system-wide or user-level, boot service) each with a badge, plus a "Run doctor" outline button.
   - Quick actions: "Add secret", "Import .env", "Install hooks" (ghost/list rows).
2. **Secrets**
   - Header: title, description "Names and sources only. Values are never shown.", primary "Add secret", secondary "Import .env".
   - Table: Name (mono), Source (mono muted), Added, Status, row menu (Remove - `AlertDialog`).
   - Add dialog: Name (`Input`, mono) + Value (`type=password`, helper in §5.6) + "Add secret".
   - Empty state: "No secrets yet" / "Import a .env file or add one by hand."
3. **Policy**
   - Cards of switch rows, each with title, one-line description and control:
     - **Fail closed** - locked on, switch disabled, "When the daemon cannot answer, the agent is blocked."
     - **Provider gateway** - on/off; turning off opens an `AlertDialog` that names what stops being checked.
     - **Egress proxy** - on/off + allowlist tag input (`mono`, add with Enter).
     - **Personal data detection** - on/off.
   - Bottom: effective configuration as a mono key/value list (`gateway: on`, `egress: proxy`, ...) with a copy button.
4. **Agents**
   - Info alert when any install is user-level: "User-level hooks can be switched off by the agent. Install system-wide: `sudo veilbridge hooks install <agent> --managed`."
   - Table or cards: Agent (name + CLI), Hooks (Protected / Withheld / Neutral), Scope (User / System-wide), Last check (relative), Actions (Check now, Install hooks).
5. **Settings**
   - Home folder (mono path + copy), daemon version, service status (`Switch` install at login), and a "Run doctor" panel whose output is a code block of pass/fail rows.

**States:** every list has loading (skeleton rows), empty, and error (inline `danger` alert with retry). Never a spinner-only screen.

### 7.3 Responsive

Breakpoints are Tailwind defaults: `sm 640`, `md 768`, `lg 1024`, `xl 1280`.

- Landing: hero stacks below `lg`; card grids 1 → 2 → 3; install block stays one line and scrolls.
- Dashboard: sidebar is a sheet below `lg`; stat cards 4 → 2 → 1; tables scroll horizontally with a sticky first column.

---

## 8. Do's and don'ts

**Do**

- Keep the canvas dark and the accent rare.
- Use mono for anything a user could copy: names, paths, ports, versions, commands, placeholders.
- Pair every status color with a label and an icon.
- Show placeholders (`<S1>`), never values - not even masked.
- State limits in the UI: "Linux CLI first", "Desktop apps not covered", "Not installed".
- Prefer a bordered surface step over a shadow.
- Use sentence case, plain verbs, and the product's own words: protected, blocked, withheld.

**Don't**

- Don't show a secret value, a prefix, a suffix, or a "last 4" preview.
- Don't use gradients as decoration (the hero glow is the only exception), glassmorphism, or neon "hacker" green-on-black.
- Don't gamify: no streaks, scores, confetti, achievement badges.
- Don't use padlocks or eyes as a motif; the placeholder chip is the brand.
- Don't use pill-shaped cards, oversized radii, or emoji icons.
- Don't use red for anything that is merely unknown; unknown is neutral.
- Don't animate numbers, charts, or backgrounds.
- Don't use marketing claims the harness has not measured.

---

## 9. Accessibility

**Focus**

- `:focus-visible` only (never remove focus). Ring: 2px `accent` with 2px offset against the surrounding surface (`#9D8CFF` is ≥6.8:1 on both `background` and `surface`).
- Keyboard order follows reading order; the landing page starts with a "Skip to content" link.
- Dialogs trap focus, restore it on close, and close on Escape (shadcn handles this - do not override).
- Interactive targets: at least 32×32px on the dashboard, 44×44px on the landing page.

**Contrast**

- Body text ≥ 4.5:1; large text (≥24px or 18.66px bold) and UI boundaries ≥ 3:1. The `input` border exists for this reason - never lower it.
- Status meaning must survive grayscale: label + icon, not just hue.

**Semantics**

- One `h1` per page, sequential headings, landmarks (`header`, `nav`, `main`, `footer`).
- Tables use `<th scope>`; the secrets table has no value column to leak into the accessibility tree.
- Placeholder chips expose an `aria-label` ("S1, secret placeholder"), never the original value.
- Icons that carry meaning have accessible names; decorative icons are `aria-hidden`.
- Live regions (`aria-live="polite"`) for daemon status and toasts only.

**Motion**

- Honor `prefers-reduced-motion` as described in §6.
- No autoplaying media anywhere.

**Theme**

- `color-scheme: dark` set at the root so native controls (scrollbars, inputs, selection) match the canvas from first paint.
