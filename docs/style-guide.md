# Overseer style guide

Tokens and classes live in `docs/style-guide-tokens.css`, a drop-in replacement for `src/theme.css`.
Components keep scoped `<style>` blocks for layout only; colour, type, spacing and control styling
come from the tokens and global classes below.

## 1. Principles

1. **Glanceable in 5 seconds.** The app is opened in the minute before queue pops or right after
   a game. Every page leads with the one number or decision that matters (result, record, next
   action) in big display type; detail sits below in muted text.
2. **Colour means something.** Neutral ink everywhere. Colour is reserved for meaning: gold =
   "you can act here / you are here", green/red = win/loss and +/-, blue/red/green team colours
   exactly as on the HUD. If a colour isn't carrying information, remove it.
3. **Champions are the imagery.** No decorative gradients or glows. The only rich visuals are
   splash art behind a dark fade (hero cards, HUD) and champion/item icons. Same family as
   `HudCard.svelte`: badge, big uppercase condensed name, chips, accent arrows/edges.
4. **Every verb has an icon.** Buttons that do something (Watch, Play, Delete, Upload, Refresh)
   carry a Lucide icon. Nav items, status and empty states always have one. Text-only is allowed
   for links inside sentences and for secondary "Cancel".
5. **Flat, layered, angular.** Depth comes from surface steps and 1px lines, not shadows. Corners
   are 4–6px; only switches, dots and progress tracks are round.

## 2. Typography

Bundled with Fontsource (Vite emits the woff2 into the app, so CSP `font-src 'self'` holds).

```
npm i @fontsource/barlow @fontsource/barlow-condensed @fontsource/jetbrains-mono
```

| Package | Weights | Use |
|---|---|---|
| `@fontsource/barlow` | 400, 500, 600, 700 | all UI text (`--font-ui`) |
| `@fontsource/barlow-condensed` | 600, 700, 800 | headings, champion names, big numbers (`--font-display`) |
| `@fontsource/jetbrains-mono` | 400 | logs, JSON viewer only (`--font-mono`) |

Import the `latin-*` CSS files in `src/routes/+layout.svelte` (list at the top of the tokens file).
Remove the Lato `@font-face` blocks in `src/app.css` — those files don't exist.

Why Barlow: a grotesk with a slightly squared, sporty construction (it reads like stadium/esports
signage, not like a SaaS dashboard), a true condensed sibling for HUD-style uppercase names, and
tabular figures for stats.

| Token | Size / line | Font, weight | Use |
|---|---|---|---|
| `--fs-hero` | 44 / 0.95 | Condensed 800, UPPERCASE | champion name on `.hero` |
| `--fs-stat` | 34 / 1 | Condensed 700, tabular | `.tile-value`, `.record` |
| `--fs-h1` | 28 / 1.1 | Condensed 700, UPPERCASE, +0.02em | page title (one per page) |
| `--fs-h2` | 20 / 1.2 | Condensed 700, UPPERCASE | card / sub-section title |
| `h3`, `.eyebrow` | 13 / 1.2 | Barlow 700, UPPERCASE, +0.12em, muted | section labels |
| `--fs-md` | 17 / 1.4 | Barlow 600 | row titles, emphasised values |
| `--fs-base` | 15 / 1.5 | Barlow 400 | body, controls |
| `--fs-sm` | 13 / 1.4 | Barlow 400–600 | meta, help text, buttons |
| `--fs-micro` | 11 / 14px | Barlow 700, UPPERCASE, +0.1em | badges, table headers only |

Rules: body text max 72ch. Numbers are always tabular (`font-feature-settings: "tnum"` is global).
Never set body copy in the condensed face; never set more than one line in uppercase.

## 3. Colour

### Neutrals (one blue-black ink, stepped)

| Token | Hex | Use |
|---|---|---|
| `--bg` | `#0a0d11` | window/page canvas (flat, no radial gradient) |
| `--surface` | `#11151b` | cards, sidebar, tiles |
| `--surface-2` | `#171c24` | inputs, hovered rows, `.inset` areas inside a card |
| `--surface-3` | `#1f2630` | pressed/selected, toasts, tooltips |
| `--border` | `#222a35` | dividers, card outlines |
| `--border-strong` | `#354253` | control outlines; hover → `#45546a` |
| `--text` | `#ece9e1` | primary text — 15.4:1 on `--surface` |
| `--text-muted` | `#9ba3ae` | labels, meta — 7.1:1 |
| `--text-faint` | `#6c7581` | 3.9:1: **only** ≥18px text or redundant info (placeholders, a timestamp next to its label) |

