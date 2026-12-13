# Noted design system

Tokens, type, icons, avatars, components and motion for Noted. It is framework-agnostic on purpose: plain CSS custom properties, CSS classes and two web components (`<n-icon>`, `<n-avatar>`), so it ports into React, Svelte, Vue or server-rendered HTML without a rewrite.

```
design-system/
├─ tokens/tokens.json        source of truth (primitives, dark + light themes, type, space, radius, motion)
├─ scripts/build-tokens.mjs  tokens.json → src/css/tokens.css + src/js/tokens.js (springs compiled to linear())
├─ src/css/
│  ├─ tokens.css             generated, do not edit
│  ├─ base.css               reset, type classes (.t-*), focus ring, view-transition defaults
│  ├─ components.css         every .n-* component and its states/animations
│  └─ index.css              imports all three
├─ src/js/
│  ├─ icons.js               Rune icons: semantic names, style switching, theming, <n-icon>
│  ├─ avatar.js              Inkfolk avatars, <n-avatar>
│  ├─ motion.js              spring(), animate(), flip(), morph(), switchTheme(), ticker(), confetti(), burst()
│  ├─ interactions.js        behaviour wiring (tabs, menus, toasts, async buttons, likes, trees, tables…)
│  ├─ charts.js              lineChart(), barChart() on the chart tokens
│  └─ index.js               init() + re-exports
├─ src/vendor/inkfolk/       Inkfolk renderer (MIT), built from mdanassaif/inkfolk @ 7582c8a
├─ src/fonts/               Matter-VF.woff2 + Season-VF.woff2, NOT committed (licensed). Drop your copies here.
└─ showcase/                 docs site: specs.js (component specs), docs.js (renderer), patterns.html
```

## Run it

```sh
cd design-system
npm install
cp /path/to/Matter-VF.woff2 /path/to/Season-VF.woff2 src/fonts/   # git-ignored
npm run tokens                            # only after editing tokens.json
npm run dev                               # http://localhost:4600
```

## Use it in an app

```js
import "@noted/design-system/styles.css";
import { init, toast, confetti, setIconStyle } from "@noted/design-system";

init();                     // registers <n-icon>, <n-avatar>, wires data-attribute behaviours
setIconStyle("duotone");    // normal | duotone | fill | pixelated
```

```html
<button class="n-btn n-btn--primary"><n-icon name="plus"></n-icon>New note</button>
<n-avatar seed="usr_01HZ8K2Q" data-size="sm"></n-avatar>
<n-icon name="folder" variant="glass" data-size="xl"></n-icon>
```

Bare imports (`runeicons`) need a bundler or an import map. The showcase uses an import map.

## Tokens

| Group | Names | Notes |
|---|---|---|
| Surfaces | `--bg-canvas` `--bg-app` `--bg-surface` `--bg-raised` `--bg-overlay` `--bg-field` | Depth comes from steps of near-black plus a 1px inner highlight, never thick borders |
| States | `--bg-hover` `--bg-active` `--bg-selected` | Translucent so they work on every surface |
| Borders | `--border-subtle` `--border-default` `--border-strong` `--border-focus` | |
| Text | `--text-primary` `--text-secondary` `--text-tertiary` `--text-disabled` `--text-link` | |
| Action | `--action-primary` (blue), `--action-contrast` (white in dark, black in light), `--action-secondary`, `--action-danger` | |
| Accent | `--accent` (violet) | Focus, selection, sliders, caret. Never a CTA colour |
| Status | `--success` `--warning` `--danger` `--info` + `-soft` | Always paired with an icon or label |
| Tags | `--tag-{neutral,coral,pink,lilac,violet,blue,teal,green,orange}-{bg,fg}` | |
| Charts | `--chart-1…8`, `--chart-grid`, `--chart-surface` | CVD-validated on both surfaces |
| Type | `--font-{sans,display}`, `--text-{display-xl,display,h1…h4,body-lg,body,body-sm,label,caption,micro}-{size,line,tracking,weight,family}` | Classes `.t-*` apply them. Display styles use Season Mix, everything else Matter |
| Space | `--space-{0,px,0-5,1…24}` | 4px grid |
| Radius | `--radius-{xs,sm,md,lg,xl,2xl,3xl,4xl,window,pill}` | Controls 10 to 12, cards 20, windows 20, pills everywhere for buttons |
| Elevation | `--bg-*` surface step + `--border-{subtle,default,strong,heavy,selected}` | No shadows anywhere. Levels 0 to 4 are documented in `tokens.elevation`; focus is a 2px `--border-focus` outline |
| Motion | `--duration-*`, `--ease-*`, `--spring-{snappy,smooth,bouncy,wobbly,gentle}` + `-duration`, `--stagger-*` | |

