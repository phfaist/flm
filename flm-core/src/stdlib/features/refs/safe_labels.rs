//! Safe labels: the keys that the recomposed LaTeX writes in place of the
//! document's own labels, numbered in document order by a stage of the
//! [`refs`](super) feature and recorded in the table [`SAFE_LABELS`].
//!
//! The `latex-recomposed` backend writes the document back as LaTeX and leaves
//! references to LaTeX to resolve. A safe label ([`SafeLabels`]) is the key
//! the recomposed LaTeX writes for an FLM label: `ref1`, `ref2`, … in the
//! order the document first mentions the labels, one count per document
//! regardless of the label's type. Two mentions of a label receive the same
//! safe label when their [identities](super::identities) are equal. An FLM
//! label such as `sec:intro` or `eq:my equation` is not a safe LaTeX key
//! (LaTeX itself accepts a colon or a space, but not every package that reads
//! label keys does), so the recomposed LaTeX writes the safe label instead,
//! and the table [`SAFE_LABELS`] holds the correspondence in both directions,
//! for a tool that reads the recomposed LaTeX beside the document. The
//! rendering guide shows the result under [References and safe
//! labels](crate::guide::rendering#references-and-safe-labels).
//!
//! # The stage and what counts as a mention
//!
//! The stage [`STAGE`] (`flm.refs.safe-labels`) runs once for the document,
//! reads the reference points ([`REFPOINTS`]) and the identities of their
//! labels and of the targets of the reference sites ([`LABEL_IDENTITIES`],
//! [`target_identity`]), and writes [`SAFE_LABELS`]
//! (`flm.labels.safe`). It walks every node of every frozen tree in the run's
//! document order ([`StageCx::walk`]) and allocates the next safe label at the
//! first mention of a label. A label is mentioned in two ways:
//!
//! - a node that declares reference points mentions the labels of those
//!   points (the labels its construct read from its `\label` fields);
//! - a node that declares reference sites ([`Referencing`], the sites the
//!   resolve stage resolves) mentions the target of each site, whether or not
//!   anything carries the target: `\ref`, `\hyperref`, the `math` feature's
//!   `\eqref` and the `defterm` feature's term link alike.
//!
//! Every reference is therefore written with a safe label, even one that
//! points at nothing, and no rule writes a target's own characters (which may
//! hold markup, as a term's do) into a LaTeX label key. A target of `\ref` or
//! `\hyperref` that is not spelled `type:label` declares no site; it is
//! mentioned too, keyed by its text (below). A later mention of the same
//! label finds its safe label already allocated, so a forward reference takes
//! the lower number: `\ref{sec:b}` written before `\section{B}\label{sec:b}`
//! makes `sec:b` `ref1`.
//!
//! The stage never looks at `\label` nodes. A label that no construct turned
//! into a reference point is data that the construct absorbed and did not use
//! (for example a user definition's own `\label` field, whose meaning is up to
//! that definition), and it gets no safe label, because nothing in the
//! recomposed LaTeX writes it.
//!
//! The stage allocates nothing for a label whose type the render option
//! [`safe_label_types`](super::RefsRecomposeOptions::safe_label_types)
//! marks as [`Raw`](super::SafeLabelMode::Raw). It checks nothing else: a
//! label whose type its construct refuses (for example `\label{eq:x}` on a
//! heading) is allocated a safe label and recomposed like any other, and the
//! label check ([`CHECK_LABELS`](super::CHECK_LABELS)) reports it. The label
//! check is a member of the [`flm.validated`](crate::stdlib::VALIDATED)
//! collection of capabilities, which every standard workflow
//! demands (asks the plan to provide; see
//! [`PlanRequest`](crate::core::plan::PlanRequest)), so a recomposing render
//! of one of those workflows reports it.
//!
//! **A label not spelled `type:label`** (`\label{intro}`, with no colon) is
//! allocated a safe label too, keyed by its text and of no type. Such a text
//! defines no label, so the reference point carries it among its
//! [malformed](crate::model::aspects::RefPoint::malformed) texts; it is
//! written like any other label, so that the recomposed LaTeX compiles and a
//! reference to it resolves in LaTeX. The label scan reports the malformed
//! text ([`BadLabel`](super::BadLabel)). Since it has no type,
//! `safe_label_types` cannot select it.
//!
//! # The table
//!
//! The table holds the correspondence, and what is written at each place of
//! the document.
//!
//! The correspondence is keyed by a *domain* and, inside it, by the label's
//! key: the [text form](super::LabelIdentity#the-text-form) of its identity,
//! which is `type:label` under the standard rule, or its text where it has no
//! type. The only domain today is [`REF_DOMAIN`] (`ref`), the domain of
//! `\label` and `\ref`. The count is shared across domains, so a feature that
//! allocates keys of another sort (citation keys, for example) can join
//! the same count under a domain of its own without collisions.
//!
//! What is written is recorded by address, as a [`LabelSpelling`] for each
//! label of each reference point ([`SafeLabels::points`]), and as a
//! [`TargetSpelling`] for the target of each reference site
//! ([`SafeLabels::sites`]). A rule reads it there, because the text of a label
//! does not determine its identity: two sources of a document may each hold
//! their own `eq:x`. A text that is not of the form `type:label` has no
//! identity and declares no site, and is looked up by its text.
//!
//! The recomposition rules of this feature ([`super::latex`]) and every rule
//! that writes a construct's labels with [`stage_label`](super::stage_label)
//! (those of the headings, math, theorems, lists, defterm, floats and xnotes
//! features) read the table. Nothing else reads a document's labels in a plan
//! that recomposes it, since nothing is resolved there.
//!
//! # The references of a synthesized value
//!
//! Content spliced at lowering may write references of its own: a use site of
//! a user definition expanded where the recomposed LaTeX is written, or a
//! template lowered for the style file. Such content is a [synthesized
//! value](crate::guide::concepts_overview#synthesized-values) (a small tree a
//! stage builds during a run), not part of the document, so the stage above
//! never saw it. [Value
//! catch-up](crate::guide::concepts_overview#value-catch-up) brings it up to
//! date by running the per-tree stages the lowering depends on over the value
//! alone, and the per-tree stage [`VALUE_STAGE`]
//! (`flm.refs.value-safe-labels`) is one of them. Over a synthesized value, it
//! records what is written for every target that the value's reference nodes
//! mention (the same mentions as above: each site's target, by its identity
//! ([`target_identity`]), and each target of `\ref` or `\hyperref` not spelled
//! `type:label`, by its text). This is the safe label that the document's
//! table holds for the target or, where it holds none, a *value name*:
//! `ref-v1`, `ref-v2`, … in the order the value first mentions such targets
//! ([`value_name`]). A target of a type written raw has neither, and is
//! recorded as the text form of its identity. The stage also records which
//! targets have an identity that depends on where a user definition is used
//! ([`TargetSpelling::AtUse`]). The stage writes the table
//! [`VALUE_SAFE_LABELS`] (`flm.labels.safe.value`), held in the catch-up store
//! of that value; over a document tree it writes nothing. The rules read the
//! table that holds the reference being lowered
//! ([`target_spelling`](super::target_spelling)), so a reference in a
//! synthesized value is written by the same rules as one in the document.
//!
//! The value names are numbered per synthesized value, starting from one in
//! each: one stage computes them over one value, regardless of the thread the
//! value is lowered on, so they never depend on the order in which work is
//! scheduled. They cannot equal a document's safe labels, which hold no
//! hyphen because their domain, `ref`, holds none ([`value_name`]). No label
//! is ever written under a value name: a synthesized value declares no label
//! (a label is a fact about the document, which a value may not state), so a
//! value name designates a target that nothing in the document carries (one
//! the resolve stage reports as unresolved, or a text that is not a label),
//! and LaTeX reports the reference as undefined, as it does for a document's
//! reference to a label that nothing carries. The same value name in two
//! synthesized values may designate two different targets; both are
//! undefined. A target that the resolve stage finds in the external index but
//! that the document never mentions also gets a value name, and is undefined
//! in LaTeX, as a document's reference to it is.
//!
//! The value stage reads the resolutions of the synthesized value, so that
//! the resolve stage ([`RESOLVE`](super::RESOLVE)) runs over the value in the
//! same catch-up and reports its references.

