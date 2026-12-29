//! This module defines the command `\eqref`, a reference to an equation line
//! that displays the number of the line without a prefix. By default,
//! `\eqref{eq:euler}` displays `(3)` where `\ref{eq:euler}` displays
//! `Eq. (3)`. The parentheses and the prefix `Eq.` are set in the counter
//! style of equation lines, which a host program can replace with
//! [`NumberingConfig`](crate::stdlib::features::numbering::NumberingConfig).
//!
//! An `\eqref` takes one label, which must have the label type `eq`
//! ([`TARGET_TYPE`]), as in `\eqref{eq:euler}`. This is the label type of
//! equation lines ([equation lines and their
//! numbers](super#equation-lines-and-their-numbers)). A label of another type
//! is reported as an error ([`NotAnEquation`]). The command is defined in the
//! [`math`](super) feature, together with the equation lines that it refers
//! to. The [language
//! guide](crate::guide::language_syntax#inside-a-display-math-environment)
//! describes `\eqref` for authors.
//!
//! # What `\eqref` displays
//!
//! An `\eqref` displays what `\ref[noprefix]` displays for the same label:
//!
//! - For a numbered line, the number of the line in the counter style of
//!   equation lines ([`COUNTER_STYLE`](super::COUNTER_STYLE)), without the
//!   prefix of this counter style, as in `(3)`.
//! - For a line with a `\tag`, the content of the tag.
//! - For a label that is not defined in the document, the label as written,
//!   without a link and marked as unresolved. The references feature reports
//!   such a label as an error (`flm.refs.unresolved`).
//!
//! The number and the tag are displayed as a link to the equation line. The
//! lowering rule [`RULE`] calls [`lower_reference`], the function with which
//! the references feature lowers a `\ref`, so that `\eqref` and `\ref` display
//! a label in the same way. Unlike a `\ref` with one label, an `\eqref` does
//! not add the texts `one_pre` and `one_post` that are configured with
//! [`RefsConfig`](crate::stdlib::features::refs::RefsConfig).
//!
//! # Recomposing to LaTeX
//!
//! On the `latex-recomposed` backend, the lowering rule [`LATEX_RULE`] writes
//! the LaTeX command `\eqref` with the *safe label* of the label, as in
//! `\eqref{ref1}`. A safe label is the key with which the recomposed LaTeX
//! writes an FLM label
//! ([`SafeLabels`](crate::stdlib::features::refs::SafeLabels)), so the
//! `\label` of the equation line has the same key. The rule also requests the
//! LaTeX package `amsmath`, which defines `\eqref`. The number that `\eqref`
//! displays in the compiled document is computed by LaTeX.
//!
//! A label of a type other than `eq` is reported as on every other backend
//! ([`NotAnEquation`]). The `\eqref` is then written with the label as the
//! author wrote it, and not with its safe label. With the safe label, LaTeX
//! would display the number of the construct that has this label, such as a
//! section.
//!
//! # Registries without the references feature
//!
//! The lowering rules of `\eqref` read the tables of the references feature
//! and of the numbering feature only if the registry contains these features
//! (see [`rules`]). A registry that contains the `math` feature and not the
//! references feature therefore builds. In such a registry, an `\eqref`
//! expands to its label as written, without a link and marked as unresolved.
//! No error is reported for the `\eqref`, unless its label has a type other
//! than `eq` ([`NotAnEquation`]).

use std::sync::Arc;
use std::sync::LazyLock;

use techy::core::node::{BuildId, NodeRef};
use techy::error::{Diagnostic, DiagnosticInfo};

