use futures_util::{SinkExt, StreamExt};
use omarki_core::*;
use omarki_sync::{ClientDoc, ClientMsg, ServerMsg};
use tokio_tungstenite::tungstenite::Message;

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn start(dir: &std::path::Path) -> (String, tokio::task::JoinHandle<()>) {
    let app = omarki_server::Server::new(dir).router();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let h = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("ws://{addr}/files/board/ws"), h)
}

async fn send(ws: &mut Ws, m: &ClientMsg) {
    ws.send(Message::Text(serde_json::to_string(m).unwrap().into()))
        .await
        .unwrap();
}

async fn recv(ws: &mut Ws) -> ServerMsg {
    loop {
        let m = tokio::time::timeout(std::time::Duration::from_secs(5), ws.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        if let Message::Text(t) = m {
            return serde_json::from_str(&t).unwrap();
        }
    }
}

async fn join(url: &str, id: &str) -> (Ws, ClientDoc) {
    let (mut ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    send(
        &mut ws,
        &ClientMsg::Hello {
            client: id.into(),
            author: Author::human(id),
        },
    )
    .await;
    let ServerMsg::Welcome { seq, doc } = recv(&mut ws).await else {
        panic!("expected welcome")
    };
    (ws, ClientDoc::new(id, *doc, seq))
}

#[tokio::test]
async fn two_clients_share_edits_and_state_survives_restart() {
    let dir = std::env::temp_dir().join(format!("omarki-server-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (url, server) = start(&dir).await;

    let (mut wa, mut a) = join(&url, "a").await;
    let (mut wb, mut b) = join(&url, "b").await;

    let page = Node::new(NodeKind::Page, "Home");
    let pid = page.id;
    let op = build::insert(&a.doc, None, None, vec![page]);
    let (batch, ops) = a.local(vec![op]).unwrap();
    send(&mut wa, &ClientMsg::Submit { batch, ops }).await;

    let ServerMsg::Commit(c) = recv(&mut wa).await else {
        panic!("a expected commit")
    };
    a.receive(&c);
    let ServerMsg::Commit(c) = recv(&mut wb).await else {
        panic!("b expected commit")
    };
    b.receive(&c);
    assert_eq!(a.pending(), 0);
    assert_eq!(a.doc, b.doc);
    assert!(b.doc.node(pid).is_some());

    send(
        &mut wb,
        &ClientMsg::Presence {
            cursor: Some((10.0, 20.0)),
            selection: vec![pid],
            editing: vec![],
        },
    )
    .await;
    let ServerMsg::Presence {
        client, selection, ..
    } = recv(&mut wa).await
    else {
        panic!("a expected presence")
    };
    assert_eq!(client, "b");
    assert_eq!(selection, vec![pid]);

    drop(wa);
    drop(wb);
    server.abort();
    let _ = server.await;

    let (url, _server) = start(&dir).await;
    let (_wc, c) = join(&url, "c").await;
    assert_eq!(c.seq, 1);
    assert_eq!(c.doc, a.doc);
    let _ = std::fs::remove_dir_all(&dir);
}
