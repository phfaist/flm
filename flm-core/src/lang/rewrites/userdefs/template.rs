//! The template language and its compiler.
//!
//! The **template language** is FLM text with placeholders (`#1`, `#{name}`,
//! `#{body}`, `#[…]{ref}`), compiled once when the registry is built; a user
//! definition's template is written in it, and so are number templates, within
//! templates, list label templates, heading title templates, theorem heading
//! templates and the defterm lead-in. A **placeholder** is a reference in a
//! template to an argument, the body, or a name whose value an expansion hook or a
//! feature computes. At expansion it is replaced by the content nodes of the
//! argument or of the body, or by what is written for the computed value
//! ([`PlaceholderValue`](super::PlaceholderValue)).
//!
//! The template language is the language the registry declares, extended by one
//! character, `#`, which introduces a placeholder, and by the conditional
//! commands and the loop `\Foreach`. A template is parsed once, when the registry
//! is built, under a parsing state that adds these to the registry's language
//! ([`TemplateLanguage`]). The result, a
//! [`CompiledTemplate`], is a tree whose placeholder nodes are known and checked,
//! ready to be copied onto a new source at every use; the
//! [expand pass](super::expand) does that copying.
//!
//! The other features that compile templates of their own in this language
//! each declare their own placeholder names (see [the template language shared by
//! features](crate::guide::concepts_overview#the-template-language-shared-by-features)).
//! For authors, the language is described in
//! [the template language](crate::guide::language_syntax#the-template-language).
//!
//! # The placeholder syntax
//!
//! - `#1` … `#9`: the numbered arguments. One digit follows `#`, as in TeX:
//!   `#12` is `#1` followed by `2`, and an argument beyond the ninth is written
//!   in the braced form, `#{12}`. The numbering starts at the definition's
//!   declared *argument number offset*, one value for the whole template, so `#1`
//!   is the argument at index `offset`. The offset is declared beside the
//!   arguments and is never written in the template.
//! - `#{name}`: the argument declared with that name; `#{body}`: an
//!   environment's body; any other name: a placeholder whose value an
//!   expansion hook of the definition, or the feature that compiles the template,
//!   computes.
//! - `#[…]{name}`: the placeholder `name` with a *substitution argument*, data
//!   for a placeholder whose value a feature computes, where the feature declares
//!   that `name` accepts one.
//! - `#[f]{a, b}`: the [placeholder function](super::function) `f` applied to the
//!   values of the references `a` and `b` (see [the bracket](#the-bracket)).
//! - `#{name.step.step}`: a value below the value of `name`, reached through a
//!   *path* of steps, each a position of a list, counted from 0, or a key of a
//!   map (see [references](#references)).
//! - `##`: a literal `#`.
//!
//! **How `#` is recognized.** In a template parse, `#` is a second command
//! escape character beside `\`, with no name characters: the name of a command
//! written with `#` is the single character after it, so `#1` is a command named
//! `1`, `#{` one named `{`, and `##` one named `#`. As for TeX's control symbols,
//! the space after such a command is kept in the content, so `#1 and` keeps its
//! space. Each command is looked up through the
//! providers of the parsing state, innermost first. The template's placeholder
//! provider ([`PlaceholderProvider`]) returns the placeholder specification for
//! every command written with the `#` escape and for no other, so `\{` in a
//! template is never mistaken for a placeholder: the lookup carries the escape
//! character, and while a techy package cannot tell the two escapes apart, a
//! provider can.
//!
//! Inside the two restricted argument shapes of a template, a characters-only
//! group (such as the argument of `\label{…}`, and a list of plain characters
//! such as that of `\ref{…}`) and verbatim content, the same escape stays
//! enabled through the language layer's restricted-interior policy
//! ([`RestrictedInterior::Template`]). A definition can therefore pass its
//! argument into a label, a reference target or raw
//! text. In verbatim content, where groups are not recognized, `#{name}` is
//! still a placeholder but its name is read as raw characters, and the bracketed
//! form `#[…]{…}` is not available; in a characters-only group every form is.
//! Because techy's tokenizer tries commands before special character sequences,
//! `#` opens a placeholder wherever it is written in a template, so a special
//! character sequence of the document whose characters begin with `#` cannot be
//! written inside a template. The template language reserves `#` for itself:
//! looking for special character sequences first would make the meaning of a
//! template depend on which sequences happen to be declared.
//!
//! # References
//!
//! What stands between the braces of a placeholder is a *reference*: a name, then
//! a path of zero or more steps, joined by `.`. A reference that is a name of the
//! vocabulary as a whole is that name, dots included (`#{flm.headings.section}`,
//! the name of a counter). Otherwise the name is the longest name of the
//! vocabulary that the reference begins with, up to a dot, and the rest is the
//! path. The vocabulary states the [`Shape`] of each name, against which the
//! compiler checks each step. The body and the arguments are content, below which
//! there is no step, unless the kind of an argument states another shape
//! ([`FlmArgumentParser::value_reader`]): a comma-separated argument is a list of
//! content (`#{keys.0}`), and a key-value argument a map with the keys that the argument
//! accepts (`#{o.alt}`).
//! In the body of a loop, the loop variable is a name too, whose shape is the shape
//! of the items of the list.
//!
//! # The bracket
//!
//! The bracket of `#[…]{…}` is a substitution argument where the braces hold one
//! reference, without a comma, whose name the vocabulary declares to accept one
//! ([`ExtraPlaceholder::substitution`]). In every other case it holds the name of a
//! [placeholder function](super::function) of the language, and the braces hold a list
//! of references: their text is split at every comma, and the whitespace around each
//! reference is removed. Braces that hold nothing, or whitespace only, give an empty
//! list (`#[f]{}`); in every other list, a reference that is missing before or after a
//! comma is an error. Each reference is resolved and checked as the one of `#{…}` is.
//! What a function returns has the shape [`Shape::Unknown`], so the compiler checks no
//! step below the items of a loop over it.
//!
//! # The conditionals
//!
//! The fourteen conditionals (`\IfProvidedT`, `\IfProvidedF`, `\IfProvidedTF`,
//! `\IfValueT/F/TF`, `\IfNoValueT/F/TF`, `\IfBooleanT/F/TF`, `\ifblank`,
//! `\notblank`) are ordinary macros of the template language that carry a
//! [`Conditional`] as the data of their element ([`ElementSpec::value`]); the
//! expand pass evaluates them at each use and inserts the selected branch. The
//! fourteen conditionals share one element type name ([`CONDITIONAL_ELEMENT`]) and
//! are told apart by that data: one element type with one element value per
//! command, the way the standard features declare a family of related commands (see
//! [elements and aspects](crate::guide::concepts_overview#elements-and-aspects)).
//! [`ConditionalTest`] states what each family tests, for every kind of value.
//!
//! # The loop
//!
//! `\Foreach{variable}{list}[keys]{body}` is a macro of the template language that
//! repeats its body for each item of a list. In the body, and only there, the loop
//! variable is a name to which a reference may refer. The module
//! [`foreach`](super::foreach) describes the loop, and
//! [`CompiledTemplate::foreach`] gives what the compiler reads of it.
//!
//! # What compilation checks
//!
//! Every placeholder is resolved against the definition's
//! [`PlaceholderVocabulary`]: the variable of a loop around it first, in the body
//! of the loop, then a name an expansion hook computes, then `body`, then the named
//! and the numbered arguments. A placeholder that is out of range, refers to
//! nothing, has a path that the shape of its name does not admit, refers to a
//! function that the language does not have, or is misused is reported as
//! `flm.userdefs.bad-placeholder` when the registry is built, and the definition is
//! refused; so is the test `\IfProvidedT/F/TF` of a placeholder that is neither an
//! argument nor the body, such as a placeholder with a function or with a path, and
//! any Error diagnostic of the template parse. A problem of a loop itself is reported as
//! `flm.userdefs.bad-foreach` in the same way. A template's errors are therefore
//! found once, when the registry is built, rather than in each document.
//!
//! A placeholder that is the argument of a command must stand in braces: `\textbf{#1}`, not
//! `\textbf#1`, which is a misused placeholder. In LaTeX, `\textbf#1` gives the command only
//! the first token of the argument. A command that reads no argument, such as those of a
//! formula (`\hat#1`), is not concerned.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use techy::core::constructs::{
    parse_declared_arguments, ConstructParser, ConstructParserResult, Invocation, ParseContext,
};
use techy::core::node::{
    BuildId, CallableData, ContentNodes, NodeBuildError, NodeId, NodeKind, NodeRef, NodeSlice,
    NodeTree, ParsedArgument, ParsedArguments, ParsedSlots,
};
use techy::core::specs::{
    ArgumentSpec, CallableQuery, CallableSpec, CallableSyntax, Package, ProviderError,
    SpecsProvider,
};
use techy::core::token::{CommandOverrides, CommandRule, TokenEdge, TokenKind, TokenRulesOverrides};
use techy::core::{DeriveError, FrameRole, ParsingState, ParsingStateDelta};
use techy::error::{Diagnostic, HookFailed, ParseError, Severity};
use techy::latexlike::{argument_specs_named, InvocationSyntaxData, Mode};
use techy::serialize::SerializableObject;
use techy::source::{Source, SourceSpan, TextContent};

use crate::model::doc::FragmentLayout;
use crate::model::element::{element_value, ElementSpec};
use crate::lang::build::BuiltLang;
use crate::lang::ext::{TemplateCommandRule, TemplateInteriorRules, RestrictedInterior};
use crate::lang::flm::{Flm, FlmCallableType, FlmGroupType};
use crate::lang::mint::{
    is_key_vals_value, mint_packages, ArgDef, ArgStdKind, ArgumentValueReader, ElementDef,
    FlmArgumentParser, MintError, SyntaxDef, TemplateTextCommand,
};
use crate::lang::movable::as_written;
use crate::lang::origin::{FlmDiagnostic, FlmOrigin, FlmSource, FlmSpan};
use crate::lang::parse::{parse_fragment_with_root, ParseOptions, RootParser};
use crate::lang::rewrites::userdefs::diagnostics::{
    BadDefinition, BadPlaceholder, DefinitionProblem, PlaceholderProblem,
};
use crate::lang::rewrites::userdefs::foreach::{
    foreach_declaration, is_foreach, read_foreach, written_variable, Foreach, LoopVariable,
};
use crate::lang::rewrites::userdefs::function::FunctionCall;
use crate::lang::rewrites::userdefs::values::Shape;
use crate::lang::text::{is_blank, is_space};

/// The escape character that introduces a placeholder in a template: `#`.
pub const PLACEHOLDER_ESCAPE: char = '#';

/// The placeholder name that refers to an environment's body: `#{body}`.
pub const BODY_REFERENCE: &str = "body";

/// The name of the template language's techy package (the conditionals and the loop), which
/// is also the owner name of that techy package's element declarations.
pub const TEMPLATE_PACKAGE_NAME: &str = "_userdefs.template";

/// The name of the placeholder provider ([`PlaceholderProvider`]) among the
/// providers of a parsing state.
pub const PLACEHOLDER_PROVIDER_NAME: &str = "_userdefs.placeholder";

