//! Mirrors [`flm_core::stdlib::backends::pieces`]: the service slot through
//! which a feature declares a piece, a part of the output that a backend
//! places before or after the document's content
//! ([`flm_core::core::piece`]); the commands with which an author places the
//! pieces that are trees of the document ([`piece_command`]); and the table
//! that tells which trees hold which pieces ([`TREES`]).
//!
//! An extension's piece that is a value has the three parts a compiled-in
//! feature's has:
//!
//! - its declaration, data `{ name, place, default_on?, docs? }` contributed
//!   to [`SLOT`] with
//!   [`FeatureBuilder::peer_slot`]:
//!   the piece's name, which begins with the extension's stem and a dot;
//!   where a backend places it, `before-content` or `after-content` (the
//!   serde form of [`PiecePlace`](flm_core::core::piece::PiecePlace));
//!   whether a render places it by default (`true` when left out); its
//!   description (empty when left out);
//! - the table of its content, named as the piece, declared with
//!   [`FeatureBuilder::table_named`]
//!   and [`StandardTable::Piece`](crate::api::core::registry::StandardTable::Piece);
//! - its builder, a stage that declares the table among its writes and
//!   writes the content into it with
//!   [`StageOut::piece`](crate::api::core::data::store::StageOut::piece): a
//!   tree, or nothing.
//!
//! A piece that is a tree of the document is declared with
//! [`PieceDecl::tree`](crate::api::core::piece::PieceDecl::tree) and
//! contributed to [`SLOT`] as
//! [`Contributed::Piece`](crate::api::core::registry::Contributed::Piece);
//! the feature declares its piece element, with its lowering rules. A
//! command that places such pieces is declared with [`piece_command`].
//!
//! What differs from `flm-core`: the declaration of a piece that is a value
//! is written as data, built through
//! [`PieceDecl::new`](flm_core::core::piece::PieceDecl::new) and
//! [`PieceDecl::default_on`](flm_core::core::piece::PieceDecl::default_on),
//! so that its table always has the piece's name.
//!
//! # Which trees hold which pieces
//!
//! A stage reads the table [`TREES`] as data, the map that [`StageCx::get`]
//! answers as a projection, and passes it as a [`PieceTrees`] to
//! [`own_trees`] and [`content_trees`]. A backend written as an extension writes the trees of
//! [`content_trees_outside_pieces`] as the document's content; the own tree of a piece is
//! the piece, which the backend writes as a piece or not at all. A tree that
//! the own tree of a piece places, which [`trees_placed_in_pieces`] answers
//! from the backend's lowered trees, belongs to that piece: the backend
//! writes it inside the piece, at the node that places it, and not among the
//! trees of the content. [`content_trees_outside_pieces`] returns the trees
//! of [`content_trees`] without these trees. A stage that
//! declares no read of [`TREES`] tells the pieces of one tree with
//! [`pieces_of_tree`], the function with which the library writes the table.
//!
//! Left out: the render options, the selection of the pieces and the pieces
//! stage of a backend, which the backends own; the names of the service slot
//! of the commands, of the assembly stage that adds the trees and of the
//! stage that writes [`TREES`], which an extension does not name; and the
//! entry of a command in that slot
//! ([`PieceCommandEntry`](flm_core::stdlib::backends::pieces::PieceCommandEntry)),
//! which [`piece_command`] contributes. The helpers with which the lists of
//! the library declare the node of their piece and its rule
//! ([`marker`](flm_core::stdlib::backends::pieces::marker)) are not
//! mirrored: an extension composes the node of its piece from parts and
//! writes the lowering rule of its piece element itself.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use flm_core::model::names::Name;
use flm_core::stdlib::backends::pieces as core_pieces;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::adapter::stage::{tree_id_of, tree_of};
use crate::api::core::registry::{FeatureBuilder, FlmRegistry};
use crate::api::core::run::{StageCx, Trees};
use crate::api::lang::mint::ArgDef;
use crate::api::stdlib::backends::lowering::LoweredTrees;
use crate::api::techy::node::Tree;
use crate::runtime::ExtError;
use crate::sealed::{Sealed, Token};

/// Mirrors [`SLOT`](flm_core::stdlib::backends::pieces::SLOT): the service
/// slot of the piece declarations, `flm.pieces`, which takes a declaration
/// `{ name, place, default_on?, docs? }`. Nothing differs.
pub const SLOT: &str = core_pieces::SLOT;

