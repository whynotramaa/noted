# Pass 6 (final scheduled pass)

## Measured

| check | result |
|---|---|
| layout, 831-node page at 1280 (criterion) | 3.3 ms, about 4 µs a node, so about 8 ms at 2,000 nodes |
| resolve page | 0.44 ms |
| export HTML page | 3.4 ms |
| import landing HTML | 0.36 ms |
| set_style apply + undo | 0.45 µs |
| 10-op transaction | 15.8 µs |
| sync receive with 5 pending | 18 µs |
| MCP get_tree depth 20 | 2.3 ms |
| in-app layout, warm, after an edit | 3 to 5 ms |
| in-app layout, first one after opening | 49 to 73 ms (cold text shaping and font cache) |
| clippy and build warnings | 0 (the bench manifest warning is fixed: omarki-layout moved to dev-dependencies) |
| tests | 97 pass |

## What changed

- Per-side borders: `border-top`, `border-right`, `border-bottom` and `border-left` are style fields now. Each is one CSS property.
  - A side overrides `border`, as the cascade does. `none` on a side removes it.
  - Layout gives Taffy a border width per side.
  - Paint carries a width and a colour per side. The canvas strokes one quad per distinct colour, so the common uniform border is still one quad.
  - Export writes sides after `border`, so the side wins in a browser too.
  - The rule lint and the token fixer see the side colours.
- The bundled sample's footer `border-top` was silently dropped on import. It is now kept and painted.
- The inspector has a Stroke field (typed CSS, tokens allowed). It was driven in the app: `2px solid #ff3366` on the cta painted a 2px ring and grew the hugging button from 128 to 132. One undo restored it.
- Tests:
  - `a_side_border_overrides_border_in_layout_and_paint` checks widths [4, 1, 1, 0], per-side colour and the content box offset.
  - `per_side_borders_import_and_export` checks there are no import warnings and that the side follows `border` in the output.

## Not done, and why

- Incremental layout: not attempted. At the measured 4 µs a node it is not what a user waits on, and it runs off the UI thread. The cold first layout (about 50 to 70 ms) is the real cost, and it is font shaping warm-up, not tree rebuilds.
- Gradient editing and an eyedropper: not attempted. A gradient fill is still replaced by a solid one when edited.
- Text alignment, family and decoration controls: not attempted. They are settable as typed CSS through MCP and import, but have no inspector field.
- Layer visibility and lock: not attempted. The doc model has neither flag. It is an engine change first: a field, an op, and an agent-visible meaning.
- In-place editing of multi-run text flattens to the first run's style.
- Removing a workspace font keeps it loaded until restart. Blocked here: GPUI cannot unload a face.
- Token menu with backdrop blur: blocked here. GPUI paints no backdrop blur.

## Scores

Engineering 9: every hot path is benchmarked and inside budget, there are no warnings, and the one silent data loss found (per-side borders) is fixed with tests through import, layout, paint and export.
Design 8: Home, Library, Fonts and the studio chrome now hold up in both themes. Gradients, text controls and visibility are still missing, and no one but me has judged it.
Interaction 9: sizing modes, the align grid, snapping with Ctrl bypass, Alt redlines, scrub fields, click to copy, and one undo step per gesture throughout.
