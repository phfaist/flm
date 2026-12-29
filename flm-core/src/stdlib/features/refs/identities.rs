//! The identity of a label: the value by which two mentions of a label are
//! the same label or two different labels, the tables that hold the
//! identities, and the stages of the [`refs`](super) feature that write them.
//!
//! A document mentions a label in two ways. A [reference
//! point](crate::model::aspects::RefPoint) has labels, and a [reference
//! site](crate::model::aspects::RefSite) has a target, the label that it
//! refers to. Each mention is a *written label*, a text of the form
//! `type:label` ([`Label`]). Whether two mentions are the same label is
//! decided by their identities ([`LabelIdentity`]), and not by their texts:
//!
//! - The table [`LABEL_IDENTITIES`] (`flm.refs.label-identities`, a
//!   [`LabelIdentities`]) holds the identity of each label of each reference
//!   point.
//! - The table [`TARGET_IDENTITIES`] (`flm.refs.target-identities`, a
//!   [`TargetIdentities`]) holds the identity of the target of each reference
//!   site.
//!
//! The other stages of the feature read the identities in these tables, at
//! the address of the reference point or of the reference site. They compare
//! identities to find the duplicate labels and to resolve the references. The
//! written label is used for the diagnostic messages, for the text that an
//! unresolved reference displays, and for the checks on the label type.
//!
//! A text that is not of the form `type:label` is not a label and has no
//! identity.
//!
//! # A target inside a synthesized value
//!
//! A [synthesized value](crate::guide::concepts_overview#synthesized-values) can
//! show content of the document a second time, such as the title of a heading
//! that a `\ref` displays. A reference in such a copy means the label that it
//! means where it is written. The copy, however, does not stand at that place:
//! the nodes that surround it differ. The identity of its target is therefore
//! read at the place where the target is written:
//!
//! - The stage [`PLACE_TARGETS`] writes the table [`TARGET_PLACES`]
//!   (`flm.refs.target-places`, a [`TargetPlaces`]), which holds the identities
//!   of the targets of the document by the place where each target is written.
//! - The function [`target_identity`] returns the identity of the target of any
//!   reference site. For a node of a value that copies a node of the document,
//!   it returns the identity from this table. For any other node, it returns
//!   the identity that [`TARGET_IDENTITIES`] holds for the site.
//!
//! A stage or a lowering rule that needs the identity of a target calls
//! [`target_identity`], and does not read the two tables itself.
//!
//! # The standard rule
//!
//! A *rule* is what decides the identities: a pair of stages that write the
//! two tables. The two stages of this feature, [`IDENTIFY_LABELS`] and
//! [`IDENTIFY_TARGETS`], apply the standard rule. Each mention receives the
//! identity without a scope whose label is the written label, so two mentions
//! are the same label exactly when their written labels are equal.
//!
//! # Supplying another rule
//!
//! Another rule can, for instance, make the labels of some types local to the
//! source or to the environment in which they are written. A feature supplies
//! such a rule by registering two stages of its own that write the two
//! tables. The registry then holds two writers of each table, and the plan
//! request prefers the stages of the rule
//! ([`Overrides::prefer`](crate::core::plan::Overrides::prefer), or the
//! preferences of a workflow). The author of a rule observes the following:
//!
//! 1. A label and every reference that is meant for it receive equal
//!    identities. Nothing else connects a reference to a label.
//! 2. An identity depends on the document and on the place where the label is
//!    written, and never on the output or on the render options. The tables
//!    are computed before an output format is chosen.
//! 3. The scopes are the same from one run to the next, because the anchor of
//!    a label contains its scope ([`identity_anchor`](super::identity_anchor)).
//! 4. A stage of a rule may read the node (its source, its ancestors) and any
//!    table that it declares, provided that this table does not depend on the
//!    table that the stage writes. The stage for the targets may read the
//!    label table [`LABELS`](super::LABELS), for instance to look for a label
//!    in the nearest scope first.
//! 5. Both stages run once for each tree ([`Scope::PerTree`]). [Value
//!    catch-up](crate::guide::concepts_overview#value-catch-up) therefore runs
//!    the stage for the targets over each [synthesized
//!    value](crate::guide::concepts_overview#synthesized-values) that contains
//!    references. There, the stage decides from what a node carries: its span
//!    and its source, which lead to the use site of an expansion
//!    ([`written_origin`](crate::lang::written_origin)). It answers
//!    [`TargetIdentity::AtUse`] for a target in the text of a user definition
//!    itself, if the identity depends on where the definition is used. Its
//!    answer for a node that copies a node of the document is not read
//!    ([above](self#a-target-inside-a-synthesized-value)).
//! 6. The two stages belong together: a plan request that prefers one of them
//!    also prefers the other.
//!
//! The stage for the labels writes one identity for each label of
//! [`RefPoint::labels`](crate::model::aspects::RefPoint::labels), in the same
//! order, and the stage for the targets writes one entry for each reference
//! site. If an identity is missing, the stage that reads it reports
//! [`StageFailed`](super::StageFailed). The label then defines nothing, and
//! the reference is unresolved.

