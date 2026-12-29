//! The guest's own type of `flm:techy/extract`: what a key-value argument
//! holds, a list or a plain value ([`KeyValsArgument`]).

use serde_json::{json, Value};

use super::{not_shape, single};
#[cfg(feature = "native")]
use crate::adapter::handles::CallTable;
#[cfg(feature = "native")]
use crate::adapter::typed::FromApi;
use crate::adapter::values::JsonForm;
#[cfg(feature = "native")]
use crate::api;
use crate::guest::techy::extract::ParsedKeyVals;
use crate::guest::techy::node::Nodes;
use crate::runtime::ExtError;

/// Mirrors [`KeyValsArgument`](crate::api::techy::extract::KeyValsArgument):
/// what a key-value argument holds, a list of entries or a plain value.
#[derive(Debug, Clone)]
pub enum KeyValsArgument {
    /// The argument is a plain value, as in `\item[My tag]`: its content nodes.
    Plain(Nodes),
    /// The argument is a list, as in `\item[tag=x, draft]`.
    List(ParsedKeyVals),
}

/// `{"plain": nodes}` or `{"list": handle}`, as the host's reply writes it.
impl JsonForm for KeyValsArgument {
    fn to_value(&self) -> Value {
        match self {
            KeyValsArgument::Plain(nodes) => json!({ "plain": nodes.to_value() }),
            KeyValsArgument::List(list) => json!({ "list": list.to_value() }),
        }
    }

    fn from_value(value: &Value) -> Result<Self, ExtError> {
        const WHAT: &str = "the content of a key-value argument";
        match single(value, &["plain", "list"]) {
            Some(("plain", nodes)) => Ok(KeyValsArgument::Plain(JsonForm::from_value(nodes)?)),
            Some((_, list)) => Ok(KeyValsArgument::List(JsonForm::from_value(list)?)),
            None => Err(not_shape(WHAT, "‘{\"plain\": nodes}’ or ‘{\"list\": list}’", value)),
        }
    }
}

/// The api's `KeyValsArgument`, its nodes or its list lent, as the host's reply
/// lends them.
#[cfg(feature = "native")]
impl<'c> FromApi<'c, api::techy::extract::KeyValsArgument<'c>> for KeyValsArgument {
    fn from_api(api: api::techy::extract::KeyValsArgument<'c>, table: &mut CallTable<'c>) -> Result<Self, ExtError> {
        use api::techy::extract::KeyValsArgument as Api;
        Ok(match api {
            Api::Plain(nodes) => KeyValsArgument::Plain(FromApi::from_api(nodes, table)?),
            Api::List(list) => KeyValsArgument::List(FromApi::from_api(list, table)?),
        })
    }
}