/// Mirrors [`TREES`](flm_core::stdlib::backends::pieces::TREES): the table
/// `flm.pieces.trees`, which the stage `flm.pieces.find-trees` writes: for
/// each tree of the run whose top level holds nodes of piece elements, the
/// names of the pieces of those nodes. What differs: the name alone; a stage
/// reads the table as its projection ([`PieceTrees`]).
pub const TREES: &str = core_pieces::TREES.name();

/// Mirrors [`PieceTrees`](flm_core::stdlib::backends::pieces::PieceTrees):
/// the value of the table [`TREES`], for each tree of the run whose top level
/// holds nodes of piece elements, the names of the pieces of those nodes, in
/// the order of the nodes.
///
/// What differs: a tree's identifier is its display text (`tree#2`), and a
/// piece's name a text. Across a binding its form is the table's projection,
/// a map from each tree's identifier to the list of the names of its pieces,
/// as [`StageCx::get`] answers it. Left out: `pieces_of`, which is the map's
/// entry for the tree, or none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PieceTrees {
    /// The names of the pieces of each tree, keyed by the tree's identifier.
    pub trees: BTreeMap<String, Vec<String>>,
}

impl PieceTrees {
    /// The table as `flm-core` holds it; an identifier that names no tree is
    /// left out, since no tree of the run holds it.
    fn to_core(&self) -> core_pieces::PieceTrees {
        let trees = self
            .trees
            .iter()
            .filter_map(|(id, names)| Some((tree_id_of(id)?, names.iter().map(|name| Name::from(name.as_str())).collect())))
            .collect();
        core_pieces::PieceTrees { trees }
    }
}

/// Mirrors [`pieces_of_tree`](flm_core::stdlib::backends::pieces::pieces_of_tree):
/// the names of the pieces whose nodes the top level of the tree `tree`
/// holds, its root and the root's children, in the order of the nodes; empty
/// for a tree without such a node. A node holds a piece when the name of its
/// element is the piece element of a piece that the registry `registry`
/// declares as a tree of the document. The function reads no table: a stage
/// that declares no read of [`TREES`] tells with it the pieces of a tree.
/// What differs: a piece's name is a text.
pub fn pieces_of_tree(registry: &dyn FlmRegistry, tree: &dyn Tree) -> Vec<String> {
    let tree = tree.shared(Token::new());
    core_pieces::pieces_of_tree(registry.core_registry(Token::new()), &tree).iter().map(ToString::to_string).collect()
}

/// Mirrors [`own_trees`](flm_core::stdlib::backends::pieces::own_trees):
/// the own trees of the pieces in the run of `cx`, the trees of `trees` that
/// the document lists in its own right rather than placing them at a use of
/// a command. What differs: the trees with their identifiers, in the order
/// of the identifiers, as the traversal [`Trees`] that
/// [`StageCx::trees`] answers.
pub fn own_trees(cx: &dyn StageCx, trees: &PieceTrees) -> Trees {
    let trees = trees.to_core();
    let mut own = Vec::new();
    cx.with_core(Token::new(), &mut |cx| {
        own = core_pieces::own_trees(cx, &trees)
            .into_iter()
            .filter_map(|id| Some((id.to_string(), tree_of(cx.frozen_tree(id)?))))
            .collect();
    });
    Trees::new(own)
}

/// Mirrors [`content_trees`](flm_core::stdlib::backends::pieces::content_trees):
/// the trees of the run of `cx` that make the document's content, in the
/// order of [`StageCx::trees`]: every tree of the run but the own trees of
/// the pieces ([`own_trees`]). A backend writes these trees as the
/// document's content. What differs: the trees with their identifiers, as
/// the traversal [`Trees`] that [`StageCx::trees`] answers.
pub fn content_trees(cx: &dyn StageCx, trees: &PieceTrees) -> Trees {
    let trees = trees.to_core();
    let mut content = Vec::new();
    cx.with_core(Token::new(), &mut |cx| {
        content = core_pieces::content_trees(cx, &trees)
            .into_iter()
            .filter_map(|id| Some((id.to_string(), tree_of(cx.frozen_tree(id)?))))
            .collect();
    });
    Trees::new(content)
}

