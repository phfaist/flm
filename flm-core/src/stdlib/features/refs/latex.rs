//! The LaTeX side of the [`refs`](super) feature: the recomposition rules
//! that write `\ref` and `\hyperref` back as LaTeX for the `latex-recomposed`
//! backend, the helpers with which a construct's own rule writes its labels,
//! and the render options [`RefsRecomposeOptions`] that shape both.
//!
//! The recomposed LaTeX leaves cross-references to LaTeX: nothing is resolved
//! here. A label is written as a LaTeX `\label` around the label's safe label
//! (the key written in place of an FLM label, `ref1`, `ref2`, …; see
//! [`SafeLabels`](super::SafeLabels)), and a `\ref` as the LaTeX hook
//! `\flmRef` around the same safe label, so that LaTeX pairs the two. A
//! `\hyperref` is written as the LaTeX hook `\flmHyperref` around that safe
//! label and the text the author wrote, recomposed as ordinary content. A
//! LaTeX hook is a macro that the recomposed LaTeX writes and the style file
//! defines with a plain default, which a user redefines in the document's
//! preamble to change what the recomposed LaTeX does at that point
//! ([`preamble`]; the rendering
//! guide lists them under [The LaTeX
//! hooks](crate::guide::rendering#the-latex-hooks)).
//!
//! Each recomposition rule is the default for its own element on the
//! `latex-recomposed` backend only; on every other backend, the feature's
//! rules that resolve references ([`REF_RULE`](super::REF_RULE),
//! [`HYPERREF_RULE`](super::HYPERREF_RULE)) stay the default.
//!
//! No rule here writes a label: a `\label` is a field, data that the
//! construct written before it reads, so the construct's own rule writes the
//! labels it read (the heading rule for a heading, the math rule for an
//! equation line) through [`stage_label`] and [`stage_label_group`].
//!
//! # What is written
//!
//! With the default options, `\section{A}\label{sec:a}` and `\ref{sec:a}`
//! become `\flmHeading`, a newline, `\section{A}{\flmLabels{\label{ref1}}}`
//! and `\flmRef{ref1}`.
//! [`REF_COMMAND`](crate::stdlib::backends::latex::preamble::REF_COMMAND)
//! (`\flmRef`) is the *reference hook*: the style file defines it with
//! `\zcref` of the `zref-clever` package, which writes a reference with the
//! name of its target ("Section 2"), as FLM's `\ref` does, while LaTeX's own
//! `\ref` prints the number alone. A user who wants references typeset
//! differently redefines that one macro instead of rendering the document
//! again ([`refs_piece`](crate::stdlib::backends::latex::preamble::refs_piece)).
//! The render option
//! [`label_hooks`](crate::stdlib::backends::latex_recomposed::LatexRecomposedRenderOptions::label_hooks)
//! turns the hooks off; the recomposed LaTeX then writes a command followed
//! by the keys in braces itself, and no option ([`stage_reference`]): with
//! `noprefix`, LaTeX's own `\ref{ref1}`; with `S` or `capital`, the
//! capitalized command, `\zcref[S]{ref1}` by default; otherwise the
//! reference command, `\zcref{ref1}` by default. The render options
//! [`ref_nohook_command`](crate::stdlib::backends::latex_recomposed::LatexRecomposedRenderOptions::ref_nohook_command)
//! and
//! [`ref_nohook_command_capitalized`](crate::stdlib::backends::latex_recomposed::LatexRecomposedRenderOptions::ref_nohook_command_capitalized)
//! give the last two, such as `\cref` and `\Cref` of the `cleveref`
//! package; where the first is unset, the rule requests `zref-clever`, and
//! where it is set, nothing is requested.
//!
//! `\hyperref[sec:a]{the \emph{first} part}` becomes
//! `\flmHyperref{ref1}{the \emph{first} part}`: the same safe label, and the
//! author's text lowered through the ordinary rules, so that a user
//! definition, a special character or mathematics inside it is written as it
//! is written anywhere else.
//! [`HYPERREF_COMMAND`](crate::stdlib::backends::latex::preamble::HYPERREF_COMMAND)
//! (`\flmHyperref`) is the hook of such a reference: its default links the
//! text through the `hyperref` package where the document loaded that
//! package, and prints the text alone where it did not, so that whether a
//! recomposed document carries links stays the author's decision
//! ([`hyperref_piece`](crate::stdlib::backends::latex::preamble::hyperref_piece)).
//! With the hooks off, the recomposed LaTeX writes `\hyperref[{ref1}]{…}`
//! itself and requests the package, as it writes a command itself for a `\ref`
//! ([`stage_hyperref`], which the defterm feature's term link also calls). A
//! `\hyperref` has no options argument, so nothing is translated for it.
//!
//! The rules record their needs as requirements: the definition piece of each
//! hook they write (a unit of LaTeX definitions registered under an
//! identifier `flm.latex.def.<name>`;
//! [`LatexPreambleDef`](crate::stdlib::backends::latex::LatexPreambleDef)),
//! or the LaTeX package they call directly
//! ([`packages`]); the style file
//! written beside the recomposed LaTeX holds what the document required.
//!
//! [`RefsRecomposeOptions`] changes the rest:
//!
//! - With the hooks on, the `\ref` options are written back as an optional
//!   argument, each entry `key` or `key={value}`, separated by commas, in the order of the
//!   reference's key-value argument; a `\ref` written without options gets no
//!   optional argument. They are FLM's own options and are written in FLM's
//!   terms, without translation: the default definition of the hook
//!   translates each option that has a counterpart in `zref-clever`
//!   (`noprefix` becomes that package's `noname`, `abbreviated` its
//!   `abbrev=true`) and drops every other one, the reference then printing
//!   its default wording
//!   ([`refs_piece`](crate::stdlib::backends::latex::preamble::refs_piece)
//!   holds the table). A user who redefines `\flmRef` therefore receives the
//!   options as the document wrote them and maps them as their own reference
//!   command needs. The keys and the text of the values are document text,
//!   staged as text nodes so that the emitter escapes them (`x=Fig_1` becomes
//!   `x={Fig\_1}`); a key that holds a comma or an equals sign is written in
//!   braces; a command inside a value is lowered as anywhere else; the
//!   `=`, the braces around a key or a value and the commas are raw nodes
//!   (`flm.pres.latex.raw`, written byte for byte). The emitter writes the
//!   argument plain, `\flmRef[S,x={Figure}]{ref1}`, and as `[{…}]` once a
//!   value holds a command (its rule for an optional argument).
//! - [`protect`](RefsRecomposeOptions::protect) wraps either reference in
//!   `\NoCaseChange{\protect …}`, which keeps it out of a command that changes
//!   the case of its argument (`\MakeUppercase`), and requests the `textcase`
//!   package, which supplies `\NoCaseChange` on every LaTeX kernel. Off by
//!   default. Without it, the whole reference is uppercased:
//!   `\flmRef[noprefix]{ref1}` inside `\MakeUppercase` reaches the hook as
//!   `NOPREFIX`, a key the hook does not translate, so it is dropped and the
//!   name the author left out comes back; and the safe label itself is
//!   uppercased, so LaTeX looks for a label `REF1`, finds none, and prints
//!   `??` with only a warning. Both failures pass without an error.
//! - [`safe_label_types`](RefsRecomposeOptions::safe_label_types) marks a
//!   label type as [`Raw`](SafeLabelMode::Raw): each of its labels is written
//!   as the [text form](super::LabelIdentity#the-text-form) of its identity,
//!   which is the label itself, `sec:intro`, under the standard rule, and no
//!   safe label is allocated for it. Every type not listed is
//!   [`Safe`](SafeLabelMode::Safe). A text with no type (`\label{intro}`, no
//!   colon) belongs to no type, so the option cannot select it: it is
//!   allocated a safe label and written like any other, and the label scan
//!   reports it as not spelled `type:label`.
//!
//! A [`LabelSpelling`] tells the two cases apart (a safe label, or a label
//! written raw), and [`stage_spelling`] stages (builds into the lowered tree;
//! see [`Lowerer`]) each: a safe label as document text, which the emitter
//! escapes, and a raw label as a raw node. [`stage_label`] writes `\label`
//! around the spelling of one label, and [`stage_label_group`] wraps a group
//! of labels in `\flmLabels`. The rules of the headings, math, theorems,
//! lists, defterm, floats and xnotes features use both, so that a label is
//! written the same way wherever it occurs. [`stage_label`] reads the
//! safe-labels table, so a rule that calls it declares that it reads
//! [`SAFE_LABELS`].
//!
//! Both kinds of mention are read by address, because the text of a label does
//! not determine which label it is ([`identities`](super::identities)):
//! [`stage_label`] takes the reference point and which of its labels it
//! writes, and [`target_spelling`] takes the reference site.
//!
//! # A target that holds a template placeholder
//!
//! A user definition kept as a LaTeX definition is written once into the
//! style file, its template lowered unchanged, placeholders included. A
//! reference in that template whose target is fixed (`(see \ref{sec:intro})`)
//! is written as any reference is: around the label's safe label or, where
//! the target is a label the document never mentions, around a value name of
//! the template's synthesized value ([`value_name`](super::value_name)). A
//! target that points at nothing is reported as the document's own are, at
//! each use site that stages the definition, the template being the
//! caller's text for the document.
//!
//! A reference whose target holds a placeholder (`(see \ref{#1})`) points at
//! a label that only a call supplies, and the characters of a label, which its
//! safe label depends on, are not known before the call. So the rules
//! read the target as characters at lowering ([`read_target_at_lowering`]),
//! which fails for such a target, and each use site of the definition is then
//! expanded instead of written as a call: its reference is written around the
//! safe label of the label that use site supplies, as anywhere else. This
//! holds for `\ref`, `\hyperref` and the math feature's `\eqref` alike. A
//! target that a use site completes into a label that nothing carries is
//! reported and still written with a key: the [value
//! catch-up](crate::guide::concepts_overview#value-catch-up) of the expanded
//! use site resolves its references against the document's labels, reports
//! them as the document's own references are reported, and gives every
//! target that has no safe label in the document a value name
//! ([`value_name`](super::value_name)). For a label of a type written raw, the
//! text form of its identity is written.
//!
//! # A target whose identity depends on the use
//!
//! A [rule for the identities of labels](super::identities) can make a label
//! local to a place, for instance to a source. Which label a reference in the
//! template of a user definition refers to then depends on where the definition
//! is used, although the text of the target is fixed. The rule answers
//! [`TargetIdentity::AtUse`](super::TargetIdentity::AtUse) for such a target.
//! [`target_spelling`] then returns [`LowerError::NeedsUseSite`], and each use
//! site of the definition is expanded, as for a target that holds a
//! placeholder. The reference of each use site is written around the safe label
//! of the label that it refers to there. The standard rule never gives this
//! answer.
//!
//! # A label in the template of a user definition
//!
//! A label in such a template is a different case: it declares a fact about
//! the document, and the definition is refused
//! ([`userdefs::kept`](crate::stdlib::features::userdefs::kept)).
//!
//! # Labels are written in groups, inside `\flmLabels` when the hooks are on
//!
//! `\flmLabels{…}` is the *labels hook*: outside mathematics it runs the
//! `\label` commands as they are written, and on a line of a display-math
//! environment it makes every label after the first
//! resolve to that line's number, which `amsmath` alone does not do
//! ([`labels_piece`](crate::stdlib::backends::latex::preamble::labels_piece)).
//! The hook wraps a *group* of labels, so the rule that owns the group writes
//! it (the heading rule for a heading's label fields, the math rule for an
//! equation line's labels) through [`stage_label_group`], around the bare
//! `\label` commands that [`stage_label`] writes. No rule writes a label in
//! any other way: a `\label` is a field, and a field node that reached a
//! backend on its own would be an error. A feature that declares a labeled
//! construct of its own calls both helpers in its own recomposition rule.
//! With the hooks on, every label of the recomposed LaTeX is then written
//! inside `\flmLabels`; with the render option
//! [`label_hooks`](crate::stdlib::backends::latex_recomposed::LatexRecomposedRenderOptions::label_hooks)
//! off, the same groups are written as bare `\label` commands.
//!
//! This also holds in a registry built without this feature. The safe-labels
//! table is then absent, so [`stage_label`] writes the label as the
//! document wrote it rather than a safe label, but the group and the hook
//! around it are the same: a definition piece of the LaTeX family
//! ([`preamble::LABELS`]) defines `\flmLabels`, not this feature. Such a
//! registry can also ask that an
//! equation line's labels be left out of the output altogether
//! ([`math_passthrough::latex`](crate::math_passthrough::latex)).

