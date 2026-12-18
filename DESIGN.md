# Veilbridge Design Standard

The design standard for Veilbridge's three surfaces: the **local web dashboard**, the **landing page**, and the **docs site**.

- **Stack:** Vite + React + TypeScript + TanStack Router + Tailwind CSS + shadcn/ui. Everything here is expressed as Tailwind-friendly tokens and shadcn/ui component variants.
- **Scope:** dark theme only. No light mode.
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

- Heights: `sm` 32, `default` 36, `lg` 40. Horizontal padding 12 / 16 / 20. Font 14/500. Radius `md` (8px) at every size - including the 44px controls in the site header. A button is never pill-shaped.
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

### 5.8 Navigation chrome (`Sidebar`, header, account menu)

**Dashboard sidebar.** 240px expanded, 56px collapsed to an icon rail, `surface`, right border, full height. The collapsed state persists (`vb-sidebar` in localStorage), the width transitions in 200ms, and the transition is removed under reduced motion.

- Wordmark row 56px. Nav items 36px, radius `md`, 14/500, 16px icon at 1.75 stroke, `muted` text.
- Active item: `surface-hover` background, `text` color, 2px `accent` left bar.
- Groups: `Console` (Overview, Secrets, Policies, Agents, Activity, Playground) and `System` (Settings, Audit, Status, Doctor), separated by a `caption` label and 24px gap.
- Collapsed: icons only, labels `sr-only`, group captions hidden, groups divided by a border. Every icon control keeps its `aria-label` and `title`.
- Bottom pinned daemon row: 6px dot + connection label 13px `muted`; below it `mono-sm` `faint`: account name · `127.0.0.1` · `vX.Y.Z`. Collapsed, it is the badge alone.
- Below `lg`, the same sidebar slides in as a sheet (`dialog`, 240px, overlay `rgba(4,5,8,.72)`) from the header menu button.

**Top bar (56px).** Breadcrumb only on the left - `section / page`, 13px, section `faint`, separator `faint`, page `muted`, truncated before the right cluster. The page title is not in the bar; it lives in the content `PageHeader`. Right: connection badge, language switcher, account menu.

**Connection badge.** `StatusBadge` tones: connecting `neutral`, connected `success`, unauthorized `warning`, forbidden/offline/unreachable/error `danger`. Labels: Connecting, Daemon running, Unauthorized, Forbidden, Daemon not running, Dashboard unreachable, Connection error. Wrapped in `aria-live="polite"`; below `sm` it is the dot plus an `sr-only` label.

**Language switcher.** Compact `Select`, 32px, `w-auto`, globe icon 14px, current language in 12px; names are self-named (§10). No flags.

**Account menu.** Avatar 32px circle: initials (two at most) in 12px/600 on `surface-raised` with a `border-strong` ring, `user` icon when no name. Menu 224px, `surface-raised`, `border-strong`, radius `md`: header with name (13/500) and email (12 `muted`, truncated), separator, Settings, Log out. While logging out the item shows a spinner and "Signing out..." and is disabled.

**Site header (landing and docs).** 64px, sticky, `background/80` with 8px backdrop blur, bottom border. Wordmark left; links 14 `muted` (hover `text`, underline scales in from the left); search trigger on docs and changelog; one primary Install button right, 44px. Below `md`, the links collapse into a top sheet opened by a 44px trigger.

### 5.9 Code blocks and placeholder chips

**Placeholder chip (secret):**

```
<S1>
```

`mono` 13px, `#CFC7FF` text, `accent-subtle` background, 1px `#3B3266` border, radius 6px, padding 2px 6px, inline. Screen readers get `aria-label="S1, secret placeholder"` - never the underlying value. The chip is a label, not a button; if it ever needs a tooltip, it says "Placeholder for a secret held by the local daemon".

**Stand-in chip (personal data that keeps its shape: an email stays an email):** same geometry, neutral colors (`surface-raised` bg, `border-strong` border, `text` text) with a dotted underline and the tooltip "Stand-in for a personal value". This distinguishes "secret placeholder" (iris) from "shape-preserving stand-in" (neutral, dotted).

**Code block:**

- `background` fill, 1px `border`, radius `lg`, padding 16, `mono` 13/22, horizontal scroll, copy button (`ghost`, 16px icon) top-right that swaps to a check for 1.2s.
- Syntax is minimal: command text `text`, prompt `$` or comments `faint`, placeholder chips inline. No rainbow highlighting. The docs site's fuller token set is in §7.4 - same one-palette rule.
- The install block on the landing page is the only block that is allowed to be large: one line, centered, with copy.

