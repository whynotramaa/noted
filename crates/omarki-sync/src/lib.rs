//! Server-authoritative sync. The server orders batches and applies each op, skipping ops that no longer apply
//! (moving into a deleted parent, say). Clients apply locally at once, and on every remote commit they rewind
//! their pending ops with exact inverses, apply the commit, and replay. Style ops only carry the properties
//! they change, so concurrent edits merge per property and the later commit wins.

use std::collections::VecDeque;

use omarki_core::{Author, Doc, Editor, NodeId, Op};
use serde::{Deserialize, Serialize};

pub type Seq = u64;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ClientMsg {
    Hello {
        client: String,
        author: Author,
    },
    Submit {
        batch: u64,
        ops: Vec<Op>,
    },
    Presence {
        cursor: Option<(f32, f32)>,
        selection: Vec<NodeId>,
        editing: Vec<NodeId>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Commit {
    pub seq: Seq,
    pub client: String,
    pub author: Author,
    pub batch: u64,
    pub ops: Vec<Op>,
    pub skipped: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ServerMsg {
    Welcome {
        seq: Seq,
        doc: Box<Doc>,
    },
    Commit(Commit),
    Presence {
        client: String,
        author: Author,
        cursor: Option<(f32, f32)>,
        selection: Vec<NodeId>,
        editing: Vec<NodeId>,
    },
    Left {
        client: String,
    },
    Error {
        message: String,
    },
}

/// The authoritative copy. Commits go through an Editor so every op is logged with its author,
/// which keeps per-author history and `revert_author_since` working for shared files.
pub struct ServerDoc {
    pub editor: Editor,
    pub seq: Seq,
}

impl ServerDoc {
    pub fn new(doc: Doc) -> Self {
        ServerDoc {
            editor: Editor::new(doc),
            seq: 0,
        }
    }

    pub fn from_editor(editor: Editor, seq: Seq) -> Self {
        ServerDoc { editor, seq }
    }

    pub fn doc(&self) -> &Doc {
        &self.editor.doc
    }

    pub fn commit(&mut self, client: &str, author: &Author, batch: u64, ops: Vec<Op>) -> Commit {
        let mut applied = Vec::with_capacity(ops.len());
        let mut skipped = 0;
        let txn = self
            .editor
            .begin(author.clone(), format!("{client}#{batch}"));
        for op in ops {
            match self.editor.apply(txn, op.clone()) {
                Ok(()) => applied.push(op),
                Err(_) => skipped += 1,
            }
        }
        if self.editor.commit(txn).is_err() {
            applied.clear();
        }
        self.seq += 1;
        Commit {
            seq: self.seq,
            client: client.to_string(),
            author: author.clone(),
            batch,
            ops: applied,
            skipped,
        }
    }
}

struct Pending {
    batch: u64,
    ops: Vec<Op>,
    inverses: Vec<Op>,
}

pub struct ClientDoc {
    pub id: String,
    pub doc: Doc,
    pub seq: Seq,
    next_batch: u64,
    pending: VecDeque<Pending>,
}

impl ClientDoc {
    pub fn new(id: impl Into<String>, doc: Doc, seq: Seq) -> Self {
        ClientDoc {
            id: id.into(),
            doc,
            seq,
            next_batch: 1,
            pending: VecDeque::new(),
        }
    }

    /// Applies locally right away and returns the batch to send. Ops that fail locally are dropped here.
    pub fn local(&mut self, ops: Vec<Op>) -> Option<(u64, Vec<Op>)> {
        let mut kept = Vec::new();
        let mut inverses = Vec::new();
        for op in ops {
            if let Ok(inv) = op.apply(&mut self.doc) {
                kept.push(op);
                inverses.push(inv);
            }
        }
        if kept.is_empty() {
            return None;
        }
        let batch = self.next_batch;
        self.next_batch += 1;
        self.pending.push_back(Pending {
            batch,
            ops: kept.clone(),
            inverses,
        });
        Some((batch, kept))
    }

    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    fn rewind(&mut self) {
        for p in self.pending.iter_mut().rev() {
            for inv in p.inverses.drain(..).rev() {
                inv.apply(&mut self.doc)
                    .expect("inverse of an op applied to this exact state");
            }
        }
    }

    fn replay(&mut self) {
        for p in self.pending.iter_mut() {
            let mut kept = Vec::new();
            for op in &p.ops {
                if let Ok(inv) = op.apply(&mut self.doc) {
                    p.inverses.push(inv);
                    kept.push(op.clone());
                }
            }
            p.ops = kept;
        }
    }

    pub fn receive(&mut self, c: &Commit) {
        if c.seq <= self.seq {
            return;
        }
        self.rewind();
        if c.client == self.id {
            if let Some(pos) = self.pending.iter().position(|p| p.batch == c.batch) {
                self.pending.remove(pos);
            }
        }
        for op in &c.ops {
            let _ = op.apply(&mut self.doc);
        }
        self.seq = c.seq;
        self.replay();
    }
}