use std::collections::BTreeMap;
use std::sync::Arc;

use techy::core::node::{BuildId, NodeRef, NodeTree};
use techy::extract::KeyValsArgument;

use crate::core::lowering::{
    DefaultMark, Lower, LowerCx, LowerError, Lowerer, Lowering, LoweringDecl, LoweringRule,
    UseSiteReason, chars_at_lowering,
};
use crate::core::registry::{BuildError, FeatureBuilder};
use crate::lang::Flm;
use crate::lang::mint::key_vals_argument;
use crate::model::aspects::{Label, PointId, RefDisplayOptions};
use crate::model::names::{ElementName, Name};
use crate::stdlib::backends::latex::construct::{ARG_SLOT, MACRO, RAW};
use crate::stdlib::backends::latex::{
    LatexArgShape, LatexMacroPayload, LatexRawPayload,
};
use crate::stdlib::backends::latex::{packages, preamble};
use crate::stdlib::backends::latex_recomposed::{BACKEND, LatexRecomposedRenderOptions, LatexText};
use crate::stdlib::backends::lowering::lower_arg_named_or_nothing;
use crate::stdlib::features::numbering::PrefixWords;

use super::elements::{
    ABBREVIATED_VARIANT, CAPITAL_KEY, CAPITAL_VARIANT, HYPERREF, LOWERCASE_VARIANT, OPTIONS_ARG, REF, TARGET_ARG,
    TEXT_ARG, reference_targets,
};
use super::safe_labels::{
    LabelSpelling, REF_DOMAIN, SAFE_LABELS, TargetSpelling, VALUE_SAFE_LABELS,
};
use super::stages::point_index;
use super::tables::SiteId;

/// The name of the recomposition rule of `\ref`,
/// `flm.ref.lower.latex-recomposed`, whose implementation is
/// [`RefLatexRule`]: the default for `flm.ref` on the `latex-recomposed`
/// backend.
pub const REF_LATEX_RULE: &str = "flm.ref.lower.latex-recomposed";

/// The name of the recomposition rule of `\hyperref`,
/// `flm.hyperref.lower.latex-recomposed`, whose implementation is
/// [`HyperrefLatexRule`]: the default for `flm.hyperref` on the
/// `latex-recomposed` backend.
pub const HYPERREF_LATEX_RULE: &str = "flm.hyperref.lower.latex-recomposed";

/// The LaTeX label command, `label`: the command in which [`stage_label`]
/// writes a label, inside the labels hook `\flmLabels` when the hooks are on
/// (the render option
/// [`label_hooks`](crate::stdlib::backends::latex_recomposed::LatexRecomposedRenderOptions::label_hooks)).
pub const LABEL_COMMAND: &str = "label";

/// LaTeX's own reference command, `ref`, which prints the number or title of
/// its target alone: what a reference with the option `noprefix` is written
/// as when the label hooks are off (the render option
/// [`label_hooks`](crate::stdlib::backends::latex_recomposed::LatexRecomposedRenderOptions::label_hooks)),
/// one `\ref` per target.
pub const LATEX_REF_COMMAND: &str = "ref";

