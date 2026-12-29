//! The tables of the [`refs`](super) feature. A table is typed data that one
//! stage writes beside the frozen trees and other stages read
//! ([`Table`]); each of these is identified by its dotted name:
//!
//! - [`LABELS`] (`flm.labels`, a [`Labels`]): for the identity of every label
//!   ([`LabelIdentity`]), the reference point that keeps it; the labels
//!   written more than once; and the labels refused because their point does
//!   not accept their type. The label scan writes it, from the reference
//!   points that the [`refpoints`](crate::stdlib::features::refpoints) feature
//!   recorded and the identities of their labels.
//! - [`ANCHORS`] (`flm.anchors`, an [`Anchors`]): the anchor of every
//!   reference point, or none. The anchors stage writes it.
//! - [`REF_TARGETS`] (`flm.refs.targets`, a [`RefTargets`]): for the identity
//!   of every label whose point received an anchor, the point that keeps it,
//!   its link target and what a reference to it shows. The anchors stage
//!   writes it, and the resolve stage reads it.
//! - [`REF_RESOLUTIONS`] (`flm.refs.resolutions`, a [`RefResolutions`]): the
//!   [`Resolution`] of every reference site. The resolve stage writes it, and
//!   the lowering rules of `\ref` and `\hyperref` read it.
//! - [`EXTERNAL_INDEX`] (`flm.refs.external-index`, an [`ExternalIndex`]):
//!   labels of *other* documents, by their identities. It is an external
//!   table, a table that no stage of the run writes: the caller installs its
//!   value when the run is constructed
//!   ([`Externals`](crate::core::run::Externals)), and the resolve stage reads
//!   it when the caller has installed it.
//!
//! The three tables of the identities themselves are defined in
//! [`identities`](super::identities).
//!
//! Every table iterates in an order fixed by its content (a map in key
//! order, a list in document order), so no hash-map order can reach a
//! projection, a diagnostic or a golden file. In a projection, a node address
//! is written by the projection context ([`ProjectCx::node_ref`]), a point or a
//! site as `<node>#<index>`, and content held as a synthesized value as its
//! plain text, which keeps a projection readable.

use std::collections::BTreeMap;
use std::sync::Arc;

use techy::core::node::NodeTree;
use techy::serialize::SerialValue;

use crate::model::addr::{NodeAddr, TreeId};
use crate::model::aspects::{Label, NumberSource, PointId};
use crate::model::names::RefKind;
use crate::core::data::store::AccessError;
use crate::core::data::table::{PieceClass, ProjectCx, SingletonTable, Table, TableName};
use crate::core::lowering::Lowerer;
use crate::lang::{Flm, FlmSpan};
use crate::stdlib::features::refpoints::{RefPointRecord, node_key, point_key, project_number};

use super::identities::LabelIdentity;

use crate::lang::text::plain_text;

/// The typed name of the label table, `flm.labels`, a [`Labels`], which the
/// label scan ([`SCAN`](super::SCAN)) writes.
pub const LABELS: TableName<Labels> = TableName::new("flm.labels");

/// The typed name of the anchors table, `flm.anchors`, an [`Anchors`], which
/// the anchors stage ([`ANCHORS_STAGE`](super::ANCHORS_STAGE)) writes.
///
/// An anchor is the identifier a link points at for a reference point:
/// `<type>-<label>` from the first label the point keeps,
/// `<prefix>--<title>` for an unlabeled heading, `<prefix>-<numbers>` for an
/// unlabeled point whose element asks for its number,
/// `<prefix>--<position><four letters>` for an unlabeled point whose element
/// asks for its position, or an identifier its element gives itself. The
/// anchors stage of the `refs` feature computes it once for every
/// point, and the backends write it as the link target (on HTML, the `id` of
/// the element and the `href` of a link after a `#`). See the [module
/// documentation of the feature](super#anchors) for the rules and
/// [`encode_anchor`](super::encode_anchor) for the encoding.
pub const ANCHORS: TableName<Anchors> = TableName::new("flm.anchors");