use std::collections::BTreeMap;
use std::fmt;

use techy::serialize::SerialValue;
use techy::source::SourceOrigin;

use crate::core::data::store::StageOut;
use crate::core::data::table::{PieceClass, ProjectCx, SingletonTable, Table, TableName};
use crate::core::plan::PlanCx;
use crate::core::run::StageCx;
use crate::core::stage::{Effect, Needs, Scope, Stage, StageDecl};
use crate::lang::FlmSpan;
use crate::model::aspects::{Label, PointId, Referencing};
use crate::stdlib::features::index::ELEMENT_INDEX;
use crate::stdlib::features::numbering::PlaceKey;
use crate::stdlib::features::refpoints::{REFPOINTS, node_key, point_key};

use super::stages::{point_index, stage_failed};
use super::tables::SiteId;

/// The name of the stage that writes [`LABEL_IDENTITIES`] by the standard
/// rule, `flm.refs.identify-labels`.
///
/// The stage runs once for each tree and reads the reference points
/// ([`REFPOINTS`]). See the [module documentation](self#the-standard-rule).
pub const IDENTIFY_LABELS: &str = "flm.refs.identify-labels";

/// The name of the stage that writes [`TARGET_IDENTITIES`] by the standard
/// rule, `flm.refs.identify-targets`.
///
/// The stage runs once for each tree, including each synthesized value that
/// [value catch-up](crate::guide::concepts_overview#value-catch-up) brings up
/// to date. It reads the element index ([`ELEMENT_INDEX`]) to find the nodes
/// that have reference sites. See the [module
/// documentation](self#the-standard-rule).
pub const IDENTIFY_TARGETS: &str = "flm.refs.identify-targets";

/// The typed name of the table of the identities of the labels,
/// `flm.refs.label-identities`, a [`LabelIdentities`]. The stage
/// [`IDENTIFY_LABELS`] writes it, or the stage of [another
/// rule](self#supplying-another-rule).
pub const LABEL_IDENTITIES: TableName<LabelIdentities> =
    TableName::new("flm.refs.label-identities");

/// The typed name of the table of the identities of the targets,
/// `flm.refs.target-identities`, a [`TargetIdentities`]. The stage
/// [`IDENTIFY_TARGETS`] writes it, or the stage of [another
/// rule](self#supplying-another-rule).
pub const TARGET_IDENTITIES: TableName<TargetIdentities> =
    TableName::new("flm.refs.target-identities");

/// The name of the stage that writes [`TARGET_PLACES`],
/// `flm.refs.place-targets`.
///
/// The stage runs once for the document. It reads the identities of the targets
/// ([`TARGET_IDENTITIES`]) and records each of them at the span of its node. It
/// belongs to no rule: it serves every rule alike.
pub const PLACE_TARGETS: &str = "flm.refs.place-targets";

/// The typed name of the table of the identities of the targets by the place
/// where each target is written, `flm.refs.target-places`, a
/// [`TargetPlaces`]. The stage [`PLACE_TARGETS`] writes it, and
/// [`target_identity`] reads it.
pub const TARGET_PLACES: TableName<TargetPlaces> = TableName::new("flm.refs.target-places");

