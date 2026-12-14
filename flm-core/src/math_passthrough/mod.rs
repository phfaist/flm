//! This module defines the package `math-passthrough` and its feature
//! [`MathPassthrough`]. The feature processes the mathematics of a document by
//! copying the source of each formula into the output, where another program
//! typesets it.
//!
//! The standard feature [`math`](crate::stdlib::features::math) adds
//! mathematics in LaTeX notation to the FLM language, but it does not check or
//! lower formulas. This work is left to a *processing feature* (see [Processing
//! mathematics](crate::stdlib::features::math#processing-mathematics)), and
//! `math-passthrough` is the processing feature that the library provides. The
//! feature does not interpret the content of a formula. It accepts every
//! command inside a formula, and writes the source of the formula, as the
//! author wrote it, into the output. MathJax then typesets the formulas of an
//! HTML page in the reader's browser, and LaTeX typesets the formulas of the
//! LaTeX outputs. The text output contains the source of each formula.
//!
//! The feature needs nothing outside `flm-core`. A program can therefore render
//! mathematics with it without JavaScript and without extensions.
//!
//! # Adding the package to a registry
//!
//! A program written in Rust registers the package that [`package`] returns.
//! The feature requires the `math` feature, which is one of the standard
//! features, so the registry must also contain a package with the standard
//! features:
//!
//! ```
//! use flm_core::core::plan::{Overrides, Plan};
//! use flm_core::core::registry::{PackageEntry, RegistryBuilder, RegistryInputs};
//! use flm_core::math_passthrough;
//! use flm_core::stdlib::{self, StdlibConfig};
//!
//! let mut builder = RegistryBuilder::new();
//! builder.use_package(stdlib::add_features(PackageEntry::new("std"), StdlibConfig::new()));
//! builder.use_package(math_passthrough::package());
//! let registry = builder.build(&RegistryInputs::new())?;
//!
//! // The plan of a standard workflow builds.
//! let plan = Plan::for_workflow(&registry, stdlib::backends::html::WORKFLOW, &Overrides::none());
//! assert!(plan.is_ok());
//! # Ok::<(), flm_core::core::registry::RegistryBuildError>(())
//! ```
//!
//! A program that reads the settings of its packages as data adds [`factory`]
//! to its package catalog. The `flm` program does so, and the author of a
//! document selects this package as the math processor with `math: passthrough`
//! in the front matter.
//!
//! A registry that contains this feature without the `math` feature fails to
//! build. The rules of this feature lower the element `flm.math.environment`,
//! and its check stage provides the capability `flm.math.content`. Both are
//! declared in the `math` feature, and each is reported as a
//! [`BuildError::Undeclared`] error in a registry without it.
//!
//! Do not register this feature together with another processing feature, such
//! as the feature of the `math-mathjax` extension. Both features would provide
//! the capability `flm.math.content`, and the plan of a standard workflow would
//! fail to build
//! ([`PlanError::Contested`](crate::core::plan::PlanError::Contested)), unless
//! the plan request prefers the check stage of one of the two features.
//!
//! # Unknown commands in math mode
//!
//! FLM does not define the commands of mathematical notation, such as `\alpha`,
//! `\frac` or the environment `pmatrix`. This feature therefore registers two
//! *fallbacks* ([`FallbackDef`]), one for macros and one for environments,
//! which apply in math mode only. A fallback specifies the element of a command
//! that is not defined in any feature. With these fallbacks, such a macro or
//! environment in math mode becomes a node of the element [`OPAQUE`]
//! (`flm.math-passthrough.opaque`), and no diagnostic is reported. The node
//! takes no argument, and its source is the command as written. For instance,
//! `\frac{a}{b}` is parsed as an opaque node `\frac` followed by the groups
//! `{a}` and `{b}`.
//!
//! A command that is declared for text mode only, such as `\section`, is not
//! defined in math mode, and is therefore an opaque node inside a formula.
//! Outside math mode, a macro or an environment that is not defined in any
//! feature is reported as an error.
//!
//! # The check stage
//!
//! The check stage [`CHECK`] (`flm.math-passthrough.check`) provides the
//! capability [`flm.math.content`](crate::stdlib::features::math::CONTENT).
//! The feature adds this capability to the collection
//! [`flm.validated`](crate::stdlib::VALIDATED), so that every standard workflow
//! runs the check. The check accepts every formula, and reports each equation
//! line that contains no mathematics as an [`EmptyLine`] error (see the module
//! [`check`]).
//!
//! # Lowering rules
//!
//! The feature registers the following lowering rules. The rules in the column
//! "Every backend" are marked as the default on every backend. The rules of the
//! module [`latex`] are marked as the default on the `latex-recomposed`
//! backend, where they take precedence over the rules for every backend.
//!
//! | Element | Every backend | `latex-recomposed` |
//! |---|---|---|
//! | `flm.math` (`\(…\)`, `\[…\]`) | [`MATH_RULE`] | [`latex::MATH_LATEX_RULE`] |
//! | `flm.math.environment` | [`ENVIRONMENT_RULE`] | [`latex::ENVIRONMENT_LATEX_RULE`] |
//! | `flm.math-passthrough.opaque` | [`OPAQUE_RULE`] | [`OPAQUE_RULE`] |
//!
//! The rules for every backend lower a formula to a
//! [`flm.pres.math-passthrough`](crate::stdlib::backends::pres::MATH_PASSTHROUGH)
//! node, which contains the source of the formula. The four standard backends
//! write this node into their output. In the source, each text command, such as
//! `\text{…}`, is replaced by a
//! [`flm.pres.math-text`](crate::stdlib::backends::pres::MATH_TEXT) node. The
//! payload of this node contains the name of the command, and the node contains
//! the argument of the command lowered as document content. The module
//! [`source`] contains the bodies of these rules.
//!
//! - [`MATH_RULE`] lowers a math group. The `flm.pres.math-passthrough` node is
//!   displayed for `\[…\]` and inline for `\(…\)`.
//! - [`ENVIRONMENT_RULE`] lowers a display-math environment to a displayed
//!   `flm.pres.math-passthrough` node, whose payload contains the name of the
//!   environment. The rule writes the content of each equation line without
//!   its `\label`, `\tag` and `\nonumber` commands. Before the content, it
//!   places the anchor of the line, so that a link can lead to the line. After
//!   the content, it writes the number or the tag of the line as `\tag*{…}`.
//! - [`OPAQUE_RULE`] lowers an opaque node to a `flm.pres.math-passthrough`
//!   node, which contains the source of the node. The other rules lower a math
//!   group or a display-math environment as a whole, so this rule runs only for
//!   an opaque node that is lowered on its own, outside a math group and
//!   outside a display-math environment. This is the case, for instance, on the
//!   `latex-recomposed` backend, for a math-mode argument of a user definition
//!   that is written back as a call.
//! - The rules of the module [`latex`] write each formula back as LaTeX, and
//!   leave the numbering of the equation lines to LaTeX.
//!
//! The rendering guide describes the output of these rules under [Mathematics
//! in HTML](crate::guide::rendering#mathematics-in-html), [Mathematics in the
//! rendered LaTeX](crate::guide::rendering#mathematics-in-the-rendered-latex)
//! and [Mathematics in the recomposed
//! LaTeX](crate::guide::rendering#mathematics-in-the-recomposed-latex). On the
//! `html` backend, a formula is written as the [HTML
//! contract](crate::guide::rendering#the-html-contract) specifies. By default,
//! a page that contains a formula loads the MathJax script. A host program can
//! deliver this script in another way, or supply it in its own page, with the
//! render option
//! [`definitions`](crate::stdlib::backends::html::HtmlRenderOptions::definitions).
//!
//! [`ENVIRONMENT_RULE`] reads the anchors of the equation lines from the table
//! [`ANCHORS`] of the references feature, and their numbers from the table
//! [`COUNTERS`] of the numbering feature. Both tables are declared as peer
//! tables in the `math-passthrough` feature ([`FeatureBuilder::peer_table`]),
//! and the rule reads them optionally. A registry without the references
//! feature or without the numbering feature therefore still builds. In such a
//! registry, the equation lines have no anchors (without the references
//! feature) or no numbers (without the numbering feature).
//!
//! # Registering the rules under other names
//!
//! Another processing feature can register the rules of this feature under rule
//! names of its own, so that its formulas are lowered by these rules. The
//! following functions return these rules under a given name:
//!
//! - [`math_rule_named`] and [`environment_rule_named`] return the rules
//!   [`MATH_RULE`] and [`ENVIRONMENT_RULE`], also with a given default mark.
//! - [`latex::math_rule_named`] and [`latex::environment_rule_named`] return
//!   the rules of the `latex-recomposed` backend.
//!
//! The feature that registers such a rule is the owner of the rule, so the
//! warning on unchecked output (see [Output that nothing
//! checks](#output-that-nothing-checks)) contains the name of that feature. The
//! documentation of each function lists the declarations to make in the
//! registering feature together with the rule.
//!
//! For instance, the `math-techxt` extension, which renders formulas as Unicode
//! text on the `text` and `html` backends, registers these four rules for the
//! `latex-rendered` and `latex-recomposed` backends. An extension calls these
//! functions through the extension API. In JavaScript, it imports them from the
//! modules `flm:math_passthrough` and `flm:math_passthrough/latex`.
//!
//! # Output that nothing checks
//!
//! This feature does not read the content of a formula, so FLM does not check
//! that the program that reads the output accepts the formula. A command that
//! this program does not support is passed to it as written. In the declaration
//! of each rule of this feature, the output is therefore declared unchecked
//! with [`LoweringDecl::unchecked_output`] for the backends on which another
//! program reads the formulas:
//!
//! | Backend | Rules | Program that reads the formulas |
//! |---|---|---|
//! | `html` | [`MATH_RULE`], [`ENVIRONMENT_RULE`], [`OPAQUE_RULE`] | MathJax, in the reader's browser |
//! | `latex-rendered` | [`MATH_RULE`], [`ENVIRONMENT_RULE`], [`OPAQUE_RULE`] | LuaLaTeX |
//! | `latex-recomposed` | the rules of [`latex`], [`OPAQUE_RULE`] | LaTeX |
//!
//! The plan of one of these backends therefore contains the warning
//! [`PlanWarning::UncheckedOutput`](crate::core::plan::PlanWarning::UncheckedOutput)
//! for this feature, and the run reports it as the warning
//! `flm.run.unchecked-output`. If another feature registers the rules under its
//! own names, the warning contains the name of that feature instead. No
//! unchecked output is declared for the `text` backend: the text output
//! contains the source of each formula, and no other program reads it.