### 5.10 Toasts (`Sonner`)

Bottom-right, radius `md`, 14px text, one line, auto-dismiss 4s. No toast for anything that deserves a dialog.

Toasts are type-tinted - the tinted pair from §2.2 plus the matching icon; the body text stays `text` so it keeps AA contrast:

| Type | Background / border | Icon | Use |
| --- | --- | --- | --- |
| `success` | `#0E2A1D` / `#1F5C3E` | `success` | An action finished (hooks installed, secret added, copied) |
| `warning` | `#2A1F0E` / `#5C431C` | `warning` | A session or permission problem the user must act on |
| `danger` | `#2C1416` / `#5C2430` | `danger` | An action failed |
| `info` | `accent-subtle` / `#3B3266` | `accent` | Neutral notice with no outcome yet |

**One message per event:** a toast is for the outcome of an action, never for field validation (inline, §5.12) and never for a state that persists (one page banner). Identical messages are deduplicated within 2.5s so polls and double clicks do not stack. A toast may carry one action - Retry - and only when retrying is safe. Every toast is also announced politely to screen readers.

### 5.11 Data display

**Metric tile.** Card. Line 1: `caption` label in `muted` on the left, one 16px icon in `faint` on the right. Line 2: the KPI in `mono` 28-32/600 with `tabular-nums`. Line 3 (optional): a hint in 13 `muted`, truncated with a `title`, or a badge. While loading, the KPI is a skeleton of its final size; an unknown value is `—`, never `0`.

**Sparkline.** Inline SVG, `viewBox="0 0 100 28"`, `preserveAspectRatio="none"`, drawn at full width. One line color only (`accent`), 1.5px stroke, round caps, non-scaling stroke. No axes, grid, tooltip, fill or animation. It keeps the last 20 samples seen while the page is open and is capped to that window. Until there are 3 samples it shows a flat baseline in `border` with a "Collecting" caption; after that the line is normalized to its own min/max. An `sr-only` label names what is measured.

**Progress bar.** For a long operation that reports its own progress: 4px track `surface-hover`, `accent` fill, radius `full`, width transition 180ms. Always paired with the operation name and `mono-sm` counts ("Importing 12 of 40"). Determinate only - an unknown duration uses a pending button or a skeleton instead. `role="progressbar"` with `aria-valuemin`, `aria-valuemax`, `aria-valuenow` and an accessible name.

**Log row (Activity, Audit, Doctor).** One event per row, rows divided by 1px `border`, 8px/16px padding, no hover on rows that are not clickable:

1. Timestamp, `mono-sm` `faint`, in the user's locale (§11).
2. Agent chip, `mono-sm`, `surface-raised`, 1px `border`, radius `sm`.
3. Event, as a decision badge: Protected `success`, Blocked `danger`, Withheld `warning`, anything else `neutral`.
4. Reason, 13 `muted`, wrapping. It never contains a value or a matched string.

A line the daemon cannot parse falls back to the raw line in `mono` `muted`, wrapped, never dropped. Doctor groups the same fields by severity (problem, warn, info, ok) with a summary line first; below `md` its table becomes stacked cards.

**Pagination.** A footer bar under the list, top border, 12px/16px padding. Left: "Showing 1-20 of 137" in 13 `muted` and a rows-per-page select (10 / 20 / 50), 28px tall. Right: previous, page numbers with ellipsis when there are more than 7 pages, next. The active page is the outline button with `accent` border at 50%, `accent-subtle` fill, `#CFC7FF` semibold text and `aria-current="page"`. Previous/next keep their labels from `sm` up. A polite live region announces "Page 2 of 7". The bar disappears when there are no rows.

**Tabs.** Underline tabs: 36px, 2px bottom border, active `accent` border + `text`, inactive `muted` (hover `text`), 14/500. Full `role="tablist"` / `tab` / `tabpanel` wiring with `aria-selected`, `aria-controls` and arrow-key navigation. The panel follows immediately below the rule.

