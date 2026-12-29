//! The check of the arguments declared movable: before its two walks, the
//! block-structure pass checks, over its input tree, the content of every
//! argument declared [movable](crate::lang::mint::ArgDef::movable()).

use techy::core::node::{NodeRef, NodeTree};
use techy::error::Diagnostic;

use crate::lang::flm::Flm;
use crate::lang::mint::{arg_is_movable, is_key_vals_value};
use crate::lang::movable::{CommandPart, tied_nodes};
use crate::lang::origin::FlmDiagnostics;

/// Reports, for every node of `tree` and every argument of it declared
/// movable ([`arg_is_movable`]), each node of the argument's content that is
/// tied to its place ([`tied_nodes`]), as the Error
/// [`TiedToPlace`](crate::lang::movable::TiedToPlace) at that node. The
/// error names the node that holds the argument as written and the argument,
/// by its name, or by its position counted from one where it has none. For the
/// value of a key of a key-value argument, it names the command or environment
/// that holds the list, and the key.
///
/// Every node of the tree is reached, whatever region it stands in
/// (mathematics, an opaque wrapper, the argument of another command), and
/// the content is checked as the tree holds it, whatever the argument's
/// layout. Neither this walk nor the check recurses, so content nested at any
/// depth is checked without growing the stack. The tree is not changed: a
/// reported node is laid out as any other.
pub(super) fn report_tied_in_movable_arguments(tree: &NodeTree<Flm>, diags: &mut FlmDiagnostics) {
    let root = tree.root();
    for node in std::iter::once(root).chain(root.descendants()) {
        let count = node.arguments().map_or(0, |arguments| arguments.len());
        for index in (0..count).filter(|&index| arg_is_movable(&node, index)) {
            let Some(content) = node.argument_content_nodes(index) else {
                continue;
            };
            let (holder, part) = place_of(&node, index);
            for tied in tied_nodes(content.iter()) {
                let condition = tied.condition(&holder, part.clone());
                diags.push(Diagnostic::error(condition, tied.node.span().clone()));
            }
        }
    }
}

/// The argument of `node` at position `index`, as an error names it: the
/// command or environment that holds it, and the part of it that the argument
/// is, by its declared name, or by its position counted from one.
///
/// The node of a value of a key-value argument has no written name, and its
/// argument is named as the key: the holder is the nearest command or
/// environment above the list, and the part is the key.
fn place_of<'t>(node: &NodeRef<'t, Flm>, index: usize) -> (NodeRef<'t, Flm>, CommandPart) {
    let name = node.arguments().and_then(|arguments| arguments.get(index)?.name().map(str::to_string));
    let is_value = is_key_vals_value(node);
    let holder = std::iter::successors(Some(*node), |node| node.parent())
        .find(|node| node.is_callable() && !is_key_vals_value(node))
        .unwrap_or(*node);
    let part = match name {
        Some(key) if is_value => CommandPart::Key(key),
        Some(name) => CommandPart::Argument(name),
        None => CommandPart::Position(index + 1),
    };
    (holder, part)
}