### Accent (Hextech gold)

| Token | Hex | Notes |
|---|---|---|
| `--accent` | `#c8aa6e` | primary buttons, active nav, links, section tick. 8.3:1 as text |
| `--accent-hover` / `--accent-press` | `#dcc28a` / `#b0925a` | |
| `--on-accent` | `#16120a` | text/icons on gold fill — 8.9:1 |
| `--accent-soft` / `--accent-line` | gold @ 12% / 45% | selected chip bg / border |
| `--focus` | `#f2d9a0` | focus outline |

Gold appears at most **once or twice per screen as a fill** (the primary action). Everywhere else it
is a 2–3px line or text.

### Semantic

| Meaning | Token | Hex | Contrast on surface |
|---|---|---|---|
| Win / positive / +LP / score > 0 | `--win`, `--pos` | `#34c98a` | 8.4:1 |
| Loss / negative / −LP / score < 0 | `--loss`, `--neg` | `#ef5a64` | 5.3:1 |
| Zero / neutral delta | `--neutral` | `#9ba3ae` | 7.1:1 |
| You (own champion) | `--team-you` | `#3ddc97` | matches HUD `own` |
| Our team / ally | `--team-ally` | `#4aa3ff` | matches HUD `ally` |
| Enemy | `--team-enemy` | `#ff5a5f` | matches HUD `enemy` |
| OK / feature on | `--ok` | `#34c98a` | |
| Warning (dodge penalty, missing data) | `--warn` | `#f0a93b` | 8.6:1 |
| Error / destructive | `--danger` / `--danger-fill` | `#ef5a64` / `#c23b45` | white on fill 5.3:1 |
| Info | `--info` | `#4aa3ff` | 6.7:1 |
| Off / idle | `--idle` | `#4a5565` | dots only, never text |

Soft fills: `--win-soft`, `--loss-soft` (13%) for chips and tinted backgrounds.
Never rely on colour alone: results also say "Victory"/"Defeat" or W/L; deltas carry a sign.

## 4. Spacing, radius, elevation

Spacing is a 4px grid: `--sp-1` 4 · `--sp-2` 8 · `--sp-3` 12 · `--sp-4` 16 · `--sp-5` 20 · `--sp-6` 24 ·
`--sp-8` 32 · `--sp-10` 40 · `--sp-12` 48. Inside a control: 4–12. Inside a card: 12–20.
Between sections: 32.

| Radius | Value | Use |
|---|---|---|
| `--radius-sm` | 4px | chips, badges, inputs, small buttons, rows |
| `--radius` | 6px | buttons, cards, tiles |
| `--radius-lg` | 10px | `.hero`, video player, dialogs |
| `--radius-full` | 999px | switches, dots, scrollbar thumbs — nothing else |

Elevation (no shadows on in-page content):

| Level | Treatment | Examples |
|---|---|---|
| 0 | `--bg` | page canvas |
| 1 | `--surface` + 1px `--border` + `--hairline` | cards, tiles, sidebar |
| 2 | `--surface-2`, no border | inputs, row hover, `.inset` |
| 3 | `--surface-3` + `--border-strong` + `--shadow`/`--shadow-lg` | menus, toasts, dialogs, video player |

Control heights: `--h-sm` 28 · `--h-md` 34 · `--h-lg` 42.
Motion: 120ms hover/colour, 200ms enter; `--ease` = `cubic-bezier(.2,.8,.2,1)`; respects
`prefers-reduced-motion` globally.

## 5. Icons (Lucide)

```svelte
import { Play } from "@lucide/svelte"
<Play size={16} strokeWidth={1.75} aria-hidden="true" />
```

| Context | Size | Stroke |
|---|---|---|
| Inside `.btn-sm`, chips, table cells, `.hint` | 14 | 2 |
| Inside `.btn`, inline with body text, list rows | 16 | 1.75 |
| Sidebar nav, `.btn-lg` | 18 | 1.75 |
| Page title | 22 | 1.75 (coloured `--accent`) |
| Empty state | 28 | 1.5 |

Icons inherit `currentColor`. Icon before label, 8px gap (6px in small). Icon-only buttons need
`aria-label` and `title`. Decorative icons get `aria-hidden="true"`.