/// The element type name of the conditional macros, `flm.userdefs.conditional`;
/// each conditional is one element value carrying its [`Conditional`].
pub const CONDITIONAL_ELEMENT: &str = "flm.userdefs.conditional";

// --- the conditionals ---------------------------------------------------------------

/// What a conditional tests about its first argument, the *test argument*.
///
/// There are four different questions:
///
/// - *provided*: did the use site write this argument, or this body?
/// - *value*: is there a value, the default value of an argument included?
/// - *boolean*: does the value hold, read as a truth value?
/// - *blank*: does the value hold nothing?
///
/// | The value of the placeholder | provided | value | boolean | blank |
/// |---|---|---|---|---|
/// | argument left out, without a default value | no | no | no | yes |
/// | argument left out, with a default value | no | yes | as for a written argument | as for a written argument |
/// | argument written, empty | yes | yes | no | yes |
/// | marker written (`*`) | yes | yes | yes | no |
/// | argument written, with the word `true` | yes | yes | yes | no |
/// | argument written, with the word `false` | yes | yes | no | no |
/// | argument written, with any other content | yes | yes | reported at the use | no |
/// | absent data: `null`, or a missing key | an error | no | no | yes |
/// | `false`, `0` | an error | yes | no | no |
/// | an empty text, list or map | an error | yes | no | yes |
/// | the text `true` | an error | yes | yes | no |
/// | the text `false` | an error | yes | no | no |
/// | any other text | an error | yes | reported at the use | no |
/// | any other truth value, number, list or map | an error | yes | yes | no |
///
/// The value of a comma-separated argument is a list, and that of a key-value argument
/// a map. The tests *value*, *boolean* and *blank* read them, and what a path below them
/// leads to, as data. The test *provided* asks about the whole argument, as for any
/// argument, and is an error for a path below it (`#{o.alt}`).
///
/// Content is *blank* when it is empty or holds only comments. Whitespace is
/// content, and so are groups and commands.
///
/// The test argument of [`Blank`](ConditionalTest::Blank) and
/// [`NotBlank`](ConditionalTest::NotBlank) can be any content. The other tests read a
/// test argument that is a single placeholder, with whitespace and comments around it
/// ignored. For a test argument of another form, [`Value`](ConditionalTest::Value)
/// holds, and [`Provided`](ConditionalTest::Provided),
/// [`NoValue`](ConditionalTest::NoValue) and [`Boolean`](ConditionalTest::Boolean) do
/// not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConditionalTest {
    /// `\IfProvided…`: the use site wrote the argument or the body, even with no
    /// content in it. A default value does not make this test hold.
    ///
    /// A placeholder that is neither an argument nor the body is not written by a use
    /// site. This test of such a placeholder is reported when the template is compiled
    /// (`flm.userdefs.bad-placeholder`).
    Provided,
    /// `\IfNoValue…`: the placeholder has no value.
    NoValue,
    /// `\IfValue…`: the negation of [`NoValue`](ConditionalTest::NoValue).
    Value,
    /// `\IfBoolean…`: the value holds, read as a truth value.
    ///
    /// - An absent value, blank content and an empty text do not hold.
    /// - Content or a text that is the word `true` holds, and one that is the word `false`
    ///   does not. The whitespace and the comments around the word are ignored.
    /// - Any other content or text is reported at the use site
    ///   ([`BadTruthValue`](super::BadTruthValue), `flm.userdefs.bad-truth-value`), and does
    ///   not hold. Use [`NotBlank`](ConditionalTest::NotBlank) to ask whether there is
    ///   something in the value.
    /// - A marker that the use site writes, such as `*`, holds.
    /// - A truth value is itself, a number holds when it is not zero, and a list or a map
    ///   holds when it is not empty.
    Boolean,
    /// `\ifblank`: the test argument, with its placeholders substituted, is blank. The
    /// value of a placeholder is blank when it is absent, when it is blank content, and
    /// when it is an empty text, list or map. A truth value or a number is not blank.
    Blank,
    /// `\notblank`: the negation of [`Blank`](ConditionalTest::Blank).
    NotBlank,
}

/// Which branches a conditional macro takes after its test argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Branches {
    /// One branch, used when the test holds (`…T`).
    True,
    /// One branch, used when the test fails (`…F`).
    False,
    /// Two branches, the first when the test holds, the second when it fails
    /// (`…TF`, `\ifblank`, `\notblank`).
    Both,
}

/// The data of a conditional macro's element: its test and its branches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Conditional {
    /// The test.
    pub test: ConditionalTest,
    /// The branches that follow the test argument.
    pub branches: Branches,
}

impl Conditional {
    /// The fourteen conditionals, each with its macro name.
    pub const ALL: [(&'static str, Conditional); 14] = [
        ("IfNoValueT", Conditional { test: ConditionalTest::NoValue, branches: Branches::True }),
        ("IfNoValueF", Conditional { test: ConditionalTest::NoValue, branches: Branches::False }),
        ("IfNoValueTF", Conditional { test: ConditionalTest::NoValue, branches: Branches::Both }),
        ("IfValueT", Conditional { test: ConditionalTest::Value, branches: Branches::True }),
        ("IfValueF", Conditional { test: ConditionalTest::Value, branches: Branches::False }),
        ("IfValueTF", Conditional { test: ConditionalTest::Value, branches: Branches::Both }),
        ("IfBooleanT", Conditional { test: ConditionalTest::Boolean, branches: Branches::True }),
        ("IfBooleanF", Conditional { test: ConditionalTest::Boolean, branches: Branches::False }),
        ("IfBooleanTF", Conditional { test: ConditionalTest::Boolean, branches: Branches::Both }),
        ("IfProvidedT", Conditional { test: ConditionalTest::Provided, branches: Branches::True }),
        ("IfProvidedF", Conditional { test: ConditionalTest::Provided, branches: Branches::False }),
        ("IfProvidedTF", Conditional { test: ConditionalTest::Provided, branches: Branches::Both }),
        ("ifblank", Conditional { test: ConditionalTest::Blank, branches: Branches::Both }),
        ("notblank", Conditional { test: ConditionalTest::NotBlank, branches: Branches::Both }),
    ];

    /// How many mandatory arguments the macro takes: the test argument plus one
    /// per branch.
    pub fn argument_count(&self) -> usize {
        match self.branches {
            Branches::True | Branches::False => 2,
            Branches::Both => 3,
        }
    }

    /// The index, in the order the arguments are written, of the branch argument
    /// selected when the test's outcome is `holds`; `None` when the macro has no
    /// branch for that outcome.
    pub fn branch_index(&self, holds: bool) -> Option<usize> {
        match (self.branches, holds) {
            (Branches::True, true) | (Branches::False, false) | (Branches::Both, true) => Some(1),
            (Branches::Both, false) => Some(2),
            (Branches::True, false) | (Branches::False, true) => None,
        }
    }
}

/// Whether `node` is ignored around the single placeholder that a test other than
/// `\ifblank` and `\notblank` reads: a blank node ([`is_blank`]: a run of whitespace, or
/// a node that is whitespace, such as `~` and `\ `), or a comment. A template may
/// therefore lay out a conditional readably.
pub(crate) fn is_noise(node: &NodeRef<'_, Flm>) -> bool {
    node.is_comment() || is_blank(node)
}

/// The one node of the run `nodes`, whitespace and comments around it aside
/// ([`is_noise`]); `None` when the run holds no node or several.
pub(crate) fn single_node<'t>(nodes: NodeSlice<'t, Flm>) -> Option<NodeRef<'t, Flm>> {
    let mut significant = nodes.iter().filter(|child| !is_noise(child));
    let first = significant.next()?;
    significant.next().is_none().then_some(first)
}

/// The one node of the test argument of the conditional node `node` ([`single_node`]).
pub(crate) fn single_test_node<'t>(node: &NodeRef<'t, Flm>) -> Option<NodeRef<'t, Flm>> {
    single_node(node.argument_content_nodes(0)?)
}

/// Whether `node` is a placeholder.
pub(super) fn is_placeholder(node: &NodeRef<'_, Flm>) -> bool {
    node.callable_type() == Some(FlmCallableType::Placeholder)
}

// --- placeholder references ------------------------------------------------------------

/// What the name of a placeholder's reference refers to, decided when the template
/// is compiled.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PlaceholderTarget {
    /// The argument at this index (in the order the arguments are written, counting
    /// from zero), for numbered and named placeholders alike, the argument number
    /// offset applied.
    Argument(usize),
    /// The environment's body.
    Body,
    /// A name whose value an expansion hook or a feature computes.
    Extra(String),
    /// The variable of the loop `\Foreach` around the placeholder that has this name.
    /// The loop gives it its value, so [placeholder bindings](super::PlaceholderBindings)
    /// are never asked for it.
    LoopVariable(String),
}

/// One reference of a compiled template: the one that a placeholder `#{…}` holds, or one of
/// those that a placeholder gives to a function ([`FunctionCall`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceholderRef {
    /// The reference as written, without the `#`, the braces and any bracket (`1`, `body`,
    /// `title`, `author.0.name`).
    pub written: String,
    /// What the name of the reference refers to.
    pub target: PlaceholderTarget,
    /// The path below the name, one entry per step (`0`, `name`); empty for a
    /// reference that is a name alone. The value of the placeholder is what the
    /// path leads to in the value of [`target`](PlaceholderRef::target).
    pub path: Vec<String>,
    /// Whether a substitution argument (`#[…]{…}`) was written; its nodes are the
    /// placeholder node's first argument, and
    /// [`CompiledTemplate::substitution_text`] gives their text. `false` for a reference
    /// given to a function.
    pub substitution: bool,
}

/// What a placeholder node of a template holds.
#[derive(Debug, Clone)]
enum PlaceholderContent {
    Reference(PlaceholderRef),
    Call(FunctionCall),
}

impl PlaceholderContent {
    /// The references that the placeholder holds, in the order in which it writes them.
    fn references(&self) -> &[PlaceholderRef] {
        match self {
            PlaceholderContent::Reference(reference) => std::slice::from_ref(reference),
            PlaceholderContent::Call(call) => &call.references,
        }
    }
}

/// What a placeholder node writes, before any reference is resolved
/// ([`PlaceholderVocabulary::read`]).
pub(super) enum WrittenPlaceholder {
    /// One reference, and whether a substitution argument is written.
    Reference { written: String, substitution: bool },
    /// The name of a function, and the references that it is given.
    Function { name: String, references: Vec<String> },
}

impl WrittenPlaceholder {
    /// The form in which a problem of the whole placeholder names it
    /// ([`BadPlaceholder::reference`]).
    fn form(&self) -> String {
        match self {
            WrittenPlaceholder::Reference { written, .. } => written.clone(),
            WrittenPlaceholder::Function { name, references } => {
                format!("[{name}]{{{}}}", references.join(", "))
            }
        }
    }
}

