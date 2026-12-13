use serde::{Deserialize, Serialize};

use crate::component::ComponentSet;
use crate::doc::Doc;
use crate::frac;
use crate::id::{ComponentId, NodeId};
use crate::node::{Node, NodeKind, Role, Waiver};
use crate::style::StylePatch;
use crate::tokens::{Collection, TokenError, TokenType};

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum OpError {
    #[error("node {0} not found")]
    NoNode(NodeId),
    #[error("node {0} already exists")]
    Exists(NodeId),
    #[error("node {0} cannot have children")]
    NotContainer(NodeId),
    #[error("moving {0} under {1} would create a cycle")]
    Cycle(NodeId, NodeId),
    #[error("only pages may sit at the top level, and pages only there")]
    PagePlacement,
    #[error("invalid order key `{0}`")]
    BadOrder(String),
    #[error("insert must be one subtree; node {0} has no parent in the doc or batch")]
    Orphan(NodeId),
    #[error("node {0} is a variant root of component {1}; remove the variant first")]
    VariantRoot(NodeId, ComponentId),
    #[error("component {0}: variant root {1} not found")]
    MissingVariantRoot(ComponentId, NodeId),
    #[error("token: {0}")]
    Token(#[from] TokenError),
    #[error("node {0} still has children; this kind cannot hold them")]
    HasChildren(NodeId),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    /// One subtree in pre-order; the first node is the root.
    Insert {
        nodes: Vec<Node>,
    },
    Delete {
        id: NodeId,
    },
    Move {
        id: NodeId,
        parent: Option<NodeId>,
        order: String,
    },
    SetStyle {
        id: NodeId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mode: Option<String>,
        patch: StylePatch,
    },
    SetName {
        id: NodeId,
        name: String,
    },
    SetKind {
        id: NodeId,
        kind: NodeKind,
    },
    SetRole {
        id: NodeId,
        role: Option<Role>,
    },
    SetProp {
        id: NodeId,
        key: String,
        value: Option<serde_json::Value>,
    },
    SetWaivers {
        id: NodeId,
        waivers: Vec<Waiver>,
    },
    SetToken {
        path: String,
        #[serde(default)]
        mode: Option<String>,
        value: Option<String>,
        #[serde(default)]
        ty: Option<TokenType>,
    },
    SetCollection {
        name: String,
        collection: Option<Collection>,
    },
    SetComponent {
        id: ComponentId,
        set: Option<ComponentSet>,
    },
    SetBreakpoint {
        name: String,
        max_width: Option<f32>,
    },
}

fn get<'a>(doc: &'a Doc, id: NodeId) -> Result<&'a Node, OpError> {
    doc.node(id).ok_or(OpError::NoNode(id))
}

fn check_parent(
    doc: &Doc,
    parent: Option<NodeId>,
    kind: &NodeKind,
    pending: &[Node],
) -> Result<(), OpError> {
    let is_page = matches!(kind, NodeKind::Page);
    match parent {
        None if is_page => Ok(()),
        None => Err(OpError::PagePlacement),
        Some(_) if is_page => Err(OpError::PagePlacement),
        Some(p) => {
            let pk = doc
                .node(p)
                .map(|n| &n.kind)
                .or_else(|| pending.iter().find(|n| n.id == p).map(|n| &n.kind));
            match pk {
                None => Err(OpError::Orphan(p)),
                Some(k) if !k.can_have_children() => Err(OpError::NotContainer(p)),
                Some(_) => Ok(()),
            }
        }
    }
}

