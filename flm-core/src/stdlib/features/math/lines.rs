//! This module defines the commands `\\`, `\label`, `\tag` and `\nonumber` that
//! an author writes in the body of a display-math environment, along with the
//! function [`equation_lines`], which splits such a body into equation lines.
//!
//! An *equation line* is a part of the body of a display-math environment that
//! ends at a `\\` or at the end of the body ([equation
//! lines](crate::guide::concepts_overview#equation-lines)). For instance, the
//! body of `\begin{align} a &= b \label{eq:first} \\ c &= d \nonumber \end{align}`
//! has two lines, and the label `eq:first` belongs to the first line. Each
//! line is a reference point, so that each line can be numbered and referred
//! to on its own ([equation lines and their
//! numbers](super#equation-lines-and-their-numbers)). The lowering rules of a
//! *processing feature*, the feature that checks and lowers the formulas, read
//! the lines and write each line with its number or its tag ([processing
//! mathematics](super#processing-mathematics)).
//!
//! The [language guide](crate::guide::language_syntax#inside-a-display-math-environment)
//! describes these commands for authors.
//!
//! # The commands
//!
//! | Command | Field name | What the command records for its line |
//! |---|---|---|
//! | `\\`, `\\[1ex]` | [`LINEBREAK_COMMAND`] | the end of the line, and optional vertical spacing |
//! | `\label{eq:name}` | [`LABEL_FIELD`](crate::stdlib::features::refs::LABEL_FIELD) | a label of the line |
//! | `\tag{A}`, `\tag*{A}` | [`TAG_COMMAND`] | a tag, displayed in place of the number of the line |
//! | `\nonumber` | [`NONUMBER_COMMAND`] | the line is not numbered |
//!
//! The four commands are declared for math mode in the scoped package
//! [`PACKAGE`] (`flm.math.lines`). A scoped package ([`ScopedPackageDef`])
//! contains declarations that are available only while a body or an argument
//! that refers to the package is parsed ([scoped
//! packages](crate::guide::concepts_overview#scoped-packages)). The bodies of
//! the six display-math environments refer to this package, so the commands
//! are available in these bodies and nowhere else. The command `\notag` of
//! LaTeX's `amsmath` package is not declared.
//!
//! The four commands are *fields*: macros that the environment reads as data,
//! and that are not content of the line
//! ([fields](crate::guide::concepts_overview#fields-data-a-construct-reads)).
//! The node of each command has an element named
//! [`FIELD`](crate::lang::structural::FIELD), and [`equation_lines`]
//! identifies the command by its name. The position of a command in its line
//! does not matter. The `\label` declared here has the same field name as the
//! `\label` written after a heading, so
//! [`label_use`](crate::stdlib::features::refs::label_use) reads both.
//!
//! The optional argument of `\\` must immediately follow the command, as in
//! `\\[1ex]`. A `[` that follows `\\` after whitespace begins the content of
//! the next line, so that a line can begin with a bracketed expression.
//!
//! None of the four commands is lowered on its own. A display-math
//! environment is lowered as a whole by a lowering rule of the processing
//! feature. This rule reads the lines and writes each line from their data.
//! If a field node is lowered on its own, the lowering rule of the field
//! element ([`FieldRule`](crate::stdlib::backends::lowering::FieldRule))
//! reports an error.
//!
//! # Splitting a body into lines
//!
//! [`equation_lines`] reads the direct children of the body and returns one
//! [`EquationLine`] for each line, in order:
//!
//! - A `\\` ends the current line.
//! - A `\label`, `\tag` or `\nonumber` is recorded on the equation line in
//!   which it is written, and is not part of the content of the line. A
//!   `\label` written on a separate source line before a `\\` therefore
//!   belongs to the equation line that this `\\` ends.
//! - All other children are the [content](EquationLine::content) of the line:
//!   mathematics, whitespace, comments and nested environments. A nested
//!   environment is a single child, so a `\\` inside a nested `cases`
//!   environment does not split the lines of the outer environment.
//! - A body without `\\` has one line. An empty body has one line without
//!   content.
//! - A final `\\` that is followed only by whitespace and comments ends the
//!   last line and is not recorded. The [`linebreak`](EquationLine::linebreak)
//!   of the last line is `None`, and the whitespace and comments after the
//!   final `\\` are appended to the content of the last line. A program that
//!   writes the lines back to LaTeX therefore never writes a final `\\`, which
//!   would add the vertical space of an empty line after the last equation.
//! - If anything else follows the last `\\`, such as mathematics or a
//!   `\label`, it begins a further line.
//!
//! As a result, the `linebreak` of a line is `Some` if and only if another
//! line follows.
//!
//! # Errors
//!
//! The body parser of the display-math environments ([`LinesBehavior`])
//! reports a [`LabelWithoutNumber`] error for each `\label` and `\tag` that is
//! written on a line that cannot be numbered. A line cannot be numbered if it
//! is marked `\nonumber` or if it belongs to a starred environment.
//!
//! A line that contains no mathematics, such as an empty line between two
//! `\\`, is not reported when the body is parsed. The processing feature
//! reports such a line when it checks the formulas, as
//! [`math-passthrough`](crate::math_passthrough) does. The document tree
//! contains the body as written, and [`equation_lines`] returns every line,
//! including an empty line, so that a backend can write the body back as the
//! author wrote it.

