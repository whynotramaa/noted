# Pass 1

Scored against three bars: engineering, design (the Noted design system, ported 1:1), and interaction. 9 is the ship line.

## Measured

| check | result |
|---|---|
| Canvas vs Chrome, sample page at 1280px, pixels off by more than 40 | 2.02% (was 14.9% before fixing the crop origin, then 2.97% before shaping) |
| Line breaks vs Chrome on the sample | identical on every text node |
| Layout of the 40-node sample, debug build | 36 ms cold, about 3 ms warm |
| Inkfolk avatars vs the web build | byte-identical over 1,201 seeds |
| `cargo clippy --workspace --all-targets` | 0 warnings |

## Fixed this pass

- Text measured from summed glyph advances without kerning, so Matter ran about 1% wide and titles wrapped a word early. It now shapes whole words through GPUI's shaper, which matches HarfBuzz and Chrome to 0.01px.
- Layout and paint wrapped separately. Line breaks now live in the display list (`PaintText.lines`) and the painter only shapes the lines it is given.
- The importer merged a flex container's inline children into one text run (`<footer><span>…</span><span>…</span></footer>` became one string). Flex and grid containers now keep their children as items.
- Descendant and child selectors (`.card h3`, `.a > .b`) were skipped. They now map, with CSS specificity.
- Inspector stretched every number across the panel. Fields now carry their label inside, paired values sit two to a row, flow is a Block/Row/Column segmented control, and figures use the numeric font features token.

## Open, by axis

Engineering (6/10)
- No per-side borders in the style model, so `border-top` is dropped on import.
- Glyphs sit about 2px lower than Chrome inside the line box.
- Multi-run text is measured at the first run's size and weight.
- Letter spacing is measured but not painted.
- No release-build performance numbers yet.

Design (6/10)
- Padding shows as a truncated shorthand. It needs a 4-side control.
- Fill is read-only; no colour or token picker.
- Text alignment, family and decoration have no controls.

Interaction (4/10)
- Values cannot be typed, only scrubbed.
- No keyboard navigation or rename in the layers list, and no scroll-into-view on select.
- No press state animation, no selection fade.
- Text tool inserts but cannot edit text in place.
- No drag to move or resize on the canvas.