/// Mirrors [`trees_placed_in_pieces`](flm_core::stdlib::backends::pieces::trees_placed_in_pieces):
/// the trees of the run of `cx` that belong to the output of a piece, the
/// trees that the lowered own trees of the pieces ([`own_trees`]) place,
/// directly or through other placed trees, read from the backend's lowered
/// trees `lowered`. A backend writes such a tree inside the piece whose own
/// tree places it, and not among the trees of the content; when the render
/// leaves the piece out, nowhere. What differs: the trees with their
/// identifiers, in the order of the identifiers, as the traversal [`Trees`]
/// that [`StageCx::trees`] answers.
pub fn trees_placed_in_pieces(cx: &dyn StageCx, trees: &PieceTrees, lowered: &dyn LoweredTrees) -> Trees {
    let trees = trees.to_core();
    let lowered = lowered.core_lowered(Token::new());
    let mut placed = Vec::new();
    cx.with_core(Token::new(), &mut |cx| {
        placed = core_pieces::trees_placed_in_pieces(cx, &trees, lowered)
            .into_iter()
            .filter_map(|id| Some((id.to_string(), tree_of(cx.frozen_tree(id)?))))
            .collect();
    });
    Trees::new(placed)
}

/// Mirrors [`content_trees_outside_pieces`](flm_core::stdlib::backends::pieces::content_trees_outside_pieces):
/// the trees of the run of `cx` that a backend writes as the document's
/// content, in the order of [`StageCx::trees`]: the trees of
/// [`content_trees`] but those that belong to the output of a piece
/// ([`trees_placed_in_pieces`]), read from the backend's lowered trees
/// `lowered`. A backend takes the trees of its content from this function,
/// whether it writes the pieces or not: a tree that the own tree of a piece
/// places is written inside that piece, and nowhere when the piece is not
/// written. What differs: the trees with their identifiers, as the traversal
/// [`Trees`] that [`StageCx::trees`] returns.
pub fn content_trees_outside_pieces(cx: &dyn StageCx, trees: &PieceTrees, lowered: &dyn LoweredTrees) -> Trees {
    let trees = trees.to_core();
    let lowered = lowered.core_lowered(Token::new());
    let mut content = Vec::new();
    cx.with_core(Token::new(), &mut |cx| {
        content = core_pieces::content_trees_outside_pieces(cx, &trees, lowered)
            .into_iter()
            .filter_map(|id| Some((id.to_string(), tree_of(cx.frozen_tree(id)?))))
            .collect();
    });
    Trees::new(content)
}

/// Mirrors [`PieceCommand`](flm_core::stdlib::backends::pieces::PieceCommand):
/// what a feature gives to declare a command that places pieces with
/// [`piece_command`], the command's element, its name, its arguments, the
/// object that says which pieces a use shows, and a description.
///
/// What differs: an opaque value, made with [`PieceCommand::new`]; no
/// function reads a use. The record of a use is the plain text of each
/// argument, which [`ShowsPieces::shows`] receives.
#[derive(Clone)]
pub struct PieceCommand {
    /// The name of the command's element.
    pub(crate) element: String,
    /// The name of the command, without the backslash.
    pub(crate) command: String,
    /// The arguments, in the order in which they are written.
    pub(crate) args: Vec<ArgDef>,
    /// The object that says which pieces a use shows.
    pub(crate) shows: Arc<dyn ShowsPieces>,
    /// The description of the command and of its element.
    pub(crate) docs: String,
}

impl PieceCommand {
    /// Mirrors [`PieceCommand::new`](flm_core::stdlib::backends::pieces::PieceCommand::new):
    /// the declaration of the command `command`, written without the
    /// backslash, of the element `element`, with the arguments `args`, in the
    /// order in which they are written, and no description. The assembly
    /// stage of the `pieces` feature calls `shows` once for each use.
    ///
    /// What differs: no function reads a use; `shows` is the extension API's
    /// [`ShowsPieces`], which receives the plain text of each argument.
    pub fn new(element: impl Into<String>, command: impl Into<String>, args: Vec<ArgDef>, shows: Arc<dyn ShowsPieces>) -> PieceCommand {
        PieceCommand { element: element.into(), command: command.into(), args, shows, docs: String::new() }
    }

