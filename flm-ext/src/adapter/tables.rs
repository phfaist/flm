//! The façades over the tables of the standard features that a stage's
//! context and a rule's lowerer answer typed: the numbering feature's
//! [`Counters`](flm_core::stdlib::features::numbering::Counters)
//! (`CountersFacade`), the reference points feature's
//! [`RefPoints`](flm_core::stdlib::features::refpoints::RefPoints)
//! (`RefPointsFacade`), the references feature's
//! [`Anchors`](flm_core::stdlib::features::refs::Anchors)
//! (`AnchorsFacade`) and
//! [`RefResolutions`](flm_core::stdlib::features::refs::RefResolutions)
//! (`RefResolutionsFacade`), and the metadata feature's
//! [`ParsedMetadata`](flm_core::stdlib::features::metadata::ParsedMetadata)
//! (`ParsedMetadataFacade`); and the reading of the identifier of a reference
//! point or of a reference site from data.
//!
//! # The address of a node
//!
//! The counters, the reference points and the anchors are keyed by a
//! [`PointId`], the resolutions by a [`SiteId`], each holding the address of a
//! node. An address names a node of a frozen tree: a tree of the document as
//! the stages read it, or a synthesized value brought up to date. This holds
//! in a rule too, in every round of the lowering: the tree that a rule visits
//! in a later round is the output of the round before it, whose nodes have
//! indices of their own and no address of their own
//! ([`Lowerer::addr_of`](flm_core::core::lowering::Lowerer::addr_of) answers
//! that of the node each comes from).
//!
//! An address written as data, `{ tree, node }`, holds the tree's id and the
//! node's index alone, while techy makes a `NodeId` only for a node of a tree.
//! Each façade therefore holds, beside the table, the frozen trees that its
//! reader can reach (`FrozenTrees`): a stage's through its context, a rule's
//! through its lowerer. `addr_at` makes the address again from them, for every
//! table: the tree by its id's display text, the node by its index in that
//! tree. What a façade derives from an address uses the same trees: the node
//! whose number the counters decide, and the nodes that an answer holds, which
//! share the frozen tree of the point.
//!
//! # The rows in order
//!
//! A stage also reads the rows of the reference points and of the
//! resolutions in order, as a sequence that shares the table with the store
//! (`Held::Stage`). A rule has the lookups alone (`Held::Rule`): its lowerer
//! lends a table for one question, and a sequence would hold the table beyond
//! it.
//!
//! # The number of a node
//!
//! The counters façade answers its two readers for the point whose number
//! the point's node shows as its own, as the numbering feature decides it for
//! a lowering rule's own node
//! ([`own_number`](flm_core::stdlib::features::numbering::own_number), through
//! [`Counters::resolve_own`](flm_core::stdlib::features::numbering::Counters::resolve_own)),
//! with that node read from its frozen tree: for a node of content copied to
//! be shown again, in a synthesized value that the numbering stage never
//! read, the number of the node it copies. A numbered point of a value that
//! copies no point of the document has no number, and its condition
//! ([`OutsideDocument`]) is kept in the rule call's `NumberReports`, which
//! reports it at the point's node once the call ends, once for a point,
//! whichever reader asked and however often. A stage's readers decide in the
//! same way, for a point of a value too, but keep no condition: for a
//! numbered point of a value that copies no point of the document, they
//! answer nothing and report nothing, since the lowering rule that shows the
//! number reports it.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

use flm_core::core::lowering::Lowerer as CoreLowerer;
use flm_core::lang::{Flm, FlmDiagnostic, FlmSpan};
use flm_core::model::addr::{NodeAddr, TreeId};
use flm_core::core::run::StageCx as CoreStageCx;
use flm_core::stdlib::features::numbering::{
    Counters as CoreCounters, FormatOptions, OutsideDocument, OwnNumber,
};
use flm_core::techy::error::Diagnostic;
use flm_core::stdlib::features::metadata::ParsedMetadata as CoreParsedMetadata;
use flm_core::stdlib::features::refpoints::{RefPointRecord as CoreRefPointRecord, RefPoints as CoreRefPoints};
use flm_core::stdlib::features::refs::{
    Anchors as CoreAnchors, RefResolutions as CoreRefResolutions, Resolution as CoreResolution, SiteId,
};
use flm_core::techy::core::node::NodeTree;
use serde_json::Value;