use crate::core::lowering::{
    DefaultMark, Lower, LowerCx, LowerError, Lowerer, Lowering, LoweringDecl, LoweringRule,
};
use crate::core::registry::{BuildError, FeatureBuilder};
use crate::lang::Flm;
use crate::lang::text::{is_space, read_chars};
use crate::lang::mint::{ArgDef, ArgStdKind, ElementDef, SyntaxDef};
use crate::model::aspects::{
    ApartFromText, BlockRole, BlockRoleAspect, ContentRef, FixedBlockRole, Label, RefDisplayOptions,
    RefSite, Referencing,
};
use crate::model::element::{ElementSpec, element_value};
use crate::model::names::{ElementName, FeatureName, Name};
use crate::stdlib::backends::latex::construct::{ARG_SLOT, MACRO, RAW};
use crate::stdlib::backends::latex::{LatexArgShape, LatexMacroPayload, packages};
use crate::stdlib::backends::latex_recomposed::BACKEND as LATEX_BACKEND;
use crate::stdlib::backends::pres;
use crate::stdlib::features::numbering::COUNTERS;
use crate::stdlib::features::refs::{
    LabelSpelling, REF_RESOLUTIONS, RefResolutions, RefTargetText, SAFE_LABELS, SiteId, TARGET_ARG,
    TARGET_ARG_ROLE, VALUE_SAFE_LABELS, ValueSafeLabels, lower_reference, read_target_at_lowering,
    stage_spelling, target_spelling,
};

use super::LABEL_TYPES;

/// The name of the element type of `\eqref`, `flm.math.eqref`.
pub const EQREF: &str = "flm.math.eqref";

/// The name of the default lowering rule of `\eqref`,
/// `flm.math.eqref.lower.default`. The rule is implemented by [`EqrefRule`].
/// On the `latex-recomposed` backend, [`LATEX_RULE`] takes precedence.
pub const RULE: &str = "flm.math.eqref.lower.default";

/// The name of the default lowering rule of `\eqref` on the
/// `latex-recomposed` backend, `flm.math.eqref.lower.latex-recomposed`. The
/// rule is implemented by [`EqrefLatexRule`].
pub const LATEX_RULE: &str = "flm.math.eqref.lower.latex-recomposed";

/// The name of the LaTeX command that [`EqrefLatexRule`] writes, `eqref`,
/// without the backslash. The LaTeX package `amsmath` defines this command,
/// which prints the number of an equation in parentheses.
pub const LATEX_COMMAND: &str = "eqref";

/// The label type that the label of an `\eqref` must have: `eq`, the label
/// type of equation lines ([`LABEL_TYPES`]).
pub const TARGET_TYPE: &str = LABEL_TYPES[0];

/// The data of the element of `\eqref` ([`element`]).
///
/// This type implements two aspects of the element. The method
/// [`sites`](Referencing::sites) of the [`Referencing`] aspect returns the
/// reference site of an `\eqref` node, which the references feature
/// resolves. The [`ApartFromText`] aspect excludes the
/// label from the text of the content around the command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EqrefElement;

/// Returns the label of the `\eqref` node `node`.
///
/// The returned [`RefTargetText`] contains the characters of the argument
/// [`TARGET_ARG`] without the whitespace around them, and the parsed
/// [`Label`] if these characters have the form `type:label`. If the argument
/// is missing or does not consist of characters, the text is empty and there
/// is no label. The argument is one group of characters and not a list, unlike
/// that of a `\ref`: an `\eqref` takes one label, and a comma is part of this
/// label.
///
/// Returns `None` if `node` is not an `\eqref` node. Also returns `None` if
/// the argument contains a placeholder of a user definition's template, whose
/// characters are known only when the definition is used. In this case, the
/// method [`sites`](Referencing::sites) of [`EqrefElement`] returns no
/// reference site for the `\eqref`.
pub fn eqref_target(node: &NodeRef<'_, Flm>) -> Option<RefTargetText> {
    element_value::<EqrefElement>(node)?;
    let text = match node.argument_content_nodes_named(TARGET_ARG) {
        Ok(Some(content)) => match read_chars(content.iter()) {
            Ok(read) if read.has_placeholder() => return None,
            Ok(read) => read.text().unwrap_or_default().trim_matches(is_space).to_string(),
            Err(_) => String::new(),
        },
        _ => String::new(),
    };
    let label = Label::parse(&text);
    Some(RefTargetText { text, label })
}