// One count serves every domain, so keys of different domains never meet and
// need no type prefix; a key such as `ref1` holds only letters and digits,
// which every package that reads label keys accepts.

use std::collections::{BTreeMap, BTreeSet};

use techy::serialize::SerialValue;

use crate::core::data::store::StageOut;
use crate::core::data::table::{PieceClass, ProjectCx, Table, TableName};
use crate::core::plan::PlanCx;
use crate::core::run::StageCx;
use crate::core::stage::{Effect, Needs, Scope, Stage, StageDecl};
use crate::model::addr::NodeAddr;
use crate::model::aspects::{PointId, Referencing};
use crate::model::element::element_of;

use super::elements::reference_targets;
use super::identities::{
    LABEL_IDENTITIES, LabelIdentity, TARGET_IDENTITIES, TARGET_PLACES, TargetIdentity, target_identity,
};
use super::latex::{RefsRecomposeOptions, SafeLabelMode};
use super::stages::{missing_identity, point_index, stage_failed};
use super::tables::{REF_RESOLUTIONS, SiteId};
use crate::stdlib::features::index::ELEMENT_INDEX;
use crate::stdlib::features::refpoints::{REFPOINTS, RefPointRecord, node_key, point_key};

/// The name of the safe-labels stage, `flm.refs.safe-labels`: it walks the
/// document, reading the reference points, the identities of the labels and of
/// the targets, and the render options [`RefsRecomposeOptions`], and writes
/// [`SAFE_LABELS`]. See the module documentation.
pub const STAGE: &str = "flm.refs.safe-labels";