// An environment fallback stands beside the macro one because an alignment
// environment nested inside displayed mathematics is the common case. There is
// no fallback for special characters: an unrecognized trigger character is not
// a special character, so such a fallback could never apply. The source of a
// formula is kept as written because it goes to a formula engine or is printed
// literally, where any normalization would corrupt it.

pub mod check;
pub mod latex;
pub mod source;

use std::sync::Arc;

use techy::latexlike::Mode;

use crate::core::lowering::{DefaultMark, LoweringDecl, LoweringRule};
use crate::core::registry::{
    BuildError, FeatureBuilder, FeatureInfo, FlmFeature, PackageEntry, PackageError, PackageFactory,
};
use crate::core::settings::PackageSettings;
use crate::lang::mint::{FallbackDef, FallbackKind};
use crate::lang::structural::MATH;
use crate::model::element::ElementSpec;
use crate::model::names::{FeatureName, RuleName};
use crate::stdlib::VALIDATED;
use crate::stdlib::backends::{html, latex_recomposed, latex_rendered, pres};
use crate::stdlib::features::math::{CONTENT, ENVIRONMENT};
use crate::stdlib::features::numbering::{COUNTERS, Counters};
use crate::stdlib::features::refs::{self, ANCHORS};

pub use check::{CHECK, EmptyLine};
pub use source::{EnvironmentRule, MathRule, OpaqueRule};