// The lines are read by this one reader, of the feature that owns the
// environments, so that a backend writing an environment back line by line
// and the numbering of the lines agree on which line a label belongs to. The
// `\label` written here is a field like the other three: it is data of its
// line, as a `\tag` is. The four commands are scoped to the environments'
// bodies, as in the Python implementation: in other mathematics, `\\` and
// `\label` would become nodes no consumer wants. Each line has its own
// reference point, so that a reference lands on the line its label is
// written on.

use std::fmt;
use std::sync::Arc;

use techy::core::constructs::{
    ArgumentParser, ConstructParser, ConstructParserResult, EnvironmentBody, EnvironmentBodyParser,
    OptionalGroupArgumentParser, ParseContext, ParsedArgumentNodes,
};
use techy::core::node::{BodySlotExt, BuildId, NodeId, NodeKind, NodeRef, NodeSlice, StagedNodes};
use techy::core::specs::ArgumentSpec;
use techy::core::token::GroupRule;
use techy::core::ParsingStateDelta;
use techy::error::{DiagnosticInfo, DiagnosticValue, ToDiagnosticValue};
use techy::latexlike::{EnvironmentBehavior, EnvironmentInvocation, Mode};
use techy::source::{Source, SourceSpan};

use crate::lang::{Flm, FlmSpan};
use crate::lang::flm::FlmGroupType;
use crate::lang::origin::FlmOrigin;
use crate::lang::structural;
use crate::lang::mint::{
    ArgDef, ArgStdKind, DefinitionShape, ElementDef, FlmArgumentParser, FlmBodyParser,
    ScopedPackageDef, SyntaxDef, field_element,
    is_field_named,
};
use crate::lang::text::is_blank_text;
use crate::model::aspects::ContentRef;
use crate::model::element::ElementSpec;
use crate::model::names::{FeatureName, Name};
use crate::stdlib::features::refs::{self, LabelUse};

/// The name of the scoped package in which the commands `\\`, `\label`,
/// `\tag` and `\nonumber` of an equation line are declared.
///
/// The body declaration of each display-math environment refers to this
/// package ([`BodyDef::scoped`](crate::lang::mint::BodyDef::scoped)), so the
/// four commands are available only inside the bodies of these environments.
pub const PACKAGE: &str = "flm.math.lines";

/// The name of the command `\\`, which ends an equation line. The name is a
/// single backslash, which the author writes after the escape character `\`.
pub const LINEBREAK_COMMAND: &str = "\\";

/// The name of the command `\tag`, which gives an equation line a tag in
/// place of its number.
pub const TAG_COMMAND: &str = "tag";

/// The name of the command `\nonumber`, which marks an equation line as not
/// numbered.
pub const NONUMBER_COMMAND: &str = "nonumber";

/// The name of the optional argument of `\\`, which specifies vertical space
/// to add after the line, as in `\\[1ex]`.
pub const SPACING_ARG: &str = "spacing";

/// The name of the star argument of `\tag`. If the star is written, as in
/// `\tag*{A}`, the tag is displayed without parentheses.
pub const STAR_ARG: &str = "star";

/// The name of the mandatory argument of `\tag`, which contains the text of
/// the tag. The argument is parsed in text mode.
pub const TEXT_ARG: &str = "text";

/// Returns the syntax of `\\`, which has one optional argument,
/// [`SPACING_ARG`]. The argument is parsed by [`SpacingParser`], so it must
/// immediately follow the command.
fn linebreak_syntax() -> SyntaxDef {
    SyntaxDef::Macro { args: vec![ArgDef::named(SPACING_ARG, SpacingParser::new())] }
}

/// A `SpacingParser` parses the optional argument of `\\` ([`SPACING_ARG`]),
/// a group in brackets that must immediately follow the command, as in
/// `\\[1ex]`.
///
/// The standard optional argument ([`ArgStdKind::Optional`]) may be preceded
/// by whitespace. With that argument, the `[b, c]` in `a \\ [b, c] = d` would
/// be parsed as the spacing of the `\\`, and not as the beginning of the next
/// line. This parser therefore uses techy's [`OptionalGroupArgumentParser`]
/// with the requirement that the group immediately follows the command.
///
/// The content of the argument is kept as written. A group inside the
/// brackets is not unwrapped, so `\\[{1ex}]` records the spacing `{1ex}`.
#[derive(Debug)]
struct SpacingParser(OptionalGroupArgumentParser<Flm>);

impl SpacingParser {
    /// Creates the parser of a `[…]` group that must immediately follow the
    /// command.
    fn new() -> SpacingParser {
        let brackets = Arc::new(GroupRule {
            group_type: FlmGroupType::Content,
            open: String::from("["),
            close: String::from("]"),
        });
        SpacingParser(OptionalGroupArgumentParser::<Flm>::new(brackets).require_adjacent())
    }
}

