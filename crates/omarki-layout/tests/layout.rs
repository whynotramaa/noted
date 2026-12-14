use omarki_core::build;
use omarki_core::*;
use omarki_layout::{ApproxText, layout, responsive_sweep};

fn style(json: serde_json::Value) -> Style {
    serde_json::from_value(json).unwrap()
}

fn add(doc: &mut Doc, parent: Option<NodeId>, node: Node) -> NodeId {
    let id = node.id;
    let op = build::insert(doc, parent, None, vec![node]);
    doc.apply(&op).unwrap();
    id
}

fn fixture() -> (Doc, NodeId, NodeId, Vec<NodeId>) {
    let mut doc = Doc::new("layout");
    doc.tokens
        .collections
        .insert("space".into(), Collection::new(&["default"]));
    doc.tokens
        .set(
            "space.md",
            None,
            Some("16px".into()),
            Some(TokenType::Dimension),
        )
        .unwrap();
    doc.breakpoints.insert("mobile".into(), 600.0);
    let page = add(&mut doc, None, Node::new(NodeKind::Page, "Home"));
    let row = add(
        &mut doc,
        Some(page),
        Node::frame("row").with_style(style(serde_json::json!({
            "display": "flex", "padding": "{space.md}", "column-gap": "{space.md}", "row-gap": 8
        }))),
    );
    let mut mobile = Style::default();
    mobile.set_css("flex-direction", "column", &Braces).unwrap();
    doc.apply(&Op::SetStyle {
        id: row,
        mode: Some("breakpoint:mobile".into()),
        patch: StylePatch::set(mobile),
    })
    .unwrap();
    let cards = (0..3)
        .map(|i| {
            add(
                &mut doc,
                Some(row),
                Node::frame(format!("card {i}"))
                    .with_style(style(serde_json::json!({"flex-grow": 1, "height": 100}))),
            )
        })
        .collect();
    (doc, page, row, cards)
}

#[test]
fn flex_row_with_token_spacing() {
    let (doc, page, _, cards) = fixture();
    let r = layout(&doc, page, 1000.0, None, &[], &ApproxText::default()).unwrap();
    let b: Vec<_> = cards.iter().map(|c| r.by_source(*c).unwrap()).collect();
    assert_eq!(b[0].x, 16.0);
    assert_eq!(b[0].y, 16.0);
    let w = (1000.0 - 32.0 - 32.0) / 3.0;
    assert!((b[0].w - w).abs() < 1.0, "{}", b[0].w);
    assert!((b[1].x - (16.0 + w + 16.0)).abs() < 1.0, "{}", b[1].x);
}

#[test]
fn breakpoint_mode_switches_direction() {
    let (doc, page, _, cards) = fixture();
    let r = layout(&doc, page, 400.0, None, &[], &ApproxText::default()).unwrap();
    assert_eq!(r.modes, vec!["breakpoint:mobile".to_string()]);
    let (a, b) = (
        r.by_source(cards[0]).unwrap(),
        r.by_source(cards[1]).unwrap(),
    );
    assert_eq!(a.x, b.x);
    assert_eq!(b.y, a.y + 100.0 + 8.0);
}

#[test]
fn text_wraps_and_sweep_finds_overflow() {
    let mut doc = Doc::new("t");
    let page = add(&mut doc, None, Node::new(NodeKind::Page, "p"));
    let fixed = add(
        &mut doc,
        Some(page),
        Node::frame("fixed").with_style(style(serde_json::json!({"width": 500, "height": 40}))),
    );
    let para = add(
        &mut doc,
        Some(page),
        Node::text("para", "word ".repeat(40))
            .with_style(style(serde_json::json!({"font-size": 10}))),
    );
    let r = layout(&doc, page, 300.0, None, &[], &ApproxText::default()).unwrap();
    let t = r.by_source(para).unwrap();
    assert!(t.w <= 300.0 && t.h > 12.0 * 3.0, "{t:?}");
    assert_eq!(r.by_source(fixed).unwrap().w, 500.0);
    let sweep = responsive_sweep(&doc, page, &[320.0, 1280.0], &ApproxText::default());
    assert_eq!(sweep[0].1, vec![("p".to_string(), "fixed".to_string())]);
    assert!(sweep[1].1.is_empty());
}

#[test]
fn a_side_border_overrides_border_in_layout_and_paint() {
    let mut doc = Doc::new("borders");
    let page = add(&mut doc, None, Node::new(NodeKind::Page, "Home"));
    let card = add(
        &mut doc,
        Some(page),
        Node::frame("card").with_style(style(serde_json::json!({
            "width": "100px", "height": "50px",
            "border": "1px solid #dddddd",
            "border-top": "4px solid #2563eb",
            "border-left": "none"
        }))),
    );
    let inner = add(
        &mut doc,
        Some(card),
        Node::frame("inner").with_style(style(serde_json::json!({ "height": "10px" }))),
    );
    let l = omarki_layout::layout_for_paint(&doc, page, 400.0, None, &[], &ApproxText::default())
        .unwrap();
    let b = l
        .by_source(card)
        .unwrap()
        .paint
        .as_ref()
        .unwrap()
        .border
        .unwrap();
    assert_eq!(
        b.widths,
        [4.0, 1.0, 1.0, 0.0],
        "top overrides, left removed"
    );
    assert_ne!(b.colors[0], b.colors[1], "each side keeps its own colour");
    // The content box starts inside the top stroke and the missing left one.
    let (c, i) = (l.by_source(card).unwrap(), l.by_source(inner).unwrap());
    assert_eq!(i.y - c.y, 4.0);
    assert_eq!(i.x - c.x, 0.0);
    assert_eq!(i.w, 99.0, "100 minus the right stroke");
}