/// The name of the package, `math-passthrough`.
///
/// A program that adds [`factory`] to its package catalog
/// ([`PackageCatalog`](crate::core::registry::PackageCatalog)) finds the
/// package under this name. In the `flm` program, the author of a document
/// selects this package as the math processor with `math: passthrough` in the
/// front matter.
pub const PACKAGE: &str = "math-passthrough";

/// The name of the feature, `math-passthrough`, which is also the name of its
/// package ([`PACKAGE`]).
pub const FEATURE: &str = "math-passthrough";

/// Returns the package `math-passthrough`, which contains the
/// [`MathPassthrough`] feature.
///
/// The package uses no other package. However, the feature requires the `math`
/// feature, which is one of the standard features. Register this package in a
/// registry that also contains a package with the standard features
/// ([`stdlib::add_features`](crate::stdlib::add_features)), as in the example
/// of the [module documentation](self).
pub fn package() -> PackageEntry {
    PackageEntry::new(PACKAGE).feature(feature())
}

/// Returns the package factory of the package `math-passthrough`.
///
/// A program that reads the settings of its packages as data adds this factory
/// to its package catalog
/// ([`PackageCatalog::add_compiled`](crate::core::registry::PackageCatalog::add_compiled)).
/// The package uses no other package, and its feature has no settings. When
/// the feature is switched off in the settings, the factory builds the package
/// without any feature.
///
/// # Errors
///
/// This function never returns an error. The result type is that of
/// [`PackageFactory::new`], which returns the error of the build function of
/// the package; the build function of this package always succeeds.
pub fn factory() -> Result<PackageFactory, PackageError> {
    PackageFactory::new(PACKAGE, |settings: &PackageSettings| {
        let mut entry = package();
        entry.features.retain(|feature| !settings.is_off(&feature.info().name));
        Ok(entry)
    })
}