/// The substitution argument of a placeholder node (`#[…]{…}`), when one is
/// written: the nodes between the brackets.
pub(crate) fn substitution_of<'t>(node: &NodeRef<'t, Flm>) -> Option<NodeSlice<'t, Flm>> {
    let provided = node
        .arguments()
        .and_then(|arguments| arguments.get(0))
        .is_some_and(ParsedArgument::is_provided);
    if provided {
        node.argument_content_nodes(0)
    } else {
        None
    }
}

/// The source text of the run `nodes`, with the whitespace around it removed; an empty
/// text for an empty run.
pub(super) fn source_text_of(nodes: &NodeSlice<'_, Flm>) -> String {
    nodes.source_text().map(|text| text.trim().to_string()).unwrap_or_default()
}

/// The text of a substitution argument's nodes ([`substitution_of`]): their
/// source text, with the whitespace around it removed; an empty text for an
/// empty argument (`#[]{name}`). [`ExtraValues`](super::ExtraValues) keys a
/// value by this text, and [`CompiledTemplate::substitution_text`] gives it for
/// each placeholder of a template, so that the text a hook reads from a template
/// is the key the bindings match on.
pub(crate) fn substitution_text_of(nodes: &NodeSlice<'_, Flm>) -> String {
    source_text_of(nodes)
}

/// A placeholder name whose value an expansion hook or a feature computes.
/// Such names are tried before the body and the arguments when a placeholder is resolved; see
/// [`PlaceholderBindings`](super::PlaceholderBindings).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtraPlaceholder {
    /// The name, as written between the braces of `#{name}`.
    pub name: String,
    /// Whether the name accepts a substitution argument (`#[…]{name}`).
    pub substitution: bool,
    /// What is known of the values of the name.
    pub shape: Shape,
}

/// What the reference of a placeholder resolves to
/// ([`PlaceholderVocabulary::resolve`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedReference {
    /// What the name of the reference refers to.
    pub target: PlaceholderTarget,
    /// The path below the name, one entry per step; empty for a reference that is
    /// a name alone.
    pub path: Vec<String>,
    /// The shape of the values that the whole reference leads to: the shape of
    /// the name where the path is empty.
    pub shape: Shape,
}

/// One name of a vocabulary, as a reference finds it.
struct FoundName {
    /// The name, as the reference writes it.
    name: String,
    target: PlaceholderTarget,
    /// Whether the name accepts a substitution argument.
    substitution: bool,
    shape: Shape,
}

impl FoundName {
    /// A name that accepts no substitution argument.
    fn new(name: &str, target: PlaceholderTarget, shape: Shape) -> FoundName {
        FoundName { name: name.to_string(), target, substitution: false, shape }
    }
}

/// What a template may refer to: the declared arguments (by number and, where a
/// name is declared, by name), the body, and the names whose values an
/// expansion hook or a feature computes.
///
/// The vocabulary states a [`Shape`] for each name. The body has the shape
/// [`Shape::Content`]; so has an argument, unless [`shapes`](PlaceholderVocabulary::shapes())
/// gives it another; and a computed name has the shape that its entry states, content
/// unless another is given
/// ([`extra_with_shape`](PlaceholderVocabulary::extra_with_shape)).
///
/// [`Definition::vocabulary`](super::Definition::vocabulary) builds a user
/// definition's vocabulary.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlaceholderVocabulary {
    /// The number of declared arguments.
    pub arity: usize,
    /// The declared name of each argument, by index (`None` for an argument
    /// declared without a name).
    pub names: Vec<Option<String>>,
    /// The shape of the values of each argument, by index. An argument past the end of the
    /// list is content.
    pub shapes: Vec<Shape>,
    /// Whether `#{body}` is available (an environment).
    pub body: bool,
    /// The names whose values an expansion hook or a feature computes.
    pub extras: Vec<ExtraPlaceholder>,
    /// What a reference may be, as the message about a reference that begins with no
    /// name of the vocabulary says it (`a path into a declared metadata field`); `None`
    /// for a message that does not say it. It changes nothing else.
    pub accepted: Option<String>,
}

impl PlaceholderVocabulary {
    /// A vocabulary of `arity` arguments without names, with no body and no
    /// computed names.
    pub fn new(arity: usize) -> PlaceholderVocabulary {
        PlaceholderVocabulary { arity, names: vec![None; arity], ..PlaceholderVocabulary::default() }
    }

    /// Builder: sets the argument names, by index (`None` for an argument without a
    /// name).
    pub fn names(mut self, names: Vec<Option<String>>) -> PlaceholderVocabulary {
        self.names = names;
        self
    }

    /// Builder: sets the shapes of the values of the arguments, by index.
    pub fn shapes(mut self, shapes: Vec<Shape>) -> PlaceholderVocabulary {
        self.shapes = shapes;
        self
    }

    /// Builder: `#{body}` is available.
    pub fn with_body(mut self) -> PlaceholderVocabulary {
        self.body = true;
        self
    }

    /// Builder: adds a name whose content an expansion hook computes; it accepts a
    /// substitution argument when `substitution` is `true`. The shape of the name
    /// is [`Shape::Content`].
    pub fn extra(self, name: impl Into<String>, substitution: bool) -> PlaceholderVocabulary {
        self.extra_with_shape(name, substitution, Shape::Content)
    }

    /// Builder: adds a name whose values a feature computes, as
    /// [`extra`](PlaceholderVocabulary::extra) does, with the shape `shape`.
    pub fn extra_with_shape(
        mut self,
        name: impl Into<String>,
        substitution: bool,
        shape: Shape,
    ) -> PlaceholderVocabulary {
        self.extras.push(ExtraPlaceholder { name: name.into(), substitution, shape });
        self
    }

    /// Builder: sets what a reference may be, as the message about a reference that
    /// begins with no name of the vocabulary says it ([`accepted`](PlaceholderVocabulary#structfield.accepted)).
    ///
    /// ```
    /// use flm_core::lang::rewrites::userdefs::{PlaceholderProblem, PlaceholderVocabulary};
    ///
    /// let vocabulary = PlaceholderVocabulary::new(0).extra("title", false).accepting("a metadata field");
    /// let problem = vocabulary.resolve("titel", 0).unwrap_err();
    /// assert_eq!(problem, PlaceholderProblem::NotInSet { set: "a metadata field".into() });
    /// ```
    pub fn accepting(mut self, described: impl Into<String>) -> PlaceholderVocabulary {
        self.accepted = Some(described.into());
        self
    }

    /// The index of the argument declared with the name `name`, if any.
    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|declared| declared.as_deref() == Some(name))
    }

    /// Resolves the reference written as `written`, under the definition's argument number
    /// offset `offset`.
    ///
    /// The name of the reference is `written` as a whole where the vocabulary has
    /// that name, and otherwise the longest name of the vocabulary that `written`
    /// begins with, up to a dot. The rest is the path, whose steps are checked one by
    /// one against the shape of the name.
    ///
    /// A name is looked up in a fixed order: a computed name, then `body`, then a
    /// declared argument name, then a number. The number `n` (`#n`)
    /// refers to the argument at index `n - 1 + offset`; a declared name is not
    /// affected by the offset, which applies only to what is written as a number.
    ///
    /// # Errors
    ///
    /// The [`PlaceholderProblem`] that says what is wrong with the placeholder: it
    /// is out of range, begins with no name of the vocabulary, has a path with a step
    /// that the shape of its name does not admit, or refers to a body the definition does
    /// not have.
    pub fn resolve(&self, written: &str, offset: usize) -> Result<ResolvedReference, PlaceholderProblem> {
        self.resolve_in(written, offset, &[])
    }

    /// Resolves a reference as [`resolve`](PlaceholderVocabulary::resolve) does, in the body
    /// of the loops whose variables are `variables`, the outermost loop first: each is a name,
    /// looked up before the names of the vocabulary, the innermost loop first.
    pub(super) fn resolve_in(
        &self,
        written: &str,
        offset: usize,
        variables: &[LoopVariable],
    ) -> Result<ResolvedReference, PlaceholderProblem> {
        let (found, path) =
            self.split(written, offset, variables)?.ok_or_else(|| self.unknown_name())?;
        let mut shape = found.shape;
        for (index, step) in path.iter().enumerate() {
            shape = shape.step(step).ok_or_else(|| PlaceholderProblem::InvalidStep {
                name: found.name.clone(),
                admitted: path[..index].to_vec(),
                step: step.clone(),
            })?;
        }
        Ok(ResolvedReference { target: found.target, path, shape })
    }

    /// Reads what the placeholder node `node` writes, in the body of the loops whose
    /// variables are `variables` (see [the bracket](self#the-bracket)).
    pub(super) fn read(
        &self,
        node: &NodeRef<'_, Flm>,
        offset: usize,
        variables: &[LoopVariable],
    ) -> WrittenPlaceholder {
        let written = node.name().unwrap_or("").to_string();
        let Some(bracket) = substitution_of(node) else {
            return WrittenPlaceholder::Reference { written, substitution: false };
        };
        let accepts_substitution = !written.contains(',')
            && matches!(self.split(&written, offset, variables), Ok(Some((found, _))) if found.substitution);
        if accepts_substitution {
            return WrittenPlaceholder::Reference { written, substitution: true };
        }
        let references = if written.is_empty() {
            Vec::new()
        } else {
            written.split(',').map(|reference| reference.trim_matches(is_space).to_string()).collect()
        };
        WrittenPlaceholder::Function { name: source_text_of(&bracket), references }
    }

    /// The name of the reference `written`, with the steps after it: `written` as a whole
    /// where it is a name, else the longest name that it begins with. `None` when it begins
    /// with no name.
    fn split(
        &self,
        written: &str,
        offset: usize,
        variables: &[LoopVariable],
    ) -> Result<Option<(FoundName, Vec<String>)>, PlaceholderProblem> {
        match self.find_name(written, offset, variables)? {
            Some(found) => Ok(Some((found, Vec::new()))),
            None => Ok(self.find_longest_name(written, offset, variables)),
        }
    }

    /// Whether the vocabulary has the name `name`.
    pub(super) fn has_name(&self, name: &str, offset: usize) -> bool {
        matches!(self.find_name(name, offset, &[]), Ok(Some(_)))
    }

    /// Looks up `name` as a whole (see [`resolve_in`](PlaceholderVocabulary::resolve_in)
    /// for the order): `None` when there is no such name, and the problem
    /// of a number out of range or of a body that the definition does not have.
    fn find_name(
        &self,
        name: &str,
        offset: usize,
        variables: &[LoopVariable],
    ) -> Result<Option<FoundName>, PlaceholderProblem> {
        if let Some(variable) = variables.iter().rev().find(|variable| variable.name == name) {
            let target = PlaceholderTarget::LoopVariable(name.to_string());
            return Ok(Some(FoundName::new(name, target, variable.shape.clone())));
        }
        if let Some(extra) = self.extras.iter().find(|extra| extra.name == name) {
            return Ok(Some(FoundName {
                name: name.to_string(),
                target: PlaceholderTarget::Extra(name.to_string()),
                substitution: extra.substitution,
                shape: extra.shape.clone(),
            }));
        }
        if name == BODY_REFERENCE {
            if !self.body {
                return Err(PlaceholderProblem::NoBody);
            }
            return Ok(Some(FoundName::new(name, PlaceholderTarget::Body, Shape::Content)));
        }
        if let Some(index) = self.index_of(name) {
            return Ok(Some(self.argument(name, index)));
        }
        if !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_digit()) {
            // The arity a numbered reference is measured against is what the
            // offset leaves referable, which is what the diagnostic reports.
            let referable = self.arity.saturating_sub(offset);
            let out_of_range = || PlaceholderProblem::OutOfRange { arity: referable };
            let number: usize = name.parse().map_err(|_| out_of_range())?;
            if number < 1 || number > referable {
                return Err(out_of_range());
            }
            return Ok(Some(self.argument(name, number - 1 + offset)));
        }
        Ok(None)
    }

    /// The argument at `index`, to which a reference refers by the name or the number `name`.
    fn argument(&self, name: &str, index: usize) -> FoundName {
        let shape = self.shapes.get(index).cloned().unwrap_or_default();
        FoundName::new(name, PlaceholderTarget::Argument(index), shape)
    }

    /// The longest name ([`find_name`](PlaceholderVocabulary::find_name)) that `written`
    /// begins with, up to one of its dots, with the steps written after that dot: the path.
    fn find_longest_name(
        &self,
        written: &str,
        offset: usize,
        variables: &[LoopVariable],
    ) -> Option<(FoundName, Vec<String>)> {
        written.rmatch_indices('.').find_map(|(dot, _)| {
            let found = self.find_name(&written[..dot], offset, variables).ok().flatten()?;
            Some((found, written[dot + 1..].split('.').map(str::to_string).collect()))
        })
    }

    /// The problem of a reference that begins with no name of the vocabulary.
    fn unknown_name(&self) -> PlaceholderProblem {
        match &self.accepted {
            Some(described) => PlaceholderProblem::NotInSet { set: described.clone() },
            None => PlaceholderProblem::UnknownName,
        }
    }
}

