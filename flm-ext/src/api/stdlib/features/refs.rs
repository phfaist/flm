//! Mirrors [`flm_core::stdlib::features::refs`]: the names of the
//! references feature, the parts a referenceable construct of an extension
//! declares and lowers its labels with, the two tables of the feature
//! that a stage and a rule ask by an address: the anchors ([`Anchors`]) and
//! the resolutions of the references ([`RefResolutions`]), and what the two
//! stages of a rule for the identities of labels read and write.
//!
//! A construct that carries reference points declares the `\label{…}` fields
//! written after it with [`label_fields_arg`], reads them back on an
//! occurrence with [`label_uses`], turns them into the labels of its points
//! with [`point_labels`] (an extension's
//! [`Referenceable`](crate::api::model::aspects::Referenceable) answers the
//! points), and writes them on the recomposed LaTeX backend with
//! [`stage_label`] and [`stage_label_group`], the two parts the `headings`
//! and `theorems` features' rules call.
//!
//! What differs from `flm-core`, for every item: nodes are the extension
//! API's [`Node`]s; a span is the extension API's [`Span`], on the source of
//! the node it was read from; the parts that stage take the extension API's
//! [`LowerCx`] and [`Lowerer`], answer the call's own [`Staged`] nodes, and
//! fail with [`ExtError`]; the table names are `&str` constants.
//!
//! The data forms of the resolutions across a JSON binding: a site's
//! identifier `{ addr: { tree, node }, index }`, the form of a point's; a
//! resolution `{ resolved: { point, href, display } }` or `{ unresolved: {
//! target } }`, its point `null` for a reference into an external index, and
//! its display `{ number, content }`, each `null` where there is none: the
//! number source in the form that a reference point gives it, and the content
//! as a tree. The index of a site counts the targets of a `\ref` that have
//! the form `type:label`, and a `\ref` without such a target has no site. A
//! tool that shows each reference of a document asks for the resolution of
//! its node:
//!
//! ```js
//! const { resolutions } = cx.get(REF_RESOLUTIONS);
//! for (const { addr } of cx.walk().elements(["flm.ref"])) {
//!   const resolution = resolutions.site({ addr, index: 0 });
//!   if (!resolution) continue;
//!   const { resolved, unresolved } = resolution;
//!   if (resolved) hrefs.push(resolved.href);
//!   else missing.push(unresolved.target.ref_label);
//! }
//! ```
//!
//! # A rule for the identities of labels
//!
//! Two mentions of a label are the same label when their identities are equal.
//! A feature of an extension can decide the identities, as a feature of a
//! program does: it registers one stage that writes the table
//! [`LABEL_IDENTITIES`] and one that writes the table [`TARGET_IDENTITIES`],
//! and the plan request prefers the two stages. The [module documentation of
//! `flm-core`](flm_core::stdlib::features::refs::identities#supplying-another-rule)
//! states what the two stages must respect. Both run once for each tree.
//!
//! The stage for the labels pushes one item for each reference point that has
//! labels, and the stage for the targets one item for each reference site. The
//! items are data, in these forms:
//!
//! ```text
//! item of the labels   = { point: POINT, identities: [IDENTITY, …] }
//! item of the targets  = { site: SITE, target: { identity: IDENTITY } | "at_use" }
//! IDENTITY             = { scope: TEXT | null, label: { ref_type, ref_label } }
//! POINT, SITE          = { addr: { tree, node }, index }
//! ```
//!
//! `identities` holds one identity for each label of the point, in the order
//! of [`RefPoint::labels`](crate::api::model::aspects::RefPoint::labels). An
//! identity is a [`LabelIdentity`], whose `scope` may be left out when there is
//! none, and a target a [`TargetIdentity`]. The value `"at_use"` is the variant
//! `AtUse`, for a target whose identity depends on where a user definition is
//! used. Code in Rust writes the two types in this form with their `to_value`
//! ([`JsonForm`](crate::adapter::values::JsonForm)).
//!
//! The stage for the labels reads the table of the reference points
//! ([`RefPoints`](crate::api::stdlib::features::refpoints::RefPoints)), and the
//! stage for the targets asks each node for its targets with [`site_targets`].
//! The function [`written_origin`](crate::api::lang::written_origin) tells in
//! which source a node is written. For instance, a rule can make each equation
//! label local to the source in which it is written. Both stages of this rule
//! then use the canonical path of that source as the scope of the identities
//! of equation labels. The stage for the targets is the following:
//!
//! ```js
//! run(cx, out) {
//!   for (const node of cx.my_tree().root().descendants()) {
//!     site_targets(node).forEach((label, index) => {
//!       const { canonical_path, is_definition } = written_origin(node);
//!       const local = label.ref_type === "eq";
//!       const identity = { scope: local ? canonical_path : null, label };
//!       out.table(TARGET_IDENTITIES).push({
//!         site: { addr: cx.addr_of(node), index },
//!         target: local && is_definition ? "at_use" : { identity },
//!       });
//!     });
//!   }
//! }
//! ```
//!
//! A stage reads the two tables and the table [`LABELS`] as data
//! ([`TableValue::Projection`](crate::api::core::data::table::TableValue::Projection)),
//! in which an identity is written in its [text
//! form](flm_core::stdlib::features::refs::LabelIdentity#the-text-form): `eq:x`,
//! or `:SCOPE:eq:x` with a scope. In the table [`TARGET_IDENTITIES`], a target
//! whose identity depends on the use, which a stage writes as `"at_use"`, reads
//! as the text `at-use`.
//!
//! # What is left out
//!
//! Left out, each with the reason:
//!
//! - `label_uses_in`: no construct reads labels outside the fields argument;
//!   [`label_uses`] covers them.
//! - `auto_anchor`: the anchors stage computes an automatic anchor itself.
//! - `Anchors::lookup`: its answer, an option of an option, has no form
//!   across a JSON binding (an absent value and a value that is absent are
//!   both `null`); the [`Anchors`] façade's `id` answers what a construct
//!   needs.
//! - `PointDisplay::project`: the display's JSON projection, which a table's
//!   projection writes; [`PointDisplay`] has a data form of its own.
//! - `label_field`, `label_package`, `field_text`, `label_use`,
//!   `ref_targets`, `ref_display_options`,
//!   `hyperref_target`, `reference_targets`, `ref_element`, `ref_args`,
//!   `hyperref_element`, `hyperref_args`: the parts of `\ref` and
//!   `\hyperref` themselves, which an extension does not declare again.
//! - `stage_spelling`, `stage_ref_options`, `stage_reference`,
//!   `stage_hyperref`, `stage_labels_with_display_text`,
//!   `reference_type_words`, `stage_reference_type_setup`,
//!   `target_spelling`, `read_target_at_lowering`: the parts of the `\ref`
//!   and `\hyperref` rules; [`stage_label`] and [`stage_label_group`] are the
//!   two a construct calls.
//! - `LabelIdentities`, `TargetIdentities`: a stage writes the two tables by
//!   items and reads them as data.
//! - `TARGET_PLACES`, `TargetPlaces`, `target_identity`: the identity of a
//!   target in content that is shown again, which the library's own stages and
//!   rules read.
//! - `identity_anchor`: the anchors stage forms the anchors itself.
//! - the stages' names and the condition types: nothing an extension
//!   declares.

