//! Mirrors [`flm_core::stdlib::features::refpoints`]: the table of a
//! document's reference points, `flm.refpoints` ([`REFPOINTS`]), which a
//! stage and a rule ask by the identifier of a point ([`RefPoints`]).
//!
//! A *reference point* is a place in a document that can be referred to,
//! numbered, or given an anchor. The table holds one record
//! ([`RefPointRecord`]) for each reference point: the point as the
//! [`Referenceable`](crate::api::model::aspects::Referenceable) aspect of its
//! node gave it, with the span of the node and the construct that the author
//! wrote.
//!
//! What differs from `flm-core`: the table's name is a `&str` constant; a
//! record is the mirror's, whose point is the extension API's
//! [`RefPoint`] and whose span is the extension API's [`Span`]; the readers
//! that answer several records answer the sequence [`RefPointRecords`], and
//! answer a stage alone.
//!
//! The data forms across a JSON binding: a point's identifier `{ addr: {
//! tree, node }, index }`; a record `{ id, point, span: { start, end },
//! construct }`, its point in the form that an extension's
//! [`Referenceable`](crate::api::model::aspects::Referenceable) aspect gives
//! it, `{ kind, labels, computed, malformed, anchor, number, content, accepts
//! }`, every field present. A stage that holds the address of a heading asks
//! for the labels of the heading:
//!
//! ```js
//! const { refpoints } = cx.get(REFPOINTS);
//! for (const { addr } of cx.walk().elements(["flm.heading"])) {
//!   labels.push(...refpoints.point({ addr, index: 0 }).point.labels);
//! }
//! ```
//!
//! Left out, each with the reason:
//!
//! - `RefPoints::len`, `is_empty`: the sequence that
//!   [`records`](RefPoints::records) answers has its length.
//! - `RefPoints::insert`: the scan stage's own writing.
//! - `RefPointRecord::mentions`: it joins the point's
//!   [`labels`](RefPoint::labels) and [`malformed`](RefPoint::malformed) by
//!   the position of each malformed text, which the record holds.
//! - `FEATURE`, `SCAN`, `Refpoints`, `feature`, `StageFailed`: the feature, its
//!   stage and its condition, which no extension declares again.

use std::fmt;
use std::sync::Arc;

use flm_core::stdlib::features::refpoints as core_refpoints;

use crate::adapter::tables::{ref_point_record_from_core, PointsCore, RowTrees};
use crate::api::model::aspects::{PointId, RefPoint};
use crate::api::techy::node::Span;
use crate::runtime::ExtError;
use crate::sealed::Sealed;

/// Mirrors [`REFPOINTS`](flm_core::stdlib::features::refpoints::REFPOINTS):
/// the table of the document's reference points, `flm.refpoints`. What
/// differs: the name alone.
pub const REFPOINTS: &str = core_refpoints::REFPOINTS.name();

/// Mirrors [`RefPoints`](flm_core::stdlib::features::refpoints::RefPoints):
/// the table of the reference points, as a stage's context or a rule's
/// lowerer answers it for [`REFPOINTS`]
/// ([`TableValue::RefPoints`](crate::api::core::data::table::TableValue::RefPoints)).
///
/// What differs: the readers that answer several records answer a sequence,
/// [`RefPointRecords`], which a stage alone reads: a rule asks for one point
/// at a time with [`point`](RefPoints::point). Across a JSON binding a point
/// is read back from its data form `{ addr: { tree, node }, index }`, its
/// address in the frozen tree that it names, a tree of the document or a
/// synthesized value, for a stage and for a rule in every round alike. The
/// trait is sealed: the adapter alone implements it.
pub trait RefPoints: Sealed + PointsCore {
    /// Mirrors [`RefPoints::point`](flm_core::stdlib::features::refpoints::RefPoints::point):
    /// the record of the reference point `point`, or `None` for an identifier
    /// that no reference point has. What differs: the record is the mirror's
    /// [`RefPointRecord`], owned, whose nodes are those of the frozen tree of
    /// the point.
    ///
    /// The rule of a node of a synthesized value asks the table of that value
    /// ([`Lowerer::get`](crate::api::core::lowering::Lowerer::get)), which has
    /// no record of a point of the document.
    fn point<'s>(&self, point: PointId) -> Option<RefPointRecord<'s>>;