impl Op {
    pub fn touched(&self) -> Vec<NodeId> {
        match self {
            Op::Insert { nodes } => nodes.iter().map(|n| n.id).collect(),
            Op::Delete { id }
            | Op::SetStyle { id, .. }
            | Op::SetName { id, .. }
            | Op::SetKind { id, .. }
            | Op::SetRole { id, .. }
            | Op::SetProp { id, .. }
            | Op::SetWaivers { id, .. } => vec![*id],
            Op::Move { id, parent, .. } => [Some(*id), *parent].into_iter().flatten().collect(),
            Op::SetToken { .. }
            | Op::SetCollection { .. }
            | Op::SetComponent { .. }
            | Op::SetBreakpoint { .. } => vec![],
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Op::Insert { .. } => "insert",
            Op::Delete { .. } => "delete",
            Op::Move { .. } => "move",
            Op::SetStyle { .. } => "style",
            Op::SetName { .. } => "name",
            Op::SetKind { .. } => "kind",
            Op::SetRole { .. } => "role",
            Op::SetProp { .. } => "prop",
            Op::SetWaivers { .. } => "waivers",
            Op::SetToken { .. } => "token",
            Op::SetCollection { .. } => "collection",
            Op::SetComponent { .. } => "component",
            Op::SetBreakpoint { .. } => "breakpoint",
        }
    }