/// The reference command that writes a reference with the label hooks off
/// where the render option
/// [`ref_nohook_command`](crate::stdlib::backends::latex_recomposed::LatexRecomposedRenderOptions::ref_nohook_command)
/// is unset, `\zcref` of the `zref-clever` package: the command that the
/// default definition of the hook `\flmRef` runs.
pub const DEFAULT_REF_NOHOOK_COMMAND: &str = "\\zcref";

/// The capitalized command that writes a reference with the option `S` or
/// `capital` with the label hooks off where the render options
/// [`ref_nohook_command_capitalized`](crate::stdlib::backends::latex_recomposed::LatexRecomposedRenderOptions::ref_nohook_command_capitalized)
/// and
/// [`ref_nohook_command`](crate::stdlib::backends::latex_recomposed::LatexRecomposedRenderOptions::ref_nohook_command)
/// are both unset, `\zcref[S]`.
pub const DEFAULT_REF_NOHOOK_COMMAND_CAPITALIZED: &str = "\\zcref[S]";

/// How the recomposed LaTeX writes the labels of one label type: by their
/// safe label, or by the text form of their identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Deserialize)]
#[derive(schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SafeLabelMode {
    /// The safe label allocated for the label (`ref3`). The default.
    #[default]
    Safe,
    /// The [text form](super::LabelIdentity#the-text-form) of the label's
    /// identity, which is the label itself, `sec:intro`, under the standard
    /// rule; no safe label is allocated for it.
    Raw,
}

/// The render options of the `refs` feature's recomposition rules: how the
/// recomposed LaTeX writes labels and references (see the module
/// documentation). An option type ([`crate::model::options`]) declared with
/// [`Bind::Render`](crate::model::options::Bind::Render): its value is set per
/// render request.
///
/// # Examples
///
/// ```
/// use flm_core::stdlib::features::refs::{RefsRecomposeOptions, SafeLabelMode};
///
/// let options = RefsRecomposeOptions::default();
/// assert!(options.safe_label_types.is_empty());
/// assert!(!options.protect);
/// let raw_sections = RefsRecomposeOptions {
///     safe_label_types: [(String::from("sec"), SafeLabelMode::Raw)].into_iter().collect(),
///     ..RefsRecomposeOptions::default()
/// };
/// assert_eq!(raw_sections.safe_label_types["sec"], SafeLabelMode::Raw);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Deserialize)]
#[derive(schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct RefsRecomposeOptions {
    /// Per label type (`sec`, `eq`), how its labels are written; a type not
    /// listed is [`Safe`](SafeLabelMode::Safe). Empty by default. A label
    /// with no type belongs to none of these and is always written by its
    /// safe label.
    ///
    /// **You own this: a type set to [`Raw`](SafeLabelMode::Raw).** Its labels
    /// are written as the [text form](super::LabelIdentity#the-text-form) of
    /// their identities instead of as generated safe labels: under the standard
    /// rule, the labels themselves. You must ensure that those labels are
    /// spellings LaTeX can carry through its auxiliary file: a label holding a
    /// character LaTeX treats specially cannot be read back, which the safe
    /// labels exist to avoid. Where another rule gives the identities a scope,
    /// the scope is written too, and must also be text that LaTeX can carry.
    pub safe_label_types: BTreeMap<String, SafeLabelMode>,
    /// Whether a reference is wrapped in `\NoCaseChange{\protect …}`, which
    /// keeps it out of a command that changes the case of its argument
    /// (`\MakeUppercase`). Off by default; when on, the style file requests
    /// the `textcase` package, which supplies `\NoCaseChange` on every LaTeX
    /// kernel.
    ///
    /// A reference left unwrapped inside such a command is uppercased whole,
    /// its options and its safe label alike, and it fails in two ways,
    /// neither of which raises an error.
    /// `\MakeUppercase{… \flmRef[noprefix]{ref1} …}` passes the hook
    /// `NOPREFIX`, a key it does not translate, so it is dropped and the name
    /// the author left out comes back. And the safe label itself is
    /// uppercased, so LaTeX looks for a label `REF1`, finds none, and prints
    /// `??` with only a warning. Turn this on for a document whose headings
    /// or captions are uppercased.
    pub protect: bool,
}

/// The spelling of the label or of the target written as `text` where no
/// table holds a spelling for it: the text as written, in the form
/// `type:label` without the whitespace around the two parts where it is a
/// label.
fn as_written(text: &str) -> LabelSpelling {
    LabelSpelling::Raw(match Label::parse(text) {
        Some(label) => label.to_string(),
        None => String::from(text),
    })
}

/// The spelling of the text `text`, which has no identity, from the document's
/// safe-labels table: the safe label that the table holds under the text, or
/// `None`. Only a text with no identity is looked up by its characters: one
/// that is not of the form `type:label`, or a label that no reference point
/// keeps ([`stage_unkept_label`]).
fn spelling_of_text(lw: &dyn Lowerer, text: &str) -> Result<Option<LabelSpelling>, LowerError> {
    let Some(table) = lw.get(SAFE_LABELS)? else { return Ok(None) };
    let name = table.safe_name(REF_DOMAIN, as_written(text).text());
    Ok(name.map(|name| LabelSpelling::Safe(String::from(name))))
}

/// What to write for the target of the reference site `site`: what the
/// safe-labels table that holds the site records for it, the document's
/// ([`SAFE_LABELS`]) or that of the synthesized value being lowered
/// ([`VALUE_SAFE_LABELS`]). This is a safe label or a value name, or, for a
/// type written raw, the [text form](super::LabelIdentity#the-text-form) of
/// the identity of the target, which is the label itself under the standard
/// rule.
///
/// `written` is the target as the document wrote it, `type:label`. It is
/// written where neither table holds the site, as in a plan without the
/// safe-labels stages.
///
/// Every rule that writes the target of a reference site calls it: those of
/// `\ref`, `\hyperref`, the math feature's `\eqref`, the defterm feature's
/// term link and the theorems feature's back-reference. A rule that calls it
/// declares that it reads both tables, the second optionally where it
/// reads the first optionally.
///
/// # Errors
///
/// Returns [`LowerError::NeedsUseSite`], for the reason
/// [`UseSiteReason::TargetIdentity`], when the identity of the target depends on
/// where a user definition is used
/// ([`TargetIdentity::AtUse`](super::TargetIdentity::AtUse)): each use site of
/// the definition is then expanded (see the [module
/// documentation](self#a-target-whose-identity-depends-on-the-use)). Returns
/// another [`LowerError`] when the calling rule did not declare the reads.
pub fn target_spelling(
    lw: &dyn Lowerer,
    site: SiteId,
    written: &str,
) -> Result<LabelSpelling, LowerError> {
    let target = match lw.get(SAFE_LABELS)?.and_then(|table| table.site(site)) {
        Some(target) => Some(target),
        None => lw.get(VALUE_SAFE_LABELS)?.and_then(|table| table.site(site)),
    };
    match target {
        Some(TargetSpelling::Spelling(spelling)) => Ok(spelling.clone()),
        Some(TargetSpelling::AtUse) => {
            Err(LowerError::NeedsUseSite(UseSiteReason::TargetIdentity { target: written.to_string() }))
        }
        None => Ok(as_written(written)),
    }
}

/// What to write for `text`, a target of the node being lowered that is not of
/// the form `type:label` and declares no site: the safe label that the
/// document's table holds under the text, else the one that the table of the
/// synthesized value being lowered holds for it, else the text.
fn text_target_spelling(lw: &dyn Lowerer, text: &str) -> Result<LabelSpelling, LowerError> {
    if let Some(spelling) = spelling_of_text(lw, text)? {
        return Ok(spelling);
    }
    let value = lw.get(VALUE_SAFE_LABELS)?.and_then(|table| table.text(lw.addr(), text));
    Ok(match value {
        Some(name) => LabelSpelling::Safe(String::from(name)),
        None => as_written(text),
    })
}