/// The typed name of the safe-labels table, `flm.labels.safe`, a
/// [`SafeLabels`], which the stage [`STAGE`] writes.
pub const SAFE_LABELS: TableName<SafeLabels> = TableName::new("flm.labels.safe");

/// The domain of the labels that `\label` writes and `\ref` points at, `ref`:
/// the first key of [`SafeLabels`], and the beginning of the safe labels
/// allocated in it (`ref1`, `ref2`, …).
pub const REF_DOMAIN: &str = "ref";

/// What is written for one label or reference target: a safe label, or a text
/// written raw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LabelSpelling {
    /// The safe label allocated for the label (`ref1`), or a value name
    /// (`ref-v1`).
    Safe(String),
    /// A text written byte for byte. For a label of a type written raw, it is
    /// the [text form](super::LabelIdentity#the-text-form) of its identity,
    /// which is the label itself under the standard rule. Where no safe-labels
    /// table holds the label, as in a registry without that table, it is the
    /// label as written.
    Raw(String),
}

impl LabelSpelling {
    /// The text written, in either case.
    pub fn text(&self) -> &str {
        match self {
            LabelSpelling::Safe(text) | LabelSpelling::Raw(text) => text,
        }
    }

    /// The spelling as a table writes it in its data form: its text.
    fn project(&self) -> SerialValue {
        SerialValue::Str(String::from(self.text()))
    }
}

/// What a table of safe labels records for the target of one reference site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetSpelling {
    /// The target is written so.
    Spelling(LabelSpelling),
    /// The identity of the target depends on where a user definition is used
    /// ([`TargetIdentity::AtUse`]), so nothing can be written for it at this
    /// place: [`target_spelling`](super::target_spelling) returns an error.
    AtUse,
}

impl TargetSpelling {
    /// The target as a table writes it in its data form: the text of its
    /// spelling, or `at-use`. A safe label is a domain followed by a number
    /// and a value name holds a `v` before its number, and a label written raw
    /// holds a colon, so `at-use` is none of them.
    fn project(&self) -> SerialValue {
        match self {
            TargetSpelling::Spelling(spelling) => spelling.project(),
            TargetSpelling::AtUse => SerialValue::Str(String::from("at-use")),
        }
    }
}

/// The target spellings `sites` in their data form: from `<node>#<index>`,
/// the index being that of the site among the sites of the node, to the
/// target.
fn project_sites(sites: &BTreeMap<SiteId, TargetSpelling>, cx: &dyn ProjectCx) -> SerialValue {
    SerialValue::Map(
        sites
            .iter()
            .map(|(site, target)| {
                (format!("{}#{}", node_key(cx, site.addr), site.index), target.project())
            })
            .collect(),
    )
}

/// The safe-labels table, `flm.labels.safe` ([`SAFE_LABELS`]): per domain,
/// from a label's key to the safe label allocated for it, and back; and what
/// is written for each label of each reference point and for the target of
/// each reference site.
///
/// The key of a label is the [text form](super::LabelIdentity#the-text-form)
/// of its identity, and the key of a text that is not of the form
/// `type:label` is the text.
///
/// A safe label is the key the recomposed LaTeX writes for an FLM label
/// (`ref1`, `ref2`, … in the order the document first mentions the labels),
/// so that any label text an author wrote is carried through LaTeX's
/// auxiliary file. The recomposed LaTeX writes it in each `\label` (inside
/// the [LaTeX hook](crate::stdlib::backends::latex::preamble) `\flmLabels`
/// when the backend's render option
/// [`label_hooks`](crate::stdlib::backends::latex_recomposed::LatexRecomposedRenderOptions::label_hooks)
/// is on)
/// and in each reference.
/// A *value name* (`ref-v1`, `ref-v2`, …; [`value_name`]) is the key written
/// for a target that a reference inside a synthesized value mentions and that
/// has no safe label in the document; it is numbered apart from the
/// document's safe labels so that the two sequences never collide. See the
/// module documentation.
///
/// A rule reads what it writes by address, through
/// [`stage_label`](super::stage_label) and
/// [`target_spelling`](super::target_spelling). A tool that reads the
/// recomposed LaTeX beside the document reads the correspondence: the safe
/// label of a key with [`safe_name`](SafeLabels::safe_name), and the key of a
/// safe label with [`label_of`](SafeLabels::label_of). A label of a type
/// written raw has no safe label.
#[derive(Debug, Clone, Default)]
pub struct SafeLabels {
    /// Domain → the label's key → the safe label allocated for it.
    pub by_label: BTreeMap<String, BTreeMap<String, String>>,
    /// Domain → the safe label → the label's key, the reverse of
    /// `by_label`.
    pub by_name: BTreeMap<String, BTreeMap<String, String>>,
    /// For each reference point that has labels, what is written for each of
    /// them, in the order of
    /// [`RefPointRecord::mentions`](crate::stdlib::features::refpoints::RefPointRecord::mentions):
    /// the labels and the texts that are not of the form `type:label`, as the
    /// document wrote them, after the labels that the element computed.
    pub points: BTreeMap<PointId, Vec<LabelSpelling>>,
    /// For each reference site, what is written for its target.
    pub sites: BTreeMap<SiteId, TargetSpelling>,
    /// How many safe labels have been allocated across every domain: the
    /// next one's number is one more.
    pub allocated: u32,
}

