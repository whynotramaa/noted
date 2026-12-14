# Pass 4

## What changed

- Top bar: 52px tall, file name only on the left, tools centred, actions on the right.
- No fills behind icons anywhere. Icon buttons show rest, hover and selected through glyph colour alone, eased by `Motion::tint`.
- The Frame tool uses a grid glyph instead of a solid square that read as "stop".
- Snapping guides for resize:
  - Edges and centres snap to the parent's and siblings' edges and centres.
  - Sizes snap to sibling sizes.
  - The snap distance is 6 screen px. Ctrl turns snapping off.
- Snapping is layout-aware. Flow layout does not pin an edge, so each axis learns from the live layout which edge stays put (start, centre or end) and solves for the size that lands the moving feature on the target.
- A parent that hugs the box stops being a target on that axis, because its edges ride along and would always "match".
- Guides are drawn from the live layout, not the prediction, so they never claim an alignment that isn't there.
- Guides draw only for features the drag moves, on axes it changes. Siblings sharing a row's height are layout's doing and draw nothing.
- Equal sizes get a bracket on the near side of both boxes, clear of the size label.

## Still weak

- There are no guides for moves. Moving is a reorder in flow, so there is nothing to snap until absolute positioning exists.
- Snapping considers only siblings and the parent, not cousins or the page grid.
- Guide spacing labels (the gap between boxes) are missing.
- The Season Mix row on the Fonts page renders in the fallback sans. The face's tables look fine. The cause is in the text system's face matching and is not found yet.
- The Text tool glyph is three lines. Rune has no type glyph.

## Scores

Engineering 8: the snap solver is pure, tested, and honest about flow layout.
Design 7: the user called the chrome lousy this pass, and they had cause. The top bar fixes help, but more of the studio needs the same scrutiny.
Interaction 8: snapping feels like a real tool, with one-step undo and a Ctrl bypass.