impl ArgumentParser<Flm> for SpacingParser {
    fn parse_argument(
        &self,
        cx: &mut ParseContext<'_, '_, Flm>,
        spec: &ArgumentSpec<Flm>,
    ) -> ConstructParserResult<Flm, Option<ParsedArgumentNodes<Flm>>> {
        self.0.parse_argument(cx, spec)
    }

    fn can_match_empty(&self) -> bool {
        self.0.can_match_empty()
    }
}

impl FlmArgumentParser for SpacingParser {
    fn identity(&self) -> Vec<u8> {
        b"flm.math.lines.spacing".to_vec()
    }

    fn definition_shape(&self) -> DefinitionShape {
        DefinitionShape::Value
    }

    fn description(&self) -> String {
        String::from("an optional `[…]` group written directly after the command")
    }
}

/// Returns the declaration of the command `\\`, with `owner` as its feature.
fn linebreak_def(owner: &FeatureName) -> ElementDef {
    ElementDef::new(
        owner.clone(),
        [LINEBREAK_COMMAND],
        linebreak_syntax(),
        field_element(
            "A `\\\\` in the body of a display-math environment, which ends an equation \
             line.",
        ),
    )
    .modes([Mode::Math])
    .docs(
        "Ends an equation line. The optional argument specifies vertical space to add after \
         the line, as in `\\\\[1ex]`, and must immediately follow the command.",
    )
}

/// Returns the declaration of the command `\tag`, with `owner` as its feature.
/// The declaration covers the starred form `\tag*`.
fn tag_def(owner: &FeatureName) -> ElementDef {
    ElementDef::new(
        owner.clone(),
        [TAG_COMMAND],
        SyntaxDef::Macro {
            args: vec![
                ArgDef::named(STAR_ARG, ArgStdKind::Star)
                    .docs("If the star is written, the tag is displayed without parentheses."),
                ArgDef::named(TEXT_ARG, ArgStdKind::Mandatory)
                    .mode(Mode::Text)
                    .docs("The text of the tag."),
            ],
        },
        field_element(
            "A `\\tag{…}` or `\\tag*{…}` in the body of a display-math environment, which \
             gives an equation line a tag in place of its number.",
        ),
    )
    .modes([Mode::Math])
    .docs(
        "Gives the equation line a tag, which is displayed in place of the number of the \
         line. The tag is displayed in parentheses, as `(A)` for `\\tag{A}`. The starred \
         form `\\tag*{A}` displays the tag without parentheses. The text of the tag is \
         parsed in text mode, like the text of the document.",
    )
}

/// Returns the declaration of the command `\nonumber`, with `owner` as its
/// feature.
fn nonumber_def(owner: &FeatureName) -> ElementDef {
    ElementDef::new(
        owner.clone(),
        [NONUMBER_COMMAND],
        SyntaxDef::Macro { args: Vec::new() },
        field_element(
            "A `\\nonumber` in the body of a display-math environment, which marks an \
             equation line as not numbered.",
        ),
    )
    .modes([Mode::Math])
    .docs(
        "Marks the equation line on which it is written as not numbered. A line marked \
         `\\nonumber` may not have a `\\label` or a `\\tag`.",
    )
}

/// Returns the declaration of the command `\label` in the body of a
/// display-math environment, with `owner` as its feature.
///
/// The declaration uses the field name
/// [`LABEL_FIELD`](crate::stdlib::features::refs::LABEL_FIELD) and the
/// argument name [`TARGET_ARG`](crate::stdlib::features::refs::TARGET_ARG) of
/// the references feature. [`refs::label_use`] therefore reads this `\label`
/// as it reads the `\label` written after a heading.
fn label_def(owner: &FeatureName) -> ElementDef {
    ElementDef::new(
        owner.clone(),
        [refs::LABEL_FIELD],
        SyntaxDef::Macro {
            args: vec![
                ArgDef::named(refs::TARGET_ARG, ArgStdKind::CharsGroup)
                    .docs("The label, of the form `type:label`, as in `eq:main`.")
                    .role(refs::DEFINED_LABEL_ARG_ROLE),
            ],
        },
        field_element(
            "A `\\label{…}` in the body of a display-math environment, which attaches a \
             label to the equation line on which it is written.",
        ),
    )
    .modes([Mode::Math])
    .docs("Attaches a label to the equation line it is written on.")
}

/// Returns the scoped package [`PACKAGE`], in which the commands `\\`,
/// `\label`, `\tag` and `\nonumber` are declared for math mode. The `math`
/// feature registers this package.
///
/// `owner` is the feature recorded as the owner of the package and of its
/// declarations. When a feature registers the package with
/// [`FeatureBuilder::scoped_package`](crate::core::registry::FeatureBuilder::scoped_package),
/// the builder sets this feature as the owner, whatever `owner` is. The
/// parameter therefore matters only for a package that is used outside a
/// registry.
pub fn package(owner: impl Into<FeatureName>) -> ScopedPackageDef {
    let owner = owner.into();
    ScopedPackageDef {
        owner: owner.clone(),
        name: Name::from(PACKAGE),
        elements: vec![
            linebreak_def(&owner),
            tag_def(&owner),
            nonumber_def(&owner),
            label_def(&owner),
        ],
        docs: String::from(
            "This package contains the commands `\\\\`, `\\label`, `\\tag` and `\\nonumber` \
             of the body of a display-math environment. These commands divide the body into \
             equation lines, and set the label and the number of each line.",
        ),
    }
}