impl SafeLabels {
    /// The safe label allocated for the key `key` in `domain`, or `None` when
    /// the stage allocated none for it. The key of a label is the text form
    /// of its identity ([`SafeLabels`]).
    pub fn safe_name(&self, domain: &str, key: &str) -> Option<&str> {
        self.by_label.get(domain)?.get(key).map(String::as_str)
    }

    /// The label key for which the safe label `name` was allocated in
    /// `domain`, or `None` for a safe label the table does not hold.
    pub fn label_of(&self, domain: &str, name: &str) -> Option<&str> {
        self.by_name.get(domain)?.get(name).map(String::as_str)
    }

    /// The safe label of the key `key` in `domain`, allocating the next one
    /// when the key has none yet: the domain followed by the number of safe
    /// labels allocated so far across every domain, plus one.
    pub fn allocate(&mut self, domain: &str, key: &str) -> &str {
        let names = self.by_label.entry(String::from(domain)).or_default();
        if !names.contains_key(key) {
            self.allocated += 1;
            let name = format!("{domain}{}", self.allocated);
            self.by_name
                .entry(String::from(domain))
                .or_default()
                .insert(name.clone(), String::from(key));
            names.insert(String::from(key), name);
        }
        names.get(key).map(String::as_str).unwrap_or_default()
    }

    /// What is written for the labels of the reference point `point`, in the
    /// order of [`points`](SafeLabels::points). Empty for a point that has no
    /// label.
    pub fn point(&self, point: PointId) -> &[LabelSpelling] {
        self.points.get(&point).map(Vec::as_slice).unwrap_or_default()
    }

    /// What is written for the target of the reference site `site`, or `None`
    /// for a site that the table does not hold.
    pub fn site(&self, site: SiteId) -> Option<&TargetSpelling> {
        self.sites.get(&site)
    }

    /// What is written for a label of the type `ref_type` whose identity is
    /// `identity`: its safe label, allocated at the first mention, or its text
    /// form where `options` marks the type as written raw.
    fn mention(
        &mut self,
        options: &RefsRecomposeOptions,
        ref_type: &str,
        identity: &LabelIdentity,
    ) -> LabelSpelling {
        let key = identity.to_string();
        if written_raw(options, ref_type) {
            return LabelSpelling::Raw(key);
        }
        LabelSpelling::Safe(String::from(self.allocate(REF_DOMAIN, &key)))
    }
}

/// Whether `options` marks the label type `ref_type` as written raw.
fn written_raw(options: &RefsRecomposeOptions, ref_type: &str) -> bool {
    options.safe_label_types.get(ref_type) == Some(&SafeLabelMode::Raw)
}

impl Table for SafeLabels {
    /// The entries of a table piece are added to this table's; a key that
    /// already has a safe label keeps it. The stage writes the whole table at
    /// once, so two table pieces never hold the labels of one document.
    fn absorb(&mut self, piece: SafeLabels) {
        for (domain, names) in piece.by_label {
            let mine = self.by_label.entry(domain).or_default();
            for (key, name) in names {
                mine.entry(key).or_insert(name);
            }
        }
        for (domain, labels) in piece.by_name {
            let mine = self.by_name.entry(domain).or_default();
            for (name, label) in labels {
                mine.entry(name).or_insert(label);
            }
        }
        self.points.extend(piece.points);
        self.sites.extend(piece.sites);
        self.allocated = self.allocated.max(piece.allocated);
    }

