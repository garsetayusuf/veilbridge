# Veilbridge Design Standard

The design standard for Veilbridge's three surfaces: the **local web dashboard**, the **landing page**, and the **docs site**.

- **Stack:** Vite + React + TypeScript + TanStack Router + Tailwind CSS (v4) + shadcn/ui. Everything here is expressed as Tailwind-friendly tokens and shadcn/ui component variants.
- **Scope:** dark theme only. No light mode.
- **Voice of the product:** a quiet security console. It shows what it checked, what it stopped, and what it does not know. It never shows a secret value.

The one-line rule everything else follows from: **show the boundary, not the secret.** The UI is about what crossed and what did not, never about what was hidden.

---

## 1. Brand direction

**Feel:** a security console, not a game or a social app. Calm, precise, local, honest. Dense where the data is dense, generous where a decision is being made. Dark, monochrome, with one cyan accent that appears only where the user acts or the eye should land.

**Reference moods (two):**

1. **Linear** - near-black canvas, layered surface steps instead of heavy shadows, tight type hierarchy, a single accent used sparingly.
2. **Tailscale's admin console** - a developer tool that tells the truth about state: clear status, plain words, no marketing gloss inside the product.

**Brand ideas to express:**

- **The veil:** things pass through a boundary and come out changed (`sk-proj-...` becomes `<S1>`). Show it with the placeholder chip, not with padlocks.
- **The bridge:** one local hop between agent and model. Show it with a simple left-to-right flow, never a network diagram.
- **Local by construction:** `127.0.0.1` is part of the identity. It can appear as a quiet mono line, not a badge.

**Mark and wordmark:** until a logo exists, use the lowercase wordmark `veilbridge` in Inter 600 with the dot of the "i" in cyan. A mark, when drawn, is a single-stroke arch (veil) over a small dot (the local daemon) - no shield-with-padlock, no wizard hat, no eye.

**Voice and copy:**

- Sentence case everywhere. No exclamation marks. No emoji.
- Say: "Fails closed." "Measured, not claimed." "Names only, never values." "Nothing leaves without a check."
- Never say: "bank-grade", "military-grade", "unhackable", "AI-powered", "zero risk". The README's honesty is the brand.
- Numbers and limits are stated plainly: "Linux CLI first", "early development".
- Actions keep one name through a flow: the button says "Add secret", the toast says "Secret added". Errors say what happened and what to do next, and never apologize.

---

## 2. Color

Dark-first. The canvas is near-black; hierarchy comes from **surface steps + 1px borders**, not from shadows or glows. One accent: cyan.

### 2.1 Core palette

| Token | Hex | Role |
| --- | --- | --- |
| `background` | `#0A0B0E` | Page canvas, app shell, code block fill, inputs (recessed) |
| `surface` | `#111318` | Cards, sidebar, table panels |
| `surface-raised` | `#171A21` | Dialogs, popovers, dropdowns, table hover, secondary buttons |
| `surface-hover` | `#1B1E26` | Ghost/outline hover, nav active, selected row |
| `border` | `#23262F` | Dividers, card outlines, table rules |
| `border-strong` | `#2E3340` | Popover/dialog outlines, outline buttons |
| `input` | `#5E6676` | Input and control boundaries (needs 3:1) |
| `text` | `#E7E9EF` | Primary text |
| `muted` | `#9AA0AC` | Secondary text, labels, table metadata |
| `faint` | `#7C8391` | Captions, timestamps, disabled-adjacent text |
| `accent` | `#00E5FF` | Cyan. Primary actions, links, focus ring, selection |
| `accent-hover` | `#5CF0FF` | Primary hover |
| `accent-pressed` | `#00BFD4` | Primary pressed |
| `accent-subtle` | `#08262B` | Placeholder chip and accent-tinted fills |
| `success` | `#3DD68C` | Protected, running, passed |
| `warning` | `#F5B94A` | Withheld, attention, unmanaged |
| `danger` | `#FF6B6B` | Blocked, offline, failed (text and icons) |
| `danger-solid` | `#D93A3F` | Destructive button fill (white text) |