/// Stages a spelling: a safe label becomes a text node, which the emitter
/// escapes like document text; a raw label becomes a raw node
/// (`flm.pres.latex.raw`), written byte for byte. Returns that one node, as
/// the content of a node slot of a LaTeX macro construct (techy's `ParsedSlot`,
/// a part of a node's content outside its arguments; the construct holds the
/// content of each argument in one).
///
/// # Errors
///
/// Returns [`LowerError`] when the node could not be built, or when the
/// calling rule did not declare that it produces `flm.pres.latex.raw`.
pub fn stage_spelling(
    cx: &mut LowerCx<'_>,
    lw: &mut dyn Lowerer,
    spelling: &LabelSpelling,
) -> Result<Vec<BuildId>, LowerError> {
    let node = match spelling {
        LabelSpelling::Safe(text) => lw.text(cx, text)?,
        LabelSpelling::Raw(text) => lw.pres_with(
            cx,
            &ElementName::from(RAW),
            LatexRawPayload::new(text.as_str()),
            Vec::new(),
        )?,
    };
    Ok(vec![node])
}

/// Whether the labels and references of this render are written through the
/// LaTeX hooks, read from the backend's render options.
fn label_hooks(lw: &dyn Lowerer) -> Result<bool, LowerError> {
    Ok(lw.option::<LatexRecomposedRenderOptions>()?.label_hooks)
}

/// Stages the options of the `\ref` node `node` as the content of an
/// optional argument (see the module documentation): for each entry of the
/// key-value argument with a key of plain characters, the key as a text node,
/// then, when the entry has a value, a raw node `={`, the nodes of the
/// value's content (its text as text nodes, any other node lowered) and a raw
/// node `}`; the entries separated by raw nodes `,`. Returns `None` when the
/// reference has no options argument or the argument holds no such entry. The
/// content of a value written in braces is the content of the braces.
///
/// A key that holds a comma or an equals sign (`\ref[{a,b}]{…}`, or a list
/// that a user definition passes on through a placeholder) is one key: it is
/// written between raw braces, so that LaTeX reads one key too. Where it is the
/// whole argument, two pairs of braces are written, `\flmRef[{{a,b}}]{…}`,
/// since LaTeX takes one pair off an optional argument that is one brace
/// group. The outer pair is staged here, except for a key that holds a `]`:
/// the emitter writes that pair itself, around every optional argument whose
/// text holds a `]`.
///
/// The calling rule must declare that it produces `flm.pres.latex.raw`.
///
/// # Errors
///
/// Returns [`LowerError`] when a node could not be built or a value's node
/// could not be lowered.
pub fn stage_ref_options(
    cx: &mut LowerCx<'_>,
    lw: &mut dyn Lowerer,
    node: &NodeRef<'_, Flm>,
) -> Result<Option<Vec<BuildId>>, LowerError> {
    let Ok(Some(KeyValsArgument::List(list))) = key_vals_argument(node, OPTIONS_ARG) else {
        return Ok(None);
    };
    let tree = node.tree();
    let raw = |cx: &mut LowerCx<'_>, lw: &mut dyn Lowerer, text: &str| {
        lw.pres_with(cx, &ElementName::from(RAW), LatexRawPayload::new(text), Vec::new())
    };
    let mut nodes = Vec::new();
    let mut needs_outer_braces = false;
    for entry in list.iter() {
        // A key that is not plain characters is not written.
        let Ok(key) = entry.key() else { continue };
        if key.is_empty() {
            continue;
        }
        if !nodes.is_empty() {
            nodes.push(raw(cx, lw, ",")?);
        }
        // A `,` or a `=` in the key is a character of the key, in LaTeX's list too.
        let braced = key.contains([',', '=']);
        if braced {
            nodes.push(raw(cx, lw, "{")?);
        }
        nodes.push(lw.text(cx, &key)?);
        if braced {
            nodes.push(raw(cx, lw, "}")?);
        }
        needs_outer_braces =
            braced && nodes.len() == 3 && entry.value().is_none() && !key.contains(']');
        let Some(value) = entry.value().and_then(|value| value.content()) else { continue };
        nodes.push(raw(cx, lw, "={")?);
        for piece in value.iter() {
            if let Some(text) = piece.chars() {
                nodes.push(lw.text(cx, text)?);
                continue;
            }
            let index = piece.id().index() as u32;
            let Some(slice) = tree.slice(index..index + 1) else {
                return Err(LowerError::structure("a node of a value that is no node of its tree"));
            };
            nodes.extend(lw.lower_nodes(cx, slice)?);
        }
        nodes.push(raw(cx, lw, "}")?);
    }
    if needs_outer_braces {
        nodes.insert(0, raw(cx, lw, "{")?);
        nodes.push(raw(cx, lw, "}")?);
    }
    Ok((!nodes.is_empty()).then_some(nodes))
}

/// Stages the `\label` of one label of the reference point `point`: `\label`
/// as a LaTeX macro construct whose one mandatory argument holds what the
/// safe-labels table ([`SAFE_LABELS`]) records for the label, staged by
/// [`stage_spelling`]. Returns the staged node.
///
/// `mention` says which label of the point is written, counted from 0 as in
/// [`RefPointRecord::mentions`](crate::stdlib::features::refpoints::RefPointRecord::mentions):
/// first the labels that the element computed
/// ([`RefPoint::computed`](crate::model::aspects::RefPoint::computed)), then
/// the labels written in the document, in their order, a text that is not of
/// the form `type:label` included. For an element that computes no label, it
/// is the index in the list that [`label_uses`](super::label_uses) returns. A
/// rule that writes the labels of another node, such as the rule of a list for
/// its items, passes the point of that node ([`Lowerer::addr_of`]).
///
/// `written` is the label as the document wrote it. It is written where the
/// plan holds no safe-labels table, or where the table holds nothing for the
/// point, such as a point of a synthesized value. There, a text that is not of
/// the form `type:label` is written as the safe label that the table holds for
/// the text, if any: such a text has no identity.
///
/// The label is written bare; pass the labels of one group to
/// [`stage_label_group`], which wraps them in the labels hook.
///
/// # Errors
///
/// Returns [`LowerError`] when a node could not be built, when the calling
/// rule did not declare that it reads `flm.labels.safe`, or when it did not
/// declare that it produces `flm.pres.latex.macro` and
/// `flm.pres.latex.raw`.
pub fn stage_label(
    cx: &mut LowerCx<'_>,
    lw: &mut dyn Lowerer,
    point: PointId,
    mention: usize,
    written: &str,
) -> Result<BuildId, LowerError> {
    let recorded = lw.get(SAFE_LABELS)?.and_then(|table| table.point(point).get(mention)).cloned();
    let spelling = match recorded {
        Some(spelling) => Some(spelling),
        None if Label::parse(written).is_none() => spelling_of_text(lw, written)?,
        None => None,
    };
    label_command(cx, lw, &spelling.unwrap_or_else(|| as_written(written)))
}

/// Stages the `\label` of a label that no reference point keeps, such as one
/// written on an equation line without a number, an error of the document that
/// the `math` feature reports. Such a label has no identity. It is looked up
/// by its text `written`: it is written as the safe label that the text has
/// where a reference mentions it, so that LaTeX pairs the two, and as written
/// otherwise.
///
/// # Errors
///
/// As [`stage_label`].
pub(crate) fn stage_unkept_label(
    cx: &mut LowerCx<'_>,
    lw: &mut dyn Lowerer,
    written: &str,
) -> Result<BuildId, LowerError> {
    let spelling = spelling_of_text(lw, written)?.unwrap_or_else(|| as_written(written));
    label_command(cx, lw, &spelling)
}

/// Stages `\label` around the spelling `spelling`.
fn label_command(
    cx: &mut LowerCx<'_>,
    lw: &mut dyn Lowerer,
    spelling: &LabelSpelling,
) -> Result<BuildId, LowerError> {
    let target = stage_spelling(cx, lw, spelling)?;
    lw.pres_slots_with(
        cx,
        &ElementName::from(MACRO),
        LatexMacroPayload::new(LABEL_COMMAND, [LatexArgShape::Mandatory]),
        vec![(String::from(ARG_SLOT), target)],
    )
}