    /// Projects the table as `{<domain>: {labels: {<key>: <safe label>},
    /// names: {<safe label>: <key>}}}`. The domain `ref` holds two more
    /// entries, `points: {<point>: [<written>, …]}` and `sites: {<site>:
    /// <written>}`: what is written for each label of each reference point and
    /// for the target of each reference site, or the text `at-use` for a
    /// target whose identity depends on where a user definition is used
    /// ([`TargetSpelling::AtUse`]). A point and a site are written
    /// `<node>#<index>`.
    fn project(&self, cx: &dyn ProjectCx) -> SerialValue {
        fn texts(map: Option<&BTreeMap<String, String>>) -> SerialValue {
            let entries = map.into_iter().flatten();
            SerialValue::Map(
                entries.map(|(from, to)| (from.clone(), SerialValue::Str(to.clone()))).collect(),
            )
        }
        let mut domains: BTreeSet<&str> = self.by_label.keys().map(String::as_str).collect();
        if !(self.points.is_empty() && self.sites.is_empty()) {
            domains.insert(REF_DOMAIN);
        }
        let project = |domain: &str| {
            let mut entries = vec![
                (String::from("labels"), texts(self.by_label.get(domain))),
                (String::from("names"), texts(self.by_name.get(domain))),
            ];
            if domain == REF_DOMAIN {
                let points = self.points.iter().map(|(point, spellings)| {
                    let spellings = spellings.iter().map(LabelSpelling::project).collect();
                    (point_key(cx, *point), SerialValue::List(spellings))
                });
                entries.push((String::from("points"), SerialValue::Map(points.collect())));
                entries.push((String::from("sites"), project_sites(&self.sites, cx)));
            }
            SerialValue::Map(entries)
        };
        SerialValue::Map(
            domains.into_iter().map(|domain| (String::from(domain), project(domain))).collect(),
        )
    }

    fn piece_class(&self) -> PieceClass {
        if self.by_label.is_empty() && self.points.is_empty() && self.sites.is_empty() {
            PieceClass::Empty
        } else {
            PieceClass::DocumentFact
        }
    }
}

/// The safe-labels stage [`STAGE`] (`flm.refs.safe-labels`). See the module
/// documentation.
#[derive(Debug, Default, Clone, Copy)]
pub struct SafeLabelsStage;

impl Stage for SafeLabelsStage {
    fn decl(&self) -> StageDecl {
        StageDecl::new(STAGE, Effect::Compute, Scope::Document).writes(SAFE_LABELS).docs(
            "For the recomposed LaTeX: allocates the safe label (`ref1`, `ref2`, …) of every \
             label a reference point carries and of every reference target, resolved or not, \
             in the order the document first mentions it, and records what is written for each \
             label and each target, into `flm.labels.safe`. Two mentions with equal identities \
             share one safe label.",
        )
    }

    fn needs(&self, _cx: &PlanCx<'_>) -> Needs {
        Needs::new()
            .reads(REFPOINTS)
            .reads(LABEL_IDENTITIES)
            .reads(TARGET_IDENTITIES)
            .reads(TARGET_PLACES)
            .option::<RefsRecomposeOptions>()
    }