use crate::adapter::aspects::{number_source_from_core, ref_point_from_core};
use crate::adapter::node::TreeFacade;
use crate::adapter::stage::{tree_id_of, tree_of};
use crate::adapter::values::{field, fields};
use crate::api::model::aspects::PointId;
use crate::api::stdlib::features::metadata::ParsedMetadata;
use crate::api::stdlib::features::numbering::{CounterRecord, Counters, NumberSegment};
use crate::api::stdlib::features::refpoints::{RefPointRecord, RefPointRecords, RefPoints, REFPOINTS};
use crate::api::stdlib::features::refs::{
    Anchors, PointDisplay, RefResolutions, Resolution, SiteResolutions, REF_RESOLUTIONS,
};
use crate::api::techy::node::{Span, Tree};
use crate::runtime::ExtError;
use crate::sealed::{Sealed, Token};

/// The seal of [`Counters`], [`RefPoints`] and [`Anchors`], and a part of the
/// seal of [`Lowerer`](crate::api::core::lowering::Lowerer), with the reading
/// of a point's identifier from data, its address in the frozen trees that the
/// façade's reader can reach.
pub trait PointsCore {
    /// The point `value` names, `{ addr: { tree, node }, index }`; `method`
    /// names the method in the errors.
    ///
    /// # Errors
    ///
    /// The value is not of that shape ([`ExtError::Value`]); its tree is
    /// not one the reader can reach, or its node index is past the end of
    /// that frozen tree ([`ExtError::Argument`]).
    fn point_from_value(&self, token: Token, method: &str, value: &Value) -> Result<PointId, ExtError>;

    /// The point of index `index` at the node of index `node` in the tree
    /// whose identifier is written `tree`: the parts of a point that the
    /// guest client's typed route gives where a request sent as JSON writes
    /// them as data ([`point_from_value`](PointsCore::point_from_value)).
    ///
    /// # Errors
    ///
    /// As [`point_from_value`](PointsCore::point_from_value), for the address.
    fn point_at(&self, token: Token, method: &str, tree: &str, node: usize, index: u32) -> Result<PointId, ExtError>;
}

/// The seal of [`RefResolutions`], with the reading of a reference site's
/// identifier from data, as [`PointsCore`] reads a point's.
pub trait SitesCore {
    /// The site `value` names, `{ addr: { tree, node }, index }`, read back
    /// as [`PointsCore::point_from_value`] reads a point.
    ///
    /// # Errors
    ///
    /// As [`PointsCore::point_from_value`].
    fn site_from_value(&self, token: Token, method: &str, value: &Value) -> Result<SiteId, ExtError>;

    /// The site of index `index` at the node of index `node` in the tree
    /// whose identifier is written `tree`, read back as
    /// [`PointsCore::point_at`] reads a point.
    ///
    /// # Errors
    ///
    /// As [`PointsCore::point_at`].
    fn site_at(&self, token: Token, method: &str, tree: &str, node: usize, index: u32) -> Result<SiteId, ExtError>;
}

/// The frozen trees that the reader of a table can reach: the trees whose
/// nodes the addresses name.
pub(crate) trait FrozenTrees {
    /// The frozen tree `id`: a tree of the document as the stages read it, or
    /// a synthesized value that the reader's stage call, for a stage, or its
    /// lowering, for a rule, brought up to date. `None` for any other.
    fn tree(&self, id: TreeId) -> Option<Arc<NodeTree<Flm>>>;
}

impl FrozenTrees for CoreStageCx<'_> {
    fn tree(&self, id: TreeId) -> Option<Arc<NodeTree<Flm>>> {
        CoreStageCx::tree(self, id)
    }
}

