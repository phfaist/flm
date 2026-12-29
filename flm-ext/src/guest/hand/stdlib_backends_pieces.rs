//! The handler trait of `flm:stdlib/backends/pieces` ([`ShowsPieces`]) and
//! the record-and-lend constructor `PieceCommand::new`, the twin of the
//! prelude's fragment `stdlib-backends-pieces.js`: it records the object of
//! the command under the command's name and lends it, in every run of
//! `register`. The command's arguments are the guest's [`ArgDef`]s.

use std::sync::Arc;

#[cfg(feature = "native")]
use crate::adapter::typed::FromApi;
#[cfg(not(feature = "native"))]
use crate::adapter::values::{handle_to_value, JsonForm};
#[cfg(feature = "native")]
use crate::api;
#[cfg(feature = "native")]
use crate::binding::natives::{self, Act};
use crate::guest::abi;
#[cfg(not(feature = "native"))]
use crate::guest::abi::ToArg;
use crate::guest::core::registry::FlmRegistry;
use crate::guest::hand::lang_mint::ArgDef;
#[cfg(feature = "native")]
use crate::guest::hand::lang_mint::args_to_core;
use crate::guest::registry;
use crate::guest::stdlib::backends::pieces::{PieceCommand, PieceUse};
use crate::runtime::ExtError;

/// Mirrors [`ShowsPieces`](crate::api::stdlib::backends::pieces::ShowsPieces):
/// the object of a command that places pieces.
pub trait ShowsPieces: Send + Sync {
    /// Mirrors [`ShowsPieces::shows`](crate::api::stdlib::backends::pieces::ShowsPieces::shows):
    /// gives, through `piece_use`, the pieces that one use of the command
    /// shows, and reports each fault of the arguments of the use; `record` is
    /// the plain text of each argument.
    ///
    /// # Errors
    ///
    /// What the handler answers.
    fn shows(&self, record: Vec<Option<String>>, registry: &FlmRegistry, piece_use: &mut PieceUse) -> Result<(), ExtError>;
}

impl PieceCommand {
    /// Mirrors [`PieceCommand::new`](crate::api::stdlib::backends::pieces::PieceCommand::new):
    /// the declaration of the command `command`, written without the
    /// backslash, of the element `element`, with the arguments `args` and no
    /// description. The object `shows` is recorded under `command`, so that
    /// the instance of the thread that makes the document finds it again,
    /// and lent; the declaration is made while a feature's `register` runs.
    ///
    /// # Errors
    ///
    /// No `register` runs ([`ExtError::Handler`]), or the host's refusal.
    pub fn new(
        element: impl Into<String>,
        command: impl Into<String>,
        args: Vec<ArgDef>,
        shows: Arc<dyn ShowsPieces>,
    ) -> Result<PieceCommand, ExtError> {
        const METHOD: &str = "PieceCommand::new";
        let element = element.into();
        let command = command.into();
        registry::record_shows(&command, shows)?;
        #[cfg(not(feature = "native"))]
        {
            let lent = registry::lend_shows(&command)?;
            let args = vec![ToArg::arg(element.as_str()), ToArg::arg(command.as_str()), ToArg::arg(args.as_slice()), handle_to_value(lent)];
            JsonForm::from_value(&abi::call_module("stdlib/backends/pieces", METHOD, args)?)
        }
        #[cfg(feature = "native")]
        {
            abi::in_frame(Act::ShowsPieces(&command), METHOD, |view| {
                let shows = natives::lend_shows_pieces(view, command.clone());
                let declared = api::stdlib::backends::pieces::PieceCommand::new(element, command.clone(), args_to_core(&args), shows);
                FromApi::from_api(declared, view.table)
            })
        }
    }
}
