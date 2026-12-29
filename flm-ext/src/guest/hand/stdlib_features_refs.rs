//! The guest's own types of `flm:stdlib/features/refs`: [`SiteId`],
//! [`Resolution`] and [`PointDisplay`].

use serde_json::{json, Value};

use super::{get, not_shape, object, single};
#[cfg(feature = "native")]
use crate::adapter::dispatch::extra::KeyArg;
#[cfg(feature = "native")]
use crate::adapter::handles::CallTable;
#[cfg(feature = "native")]
use crate::adapter::typed::{FromApi, IntoApi};
use crate::adapter::values::JsonForm;
#[cfg(feature = "native")]
use crate::api;
use crate::api::model::aspects::Label;
use crate::guest::core::lowering::NodeAddr;
use crate::guest::model::aspects::{NumberSource, PointId};
use crate::guest::techy::node::Tree;
use crate::runtime::ExtError;

/// Mirrors `flm-core`'s `SiteId`: a reference site's identifier, its node's
/// address and its index there. The guest's own: the api's holds a node
/// identifier, which only a tree makes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SiteId {
    /// The address of the site's node.
    pub addr: NodeAddr,
    /// The site's index among its node's sites.
    pub index: u32,
}

/// `{"addr": {"tree", "node"}, "index"}`; the host's `site_id_to_value`.
impl JsonForm for SiteId {
    fn to_value(&self) -> Value {
        json!({ "addr": self.addr.to_value(), "index": self.index })
    }

    fn from_value(value: &Value) -> Result<Self, ExtError> {
        const WHAT: &str = "a site's identifier";
        let map = object(WHAT, value)?;
        Ok(SiteId { addr: get(WHAT, map, "addr")?, index: get(WHAT, map, "index")? })
    }
}

/// `flm-core`'s `SiteId`, its address written as the guest's; the host's
/// `site_id_to_value`.
#[cfg(feature = "native")]
impl<'c> FromApi<'c, api::stdlib::features::refs::SiteId> for SiteId {
    fn from_api(api: api::stdlib::features::refs::SiteId, table: &mut CallTable<'c>) -> Result<Self, ExtError> {
        Ok(SiteId { addr: FromApi::from_api(api.addr, table)?, index: api.index })
    }
}

/// The site by its parts, as a point is given.
#[cfg(feature = "native")]
impl<'c> IntoApi<'c> for SiteId {
    type Api = KeyArg<'static>;

    fn into_api(self, _: &mut CallTable<'c>) -> Result<Self::Api, ExtError> {
        Ok(KeyArg::Parts { tree: self.addr.tree, node: self.addr.node, index: self.index })
    }
}

/// Mirrors [`PointDisplay`](crate::api::stdlib::features::refs::PointDisplay):
/// what a reference to a point may show. The guest's own: it holds handles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PointDisplay {
    /// Where the point's number comes from, if it is numbered.
    pub number: Option<NumberSource>,
    /// The content a reference shows when the point has no number, if any.
    pub content: Option<Tree>,
}

/// `{"number", "content"}`; part of the host's `resolution_to_value`.
impl JsonForm for PointDisplay {
    fn to_value(&self) -> Value {
        json!({
            "number": self.number.as_ref().map_or(Value::Null, JsonForm::to_value),
            "content": self.content.as_ref().map_or(Value::Null, JsonForm::to_value),
        })
    }

    fn from_value(value: &Value) -> Result<Self, ExtError> {
        const WHAT: &str = "the display of a point";
        let map = object(WHAT, value)?;
        Ok(PointDisplay { number: get(WHAT, map, "number")?, content: get(WHAT, map, "content")? })
    }
}

/// The api's `PointDisplay`, its nodes and its tree lent; part of the host's
/// `resolution_to_value`.
#[cfg(feature = "native")]
impl<'c> FromApi<'c, api::stdlib::features::refs::PointDisplay<'c>> for PointDisplay {
    fn from_api(api: api::stdlib::features::refs::PointDisplay<'c>, table: &mut CallTable<'c>) -> Result<Self, ExtError> {
        Ok(PointDisplay { number: FromApi::from_api(api.number, table)?, content: FromApi::from_api(api.content, table)? })
    }
}

/// Mirrors [`Resolution`](crate::api::stdlib::features::refs::Resolution):
/// what a reference resolved to. The guest's own: it holds a point's
/// identifier and handles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    /// The target was found.
    Resolved {
        /// The reference point in this document, or `None` for a target of an
        /// external index.
        point: Option<PointId>,
        /// The address the reference links to.
        href: String,
        /// What the reference may show.
        display: PointDisplay,
    },
    /// The target was not found.
    Unresolved {
        /// The label written.
        target: Label,
    },
}

/// `{"resolved": {"point", "href", "display"}}` or `{"unresolved":
/// {"target"}}`; the host's `resolution_to_value`.
impl JsonForm for Resolution {
    fn to_value(&self) -> Value {
        match self {
            Resolution::Resolved { point, href, display } => json!({ "resolved": {
                "point": point.as_ref().map_or(Value::Null, JsonForm::to_value),
                "href": href,
                "display": display.to_value(),
            } }),
            Resolution::Unresolved { target } => json!({ "unresolved": { "target": target.to_value() } }),
        }
    }

    fn from_value(value: &Value) -> Result<Self, ExtError> {
        const WHAT: &str = "a resolution";
        let (key, inner) = single(value, &["resolved", "unresolved"])
            .ok_or_else(|| not_shape(WHAT, "a map of one of the keys `resolved`, `unresolved`", value))?;
        let map = object(WHAT, inner)?;
        Ok(match key {
            "resolved" => Resolution::Resolved {
                point: get(WHAT, map, "point")?,
                href: get(WHAT, map, "href")?,
                display: get(WHAT, map, "display")?,
            },
            _ => Resolution::Unresolved { target: get(WHAT, map, "target")? },
        })
    }
}

/// The api's `Resolution`, its nodes and its tree lent; the host's
/// `resolution_to_value`.
#[cfg(feature = "native")]
impl<'c> FromApi<'c, api::stdlib::features::refs::Resolution<'c>> for Resolution {
    fn from_api(api: api::stdlib::features::refs::Resolution<'c>, table: &mut CallTable<'c>) -> Result<Self, ExtError> {
        use api::stdlib::features::refs::Resolution as Api;
        Ok(match api {
            Api::Resolved { point, href, display } => {
                Resolution::Resolved { point: FromApi::from_api(point, table)?, href, display: FromApi::from_api(display, table)? }
            }
            Api::Unresolved { target } => Resolution::Unresolved { target },
        })
    }
}