/// The frozen trees that a stage's context reaches, with what only a stage
/// reads of them.
pub(crate) trait StageTrees: FrozenTrees {
    /// The points of `table` in the document order of the run
    /// ([`CoreRefPoints::in_document_order`]).
    fn in_document_order(&self, table: &CoreRefPoints) -> Vec<PointId>;
}

impl StageTrees for CoreStageCx<'_> {
    fn in_document_order(&self, table: &CoreRefPoints) -> Vec<PointId> {
        table.in_document_order(self).into_iter().map(|record| record.id).collect()
    }
}

/// What an address read from data names, as the errors say it: a reference
/// point or a reference site.
#[derive(Clone, Copy)]
enum Keyed {
    Point,
    Site,
}

impl Keyed {
    /// The word for it.
    fn word(self) -> &'static str {
        match self {
            Keyed::Point => "point",
            Keyed::Site => "site",
        }
    }
}

/// The reading of an address from data, the same for every table and for
/// either reader.
impl dyn FrozenTrees + '_ {
    /// The point of `value` (see [`PointsCore::point_from_value`]).
    pub(crate) fn point(&self, method: &str, value: &Value) -> Result<PointId, ExtError> {
        let (addr, index) = self.key(Keyed::Point, method, value)?;
        Ok(PointId { addr, index })
    }

    /// The point of `index` at the node `node` of the tree written `text`
    /// (see [`PointsCore::point_at`]).
    pub(crate) fn point_at(&self, method: &str, text: &str, node: usize, index: u32) -> Result<PointId, ExtError> {
        Ok(PointId { addr: self.addr_at(Keyed::Point, method, text, node)?, index })
    }

    /// The site of `value` (see [`SitesCore::site_from_value`]).
    pub(crate) fn site(&self, method: &str, value: &Value) -> Result<SiteId, ExtError> {
        let (addr, index) = self.key(Keyed::Site, method, value)?;
        Ok(SiteId { addr, index })
    }

    /// The site of `index` at the node `node` of the tree written `text`
    /// (see [`SitesCore::site_at`]).
    fn site_at(&self, method: &str, text: &str, node: usize, index: u32) -> Result<SiteId, ExtError> {
        Ok(SiteId { addr: self.addr_at(Keyed::Site, method, text, node)?, index })
    }

    /// The address and the index of `value`, the identifier of a `keyed`:
    /// `{ addr: { tree, node }, index }`, the address read by
    /// `addr_at`.
    fn key(&self, keyed: Keyed, method: &str, value: &Value) -> Result<(NodeAddr, u32), ExtError> {
        let what = format!("a {}'s identifier", keyed.word());
        let addr_what = format!("a {}'s address", keyed.word());
        let map = fields(&what, value, &["addr", "index"])?;
        let index = number(&what, "index", field(&map, "index"))?;
        let addr = fields(&addr_what, field(&map, "addr"), &["tree", "node"])?;
        let node = number(&addr_what, "node", field(&addr, "node"))?;
        let text = match field(&addr, "tree") {
            Value::String(text) => text.as_str(),
            other => {
                return Err(ExtError::Value { detail: format!("the field `tree` of {addr_what} must be a text, not `{other}`") });
            }
        };
        Ok((self.addr_at(keyed, method, text, node as usize)?, index))
    }

    /// The address of the node of index `node` in the frozen tree written
    /// `text`, a `keyed`'s node.
    fn addr_at(&self, keyed: Keyed, method: &str, text: &str, node: usize) -> Result<NodeAddr, ExtError> {
        let word = keyed.word();
        let refuse = |detail: String| ExtError::Argument { method: method.to_string(), detail };
        let Some((id, tree)) = tree_id_of(text).and_then(|id| Some((id, self.tree(id)?))) else {
            return Err(refuse(format!(
                "Invalid tree ‘{text}’ in the address of a {word}: the tree must be one of the document, or a \
                 synthesized value brought up to date by this stage call or this lowering"
            )));
        };
        let found = u32::try_from(node)
            .ok()
            .filter(|node| *node < u32::MAX)
            .and_then(|node| tree.slice(node..node + 1))
            .and_then(|slice| slice.first());
        let Some(found) = found else {
            return Err(refuse(format!(
                "Invalid node {node} in the address of a {word} (number of nodes in the tree ‘{id}’: {})",
                tree.node_count()
            )));
        };
        Ok(NodeAddr::new(id, found.id()))
    }
}