use std::fmt;
use std::sync::Arc;

use flm_core::core::lowering::{LowerCx as CoreLowerCx, LowerError, Lowerer as CoreLowerer};
use flm_core::model::aspects::Referencing;
use flm_core::model::element::element_of;
use flm_core::stdlib::features::refs as core_refs;
use flm_core::techy::core::node::BuildId;

pub use flm_core::stdlib::features::refs::SiteId;

/// Mirrors [`LabelIdentity`],
/// the identity of a label. Nothing differs: it is plain data, re-exported;
/// the [module documentation](self#a-rule-for-the-identities-of-labels) gives
/// its data form.
pub use flm_core::stdlib::features::refs::LabelIdentity;

/// Mirrors [`TargetIdentity`],
/// what the stage for the targets answers for a reference site. Nothing
/// differs: it is plain data, re-exported; the
/// [module documentation](self#a-rule-for-the-identities-of-labels) gives its
/// data form.
pub use flm_core::stdlib::features::refs::TargetIdentity;

use crate::api::core::lowering::{LowerCx, Lowerer, Staged};
use crate::api::lang::mint::ArgDef;
use crate::api::model::aspects::{Label, MalformedLabel, NumberSource, PointId};
use crate::api::techy::node::{Node, Span, Tree};
use crate::adapter::tables::{resolution_from_core, PointsCore, RowTrees, SitesCore};
use crate::runtime::ExtError;
use crate::sealed::{Sealed, Token};