/// Returns whether `target` is a label that an `\eqref` accepts, that is, a
/// label of the form `eq:label` ([`TARGET_TYPE`]).
///
/// The method [`sites`](Referencing::sites) of [`EqrefElement`] returns a
/// reference site only for such a label, and the lowering rules report
/// [`NotAnEquation`] for every other label. Both call this function, so that
/// they always agree.
fn names_an_equation(target: &RefTargetText) -> bool {
    target.label.as_ref().is_some_and(|label| label.ref_type == TARGET_TYPE)
}

impl Referencing for EqrefElement {
    /// Returns one reference site for an `\eqref` whose label has the form
    /// `eq:label`. The site has the display options of `\ref[noprefix]`: no
    /// prefix before the number, and no wording variant.
    ///
    /// Returns no site for any other label. The references feature therefore
    /// does not resolve or report such a label; the lowering rules of
    /// `\eqref` report it as [`NotAnEquation`].
    fn sites(&self, node: &NodeRef<'_, Flm>) -> Vec<RefSite> {
        let Some(target) = eqref_target(node).filter(names_an_equation) else {
            return Vec::new();
        };
        let Some(label) = target.label else { return Vec::new() };
        vec![RefSite {
            target: label,
            display: RefDisplayOptions { variant: None, with_prefix: false },
            shown: true,
        }]
    }
}

/// The label of an `\eqref`, its argument [`TARGET_ARG`], is not part of the
/// text of the content around the command. The label of a `\ref` is excluded
/// from the text in the same way.
impl ApartFromText for EqrefElement {
    fn apart_from_text(&self, _node: &NodeRef<'_, Flm>) -> Vec<ContentRef> {
        vec![ContentRef::ArgumentNamed(TARGET_ARG.to_string())]
    }
}

static EQREF_ELEMENT: LazyLock<Arc<ElementSpec>> = LazyLock::new(|| {
    Arc::new(
        ElementSpec::new(EQREF)
            .docs(
                "A reference to an equation line, which displays the number of the line \
                 without a prefix, by default in parentheses.",
            )
            .with::<dyn BlockRoleAspect>(Arc::new(FixedBlockRole(BlockRole::DEFAULT)))
            .with::<dyn ApartFromText>(Arc::new(EqrefElement))
            .with::<dyn Referencing>(Arc::new(EqrefElement))
            .with_value(Arc::new(EqrefElement)),
    )
});

/// Returns the element of every `\eqref` node, of the element type [`EQREF`].
///
/// Every call returns the same element value. An element is identified by its
/// element value and not by its type name ([`ElementSpec::same_value`]), so a
/// second element value would be a different element.
pub fn element() -> Arc<ElementSpec> {
    Arc::clone(&EQREF_ELEMENT)
}

/// Returns the arguments of `\eqref`: one group of characters, the label
/// [`TARGET_ARG`], with the argument role [`TARGET_ARG_ROLE`] of the
/// references feature.
///
/// Unlike `\ref`, `\eqref` has no optional argument for display options; it
/// always displays the number without a prefix.
pub fn args() -> Vec<ArgDef> {
    vec![
        ArgDef::named(TARGET_ARG, ArgStdKind::CharsGroup)
            .docs("The label of an equation line, of the form `eq:label`, as in `eq:euler`.")
            .role(TARGET_ARG_ROLE),
    ]
}

/// The error that is reported when the label of an `\eqref` does not have the
/// form `eq:label` (`flm.math.eqref-not-an-equation`).
///
/// `\eqref` refers to equation lines, so its label must have the label type
/// `eq` ([`TARGET_TYPE`]), as in `\eqref{eq:euler}`.
///
/// Reported by the lowering rule of `\eqref` when it is invoked: by
/// [`EqrefRule`], and by [`EqrefLatexRule`] on the `latex-recomposed`
/// backend. The error is reported also in a registry without the references
/// feature. The `\eqref` expands to its label as written, without a link and
/// marked as unresolved. In the recomposed LaTeX, the `\eqref` is written with
/// the label as written, and not with a safe label.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.math.eqref-not-an-equation",
    message = "Invalid label ‘{label}’ for ‘\\eqref’: ‘\\eqref’ \
               requires a label of the form ‘{expected}:…’"
)]
pub struct NotAnEquation {
    /// The label, as written in the document.
    pub label: String,
    /// The label type that the label must have: `eq` ([`TARGET_TYPE`]).
    pub expected: String,
}