/// The name of the element `flm.math-passthrough.opaque`. In math mode, a
/// macro or an environment that is not defined in any feature, such as
/// `\frac`, is parsed as a node of this element.
///
/// The node takes no argument, and its source is the command as written. See
/// [Unknown commands in math mode](self#unknown-commands-in-math-mode).
pub const OPAQUE: &str = "flm.math-passthrough.opaque";

/// The name `flm.math-passthrough.opaque.lower.default` of the lowering rule of
/// [`OPAQUE`].
///
/// The rule is the default on every backend. [`opaque_rule`] returns the rule,
/// and [`OpaqueRule`] is its body.
pub const OPAQUE_RULE: &str = "flm.math-passthrough.opaque.lower.default";

/// The name `flm.math.lower.passthrough` of the lowering rule of math groups
/// (`flm.math`), such as `\(…\)` and `\[…\]`.
///
/// The rule is the default on every backend. On the `latex-recomposed`
/// backend, the rule [`MATH_LATEX_RULE`](latex::MATH_LATEX_RULE) takes
/// precedence, since it is marked as the default on that backend.
/// [`math_rule`] returns the rule, and [`MathRule`] is its body.
pub const MATH_RULE: &str = "flm.math.lower.passthrough";

/// The name `flm.math.environment.lower.passthrough` of the lowering rule of
/// display-math environments (`flm.math.environment`), such as `align`.
///
/// The rule is the default on every backend. On the `latex-recomposed`
/// backend, the rule [`ENVIRONMENT_LATEX_RULE`](latex::ENVIRONMENT_LATEX_RULE)
/// takes precedence, since it is marked as the default on that backend.
/// [`environment_rule`] returns the rule, and [`EnvironmentRule`] is its body.
pub const ENVIRONMENT_RULE: &str = "flm.math.environment.lower.passthrough";

