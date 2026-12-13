# Omarki

Native design studio. This repo holds the headless engine: document model, layout, export, rules, memory, storage, the agent gateway, sync and the CLI. The GPUI app sits on top of these crates and owns no document logic of its own.

## Hard rules

- **Desktop only.** No iOS or Android apps and no SwiftUI, Jetpack Compose or Flutter exporters. Responsive web breakpoints in designs are fine.

- **Avatars:** always Inkfolk avatars (https://ink-folk.vercel.app/docs), style `folk` or `ink`, seeded by the user or agent ID. Never initials, in any UI, export, mock or fallback. A missing avatar renders the Inkfolk avatar for the ID, not letters.
- **Icons:** always Rune Icons (https://www.runeicons.com/). No other icon set, no hand-drawn substitutes.
- **Typed CSS:** every style field is exactly one CSS property, named as in CSS. Values are CSS strings; token references are written `{collection.name}`. Don't add a field that maps to more than one property (that is an editor gesture, not a style).
- **Ops are the only way to change a doc.** Every `Op` must return an exact inverse and leave the doc untouched on error. The proptest in `omarki-core/tests/editor.rs` enforces it; keep it green.
- **No blocking work on the UI thread.** Layout, export, lint, retrieval and storage run off it.
- **Agents write through the gateway**, inside transactions, under the rule guard. Hard rule violations block agents and warn humans.
- Rust 2024, `unsafe_code = "forbid"`. Run `cargo fmt` and `cargo test --workspace` before committing.

## Crates

| crate | what it owns |
|---|---|
| omarki-core | ids, typed CSS values, Style, nodes, components, tokens, ops, editor (transactions, per-author undo), resolver |
| omarki-layout | Taffy layout, modes and breakpoints, overflow and responsive sweep |
| omarki-html | HTML/CSS/React export, HTML import, lossless round-trip check |
| omarki-rules | OMARKI.md rules, lint, fixes, commit guard |
| omarki-memory | scoped facts, review inbox, retrieval, taste model |
| omarki-store | `.omarki` SQLite files, workspace library, component graph |
| omarki-agent | MCP stdio server, sessions, access scopes |
| omarki-sync | server-ordered commits, optimistic client rebase |
| omarki-server | WebSocket sync server, per-file rooms, persistence |
| omarki-cli | the `omarki` binary |
