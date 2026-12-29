//! This module defines the diagnostic conditions that the pieces stage of a
//! backend ([`PiecesStage`](super::PiecesStage)) reports, and those that the
//! assembly stage of the `pieces` feature reports when it adds the trees of
//! the pieces to a document ([`super::trees`]).

use std::fmt;

use techy::error::DiagnosticInfo;

/// The warning that is reported when a piece listed in the setting `include` or
/// `exclude` of the `pieces` feature is not defined in any feature (id
/// `flm.pieces.unknown-piece`).
///
/// The settings `include` and `exclude` are the fields of
/// [`PiecesRenderOptions`](super::PiecesRenderOptions). They accept the names
/// of the pieces declared in the registry
/// ([`declared_pieces`](super::declared_pieces)), as in
/// `pieces.include=[flm.toc]`.
///
/// Reported by the pieces stage of each backend when it runs. The unknown name
/// is ignored, and the output is the same as without it.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.pieces.unknown-piece",
    message = "Unknown piece ‘{piece}’ in setting ‘pieces.include’ or \
               ‘pieces.exclude’"
)]
pub struct UnknownPiece {
    /// The piece name, as written in the setting.
    pub piece: String,
}

/// The error that is reported when a piece cannot be rendered for a backend
/// (id `flm.pieces.lowering-failed`).
///
/// The pieces stage of a backend renders a piece in two steps. First, it
/// brings the content of the piece up to date ([value
/// catch-up](crate::guide::concepts_overview#value-catch-up)). Then, it lowers
/// the content with the lowering rules selected for the backend. Either step
/// can fail. For instance, no label may be defined in the content of a piece.
/// If a label is defined there, the first step fails.
///
/// Reported by the pieces stage of the backend when it runs, once for each
/// piece that fails. The piece is left out of the output of this backend, and
/// the rest of the document is written. The diagnostics that describe the
/// cause of the failure, if any, are reported as well.
///
/// The rule of a marker ([`MarkerRule`](super::MarkerRule)), the node of a
/// piece that is a tree of the document whose content a stage writes into a
/// table, reports it too, where the marker is lowered, when the content of
/// that table cannot be brought up to date: the marker then writes nothing of
/// that content.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.pieces.lowering-failed",
    message = "Failed to render piece ‘{piece}’ for backend \
               ‘{backend}’: {detail}"
)]
pub struct PieceLoweringFailed {
    /// The name of the piece.
    pub piece: String,
    /// The name of the backend.
    pub backend: String,
    /// A description of the cause of the failure.
    pub detail: String,
}

/// The error that is reported when a use of a command shows a piece that an
/// earlier use, or the same use, already shows (id `flm.pieces.shown-twice`).
///
/// A command declared with [`piece_command`](super::piece_command) places the
/// pieces that a use shows at the use. A piece is shown once in a document.
/// The feature of the command reports the faults of the arguments of a use;
/// this error is the one fault that only the assembly stage of the `pieces`
/// feature detects, across the uses of every command.
///
/// Reported by the assembly stage of the `pieces` feature
/// ([`ADD_TREES`](super::ADD_TREES)) when the document is made, at the use,
/// once for each piece shown again. The use shows its other pieces.
///
/// The message quotes the text by which the author names the piece in the
/// command ([`written`](Self::written)) and the command; when `written` is
/// `None`, it quotes the command alone.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(id = "flm.pieces.shown-twice")]
pub struct PieceShownTwice {
    /// The name of the command, as written, without the backslash.
    pub command: String,
    /// The name of the piece.
    pub piece: String,
    /// The text by which the author names the piece in the command
    /// ([`PieceUse::show`](super::PieceUse::show)), or `None` for a command
    /// with no argument that names a piece.
    pub written: Option<String>,
}

impl fmt::Display for PieceShownTwice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.written {
            Some(written) => {
                write!(f, "Duplicate ‘{written}’ in ‘\\{}’ (may be shown only once)", self.command)
            }
            None => write!(f, "Duplicate ‘\\{}’ (may be used only once)", self.command),
        }
    }
}