// --- the environment behavior and its error -----------------------------------------------

/// The command, `\label` or `\tag`, for which a [`LabelWithoutNumber`] error
/// is reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineCommand {
    /// A `\label`.
    Label,
    /// A `\tag`.
    Tag,
}

impl LineCommand {
    /// Returns the name of the command without the backslash: `label` or
    /// `tag`. The data of a [`LabelWithoutNumber`] error contains the command
    /// as this name.
    pub fn name(self) -> &'static str {
        match self {
            LineCommand::Label => "label",
            LineCommand::Tag => "tag",
        }
    }
}

impl fmt::Display for LineCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl ToDiagnosticValue for LineCommand {
    fn to_diagnostic_value(&self) -> DiagnosticValue {
        DiagnosticValue::Str(String::from(self.name()))
    }
}

/// The error that is reported when a `\label` or a `\tag` is written on an
/// equation line that cannot be numbered (id `flm.math.label-without-number`).
///
/// A line cannot be numbered if it is marked `\nonumber` or if it belongs to
/// one of the starred environments `equation*`, `align*` and `gather*`. A
/// `\label` or a `\tag` is allowed only on a line of `equation`, `align` or
/// `gather` that is not marked `\nonumber`, as in
/// `\begin{align} a &= b \label{eq:ab} \\ c &= d \nonumber \end{align}`.
///
/// Reported by the body parser of the display-math environments
/// ([`LinesBehavior`]) when the body is parsed, once for each such `\label`
/// and `\tag`. The body is kept as written. A `\tag` on such a line is
/// displayed as on any other line. A `\label` on such a line defines no label,
/// so a reference to this label is reported as unresolved
/// (`flm.refs.unresolved`).
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.math.label-without-number",
    message = "‘\\{command}’ may not be used on a line marked ‘\\nonumber’ \
               or in a starred environment (line {line} of the ‘{environment}’ \
               environment)"
)]
pub struct LabelWithoutNumber {
    /// The environment's name as written (`align*`).
    pub environment: String,
    /// The number of the line among the environment's lines, counting from 1.
    pub line: usize,
    /// The command written on the line: `label` or `tag`.
    pub command: LineCommand,
}

/// The body parser ([`FlmBodyParser`]) of the display-math environments.
///
/// The parser parses the body of an environment up to `\end{name}`, as
/// techy's standard body parser does. It then splits the body into equation
/// lines, and reports a [`LabelWithoutNumber`] error for each `\label` and
/// `\tag` on a line that cannot be numbered.
///
/// The parser stores whether the environment numbers its lines: `align` does,
/// and `align*` does not. The parsing mode of the body and its scoped package
/// are set in the body declaration ([`BodyDef`](crate::lang::mint::BodyDef)).
/// Create a `LinesBehavior` with [`body_behavior`].
#[derive(Debug)]
pub struct LinesBehavior {
    numbered: bool,
}

/// Returns the body parser of a display-math environment. `numbered`
/// specifies whether the environment numbers its lines.
///
/// Pass the result to [`BodyDef::parser`](crate::lang::mint::BodyDef::parser)
/// in the declaration of the environment. In the `math` feature, the body of
/// each display-math environment is declared in math mode, with the scoped
/// package [`PACKAGE`] and this parser.
pub fn body_behavior(numbered: bool) -> LinesBehavior {
    LinesBehavior { numbered }
}

impl FlmBodyParser for LinesBehavior {
    fn identity(&self) -> Vec<u8> {
        let mut out = b"flm.math.lines".to_vec();
        out.push(u8::from(self.numbered));
        out
    }

    fn description(&self) -> String {
        String::from("equation lines separated by `\\\\`")
    }
}

impl EnvironmentBehavior<Flm> for LinesBehavior {
    fn make_body_parser<'p>(
        &'p self,
        invocation: EnvironmentInvocation<'p, Flm>,
    ) -> Box<dyn ConstructParser<Flm, Output = EnvironmentBody<Flm>> + 'p> {
        Box::new(LinesBodyParser { invocation, numbered: self.numbered })
    }
}

/// The parser of the body of one environment, created by [`LinesBehavior`].
/// It parses the body with techy's [`EnvironmentBodyParser`], and then
/// reports the errors that [`line_faults`] finds in the body.
struct LinesBodyParser<'p> {
    invocation: EnvironmentInvocation<'p, Flm>,
    numbered: bool,
}

