//! This module provides the document order of a [`Run`], that is, the order
//! in which the nodes of the run's frozen trees appear in the document. It
//! defines [`DocPosition`], which is the position of a node in this order,
//! along with the error condition [`PlacedTwice`].
//!
//! Document order is defined by the walk of the document
//! ([`DocContent::walk`]). The walk visits the trees of the document one after
//! the other. It enters some trees at a node of another tree, the node that
//! *places* the tree. The nodes of a placed tree come right after the placing
//! node. For instance, the `\input` command of a [heading
//! input](crate::lang::input#content-inputs-and-heading-inputs) places the tree
//! of the included file. See [the walk](crate::model::doc#the-walk).
//!
//! The rewrite stages of a run replace each tree of the document with a new
//! tree, its *frozen tree* ([`Run::frozen_tree`]). The nodes of a frozen tree
//! have addresses different from those of the nodes of the tree as parsed.
//! Therefore, when the last rewrite stage is over, the run applies the walk of
//! the document to the frozen trees. The run computes this order once, and
//! every later stage reads it.
//!
//! The document records each placement by the address of the placing node in
//! the tree as parsed. In the frozen tree, the run finds the placing node by
//! its source span. A placing node therefore places its tree only if the
//! rewrite stages keep its span.
//!
//! The *trees of the run* are the trees that the walk over the frozen trees
//! reaches. A tree that the walk does not reach is dropped: no later stage
//! reads it, no output contains it, and no diagnostic reports it. This happens
//! in two cases:
//!
//! - A rewrite stage removed the placing node. For instance, the template of a
//!   [user definition](crate::guide::language_syntax#author-definitions) does
//!   not use the argument that contains the `\input` command of a heading
//!   input.
//! - The tree that contains the placing node failed its rewrite, and therefore
//!   has no frozen tree.
//!
//! A rewrite stage can also copy a placing node, for instance when the template
//! of a user definition uses the argument that contains the `\input` command
//! twice. In this case, the first copy in document order places the tree, and
//! the run reports [`PlacedTwice`] at each other copy.
//!
//! A stage reads the document order through its context: [`StageCx::walk`]
//! returns the nodes in document order, [`StageCx::trees`] returns the trees of
//! the run in the order in which the walk enters them, [`StageCx::position`]
//! returns the position of a node, and [`StageCx::placement_of`] returns the
//! tree that a node places. An embedding program reads the same order after
//! the run with [`Run::walk`] and [`Run::tree_order`].
//!
//! [`Run`]: crate::core::run::Run
//! [`Run::frozen_tree`]: crate::core::run::Run::frozen_tree
//! [`Run::walk`]: crate::core::run::Run::walk
//! [`Run::tree_order`]: crate::core::run::Run::tree_order
//! [`DocContent::walk`]: crate::model::doc::DocContent::walk
//! [`StageCx::walk`]: crate::core::run::StageCx::walk
//! [`StageCx::trees`]: crate::core::run::StageCx::trees
//! [`StageCx::position`]: crate::core::run::StageCx::position
//! [`StageCx::placement_of`]: crate::core::run::StageCx::placement_of

// The walk is not implemented here: the run is a `WalkSource` for its frozen
// trees and the placements it found again, and `Walk` walks it as it walks the
// document's trees as parsed; the run records the steps.

use std::collections::BTreeMap;
use std::sync::Arc;

use techy::core::node::NodeTree;
use techy::error::{Diagnostic, DiagnosticInfo};

use crate::lang::input::is_placing;
use crate::lang::{Flm, FlmDiagnostics};
use crate::model::addr::{NodeAddr, TreeId};
use crate::model::doc::{DocContent, Walk, WalkSource, WalkStep};

/// A `DocPosition` is the position of a node in the document order of a run
/// (see the [module documentation](self)).
///
/// Of two nodes, the node with the smaller position comes first in the
/// document. [`StageCx::position`](crate::core::run::StageCx::position)
/// returns the position of a node of the run's frozen trees. A document-scope
/// stage (a stage of [`Scope::Document`](crate::core::stage::Scope::Document))
/// that gathers nodes from several trees sorts them by their positions to put
/// them in document order.
///
/// Positions are meaningful only within one run. Do not compare positions
/// that were returned by different runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DocPosition(usize);