// --- the names ---------------------------------------------------------------------------------

/// Mirrors [`ANCHORS`](flm_core::stdlib::features::refs::ANCHORS): the
/// table of the anchors of the reference points, `flm.anchors`. What
/// differs: the name alone.
pub const ANCHORS: &str = core_refs::ANCHORS.name();

/// Mirrors [`SAFE_LABELS`](flm_core::stdlib::features::refs::SAFE_LABELS):
/// the table of the labels' spellings safe to write in LaTeX,
/// `flm.labels.safe`, which [`stage_label`] reads. What differs: the name
/// alone.
pub const SAFE_LABELS: &str = core_refs::SAFE_LABELS.name();

/// Mirrors [`LABELS`](flm_core::stdlib::features::refs::LABELS): the table
/// of the labels of the document's reference points, `flm.labels`. What
/// differs: the name alone.
pub const LABELS: &str = core_refs::LABELS.name();

/// Mirrors [`REF_RESOLUTIONS`](flm_core::stdlib::features::refs::REF_RESOLUTIONS):
/// the table of the resolved references, `flm.refs.resolutions`. What
/// differs: the name alone.
pub const REF_RESOLUTIONS: &str = core_refs::REF_RESOLUTIONS.name();

/// Mirrors [`LABEL_IDENTITIES`](flm_core::stdlib::features::refs::LABEL_IDENTITIES):
/// the table of the identities of the labels of the reference points,
/// `flm.refs.label-identities`, which a stage of an extension may write. What
/// differs: the name alone.
pub const LABEL_IDENTITIES: &str = core_refs::LABEL_IDENTITIES.name();

/// Mirrors [`TARGET_IDENTITIES`](flm_core::stdlib::features::refs::TARGET_IDENTITIES):
/// the table of the identities of the targets of the reference sites,
/// `flm.refs.target-identities`, which a stage of an extension may write. What
/// differs: the name alone.
pub const TARGET_IDENTITIES: &str = core_refs::TARGET_IDENTITIES.name();

/// Mirrors [`FIELDS_ARG`](flm_core::stdlib::features::refs::FIELDS_ARG):
/// the name of the argument [`label_fields_arg`] declares, `fields`. Nothing
/// differs.
pub const FIELDS_ARG: &str = core_refs::FIELDS_ARG;

/// Mirrors [`LABEL_FIELD`](flm_core::stdlib::features::refs::LABEL_FIELD):
/// the name of the `\label` field, `label`. Nothing differs.
pub const LABEL_FIELD: &str = core_refs::LABEL_FIELD;

/// Mirrors [`TARGET_ARG`](flm_core::stdlib::features::refs::TARGET_ARG):
/// the name of the argument of `\ref` that holds its targets, `target`.
/// Nothing differs.
pub const TARGET_ARG: &str = core_refs::TARGET_ARG;

