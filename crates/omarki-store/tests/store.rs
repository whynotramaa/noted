use std::collections::BTreeMap;

use omarki_core::tokens::TokenDef;
use omarki_core::*;
use omarki_store::library::{component_from, insert_ops, snippet_from};
use omarki_store::*;

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("omarki-store-{}-{name}", NodeId::new()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn page(ed: &mut Editor, name: &str) -> NodeId {
    let p = Node::new(NodeKind::Page, name);
    let id = p.id;
    let op = build::insert(&ed.doc, None, None, vec![p]);
    ed.transact(Author::human("rama"), "page", vec![op])
        .unwrap();
    id
}

#[test]
fn reopen_replays_ops_and_keeps_history() {
    let dir = tmp("reopen");
    let path = dir.join("site.omarki");
    let mut store = FileStore::create(&path, &Doc::new("site")).unwrap();
    let (_, mut ed) = FileStore::open(&path).unwrap();
    let p = page(&mut ed, "Home");
    let card = Node::frame("card");
    let cid = card.id;
    let op = build::insert(&ed.doc, Some(p), None, vec![card]);
    ed.transact(Author::agent("designer", None), "card", vec![op])
        .unwrap();
    assert_eq!(store.sync(&ed).unwrap(), 2);
    assert_eq!(store.sync(&ed).unwrap(), 0);
    drop(store);
    let (_, back) = FileStore::open(&path).unwrap();
    assert_eq!(back.doc.children(Some(p)), vec![cid]);
    assert_eq!(back.log().len(), 2);
    assert_eq!(
        back.last_author_of(cid),
        Some(&Author::agent("designer", None))
    );
}

#[test]
fn snapshot_compacts_replay_base() {
    let dir = tmp("snap");
    let path = dir.join("big.omarki");
    let mut store = FileStore::create(&path, &Doc::new("big")).unwrap();
    let (_, mut ed) = FileStore::open(&path).unwrap();
    let p = page(&mut ed, "p");
    let f = Node::frame("f");
    let fid = f.id;
    let op = build::insert(&ed.doc, Some(p), None, vec![f]);
    ed.transact(Author::human("r"), "f", vec![op]).unwrap();
    for i in 0..(omarki_store::file::SNAPSHOT_EVERY + 5) {
        ed.transact(
            Author::human("r"),
            "rename",
            vec![Op::SetName {
                id: fid,
                name: format!("f{i}"),
            }],
        )
        .unwrap();
        if i % 50 == 0 {
            store.sync(&ed).unwrap();
        }
    }
    store.sync(&ed).unwrap();
    let (_, back) = FileStore::open(&path).unwrap();
    assert_eq!(back.doc, ed.doc);
}

#[test]
fn assets_are_content_addressed() {
    let dir = tmp("assets");
    let store = FileStore::create(&dir.join("a.omarki"), &Doc::new("a")).unwrap();
    let h1 = store.put_asset(b"png bytes", "image/png").unwrap();
    let h2 = store.put_asset(b"png bytes", "image/png").unwrap();
    assert_eq!(h1, h2);
    assert_eq!(store.asset_hashes().unwrap().len(), 1);
    assert_eq!(store.asset(&h1).unwrap().unwrap().1, b"png bytes");
}

#[test]
fn library_moves_snippets_and_components_between_files() {
    let dir = tmp("lib");
    let ws = Workspace::open(&dir).unwrap();

    let a_path = dir.join("a.omarki");
    let mut a_store = FileStore::create(&a_path, &Doc::new("a")).unwrap();
    let (_, mut a) = FileStore::open(&a_path).unwrap();
    let pa = page(&mut a, "Home");
    let btn = Node::frame("Button/primary")
        .with_style(serde_json::from_value(serde_json::json!({"padding": "8px 16px"})).unwrap());
    let btn_id = btn.id;
    let label = Node {
        parent: Some(btn_id),
        ..Node::text("label", "Go")
    };
    let op = build::insert(&a.doc, Some(pa), None, vec![btn, label]);
    a.transact(Author::human("r"), "btn", vec![op]).unwrap();
    let comp = ComponentId::new();
    let set = ComponentSet {
        id: comp,
        name: "Button".into(),
        axes: vec![],
        props: vec![],
        variants: vec![Variant {
            values: BTreeMap::new(),
            root: btn_id,
        }],
        description: String::new(),
        tags: vec![],
    };
    a.transact(
        Author::human("r"),
        "component",
        vec![Op::SetComponent {
            id: comp,
            set: Some(set),
        }],
    )
    .unwrap();
    a_store.sync(&a).unwrap();

    let item = ws
        .save_item(
            "Button",
            vec!["cta".into(), "form".into()],
            "Primary action",
            component_from(&a.doc, comp).unwrap(),
        )
        .unwrap();
    let snip = ws
        .save_item(
            "Hero block",
            vec!["marketing".into()],
            "",
            snippet_from(&a.doc, pa).unwrap(),
        )
        .unwrap();
    assert_eq!(ws.search("cta")[0].0.id, item.id);
    assert_eq!(ws.search("hero")[0].0.id, snip.id);

    let b_path = dir.join("b.omarki");
    let mut b_store = FileStore::create(&b_path, &Doc::new("b")).unwrap();
    let (_, mut b) = FileStore::open(&b_path).unwrap();
    let pb = page(&mut b, "Landing");
    let (ops, inst) = insert_ops(&b.doc, &ws.item(&item.id).unwrap(), pb, None).unwrap();
    b.transact(Author::agent("designer", None), "insert button", ops)
        .unwrap();
    let r = Resolver::new(&b.doc).resolve(inst.unwrap()).unwrap();
    assert_eq!(r.children[0].kind.text().as_deref(), Some("Go"));
    let (ops, _) = insert_ops(&b.doc, &ws.item(&item.id).unwrap(), pb, None).unwrap();
    assert_eq!(ops.len(), 1, "second insert reuses the component");
    b.transact(Author::human("r"), "again", ops).unwrap();
    let (ops, _) = insert_ops(&b.doc, &ws.item(&snip.id).unwrap(), pb, None).unwrap();
    b.transact(Author::human("r"), "snippet", ops).unwrap();
    b_store.sync(&b).unwrap();

    let graph = ws.component_graph().unwrap();
    assert_eq!(graph[&comp].len(), 2);
    assert!(graph[&comp].iter().all(|(p, _)| p == &b_path));
}

/// A snippet saved from one file keeps its token references resolving in a file without them.
#[test]
fn snippets_bring_their_tokens() {
    let mut src = Doc::new("src");
    let page = Node::new(NodeKind::Page, "P");
    let pid = page.id;
    src.apply(&build::insert(&src, None, None, vec![page]))
        .unwrap();
    let mut col = Collection::new(&["light"]);
    col.tokens.insert(
        "ink".into(),
        TokenDef {
            ty: TokenType::Color,
            values: [("light".to_string(), "#112233".to_string())].into(),
            description: String::new(),
        },
    );
    src.apply(&Op::SetCollection {
        name: "color".into(),
        collection: Some(col),
    })
    .unwrap();
    let mut box_ = Node::new(NodeKind::Frame, "Box");
    box_.style
        .apply_css("background", "{color.ink}", &Braces)
        .unwrap();
    let bid = box_.id;
    src.apply(&build::insert(&src, Some(pid), None, vec![box_]))
        .unwrap();

    let item = LibraryItem {
        id: "x".into(),
        name: "Box".into(),
        tags: vec![],
        description: String::new(),
        payload: snippet_from(&src, bid).unwrap(),
        saved_ms: 0,
        size: None,
    };
    let mut dst = Doc::new("dst");
    let page = Node::new(NodeKind::Page, "P");
    let dp = page.id;
    dst.apply(&build::insert(&dst, None, None, vec![page]))
        .unwrap();
    let (ops, _) = insert_ops(&dst, &item, dp, None).unwrap();
    for op in &ops {
        dst.apply(op).unwrap();
    }
    assert!(dst.tokens.collections.contains_key("color"));

    // A file that already has the collection keeps its own values.
    let mut own = Collection::new(&["light"]);
    own.tokens.insert(
        "ink".into(),
        TokenDef {
            ty: TokenType::Color,
            values: [("light".to_string(), "#ffffff".to_string())].into(),
            description: String::new(),
        },
    );
    let mut keep = Doc::new("keep");
    let page = Node::new(NodeKind::Page, "P");
    let kp = page.id;
    keep.apply(&build::insert(&keep, None, None, vec![page]))
        .unwrap();
    keep.apply(&Op::SetCollection {
        name: "color".into(),
        collection: Some(own.clone()),
    })
    .unwrap();
    let (ops, _) = insert_ops(&keep, &item, kp, None).unwrap();
    assert_eq!(ops.len(), 1, "only the insert");
}