    /// Mirrors [`PieceCommand::docs`](flm_core::stdlib::backends::pieces::PieceCommand::docs):
    /// sets the description of the command and of its element, and returns
    /// the declaration.
    pub fn docs(mut self, docs: impl Into<String>) -> PieceCommand {
        self.docs = docs.into();
        self
    }
}

impl fmt::Debug for PieceCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PieceCommand").field("element", &self.element).field("command", &self.command).finish_non_exhaustive()
    }
}

/// No `flm-core` counterpart: the object of a command that places pieces,
/// which says which pieces a use of the command shows and reports the faults
/// of the arguments of the use; `flm-core` takes a closure of the same three
/// arguments ([`PieceCommand::new`](flm_core::stdlib::backends::pieces::PieceCommand::new)).
///
/// An `Err` of [`shows`](ShowsPieces::shows) is the handler's failure: the
/// adapter reports the Error `flm.ext.handler-failed`, whose message names the
/// command, at the use, and the use shows no piece. The Errors that the
/// handler reported before failing stay reported.
pub trait ShowsPieces: Send + Sync {
    /// Gives, through `piece_use`, the pieces that one use of the command
    /// shows, in order ([`PieceUse::show`]), and reports each fault of the
    /// arguments of the use ([`PieceUse::error`]). `record` is the plain text
    /// of each argument, in the order in which the command declares its
    /// arguments; `None` for an optional argument that the use does not give.
    /// `registry` is the registry with which the document is made. The two
    /// façades share the call's lifetime `'c`.
    ///
    /// # Errors
    ///
    /// The handler's failure; see the trait's documentation for what follows.
    fn shows<'c>(&self, record: Vec<Option<String>>, registry: &'c dyn FlmRegistry, piece_use: &'c mut dyn PieceUse) -> Result<(), ExtError>;
}

/// Mirrors [`PieceUse`](flm_core::stdlib::backends::pieces::PieceUse): one
/// use of a command that places pieces, as the object of the command
/// ([`ShowsPieces`]) receives it. The assembly stage of the `pieces` feature
/// places at the use the pieces shown, once the handler returns.
///
/// The trait is sealed: the adapter alone implements it.
pub trait PieceUse: Sealed {
    /// Mirrors [`PieceUse::show`](flm_core::stdlib::backends::pieces::PieceUse::show):
    /// shows the piece `piece` at the use, after the pieces of the earlier
    /// calls; `piece` is the name of a piece that is a tree of the document.
    /// `written` is the text by which the author names the piece in this
    /// command, which the stage quotes when it reports the piece shown
    /// again; `None` for a command that has no argument that names a piece.
    fn show(&mut self, piece: &str, written: Option<String>);

    /// Mirrors [`PieceUse::error`](flm_core::stdlib::backends::pieces::PieceUse::error):
    /// reports an Error at the use, a fault of its arguments that the
    /// command's feature finds. What differs: the condition is data, its
    /// identifier `id` (one of the extension's own), its message `message`
    /// and its data `data`, where `flm-core` takes a typed condition.
    ///
    /// # Errors
    ///
    /// The data cannot cross ([`ExtError::Value`]); nothing is reported
    /// then.
    fn error(&mut self, id: &str, message: &str, data: Value) -> Result<(), ExtError>;
}

/// Mirrors [`piece_command`](flm_core::stdlib::backends::pieces::piece_command):
/// declares, for the feature that `b` builds, the command of `command`,
/// which places at each use the pieces that the use shows. The function makes
/// two peer contributions, the command's entry in the service slot of the
/// commands of the `pieces` feature and the placing command, with its element
/// and its lowering rule; a registry without the `pieces` feature drops the
/// first and does not declare the command.
///
/// What differs: the name of the element must begin with the extension's
/// stem and a dot, as every element's name.
///
/// # Errors
///
/// The name of the element does not begin with the extension's stem and a
/// dot ([`ExtError::NameOutsideExtension`]), or the builder refuses a
/// contribution ([`ExtError::Core`]).
pub fn piece_command(b: &mut dyn FeatureBuilder, command: PieceCommand) -> Result<(), ExtError> {
    b.declare_piece_command(Token::new(), command)
}

fn _object_safe(_: &dyn ShowsPieces, _: &dyn PieceUse) {}
