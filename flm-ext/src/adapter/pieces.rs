//! The pieces that are trees of the document, as an extension declares them:
//! `ExtPieceNode`, `flm-core`'s object that builds a piece's node over the
//! extension API's [`BuildPieceNode`]; the contribution of an extension's
//! [`PieceDecl`] to the service slot `flm.pieces` (`contribute_piece`); and
//! the declaration of an extension's command that places pieces
//! (`declare_piece_command`), whose object
//! ([`ShowsPieces`](crate::api::stdlib::backends::pieces::ShowsPieces))
//! receives a `PieceUseFacade`.

use std::sync::Arc;

use flm_core::core::piece::{BuildPieceNode as CoreBuildPieceNode, PieceDecl as CorePieceDecl};
use flm_core::core::registry::{FeatureBuilder as CoreFeatureBuilder, FlmRegistry as CoreFlmRegistry};
use flm_core::lang::{Flm, FlmDiagnostic};
use flm_core::model::doc::Fragment as CoreFragment;
use flm_core::stdlib::backends::pieces::{piece_command, PieceCommand as CorePieceCommand, PieceUse as CorePieceUse};
use flm_core::techy::core::node::NodeRef;
use serde_json::Value;

use crate::adapter::assembly::{argument_texts, ArgumentTexts};
use crate::adapter::builder::{core_error, RegistryFacade};
use crate::adapter::diag::ExtCondition;
use crate::adapter::durable::DurableTable;
use crate::adapter::names::Owner;
use crate::adapter::services::How;
use crate::adapter::stage::nowhere;
use crate::api::core::piece::{BuildPieceNode, PieceDecl};
use crate::api::stdlib::backends::pieces::{PieceCommand, PieceUse};
use crate::runtime::ExtError;
use crate::sealed::Sealed;

/// `flm-core`'s object that builds the node of an extension's piece over the
/// extension's [`BuildPieceNode`]: what the contribution of a [`PieceDecl`]
/// holds. A failure of the handler is the diagnostic that `flm-core`'s
/// [`build`](CoreBuildPieceNode::build) returns, the Error
/// `flm.ext.handler-failed`, at an empty source of no origin.
pub(crate) struct ExtPieceNode {
    /// The piece's name, which the Error of a failure names.
    piece: String,
    /// The extension's object.
    node: Arc<dyn BuildPieceNode>,
    /// The durable table of the feature that declares the piece, which the
    /// registry lent to the object carries.
    durable: Arc<DurableTable>,
}

impl CoreBuildPieceNode for ExtPieceNode {
    fn build(&self, registry: &CoreFlmRegistry) -> Result<Arc<CoreFragment>, FlmDiagnostic> {
        let facade = RegistryFacade { registry, durable: Arc::clone(&self.durable) };
        self.node.build(&facade).map(|fragment| fragment.0).map_err(|error| {
            let handler = format!("Node builder of the piece ‘{}’", self.piece);
            FlmDiagnostic::error(ExtCondition::handler_failed(&error, &handler), nowhere())
        })
    }
}

/// Contributes the extension's piece `decl` for `owner` to the slot `slot`
/// (`flm.pieces`) through `b`, as `how` says, as `flm-core`'s
/// [`PieceDecl::tree`](flm_core::core::piece::PieceDecl::tree) over an
/// [`ExtPieceNode`].
///
/// # Errors
///
/// The piece's name or its piece element's does not begin with the
/// extension's stem and a dot ([`ExtError::NameOutsideExtension`]), or the
/// builder refuses the contribution ([`ExtError::Core`]).
pub(crate) fn contribute_piece(
    b: &mut CoreFeatureBuilder<'_>,
    owner: &Owner,
    slot: &str,
    decl: PieceDecl,
    how: How,
) -> Result<(), ExtError> {
    let PieceDecl { name, element, place, node, default_on, docs } = decl;
    owner.check("piece", &name)?;
    owner.check("element", &element)?;
    let node = Arc::new(ExtPieceNode { piece: name.clone(), node, durable: Arc::clone(&owner.durable) });
    let decl = Arc::new(CorePieceDecl::tree(name, element, place, node, docs).default_on(default_on));
    match how {
        How::Append => b.contribute_to(slot, decl),
        How::First => b.contribute_first_to(slot, decl),
        How::Peer => b.peer_slot(slot, decl),
    }
    .map_err(core_error)
}

/// Declares, for the feature that `b` builds, the extension's command that
/// places pieces `command` with `flm-core`'s
/// [`piece_command`](flm_core::stdlib::backends::pieces::piece_command): the
/// record of a use is the plain text of each argument, and the function of
/// the command calls the extension's
/// [`ShowsPieces`](crate::api::stdlib::backends::pieces::ShowsPieces) with it.
/// The pieces that
/// the object shows are shown once it returns `Ok`; a failure of the handler
/// is the Error `flm.ext.handler-failed` at the use, which then shows no
/// piece.
///
/// # Errors
///
/// The name of the element does not begin with the extension's stem and a
/// dot ([`ExtError::NameOutsideExtension`]), or the builder refuses a
/// contribution ([`ExtError::Core`]).
pub(crate) fn declare_piece_command(b: &mut CoreFeatureBuilder<'_>, owner: &Owner, command: PieceCommand) -> Result<(), ExtError> {
    let PieceCommand { element, command, args, shows, docs } = command;
    owner.check("element", &element)?;
    let count = args.len();
    let durable = Arc::clone(&owner.durable);
    let handler = format!("Piece command ‘\\{command}’");
    let read = move |node: &NodeRef<'_, Flm>| argument_texts(node, count);
    let show = move |texts: &ArgumentTexts, registry: &CoreFlmRegistry, piece_use: &mut CorePieceUse<'_>| {
        let registry = RegistryFacade { registry, durable: Arc::clone(&durable) };
        let mut facade = PieceUseFacade { piece_use: &mut *piece_use, shown: Vec::new() };
        let result = shows.shows(texts.0.clone(), &registry, &mut facade);
        let shown = facade.shown;
        match result {
            Ok(()) => {
                for (piece, written) in shown {
                    piece_use.show(piece, written);
                }
            }
            Err(error) => piece_use.error(ExtCondition::handler_failed(&error, &handler)),
        }
    };
    let core = CorePieceCommand::new(element, command, args, read, show).docs(docs);
    piece_command(b, core).map_err(core_error)
}

/// The extension API's [`PieceUse`] over `flm-core`'s use of a command that
/// places pieces: the Errors are reported at once, and the pieces shown are
/// kept for [`declare_piece_command`]'s function to show.
pub(crate) struct PieceUseFacade<'u, 'a> {
    piece_use: &'u mut CorePieceUse<'a>,
    shown: Vec<(String, Option<String>)>,
}

impl Sealed for PieceUseFacade<'_, '_> {}

impl PieceUse for PieceUseFacade<'_, '_> {
    fn show(&mut self, piece: &str, written: Option<String>) {
        self.shown.push((piece.to_string(), written));
    }

    fn error(&mut self, id: &str, message: &str, data: Value) -> Result<(), ExtError> {
        let condition = ExtCondition::new(id, message, data)?;
        self.piece_use.error(condition);
        Ok(())
    }
}
