# Omarki

The engine under Omarki Studio. A design file here is a tree of nodes styled with typed CSS, edited through invertible ops, laid out by Taffy, exported to HTML, CSS, React and W3C tokens, and editable by agents over MCP under project rules.

```
                 +-------------------+
   agents ---MCP-| omarki-agent      |----+
                 +-------------------+    |
   humans --CLI--| omarki-cli        |----+
                 +-------------------+    v
                              +-----------------------+
                              | omarki-core           |
                              |  Doc / Op / Editor    |<-- omarki-rules (guard)
                              |  tokens, components   |
                              +-----------------------+
                     |          |            |             |
             omarki-layout  omarki-html  omarki-store  omarki-sync
               (Taffy)     (export/import) (SQLite)        |
                                              ^        omarki-server
                                              +------ (WebSocket rooms)
```

## Try it

```sh
cargo build --release
omarki init                       # workspace + OMARKI.md with starter rules
omarki new home.omarki
omarki import home.omarki page.html
omarki lint home.omarki
omarki export home.omarki --format react
omarki mcp home.omarki --agent claude --role designer
omarki-server --data ./data       # ws://127.0.0.1:7417/files/<name>/ws
```

## Sync, in one paragraph

The server is the clock. Clients apply edits locally and send them as batches. The server applies each op, skips any that no longer fit (a move into a node someone deleted), stamps a sequence number and broadcasts. A client that receives a commit rewinds its pending edits with their inverses, applies the commit, and replays. Style ops carry only the properties they set, so two people changing width and opacity on the same frame both win.

```
 client A  local op ──► pending ──► Submit ─┐
                                            ▼
 server                              apply, seq=n ──► Commit(n) ──► everyone
                                                                       │
 client B  rewind pending ◄────────────────────────────────────────────┘
           apply commit, replay pending
```

## Tests

`cargo test --workspace`. Property tests cover op inverses, fractional keys and multi-client convergence.