    /// Applies the op and returns its exact inverse. On error the doc is unchanged.
    pub fn apply(&self, doc: &mut Doc) -> Result<Op, OpError> {
        match self {
            Op::Insert { nodes } => {
                let Some(root) = nodes.first() else {
                    return Ok(Op::Insert { nodes: vec![] });
                };
                for (i, n) in nodes.iter().enumerate() {
                    if doc.node(n.id).is_some() || nodes[..i].iter().any(|m| m.id == n.id) {
                        return Err(OpError::Exists(n.id));
                    }
                    if !frac::is_valid(&n.order) {
                        return Err(OpError::BadOrder(n.order.clone()));
                    }
                    if i > 0
                        && !n
                            .parent
                            .is_some_and(|p| nodes[..i].iter().any(|m| m.id == p))
                    {
                        return Err(OpError::Orphan(n.id));
                    }
                    check_parent(doc, n.parent, &n.kind, &nodes[..i])?;
                }
                for n in nodes {
                    doc.index_insert(n);
                    doc.nodes_mut().insert(n.id, n.clone());
                }
                Ok(Op::Delete { id: root.id })
            }
            Op::Delete { id } => {
                get(doc, *id)?;
                let ids = doc.subtree(*id);
                for c in doc.components() {
                    for v in &c.variants {
                        if ids.contains(&v.root) {
                            return Err(OpError::VariantRoot(v.root, c.id));
                        }
                    }
                }
                let mut removed = Vec::with_capacity(ids.len());
                for nid in &ids {
                    let n = doc.nodes_mut().remove(nid).expect("subtree ids exist");
                    doc.index_remove(&n);
                    removed.push(n);
                }
                Ok(Op::Insert { nodes: removed })
            }
            Op::Move { id, parent, order } => {
                let n = get(doc, *id)?.clone();
                if !frac::is_valid(order) {
                    return Err(OpError::BadOrder(order.clone()));
                }
                if let Some(p) = parent {
                    if *p == *id || doc.is_ancestor(*id, *p) {
                        return Err(OpError::Cycle(*id, *p));
                    }
                }
                check_parent(doc, *parent, &n.kind, &[])?;
                let inverse = Op::Move {
                    id: *id,
                    parent: n.parent,
                    order: n.order.clone(),
                };
                doc.index_remove(&n);
                let node = doc.nodes_mut().get_mut(id).expect("exists");
                node.parent = *parent;
                node.order = order.clone();
                let node = node.clone();
                doc.index_insert(&node);
                Ok(inverse)
            }
            Op::SetStyle { id, mode, patch } => {
                get(doc, *id)?;
                let node = doc.nodes_mut().get_mut(id).expect("exists");
                let inv = match mode {
                    None => patch.apply(&mut node.style),
                    Some(m) => {
                        let style = node.modes.entry(m.clone()).or_default();
                        let inv = patch.apply(style);
                        if style.is_empty() {
                            node.modes.remove(m);
                        }
                        inv
                    }
                };
                Ok(Op::SetStyle {
                    id: *id,
                    mode: mode.clone(),
                    patch: inv,
                })
            }
            Op::SetName { id, name } => {
                get(doc, *id)?;
                let node = doc.nodes_mut().get_mut(id).expect("exists");
                let old = std::mem::replace(&mut node.name, name.clone());
                Ok(Op::SetName { id: *id, name: old })
            }
            Op::SetKind { id, kind } => {
                let n = get(doc, *id)?;
                if matches!(kind, NodeKind::Page) != matches!(n.kind, NodeKind::Page) {
                    return Err(OpError::PagePlacement);
                }
                if !kind.can_have_children() && !doc.children(Some(*id)).is_empty() {
                    return Err(OpError::HasChildren(*id));
                }
                let node = doc.nodes_mut().get_mut(id).expect("exists");
                let old = std::mem::replace(&mut node.kind, kind.clone());
                Ok(Op::SetKind { id: *id, kind: old })
            }
            Op::SetRole { id, role } => {
                get(doc, *id)?;
                let node = doc.nodes_mut().get_mut(id).expect("exists");
                let old = std::mem::replace(&mut node.role, *role);
                Ok(Op::SetRole { id: *id, role: old })
            }
            Op::SetProp { id, key, value } => {
                get(doc, *id)?;
                let node = doc.nodes_mut().get_mut(id).expect("exists");
                let old = match value {
                    Some(v) => node.props.insert(key.clone(), v.clone()),
                    None => node.props.remove(key),
                };
                Ok(Op::SetProp {
                    id: *id,
                    key: key.clone(),
                    value: old,
                })
            }
            Op::SetWaivers { id, waivers } => {
                get(doc, *id)?;
                let node = doc.nodes_mut().get_mut(id).expect("exists");
                let old = std::mem::replace(&mut node.waivers, waivers.clone());
                Ok(Op::SetWaivers {
                    id: *id,
                    waivers: old,
                })
            }
            Op::SetToken {
                path,
                mode,
                value,
                ty,
            } => {
                let before = doc.tokens.clone();
                let (old_value, old_ty) = match before.get(path) {
                    Some((col, def)) => {
                        let m = mode.clone().unwrap_or_else(|| col.default_mode.clone());
                        (def.values.get(&m).cloned(), Some(def.ty))
                    }
                    None => (None, None),
                };
                if let Err(e) = doc.tokens.set(path, mode.as_deref(), value.clone(), *ty) {
                    doc.tokens = before;
                    return Err(e.into());
                }
                Ok(Op::SetToken {
                    path: path.clone(),
                    mode: mode.clone(),
                    value: old_value,
                    ty: old_ty,
                })
            }
            Op::SetCollection { name, collection } => {
                let before = doc.tokens.clone();
                let old = match collection {
                    Some(c) => doc.tokens.collections.insert(name.clone(), c.clone()),
                    None => doc.tokens.collections.remove(name),
                };
                if let Err(e) = doc.tokens.check_cycles() {
                    doc.tokens = before;
                    return Err(e.into());
                }
                Ok(Op::SetCollection {
                    name: name.clone(),
                    collection: old,
                })
            }
            Op::SetComponent { id, set } => {
                if let Some(s) = set {
                    for v in &s.variants {
                        if doc.node(v.root).is_none() {
                            return Err(OpError::MissingVariantRoot(*id, v.root));
                        }
                    }
                }
                let old = match set {
                    Some(s) => doc.components_mut().insert(*id, s.clone()),
                    None => doc.components_mut().remove(id),
                };
                Ok(Op::SetComponent { id: *id, set: old })
            }
            Op::SetBreakpoint { name, max_width } => {
                let old = match max_width {
                    Some(w) => doc.breakpoints.insert(name.clone(), *w),
                    None => doc.breakpoints.remove(name),
                };
                Ok(Op::SetBreakpoint {
                    name: name.clone(),
                    max_width: old,
                })
            }
        }
    }
}