/// Wraps a group of `\label` nodes, already staged by [`stage_label`], in the
/// labels hook `\flmLabels{…}`, and requires the definition piece that
/// defines the hook ([`preamble::LABELS`]).
///
/// Every group of labels in a recomposed LaTeX document goes through this
/// function (a heading's label fields, the labels of one line of a
/// display-math environment), so that a user changes what a group of labels
/// does by redefining `\flmLabels`, and so that every label after the first
/// on a line of mathematics resolves. A caller may have no labels to write at
/// all: the math rule leaves an equation line's labels out entirely where the
/// render options ask it to in a registry without this feature
/// ([`math_passthrough::latex`](crate::math_passthrough::latex) says when).
///
/// `labels` is the group's staged nodes, which the hook holds between its
/// braces; the result is the node to stage in their place. With
/// [`label_hooks`](crate::stdlib::backends::latex_recomposed::LatexRecomposedRenderOptions::label_hooks)
/// off, `labels` is returned unchanged and nothing is required: the
/// recomposed LaTeX then holds bare `\label` commands.
///
/// An empty group is wrapped too when `empty_group` is true — the heading
/// rule writes `{\flmLabels{}}` for a heading with no label, one shape for
/// every heading — and is given back empty when it is false, so that a line
/// of mathematics with no label carries nothing.
///
/// # Errors
///
/// Returns [`LowerError`] when the node could not be built, when the render
/// options could not be read, or when the calling rule did not declare that
/// it produces `flm.pres.latex.macro`.
pub fn stage_label_group(
    cx: &mut LowerCx<'_>,
    lw: &mut dyn Lowerer,
    labels: Vec<BuildId>,
    empty_group: bool,
) -> Result<Vec<BuildId>, LowerError> {
    if !label_hooks(lw)? || (labels.is_empty() && !empty_group) {
        return Ok(labels);
    }
    lw.require(&Name::from(preamble::LABELS));
    let group = lw.pres_slots_with(
        cx,
        &ElementName::from(MACRO),
        LatexMacroPayload::new(preamble::LABELS_COMMAND, [LatexArgShape::Mandatory]),
        vec![(String::from(ARG_SLOT), labels)],
    )?;
    Ok(vec![group])
}

/// Stages `\flmLabelsWithDisplayText{<display text>}{<labels>}`, the LaTeX
/// hook that makes a group of labels refer to a place LaTeX does not number,
/// with the display text as what a reference to them prints
/// ([`label_display_text_piece`](preamble::label_display_text_piece)), and
/// requires the definition pieces of the hook and of the reference type that
/// prints the text alone. Returns the staged node.
///
/// `text` is the display text, already lowered by the caller: the place's
/// own words (a defined term, an unnumbered float's caption, or the
/// alternative text written in the caption's brackets). LaTeX typesets the
/// display text at every reference. A defined term is lowered exactly as
/// where it is written, an xnote in it included, which is then typeset again
/// at every reference; a float's caption that holds an xnote is given as
/// shown again, the xnote standing as nothing
/// ([`floats::latex`](crate::stdlib::features::floats::latex)).
/// `group` is the labels, already wrapped by [`stage_label_group`].
///
/// The definition rule of the `defterm` feature and the float rule of the
/// `floats` feature call it; no other rule writes this hook.
///
/// # Errors
///
/// Returns [`LowerError`] when a node could not be built, or when the calling
/// rule did not declare that it produces `flm.pres.latex.macro`.
pub fn stage_labels_with_display_text(
    cx: &mut LowerCx<'_>,
    lw: &mut dyn Lowerer,
    text: Vec<BuildId>,
    group: Vec<BuildId>,
) -> Result<BuildId, LowerError> {
    lw.require(&Name::from(preamble::LABEL_DISPLAY_TEXT));
    lw.require(&Name::from(preamble::ZREF_CLEVER_TYPE));
    lw.pres_slots_with(
        cx,
        &ElementName::from(MACRO),
        LatexMacroPayload::new(
            preamble::LABELS_WITH_DISPLAY_TEXT_COMMAND,
            [LatexArgShape::Mandatory, LatexArgShape::Mandatory],
        ),
        vec![(String::from(ARG_SLOT), text), (String::from(ARG_SLOT), group)],
    )
}

/// Returns the keys and words of a `zref-clever` reference type, which
/// [`stage_reference_type_setup`] writes as
/// `\zcRefTypeSetup{<type>}{<key>={<word>},…}`. `words` holds the prefix
/// words (such as `Theorem`) that FLM's other outputs write before the number
/// of a reference to the type's targets. A feature that declares a
/// `zref-clever` reference type for its numbered constructs calls it; the
/// theorems and floats features do.
///
/// The keys are the package's, each mapped to the variant of `words` that
/// FLM itself writes where the recomposed LaTeX's reference hook asks the
/// package for that key
/// ([`refs_piece`](crate::stdlib::backends::latex::preamble::refs_piece)):
///
/// | key | words |
/// |---|---|
/// | `Name-sg`, `Name-pl` — printed for `S` and `capital` | the [`CAPITAL_VARIANT`], else the base words |
/// | `name-sg`, `name-pl` — printed by default and for `lowercase` | the [`LOWERCASE_VARIANT`], else the base words |
/// | `Name-sg-ab`, `name-sg-ab`, `Name-pl-ab`, `name-pl-ab` — printed for `abbreviated` | the [`ABBREVIATED_VARIANT`], where `words` declares it; the keys are left out otherwise |
///
/// The abbreviated pair of words serves the capitalized and the lowercase
/// abbreviated keys alike. Each word is given without the tie that joins it
/// to a number on FLM's outputs (a trailing `~`) and without the whitespace
/// around it (`Fig.~` gives `Fig.`), since `zref-clever` places its own space
/// between the name and the number. The words are FLM text, which the caller
/// compiles.
///
/// The keys come in the order of the table: `Name-sg`, `name-sg`, `Name-pl`,
/// `name-pl`, then the four abbreviated keys.
pub fn reference_type_words(words: &PrefixWords) -> Vec<(&'static str, &str)> {
    let base = &words.base;
    let capital = words.variants.get(CAPITAL_VARIANT).unwrap_or(base);
    let lowercase = words.variants.get(LOWERCASE_VARIANT).unwrap_or(base);
    let mut keys = vec![
        ("Name-sg", untied(&capital.one)),
        ("name-sg", untied(&lowercase.one)),
        ("Name-pl", untied(&capital.other)),
        ("name-pl", untied(&lowercase.other)),
    ];
    if let Some(abbreviated) = words.variants.get(ABBREVIATED_VARIANT) {
        let (one, other) = (untied(&abbreviated.one), untied(&abbreviated.other));
        keys.extend([("Name-sg-ab", one), ("name-sg-ab", one), ("Name-pl-ab", other), ("name-pl-ab", other)]);
    }
    keys
}

/// `word` without the tie that joins it to a number on FLM's own outputs (a
/// trailing `~`) and without the whitespace around it: `Fig.~` gives `Fig.`.
fn untied(word: &str) -> &str {
    let word = word.trim();
    word.strip_suffix('~').unwrap_or(word).trim_end()
}