/// A table whose rows a stage also reads in order, as its reader holds it.
pub(crate) enum Held<'t, T> {
    /// A rule's, borrowed from the lowerer.
    Rule {
        /// The table.
        table: &'t T,
        /// The trees of the lowerer.
        trees: &'t (dyn FrozenTrees + 't),
    },
    /// A stage's, shared with the store.
    Stage {
        /// The table.
        table: Arc<T>,
        /// The trees of the stage's context.
        trees: &'t (dyn StageTrees + 't),
    },
}

impl<'t, T> Held<'t, T> {
    /// The table.
    fn table(&self) -> &T {
        match self {
            Held::Rule { table, .. } => table,
            Held::Stage { table, .. } => table,
        }
    }

    /// The frozen trees that the reader can reach.
    fn trees(&self) -> &'t (dyn FrozenTrees + 't) {
        match self {
            Held::Rule { trees, .. } => *trees,
            Held::Stage { trees, .. } => *trees,
        }
    }

    /// The table, shared, and the trees of the stage's context, for a
    /// sequence of its rows, asked by `method`; `name` is the table's name,
    /// and `lookup` the method that answers one row.
    ///
    /// # Errors
    ///
    /// The reader is a rule ([`ExtError::Argument`]).
    fn rows(&self, name: &str, method: &str, lookup: &str) -> Result<(&Arc<T>, &'t (dyn StageTrees + 't)), ExtError> {
        match self {
            Held::Stage { table, trees } => Ok((table, *trees)),
            Held::Rule { .. } => Err(ExtError::Argument {
                method: method.to_string(),
                detail: format!(
                    "Lowering rules may not read the rows of the table ‘{name}’ in order: the lowerer lends a table for \
                     one question; use ‘{lookup}’ for one row"
                ),
            }),
        }
    }
}

/// The trees whose nodes the rows of a table hold, for a sequence of those
/// rows.
pub(crate) type RowTrees = BTreeMap<TreeId, Arc<NodeTree<Flm>>>;

/// Those of the trees `ids` that `trees` holds, each once.
fn row_trees(trees: &dyn StageTrees, ids: impl Iterator<Item = TreeId>) -> RowTrees {
    let mut found = RowTrees::new();
    for id in ids {
        if !found.contains_key(&id)
            && let Some(tree) = trees.tree(id)
        {
            found.insert(id, tree);
        }
    }
    found
}

/// A number field from 0 up, below 2³².
fn number(what: &str, key: &str, value: &Value) -> Result<u32, ExtError> {
    value.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or_else(|| match value {
        Value::Null => ExtError::Value { detail: format!("{what} must have the field `{key}`") },
        other => ExtError::Value { detail: format!("the field `{key}` of {what} must be a number from 0 up, not `{other}`") },
    })
}

// --- the counters ------------------------------------------------------------------------------

/// The conditions that the readers of the counters met during one call of a
/// rule's body, one for a point, reported at the end of the call
/// ([`NumberReports::report`]): a reader holds the table borrowed from the
/// lowerer, which a report needs to borrow mutably.
#[derive(Default)]
pub(crate) struct NumberReports {
    met: RefCell<BTreeMap<PointId, FlmDiagnostic>>,
}

impl NumberReports {
    /// Keeps `condition`, met for `point`, whose node is written at `span`,
    /// unless a condition is already kept for `point`.
    pub(crate) fn keep(&self, point: PointId, condition: OutsideDocument, span: &FlmSpan) {
        self.met.borrow_mut().entry(point).or_insert_with(|| Diagnostic::error(condition, span.clone()));
    }

