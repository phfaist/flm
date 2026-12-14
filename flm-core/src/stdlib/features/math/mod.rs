//! This module defines the `math` feature, which adds mathematics in LaTeX
//! notation to the FLM language. The feature provides the display-math
//! environments (such as `align`), the commands that divide their bodies into
//! numbered equation lines, the commands that place text inside a formula, and
//! references to equations. The feature is [`Math`], configured with
//! [`MathConfig`]; [`feature`] returns it with the default configuration.
//!
//! The `math` feature does not check or lower formulas. Formulas are checked
//! and lowered by a *processing feature*, a separate feature that reads the
//! mathematical content of formulas and registers their lowering rules, such
//! as the feature of the package [`math-passthrough`](crate::math_passthrough).
//! See [Processing mathematics](#processing-mathematics) below.
//!
//! The [language guide](crate::guide::language_syntax#mathematics) describes
//! mathematics for authors.
//!
//! # What an author writes
//!
//! - Inline mathematics `\(…\)` and display mathematics `\[…\]`, and also `$…$`
//!   and `$$…$$` when the parsing option
//!   [`FlmParsing::dollar_math`](crate::lang::FlmParsing::dollar_math) is on.
//!   The parser reads these delimiters itself: each formula becomes a *math
//!   group*, a node of the structural element `flm.math`
//!   ([`MATH`](crate::lang::structural::MATH)).
//! - Six display-math environments: `equation`, `align`, `gather`, and their
//!   starred forms `equation*`, `align*` and `gather*`. The lines of the
//!   unstarred environments are numbered by default.
//! - In the body of a display-math environment, the commands `\\`,
//!   `\label{eq:…}`, `\tag{…}` (or `\tag*{…}`) and `\nonumber`. They divide the
//!   body into equation lines, and set the label and the number of each line
//!   ([`lines`]).
//! - Inside a formula, `\text{…}`, `\textbf{…}`, `\mbox{…}` and the other text
//!   commands of math mode. The argument of a text command is document content,
//!   parsed in text mode ([`text`]).
//! - `\ensuremath{…}`, in both modes ([`ensuremath`]). In text mode, it is an
//!   inline formula, parsed as a math group like `\(…\)`. Inside a formula, it
//!   stands for its argument.
//! - `\eqref{eq:…}`, a reference to an equation line that displays the number
//!   of the line in parentheses, without a prefix such as "Eq." ([`eqref`]).
//!
//! Displayed mathematics, whether written as `\[…\]`, as `$$…$$` or as a
//! display-math environment, is a [displayed item](BlockRole::Displayed). It
//! is set on lines of its own, but it is part of the paragraph in which it is
//! written: text that follows it without a blank line continues the paragraph.
//!
//! All other commands of mathematics, such as `\alpha`, `\frac` or a `cases`
//! environment, are defined in the processing feature.
//!
//! # Processing mathematics
//!
//! A processing feature does the following four things, which the `math`
//! feature leaves to it:
//!
//! 1. It registers the commands of mathematics: a *fallback*
//!    ([`FallbackDef`](crate::lang::mint::FallbackDef)) that accepts the macros
//!    and environments of math mode, elements declared for math mode, or both.
//! 2. It provides the capability [`CONTENT`] (`flm.math.content`) with a check
//!    stage of its own, and adds its check to the collection
//!    [`flm.validated`](crate::stdlib::VALIDATED), which every standard
//!    workflow demands. A feature written in Rust adds [`CONTENT`] itself to the
//!    collection. An extension can add to a collection only a capability whose
//!    name begins with the name of the extension. The check stage of an
//!    extension therefore provides a capability of its own beside [`CONTENT`],
//!    and the extension adds that capability to the collection.
//! 3. It registers lowering rules for `flm.math` and for [`ENVIRONMENT`]
//!    (`flm.math.environment`) on the backends that it supports.
//! 4. On the HTML backend, it marks the outermost element of each formula with
//!    the class `flm-math-formula` and the attribute `data-flm-display`, and the
//!    outermost element of a display-math environment also with the attribute
//!    `data-flm-env` ([`html`]). A stylesheet or a script of the page can then
//!    find every formula in the same way, whichever processing feature wrote it.
//!
//! The extension guide describes these four tasks in detail ([a feature that
//! processes mathematics](crate::guide::extending#a-feature-that-processes-mathematics)).
//!
//! The following modules provide functions for the rules of a processing
//! feature:
//!
//! - [`frame`]: functions that compute whether a math group is displayed, and
//!   the anchor and the number or tag of each equation line.
//! - [`latex`]: functions that write the delimiters of a formula and the lines
//!   of a display-math environment as LaTeX, for the `latex-recomposed`
//!   backend.
//! - [`tex`]: functions that write the TeX source of a formula from its nodes,
//!   with a *hole* for each text command. A processing feature that passes its
//!   formulas to a TeX typesetter, such as MathJax, needs this TeX source.
//!
//! A processing feature that writes its formulas as LaTeX can also register
//! the rules of [`math-passthrough`](crate::math_passthrough) under rule names
//! of its own ([`math_rule_named`](crate::math_passthrough::math_rule_named) and
//! the related functions). The `math-techxt` extension does so on the two LaTeX
//! backends.
//!
//! No standard feature processes mathematics. A program adds a processing
//! feature to the registry from another package, for example the feature of
//! the package [`math-passthrough`](crate::math_passthrough), which copies
//! the source of every formula into the output, or a feature of an extension
//! that typesets formulas. A registry contains one processing
//! feature at most. Two processing features would both provide [`CONTENT`],
//! and a plan that needs [`CONTENT`] would fail to build
//! ([`PlanError::Contested`](crate::core::plan::PlanError::Contested)) unless
//! the plan request prefers the check stage of one of them.
//!
//! A registry that contains the `math` feature and no processing feature still
//! builds, and so does the plan of every standard workflow. A document without
//! formulas renders without errors. Each formula of a document is reported as
//! an error
//! ([`MathUnprocessed`](crate::stdlib::backends::lowering::MathUnprocessed),
//! `flm.math.unprocessed`) by a *rule of last resort*, a lowering rule that is
//! chosen only where no other rule lowers the element:
//! [`MathGroupRule`](crate::stdlib::backends::lowering::MathGroupRule) of the
//! `lowering` feature for a math group, and [`unprocessed::RULE`] of the `math`
//! feature for a display-math environment.
//!
//! # Equation lines and their numbers
//!
//! The body of a display-math environment is an [opaque
//! region](crate::guide::concepts_overview#opaque-regions) in math mode: the
//! rewrite passes do not change it. The function [`lines::equation_lines`]
//! reads the body as a list of [equation
//! lines](crate::guide::concepts_overview#equation-lines), the parts of the body
//! separated by `\\`, and returns the labels, the tag and the `\nonumber` mark
//! of each line.
//!
//! Each equation line is a [reference point](RefPoint): a place in the document
//! that a reference can refer to, and that can be numbered and given an anchor
//! ([reference points, labels and
//! anchors](crate::guide::concepts_overview#reference-points-labels-and-anchors)).
//! [`MathEnvironment`] implements the [`Referenceable`] aspect of the
//! display-math environments. Its method [`points`](Referenceable::points)
//! returns one reference point of the kind [`KIND`] (`equation`) for each
//! line.
//!
//! - A line *can be numbered* if its environment is unstarred and the line has
//!   no `\nonumber`. Such a line accepts labels of the type `eq`
//!   ([`LABEL_TYPES`]), so that `\ref{eq:euler}` refers to the line on which
//!   `\label{eq:euler}` is written.
//! - A line that can be numbered and has no `\tag` is numbered, unless the
//!   numbering is turned off with [`MathConfig::numbered_equations`]. The
//!   number of the line is the value of the counter [`COUNTER`]
//!   (`flm.math.equation`), displayed in the counter style [`COUNTER_STYLE`]
//!   (`flm.math.style.equation`): the line displays `(1)`, and a reference to
//!   it displays `Eq. (1)` ([counters and counter
//!   styles](crate::guide::concepts_overview#counters-and-counter-styles)).
//! - A line with a `\tag` displays its tag in place of a number, and so does a
//!   reference to the line. The line does not increment the counter.
//! - A line that cannot be numbered accepts no label, so no reference can refer
//!   to it. A `\label` or a `\tag` on such a line is reported as an error
//!   ([`lines::LabelWithoutNumber`]).
//! - Every line has an *anchor*, the identifier that a link points to. The
//!   anchor of a labeled line is derived from its first label, as `eq-euler` for
//!   `\label{eq:euler}`. The anchor of a line without a label is derived from
//!   the position of the line among the equation lines of the document, as in
//!   `eq--8otbc` ([`ANCHOR_PREFIX`]).
//!
//! The counter and the counter style belong to the
//! [`numbering`](crate::stdlib::features::numbering) feature. The `math` feature
//! contributes their declarations ([`counter_decl`], [`counter_style`]) to
//! service slots of the numbering feature, as *peer contributions*
//! ([`services`](crate::core::services)). If the registry does not contain the
//! numbering feature, these declarations are dropped with a note
//! (`flm.registry.unresolved-peer`), and no line is numbered.
//!
//! A processing feature reads the anchor and the number of each line from two
//! tables: [`ANCHORS`](crate::stdlib::features::refs::ANCHORS) of the
//! references feature and [`COUNTERS`] of the numbering feature. The function
//! [`frame::line_frames`] reads both tables and returns the anchor and the
//! number or tag of each line.
//!
//! # Lowering rules of the feature
//!
//! The feature registers lowering rules for its own commands: the text
//! commands, `\ensuremath` and `\eqref`. The default rules are the following:
//!
//! - For a text command (`flm.math.text`), [`text::RULE`] on every backend
//!   except `latex-recomposed`, where [`latex::TEXT_LATEX_RULE`] applies.
//!   [`text::RULE`] lowers the argument as inline content, inside a
//!   [`flm.pres.math-text`](crate::stdlib::backends::pres::MATH_TEXT) node: a
//!   reference in the argument becomes a link, and characters are escaped as
//!   the output format requires.
//! - For `\ensuremath` (`flm.math.ensuremath`), [`ensuremath::RULE`] on every
//!   backend. It lowers the argument of the command.
//! - For `\eqref` (`flm.math.eqref`), [`eqref::RULE`] on every backend except
//!   `latex-recomposed`, where [`eqref::LATEX_RULE`] applies.
//!
//! Whether the text commands inside a formula are lowered with these rules
//! depends on the processing feature. `math-passthrough` lowers them with these
//! rules.
//!
//! The feature also registers [`unprocessed::RULE`] on every backend, the rule
//! of last resort for the display-math environments (see [Processing
//! mathematics](#processing-mathematics)).
//!
//! The rendering guide describes the output under [mathematics in
//! HTML](crate::guide::rendering#mathematics-in-html) and [mathematics in the
//! recomposed LaTeX](crate::guide::rendering#mathematics-in-the-recomposed-latex).
//!
//! # Capabilities
//!
//! A *capability* is a registered name for a state of processing that a stage
//! brings about ([`CapabilityDef`]). Two capabilities are declared in the
//! `math` feature, and no stage of the feature provides them:
//!
//! - [`CONTENT`] (`flm.math.content`): the mathematics of the document has been
//!   checked. The processing feature provides this capability.
//! - [`RENDERED`] (`flm.math.rendered`): a rendered form of the mathematics
//!   exists. An extension that renders mathematics provides a refinement of
//!   this capability.
//!
//! # Settings
//!
//! The settings keys of the `math` feature are the fields of two types
//! ([`crate::core::settings`]):
//!
//! - [`MathConfig`] is the configuration of the feature, which is fixed when the
//!   registry is built ([settings, options and
//!   configuration](crate::guide::concepts_overview#settings-options-and-configuration)).
//!   The numbering of equation lines is turned on or off with its field
//!   [`numbered_equations`](MathConfig::numbered_equations).
//! - [`MathRecomposeOptions`] is an option type that is set on a render request.
//!   Its fields contain the LaTeX code written before and after displayed
//!   mathematics in the recomposed LaTeX, and a switch: when it is on, each
//!   display-math environment is written as a call of the LaTeX macro
//!   `\flmMathEnvironment`. The rules of the processing feature on the
//!   `latex-recomposed` backend read these options.