### Springs

Springs are written physically in `tokens.json` (`stiffness`, `damping`, `mass`). The build simulates each one and emits a CSS `linear()` curve plus the exact time it takes to settle:

```css
transition: translate var(--spring-bouncy-duration) var(--spring-bouncy);
```

The same values ship in `tokens.js`, so WAAPI (`animate(el, kf, { spring: "bouncy" })`) and CSS feel identical.

| Spring | Use |
|---|---|
| snappy | presses, small toggles, chevrons, menus |
| smooth | indicators, layout moves, dialogs, toasts, view transitions |
| bouncy | switches, swatches, badges, folder papers |
| wobbly | like heart |
| gentle | large surfaces, page-level moves |

## Icons

`runeicons` ships five styles. Ids are shared by four of them (normal, duotone, fill, pixelated); glass is a separate set of ids. `icons.js` hides that behind semantic names: `<n-icon name="folder">` resolves to `documents-folder` in the four base styles and `glass-folder` with `variant="glass"`.

- **Global style:** `data-icon-style` on `<html>` (default `duotone`). Any subtree can override it. Icons without an explicit `variant` re-render when it changes.
- **Control glyphs** (search, close, chevrons, arrows, plus, more…) render as outlines when the style is duotone or fill. Duotone fills turn tiny glyphs into blobs.
- **Theming:** the package hard-codes greys. They are rewritten at render time: the primary part follows `currentColor`, the secondary tone is `currentColor` mixed down to `--icon-tone-mix`. Changing `color` recolours the whole icon with a transition, which is how active nav items, liked hearts and status icons animate.
- **Glass** keeps its own gradients. Use it at 24px and up, on feature moments only.

## Avatars

Inkfolk renders locally, with no network call. `seed` must be a stable opaque ID (`usr_…`, `ws_…`). Style comes from `styleset`, else the nearest `[data-avatar-style]`, else `folk`. `motion` enables the built-in blink and bob (respects reduced motion). Avatar stacks need `--ring` set to the surface they sit on.

## Components

Buttons (`.n-btn` + `--primary|--contrast|--outline|--ghost|--danger`, `--sm|--lg|--xl`, `--icon`, `--square`, split `.n-btn-group`), async state morph (`runButton()` / `data-n-async`: label slides out, spinner in, check draws, optional confetti), kbd, spinner, progress, count badge with bump, pulse dot, tags, removable chips (FLIP collapse), fields and inputs (focus wash + ring, invalid shake, auto-growing textarea), linked radius quad, switch (stretching thumb), checkbox (drawn check, indeterminate morph), radio, slider, tabs in three skins with a spring indicator, glass menus (staggered items, keyboard), tooltips, swatches, avatar + presence + stack, cards, folder cards (front flap tilts, papers rise), file table (row stagger, select-all with indeterminate), nav with sliding indicator, tree with animated expand, breadcrumb, activity feed + composer, like button (heart + ring + particle burst), toasts (stacked, hover to fan out, swipe to dismiss, timer pauses on hover), dialog (native `<dialog>`, blurred backdrop, entry/exit via `@starting-style`), skeleton shimmer, empty state, stat tiles with digit ticker, line and bar charts with crosshair tooltips.

Behaviour is wired by `data-*` attributes (`data-n-menu`, `data-n-toast`, `data-n-dialog`, `data-n-async`, `data-copy`, `data-n-chip-remove`, `data-n-celebrate-when-done`…). See the showcase markup for every pattern.

## Porting a screen

1. Lay it out with the surfaces: canvas → app → surface (sidebar, panels) → raised (cards) → overlay (menus, dialogs).
2. Compose from `.n-*` components. A one-off style is a signal that a component or token is missing; add it here.
3. Icons by semantic name, avatars by user ID.
4. Check both themes, then turn on reduced motion and make sure nothing depends on an animation to be understood.

## Browser support

Uses `color-mix()`, `@starting-style`, `transition-behavior: allow-discrete`, `linear()` easing, `field-sizing`, `interpolate-size` and View Transitions. Current Chrome, Edge and Safari support all of these. Firefox lacks a few (`field-sizing`, `interpolate-size`, parts of `allow-discrete`); there they degrade to instant changes, nothing breaks.

## Credits

Rune Icons (Apache-2.0). Inkfolk (MIT, see `src/vendor/inkfolk/LICENSE`). Matter and Season Mix by Displaay Type Foundry, licensed separately.
