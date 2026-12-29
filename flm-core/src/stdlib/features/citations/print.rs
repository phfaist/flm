//! The command `\printbibliography` ([`PRINT_COMMAND`]), with which an author
//! places the list of cited works in the document's content.
//!
//! The command exists where the setting
//! [`print_command`](super::CitationsConfig::print_command) is on, in a
//! registry that has the `pieces` feature. It is a command that places pieces
//! ([`piece_command`]): a use shows the bibliography ([`BIBLIOGRAPHY`]), and
//! the assembly stage of the `pieces` feature places the tree of its list
//! marker at the use (see [`crate::stdlib::backends::pieces`]).

use crate::core::registry::{BuildError, FeatureBuilder, FlmRegistry};
use crate::stdlib::backends::pieces::{piece_command, PieceCommand, PieceUse};

use super::bibliography::BIBLIOGRAPHY;
use super::config::CitationPlacement;

/// The command `printbibliography`, written `\printbibliography`, with which
/// an author places the list of cited works in the document's content: a
/// command of the language only where the setting
/// [`print_command`](super::CitationsConfig::print_command) is on, in a
/// registry that has the `pieces` feature. It takes no argument.
///
/// - The use shows the whole list of the document, the works cited after it
///   included. It is written there, as part of the document's content, and
///   nowhere else: no backend places it after the content, and a template
///   does not place it, since the list is then among neither the pieces of
///   the render nor the regions of the HTML page.
/// - Under the in-place placement
///   ([`CitationPlacement::InPlace`]), there is no list: the use shows
///   nothing and reports nothing.
/// - A second use is reported
///   ([`PieceShownTwice`](crate::stdlib::backends::pieces::PieceShownTwice)),
///   and shows nothing.
/// - The recomposed LaTeX writes nothing at the use: LaTeX writes its own list
///   of cited works.
pub const PRINT_COMMAND: &str = "printbibliography";

/// The name of the element of the command `\printbibliography`
/// ([`PRINT_COMMAND`]), `flm.citations.print`.
pub const PRINT: &str = "flm.citations.print";

/// Declares the command `\printbibliography` for the feature that `b`
/// registers (see [`PRINT_COMMAND`]): its element [`PRINT`], with no
/// argument, and the function that gives, for each use, the list that the use
/// shows: the bibliography under the listed placement, nothing under the
/// in-place placement.
pub(super) fn declare_print_command(
    b: &mut FeatureBuilder<'_>,
    placement: CitationPlacement,
) -> Result<(), BuildError> {
    let shows = move |_: &(), _: &FlmRegistry, piece_use: &mut PieceUse<'_>| {
        if placement == CitationPlacement::Listed {
            piece_use.show(BIBLIOGRAPHY, None);
        }
    };
    let command = PieceCommand::new(PRINT, PRINT_COMMAND, Vec::new(), |_| (), shows).docs(
        "Shows here the list of cited works: the whole list of the document, the works cited \
         after this point included. A list shown here is written nowhere else.",
    );
    piece_command(b, command)
}
