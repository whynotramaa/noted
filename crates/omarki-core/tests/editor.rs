use std::collections::{BTreeMap, BTreeSet};

use omarki_core::build;
use omarki_core::css::{Dim, Value};
use omarki_core::*;
use proptest::prelude::*;

fn page(doc: &mut Doc) -> NodeId {
    let p = Node::new(NodeKind::Page, "Page 1");
    let id = p.id;
    let op = build::insert(doc, None, None, vec![p]);
    doc.apply(&op).unwrap();
    id
}

fn add(doc: &mut Doc, parent: NodeId, node: Node) -> NodeId {
    let id = node.id;
    let op = build::insert(doc, Some(parent), None, vec![node]);
    doc.apply(&op).unwrap();
    id
}

fn width(px: f32) -> Style {
    Style {
        width: Some(Value::Literal(Dim::Px(px))),
        ..Default::default()
    }
}

#[test]
fn undo_redo_per_author() {
    let mut doc = Doc::new("t");
    let p = page(&mut doc);
    let f = add(&mut doc, p, Node::frame("card"));
    let mut ed = Editor::new(doc);
    let human = Author::human("rama");
    let agent = Author::agent("designer-1", Some("designer"));

    ed.transact(
        human.clone(),
        "w100",
        vec![Op::SetStyle {
            id: f,
            mode: None,
            patch: StylePatch::set(width(100.0)),
        }],
    )
    .unwrap();
    ed.transact(
        agent.clone(),
        "w200",
        vec![Op::SetStyle {
            id: f,
            mode: None,
            patch: StylePatch::set(width(200.0)),
        }],
    )
    .unwrap();
    ed.transact(
        human.clone(),
        "rename",
        vec![Op::SetName {
            id: f,
            name: "Card".into(),
        }],
    )
    .unwrap();

    ed.undo(&human).unwrap();
    assert_eq!(ed.doc.node(f).unwrap().name, "card");
    assert_eq!(
        ed.doc.node(f).unwrap().style,
        width(200.0),
        "agent's later edit survives human undo"
    );

    ed.undo(&agent).unwrap();
    assert_eq!(ed.doc.node(f).unwrap().style, width(100.0));

    ed.redo(&agent).unwrap();
    assert_eq!(ed.doc.node(f).unwrap().style, width(200.0));
    assert!(ed.log().iter().any(|e| e.label == "undo: rename"));
}

struct NoWideThings;
impl CommitGuard for NoWideThings {
    fn check(&self, doc: &Doc, touched: &BTreeSet<NodeId>, _: &Author) -> Vec<Violation> {
        touched
            .iter()
            .filter_map(|id| doc.node(*id))
            .filter(|n| matches!(n.style.width, Some(Value::Literal(Dim::Px(w))) if w > 500.0))
            .map(|n| Violation {
                rule: "max-width".into(),
                node: Some(n.id),
                message: "too wide".into(),
                hard: true,
            })
            .collect()
    }
}

#[test]
fn hard_violation_rolls_back_whole_txn() {
    let mut doc = Doc::new("t");
    let p = page(&mut doc);
    let f = add(&mut doc, p, Node::frame("hero"));
    let before = doc.clone();
    let mut ed = Editor::new(doc);
    ed.add_guard(Box::new(NoWideThings));
    let txn = ed.begin(Author::agent("a", None), "make hero");
    ed.apply(
        txn,
        Op::SetName {
            id: f,
            name: "Hero".into(),
        },
    )
    .unwrap();
    ed.apply(
        txn,
        Op::SetStyle {
            id: f,
            mode: None,
            patch: StylePatch::set(width(900.0)),
        },
    )
    .unwrap();
    assert_eq!(
        ed.doc.node(f).unwrap().name,
        "Hero",
        "visible while streaming"
    );
    let err = ed.commit(txn).unwrap_err();
    assert!(err.to_string().contains("max-width"), "{err}");
    assert_eq!(ed.doc, before);
    assert!(ed.log().is_empty());
}