// `flm.math.rendered` has no provider in the standard library, which renders no
// mathematics: it gives the extensions that do one name to refine and hosts one
// name to demand, and an extension cannot declare a name under `flm.` itself.

pub mod ensuremath;
pub mod eqref;
pub mod frame;
pub mod html;
pub mod latex;
pub mod lines;
pub mod tex;
pub mod text;
pub mod unprocessed;

pub use latex::MathRecomposeOptions;


use std::sync::Arc;

use techy::core::node::NodeRef;
use techy::latexlike::Mode;

use crate::core::settings::SettingsDecl;
use crate::lang::copy::ValueContent;
use crate::model::aspects::{
    AcceptedRefTypes, AnchorPolicy, BlockRole, BlockRoleAspect, CopiedAs, FixedBlockRole, InCopy,
    NumberSource, RefPoint, Referenceable,
};
use crate::model::element::ElementSpec;
use crate::model::names::{FeatureName, Name, RefKind};
use crate::core::registry::{BuildError, CapabilityDef, FeatureBuilder, FeatureInfo, FlmFeature};
use crate::lang::Flm;
use crate::lang::mint::{BodyDef, ElementDef, SyntaxDef};
use crate::model::options::Bind;
use crate::stdlib::features::numbering::{
    COUNTERS, COUNTERS_SLOT, CounterDecl, CounterStyleDecl, Counters, Delimiters, JoinDecl,
    NumberTemplate, PluralWords, PrefixWords, STYLES_SLOT,
};
use crate::stdlib::features::refs;