/// Stages `\zcRefTypeSetup{<type>}{<key>={<word>},…}`, the declaration of
/// the `zref-clever` reference type `type_name`, with its keys and words in
/// the order of `keys` (the keys of [`reference_type_words`], each word
/// compiled as FLM content, which is lowered here), and requires the package.
/// Returns the staged nodes. The caller places the declaration where it
/// belongs in the style file, with any condition it is guarded by or any
/// text that follows it, and calls this function only where references are
/// `zref-clever`'s
/// ([`references_are_zref_clever`](crate::stdlib::backends::latex_recomposed::LatexRecomposedRenderOptions::references_are_zref_clever)):
/// a document whose references use a command of the user's neither loads
/// the package nor declares its reference types.
///
/// # Errors
///
/// Returns [`LowerError`] when a word could not be lowered or a node could
/// not be built, or when the calling rule did not declare that it produces
/// `flm.pres.latex.raw`.
pub fn stage_reference_type_setup(
    cx: &mut LowerCx<'_>,
    lw: &mut dyn Lowerer,
    type_name: &str,
    keys: &[(&'static str, Arc<NodeTree<Flm>>)],
) -> Result<Vec<BuildId>, LowerError> {
    lw.require(&Name::from(packages::ZREF_CLEVER));
    let mut body = vec![raw(cx, lw, &format!("\\zcRefTypeSetup{{{type_name}}}{{"))?];
    for (at, (key, word)) in keys.iter().enumerate() {
        let separator = if at == 0 { "" } else { "," };
        body.push(raw(cx, lw, &format!("{separator}{key}={{"))?);
        body.extend(lw.splice(cx, word)?);
        body.push(raw(cx, lw, "}")?);
    }
    body.push(raw(cx, lw, "}")?);
    Ok(body)
}

/// The implementation of [`REF_LATEX_RULE`]: it writes the reference hook
/// `\flmRef` around the spelling of each target, separated by commas, with
/// the options as an optional argument, or with the hooks off the command
/// that the options select, without them ([`stage_reference`]); wrapped in
/// `\NoCaseChange` when [`protect`](RefsRecomposeOptions::protect) is on. See
/// the module documentation.
#[derive(Debug, Default, Clone, Copy)]
pub struct RefLatexRule;

impl Lower for RefLatexRule {
    fn lower(
        &self,
        node: NodeRef<'_, Flm>,
        cx: &mut LowerCx<'_>,
        lw: &mut dyn Lowerer,
    ) -> Result<Lowering, LowerError> {
        let options = lw.option::<RefsRecomposeOptions>()?.clone();
        let targets = written_targets(lw, &node)?;
        let mut reference = stage_reference(cx, lw, Some(&node), &targets)?;
        if options.protect {
            reference = vec![protected(cx, lw, reference)?];
        }
        Ok(Lowering::Emit(reference))
    }
}

/// Stages a reference to the targets `targets`, each the spelling of one
/// target ([`target_spelling`]), as the render options select, and requires
/// what defines what it writes. Returns the staged nodes. Among keys separated
/// by commas, a spelling that holds a comma itself (a label written raw, as in
/// `\ref{{eq:a,b}}`) is written in braces, so that LaTeX reads one key.
///
/// `node` is the `\ref` node whose options the reference carries, or `None`
/// for a reference that carries none (the theorems feature's back-reference
/// of a proof).
///
/// - With the render option
///   [`label_hooks`](crate::stdlib::backends::latex_recomposed::LatexRecomposedRenderOptions::label_hooks)
///   on: the reference hook, `\flmRef[<options>]{<keys>}`, the keys
///   separated by commas and the options staged by [`stage_ref_options`]; it
///   requires the hook's definition piece ([`preamble::REFS`]).
/// - With it off: a command followed by the keys in braces, and no option
///   written. The options select the command
///   ([`ref_display_options`](super::ref_display_options) reads them): with
///   `noprefix`, LaTeX's own `\ref{<key>}`, one per target, separated by a
///   comma and a space; with `S` or `capital`, wherever it stands among the
///   options, the capitalized command, the render option
///   [`ref_nohook_command_capitalized`](crate::stdlib::backends::latex_recomposed::LatexRecomposedRenderOptions::ref_nohook_command_capitalized)
///   ([`DEFAULT_REF_NOHOOK_COMMAND_CAPITALIZED`] where it and
///   `ref_nohook_command` are unset, `ref_nohook_command` where only it is
///   set); in every other case the reference command, the render option
///   [`ref_nohook_command`](crate::stdlib::backends::latex_recomposed::LatexRecomposedRenderOptions::ref_nohook_command)
///   ([`DEFAULT_REF_NOHOOK_COMMAND`] where it is unset). The `zref-clever`
///   package is requested where references are `zref-clever`'s
///   ([`references_are_zref_clever`](crate::stdlib::backends::latex_recomposed::LatexRecomposedRenderOptions::references_are_zref_clever)),
///   and nothing otherwise: the package that defines a command of the
///   user's is the user's.
///
/// The rule of `\ref` and the theorems feature's rule of a proof's
/// back-reference call it, so that the two write a reference alike.
///
/// # Errors
///
/// Returns [`LowerError`] when a node could not be built, an option's value
/// could not be lowered, the render options could not be read, or the
/// calling rule did not declare that it produces `flm.pres.latex.macro` and
/// `flm.pres.latex.raw`.
pub fn stage_reference(
    cx: &mut LowerCx<'_>,
    lw: &mut dyn Lowerer,
    node: Option<&NodeRef<'_, Flm>>,
    targets: &[LabelSpelling],
) -> Result<Vec<BuildId>, LowerError> {
    if label_hooks(lw)? {
        // The recomposed LaTeX names `\flmRef` and the style file says what
        // it does.
        lw.require(&Name::from(preamble::REFS));
        let mut shapes = Vec::new();
        let mut slots = Vec::new();
        let keyvals = match node {
            Some(node) => stage_ref_options(cx, lw, node)?,
            None => None,
        };
        if let Some(keyvals) = keyvals {
            shapes.push(LatexArgShape::Optional);
            slots.push((String::from(ARG_SLOT), keyvals));
        }
        shapes.push(LatexArgShape::Mandatory);
        slots.push((String::from(ARG_SLOT), joined(cx, lw, targets)?));
        let reference = lw.pres_slots_with(
            cx,
            &ElementName::from(MACRO),
            LatexMacroPayload::new(preamble::REF_COMMAND, shapes),
            slots,
        )?;
        return Ok(vec![reference]);
    }
    let render = lw.option::<LatexRecomposedRenderOptions>()?;
    let zref_clever = render.references_are_zref_clever();
    let display = node.map(super::ref_display_options).unwrap_or_default();
    let capitalized = node.is_some_and(asks_capital);
    let command = nohook_command(render, &display, capitalized).map(String::from);
    if zref_clever {
        lw.require(&Name::from(packages::ZREF_CLEVER));
    }
    let Some(command) = command else {
        // `\ref` takes one key: one per target, and one with no key where
        // no target could be read, so that a command is written as for any
        // other reference.
        let mut keys = Vec::with_capacity(targets.len().max(1));
        for target in targets {
            keys.push(stage_spelling(cx, lw, target)?);
        }
        if keys.is_empty() {
            keys.push(Vec::new());
        }
        let mut out = Vec::with_capacity(2 * keys.len());
        for (index, key) in keys.into_iter().enumerate() {
            if index > 0 {
                out.push(lw.text(cx, ", ")?);
            }
            out.push(lw.pres_slots_with(
                cx,
                &ElementName::from(MACRO),
                LatexMacroPayload::new(LATEX_REF_COMMAND, [LatexArgShape::Mandatory]),
                vec![(String::from(ARG_SLOT), key)],
            )?);
        }
        return Ok(out);
    };
    // The command is LaTeX text, written as given before the braced keys.
    let mut out = vec![raw(cx, lw, &command)?, raw(cx, lw, "{")?];
    out.extend(joined(cx, lw, targets)?);
    out.push(raw(cx, lw, "}")?);
    Ok(out)
}

/// The command that writes a reference with the label hooks off, for the
/// options `display`, whether the reference asks for the capitalized form
/// (`capitalized`, [`asks_capital`]) and the render options `render`, as
/// LaTeX text, or `None` for LaTeX's own `\ref` (the option `noprefix`). See
/// [`stage_reference`].
fn nohook_command<'o>(
    render: &'o LatexRecomposedRenderOptions,
    display: &RefDisplayOptions,
    capitalized: bool,
) -> Option<&'o str> {
    if !display.with_prefix {
        return None;
    }
    let command = render.ref_nohook_command.as_ref().map(LatexText::as_str);
    Some(match (capitalized, &render.ref_nohook_command_capitalized, command) {
        (true, Some(capitalized), _) => capitalized.as_str(),
        (true, None, Some(command)) => command,
        (true, None, None) => DEFAULT_REF_NOHOOK_COMMAND_CAPITALIZED,
        (false, _, command) => command.unwrap_or(DEFAULT_REF_NOHOOK_COMMAND),
    })
}