**Dropdown, select, tooltip.** Menus and select content: `surface-raised`, 1px `border-strong`, radius `md`, 14px items with 8px/12px padding, selected item `surface-hover` with a check. Icon-only triggers are square and keep an `aria-label`. Tooltip: `surface-raised`, `border-strong`, radius `md`, 12px; it never carries the only copy of essential text - the same words are in the `aria-label` or the visible label.

### 5.12 States

**Skeletons.** The shape of the final layout, not a generic block: rows `h-10 w-full`, a KPI `h-8 w-20`, a badge `h-5 w-24`, a card body as two or three lines. `surface-hover` fill, radius `md`, opacity pulse 1.5s. The container is `aria-busy="true"` with an `sr-only` "Loading {what}" line. When data arrives nothing shifts. Never a spinner-only screen.

**Pending buttons.** The spinner (16px, `animate-spin`) replaces the leading icon; the label changes to the present participle ("Saving...", "Signing in...", "Importing...", "Running doctor..."). The button reserves the wider of the two labels so the layout does not jump, and is `disabled` with `aria-busy` while pending.

**Empty states.** Centered: one 20px icon in `muted`, a 16/600 title, one 13 `muted` sentence, and at most one action. If a filter caused the empty state, the action is "Clear filters". No illustration, no second paragraph.

**One message per event:**

| Event | Where it appears |
| --- | --- |
| An action succeeded | `success` toast |
| An action failed | `danger` toast, with Retry when it is safe |
| A field is invalid | Inline under that field only - never a toast |
| A persistent state (daemon offline, session expired, user-level hooks) | One page banner (`Alert`) |
| A list is loading | Skeleton rows, never a toast |

The same message never appears in two places at once. A 401 is one toast plus the redirect to sign-in - the session handler owns it, pages do not repeat it.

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

**Forbidden (outside the exceptions below):** parallax, marquee, typewriter, confetti, bouncing dots, pulsing glows, animated gradients, number count-ups.

**Documented exceptions.** Two hero moments loop or type, and only these:

- **Typed hero terminal.** The hero terminal types its opening lines once, then settles into a working prompt. It does not replay on scroll or on a loop, and under reduced motion the lines are present from the first paint.
- **Cycling hero chip.** The placeholder chip in the hero headline cycles `<S1>` → `<E1>` → `<S2>` every 3.2s with a 250ms flip. It is decoration: the headline keeps a static `sr-only` sentence, and under reduced motion the chip stays on `<S1>`.

**Reduced motion:** under `prefers-reduced-motion: reduce`, transforms are removed, durations drop to ≤120ms or zero, and the hero stagger is disabled. The exceptions above become static. No state is ever conveyed by motion alone.

---

## 7. Layout

### 7.1 Landing page (one page)

Container `max-w-[1152px]`, 24/32px side padding. Sections in this order, separated by 96px (desktop) / 64px (mobile):

1. **Header (64px, sticky)** - wordmark left; links "How it works", "Agents", "Docs", "GitHub" (14 `muted`); primary "Install" button right. The docs search trigger appears only on docs and changelog pages.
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

- **Sidebar 240px** expanded / 56px collapsed (see §5.8) + **main**.
- **Top bar 56px:** breadcrumb only on the left - `section / page` (§5.8). No page title here. Right: connection badge, language switcher, account menu.
- **Content:** a `PageHeader` at the top of every page - 32px icon tile (`surface`, 1px `border`), page title `h1` 20/28 600, one 13px `muted` description, actions right-aligned - then padding 24/32, `max-w-[1280px]`, cards on a 12-column grid.

**Pages**

1. **Overview** - daemon status at a glance.
   - Stat tiles: Daemon (running + uptime / offline), Secrets known (count, "names only"), Vault, Agents protected (n of 7). Unknown values are `—`.
   - Requests card: 28px KPI + sparkline.
   - Recent activity table (8 rows): time, agent, event, decision badge. Kinds and counts only - never a value or a matched string.
   - Setup card: hooks layer, boot service, daemon reachable - each with a badge - plus a "Run doctor" button.
   - Quick actions: Add secret, Import .env, Install hooks, Playground.
   - Daemon offline: `danger` alert with `veilbridge serve daemon` in a code chip + copy.
2. **Secrets** - "Names and sources only. Values are never shown."
   - Tabs: Registered / Stored. Search and class filter, rows-per-page, pagination.
   - Registered table: name, class, sources, status, row menu. Stored table: metadata only.
   - Actions: "Add secret" (primary), "Import from file" (secondary).
   - Add dialog: name (`Input`, mono) + value (`type=password`, helper in §5.6).
   - Empty state: "No secrets yet" / one line / "Add secret".