/// The feature's registered name, `math`.
pub const FEATURE: &str = "math";

/// Returns the declaration of the settings of the `math` feature. The settings
/// keys are the fields of [`MathConfig`] and of [`MathRecomposeOptions`]
/// ([`crate::core::settings`]).
fn settings() -> SettingsDecl {
    SettingsDecl::new(FEATURE)
        .config::<MathConfig>(
            "Whether the lines of the environments `equation`, `align` and `gather` are \
            numbered (`true` by default). This value is fixed when the registry is built and \
            cannot vary per document or per render.",
        )
        .options::<MathRecomposeOptions>(
            Bind::Render,
            "How displayed mathematics is written in the recomposed LaTeX: the LaTeX code \
            written before and after each displayed formula, and whether each display-math \
            environment is written as a call of the macro `\\flmMathEnvironment`. These values \
            are set per render.",
        )
}


/// The name of the element type of the six display-math environments,
/// `flm.math.environment`. The data of each element value is a
/// [`MathEnvironment`].
pub const ENVIRONMENT: &str = "flm.math.environment";

/// The name of the capability `flm.math.content`. A stage provides this
/// capability once it has checked the mathematics of the document.
///
/// No stage of the `math` feature provides this capability. The feature that
/// processes mathematics provides it with a check stage of its own, and adds
/// its check to the collection [`flm.validated`](crate::stdlib::VALIDATED).
/// Every standard workflow demands this collection, so the check runs in every
/// standard workflow when a processing feature is registered. See [Processing
/// mathematics](crate::stdlib::features::math#processing-mathematics) in the
/// module documentation.
pub const CONTENT: &str = "flm.math.content";