/// The typed name of the targets table, `flm.refs.targets`, a [`RefTargets`],
/// which the anchors stage ([`ANCHORS_STAGE`](super::ANCHORS_STAGE)) writes
/// and the resolve stage ([`RESOLVE`](super::RESOLVE)) reads.
pub const REF_TARGETS: TableName<RefTargets> = TableName::new("flm.refs.targets");

/// The typed name of the resolutions table, `flm.refs.resolutions`, a
/// [`RefResolutions`], which the resolve stage ([`RESOLVE`](super::RESOLVE))
/// writes and the lowering rules of references read.
pub const REF_RESOLUTIONS: TableName<RefResolutions> = TableName::new("flm.refs.resolutions");

/// The typed name of the external index, `flm.refs.external-index`, an
/// [`ExternalIndex`]: an external table, whose value the caller installs when
/// it constructs the run ([`Externals`](crate::core::run::Externals)), and
/// which no stage writes.
pub const EXTERNAL_INDEX: TableName<ExternalIndex> = TableName::new("flm.refs.external-index");

/// The identity of one reference site: the address of the node that declares
/// it and the site's index among that node's sites.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SiteId {
    /// The address of the node that declares the site.
    pub addr: NodeAddr,
    /// The site's index among the node's sites, in the order the node's
    /// [`Referencing`](crate::model::aspects::Referencing) aspect returns
    /// them.
    pub index: u32,
}

/// The two things a reference to a point may show, as the anchors stage
/// ([`ANCHORS_STAGE`](super::ANCHORS_STAGE)) records them: the number source
/// and the content that the [`RefPoint`](crate::model::aspects::RefPoint)
/// states, with the content copied out of the document.
///
/// A reference shows the first of them that exists: the point's number,
/// formatted where the reference is written, where the numbering feature
/// numbered the point; else the content; else the label the reference was
/// written with, as written. Whether the point was numbered is not recorded
/// here, because the numbering stage decides it for each run (a point that
/// states a number source is numbered wherever it can be); this holds the
/// number *source*, the counter and the counter style, and never a formatted
/// number.
///
/// The content is stored as a [synthesized
/// value](crate::guide::concepts_overview#synthesized-values), a small tree
/// held in the table, which the `\ref` rule brings up to date and splices into
/// the lowered tree.
#[derive(Debug, Clone, Default)]
pub struct PointDisplay {
    /// The point's number source (the counter and the counter style it is
    /// numbered by), where it can be numbered at all.
    pub number: Option<NumberSource>,
    /// The content the point shows where it has no number, as a synthesized
    /// value.
    pub content: Option<Arc<NodeTree<Flm>>>,
}

impl PointDisplay {
    /// Projects the display as `{number?: {counter, instances?, style,
    /// advance, number_format?}, content?: <plain text>}`. Each key is present
    /// only where the point states that thing: a point that can show nothing
    /// of its own projects as an empty map, a number source counted within no
    /// scoped instance has no `instances`, and one without a number template
    /// of its own has no `number_format`.
    ///
    /// `tree` is the tree of the node that carries the point, in which the
    /// instances (nodes of that tree) are rendered; a point of no tree of this
    /// run projects no instances.
    fn project(&self, cx: &dyn ProjectCx, tree: Option<TreeId>) -> SerialValue {
        let mut entries = Vec::with_capacity(2);
        if let Some(number) = &self.number {
            entries.push(("number".to_string(), project_number(cx, tree, number)));
        }
        if let Some(content) = &self.content {
            entries.push(("content".to_string(), SerialValue::Str(plain_text(content))));
        }
        SerialValue::Map(entries)
    }
}

/// A label of a reference point whose identity an earlier reference point
/// already keeps, as [`Labels`] records it. The label scan
/// ([`SCAN`](super::SCAN)) records the fact; the label check
/// ([`CHECK_LABELS`](super::CHECK_LABELS)) reports it as
/// `flm.refs.duplicate-label`.
#[derive(Debug, Clone)]
pub struct DuplicateLabel {
    /// The label as written for the later point.
    pub label: Label,
    /// The point that keeps the label (the first in document order).
    pub first: PointId,
    /// The later point, which has a label of the same identity.
    pub second: PointId,
    /// The span of the later point's node.
    pub span: FlmSpan,
}