/// The error that is reported when the expansion of a command or environment
/// repeats the `\input` command of a heading input (id
/// `flm.run.placed-twice`).
///
/// A [heading input](crate::lang::input#content-inputs-and-heading-inputs) can
/// be included at one place of a document only. This error occurs, for
/// instance, when the template of a user definition writes the same
/// placeholder twice, and the corresponding argument contains the `\input`
/// command of a heading input.
///
/// Reported by the [run](crate::core::run::Run) after the rewrite stages, at
/// the `\input` command, once for each copy of the command after the first.
/// The first copy in document order includes the file. Each other copy
/// includes nothing: with the standard [`input`
/// feature](crate::stdlib::features::input), it expands to a dropped mark
/// (`flm.pres.dropped`).
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.run.placed-twice",
    message = "Duplicate heading-mode inclusion of ‘{file}’: the expansion of a \
               command or environment repeats this ‘\\input’"
)]
pub struct PlacedTwice {
    /// The canonical path of the included file. When the source of the file
    /// has no canonical path, this field contains the identifier of the tree
    /// of the file, for instance `tree#3`.
    pub file: String,
}

/// This struct stores the document order of a run, which [`RunOrder::new`]
/// computes from the frozen trees (see the [module documentation](self)).
///
/// [`Run`](crate::core::run::Run) stores one `RunOrder`, and
/// [`StageCx`](crate::core::run::StageCx) reads it. Before the rewrite stages
/// have run, the run stores an empty `RunOrder` (`RunOrder::default()`).
#[derive(Debug, Default)]
pub(crate) struct RunOrder {
    /// The tree that each placing node of the frozen trees places, keyed by
    /// the address of the placing node.
    placements: BTreeMap<NodeAddr, TreeId>,
    /// The trees of the run, in the order in which the walk enters them.
    trees: Vec<TreeId>,
    /// Every node of `trees`, in document order.
    walk: Vec<NodeAddr>,
    /// For each tree of the run, the position in `walk` of each node of the
    /// tree, indexed by the index of the node in the tree. The value is
    /// `usize::MAX` for a node that the walk does not visit.
    positions: BTreeMap<TreeId, Vec<usize>>,
}

/// The [`WalkSource`] over the frozen trees of a run. It provides the
/// traversal list of the document, the frozen trees, and the placements that
/// [`placements`] found in the frozen trees.
struct FrozenSource<'a> {
    listed: &'a [TreeId],
    frozen: &'a BTreeMap<TreeId, Arc<NodeTree<Flm>>>,
    placements: &'a BTreeMap<NodeAddr, TreeId>,
}

impl WalkSource for FrozenSource<'_> {
    fn listed(&self) -> &[TreeId] {
        self.listed
    }

    fn node_tree(&self, tree: TreeId) -> Option<&NodeTree<Flm>> {
        self.frozen.get(&tree).map(|tree| &**tree)
    }

    fn placement(&self, site: NodeAddr) -> Option<TreeId> {
        self.placements.get(&site).copied()
    }
}

impl RunOrder {
    /// Computes the document order of the frozen trees `frozen` of the
    /// document `content`.
    ///
    /// `frozen` contains the frozen tree of each tree whose rewrite succeeded.
    /// Returns the order together with one [`PlacedTwice`] diagnostic for each
    /// copy of a placing node after the first.
    pub(crate) fn new(
        content: &DocContent,
        frozen: &BTreeMap<TreeId, Arc<NodeTree<Flm>>>,
    ) -> (RunOrder, FlmDiagnostics) {
        let mut diags = FlmDiagnostics::new();
        let placements = placements(content, frozen, &mut diags);
        let source = FrozenSource { listed: content.traversal(), frozen, placements: &placements };
        let mut trees = Vec::new();
        let mut walk = Vec::new();
        let mut positions: BTreeMap<TreeId, Vec<usize>> = BTreeMap::new();
        for step in Walk::new(&source) {
            match step {
                WalkStep::EnterTree(tree) => {
                    trees.push(tree);
                    positions.insert(tree, vec![usize::MAX; frozen[&tree].node_count()]);
                }
                WalkStep::Node(addr, _) => {
                    if let Some(slot) =
                        positions.get_mut(&addr.tree).and_then(|p| p.get_mut(addr.node.index()))
                    {
                        *slot = walk.len();
                    }
                    walk.push(addr);
                }
                WalkStep::ExitTree(_) => {}
            }
        }
        (RunOrder { placements, trees, walk, positions }, diags)
    }

