use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::component::ComponentSet;
use crate::frac;
use crate::id::{ComponentId, DocId, NodeId};
use crate::node::{Node, NodeKind};
use crate::op::{Op, OpError};
use crate::tokens::Tokens;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DocMeta {
    pub id: DocId,
    pub name: String,
    #[serde(default)]
    pub scope: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct DocData {
    meta: DocMeta,
    nodes: Vec<Node>,
    #[serde(default)]
    tokens: Tokens,
    #[serde(default)]
    components: Vec<ComponentSet>,
    #[serde(default)]
    breakpoints: BTreeMap<String, f32>,
}

/// The document. The child index is derived, never serialised.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(from = "DocData", into = "DocData")]
pub struct Doc {
    pub meta: DocMeta,
    pub(crate) nodes: BTreeMap<NodeId, Node>,
    pub tokens: Tokens,
    pub(crate) components: BTreeMap<ComponentId, ComponentSet>,
    /// Breakpoint mode name -> max width in px, used by `breakpoint:<name>` style modes.
    pub breakpoints: BTreeMap<String, f32>,
    children: BTreeMap<Option<NodeId>, BTreeSet<(String, NodeId)>>,
}

impl PartialEq for Doc {
    fn eq(&self, other: &Self) -> bool {
        self.meta == other.meta
            && self.nodes == other.nodes
            && self.tokens == other.tokens
            && self.components == other.components
            && self.breakpoints == other.breakpoints
    }
}

impl From<DocData> for Doc {
    fn from(d: DocData) -> Self {
        let mut doc = Doc {
            meta: d.meta,
            nodes: d.nodes.into_iter().map(|n| (n.id, n)).collect(),
            tokens: d.tokens,
            components: d.components.into_iter().map(|c| (c.id, c)).collect(),
            breakpoints: d.breakpoints,
            children: BTreeMap::new(),
        };
        doc.rebuild_index();
        doc
    }
}

impl From<Doc> for DocData {
    fn from(d: Doc) -> Self {
        DocData {
            meta: d.meta,
            nodes: d.nodes.into_values().collect(),
            tokens: d.tokens,
            components: d.components.into_values().collect(),
            breakpoints: d.breakpoints,
        }
    }
}

impl Doc {
    pub fn new(name: impl Into<String>) -> Self {
        Doc {
            meta: DocMeta {
                id: DocId::new(),
                name: name.into(),
                scope: vec![],
            },
            nodes: BTreeMap::new(),
            tokens: Tokens::default(),
            components: BTreeMap::new(),
            breakpoints: BTreeMap::new(),
            children: BTreeMap::new(),
        }
    }

    fn rebuild_index(&mut self) {
        self.children.clear();
        for n in self.nodes.values() {
            self.children
                .entry(n.parent)
                .or_default()
                .insert((n.order.clone(), n.id));
        }
    }

    pub(crate) fn index_insert(&mut self, n: &Node) {
        self.children
            .entry(n.parent)
            .or_default()
            .insert((n.order.clone(), n.id));
    }

    pub(crate) fn index_remove(&mut self, n: &Node) {
        if let Some(set) = self.children.get_mut(&n.parent) {
            set.remove(&(n.order.clone(), n.id));
            if set.is_empty() {
                self.children.remove(&n.parent);
            }
        }
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(&id)
    }

    pub fn nodes(&self) -> impl Iterator<Item = &Node> {
        self.nodes.values()
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn children(&self, parent: Option<NodeId>) -> Vec<NodeId> {
        self.children
            .get(&parent)
            .map(|s| s.iter().map(|(_, id)| *id).collect())
            .unwrap_or_default()
    }

    pub fn pages(&self) -> Vec<NodeId> {
        self.children(None)
    }

    pub fn component(&self, id: ComponentId) -> Option<&ComponentSet> {
        self.components.get(&id)
    }

    pub fn components(&self) -> impl Iterator<Item = &ComponentSet> {
        self.components.values()
    }

    pub fn ancestors(&self, id: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut cur = self.nodes.get(&id).and_then(|n| n.parent);
        while let Some(p) = cur {
            out.push(p);
            cur = self.nodes.get(&p).and_then(|n| n.parent);
            if out.len() > self.nodes.len() {
                break;
            }
        }
        out
    }

    pub fn is_ancestor(&self, maybe_ancestor: NodeId, of: NodeId) -> bool {
        self.ancestors(of).contains(&maybe_ancestor)
    }

    pub fn page_of(&self, id: NodeId) -> Option<NodeId> {
        let mut top = id;
        for a in self.ancestors(id) {
            top = a;
        }
        self.nodes
            .get(&top)
            .filter(|n| n.parent.is_none())
            .map(|n| n.id)
    }

    /// Pre-order subtree, root first.
    pub fn subtree(&self, id: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            if !self.nodes.contains_key(&n) {
                continue;
            }
            out.push(n);
            let mut kids = self.children(Some(n));
            kids.reverse();
            stack.extend(kids);
        }
        out
    }

    pub fn order_key_at(&self, parent: Option<NodeId>, index: Option<usize>) -> String {
        let siblings: Vec<String> = self
            .children
            .get(&parent)
            .map(|s| s.iter().map(|(o, _)| o.clone()).collect())
            .unwrap_or_default();
        let i = index.unwrap_or(siblings.len()).min(siblings.len());
        let lo = if i == 0 {
            None
        } else {
            Some(siblings[i - 1].as_str())
        };
        let hi = siblings.get(i).map(String::as_str);
        match (lo, hi) {
            (Some(l), Some(h)) if l >= h => frac::key_between(Some(l), None),
            _ => frac::key_between(lo, hi),
        }
    }

    pub fn find_by_name(&self, name: &str) -> Vec<NodeId> {
        self.nodes
            .values()
            .filter(|n| n.name == name)
            .map(|n| n.id)
            .collect()
    }

    pub fn apply(&mut self, op: &Op) -> Result<Op, OpError> {
        op.apply(self)
    }

    pub(crate) fn nodes_mut(&mut self) -> &mut BTreeMap<NodeId, Node> {
        &mut self.nodes
    }

    pub(crate) fn components_mut(&mut self) -> &mut BTreeMap<ComponentId, ComponentSet> {
        &mut self.components
    }

    pub fn component_usages(&self, id: ComponentId) -> Vec<NodeId> {
        self.nodes
            .values()
            .filter(|n| matches!(&n.kind, NodeKind::Instance { component, .. } | NodeKind::Repeater { component, .. } if *component == id))
            .map(|n| n.id)
            .collect()
    }

    /// Nodes that make up main components (variant roots and their subtrees).
    pub fn component_nodes(&self) -> BTreeSet<NodeId> {
        self.components
            .values()
            .flat_map(|c| c.variants.iter().flat_map(|v| self.subtree(v.root)))
            .collect()
    }
}
