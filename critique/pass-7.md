# Pass 7: gradient editing and text controls

## What changed

- Gradient fills can be edited, not just replaced.
  - The Fill picker has Solid and Linear tabs.
  - The gradient bar shows both stops. A click picks the nearest stop, a drag moves it, and the colour square recolours the picked stop.
  - Angle steps by 45° with the chevrons, or takes a typed value. Swap reverses the stops.
  - Every gesture is one transaction. Three undos took the hero back to its original gradient.
  - Paint now carries where the stops sit (`at`), and the canvas draws them there. Before this, `#f00 20%, #00f 80%` painted as `0%, 100%`.
- The Text section has Family (first), alignment tabs (Left, Center, Right, Justify) and style toggles: I (italic), U (underline), S (line-through), Aa (uppercase).
  - Rune Icons has no glyphs for these. The toggles are letterforms set in the UI face, as type tools usually draw them.
- Engine fix found while driving the text controls: layout measured every paragraph in the default face, before `text-transform`.
  - Symptom: a lede set in DejaVu Serif and uppercase painted past its own Hug box (569 wide, text about 590).
  - `TextMeasurer::measure` and `breaks` now take a `Face` (first family of the stack, weight, italic) in place of a bare weight. Layout measures the same transformed string that paint draws.
  - Family, slant and transform are inherited whether or not paint is on. So `get_layout`, exports and agents get the same boxes as the canvas.
  - The app's shaper picks the face the canvas paints: the design's family when it is loaded, Matter otherwise. Its word cache is keyed per face.
  - After the fix the same lede hugs at 577 × 86 and wraps inside its box.

## Measured

| check | result |
|---|---|
| layout, 831-node page at 1280 | 3.34 ms, no change (p = 0.38) |
| clippy | 0 warnings |
| tests | 99 pass |

New tests:
- `text_is_measured_in_the_face_and_case_it_paints_in` uses a recording measurer. Family and transform come from the parent and italic from the text, and plain `layout` (no paint) is used.
- `an_edited_gradient_lays_out_with_its_stops_where_the_bar_put_them` writes the editor's CSS, lays it out and checks the angle and stops.

## Limits

- Two stops only. GPUI's `linear_gradient` takes two. A three-stop gradient from import still paints its first and last stop, and the editor keeps those two.
- No radial gradient editing, and no eyedropper.
- Italic paints upright when the family has no italic face installed. GPUI does not synthesize an oblique. Paint and measurement fall back to the same face, so boxes still fit.
- Decoration is one of underline or line-through, as `text-decoration-line` with one value.

## Scores

Engineering 9: the measurement gap broke the one-layout-engine rule in a way no test caught. It is fixed at the trait, so every measurer has to take the face, with no change to the layout bench.
Design 9: the two gaps a designer hits first, editing a gradient and setting type, are both in, and they are driven by the same field, tab and picker parts as the rest of the inspector. It is held back from higher by the two-stop limit and by not having been judged by anyone else yet.
Interaction 9: unchanged bar. Each new control is one undo step, and drags are one transaction.