/// The identity of a label: two mentions of a label are the same label
/// exactly when their identities are equal.
///
/// An identity has two parts, an optional scope and a [`Label`], and two
/// identities are equal when both parts are equal. The identity without a
/// scope of a written label is the one that the [standard
/// rule](self#the-standard-rule) gives; `LabelIdentity::from(label)` returns
/// it. The library does not interpret a scope. The label of an identity can
/// differ from the written label, if the rule that made the identity chose
/// so.
///
/// # The text form
///
/// The `Display` implementation writes the text form of an identity. Without
/// a scope, it is the text of the label, `type:label`. With a scope, it is
/// `:scope:type:label`, where each colon inside the scope is doubled. For
/// labels of the form that [`Label::parse`] reads, two different identities
/// have different text forms: a label type is not empty and contains no
/// colon.
///
/// # Examples
///
/// ```
/// use flm_core::model::aspects::Label;
/// use flm_core::stdlib::features::refs::LabelIdentity;
///
/// let label = Label::new("eq", "x");
/// let unscoped = LabelIdentity::from(label.clone());
/// let scoped = LabelIdentity::scoped("code/css", label);
/// assert_ne!(unscoped, scoped);
/// assert_eq!(unscoped.to_string(), "eq:x");
/// assert_eq!(scoped.to_string(), ":code/css:eq:x");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LabelIdentity {
    // The identities without a scope sort first, in the order of their labels.
    scope: Option<String>,
    label: Label,
}

impl LabelIdentity {
    /// Returns the identity with the scope `scope` and the label `label`.
    pub fn scoped(scope: impl Into<String>, label: Label) -> LabelIdentity {
        LabelIdentity { scope: Some(scope.into()), label }
    }

    /// Returns the scope, or `None` for an identity without a scope.
    pub fn scope(&self) -> Option<&str> {
        self.scope.as_deref()
    }

    /// Returns the label.
    pub fn label(&self) -> &Label {
        &self.label
    }
}

impl From<Label> for LabelIdentity {
    /// Returns the identity without a scope of `label`.
    fn from(label: Label) -> LabelIdentity {
        LabelIdentity { scope: None, label }
    }
}

impl fmt::Display for LabelIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.scope {
            Some(scope) => write!(f, ":{}:{}", scope.replace(':', "::"), self.label),
            None => self.label.fmt(f),
        }
    }
}

/// The table of the identities of the labels, `flm.refs.label-identities`
/// ([`LABEL_IDENTITIES`]).
#[derive(Debug, Clone, Default)]
pub struct LabelIdentities {
    /// From each reference point that has labels to the identities of its
    /// labels, in the order of
    /// [`RefPoint::labels`](crate::model::aspects::RefPoint::labels). The
    /// computed labels are included.
    pub by_point: BTreeMap<PointId, Vec<LabelIdentity>>,
}

impl LabelIdentities {
    /// Returns the identities of the labels of the reference point `point`,
    /// in the order of its labels. Returns an empty slice for a reference
    /// point that the table does not contain, such as one without labels.
    pub fn point(&self, point: PointId) -> &[LabelIdentity] {
        self.by_point.get(&point).map(Vec::as_slice).unwrap_or_default()
    }
}

impl Table for LabelIdentities {
    fn absorb(&mut self, piece: LabelIdentities) {
        self.by_point.extend(piece.by_point);
    }

    /// Serializes the table as a map with one entry for each reference point
    /// that has labels. The key of an entry is `<node>#<index>`, as in the
    /// serialized table of reference points. The value is the list of the
    /// identities of the labels, each in its [text
    /// form](LabelIdentity#the-text-form).
    fn project(&self, cx: &dyn ProjectCx) -> SerialValue {
        SerialValue::Map(
            self.by_point
                .iter()
                .map(|(point, identities)| {
                    let texts =
                        identities.iter().map(|one| SerialValue::Str(one.to_string())).collect();
                    (point_key(cx, *point), SerialValue::List(texts))
                })
                .collect(),
        )
    }

    /// The identity of a label states a fact about the document, as the label
    /// itself does. A synthesized value may not state it.
    fn piece_class(&self) -> PieceClass {
        if self.by_point.is_empty() { PieceClass::Empty } else { PieceClass::DocumentFact }
    }
}

