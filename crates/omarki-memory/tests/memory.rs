use omarki_core::build;
use omarki_core::*;
use omarki_memory::*;

const DAY: u64 = 86_400_000;

fn src() -> Source {
    Source::Comment {
        by: "rama".into(),
        text: "".into(),
    }
}

#[test]
fn inbox_approve_and_supersede_on_contradiction() {
    let mut m = MemoryStore::default();
    let acme = Scope::Client("acme".into());
    let a = m.propose(
        "Acme hates gradients",
        acme.clone(),
        vec!["acme".into(), "gradients".into()],
        src(),
        0.8,
        0,
    );
    assert_eq!(m.inbox().len(), 1);
    m.approve(a, 1).unwrap();
    let b = m.propose(
        "Acme now likes gradients on hero sections",
        acme.clone(),
        vec!["acme".into(), "gradients".into()],
        src(),
        0.8,
        2,
    );
    assert_eq!(m.get(b).unwrap().contradicts, vec![a]);
    let superseded = m.approve(b, 3).unwrap();
    assert_eq!(superseded, vec![a]);
    assert_eq!(m.get(a).unwrap().status, Status::Superseded { by: b });
    let got = m.retrieve(
        "design a hero with gradients",
        &[Scope::Org, acme],
        &["acme".into()],
        4,
        10,
    );
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0.id, b);
}

#[test]
fn duplicates_confirm_instead_of_stacking() {
    let mut m = MemoryStore::default();
    let a = m.propose(
        "Use 8px radius on buttons",
        Scope::Org,
        vec![],
        src(),
        0.5,
        0,
    );
    let b = m.propose(
        "use 8px radius on buttons.",
        Scope::Org,
        vec![],
        src(),
        0.5,
        10,
    );
    assert_eq!(a, b);
    assert!((m.get(a).unwrap().confidence - 0.6).abs() < 1e-6);
}

#[test]
fn clients_never_leak() {
    let mut m = MemoryStore::default();
    let x = m.propose(
        "Client X brand colour is teal",
        Scope::Client("x".into()),
        vec!["brand".into()],
        src(),
        0.9,
        0,
    );
    let y = m.propose(
        "Client Y brand colour is orange",
        Scope::Client("y".into()),
        vec!["brand".into()],
        src(),
        0.9,
        0,
    );
    m.approve(x, 0).unwrap();
    m.approve(y, 0).unwrap();
    let got = m.retrieve(
        "brand colour",
        &[Scope::Org, Scope::Client("x".into())],
        &["brand".into()],
        0,
        10,
    );
    assert_eq!(got.iter().map(|(f, _)| f.id).collect::<Vec<_>>(), vec![x]);
}

#[test]
fn decay_flags_stale_and_use_refreshes() {
    let mut m = MemoryStore::default();
    m.half_life_days = 30.0;
    let a = m.propose(
        "Tight letter spacing on display type",
        Scope::Org,
        vec!["typography".into()],
        src(),
        0.8,
        0,
    );
    m.approve(a, 0).unwrap();
    assert!(m.stale(10 * DAY, 0.3).is_empty());
    assert_eq!(m.stale(90 * DAY, 0.3).len(), 1);
    let ctx = m.context(
        "display typography",
        &[Scope::Org],
        &["typography".into()],
        "",
        500,
        90 * DAY,
    );
    assert_eq!(ctx.facts.len(), 1);
    assert!(m.stale(90 * DAY, 0.3).is_empty());
}

#[test]
fn context_puts_rules_first_and_respects_budget() {
    let mut m = MemoryStore::default();
    for i in 0..40 {
        let id = m.propose(
            &format!("Button variant {i} prefers pill radius and bold labels"),
            Scope::Org,
            vec!["button".into()],
            src(),
            0.7,
            0,
        );
        m.approve(id, 0).unwrap();
    }
    let ctx = m.context(
        "design a button",
        &[Scope::Org],
        &["button".into()],
        "## Rules (org)\nRune icons only.",
        120,
        0,
    );
    assert!(ctx.text.starts_with("## Rules (org)"));
    assert!(ctx.tokens <= 120, "{}", ctx.tokens);
    assert!(ctx.truncated);
    assert!(!ctx.facts.is_empty());
}

