//! The check of the keys of key-value arguments: before its two walks, the
//! block-structure pass checks, over its input tree, the entries of every
//! key-value argument ([the check of the
//! keys](crate::lang::mint::keyvals#the-check-of-the-keys)). A plan that keeps the
//! trees as parsed does not run the pass; the stage that it runs in its place makes
//! the same check ([`RAW`](crate::stdlib::features::blocks::RAW)).

use techy::core::node::NodeTree;

use crate::lang::flm::Flm;
use crate::lang::mint::{is_key_vals_value, unknown_keys};
use crate::lang::movable::as_written;
use crate::lang::origin::FlmDiagnostics;

/// Reports, for every command and environment of `tree`, each entry of its
/// key-value arguments that has a key the argument does not accept
/// ([`unknown_keys`]), as the Error [`UnknownKey`](crate::lang::mint::UnknownKey)
/// at that entry.
///
/// Every node of the tree is reached, as by the check of the arguments declared
/// movable. The node of a value is passed over: a list that is a value is
/// checked with the command that holds it. The tree is not changed.
pub(crate) fn report_unknown_keys(tree: &NodeTree<Flm>, diags: &mut FlmDiagnostics) {
    let root = tree.root();
    let commands = std::iter::once(root)
        .chain(root.descendants())
        .filter(|node| node.is_callable() && !is_key_vals_value(node));
    for node in commands {
        for error in unknown_keys(&node, &as_written(&node)) {
            diags.push(error);
        }
    }
}