    /// Reports every kept condition through `lw`, in the order of the points,
    /// and keeps none.
    pub(crate) fn report(&self, lw: &mut dyn CoreLowerer) {
        for diagnostic in std::mem::take(&mut *self.met.borrow_mut()).into_values() {
            lw.diagnose(diagnostic);
        }
    }
}

/// The extension API's [`Counters`] over `flm-core`'s table, for a reader
/// that reaches the trees `trees`.
pub(crate) struct CountersFacade<'t> {
    table: &'t CoreCounters,
    trees: &'t (dyn FrozenTrees + 't),
    /// Where a rule's reader keeps the conditions it meets; `None` for a
    /// stage's reader.
    reports: Option<&'t NumberReports>,
}

impl<'t> CountersFacade<'t> {
    /// The façade over `table`, read by a reader that reaches `trees` and
    /// keeps the conditions it meets in `reports` (a rule's reader) or
    /// nowhere (a stage's).
    pub(crate) fn new(
        table: &'t CoreCounters,
        trees: &'t (dyn FrozenTrees + 't),
        reports: Option<&'t NumberReports>,
    ) -> CountersFacade<'t> {
        CountersFacade { table, trees, reports }
    }

    /// The point whose number the node of `point` shows as its own, as
    /// `flm-core`'s
    /// [`Counters::resolve_own`](flm_core::stdlib::features::numbering::Counters::resolve_own)
    /// decides it with that node, read from its frozen tree:
    /// `point` itself for a point of a document tree, and for a node of
    /// content copied to be shown again, the point of the node it copies;
    /// `None` where the node shows no number. A numbered point of a value
    /// that copies no point of the document is kept in the reports. Where
    /// the reader does not reach the node, `point`.
    fn own_point(&self, point: PointId) -> Option<PointId> {
        let tree = self.trees.tree(point.addr.tree);
        let Some(node) = tree.as_ref().and_then(|tree| tree.get(point.addr.node)) else {
            return Some(point);
        };
        match self.table.resolve_own(point, &node) {
            OwnNumber::Point(point) => Some(point),
            OwnNumber::Nothing => None,
            OwnNumber::Outside(condition) => {
                if let Some(reports) = self.reports {
                    reports.keep(point, condition, node.span());
                }
                None
            }
        }
    }
}

impl Sealed for CountersFacade<'_> {}

impl PointsCore for CountersFacade<'_> {
    fn point_from_value(&self, _: Token, method: &str, value: &Value) -> Result<PointId, ExtError> {
        self.trees.point(method, value)
    }

    fn point_at(&self, _: Token, method: &str, tree: &str, node: usize, index: u32) -> Result<PointId, ExtError> {
        self.trees.point_at(method, tree, node, index)
    }
}

impl Counters for CountersFacade<'_> {
    fn record(&self, point: PointId) -> Option<CounterRecord> {
        let record = self.table.record(self.own_point(point)?)?;
        Some(CounterRecord {
            counter: record.counter.to_string(),
            value: record.value.components().to_vec(),
            style: record.style.name().to_string(),
            instance: record.instance,
        })
    }

    fn format(&self, point: PointId, options: &FormatOptions) -> Result<Option<Vec<NumberSegment>>, ExtError> {
        let Some(point) = self.own_point(point) else { return Ok(None) };
        match self.table.format(point, options) {
            None => Ok(None),
            Some(Err(error)) => {
                Err(ExtError::Core { kind: "format".to_string(), detail: error.to_string(), data: Value::Null })
            }
            Some(Ok(segments)) => Ok(Some(
                segments
                    .iter()
                    .map(|segment| NumberSegment { content: tree_of(segment.content()), link: segment.link() })
                    .collect(),
            )),
        }
    }
}

// --- the anchors -------------------------------------------------------------------------------

