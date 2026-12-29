//! Mirrors [`flm_core::lang::movable`]: the check of movable content, content
//! shown only away from where it is written, such as the value of a key that
//! an element shows only in a table of contents. Its function [`tied_nodes`]
//! returns the nodes of the content given that are tied to their place, such
//! as a footnote or a numbered equation, each with its reason. What differs:
//! the error [`TiedToPlace`](flm_core::lang::movable::TiedToPlace) and the
//! part of a command it names are not mirrored; an extension's element
//! reports each node returned with a
//! [`Diagnostic`](crate::api::techy::error::Diagnostic) of its own, placed at
//! the node.

use crate::api::techy::node::Node;
use crate::sealed::Token;

pub use flm_core::lang::movable::TiedReason;

/// Mirrors [`TiedNode`](flm_core::lang::movable::TiedNode): a node tied to
/// its place, with the reason. What differs: the node is the extension API's
/// [`Node`], of the tree of the node given to [`tied_nodes`] that holds it;
/// [`condition`](flm_core::lang::movable::TiedNode::condition) is not
/// mirrored; across a binding `{"node": node, "reason": reason}`.
pub struct TiedNode<'t> {
    /// The node.
    pub node: Box<dyn Node<'t> + 't>,
    /// The first condition of the rule that holds for the node.
    pub reason: TiedReason,
}

/// Mirrors [`tied_nodes`](flm_core::lang::movable::tied_nodes): the nodes
/// tied to their place among `nodes` and their descendants, each with its
/// reason, in document order, none inside another; none when the content is
/// movable. What differs: the nodes are the extension API's. The list is
/// bounded by the content given, such as the value of one key: an element
/// gives the nodes of the value
/// ([`ParsedKeyValValue::content`](crate::api::techy::extract::ParsedKeyValValue::content)).
pub fn tied_nodes<'t>(nodes: &[Box<dyn Node<'t> + 't>]) -> Vec<TiedNode<'t>> {
    // One node at a time: each node returned is of the tree of the node given
    // that holds it, and the order is the one a single call gives.
    let mut tied = Vec::new();
    for given in nodes {
        let core = given.core_node_ref(Token::new());
        tied.extend(
            flm_core::lang::movable::tied_nodes([core])
                .into_iter()
                .map(|found| TiedNode { node: given.relative(Token::new(), found.node.id()), reason: found.reason }),
        );
    }
    tied
}
