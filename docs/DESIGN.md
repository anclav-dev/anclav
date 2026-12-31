# UI design rules

Every UI change follows these rules. The interface is built around compact,
high-density desktop ergonomics: square-ish corners, 28 px controls, 13 px text,
1 px hairlines, and no stacked shadows. These rules keep the app consistent
across every screen.

Values are desktop (the `sm:` sizes, which the app window always has). The
numbers match the shared components in `web/` (primitives, styles, shell, and
automated checks); `npm run check` in `web/` holds the rest of the code to them
(`web/scripts/checks/design.ts` and its neighbours, plus the tests in
`web/test/`). Every primitive is shown in its states in the development-only
component gallery (`web/src/features/gallery/`).

## 1. Build with the shared components

- Interactive elements come from `web/src/shared/ui`: `Button`, `IconButton`,
  `InlineButton` (`button.tsx`), `Input`, `SearchInput` (`input-group.tsx`),
  `Textarea`, `Select` and `OptionSelect` (a settings row's list), `Switch`,
  `Checkbox`, `Toggle`/`ToggleGroup`, `Menu*`, `Dialog*`, `AlertDialog*` and
  `ConfirmDialog`, `Popover*`, `Tooltip*`, `Badge`, `Kbd`, `Collapsible`,
  `Fold`, `ChoiceCard`, `Tabs` (views of one card or page, underlined or as a
  dense chip strip), `ClosableTab`, `Chip`, `RenameField`, `Slider`,
  `SidebarMenuButton`, `SidebarHeaderIconButton`, `ListRow` and
  `ListRowButton`. No raw `<button>`, `<input>`, `<select>`, `<textarea>`,
  `<a onClick>` outside them.
- The exceptions are surfaces that are not controls of a form: a terminal,
  a code editor's text area, marks inside text, tree rows. They keep their
  own markup, and their focus is shown by them or by the box around them.
- A missing look is a new **variant** in the component, not classes at the
  call site. `className` on a primitive is for layout only (margin, width,
  flex, grid placement), never for height, padding, radius, font, colour.
- A screen of settings — a profile's page, Settings — is built from
  `SettingsSection` and `SettingsRow` (`web/src/shared/ui/settings/`): a
  section title with its icon above one card, rows «title and note on the
  left — control on the right», `SettingsFooter` last, `SettingsField` for a
  labelled field in a form or a dialog.
- One meaning, one component: a picker row is `ListRow`, a row that opens
  or folds something is `ListRowButton` (`flush` when it spans a card edge
  to edge); one of a few options shown as cards is `ChoiceCard`; a link-like
  action in text is `InlineButton` (a fold or «show all» toggle is its
  `quiet` tone, a caption that opens its part `dotted`); a menu row is
  `MenuItem`; an open thing with a cross in a row of them is `ClosableTab`;
  a file, folder or comment attached to a message is `Chip`; a name edited
  in place is `RenameField`; a borderless field in a toolbar is `Input`'s
  `bare` variant.

## 2. Sizes

| Thing | Allowed | Default |
|---|---|---|
| Control height | 20 (`micro`), 24 (`xs`), 28 (`default`, `sm`, `compact`), 32 (`lg`) | 28; 24 in dense rows and toolbars; 32 for the one large action of a page or dialog |
| Icon button | 20 (`icon-micro`), 24 (`icon-xs`), 28 (`icon-sm`), 32 (`icon`) | 24 (`icon-xs`) |
| List row | 28 (dense, nav, sidebar, menu items), 32 (pickers), 44 (touch) | 28 |
| Input, select | 28; 24 (`sm`) in toolbars; 32 (`lg`) beside 32 px controls | 28 |
| Segmented control | 28 track and items | — |
| Switch | `default` 28×16 pill track, 12 knob; `sm` 24×14, 10 knob (≥ 24×24 hit-area) | `default` |
| Badge | 18 px / 12 px text, 16 px / 10 px text (`sm`), `control` 24 | 18 |
| Click target | at least 24×24 | — |

Each control is one step taller below `sm` (touch screens).

## 3. Spacing

- Tailwind's 4 px grid: `0, px, 0.5, 1, 1.5, 2, 2.5, 3, 4, 5, 6, 8, 10, 12, 16`.
  No arbitrary spacing (`p-[7px]`). The `calc(--spacing(n)-1px)` paddings that
  compensate a border live only inside primitives.
- Gaps: 4 (`gap-1`) between an icon and its label in dense rows, 6–8
  (`gap-1.5`/`gap-2`) in controls, 12–16 between groups, 24 between sections.
- Cards (`Panel`) pad 20; settings groups pad their rows, not themselves.

## 4. Type

| Token | Size / line height | Use |
|---|---|---|
| `text-3xs` | 10 / 14 | counters inside badges, tiny marks |
| `text-2xs` | 11 / 16 | metadata, timestamps, hints under rows |
| `text-xs` | 12 / 16 | secondary text, dense controls |
| `text-sm` | 13 / 20 | the app's chrome: sidebar, settings, panels, menus, buttons, dialogs |
| `text-md` | 15 / 20 | dialog titles |
| `text-base` | 16 / 24 | section titles, empty-state titles |
| `text-2xl` | 24 / 32 | page titles |

- Nothing else: no `text-[13px]`, no `text-[11px]` (use the token). Inline code
  inside prose uses one `em` token, not a new size per place. The wordmark
  (`anclav▪` in `Geist` SemiBold, at `text-wordmark` in the sidebar and
  `text-wordmark-lg` on the start screen) is the only exception.
- Line height comes with the size token; no `leading-*` on top except
  `leading-none` in fixed-height badges.
- Weights are self-hosted `Geist` static weights: `font-normal` 400 (body text),
  `font-medium` 500 (controls, labels, titles, dialog titles), and 600 for the
  wordmark only. No `font-semibold` for titles; no 700.
- Fonts: self-hosted `Geist` (`400`, `500`, `600`, local `/fonts/Geist-*.woff2`)
  for UI and `Geist Mono` (`400`, `500`, local `/fonts/GeistMono-*.woff2`) for
  code, ids, hashes, keys, model names; `tabular-nums` for counts, costs, times.

## 5. Radius

Shape scale (tokens defined in `web/src/styles/theme.css`):

| Class | px | For |
|---|---|---|
| `rounded-xs` | 2 | badges, tags, `kbd` |
| `rounded-sm` | 4 | 24 px buttons and fields, 20 px icon buttons, menu/select/command items, segmented items, tooltips, checkboxes, chips, avatars |
| `rounded-md` | 6 (= `--control-radius`) | buttons, inputs, selects, segmented track, rows, cards, alerts, menus and popovers, code blocks, image tiles |
| `rounded-lg` | 8 | setting groups, page panels, toasts |
| `rounded-xl` | 10 | dialogs (`DialogPopup`, `AlertDialogPopup`) |
| `rounded-2xl` | 12 | the lock screen |
| `rounded-full` | — | status dots, avatars, switches, progress bars, scrollbar thumbs |

Nothing else: no `rounded-3xl`, no arbitrary radius (`rounded-[inherit]` is
fine), no pill buttons, toggles, inputs or chips. A nested box takes the next
step down.

## 6. Colour

- Only semantic tokens, aligned to anclav's matte Carbon dark palette
  (pure neutral gray — zero brown tint, zero grain noise, zero glow): canvas
  `--background` / `--chrome` (`#141414`), recessed sidebar and card/well
  surface `--sidebar` / `--card` (`#080808`), dialog surface `--popover`
  (`#171717`), popup surface `--popup` (`#1b1b1b`), form field and raised
  control fill `--field` / `--secondary` / `--muted` (`#1e1e1e`), hover and
  selected surface `--accent` (`#262626`), hairline border `--border`
  (`#262626`), subtle control and popup border `--input` / `--popup-border`
  (`rgba(186, 186, 186, 0.1)`), primary ink `--foreground` (`#ededed`),
  secondary ink `--muted-foreground` (`#a1a1a1`), subtle ink `--placeholder` /
  `--secondary-label` (`#8c8c8c`, ≥ 4.5:1 on `#1e1e1e` and `#171717`), brand
  accent `--primary` / `--brand-accent` (`oklch(0.57 0.175 45)` / `#c64a00`,
  ≥ 4.5:1 with `#ffffff`), `--success` (`#3ca370`), `--destructive`
  (`#cf4a44`), `--warning`, `--info`, `sidebar-*` (defined in
  `web/src/styles/theme.css`). No hex, rgb, oklch or Tailwind palette colours
  (`blue-500`) in components.
- Opacity steps are a fixed ladder too. Allowed modifiers: `/4 /8 /16 /24 /32
  /48 /64` for tinted surfaces and `/40 /50 /60 /70 /80 /90` for text, borders
  and hovers — 13 steps, nothing else (no `/15`, `/85`, `/[0.035]`).
  Prefer the named state tokens:
  - row hover: `bg-accent/60`; row selected: `bg-accent`;
  - border: one 1 px width; `border-input` (`rgba(186, 186, 186, 0.1)`,
    controls), `border-border` (`#262626`, cards and structural dividers) and
    `border-border/60` (quiet internal dividers), no other opacity. Setting
    groups, page panels and the segmented track use the 1 px `hairline` ring or
    `border-border`; a ring never stands in for a border elsewhere;
  - text: `text-foreground`, `text-muted-foreground`, `text-placeholder`.
- Categorical colours (profile tags, account dots) come from one
  `--tag-1…8` token set (`bg-tag-N/16`, `text-tag-N-foreground`;
  `web/src/styles/design-tokens.css`).
- Icons are plain `currentColor` (usually `muted-foreground`). Yellow
  (`warning`) and red (`destructive`) only on icons that report a problem.
  Provider logos keep their brand colours. The terminal's colour themes (the
  sixteen colours programs in the shell paint with) are data, in one file
  (`web/src/features/terminal/themes.ts`); its frame and text around them use
  the tokens. The colours code is painted with (a file's text in «Files», a
  code block in a Markdown page) are the same kind of exception: data, by the
  highlighter's scope names, in one file (`web/src/shared/ui/syntax-theme.ts`);
  the line numbers, the frame and plain text use the tokens.