impl ConstructParser<Flm> for LinesBodyParser<'_> {
    type Output = EnvironmentBody<Flm>;

    fn parse(
        &mut self,
        cx: &mut ParseContext<'_, '_, Flm>,
    ) -> ConstructParserResult<Flm, (EnvironmentBody<Flm>, Option<Box<ParsingStateDelta<Flm>>>)> {
        let invocation = &self.invocation;
        let mut inner = EnvironmentBodyParser::new(
            invocation.trigger_span.clone(),
            invocation.name,
            invocation.end_command_name,
            FlmGroupType::Content,
        )
        .with_invocation_name_span(invocation.name_span.clone());
        let (body, delta) = inner.parse(cx)?;
        // The staged nodes are read first and reported after: reading borrows the
        // context, reporting needs it mutably.
        let faults = match cx.staged_nodes().get(body.body) {
            Some(list) => {
                let staged = cx.staged_nodes();
                line_faults(staged, list.children(), invocation.name, self.numbered)
            }
            None => {
                return Err(cx.implementation_error(
                    "Invalid body node returned by ‘EnvironmentBodyParser’ for a \
                     display-math environment: the node is not staged",
                    invocation.trigger_span.clone(),
                ));
            }
        };
        for (condition, span) in faults {
            cx.recover(condition, span)?;
        }
        Ok((body, delta))
    }
}

/// Returns a [`LabelWithoutNumber`] error, with the span of the command, for
/// each `\label` and `\tag` on a line that cannot be numbered.
///
/// `children` are the direct children of the staged body, `environment` is
/// the name of the environment, and `numbered` specifies whether the
/// environment numbers its lines. The body is split into lines in the same
/// way as by [`equation_lines`].
fn line_faults(
    staged: StagedNodes<'_, Flm>,
    children: &[BuildId],
    environment: &str,
    numbered: bool,
) -> Vec<(LabelWithoutNumber, FlmSpan)> {
    let pieces = children.iter().filter_map(|id| {
        let node = staged.get(*id)?;
        let piece = piece_of(node.kind(), &node.ext().element, node.span().source());
        Some((piece, node.span().clone()))
    });
    let mut faults = Vec::new();
    for (index, segment) in split(pieces).into_iter().enumerate() {
        let unnumbered = !numbered || segment.items.iter().any(|(piece, _)| *piece == Piece::NoNumber);
        if unnumbered {
            for (piece, span) in &segment.items {
                let command = match piece {
                    Piece::Label => LineCommand::Label,
                    Piece::Tag => LineCommand::Tag,
                    _ => continue,
                };
                let condition = LabelWithoutNumber {
                    environment: String::from(environment),
                    line: index + 1,
                    command,
                };
                faults.push((condition, span.clone()));
            }
        }
    }
    faults
}

/// Returns the equation lines of the body of `node` that contain no
/// mathematics. A processing feature reports these lines as errors, as
/// [`math-passthrough`](crate::math_passthrough) does.
///
/// Whitespace, blank lines, comments, and the commands `\\`, `\label`, `\tag`
/// and `\nonumber` are not mathematics. The body is split into lines in the
/// same way as by [`equation_lines`], and a node without a body has no lines.
///
/// Each line is returned as its index in the list that [`equation_lines`]
/// returns, counting from zero, and the span at which to report the line:
///
/// - the span from the first to the last `\label`, `\tag` or `\nonumber` of
///   the line, if the line has such commands;
/// - otherwise, the span of the `\\` that ends the line, if the line is not
///   the last one;
/// - otherwise, the span of the body. This is the case for a last line that
///   contains only whitespace and comments, as in an empty body.
pub(crate) fn empty_lines(node: &NodeRef<'_, Flm>) -> Vec<(usize, FlmSpan)> {
    let Some(body) = node.body() else {
        return Vec::new();
    };
    let pieces = body.iter().map(|child| {
        let piece = piece_of(child.kind(), &child.ext().element, child.span().source());
        (piece, child.span().clone())
    });
    let mut empty = Vec::new();
    for (line, segment) in split(pieces).into_iter().enumerate() {
        if segment.items.iter().any(|(piece, _)| *piece == Piece::Content) {
            continue;
        }
        let commands: Vec<&FlmSpan> = segment
            .items
            .iter()
            .filter(|(piece, _)| *piece != Piece::Blank)
            .map(|(_, span)| span)
            .collect();
        let span = match (cover(&commands), &segment.linebreak) {
            (Some(span), _) => span,
            (None, Some(brk)) => brk.clone(),
            (None, None) => body_span(node),
        };
        empty.push((line, span));
    }
    empty
}

/// Returns the IDs of the `\label` nodes among the direct children of the
/// body of `node`, in order. The list contains every `\label` of the body,
/// on any line and whatever its argument. A node without a body has no
/// `\label` nodes.
///
/// The [`InCopy`](crate::model::aspects::InCopy) implementation of
/// [`MathEnvironment`](super::MathEnvironment) uses this list to leave the
/// labels out of a copy of the environment that is displayed again elsewhere.
pub(crate) fn label_fields(node: &NodeRef<'_, Flm>) -> Vec<NodeId> {
    let Some(body) = node.body() else {
        return Vec::new();
    };
    body.iter()
        .filter(|child| {
            piece_of(child.kind(), &child.ext().element, child.span().source()) == Piece::Label
        })
        .map(|child| child.id())
        .collect()
}

