//! This module provides what the backends share to place *pieces* in their
//! output, along with the `pieces` feature.
//!
//! A *piece* is a part of the output that a backend places before or after the
//! document's content, such as the document's title, the list of footnotes or
//! the bibliography ([`crate::core::piece`]; see
//! [pieces](crate::guide::concepts_overview#pieces)). The content of a piece
//! comes from one of two places, the two forms of its declaration
//! ([`PieceForm`]):
//!
//! - **A value.** A stage of the feature that offers the piece, called the
//!   piece's *builder*, builds the content of the piece once for the whole
//!   document, and writes it into a table named after the piece.
//! - **A tree of the document.** The `pieces` feature adds a node of the
//!   piece's *piece element* to every document: in a tree of its own, or at a
//!   command with which the author places the piece ([`trees`]).
//!
//! The content of a piece consists of document elements. Each backend lowers
//! it with the lowering rules defined for these elements, as it lowers the
//! document's content. One builder therefore serves every backend.
//!
//! The items of this module are used in the following steps:
//!
//! 1. Each piece that a feature offers is declared with a [`PieceDecl`]. The
//!    feature contributes this declaration to the service slot [`SLOT`]
//!    (`flm.pieces`).
//! 2. When a document is made, the assembly stage [`ADD_TREES`] adds the
//!    trees of the pieces that are trees of the document. When the document
//!    is processed, the stage [`FIND_TREES`] writes which trees hold which
//!    pieces ([`TREES`]), read from the top level of each tree
//!    ([`pieces_of_tree`]); the trees that make the document's content are
//!    the others ([`content_trees`]).
//! 3. The pieces placed during a render are selected with the render option
//!    [`PiecesRenderOptions`]. The function [`selected_pieces`] applies this
//!    selection for one backend.
//! 4. Each backend that places pieces registers its own [`PiecesStage`]. This
//!    stage lowers the selected pieces that are values, takes the lowered
//!    form of the own tree of each selected piece that is a tree of the
//!    document, and writes them into the table `flm.lowered.<backend>.pieces`
//!    ([`LoweredPieces`]), in the order of the service slot.
//! 5. The backend's other stages write the lowered pieces into the output. The
//!    HTML backend, the rendered LaTeX backend and the recomposed LaTeX
//!    backend write each piece as an output region, a named part of the output
//!    ([`Regions`](crate::core::region::Regions)). The text backend prints the
//!    pieces before and after the document's text. A piece that the render
//!    does not place is written nowhere. A tree that the own tree of a piece
//!    places ([`trees_placed_in_pieces`]) is written inside that piece, and
//!    nowhere when the render does not place the piece; the other trees of
//!    the content are those of [`content_trees_outside_pieces`].
//!
//! The recomposed LaTeX backend places no piece by default. Its pieces stage
//! places only the pieces listed for this backend in the render option
//! ([`PiecesStage::placing_only_named`]).
//!
//! The submodule [`mod@feature`] defines the `pieces` feature and the
//! selection of pieces, the submodule [`trees`] defines what the feature does
//! for the pieces that are trees of the document, the submodule [`marker`]
//! defines the declarations, the node and the rule of such a piece whose
//! content a stage builds as a value, the submodule [`stage`] defines the
//! pieces stage and the table it writes, and the submodule [`error`] defines
//! the conditions that the stages of this module report.
//! See also [the rendering guide](crate::guide::rendering#pieces).
//!
//! [`PieceDecl`]: crate::core::piece::PieceDecl
//! [`PieceForm`]: crate::core::piece::PieceForm

pub mod error;
pub mod feature;
pub mod marker;
pub mod stage;
pub mod trees;

pub use error::{
    InvalidPiece, PieceLoweringFailed, PieceNodeFailed, PieceNodeMissing, PiecePlacingFailed,
    PieceShownTwice, UnknownPiece,
};
pub use feature::{
    FEATURE, PiecesFeature, PiecesRenderOptions, SLOT, declared_pieces, feature, selected_pieces,
    unknown_pieces,
};
pub use marker::{BuildMarkerContent, MakeMarker, MarkerDecl, MarkerRule, declare_marker, marker_node};
pub use stage::{
    LoweredPiece, LoweredPieces, PiecesStage, lowered_pieces_table, lowered_pieces_table_name,
};
pub use trees::{
    ADD_TREES, COMMANDS_SLOT, FIND_TREES, PieceCommand, PieceCommandEntry, PieceTrees, PieceUse,
    TREES, content_trees, content_trees_outside_pieces, own_trees, piece_command, pieces_of_tree,
    trees_placed_in_pieces,
};