/// The error that is reported when the function of a command that places
/// pieces shows a name that is not the name of a piece that is a tree of the
/// document (id `flm.pieces.invalid-piece`).
///
/// A command declared with [`piece_command`](super::piece_command) shows
/// pieces that are trees of the document
/// ([`PieceForm::Tree`](crate::core::piece::PieceForm::Tree)). The feature of
/// the command checks the names that an author writes in a use, reports with
/// a condition of its own each name that the command does not accept, and
/// shows only pieces that are trees of the document
/// ([`PieceUse::show`](super::PieceUse::show)). A faulty feature, not an
/// author, therefore causes this error.
///
/// Reported by the assembly stage of the `pieces` feature
/// ([`ADD_TREES`](super::ADD_TREES)) when the document is made, at the use,
/// once for each such name. The use shows its other pieces.
///
/// The message lists the pieces that a command may show; when the registry
/// declares no piece that is a tree of the document, it lists none.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(id = "flm.pieces.invalid-piece")]
pub struct InvalidPiece {
    /// The name of the command, as written, without the backslash.
    pub command: String,
    /// The name that the function of the command shows.
    pub piece: String,
    /// The names of the pieces that a command may show, in the order of
    /// their declarations, joined by `’, ‘`; empty when the registry declares
    /// no piece that is a tree of the document.
    pub valid: String,
}

impl fmt::Display for InvalidPiece {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Misconfigured command ‘\\{}’: invalid piece ‘{}’", self.command, self.piece)?;
        if !self.valid.is_empty() {
            write!(f, " (valid pieces: ‘{}’)", self.valid)?;
        }
        Ok(())
    }
}

/// The error that is reported when the node of a piece that is a tree of the
/// document has no node of the piece element at its top level (id
/// `flm.pieces.missing-node`).
///
/// The function that builds the node of such a piece
/// ([`BuildPieceNode`](crate::core::piece::BuildPieceNode)) returns a tree
/// whose top level holds one node of the piece element. Only a faulty feature
/// returns another tree.
///
/// Reported by the assembly stage of the `pieces` feature
/// ([`ADD_TREES`](super::ADD_TREES)) when the document is made, at the root
/// of the tree. The document holds no node of the piece.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.pieces.missing-node",
    message = "Misconfigured piece ‘{piece}’: missing node of piece element ‘{element}’"
)]
pub struct PieceNodeMissing {
    /// The name of the piece.
    pub piece: String,
    /// The name of the piece element.
    pub element: String,
}

/// The error that is reported when the marker of a piece cannot be built (id
/// `flm.pieces.node-failed`).
///
/// A feature that declares a piece whose node is a marker with
/// [`declare_marker`](super::declare_marker) gives the name of the marker
/// element, and the function that builds the piece's node builds the marker
/// ([`marker_node`](super::marker_node)). The marker fails to be built only
/// on a fault of the program: the marker element is not an element of the
/// registry, its own content cannot be built, or the tree cannot be built.
///
/// Reported by the assembly stage of the `pieces` feature
/// ([`ADD_TREES`](super::ADD_TREES)) when the document is made, at no
/// position in the document. The document holds no node of the piece.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.pieces.node-failed",
    message = "Failed to build the node of piece ‘{piece}’: {detail}"
)]
pub struct PieceNodeFailed {
    /// The name of the piece.
    pub piece: String,
    /// A description of the cause of the failure.
    pub detail: String,
}

/// The error that is reported when the nodes of the pieces that a use of a
/// command shows cannot be joined into one tree (id
/// `flm.pieces.placing-failed`).
///
/// A use that shows several pieces places one tree, which holds a copy of the
/// node of each piece. A document causes this error only when a node is
/// nested too deeply to be copied (see [the recursion
/// guard](crate::lang::guard)). Any other cause is a fault of the program.
///
/// Reported by the assembly stage of the `pieces` feature
/// ([`ADD_TREES`](super::ADD_TREES)) when the document is made, at the use.
/// The use places nothing.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.pieces.placing-failed",
    message = "Failed to place the pieces of ‘\\{command}’: {detail}"
)]
pub struct PiecePlacingFailed {
    /// The name of the command, as written, without the backslash.
    pub command: String,
    /// A description of the cause of the failure.
    pub detail: String,
}