/// A label whose type the point it was written for does not accept, as
/// [`Labels`] records it. The label scan ([`SCAN`](super::SCAN)) records the
/// fact; the label check ([`CHECK_LABELS`](super::CHECK_LABELS)) reports it as
/// `flm.refs.label-type-not-accepted`.
///
/// A refused label defines nothing: no reference resolves to the point through
/// it, and a point whose every label was refused gets no anchor.
#[derive(Debug, Clone)]
pub struct RefusedLabel {
    /// The label as written.
    pub label: Label,
    /// The point it was written for.
    pub point: PointId,
    /// That point's reference kind (`section`), which says what sort of place
    /// the label was written on.
    pub kind: RefKind,
    /// The label types the point does accept, in the order it declares them.
    pub accepted: Vec<String>,
    /// The span of the point's node.
    pub span: FlmSpan,
    /// The point's construct as the author wrote it
    /// ([`RefPointRecord::construct`]).
    pub construct: Option<String>,
}

/// The label table, `flm.labels` ([`LABELS`]): for the identity of every label
/// ([`LabelIdentity`]), the first point that has it; the labels written more
/// than once; and the labels refused because the point they were written for
/// does not accept their type.
///
/// The points themselves (their kinds, their labels as written, their anchor
/// policies) are held in the table of the
/// [`refpoints`](crate::stdlib::features::refpoints) feature,
/// [`REFPOINTS`](crate::stdlib::features::refpoints::REFPOINTS), which the
/// label scan ([`SCAN`](super::SCAN)) reads; this table holds what the labels
/// make of them.
#[derive(Debug, Clone, Default)]
pub struct Labels {
    /// From the identity of a label to the point that keeps it.
    pub by_label: BTreeMap<LabelIdentity, PointId>,
    /// The labels written more than once, in document order of the later
    /// point.
    pub duplicates: Vec<DuplicateLabel>,
    /// The labels whose type the point they were written for does not accept,
    /// in document order of that point.
    pub refused: Vec<RefusedLabel>,
}

impl Labels {
    /// Records the labels of a point. `identities` holds the identities of
    /// the labels, in the order of the labels
    /// ([`LabelIdentities::point`](super::LabelIdentities::point)).
    ///
    /// The identity of each label joins the index unless the label is a
    /// written label whose type the point does not accept (a refusal is then
    /// recorded; the point's
    /// [computed](crate::model::aspects::RefPoint::computed) labels are not
    /// checked) or an earlier point already keeps the identity (a duplicate is
    /// then recorded). A label for which `identities` holds nothing is
    /// skipped. The label scan records the points in document order, so that
    /// the first point that has an identity keeps it.
    pub fn insert(&mut self, record: &RefPointRecord, identities: &[LabelIdentity]) {
        let point = &record.point;
        for (at, (label, identity)) in point.labels.iter().zip(identities).enumerate() {
            if at >= point.computed && !point.accepts.accepts(&label.ref_type) {
                self.refused.push(RefusedLabel {
                    label: label.clone(),
                    point: record.id,
                    kind: point.kind.clone(),
                    accepted: point.accepts.listed().unwrap_or(&[]).to_vec(),
                    span: record.span.clone(),
                    construct: record.construct.clone(),
                });
                continue;
            }
            match self.by_label.get(identity) {
                Some(first) if *first == record.id => {}
                Some(first) => self.duplicates.push(DuplicateLabel {
                    label: label.clone(),
                    first: *first,
                    second: record.id,
                    span: record.span.clone(),
                }),
                None => {
                    self.by_label.insert(identity.clone(), record.id);
                }
            }
        }
    }
}

impl Table for Labels {
    /// The label scan runs once for the document and writes one table piece;
    /// a table piece absorbed after another keeps the labels of the earlier
    /// one, as a later point would.
    fn absorb(&mut self, piece: Labels) {
        for (identity, point) in piece.by_label {
            self.by_label.entry(identity).or_insert(point);
        }
        self.duplicates.extend(piece.duplicates);
        self.refused.extend(piece.refused);
    }

