use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use futures_util::{SinkExt, StreamExt};
use omarki_core::Doc;
use omarki_store::FileStore;
use omarki_sync::{ClientMsg, ServerDoc, ServerMsg};
use tokio::sync::broadcast;

struct Room {
    doc: ServerDoc,
    store: FileStore,
    since_snapshot: u64,
}

struct Shared {
    root: PathBuf,
    rooms: Mutex<HashMap<String, (Arc<Mutex<Room>>, broadcast::Sender<ServerMsg>)>>,
}

const SNAPSHOT_EVERY: u64 = 200;

#[derive(Clone)]
pub struct Server(Arc<Shared>);

impl Server {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Server(Arc::new(Shared {
            root: root.into(),
            rooms: Mutex::new(HashMap::new()),
        }))
    }

    pub fn router(&self) -> Router {
        Router::new()
            .route("/health", get(|| async { "ok" }))
            .route("/files/{name}", get(snapshot))
            .route("/files/{name}/ws", get(upgrade))
            .with_state(self.clone())
    }

    fn room(&self, name: &str) -> anyhow::Result<(Arc<Mutex<Room>>, broadcast::Sender<ServerMsg>)> {
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            anyhow::bail!("bad file name");
        }
        let mut rooms = self.0.rooms.lock().unwrap();
        if let Some((r, tx)) = rooms.get(name) {
            return Ok((r.clone(), tx.clone()));
        }
        let path = self.0.root.join(format!("{name}.omarki"));
        let (store, editor) = if path.exists() {
            FileStore::open(&path)?
        } else {
            let doc = Doc::new(name);
            let store = FileStore::create(&path, &doc)?;
            (store, omarki_core::Editor::new(doc))
        };
        let seq = store
            .meta("sync_seq")?
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let room = Arc::new(Mutex::new(Room {
            doc: ServerDoc::from_editor(editor, seq),
            store,
            since_snapshot: 0,
        }));
        let (tx, _) = broadcast::channel(1024);
        rooms.insert(name.to_string(), (room.clone(), tx.clone()));
        Ok((room, tx))
    }
}

async fn snapshot(State(s): State<Server>, Path(name): Path<String>) -> Response {
    match s.room(&name) {
        Ok((room, _)) => {
            let r = room.lock().unwrap();
            axum::Json(serde_json::json!({ "seq": r.doc.seq, "doc": r.doc.doc() })).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

async fn upgrade(
    ws: WebSocketUpgrade,
    State(s): State<Server>,
    Path(name): Path<String>,
) -> Response {
    match s.room(&name) {
        Ok((room, tx)) => ws.on_upgrade(move |socket| session(socket, room, tx)),
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

fn encode(m: &ServerMsg) -> Message {
    Message::Text(
        serde_json::to_string(m)
            .expect("server messages serialize")
            .into(),
    )
}

async fn session(socket: WebSocket, room: Arc<Mutex<Room>>, tx: broadcast::Sender<ServerMsg>) {
    let (mut sink, mut stream) = socket.split();
    let hello = loop {
        match stream.next().await {
            Some(Ok(Message::Text(t))) => match serde_json::from_str::<ClientMsg>(&t) {
                Ok(ClientMsg::Hello { client, author }) => break (client, author),
                _ => {
                    let _ = sink
                        .send(encode(&ServerMsg::Error {
                            message: "say hello first".into(),
                        }))
                        .await;
                    return;
                }
            },
            Some(Ok(_)) => continue,
            _ => return,
        }
    };
    let (client, author) = hello;
    // Subscribe before taking the snapshot so no commit lands in the gap between the two.
    let mut rx = tx.subscribe();
    let welcome = {
        let r = room.lock().unwrap();
        ServerMsg::Welcome {
            seq: r.doc.seq,
            doc: Box::new(r.doc.doc().clone()),
        }
    };
    if sink.send(encode(&welcome)).await.is_err() {
        return;
    }

    let me = client.clone();
    let mut outbound = tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(ServerMsg::Presence { client, .. }) if client == me => continue,
                Ok(m) => {
                    if sink.send(encode(&m)).await.is_err() {
                        break;
                    }
                }
                // A client that falls this far behind refetches; the next welcome is authoritative.
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    let _ = sink
                        .send(encode(&ServerMsg::Error {
                            message: "lagged, reconnect".into(),
                        }))
                        .await;
                    break;
                }
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    loop {
        tokio::select! {
            _ = &mut outbound => break,
            msg = stream.next() => {
                let Some(Ok(msg)) = msg else { break };
                let Message::Text(t) = msg else { continue };
                match serde_json::from_str::<ClientMsg>(&t) {
                    Ok(ClientMsg::Submit { batch, ops }) => {
                        let commit = {
                            let mut r = room.lock().unwrap();
                            let c = r.doc.commit(&client, &author, batch, ops);
                            persist(&mut r);
                            c
                        };
                        let _ = tx.send(ServerMsg::Commit(commit));
                    }
                    Ok(ClientMsg::Presence { cursor, selection, editing }) => {
                        let _ = tx.send(ServerMsg::Presence { client: client.clone(), author: author.clone(), cursor, selection, editing });
                    }
                    Ok(ClientMsg::Hello { .. }) | Err(_) => {}
                }
            }
        }
    }
    outbound.abort();
    let _ = tx.send(ServerMsg::Left { client });
}

fn persist(r: &mut Room) {
    let Room {
        doc,
        store,
        since_snapshot,
    } = r;
    if let Err(e) = store.sync(&doc.editor) {
        eprintln!("omarki-server: write failed: {e}");
        return;
    }
    let _ = store.set_meta("sync_seq", &doc.seq.to_string());
    *since_snapshot += 1;
    if *since_snapshot >= SNAPSHOT_EVERY {
        let seq = doc.editor.last_seq();
        if store.snapshot(&doc.editor.doc, seq).is_ok() {
            *since_snapshot = 0;
        }
    }
}