/// Returns the span of the body of `node`. This is the span of the node that
/// wraps the content of the body, if the parser created one. Otherwise, it is
/// the span that the content of the body covers, or the span of `node` itself
/// if the content has no span.
fn body_span(node: &NodeRef<'_, Flm>) -> FlmSpan {
    let wrapper = node.callable().and_then(|callable| {
        let index = callable.slots.iter().position(|slot| slot.ext.is_body())?;
        node.slot_content_parent(index)
    });
    if let Some(wrapper) = wrapper {
        return wrapper.span().clone();
    }
    node.body().and_then(|body| body.span()).unwrap_or_else(|| node.span().clone())
}

/// Returns the span from the start of the first of `spans` to the end of the
/// last one. If these two spans lie in different sources, returns the first
/// span. Returns `None` if `spans` is empty.
fn cover(spans: &[&FlmSpan]) -> Option<FlmSpan> {
    let first = spans.first()?;
    let last = spans.last()?;
    if first.same_source(last) {
        Some(SourceSpan::new(first.source(), first.start()..last.end()))
    } else {
        Some((*first).clone())
    }
}

// --- reading -------------------------------------------------------------------------------

/// Returns the source text of `nodes`. If the nodes lie in one source, this
/// is the source text from the start of the first node to the end of the last
/// one. Otherwise, it is the source texts of the nodes, concatenated.
fn written(nodes: &NodeSlice<'_, Flm>) -> String {
    match nodes.source_text() {
        Some(text) => text.to_string(),
        None => nodes.iter().map(|node| node.span_content()).collect(),
    }
}

/// A `\\` command that ends an equation line, as returned by [`line_break`].
#[derive(Debug, Clone)]
pub struct LineBreak<'t> {
    /// The `\\` node.
    pub node: NodeRef<'t, Flm>,
    /// The content of the optional argument, exactly as written: `1ex` for
    /// `\\[1ex]`. `None` if the optional argument is not written.
    pub spacing: Option<String>,
}

/// A `\tag` command on an equation line, as returned by [`tag_of`].
#[derive(Debug, Clone)]
pub struct Tag<'t> {
    /// The `\tag` node.
    pub node: NodeRef<'t, Flm>,
    /// The nodes of the text of the tag, in order. The text is parsed in text
    /// mode, and these nodes are lowered like any other inline content of the
    /// document.
    pub content: Vec<NodeRef<'t, Flm>>,
    /// Whether the star was given (`\tag*{…}`).
    pub star: bool,
}

impl Tag<'_> {
    /// Returns whether the tag is displayed in parentheses: `true` for
    /// `\tag{A}`, which is displayed as `(A)`, and `false` for `\tag*{A}`,
    /// which is displayed as `A`.
    ///
    /// The parentheses are not part of the [`content`](Tag::content) of the
    /// tag. A program that writes the tag adds them where this method returns
    /// `true`.
    pub fn parenthesized(&self) -> bool {
        !self.star
    }

    /// Returns the source text of the content of the tag, exactly as written:
    /// `A` for `\tag{A}`.
    pub fn written(&self) -> String {
        self.content.iter().map(|node| node.span_content()).collect()
    }

    /// Returns the text argument of the tag as a content reference
    /// ([`ContentRef`]): the brace group of `\tag{A}`, or the single token of
    /// `\tag 1`.
    ///
    /// [`MathEnvironment`](super::MathEnvironment) uses this content reference
    /// as the content of the reference point of a tagged line, so that a
    /// reference to the line displays the tag. The content reference refers
    /// to the whole argument, braces included, because a [`ContentRef`] refers
    /// to a single node. A brace group displays exactly its content on every
    /// backend.
    ///
    /// Returns `None` if the argument is missing, which can happen when the
    /// parser recovered from an error. Also returns `None` if the argument
    /// consists of more than one node.
    pub fn content_ref(&self) -> Option<ContentRef> {
        let region = self.node.argument_nodes_named(TEXT_ARG).ok()??;
        let mut nodes = region.iter();
        let first = nodes.next()?;
        nodes.next().is_none().then(|| ContentRef::Node(first.id()))
    }
}

/// An `EquationLine` is one line of a display-math environment, as returned
/// by [`equation_lines`]. It contains the content of the line and the data of
/// the commands `\\`, `\label`, `\tag` and `\nonumber` written on the line.
///
/// The [module documentation](crate::stdlib::features::math::lines#splitting-a-body-into-lines)
/// describes how a body is split into lines.
#[derive(Debug, Clone, Default)]
pub struct EquationLine<'t> {
    /// The content of the line, in order: every direct child of the body on
    /// this line, except the commands `\\`, `\label`, `\tag` and `\nonumber`.
    /// The content includes mathematics, whitespace, comments, and nested
    /// environments. On the last line, the content also includes the
    /// whitespace and comments that follow a final `\\`.
    pub content: Vec<NodeRef<'t, Flm>>,
    /// The labels written on the line, in order. The list also contains the
    /// labels of a line that cannot be numbered, which are reported as
    /// [`LabelWithoutNumber`] errors.
    pub labels: Vec<LabelUse>,
    /// The `\tag` of the line, if one is written. If the line has several,
    /// this is the last one.
    pub tag: Option<Tag<'t>>,
    /// Whether `\nonumber` was written on the line.
    pub nonumber: bool,
    /// The `\\` that ends the line. This is `Some` if and only if another line
    /// follows. It is `None` for the last line, also when a final `\\` is
    /// written after the last line.
    pub linebreak: Option<LineBreak<'t>>,
}