    /// Projects the table as `{labels: {<identity>: <point>}, duplicates: […],
    /// refused: […]}`, with each identity in its [text
    /// form](LabelIdentity#the-text-form).
    fn project(&self, cx: &dyn ProjectCx) -> SerialValue {
        let labels = self
            .by_label
            .iter()
            .map(|(identity, id)| (identity.to_string(), SerialValue::Str(point_key(cx, *id))))
            .collect();
        let duplicates = self
            .duplicates
            .iter()
            .map(|dup| {
                SerialValue::Map(vec![
                    ("label".to_string(), SerialValue::Str(dup.label.to_string())),
                    ("first".to_string(), SerialValue::Str(point_key(cx, dup.first))),
                    ("second".to_string(), SerialValue::Str(point_key(cx, dup.second))),
                ])
            })
            .collect();
        let refused = self
            .refused
            .iter()
            .map(|refusal| {
                let accepted = refusal
                    .accepted
                    .iter()
                    .map(|one| SerialValue::Str(one.clone()))
                    .collect();
                SerialValue::Map(vec![
                    ("label".to_string(), SerialValue::Str(refusal.label.to_string())),
                    ("point".to_string(), SerialValue::Str(point_key(cx, refusal.point))),
                    ("kind".to_string(), SerialValue::Str(refusal.kind.to_string())),
                    ("accepted".to_string(), SerialValue::List(accepted)),
                ])
            })
            .collect();
        SerialValue::Map(vec![
            ("labels".to_string(), SerialValue::Map(labels)),
            ("duplicates".to_string(), SerialValue::List(duplicates)),
            ("refused".to_string(), SerialValue::List(refused)),
        ])
    }

    /// A label states a fact about the document, which a [synthesized
    /// value](crate::guide::concepts_overview#synthesized-values) (a small
    /// tree a stage builds during a run) may never state.
    fn piece_class(&self) -> PieceClass {
        if self.by_label.is_empty() && self.duplicates.is_empty() && self.refused.is_empty() {
            PieceClass::Empty
        } else {
            PieceClass::DocumentFact
        }
    }
}

impl SingletonTable for Labels {
    const NAME: &'static str = "flm.labels";
}

/// The anchors table, `flm.anchors` ([`ANCHORS`]): every reference point of
/// the document with the anchor the anchors stage
/// ([`ANCHORS_STAGE`](super::ANCHORS_STAGE)) computed for it, or no anchor
/// when the point has nothing to form one from (no label it keeps, under a
/// policy that needs one) or when an earlier point already holds the same one.
///
/// A point that the table does not hold at all is a point the stage never
/// saw. The stage gives an anchor to the points of the document's trees only:
/// a point inside a
/// [synthesized value](crate::guide::concepts_overview#synthesized-values)
/// (a value states no label, and no table of contents lists it) has no
/// anchor, and its absence is not reported. The read of a node's own point
/// is therefore [`Anchors::id`], which answers none, with no report, both for
/// such a point and for a point that received no anchor. A lowering rule
/// makes that read with [`own_anchor`]; a function given the table as a
/// value, because a stage and a rule call it alike, calls [`Anchors::id`]
/// itself, as [`line_frames`](crate::stdlib::features::math::frame::line_frames)
/// of the `math` feature does for the lines of a display-math environment.
/// [`Anchors::lookup`] tells the two cases apart, for a consumer that asks
/// about the point of another node (an entry of a table of contents).
#[derive(Debug, Clone, Default)]
pub struct Anchors {
    /// From a point to its anchor; `None` for a point that received none.
    pub ids: BTreeMap<PointId, Option<String>>,
}

impl Anchors {
    /// The anchor of a point: `None` both for a point the stage never saw and
    /// for one that received no anchor. This is the read of a node's own
    /// point: a lowering rule makes it through [`own_anchor`], and a function
    /// given the table as a value calls `id` directly. A consumer that must
    /// tell the two cases apart calls [`Anchors::lookup`].
    pub fn id(&self, point: PointId) -> Option<&str> {
        self.ids.get(&point).and_then(|id| id.as_deref())
    }

    /// What the table holds for a point: `None` when the stage never saw the
    /// point, `Some(None)` when it saw it and gave it no anchor (no label to
    /// form it from, or a collision with an earlier point), and
    /// `Some(Some(id))` when it gave it the anchor `id`.
    pub fn lookup(&self, point: PointId) -> Option<Option<&str>> {
        self.ids.get(&point).map(|id| id.as_deref())
    }
}