### 2.2 Contrast (checked, approximate)

| Pair | Ratio | Use |
| --- | --- | --- |
| `text` on `background` | ~16.2:1 | Body and headings |
| `text` on `surface` | ~15.3:1 | Card content |
| `muted` on `background` | ~7.5:1 | Secondary text |
| `muted` on `surface` | ~7.2:1 | Table metadata |
| `faint` on `surface` | ~4.9:1 | Captions only (12-13px minimum) |
| `accent` on `background` | ~12.8:1 | Links, focus ring |
| `accent` on `surface` | ~12.2:1 | Links and focus ring inside cards |
| `background` on `accent` | ~12.8:1 | Primary button label |
| `danger` on `background` | ~7.1:1 | Error text |
| `success` on `background` | ~10.5:1 | Status text |
| `warning` on `background` | ~11.2:1 | Status text |
| white on `danger-solid` | ~4.5:1 | Destructive button label |
| `input` vs `surface` | ~3.2:1 | Control boundary (non-text, meets 3:1) |

Status badges use tinted pairs, all above 6:1: protected `#5BE49B` on `#0E2A1D`; blocked `#FF6B6B` on `#2C1416`; withheld `#F5B94A` on `#2A1F0E`; neutral `#9AA0AC` on `#171A21`.

### 2.3 Rules