// --- the placeholder spec and its parser -----------------------------------------------

/// Turns a failure to build a node into the error that aborts the parse,
/// separating a hook failure from an implementation error as techy does (the
/// language layer's verbatim parsers do the same).
pub(super) fn staging_error(
    cx: &ParseContext<'_, '_, Flm>,
    error: NodeBuildError,
    span: FlmSpan,
) -> ParseError<FlmOrigin> {
    match error {
        NodeBuildError::ExtMintFailed { detail } => {
            ParseError::new(HookFailed::new(detail, None), span)
        }
        other => cx.implementation_error(other, span),
    }
}

/// The specification of the `#` placeholder command: two declared arguments,
/// the optional substitution argument `[…]` and the mandatory placeholder name
/// `{…}` (a single character is read as a braced group, as for any mandatory
/// argument, which is how `#1` is read). The placeholder's own invocation parser
/// ([`PlaceholderParser`]) parses them, and also handles the `##` escape and the
/// raw-name form inside verbatim content.
pub struct PlaceholderSpec {
    arguments: Vec<Arc<ArgumentSpec<Flm>>>,
}

impl PlaceholderSpec {
    /// The specification.
    ///
    /// # Panics
    ///
    /// If the argument codes, which are constants of this module, fail to parse.
    /// No document input can reach this panic.
    pub fn new() -> PlaceholderSpec {
        let codes = [("o", "substitution"), ("m", "reference")];
        let specs = argument_specs_named::<Flm, _, _, _>(codes)
            .expect("the placeholder argument codes are constants of this module");
        PlaceholderSpec { arguments: specs }
    }
}

impl Default for PlaceholderSpec {
    fn default() -> PlaceholderSpec {
        PlaceholderSpec::new()
    }
}

impl fmt::Debug for PlaceholderSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlaceholderSpec").finish()
    }
}

// The template language is never serialized in build step 1 (a compiled template
// is a build-time value); the serialization work package may give these types a
// codec.
impl SerializableObject<Flm> for PlaceholderSpec {}

impl CallableSpec<Flm> for PlaceholderSpec {
    fn arguments(&self) -> &[Arc<ArgumentSpec<Flm>>] {
        &self.arguments
    }

    // `false`, although a placeholder has a name: where a command reads an argument without
    // braces, techy then reads the whole placeholder as this argument, with the parser of the
    // placeholder, and `placeholders_without_braces` reports it as written.
    fn requires_content(&self) -> bool {
        false
    }

    fn make_invocation_parser<'a>(
        &'a self,
        invocation: Invocation<'a, Flm>,
    ) -> Result<Box<dyn ConstructParser<Flm, Output = BuildId> + 'a>, ParseError<FlmOrigin>> {
        Ok(Box::new(PlaceholderParser { invocation }))
    }

    fn stack_frame_title(&self, role: FrameRole, name: &str) -> String {
        match role {
            FrameRole::Argument { index } => {
                format!("argument {} of placeholder beginning ‘{}’", index + 1, name)
            }
            _ => format!("placeholder beginning ‘{name}’"),
        }
    }
}

/// The change of parsing state under which `#` is an ordinary character: the
/// command rules without the placeholder escape. The parser reads the escape
/// again as a character under this state, to place itself right after the `#`
/// before it parses the bracketed forms.
fn without_placeholder_escape(state: &ParsingState<Flm>) -> ParsingStateDelta<Flm> {
    let commands: Vec<Arc<CommandRule>> = state
        .rules()
        .command_rules()
        .iter()
        .filter(|rule| rule.escape_char != PLACEHOLDER_ESCAPE)
        .cloned()
        .collect();
    ParsingStateDelta::new().rules(TokenRulesOverrides {
        commands: CommandOverrides { enabled: Some(true), rules: Some(commands) },
        ..TokenRulesOverrides::default()
    })
}

/// The placeholder name of a parsed name argument, read from the nodes already
/// built: the characters of its content when the content is text, else the
/// source text the content nodes cover; surrounding whitespace removed.
fn staged_reference_text(
    cx: &ParseContext<'_, '_, Flm>,
    children: &[BuildId],
    argument: &ParsedArgument<Flm>,
) -> String {
    let Some(region) = &argument.region else {
        return String::new();
    };
    let Some((range, content)) = region.staged() else {
        return String::new();
    };
    let staged = cx.staged_nodes();
    let ids: Vec<BuildId> = match content {
        ContentNodes::InRegion(inner) => children
            .get(range.start as usize..range.end as usize)
            .and_then(|region| region.get(inner.start as usize..inner.end as usize))
            .map(<[BuildId]>::to_vec)
            .unwrap_or_default(),
        ContentNodes::InChildrenOf(parent, inner) => staged
            .get(*parent)
            .and_then(|view| view.children().get(inner.start as usize..inner.end as usize))
            .map(<[BuildId]>::to_vec)
            .unwrap_or_default(),
    };
    let mut text = String::new();
    let mut all_text = true;
    for id in &ids {
        match staged.get(*id) {
            Some(view) => match view.kind() {
                NodeKind::Chars { content } => text.push_str(content.resolve(view.span().source())),
                _ => {
                    all_text = false;
                    break;
                }
            },
            None => {
                all_text = false;
                break;
            }
        }
    }
    if !all_text {
        text.clear();
        if let (Some(first), Some(last)) = (ids.first(), ids.last()) {
            if let (Some(first), Some(last)) = (staged.get(*first), staged.get(*last)) {
                let source = first.span().source();
                if Arc::ptr_eq(source, last.span().source()) {
                    let range = first.span().start()..last.span().end();
                    if let Some(covered) = source.content().get(range) {
                        text.push_str(covered);
                    }
                }
            }
        }
    }
    text.trim_matches(is_space).to_string()
}

/// Builds a placeholder node: a command of the placeholder type, named after
/// the placeholder name, with the given argument records and children (the
/// regions of the bracketed forms; none for the bare forms), under the current
/// parsing state.
fn stage_placeholder(
    cx: &mut ParseContext<'_, '_, Flm>,
    invocation: &Invocation<'_, Flm>,
    reference: &str,
    arguments: ParsedArguments<Flm>,
    children: Vec<BuildId>,
    span: FlmSpan,
) -> ConstructParserResult<Flm, BuildId> {
    let data = CallableData {
        callable_type: FlmCallableType::Placeholder,
        name: reference.into(),
        spec: Arc::clone(invocation.spec),
        arguments,
        slots: ParsedSlots::empty(),
        // Recorded as specials syntax although the token was a `#`-escaped
        // command: a placeholder never survives into a document tree, so its
        // spelling is never re-emitted (a recomposition of a *template* tree
        // would print the reference without its `#`; nothing recomposes one).
        invocation_syntax: InvocationSyntaxData::Specials,
    };
    let state = Arc::clone(&cx.state);
    cx.stage_node(NodeKind::callable(data), span.clone(), state, children)
        .map_err(|error| staging_error(cx, error, span))
}

/// The invocation parser of [`PlaceholderSpec`]. The parser's main loop hands it
/// a command token written with the `#` escape, whose name is the one character
/// after the escape: a digit is the placeholder name itself; `#` is the escape
/// for a literal `#`; `{` and `[` start the bracketed forms, read again from the
/// `#` with the specification's declared arguments (or, inside verbatim content,
/// as a raw name); any other character is a placeholder name that the compiler
/// will refuse.
pub struct PlaceholderParser<'a> {
    invocation: Invocation<'a, Flm>,
}

