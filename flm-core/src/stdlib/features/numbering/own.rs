//! The number of a lowering rule's own node: [`own_number`], the decision it
//! makes ([`OwnNumber`]), and the condition it reports
//! ([`OutsideDocument`]).

use techy::core::node::NodeRef;
use techy::error::DiagnosticInfo;

use crate::core::data::store::AccessError;
use crate::core::lowering::Lowerer;
use crate::lang::Flm;
use crate::model::aspects::PointId;

use super::table::COUNTERS;

/// The error that is reported when a numbered construct is written in
/// content that is not part of the document, so that it has no number
/// (condition id `flm.numbering.outside-document`).
///
/// Numbers are assigned by the numbering stage over the trees of the
/// document. A numbered construct in a [synthesized
/// value](crate::guide::concepts_overview#synthesized-values) that copies no
/// construct of the document (for instance an equation written in the title
/// of the document's metadata) is not counted. Content of the document copied
/// to be shown again is not concerned: it shows the number of what it copies.
///
/// Reported once for each such reference point, at its node, and the
/// construct is written without a number. A lowering rule that writes the
/// number of its own node asks with [`own_number`], which reports it. A
/// function given the counter table as a value, such as
/// [`math::frame::line_frames`](crate::stdlib::features::math::frame::line_frames),
/// makes the same decision with
/// [`Counters::resolve_own`](super::Counters::resolve_own) and hands the
/// condition to its caller to report (the equation rule reports the
/// condition of each of its lines).
///
/// The recomposed LaTeX writes such a construct as its LaTeX command or
/// environment, and reports nothing: its rules leave the numbering to LaTeX
/// and read no number of FLM.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.numbering.outside-document",
    message = "Numbered ‘{kind}’ may not appear here (numbers may only appear in document text)"
)]
pub struct OutsideDocument {
    /// The reference kind of the point, such as `equation` or `theorem`
    /// ([`RefPoint::kind`](crate::model::aspects::RefPoint::kind)).
    pub kind: String,
}

/// Which number a node shows as its own for one of its reference points, as
/// [`Counters::resolve_own`](super::Counters::resolve_own) decides it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnNumber {
    /// The number is the one the counter table holds for this point, if any:
    /// the node's own point, or, for a node of content copied to be shown
    /// again, the point of the document it copies.
    Point(PointId),
    /// No number is written and nothing is reported: a point of a value
    /// that is not numbered, or a copy of a place at which several points
    /// of the document are written.
    Nothing,
    /// No number is written, and the condition is reported: a numbered point
    /// of a value that copies no point of the document.
    Outside(OutsideDocument),
}

/// The point whose number the lowering rule's node `node` shows as its own
/// for its reference point `point`, for the rule to pass to the method of the
/// counter table ([`COUNTERS`]) that writes the number
/// ([`Counters::format`](super::Counters::format),
/// [`Counters::format_in_style`](super::Counters::format_in_style)) or reads
/// the record ([`Counters::record`](super::Counters::record),
/// [`Counters::lookup`](super::Counters::lookup)).
///
/// It answers what [`Counters::resolve_own`](super::Counters::resolve_own)
/// decides: the node's own point for a node of the document; the point of
/// the document a copy copies; and `None` where no number is written. A
/// numbered point of a [synthesized
/// value](crate::guide::concepts_overview#synthesized-values) that copies no
/// point of the document is reported as [`OutsideDocument`] at `node`, and
/// the rule writes the node without a number. It also answers `None`,
/// reporting nothing, where no stage of the plan computes the counter table
/// (a registry without this feature).
///
/// This is the way in which a rule asks for the number of its own node. A
/// function given the counter table as a value, such as
/// [`math::frame::line_frames`](crate::stdlib::features::math::frame::line_frames)
/// for the equation rule, makes the same decision with
/// [`Counters::resolve_own`](super::Counters::resolve_own) and hands the
/// condition to its caller to report. A rule that shows the number of
/// another node (a reference, an entry of a table of contents) asks by that
/// node's point alone.
///
/// The rule declares [`COUNTERS`] as an optional read
/// ([`LoweringDecl::reads_opt`](crate::core::lowering::LoweringDecl::reads_opt)).
///
/// # Errors
///
/// [`AccessError`] when the rule did not declare its read of [`COUNTERS`].
pub fn own_number(
    lw: &mut dyn Lowerer,
    node: &NodeRef<'_, Flm>,
    point: PointId,
) -> Result<Option<PointId>, AccessError> {
    let Some(counters) = lw.get(COUNTERS)? else { return Ok(None) };
    match counters.resolve_own(point, node) {
        OwnNumber::Point(point) => Ok(Some(point)),
        OwnNumber::Nothing => Ok(None),
        OwnNumber::Outside(condition) => {
            lw.error(condition, node.span().clone());
            Ok(None)
        }
    }
}
