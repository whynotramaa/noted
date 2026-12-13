# Noted

## Design system rules

Everything visual comes from `design-system/`. Read `design-system/README.md` before building or porting a screen.

- **Typeface:** Matter (variable, 100 to 1000) only. No other font family, no monospace. Use `--font-sans`; use the `.t-num` class or `--features-numeric` for figures.
- **Tokens only:** no raw hex, px spacing, radius, shadow, duration or easing values in screens. If a value is missing, add it to `design-system/tokens/tokens.json` and run `npm run tokens`.
- **Icons:** Rune Icons only (`runeicons` package) through `<n-icon name="…">` or `icon()`. Duotone is the default UI style. Normal, fill and pixelated are switchable with `data-icon-style` on the root or a subtree. Glass (`variant="glass"`) is for feature moments: empty states, onboarding, hero tiles, feed kinds. Add new names to `ICON_NAMES` in `src/js/icons.js` instead of using raw ids in screens.
- **Never a sparkles icon**, in any style. `icons.js` blocks any id containing "sparkle".
- **Avatars:** never initials. Always Inkfolk through `<n-avatar seed="…">` or `avatarSvg()`, styles `folk` (default) or `ink`, **seeded by the user's stable ID**, never by name or email. Workspaces use their workspace ID with `shape="rounded"`.
- **Motion:** use the duration, easing and spring tokens. Every state change animates (hover, press, select, open, close, success, error). Confetti is only for real completion moments (finishing a list, publishing, a first), never routine clicks. Everything must respect `prefers-reduced-motion`; the tokens already collapse durations to 1ms there.
- **Charts:** categorical colours `--chart-1` to `--chart-8` in order, never cycled. Two or more series always get a legend. Status colours never stand in for a series.
- **No shadows:** no box-shadow, drop-shadow or text-shadow anywhere. Elevation is a surface step plus a thin border (`tokens.elevation` levels 0 to 4). Focus is an outline, never a shadow ring.
- **Themes:** dark is the default, light is first class. Check both.
