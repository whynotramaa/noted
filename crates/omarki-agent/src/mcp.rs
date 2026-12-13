use std::io::{BufRead, Write};

use serde_json::{Value as J, json};

use crate::session::Session;
use crate::tools;

pub const PROTOCOL: &str = "2025-06-18";

const INSTRUCTIONS: &str = "Omarki is a native design tool. The document is a tree of nodes styled with typed CSS: \
style keys are CSS property names and values are CSS strings, with design tokens written as {collection.name}. \
Ids are short session handles such as @12: pass them back exactly as given. \
Start with get_context for your task and get_tree with a small depth. Prefer tokens over raw values. \
Wrap multi-step work in begin/commit so it is one undo step; commit fails if you break a hard workspace rule, \
and the error names the rule. Use write_html for larger structures. Use Rune icons (role icon, props.icon.set = rune) \
and Inkfolk avatars (role avatar, props.avatar = {provider: inkfolk, style: folk|ink, seed: <user or agent id>}); never initials.";

fn ok(id: &J, result: J) -> J {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn err(id: &J, code: i64, message: &str) -> J {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// Handles one JSON-RPC message. Returns `None` for notifications.
pub fn handle_message(sess: &mut Session, msg: &J) -> Option<J> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(J::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or(J::Null);
    let id = id?;
    Some(match method {
        "initialize" => {
            let version = params
                .get("protocolVersion")
                .and_then(J::as_str)
                .unwrap_or(PROTOCOL);
            ok(
                &id,
                json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {"listChanged": false}},
                    "serverInfo": {"name": "omarki", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": INSTRUCTIONS,
                }),
            )
        }
        "ping" => ok(&id, json!({})),
        "tools/list" => {
            let read_only = matches!(sess.access, crate::session::Access::ReadOnly);
            let list: Vec<J> = tools::list()
                .into_iter()
                .filter(|t| !(read_only && t.writes))
                .map(|t| {
                    let mut o = json!({"name": t.name, "description": t.description, "inputSchema": t.schema});
                    if !t.writes {
                        o["annotations"] = json!({"readOnlyHint": true});
                    }
                    o
                })
                .collect();
            ok(&id, json!({"tools": list}))
        }
        "tools/call" => {
            let Some(name) = params.get("name").and_then(J::as_str) else {
                return Some(err(&id, -32602, "tools/call needs a name"));
            };
            let mut args = params.get("arguments").cloned().unwrap_or(json!({}));
            if sess.short_ids {
                sess.handles.expand_args(&mut args);
            }
            match tools::call(sess, name, &args) {
                Ok(mut v) => {
                    if sess.short_ids {
                        sess.handles.shorten(&mut v);
                    }
                    let mut res = json!({"content": [{"type": "text", "text": v.to_string()}], "isError": false});
                    if sess.structured_output {
                        res["structuredContent"] = v;
                    }
                    ok(&id, res)
                }
                Err(e) => {
                    let e = if sess.short_ids {
                        sess.handles.shorten_text(&e)
                    } else {
                        e
                    };
                    ok(
                        &id,
                        json!({"content": [{"type": "text", "text": e}], "isError": true}),
                    )
                }
            }
        }
        "resources/list" => ok(&id, json!({"resources": []})),
        "prompts/list" => ok(&id, json!({"prompts": []})),
        other => err(&id, -32601, &format!("method not found: {other}")),
    })
}

/// Newline-delimited JSON-RPC on stdin/stdout, per the MCP stdio transport.
pub fn serve_stdio(sess: &mut Session) -> std::io::Result<()> {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<J>(&line) {
            Ok(J::Array(batch)) => {
                let replies: Vec<J> = batch
                    .iter()
                    .filter_map(|m| handle_message(sess, m))
                    .collect();
                (!replies.is_empty()).then_some(J::Array(replies))
            }
            Ok(msg) => handle_message(sess, &msg),
            Err(e) => Some(err(&J::Null, -32700, &format!("parse error: {e}"))),
        };
        if let Some(r) = reply {
            writeln!(out, "{r}")?;
            out.flush()?;
        }
    }
    if let Some(txn) = sess.open_txn.take() {
        let _ = sess.editor.rollback(txn);
        eprintln!("omarki: session ended with an open transaction; rolled it back");
    }
    Ok(())
}
