use omarki_agent::*;
use omarki_core::*;
use omarki_memory::{Scope, Source};
use omarki_rules::RuleSet;
use serde_json::{Value as J, json};

struct Client {
    sess: Session,
    next: u64,
}

impl Client {
    fn rpc(&mut self, method: &str, params: J) -> J {
        self.next += 1;
        handle_message(
            &mut self.sess,
            &json!({"jsonrpc": "2.0", "id": self.next, "method": method, "params": params}),
        )
        .unwrap()
    }
    fn call(&mut self, tool: &str, args: J) -> Result<J, String> {
        let r = self.rpc("tools/call", json!({"name": tool, "arguments": args}));
        let res = &r["result"];
        if res["isError"] == true {
            Err(res["content"][0]["text"].as_str().unwrap().to_string())
        } else {
            Ok(res["structuredContent"].clone())
        }
    }
}

fn client() -> (Client, NodeId) {
    let mut doc = Doc::new("site");
    let p = Node::new(NodeKind::Page, "Home");
    let pid = p.id;
    let op = build::insert(&doc, None, None, vec![p]);
    doc.apply(&op).unwrap();
    let mut sess = Session::new(doc, Author::agent("designer-1", Some("designer")));
    sess.short_ids = false;
    sess.structured_output = true;
    let mut rules = RuleSet::default();
    rules
        .layer("org", "Copy is sentence case.\n```omarki-rules\nno-raw-hex = true\nspacing-grid = 8\nicon-set = \"rune\"\navatar = \"inkfolk\"\n```")
        .unwrap();
    sess.set_rules(rules);
    sess.client = Some("acme".into());
    let id = sess.memory.propose(
        "Acme hates gradients",
        Scope::Client("acme".into()),
        vec!["acme".into()],
        Source::Manual { by: "rama".into() },
        0.9,
        0,
    );
    sess.memory.approve(id, 0).unwrap();
    let other = sess.memory.propose(
        "Globex loves gradients",
        Scope::Client("globex".into()),
        vec!["globex".into()],
        Source::Manual { by: "rama".into() },
        0.9,
        0,
    );
    sess.memory.approve(other, 0).unwrap();
    (Client { sess, next: 0 }, pid)
}