/// The name of the capability `flm.math.rendered`. A stage provides this
/// capability once a rendered form of the mathematics of the document exists.
///
/// No standard feature provides this capability. An extension that renders
/// mathematics provides a [refinement](crate::guide::pipeline#refinement) of
/// it, a capability whose name begins with the name of the extension, such as
/// `math-techxt.rendered`. A lowering rule that needs rendered mathematics of
/// any kind requires `flm.math.rendered`. A plan that demands
/// `flm.math.rendered` fails to build unless a registered feature provides a
/// refinement of it.
///
/// The capability is declared in the standard library so that every extension
/// that renders mathematics refines the same capability. An extension cannot
/// declare it itself, because every name that an extension declares begins
/// with the name of the extension.
pub const RENDERED: &str = "flm.math.rendered";


/// The reference kind of the reference point of an equation line, `equation`.
///
/// The reference kind of a reference point is a name for the sort of construct
/// that the point belongs to, such as a section or an equation line
/// ([`RefPoint::kind`]).
pub const KIND: &str = "equation";

/// The label types accepted on an equation line that can be numbered: `eq`.
///
/// The type of a label is the part before the colon in `\label{type:label}`
/// ([reference points, labels and
/// anchors](crate::guide::concepts_overview#reference-points-labels-and-anchors)).
/// An equation line is therefore labeled as in `\label{eq:euler}`. The label
/// check of the references feature
/// ([`CHECK_LABELS`](crate::stdlib::features::refs::CHECK_LABELS)) reports a
/// label of another type on an equation line as an error
/// (`flm.refs.label-type-not-accepted`).
pub const LABEL_TYPES: [&str; 1] = ["eq"];

/// The name of the counter of equation lines, `flm.math.equation`.
///
/// Each numbered equation line increments this counter, and the value of the
/// counter at the line is the number of the line. A line is numbered when its
/// environment is unstarred, the line has neither `\nonumber` nor `\tag`, and
/// [`MathConfig::numbered_equations`] is `true`. [`counter_decl`] returns the
/// declaration of the counter.
pub const COUNTER: &str = "flm.math.equation";

/// The name of the counter style of equation numbers,
/// `flm.math.style.equation`.
///
/// A counter style defines how the value of a counter is written: the number
/// format, the delimiters around the number, and the words that a reference
/// writes before the number ([`CounterStyleDecl`]). [`counter_style`] returns
/// the declaration of this counter style.
pub const COUNTER_STYLE: &str = "flm.math.style.equation";

/// The prefix of the anchor of an equation line without a label, `eq`.
///
/// An anchor is the identifier that a link points to, such as the `id`
/// attribute of an HTML element. Every equation line has an anchor, so that a
/// link can point to any line. A line labeled `eq:euler` has the anchor
/// `eq-euler`. The anchor of a line without a label consists of this prefix,
/// two hyphens, the position of the line among the equation lines of the
/// document, and four letters, as in `eq--8otbc`
/// ([`auto_anchor`](crate::stdlib::features::refs::auto_anchor)).
pub const ANCHOR_PREFIX: &str = LABEL_TYPES[0];


/// The six display-math environments of the `math` feature, as pairs
/// `(name, numbered)`. `numbered` is `true` for the unstarred environments,
/// whose lines can be numbered ([`MathEnvironment::numbered`]).
pub const ENVIRONMENTS: [(&str, bool); 6] = [
    ("equation", true),
    ("equation*", false),
    ("align", true),
    ("align*", false),
    ("gather", true),
    ("gather*", false),
];