impl PlaceholderParser<'_> {
    /// `##`: a text node holding one `#`.
    fn stage_escape(
        &self,
        cx: &mut ParseContext<'_, '_, Flm>,
        span: FlmSpan,
    ) -> ConstructParserResult<Flm, BuildId> {
        let kind = NodeKind::chars(TextContent::from(String::from(PLACEHOLDER_ESCAPE)));
        let state = Arc::clone(&cx.state);
        cx.stage_node(kind, span.clone(), state, Vec::new())
            .map_err(|error| staging_error(cx, error, span))
    }

    /// `#{name}` and `#[…]{name}` where groups are recognized: moves to right after
    /// the `#` and parses the declared arguments.
    fn parse_bracketed(
        &self,
        cx: &mut ParseContext<'_, '_, Flm>,
    ) -> ConstructParserResult<Flm, BuildId> {
        let token = self.invocation.token;
        cx.tokens.move_to(token, TokenEdge::Start);
        let plain = cx.derive_state(&without_placeholder_escape(&cx.state))?;
        let Some(escape) = cx.probe_token(&plain)? else {
            let here = cx.here();
            return Err(cx.implementation_error(
                "the placeholder escape could not be re-read as a character",
                here,
            ));
        };
        match cx.tokens.token_kind(&escape) {
            TokenKind::Char(c) if c == PLACEHOLDER_ESCAPE => {}
            other => {
                let span = cx.tokens.source_span_of(&escape);
                return Err(cx.implementation_error(
                    format!("expected the placeholder escape, found a {} token", other.as_str()),
                    span,
                ));
            }
        }
        let start = cx.tokens.position_at(&escape, TokenEdge::Start);
        let name = cx.tokens.source_span_of(&escape);
        cx.tokens.move_to(&escape, TokenEdge::EndPastPostSpace);
        let (children, arguments) = parse_declared_arguments(cx, self.invocation.spec, &name)?;
        let reference = arguments
            .get(1)
            .map(|argument| staged_reference_text(cx, &children, argument))
            .unwrap_or_default();
        let end = cx.tokens.position_here();
        let span = cx.source_span_within(&start, &end)?;
        stage_placeholder(
            cx,
            &self.invocation,
            &reference,
            ParsedArguments::from(arguments),
            children,
            span,
        )
    }

    /// `#{name}` where groups are not recognized (verbatim content): the name is
    /// read as raw characters up to the closing brace.
    fn parse_raw_name(
        &self,
        cx: &mut ParseContext<'_, '_, Flm>,
    ) -> ConstructParserResult<Flm, BuildId> {
        let token = self.invocation.token;
        let state = Arc::clone(&cx.state);
        let start = cx.tokens.position_at(token, TokenEdge::Start);
        let mut name = String::new();
        let end = loop {
            let Some(next) = cx.probe_token(&state)? else {
                break cx.tokens.position_here();
            };
            let closes = match cx.tokens.token_kind(&next) {
                TokenKind::Char('}') => true,
                TokenKind::GroupClose { delim } => delim == "}",
                TokenKind::Char(c) => {
                    name.push(c);
                    cx.tokens.move_to(&next, TokenEdge::EndPastPostSpace);
                    continue;
                }
                _ => break cx.tokens.position_here(),
            };
            if closes {
                let end = cx.tokens.position_at(&next, TokenEdge::EndPastPostSpace);
                cx.tokens.move_to(&next, TokenEdge::EndPastPostSpace);
                break end;
            }
            break cx.tokens.position_here();
        };
        let span = cx.source_span_within(&start, &end)?;
        stage_placeholder(
            cx,
            &self.invocation,
            name.trim_matches(is_space),
            ParsedArguments::empty(),
            Vec::new(),
            span,
        )
    }
}

impl fmt::Debug for PlaceholderParser<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlaceholderParser").field("invocation", &self.invocation).finish()
    }
}

impl ConstructParser<Flm> for PlaceholderParser<'_> {
    type Output = BuildId;

    fn parse(
        &mut self,
        cx: &mut ParseContext<'_, '_, Flm>,
    ) -> ConstructParserResult<Flm, (BuildId, Option<Box<ParsingStateDelta<Flm>>>)> {
        let token = self.invocation.token;
        let name: String = match cx.tokens.token_kind(token) {
            TokenKind::Command { name, .. } => name.to_string(),
            other => {
                let span = cx.tokens.source_span_of(token);
                return Err(cx.implementation_error(
                    format!("a placeholder was dispatched from a {} token", other.as_str()),
                    span,
                ));
            }
        };
        let span = cx.tokens.source_span_of(token);
        let id = if name.chars().all(|c| c == PLACEHOLDER_ESCAPE) && !name.is_empty() {
            self.stage_escape(cx, span)?
        } else if (name == "{" || name == "[") && cx.state.rules().groups_enabled() {
            self.parse_bracketed(cx)?
        } else if name == "{" {
            self.parse_raw_name(cx)?
        } else {
            stage_placeholder(
                cx,
                &self.invocation,
                &name,
                ParsedArguments::empty(),
                Vec::new(),
                span,
            )?
        };
        Ok((id, None))
    }
}

// --- the placeholder provider ------------------------------------------------------------

// The placeholder is spelled as a command escape rather than as a specials
// because the restricted-interior policy gates the specials scan as a whole: a
// specials-shaped placeholder would make every feature's specials visible inside
// a template's verbatim content, whereas the policy lists command escapes
// individually.

/// The provider, among those of a parsing state, of the placeholder
/// specification. It returns the specification for every command written with
/// the `#` escape (as a macro) and for nothing else, so that the template's own
/// escape reaches the placeholder parser while the commands written with `\` are
/// looked up, unchanged, in the packages below it.
pub struct PlaceholderProvider {
    spec: Arc<dyn CallableSpec<Flm>>,
}

impl PlaceholderProvider {
    /// The provider, over a new [`PlaceholderSpec`].
    ///
    /// # Panics
    ///
    /// For the same reason as [`PlaceholderSpec::new`]: if the argument codes, which
    /// are constants of this module, fail to parse. No document input can reach
    /// this panic.
    pub fn new() -> PlaceholderProvider {
        PlaceholderProvider { spec: Arc::new(PlaceholderSpec::new()) }
    }

    /// The specification that every placeholder node records.
    pub fn spec(&self) -> &Arc<dyn CallableSpec<Flm>> {
        &self.spec
    }
}

impl Default for PlaceholderProvider {
    fn default() -> PlaceholderProvider {
        PlaceholderProvider::new()
    }
}

impl fmt::Debug for PlaceholderProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlaceholderProvider").finish()
    }
}

impl SerializableObject<Flm> for PlaceholderProvider {}

impl SpecsProvider<Flm> for PlaceholderProvider {
    fn name(&self) -> &str {
        PLACEHOLDER_PROVIDER_NAME
    }

    fn retrieve_spec(
        &self,
        query: &CallableQuery<'_, Flm>,
        _state: &ParsingState<Flm>,
    ) -> Result<Option<Arc<dyn CallableSpec<Flm>>>, ProviderError> {
        let placeholder_escape = matches!(
            query.syntax,
            CallableSyntax::Command { escape_char } if escape_char == PLACEHOLDER_ESCAPE
        );
        if query.callable_type == FlmCallableType::Macro && placeholder_escape {
            Ok(Some(Arc::clone(&self.spec)))
        } else {
            Ok(None)
        }
    }
}

// --- the template language ------------------------------------------------------------

/// The element declarations of the template language's package: the
/// conditionals, each a macro with mandatory arguments carrying its element, and
/// the loop `\Foreach`, available in both parsing modes, since a template is read in the mode of
/// the definition it belongs to.
fn template_declarations() -> Vec<ElementDef> {
    let mut defs = Vec::with_capacity(Conditional::ALL.len() + 1);
    for (name, conditional) in Conditional::ALL {
        let element = Arc::new(
            ElementSpec::new(CONDITIONAL_ELEMENT)
                .docs(format!("the conditional `\\{name}` of the template language"))
                .with_value(Arc::new(conditional)),
        );
        let args = vec![ArgDef::new(ArgStdKind::Mandatory); conditional.argument_count()];
        defs.push(
            ElementDef::new(TEMPLATE_PACKAGE_NAME, [name], SyntaxDef::Macro { args }, element)
                .modes([Mode::Text, Mode::Math]),
        );
    }
    defs.push(foreach_declaration());
    defs
}

/// The template language over a built language: the techy package of the
/// conditionals and of the loop, built from their element declarations like every other techy
/// package a parse uses ([minting](crate::lang::mint)), and the placeholder
/// provider.
///
/// One value serves every template compiled against the same built language: the
/// `userdefs` feature builds one for all its definitions, and the other features
/// that compile templates of their own use one in the same way.
pub struct TemplateLanguage {
    package: Arc<Package<Flm>>,
    provider: Arc<PlaceholderProvider>,
}

impl TemplateLanguage {
    /// The template language over `lang`: the techy package of the conditionals
    /// and of the loop, and the placeholder provider.
    ///
    /// # Errors
    ///
    /// The minting errors of the template language's own declarations. Those
    /// declarations are constants of this module, so no error is expected; they are
    /// returned rather than causing a panic, and the compilers report them as
    /// `flm.userdefs.bad-definition` diagnostics ([`minting_diagnostics`]).
    pub fn new(lang: &BuiltLang) -> Result<TemplateLanguage, Vec<MintError>> {
        let defs = template_declarations();
        let minted = mint_packages(&defs, &[], &[], &[], &BTreeSet::new(), &[], lang.structural());
        if !minted.errors.is_empty() {
            return Err(minted.errors);
        }
        let Some(package) = minted.packages.into_iter().next() else {
            return Err(Vec::new());
        };
        Ok(TemplateLanguage { package, provider: Arc::new(PlaceholderProvider::new()) })
    }

    /// The techy package of the conditionals and of the loop.
    pub fn package(&self) -> &Arc<Package<Flm>> {
        &self.package
    }

    /// The placeholder provider.
    pub fn provider(&self) -> &Arc<PlaceholderProvider> {
        &self.provider
    }

    /// The parsing state in which a template of the parsing mode `mode` is parsed:
    /// the built language's initial parsing state, with the `#` escape added to the
    /// command rules, the `Template` restricted-interior policy
    /// ([`RestrictedInterior::Template`]) keeping that escape enabled inside
    /// characters-only groups and verbatim content, the two providers (the techy
    /// package of the conditionals and the placeholder provider) added innermost, and the
    /// mode set.
    ///
    /// # Errors
    ///
    /// techy's [`DeriveError`] when the state cannot be derived, for example when a
    /// provider cannot be added.
    #[allow(clippy::result_large_err)]
    pub fn state(
        &self,
        lang: &BuiltLang,
        mode: Mode,
    ) -> Result<Arc<ParsingState<Flm>>, DeriveError<Flm>> {
        let base = lang.initial_state();
        let mut commands: Vec<Arc<CommandRule>> = base.rules().command_rules().to_vec();
        commands.push(Arc::new(CommandRule {
            escape_char: PLACEHOLDER_ESCAPE,
            name_chars: String::new(),
        }));
        let rules = TokenRulesOverrides {
            commands: CommandOverrides { enabled: Some(true), rules: Some(commands) },
            ..TokenRulesOverrides::default()
        };
        let policy = RestrictedInterior::Template(TemplateInteriorRules {
            commands: vec![TemplateCommandRule {
                escape_char: PLACEHOLDER_ESCAPE,
                name_chars: String::new(),
            }],
            specials: false,
        });
        let ext = lang.initial_state().ext().clone().with_restricted_interior(policy);
        let package: Arc<dyn SpecsProvider<Flm>> = self.package.clone();
        let provider: Arc<dyn SpecsProvider<Flm>> = self.provider.clone();
        let delta = ParsingStateDelta::new()
            .rules(rules)
            .ext(ext)
            .push_provider(package)
            .push_provider(provider)
            .mode(mode);
        lang.derive_state(&delta)
    }
}

impl fmt::Debug for TemplateLanguage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TemplateLanguage").field("package", &self.package.name()).finish()
    }
}

// --- compilation ------------------------------------------------------------------------