/// The anchor of `point`, a reference point of the node a lowering rule is
/// lowering, for the rule to write as the node's link target: the anchor the
/// anchors stage ([`ANCHORS_STAGE`](super::ANCHORS_STAGE)) gave the point, or
/// `None` where the point received none, where the anchors table does not
/// hold the point (a point inside a
/// [synthesized value](crate::guide::concepts_overview#synthesized-values)),
/// and where no stage of the plan computes the table (a registry without
/// this feature). Nothing is reported in any of these cases.
///
/// It is [`Anchors::id`] on the table that the rule's lowerer answers for
/// [`ANCHORS`]: the two are one read.
///
/// The rule declares [`ANCHORS`] as an optional read
/// ([`LoweringDecl::reads_opt`](crate::core::lowering::LoweringDecl::reads_opt)).
///
/// # Errors
///
/// [`AccessError`] when the rule did not declare its read of [`ANCHORS`].
pub fn own_anchor(lw: &dyn Lowerer, point: PointId) -> Result<Option<String>, AccessError> {
    Ok(lw.get(ANCHORS)?.and_then(|anchors| anchors.id(point)).map(String::from))
}

impl Table for Anchors {
    fn absorb(&mut self, piece: Anchors) {
        self.ids.extend(piece.ids);
    }

    /// Serializes the table as a map with one entry for each reference point.
    /// The key of an entry is `<node>#<index>`, as in the serialized table of
    /// reference points, such as `flm.heading@7:1 tree#0/5#0`. The value is the
    /// anchor of the reference point, such as `sec-intro`, or `null` if the
    /// reference point has no anchor.
    fn project(&self, cx: &dyn ProjectCx) -> SerialValue {
        SerialValue::Map(
            self.ids
                .iter()
                .map(|(id, anchor)| {
                    let value = match anchor {
                        Some(anchor) => SerialValue::Str(anchor.clone()),
                        None => SerialValue::Null,
                    };
                    (point_key(cx, *id), value)
                })
                .collect(),
        )
    }

    fn piece_class(&self) -> PieceClass {
        if self.ids.is_empty() { PieceClass::Empty } else { PieceClass::DocumentFact }
    }
}

impl SingletonTable for Anchors {
    const NAME: &'static str = "flm.anchors";
}

/// What a label resolves to inside the document: the point that keeps it,
/// the link target (`#` followed by the anchor) and what a reference to it
/// shows.
#[derive(Debug, Clone)]
pub struct RefTarget {
    /// The point that keeps the label.
    pub point: PointId,
    /// The link target, `#<anchor>`.
    pub href: String,
    /// What a reference to the point shows.
    pub display: PointDisplay,
}

/// The targets table, `flm.refs.targets` ([`REF_TARGETS`]): from the identity
/// of a label ([`LabelIdentity`]) to what it resolves to inside the document.
/// It combines the label table and the anchors, and the anchors stage
/// ([`ANCHORS_STAGE`](super::ANCHORS_STAGE)), which runs once for the
/// document, writes it. A label whose point received no anchor (a point that
/// lost an anchor collision, or that has nothing to form an anchor from) has
/// no entry, so a reference to it resolves to nothing in the document.
///
/// The combination is a table of its own so that the resolve stage
/// ([`RESOLVE`](super::RESOLVE)) can read it over a synthesized value. The
/// resolve stage runs once per tree, so [value
/// catch-up](crate::guide::concepts_overview#value-catch-up) runs it again
/// over a synthesized value, and the per-tree tables it then reads are those
/// of that value. The table of reference points, `flm.refpoints`, is one of
/// them: inside a synthesized value it holds the value's own points, usually
/// none. This table is written by a stage that runs once for the document,
/// which value catch-up never runs again, so the resolve stage reads the
/// document's targets even over a synthesized value. Any other table that
/// holds facts about the whole document and that a per-tree stage must read
/// over a synthesized value needs the same arrangement.
#[derive(Debug, Clone, Default)]
pub struct RefTargets {
    /// From the identity of a label to its target.
    pub by_label: BTreeMap<LabelIdentity, RefTarget>,
}