/// The extension API's [`Anchors`] over `flm-core`'s table, for a reader
/// that reaches the trees `trees`.
pub(crate) struct AnchorsFacade<'t> {
    table: &'t CoreAnchors,
    trees: &'t (dyn FrozenTrees + 't),
}

impl<'t> AnchorsFacade<'t> {
    /// The façade over `table`, read by a reader that reaches `trees`.
    pub(crate) fn new(table: &'t CoreAnchors, trees: &'t (dyn FrozenTrees + 't)) -> AnchorsFacade<'t> {
        AnchorsFacade { table, trees }
    }
}

impl Sealed for AnchorsFacade<'_> {}

impl PointsCore for AnchorsFacade<'_> {
    fn point_from_value(&self, _: Token, method: &str, value: &Value) -> Result<PointId, ExtError> {
        self.trees.point(method, value)
    }

    fn point_at(&self, _: Token, method: &str, tree: &str, node: usize, index: u32) -> Result<PointId, ExtError> {
        self.trees.point_at(method, tree, node, index)
    }
}

impl Anchors for AnchorsFacade<'_> {
    fn id(&self, point: PointId) -> Option<String> {
        self.table.id(point).map(str::to_string)
    }
}

// --- the reference points ----------------------------------------------------------------------

/// The extension API's [`RefPoints`] over `flm-core`'s table.
pub(crate) struct RefPointsFacade<'t>(pub(crate) Held<'t, CoreRefPoints>);

impl RefPointsFacade<'_> {
    /// The sequence of the records of the points that `points` gives from the
    /// table and the trees of the stage's context, for the reader `method`.
    ///
    /// # Errors
    ///
    /// The reader is a rule ([`ExtError::Argument`]).
    fn sequence(
        &self,
        method: &str,
        points: impl FnOnce(&CoreRefPoints, &dyn StageTrees) -> Vec<PointId>,
    ) -> Result<RefPointRecords, ExtError> {
        let (table, trees) = self.0.rows(REFPOINTS, method, "point")?;
        let points = points(table, trees);
        let named = row_trees(trees, points.iter().map(|point| point.addr.tree));
        Ok(RefPointRecords::new(Arc::clone(table), points, named))
    }
}

impl Sealed for RefPointsFacade<'_> {}

impl PointsCore for RefPointsFacade<'_> {
    fn point_from_value(&self, _: Token, method: &str, value: &Value) -> Result<PointId, ExtError> {
        self.0.trees().point(method, value)
    }

    fn point_at(&self, _: Token, method: &str, tree: &str, node: usize, index: u32) -> Result<PointId, ExtError> {
        self.0.trees().point_at(method, tree, node, index)
    }
}

impl RefPoints for RefPointsFacade<'_> {
    fn point<'s>(&self, point: PointId) -> Option<RefPointRecord<'s>> {
        let record = self.0.table().point(point)?;
        Some(ref_point_record_from_core(record, &self.0.trees().tree(point.addr.tree)?))
    }

    fn records(&self) -> Result<RefPointRecords, ExtError> {
        self.sequence("records", |table, _| table.records().iter().map(|record| record.id).collect())
    }

    fn in_document_order(&self) -> Result<RefPointRecords, ExtError> {
        self.sequence("in_document_order", |table, trees| trees.in_document_order(table))
    }

    fn of_tree(&self, tree: &str) -> Result<RefPointRecords, ExtError> {
        let id = tree_id_of(tree).ok_or_else(|| ExtError::Argument {
            method: "of_tree".to_string(),
            detail: format!("Invalid tree identifier ‘{tree}’: it must be a text such as ‘tree#0’"),
        })?;
        self.sequence("of_tree", |table, _| table.of_tree(id).map(|record| record.id).collect())
    }
}

/// `record` as the extension API's, the nodes of its point as nodes that share
/// `tree`, the tree of the point.
pub(crate) fn ref_point_record_from_core<'s>(record: &CoreRefPointRecord, tree: &Arc<NodeTree<Flm>>) -> RefPointRecord<'s> {
    let range = record.span.range();
    RefPointRecord {
        id: record.id,
        point: ref_point_from_core(&record.point, tree),
        span: Span { start: range.start, end: range.end },
        construct: record.construct.clone(),
    }
}

