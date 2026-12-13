//! Helpers that turn intent ("put this under that, third") into ops with valid order keys.

use crate::doc::Doc;
use crate::frac;
use crate::id::NodeId;
use crate::node::Node;
use crate::op::Op;

/// Insert `root` and its pre-order descendants under `parent` at `index` (end when `None`).
/// Descendants must already carry their parent ids; their order keys are filled in when empty.
pub fn insert(doc: &Doc, parent: Option<NodeId>, index: Option<usize>, mut nodes: Vec<Node>) -> Op {
    if let Some(root) = nodes.first_mut() {
        root.parent = parent;
        root.order = doc.order_key_at(parent, index);
    }
    let mut last: std::collections::HashMap<NodeId, String> = std::collections::HashMap::new();
    for n in nodes.iter_mut().skip(1) {
        if !frac::is_valid(&n.order) {
            let p = n.parent.expect("descendant has a parent");
            let k = frac::key_between(last.get(&p).map(String::as_str), None);
            n.order = k.clone();
            last.insert(p, k);
        } else if let Some(p) = n.parent {
            last.insert(p, n.order.clone());
        }
    }
    Op::Insert { nodes }
}

pub fn move_to(doc: &Doc, id: NodeId, parent: Option<NodeId>, index: Option<usize>) -> Op {
    let siblings: Vec<NodeId> = doc
        .children(parent)
        .into_iter()
        .filter(|s| *s != id)
        .collect();
    let i = index.unwrap_or(siblings.len()).min(siblings.len());
    let key_of = |n: NodeId| doc.node(n).map(|x| x.order.clone()).unwrap_or_default();
    let lo = (i > 0).then(|| key_of(siblings[i - 1]));
    let hi = siblings.get(i).map(|s| key_of(*s));
    let order = match (&lo, &hi) {
        (Some(l), Some(h)) if l >= h => frac::key_between(Some(l), None),
        _ => frac::key_between(lo.as_deref(), hi.as_deref()),
    };
    Op::Move { id, parent, order }
}

/// Fresh copy of a subtree with new ids, rooted at `parent`. Returns ops-ready nodes and the new root id.
pub fn clone_subtree(doc: &Doc, id: NodeId) -> Vec<Node> {
    let ids = doc.subtree(id);
    let map: std::collections::HashMap<NodeId, NodeId> =
        ids.iter().map(|i| (*i, NodeId::new())).collect();
    ids.iter()
        .filter_map(|i| doc.node(*i))
        .map(|n| {
            let mut c = n.clone();
            c.id = map[&n.id];
            c.parent = n.parent.and_then(|p| map.get(&p).copied()).or(n.parent);
            c
        })
        .collect()
}