- The wordmark (`anclav▪`, `web/src/shared/ui/wordmark.tsx`,
  `web/src/styles/wordmark.css`) is flat lowercase `anclav` in `Geist`
  SemiBold (`-0.04em`, `#ededed`) paired with a crisp `oklch(0.57 0.175 45)` /
  `#c64a00` micro-square (`6×6 px` in the sidebar, scaled on the start screen
  and rail; `translate="no"`). Zero gradient, zero separate display font.
- The app has one look — dark — and no theme choice: no light palette, no
  `dark:`/`light:` class variants, no `prefers-color-scheme`, `color-scheme:
  dark` on the root (checked: `theme variant` in
  `web/scripts/checks/design.ts`, `theme queries` in
  `web/scripts/checks/css-census.ts`; `web/test/architecture/one-dark-look.test.ts`).
  Text contrast at least 4.5:1, icons
  and borders of controls at least 3:1.

## 7. Icons

- `lucide-react`, stroke 2. Our own marks only for providers and the app.
- Sizes: 12 (`size-3`, micro controls, badges), 14 (`size-3.5`, xs/sm
  controls and dense rows), 16 (`size-4`, default controls, nav), 20
  (`size-5`, empty states). Inside `Button`/`Badge` let the component size
  the icon.
- A section title and every settings row lead with a 16 px icon
  (`SettingsSection` `icon`, `SettingsRow` `icon`), plain colour; the row's
  note lines up under its title, not under the icon.
