# Omarki

Native design studio, desktop only. The engine crates hold the document model, layout, export, rules, memory, storage, the agent gateway, sync and the CLI. The GPUI app (`omarki-app`) sits on top of them, owns no document logic of its own, and draws all of its own chrome with the design system in `design-system/`.

## Design system rules

These apply to everything the app itself draws (panels, menus, inspector, toolbars, dialogs). They do not apply to the user's designs on the canvas, which carry their own tokens and rules (`OMARKI.md`).

Everything visual comes from `design-system/`. Read `design-system/README.md` before building or porting a screen.

- **Typefaces:** Matter (variable, 100 to 1000) for all UI and body text; Season Mix (variable, 300 to 900) for the display styles only (`display-xl`, `display`), through `--text-*-family`. No other family, no monospace. Use `--font-sans` / `--font-display`; use the `.t-num` class or `--features-numeric` for figures.
- **Tokens only:** no raw hex, px spacing, radius, shadow, duration or easing values in screens. If a value is missing, add it to `design-system/tokens/tokens.json` and run `npm run tokens`.
- **Icons:** Rune Icons only (`runeicons` package) through `<n-icon name="…">` or `icon()`. Duotone is the default UI style. Normal, fill and pixelated are switchable with `data-icon-style` on the root or a subtree. Glass (`variant="glass"`) is for feature moments: empty states, onboarding, hero tiles, feed kinds. Add new names to `ICON_NAMES` in `src/js/icons.js` instead of using raw ids in screens. Never map two names to the same Rune id.
- **Never a sparkles icon**, in any style. `icons.js` blocks any id containing "sparkle".
- **Avatars:** never initials. Always Inkfolk through `<n-avatar seed="…">` or `avatarSvg()`, styles `folk` (default) or `ink`, **seeded by the user's stable ID**, never by name or email. Workspaces use their workspace ID with `shape="rounded"`.
- **Motion:** use the duration, easing and spring tokens. Every state change animates (hover, press, select, open, close, success, error). Confetti is only for real completion moments (finishing a list, publishing, a first), never routine clicks. Everything must respect `prefers-reduced-motion`; the tokens already collapse durations to 1ms there.
- **Charts:** categorical colours `--chart-1` to `--chart-8` in order, never cycled. Two or more series always get a legend. Status colours never stand in for a series.
- **No shadows:** no box-shadow, drop-shadow or text-shadow anywhere. Elevation is a surface step plus a thin border (`tokens.elevation` levels 0 to 4). Focus is an outline, never a shadow ring.
- **No accent strips:** cards, panels and callouts never get a coloured top or side border. Borders stay neutral (`--border-*`); status or category colour goes on the icon or label only.
- **Themes:** dark is the default, light is first class. Check both.

### In the native app

- `design-system/tokens/tokens.json` stays the single source of truth. `omarki-app` reads it at build time; never copy a value into Rust by hand.
- Rune Icons come from the same `runeicons` package and the same semantic names as `src/js/icons.js`. Duotone for every glyph, one Rune id per meaning, secondary tone at `--icon-tone-mix`.
- Inkfolk avatars come from the vendored renderer, ported so the same seed gives the same avatar on web and desktop. Agents get avatars seeded by their agent ID.

## Engine rules

- **Desktop only.** No iOS or Android apps and no SwiftUI, Jetpack Compose or Flutter exporters. Responsive web breakpoints in designs are fine.
- **Typed CSS:** every style field is exactly one CSS property, named as in CSS. Values are CSS strings; token references are written `{collection.name}`. Don't add a field that maps to more than one property (that is an editor gesture, not a style). Shorthands that expand exactly onto fields (`gap`, `flex`, `inset`, `flex-flow`, `background-color`) are accepted on input and stored as their longhands.
- **Ops are the only way to change a doc.** Every `Op` must return an exact inverse and leave the doc untouched on error. The proptest in `omarki-core/tests/editor.rs` enforces it; keep it green.
- **One layout engine.** The canvas paints the display list from `omarki-layout`; it never lays out designs with GPUI's own layout, so the canvas, `get_layout`, exports and agents agree.
- **No blocking work on the UI thread.** Layout, export, lint, retrieval and storage run off it.
- **Agents write through the gateway**, inside transactions, under the rule guard. Hard rule violations block agents and warn humans.
- Rust 2024, `unsafe_code = "forbid"`. Run `cargo fmt`, `cargo clippy --workspace --all-targets` and `cargo test --workspace` before committing.

## Crates

| crate | what it owns |
|---|---|
| omarki-core | ids, typed CSS values, Style, nodes, components, tokens, ops, editor (transactions, per-author undo), resolver |
| omarki-layout | Taffy layout, modes and breakpoints, overflow and responsive sweep, paint display list |
| omarki-html | HTML/CSS/React export, HTML import, lossless round-trip check |
| omarki-rules | OMARKI.md rules, lint, fixes, commit guard |
| omarki-memory | scoped facts, review inbox, retrieval, taste model |
| omarki-store | `.omarki` SQLite files, workspace library, component graph |
| omarki-agent | MCP stdio server, sessions, access scopes, wire handles |
| omarki-sync | server-ordered commits, optimistic client rebase |
| omarki-server | WebSocket sync server, per-file rooms, persistence |
| omarki-cli | the `omarki` binary |
| omarki-app | the desktop studio (GPUI) |
| omarki-bench | criterion benches, token budget, render and profiling examples |