/// Mirrors [`LABEL_PACKAGE`](flm_core::stdlib::features::refs::LABEL_PACKAGE):
/// the scoped package of the `\label` field, `flm.refs.label`. Nothing
/// differs.
pub const LABEL_PACKAGE: &str = core_refs::LABEL_PACKAGE;

/// Mirrors [`TARGET_ARG_ROLE`](flm_core::stdlib::features::refs::TARGET_ARG_ROLE):
/// the argument role of a label that a reference points to,
/// `flm.refs.target`, which the references feature declares. Nothing
/// differs.
pub const TARGET_ARG_ROLE: &str = core_refs::TARGET_ARG_ROLE;

/// Mirrors [`DEFINED_LABEL_ARG_ROLE`](flm_core::stdlib::features::refs::DEFINED_LABEL_ARG_ROLE):
/// the argument role of a label that a `\label` attaches to a construct,
/// `flm.refs.defined-label`, which the references feature declares and the
/// argument of the `\label` field has. Nothing differs.
pub const DEFINED_LABEL_ARG_ROLE: &str = core_refs::DEFINED_LABEL_ARG_ROLE;

// --- the labels of a construct -----------------------------------------------------------------

/// Mirrors [`label_fields_arg`](flm_core::stdlib::features::refs::label_fields_arg):
/// the argument that reads the `\label{…}` fields written after a
/// construct, named [`FIELDS_ARG`], to place last in the construct's
/// argument list. Nothing differs; across a JSON binding the argument is
/// written as data, a tack-on argument in its structured syntax
/// (`{"syntax": "tack-on", "fields": [...]}`), as an argument list takes it.
///
/// The argument of the `\label` field has the argument role
/// [`DEFINED_LABEL_ARG_ROLE`], which the references feature declares. A
/// feature whose declarations use this argument also declares that role
/// with
/// [`FeatureBuilder::peer_argument_role`](crate::api::core::registry::FeatureBuilder::peer_argument_role),
/// so that a registry without the references feature still builds; without
/// the peer declaration, building such a registry fails.
pub fn label_fields_arg() -> ArgDef {
    core_refs::label_fields_arg()
}

/// Mirrors [`LabelUse`](flm_core::stdlib::features::refs::LabelUse): one
/// `\label{…}` written on a construct. What differs: the span is the
/// extension API's [`Span`], on the source of the construct's node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelUse {
    /// The text between the braces, trimmed.
    pub text: String,
    /// The span of the `\label` field, on the source of the construct's
    /// node.
    pub span: Span,
    /// The parsed label, when the text is of the form `type:label`.
    pub label: Option<Label>,
}

impl LabelUse {
    /// The mirror of `flm-core`'s `use_`.
    pub(crate) fn of(use_: &core_refs::LabelUse) -> LabelUse {
        let range = use_.span.range();
        LabelUse { text: use_.text.clone(), span: Span { start: range.start, end: range.end }, label: use_.label.clone() }
    }
}

/// Mirrors [`label_uses`](flm_core::stdlib::features::refs::label_uses):
/// the labels written in the [`FIELDS_ARG`] argument of `node`, in order;
/// none when the node has no such argument. What differs: see
/// [`LabelUse`].
pub fn label_uses(node: &dyn Node<'_>) -> Vec<LabelUse> {
    let core = node.core_node_ref(Token::new());
    core_refs::label_uses(&core).iter().map(LabelUse::of).collect()
}