/// What to compile: one template text for one parsing mode, against a
/// vocabulary, on behalf of a definition. [`compile_template`] and
/// [`compile_template_with`] take it.
#[derive(Debug, Clone)]
pub struct TemplateSpec<'a> {
    /// The template text.
    pub text: &'a str,
    /// The parsing mode the template is compiled for (its nodes are parsed in that
    /// mode).
    pub mode: Mode,
    /// What the template may refer to.
    pub vocabulary: &'a PlaceholderVocabulary,
    /// The definition's argument number offset: `#1` is the argument at this
    /// index (`0` for a definition that declares none).
    pub offset: usize,
    /// The definition's name as an author writes it (`\foo`), for diagnostics.
    pub definition: &'a str,
    /// The description of the sources created for each use (`expansion of \foo`):
    /// the label of those sources, through which every expanded node can be traced
    /// to the expansion.
    pub label: &'a str,
    /// What the compiled source is called, without the mode (`template of \foo`,
    /// `default value of #1 of \foo`). The compiled source's label is this text with
    /// the mode appended (`template of \foo (text mode)`), so that every diagnostic
    /// raised while the template is parsed identifies the definition.
    pub origin_label: &'a str,
    /// Whether the text is a user definition's own: its template, or the default
    /// value of one of its arguments. The compiled source's origin is then
    /// [`FlmOrigin::definition`] rather than [`FlmOrigin::synthetic`], which marks it
    /// as text that the caller configured for the document.
    pub user_definition: bool,
}

/// A template compiled once, to be copied onto a new source at each use: the
/// text, the source it was parsed from, the tree, and the checked placeholders
/// and loops by node. Every text node of the tree holds its own text, so a copy of a node
/// onto another source carries its text with it.
pub struct CompiledTemplate {
    text: String,
    source: Arc<FlmSource>,
    tree: Arc<NodeTree<Flm>>,
    mode: Mode,
    definition: String,
    label: String,
    placeholders: BTreeMap<NodeId, PlaceholderContent>,
    loops: BTreeMap<NodeId, Foreach>,
    diagnostics: Vec<FlmDiagnostic>,
    text_command: Option<Arc<TemplateTextCommand>>,
    standard_state: Arc<ParsingState<Flm>>,
    argument: Option<Arc<dyn FlmArgumentParser>>,
}

impl CompiledTemplate {
    /// The template text, which is also the content of every source created for a
    /// use.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The source the template was parsed from: every node of
    /// [`tree`](CompiledTemplate::tree) has its position in it.
    pub fn source(&self) -> &Arc<FlmSource> {
        &self.source
    }

    /// The compiled tree.
    pub fn tree(&self) -> &Arc<NodeTree<Flm>> {
        &self.tree
    }

    /// The parsing mode the template was compiled for.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// The command that holds a text which the template writes in a formula, in the
    /// language for which the template is compiled
    /// ([`BuiltLang::template_text_command`]).
    pub(crate) fn text_command(&self) -> Option<&TemplateTextCommand> {
        self.text_command.as_deref()
    }

    /// The standard state of the parse of the template
    /// ([`ParseOptions::standard_state`]): the template state in text mode.
    pub(crate) fn standard_state(&self) -> &Arc<ParsingState<Flm>> {
        &self.standard_state
    }

    /// This template, whose tree holds one node with one argument, as the default value of an
    /// argument of the kind `kind`.
    pub(super) fn of_argument(self, kind: Arc<dyn FlmArgumentParser>) -> CompiledTemplate {
        CompiledTemplate { argument: Some(kind), ..self }
    }

    /// The reader of the value of this template, if it is the default value of an argument
    /// whose value is not content. The tree of the template then holds one node, whose one
    /// argument is the default value as a use writes it.
    pub(crate) fn value_reader(&self) -> Option<&dyn ArgumentValueReader> {
        self.argument.as_ref()?.value_reader()
    }

    /// The definition's name as an author writes it (`\foo`).
    pub fn definition(&self) -> &str {
        &self.definition
    }

    /// The description of the sources created for each use.
    pub fn label(&self) -> &str {
        &self.label
    }

    /// The reference of the placeholder at `node`; `None` when the node is no placeholder of
    /// this template, and for a placeholder with a function
    /// ([`function_call`](CompiledTemplate::function_call)).
    pub fn placeholder(&self, node: NodeId) -> Option<&PlaceholderRef> {
        match self.placeholders.get(&node)? {
            PlaceholderContent::Reference(reference) => Some(reference),
            PlaceholderContent::Call(_) => None,
        }
    }

    /// The function that the placeholder at `node` applies, with its references; `None` for
    /// every other node.
    pub fn function_call(&self, node: NodeId) -> Option<&FunctionCall> {
        match self.placeholders.get(&node)? {
            PlaceholderContent::Reference(_) => None,
            PlaceholderContent::Call(call) => Some(call),
        }
    }

    /// The references that the placeholder at `node` holds: one, or those that it gives to a
    /// function, in order; empty when the node is no placeholder of this template.
    pub(crate) fn references_at(&self, node: NodeId) -> &[PlaceholderRef] {
        self.placeholders.get(&node).map_or(&[], PlaceholderContent::references)
    }

    /// The loop at `node`, if that node is a `\Foreach`.
    pub fn foreach(&self, node: NodeId) -> Option<&Foreach> {
        self.loops.get(&node)
    }

    /// The reference of every placeholder, with its node, in the tree's storage order. A
    /// placeholder with a function gives each reference that it writes, in order, all with
    /// the node of the placeholder. The placeholders of a loop are among them: its list,
    /// those of its join texts, and those of its body, where one may refer to a [loop
    /// variable](PlaceholderTarget::LoopVariable).
    pub fn placeholders(&self) -> impl Iterator<Item = (NodeId, &PlaceholderRef)> + '_ {
        self.placeholders
            .iter()
            .flat_map(|(id, content)| content.references().iter().map(move |reference| (*id, reference)))
    }

    /// The text of the substitution argument written on the placeholder at
    /// `node` (`#[…]{name}`): the source text between the brackets, with the
    /// whitespace around it removed. `#[ \lvert ]{DelimLeft}` gives `\lvert`, and
    /// `#[]{DelimLeft}` an empty text. `None` when `node` is not a placeholder of
    /// this template, or when the placeholder carries no substitution argument
    /// (`#{DelimLeft}`, or `#[f]{DelimLeft}` with the name of a function).
    ///
    /// This text, with the placeholder's name, is the key under which
    /// [`ExtraValues`](super::ExtraValues) holds the value of an extra
    /// placeholder: an expansion hook lists the placeholders of a template
    /// ([`placeholders`](CompiledTemplate::placeholders)) and fills a value for
    /// each name and text it finds.
    pub fn substitution_text(&self, node: NodeId) -> Option<String> {
        self.placeholder(node).filter(|reference| reference.substitution)?;
        let content = substitution_of(&self.tree.get(node)?)?;
        Some(substitution_text_of(&content))
    }

    /// The diagnostics of the template parse that are not errors.
    pub fn diagnostics(&self) -> &[FlmDiagnostic] {
        &self.diagnostics
    }
}

impl fmt::Debug for CompiledTemplate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CompiledTemplate")
            .field("text", &self.text)
            .field("mode", &self.mode)
            .field("definition", &self.definition)
            .field("placeholders", &self.placeholders)
            .field("loops", &self.loops)
            .finish()
    }
}

/// The empty position at the start of `source`: where a problem with the
/// definition as a whole is reported.
fn source_start(source: &Arc<FlmSource>) -> FlmSpan {
    SourceSpan::new(source, 0..0)
}

/// The diagnostics that report a template language that could not be built
/// ([`TemplateLanguage::new`]): one `flm.userdefs.bad-definition` per minting
/// error, or one when `errors` is empty, each at the start of an empty source
/// labeled `declaration of <definition>`, where `definition` is the definition's
/// name as an author writes it. A feature that compiles templates of its own
/// reports a failure to build the template language with it.
pub fn minting_diagnostics(definition: &str, errors: &[MintError]) -> Vec<FlmDiagnostic> {
    let origin = FlmOrigin::synthetic(format!("declaration of {definition}"));
    let source: Arc<FlmSource> = Arc::new(Source::new(String::new()).with_origin(origin));
    let errors = if errors.is_empty() {
        vec![String::from("its declarations produced no package and reported no error")]
    } else {
        errors.iter().map(ToString::to_string).collect()
    };
    errors
        .into_iter()
        .map(|detail| {
            Diagnostic::error(
                BadDefinition::new(definition, DefinitionProblem::Minting { detail }),
                source_start(&source),
            )
        })
        .collect()
}

/// Compiles one template against `lang`, over a template language built for this
/// call alone; [`compile_template_with`] shares one template language across
/// many templates.
///
/// On success, the compiled template keeps the diagnostics of the compilation
/// that are not errors ([`CompiledTemplate::diagnostics`]).
///
/// # Errors
///
/// Every diagnostic of the compilation, when any of them is an Error: the
/// template parse's Error diagnostics, the placeholder problems
/// (`flm.userdefs.bad-placeholder`), the problems of the loops
/// (`flm.userdefs.bad-foreach`), and `flm.userdefs.bad-definition` with the
/// problem [`ParseFailed`](super::DefinitionProblem::ParseFailed) when the parse
/// returns no tree. The template cannot be used then. When the template language
/// cannot be built, the result holds that failure ([`minting_diagnostics`]).
pub fn compile_template(
    spec: &TemplateSpec<'_>,
    lang: &BuiltLang,
) -> Result<CompiledTemplate, Vec<FlmDiagnostic>> {
    let language = TemplateLanguage::new(lang)
        .map_err(|errors| minting_diagnostics(spec.definition, &errors))?;
    compile_template_with(spec, lang, &language)
}

/// The lowercase name of a parsing mode (`text`, `math`), for the label of a
/// template's compiled source.
fn mode_name(mode: Mode) -> String {
    format!("{mode:?}").to_ascii_lowercase()
}

/// [`compile_template`] over a template language that is already built. The
/// compiled source is labeled `<origin_label> (<mode> mode)` and has no
/// canonical path, so every diagnostic raised in it identifies the definition;
/// its origin marks it as a user definition's text where
/// [`TemplateSpec::user_definition`] asks for it.
///
/// The template is parsed from the template state in its mode
/// ([`TemplateLanguage::state`]). The standard state of the parse
/// ([`ParseOptions::standard_state`]) is the template state in text mode: an
/// argument or a body that declares
/// [`FlmEvent::StandardState`](crate::lang::FlmEvent::StandardState) restores
/// it, so that a placeholder written there is still a placeholder. In a template for
/// math mode, the argument of `\text` is read with the mode and the tokenizer rules of
/// this state ([`FlmEvent::ExitMathContext`](crate::lang::FlmEvent::ExitMathContext)).
///
/// # Errors
///
/// The same as [`compile_template`], except the failure to build the template
/// language.
pub fn compile_template_with(
    spec: &TemplateSpec<'_>,
    lang: &BuiltLang,
    language: &TemplateLanguage,
) -> Result<CompiledTemplate, Vec<FlmDiagnostic>> {
    compile_with_root(spec, lang, language, None)
}