#[test]
fn revert_agent_work_in_window() {
    fn clock() -> u64 {
        use std::sync::atomic::{AtomicU64, Ordering};
        static C: AtomicU64 = AtomicU64::new(1_000);
        C.fetch_add(1_000, Ordering::SeqCst)
    }
    let mut doc = Doc::new("t");
    let p = page(&mut doc);
    let mut ed = Editor::new(doc);
    ed.set_clock(clock);
    let agent = Author::agent("swarm-3", None);
    let human = Author::human("rama");
    let keep = Node::frame("human made");
    let keep_id = keep.id;
    let op = build::insert(&ed.doc, Some(p), None, vec![keep]);
    ed.transact(human.clone(), "add", vec![op]).unwrap();
    for i in 0..3 {
        let n = Node::frame(format!("agent {i}"));
        let op = build::insert(&ed.doc, Some(p), None, vec![n]);
        ed.transact(agent.clone(), "agent add", vec![op]).unwrap();
    }
    ed.transact(
        agent.clone(),
        "agent rename",
        vec![Op::SetName {
            id: keep_id,
            name: "renamed".into(),
        }],
    )
    .unwrap();
    let (reverted, skipped) = ed.revert_author_since(&agent, 0, human.clone()).unwrap();
    assert_eq!((reverted, skipped), (4, 0));
    assert_eq!(ed.doc.children(Some(p)), vec![keep_id]);
    assert_eq!(ed.doc.node(keep_id).unwrap().name, "human made");
}

#[test]
fn cannot_move_into_own_subtree() {
    let mut doc = Doc::new("t");
    let p = page(&mut doc);
    let a = add(&mut doc, p, Node::frame("a"));
    let b = add(&mut doc, a, Node::frame("b"));
    let op = build::move_to(&doc, a, Some(b), None);
    assert!(matches!(doc.apply(&op), Err(OpError::Cycle(..))));
    let t = add(&mut doc, p, Node::text("t", "hi"));
    let op = build::move_to(&doc, a, Some(t), None);
    assert!(matches!(doc.apply(&op), Err(OpError::NotContainer(_))));
}

#[test]
fn instance_resolves_variant_props_and_overrides() {
    let mut doc = Doc::new("t");
    let p = page(&mut doc);
    let lib = add(&mut doc, p, Node::frame("components"));
    let primary = add(
        &mut doc,
        lib,
        Node::frame("Button/primary").with_style(width(120.0)),
    );
    let label = add(&mut doc, primary, Node::text("label", "Button"));
    let ghost = add(
        &mut doc,
        lib,
        Node::frame("Button/ghost").with_style(width(80.0)),
    );
    add(&mut doc, ghost, Node::text("label", "Button"));
    let cid = ComponentId::new();
    let set = ComponentSet {
        id: cid,
        name: "Button".into(),
        axes: vec![Axis {
            name: "tone".into(),
            values: vec!["primary".into(), "ghost".into()],
        }],
        props: vec![PropDef {
            name: "label".into(),
            kind: PropKind::Text { target: label },
            default: "Button".into(),
        }],
        variants: vec![
            Variant {
                values: BTreeMap::from([("tone".into(), "primary".into())]),
                root: primary,
            },
            Variant {
                values: BTreeMap::from([("tone".into(), "ghost".into())]),
                root: ghost,
            },
        ],
        description: String::new(),
        tags: vec![],
    };
    doc.apply(&Op::SetComponent {
        id: cid,
        set: Some(set),
    })
    .unwrap();
    let inst = Node::new(
        NodeKind::Instance {
            component: cid,
            variant: BTreeMap::new(),
            props: BTreeMap::from([("label".into(), serde_json::json!("Buy now"))]),
            overrides: vec![],
        },
        "cta",
    )
    .with_style(Style {
        height: Some(Value::Literal(Dim::Px(40.0))),
        ..Default::default()
    });
    let inst_id = add(&mut doc, p, inst);
    let r = Resolver::new(&doc).resolve(inst_id).unwrap();
    assert_eq!(r.name, "cta");
    assert_eq!(r.style.width, Some(Value::Literal(Dim::Px(120.0))));
    assert_eq!(r.style.height, Some(Value::Literal(Dim::Px(40.0))));
    assert_eq!(r.children[0].kind.text().as_deref(), Some("Buy now"));
    assert_eq!(doc.component_usages(cid), vec![inst_id]);
    assert!(matches!(
        doc.apply(&Op::Delete { id: primary }),
        Err(OpError::VariantRoot(..))
    ));
}