- **Accent budget:** cyan covers at most ~5% of a screen. Primary button, focus ring, active nav, links, placeholder chips. Nothing decorative.
- **Never** use accent as a large background fill (except the hero's radial glow at 8% opacity or less).
- **Cyan and green are close in hue.** Never tell "protected" from "action" by color alone: protected always has a label and the `shield-check` icon; actions are buttons or links.
- **Status is never color alone.** Every status color is paired with a label and an icon or dot.
- **Never render a secret value**, not even truncated or masked. See §5.3.
- Button text on cyan is always dark (`background`), never white.
- Set `color-scheme: dark`, `<meta name="theme-color" content="#0A0B0E">`, and `::selection { background: #00E5FF33; }`.

### 2.4 shadcn/ui mapping

Important naming clash: shadcn's `--accent` is a **hover fill**, not the brand accent. The brand accent maps to `--primary`.

```css
@import "tailwindcss";
@custom-variant dark (&:is(.dark *));

/* Put class="dark" on <html>. Veilbridge is dark only. */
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
  --vb-accent: #00E5FF;
  --vb-accent-hover: #5CF0FF;
  --vb-accent-pressed: #00BFD4;
  --vb-accent-subtle: #08262B;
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
  --radius: 0.5rem; /* 8px, the `md` step */

  /* shadcn sidebar */
  --sidebar: var(--vb-surface);
  --sidebar-foreground: var(--vb-muted);
  --sidebar-primary: var(--vb-accent);
  --sidebar-primary-foreground: var(--vb-background);
  --sidebar-accent: var(--vb-surface-hover);
  --sidebar-accent-foreground: var(--vb-text);
  --sidebar-border: var(--vb-border);
  --sidebar-ring: var(--vb-accent);

  /* shadcn chart (if ever needed; keep to these) */
  --chart-1: var(--vb-accent);
  --chart-2: var(--vb-success);
  --chart-3: var(--vb-warning);
  --chart-4: var(--vb-danger);
  --chart-5: var(--vb-muted);
}

@theme inline {
  /* shadcn */
  --color-background: var(--background);
  --color-foreground: var(--foreground);
  --color-card: var(--card);
  --color-card-foreground: var(--card-foreground);
  --color-popover: var(--popover);
  --color-popover-foreground: var(--popover-foreground);
  --color-primary: var(--primary);
  --color-primary-foreground: var(--primary-foreground);
  --color-secondary: var(--secondary);
  --color-secondary-foreground: var(--secondary-foreground);
  --color-muted: var(--muted);
  --color-muted-foreground: var(--muted-foreground);
  --color-accent: var(--accent);
  --color-accent-foreground: var(--accent-foreground);
  --color-destructive: var(--destructive);
  --color-destructive-foreground: var(--destructive-foreground);
  --color-border: var(--border);
  --color-input: var(--input);
  --color-ring: var(--ring);
  --color-sidebar: var(--sidebar);
  --color-sidebar-foreground: var(--sidebar-foreground);
  --color-sidebar-primary: var(--sidebar-primary);
  --color-sidebar-primary-foreground: var(--sidebar-primary-foreground);
  --color-sidebar-accent: var(--sidebar-accent);
  --color-sidebar-accent-foreground: var(--sidebar-accent-foreground);
  --color-sidebar-border: var(--sidebar-border);
  --color-sidebar-ring: var(--sidebar-ring);
  --color-chart-1: var(--chart-1);
  --color-chart-2: var(--chart-2);
  --color-chart-3: var(--chart-3);
  --color-chart-4: var(--chart-4);
  --color-chart-5: var(--chart-5);

  /* Veilbridge extras */
  --color-surface: var(--vb-surface);
  --color-surface-raised: var(--vb-surface-raised);
  --color-surface-hover: var(--vb-surface-hover);
  --color-border-strong: var(--vb-border-strong);
  --color-faint: var(--vb-faint);
  --color-accent-hover: var(--vb-accent-hover);
  --color-accent-pressed: var(--vb-accent-pressed);
  --color-accent-subtle: var(--vb-accent-subtle);
  --color-success: var(--vb-success);
  --color-warning: var(--vb-warning);
  --color-danger: var(--vb-danger);
  --color-danger-solid: var(--vb-danger-solid);

  /* Radius scale (§4) */
  --radius-sm: 6px;
  --radius-md: 8px;
  --radius-lg: 12px;
  --radius-xl: 16px;

  /* Fonts (§3) */
  --font-sans: "Inter", ui-sans-serif, system-ui, -apple-system, "Segoe UI", sans-serif;
  --font-mono: "JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;

  /* Named type sizes so nothing needs arbitrary values */
  --text-display: 3.5rem;
  --text-display--line-height: 3.75rem;
  --text-kpi: 2rem;
  --text-kpi--line-height: 2.5rem;
}

@layer base {
  * { @apply border-border; }
  body { @apply bg-background text-foreground font-sans antialiased; }
  ::selection { background: #00E5FF33; }
}
```

Tailwind v3 projects: keep the `:root` variables and map them in `tailwind.config.ts` under `theme.extend.colors` with `var(--token)`.

Expose these Tailwind names: `success`, `warning`, `danger`, `danger-solid`, `surface`, `surface-raised`, `surface-hover`, `border-strong`, `faint`, `accent-hover`, `accent-pressed`, `accent-subtle`.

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
| `display` | 56 / 60 | 600 | -0.02em | `text-display tracking-[-0.02em]` | Landing hero only |
| `h1` | 36 / 44 | 600 | -0.02em | `text-4xl` | Landing and docs page titles |
| `h2` | 28 / 36 | 600 | -0.01em | `text-3xl` | Landing section titles |
| `h3` | 20 / 28 | 600 | 0 | `text-xl` | Card titles, **dashboard page title** |
| `title` | 16 / 24 | 600 | 0 | `text-base font-semibold` | Card headers, dialog titles |
| `body-lg` | 16 / 26 | 400 | 0 | `text-base` | Landing paragraphs |
| `body` | 14 / 22 | 400 | 0 | `text-sm` | Default UI text |
| `small` | 13 / 20 | 400 | 0 | `text-[13px]` | Helper text, table cells |
| `caption` | 12 / 16 | 500 | 0.04em, uppercase | `text-xs font-medium uppercase tracking-[0.04em]` | Labels, table headers, eyebrows |
| `mono` | 13 / 20 | 400 | 0 | `font-mono text-[13px]` | Values, commands, placeholders |
| `mono-sm` | 12 / 16 | 400 | 0 | `font-mono text-xs` | IDs, timestamps, versions |
| `kpi` | 32 / 40 | 600 | 0 | `font-mono text-kpi font-semibold tabular-nums` | Dashboard stat numbers |

**Rules**

- Body measure: 72ch maximum. Hero headline: 20ch maximum per line.
- **Heading level is semantics, size is style.** The dashboard page title is the page's one `<h1>` element, styled with the `h3` size. Never skip levels for looks.
- Numbers in tables and KPIs use `font-variant-numeric: tabular-nums`.
- Headings are sentence case. The only uppercase text is `caption`.
- Commands and paths are always mono, inline in a code chip (§5.9).

---

## 4. Shape and spacing

**Radius**

| Token | Value | Use |
| --- | --- | --- |
| `sm` | 6px | Badges, chips, placeholder tokens, tooltips |
| `md` | 8px | Buttons, inputs, selects, nav items, alerts |
| `lg` | 12px | Cards, code blocks, table containers |
| `xl` | 16px | Dialogs, sheets |
| `full` | 999px | Status dots only |

Never mix steps inside one component, and never use a larger radius than `xl`.

**Borders:** 1px everywhere. `border` for structure, `border-strong` for overlays, `input` for controls. The only exceptions are intentional markers: 2px focus ring, 2px active-nav bar, 3px left bar on alerts.

**Elevation:** dark UI gets depth from surface steps, not shadows.

| Level | Treatment |
| --- | --- |
| `e0` | `background`, no border |
| `e1` | `surface` + 1px `border` (cards, sidebar) |
| `e2` | `surface-raised` + 1px `border-strong` (popover, dropdown, tooltip) |
| `e3` | Dialog: `surface-raised`, `border-strong`, `0 24px 64px rgba(0,0,0,.6)` and overlay `rgba(4,5,8,.72)` |

**Spacing:** 8px grid. Tokens `4, 8, 12, 16, 24, 32, 48, 64, 96, 128`. 4px is allowed only for icon-to-label gaps and chip padding.

- Card padding: 20px (mobile) / 24px (desktop).
- Page padding: 24 / 32 / 48. Section rhythm on the landing page: 96px desktop, 64px mobile.
- Content widths: landing `max-w-[1152px]`; dashboard content `max-w-[1280px]`; dialog `max-w-[480px]` (confirm) / `640px` (forms).

---

## 5. Components (shadcn/ui)

Use shadcn/ui primitives as-is, styled with the tokens above. Edit `components/ui/*` once so every screen inherits the same variants; do not restyle components per page. Variants named here are the only ones v1 needs.

**Common recipe for every interactive element:** `transition-colors duration-[120ms]`, focus `focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background`, disabled `disabled:opacity-50 disabled:pointer-events-none`.

### 5.1 Buttons (`Button`)

| Variant | Fill | Text | Border | Hover |
| --- | --- | --- | --- | --- |
| `default` (primary) | `accent` | `background` | none | `accent-hover`, pressed `accent-pressed` |
| `secondary` | `surface-raised` | `text` | `border` | `surface-hover` |
| `outline` | transparent | `text` | `border-strong` | `surface-hover` |
| `ghost` | transparent | `muted` | none | `surface-hover`, text `text` |
| `destructive` | `danger-solid` | white | none | darken ~8% |
| `link` | transparent | `accent` | none | underline |

```ts
// components/ui/button.tsx (cva)
const buttonVariants = cva(
  "inline-flex items-center justify-center gap-2 whitespace-nowrap rounded-md text-sm font-medium transition-colors duration-[120ms] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:pointer-events-none disabled:opacity-50 [&_svg]:size-4 [&_svg]:shrink-0",
  {
    variants: {
      variant: {
        default: "bg-primary text-primary-foreground hover:bg-accent-hover active:bg-accent-pressed",
        secondary: "bg-surface-raised text-foreground border border-border hover:bg-surface-hover",
        outline: "border border-border-strong bg-transparent text-foreground hover:bg-surface-hover",
        ghost: "text-muted-foreground hover:bg-surface-hover hover:text-foreground",
        destructive: "bg-danger-solid text-white hover:bg-danger-solid/90",
        link: "text-primary underline-offset-4 hover:underline",
      },
      size: {
        sm: "h-8 px-3",
        default: "h-9 px-4",
        lg: "h-10 px-5",
        icon: "size-9",
      },
    },
    defaultVariants: { variant: "default", size: "default" },
  }
)
```

- Heights: `sm` 32, `default` 36, `lg` 40. Horizontal padding 12 / 16 / 20. Font 14/500. Radius `md` (8px) at every size, including the 44px controls in the landing header (use `h-11`). A button is never pill-shaped.
- One primary button per view or section. Destructive actions are never primary-styled in a dialog; the confirm button in `AlertDialog` is `destructive`, the cancel is `outline`.
- Icons: 16px, 8px gap, never icon-only without `aria-label` and a tooltip.

### 5.2 Cards (`Card`)

```tsx
<Card className="rounded-lg border border-border bg-card p-5 md:p-6 shadow-none" />
```

- `surface`, 1px `border`, radius `lg`, padding 20/24. No shadow.
- Static cards do not change on hover. Only cards that are links get `hover:bg-surface-raised`.
- Header: optional `caption` eyebrow in `muted`, then `title`.
- Stat card: `caption` label (`muted`), `kpi` value in mono, then an optional status badge or one line of `small` `muted` context.

### 5.3 Tables (`Table`) - secrets, agents, activity

- Container: card with radius `lg`, header row `caption` uppercase `muted`, 48px rows.
- Row rule: `border-b border`; hover `surface-raised`; selected `surface-hover`.
- Cells: `small`; identifiers (`secret name`, agent id, path) in `mono`; timestamps `faint`. Numbers right-aligned, `tabular-nums`.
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

```ts
// components/ui/badge.tsx (cva)
variants: {
  variant: {
    protected: "text-[#5BE49B] bg-[#0E2A1D] border-[#1F5C3E]",
    blocked:   "text-[#FF6B6B] bg-[#2C1416] border-[#5C2430]",
    withheld:  "text-[#F5B94A] bg-[#2A1F0E] border-[#5C431C]",
    neutral:   "text-muted-foreground bg-surface-raised border-border-strong",
  },
}
// base: "inline-flex items-center gap-1.5 rounded-sm border px-2 py-1 text-xs font-medium"
```

Icons: `shield-check` protected, `ban` blocked, `eye-off` withheld, `minus-circle` neutral. The label is always present - never a bare dot.

### 5.5 Alerts (`Alert`)

- `info`: `surface`, left border 3px `accent`, text `text`, icon `accent`.
- `warning`: background `#2A1F0E`, left border `warning`, text `warning` for the title, `text` for the body.
- `danger`: background `#2C1416`, left border `danger`, title `danger`.
- `success`: background `#0E2A1D`, left border `success`, title `success`.
- Radius `md`, padding 12/16, title 14/600, body 13/400. One action maximum (a link or a copy button).
- The daemon-offline alert is a `danger` alert with the command `veilbridge serve daemon` in a code chip and a copy button.

### 5.6 Inputs (`Input`, `Textarea`, `Label`, `Switch`, `Select`, `Checkbox`)

- Height 36, radius `md`, background `background` (recessed), border 1px `input`, text 14, placeholder `faint`.
- Focus: border `accent` + ring 2px `accent/35` (see §9). Error: border `danger`, text 12 `danger`, linked with `aria-describedby`.
- Label above, 13/500 `text`, 6px gap. Helper text 12 `muted`.
- `Select`, `DropdownMenu`, `Popover`: `surface-raised`, `border-strong`, radius `md`, item hover `surface-hover`, selected item shows a 16px check in `accent`.
- `Switch`: track `surface-hover` off / `accent` on, thumb `text`; always with a visible label and, where the consequence matters, a one-line description.
- `Checkbox`: 16px, radius `sm`, border `input`, checked fill `accent` with a `background` check.
- Secret value fields are `type="password"` with `autoComplete="off"`, and the helper: "Read once and stored encrypted. It is never shown again."

### 5.7 Dialogs (`Dialog`, `AlertDialog`, `Sheet`)

- `Dialog`: `surface-raised`, `border-strong`, radius `xl`, padding 24, title 16/600, description 14 `muted`, actions right-aligned (`outline` cancel, `default` confirm).
- `AlertDialog` for anything destructive (remove secret, turn off the gateway): title states the consequence, body names what stops being protected, confirm is `destructive`, focus starts on cancel.
- `Sheet` (mobile sidebar): same surface and border as `Dialog`, slides from the left, 280px wide.
- Overlay `rgba(4,5,8,.72)`, no blur. Enter: fade + 4px rise + scale 0.98 to 1, 180ms.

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

`mono` 13px, `#A5F3FC` text, `accent-subtle` background, 1px `#0F4F59` border, radius 6px, padding 2px 6px, inline. Screen readers get `aria-label="S1, secret placeholder"` - never the underlying value. The chip is a label, not a button; if it ever needs a tooltip, it says "Placeholder for a secret held by the local daemon".

**Stand-in chip (personal data that keeps its shape: an email stays an email):** same geometry, neutral colors (`surface-raised` bg, `border-strong` border, `text` text) with a dotted underline and the tooltip "Stand-in for a personal value". This distinguishes "secret placeholder" (cyan) from "shape-preserving stand-in" (neutral, dotted).

**Code block:**

- `background` fill, 1px `border`, radius `lg`, padding 16, `mono` 13/22, horizontal scroll, copy button (`ghost`, 16px icon) top-right that swaps to a check for 1.2s.
- Syntax is minimal: command text `text`, prompt `$` or comments `faint`, placeholder chips inline. No rainbow highlighting.
- The install block on the landing page is the only block that is allowed to be large: one line, centered, with copy.

**Code chip (inline command or path):** `mono` 13px, `surface-raised` background, 1px `border`, radius `sm`, padding 2px 6px.

### 5.10 Toasts (`Sonner`)

Bottom-right, `surface-raised`, `border-strong`, radius `md`, 14px text, one line, auto-dismiss 4s. Success shows a `success` icon, error `danger`. No toast for anything that deserves a dialog.

### 5.11 Tabs, tooltips, skeletons, separators

- `Tabs`: list `surface-raised`, radius `md`, padding 4; active trigger `surface` + 1px `border` + `text`; inactive `muted`. Radius of triggers `sm`.
- `Tooltip`: `surface-raised`, `border-strong`, radius `sm`, 12px text, 120ms delay.
- `Skeleton`: `surface-raised`, radius matches the real element, 1.5s opacity pulse.
- `Separator`: 1px `border`.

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

**Allowed:** color/opacity transitions on interactive elements; dialog/popover fade + 4px rise + scale 0.98 to 1; toast 8px slide; a single hero stagger on page load (3 elements, 40ms apart); one-shot section reveals on scroll (opacity + 8px rise) using IntersectionObserver; skeleton opacity pulse 1.5s.

**Forbidden:** parallax, marquee, typewriter, confetti, bouncing dots, pulsing glows, animated gradients, number count-ups.

**Reduced motion:** under `prefers-reduced-motion: reduce`, transforms are removed, durations drop to 120ms or less (or zero), and the hero stagger is disabled. No state is ever conveyed by motion alone.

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
   - Demo card: a code block with a `sanitize` example (`export OPENAI_API_KEY=<S1>`) and a second line `daemon running · 12 secrets · 7 agents protected` with the status dot. Behind it, one radial cyan glow at 8% opacity or less.
3. **What it does** - `h2` + three cards in a row (`md:grid-cols-3`):
   - **Stops secrets before they leave** (`shield-check`): "Prompts, mentioned files and tool calls are checked first. A secret is blocked; a tool result is rewritten to a placeholder."
   - **Fails closed** (`octagon-x`): "Daemon down, hook unreadable, timeout - the answer is no. The agent is blocked, not let through."
   - **Measured, not claimed** (`gauge`): "Every supported agent is run against planted fake secrets with and without Veilbridge. The reports are published."
4. **How it works** - a thin flow strip (`Agent → Veilbridge hook → daemon + vault → Model provider`, each node a bordered chip with `mono` labels, arrows `faint`), then three numbered steps (`01`, `02`, `03` in `mono` `accent`, a real sequence):
   - **01 Install the hooks** - `veilbridge hooks install claude-code`
   - **02 Teach the daemon your secrets** - `veilbridge secret import .env` ("names and values stay on your machine")
   - **03 Run the agent** - `veilbridge run claude` ("the environment is scrubbed and the model only sees placeholders")
5. **Install** - centered `h2`, one-line sub "One command, then point your agent at it.", the code block `curl -fsSL https://raw.githubusercontent.com/garsetayusuf/veilbridge/main/install.sh | sh` with copy (pre-releases are pinned with `VEILBRIDGE_VERSION=v0.1.0-alpha.2`), then two mono lines `veilbridge hooks install claude-code` / `veilbridge run claude`, and a `small` `faint` note: "Early development: Linux and the CLI agents first."
6. **Agents supported** - `h2` + `small` muted "Seven agents today. Each one gets its own hook protocol." Grid of seven bordered tiles (`sm:grid-cols-2 lg:grid-cols-4`), each with the agent name (16/500) and a `caption` "CLI": Claude Code, Codex, Gemini CLI, Copilot CLI, Cursor, OpenCode, oh-my-pi. One muted line under the grid: "Desktop apps are not covered yet."
7. **Footer** - top border. Four columns: brand block (wordmark, one-liner, `mono-sm` `127.0.0.1` line), Product (Dashboard, Docs, Changelog), Developers (GitHub, Harness reports, Security), Legal (Privacy, License). Bottom row: "© 2026 Veilbridge" left, "Built for people who read the report" right, both `faint` `small`.

### 7.2 Web dashboard (local console)

Local console at `127.0.0.1`. Desktop-first, still usable at 768px. Shell:

- **Sidebar 240px** (see §5.8) + **main**.
- **Top bar 56px:** page title (`<h1>` styled as `h3`) left with an optional `small` muted description; right: mono chip `127.0.0.1` with a `success` dot and "local only" `caption`, then the daemon status badge.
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

- Landing: hero stacks below `lg`; card grids 1 to 2 to 3; install block stays one line and scrolls.
- Dashboard: sidebar is a sheet below `lg`; stat cards 4 to 2 to 1; tables scroll horizontally with a sticky first column.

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
- Edit shared shadcn components once instead of overriding them per page.

**Don't**

- Don't show a secret value, a prefix, a suffix, or a "last 4" preview.
- Don't use gradients as decoration (the hero glow is the only exception), glassmorphism, or neon "hacker" green-on-black.
- Don't gamify: no streaks, scores, confetti, achievement badges.
- Don't use padlocks or eyes as a motif; the placeholder chip is the brand.
- Don't use pill-shaped cards, oversized radii, or emoji icons.
- Don't use red for anything that is merely unknown; unknown is neutral.
- Don't animate numbers, charts, or backgrounds.
- Don't use marketing claims the harness has not measured.
- Don't use white text on the cyan button.

---

## 9. Accessibility

**Focus**

- `:focus-visible` only (never remove focus). Ring: 2px `accent` with 2px offset against the surrounding surface (`#00E5FF` is above 12:1 on both `background` and `surface`).
- Keyboard order follows reading order; the landing page starts with a "Skip to content" link.
- Dialogs trap focus, restore it on close, and close on Escape (shadcn handles this - do not override).
- Interactive targets: at least 32x32px on the dashboard, 44x44px on the landing page.

**Contrast**

- Body text 4.5:1 or more; large text (24px or 18.66px bold) and UI boundaries 3:1 or more. The `input` border exists for this reason - never lower it.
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

## 10. Checklist for any new component

1. Uses tokens only, with no raw hex in component code (the badge tint pairs in §5.4 are the one exception).
2. Radius comes from the §4 scale; border is 1px; no shadow unless it is a dialog.
3. Has hover, focus-visible, disabled, loading, empty and error states where they apply.
4. Status has icon + label; targets meet the size minimum.
5. Never renders a secret value; identifiers and commands are mono.
6. Copy is sentence case and says what happened or what to do next.