// --- the resolutions ---------------------------------------------------------------------------

/// The extension API's [`RefResolutions`] over `flm-core`'s table.
pub(crate) struct RefResolutionsFacade<'t>(pub(crate) Held<'t, CoreRefResolutions>);

impl Sealed for RefResolutionsFacade<'_> {}

impl SitesCore for RefResolutionsFacade<'_> {
    fn site_from_value(&self, _: Token, method: &str, value: &Value) -> Result<SiteId, ExtError> {
        self.0.trees().site(method, value)
    }

    fn site_at(&self, _: Token, method: &str, tree: &str, node: usize, index: u32) -> Result<SiteId, ExtError> {
        self.0.trees().site_at(method, tree, node, index)
    }
}

impl RefResolutions for RefResolutionsFacade<'_> {
    fn site<'s>(&self, site: SiteId) -> Option<Resolution<'s>> {
        let resolution = self.0.table().site(site)?;
        Some(resolution_from_core(resolution, |id| self.0.trees().tree(id)))
    }

    fn sites(&self) -> Result<SiteResolutions, ExtError> {
        let (table, trees) = self.0.rows(REF_RESOLUTIONS, "sites", "site")?;
        let points = table.sites.values().filter_map(|resolution| match resolution {
            CoreResolution::Resolved { point, .. } => point.map(|point| point.addr.tree),
            CoreResolution::Unresolved { .. } => None,
        });
        Ok(SiteResolutions::new(Arc::clone(table), row_trees(trees, points)))
    }
}

/// `resolution` as the extension API's, the instances of its number source as
/// nodes of the tree of its point, which `tree` answers; no instance where
/// `tree` answers none.
pub(crate) fn resolution_from_core<'s>(
    resolution: &CoreResolution,
    tree: impl FnOnce(TreeId) -> Option<Arc<NodeTree<Flm>>>,
) -> Resolution<'s> {
    match resolution {
        CoreResolution::Resolved { point, href, display } => {
            let tree = point.and_then(|point| tree(point.addr.tree));
            Resolution::Resolved {
                point: *point,
                href: href.clone(),
                display: PointDisplay {
                    number: display.number.as_ref().map(|source| number_source_from_core(source, tree.as_ref())),
                    content: display.content.as_ref().map(tree_of),
                },
            }
        }
        CoreResolution::Unresolved { target } => Resolution::Unresolved { target: target.clone() },
    }
}

// --- the parsed texts of the metadata ----------------------------------------------------------

/// The extension API's [`ParsedMetadata`] over `flm-core`'s table: borrowed
/// from the store for a stage's context and a rule's lowerer, or copied for
/// the owned reading of a lowerer
/// ([`get_owned`](crate::sealed::LowererCore::get_owned)); a copy shares the
/// parsed trees.
pub(crate) struct ParsedMetadataFacade<'t> {
    table: Cow<'t, CoreParsedMetadata>,
}

impl<'t> ParsedMetadataFacade<'t> {
    /// The façade over `table`, borrowed or owned.
    pub(crate) fn new(table: Cow<'t, CoreParsedMetadata>) -> ParsedMetadataFacade<'t> {
        ParsedMetadataFacade { table }
    }
}

impl Sealed for ParsedMetadataFacade<'_> {}

impl ParsedMetadata for ParsedMetadataFacade<'_> {
    fn value_at(&self, path: &str) -> Option<Value> {
        // A guest reads `null` as no value: the two answers agree.
        self.table.meta().lookup(path).map(|(_, value)| value.clone()).filter(|value| !value.is_null())
    }

    fn text(&self, path: &str) -> Option<Box<dyn Tree>> {
        let (path, _) = self.table.meta().lookup(path)?;
        let text = self.table.text(&path)?;
        Some(Box::new(TreeFacade::new(Arc::clone(text.tree()))))
    }
}