/// The data of an element value of [`ENVIRONMENT`] (`flm.math.environment`):
/// the name of the display-math environment and whether its lines can be
/// numbered.
///
/// `MathEnvironment` also implements two aspects of the element:
///
/// - [`Referenceable`]: its method [`points`](Referenceable::points) reads the
///   body of the environment as equation lines and returns one reference point
///   for each line (see [Equation lines and
///   their numbers](crate::stdlib::features::math#equation-lines-and-their-numbers)
///   in the module documentation).
/// - [`InCopy`]: it leaves the `\label` commands of the lines out of a copy of
///   the environment that is displayed elsewhere, for instance in the title of
///   a heading in the table of contents.
///
/// A lowering rule or a stage obtains the `MathEnvironment` of a node with
/// [`element_value`](crate::model::element::element_value).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MathEnvironment {
    /// The environment's name as written (`align*`).
    pub name: Name,
    /// Whether the environment is unstarred, as `align` and not `align*`. The
    /// lines of an unstarred environment can be numbered: a line is numbered
    /// unless it has `\nonumber` or `\tag`, or
    /// [`numbered_equations`](MathEnvironment::numbered_equations) is `false`.
    pub numbered: bool,
    /// The value of [`MathConfig::numbered_equations`] in the configuration of
    /// the registry. A line is numbered only if both this field and
    /// [`numbered`](MathEnvironment::numbered) are `true`. The lines of an
    /// unstarred environment that have no `\nonumber` accept labels, whatever
    /// the value of this field.
    pub numbered_equations: bool,
}

/// The configuration of the [`math`](crate::stdlib::features::math) feature.
/// With its one field, [`numbered_equations`](MathConfig::numbered_equations),
/// the numbering of the lines of the unstarred display-math environments is
/// turned on or off.
///
/// The configuration of a feature is the Rust value from which the feature is
/// constructed, and it is fixed when the registry is built ([settings, options
/// and
/// configuration](crate::guide::concepts_overview#settings-options-and-configuration)).
/// The numbering of equation lines is part of the configuration, and not an
/// option set per document or per render, because the reference points of an
/// environment depend on it. These reference points are declared by the
/// [`Referenceable`] aspect of the element ([elements and
/// aspects](crate::guide::concepts_overview#elements-and-aspects)), which
/// cannot read options.
///
/// # Examples
///
/// ```
/// use flm_core::stdlib::features::math::MathConfig;
///
/// assert!(MathConfig::new().numbered_equations);
/// let unnumbered = MathConfig::new().numbered_equations(false);
/// assert!(!unnumbered.numbered_equations);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[derive(schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct MathConfig {
    /// Whether the lines of the environments `equation`, `align` and `gather`
    /// are numbered (`true` by default). A line with `\nonumber` or `\tag` is
    /// never numbered, and neither are the lines of `equation*`, `align*` and
    /// `gather*`.
    ///
    /// When this field is `false`, a reference to an equation line without
    /// `\tag` has neither a number nor a tag to display. The reference is
    /// reported as an error (`flm.refs.nothing-to-show`) and displays its label
    /// as written.
    pub numbered_equations: bool,
}

impl Default for MathConfig {
    fn default() -> MathConfig {
        MathConfig { numbered_equations: true }
    }
}

impl MathConfig {
    /// Returns the default configuration, in which the lines of the unstarred
    /// environments are numbered.
    pub fn new() -> MathConfig {
        MathConfig::default()
    }

    /// Sets [`numbered_equations`](MathConfig::numbered_equations) to
    /// `numbered`, and returns the configuration.
    pub fn numbered_equations(mut self, numbered: bool) -> MathConfig {
        self.numbered_equations = numbered;
        self
    }

    /// Returns the bytes that represent this configuration in the [registry
    /// digest](crate::model::digest), one byte per field. The `math` feature
    /// adds these bytes to the digest, so that two registries built with
    /// different configurations of the feature have different digests.
    pub fn digest_bytes(&self) -> Vec<u8> {
        let MathConfig { numbered_equations } = self;
        vec![u8::from(*numbered_equations)]
    }
}

impl std::hash::Hash for MathConfig {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        state.write(&self.digest_bytes());
    }
}

