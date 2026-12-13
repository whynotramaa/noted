use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::doc::Doc;
use crate::id::NodeId;
use crate::node::Author;
use crate::op::{Op, OpError};

pub type TxnId = u64;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub seq: u64,
    pub txn: TxnId,
    pub author: Author,
    pub label: String,
    pub at_ms: u64,
    pub op: Op,
    pub inverse: Op,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Violation {
    pub rule: String,
    pub node: Option<NodeId>,
    pub message: String,
    pub hard: bool,
}

/// Runs at commit. Hard violations roll the transaction back.
pub trait CommitGuard: Send + Sync {
    fn check(&self, doc: &Doc, touched: &BTreeSet<NodeId>, author: &Author) -> Vec<Violation>;
}

#[derive(Debug, thiserror::Error)]
pub enum EditError {
    #[error(transparent)]
    Op(#[from] OpError),
    #[error("transaction {0} is not open")]
    NoTxn(TxnId),
    #[error("commit blocked by rules: {}", .0.iter().map(|v| format!("[{}] {}", v.rule, v.message)).collect::<Vec<_>>().join("; "))]
    Blocked(Vec<Violation>),
    #[error("nothing to {0}")]
    Nothing(&'static str),
    #[error("could not {what}: {source}")]
    Conflict { what: &'static str, source: OpError },
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CommitReport {
    pub txn: TxnId,
    pub ops: usize,
    pub touched: Vec<NodeId>,
    pub warnings: Vec<Violation>,
}

struct OpenTxn {
    author: Author,
    label: String,
    applied: Vec<(Op, Op)>,
}

pub struct Editor {
    pub doc: Doc,
    log: Vec<Entry>,
    next_seq: u64,
    next_txn: TxnId,
    open: BTreeMap<TxnId, OpenTxn>,
    undo: HashMap<String, Vec<TxnId>>,
    redo: HashMap<String, Vec<(String, Vec<Op>)>>,
    guards: Vec<Box<dyn CommitGuard>>,
    clock: fn() -> u64,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl Editor {
    pub fn new(doc: Doc) -> Self {
        Editor {
            doc,
            log: Vec::new(),
            next_seq: 1,
            next_txn: 1,
            open: BTreeMap::new(),
            undo: HashMap::new(),
            redo: HashMap::new(),
            guards: Vec::new(),
            clock: now_ms,
        }
    }

    pub fn with_log(doc: Doc, log: Vec<Entry>) -> Self {
        let mut e = Editor::new(doc);
        e.next_seq = log.last().map(|l| l.seq + 1).unwrap_or(1);
        e.next_txn = log.iter().map(|l| l.txn).max().unwrap_or(0) + 1;
        e.log = log;
        e
    }

    pub fn set_clock(&mut self, clock: fn() -> u64) {
        self.clock = clock;
    }

    pub fn add_guard(&mut self, g: Box<dyn CommitGuard>) {
        self.guards.push(g);
    }

    pub fn clear_guards(&mut self) {
        self.guards.clear();
    }

    pub fn log(&self) -> &[Entry] {
        &self.log
    }

    pub fn last_seq(&self) -> u64 {
        self.next_seq - 1
    }

    pub fn begin(&mut self, author: Author, label: impl Into<String>) -> TxnId {
        let id = self.next_txn;
        self.next_txn += 1;
        self.open.insert(
            id,
            OpenTxn {
                author,
                label: label.into(),
                applied: Vec::new(),
            },
        );
        id
    }

    pub fn is_open(&self, txn: TxnId) -> bool {
        self.open.contains_key(&txn)
    }

    /// Applies immediately, so streaming writes are visible before commit.
    pub fn apply(&mut self, txn: TxnId, op: Op) -> Result<(), EditError> {
        let t = self.open.get_mut(&txn).ok_or(EditError::NoTxn(txn))?;
        let inverse = op.apply(&mut self.doc)?;
        t.applied.push((op, inverse));
        Ok(())
    }

    pub fn rollback(&mut self, txn: TxnId) -> Result<usize, EditError> {
        let t = self.open.remove(&txn).ok_or(EditError::NoTxn(txn))?;
        let n = t.applied.len();
        for (_, inv) in t.applied.into_iter().rev() {
            inv.apply(&mut self.doc)
                .map_err(|source| EditError::Conflict {
                    what: "roll back",
                    source,
                })?;
        }
        Ok(n)
    }

    pub fn touched_by(&self, txn: TxnId) -> BTreeSet<NodeId> {
        self.open
            .get(&txn)
            .map(|t| {
                t.applied
                    .iter()
                    .flat_map(|(op, _)| op.touched())
                    .filter(|id| self.doc.node(*id).is_some())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn check(&self, touched: &BTreeSet<NodeId>, author: &Author) -> Vec<Violation> {
        self.guards
            .iter()
            .flat_map(|g| g.check(&self.doc, touched, author))
            .collect()
    }

    pub fn commit(&mut self, txn: TxnId) -> Result<CommitReport, EditError> {
        let touched = self.touched_by(txn);
        let t = self.open.get(&txn).ok_or(EditError::NoTxn(txn))?;
        let author = t.author.clone();
        let violations = self.check(&touched, &author);
        let (hard, warnings): (Vec<_>, Vec<_>) = violations.into_iter().partition(|v| v.hard);
        if !hard.is_empty() {
            self.rollback(txn)?;
            return Err(EditError::Blocked(hard));
        }
        let t = self.open.remove(&txn).expect("checked above");
        let n = t.applied.len();
        if n > 0 {
            self.record(txn, &t.author, &t.label, t.applied);
            let key = t.author.key();
            self.undo.entry(key.clone()).or_default().push(txn);
            self.redo.remove(&key);
        }
        Ok(CommitReport {
            txn,
            ops: n,
            touched: touched.into_iter().collect(),
            warnings,
        })
    }

    fn record(&mut self, txn: TxnId, author: &Author, label: &str, applied: Vec<(Op, Op)>) {
        let at_ms = (self.clock)();
        for (op, inverse) in applied {
            self.log.push(Entry {
                seq: self.next_seq,
                txn,
                author: author.clone(),
                label: label.to_string(),
                at_ms,
                op,
                inverse,
            });
            self.next_seq += 1;
        }
    }

    /// One-shot transaction: begin, apply all, commit.
    pub fn transact(
        &mut self,
        author: Author,
        label: &str,
        ops: Vec<Op>,
    ) -> Result<CommitReport, EditError> {
        let txn = self.begin(author, label);
        for op in ops {
            if let Err(e) = self.apply(txn, op) {
                self.rollback(txn)?;
                return Err(e);
            }
        }
        self.commit(txn)
    }

    fn apply_all(&mut self, ops: &[Op], what: &'static str) -> Result<Vec<(Op, Op)>, EditError> {
        let mut done: Vec<(Op, Op)> = Vec::new();
        for op in ops {
            match op.apply(&mut self.doc) {
                Ok(inv) => done.push((op.clone(), inv)),
                Err(source) => {
                    for (_, inv) in done.into_iter().rev() {
                        inv.apply(&mut self.doc).expect("undoing a just-applied op");
                    }
                    return Err(EditError::Conflict { what, source });
                }
            }
        }
        Ok(done)
    }

    fn entries_of(&self, txn: TxnId) -> Vec<&Entry> {
        self.log.iter().filter(|e| e.txn == txn).collect()
    }

    pub fn undo(&mut self, author: &Author) -> Result<TxnId, EditError> {
        let key = author.key();
        let txn = *self
            .undo
            .get(&key)
            .and_then(|s| s.last())
            .ok_or(EditError::Nothing("undo"))?;
        let entries = self.entries_of(txn);
        let label = entries.first().map(|e| e.label.clone()).unwrap_or_default();
        let forward: Vec<Op> = entries.iter().map(|e| e.op.clone()).collect();
        let inverses: Vec<Op> = entries.iter().rev().map(|e| e.inverse.clone()).collect();
        let done = self.apply_all(&inverses, "undo")?;
        self.undo.get_mut(&key).expect("present").pop();
        let new_txn = self.next_txn;
        self.next_txn += 1;
        self.record(new_txn, author, &format!("undo: {label}"), done);
        self.redo.entry(key).or_default().push((label, forward));
        Ok(new_txn)
    }

    pub fn redo(&mut self, author: &Author) -> Result<TxnId, EditError> {
        let key = author.key();
        let (label, ops) = self
            .redo
            .get_mut(&key)
            .and_then(|s| s.pop())
            .ok_or(EditError::Nothing("redo"))?;
        let done = match self.apply_all(&ops, "redo") {
            Ok(d) => d,
            Err(e) => {
                self.redo.entry(key).or_default().push((label, ops));
                return Err(e);
            }
        };
        let new_txn = self.next_txn;
        self.next_txn += 1;
        self.record(new_txn, author, &label, done);
        self.undo.entry(key).or_default().push(new_txn);
        Ok(new_txn)
    }

    /// Reverts every committed op by `author` since `since_ms`, newest first, as one human-attributed transaction.
    /// Ops that no longer apply (the node was since deleted, say) are skipped and counted.
    pub fn revert_author_since(
        &mut self,
        author: &Author,
        since_ms: u64,
        by: Author,
    ) -> Result<(usize, usize), EditError> {
        let targets: Vec<Op> = self
            .log
            .iter()
            .rev()
            .filter(|e| {
                e.author.key() == author.key()
                    && e.at_ms >= since_ms
                    && !e.label.starts_with("undo: ")
            })
            .map(|e| e.inverse.clone())
            .collect();
        if targets.is_empty() {
            return Err(EditError::Nothing("revert"));
        }
        let txn = self.begin(by, format!("revert {} since {since_ms}", author.key()));
        let mut skipped = 0;
        let mut reverted = 0;
        for op in targets {
            match self.apply(txn, op) {
                Ok(()) => reverted += 1,
                Err(_) => skipped += 1,
            }
        }
        let t = self.open.remove(&txn).expect("just opened");
        if !t.applied.is_empty() {
            self.record(txn, &t.author, &t.label, t.applied);
            self.undo.entry(t.author.key()).or_default().push(txn);
        }
        if let Some(stack) = self.undo.get_mut(&author.key()) {
            stack.clear();
        }
        Ok((reverted, skipped))
    }

    pub fn history(&self, author: Option<&Author>) -> Vec<&Entry> {
        self.log
            .iter()
            .filter(|e| author.is_none_or(|a| e.author.key() == a.key()))
            .collect()
    }

    pub fn last_author_of(&self, node: NodeId) -> Option<&Author> {
        self.log
            .iter()
            .rev()
            .find(|e| e.op.touched().contains(&node))
            .map(|e| &e.author)
    }
}
