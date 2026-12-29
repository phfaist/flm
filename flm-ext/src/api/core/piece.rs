//! Mirrors [`flm_core::core::piece`]: the declaration of a piece that is a
//! tree of the document, and the object that builds the piece's node.
//!
//! A piece is a part of the output that a backend places before or after the
//! document's content. Its content comes from one of two places: a table
//! that a builder stage writes (a value), or a tree of the document. An
//! extension declares a piece of the second form with [`PieceDecl::tree`]
//! and contributes it to the service slot
//! [`flm.pieces`](crate::api::stdlib::backends::pieces::SLOT) as
//! [`Contributed::Piece`](crate::api::core::registry::Contributed::Piece),
//! with
//! [`FeatureBuilder::peer_slot`](crate::api::core::registry::FeatureBuilder::peer_slot).
//! The declaration names the *piece element*, an element that the feature
//! declares with its lowering rules, and holds the object that builds the
//! piece's node ([`BuildPieceNode`]). The `pieces` feature adds, for each
//! document, a tree that holds the node, before or after the author's trees,
//! or places the node at a use of a command that shows the piece
//! ([`piece_command`](crate::api::stdlib::backends::pieces::piece_command)).
//!
//! What differs from `flm-core`:
//! [`PieceDecl::new`](flm_core::core::piece::PieceDecl::new) is not
//! mirrored, since a piece that is a value is declared as data (see
//! [`pieces`](crate::api::stdlib::backends::pieces)); nor is
//! [`Piece`](flm_core::core::piece::Piece), the content of such a piece,
//! which a stage writes with
//! [`StageOut::piece`](crate::api::core::data::store::StageOut::piece).
//! [`PieceForm`](flm_core::core::piece::PieceForm) is not mirrored either:
//! the way a piece is declared stands for its form, data for a value and a
//! [`PieceDecl`] for a tree of the document. A [`PieceDecl`] is an opaque
//! value with no accessor: the public fields of `flm-core`'s declaration and
//! its accessors [`table`](flm_core::core::piece::PieceDecl::table) and
//! [`element`](flm_core::core::piece::PieceDecl::element) have no
//! counterpart.

use std::fmt;
use std::sync::Arc;

use crate::api::core::registry::FlmRegistry;
use crate::api::model::doc::Fragment;
use crate::runtime::ExtError;

pub use flm_core::core::piece::PiecePlace;

/// Mirrors [`PieceDecl`](flm_core::core::piece::PieceDecl): the declaration
/// of a piece that is a tree of the document, its name, its piece element,
/// where a backend places it, whether a render places it by default, the
/// object that builds its node, and its description.
///
/// What differs: an opaque value, made with [`PieceDecl::tree`]; the piece
/// that is a value is declared as data. The piece's name and the name of its
/// piece element begin with the extension's stem and a dot; a contribution
/// that breaks this rule is refused.
#[derive(Clone)]
pub struct PieceDecl {
    /// The piece's name.
    pub(crate) name: String,
    /// The piece element.
    pub(crate) element: String,
    /// Where a backend places the piece.
    pub(crate) place: PiecePlace,
    /// The object that builds the piece's node.
    pub(crate) node: Arc<dyn BuildPieceNode>,
    /// Whether every render places the piece unless the render options leave
    /// it out.
    pub(crate) default_on: bool,
    /// The piece's description.
    pub(crate) docs: String,
}

impl PieceDecl {
    /// Mirrors [`PieceDecl::tree`](flm_core::core::piece::PieceDecl::tree):
    /// the declaration of the piece `name`, a tree of the document, placed at
    /// `place` and placed by default, with the description `docs`. Its
    /// content is the node of the piece element `element` that `node` builds.
    /// What differs: `node` is the extension API's [`BuildPieceNode`]; the
    /// adapter wraps it for `flm-core` when the piece is contributed.
    pub fn tree(
        name: impl Into<String>,
        element: impl Into<String>,
        place: PiecePlace,
        node: Arc<dyn BuildPieceNode>,
        docs: impl Into<String>,
    ) -> PieceDecl {
        PieceDecl { name: name.into(), element: element.into(), place, node, default_on: true, docs: docs.into() }
    }

    /// Mirrors [`PieceDecl::default_on`](flm_core::core::piece::PieceDecl::default_on):
    /// sets whether every render places the piece unless the render options
    /// leave it out, and returns the declaration.
    pub fn default_on(mut self, on: bool) -> PieceDecl {
        self.default_on = on;
        self
    }
}

impl fmt::Debug for PieceDecl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PieceDecl")
            .field("name", &self.name)
            .field("element", &self.element)
            .field("place", &self.place)
            .field("default_on", &self.default_on)
            .finish_non_exhaustive()
    }
}

/// Mirrors [`BuildPieceNode`](flm_core::core::piece::BuildPieceNode): the
/// object that builds the node of a piece that is a tree of the document,
/// one node of the piece element with the piece's content.
///
/// The `pieces` feature calls it once for each document, when the document is
/// made. It reads the registry, and through it the language, and nothing of
/// the document: it parses a text
/// ([`parse_fragment`](crate::api::lang::parse_fragment)) or composes a tree
/// from parts
/// ([`copy_pieces_into_value`](crate::api::lang::copy::copy_pieces_into_value),
/// made a fragment with [`Fragment::new`]).
///
/// What differs: [`build`](BuildPieceNode::build) takes the registry as a
/// façade and returns a `Result` whose error is an [`ExtError`]. An `Err` is
/// the handler's failure: the adapter reports the Error
/// `flm.ext.handler-failed`, whose message names the piece, as an Error of the
/// document, and the document holds no node of the piece.
pub trait BuildPieceNode: Send + Sync {
    /// Mirrors [`BuildPieceNode::build`](flm_core::core::piece::BuildPieceNode::build):
    /// builds the piece's node, a fragment whose top level holds one node,
    /// of the piece element, with the piece's content, laid out as blocks.
    /// The same fragment may be returned for every document. What differs:
    /// the registry is a façade lent for the call.
    ///
    /// # Errors
    ///
    /// The handler's failure; see the trait's documentation for what follows.
    fn build(&self, registry: &dyn FlmRegistry) -> Result<Fragment, ExtError>;
}

fn _object_safe(_: &dyn BuildPieceNode) {}