impl Table for RefTargets {
    fn absorb(&mut self, piece: RefTargets) {
        self.by_label.extend(piece.by_label);
    }

    /// Serializes the table as a map from the [text
    /// form](LabelIdentity#the-text-form) of each identity, such as
    /// `sec:intro`, to a map with the following entries:
    ///
    /// - `point`: the reference point that keeps the identity, as `<node>#<index>`.
    /// - `href`: the link target, such as `#sec-intro`.
    /// - `display`: a map with the entries `number` and `content`, each present
    ///   only if the reference point has it. `number` is the number source, with
    ///   the entries `counter`, `style` and `advance`, and with `instances` and
    ///   `number_format` where the number source has them. `content` is the plain
    ///   text of the content that a reference displays when the reference point
    ///   has no number.
    fn project(&self, cx: &dyn ProjectCx) -> SerialValue {
        SerialValue::Map(
            self.by_label
                .iter()
                .map(|(identity, target)| {
                    (
                        identity.to_string(),
                        SerialValue::Map(vec![
                            ("point".to_string(), SerialValue::Str(point_key(cx, target.point))),
                            ("href".to_string(), SerialValue::Str(target.href.clone())),
                            (
                                "display".to_string(),
                                target.display.project(cx, Some(target.point.addr.tree)),
                            ),
                        ]),
                    )
                })
                .collect(),
        )
    }

    fn piece_class(&self) -> PieceClass {
        if self.by_label.is_empty() { PieceClass::Empty } else { PieceClass::DocumentFact }
    }
}

impl SingletonTable for RefTargets {
    const NAME: &'static str = "flm.refs.targets";
}

/// How one reference site resolved.
#[derive(Debug, Clone)]
pub enum Resolution {
    /// The target was found: in the document (`point` set) or in the external
    /// index (`point` absent).
    Resolved {
        /// The point, for a target inside the document.
        point: Option<PointId>,
        /// The link target: `#<anchor>` for a point, the index's target
        /// otherwise.
        href: String,
        /// What the site displays.
        display: PointDisplay,
    },
    /// No point of the document and no target of the external index carries
    /// the identity of the target; the resolve stage
    /// ([`RESOLVE`](super::RESOLVE)) reported `flm.refs.unresolved`.
    Unresolved {
        /// The label the site points at, as written.
        target: Label,
    },
}

/// The resolutions table, `flm.refs.resolutions` ([`REF_RESOLUTIONS`]): how
/// every reference site resolved, for every node whose element carries the
/// [`Referencing`](crate::model::aspects::Referencing) aspect. A site whose
/// target has the answer [`TargetIdentity::AtUse`](super::TargetIdentity::AtUse)
/// has no entry.
#[derive(Debug, Clone, Default)]
pub struct RefResolutions {
    /// From a site to its resolution.
    pub sites: BTreeMap<SiteId, Resolution>,
}

impl RefResolutions {
    /// The resolution of a site, or `None` for a site this table does not
    /// hold.
    pub fn site(&self, site: SiteId) -> Option<&Resolution> {
        self.sites.get(&site)
    }
}

impl Table for RefResolutions {
    fn absorb(&mut self, piece: RefResolutions) {
        self.sites.extend(piece.sites);
    }

    /// Serializes the table as a map with one entry for each reference site. The
    /// key of an entry is `<node>#<index>`, where `<index>` is the index of the
    /// site among the sites of the node. The value is a map with one entry:
    ///
    /// - `resolved`, for a site whose target was found: a map with the entries
    ///   `point`, `href` and `display`, as in the serialized table of targets
    ///   ([`RefTargets`]). `point` is the text `external` for a target of the
    ///   external index.
    /// - `unresolved`, for a site whose target was not found: the label of the
    ///   target.
    fn project(&self, cx: &dyn ProjectCx) -> SerialValue {
        SerialValue::Map(
            self.sites
                .iter()
                .map(|(id, resolution)| {
                    let key = format!("{}#{}", node_key(cx, id.addr), id.index);
                    let value = match resolution {
                        Resolution::Resolved { point, href, display } => SerialValue::Map(vec![(
                            "resolved".to_string(),
                            SerialValue::Map(vec![
                                (
                                    "point".to_string(),
                                    match point {
                                        Some(point) => SerialValue::Str(point_key(cx, *point)),
                                        None => SerialValue::Str("external".to_string()),
                                    },
                                ),
                                ("href".to_string(), SerialValue::Str(href.clone())),
                                (
                                    "display".to_string(),
                                    display.project(cx, point.map(|point| point.addr.tree)),
                                ),
                            ]),
                        )]),
                        Resolution::Unresolved { target } => SerialValue::Map(vec![(
                            "unresolved".to_string(),
                            SerialValue::Str(target.to_string()),
                        )]),
                    };
                    (key, value)
                })
                .collect(),
        )
    }
}