3. **Policies** - what the daemon restores, and where. One switch row ("Restore reversible values in responses") with a `display only` / `never` badge, a help line, and a `warning` line: it restores on screen, never into the agent's context.
4. **Agents** - hook health per agent, as the daemon reports it.
   - Info alert when any install is user-level: install system-wide instead, with `sudo veilbridge hooks install <agent> --managed` as a code chip.
   - Table: Agent, Layer (System-wide `success` / User-level `warning`), Problems, Actions (install, repair, uninstall - each behind a `Dialog`/`AlertDialog`).
   - Empty state with a refresh action.
5. **Activity** - recent refusals, sanitized by the daemon.
   - Header action: last-updated time + a Live toggle (5s polling, paused while the tab is hidden).
   - Lines list (§5.11): search, agent filter, event filter, count, pagination.
6. **Playground** - scan or sanitize pasted text locally.
   - Textarea with examples, mode Scan / Sanitize, result as Output / Diff, history of runs.
   - Nothing leaves the machine; no real value is ever needed.
7. **Settings** - account, password, dashboard.
   - Account card: name, email (`mono`), dashboard version (`mono`), one local-account note.
   - Change password card: current, new, confirm - field rules in §7.5.
8. **Audit** - auth events and refusals, newest first, sanitized by the daemon. Same lines list, 10s polling.
9. **Status** - daemon metrics as they arrive.
   - Metric tiles with sparkline (requests), failed, latency p50/p99, memory, vault, projects, secrets, tokens.
   - Latency chart (p50/p99) with a sample count; a "collecting" line until there are 2 samples.
   - Agents table, then the runtime/memory notes in 12 `muted`.
10. **Doctor** - daemon self-checks, with a fix for every problem.
    - Header action: "Run again" (pending spinner).
    - Summary line ("All checks pass" or "N problems, M warnings"), then groups in the order problem → warn → info → ok. Each row: status icon + label, check, detail, fix. Below `md`, the same fields as stacked cards.

**States:** every list has loading (skeleton rows), empty, and error (inline `danger` alert with retry). Never a spinner-only screen. Message placement follows the one-message rule in §5.12.

### 7.3 Responsive

Breakpoints are Tailwind defaults: `sm 640`, `md 768`, `lg 1024`, `xl 1280`.

- Landing: hero stacks below `lg`; card grids 1 → 2 → 3; install block stays one line and scrolls.
- Dashboard: sidebar is a sheet below `lg`; stat cards 4 → 2 → 1; tables scroll horizontally with a sticky first column; the connection badge drops to its dot below `sm`.
- Docs: sidebar becomes an off-canvas sheet below `md` (44px trigger); the TOC rail is hidden below `xl`; the prose column goes full width with 24px padding; prev/next cards stack below `sm`; the search trigger is a 44px icon button below `lg`.
- Auth: the card stays 384px wide; only the page padding shrinks (24px).

### 7.4 Docs site

The documentation surface, served next to the landing page. Same tokens, same type, same one-accent rule; the difference is density - docs are calm and readable, not promotional.

**Shell.**

- Sticky 64px site header (§5.8), then a two- or three-column reading layout.
- **Sidebar 272px, flush left** (no gap between it and the page edge), sticky under the header at full remaining height, `surface`, right border.
  - Grouped, collapsible nav: `Getting started`, `Guides`, `Reference`. A group is a `caption` button with a chevron that rotates 90° when open; items are 32px, radius `md`, 13px.
  - Active page: `surface-hover`, medium weight, `text`. Nested groups indent behind a 1px left border (the agent submenu is the only one today).
  - Below `md` the whole sidebar is a sheet; the trigger row is 44px.
- **Prose column:** `max-w-[720px]` (about 72ch at body size), 24px padding; paragraphs and lists cap at `65ch`. Body text is 16/27; h1 36/44; h2 28/36 with a top rule; h3 18/28. Section anchors are `#` links that appear on hover or focus.
- **TOC rail 220px**, right side, `xl` and up, left border, sticky at 96px. Caption "On this page", then h2/h3 entries: 14px, h3 indented 24px against a 1px rail. Active entry (via IntersectionObserver) is `accent` text with an `accent` left border; inactive is `muted` (hover `text`).

