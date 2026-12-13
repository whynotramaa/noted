//! Prints how many bytes each read tool returns over MCP for a realistic landing page.
//! Run with `cargo run --release -p omarki-bench --example token_budget`.

use omarki_agent::*;
use omarki_bench::page_html;
use omarki_core::*;
use serde_json::{Value as J, json};

fn rpc(sess: &mut Session, n: &mut u64, method: &str, params: J) -> J {
    *n += 1;
    handle_message(
        sess,
        &json!({"jsonrpc": "2.0", "id": *n, "method": method, "params": params}),
    )
    .unwrap()
}

fn main() {
    let mut doc = Doc::new("site");
    let page = Node::new(NodeKind::Page, "Home");
    let pid = page.id;
    let op = build::insert(&doc, None, None, vec![page]);
    doc.apply(&op).unwrap();
    let mut sess = Session::new(doc, Author::agent("bench", Some("designer")));
    let mut n = 0;
    let r = rpc(
        &mut sess,
        &mut n,
        "tools/call",
        json!({"name": "write_html", "arguments": {"parent": pid.to_string(), "html": page_html()}}),
    );
    assert_ne!(r["result"]["isError"], true, "{r}");
    let nodes = sess.editor.doc.len();
    let some = sess
        .editor
        .doc
        .nodes()
        .find(|n| n.name.contains("tier"))
        .map(|n| n.id)
        .unwrap_or(pid);

    let calls: Vec<(&str, J)> = vec![
        ("tools/list", J::Null),
        ("get_tree", json!({})),
        ("get_tree", json!({"depth": 20})),
        ("get_tree", json!({"depth": 20, "fields": ["style"]})),
        ("get_node", json!({"id": some.to_string()})),
        ("find", json!({"query": "card"})),
        ("get_layout", json!({"root": pid.to_string()})),
        ("lint", json!({})),
        ("export_html", json!({"root": pid.to_string()})),
    ];
    println!(
        "{nodes} nodes\n{:<34} {:>9} {:>9}",
        "call", "bytes", "~tokens"
    );
    let mut total = 0;
    for (name, args) in calls {
        let r = if name == "tools/list" {
            rpc(&mut sess, &mut n, "tools/list", json!({}))
        } else {
            rpc(
                &mut sess,
                &mut n,
                "tools/call",
                json!({"name": name, "arguments": args}),
            )
        };
        let bytes = r.to_string().len();
        total += bytes;
        let label = format!(
            "{name} {}",
            if args.is_null() {
                String::new()
            } else {
                args.to_string()
            }
        );
        let label: String = label.chars().take(34).collect();
        println!("{label:<34} {bytes:>9} {:>9}", bytes / 4);
        if std::env::var("PEEK").is_ok_and(|p| p == name) {
            println!(
                "{}",
                serde_json::to_string_pretty(&r)
                    .unwrap()
                    .chars()
                    .take(1800)
                    .collect::<String>()
            );
        }
    }
    println!("{:<34} {total:>9} {:>9}", "total", total / 4);
}