    fn run(&self, cx: &StageCx<'_>, out: &mut StageOut<'_>) {
        let options = match cx.option::<RefsRecomposeOptions>() {
            Ok(options) => options,
            Err(error) => return stage_failed(out, STAGE, error),
        };
        // The reads are declared and the tables are written by scheduled
        // stages, so none can be missing; saying so is better than writing an
        // empty table for a document full of labels.
        let missing = |table: &str| format!("Missing table ‘{table}’");
        let points = match cx.get(REFPOINTS) {
            Ok(Some(points)) => points,
            Ok(None) => return stage_failed(out, STAGE, missing(REFPOINTS.name())),
            Err(error) => return stage_failed(out, STAGE, error),
        };
        let label_identities = match cx.get(LABEL_IDENTITIES) {
            Ok(Some(identities)) => identities,
            Ok(None) => return stage_failed(out, STAGE, missing(LABEL_IDENTITIES.name())),
            Err(error) => return stage_failed(out, STAGE, error),
        };
        let target_identities = match cx.get(TARGET_IDENTITIES) {
            Ok(Some(identities)) => identities,
            Ok(None) => return stage_failed(out, STAGE, missing(TARGET_IDENTITIES.name())),
            Err(error) => return stage_failed(out, STAGE, error),
        };
        let places = match cx.get(TARGET_PLACES) {
            Ok(Some(places)) => places,
            Ok(None) => return stage_failed(out, STAGE, missing(TARGET_PLACES.name())),
            Err(error) => return stage_failed(out, STAGE, error),
        };
        // The points of one node, in the order the node declares them: the
        // table holds one node's points in that order, so appending keeps it.
        let mut by_node: BTreeMap<NodeAddr, Vec<&RefPointRecord>> = BTreeMap::new();
        for record in points.records() {
            by_node.entry(record.id.addr).or_default().push(record);
        }
        let mut table = SafeLabels::default();
        for (addr, node) in cx.walk() {
            // What this node mentions: everything written as a label for every
            // point it declares, in the order the document wrote it — a text
            // that is no label among them, keyed by its text and written like
            // any other, so that the recomposed LaTeX still pairs it with the
            // references that name it. A label with no type is allocated a
            // name whatever `safe_label_types` says, which names types.
            for record in by_node.get(&addr).into_iter().flatten() {
                let mut identities = label_identities.point(record.id).iter();
                let mut spellings = Vec::new();
                for (text, label) in record.mentions() {
                    let spelling = match label.map(|label| (label, identities.next())) {
                        None => {
                            LabelSpelling::Safe(String::from(table.allocate(REF_DOMAIN, &text)))
                        }
                        Some((label, Some(identity))) => {
                            table.mention(options, &label.ref_type, identity)
                        }
                        Some((label, None)) => {
                            let detail = missing_identity(label, LABEL_IDENTITIES.name());
                            stage_failed(out, STAGE, detail);
                            LabelSpelling::Raw(label.to_string())
                        }
                    };
                    spellings.push(spelling);
                }
                if !spellings.is_empty() {
                    table.points.insert(record.id, spellings);
                }
            }
            // A reference mentions the target of every site it declares — the
            // sites the resolver resolves, read through the same aspect, so
            // that every referencing element of every feature (`\ref`,
            // `\hyperref`, `\eqref`, a term link) gets a key for its target
            // alike, resolved or not, and no rule has to write a target the
            // table does not hold. A `\ref` may name several targets at once,
            // each of which is written by a key of its own.
            let sites = element_of(&node)
                .aspect::<dyn Referencing>()
                .map(|referencing| referencing.sites(&node))
                .unwrap_or_default();
            for (index, site) in sites.into_iter().enumerate() {
                let id = SiteId { addr, index: point_index(index) };
                let target = match target_identity(target_identities, places, id, node.span()) {
                    Some(TargetIdentity::Identity(identity)) => TargetSpelling::Spelling(
                        table.mention(options, &site.target.ref_type, identity),
                    ),
                    Some(TargetIdentity::AtUse) => TargetSpelling::AtUse,
                    None => {
                        let detail = missing_identity(&site.target, TARGET_IDENTITIES.name());
                        stage_failed(out, STAGE, detail);
                        TargetSpelling::Spelling(LabelSpelling::Raw(site.target.to_string()))
                    }
                };
                table.sites.insert(id, target);
            }
            // A target of `\ref` or `\hyperref` that is not spelled
            // `type:label` declares no site, and is named like a label with no
            // type, keyed by its text, so that it is written as a key and never
            // as the characters the document wrote.
            let unspelled = reference_targets(&node).into_iter().flatten();
            for target in unspelled.filter(|target| target.label.is_none()) {
                table.allocate(REF_DOMAIN, &target.text);
            }
        }
        match out.table(SAFE_LABELS) {
            Ok(written) => *written = table,
            Err(error) => stage_failed(out, STAGE, error),
        }
    }
}

// --- the references a value writes ------------------------------------------------------

/// The name of the value stage, `flm.refs.value-safe-labels`: over a
/// synthesized value spliced at lowering, it reads [`SAFE_LABELS`], the
/// value's element index, the identities of its targets, its resolutions and
/// the render options, and writes [`VALUE_SAFE_LABELS`]. See the module
/// documentation, *The references of a synthesized value*.
pub const VALUE_STAGE: &str = "flm.refs.value-safe-labels";

/// The typed name of the value safe-labels table, `flm.labels.safe.value`, a
/// [`ValueSafeLabels`], which the stage [`VALUE_STAGE`] writes.
pub const VALUE_SAFE_LABELS: TableName<ValueSafeLabels> = TableName::new("flm.labels.safe.value");

/// The value name numbered `number` in `domain`: the domain, a hyphen, `v`
/// and the number, as in `ref-v1`. A document's safe labels
/// ([`SafeLabels::allocate`]) are the domain followed by the number alone, so
/// for a domain without a hyphen (such as [`REF_DOMAIN`], the only domain the
/// library allocates in) a document's safe label holds no hyphen, and the two
/// never coincide. See the module documentation, *The references of a
/// synthesized value*.
///
/// # Examples
///
/// ```
/// use flm_core::stdlib::features::refs::{REF_DOMAIN, value_name};
///
/// assert_eq!(value_name(REF_DOMAIN, 1), "ref-v1");
/// ```
pub fn value_name(domain: &str, number: u32) -> String {
    format!("{domain}-v{number}")
}

