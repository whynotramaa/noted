# Pass 2

Scheduled pass. Desktop only; nothing mobile is counted. Every score below rests on a measurement
or a driven check in the real app under Xvfb, listed with it. A self-graded score is still weak
evidence: no human has used this build.

## Before (from pass 1): engineering 6, design 6, interaction 4

## Measured this pass

| check | result |
|---|---|
| `op/set_style apply+undo` (criterion, release) | 231 ns |
| `op/move apply+undo` | 1.32 µs |
| `editor/transact 10 style ops` | 15.6 µs |
| `resolve/page` (84 nodes) | 320 µs |
| `layout/page 1280` (84 nodes, approx text) | 2.24 ms |
| `export/html page` | 1.69 ms |
| `import/html landing` | 236 µs |
| `mcp/get_tree depth 20` | 1.50 ms |
| Agent token budget, 84-node page, all read tools once | 9,091 tokens; `tools/list` 3,060 (about 87 per tool) |
| Studio relayout with real shaping, release, 41 nodes | 16.7 ms cold (first shaping of every word), 0.6 to 0.7 ms warm |
| Canvas vs Chrome, pixels off by more than 40 | 1.31% (pass 1: 2.02%) |
| Card glyph top, Chrome vs canvas | 1122 vs 1122 (pass 1: 2 px low) |
| Release binary | 289 MB with profiling line tables, 36.8 MB stripped, 32.2 MB from the `dist` profile (thin LTO, one codegen unit) |

## Changed

Interaction
- Inspector fields take typed values. A click selects all, typing replaces, the caret moves with arrows and Home/End, Enter or Tab commits, Esc cancels, an empty value clears the property, Up/Down nudge by the field's step (x10 with Shift). An invalid value shows the invalid border and stays in edit. Tool shortcuts go quiet while typing because the root drops its `Studio` key context, so typing "v" never switches tools. Driven in the app: 60px to 72px, "vx" rejected, Esc, Ctrl+Z back to 60px.
- Canvas resize from the four selection handles: one transaction per drag, Shift keeps the aspect, diagonal cursors on hover. Driven: 128x44 to 231x96 at 58% zoom (60/0.58 and 30/0.58), one undo restores.
- Drag a layer to reorder or reparent it. The receiving frame is outlined and an insertion bar shows where it lands. The same `drop_target` now drives tool placement. Driven: swapped the two hero buttons, undo restores.
- Text is edited in place on the canvas. A double-click on a text layer, or placing one with the Text tool, starts it. Every keystroke goes into the doc inside one open transaction, so the real layout engine reflows the text as you type, and the caret and select-all highlight are drawn from the layout's own line breaks. Shift+Enter breaks a line; Enter, Esc or a click outside commits; one undo reverts the whole session. Driven: retyped the hero title, inserted a word mid-line, undo restored it.
- Layers: Up/Down walk visible rows, Left folds or goes to the parent, Right opens or steps in, Enter or F2 or a double-click renames, the list scrolls to a selection made on the canvas, rows are full width.

Design
- Padding is two fields, horizontal and vertical, over the single `padding` field (`props.rs`), so "88px 48px 72px" reads as Pad X 48px, Pad Y 88px 72px instead of a truncated string.
- Gap edits the `gap` shorthand. It used to show `row-gap` only, which is the wrong axis in a flex row.
- The selected value uses `--accent-soft`, the same token as the web build's `::selection`.
- Fill and text Colour are typed fields with a live swatch. Hex, rgba, gradients and `{token}` references all work. Driven: cta to `#ff6a00` on `#1a1200`.

Engineering
- `line-height: normal` comes from the measurer. The canvas uses Blink's rule (rounded ascent plus rounded descent), which moved every box below the nav back onto Chrome's pixel rows.
- `dist` cargo profile: stripped, thin LTO, one codegen unit.
- `dump_layout` example for box-level comparisons against Chrome.

## Open, by axis

Engineering (7/10)
- Cold layout is 16.7 ms for 41 nodes because each word is shaped once through cosmic-text on first sight. Warm is under 1 ms. Prewarming the word cache from the document's text off the UI thread would hide the cold cost.
- Layout rebuilds the whole Taffy tree on every edit. At 26 µs a node, a 2,000-node page costs about 50 ms per scrub step. Incremental layout (keep the tree, mark changed nodes dirty) is the real fix.
- `border-top` and other per-side borders are not in the style model.
- Multi-run text is measured at its first run's size and weight. Letter spacing is measured but not painted.

Design (7/10)
- Fill and Colour take typed values but there is no visual picker or token list yet.
- No controls for text alignment, family or decoration.
- Press feedback is the background only. The web build also scales to 0.965, and GPUI has no transform for divs.

Interaction (7/10)
- In-place text editing flattens multi-run text to its first run's style. No mouse selection inside text.
- No multi-select, no copy, paste or duplicate.
- No snapping or alignment guides while resizing.
- Nudge in a field makes one undo step per key press. A held arrow should merge into one.

## After: engineering 7, design 7, interaction 7

Not at 9 on any axis. The biggest remaining blockers are, in order: multi-select with copy, paste and duplicate; a colour and token picker; incremental layout; snapping guides.
