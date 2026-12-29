//! Mirrors [`flm_core::model::doc`]: a fragment, a tree that an assembly
//! stage adds to a document, parsed from a text or composed from parts, and
//! the layout of its top level.

use std::fmt;
use std::sync::Arc;

use flm_core::lang::FlmDiagnostics;

use crate::adapter::node::TreeFacade;
use crate::api::techy::node::Tree;
use crate::sealed::Token;

pub use flm_core::model::doc::FragmentLayout;

/// Mirrors [`Fragment`](flm_core::model::doc::Fragment): a tree, the source
/// it came from, the diagnostics of its parse and its layout, which
/// [`parse_fragment`](crate::api::lang::parse_fragment) answers for a text,
/// [`Fragment::new`] makes of a tree composed from parts, and an assembly
/// stage adds to a document
/// ([`AssemblyOut::add`](crate::api::core::assembly::AssemblyOut::add),
/// [`AssemblyOut::place`](crate::api::core::assembly::AssemblyOut::place)).
///
/// What differs: a shared value, whose source and diagnostics are not
/// offered: the stage adds the fragment as it is, and every run of the
/// document reports the diagnostics of its parse.
/// [`layout`](flm_core::model::doc::Fragment::layout) is not offered either:
/// the stage gives the layout when it makes the fragment.
#[derive(Clone)]
pub struct Fragment(pub(crate) Arc<flm_core::model::doc::Fragment>);

impl Fragment {
    /// Mirrors [`Fragment::new`](flm_core::model::doc::Fragment::new): the
    /// fragment of the tree `tree`, its top level laid out as `layout` says.
    /// An assembly stage makes this way a fragment of a tree composed from
    /// parts ([`copy_pieces_into_value`](crate::api::lang::copy::copy_pieces_into_value)),
    /// whose anchor is a node of a fragment that it parsed
    /// ([`tree`](Fragment::tree)).
    ///
    /// What differs: the source is the one of the span of the tree's root, and
    /// the fragment holds no diagnostic: a composed tree has no parse, and the
    /// diagnostics of the parse of a part stay with the fragment that the part
    /// came from.
    pub fn new(tree: &dyn Tree, layout: FragmentLayout) -> Fragment {
        let tree = tree.shared(Token::new());
        let source = Arc::clone(tree.root().span().source());
        Fragment(Arc::new(flm_core::model::doc::Fragment::new(source, tree, FlmDiagnostics::new(), layout)))
    }

    /// Mirrors [`Fragment::tree`](flm_core::model::doc::Fragment::tree): the
    /// tree, exactly as the parse produced it or as it was composed. A node
    /// of it is the anchor of a tree composed from parts
    /// ([`copy_pieces_into_value`](crate::api::lang::copy::copy_pieces_into_value)).
    /// What differs: a façade that shares the tree.
    pub fn tree(&self) -> Box<dyn Tree> {
        Box::new(TreeFacade::new(Arc::clone(self.0.tree())))
    }
}

impl fmt::Debug for Fragment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Fragment").field(&self.0.layout()).finish()
    }
}
