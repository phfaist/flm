//! The guest's own type of `flm:stdlib/features/refpoints`:
//! [`RefPointRecord`].

use serde_json::{json, Value};

use super::{get, object};
#[cfg(feature = "native")]
use crate::adapter::handles::CallTable;
#[cfg(feature = "native")]
use crate::adapter::typed::FromApi;
use crate::adapter::values::JsonForm;
#[cfg(feature = "native")]
use crate::api;
use crate::api::techy::node::Span;
use crate::guest::model::aspects::{PointId, RefPoint};
use crate::runtime::ExtError;

/// Mirrors [`RefPointRecord`](crate::api::stdlib::features::refpoints::RefPointRecord):
/// one record of the table of the reference points. The guest's own: it
/// holds a point's identifier and handles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefPointRecord {
    /// The identifier of the point.
    pub id: PointId,
    /// The point.
    pub point: RefPoint,
    /// The span of the node that has the point.
    pub span: Span,
    /// The construct that has the point, as the author wrote it, if its node
    /// has a name.
    pub construct: Option<String>,
}

/// `{"id", "point", "span", "construct"}`; the host's
/// `ref_point_record_to_value`.
impl JsonForm for RefPointRecord {
    fn to_value(&self) -> Value {
        json!({
            "id": self.id.to_value(),
            "point": self.point.to_value(),
            "span": self.span.to_value(),
            "construct": self.construct,
        })
    }

    fn from_value(value: &Value) -> Result<Self, ExtError> {
        const WHAT: &str = "the record of a reference point";
        let map = object(WHAT, value)?;
        Ok(RefPointRecord {
            id: get(WHAT, map, "id")?,
            point: get(WHAT, map, "point")?,
            span: get(WHAT, map, "span")?,
            construct: get(WHAT, map, "construct")?,
        })
    }
}

/// The api's `RefPointRecord`, the nodes and the trees of its point lent; the
/// host's `ref_point_record_to_value`.
#[cfg(feature = "native")]
impl<'c> FromApi<'c, api::stdlib::features::refpoints::RefPointRecord<'c>> for RefPointRecord {
    fn from_api(api: api::stdlib::features::refpoints::RefPointRecord<'c>, table: &mut CallTable<'c>) -> Result<Self, ExtError> {
        Ok(RefPointRecord {
            id: FromApi::from_api(api.id, table)?,
            point: FromApi::from_api(api.point, table)?,
            span: api.span,
            construct: api.construct,
        })
    }
}