/// Mirrors [`point_labels`](flm_core::stdlib::features::refs::point_labels):
/// the labels of a reference point from the labels written on its
/// construct: the parsed ones, in order, and the texts that do not parse,
/// each with its span and its position among `uses`. What differs: it takes
/// a slice of the mirror's [`LabelUse`] and answers the mirror's
/// [`MalformedLabel`]s, computed here over that data as `flm-core` computes
/// them, since the mirror's spans carry no source.
pub fn point_labels(uses: &[LabelUse]) -> (Vec<Label>, Vec<MalformedLabel>) {
    let mut labels = Vec::new();
    let mut malformed = Vec::new();
    for (position, use_) in uses.iter().enumerate() {
        match &use_.label {
            Some(label) => labels.push(label.clone()),
            None => malformed.push(MalformedLabel { text: use_.text.clone(), span: use_.span, position }),
        }
    }
    (labels, malformed)
}

// --- the targets of a construct ----------------------------------------------------------------

/// Mirrors [`Referencing::sites`],
/// asked of the element of `node`: the targets of the reference sites of the
/// node, in order; none for a node that refers to nothing. What differs: a
/// function over the node, which answers the target of each site alone. The
/// index of a target in the list is the index of its site ([`SiteId`]).
pub fn site_targets(node: &dyn Node<'_>) -> Vec<Label> {
    let node = node.core_node_ref(Token::new());
    let sites = element_of(&node).aspect::<dyn Referencing>().map(|aspect| aspect.sites(&node));
    sites.unwrap_or_default().into_iter().map(|site| site.target).collect()
}

// --- the recomposed LaTeX ----------------------------------------------------------------------