**Command palette.**

- Trigger in the header on docs and changelog pages: 44px, `input` border, search icon `faint`, "Search docs" text, and a `⌘K` / `Ctrl K` kbd chip. Below `lg` it is the icon alone with an `aria-label`.
- `⌘K` / `Ctrl+K` toggles it; `ESC` closes it. The input row shows an `ESC` kbd hint on the right. Focus returns to the trigger on close, however it closes.
- Results are grouped per page, path as the group heading:
  - The page title first, `text` and medium.
  - Matched headings indented under a 1px left border, `muted`, with a `#` icon.
  - The matched substring is highlighted as `accent` semibold on a transparent background - never a colored marker.
- Page title and snippet match too, not just headings. At most 8 results are shown. Empty: "No results for `query`." A polite live region announces the result count.

**Page furniture.**

- **Breadcrumb** above the content: `Docs / {page}`, 12px, `faint`, current page `muted`, separated by `/`. Just one level - the sidebar is the rest of the hierarchy.
- **Prev/next cards** after the content, above the footer: two columns from `sm`, bordered `surface` cards, caption "Previous" / "Next" in `faint`, the page label 14 `text` truncated, arrow that nudges 2px on hover. First and last pages show one card.
- **FAQ accordion:** native `details`/`summary` rows divided by 1px borders, question 16/500 with a `+` icon that rotates 45° when open (300ms), answer 14 `muted` with 22px line height. No card, no shadow.
- **Callouts** (same tones as `Alert`, §5.5): radius `md`, 1px border plus a 3px left border, 16px/12px padding. `info`/`tip` are `surface` with an `accent` left border. `warning`, `danger` and `success` use the tinted pair, with the title and icon in the status color and the body in `text`. Title 14/600 with a 16px icon; body 14/400 indented under the title.

**Code blocks.**

- `background` fill, 1px `border`, radius `lg`, header with the language label (`mono-sm`, `faint`) and a copy button that swaps to a check for 1.2s. Mono 13/22, horizontal scroll, no wrap.
- Prompt lines start with `$` in `faint`.
- Inline code: `surface-raised`, 1px `border`, radius `sm`, mono at 0.875em, 2px/6px padding.

**Code token roles** - one palette, never rainbow:

| Role | Color | Example |
| --- | --- | --- |
| Prompt | `faint` | `$` |
| Command | `text` | `veilbridge`, `hooks`, `install` |
| Flag | `accent` | `--managed` |
| String | `success` | quoted values, arguments |
| URL / alias / path token | `#CFC7FF` (chip text) | `https://...`, `.env` |
| Comment | `faint` | `# comment` |
| Punctuation / number | `muted` | `=`, `:` |

Placeholder chips stay as defined in §5.9 - iris for secret placeholders, neutral dotted for shape-preserving stand-ins.

### 7.5 Auth screens

Setup and sign-in are the only screens outside the dashboard shell. One centered card, nothing else on the page.

- **Layout:** full-height `background`, content centered both ways, column `max-w-sm` (384px), 24px page padding, 48px vertical. Wordmark centered at 16px, then the `h1` (20/28 600) and one 13px `muted` description, both centered. The card sits 24px below.
- **Card:** `Card` with `surface`, 1px `border`, radius `lg`, 20/24px padding. The form stacks fields 16px apart.
- **Fields:** label above (13/500), 36px input, radius `md`, recessed `background`, 1px `input` border, 14px text, `faint` placeholder (§5.6).
  - Helper text 12 `muted` below; an error replaces it (never both).
  - Errors appear only after the first submit, never while typing the first attempt. Inline below the field, 12 `danger`, with `aria-invalid` and `aria-describedby`. No error toast for a field.
  - Email: required, and on setup it must look like an address. Password: required, at least 8 characters. Confirm: must match. Name: required.
- **Password field:** `type="password"`, `autoComplete="current-password"` on sign-in and `new-password` on setup and confirm. Setup shows the hint "At least 8 characters."
- **Submit:** full-width primary, pending spinner + present participle ("Signing in...", "Creating account...").
- **Copy:** setup "Set up the dashboard" / "One local account protects this console. It never leaves this machine."; sign-in "Sign in" / "One local account. It never leaves this machine."
- **Session expired:** the toast says "Your session expired. Sign in again." and the app returns to sign-in. If it is stated on the page: title "Session expired", body "Your session expired. Sign in again."
- **Redirects:** unregistered → setup; registered but signed out → sign-in; signed in → console. Each redirect fires at most once. While the session is being checked, show the card-sized skeleton screen, never a spinner alone.
- No social sign-in, no "forgot password" (the account is local), no "remember me".