/// Declares the reference points of a display-math environment: one point for
/// each equation line, in the order of the lines ([`lines::equation_lines`]).
///
/// A line *can be numbered* if its environment is unstarred and the line has
/// no `\nonumber`. The point of such a line contains the labels written on the
/// line, and accepts the label types [`LABEL_TYPES`]. What a reference to the
/// line displays depends on the point:
///
/// - If the line has no `\tag` and [`MathConfig::numbered_equations`] is
///   `true`, the point has a [number source](NumberSource) with the counter
///   [`COUNTER`] and the counter style [`COUNTER_STYLE`]. A reference displays
///   the number of the line.
/// - If the line has a `\tag`, the point has no number source, and its
///   content is the argument of `\tag`. A reference displays the tag as the
///   author wrote it, and the line does not increment the counter.
/// - Otherwise, the point has neither a number source nor content.
///
/// The point of a line that cannot be numbered contains no label and accepts
/// no label type, so no reference can refer to the line. A `\label` or `\tag`
/// on such a line is reported as an error when the body is parsed
/// ([`lines::LabelWithoutNumber`]). The line is still a reference point, so
/// that a program can list every line of every environment, and the line
/// still has an anchor.
///
/// The anchor of every line follows [`AnchorPolicy::Auto`] with the prefix
/// [`ANCHOR_PREFIX`]: the anchor is derived from the first label of the line,
/// or from the position of the line. The content of a point is never the
/// mathematics of the line, because a reference displays a number or a tag,
/// never a formula.
impl Referenceable for MathEnvironment {
    fn points(&self, node: &NodeRef<'_, Flm>) -> Vec<RefPoint> {
        lines::equation_lines(node)
            .iter()
            .map(|line| {
                let can_be_numbered = self.numbered && !line.nonumber;
                let (labels, malformed) = if can_be_numbered {
                    refs::point_labels(line.labels.iter())
                } else {
                    (Vec::new(), Vec::new())
                };
                RefPoint {
                    kind: RefKind::from(KIND),
                    labels,
                    malformed,
                    computed: 0,
                    // A line with a label of its own is anchored on it; one
                    // without takes its position among the equation lines.
                    anchor: AnchorPolicy::Auto { prefix: ANCHOR_PREFIX.to_string() },
                    number: (can_be_numbered && self.numbered_equations && line.tag.is_none())
                        .then(|| NumberSource {
                        counter: Name::from(COUNTER),
                        instances: Vec::new(),
                        style: Name::from(COUNTER_STYLE),
                        advance: vec![0],
                        number_format: None,
                    }),
                    content: line.tag.as_ref().and_then(|tag| tag.content_ref()),
                    accepts: if can_be_numbered {
                        AcceptedRefTypes::these(LABEL_TYPES)
                    } else {
                        // Nothing may be written for a line with no number.
                        AcceptedRefTypes::These(Vec::new())
                    },
                }
            })
            .collect()
    }
}

/// Returns what a copy of a display-math environment contains
/// ([`crate::lang::copy`]).
///
/// A copy that displays the environment again elsewhere
/// ([`ValueContent::Shown`]), for instance in the title of a heading in the
/// table of contents, contains the environment as written without the
/// `\label` commands of its lines ([`CopiedAs::VerbatimWithout`], or
/// [`CopiedAs::Verbatim`] when the lines have no `\label`). The copy therefore
/// defines no label, and a reference to a label refers to the line on which
/// the author wrote the label. Each line of the copy displays the number or
/// the tag of the line that it copies.
///
/// Content that a value contains as its own ([`ValueContent::Own`]) is copied
/// as written, with its labels.
impl InCopy for MathEnvironment {
    fn in_copy(&self, node: &NodeRef<'_, Flm>, purpose: ValueContent) -> CopiedAs {
        match purpose {
            ValueContent::Own => CopiedAs::Verbatim,
            ValueContent::Shown => {
                let labels = lines::label_fields(node);
                if labels.is_empty() {
                    CopiedAs::Verbatim
                } else {
                    CopiedAs::VerbatimWithout(labels)
                }
            }
        }
    }
}

/// Returns the element value of the display-math environment `name`.
///
/// The element has the block role [`BlockRole::Displayed`]. Its data is a
/// [`MathEnvironment`] with the values `name`, `numbered` and
/// `numbered_equations`, which also implements the [`Referenceable`] and
/// [`InCopy`] aspects of the element.
fn environment_element(name: &str, numbered: bool, numbered_equations: bool) -> Arc<ElementSpec> {
    let value = Arc::new(MathEnvironment { name: Name::from(name), numbered, numbered_equations });
    Arc::new(
        ElementSpec::new(ENVIRONMENT)
            .docs(format!("The `{name}` display-math environment."))
            .with::<dyn BlockRoleAspect>(Arc::new(FixedBlockRole(BlockRole::Displayed)))
            .with::<dyn Referenceable>(Arc::clone(&value) as Arc<dyn Referenceable>)
            .with::<dyn InCopy>(Arc::clone(&value) as Arc<dyn InCopy>)
            .with_value(value),
    )
}