#[test]
fn markdown_round_trip_and_file_persistence() {
    let mut m = MemoryStore::default();
    let a = m.propose(
        "Acme hates gradients",
        Scope::Client("acme".into()),
        vec!["acme".into()],
        src(),
        0.8,
        0,
    );
    m.approve(a, 0).unwrap();
    m.propose(
        "Prefer Geist for UI",
        Scope::Org,
        vec![],
        Source::Manual { by: "rama".into() },
        0.6,
        0,
    );
    let md = m.to_markdown();
    let mut back = MemoryStore::default();
    assert_eq!(back.import_markdown(&md, 0).unwrap(), 2);
    assert_eq!(back.get(a).unwrap().text, "Acme hates gradients");
    assert_eq!(back.get(a).unwrap().status, Status::Approved);
    assert_eq!(back.get(a).unwrap().entities, vec!["acme".to_string()]);

    let path = std::env::temp_dir().join(format!("omarki-mem-{}.json", NodeId::new()));
    let mut s = MemoryStore::open(&path).unwrap();
    s.propose("x is y", Scope::Org, vec![], src(), 0.5, 0);
    s.save().unwrap();
    assert_eq!(MemoryStore::open(&path).unwrap().facts.len(), 1);
}

#[test]
fn corrections_become_lessons() {
    let before: Style = serde_json::from_value(serde_json::json!({"border-radius": 16, "background": "linear-gradient(90deg, #f00 0%, #00f 100%)"})).unwrap();
    let after: Style = serde_json::from_value(
        serde_json::json!({"border-radius": 8, "background": "{color.surface}"}),
    )
    .unwrap();
    let l = lessons_from_correction("Button", &before, &after);
    assert!(
        l.contains(&"For Button, prefer border-radius: 8px over 16px".to_string()),
        "{l:?}"
    );
    assert!(
        l.iter()
            .any(|x| x.contains("prefer background: {color.surface}"))
    );
}

#[test]
fn taste_model_learns_a_preference() {
    let mut doc = Doc::new("t");
    let p = Node::new(NodeKind::Page, "p");
    let pid = p.id;
    doc.apply(&build::insert(&doc, None, None, vec![p]))
        .unwrap();
    fn make(doc: &mut Doc, pid: NodeId, radius: f32, shadow: bool) -> NodeId {
        let mut s = serde_json::json!({"border-radius": radius, "padding": 24});
        if shadow {
            s["box-shadow"] = serde_json::json!("0 8px 24px 0 #00000033");
        }
        let n = Node::frame("card").with_style(serde_json::from_value(s).unwrap());
        let id = n.id;
        let op = build::insert(doc, Some(pid), None, vec![n]);
        doc.apply(&op).unwrap();
        id
    }
    let soft: Vec<NodeId> = (0..4)
        .map(|i| make(&mut doc, pid, 12.0 + i as f32 * 4.0, false))
        .collect();
    let hard: Vec<NodeId> = (0..4).map(|_| make(&mut doc, pid, 0.0, true)).collect();
    let mut model = TasteModel::default();
    for _ in 0..20 {
        for (s, h) in soft.iter().zip(&hard) {
            model.learn(&Features::of(&doc, *s), &Features::of(&doc, *h));
        }
    }
    let fresh_soft = make(&mut doc, pid, 20.0, false);
    let fresh_hard = make(&mut doc, pid, 2.0, true);
    let p = model.prob_prefers(
        &Features::of(&doc, fresh_soft),
        &Features::of(&doc, fresh_hard),
    );
    assert!(p > 0.8, "{p}");
    let top: Vec<&str> = model.explain().iter().take(2).map(|(n, _)| *n).collect();
    assert!(
        top.contains(&"radius") || top.contains(&"shadows"),
        "{top:?}"
    );
}