impl SingletonTable for LabelIdentities {
    const NAME: &'static str = "flm.refs.label-identities";
}

/// What [`TargetIdentities`] holds for the target of one reference site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetIdentity {
    /// The target has this identity.
    Identity(LabelIdentity),
    /// The target is written in the text of a user definition itself, and its
    /// identity depends on where the definition is used. It has no identity
    /// at the place where it is written: the resolve stage
    /// ([`RESOLVE`](super::RESOLVE)) records no resolution for the reference
    /// site and reports nothing. The helper that spells the target in the
    /// recomposed LaTeX ([`target_spelling`](super::target_spelling)) returns
    /// [`LowerError::NeedsUseSite`](crate::core::lowering::LowerError::NeedsUseSite),
    /// and each use site of the definition is then expanded.
    ///
    /// The [standard rule](self#the-standard-rule) never gives this answer.
    AtUse,
}

impl TargetIdentity {
    /// Serializes what a table holds for a target: the [text
    /// form](LabelIdentity#the-text-form) of the identity, or the text `at-use`
    /// for [`TargetIdentity::AtUse`]. A text form always contains a colon, so
    /// the two cannot be confused.
    fn project(&self) -> SerialValue {
        SerialValue::Str(match self {
            TargetIdentity::Identity(identity) => identity.to_string(),
            TargetIdentity::AtUse => "at-use".to_string(),
        })
    }
}

/// The table of the identities of the targets, `flm.refs.target-identities`
/// ([`TARGET_IDENTITIES`]).
#[derive(Debug, Clone, Default)]
pub struct TargetIdentities {
    /// From each reference site to the identity of its target.
    pub sites: BTreeMap<SiteId, TargetIdentity>,
}

impl TargetIdentities {
    /// Returns what the table holds for the reference site `site`, or `None`
    /// if the table does not contain it. For a site of a synthesized value,
    /// call [`target_identity`] instead.
    pub fn site(&self, site: SiteId) -> Option<&TargetIdentity> {
        self.sites.get(&site)
    }
}

impl Table for TargetIdentities {
    fn absorb(&mut self, piece: TargetIdentities) {
        self.sites.extend(piece.sites);
    }

    /// Serializes the table as a map with one entry for each reference site.
    /// The key of an entry is `<node>#<index>`, where `<index>` is the index
    /// of the site among the sites of the node. The value is the [text
    /// form](LabelIdentity#the-text-form) of the identity, or the text
    /// `at-use` for [`TargetIdentity::AtUse`]. A text form always contains a
    /// colon, so the two cannot be confused.
    fn project(&self, cx: &dyn ProjectCx) -> SerialValue {
        SerialValue::Map(
            self.sites
                .iter()
                .map(|(site, target)| {
                    let key = format!("{}#{}", node_key(cx, site.addr), site.index);
                    (key, target.project())
                })
                .collect(),
        )
    }
}

impl SingletonTable for TargetIdentities {
    const NAME: &'static str = "flm.refs.target-identities";
}

/// The table of the identities of the targets by the place where each target
/// is written, `flm.refs.target-places` ([`TARGET_PLACES`]).
///
/// The place of a target is the span of the node that has the reference site,
/// together with the index of the site among the sites of that node. A node of
/// content that is copied to be shown again keeps the span of the node that it
/// copies, so its place leads to the target in the document. The counter table
/// finds the number of a copied node in the same way
/// ([`Counters::point_written_at`](crate::stdlib::features::numbering::Counters::point_written_at)).
#[derive(Debug, Clone, Default)]
pub struct TargetPlaces {
    /// From the byte range of a place and the index of a site to the targets
    /// written there, whatever their source: the span of each and what
    /// [`TargetIdentities`] holds for it.
    places: BTreeMap<PlaceKey, Vec<(FlmSpan, TargetIdentity)>>,
}

impl TargetPlaces {
    /// Records `target` for the reference site of the index `index` of a node
    /// of the document written at `written_at`.
    fn insert(&mut self, written_at: FlmSpan, index: u32, target: TargetIdentity) {
        self.places.entry(PlaceKey::of(&written_at, index)).or_default().push((written_at, target));
    }