    /// Mirrors [`RefPoints::records`](flm_core::stdlib::features::refpoints::RefPoints::records):
    /// every record, tree after tree, and within a tree in tree order. What
    /// differs: the sequence [`RefPointRecords`], which shares the table.
    ///
    /// # Errors
    ///
    /// The reader is a rule ([`ExtError::Argument`]).
    fn records(&self) -> Result<RefPointRecords, ExtError>;

    /// Mirrors [`RefPoints::in_document_order`](flm_core::stdlib::features::refpoints::RefPoints::in_document_order):
    /// every record in the document order of the run, the order of
    /// [`StageCx::walk`](crate::api::core::run::StageCx::walk). What differs:
    /// the sequence [`RefPointRecords`]; the context that gives the order is
    /// the one that answered the table.
    ///
    /// # Errors
    ///
    /// As [`records`](RefPoints::records).
    fn in_document_order(&self) -> Result<RefPointRecords, ExtError>;

    /// Mirrors [`RefPoints::of_tree`](flm_core::stdlib::features::refpoints::RefPoints::of_tree):
    /// the records of the tree `tree`, in tree order; none where the table
    /// holds no point of this tree. What differs: the tree by its
    /// identifier's display text, and the sequence [`RefPointRecords`].
    ///
    /// # Errors
    ///
    /// As [`records`](RefPoints::records); `tree` is not the text of a tree's
    /// identifier ([`ExtError::Argument`]).
    fn of_tree(&self, tree: &str) -> Result<RefPointRecords, ExtError>;
}

/// Mirrors [`RefPointRecord`](flm_core::stdlib::features::refpoints::RefPointRecord):
/// one record of the table of the reference points. What differs: the point
/// is the mirror's [`RefPoint`], whose nodes share their tree, and the span is
/// the extension API's [`Span`], on the source of the point's node.
pub struct RefPointRecord<'t> {
    /// The identifier of the point: the address of its node and its index
    /// among the points of that node.
    pub id: PointId,
    /// The point, as the aspect of its node gave it.
    pub point: RefPoint<'t>,
    /// The span of the node that has the point.
    pub span: Span,
    /// The construct that has the point, as the author wrote it: the name of
    /// an environment (`proof`), or a command with its escape character
    /// (`\section`). `None` when the node has no name.
    pub construct: Option<String>,
}

/// No flm-core counterpart: several records of the table of the reference
/// points, as the readers of [`RefPoints`] answer them, where `flm-core`
/// answers a slice, a list or an iterator.
///
/// The records share the table: a record is made when it is read. Across a
/// binding, a [sequence](crate::api#the-mapping-rules): one handle, whose
/// length crosses with it, from which the extension reads a record by its
/// index or iterates the records, as often as it needs.
pub struct RefPointRecords {
    table: Arc<core_refpoints::RefPoints>,
    points: Vec<PointId>,
    trees: RowTrees,
}

impl RefPointRecords {
    /// The sequence of the records of `points` in `table`, in this order;
    /// `trees` holds the tree of each point.
    pub(crate) fn new(table: Arc<core_refpoints::RefPoints>, points: Vec<PointId>, trees: RowTrees) -> RefPointRecords {
        RefPointRecords { table, points, trees }
    }

    /// The number of records.
    pub fn len(&self) -> usize {
        self.points.len()
    }

    /// Whether there is no record.
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// The record at the index `i`, or `None` past the last record.
    pub fn get<'s>(&self, i: usize) -> Option<RefPointRecord<'s>> {
        let record = self.table.point(*self.points.get(i)?)?;
        Some(ref_point_record_from_core(record, self.trees.get(&record.id.addr.tree)?))
    }

    /// The records, in order.
    pub fn iter<'s>(&self) -> impl Iterator<Item = RefPointRecord<'s>> + use<'_, 's> {
        (0..self.len()).filter_map(|i| self.get(i))
    }

    /// The records from the index `from` that a binding's pull answers, at
    /// most `max` of them; none from the end on. A record holds short texts
    /// and handles, so the bound `_bytes` on the JSON text of a group of data
    /// does not limit a group of records.
    pub(crate) fn group<'s>(&self, from: usize, max: usize, _bytes: usize) -> Vec<RefPointRecord<'s>> {
        (from..self.len()).take(max).filter_map(|i| self.get(i)).collect()
    }
}

impl fmt::Debug for RefPointRecords {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RefPointRecords").field("len", &self.points.len()).finish()
    }
}

fn _object_safe(_: &dyn RefPoints) {}