#[test]
fn doc_json_round_trip_keeps_index() {
    let mut doc = Doc::new("t");
    let p = page(&mut doc);
    let a = add(&mut doc, p, Node::frame("a"));
    let b = add(&mut doc, p, Node::text("b", "x"));
    let json = serde_json::to_string(&doc).unwrap();
    let back: Doc = serde_json::from_str(&json).unwrap();
    assert_eq!(back, doc);
    assert_eq!(back.children(Some(p)), vec![a, b]);
}

#[derive(Debug, Clone)]
pub enum Action {
    Insert(usize, bool),
    Delete(usize),
    Move(usize, usize, usize),
    Style(usize, u8),
    Rename(usize),
}

fn action() -> impl Strategy<Value = Action> {
    prop_oneof![
        (any::<usize>(), any::<bool>()).prop_map(|(a, b)| Action::Insert(a, b)),
        any::<usize>().prop_map(Action::Delete),
        (any::<usize>(), any::<usize>(), any::<usize>())
            .prop_map(|(a, b, c)| Action::Move(a, b, c)),
        (any::<usize>(), any::<u8>()).prop_map(|(a, b)| Action::Style(a, b)),
        any::<usize>().prop_map(Action::Rename),
    ]
}

pub fn random_op(doc: &Doc, a: &Action) -> Option<Op> {
    let ids: Vec<NodeId> = doc.nodes().map(|n| n.id).collect();
    let pick = |i: usize| ids.get(i % ids.len().max(1)).copied();
    Some(match a {
        Action::Insert(i, text) => {
            let parent = pick(*i)?;
            let n = if *text {
                Node::text("t", "x")
            } else {
                Node::frame("f")
            };
            build::insert(doc, Some(parent), Some(*i % 3), vec![n])
        }
        Action::Delete(i) => Op::Delete { id: pick(*i)? },
        Action::Move(i, j, k) => build::move_to(doc, pick(*i)?, Some(pick(*j)?), Some(*k % 4)),
        Action::Style(i, v) => {
            let patch = if v % 3 == 0 {
                StylePatch {
                    set: Box::default(),
                    unset: vec![StyleKey::Width],
                }
            } else {
                StylePatch::set(Style {
                    width: Some(Value::Literal(Dim::Px(*v as f32))),
                    opacity: Some(Value::Literal(0.5)),
                    ..Default::default()
                })
            };
            Op::SetStyle {
                id: pick(*i)?,
                mode: (v % 2 == 0).then(|| "theme:dark".into()),
                patch,
            }
        }
        Action::Rename(i) => Op::SetName {
            id: pick(*i)?,
            name: format!("n{i}"),
        },
    })
}

proptest! {
    #[test]
    fn inverses_restore_exactly(actions in proptest::collection::vec(action(), 1..60)) {
        let mut doc = Doc::new("p");
        page(&mut doc);
        let start = doc.clone();
        let mut inverses = Vec::new();
        for a in &actions {
            if let Some(op) = random_op(&doc, a) {
                let snapshot = doc.clone();
                match doc.apply(&op) {
                    Ok(inv) => inverses.push(inv),
                    Err(_) => prop_assert_eq!(&doc, &snapshot, "failed op must not mutate"),
                }
            }
        }
        for inv in inverses.into_iter().rev() {
            doc.apply(&inv).unwrap();
        }
        prop_assert_eq!(doc, start);
    }
}

#[test]
fn ops_stay_small() {
    let size = std::mem::size_of::<Op>();
    assert!(
        size <= 192,
        "Op grew to {size} bytes; box the large variant"
    );
}