/// Returns the [`LineBreak`] of `node` if `node` is a `\\` command of an
/// equation line, and `None` for any other node.
pub fn line_break<'t>(node: &NodeRef<'t, Flm>) -> Option<LineBreak<'t>> {
    if !is_field_named(node, LINEBREAK_COMMAND) {
        return None;
    }
    let provided = node
        .arguments()
        .and_then(|args| args.get_named(SPACING_ARG))
        .is_some_and(|arg| arg.is_provided());
    let spacing = provided.then(|| {
        node.argument_content_nodes_named(SPACING_ARG)
            .ok()
            .flatten()
            .map(|content| written(&content))
            .unwrap_or_default()
    });
    Some(LineBreak { node: *node, spacing })
}

/// Returns the [`Tag`] of `node` if `node` is a `\tag` command of an equation
/// line, and `None` for any other node.
///
/// If the parser recovered from a missing text argument of the tag, the
/// content of the returned tag is empty.
pub fn tag_of<'t>(node: &NodeRef<'t, Flm>) -> Option<Tag<'t>> {
    if !is_field_named(node, TAG_COMMAND) {
        return None;
    }
    let star = node
        .arguments()
        .and_then(|args| args.get_named(STAR_ARG))
        .is_some_and(|arg| arg.is_provided());
    let content = node
        .argument_content_nodes_named(TEXT_ARG)
        .ok()
        .flatten()
        .map(|content| content.iter().collect())
        .unwrap_or_default();
    Some(Tag { node: *node, content, star })
}

/// The kind of a direct child of a body, as used to split the body into
/// lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Piece {
    /// A `\\`, which ends a line.
    Break,
    /// A `\label`.
    Label,
    /// A `\tag`.
    Tag,
    /// A `\nonumber`.
    NoNumber,
    /// A comment, a paragraph break, or characters that are only whitespace.
    /// Such a child is content of the line, but is not mathematics.
    Blank,
    /// Any other child, such as mathematics, a group or a nested environment.
    Content,
}

/// Returns the [`Piece`] of a direct child of a body, from the node kind
/// `kind` of the child, its element `element`, and the source `source` of its
/// text.
///
/// This function recognizes the fields `\\`, `\label`, `\tag` and `\nonumber`
/// by their names. A field with any other name is content of the line. The
/// function takes the parts of a node rather than a node, so that it applies
/// both to the staged nodes during the parse ([`line_faults`]) and to the
/// nodes of a document tree.
fn piece_of(kind: &NodeKind<Flm>, element: &ElementSpec, source: &Source<FlmOrigin>) -> Piece {
    let field = match kind {
        NodeKind::Callable(data) if element.name == structural::FIELD => Some(&*data.name),
        _ => None,
    };
    if let Some(name) = field {
        if name == LINEBREAK_COMMAND {
            return Piece::Break;
        } else if name == refs::LABEL_FIELD {
            return Piece::Label;
        } else if name == TAG_COMMAND {
            return Piece::Tag;
        } else if name == NONUMBER_COMMAND {
            return Piece::NoNumber;
        }
    }
    if element.name.as_str() == structural::PARBREAK {
        // A blank line inside the body is kept as a paragraph-break node; to the
        // lines it is whitespace.
        Piece::Blank
    } else {
        match kind {
            NodeKind::Comment(_) => Piece::Blank,
            NodeKind::Chars { content } if is_blank_text(content.resolve(source)) => Piece::Blank,
            _ => Piece::Content,
        }
    }
}

/// One line, as returned by [`split`]. `items` contains the children of the
/// line other than its `\\`, each with its [`Piece`]. `linebreak` is the `\\`
/// that ends the line, and is `None` for the last line.
struct Segment<T> {
    items: Vec<(Piece, T)>,
    linebreak: Option<T>,
}

impl<T> Default for Segment<T> {
    fn default() -> Segment<T> {
        Segment { items: Vec::new(), linebreak: None }
    }
}

