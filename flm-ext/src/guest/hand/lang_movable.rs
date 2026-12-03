//! The guest's own type of `flm:lang/movable`: a node tied to its place, with
//! the reason ([`TiedNode`]).

use serde_json::{json, Value};

use super::{get, object};
#[cfg(feature = "native")]
use crate::adapter::handles::CallTable;
#[cfg(feature = "native")]
use crate::adapter::typed::FromApi;
use crate::adapter::values::JsonForm;
#[cfg(feature = "native")]
use crate::api;
use crate::api::lang::movable::TiedReason;
use crate::guest::techy::node::Node;
use crate::runtime::ExtError;

/// Mirrors [`TiedNode`](crate::api::lang::movable::TiedNode): a node tied to
/// its place, with the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TiedNode {
    /// The node.
    pub node: Node,
    /// The first condition of the rule that holds for the node.
    pub reason: TiedReason,
}

/// `{"node": handle, "reason": reason}`; the host's `tied_node_to_value`.
impl JsonForm for TiedNode {
    fn to_value(&self) -> Value {
        json!({ "node": self.node.to_value(), "reason": self.reason.to_value() })
    }

    fn from_value(value: &Value) -> Result<Self, ExtError> {
        const WHAT: &str = "a node tied to its place";
        let map = object(WHAT, value)?;
        Ok(TiedNode { node: get(WHAT, map, "node")?, reason: get(WHAT, map, "reason")? })
    }
}

/// The api's `TiedNode`, its node lent; the host's `tied_node_to_value`.
#[cfg(feature = "native")]
impl<'c> FromApi<'c, api::lang::movable::TiedNode<'c>> for TiedNode {
    fn from_api(api: api::lang::movable::TiedNode<'c>, table: &mut CallTable<'c>) -> Result<Self, ExtError> {
        Ok(TiedNode { node: FromApi::from_api(api.node, table)?, reason: api.reason })
    }
}