- An icon inside a labelled control has `aria-hidden`. An icon-only button
  (`IconButton`) has `aria-label` and a hover hint with the same words
  (§15, «Hover hints»).

## 8. States

Every interactive element has, through its component:

- **hover:** background step (`bg-accent/60` for rows and ghost buttons) or
  the variant's own; no hover on touch-only paths (`any-hover:`).
- **focus-visible:** the shared ring (`ring-2 ring-inset ring-ring
  ring-offset-1`); never `outline-none` without it. `--ring` is `transparent`
  by default (so clicks and programmatic focus never flash an outline) and
  switches statically to the calm theme-adaptive neutral `--ring-tab` while
  `Tab` navigation is active (`data-tab-focus="on"`, `shared/lib/tab-focus.ts`).
  Text inputs highlight their border (`focus-within:border-foreground/50`).
- **pressed:** `scale-[0.98]` (90 ms `duration-press`) on buttons, `data-pressed` styles on toggles.
- **disabled:** 64 % opacity, `cursor-not-allowed`, no hover; a disabled
  primary turns grey.
- **loading:** always visible — a skeleton in the shape of the content or a
  spinner in the control (`Skeleton`, `RowsSkeleton` in `skeleton.tsx`, a
  `Spinner` inside the `Button`); never an empty area. Long lists render
  through `NearView` (`web/src/shared/ui/near-view.tsx`).
- **error / empty:** a reason and a way out; "nothing found" after a filter
  differs from "nothing yet".
- Cursor: `pointer` on everything clickable, `text` on editable text.

## 9. Density and layout

- Dense desktop layout: 24–28 px rows in panels and navigation, 12–13 px text.
- Dialogs take their width from a small token set
  (`max-w-dialog-sm/md/lg/xl` = 32/36/48/64 rem) and hug their content snugly
  by default, capped by `--dialog-height` (`dialog-h-xs/sm/md/lg/xl` =
  16/32/36/40/44 rem, default 40 rem) and the viewport height so forms and
  confirmations never leave empty voids while overflowing bodies scroll inside
  `DialogPanel`. Scrollable lists, logs and inspectors (`ConnectionLog`,
  `EventsSection`, `JournalEntryDialog`, `ProfileSwitcher`, `ReviewDialog`) pass
  `fixedHeight` to `DialogPopup` so the window keeps a steady tall height across
  loading, filtering and tab switches.