/// Splits the children of a body into lines. [`equation_lines`],
/// [`empty_lines`] and [`line_faults`] all use this function, so that they
/// split a body in the same way.
///
/// `pieces` contains the children of the body, each with its [`Piece`] and a
/// value of type `T`, such as a node or a span. A `\\` ends a line. If only
/// [`Piece::Blank`] children follow the last `\\`, this `\\` is removed from
/// the line that it ends, and these children are appended to that line.
/// Otherwise, the children after the last `\\` form the last line.
fn split<T>(pieces: impl IntoIterator<Item = (Piece, T)>) -> Vec<Segment<T>> {
    let mut lines = Vec::new();
    let mut line = Segment::default();
    // Whether only blank pieces have followed the last `\\`: then the body ends
    // with that line break.
    let mut ends_with_break = false;
    for (piece, value) in pieces {
        match piece {
            Piece::Break => {
                line.linebreak = Some(value);
                lines.push(std::mem::take(&mut line));
                ends_with_break = true;
            }
            Piece::Blank => line.items.push((piece, value)),
            _ => {
                ends_with_break = false;
                line.items.push((piece, value));
            }
        }
    }
    if ends_with_break {
        // Only blank pieces followed the last `\\`: drop it, and give those
        // pieces to the line it ended, in order.
        if let Some(last) = lines.last_mut() {
            last.linebreak = None;
            last.items.append(&mut line.items);
        }
    } else {
        lines.push(line);
    }
    lines
}

/// Returns the equation lines of the body of `node`, in order.
///
/// `node` is normally a display-math environment, a node of the element
/// [`ENVIRONMENT`](super::ENVIRONMENT). Any other node with a body is read in
/// the same way. The [module
/// documentation](crate::stdlib::features::math::lines#splitting-a-body-into-lines)
/// describes how the body is split into lines.
///
/// A node without a body has no lines, and the returned list is empty. An
/// environment with an empty body has one line without content.
pub fn equation_lines<'t>(node: &NodeRef<'t, Flm>) -> Vec<EquationLine<'t>> {
    let Some(body) = node.body() else {
        return Vec::new();
    };
    let pieces = body.iter().map(|child| {
        let piece = piece_of(child.kind(), &child.ext().element, child.span().source());
        (piece, child)
    });
    split(pieces)
        .into_iter()
        .map(|segment| {
            let mut line = EquationLine::default();
            for (piece, child) in segment.items {
                match piece {
                    Piece::Label => {
                        if let Some(label) = refs::label_use(&child) {
                            line.labels.push(label);
                        }
                    }
                    Piece::Tag => line.tag = tag_of(&child),
                    Piece::NoNumber => line.nonumber = true,
                    Piece::Blank | Piece::Content => line.content.push(child),
                    Piece::Break => {}
                }
            }
            line.linebreak = segment.linebreak.as_ref().and_then(line_break);
            line
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::structural::FIELD;

    #[test]
    fn the_package_declares_the_four_commands_in_math_mode_only() {
        let package = package("math");
        assert_eq!(package.name, PACKAGE);
        let names: Vec<Vec<String>> = package
            .elements
            .iter()
            .map(|def| def.names.iter().map(|n| n.to_string()).collect())
            .collect();
        assert_eq!(names, [vec!["\\"], vec!["tag"], vec!["nonumber"], vec!["label"]]);
        assert!(package.elements.iter().all(|def| def.modes == vec![Mode::Math]));
        assert!(package.elements.iter().all(|def| def.owner == "math"));
    }

    #[test]
    fn every_declaration_is_a_field_named_for_the_command() {
        let package = package("math");
        let fields: Vec<&str> = package
            .elements
            .iter()
            .map(|def| {
                assert_eq!(def.element.name, FIELD, "every line command is a field");
                def.names[0].as_str()
            })
            .collect();
        assert_eq!(fields, [LINEBREAK_COMMAND, TAG_COMMAND, NONUMBER_COMMAND, refs::LABEL_FIELD]);
    }

    #[test]
    fn the_split_drops_a_final_break_and_opens_a_line_for_a_command_after_it() {
        use Piece::*;
        let pieces = |seq: &[Piece]| seq.iter().enumerate().map(|(i, p)| (*p, i)).collect::<Vec<_>>();
        // `a \\ %% c` : one line, its break dropped, the blank after it on that line.
        let lines = split(pieces(&[Content, Break, Blank]));
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].items.iter().map(|(p, v)| (*p, *v)).collect::<Vec<_>>(), [(Content, 0), (Blank, 2)]);
        assert!(lines[0].linebreak.is_none());
        // `a \\ \label{x}` : two lines, the first keeps its break.
        let lines = split(pieces(&[Content, Break, Blank, Label]));
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].linebreak, Some(1));
        assert_eq!(lines[1].items.iter().map(|(p, _)| *p).collect::<Vec<_>>(), [Blank, Label]);
        assert!(lines[1].linebreak.is_none());
        // `\\ \\ %% c` : two empty lines; the second break is the final one,
        // and the blank after it is on the second line.
        let lines = split(pieces(&[Break, Blank, Break, Blank]));
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].linebreak, Some(0));
        assert_eq!(lines[1].items.iter().map(|(p, v)| (*p, *v)).collect::<Vec<_>>(), [(Blank, 1), (Blank, 3)]);
        assert!(lines[1].linebreak.is_none());
        // nothing at all: one empty line.
        assert_eq!(split(pieces(&[])).len(), 1);
    }

}