### 7.6 Error and not-found pages

- **404 inside the dashboard:** keep the shell (sidebar + top bar), so leaving is one click. Centered block, 96px vertical padding, `h1` "Page not found" (20/28 600), one 13px `muted` sentence ("This address does not exist in the dashboard."), one `accent` text link "Go to the console". No giant "404", no illustration.
- **404 without a shell** (unknown top-level route): full-height centered, the same one line + link, nothing else.
- **404 on the docs site:** keep the site header and docs shell; same centered block with a link back to the docs overview.
- **Failed request:** an `Alert` in the page area, never a blank page. Tone by cause: 401 `warning` ("Session expired") plus the redirect to sign-in; 403 `danger` ("Refused by the dashboard"); daemon offline or 503 `danger` ("Daemon not running") with `veilbridge serve daemon` in a code chip; everything else `danger` ("Could not load {what}"). One Retry action when retrying is safe.
- Never show a stack trace, a token, a file path from the server, or a secret. The raw server message is at most a secondary line under a translated title.
- Every error page has exactly one way forward: retry, or a link to the console / docs.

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

---

## 10. Internationalization

The dashboard ships in eight languages. The landing page and docs are English-only for now.

| Code | Name shown |
| --- | --- |
| `en` | English |
| `id` | Bahasa Indonesia |
| `zh-CN` | 简体中文 |
| `ja` | 日本語 |
| `es` | Español |
| `de` | Deutsch |
| `fr` | Français |
| `pt-BR` | Português (BR) |

**The switcher.**

- A compact `Select` in the top bar: globe icon, current language, 32px tall, `w-auto`. Never a flag - a language is not a country.
- Every name is written in its own language (`日本語`, not "Japanese"), and never translated.
- The choice persists (`vb-lang`) and sets `lang` on `<html>`. First visit follows the browser, with `en` as the fallback for anything unmatched.

**Text expansion.**

- Translations grow: German, French and Portuguese run 30-40% longer than English. No fixed widths on buttons, tabs, badges or nav items that would clip a translated label - size to content (`w-auto`), or let the row wrap.
- Truncate only where the full string is available elsewhere (`title`, tooltip, or a detail view) - never a primary action or an error.
- Translate whole sentences with placeholders, not concatenated fragments: `"{{shown}} of {{total}} lines"`, never `shown + " of " + total`. Word order is not shared.
- Test every new string at the longest locale before calling it done.

**What stays untranslated** - always mono, always as-is:

- Commands and flags (`veilbridge hooks install`, `--managed`), agent ids, and the product name `veilbridge`.
- Paths, home folders, ports, host names (`127.0.0.1`), versions, and URLs.
- HTTP status codes, exit codes, and daemon log lines (the daemon's output is sanitized, not translated).
- Secret names and placeholder tokens (`<S1>`, `<E1>`).
- The status words the product treats as terms - protected, blocked, withheld - are translated in the UI, but the underlying values from the daemon stay as reported.

---

## 11. Formatting

- **Unknown is an em dash (`—`), never zero.** A missing count, an unreachable daemon, an absent version, an unparsed row - all `—`. `0` means measured zero and nothing else.
- **Uptime:** two units at most, largest first, compact - `3d 4h`, `1h 53m`, `12m 5s`, `8s`. The full form (`1 h 53 m`) is for prose and table cells only.
- **Dates and times:** always the user's locale and time zone (`toLocaleString`, `toLocaleTimeString`). Never a hand-built `MM/DD/YYYY`. Relative time ("2 min ago") only for a "last check"-style field, with the absolute time in the `title`.
- **Byte sizes:** 1024-based, one decimal above the base unit - `512 B`, `1.5 KB`, `24.0 MB`. An unknown size is `—`.
- **Counts:** `tabular-nums`, grouped by the locale, mono in tables and KPIs. The unit is in the label, not glued to the number.
- **Percent and latency:** one decimal at most (`p50 12.4 ms`), `ms` as the unit, `muted` unit text.
- **Empty strings are not data:** if a line has no reason or agent, omit the field rather than rendering `null`, `undefined` or `-`.
