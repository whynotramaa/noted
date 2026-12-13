use std::collections::BTreeSet;

use omarki_core::build;
use omarki_core::*;
use omarki_rules::*;

const ORG: &str = r#"# Omarki house rules

Write copy in sentence case. Prefer generous whitespace.

```omarki-rules
no-raw-hex = true
spacing-grid = 8
icon-set = "rune"
avatar = "inkfolk"
avatar-styles = ["folk", "ink"]
no-absolute-in-flex = true
min-contrast = 4.5
min-tap-target = 44
fonts = ["Inter", "Geist"]
```
"#;

const CLIENT: &str = r#"Acme hates gradients.

```omarki-rules
spacing-grid = { value = 4, level = "warn" }
```
"#;

fn workspace() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("omarki-rules-{}", NodeId::new()));
    std::fs::create_dir_all(dir.join("clients/acme")).unwrap();
    std::fs::write(dir.join("OMARKI.md"), ORG).unwrap();
    std::fs::write(dir.join("clients/acme/OMARKI.md"), CLIENT).unwrap();
    dir
}

fn style(v: serde_json::Value) -> Style {
    serde_json::from_value(v).unwrap()
}

fn add(doc: &mut Doc, parent: Option<NodeId>, node: Node) -> NodeId {
    let id = node.id;
    let op = build::insert(doc, parent, None, vec![node]);
    doc.apply(&op).unwrap();
    id
}

fn doc() -> (Doc, NodeId) {
    let mut d = Doc::new("x");
    d.tokens
        .collections
        .insert("color".into(), Collection::new(&["light", "dark"]));
    d.tokens
        .set(
            "color.ink",
            None,
            Some("#111111".into()),
            Some(TokenType::Color),
        )
        .unwrap();
    d.tokens
        .set("color.ink", Some("dark"), Some("#222222".into()), None)
        .unwrap();
    d.tokens
        .set(
            "color.bg",
            None,
            Some("#ffffff".into()),
            Some(TokenType::Color),
        )
        .unwrap();
    d.tokens
        .set("color.bg", Some("dark"), Some("#000000".into()), None)
        .unwrap();
    let p = add(&mut d, None, Node::new(NodeKind::Page, "p"));
    (d, p)
}

#[test]
fn scopes_merge_and_prose_is_kept() {
    let ws = workspace();
    let org = RuleSet::load(&ws, &[]).unwrap();
    assert_eq!(org.rules["spacing-grid"].value, serde_json::json!(8));
    let acme = RuleSet::load(&ws, &[("client", "acme")]).unwrap();
    assert_eq!(acme.rules["spacing-grid"].value, serde_json::json!(4));
    assert_eq!(acme.rules["spacing-grid"].level, Level::Warn);
    assert_eq!(acme.rules["spacing-grid"].scope, "client:acme");
    assert!(acme.prose_block().contains("Acme hates gradients."));
    assert!(acme.prose_block().contains("sentence case"));
}

#[test]
fn unknown_rule_is_an_error() {
    let mut rs = RuleSet::default();
    let err = rs
        .layer("org", "```omarki-rules\nno-gradients = true\n```")
        .unwrap_err();
    assert!(err.to_string().contains("unknown rule"));
}