#[test]
fn protocol_handshake() {
    let (mut c, _) = client();
    let init = c.rpc("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}));
    assert_eq!(init["result"]["serverInfo"]["name"], "omarki");
    assert!(
        init["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("Inkfolk")
    );
    assert!(
        handle_message(
            &mut c.sess,
            &json!({"jsonrpc": "2.0", "method": "notifications/initialized"})
        )
        .is_none()
    );
    let tools = c.rpc("tools/list", json!({}));
    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for t in [
        "get_tree",
        "write_html",
        "set_style",
        "begin",
        "commit",
        "get_context",
        "lint",
        "export_html",
    ] {
        assert!(names.contains(&t), "{t}");
    }
    let bad = c.rpc("nope", json!({}));
    assert_eq!(bad["error"]["code"], -32601);
}

#[test]
fn design_session_with_rules_blocking_and_fixing() {
    let (mut c, page) = client();
    c.call(
        "set_tokens",
        json!({"tokens": [
        {"path": "color.brand", "value": "#4f46e5", "type": "color"},
        {"path": "color.surface", "value": "#ffffff", "type": "color"},
        {"path": "space.md", "value": "16px", "type": "dimension"},
    ], "modes": {"color": ["light", "dark"]}}),
    )
    .unwrap();

    let ctx = c
        .call(
            "get_context",
            json!({"task": "design a hero for acme", "entities": ["acme"]}),
        )
        .unwrap();
    let text = ctx["context"].as_str().unwrap();
    assert!(text.contains("Copy is sentence case."));
    assert!(text.contains("Acme hates gradients"));
    assert!(
        !text.contains("Globex"),
        "client memories must not leak: {text}"
    );

    c.call("begin", json!({"label": "hero"})).unwrap();
    let w = c
        .call(
            "write_html",
            json!({"parent": page.to_string(), "html": "<section class=\"hero\" style=\"display:flex; padding: 12px; background: #ff0000\"><h1 class=\"title\">Ship faster</h1></section>"}),
        )
        .unwrap();
    let hero = w["root"].as_str().unwrap().to_string();
    assert_eq!(w["pending_commit"], true);
    let tree = c
        .call(
            "get_tree",
            json!({"root": hero, "depth": 2, "fields": ["style"]}),
        )
        .unwrap();
    assert_eq!(tree["nodes"][0]["children"][0]["role"], "heading1");

    let blocked = c.call("commit", json!({})).unwrap_err();
    assert!(
        blocked.contains("no-raw-hex") && blocked.contains("spacing-grid"),
        "{blocked}"
    );
    assert!(
        c.sess.editor.doc.node(hero.parse().unwrap()).is_none(),
        "rolled back"
    );

    c.call("begin", json!({"label": "hero, take two"})).unwrap();
    let w = c
        .call("write_html", json!({"parent": page.to_string(), "html": "<section class=\"hero\" style=\"display:flex; padding: 12px; background: #ffffff\"><h1>Ship faster</h1></section>"}))
        .unwrap();
    let hero = w["root"].as_str().unwrap().to_string();
    let fixed = c.call("fix_all", json!({"root": hero})).unwrap();
    assert_eq!(
        fixed["fixed"], 3,
        "background colour, hero padding, and the h1's UA margin (21.44px) snapped to the grid"
    );
    c.call(
        "set_style",
        json!({"ids": [hero], "css": {"column-gap": "{space.md}"}, "mode": "breakpoint:mobile"}),
    )
    .unwrap();
    let done = c.call("commit", json!({})).unwrap();
    assert!(done["ops"].as_u64().unwrap() >= 3);
    let node = c.call("get_node", json!({"id": hero})).unwrap();
    assert_eq!(node["style"]["background"], "{color.surface}");
    assert_eq!(node["style"]["padding"], "16px");

    let lint = c.call("lint", json!({})).unwrap();
    assert_eq!(lint["count"], 0);

    let explain = c.call("explain_node", json!({"id": hero})).unwrap();
    assert!(explain["history"].as_array().unwrap().len() >= 2);

    assert!(
        c.sess
            .editor
            .undo(&Author::agent("designer-1", Some("designer")))
            .is_ok()
    );
    assert!(
        c.sess.editor.doc.node(hero.parse().unwrap()).is_none(),
        "whole task is one undo step"
    );
}

#[test]
fn grants_and_scopes_are_enforced() {
    let (mut c, page) = client();
    let a = c
        .call(
            "insert",
            json!({"parent": page.to_string(), "node": {"type": "frame", "name": "A"}}),
        )
        .unwrap()["root"]
        .as_str()
        .unwrap()
        .to_string();
    let b = c.call("insert", json!({"parent": page.to_string(), "node": {"type": "frame", "name": "B", "children": [{"type": "text", "name": "t", "text": "hi"}]}})).unwrap()["root"].as_str().unwrap().to_string();

    assert!(
        c.call("remember", json!({"fact": "x"}))
            .unwrap_err()
            .contains("memory grant")
    );
    assert!(
        c.call("export_html", json!({"root": page.to_string()}))
            .unwrap_err()
            .contains("export grant")
    );
    c.sess.grants.memory = true;
    c.sess.grants.export = true;
    let r = c
        .call(
            "remember",
            json!({"fact": "Acme likes gradients now", "entities": ["acme"]}),
        )
        .unwrap();
    assert_eq!(r["status"]["status"], "proposed");
    assert_eq!(r["contradicts"].as_array().unwrap().len(), 1);
    assert!(
        c.call("remember", json!({"fact": "y", "scope": "client:globex"}))
            .unwrap_err()
            .contains("outside")
    );
    let html = c
        .call("export_html", json!({"root": page.to_string()}))
        .unwrap();
    assert!(
        html["html"]
            .as_str()
            .unwrap()
            .contains("<p class=\"t\">hi</p>")
    );

    c.sess.access = Access::Subtrees(vec![a.parse().unwrap()]);
    assert!(
        c.call("insert", json!({"parent": a, "node": {"type": "frame"}}))
            .is_ok()
    );
    let e = c
        .call("set_style", json!({"ids": [b], "css": {"opacity": 0.5}}))
        .unwrap_err();
    assert!(e.contains("outside this session's scope"), "{e}");
    assert!(
        c.call(
            "set_tokens",
            json!({"tokens": [{"path": "color.x", "value": "#fff", "type": "color"}]})
        )
        .is_err()
    );

    c.sess.access = Access::ReadOnly;
    let tools = c.rpc("tools/list", json!({}));
    assert!(
        tools["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["name"] != "write_html")
    );
    assert!(
        c.call("delete", json!({"ids": [a]}))
            .unwrap_err()
            .contains("read-only")
    );
}

#[test]
fn components_and_layout_over_mcp() {
    let (mut c, page) = client();
    let btn = c
        .call("insert", json!({"parent": page.to_string(), "node": {"name": "Button", "role": "button", "style": {"display": "flex", "padding": "8px 16px", "width": 120, "height": 48},
            "children": [{"type": "text", "name": "label", "text": "Go"}]}}))
        .unwrap()["root"]
        .as_str()
        .unwrap()
        .to_string();
    let comp = c
        .call(
            "create_component",
            json!({"name": "Button", "variants": [{"root": btn, "values": {"size": "md"}}]}),
        )
        .unwrap()["component"]
        .as_str()
        .unwrap()
        .to_string();
    let row = c.call("insert", json!({"parent": page.to_string(), "node": {"name": "row", "style": {"display": "flex", "column-gap": 8}}})).unwrap()["root"].as_str().unwrap().to_string();
    for _ in 0..3 {
        c.call("instantiate", json!({"component": comp, "parent": row}))
            .unwrap();
    }
    let comps = c.call("get_components", json!({})).unwrap();
    assert_eq!(comps["components"][0]["usages"], 3);
    let l = c
        .call("get_layout", json!({"root": row, "width": 800}))
        .unwrap();
    let rows = l["rows"].as_array().unwrap();
    let xs: Vec<f64> = rows
        .iter()
        .filter(|b| b[1] == "Button")
        .map(|b| b[2].as_f64().unwrap())
        .collect();
    assert_eq!(xs, vec![0.0, 128.0, 256.0]);
    let audit = c
        .call("a11y_audit", json!({"root": page.to_string()}))
        .unwrap();
    assert_eq!(audit["has_h1"], false);
}

#[test]
fn agents_see_short_handles_and_can_pass_them_back() {
    let mut doc = Doc::new("site");
    let p = Node::new(NodeKind::Page, "Home");
    let op = build::insert(&doc, None, None, vec![p]);
    doc.apply(&op).unwrap();
    let mut c = Client {
        sess: Session::new(doc, Author::agent("a", None)),
        next: 0,
    };
    let text = |r: &J| {
        serde_json::from_str::<J>(r["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    let r = c.rpc("tools/call", json!({"name": "get_tree", "arguments": {}}));
    assert!(
        r["result"].get("structuredContent").is_none(),
        "payload goes out once"
    );
    let page = text(&r)["nodes"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(page, "@1");
    let r = c.rpc("tools/call", json!({"name": "write_html", "arguments": {"parent": page, "html": "<div class=\"card\"><p>@1</p></div>"}}));
    assert_ne!(r["result"]["isError"], true, "{r}");
    let r = c.rpc(
        "tools/call",
        json!({"name": "find", "arguments": {"query": "card"}}),
    );
    let card = text(&r)["rows"][0][0].as_str().unwrap().to_string();
    assert!(card.starts_with('@'));
    let r = c.rpc(
        "tools/call",
        json!({"name": "get_node", "arguments": {"id": card}}),
    );
    assert!(
        text(&r)["parent"].as_str().unwrap().starts_with('@'),
        "parent ids are shortened too"
    );
    let t = c
        .sess
        .editor
        .doc
        .nodes()
        .find_map(|n| n.kind.text())
        .unwrap();
    assert_eq!(t, "@1", "text content is never rewritten into an id");
}