/// The implementation of the lowering rule [`RULE`], the default lowering rule
/// of `\eqref`.
///
/// The rule lowers an `\eqref` as `\ref[noprefix]` is lowered, with the
/// function [`lower_reference`] of the references feature, and does not add
/// the texts `one_pre` and `one_post` ([what `\eqref`
/// displays](self#what-eqref-displays)). If the label does not have the form
/// `eq:label`, the rule reports [`NotAnEquation`] at the command. If the label
/// does not have this form, or if the registry does not contain the references
/// feature, the `\eqref` expands to its label as written, without a link and
/// marked as unresolved.
///
/// # Errors
///
/// Returns a [`LowerError`] when the node is not an `\eqref` node, when its
/// label contains a placeholder of a user definition's template, when a table
/// cannot be read, or when [`lower_reference`] fails.
#[derive(Debug, Default, Clone, Copy)]
pub struct EqrefRule;

impl Lower for EqrefRule {
    fn lower(
        &self,
        node: NodeRef<'_, Flm>,
        cx: &mut LowerCx<'_>,
        lw: &mut dyn Lowerer,
    ) -> Result<Lowering, LowerError> {
        let mut target = eqref_target(&node)
            .ok_or_else(|| {
                LowerError::structure(
                    "missing ‘EqrefElement’ data on the element of the node, or a \
                     template placeholder in the label of the node",
                )
            })?;
        // The condition is read from what the author wrote, before any table
        // is consulted, so that a correct target is never reported because a
        // registry holds no feature to resolve it.
        let names_equation = names_an_equation(&target);
        if !names_equation {
            let condition = NotAnEquation {
                label: target.text.clone(),
                expected: String::from(TARGET_TYPE),
            };
            lw.diagnose(Diagnostic::error(condition, node.span().clone()));
        }
        // Two ways to have nothing to point at: the element declared no site
        // for a target of the wrong type, and where no feature resolves
        // references no target resolves at all. Either way the command is
        // shown the way a target that is no label at all is shown: its text,
        // unlinked.
        if !names_equation || lw.get(REF_RESOLUTIONS)?.is_none() {
            target.label = None;
        }
        let display = RefDisplayOptions { variant: None, with_prefix: false };
        // `\eqref` shows its one item bare, without the `one_pre` and
        // `one_post` a one-target `\ref` takes.
        let items = lower_reference(cx, lw, &node, std::slice::from_ref(&target), &display)?;
        Ok(Lowering::Emit(items.into_iter().flatten().collect()))
    }
}

/// The implementation of the lowering rule [`LATEX_RULE`], the default
/// lowering rule of `\eqref` on the `latex-recomposed` backend.
///
/// The rule writes the LaTeX command `\eqref` with the safe label of the
/// label, as in `\eqref{ref1}`, and requests the LaTeX package `amsmath`
/// ([recomposing to LaTeX](self#recomposing-to-latex)). The safe label is
/// looked up with [`target_spelling`]. If the label does not have the form
/// `eq:label`, the rule reports [`NotAnEquation`] at the command, and writes
/// the label as written.
///
/// # Errors
///
/// Returns [`LowerError::NeedsUseSite`] when the label contains a
/// placeholder of a user definition's template ([a target that holds a template
/// placeholder](crate::stdlib::features::refs::latex#a-target-that-holds-a-template-placeholder)),
/// or when the identity of the target depends on where the definition is used
/// ([a target whose identity depends on the
/// use](crate::stdlib::features::refs::latex#a-target-whose-identity-depends-on-the-use)).
/// The user-definitions feature then expands the uses of this definition
/// instead of writing calls of it. Returns another [`LowerError`] when a table
/// cannot be read, or when a node cannot be staged.
#[derive(Debug, Default, Clone, Copy)]
pub struct EqrefLatexRule;

