use std::collections::{BTreeMap, BTreeSet};

use omarki_core::{
    ComponentId, ComponentSet, Doc, Node, NodeId, NodeKind, Op, RNode, Resolver, Tokens, build,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LibraryPayload {
    /// A plain subtree. Instances inside were flattened when saved. `tokens` are the source
    /// file's, so token references keep resolving in a file that lacks them.
    Snippet {
        nodes: Vec<Node>,
        #[serde(default, skip_serializing_if = "tokens_empty")]
        tokens: Tokens,
    },
    /// A component set and the subtrees of its variants.
    Component { set: ComponentSet, nodes: Vec<Node> },
    /// A design system: tokens and optional breakpoints.
    System {
        tokens: Tokens,
        breakpoints: BTreeMap<String, f32>,
    },
}

fn tokens_empty(t: &Tokens) -> bool {
    t.collections.is_empty()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LibraryItem {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub description: String,
    pub payload: LibraryPayload,
    pub saved_ms: u64,
    /// Width and height in the file it was saved from, so a preview can lay it out as it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[f32; 2]>,
}

fn flatten(r: &RNode, parent: Option<NodeId>, order: String, out: &mut Vec<Node>) {
    let mut n = Node::new(r.kind.clone().into_owned(), r.name.to_string());
    n.parent = parent;
    n.order = order;
    n.style = r.style.clone().into_owned();
    n.modes = r.modes.clone().into_owned();
    n.role = r.role;
    n.props = r.props.clone().into_owned();
    if let Some(c) = r.component {
        n.props
            .insert("library.component".into(), serde_json::json!(c.to_string()));
    }
    let id = n.id;
    out.push(n);
    let mut last: Option<String> = None;
    for c in &r.children {
        let k = omarki_core::frac::key_between(last.as_deref(), None);
        flatten(c, Some(id), k.clone(), out);
        last = Some(k);
    }
}

pub fn snippet_from(doc: &Doc, root: NodeId) -> Option<LibraryPayload> {
    let r = Resolver::new(doc).resolve(root)?;
    let mut nodes = Vec::new();
    flatten(&r, None, String::new(), &mut nodes);
    if let Some(first) = nodes.first_mut()
        && matches!(first.kind, NodeKind::Page)
    {
        first.kind = NodeKind::Frame;
    }
    Some(LibraryPayload::Snippet {
        nodes,
        tokens: doc.tokens.clone(),
    })
}

pub fn component_from(doc: &Doc, id: ComponentId) -> Option<LibraryPayload> {
    let set = doc.component(id)?.clone();
    let nodes = set
        .variants
        .iter()
        .flat_map(|v| doc.subtree(v.root))
        .filter_map(|n| doc.node(n).cloned())
        .collect();
    Some(LibraryPayload::Component { set, nodes })
}

fn remap(nodes: &[Node]) -> (Vec<Node>, BTreeMap<NodeId, NodeId>) {
    let map: BTreeMap<NodeId, NodeId> = nodes.iter().map(|n| (n.id, NodeId::new())).collect();
    let out = nodes
        .iter()
        .map(|n| {
            let mut c = n.clone();
            c.id = map[&n.id];
            c.parent = n.parent.and_then(|p| map.get(&p).copied());
            c
        })
        .collect();
    (out, map)
}

/// Ops that bring a library item into `doc`. Components keep their id across files so the component graph can follow them.
pub fn insert_ops(
    doc: &Doc,
    item: &LibraryItem,
    parent: NodeId,
    index: Option<usize>,
) -> Result<(Vec<Op>, Option<NodeId>), String> {
    match &item.payload {
        LibraryPayload::Snippet { nodes, tokens } => {
            let (nodes, _) = remap(nodes);
            let root = nodes.first().map(|n| n.id);
            // Collections the snippet's tokens come from, where this file has none of that
            // name. A collection the file already has is the file's to keep.
            let mut ops: Vec<Op> = tokens
                .collections
                .iter()
                .filter(|(name, _)| !doc.tokens.collections.contains_key(*name))
                .map(|(name, c)| Op::SetCollection {
                    name: name.clone(),
                    collection: Some(c.clone()),
                })
                .collect();
            ops.push(build::insert(doc, Some(parent), index, nodes));
            Ok((ops, root))
        }
        LibraryPayload::Component { set, nodes } => {
            let mut ops = Vec::new();
            if doc.component(set.id).is_none() {
                let page = doc
                    .pages()
                    .into_iter()
                    .find(|p| doc.node(*p).is_some_and(|n| n.name == "Components"));
                let mut page_nodes = Vec::new();
                let page_id = match page {
                    Some(p) => p,
                    None => {
                        let p = Node::new(NodeKind::Page, "Components");
                        let id = p.id;
                        page_nodes.push(p);
                        ops.push(build::insert(doc, None, None, page_nodes));
                        id
                    }
                };
                let (fresh, map) = remap(nodes);
                let roots: BTreeSet<NodeId> = set.variants.iter().map(|v| v.root).collect();
                let mut i = 0;
                let mut start = 0;
                while start < fresh.len() {
                    let mut end = start + 1;
                    while end < fresh.len() && !roots.contains(&nodes[end].id) {
                        end += 1;
                    }
                    let chunk = fresh[start..end].to_vec();
                    let mut op = build::insert(doc, Some(page_id), None, chunk);
                    if let Op::Insert { nodes } = &mut op {
                        nodes[0].order =
                            format!("{}{}", doc.order_key_at(Some(page_id), None), "V".repeat(i));
                    }
                    ops.push(op);
                    i += 1;
                    start = end;
                }
                let mut set = set.clone();
                for v in &mut set.variants {
                    v.root = map[&v.root];
                }
                ops.push(Op::SetComponent {
                    id: set.id,
                    set: Some(set),
                });
            }
            let inst = Node::new(
                NodeKind::Instance {
                    component: set.id,
                    variant: BTreeMap::new(),
                    props: BTreeMap::new(),
                    overrides: vec![],
                },
                set.name.clone(),
            );
            let id = inst.id;
            ops.push(build::insert(doc, Some(parent), index, vec![inst]));
            Ok((ops, Some(id)))
        }
        LibraryPayload::System {
            tokens,
            breakpoints,
        } => {
            let mut ops: Vec<Op> = tokens
                .collections
                .iter()
                .map(|(name, c)| Op::SetCollection {
                    name: name.clone(),
                    collection: Some(c.clone()),
                })
                .collect();
            ops.extend(breakpoints.iter().map(|(n, w)| Op::SetBreakpoint {
                name: n.clone(),
                max_width: Some(*w),
            }));
            Ok((ops, None))
        }
    }
}
