use omarki_core::css::{Dim, Value};
use omarki_core::*;
use omarki_sync::*;
use proptest::prelude::*;
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

fn seed_doc() -> Doc {
    let mut d = Doc::new("shared");
    let p = Node {
        id: NodeId::from_u128(1),
        ..Node::new(NodeKind::Page, "p")
    };
    let op = build::insert(&d, None, None, vec![p]);
    d.apply(&op).unwrap();
    for i in 0..4u128 {
        let f = Node {
            id: NodeId::from_u128(10 + i),
            parent: Some(NodeId::from_u128(1)),
            ..Node::frame(format!("f{i}"))
        };
        let op = build::insert(&d, Some(NodeId::from_u128(1)), None, vec![f]);
        d.apply(&op).unwrap();
    }
    d
}

fn random_ops(doc: &Doc, rng: &mut StdRng) -> Vec<Op> {
    let ids: Vec<NodeId> = doc
        .nodes()
        .filter(|n| n.parent.is_some())
        .map(|n| n.id)
        .collect();
    let containers: Vec<NodeId> = doc
        .nodes()
        .filter(|n| n.kind.can_have_children())
        .map(|n| n.id)
        .collect();
    let pick = |rng: &mut StdRng, v: &[NodeId]| v[rng.random_range(0..v.len())];
    let n = rng.random_range(1..4);
    (0..n)
        .filter_map(|_| {
            Some(match rng.random_range(0..6) {
                0 => {
                    let parent = pick(rng, &containers);
                    build::insert(
                        doc,
                        Some(parent),
                        Some(rng.random_range(0..3)),
                        vec![Node::frame("new")],
                    )
                }
                1 if !ids.is_empty() => Op::Delete {
                    id: pick(rng, &ids),
                },
                2 if !ids.is_empty() => build::move_to(
                    doc,
                    pick(rng, &ids),
                    Some(pick(rng, &containers)),
                    Some(rng.random_range(0..3)),
                ),
                3 | 4 if !ids.is_empty() => {
                    let mut s = Style::default();
                    if rng.random_bool(0.5) {
                        s.width = Some(Value::Literal(Dim::Px(rng.random_range(1..500) as f32)));
                    } else {
                        s.opacity = Some(Value::Literal(rng.random_range(0..10) as f32 / 10.0));
                    }
                    Op::SetStyle {
                        id: pick(rng, &ids),
                        mode: None,
                        patch: StylePatch::set(s),
                    }
                }
                _ if !ids.is_empty() => Op::SetName {
                    id: pick(rng, &ids),
                    name: format!("n{}", rng.random_range(0..100)),
                },
                _ => return None,
            })
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn clients_converge_to_server(seed in any::<u64>()) {
        let mut rng = StdRng::seed_from_u64(seed);
        let base = seed_doc();
        let mut server = ServerDoc::new(base.clone());
        let mut clients: Vec<ClientDoc> = (0..3).map(|i| ClientDoc::new(format!("c{i}"), base.clone(), 0)).collect();
        let mut inbox: Vec<(String, u64, Vec<Op>)> = Vec::new();
        let mut log: Vec<Commit> = Vec::new();
        let mut delivered = [0usize; 3];
        for _ in 0..60 {
            match rng.random_range(0..3) {
                0 => {
                    let i = rng.random_range(0..3);
                    let ops = random_ops(&clients[i].doc, &mut rng);
                    if let Some((batch, ops)) = clients[i].local(ops) {
                        inbox.push((clients[i].id.clone(), batch, ops));
                    }
                }
                1 if !inbox.is_empty() => {
                    let (client, batch, ops) = inbox.remove(0);
                    let c = server.commit(&client, &Author::human(&client), batch, ops);
                    log.push(c);
                }
                _ => {
                    let i = rng.random_range(0..3);
                    if delivered[i] < log.len() {
                        clients[i].receive(&log[delivered[i]]);
                        delivered[i] += 1;
                    }
                }
            }
        }
        while !inbox.is_empty() {
            let (client, batch, ops) = inbox.remove(0);
            let c = server.commit(&client, &Author::human(&client), batch, ops);
            log.push(c);
        }
        for (i, c) in clients.iter_mut().enumerate() {
            for commit in &log[delivered[i]..] {
                c.receive(commit);
            }
            prop_assert_eq!(c.pending(), 0);
            prop_assert_eq!(&c.doc, server.doc(), "client {} diverged", i);
        }
    }
}

#[test]
fn concurrent_style_edits_merge_per_property() {
    let base = seed_doc();
    let f = NodeId::from_u128(10);
    let mut server = ServerDoc::new(base.clone());
    let mut a = ClientDoc::new("a", base.clone(), 0);
    let mut b = ClientDoc::new("b", base, 0);
    let width = |px| Style {
        width: Some(Value::Literal(Dim::Px(px))),
        ..Default::default()
    };
    let (ba, oa) = a
        .local(vec![Op::SetStyle {
            id: f,
            mode: None,
            patch: StylePatch::set(width(100.0)),
        }])
        .unwrap();
    let (bb, ob) = b
        .local(vec![Op::SetStyle {
            id: f,
            mode: None,
            patch: StylePatch::set(Style {
                opacity: Some(Value::Literal(0.5)),
                ..Default::default()
            }),
        }])
        .unwrap();
    let c1 = server.commit("a", &Author::human("a"), ba, oa);
    let c2 = server.commit("b", &Author::human("b"), bb, ob);
    for c in [&c1, &c2] {
        a.receive(c);
        b.receive(c);
    }
    let s = &server.doc().node(f).unwrap().style;
    assert!(s.width.is_some() && s.opacity.is_some());
    assert_eq!(&a.doc, server.doc());
    assert_eq!(&b.doc, server.doc());
}
