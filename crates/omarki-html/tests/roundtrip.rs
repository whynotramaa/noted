use omarki_core::build;
use omarki_core::*;
use omarki_html::*;

fn style(json: serde_json::Value) -> Style {
    serde_json::from_value(json).unwrap()
}

fn add(doc: &mut Doc, parent: Option<NodeId>, node: Node) -> NodeId {
    let id = node.id;
    let op = build::insert(doc, parent, None, vec![node]);
    doc.apply(&op).unwrap();
    id
}

pub fn landing() -> (Doc, NodeId) {
    let mut doc = Doc::new("site");
    doc.tokens
        .collections
        .insert("color".into(), Collection::new(&["light", "dark"]));
    doc.tokens
        .collections
        .insert("space".into(), Collection::new(&["default"]));
    doc.tokens
        .set(
            "color.brand",
            None,
            Some("#4f46e5".into()),
            Some(TokenType::Color),
        )
        .unwrap();
    doc.tokens
        .set(
            "color.surface",
            None,
            Some("#ffffff".into()),
            Some(TokenType::Color),
        )
        .unwrap();
    doc.tokens
        .set("color.surface", Some("dark"), Some("#0b0b12".into()), None)
        .unwrap();
    doc.tokens
        .set(
            "color.ink",
            None,
            Some("#111827".into()),
            Some(TokenType::Color),
        )
        .unwrap();
    doc.tokens
        .set("color.ink", Some("dark"), Some("#f3f4f6".into()), None)
        .unwrap();
    doc.tokens
        .set(
            "space.md",
            None,
            Some("16px".into()),
            Some(TokenType::Dimension),
        )
        .unwrap();
    doc.tokens
        .set(
            "space.lg",
            None,
            Some("{space.md}".into()),
            Some(TokenType::Dimension),
        )
        .unwrap();
    doc.breakpoints.insert("mobile".into(), 640.0);
    doc.breakpoints.insert("tablet".into(), 960.0);

    let page = add(&mut doc, None, Node::new(NodeKind::Page, "Landing"));
    let header = add(
        &mut doc,
        Some(page),
        Node::frame("Header")
            .with_role(Role::Header)
            .with_style(style(serde_json::json!({
                "display": "flex", "justify-content": "space-between", "align-items": "center",
                "padding": "{space.md} {space.lg}", "background": "{color.surface}", "color": "{color.ink}",
                "box-shadow": "0 1px 0 0 #0000001a"
            }))),
    );
    let mut logo = Node::frame("Logo").with_role(Role::Icon);
    logo.props.insert(
        "icon".into(),
        serde_json::json!({"set": "rune", "name": "compass"}),
    );
    add(&mut doc, Some(header), logo);
    let mut avatar = Node::frame("Avatar")
        .with_role(Role::Avatar)
        .with_style(style(
            serde_json::json!({"width": 32, "height": 32, "border-radius": "999px"}),
        ));
    avatar.props.insert(
        "avatar".into(),
        serde_json::json!({"provider": "inkfolk", "style": "folk", "seed": "user-01"}),
    );
    add(&mut doc, Some(header), avatar);

    let hero = add(
        &mut doc,
        Some(page),
        Node::frame("Hero").with_role(Role::Section).with_style(style(serde_json::json!({
            "display": "grid", "grid-template-columns": "repeat(2, 1fr)", "column-gap": 32, "padding": 64,
            "background": "linear-gradient(135deg, {color.brand} 0%, #9333ea 100%)"
        }))),
    );
    doc.apply(&Op::SetStyle {
        id: hero,
        mode: Some("breakpoint:mobile".into()),
        patch: StylePatch::set(style(
            serde_json::json!({"grid-template-columns": "1fr", "padding": 24}),
        )),
    })
    .unwrap();
    doc.apply(&Op::SetStyle {
        id: hero,
        mode: Some("color:dark".into()),
        patch: StylePatch::set(style(
            serde_json::json!({"box-shadow": "inset 0 0 0 1px #ffffff22"}),
        )),
    })
    .unwrap();
    let title = Node::new(
        NodeKind::Text {
            runs: vec![
                TextRun::plain("Design that "),
                TextRun { text: "remembers".into(), style: style(serde_json::json!({"font-style": "italic", "color": "#fde68a"})) },
            ],
        },
        "Title",
    )
    .with_role(Role::Heading1)
    .with_style(style(serde_json::json!({"font-size": 56, "font-weight": 700, "line-height": 1.1, "letter-spacing": "-1px"})));
    add(&mut doc, Some(hero), title);
    let cta = add(
        &mut doc,
        Some(hero),
        Node::text("CTA", "Start building").with_role(Role::Button).with_style(style(serde_json::json!({
            "padding": "12px 20px", "border-radius": 12, "background": "{color.surface}", "color": "{color.brand}",
            "border": "1px solid {color.brand}", "cursor": "pointer", "transform": "translate(0px, 0px)"
        }))),
    );
    doc.apply(&Op::SetStyle { id: cta, mode: Some("state:hover".into()), patch: StylePatch::set(style(serde_json::json!({"transform": "translate(0px, -2px)", "box-shadow": "0 8px 24px -8px #4f46e5"}))) }).unwrap();
    add(
        &mut doc,
        Some(hero),
        Node::new(
            NodeKind::Image {
                asset: "b3a1.png".into(),
                alt: "Product shot".into(),
            },
            "Shot",
        )
        .with_style(style(
            serde_json::json!({"width": "100%", "border-radius": "16px 16px 0 0"}),
        )),
    );
    (doc, page)
}

