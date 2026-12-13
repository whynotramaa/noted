use std::collections::BTreeSet;

use omarki_core::{Author, Doc, Editor, NodeId, Op, TxnId};
use omarki_memory::{MemoryStore, Scope};
use omarki_rules::{RuleGuard, RuleSet};
use omarki_store::{FileStore, Workspace};

#[derive(Clone, Debug, PartialEq)]
pub enum Access {
    ReadOnly,
    /// May write only inside these subtrees.
    Subtrees(Vec<NodeId>),
    File,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grants {
    pub library: bool,
    pub memory: bool,
    pub export: bool,
}

pub struct Session {
    pub editor: Editor,
    pub store: Option<FileStore>,
    pub workspace: Option<Workspace>,
    pub rules: RuleSet,
    pub memory: MemoryStore,
    pub author: Author,
    pub access: Access,
    pub grants: Grants,
    pub client: Option<String>,
    pub project: Option<String>,
    pub file_name: Option<String>,
    pub open_txn: Option<TxnId>,
    /// Short `@n` handles for ids on the wire. On by default; turn off for clients that need raw ids.
    pub short_ids: bool,
    /// Also send `structuredContent`. Off by default because hosts that read both pay for the payload twice.
    pub structured_output: bool,
    pub handles: crate::wire::Handles,
}

impl Session {
    pub fn new(doc: Doc, author: Author) -> Session {
        Session {
            editor: Editor::new(doc),
            store: None,
            workspace: None,
            rules: RuleSet::default(),
            memory: MemoryStore::default(),
            author,
            access: Access::File,
            grants: Grants::default(),
            short_ids: true,
            structured_output: false,
            handles: Default::default(),
            client: None,
            project: None,
            file_name: None,
            open_txn: None,
        }
    }

    pub fn set_rules(&mut self, rules: RuleSet) {
        self.editor.clear_guards();
        self.editor.add_guard(Box::new(RuleGuard(rules.clone())));
        self.rules = rules;
    }

    pub fn chain(&self) -> Vec<Scope> {
        Workspace::scope_chain(
            self.client.as_deref(),
            self.project.as_deref(),
            self.file_name.as_deref(),
        )
    }

    pub fn default_scope(&self) -> Scope {
        match (&self.client, &self.project) {
            (_, Some(p)) => Scope::Project(p.clone()),
            (Some(c), None) => Scope::Client(c.clone()),
            _ => Scope::Org,
        }
    }

    fn inside(&self, id: NodeId, roots: &[NodeId]) -> bool {
        roots.contains(&id)
            || self
                .editor
                .doc
                .ancestors(id)
                .iter()
                .any(|a| roots.contains(a))
    }

    pub fn check_write(&self, op: &Op) -> Result<(), String> {
        match &self.access {
            Access::ReadOnly => Err("this session is read-only".into()),
            Access::File => Ok(()),
            Access::Subtrees(roots) => {
                let mut ids: BTreeSet<NodeId> = BTreeSet::new();
                match op {
                    Op::Insert { nodes } => {
                        if let Some(p) = nodes.first().and_then(|n| n.parent) {
                            ids.insert(p);
                        } else {
                            return Err("cannot create pages in a scoped session".into());
                        }
                    }
                    Op::Move { id, parent, .. } => {
                        ids.insert(*id);
                        ids.extend(*parent);
                    }
                    Op::SetToken { .. }
                    | Op::SetCollection { .. }
                    | Op::SetComponent { .. }
                    | Op::SetBreakpoint { .. } => {
                        return Err("tokens, components and breakpoints need file access".into());
                    }
                    other => ids.extend(other.touched()),
                }
                match ids.into_iter().find(|id| !self.inside(*id, roots)) {
                    Some(id) => Err(format!("node {id} is outside this session's scope")),
                    None => Ok(()),
                }
            }
        }
    }

    /// Applies ops inside the open transaction, or as their own one-step transaction.
    pub fn write(&mut self, label: &str, ops: Vec<Op>) -> Result<serde_json::Value, String> {
        for op in &ops {
            self.check_write(op)?;
        }
        let changed: Vec<serde_json::Value> = ops
            .iter()
            .map(|o| serde_json::json!({"op": o.label(), "ids": o.touched()}))
            .collect();
        match self.open_txn {
            Some(txn) => {
                for op in ops {
                    self.editor.apply(txn, op).map_err(|e| e.to_string())?;
                }
                Ok(serde_json::json!({"applied": changed, "txn": txn, "pending_commit": true}))
            }
            None => {
                let report = self
                    .editor
                    .transact(self.author.clone(), label, ops)
                    .map_err(|e| e.to_string())?;
                self.persist()?;
                Ok(
                    serde_json::json!({"applied": changed, "txn": report.txn, "warnings": report.warnings}),
                )
            }
        }
    }

    pub fn persist(&mut self) -> Result<(), String> {
        if let Some(s) = &mut self.store {
            s.sync(&self.editor).map_err(|e| e.to_string())?;
        }
        self.memory.save().map_err(|e| e.to_string())
    }
}
