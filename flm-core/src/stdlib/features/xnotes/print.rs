//! The command `\printxnotes` ([`PRINT_COMMAND`]), with which an author
//! places the lists of xnotes in the document's content.
//!
//! The command exists where the setting
//! [`print_command`](super::XnotesConfig::print_command) is on, in a registry
//! that has the `pieces` feature. It is a command that places pieces
//! ([`piece_command`]): each use shows the lists of the xnote kinds it names,
//! and the assembly stage of the `pieces` feature places their trees at the
//! use (see [`crate::stdlib::backends::pieces`]).

use techy::core::node::NodeRef;
use techy::extract::KeyValsArgument;

use crate::core::registry::{BuildError, FeatureBuilder, FlmRegistry};
use crate::lang::mint::{key_vals_argument, ArgDef, ArgStdKind};
use crate::lang::text::plain_text_of;
use crate::lang::Flm;
use crate::stdlib::backends::pieces::{piece_command, PieceCommand, PieceUse};

use super::config::{XnoteKind, XnotePlacement};
use super::diagnostics::UnknownKind;
use super::{piece_name, KINDS_SLOT, PRINT, PRINT_COMMAND, PRINT_KINDS_ARG};

/// Declares the command `\printxnotes` for the feature that `b` registers
/// (see [`PRINT_COMMAND`]): its element [`PRINT`], its optional argument
/// [`PRINT_KINDS_ARG`], and the function that gives, for each use, the lists
/// that the use shows.
pub(super) fn declare_print_command(b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
    let command = PieceCommand::new(
        PRINT,
        PRINT_COMMAND,
        vec![ArgDef::named(PRINT_KINDS_ARG, ArgStdKind::CommaList { optional: true, chars: false })
            .docs("The names of the kinds of notes whose lists are shown, separated by commas.")],
        written_kinds,
        shows,
    )
    .docs(
        "Shows here the lists of notes: the list of every kind of notes that has one, in the \
         order of the kinds, or the lists of the kinds that the optional argument names, \
         separated by commas, in that order. A list shown here is written nowhere else.",
    );
    piece_command(b, command)
}

/// The record of a use of `\printxnotes`: the names in its optional argument,
/// a comma-separated list, in the order written, or `None` for a use without
/// it. Each name is the plain text of an item, trimmed of its spaces; an item
/// whose text is empty is no name.
fn written_kinds(node: &NodeRef<'_, Flm>) -> Option<Vec<String>> {
    let Ok(Some(KeyValsArgument::List(list))) = key_vals_argument(node, PRINT_KINDS_ARG) else {
        return None;
    };
    let names = list.iter().map(|item| plain_text_of(item.key_nodes().iter()).trim().to_string());
    Some(names.filter(|name| !name.is_empty()).collect())
}

/// Gives the lists that one use of `\printxnotes` shows: with no argument,
/// the list of every xnote kind that has one, in the order of the kinds;
/// otherwise the lists of the kinds that the argument names, in the order
/// written ([`written_kinds`]).
///
/// A name that is not the name of an xnote kind is reported
/// ([`UnknownKind`]). A kind shown in place ([`XnotePlacement::InPlace`]) has
/// no list: its name shows nothing and is not reported.
fn shows(written: &Option<Vec<String>>, registry: &FlmRegistry, piece_use: &mut PieceUse<'_>) {
    let kinds: Vec<&XnoteKind> = registry.services().services_named::<XnoteKind>(KINDS_SLOT).collect();
    let Some(written) = written else {
        for kind in kinds.iter().filter(|kind| kind.placement == XnotePlacement::List) {
            piece_use.show(piece_name(kind.name.as_str()), Some(kind.name.to_string()));
        }
        return;
    };
    for name in written {
        match kinds.iter().find(|kind| kind.name.as_str() == name.as_str()) {
            Some(kind) if kind.placement == XnotePlacement::List => {
                piece_use.show(piece_name(name), Some(name.clone()));
            }
            Some(_) => {}
            None => piece_use.error(UnknownKind {
                command: PRINT_COMMAND.to_string(),
                name: name.clone(),
                kinds: kinds.iter().map(|kind| kind.name.as_str()).collect::<Vec<_>>().join("’, ‘"),
            }),
        }
    }
}