/// Adds to `decl` the unchecked output of a rule of this feature on the `html`
/// and `latex-rendered` backends, and returns the declaration. On these
/// backends, the rule writes the LaTeX source of each formula into the output.
/// MathJax typesets the formulas of an HTML page in the reader's browser, and
/// LuaLaTeX typesets the formulas of the rendered LaTeX.
fn source_unchecked(decl: LoweringDecl) -> LoweringDecl {
    decl.unchecked_output(
        html::BACKEND,
        "each formula's LaTeX source",
        "the formula renderer in the reader's browser",
    )
    .unchecked_output(latex_rendered::BACKEND, "each formula's LaTeX source", "LuaLaTeX")
}

/// Adds to `decl` the unchecked output of a rule of this feature on the
/// `latex-recomposed` backend, and returns the declaration. On this backend,
/// the rule writes each formula as LaTeX recomposed from its nodes, which LaTeX
/// then reads.
fn recomposed_unchecked(decl: LoweringDecl) -> LoweringDecl {
    decl.unchecked_output(
        latex_recomposed::BACKEND,
        "each formula's recomposed LaTeX",
        "LaTeX",
    )
}

/// Returns the element value of the nodes of [`OPAQUE`]. This value is the
/// element of the two fallbacks of this feature.
fn opaque_element() -> Arc<ElementSpec> {
    Arc::new(ElementSpec::new(OPAQUE).docs(
        "A command of math mode that is not defined in any feature, written to the output as \
         it is.",
    ))
}

/// Returns the lowering rule [`OPAQUE_RULE`], ready to be registered.
///
/// The rule lowers a node of [`OPAQUE`] to a `flm.pres.math-passthrough` node,
/// which contains the source of the node. The rule is the default on every
/// backend. Its output on the `html`, `latex-rendered` and `latex-recomposed`
/// backends is declared unchecked (see [Output that nothing
/// checks](self#output-that-nothing-checks)).
pub fn opaque_rule() -> LoweringRule {
    LoweringRule::new(
        OPAQUE_RULE,
        OPAQUE,
        recomposed_unchecked(source_unchecked(LoweringDecl::new().produces(pres::MATH_PASSTHROUGH))),
        Arc::new(OpaqueRule),
        DefaultMark::Everywhere,
    )
    .docs(
        "an unknown command in math mode lowers to `flm.pres.math-passthrough` over its \
         source, unchanged",
    )
}

/// Returns the lowering rule [`MATH_RULE`], ready to be registered. This is
/// the rule of [`math_rule_named`] under the name [`MATH_RULE`], marked as the
/// default on every backend ([`DefaultMark::Everywhere`]).
pub fn math_rule() -> LoweringRule {
    math_rule_named(MATH_RULE, DefaultMark::Everywhere)
}

/// Returns the lowering rule of math groups (`flm.math`) of this feature, under
/// the rule name `name` and with the default mark `mark`.
///
/// Another feature that processes mathematics can register this rule under a
/// name of its own, so that its formulas are lowered by this rule. For
/// instance, the `math-techxt` extension registers the rule for the
/// `latex-rendered` backend.
///
/// The rule lowers a math group to a `flm.pres.math-passthrough` node, which
/// contains the source of the formula. The argument of each text command in the
/// formula, such as `\text{…}`, is lowered as document content. The output of
/// the rule on the `html` and `latex-rendered` backends is declared unchecked
/// (see [Output that nothing checks](self#output-that-nothing-checks)).
///
/// The rule reads no table, so no other declaration is needed for it in the
/// registering feature. The feature that registers the rule is its owner. If
/// the rule is chosen in the plan of the `html` or the `latex-rendered`
/// backend, the warning
/// [`PlanWarning::UncheckedOutput`](crate::core::plan::PlanWarning::UncheckedOutput)
/// of the plan contains the name of this owner. [`math_rule`] returns this
/// rule under the name [`MATH_RULE`].
pub fn math_rule_named(name: impl Into<RuleName>, mark: DefaultMark) -> LoweringRule {
    LoweringRule::new(
        name,
        MATH,
        source_unchecked(LoweringDecl::new().produces(pres::MATH_PASSTHROUGH)),
        Arc::new(MathRule),
        mark,
    )
    .docs(
        "inline or displayed mathematics lowers to `flm.pres.math-passthrough` over its \
         source, with the argument of every text command inside it lowered as document \
         content",
    )
}