/// [`compile_template_with`], with `root` as the parser of the top level of the text where it
/// is given.
pub(super) fn compile_with_root(
    spec: &TemplateSpec<'_>,
    lang: &BuiltLang,
    language: &TemplateLanguage,
    root: Option<&mut RootParser<'_>>,
) -> Result<CompiledTemplate, Vec<FlmDiagnostic>> {
    let label = format!("{} ({} mode)", spec.origin_label, mode_name(spec.mode));
    let origin =
        if spec.user_definition { FlmOrigin::definition(label) } else { FlmOrigin::synthetic(label) };
    let source: Arc<FlmSource> = Arc::new(Source::new(spec.text.to_string()).with_origin(origin));
    let failed = |detail: String| {
        vec![Diagnostic::error(
            BadDefinition::new(spec.definition, DefinitionProblem::ParseFailed { detail }),
            source_start(&source),
        )]
    };
    let state = language.state(lang, spec.mode).map_err(|error| failed(error.to_string()))?;
    // The standard state of the parse is the template state in text mode, so
    // that a region that restores the standard state keeps the placeholders.
    let standard = match spec.mode {
        Mode::Text => Arc::clone(&state),
        _ => language.state(lang, Mode::Text).map_err(|error| failed(error.to_string()))?,
    };
    let options = ParseOptions { standard_state: Some(Arc::clone(&standard)), ..ParseOptions::default() };
    // The layout is immaterial: nothing block-related exists at parse (session
    // 03 Q2), and only the fragment's tree and diagnostics are kept.
    let fragment = parse_fragment_with_root(
        lang,
        Arc::clone(&source),
        FragmentLayout::default(),
        &options,
        state,
        root,
    )
    .map_err(|error| failed(error.to_string()))?;

    let mut diagnostics: Vec<FlmDiagnostic> = fragment.diags().iter().cloned().collect();
    // Every text payload owned: a copy onto another source carries its text.
    let tree = fragment.tree().materialize();

    let CheckedReferences { placeholders, forms, loops } =
        check_references(spec, lang, &tree, &mut diagnostics);
    diagnostics.extend(provided_tests_of_other_names(spec.definition, &tree, &placeholders));
    diagnostics.extend(placeholders_without_braces(spec.definition, &tree, &forms));

    if diagnostics.iter().any(|diagnostic| diagnostic.severity() == Severity::Error) {
        return Err(diagnostics);
    }
    Ok(CompiledTemplate {
        text: spec.text.to_string(),
        source,
        tree: Arc::new(tree),
        mode: spec.mode,
        definition: spec.definition.to_string(),
        label: spec.label.to_string(),
        placeholders,
        loops,
        diagnostics,
        text_command: lang.template_text_command().cloned(),
        standard_state: standard,
        argument: None,
    })
}

/// The placeholders and the loops of a template, by node.
#[derive(Default)]
struct CheckedReferences {
    /// The placeholders without a problem.
    placeholders: BTreeMap<NodeId, PlaceholderContent>,
    /// The form of every placeholder ([`WrittenPlaceholder::form`]).
    forms: BTreeMap<NodeId, String>,
    loops: BTreeMap<NodeId, Foreach>,
}

/// Resolves every placeholder of `tree`, the tree of the template `spec`, against the
/// vocabulary, the variables of the loops around it and the functions of `lang`, and reads
/// every loop. The problems go to `diagnostics`.
fn check_references(
    spec: &TemplateSpec<'_>,
    lang: &BuiltLang,
    tree: &NodeTree<Flm>,
    diagnostics: &mut Vec<FlmDiagnostic>,
) -> CheckedReferences {
    let mut checked = CheckedReferences::default();
    let written_variables: BTreeSet<String> =
        tree.root().descendants().filter(is_foreach).filter_map(|node| written_variable(&node)).collect();
    // The variables available in the body of each loop, by each node of the body. The
    // descendants come in document order, so a loop is read before its body.
    let mut bodies: BTreeMap<NodeId, Arc<[LoopVariable]>> = BTreeMap::new();
    for node in tree.root().descendants() {
        let is_loop = is_foreach(&node);
        if !is_loop && !is_placeholder(&node) {
            continue;
        }
        let variables: Arc<[LoopVariable]> = std::iter::successors(Some(node), NodeRef::parent)
            .find_map(|ancestor| bodies.get(&ancestor.id()).cloned())
            .unwrap_or_default();
        if is_loop {
            let read =
                read_foreach(&node, spec.definition, spec.vocabulary, spec.offset, &variables, diagnostics);
            let in_body: Arc<[LoopVariable]> = variables.iter().cloned().chain([read.variable]).collect();
            for child in read.body.iter().flat_map(NodeSlice::iter) {
                bodies.insert(child.id(), Arc::clone(&in_body));
            }
            if let Some(foreach) = read.foreach {
                checked.loops.insert(node.id(), foreach);
            }
            continue;
        }
        let mut report = |written: String, problem: PlaceholderProblem| {
            let condition = BadPlaceholder::new(spec.definition, written, problem);
            diagnostics.push(Diagnostic::error(condition, node.span().clone()));
        };
        let mut resolve = |written: String, substitution: bool| {
            match spec.vocabulary.resolve_in(&written, spec.offset, &variables) {
                Ok(ResolvedReference { target, path, shape: _ }) => {
                    Some(PlaceholderRef { written, target, path, substitution })
                }
                Err(problem) => {
                    let problem = outside_loop(&written, &written_variables, problem);
                    report(written, problem);
                    None
                }
            }
        };
        let read = spec.vocabulary.read(&node, spec.offset, &variables);
        let form = read.form();
        checked.forms.insert(node.id(), form.clone());
        let content = match read {
            WrittenPlaceholder::Reference { written, substitution } => {
                resolve(written, substitution).map(PlaceholderContent::Reference)
            }
            WrittenPlaceholder::Function { name, references } => {
                let missing = references.iter().any(String::is_empty);
                // Every reference is resolved, so that each one with a problem is reported.
                let resolved: Vec<Option<PlaceholderRef>> = references
                    .into_iter()
                    .map(|reference| if reference.is_empty() { None } else { resolve(reference, false) })
                    .collect();
                if missing {
                    report(form.clone(), PlaceholderProblem::MissingReference);
                }
                match lang.placeholder_function(&name) {
                    Some(function) => resolved.into_iter().collect::<Option<Vec<_>>>().map(|references| {
                        let function = Arc::clone(function);
                        PlaceholderContent::Call(FunctionCall { written: form, function, references })
                    }),
                    None => {
                        report(form, PlaceholderProblem::UnknownFunction { function: name });
                        None
                    }
                }
            }
        };
        if let Some(content) = content {
            checked.placeholders.insert(node.id(), content);
        }
    }
    checked
}

/// The problem to report for the reference `written`, which has the problem `problem`:
/// [`PlaceholderProblem::OutsideLoop`] for an unknown name that is one of `variables`, the
/// loop variables of the template, and `problem` itself otherwise.
fn outside_loop(
    written: &str,
    variables: &BTreeSet<String>,
    problem: PlaceholderProblem,
) -> PlaceholderProblem {
    let name = written.split('.').next().unwrap_or(written);
    match problem {
        PlaceholderProblem::UnknownName | PlaceholderProblem::NotInSet { .. } if variables.contains(name) => {
            PlaceholderProblem::OutsideLoop { variable: name.to_string() }
        }
        problem => problem,
    }
}

/// The diagnostics of the conditionals `\IfProvidedT/F/TF` of the template `tree` that test
/// a placeholder that is neither an argument nor the body, such as a path below an argument.
/// `definition` is the name of the definition as an author writes it, and `placeholders` holds
/// the resolved placeholders of `tree`.
fn provided_tests_of_other_names(
    definition: &str,
    tree: &NodeTree<Flm>,
    placeholders: &BTreeMap<NodeId, PlaceholderContent>,
) -> Vec<FlmDiagnostic> {
    let problem_of = |node: NodeRef<'_, Flm>| {
        element_value::<Conditional>(&node)
            .filter(|conditional| conditional.test == ConditionalTest::Provided)?;
        let tested = single_test_node(&node)?;
        let written = match placeholders.get(&tested.id())? {
            PlaceholderContent::Reference(PlaceholderRef {
                target: PlaceholderTarget::Argument(_) | PlaceholderTarget::Body,
                path,
                ..
            }) if path.is_empty() => return None,
            PlaceholderContent::Reference(reference) => &reference.written,
            PlaceholderContent::Call(call) => &call.written,
        };
        let conditional = format!("\\{}", node.name().unwrap_or(""));
        let problem = PlaceholderProblem::NotAnArgument { conditional };
        let condition = BadPlaceholder::new(definition, written.clone(), problem);
        Some(Diagnostic::error(condition, tested.span().clone()))
    };
    tree.root().descendants().filter_map(problem_of).collect()
}

/// The diagnostics of the placeholders of the template `tree`, and of its escapes `##`, that
/// are the argument of a command without standing in braces, such as the one of `\textbf#1`.
/// The value of an embellishment (`\name_#1`) is such an argument. The value of a key
/// (`[alt=#1]`) is not one: it stands between the delimiters of the list. `definition` is
/// the name of the definition as an author writes it, and `forms` holds the form of each
/// placeholder of `tree` ([`WrittenPlaceholder::form`]).
fn placeholders_without_braces(
    definition: &str,
    tree: &NodeTree<Flm>,
    forms: &BTreeMap<NodeId, String>,
) -> Vec<FlmDiagnostic> {
    let problem_of = |command: &NodeRef<'_, Flm>, node: NodeRef<'_, Flm>| {
        // The escape `##` is no placeholder and has no form.
        let reference = forms.get(&node.id()).cloned().unwrap_or_else(|| String::from(PLACEHOLDER_ESCAPE));
        let problem = PlaceholderProblem::MissingBraces {
            placeholder: node.span_content().to_string(),
            command: as_written(command),
        };
        Diagnostic::error(BadPlaceholder::new(definition, reference, problem), node.span().clone())
    };
    let mut found = Vec::new();
    // The arguments of a placeholder are the parts of its own notation.
    let commands = tree
        .root()
        .descendants()
        .filter(|node| node.is_callable() && !is_placeholder(node) && !is_key_vals_value(node));
    for command in commands {
        for index in 0..command.arguments().map_or(0, ParsedArguments::len) {
            found.extend(
                (arguments_without_braces(&command, index).into_iter())
                    .filter(|node| is_placeholder(node) || is_placeholder_escape(node))
                    .map(|node| problem_of(&command, node)),
            );
        }
    }
    found
}

/// The nodes that the argument at `index` of `command` reads without braces, each as one
/// expression: the content of an argument that is one node outside a group, as the `x` of
/// `\emph x`, and the value of each embellishment that is written in this way.
fn arguments_without_braces<'t>(command: &NodeRef<'t, Flm>, index: usize) -> Vec<NodeRef<'t, Flm>> {
    // The content of an argument without delimiters stands in the command itself or in the
    // opaque wrapper that a reader adds. The group of a list has no class; its delimiters are
    // written.
    let is_opaque_wrapper = |node: &NodeRef<'t, Flm>| node.group_type() == Some(FlmGroupType::OpaqueWrapper);
    // The group of an embellishment, which a reader adds: it has no class.
    let is_embellishment = |node: &NodeRef<'t, Flm>| node.is_group() && node.group_type().is_none();
    let region = command.arguments().and_then(|arguments| arguments.get(index)?.region.as_ref());
    let is_outside_group = region.is_some_and(|region| {
        let parent = region.content_parent();
        parent == command.id() || command.tree().get(parent).is_some_and(|node| is_opaque_wrapper(&node))
    });
    let Some(content) = command.argument_content_nodes(index).filter(|_| is_outside_group) else {
        return Vec::new();
    };
    let is_single = content.len() == 1;
    (content.iter())
        .filter_map(|node| if is_embellishment(&node) { node.children().last() } else { is_single.then_some(node) })
        .collect()
}

