//! Mirrors [`flm_core::stdlib::placing`]: the function through which a
//! feature declares a placing command, a command of the language whose node
//! places a tree of the document.
//!
//! A *site* is one use of a placing command in one of the author's trees.
//! When a document is made, the assembly stage whose declaration lists the
//! command receives its sites
//! ([`AssemblyCx::sites`](crate::api::core::assembly::AssemblyCx::sites)), and
//! may place a tree at each
//! ([`AssemblyOut::place`](crate::api::core::assembly::AssemblyOut::place)).
//! The feature registers that assembly stage itself
//! ([`FeatureBuilder::assembly_stage`]):
//! the registry refuses a placing command that no assembly stage lists.
//!
//! Left out: the items of [`flm_core::lang::placing`]. The specification of a
//! placing command ([`PlacingSpec`](flm_core::lang::placing::PlacingSpec)) is
//! what minting builds from the declaration that [`placing_command`] makes,
//! and a specification has no form across the boundary. The mark of a
//! placing node ([`PLACED_SLOT`](flm_core::lang::placing::PLACED_SLOT),
//! [`is_placing`](flm_core::lang::placing::is_placing),
//! [`is_placing_command`](flm_core::lang::placing::is_placing_command))
//! serves the library, which places the trees: a stage reads the trees of the
//! document in document order with
//! [`StageCx::walk`](crate::api::core::run::StageCx::walk), which enters a
//! placed tree at the node that places it, and the lowering rule of the
//! element of a placing command, which writes the placed tree where the
//! command stands, is the one that [`placing_command`] declares. The library
//! reports the conditions of that module.

use crate::api::core::registry::FeatureBuilder;
use crate::api::lang::mint::ArgDef;
use crate::runtime::ExtError;
use crate::sealed::Token;

/// Mirrors [`PlacingCommand`](flm_core::stdlib::placing::PlacingCommand):
/// what a feature gives to declare a placing command with
/// [`placing_command`], the name of the command's element, the name of the
/// command, its arguments and a description.
///
/// What differs: no function reads a use. The record of a use is the plain
/// text of each argument
/// ([`Site::record`](crate::api::core::assembly::Site::record)), which the
/// library reads when the document is made, before any rewrite.
///
/// Across a binding `{ element, command, args: [arg, …], docs? }`, each
/// argument as [`ArgDef`] writes it.
#[derive(Debug, Clone)]
pub struct PlacingCommand {
    /// The name of the command's element.
    pub element: String,
    /// The name of the command, without the backslash.
    pub command: String,
    /// The arguments, in the order in which they are written.
    pub args: Vec<ArgDef>,
    /// The description of the command and of its element.
    pub docs: String,
}

impl PlacingCommand {
    /// Mirrors [`PlacingCommand::new`](flm_core::stdlib::placing::PlacingCommand::new):
    /// the declaration of the placing command `command`, written without the
    /// backslash, of the element `element`, with the arguments `args` and no
    /// description. What differs: no function that reads a use.
    pub fn new(element: impl Into<String>, command: impl Into<String>, args: Vec<ArgDef>) -> PlacingCommand {
        PlacingCommand { element: element.into(), command: command.into(), args, docs: String::new() }
    }

    /// Mirrors [`PlacingCommand::docs`](flm_core::stdlib::placing::PlacingCommand::docs).
    pub fn docs(mut self, docs: impl Into<String>) -> PlacingCommand {
        self.docs = docs.into();
        self
    }
}

/// Mirrors [`placing_command`](flm_core::stdlib::placing::placing_command):
/// declares, for the feature that `b` builds, the placing command `command`:
/// its element, a block, the command, and the lowering rule of the element on
/// every backend, named `<element>.lower.default`, which writes the tree
/// placed at a use where the command stands.
///
/// What differs: the name of the element must begin with the extension's
/// stem and a dot, as every element's name.
///
/// # Errors
///
/// The name of the element does not begin with the extension's stem and a
/// dot ([`ExtError::NameOutsideExtension`]), or the builder refuses a
/// declaration ([`ExtError::Core`]). A placing command that no assembly stage
/// lists, or that two list, is reported when the registry is built.
pub fn placing_command(b: &mut dyn FeatureBuilder, command: PlacingCommand) -> Result<(), ExtError> {
    b.declare_placing_command(Token::new(), command)
}