/// The value safe-labels table, `flm.labels.safe.value`
/// ([`VALUE_SAFE_LABELS`]): what is written for each target that the
/// reference nodes of a synthesized value mention. This is the safe label
/// that the document's table ([`SafeLabels`]) holds for the target, or else a
/// value name ([`value_name`]). For a target of a type written raw, it is the
/// [text form](super::LabelIdentity#the-text-form) of its identity, and for a
/// target whose identity depends on where a user definition is used, it is
/// [`TargetSpelling::AtUse`]. Empty for every document tree; see the module
/// documentation, *The references of a synthesized value*.
///
/// It is held in the catch-up store of one synthesized value and read only
/// at the addresses of that value's nodes, so its node addresses never reach
/// the run's own store.
#[derive(Debug, Clone, Default)]
pub struct ValueSafeLabels {
    /// For each reference site of the value, what is written for its target.
    pub sites: BTreeMap<SiteId, TargetSpelling>,
    /// For each reference node of the value that mentions a target not of the
    /// form `type:label`: from the text of such a target to the safe label or
    /// the value name written for it.
    pub texts: BTreeMap<NodeAddr, BTreeMap<String, String>>,
}

impl ValueSafeLabels {
    /// What is written for the target of the reference site `site`, or `None`
    /// for a site that the table does not hold.
    pub fn site(&self, site: SiteId) -> Option<&TargetSpelling> {
        self.sites.get(&site)
    }

    /// The safe label or the value name written for the target `text`, which
    /// is not of the form `type:label` and which the node at `at` mentions, or
    /// `None` where the table holds none.
    pub fn text(&self, at: NodeAddr, text: &str) -> Option<&str> {
        self.texts.get(&at)?.get(text).map(String::as_str)
    }
}

impl Table for ValueSafeLabels {
    fn absorb(&mut self, piece: ValueSafeLabels) {
        self.sites.extend(piece.sites);
        for (addr, names) in piece.texts {
            self.texts.entry(addr).or_default().extend(names);
        }
    }

    /// Projects the table as `{sites: {<site>: <written>}, texts: {<node>:
    /// {<text>: <written>}}}`. A site is written `<node>#<index>`, and its
    /// target as in the projection of [`SafeLabels`].
    fn project(&self, cx: &dyn ProjectCx) -> SerialValue {
        let texts = self.texts.iter().map(|(addr, names)| {
            let names = names
                .iter()
                .map(|(text, name)| (text.clone(), SerialValue::Str(name.clone())))
                .collect();
            (node_key(cx, *addr), SerialValue::Map(names))
        });
        SerialValue::Map(vec![
            (String::from("sites"), project_sites(&self.sites, cx)),
            (String::from("texts"), SerialValue::Map(texts.collect())),
        ])
    }

    /// Keyed by node address: the names under which one synthesized value's
    /// references are written are not a fact about the document.
    fn piece_class(&self) -> PieceClass {
        if self.sites.is_empty() && self.texts.is_empty() {
            PieceClass::Empty
        } else {
            PieceClass::NodeKeyed
        }
    }
}

/// The value stage [`VALUE_STAGE`] (`flm.refs.value-safe-labels`). See the
/// module documentation, *The references of a synthesized value*.
#[derive(Debug, Default, Clone, Copy)]
pub struct ValueSafeLabelsStage;

impl Stage for ValueSafeLabelsStage {
    fn decl(&self) -> StageDecl {
        StageDecl::new(VALUE_STAGE, Effect::Compute, Scope::PerTree)
            .writes(VALUE_SAFE_LABELS)
            .docs(
                "For the recomposed LaTeX, over a synthesized value spliced at lowering: records \
                 what is written for every target its references mention, into \
                 `flm.labels.safe.value`. This is the safe label that `flm.labels.safe` holds \
                 for the target, or else a value name, `ref-v1`, `ref-v2`, … in the order the \
                 value first mentions it, or the text form of the identity for a label type \
                 written raw. Writes nothing over a document tree.",
            )
    }

    /// Reads the document's safe labels, the element index of the tree, the
    /// identities of its targets, the render options for the label types
    /// written raw, and the resolutions: the last so that the resolve stage
    /// runs over the synthesized value before this stage, in the same
    /// catch-up, and reports the value's references.
    fn needs(&self, _cx: &PlanCx<'_>) -> Needs {
        Needs::new()
            .reads(SAFE_LABELS)
            .reads(ELEMENT_INDEX)
            .reads(TARGET_IDENTITIES)
            .reads(TARGET_PLACES)
            .reads(REF_RESOLUTIONS)
            .option::<RefsRecomposeOptions>()
    }