- Long logs and tables load by page on scroll; compact resource lists in
  Settings (saved proxies, remote servers) paginate in short 5-row pages so a
  settings card never stretches past the viewport.
- Right click opens our own menu (`ContextMenuHost` in the shell,
  `web/src/shared/ui/context-menu.tsx`): a surface with actions gives its
  items with `useContextItems`; elsewhere a field, a link or selected text get
  the common ones; nothing to offer — no menu. The system menu never shows.
- The sidebar (`web/src/app/AppSidebar.tsx`) hides with ⌘B and slides out
  over the page from the window's left edge while hidden; in Settings on a
  window up to 1440 px it folds to a rail of icons
  (`web/src/features/sidebar-rail`); below 900 px it is a menu behind a
  button. Its width is dragged by its edge (`app/PanelEdge.tsx`,
  `shared/lib/panel-size.ts`). What it lists follows the page shown (§17).

## 10. Layers (z-index)

Only through named tokens (utilities `z-raised` … `z-gate`, defined in
`web/src/styles/design-tokens.css`), from low to high:

| Token | Value | For |
|---|---|---|
| `--z-raised` | 10 | overlays inside one panel, sticky table heads |
| `--z-sticky` | 20 | sticky bars, toasts' stack container |
| `--z-sidebar` | 40 | narrow-window sidebar, drawers |
| `--z-sheet` | 46 | docked sheets |
| `--z-dialog` | 50 | dialogs and their backdrop |
| `--z-toast` | 100 | toasts |
| `--z-popup` | 130 | menus, popovers, selects (open above dialogs) |
| `--z-tooltip` | 140 | tooltips |
| `--z-gate` | 200 | the lock screen, the start screen |

`z-0`, `z-1`, `-z-1` are allowed only inside an element with `isolate`.

## 11. Motion

- Durations: 90 ms (press), 140 ms (hover, colour), 160 ms (popups, dialogs,
  switches, folds, page/section entrance `animate-enter`), 220 ms (large
  surfaces) — `duration-press`, `duration-hover`, `duration-popup`,
  `duration-surface`. Longer only for skeleton breathing.
- Easing: `--ease-out` (`cubic-bezier(0.23, 1, 0.32, 1)`) for entrances,
  controls, dialogs (`scale-[0.98]` + opacity in 160 ms `duration-popup`), and
  popups; `ease-in-out` for moving, `--ease-drawer` for sliding surfaces. No
  `linear` for UI, no `transition-all`.
- Animate `opacity`, `transform`, colours. Width/height only for the
  resizable panel, through one shared helper.
- A field that was filled for the person (`shared/ui/field-feedback.tsx`):
  a check mark drawing itself in 400 ms (`animate-check-draw`) over a
  `success` tint, a 1.2 s hold, a `duration-popup` fade; a failed fill
  shakes once (`animate-shake`, 300 ms). Both are dropped or made instant
  under reduced motion.
- Reduced motion is respected everywhere (global rule in `web/src/main.css`;
  new animations add `motion-reduce:`).

## 12. Shadows

Only what floats has a shadow: `shadow-popup` (menus, selects, popovers,
tooltips, toasts) and `dialog-glass` / `shadow-dialog` (dialogs: a crisp 1 px
`--hairline-strong` ring and a quiet drop, no border). Cards, panels, inputs, buttons, toggles and
checkboxes have none — never a border, a fill and a shadow on
one element (popups, §15, are the one thing that has all three); the
primary button is a fill. Elevation comes from surface lightness.

## 13. A screen that lists things

The reference is a profile's Overview card
(`web/src/features/profile/OverviewSection.tsx`) and the «Panel» card
of the component gallery (`PanelSection` in
`web/src/features/gallery/DisplaySections.tsx`). Any screen that shows
several things of one kind (profiles, devices, network exits, keys, accounts)
follows the same rules:

- **One card per kind.** A section title, and at most one action beside it
  (`Button` `xs` `outline`, «+ Add …»). The things are rows inside that one
  card, split by hairlines. No card per thing, no nested cards.
- **A row is one line:** the thing's icon (16 px), its status as a dot on the
  icon's corner, the name (`font-medium`), then one quiet summary
  (`text-xs text-muted-foreground`): state first, then two or three key
  facts joined with « · ». The summary truncates; it never wraps to a
  second line and never repeats the name or the section title.