#[test]
fn export_then_import_is_lossless() {
    let (doc, page) = landing();
    let diffs = round_trip_diff(&doc, page);
    assert!(diffs.is_empty(), "{diffs:#?}");
}

#[test]
fn export_shape() {
    let (doc, page) = landing();
    let b = to_html(
        &doc,
        page,
        &ExportOptions {
            keep_ids: false,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        b.css.contains(":root {\n  --color-brand: #4f46e5;"),
        "{}",
        b.css
    );
    assert!(b.css.contains("--space-lg: var(--space-md);"));
    assert!(
        b.css
            .contains("[data-color=\"dark\"] {\n  --color-ink: #f3f4f6;")
    );
    assert!(b.css.contains(".cta:hover {"));
    assert!(b.css.contains("[data-color=\"dark\"] .hero {"));
    let tablet = b.css.find("@media (max-width: 960px)");
    let mobile = b.css.find("@media (max-width: 640px)").unwrap();
    assert!(tablet.is_none_or(|t| t < mobile));
    assert!(
        b.body.contains(
            "<h1 class=\"title\">Design that <span class=\"title-r1\">remembers</span></h1>"
        ),
        "{}",
        b.body
    );
    assert!(
        b.body
            .contains("<button class=\"cta\">Start building</button>")
    );
    assert!(b.body.contains("src=\"icons/rune/compass.svg\""));
    assert!(b.body.contains(
        "data-avatar=\"inkfolk\" data-avatar-style=\"folk\" data-avatar-seed=\"user-01\""
    ));
    assert!(!b.body.contains("data-omarki-id"));
}

#[test]
fn react_export_is_valid_looking_jsx() {
    let (doc, page) = landing();
    let (file, jsx, css) = react_component(&doc, page).unwrap();
    assert_eq!(file, "Landing.jsx");
    assert!(jsx.contains("export default function Landing()"));
    assert!(jsx.contains("className=\"hero\""));
    assert!(!jsx.contains(" class=\""));
    assert!(jsx.contains("alt=\"Product shot\" />"), "{jsx}");
    assert!(css.contains(".hero {"));
}

#[test]
fn imports_hand_written_html_with_vars() {
    let html = r#"<!doctype html><html><head><style>
      :root { --color-primary: #0ea5e9; --space-sm: 8px; }
      .card { display: flex; flex-direction: column; row-gap: var(--space-sm); padding: 24px; border-radius: 12px; background: #fff; }
      .card h2 { margin: 0 }
      .title { color: var(--color-primary); font-size: 20px; }
      .card:hover { box-shadow: 0 4px 12px 0 rgba(0,0,0,0.1); }
      @media (max-width: 500px) { .card { padding: 12px; } }
      .weird { text-shadow: 1px 1px red; }
    </style></head><body>
      <div class="card"><h2 class="title">Hello <em>there</em></h2><p>Body copy</p><span class="weird">x</span></div>
    </body></html>"#;
    let doc = Doc::new("target");
    let r = from_html(html, &doc);
    assert_eq!(
        r.tokens
            .resolve("color.primary", &Default::default())
            .unwrap(),
        "#0ea5e9"
    );
    let card = &r.nodes[0];
    assert_eq!(card.name, "card");
    assert_eq!(
        serde_json::to_value(&card.style).unwrap()["row-gap"],
        "{space.sm}"
    );
    assert!(card.modes.contains_key("state:hover"));
    assert_eq!(
        serde_json::to_value(&card.modes["breakpoint:w500"]).unwrap()["padding"],
        "12px"
    );
    let title = &r.nodes[1];
    assert_eq!(title.role, Some(Role::Heading2));
    let NodeKind::Text { runs } = &title.kind else {
        panic!("title should be text")
    };
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[1].text, "there");
    assert!(
        r.warnings.iter().any(|w| w.contains("text-shadow")),
        "{:?}",
        r.warnings
    );
    assert!(
        !r.warnings.iter().any(|w| w.contains(".card h2")),
        "{:?}",
        r.warnings
    );
    let margin = serde_json::to_value(&title.style).unwrap();
    assert_eq!(margin["margin"], "0", "{margin}");

    let mut target = Doc::new("t");
    let op = r.into_op(&target, None, None);
    target.apply(&op).unwrap();
    assert_eq!(target.len(), 4);
}

#[test]
fn foreign_html_bakes_browser_defaults_and_shorthands() {
    let doc = Doc::new("t");
    let r = from_html(
        r#"<style>.col { display: flex; flex-direction: column; gap: 24px 8px; }</style>
<div class="col"><h1>Title</h1><h5 style="font-size: 20px">Small</h5><p>Body</p><ul><li>One</li></ul></div>"#,
        &doc,
    );
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    let css = |name: &str, k: StyleKey| {
        r.nodes
            .iter()
            .find(|n| n.name == name)
            .and_then(|n| n.style.get_css(k, &omarki_core::css::Braces))
    };
    assert_eq!(css("col", StyleKey::RowGap).as_deref(), Some("24px"));
    assert_eq!(css("col", StyleKey::ColumnGap).as_deref(), Some("8px"));
    assert_eq!(css("h1", StyleKey::FontSize).as_deref(), Some("32px"));
    assert_eq!(css("h1", StyleKey::FontWeight).as_deref(), Some("700"));
    assert_eq!(css("h1", StyleKey::Margin).as_deref(), Some("21.44px 0"));
    assert_eq!(
        css("h5", StyleKey::Margin).as_deref(),
        Some("33.4px 0"),
        "em margins follow the author's font size"
    );
    assert_eq!(css("p", StyleKey::Margin).as_deref(), Some("16px 0"));
    assert_eq!(css("ul", StyleKey::Padding).as_deref(), Some("0 0 0 40px"));
}

#[test]
fn per_side_borders_import_and_export() {
    let doc = Doc::new("t");
    let r = from_html(
        r#"<style>.foot { border-top: 1px solid #e5e5e5; } .card { border: 1px solid #ddd; border-bottom: 3px solid #2563eb; }</style>
        <footer class="foot">x</footer><div class="card">y</div>"#,
        &doc,
    );
    assert!(
        !r.warnings.iter().any(|w| w.contains("border")),
        "{:?}",
        r.warnings
    );
    let v = |i: usize| serde_json::to_value(&r.nodes[i].style).unwrap();
    // nodes[0] is the wrapper the fragment is imported into.
    assert_eq!(v(1)["border-top"], "1px solid #e5e5e5");
    assert_eq!(v(2)["border-bottom"], "3px solid #2563eb");
    let mut target = Doc::new("t");
    target.apply(&r.into_op(&target, None, None)).unwrap();
    let card = target.find_by_name("card")[0];
    let html = to_html(&target, card, &Default::default()).unwrap();
    let css = html.css + &html.html;
    let (all, bottom) = (
        css.find("border: 1px solid").unwrap(),
        css.find("border-bottom: 3px solid").unwrap(),
    );
    assert!(
        all < bottom,
        "the side is written after border so it wins the cascade: {css}"
    );
}