    /// Returns what the table holds for the target of the document written at
    /// `written_at`, for the site of the index `index` of its node. Returns
    /// `None` if no target is written at this span of this source, and also if
    /// several are, because the place then does not tell which of them is
    /// meant.
    pub fn target_written_at(&self, written_at: &FlmSpan, index: u32) -> Option<&TargetIdentity> {
        let targets = self.places.get(&PlaceKey::of(written_at, index))?;
        let mut found = targets.iter().filter(|(span, _)| span.same_source(written_at));
        match (found.next(), found.next()) {
            (Some((_, target)), None) => Some(target),
            _ => None,
        }
    }
}

impl Table for TargetPlaces {
    fn absorb(&mut self, piece: TargetPlaces) {
        for (key, targets) in piece.places {
            self.places.entry(key).or_default().extend(targets);
        }
    }

    /// Serializes the table as a list with one entry for each target, in the
    /// order of the byte ranges. An entry is a map with the keys `source` (the
    /// label of the origin of the source, absent if it has none), `start` and
    /// `end` (the byte range), `index` (the index of the site among the sites
    /// of its node) and `target` (the target as in the serialized
    /// [`TargetIdentities`]).
    fn project(&self, _cx: &dyn ProjectCx) -> SerialValue {
        let integer = |value: usize| SerialValue::Int(i64::try_from(value).unwrap_or(i64::MAX));
        let entry = |key: &PlaceKey, (span, target): &(FlmSpan, TargetIdentity)| {
            let mut entry = Vec::new();
            if let Some(label) = span.source().origin().label() {
                entry.push(("source".to_string(), SerialValue::Str(label.into_owned())));
            }
            entry.push(("start".to_string(), integer(span.start())));
            entry.push(("end".to_string(), integer(span.end())));
            entry.push(("index".to_string(), SerialValue::Int(i64::from(key.index()))));
            entry.push(("target".to_string(), target.project()));
            SerialValue::Map(entry)
        };
        SerialValue::List(
            self.places
                .iter()
                .flat_map(|(key, targets)| targets.iter().map(move |target| entry(key, target)))
                .collect(),
        )
    }

    fn piece_class(&self) -> PieceClass {
        if self.places.is_empty() { PieceClass::Empty } else { PieceClass::DocumentFact }
    }
}

impl SingletonTable for TargetPlaces {
    const NAME: &'static str = "flm.refs.target-places";
}

/// Returns the identity of the target of the reference site `site`, whose node
/// is written at `written_at` (the span of the node). `identities` is the table
/// [`TARGET_IDENTITIES`] and `places` the table [`TARGET_PLACES`], as the
/// calling stage or lowering rule reads them.
///
/// - For a site of a tree of the document, this is the entry of `identities`.
/// - For a site of a [synthesized
///   value](crate::guide::concepts_overview#synthesized-values) whose node
///   copies a node of the document, this is the identity that the target has
///   at the place where it is written, from `places`. The node is such a copy
///   if exactly one target of the document is written at its place.
/// - For any other site of a value, such as one in the expansion of a user
///   definition, this is the entry that the stage for the targets wrote over
///   the value.
///
/// Returns `None` if the tables hold nothing for the site, which only an error
/// in the stage of a [rule](self#supplying-another-rule) causes.
pub fn target_identity<'t>(
    identities: &'t TargetIdentities,
    places: &'t TargetPlaces,
    site: SiteId,
    written_at: &FlmSpan,
) -> Option<&'t TargetIdentity> {
    let copied = site.addr.tree.is_value().then(|| places.target_written_at(written_at, site.index));
    copied.flatten().or_else(|| identities.site(site))
}

/// This struct implements the stage [`IDENTIFY_LABELS`].
pub(super) struct IdentifyLabels;

impl Stage for IdentifyLabels {
    fn decl(&self) -> StageDecl {
        StageDecl::new(IDENTIFY_LABELS, Effect::Compute, Scope::PerTree)
            .writes(LABEL_IDENTITIES)
            .docs(
                "Gives each label of each reference point its identity, by which labels are \
                 compared: the label as written. Writes the identities to \
                 `flm.refs.label-identities`.",
            )
    }