#[test]
fn lints_cover_the_house_rules() {
    let ws = workspace();
    let rules = RuleSet::load(&ws, &[]).unwrap();
    let (mut d, p) = doc();
    let card = add(
        &mut d,
        Some(p),
        Node::frame("card").with_style(style(
            serde_json::json!({"display": "flex", "padding": 10, "background": "#ffffff"}),
        )),
    );
    add(
        &mut d,
        Some(card),
        Node::frame("badge").with_style(style(serde_json::json!({"position": "absolute"}))),
    );
    let mut icon = Node::frame("icon").with_role(Role::Icon);
    icon.props.insert(
        "icon".into(),
        serde_json::json!({"set": "lucide", "name": "sparkle"}),
    );
    add(&mut d, Some(card), icon);
    let initials = Node::text("avatar", "RK").with_role(Role::Avatar);
    add(&mut d, Some(card), initials);
    add(
        &mut d,
        Some(card),
        Node::text("btn", "Go")
            .with_role(Role::Button)
            .with_style(style(serde_json::json!({"height": 32}))),
    );
    add(
        &mut d,
        Some(card),
        Node::text("faint", "hi").with_style(style(
            serde_json::json!({"color": "#cccccc", "font-family": "Comic Sans MS"}),
        )),
    );
    let v = rules.lint(&d, None);
    let has = |rule: &str| v.iter().any(|x| x.rule == rule);
    for r in [
        "no-raw-hex",
        "spacing-grid",
        "icon-set",
        "avatar",
        "no-absolute-in-flex",
        "min-tap-target",
        "fonts",
        "min-contrast",
    ] {
        assert!(has(r), "expected a {r} violation in {v:#?}");
    }
    assert!(v.iter().any(|x| x.message.contains("initials")));
}

#[test]
fn contrast_is_checked_in_every_colour_mode() {
    let mut rules = RuleSet::default();
    rules
        .layer("org", "```omarki-rules\nmin-contrast = 4.5\n```")
        .unwrap();
    let (mut d, p) = doc();
    let surface = add(
        &mut d,
        Some(p),
        Node::frame("surface").with_style(style(serde_json::json!({"background": "{color.bg}"}))),
    );
    add(
        &mut d,
        Some(surface),
        Node::text("t", "copy").with_style(style(serde_json::json!({"color": "{color.ink}"}))),
    );
    let v = rules.lint(&d, None);
    assert_eq!(v.len(), 1, "{v:#?}");
    assert!(v[0].message.contains("color:dark"));
}

#[test]
fn guard_blocks_agents_warns_humans_and_respects_waivers() {
    let ws = workspace();
    let rules = RuleSet::load(&ws, &[]).unwrap();
    let (d, p) = doc();
    let mut ed = Editor::new(d);
    ed.add_guard(Box::new(RuleGuard(rules)));
    let raw = Node::frame("raw").with_style(style(serde_json::json!({"background": "#ff0000"})));
    let raw_id = raw.id;
    let op = build::insert(&ed.doc, Some(p), None, vec![raw.clone()]);

    let err = ed
        .transact(Author::agent("designer", None), "add", vec![op.clone()])
        .unwrap_err();
    assert!(err.to_string().contains("no-raw-hex"), "{err}");
    assert!(ed.doc.node(raw_id).is_none());

    let report = ed.transact(Author::human("rama"), "add", vec![op]).unwrap();
    assert_eq!(report.warnings.len(), 1);

    let waiver = Waiver {
        rule: "no-raw-hex".into(),
        reason: "brand red is pending a token".into(),
        by: Author::human("rama"),
    };
    ed.transact(
        Author::human("rama"),
        "waive",
        vec![Op::SetWaivers {
            id: raw_id,
            waivers: vec![waiver],
        }],
    )
    .unwrap();
    let ok = ed.transact(
        Author::agent("designer", None),
        "rename",
        vec![Op::SetName {
            id: raw_id,
            name: "Brand".into(),
        }],
    );
    assert!(ok.is_ok());
}

#[test]
fn fixes_swap_matching_tokens_and_snap_spacing() {
    let ws = workspace();
    let rules = RuleSet::load(&ws, &[]).unwrap();
    let (mut d, p) = doc();
    let n = add(
        &mut d,
        Some(p),
        Node::frame("n").with_style(style(
            serde_json::json!({"background": "#ffffff", "padding": "10px 13px", "row-gap": 6}),
        )),
    );
    let ops = rules.fixes(&d, Some(&BTreeSet::from([n])));
    for op in &ops {
        d.apply(op).unwrap();
    }
    let s = serde_json::to_value(&d.node(n).unwrap().style).unwrap();
    assert_eq!(s["background"], "{color.bg}");
    assert_eq!(s["padding"], "8px 16px");
    assert_eq!(s["row-gap"], "8px");
    assert!(rules.lint(&d, Some(&BTreeSet::from([n]))).is_empty());
}