/// Returns the declaration of the counter [`COUNTER`] (`flm.math.equation`).
///
/// The counter is displayed in the counter style [`COUNTER_STYLE`] by default.
/// The counter is not numbered within another counter: it is never reset, and
/// the number of another counter is not written before its own number. To
/// number equations within sections, as in `(1.1)`, `(1.2)`, `(2.1)`, set the
/// numbering options of the document
/// ([`NumberingOptions`](crate::stdlib::features::numbering::NumberingOptions)).
///
/// The [`Math`] feature contributes this declaration to the service slot of
/// counters of the [`numbering`](crate::stdlib::features::numbering) feature,
/// as a *peer contribution*: a contribution to a service slot that is declared
/// in another feature ([`services`](crate::core::services)). If the registry
/// does not contain the numbering feature, the contribution is dropped with a
/// note (`flm.registry.unresolved-peer`), and no equation line is numbered.
///
/// # Examples
///
/// ```
/// use flm_core::stdlib::features::math;
///
/// let decl = math::counter_decl();
/// assert_eq!(decl.name, math::COUNTER);
/// assert_eq!(decl.default_style, math::COUNTER_STYLE);
/// assert!(decl.within.is_none());
/// ```
pub fn counter_decl() -> CounterDecl {
    CounterDecl::new(COUNTER, COUNTER_STYLE).docs(
        "The numbered lines of the display-math environments of the document, in document \
         order.",
    )
}

/// Returns the declaration of the counter style [`COUNTER_STYLE`]
/// (`flm.math.style.equation`).
///
/// A counter style defines how the value of a counter is displayed
/// ([`CounterStyleDecl`]; see [counters and counter
/// styles](crate::guide::concepts_overview#counters-and-counter-styles)). This
/// counter style writes the number in decimal digits between parentheses, as
/// in `(3)`. Several numbers are joined compactly, as in `(1,2)` and `(1–3)`.
///
/// A `\ref` to an equation line writes the prefix `Eq.~` before one number and
/// `Eqs.~` before several numbers, as in `Eq.~(3)`. The texts of a counter
/// style are written in FLM, so `~` is a non-breaking space. With the option
/// `S`, as in `\ref[S]{eq:euler}` at the start of a sentence, the prefixes are
/// `Equation~` and `Equations~` (the variant `capital`). `\ref[noprefix]{…}`
/// and `\eqref` write the number in parentheses without a prefix.
///
/// The [`Math`] feature contributes this declaration to the service slot of
/// counter styles of the numbering feature, as a peer contribution in the same
/// way as [`counter_decl`].
///
/// # Examples
///
/// ```
/// use flm_core::stdlib::features::math;
///
/// let style = math::counter_style();
/// assert_eq!(style.name, math::COUNTER_STYLE);
/// assert_eq!(style.delimiters.open, "(");
/// assert_eq!(style.prefix_words.base.one, "Eq.~");
/// assert_eq!(style.prefix_words.variants["capital"].other, "Equations~");
/// ```
pub fn counter_style() -> CounterStyleDecl {
    let mut style = CounterStyleDecl::new(COUNTER_STYLE);
    style.number_format = NumberTemplate::formats("#{arabic}");
    style.delimiters = Delimiters::new("(", ")");
    style.prefix_words = PrefixWords::new("Eq.~", "Eqs.~")
        .with_variant(refs::CAPITAL_VARIANT, PluralWords::new("Equation~", "Equations~"));
    style.join = JoinDecl::compact();
    style
}

/// The `math` feature, which adds mathematics in LaTeX notation to the FLM
/// language.
///
/// The feature registers the six display-math environments, the commands `\\`,
/// `\label`, `\tag` and `\nonumber` of their bodies, the text commands of math
/// mode, `\ensuremath`, `\eqref`, the counter and the counter style of equation
/// lines, and the capabilities [`CONTENT`] and [`RENDERED`]. It registers no
/// fallback, no check stage, and no lowering rule for formulas other than the
/// rule of last resort [`unprocessed::RULE`]. A feature that processes
/// mathematics registers these (see [Processing
/// mathematics](crate::stdlib::features::math#processing-mathematics) in the
/// module documentation).
///
/// [`Math::new`] constructs the feature from a [`MathConfig`]. [`feature`]
/// returns the feature with the default configuration.
#[derive(Debug, Default, Clone, Copy)]
pub struct Math {
    config: MathConfig,
}

impl Math {
    /// Returns the `math` feature with the configuration `config`.
    pub fn new(config: MathConfig) -> Math {
        Math { config }
    }
}

impl FlmFeature for Math {
    fn info(&self) -> FeatureInfo {
        FeatureInfo::new(FEATURE, "Math").docs(
            "Mathematics in LaTeX notation: the display-math environments and the numbering of \
             their equation lines, the text commands of math mode, `\\ensuremath` and `\\eqref`. \
             The formulas are checked and lowered by a separate feature that processes \
             mathematics, such as `math-passthrough`.",
        )
    }

    fn settings(&self) -> Option<SettingsDecl> {
        Some(settings())
    }