impl Lower for EqrefLatexRule {
    fn lower(
        &self,
        node: NodeRef<'_, Flm>,
        cx: &mut LowerCx<'_>,
        lw: &mut dyn Lowerer,
    ) -> Result<Lowering, LowerError> {
        read_target_at_lowering(&node)?;
        lw.require(&Name::from(packages::AMSMATH));
        let target = eqref_target(&node).unwrap_or(RefTargetText {
            text: String::new(),
            label: None,
        });
        let spelling = if names_an_equation(&target) {
            // An `\eqref` that refers to an equation declares one site.
            target_spelling(lw, SiteId { addr: lw.addr(), index: 0 }, &target.text)?
        } else {
            // The same condition as on every other backend, at the same node,
            // so that the one backend whose output a LaTeX compiler reads is
            // not the one where a wrong target passes. The label is written as
            // the document wrote it, never as the name allocated for whatever
            // does carry it, so that the reference cannot resolve to a heading.
            let condition = NotAnEquation {
                label: target.text.clone(),
                expected: String::from(TARGET_TYPE),
            };
            lw.diagnose(Diagnostic::error(condition, node.span().clone()));
            LabelSpelling::Raw(target.text.clone())
        };
        let key = stage_spelling(cx, lw, &spelling)?;
        Ok(Lowering::Emit(vec![eqref_command(cx, lw, key)?]))
    }
}

/// Stages the LaTeX macro construct `\eqref{…}` with the staged label `key` as
/// its argument, and returns the staged node.
fn eqref_command(
    cx: &mut LowerCx<'_>,
    lw: &mut dyn Lowerer,
    key: Vec<BuildId>,
) -> Result<BuildId, LowerError> {
    lw.pres_slots_with(
        cx,
        &ElementName::from(MACRO),
        LatexMacroPayload::new(LATEX_COMMAND, [LatexArgShape::Mandatory]),
        vec![(String::from(ARG_SLOT), key)],
    )
}

/// Returns the two lowering rules of `\eqref`, ready to be registered:
///
/// - [`RULE`], the default on every backend. It reads the resolutions table
///   of the references feature ([`REF_RESOLUTIONS`]) and the counter table of
///   the numbering feature ([`COUNTERS`]).
/// - [`LATEX_RULE`], the default on the `latex-recomposed` backend, where it
///   takes precedence over [`RULE`]. It reads two tables of the references
///   feature: what is written for the references of the document
///   ([`SAFE_LABELS`]) and for those of a synthesized value
///   ([`VALUE_SAFE_LABELS`]).
///
/// Both rules read these tables optionally. If the registry contains the
/// feature that writes a table, the stage that writes the table runs before
/// the rule. If the registry does not contain this feature, the rule runs
/// without the table, and an `\eqref` expands to its label as written.
pub fn rules() -> Vec<LoweringRule> {
    vec![
        LoweringRule::new(
            RULE,
            EQREF,
            LoweringDecl::new()
                .reads_opt(REF_RESOLUTIONS)
                .reads_opt(COUNTERS)
                .produces(pres::LINK)
                .produces(pres::SPAN),
            Arc::new(EqrefRule),
            DefaultMark::Everywhere,
        )
        .docs(
            "an `\\eqref` lowers to what `\\ref[noprefix]` lowers to for the same label: the \
             line's number without a prefix (by default in parentheses), inside a link to the \
             equation line",
        ),
        LoweringRule::new(
            LATEX_RULE,
            EQREF,
            LoweringDecl::new()
                .reads_opt(SAFE_LABELS)
                .reads_opt(VALUE_SAFE_LABELS)
                .produces(MACRO)
                .produces(RAW),
            Arc::new(EqrefLatexRule),
            DefaultMark::OnBackends(vec![LATEX_BACKEND.into()]),
        )
        .docs("an `\\eqref` lowers to the LaTeX `\\eqref` around its label's safe label"),
    ]
}

