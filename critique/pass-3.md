# Pass 3

Scheduled pass, plus the work asked for directly since pass 2 (sidebar icons, a start screen).
Desktop only. Every claim below was driven in the real app under Xvfb or is covered by a test.
A self-graded score is still weak evidence: no human has used this build.

## Before (from pass 2): engineering 7, design 7, interaction 7

## Measured and driven this pass

| check | result |
|---|---|
| Multi-select | Shift-click on canvas and in layers; both rows highlight, every selected box is outlined, the inspector says "2 selected" |
| Duplicate (Ctrl+D) | cta + ghost selected, 40 to 42 layers, copies land after the last one and become the selection, one undo |
| Copy, paste (Ctrl+C, Ctrl+V) | copied `brand`, pasted after `links`: 40 to 41 layers |
| Clipboard round trip (test) | copy writes standalone HTML with ids; paste re-imports with fresh ids and identical styles |
| Held nudge | Size 15px, Up x5, Enter: 20px. One Ctrl+Z: 15px (was five undo steps) |
| Token picker | Fill: the doc's colour tokens with swatches, typing "ac" filters, a click writes `{color.accent.soft}` |
| Start screen | three workspace files, thumbnails painted from their real layouts, open, back via the logo, theme carried across |
| Icons | 206 duotone glyphs; the icon build fails on two names sharing a Rune id or a glyph without duotone |
| Copy cost | export 1.69 ms plus import 236 µs for the whole 84-node page (pass 2 criterion numbers); a single layer is a fraction of that |
| Workspace tests | 81 passed, clippy clean |

## Changed

Interaction
- Multi-select, with Shift-click on the canvas and in the layer list. Delete, copy, cut and duplicate act on every
  selected layer, skipping any that sit inside another selected layer. Ctrl+A selects the primary's siblings.
- The clipboard holds plain HTML. Copying from Omarki gives standalone HTML that works in any browser or editor.
  Pasting HTML from anywhere imports it as layers, along with its `:root` tokens. Plain text pastes as a text layer.
- A held arrow in a field is one undo step: nudges share an open transaction until the field closes.
- Colour fields list matching colour tokens while you type.
- Start screen: recent files with live thumbnails, templates, library, workspace avatar seeded by a stable workspace ID.

Design
- Layer icons follow layout: frame, horizontal stack, vertical stack, grid, text, image, vector, component, page.
  No icon stands for two things anywhere. Duotone for every glyph. Layer chevrons stay hidden until hover.
- Empty states use glass art: an empty inspector, an empty workspace, an empty library.
- The sample's colours are tokens, so the Assets tab and token picker have something real to show.

Engineering
- `ImportResult::setup_ops` is shared by the CLI, the sample loader and paste, replacing an inline copy in the CLI.
- `body { background; color; font }` imports as the root frame instead of being lost.
- `Workspace::id()` and `Workspace::name()`.

## Added later in the pass, at the user's ask

| check | result |
|---|---|
| Marquee | drag from outside the page over the hero: `actions` selected (fully covered, outermost), `lede` skipped (partly covered) |
| Colour picker | click a Fill or Colour swatch: saturation square, hue and alpha bars, live on the canvas while dragging, one undo step per drag. `#17181a` dragged to `#2163e6` |
| Picker "In this file" | the file's colour tokens (picked as `{token}` references) and the literal colours it uses |
| Slide cursor | the label of every numeric field shows the left-right cursor, and the cursor holds while a value or hue bar slides, wherever the pointer goes. Not visible in Xvfb screenshots, checked in code only |
| Fonts page | families the workspace's files use, marked Installed, Missing or Generic; fonts added to the workspace (`.omarki/fonts`, loaded at startup) with remove; every family on the computer previewed in its own face |
| Font add | copies .ttf/.otf into the workspace and loads them. The system file dialog needs a desktop portal Xvfb lacks, so the copy and load were checked with a file placed by hand; remove was driven |

## Open, by axis

Engineering (7/10)
- Layout still rebuilds the whole Taffy tree on every edit. Incremental layout is the fix that matters at 2,000 nodes.
- `border-color`, `border-top` and other per-side borders are not in the style model, so the pricing card's
  blue outline is dropped on import.
- Thumbnails are not clipped to their rounded corners.

Design (8/10)
- No eyedropper in the colour picker, and no gradient editing (a gradient fill is replaced by a solid one).
- A removed workspace font stays loaded until restart (GPUI cannot unload a face).
- No controls for text alignment, family or decoration.
- The token list is inline in the panel, not a floating menu with blur, since GPUI paints no backdrop blur here.

Interaction (8/10)
- No snapping or alignment guides while resizing or moving.
- In-place text editing flattens multi-run text to its first run's style; no mouse selection inside text.

## After: engineering 7, design 8, interaction 8

Not at 9. Next in order: snapping guides, incremental layout, per-side borders, gradient editing.