    fn register(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        let owner: FeatureName = b.feature().clone();
        for (name, numbered) in ENVIRONMENTS {
            b.element(
                ElementDef::new(
                    owner.clone(),
                    [name],
                    SyntaxDef::Environment {
                        args: Vec::new(),
                        body: BodyDef::new()
                            .mode(Mode::Math)
                            .scoped(lines::PACKAGE)
                            .parser(lines::body_behavior(numbered)),
                    },
                    environment_element(name, numbered, self.config.numbered_equations),
                )
                .docs(if numbered && self.config.numbered_equations {
                    format!(
                        "Displays mathematics as the LaTeX environment `{name}` does; each line \
                         is numbered unless it is marked `\\nonumber` or given a `\\tag`."
                    )
                } else {
                    format!(
                        "Displays mathematics as the LaTeX environment `{name}` does, without \
                         line numbers."
                    )
                }),
            )?;
        }
        b.element_type_text(
            ENVIRONMENT,
            "A display-math environment: `equation`, `align`, `gather` or one of their starred \
             forms. Its body consists of lines of mathematics, set apart from the surrounding \
             text. Whether a line is numbered depends on the environment, on the commands \
             `\\nonumber` and `\\tag` on the line, and on the setting `numbered_equations` of \
             the `math` feature.",
        )?;
        text::register(b)?;
        ensuremath::register(b)?;
        // The `\label` of an equation line holds a label as the references
        // feature's `\label` does, with that feature's role; declared as a
        // peer, so that a registry without that feature still builds.
        b.peer_argument_role(refs::DEFINED_LABEL_ARG_ROLE)?;
        b.scoped_package(lines::package(owner.clone()))?;
        // The counter and its style belong to the feature that numbers
        // documents; this feature hands them over as peer contributions, so
        // that it builds where that feature is not registered.
        b.peer_slot::<CounterDecl>(COUNTERS_SLOT, Arc::new(counter_decl()))?;
        b.peer_slot::<CounterStyleDecl>(STYLES_SLOT, Arc::new(counter_style()))?;
        // The feature that processes mathematics provides the capability and
        // adds its check to `flm.validated`; this feature only declares it. The
        // processing feature is the one that knows what it accepts, and a
        // registry without one still runs every standard workflow.
        b.capability(CapabilityDef::new(CONTENT).docs(
            "The mathematics of the document has been checked. The feature that processes \
             mathematics, such as `math-passthrough`, provides this capability with a check \
             stage of its own, and adds its check to the collection `flm.validated`.",
        ))?;
        b.capability(CapabilityDef::new(RENDERED).docs(
            "A rendered form of the mathematics of the document exists. No standard feature \
             provides this capability. An extension that renders mathematics provides a \
             refinement of it, such as `math-techxt.rendered`.",
        ))?;
        // The counter table belongs to the feature that numbers; a registry
        // need not hold it, so the `\eqref` rule reads it optionally, under
        // this peer declaration, and shows no number without it.
        b.peer_table::<Counters>(
            COUNTERS.name(),
            "the numbering feature's counter table, which the `\\eqref` rule reads for the \
             number of the equation line it refers to",
        )?;
        b.digest_input(&self.config.digest_bytes())?;
        latex::register(b)?;
        eqref::register(b, &owner)?;
        unprocessed::register(b)?;
        Ok(())
    }
}

/// Returns the [`Math`] feature with the default configuration as a shared
/// feature object, for instance to list it in a
/// [`PackageEntry`](crate::core::registry::PackageEntry).
pub fn feature() -> Arc<dyn FlmFeature> {
    Arc::new(Math::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_environment_value_is_a_displayed_item_carrying_its_name() {
        use crate::lang::{FlmSource, LangInputs, ParseOptions, build_language, parse_fragment};
        use crate::model::aspects::block_role_of;
        use crate::model::doc::FragmentLayout;

        let element = environment_element("align*", false, true);
        assert_eq!(element.name, ENVIRONMENT);
        let mut inputs = LangInputs::new();
        inputs.elements.push(ElementDef::new(
            "t",
            ["align*"],
            SyntaxDef::Environment { args: Vec::new(), body: BodyDef::new().mode(Mode::Math) },
            element.clone(),
        ));
        let lang = build_language(inputs);
        let source = Arc::new(FlmSource::new(r"\begin{align*}a\end{align*}"));
        let fragment = parse_fragment(&lang, source, FragmentLayout::Blocks, &ParseOptions::default())
            .expect("a parse");
        let roles: Vec<BlockRole> = fragment
            .tree()
            .root()
            .descendants()
            .filter(|node| node.ext().element.name == ENVIRONMENT)
            .map(|node| block_role_of(&node))
            .collect();
        assert_eq!(roles, [BlockRole::Displayed]);
        let value = element.value_as::<MathEnvironment>().expect("valued");
        assert_eq!(value.name, "align*");
        assert!(!value.numbered);
        assert!(value.numbered_equations);
    }

    #[test]
    fn the_configuration_digests_its_one_field() {
        assert_ne!(
            MathConfig::new().digest_bytes(),
            MathConfig::new().numbered_equations(false).digest_bytes()
        );
    }
}