/// Returns the lowering rule [`ENVIRONMENT_RULE`], ready to be registered.
/// This is the rule of [`environment_rule_named`] under the name
/// [`ENVIRONMENT_RULE`], marked as the default on every backend
/// ([`DefaultMark::Everywhere`]).
pub fn environment_rule() -> LoweringRule {
    environment_rule_named(ENVIRONMENT_RULE, DefaultMark::Everywhere)
}

/// Returns the lowering rule of display-math environments
/// (`flm.math.environment`) of this feature, under the rule name `name` and
/// with the default mark `mark`.
///
/// Another feature that processes mathematics can register this rule under a
/// name of its own, so that its display-math environments are lowered by this
/// rule. For instance, the `math-techxt` extension registers the rule for the
/// `latex-rendered` backend.
///
/// The rule lowers a display-math environment to a displayed
/// `flm.pres.math-passthrough` node. The payload of this node contains the name
/// of the environment, and the node contains the source of the equation lines.
/// The [module documentation](self#lowering-rules) describes what the rule
/// writes for each line. The output of the rule on the `html` and
/// `latex-rendered` backends is declared unchecked (see [Output that nothing
/// checks](self#output-that-nothing-checks)).
///
/// The rule reads two tables optionally: the anchors table [`ANCHORS`] of the
/// references feature, and the counter table [`COUNTERS`] of the numbering
/// feature. In the registering feature, declare both tables as peer tables with
/// [`FeatureBuilder::peer_table`], with the value types
/// [`Anchors`](refs::Anchors) and [`Counters`], as in [`MathPassthrough`].
/// Otherwise, a registry without the references feature or without the
/// numbering feature fails to build ([`BuildError::Undeclared`]).
///
/// The feature that registers the rule is its owner. If the rule is chosen in
/// the plan of the `html` or the `latex-rendered` backend, the warning
/// [`PlanWarning::UncheckedOutput`](crate::core::plan::PlanWarning::UncheckedOutput)
/// of the plan contains the name of this owner. [`environment_rule`] returns
/// this rule under the name [`ENVIRONMENT_RULE`].
pub fn environment_rule_named(name: impl Into<RuleName>, mark: DefaultMark) -> LoweringRule {
    LoweringRule::new(
        name,
        ENVIRONMENT,
        source_unchecked(
            LoweringDecl::new()
                .reads_opt(ANCHORS)
                .reads_opt(COUNTERS)
                .produces(pres::MATH_PASSTHROUGH)
                .produces(pres::MATH_TEXT),
        ),
        Arc::new(EnvironmentRule),
        mark,
    )
    .docs(
        "a display-math environment lowers to a displayed `flm.pres.math-passthrough` node \
         over the source of its equation lines, without their `\\label`, `\\tag` and \
         `\\nonumber` commands, and with the anchor and the number or tag of each line",
    )
}

/// The `math-passthrough` feature, which processes the mathematics of a
/// document by copying the source of each formula into the output.
///
/// The feature registers two fallbacks for the unknown commands of math mode,
/// the check stage [`CHECK`], and the lowering rules of formulas. The [module
/// documentation](self) describes them. [`feature`] returns this feature as a
/// shared value.
#[derive(Debug, Default, Clone, Copy)]
pub struct MathPassthrough;

impl FlmFeature for MathPassthrough {
    fn info(&self) -> FeatureInfo {
        FeatureInfo::new(FEATURE, "Math passthrough").docs(
            "Copies the source of each formula into the output, for MathJax or LaTeX to \
             typeset. In math mode, a macro or an environment that is not defined in any \
             feature is accepted and written to the output as it is. Requires the `math` \
             feature.",
        )
    }

