# Pass 5

## What changed

- Gap labels between boxes while resizing. Alt measures from the selection to the hovered layer or the parent.
- Season Mix was not broken. Its serifs are under a pixel at 16px, so the font previews moved up to heading size.
- Home: compact title, one "New" strip on the same 4-column grid as Recent, and cards that show the name and age only.
  - The radii are concentric: inner = outer − border − inset.
  - GPUI only clips to rectangles, so the thumbnail corners are cut by a ring painted in the card's opaque colour, hover included.
- Fonts became an editorial index:
  - Numbered rows of equal height, grouped under bands: In use, Added to this workspace, On this computer.
  - Each family's name is set in the family itself, with a line of running text under it, instead of an "Ag" box.
  - Weight pips can be clicked. The page weight can be scrubbed by dragging.
  - A pill follows the pointer and unrolls from a dot.
- Section bands have their own tokens (`bg-band`, `text-on-band`):
  - On light they are the darkest thing on the page, as in a print index.
  - On dark they are a raised surface step instead of a white bar that outshouts the specimens.
- The follower pill flips to the pointer's left near the window edge.
- Library:
  - Ctrl Alt K saves the selected layer from any file.
  - Snippets carry the token collections they use and their measured size, so previews and pastes keep their colours.
  - The page is a card grid like Recent. Each item is contained on its own page colour with a hairline. A click copies its HTML.
  - An index row was tried first and dropped: rows squeeze visual items into strips.

## Still weak

- Library items can't be renamed, deleted or dragged onto the canvas yet. Copy and paste is the only way in.
- Layer names are whatever the source file used (lowercase "cta", "nav"). The library shows them as they are.
- A wide item such as a nav is a thin line inside a 16:10 preview. A per-item aspect would read better.
- Home's Recent grid still holds only 3 files here, so most of the page is empty. An empty workspace deserves more than an empty grid.
- There are no guides for moves yet, and the Text tool glyph is still three lines.

## Scores

Engineering 8: library payloads are now self-contained (tokens and size) and tested. The preview paint shares one corner routine with Home.
Design 8: Fonts and Library now speak one language each and both themes hold up. The studio chrome hasn't had this level of scrutiny yet, and it isn't 9 until it has.
Interaction 8: click to copy, scrub to weight and the follower pill all give feedback, but the library still lacks rename, delete and drag in.

## Addendum: studio chrome

- Top bar:
  - Undo, redo and the theme toggle are gone. Undo lives on the keyboard, as in Figma and Framer. The theme moved to the status bar.
  - Zoom is a stepper. The level itself is a button that fits the page.
- Layer tree:
  - The header shows the page's real name.
  - A faint guide runs under every ancestor's twist, so depth reads at a glance.
  - The selected container's guide runs in the accent through everything inside it.
- Inspector:
  - W and H carry a sizing mode (Fixed, Hug, Fill) that cycles on click. It writes exactly the CSS that the mode means under the parent: grow and basis on the main axis, align-self across.
  - The inspector only offers modes the layout engine can draw. Block flow has no hug width, because `fit-content` lays out as auto there.
  - A size that layout decides reads as a live value instead of placeholder grey.
  - Flex containers get a 3x3 align grid beside Gap and padding. Across is always horizontal on screen, whichever way the stack runs.
  - Start across keeps stretch, so children set to fill stay filled.
  - Every gesture is one undo step.
  - The header no longer repeats the size.
- Status bar: the duplicate layer count and the static key hints are gone.

### Still weak

- There is no layer visibility or lock yet. The doc model has neither.
- There are no stroke or effects sections in the inspector.
- Padding pairs that differ ("12px 0") are correct but cramped. They want a per-side expand.
