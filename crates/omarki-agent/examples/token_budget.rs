//! Prints how many bytes each read tool returns over MCP for a realistic landing page.
//! Run with `cargo run --release -p omarki-agent --example token_budget`.

use omarki_agent::*;
use omarki_core::*;
use serde_json::{Value as J, json};

fn page_html() -> String {
    let card = |t: &str| {
        format!(
            r#"<div class="card"><img src="assets/{t}.png" alt=""><h3>{t}</h3><p>Ship faster with fewer meetings and less glue code between tools.</p><a class="link">Learn more</a></div>"#
        )
    };
    let tier = |t: &str, p: u32| {
        format!(
            r#"<div class="tier"><h4>{t}</h4><p class="price">${p}/mo</p><ul><li>Unlimited files</li><li>Version history</li><li>Agent seats</li></ul><button class="cta">Choose {t}</button></div>"#
        )
    };
    format!(
        r#"<style>
.nav {{ display: flex; justify-content: space-between; padding: 16px 32px; }}
.hero {{ display: flex; flex-direction: column; gap: 24px; padding: 96px 32px; align-items: center; }}
.grid {{ display: grid; grid-template-columns: repeat(3, 1fr); gap: 24px; padding: 64px 32px; }}
.card {{ display: flex; flex-direction: column; gap: 12px; padding: 24px; border-radius: 16px; background: #ffffff; }}
.tier {{ display: flex; flex-direction: column; gap: 16px; padding: 32px; border-radius: 16px; border: 1px solid #e5e7eb; }}
.cta {{ padding: 12px 24px; border-radius: 8px; background: #4f46e5; color: #ffffff; }}
.footer {{ display: flex; gap: 32px; padding: 48px 32px; }}
</style>
<div class="nav"><span>Omarki</span><div class="links"><a>Product</a><a>Pricing</a><a>Docs</a><a>Sign in</a></div></div>
<section class="hero"><h1>Design where your agents already work</h1><p>One file, typed CSS, every edit reversible.</p><div class="actions"><button class="cta">Start free</button><button>Book a demo</button></div></section>
<section class="grid">{}{}{}{}{}{}</section>
<section class="grid">{}{}{}</section>
<footer class="footer"><div><h5>Product</h5><a>Editor</a><a>Agents</a></div><div><h5>Company</h5><a>About</a><a>Careers</a></div><div><h5>Legal</h5><a>Privacy</a><a>Terms</a></div></footer>"#,
        card("Typed CSS"),
        card("Agents"),
        card("Rules"),
        card("Memory"),
        card("Sync"),
        card("Export"),
        tier("Solo", 0),
        tier("Team", 24),
        tier("Studio", 64),
    )
}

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