    fn run(&self, cx: &StageCx<'_>, out: &mut StageOut<'_>) {
        let (Some(id), Some(tree)) = (cx.tree_id(), cx.my_tree()) else { return };
        if !id.is_value() {
            return;
        }
        // A failure here is the plan's, and reported over the document by
        // the document-scope stage reading the same tables.
        let (Ok(Some(document)), Ok(Some(index)), Ok(options)) =
            (cx.get(SAFE_LABELS), cx.get(ELEMENT_INDEX), cx.option::<RefsRecomposeOptions>())
        else {
            return;
        };
        let (Ok(Some(identities)), Ok(Some(places))) =
            (cx.get(TARGET_IDENTITIES), cx.get(TARGET_PLACES))
        else {
            return;
        };
        let mut named: BTreeMap<String, String> = BTreeMap::new();
        // The document's safe label of a key, else the key's value name.
        let mut name_of = |key: &str| match document.safe_name(REF_DOMAIN, key) {
            Some(name) => String::from(name),
            None => {
                let next = u32::try_from(named.len() + 1).unwrap_or(u32::MAX);
                named
                    .entry(String::from(key))
                    .or_insert_with(|| value_name(REF_DOMAIN, next))
                    .clone()
            }
        };
        let mut table = ValueSafeLabels::default();
        for (addr, node, referencing) in
            index.nodes_with::<dyn Referencing>(cx.registry(), id, &tree)
        {
            // The same mentions as the document's stage reads: each site's
            // target, then each target not spelled `type:label`, by its text.
            for (index, site) in referencing.sites(&node).into_iter().enumerate() {
                let id = SiteId { addr, index: point_index(index) };
                let target = match target_identity(identities, places, id, node.span()) {
                    Some(TargetIdentity::Identity(identity)) => {
                        let key = identity.to_string();
                        TargetSpelling::Spelling(if written_raw(options, &site.target.ref_type) {
                            LabelSpelling::Raw(key)
                        } else {
                            LabelSpelling::Safe(name_of(&key))
                        })
                    }
                    Some(TargetIdentity::AtUse) => TargetSpelling::AtUse,
                    // The resolve stage, which ran over the value before, has
                    // reported the missing identity.
                    None => TargetSpelling::Spelling(LabelSpelling::Raw(site.target.to_string())),
                };
                table.sites.insert(id, target);
            }
            let unspelled = reference_targets(&node).into_iter().flatten();
            for target in unspelled.filter(|target| target.label.is_none()) {
                let name = name_of(&target.text);
                table.texts.entry(addr).or_default().insert(target.text, name);
            }
        }
        if let Ok(written) = out.table(VALUE_SAFE_LABELS) {
            *written = table;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::aspects::Label;

    #[test]
    fn names_are_allocated_once_per_label_across_domains() {
        let mut table = SafeLabels::default();
        let a = Label::new("sec", "a").to_string();
        let b = Label::new("eq", "b").to_string();
        assert_eq!(table.allocate(REF_DOMAIN, &a), "ref1");
        assert_eq!(table.allocate("cite", &b), "cite2");
        assert_eq!(table.allocate(REF_DOMAIN, &a), "ref1");
        assert_eq!(table.allocate(REF_DOMAIN, &b), "ref3");
        assert_eq!(table.safe_name(REF_DOMAIN, &b), Some("ref3"));
        assert_eq!(table.safe_name("cite", &a), None);
        assert_eq!(table.label_of("cite", "cite2"), Some("eq:b"));
        assert_eq!(table.allocated, 3);
        assert_eq!(table.piece_class(), PieceClass::DocumentFact);
        assert_eq!(SafeLabels::default().piece_class(), PieceClass::Empty);
    }

    #[test]
    fn a_value_name_holds_a_hyphen_no_document_name_holds() {
        assert_eq!(value_name(REF_DOMAIN, 3), "ref-v3");
        let mut table = SafeLabels::default();
        assert!(!table.allocate(REF_DOMAIN, "sec:a").contains('-'));
        assert_eq!(ValueSafeLabels::default().piece_class(), PieceClass::Empty);
    }

    #[test]
    fn the_value_stage_is_per_tree_and_writes_its_table() {
        let decl = ValueSafeLabelsStage.decl();
        assert_eq!(decl.name, VALUE_STAGE);
        assert_eq!(decl.scope, Scope::PerTree);
        assert_eq!(decl.writes.len(), 1);
    }

    #[test]
    fn the_stage_is_of_document_scope_and_writes_the_table() {
        let decl = SafeLabelsStage.decl();
        assert_eq!(decl.name, STAGE);
        assert_eq!(decl.scope, Scope::Document);
        assert_eq!(decl.effect, Effect::Compute);
        assert_eq!(decl.writes.len(), 1);
    }
}