- **The dot means one thing everywhere:** green — works, grey — off or not
  set up, yellow — needs attention, red — broken, blue — the one in use now
  among several that work. When the colour alone could be misread (two rows
  both «signed in», one blue), the summary says the word too («In use»).
- **Details fold under the row,** opened by the whole row with a chevron at
  its right end. Settings of one thing live in its fold, not on separate
  screens or tabs. A fold holds label–control rows, a sub-list with the same
  row anatomy (no card of its own) and «+ Add …» as the last quiet row.
- **Actions:** at most one visible action on the right of a row — the one the
  thing needs now («Sign in», «Retry»), `xs` `outline`. Everything else
  (rename, check, make default, remove) goes into the row's «⋯» menu.
- **A choice of two or three modes** is a segmented control on the right of
  a label row («Access: Subscription | API key»), not radio cards.
- **Words:** no paragraph that explains the screen; no caption that repeats
  what the control already says; a state is one or two words («Signed in»,
  «Not signed in»), the reason only when it is not the normal state.
- **A hint where a question may arise:** a settings row whose meaning or
  consequence is not plain from its title (what MIDR is, what new identifiers
  change, what a browser's noise does, that a size is a real limit) gets one
  short line under its title (`SettingsRow` `description`): what it does or
  changes, in plain words. One line, never a paragraph, never the title again,
  never a list of hosts; not a tooltip. A row whose title says it all gets none.
- **Loading** is `RowsSkeleton` with the expected number of rows; an empty
  list is one quiet row with the «+ Add …» action, not an illustration.
- When a second screen needs the same row, it moves to `web/src/shared/ui` as
  a general row component instead of being copied.

## 14. A screen of numbers

The main Overview (`web/src/features/profiles/OverviewPage.tsx`) sums the
profiles up. Any screen that shows numbers at a glance follows it:

- **Only real numbers,** each with its name; one not come yet is a skeleton of
  its shape, never a zero.
- **A strip of KPI cards** (`StatStrip`, `Stat` in `web/src/shared/ui/stat.tsx`):
  equal `--card` (`#080808`) cards (`grid-cols-2 lg:grid-cols-4 gap-3`) with a 1 px
  `--border` (`#262626`) hairline border (`rounded-lg`, zero shadows, zero nested borders),
  top 12 px label + 14 px plain icon, 24 px (`text-2xl`) `font-medium tabular-nums`
  number, and 11 px (`text-2xs`) concise facts joined with « · ». A line of
  several facts («profiles 6.3 GB · images 2.1 GB») breaks after a « · », never
  inside a fact, and is never cut short.
- **A number told more fully** is a `StatCard` (same file): the card's
  heading with its icon, the number with what it counts quieter after it
  («12 min today»), one quiet line, then at most what shows it (a chart, a line
  with a dot). Such cards stand side by side, equal, and stack on a narrow
  window. Only the headings carry icons; a line inside a card has none.
- **Quiet data is said as numbers:** «0 min today», «0 this week»; never a
  «Nothing yet» line per value, never a card of empty rows. A part of a line
  that has nothing to name (the busiest of a quiet week) is left out.
- **Charts** are small and quiet: `DayBars`, inline SVG, one series, bars in
  `muted-foreground`, the latest in the accent, an empty day a hairline; the
  days named under the bars, the whole chart in words for a screen reader. No
  chart library, no legend for one series, no hover (tooltips are only for
  icon buttons). A number over time is the one shared `TimeChart`
  (`web/src/shared/ui/time-chart.tsx`): the last 5 minutes by default, a thin
  bar per 2-second column (the highest in it for a load, the latest for a
  level), on a fixed scale (a share of the most it can be), the newest in the
  accent, said under it («Last 5 minutes»). Its past comes from the app,
  which keeps each running machine's use for 15 minutes outside the page
  (`api.usageHistory`, fed by the readings the pages already make), so a
  chart shows the past minutes the moment it opens and moves on with each
  reading — no reading of its own when nothing is open. The app keeps the
  running machines' sum the same way, for the Overview's CPU and RAM cards,
  where it is the compact `size="sm"` chart on a scale just above its highest. A profile's
  «Processes» draws the same (a Direct VPS, which the app keeps no history
  of, from its samples since the list opened).
- **One thing in one place:** several of one kind (the machines) are one
  unified card (`Panel flush`, `h-10` header with `Machines · N`, compact sort
  selector and `+ New profile`) of rows (`OpenRow` in `web/src/shared/ui/list-row.tsx`,
  split by hairlines), each row all of that thing on one line — its state as a
  dot, its name, its facts, small bars, installed harnesses, quick power action —
  and the whole row opens it; small controls in it (an address shown on a click,
  start/stop) stay their own. What a thing needs is a quiet line under its row
  with a problem icon and its one action (`Button` `xs` `outline`); nothing when
  all is well — no «All is fine» row, no separate list of problems. A thing that
  is off reads quieter.
- **A one-line «Continue» strip** sits directly under the KPIs when profiles
  exist: the last three profiles in use as compact 28 px `surface` buttons, with
  the ⌘K profile switcher on the right. «Last in use» is what the data already
  says, nothing kept for it.
- **A fresh install** (zero profiles and no active loading or error) shows a
  calm centered empty state (`EmptyOverviewState` in `OverviewPage.tsx`) instead
  of empty KPI cards: `Wordmark` (`markOnly`), «Create your first profile», a
  `Panel flush` card with «Import…» and primary «+ New profile», a single quiet
  capabilities line, and a «Connect a remote server» link.

## 15. Popups

Everything that opens over the page and closes again — a select's list
(`Select`, `OptionSelect`), a menu and a context menu (`Menu*`,
`ContextMenuHost`), a combobox's list (`SearchSelect`), a popover
(`Popover*`), a tooltip, a toast — is one surface, `popup-surface`
(`web/src/styles/theme.css`), drawn by those components; a screen never styles
its own.

- **Surface:** opaque `--popup` (`#1b1b1b`), one step lighter than dialogs
  (`--popover`, `#171717`) and above the canvas (`--background`, `#141414`) and
  recessed cards (`--card`, `#080808`); no glass, no blur. A 1 px
  `--popup-border` (`rgba(186, 186, 186, 0.1)`) all around, `rounded-md`,
  `shadow-popup`. Tooltips take `rounded-sm`.
- **Rows:** 28 px (`MenuItem`, `SelectItem`, combobox rows), `rounded-sm`,
  `p-0.5` around them. Hover and keyboard focus are `bg-accent`, which the
  surface makes `--popup-accent` (`#262626`): the row under the pointer reads
  on the surface.
- **Chosen:** a check mark (`CheckIcon`, 14 px) at the row's right end, in a
  slot every row keeps, so the list does not shift; no tint of its own. The
  same in a select, a combobox, a radio menu and a checkbox menu (`switch`
  rows keep the small switch there instead).
- **Inside:** separators `MenuSeparator` (1 px `bg-border`, inset 8 px); a
  group's title `MenuGroupLabel` (`text-xs`, muted); a shortcut `MenuShortcut`
  and a trailing value `MenuItemDetail` right-aligned in `secondary-label`;
  icons before a label 16 px in `muted-foreground`; destructive rows red text.

### Hover hints

A hint (`web/src/shared/ui/hint.tsx` over `Tooltip*`) is one short line that
makes a control or a state plainer: what a button or a menu row does, what a
status dot, badge or number means and what to do about it, how two look-alike
actions differ, why a control is disabled, a cut text's full value.

- **Words:** plain, no jargon, at most ~80 characters, one line; never the
  visible label again. A control whose label says it all gets none; nor do
  resize handles, drag edges and empty areas. Settings rows keep their line
  under the title (§13) instead.
- **Timing:** one for the window (`TooltipProvider`): it opens after the
  pointer rests 450 ms, at once on the next hinted control within 400 ms
  (along a toolbar or a menu), at once on keyboard focus; it closes on leave,
  on a press and when its list scrolls.
- **Look:** the popup surface, `rounded-sm`, `text-2xs` medium; a second grey
  line (`hint`) only for an icon-only button's «what it does» under its name
  or a disabled control's reason; the keys that do the same as a keycap at
  the right end (`action` for the person's live binding, `shortcut` for fixed
  keys). Fade and a 3 % scale over `duration-popup`, none with reduced motion.
- **Place:** above the control (`side="top"`), below for a top bar or a
  window's title bar, right under the control (`IconButton` and
  `HeaderControls` `hintSide="bottom"`), never over the content; always
  whole inside the window — the shared `TooltipPositioner` flips it to the
  free side and slides it in from an edge, never wider than the room
  (`shared/ui/hint-placement.ts`), for every hint at once; a menu
  row's hint opens beside the menu (`MenuItem` `hint`, `MenuAction.hint`), so
  it never covers the next row; the popup takes no pointer.