impl SingletonTable for RefResolutions {
    const NAME: &'static str = "flm.refs.resolutions";
}

/// A target of the external index: where a link to a label of another
/// document leads, and what a reference to it shows. What it shows is content
/// (a synthesized value), not a string, so that a reference to another
/// document is rendered the same way as one inside this document.
#[derive(Debug, Clone)]
pub struct ExternalTarget {
    /// The link target, as the caller wants it written (`other.html#sec`).
    pub href: String,
    /// The content a reference shows, as a synthesized value. Build it by
    /// parsing the text with the registry's language
    /// ([`parse_fragment`](crate::lang::parse_fragment)) and copying the
    /// parsed nodes with [`value_of`](super::value_of), as in
    /// `value_of(&nodes, &root, registry.lang().guard())`, where `root` is the
    /// root of the parsed tree and `nodes` its children.
    pub display: Arc<NodeTree<Flm>>,
}

/// The external index, `flm.refs.external-index` ([`EXTERNAL_INDEX`]): from
/// the identity of a label of another document ([`LabelIdentity`]) to its
/// target.
///
/// An embedding program that processes several documents installs it when it
/// constructs a run ([`Externals`](crate::core::run::Externals)); no stage
/// writes it. The resolve stage ([`RESOLVE`](super::RESOLVE)) reads it when
/// the caller has installed it and looks the identity of a target up there
/// only when no point of the document carries it; a run without it has no
/// external labels.
///
/// To install one, build it with [`ExternalIndex::new`] and
/// [`with`](ExternalIndex::with), one [`ExternalTarget`] per label, and pass
/// it as `Externals::none().install_unstamped(EXTERNAL_INDEX, index)`
/// ([`Externals::install_unstamped`](crate::core::run::Externals::install_unstamped))
/// when the run is constructed.
#[derive(Debug, Clone, Default)]
pub struct ExternalIndex {
    /// From the identity of a label to its target.
    pub targets: BTreeMap<LabelIdentity, ExternalTarget>,
}

impl ExternalIndex {
    /// An empty index.
    pub fn new() -> ExternalIndex {
        ExternalIndex::default()
    }

    /// Builder: adds a target, replacing any target already held for the same
    /// identity. `identity` is the identity of the label, or a [`Label`],
    /// which stands for its identity without a scope.
    pub fn with(
        mut self,
        identity: impl Into<LabelIdentity>,
        target: ExternalTarget,
    ) -> ExternalIndex {
        self.targets.insert(identity.into(), target);
        self
    }
}

impl Table for ExternalIndex {
    fn absorb(&mut self, piece: ExternalIndex) {
        self.targets.extend(piece.targets);
    }

    /// Serializes the table as a map from the [text
    /// form](LabelIdentity#the-text-form) of each identity to a map with the
    /// entries `href` (the link target) and `display` (the plain text of the
    /// content that a reference shows).
    fn project(&self, _cx: &dyn ProjectCx) -> SerialValue {
        SerialValue::Map(
            self.targets
                .iter()
                .map(|(identity, target)| {
                    (
                        identity.to_string(),
                        SerialValue::Map(vec![
                            ("href".to_string(), SerialValue::Str(target.href.clone())),
                            ("display".to_string(), SerialValue::Str(plain_text(&target.display))),
                        ]),
                    )
                })
                .collect(),
        )
    }

    fn piece_class(&self) -> PieceClass {
        if self.targets.is_empty() { PieceClass::Empty } else { PieceClass::DocumentFact }
    }
}