/// Whether the options of the `\ref` node `node` include [`CAPITAL_KEY`]
/// (`S`) or [`CAPITAL_VARIANT`] (`capital`), wherever it stands: the other
/// options have no effect on the command of a reference written with the
/// label hooks off ([`stage_reference`]). An absent argument asks for
/// nothing.
fn asks_capital(node: &NodeRef<'_, Flm>) -> bool {
    let Ok(Some(KeyValsArgument::List(list))) = key_vals_argument(node, OPTIONS_ARG) else {
        return false;
    };
    list.iter().any(|entry| entry.key().is_ok_and(|key| matches!(&*key, CAPITAL_KEY | CAPITAL_VARIANT)))
}

/// Stages the spellings of the targets of a reference, separated by commas, as
/// the content of one argument. A spelling that holds a comma is written
/// between raw braces, which keep it one item of LaTeX's list.
fn joined(
    cx: &mut LowerCx<'_>,
    lw: &mut dyn Lowerer,
    targets: &[LabelSpelling],
) -> Result<Vec<BuildId>, LowerError> {
    let mut out = Vec::new();
    for (index, target) in targets.iter().enumerate() {
        if index > 0 {
            out.push(lw.text(cx, ",")?);
        }
        let braced = target.text().contains(',');
        if braced {
            out.push(raw(cx, lw, "{")?);
        }
        out.extend(stage_spelling(cx, lw, target)?);
        if braced {
            out.push(raw(cx, lw, "}")?);
        }
    }
    Ok(out)
}

/// Stages `text` as a raw node, written byte for byte.
fn raw(cx: &mut LowerCx<'_>, lw: &mut dyn Lowerer, text: &str) -> Result<BuildId, LowerError> {
    lw.pres_with(cx, &ElementName::from(RAW), LatexRawPayload::new(text), Vec::new())
}

/// What to write for the targets of a reference node (a `\ref` or a
/// `\hyperref`), one entry per target: the safe label that the safe-labels
/// stage allocated, or the value name a synthesized value spliced at lowering
/// gives it, or the [text form](super::LabelIdentity#the-text-form) of its
/// identity where its type is written raw ([`target_spelling`]). A node whose
/// target could not be read gives no entry; a target holding a template's
/// placeholder cannot be written ([`read_target_at_lowering`]).
///
/// # Errors
///
/// Returns [`LowerError`] when the target holds a template's placeholder or its
/// identity depends on the use ([`LowerError::NeedsUseSite`]), and when the
/// safe-labels table cannot be read.
fn written_targets(lw: &dyn Lowerer, node: &NodeRef<'_, Flm>) -> Result<Vec<LabelSpelling>, LowerError> {
    read_target_at_lowering(node)?;
    let targets = reference_targets(node).unwrap_or_default();
    let mut out = Vec::with_capacity(targets.len());
    // The node declares one site for each target that is a label, in order.
    let mut sites = 0;
    for target in &targets {
        out.push(if target.label.is_some() {
            let site = SiteId { addr: lw.addr(), index: point_index(sites) };
            sites += 1;
            target_spelling(lw, site, &target.text)?
        } else {
            text_target_spelling(lw, &target.text)?
        });
    }
    Ok(out)
}

/// Checks that the target of the reference node `node` (its argument named
/// [`TARGET_ARG`]) can be written; it returns nothing of the target. It reads
/// the target as characters at lowering ([`chars_at_lowering`]), which writing
/// it requires, since a label is known by its characters, and discards them;
/// the rule then reads the target through the readers the label scan
/// ([`SCAN`](super::SCAN)) uses. Nothing is read where the node has no such
/// argument, and content that is not characters passes, the target then
/// pointing at nothing, as the label scan reads it.
///
/// Every recomposition rule of a reference command calls it before it writes
/// its target: those of `\ref`, `\hyperref` and the math feature's
/// `\eqref`.
///
/// # Errors
///
/// Returns [`LowerError::NeedsUseSite`] for a target holding a
/// placeholder of a template lowered unchanged, whose characters only a call
/// supplies: the user definition's use sites are then expanded (see the
/// [module documentation](self#a-target-that-holds-a-template-placeholder)).
pub fn read_target_at_lowering(node: &NodeRef<'_, Flm>) -> Result<(), LowerError> {
    if let Ok(Some(content)) = node.argument_content_nodes_named(TARGET_ARG) {
        // Characters or not, the target is then read by the label scan's
        // own readers; only the outcome for a placeholder acts here.
        let _characters = chars_at_lowering(content.iter())?;
    }
    Ok(())
}

/// Wraps the staged nodes of a reference in `\NoCaseChange{\protect …}`,
/// which keeps it out of a command that changes the case of its argument, and requests the
/// package that supplies `\NoCaseChange`: what
/// [`protect`](RefsRecomposeOptions::protect) asks for, written the same way
/// for either reference command.
///
/// The LaTeX kernel defines `\NoCaseChange` from its 2022 release on, and the
/// `textcase` package supplies it on every kernel, so the rule requests that
/// package.
///
/// # Errors
///
/// Returns [`LowerError`] when a node could not be built, or when the calling
/// rule did not declare that it produces `flm.pres.latex.macro` and
/// `flm.pres.latex.raw`.
fn protected(
    cx: &mut LowerCx<'_>,
    lw: &mut dyn Lowerer,
    reference: Vec<BuildId>,
) -> Result<BuildId, LowerError> {
    lw.require(&Name::from(packages::TEXTCASE));
    let mut content = vec![raw(cx, lw, "\\protect")?];
    content.extend(reference);
    lw.pres_slots_with(
        cx,
        &ElementName::from(MACRO),
        LatexMacroPayload::new(preamble::NO_CASE_CHANGE, [LatexArgShape::Mandatory]),
        vec![(String::from(ARG_SLOT), content)],
    )
}

/// Stages a reference that shows the author's text, around `target`, the
/// staged spelling of the target's label, and `shown`, the lowered text, in
/// the form that the render option
/// [`label_hooks`](crate::stdlib::backends::latex_recomposed::LatexRecomposedRenderOptions::label_hooks)
/// selects:
///
/// - with it on, the LaTeX hook `\flmHyperref{<target>}{<shown>}`
///   ([`preamble::HYPERREF_COMMAND`]), requiring the hook's definition piece
///   ([`preamble::HYPERREF`]);
/// - with it off, the `hyperref` package's own `\hyperref[<target>]{<shown>}`
///   ([`preamble::HYPERREF_PACKAGE_COMMAND`]), requesting the package
///   ([`packages::HYPERREF`]).
///
/// The rule of `\hyperref` and the defterm feature's rule of a term link
/// with its hooks off call it, so that the two write such a reference alike.
/// The protection of the rule of `\hyperref`
/// ([`protect`](RefsRecomposeOptions::protect)) is the caller's.
///
/// # Errors
///
/// Returns [`LowerError`] when the node could not be built, the render
/// options could not be read, or the calling rule did not declare that it
/// reads the backend's render options and produces `flm.pres.latex.macro`.
pub fn stage_hyperref(
    cx: &mut LowerCx<'_>,
    lw: &mut dyn Lowerer,
    target: Vec<BuildId>,
    shown: Vec<BuildId>,
) -> Result<BuildId, LowerError> {
    // With the hook, the recomposed LaTeX names `\flmHyperref` and the
    // style file says what it does — link the text through `hyperref`
    // where the document loaded that package, print it alone where it did
    // not. Without the hook, the recomposed LaTeX writes the package's own
    // command and requests the package itself, so the choice the hook
    // leaves to the author is made here.
    // The two identifiers are spelled alike and are different things:
    // `preamble::HYPERREF` is the definition piece that defines the hook
    // `\flmHyperref`, `packages::HYPERREF` the LaTeX package `hyperref`
    // that defines `\hyperref`.
    let (command, shapes) = if label_hooks(lw)? {
        let hyperref_piece = preamble::HYPERREF;
        lw.require(&Name::from(hyperref_piece));
        (preamble::HYPERREF_COMMAND, vec![LatexArgShape::Mandatory, LatexArgShape::Mandatory])
    } else {
        let hyperref_package = packages::HYPERREF;
        lw.require(&Name::from(hyperref_package));
        (preamble::HYPERREF_PACKAGE_COMMAND, vec![LatexArgShape::Optional, LatexArgShape::Mandatory])
    };
    lw.pres_slots_with(
        cx,
        &ElementName::from(MACRO),
        LatexMacroPayload::new(command, shapes),
        vec![(String::from(ARG_SLOT), target), (String::from(ARG_SLOT), shown)],
    )
}