/// Whether `node`, a node of a template, is the escape `##`.
fn is_placeholder_escape(node: &NodeRef<'_, Flm>) -> bool {
    let escape = PLACEHOLDER_ESCAPE;
    node.chars().is_some_and(|chars| chars.chars().eq([escape]))
        && node.span_content().chars().eq([escape, escape])
}

/// Compiles one text in each of several parsing modes and keeps it in the modes
/// where it compiles: the rule that every text read in more than one mode
/// follows.
///
/// A text is parsed in the mode where it is substituted, so the same text gives
/// one compilation per mode, and it may parse in one mode and not in another:
/// `\bigl (` parses in a formula and not in running text. The rule: the text is
/// kept in each mode where it compiles; a mode where it does not compile is no
/// problem of the text, and a use there that needs it is reported at the use;
/// only when the text compiles in **none** of `modes` are the failures reported.
/// Over a single mode this is simple: the text compiles there, or its failures
/// are reported.
///
/// `compile` performs the compilation in one mode: it returns what the text
/// compiled to, or `None` when it did not compile, and pushes the compilation's
/// diagnostics onto the vector it is handed (its errors when it fails, its
/// warnings when it succeeds).
///
/// Returns the compilations kept, each with its mode, in the order of `modes`,
/// and the diagnostics to report: those of the modes that compiled, or, when
/// none did, those of every mode. A user definition's text declared for both
/// modes follows this rule ([`compile_with`](super::compile_with)); an extension
/// that compiles texts of its own for the modes its templates are read in calls
/// this with [`compile_template_with`] as `compile`.
pub fn compile_in_modes<T>(
    modes: impl IntoIterator<Item = Mode>,
    mut compile: impl FnMut(Mode, &mut Vec<FlmDiagnostic>) -> Option<T>,
) -> (Vec<(Mode, T)>, Vec<FlmDiagnostic>) {
    let mut kept = Vec::new();
    let mut kept_diagnostics = Vec::new();
    let mut failed_diagnostics = Vec::new();
    for mode in modes {
        let mut found = Vec::new();
        match compile(mode, &mut found) {
            Some(compiled) => {
                kept.push((mode, compiled));
                kept_diagnostics.extend(found);
            }
            None => failed_diagnostics.extend(found),
        }
    }
    if kept.is_empty() {
        (kept, failed_diagnostics)
    } else {
        (kept, kept_diagnostics)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::build::{build_language, LangInputs};
    use crate::lang::rewrites::userdefs::function::PlaceholderFunction;
    use crate::lang::rewrites::userdefs::values::{position_of, StatedShape, TemplateValue};

    /// What the name of the reference `written` refers to in `vocabulary`.
    fn target(
        vocabulary: &PlaceholderVocabulary,
        written: &str,
        offset: usize,
    ) -> Result<PlaceholderTarget, PlaceholderProblem> {
        vocabulary.resolve(written, offset).map(|reference| reference.target)
    }

    /// The name and the path that the reference `written` splits into in
    /// `vocabulary`, where it refers to a computed name.
    fn split(vocabulary: &PlaceholderVocabulary, written: &str) -> Option<(String, Vec<String>)> {
        match vocabulary.resolve(written, 0) {
            Ok(ResolvedReference { target: PlaceholderTarget::Extra(name), path, .. }) => Some((name, path)),
            _ => None,
        }
    }

    /// A list of maps whose key `name` holds content.
    #[derive(Debug)]
    struct Authors;

    impl StatedShape for Authors {
        fn step(&self, step: &str) -> Option<Shape> {
            position_of(step).and_then(|_| self.items())
        }

        fn items(&self) -> Option<Shape> {
            Some(Shape::stated(Author))
        }
    }

    /// One map of [`Authors`].
    #[derive(Debug)]
    struct Author;

    impl StatedShape for Author {
        fn step(&self, step: &str) -> Option<Shape> {
            (step == "name").then_some(Shape::Content)
        }

        fn items(&self) -> Option<Shape> {
            None
        }
    }

    #[test]
    fn a_conditional_selects_the_branch_its_test_answers() {
        let tf = Conditional { test: ConditionalTest::Value, branches: Branches::Both };
        assert_eq!(tf.branch_index(true), Some(1));
        assert_eq!(tf.branch_index(false), Some(2));
        let t = Conditional { test: ConditionalTest::Value, branches: Branches::True };
        assert_eq!(t.branch_index(false), None);
        assert_eq!(t.argument_count(), 2);
    }

    #[test]
    fn the_vocabulary_resolves_a_number_under_the_offset() {
        let vocabulary = PlaceholderVocabulary::new(3);
        assert_eq!(target(&vocabulary, "1", 1), Ok(PlaceholderTarget::Argument(1)));
        assert_eq!(target(&vocabulary, "2", 1), Ok(PlaceholderTarget::Argument(2)));
        // The offset shortens the range a number may take, and the diagnostic
        // reports what is left referable, not the declared count.
        assert_eq!(
            target(&vocabulary, "3", 1),
            Err(PlaceholderProblem::OutOfRange { arity: 2 })
        );
        assert_eq!(
            target(&vocabulary, "0", 0),
            Err(PlaceholderProblem::OutOfRange { arity: 3 })
        );
    }

    #[test]
    fn a_named_reference_ignores_the_offset() {
        let vocabulary =
            PlaceholderVocabulary::new(2).names(vec![Some(String::from("a")), Some("b".into())]);
        assert_eq!(target(&vocabulary, "a", 1), Ok(PlaceholderTarget::Argument(0)));
        assert_eq!(target(&vocabulary, "1", 1), Ok(PlaceholderTarget::Argument(1)));
    }

    #[test]
    fn the_vocabulary_answers_a_hook_name_before_an_argument_name() {
        let vocabulary = PlaceholderVocabulary::new(1)
            .names(vec![Some(String::from("x"))])
            .extra("x", true);
        assert_eq!(
            target(&vocabulary, "x", 0),
            Ok(PlaceholderTarget::Extra(String::from("x")))
        );
    }

    #[test]
    fn the_vocabulary_reports_an_unknown_name_and_a_missing_body() {
        let vocabulary = PlaceholderVocabulary::new(0);
        assert_eq!(target(&vocabulary, "nope", 0), Err(PlaceholderProblem::UnknownName));
        assert_eq!(target(&vocabulary, BODY_REFERENCE, 0), Err(PlaceholderProblem::NoBody));
    }

    #[test]
    fn a_reference_splits_after_the_longest_name() {
        let vocabulary = PlaceholderVocabulary::new(0)
            .extra_with_shape("a", false, Shape::Unknown)
            .extra_with_shape("a.b", false, Shape::Unknown);
        let split = |written| split(&vocabulary, written);
        assert_eq!(split("a.b.c.d"), Some(("a.b".into(), vec!["c".into(), "d".into()])));
        assert_eq!(split("a.c.b"), Some(("a".into(), vec!["c".into(), "b".into()])));
        // A name ends at a dot: `a.bc` does not begin with the name `a.b`.
        assert_eq!(split("a.bc"), Some(("a".into(), vec!["bc".into()])));
    }

    #[test]
    fn a_name_with_dots_is_one_name() {
        let vocabulary = PlaceholderVocabulary::new(0).extra("flm.headings.section", true);
        assert_eq!(split(&vocabulary, "flm.headings.section"), Some(("flm.headings.section".into(), vec![])));
    }

    #[test]
    fn a_path_that_the_shape_does_not_admit_is_refused() {
        let vocabulary = PlaceholderVocabulary::new(1)
            .names(vec![Some("title".into())])
            .with_body()
            .extra_with_shape("author", false, Shape::stated(Authors));
        assert_eq!(split(&vocabulary, "author.0.name"), Some(("author".into(), vec!["0".into(), "name".into()])));
        // Below content, a key the map does not have, a step that is not a position.
        let rows: [(&str, &str, &[&str], &str); 7] = [
            ("title.x", "title", &[], "x"),
            ("1.x", "1", &[], "x"),
            ("body.x", "body", &[], "x"),
            ("author.0.name.x.y", "author", &["0", "name"], "x"),
            ("author.0.email", "author", &["0"], "email"),
            ("author.first", "author", &[], "first"),
            ("author.+1", "author", &[], "+1"),
        ];
        for (written, name, admitted, step) in rows {
            let problem = PlaceholderProblem::InvalidStep {
                name: name.into(),
                admitted: admitted.iter().map(|step| step.to_string()).collect(),
                step: step.into(),
            };
            assert_eq!(vocabulary.resolve(written, 0), Err(problem), "{written}");
        }
    }

    #[test]
    fn a_reference_given_to_a_function_is_checked() {
        let mut inputs = LangInputs::new();
        let function = PlaceholderFunction::new("t", "my-f.1", "", |_| Ok(TemplateValue::Absent));
        inputs.placeholder_functions.push(function);
        let lang = build_language(inputs);
        let vocabulary = PlaceholderVocabulary::new(1).extra_with_shape("author", false, Shape::stated(Authors));
        let compile = |text| {
            let spec = TemplateSpec {
                text,
                mode: Mode::Text,
                vocabulary: &vocabulary,
                offset: 0,
                definition: "\\foo",
                label: "",
                origin_label: "",
                user_definition: false,
            };
            compile_template(&spec, &lang)
        };

        let template = compile("\\Foreach{a}{#{author}}{#[my-f.1]{ a.name , 1 }#[my-f.1]{}}").expect("it compiles");
        let references = template.placeholders().map(|(_, reference)| reference.written.as_str());
        assert_eq!(references.collect::<Vec<_>>(), ["author", "a.name", "1"]);

        let refused = compile("\\Foreach{a}{#{author}}{#[my-f.1]{a.name, a.email}}").expect_err("no key `email`");
        let problem =
            PlaceholderProblem::InvalidStep { name: "a".into(), admitted: Vec::new(), step: "email".into() };
        let problems: Vec<_> = refused.iter().filter_map(|found| found.data().downcast_ref::<BadPlaceholder>()).collect();
        assert_eq!(problems, [&BadPlaceholder::new("\\foo", "a.email", problem)]);
    }

    #[test]
    fn nothing_is_checked_below_an_unknown_shape() {
        let vocabulary = PlaceholderVocabulary::new(0).extra_with_shape("result", false, Shape::Unknown);
        let reference = vocabulary.resolve("result.x.0.y", 0).expect("a path below an unknown shape");
        assert_eq!(reference.path, ["x", "0", "y"]);
        assert_eq!(reference.shape, Shape::Unknown);
    }
}
