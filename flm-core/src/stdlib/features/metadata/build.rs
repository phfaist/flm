//! What the stages of the [`metadata`](super) feature share to build the content of a piece,
//! and the diagnostic [`MetadataFailed`] reported when a part of the metadata cannot be read
//! or built.

use std::sync::Arc;

use techy::core::node::NodeRef;
use techy::error::{Diagnostic, DiagnosticInfo};

use crate::core::data::store::StageOut;
use crate::core::registry::FlmRegistry;
use crate::lang::copy::ValuePiece;
use crate::lang::mint::FlmSynthesizedSpec;
use crate::lang::{nowhere, Flm, FlmOrigin};

use super::parse::NO_PLACE_LABEL;

/// Returns the synthesized specification of the element `name`, which this
/// feature registers.
pub(super) fn spec(registry: &FlmRegistry, name: &str) -> Result<Arc<FlmSynthesizedSpec>, String> {
    match registry.element_value(name) {
        Ok(Some(element)) => Ok(Arc::new(FlmSynthesizedSpec::new(Arc::clone(element)))),
        Ok(None) => Err(format!("no element `{name}` is registered")),
        Err(error) => Err(error.to_string()),
    }
}

/// Returns the body of a node holding `nodes`, the content of a parsed text.
pub(super) fn body<'n, 't>(nodes: &'n [NodeRef<'t, Flm>]) -> Vec<ValuePiece<'n, 't>> {
    nodes.iter().copied().map(ValuePiece::Node).collect()
}

/// Reports that `what` (a piece, `the metadata`, or one text of the metadata) could not be
/// read or built, as the Error [`MetadataFailed`].
pub(super) fn failed(out: &mut StageOut<'_>, what: &str, detail: String) {
    out.diags.push(Diagnostic::error(
        MetadataFailed { what: what.to_string(), detail },
        nowhere(FlmOrigin::synthetic(NO_PLACE_LABEL)),
    ));
}

/// Condition `flm.metadata.failed`, an Error: a part of the metadata could not be
/// parsed or built, because its content nests too deeply or because of a fault
/// in the program. Recovery: a text that cannot be parsed has no parsed tree, and
/// is left out of the piece that shows it (in the authors, the affiliation or the
/// note, or the author whose name it is); a piece that cannot be built holds no
/// content.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(id = "flm.metadata.failed", message = "Failed to read {what}: {detail}")]
pub struct MetadataFailed {
    /// The part: `the metadata`, a piece (`the piece ‘flm.metadata.title’`), or one text of
    /// the metadata (`the metadata text ‘author.0.name’`).
    pub what: String,
    /// Why the part could not be read.
    pub detail: String,
}