/// The implementation of [`HYPERREF_LATEX_RULE`]: it writes the hook
/// `\flmHyperref` (or the `hyperref` package's `\hyperref` with the hooks
/// off) around the target's spelling and the author's text, wrapped in
/// `\NoCaseChange` when [`protect`](RefsRecomposeOptions::protect) is on. See
/// the module documentation.
#[derive(Debug, Default, Clone, Copy)]
pub struct HyperrefLatexRule;

impl Lower for HyperrefLatexRule {
    fn lower(
        &self,
        node: NodeRef<'_, Flm>,
        cx: &mut LowerCx<'_>,
        lw: &mut dyn Lowerer,
    ) -> Result<Lowering, LowerError> {
        let options = lw.option::<RefsRecomposeOptions>()?.clone();
        // A `\hyperref` has one target, or none that can be written.
        let target = match written_targets(lw, &node)?.first() {
            Some(target) => stage_spelling(cx, lw, target)?,
            None => Vec::new(),
        };
        // The author's text is content of the document and is recomposed as
        // content: a text a parse recovery left absent writes an empty group
        // and is not reported a second time.
        let shown = lower_arg_named_or_nothing(cx, lw, &node, TEXT_ARG)?;
        let mut reference = stage_hyperref(cx, lw, target, shown)?;
        if options.protect {
            reference = protected(cx, lw, vec![reference])?;
        }
        Ok(Lowering::Emit(vec![reference]))
    }
}

/// The two recomposition rules, ready to be registered by the feature: each
/// reads the safe-labels table, the value names, its own render options and
/// those of the backend, produces `flm.pres.latex.macro` and
/// `flm.pres.latex.raw`, and is the default for its own element on the
/// `latex-recomposed` backend only.
pub fn latex_rules() -> Vec<LoweringRule> {
    // Each rule reads both option types: the feature's own for the
    // protection, and the backend's for the hooks.
    let decl = || {
        LoweringDecl::new()
            .reads(SAFE_LABELS)
            .reads(VALUE_SAFE_LABELS)
            .option::<RefsRecomposeOptions>()
            .option::<LatexRecomposedRenderOptions>()
            .produces(MACRO)
            .produces(RAW)
    };
    vec![
        LoweringRule::new(
            REF_LATEX_RULE,
            REF,
            decl(),
            Arc::new(RefLatexRule),
            DefaultMark::OnBackends(vec![BACKEND.into()]),
        )
        .docs(
            "a `\\ref` lowers to the LaTeX hook `\\flmRef` around the safe labels of its targets, its \
             options as an optional argument; with the latex-recomposed backend's render option \
             `label_hooks` off, to the command its options select (`\\ref` for `noprefix`, the \
             capitalized command for `S` and `capital`, the reference command otherwise, `\\zcref` by \
             default) around the safe labels, and no option",
        ),
        LoweringRule::new(
            HYPERREF_LATEX_RULE,
            HYPERREF,
            decl(),
            Arc::new(HyperrefLatexRule),
            DefaultMark::OnBackends(vec![BACKEND.into()]),
        )
        .docs(
            "a `\\hyperref` lowers to the LaTeX hook `\\flmHyperref` (or to `\\hyperref` with the \
             latex-recomposed backend's render option `label_hooks` off) around the safe label of its target and the \
             author's text, recomposed as content",
        ),
    ]
}

/// Registers what the `refs` feature contributes to the lowering of the
/// `latex-recomposed` backend: the peer declarations of the backend and of
/// the two LaTeX constructs the rules stage, then [`latex_rules`]. The
/// safe-labels tables and stages and the options the rules read belong to the
/// feature and are registered beside this.
///
/// The feature registers neither the backend nor the construct elements; it
/// writes a peer declaration ([`PeerName`](crate::core::registry::PeerName))
/// of each, with each construct's payload type as its signature, so that a
/// registry without the LaTeX features still builds, with the rules set aside
/// (excluded from rule selection).
pub fn register(b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
    b.peer_backend(
        BACKEND,
        "the latex-recomposed backend, on which the recomposition rules of references are \
         the default",
    )?;
    b.peer_element::<LatexMacroPayload>(
        MACRO,
        "the LaTeX macro-call construct, which the recomposition rules of references and the \
         label helpers stage",
    )?;
    b.peer_element::<LatexRawPayload>(
        RAW,
        "the LaTeX raw-node construct (text written byte for byte), which the recomposition \
         rules of references and the label helpers stage",
    )?;
    for rule in latex_rules() {
        b.lowering_rule(rule)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stdlib::features::numbering::PluralWords;

    #[test]
    fn a_word_loses_the_tie_to_its_number() {
        assert_eq!(untied("Fig.~"), "Fig.");
        assert_eq!(untied("Figures~"), "Figures");
        assert_eq!(untied("Table"), "Table");
        assert_eq!(untied(" Tab. "), "Tab.");
    }

    #[test]
    fn the_reference_type_keys_take_the_variants_flm_writes_for_them() {
        // The capital variant for `Name-*`, the lowercase one for `name-*`,
        // the base words where either is absent.
        let words = PrefixWords::new("Fig.~", "Figs.~")
            .with_variant(CAPITAL_VARIANT, PluralWords::new("Figure~", "Figures~"));
        assert_eq!(
            reference_type_words(&words),
            [("Name-sg", "Figure"), ("name-sg", "Fig."), ("Name-pl", "Figures"), ("name-pl", "Figs.")]
        );
        let words = PrefixWords::new("Lemma", "Lemmas")
            .with_variant(LOWERCASE_VARIANT, PluralWords::new("lemma", "lemmas"))
            .with_variant(ABBREVIATED_VARIANT, PluralWords::new("Lem.", "Lems."));
        assert_eq!(
            reference_type_words(&words),
            [
                ("Name-sg", "Lemma"),
                ("name-sg", "lemma"),
                ("Name-pl", "Lemmas"),
                ("name-pl", "lemmas"),
                ("Name-sg-ab", "Lem."),
                ("name-sg-ab", "Lem."),
                ("Name-pl-ab", "Lems."),
                ("name-pl-ab", "Lems."),
            ]
        );
    }

    #[test]
    fn each_rule_is_the_default_for_its_element_on_the_recomposed_backend_only() {
        let rules = latex_rules();
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].element, REF);
        assert_eq!(rules[1].element, HYPERREF);
        for rule in &rules {
            assert!(rule.default.is_specific_to(&BACKEND.into()));
            assert_eq!(rule.decl.reads.len(), 2);
            assert_eq!(rule.decl.produces.len(), 2);
            // Each reads both option types — the feature's own for the
            // protection, the backend's for the hooks.
            assert_eq!(rule.decl.options.len(), 2);
        }
    }
}