/// Stages through `flm-core`'s part `f`, as the call of `lw`.
fn stage(
    method: &str,
    cx: &mut dyn LowerCx,
    lw: &mut dyn Lowerer,
    mut f: impl FnMut(&mut CoreLowerCx<'_>, &mut dyn CoreLowerer) -> Result<Vec<BuildId>, LowerError>,
) -> Result<Vec<Staged>, ExtError> {
    lw.stage_core(Token::new(), method, cx, &mut f)
}

/// Mirrors [`stage_label`](flm_core::stdlib::features::refs::stage_label):
/// stages the `\label{…}` of one label of a reference point on the
/// recomposed LaTeX backend, its spelling the one the table [`SAFE_LABELS`]
/// records for it. The rule must read [`SAFE_LABELS`] (optionally) and produce
/// `flm.pres.latex.macro` and `flm.pres.latex.raw`. What differs: the staged
/// node is the call's own; and across a JSON binding, the reference point is
/// read back from its data form `{ addr: { tree, node }, index }`, its address
/// in the frozen tree that it names, a tree of the document or a synthesized
/// value, in every round alike.
///
/// `mention` says which label of the point is written, counted from 0: first
/// the labels that the construct computed, then the labels written on it, in
/// order. For a construct that computes no label, it is the index of the label
/// use in the list that [`label_uses`] answers. `written` is the text of the
/// label use, which is written where the table holds nothing for the point.
///
/// # Errors
///
/// `cx` is not the call's context ([`ExtError::Argument`]), or `flm-core`'s
/// refusal ([`ExtError::Core`]): the rule does not declare the read or the
/// constructs.
pub fn stage_label(
    cx: &mut dyn LowerCx,
    lw: &mut dyn Lowerer,
    point: PointId,
    mention: usize,
    written: &str,
) -> Result<Staged, ExtError> {
    let staged = stage("stage_label", cx, lw, |cx, lw| {
        core_refs::stage_label(cx, lw, point, mention, written).map(|id| vec![id])
    })?;
    staged.into_iter().next().ok_or_else(|| ExtError::Argument {
        method: "stage_label".to_string(),
        detail: "the label was not staged".to_string(),
    })
}

/// Mirrors [`stage_label_group`](flm_core::stdlib::features::refs::stage_label_group):
/// the nodes to emit for the labels `labels` of a construct on the
/// recomposed LaTeX backend: the labels themselves, or, when the document's
/// options ask for the label hooks, the labels inside the group that the
/// hooks read (with `empty_group`, a group even when there is no label). The
/// rule must read the option `LatexRecomposedRenderOptions` and require
/// `flm.latex.def.labels` when the hooks are on. What differs: the labels and
/// the answer are the call's own staged nodes.
///
/// # Errors
///
/// As [`stage_label`].
pub fn stage_label_group(
    cx: &mut dyn LowerCx,
    lw: &mut dyn Lowerer,
    labels: Vec<Staged>,
    empty_group: bool,
) -> Result<Vec<Staged>, ExtError> {
    let ids: Vec<BuildId> = labels.iter().map(|Staged(id)| *id).collect();
    // The labels are placed inside the group: checked and recorded as the
    // lowerer's own methods that take content check and record it.
    let mut f = |cx: &mut CoreLowerCx<'_>, lw: &mut dyn CoreLowerer| core_refs::stage_label_group(cx, lw, ids.clone(), empty_group);
    lw.stage_core_placing(Token::new(), "stage_label_group", cx, &labels, &mut f)
}

// --- the anchors table -------------------------------------------------------------------------

/// Mirrors [`Anchors`](flm_core::stdlib::features::refs::Anchors): the table
/// of the reference points' anchors, as a stage's context or a rule's
/// lowerer answers it for [`ANCHORS`]
/// ([`TableValue::Anchors`](crate::api::core::data::table::TableValue::Anchors)).
///
/// What differs: [`id`](Anchors::id) alone (`lookup` is left out, see the
/// module's text). Across a JSON binding a point is read back from its data
/// form `{ addr: { tree, node }, index }`, its address in the frozen tree
/// that it names, a tree of the document or a synthesized value, for a stage
/// and for a rule in every round alike. The trait is sealed: the adapter
/// alone implements it.
pub trait Anchors: Sealed + PointsCore {
    /// Mirrors [`Anchors::id`](flm_core::stdlib::features::refs::Anchors::id):
    /// the anchor of `point`, or `None` both for a point the stage never saw
    /// and for one that received no anchor. What differs: the anchor is
    /// owned.
    fn id(&self, point: PointId) -> Option<String>;
}

// --- the resolutions table ---------------------------------------------------------------------

/// Mirrors [`RefResolutions`](flm_core::stdlib::features::refs::RefResolutions):
/// the table of the references resolved against the document's labels and the
/// external index, as a stage's context or a rule's lowerer answers it for
/// [`REF_RESOLUTIONS`]
/// ([`TableValue::Resolutions`](crate::api::core::data::table::TableValue::Resolutions)).
///
/// What differs: `flm-core`'s map of the sites is the sequence
/// [`sites`](RefResolutions::sites), which a stage alone reads: a rule asks
/// for one site at a time with [`site`](RefResolutions::site). Across a JSON
/// binding a site is read back from its data form `{ addr: { tree, node },
/// index }`, its address in the frozen tree that it names, a tree of the
/// document or a synthesized value, for a stage and for a rule in every round
/// alike. The trait is sealed: the adapter alone implements it.
pub trait RefResolutions: Sealed + SitesCore {
    /// Mirrors [`RefResolutions::site`](flm_core::stdlib::features::refs::RefResolutions::site):
    /// the resolution of the reference site `site`, or `None` for an address
    /// that no reference site has. What differs: the resolution is the
    /// mirror's [`Resolution`], owned; the instances of the number source of
    /// its display ([`NumberSource::instances`]) are nodes of the frozen tree
    /// of [`Resolution::Resolved::point`].
    fn site<'s>(&self, site: SiteId) -> Option<Resolution<'s>>;

    /// Mirrors [`RefResolutions::sites`](flm_core::stdlib::features::refs::RefResolutions::sites),
    /// the map of the sites: every reference site with its resolution, in the
    /// order of the sites' identifiers, the order of the map. What differs: the
    /// sequence [`SiteResolutions`], which shares the table.
    ///
    /// # Errors
    ///
    /// The reader is a rule ([`ExtError::Argument`]).
    fn sites(&self) -> Result<SiteResolutions, ExtError>;
}

/// Mirrors [`Resolution`](flm_core::stdlib::features::refs::Resolution): what
/// a reference resolved to, with the variants of `flm-core` by their names.
/// What differs: the display is the mirror's [`PointDisplay`].
pub enum Resolution<'t> {
    /// The target was found: the anchor to link to and what the reference may
    /// show.
    Resolved {
        /// The reference point in this document, or `None` for a target of an
        /// external index.
        point: Option<PointId>,
        /// The address the reference links to: `#` and the point's anchor for
        /// a point of this document, the address the external index gives
        /// otherwise.
        href: String,
        /// The number source of the point, and the content a reference shows
        /// when the point has no number.
        display: PointDisplay<'t>,
    },
    /// The target was not found; the reference shows the label.
    Unresolved {
        /// The label written.
        target: Label,
    },
}