impl SingletonTable for ExternalIndex {
    const NAME: &'static str = "flm.refs.external-index";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::aspects::{AcceptedRefTypes, AnchorPolicy, RefPoint};
    use crate::model::doc::FragmentLayout;
    use crate::lang::{FlmOrigin, LangInputs, ParseOptions, build_language, parse_fragment};
    use techy::core::node::NodeId;
    use techy::source::{Source, SourceSpan};

    /// The root's id of a parse under the bare language: a point needs a node
    /// address, and node ids come from trees only.
    fn root_id() -> NodeId {
        let lang = build_language(LangInputs::new());
        let source = Arc::new(Source::new("x").with_origin(FlmOrigin::none()));
        let fragment =
            parse_fragment(&lang, source, FragmentLayout::default(), &ParseOptions::default())
                .expect("a parse of `x`");
        fragment.tree().root().id()
    }

    fn span() -> FlmSpan {
        let source = Arc::new(Source::new("").with_origin(FlmOrigin::none()));
        SourceSpan::new(&source, 0..0)
    }

    /// A point of the root node at the given point index (distinct points of
    /// one node, since the test needs distinct identities only).
    fn record(root: NodeId, index: u32, labels: &[&str]) -> RefPointRecord {
        RefPointRecord {
            id: PointId { addr: NodeAddr::new(TreeId::tree(0), root), index },
            point: RefPoint {
                kind: RefKind::from("section"),
                labels: labels.iter().map(|l| Label::parse(l).unwrap()).collect(),
                malformed: Vec::new(),
                computed: 0,
                anchor: AnchorPolicy::Auto { prefix: "sec".to_string() },
                number: None,
                content: None,
                accepts: AcceptedRefTypes::Any,
            },
            span: span(),
            construct: None,
        }
    }

    /// The labels of `record` under the standard rule, recorded in `labels`.
    fn insert(labels: &mut Labels, record: &RefPointRecord) {
        let identities: Vec<LabelIdentity> =
            record.point.labels.iter().cloned().map(LabelIdentity::from).collect();
        labels.insert(record, &identities);
    }

    #[test]
    fn a_repeated_label_is_recorded_as_a_duplicate_keeping_the_first_point() {
        let root = root_id();
        let (first, second) = (record(root, 1, &["sec:a"]), record(root, 2, &["sec:a", "sec:b"]));
        let mut labels = Labels::default();
        insert(&mut labels, &first);
        insert(&mut labels, &second);
        assert_eq!(labels.by_label[&Label::new("sec", "a").into()], first.id);
        assert_eq!(labels.by_label[&Label::new("sec", "b").into()], second.id);
        assert_eq!(labels.duplicates.len(), 1);
        assert_eq!(labels.duplicates[0].second, second.id);
    }

    #[test]
    fn a_labels_piece_states_a_document_fact_only_when_it_holds_a_label() {
        let root = root_id();
        assert_eq!(Labels::default().piece_class(), PieceClass::Empty);
        let mut unlabeled = Labels::default();
        insert(&mut unlabeled, &record(root, 1, &[]));
        assert_eq!(unlabeled.piece_class(), PieceClass::Empty);
        let mut labeled = Labels::default();
        insert(&mut labeled, &record(root, 1, &["sec:a"]));
        assert_eq!(labeled.piece_class(), PieceClass::DocumentFact);
    }

    #[test]
    fn the_anchors_table_tells_an_unseen_point_from_one_without_an_anchor() {
        let root = root_id();
        let seen = PointId { addr: NodeAddr::new(TreeId::tree(0), root), index: 1 };
        let collided = PointId { addr: NodeAddr::new(TreeId::tree(0), root), index: 2 };
        let unseen = PointId { addr: NodeAddr::new(TreeId::tree(0), root), index: 3 };
        let mut anchors = Anchors::default();
        anchors.ids.insert(seen, Some("sec-intro".to_string()));
        anchors.ids.insert(collided, None);
        assert_eq!(anchors.id(seen), Some("sec-intro"));
        assert_eq!(anchors.id(collided), None);
        assert_eq!(anchors.lookup(collided), Some(None));
        assert_eq!(anchors.lookup(unseen), None);
    }
}
