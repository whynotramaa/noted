use std::hint::black_box;

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use omarki_agent::{Session, handle_message};
use omarki_bench::{landing, page_html};
use omarki_core::css::{Dim, Value};
use omarki_core::*;
use omarki_layout::{ApproxText, layout};
use serde_json::json;

const COPIES: usize = 10;

fn width_patch(px: f32) -> StylePatch {
    StylePatch::set(Style {
        width: Some(Value::Literal(Dim::Px(px))),
        ..Default::default()
    })
}

fn engine(c: &mut Criterion) {
    let (doc, page) = landing(COPIES);
    let target = doc
        .nodes()
        .filter(|n| n.parent.is_some())
        .nth(doc.len() / 2)
        .unwrap()
        .id;
    eprintln!("bench doc: {} nodes", doc.len());

    c.bench_function("op/set_style apply+undo", |b| {
        let mut d = doc.clone();
        let op = Op::SetStyle {
            id: target,
            mode: None,
            patch: width_patch(320.0),
        };
        b.iter(|| {
            let inv = op.apply(&mut d).unwrap();
            inv.apply(&mut d).unwrap();
        })
    });

    c.bench_function("op/move apply+undo", |b| {
        let mut d = doc.clone();
        let op = build::move_to(&d, target, Some(page), Some(0));
        b.iter(|| {
            let inv = op.apply(&mut d).unwrap();
            inv.apply(&mut d).unwrap();
        })
    });

    c.bench_function("editor/transact 10 style ops", |b| {
        b.iter_batched(
            || Editor::new(doc.clone()),
            |mut e| {
                let ops = (0..10)
                    .map(|i| Op::SetStyle {
                        id: target,
                        mode: None,
                        patch: width_patch(i as f32),
                    })
                    .collect();
                e.transact(Author::human("u"), "drag", ops).unwrap();
                e
            },
            BatchSize::LargeInput,
        )
    });

    c.bench_function("resolve/page", |b| {
        b.iter(|| Resolver::new(&doc).resolve(black_box(page)).unwrap())
    });

    c.bench_function("layout/page 1280", |b| {
        b.iter(|| layout(&doc, page, 1280.0, None, &[], &ApproxText::default()).unwrap())
    });

    c.bench_function("export/html page", |b| {
        b.iter(|| omarki_html::to_html(&doc, page, &Default::default()).unwrap())
    });

    let html = page_html();
    c.bench_function("import/html landing", |b| {
        b.iter(|| omarki_html::from_html(black_box(&html), &doc))
    });

    c.bench_function("sync/receive with 5 pending", |b| {
        b.iter_batched(
            || {
                let mut server = omarki_sync::ServerDoc::new(doc.clone());
                let mut client = omarki_sync::ClientDoc::new("a", doc.clone(), 0);
                for i in 0..5 {
                    client.local(vec![Op::SetStyle {
                        id: target,
                        mode: None,
                        patch: width_patch(i as f32),
                    }]);
                }
                let commit = server.commit(
                    "b",
                    &Author::human("b"),
                    1,
                    vec![Op::SetName {
                        id: target,
                        name: "x".into(),
                    }],
                );
                (client, commit)
            },
            |(mut client, commit)| {
                client.receive(&commit);
                client
            },
            BatchSize::LargeInput,
        )
    });

    c.bench_function("mcp/get_tree depth 20", |b| {
        let mut sess = Session::new(doc.clone(), Author::agent("a", None));
        let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "get_tree", "arguments": {"depth": 20}}});
        b.iter(|| handle_message(&mut sess, &msg).unwrap())
    });
}

criterion_group! {
    name = benches;
    config = Criterion::default().sample_size(30).measurement_time(std::time::Duration::from_secs(2)).warm_up_time(std::time::Duration::from_millis(500));
    targets = engine
}
criterion_main!(benches);