/// Mirrors [`PointDisplay`](flm_core::stdlib::features::refs::PointDisplay):
/// the two things a reference to a point may show. What differs: the number
/// source is the mirror's [`NumberSource`], whose instances are nodes, and
/// the content is the extension API's tree.
pub struct PointDisplay<'t> {
    /// Where the point's number comes from, or `None` for a point that is not
    /// numbered.
    pub number: Option<NumberSource<'t>>,
    /// The content a reference shows when the point has no number; `None`
    /// where the point gives none or its content is empty.
    pub content: Option<Box<dyn Tree>>,
}

/// No flm-core counterpart: the reference sites of a document, each with its
/// resolution, as [`RefResolutions::sites`] answers them, where `flm-core`
/// has a map.
///
/// The sites share the table: a resolution is made when it is read. Across a
/// binding, a [sequence](crate::api#the-mapping-rules): one handle, whose
/// length crosses with it, from which the extension reads a pair of a site
/// and its resolution by its index or iterates the pairs, as often as it
/// needs.
pub struct SiteResolutions {
    table: Arc<core_refs::RefResolutions>,
    sites: Vec<SiteId>,
    trees: RowTrees,
}

impl SiteResolutions {
    /// The sequence of the rows of `table`, in the order of its map; `trees`
    /// holds the tree of each point that a row names.
    pub(crate) fn new(table: Arc<core_refs::RefResolutions>, trees: RowTrees) -> SiteResolutions {
        let sites = table.sites.keys().copied().collect();
        SiteResolutions { table, sites, trees }
    }

    /// The number of sites.
    pub fn len(&self) -> usize {
        self.sites.len()
    }

    /// Whether the document has no reference site.
    pub fn is_empty(&self) -> bool {
        self.sites.is_empty()
    }

    /// The site at the index `i` with its resolution, or `None` past the last
    /// site.
    pub fn get<'s>(&self, i: usize) -> Option<(SiteId, Resolution<'s>)> {
        let site = *self.sites.get(i)?;
        let resolution = self.table.site(site)?;
        Some((site, resolution_from_core(resolution, |id| self.trees.get(&id).cloned())))
    }

    /// The sites with their resolutions, in order.
    pub fn iter<'s>(&self) -> impl Iterator<Item = (SiteId, Resolution<'s>)> + use<'_, 's> {
        (0..self.len()).filter_map(|i| self.get(i))
    }

    /// The sites from the index `from` that a binding's pull answers, at most
    /// `max` of them; none from the end on. A resolution holds short texts
    /// and handles, so the bound `_bytes` on the JSON text of a group of data
    /// does not limit a group of resolutions.
    pub(crate) fn group<'s>(&self, from: usize, max: usize, _bytes: usize) -> Vec<(SiteId, Resolution<'s>)> {
        (from..self.len()).take(max).filter_map(|i| self.get(i)).collect()
    }
}

impl fmt::Debug for SiteResolutions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SiteResolutions").field("len", &self.sites.len()).finish()
    }
}

fn _object_safe(_: &dyn Anchors, _: &dyn RefResolutions) {}