**Mandatory:** every nav item; every button whose label is a verb; every status (notice, toast,
feature state); every empty state; "go to" links (`ArrowRight` trailing).

Canonical mapping (use these, don't improvise per page):

| Thing | Icon | Thing | Icon |
|---|---|---|---|
| Home | `House` | Videos | `Clapperboard` |
| Match stats | `ChartColumn` | Accept match | `CircleCheckBig` |
| Dodge timer | `Timer` | Pick & ban | `Swords` |
| Runes | `Hexagon` | Item sets | `Backpack` |
| HUD notes | `ScanEye` | Recorder | `CircleDot` |
| YouTube | `Upload` | All features | `LayoutGrid` |
| Client log | `ScrollText` | In-game log | `SquareTerminal` |
| Watch / Play | `Play` | Watch at moment | `Play` (row action) |
| Delete | `Trash2` | Edit / rename | `Pencil` |
| Refresh / retry | `RotateCw` | Open folder | `FolderOpen` |
| External link | `ExternalLink` | Go to page | `ArrowRight` |
| Settings | `SlidersHorizontal` | Add | `Plus` |
| Remove from list | `X` | Drag handle | `GripVertical` |
| Search | `Search` | Loading | `LoaderCircle` + `.spin` |
| Success | `CircleCheck` | Warning | `TriangleAlert` |
| Error | `CircleX` | Info / tip | `Info` / `Lightbulb` |
| Win | `Trophy` | Mistake / review | `Crosshair` |
| Time | `Clock` | LP | `TrendingUp` / `TrendingDown` |

## 6. Layout

- **Shell:** sidebar `--sidebar-w` (216px) on `--surface` with a right border; main region on `--bg`.
- **Sidebar:** brand wordmark in display 800 gold. Section labels `.eyebrow` (rename the layout's
  scoped `.section` to `.nav-label` to avoid clashing with the global `.section`). Items: 36px tall,
  18px icon, label 15px/500. Hover `--surface-2`. Active: `--surface-2` background, text `--text`,
  icon `--accent`, plus a 3px gold bar on the left edge (`box-shadow: inset 3px 0 0 var(--accent)`).
  Feature state: `.dot` / `.dot.on` right-aligned.
- **Page region (`.surface`):** flat, no border or background — padding 24×32, scrolls. The old
  framed "surface" card around every page is gone (it caused card-in-card).
- **Page header (`.page-head`):** icon + `h1` + one-line `.sub` on the left, page actions on the
  right, 1px bottom rule. Feature pages put the on/off `.switch` here, labelled.
- **Page body (`.page`):** column, 32px between sections, max 1280px.

**Card vs plain section.** Use a plain `.section` (eyebrow header + content directly on `--bg`) for
lists, settings groups and anything that is "part of the page". Use a `.card` only for a discrete
*object* the user can reason about on its own: a game, a video, a role config, a stat tile.
Never put a card inside a card — inside a card use `.inset`, `.rows` or a 1px divider.

```html
<div class="page">
  <header class="page-head">
    <div><div class="title"><ChartColumn size={22}/><h1>Match stats</h1></div>
         <p class="sub">42 games · last 14 days</p></div>
    <div class="actions"><button class="btn btn-ghost"><RotateCw size={16}/>Refresh</button></div>
  </header>
  <section class="section">
    <div class="section-head"><h3>Recent videos</h3>
      <a class="link" href="/videos">All videos <ArrowRight size={14}/></a></div>
    …
  </section>
</div>
```

`.section-head h3` gets the signature 3px gold tick automatically. Grids: `.grid.grid-2` (2fr 1fr),
`.grid-3`, `.grid-auto` (220px min), `.span-all`; `.stack`, `.cluster` for flow.

## 7. Components

### Hero (last game, current matchup)

```html
<article class="hero win">
  <div class="hero-art" style="background-image:url({splashUrl(champ)})"></div>
  <div class="hero-shade"></div>
  <div class="hero-body">
    <span class="badge win">Victory</span>
    <div class="hero-title">Miss Fortune <span class="vs">vs</span> Ashe</div>
    <div class="cluster">… chips: KDA, CS, <span class="chip win">+21 LP</span></div>
    <div class="cluster"><button class="btn btn-primary"><Play size={16}/>Watch</button>
         <a class="btn btn-ghost" href="…"><Crosshair size={16}/>Review mistakes</a></div>
  </div>
</article>
```

One hero per page at most (Home: last game). It's the only place splash art appears outside the HUD.

### Buttons — `.btn` + variant + size

| Class | Look | Use |
|---|---|---|
| `.btn-primary` | gold fill, `--on-accent` text | the one main action in a view (Watch, Save) |
| `.btn` (secondary) | `--surface-2`, `--border-strong` | normal actions |
| `.btn-ghost` | transparent, muted text | tertiary, toolbar, "Cancel", navigation-ish actions |
| `.btn-danger` | red outline + text, fills red on hover | Delete, Reset, Dodge |
| `.btn-icon` | square (34/28/42) | icon-only; requires `aria-label` + `title` |
| `.btn-sm` / `.btn-lg` | 28px / 42px | rows & chips / hero & empty states |

States (all variants): hover lightens one surface step (primary → `--accent-hover`);
active presses 1px down; `:focus-visible` 2px `--focus` outline at 2px offset; `:disabled` /
`aria-disabled="true"` 45% opacity, `not-allowed`. Busy: swap the icon for
`<LoaderCircle class="spin">` and set `disabled`; keep the label.
A bare `<button>` gets the secondary look automatically (via `:where(button)`) — no more white squares.
Use `<a class="btn">` for navigation that looks like a button.

### Inputs, selects, number fields

```html
<div class="field">
  <label for="delay">Accept delay</label>
  <input id="delay" class="input input-num" type="number" min="0" step="1">
  <span class="field-help">Seconds to wait before accepting.</span>
</div>
```

34px tall (`.input-sm` 28), `--surface-2` fill, `--border-strong` outline, 4px radius. Hover:
border `#45546a`. Focus: gold border + 3px `--accent-soft` ring. Invalid: `.field.invalid` → red
border + `.field-error` with `CircleX` 14. Disabled: 45%. Numbers right-aligned, tabular, `.input-num`
88px wide. Selects get a Lucide-style chevron via CSS. Search: `.input-wrap` with a leading
`Search` 16 icon. Group related fields in `.field-row`.

### Checkboxes and switches

- On/off for a **feature or setting that applies immediately** → `.switch`:
  `<label class="check"><input type="checkbox" class="switch" role="switch">Auto-accept</label>`.
  Off: `--surface-3` track, muted knob. On: gold track, dark knob. Focus: ring around the track.
- Multi-select within a form → native checkbox (`accent-color: var(--accent)`) in `label.check`.
- Always a visible text label; the label is clickable.

### Chips and tags — `.chip`

26px, 4px radius, `--surface-2` with `--border`. Optional 18px champion/item icon first; optional
remove `<button aria-label="Remove"><X size={12}/></button>` last. Toggleable chips are `<button
class="chip" aria-pressed>`; pressed = gold soft fill. Result chips: `.chip.win` / `.chip.loss`.
Chips are data, not decoration — at most one row per block.

### Badges and status dots

- `.badge` (18px, 11px uppercase, solid): roles and states — `.badge.you|ally|enemy` (HUD role
  badge), `.badge.win|loss`, `.badge.accent` (NEW), `.badge.warn`.
- `.dot` (8px): `.dot.on` feature running, `.dot` (idle) off, `.dot.warn`, `.dot.error`,
  `.dot.live` (recording, pulsing). Always next to text or with a `title`.

### List rows — `.rows` > `.list-row`

The workhorse: "Worth reviewing", recent videos, dodge history.

```html
<ul class="rows">
  <li class="list-row">
    <span class="row-time">7:42</span>
    <div class="row-main"><span class="row-title">Died without vision</span>
         <span class="row-meta">Caught in river after back</span></div>
    <button class="btn btn-sm row-action"><Play size={14}/>Watch</button>
  </li>
</ul>
```

Grid `auto 1fr auto`, min 44px, 1px separators, hover `--surface-2`. Lead slot: time
(`.row-time`, display font, gold), champion icon (32px, 4px radius) or a 16px icon. Result
rows: `.list-row.win|loss` add a 3px green/red edge. The row action is at 75% until the row is
hovered/focused; one action per row, more go behind a `.btn-icon` `Ellipsis` menu.
Clickable whole rows are `<a class="list-row">` with no extra button.

### Tables — `.table`

Header: 11px uppercase muted, sticky, `--border-strong` underline. Cells 40px tall, 1px dividers,
row hover `--surface-2`, selected `--accent-soft`. Numeric columns `.num` (right, tabular).
Sortable headers use `aria-sort`; sorted header turns gold with a `ArrowUp`/`ArrowDown` 12.
Colour deltas with `.pos` / `.neg`. Use a table for ≥3 comparable columns; otherwise rows.

### Stat tiles — `.tiles` > `.tile`

```html
<div class="tile">
  <span class="tile-label"><Trophy size={14}/>Today</span>
  <span class="record"><b class="w">3</b>W <b class="l">1</b>L</span>
  <span class="tile-sub"><span class="pos">+38 LP</span> · 4 games</span>
  <div class="pips"><span class="pip win"></span>…</div>
</div>
```

Label (micro uppercase) → value (34px condensed) → sub (13px muted). Units go in
`.tile-value small`. Win/loss numbers coloured, letters muted. One idea per tile; 3–6 tiles per row.

### Empty states — `.empty`

```html
<div class="empty">
  <div class="empty-icon"><Clapperboard size={28} strokeWidth={1.5}/></div>
  <div class="empty-title">No recordings yet</div>
  <p>Turn on the Recorder and your next game is saved here.</p>
  <a class="btn btn-primary" href="/features/Recorder"><CircleDot size={16}/>Open Recorder</a>
</div>
```

Always: icon, what's missing, how to fill it, one action. Inside small cards use `.empty.inline`.
Loading: `.skeleton` blocks shaped like the content, not "Loading…" text.

### Notices and toasts

- `.notice` (in-page, persistent): left 3px edge + icon; `.ok|.warn|.error` (default info). E.g.
  "Timeline isn't in yet" = info, dodge penalty = warn.
- `.toast` in a `.toasts` stack, bottom-right, 360px, `--surface-3` + `--shadow-lg`, icon + title +
  body + `.btn-icon.btn-sm` close (`X`). Auto-dismiss 5s for ok/info; warn/error stay until closed.
  Use `role="status"` (ok/info) or `role="alert"` (error). Updates use this, not a custom bar.

### Segmented tabs — `.segmented`

For in-page tabs (Match Stats tabs) and 2–5 option choices. Active item: `--surface-3` + 2px gold
underline, `aria-selected`/`aria-pressed` set.

### Focus and accessibility checklist

- Every interactive element has hover, active, `:focus-visible`, disabled states (provided by the
  classes; don't remove `outline` in scoped styles).
- Text contrast ≥ 4.5:1 (all `--text*` tokens except `--text-faint` pass on every surface).
- Hit targets ≥ 28px; icon-only buttons have `aria-label`.
- State is never colour-only (sign, label or icon alongside).

## 8. Don'ts

- No purple/indigo/blue-to-purple gradients, no radial "glow" backgrounds, no `text-shadow` glow
  on hover (only on text over splash art, for legibility).
- No glassmorphism/`backdrop-filter`, except text over video or splash art.
- No pill-shaped buttons or chips; no radius above 10px.
- No emoji or Unicode glyphs as icons (⌂ ▶ ⚔ ✦ ➜ →) — use Lucide.
- No card around a page, no card in a card.
- No paragraphs of grey text: lead with a number or a verb, keep helper copy to one line.
- No new colours outside the tokens; no raw hex in components.
- No bare `<button>` styling overrides like `background: none; border: none` for real actions —
  use `.btn-ghost` / `.btn-icon`.
- Don't use gold for decoration (borders on every card, gold headings everywhere). Gold = action/active.
- No Inter, no Lato, no system default stack as the design font.

## 9. Migration notes

- Global classes that existing components also define scoped (`.card`, `.tile*`, `.chip`, `.field`,
  `.segmented`, `.hint`, `.notice`, `.dot`, `.badge`, `.link`) now *also* get the global styles;
  scoped rules win where they overlap. When restyling a component, delete its scoped copy.
- HudCard/PlanCard keep their own scoped styles (they're the reference); their local `--accent`
  overrides stay valid.
- Replace emoji icons in `src/lib/nav.js` with Lucide component references per the table in §5.
- Home: last game → `.hero`; Today → `.tile` with `.record`; "Worth reviewing" → `.rows`/`.list-row`
  with `.btn.btn-sm.row-action` Watch; Running → `.chip` with `.dot.on`.