    /// Returns whether the walk reaches the tree `tree`, that is, whether
    /// `tree` is a tree of the run.
    pub(crate) fn has_tree(&self, tree: TreeId) -> bool {
        self.positions.contains_key(&tree)
    }

    /// Returns the trees of the run, in the order in which the walk enters
    /// them.
    pub(crate) fn trees(&self) -> &[TreeId] {
        &self.trees
    }

    /// Returns every node of the trees of the run, in document order.
    pub(crate) fn walk(&self) -> &[NodeAddr] {
        &self.walk
    }

    /// Returns the position of the node at `addr` in document order, or
    /// `None` if the walk does not visit this node.
    pub(crate) fn position(&self, addr: NodeAddr) -> Option<DocPosition> {
        let position = *self.positions.get(&addr.tree)?.get(addr.node.index())?;
        (position != usize::MAX).then_some(DocPosition(position))
    }

    /// Returns the tree that the node at `addr`, a node of a frozen tree,
    /// places, or `None` if this node places no tree.
    pub(crate) fn placement_of(&self, addr: NodeAddr) -> Option<TreeId> {
        self.placements.get(&addr).copied()
    }
}

/// Finds, for each placement of the document `content`, the placing node in
/// the frozen trees `frozen`, and returns the placing nodes with the trees
/// that they place.
///
/// For a placement recorded at a node of the tree as parsed, the placing node
/// in the frozen tree is the first node in pre-order for which [`is_placing`]
/// is true and whose span is the span of the node as parsed. Each further node
/// with this span is a copy: it places nothing, and a [`PlacedTwice`]
/// diagnostic is pushed to `diags` at its span. A placement is left out if the
/// tree that contains its node has no frozen tree, or if no node of the frozen
/// tree has the span.
fn placements(
    content: &DocContent,
    frozen: &BTreeMap<TreeId, Arc<NodeTree<Flm>>>,
    diags: &mut FlmDiagnostics,
) -> BTreeMap<NodeAddr, TreeId> {
    // The placing nodes of each frozen tree that places anything, in the order
    // they are written.
    let mut placing: BTreeMap<TreeId, Vec<NodeAddr>> = BTreeMap::new();
    for site in content.resolution().keys() {
        let Some(tree) = frozen.get(&site.tree) else { continue };
        placing.entry(site.tree).or_insert_with(|| {
            let root = tree.root();
            std::iter::once(root)
                .chain(root.descendants())
                .filter(is_placing)
                .map(|node| NodeAddr::new(site.tree, node.id()))
                .collect()
        });
    }
    let mut found = BTreeMap::new();
    for (site, target) in content.resolution() {
        let Some(parsed) = content.tree(site.tree).and_then(|tree| tree.get(site.node)) else {
            continue;
        };
        let (Some(tree), Some(candidates)) = (frozen.get(&site.tree), placing.get(&site.tree))
        else {
            continue;
        };
        // A placing node is found by its span: every rewrite keeps a copied
        // node's span, and two distinct commands never share one, so the node
        // needs no identifier of its own. A template that writes the command
        // twice makes several copies, the later ones reported below.
        let mut copies = candidates.iter().filter_map(|addr| {
            let node = tree.get(addr.node)?;
            (node.span() == parsed.span()).then_some((*addr, node))
        });
        let Some((first, _)) = copies.next() else { continue };
        found.insert(first, *target);
        for (_, node) in copies {
            let file = content
                .fragment(*target)
                .and_then(|fragment| fragment.source().origin().canonical_path().map(String::from))
                .unwrap_or_else(|| target.to_string());
            diags.push(Diagnostic::error(PlacedTwice { file }, node.span().clone()));
        }
    }
    found
}