    fn register(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        let owner: FeatureName = b.feature().clone();
        let opaque = opaque_element();
        for kind in [FallbackKind::Macro, FallbackKind::Environment] {
            b.fallback(FallbackDef {
                owner: owner.clone(),
                modes: vec![Mode::Math],
                kind,
                element: Arc::clone(&opaque),
            })?;
        }
        b.element_type_text(
            OPAQUE,
            "A macro or an environment in math mode that is not defined in any feature, such as \
             `\\frac` or `\\begin{pmatrix}`. Its source is written to the output as it is, for \
             the program that typesets the formula.",
        )?;
        b.stage(Arc::new(check::PassthroughCheck))?;
        // Every workflow that validates a document demands the check of its
        // mathematics, since this feature processes it.
        b.collection_member(VALIDATED, CONTENT)?;
        // The anchors table belongs to the references feature and the counter
        // table to the feature that numbers; a registry need hold neither, so
        // the environment rule reads both optionally, under these peer
        // declarations, and a formula then carries no anchor and no number.
        b.peer_table::<refs::Anchors>(
            ANCHORS.name(),
            "the references feature's anchors table, which the display-math environment rule \
             reads for the anchor of each equation line",
        )?;
        b.peer_table::<Counters>(
            COUNTERS.name(),
            "the numbering feature's counter table, which the display-math environment rule \
             reads for the number of each equation line",
        )?;
        b.lowering_rule(opaque_rule())?;
        b.lowering_rule(math_rule())?;
        b.lowering_rule(environment_rule())?;
        latex::register(b)?;
        Ok(())
    }
}

/// Returns the [`MathPassthrough`] feature as a shared value, ready to be added
/// to a [`PackageEntry`].
pub fn feature() -> Arc<dyn FlmFeature> {
    Arc::new(MathPassthrough)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::names::ElementName;

    #[test]
    fn the_package_holds_the_feature_and_uses_no_package() {
        let entry = package();
        assert_eq!(entry.name, PACKAGE);
        assert!(entry.uses.is_empty());
        let names: Vec<String> = entry.features.iter().map(|feature| feature.info().name.to_string()).collect();
        assert_eq!(names, [FEATURE]);
        let factory = factory().expect("the factory");
        assert_eq!(factory.name().as_str(), PACKAGE);
        assert!(factory.used().is_empty());
        let mut settings = PackageSettings::new();
        settings.switch_off(FEATURE);
        assert!(factory.build(&settings).expect("the package builds").features.is_empty());
    }

    #[test]
    fn the_rules_for_every_backend_are_marked_everywhere() {
        for rule in [opaque_rule(), math_rule(), environment_rule()] {
            assert!(rule.default.is_general(), "{}", rule.name);
            assert!(rule.decl.produces.contains(&ElementName::from(pres::MATH_PASSTHROUGH)));
        }
        assert_eq!(environment_rule().decl.reads_opt.len(), 2);
        assert!(math_rule().decl.reads_opt.is_empty());
    }

    /// Returns the backends on which the output of `rule` is declared
    /// unchecked.
    fn unchecked_backends(rule: &LoweringRule) -> Vec<&str> {
        rule.decl.unchecked_output.iter().map(|decl| decl.backend.as_str()).collect()
    }

    #[test]
    fn the_rules_declare_unchecked_output_on_every_backend_but_text() {
        assert_eq!(unchecked_backends(&math_rule()), ["html", "latex-rendered"]);
        assert_eq!(unchecked_backends(&environment_rule()), ["html", "latex-rendered"]);
        assert_eq!(unchecked_backends(&opaque_rule()), ["html", "latex-rendered", "latex-recomposed"]);
        assert_eq!(unchecked_backends(&latex::math_rule()), ["latex-recomposed"]);
        assert_eq!(unchecked_backends(&latex::environment_rule()), ["latex-recomposed"]);
    }
}