- **Parts:** `Hint` around one control (`wrap` for one that can be disabled);
  `IconButton` `hint`/`action`/`disabledHint`; `Dot` `hint` (the dot takes the
  pointer a little around itself); `FullText` for a cut value; `withHint` in a
  shared component. A native `title` attribute is never used.
- **Not only for the mouse:** a `Hint`'s words (and an `IconButton`'s grey line
  or disabled reason) are also the control's accessible description
  (`aria-describedby` to a hidden node kept apart from the page); a disabled
  control's hint box and an error line take keyboard focus, which opens the
  hint. A hint that comes and goes keeps its control mounted (and focused). A
  label or hint holding a machine's text shows its hidden characters marked.

## 16. The start screen

While the app starts (`web/src/app/StartScreen.tsx`, `StartGate.tsx`): the
window's black (`bg-chrome`), the wordmark large (`Wordmark` `large`,
`--text-wordmark-lg`) in the middle with one quiet `text-sm` line under it —
what the app is doing («Starting…», «Loading profiles…»), or why it could
not start and «Retry». It shows only when starting takes longer than 150 ms
(counted from the window's opening), fades in once and is gone the moment the
profile list arrives; it never comes back after. The first run walks through a
full-screen multi-step setup (`app/OnboardingScreen.tsx`,
`OnboardingLookStep.tsx`, `OnboardingReadyStep.tsx`) before the main shell:
choosing where machines run (this computer or a remote server), appearance and
behaviour defaults, and opt-in anonymous telemetry (off by default), with a
compact language picker at the top right and an unobtrusive «Skip» escape. When
a local guest image is still missing or outdated, `app/ImageGate.tsx` shows
`app/NoImageScreen.tsx` with the download `Progress` and «Download», «Cancel»,
«Import…», and «Later» actions (re-openable anytime from Settings or a
missing-image toast). Every full-screen gate and top bar keeps a 44 px
`data-tauri-drag-region` strip across the top and avoids placing interactive
buttons inside the right 138 px (`--desktop-win-controls-inset`) reserved for
window controls.

## 17. Navigation and the window's layout

The window uses a two-column desktop layout (`web/src/app/App.tsx`): the
persistent left sidebar (`AppSidebar.tsx`) flush from `y = 0`, and the main
workspace column beside it. On an active profile, the main column renders the
unified 40 px `ProfileTopBar` above one of three focused workspace surfaces
(`hub`, `FilesWorkspace.tsx`, or full-bleed `BrowserWorkspace.tsx`) plus the
resizable bottom `TerminalDrawer.tsx` (`app/workspace-mode-model.ts`,
`app/workspace-mode-store.ts`).

- **Straight edges, hairlines between.** No inset card, no rounded corner:
  the main column meets the sidebar along a 1 px vertical hairline
  (`border-border/60`), and its top bar (the height of the sidebar's top row,
  `--workspace-topbar-height`) has one under it. On macOS the system window
  buttons sit directly inside that unified 40 px header row (`styles/desktop.css`)
  with no extra strip above the frame.
- **The sidebar is always persistent.** On Overview, a profile's page, Settings,
  or the gallery, the left sidebar keeps «Overview» on top, the profiles & folders
  list in the middle (highlighting the active profile for 1-click switching), and
  «Search ⌘K» + «Settings» at the bottom. Entering a profile never wipes the
  profile list; `ProfileTopBar` (`app/ProfileTopBar.tsx`) lays out
  `● name ⋯ · US · 2.8 GB · ⎓ 4 ports … [Files | Terminal | Browser] … [Connect app] ⚙`:
  the `⋯` menu right after the name; the exit (its short country code; no emoji in the UI),
  memory and ports as plain items (a background only on hover); the workspace
  mode controls in the middle; the primary action, then ⚙ (the profile's full
  settings) last. ⌘K goes to a profile from anywhere
  (`app/ProfileSwitcher.tsx`); ⌘1…⌘9 switch to profiles in the sidebar's order.
- **One page at a time.** The main column shows the place in the address
  (`app/useAddress.ts`): the Overview, a profile's active surface (`hub`,
  `files`, or `browser`), Settings (its own page, the sidebar folded to a rail
  on a narrow window), or the gallery. Back returns to the place before.