/// Registers `\eqref` with the feature builder `b`, as a command of the
/// feature named `owner`: the declaration of the command in text mode, the
/// description of the element type [`EQREF`], and the two lowering rules
/// ([`rules`]).
///
/// The function also makes peer declarations
/// ([`PeerName`](crate::core::registry::PeerName)) of the tables
/// [`REF_RESOLUTIONS`] and [`VALUE_SAFE_LABELS`] and of the argument role
/// [`TARGET_ARG_ROLE`], which are declared in the references feature. With
/// these peer declarations, the registry builds without the references
/// feature; each peer declaration that is not resolved adds a note to the
/// build diagnostics of the registry. The peer declarations that
/// [`LATEX_RULE`] needs for the `latex-recomposed` backend are made in
/// [`latex::register`](super::latex::register). In a registry without the
/// LaTeX features, [`LATEX_RULE`] is therefore set aside: it is never
/// selected by a plan.
///
/// # Errors
///
/// Returns the [`BuildError`] of a method of the feature builder that fails.
/// The methods called here never fail: a problem with these declarations,
/// such as a duplicate name, is reported when the registry is built.
pub fn register(b: &mut FeatureBuilder<'_>, owner: &FeatureName) -> Result<(), BuildError> {
    // The resolutions table belongs to the references feature, and the rule
    // reads it optionally: where that feature is registered the declaration
    // resolves and the read is passed on as a required one, so the stage that
    // writes the table runs before the rule; where it is not, the declaration
    // goes unresolved with one Note and the rule still runs, showing the
    // label as the document wrote it. An optional read never sets a rule
    // aside.
    b.peer_table::<RefResolutions>(
        REF_RESOLUTIONS.name(),
        "the references feature's resolutions table, which the `\\eqref` rule reads for the \
         reference point its label refers to",
    )?;
    // This table belongs to the references feature too, and is read the same
    // way by the recomposition rule: the target of an `\eqref` spliced at
    // lowering is written as the table of its value records.
    b.peer_table::<ValueSafeLabels>(
        VALUE_SAFE_LABELS.name(),
        "the references feature's table of what is written for the references of a synthesized \
         value (`flm.labels.safe.value`), which the `\\eqref` recomposition rule reads for the \
         label of an `\\eqref` inside such a value",
    )?;
    // The label an `\eqref` holds is a reference's target, the role the
    // references feature declares; declared as a peer, so that a registry
    // without that feature still builds.
    b.peer_argument_role(TARGET_ARG_ROLE)?;
    b.element(
        ElementDef::new(owner.clone(), ["eqref"], SyntaxDef::Macro { args: args() }, element())
            .docs(
                "Refers to an equation line and displays the number of the line without a \
                 prefix. By default, the number is displayed in parentheses, as in `(3)`. The \
                 label must have the form `eq:label`.",
            ),
    )?;
    b.element_type_text(
        EQREF,
        "A reference to an equation line, written with `\\eqref`. It displays the number of \
         the line without a prefix such as `Eq.`, by default in parentheses.",
    )?;
    for rule in rules() {
        b.lowering_rule(rule)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_element_carries_the_referencing_aspect_and_is_one_shared_value() {
        let element = element();
        assert!(element.has_aspect::<dyn Referencing>());
        assert!(element.value_as::<EqrefElement>().is_some());
        assert!(ElementSpec::same_value(&super::element(), &super::element()));
    }

    #[test]
    fn only_a_label_of_the_equation_type_names_an_equation() {
        let target = |text: &str| RefTargetText {
            text: String::from(text),
            label: Label::parse(text),
        };
        assert!(names_an_equation(&target("eq:euler")));
        assert!(!names_an_equation(&target("sec:intro")));
        assert!(!names_an_equation(&target("euler")));
        assert!(!names_an_equation(&target("")));
    }
}
