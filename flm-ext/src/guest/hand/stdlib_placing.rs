//! The guest's own type of `flm:stdlib/placing`: [`PlacingCommand`], whose
//! arguments are the guest's [`ArgDef`]s.

use serde_json::{json, Value};

use super::{get, object};
#[cfg(feature = "native")]
use crate::adapter::handles::CallTable;
#[cfg(feature = "native")]
use crate::adapter::typed::IntoApi;
use crate::adapter::values::JsonForm;
#[cfg(feature = "native")]
use crate::api;
use crate::guest::hand::lang_mint::ArgDef;
#[cfg(feature = "native")]
use crate::guest::hand::lang_mint::args_to_core;
use crate::runtime::ExtError;

/// Mirrors [`PlacingCommand`](crate::api::stdlib::placing::PlacingCommand):
/// what a feature gives to declare a placing command with
/// [`placing_command`](crate::guest::stdlib::placing::placing_command). The
/// guest's own: its arguments are the guest's [`ArgDef`]s.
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
    /// Mirrors [`PlacingCommand::new`](crate::api::stdlib::placing::PlacingCommand::new).
    pub fn new(element: impl Into<String>, command: impl Into<String>, args: Vec<ArgDef>) -> PlacingCommand {
        PlacingCommand { element: element.into(), command: command.into(), args, docs: String::new() }
    }

    /// Mirrors [`PlacingCommand::docs`](crate::api::stdlib::placing::PlacingCommand::docs).
    pub fn docs(mut self, docs: impl Into<String>) -> PlacingCommand {
        self.docs = docs.into();
        self
    }
}

/// `{"element", "command", "args", "docs"}`, the arguments a list; read by
/// the host's `placing_command_from_value`.
impl JsonForm for PlacingCommand {
    fn to_value(&self) -> Value {
        let args: Vec<Value> = self.args.iter().map(JsonForm::to_value).collect();
        json!({ "element": self.element, "command": self.command, "args": args, "docs": self.docs })
    }

    fn from_value(value: &Value) -> Result<Self, ExtError> {
        const WHAT: &str = "a placing command";
        let map = object(WHAT, value)?;
        Ok(PlacingCommand {
            element: get(WHAT, map, "element")?,
            command: get(WHAT, map, "command")?,
            args: get::<Option<Vec<ArgDef>>>(WHAT, map, "args")?.unwrap_or_default(),
            docs: get::<Option<String>>(WHAT, map, "docs")?.unwrap_or_default(),
        })
    }
}

/// The api's placing command, its arguments converted as the host reads an
/// argument list ([`args_to_core`]); the host's `placing_command_from_value`.
#[cfg(feature = "native")]
impl<'c> IntoApi<'c> for &PlacingCommand {
    type Api = api::stdlib::placing::PlacingCommand;

    fn into_api(self, _: &mut CallTable<'c>) -> Result<Self::Api, ExtError> {
        let command = api::stdlib::placing::PlacingCommand::new(self.element.clone(), self.command.clone(), args_to_core(&self.args));
        Ok(command.docs(self.docs.clone()))
    }
}