- **Files workspace (`app/FilesWorkspace.tsx`).** Opened from the top bar or
  ⇧⌘F, `FilesWorkspace` pairs `FileExplorer` (`features/files/FileExplorer.tsx`:
  filter input, upload, «collapse all», «⋯» menu for reload / hidden files /
  whole machine from `/`, 24 px tree rows indented 12 px a level, and active
  `TransferRows`) beside tabbed file previews (`FilePane`,
  `features/files/FilePane.tsx`). Single-clicking a file opens or focuses a
  preview tab (`preview: true`, italic title); double-clicking or middle-clicking
  pins it. Each file path opens in at most one tab (`FileGlyph` + basename,
  full path as title); renaming or deleting a file or folder updates or closes
  matching open tabs. When the machine is stopped, a calm compact placeholder
  («Machine is stopped» + «Start») sits inside the workspace.
- **Bottom terminal drawer (`app/TerminalDrawer.tsx`).** Docked cleanly across
  the bottom of a profile's main column (`DEFAULT_TERMINAL_HEIGHT` 260 px,
  clamped between 160 px and 75 % of the workspace height via drag edge), the
  drawer supports multiple shell tabs (⌘J toggles the drawer, ⌘T opens a new
  terminal tab), a side-by-side 50/50 split (`toggleSplitTerminal`, ⌘\), and
  full-area maximize (`toggleMaximizeTerminal`, ⇧⌘↵) without disturbing the
  sidebar. Non-visible tabs keep their shells running; closing a running shell
  tab asks once according to the terminal setting. A new shell's greeting is
  laid out for the real measured width once fitted. ⌘W closes the active tab
  (⇧⌘W closes the window; Ctrl+Shift+W off macOS so Ctrl+W stays the shell's).
- **Embedded browser workspace (`app/BrowserWorkspace.tsx`).** Full-bleed view
  inside the main column (⇧⌘B), auto-entered once on running browser-only
  profiles unless the user picked another surface. Popping out detaches into a
  standalone window without stopping the browser, and closing that window
  returns it to the app cleanly.
- **Kept per profile** across launches (`app/workspace-mode-persist.ts`): the
  active surface, open file tab paths (never file content), terminal drawer
  open/height/tabs/split state. Transient browser navigation requests are never
  persisted.
- **A profile's settings** open docked at the side (its header a menu of the
  sections) or expanded over the area: then the sections are a list on the
  left inside the panel (`ProfileSettingsNav`), drawn as the Explorer's file
  tree beside its files — an icon and a label per row, the chosen one marked,
  nothing after the label — and the content on the right under a header with
  only «⤡» and «✕» (the profile's name is in the top bar). ↑/↓ move along the
  list. The top bar's exit, memory and ports items each open a small popover
  under them whose button opens the expanded settings at that section.
- **Windows and panels** close the same way everywhere; their controls sit at
  the right end of the header, drawn by one component, `HeaderControls`
  (`web/src/shared/ui/header-controls.tsx`), in one order: the header's own
  actions, then «–», «⤢»/«⤡», and «✕» always last.
  - A *separate window* (the profile's browser in its window or in the work
    area; a terminal's own window, which has only the system's buttons and
    hands its shell back to the profile when it closes) behaves as any
    window of the system: «–»
    puts it away and what it shows keeps running; «✕» closes it and what it
    shows (the browser stops; its tabs come back at its next start). Closing
    asks only when something would really be lost (unsaved data, a transfer
    under way, a browser's tabs when its profile's «Restore the last session»
    is off) — never to confirm a plain close, and there is no setting for
    what «✕» does.
  - The exception: a pane taken out of the app into a window of its own (the
    profile's browser popped out) goes back into the app when that window
    closes — its «✕» («Return the browser to the app»), the system's close
    button and ⌘W alike: shown again in the profile's work area, still
    running, the same tabs. Only the work area's «✕» stops the browser (with
    the «tabs will not come back» question above); locking every machine,
    quitting the app or its main window going end it too. That window has
    one header, its own title bar (on macOS the system's buttons sit over
    its left end): the profile's name, its tools, «–» and «✕».
  - A *panel* inside the window (a profile's settings, the terminal drawer, a
    full view inside settings such as «Agent access», «Connection log» or one
    module) has «⤢» to fill the area and «⤡» to go back to the side, with
    those two icons only, and «✕» to close it. No «← Back» beside it: «✕» is
    the way back. Esc closes the top shown panel — the innermost first
    (`usePanelEscape`, `web/src/shared/ui/panel-escape.ts`) — and is left to
    an open popup and to a terminal.
  - The work area's own views (the Explorer, the browser) fill the area, so
    they have no «⤢»/«⤡»; their bar ends with «✕» at the far right, back to
    the profile's page (the Explorer keeps its open files). Esc closes the
    Explorer too, but is left to a text field or the editor that has the
    focus. Neither repeats the profile's name (it is in the top bar): the
    browser's bar says just «Browser», the Explorer's holds its open files'
    tabs and its controls.
  - Stopping a machine is never one of these: it interrupts its agents, so it
    stays its own «Stop» text button.