    fn needs(&self, _cx: &PlanCx<'_>) -> Needs {
        Needs::new().reads(REFPOINTS)
    }

    fn run(&self, cx: &StageCx<'_>, out: &mut StageOut<'_>) {
        let points = match cx.get(REFPOINTS) {
            Ok(Some(points)) => points,
            Ok(None) => return,
            Err(error) => return stage_failed(out, IDENTIFY_LABELS, error),
        };
        let Some(tree) = cx.tree_id() else { return };
        let mut identities = LabelIdentities::default();
        for record in points.of_tree(tree) {
            if !record.point.labels.is_empty() {
                let of_point = record.point.labels.iter().cloned().map(LabelIdentity::from);
                identities.by_point.insert(record.id, of_point.collect());
            }
        }
        match out.table(LABEL_IDENTITIES) {
            Ok(table) => *table = identities,
            Err(error) => stage_failed(out, IDENTIFY_LABELS, error),
        }
    }
}

/// This struct implements the stage [`IDENTIFY_TARGETS`].
pub(super) struct IdentifyTargets;

impl Stage for IdentifyTargets {
    fn decl(&self) -> StageDecl {
        StageDecl::new(IDENTIFY_TARGETS, Effect::Compute, Scope::PerTree)
            .writes(TARGET_IDENTITIES)
            .docs(
                "Gives the target of each reference its identity, by which it is compared with \
                 the labels: the label as written in the reference. Writes the identities to \
                 `flm.refs.target-identities`.",
            )
    }

    fn needs(&self, _cx: &PlanCx<'_>) -> Needs {
        Needs::new().reads(ELEMENT_INDEX)
    }

    fn run(&self, cx: &StageCx<'_>, out: &mut StageOut<'_>) {
        let (Some(id), Some(tree)) = (cx.tree_id(), cx.my_tree()) else { return };
        let index = match cx.get(ELEMENT_INDEX) {
            Ok(Some(index)) => index,
            Ok(None) => return,
            Err(error) => return stage_failed(out, IDENTIFY_TARGETS, error),
        };
        let mut identities = TargetIdentities::default();
        for (addr, node, referencing) in
            index.nodes_with::<dyn Referencing>(cx.registry(), id, &tree)
        {
            for (index, site) in referencing.sites(&node).into_iter().enumerate() {
                identities.sites.insert(
                    SiteId { addr, index: point_index(index) },
                    TargetIdentity::Identity(site.target.into()),
                );
            }
        }
        match out.table(TARGET_IDENTITIES) {
            Ok(table) => *table = identities,
            Err(error) => stage_failed(out, IDENTIFY_TARGETS, error),
        }
    }
}

/// This struct implements the stage [`PLACE_TARGETS`].
pub(super) struct PlaceTargets;

impl Stage for PlaceTargets {
    fn decl(&self) -> StageDecl {
        StageDecl::new(PLACE_TARGETS, Effect::Compute, Scope::Document)
            .writes(TARGET_PLACES)
            .docs(
                "Records the identity of the target of each reference of the document by the \
                 place where the target is written, so that a reference in content shown again \
                 refers to the same label as where it is written. Writes the identities to \
                 `flm.refs.target-places`.",
            )
    }

    fn needs(&self, _cx: &PlanCx<'_>) -> Needs {
        Needs::new().reads(TARGET_IDENTITIES)
    }

    fn run(&self, cx: &StageCx<'_>, out: &mut StageOut<'_>) {
        let identities = match cx.get(TARGET_IDENTITIES) {
            Ok(Some(identities)) => identities,
            Ok(None) => return,
            Err(error) => return stage_failed(out, PLACE_TARGETS, error),
        };
        let mut places = TargetPlaces::default();
        for (site, target) in &identities.sites {
            let node = cx.frozen_tree(site.addr.tree).and_then(|tree| tree.get(site.addr.node));
            if let Some(node) = node {
                places.insert(node.span().clone(), site.index, target.clone());
            }
        }
        match out.table(TARGET_PLACES) {
            Ok(table) => *table = places,
            Err(error) => stage_failed(out, PLACE_TARGETS, error),
        }
    }
}
