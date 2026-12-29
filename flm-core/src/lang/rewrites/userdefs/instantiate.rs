//! The instantiation of a compiled template at one use site of a definition:
//! the **substitution pass**, then the **re-sourcing pass**.
//!
//! Instantiating a compiled template at a use site takes two passes over the
//! template's tree. Each pass builds a new tree, and both are driven by techy's
//! restage driver (a traversal that builds a new tree as it goes):
//!
//! 1. The substitution pass (`Substitute`) replaces every placeholder node by
//!    the value that the placeholder bindings ([`PlaceholderBindings`]) give
//!    it, every conditional by the branch its test selects, and every loop
//!    `\Foreach` by its items (see [loops](#loops)). A placeholder's value is
//!    one of: the use site's already parsed argument or body nodes, copied with
//!    their own positions in the document and never parsed again; a default
//!    value's compiled tree, instantiated in place; the finished content of a
//!    tree an expansion hook built, run through this pass so that no
//!    placeholder node remains in it; the placeholder's own substitution
//!    argument, copied; the content written for a [value of any
//!    type](PlaceholderValue::Data), after the path of the placeholder is
//!    followed in it; what a [function](#functions) returned; what the path of
//!    the placeholder leads to in an [argument that is a list or a
//!    map](#arguments-that-are-lists-or-maps); the [entries](#entries-of-a-list) that
//!    its value gives to an argument that is a list; or nothing, for an argument
//!    without a value. Every other node is copied, and the driver
//!    rebuilds the records of the template's commands (techy's record of which
//!    children form each argument and the body) around children that were
//!    multiplied or removed.
//! 2. The re-sourcing pass (`Resource`) copies every node whose position points
//!    into the compiled template, or into a default value's compiled tree, onto
//!    a new source created for this use: a source with the template's text that
//!    records the use site's position as the place where it was created. Each
//!    copied node keeps its byte range in that text. Every expanded node can
//!    therefore be traced both to its position in the template and to the use
//!    site, and two uses of one definition are told apart. The nodes of a
//!    compiled template have held their own text since compilation, so a copy
//!    carries its text with it; the use site's nodes, inserted by the first
//!    pass, keep their positions. This pass copies each node exactly once, so
//!    the records of every command are rebuilt unchanged from what techy's
//!    driver returns.
//!
//! The [expand pass](super::expand) then runs the result through itself, one
//! level deeper: substitute, then expand. The function [`instantiate`] runs the
//! two passes, for the expand pass, for the other callers inside the library and
//! for a feature outside it, so that every caller gets the same result for the
//! same template and bindings.
//!
//! # Arguments that are lists or maps
//!
//! The kind of an argument can state that its value is not content
//! ([`value_reader`](crate::lang::mint::value_reader)). The substitution pass then reads the
//! argument with the reader of the kind, each time a placeholder refers to it. It reads the
//! default value of such an argument in the same way, once in each use: it first instantiates
//! the default value, both passes included, and then reads the argument that the result holds.
//! The value is written, tested and looped over as a value that a function returns is.
//!
//! # Entries of a list
//!
//! An argument of a command that is read as a list (a key-value argument, a comma-separated
//! argument, or the value of a key that is one of them) can receive a whole list or map. Where
//! one of its entries consists of one placeholder, whitespace and comments aside, the entries that
//! the value of this placeholder gives take the place of this entry: `\ref{#{keys}, sec:b}` refers
//! to each label of the list `keys`, and then to `sec:b`. The type of the value alone decides,
//! whether an argument, a function or the bindings give it. A [written
//! form](PlaceholderBindings::written_form) that the bindings have for the value is not used.
//!
//! - **A list gives one entry for each item.** An item gives what the same value gives alone in an
//!   entry, except for an item that is itself a list or a map, which is reported.
//! - **A map gives one entry for each key**: the key alone for the value `true`, and `key={value}`
//!   for any other value; an absent value gives none. A comma-separated argument, which has no
//!   keys, accepts no map.
//! - **Any other value gives one entry.** Content gives its nodes, copied as at any placeholder. A
//!   text, a number and a truth value give their characters. A comma in either separates nothing.
//! - **Where a value holds nothing, there is no entry.** An absent value, and a text or content
//!   that is empty or holds whitespace and comments only, is left out, as the parser leaves out an
//!   entry in which nothing is written: where the use does not write the argument `more`,
//!   `\ref{sec:a, #{more}}` refers to `sec:a`.
//! - **The construct that receives the entry declares its value.** The value of a key has the
//!   parsing state, the layout and the other marks that this construct declares for this key, as
//!   if the entry were written in the template. A value that is itself a list or a map is accepted
//!   where the construct declares a list for the key. Every other item or value that is itself a
//!   list or a map is reported ([`UnwritableValue`]).
//! - **The plain form becomes the list form** for a list or a map: where an argument with a [plain
//!   form](crate::lang::mint::ArgStdKind::KeyVals::plain_form) holds one placeholder alone
//!   (`\item[#{o}]`), the argument is recorded as a list with the entries of the value. A value of
//!   another type is the content of the plain form. Without an entry, the argument is what it is
//!   when it is written empty (`\item[]`). Braces around the placeholder keep the plain form.
//!
//! The groups of the entries, their keys and their values have the position of the placeholder.
//!
//! # Loops
//!
//! In a use, the value of the list of a loop ([`Foreach`]) decides the items: a list
//! gives its items, an absent value gives none, and any other value gives one item,
//! itself (a map is one item). For each item, the body is instantiated with the loop
//! variable bound to this item. The join texts are instantiated between the items that
//! remain, after the flag `skip_blank` has left out each item whose instance holds
//! nothing, or comments only.
//!
//! The flag judges what the body writes, not the value of the item. A written form that
//! the bindings give ([`PlaceholderBindings::written_form`]) is content, also for a value
//! for which `\ifblank` answers blank (an empty text, list or map), so the body `#{a}` keeps
//! such an item. A body that tests the item, `\notblank{#{a}}{#{a}}{}`, leaves it out.
//!
//! An item keeps its place in the value to which the list refers: in
//! `\Foreach{a}{#{author}}{#{a.name}}`, the placeholder in the item at position 1
//! designates the value at the path `1.name` below the target `author`, and the bindings
//! are asked for its written form ([`PlaceholderBindings::written_form`]) under this
//! target and this path. The one item of a value that is not a list has the place of the
//! list's reference itself.
//!
//! Each copy of the body and each copy of a join text goes through the two passes on its
//! own, so its nodes stand on a source of their own, and a diagnostic at one item is told
//! apart from the same diagnostic at another. The copies replace the loop without a
//! wrapper node: an `\item` that a loop writes in a list environment is an item of this
//! list.
//!
//! # Functions
//!
//! A placeholder that applies a [function](super::function) (`#[f]{a, b}`) stands for the
//! value that the function returns. The function receives the values of the references, in
//! which the instantiation has already replaced every placeholder, conditional and loop.
//! Content that the function returns is copied as it is, and every other value is written as
//! its type states, without a written form of the bindings: a list or a map is reported where
//! it is written. A loop over the result, and each path below its loop variable, read the
//! result itself.
//!
//! In one use, the function is called once for each placeholder, when the placeholder is first
//! read, however often it is read. In the body of a loop, a placeholder whose references refer to
//! the loop variable has one call for each item. A placeholder in a branch that a conditional
//! does not select has none.
//!
//! # A text in a formula
//!
//! A text or a truth value that a placeholder writes in a formula is shown literally: the
//! instance holds a use of the command that the language states for this
//! ([`ElementDef::holds_template_text`](crate::lang::mint::ElementDef::holds_template_text),
//! `\text` of the [`math`](crate::stdlib::features::math) feature) with the characters as its
//! argument, as the parse of `\text{…}` at the place of the placeholder gives it. Each output and
//! each math processor therefore writes it as it writes a text command of an author. In a
//! language that states no such command, it is reported at the use, and nothing is written.
//!
//! In a formula as elsewhere, a number is written as its characters (`x_{#{n}}` gives `x_{3}`),
//! and a join text of a loop as the nodes of the template that it consists of: it is no value.
//! An empty text writes nothing.
//!
//! The place of a placeholder is that of the outermost placeholder whose value holds it: where
//! `#1` stands in the argument of `\text` and its default value is `#{title}`, the title is
//! written in text mode. A text in an argument kept as typed, such as the label of `\label` in a
//! formula, is data and not part of the formula: its characters are written there. The same holds
//! for a text that is a [key of a key-value argument](#entries-of-a-list).
//!
//! # Values an expansion hook computes
//!
//! An expansion hook whose definition declares extra placeholders gives their
//! values as data: [`ExtraValues`] holds each value under the placeholder's
//! name and the text of its substitution argument, and
//! [`over`](ExtraValues::over) lays the values over the use site's bindings
//! ([`LayeredBindings`]), with which the hook instantiates the template
//! ([`Expander::instantiate`](super::Expander::instantiate)).
//!
//! # Instantiating a template outside the expand pass
//!
//! A feature that compiles a template of its own against the built language
//! ([`compile_template_with`](super::compile_template_with)) and writes its
//! instantiation from somewhere other than an expansion hook, such as a
//! lowering rule writing a title number, calls [`instantiate`] itself. The
//! values of the template's extra placeholders are finished trees the feature
//! computed, or other [values](TemplateValue), which [`ValueBindings`] holds by name.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::Arc;

use techy::core::node::{
    BuildId, CallableData, ChildRegion, ContentNodes, GroupData, NodeBuildError, NodeId, NodeKind, NodeRef, NodeSlice, NodeTree,
    ParsedArgument, ParsedArguments, ParsedSlot, ParsedSlots,
};
use techy::core::token::{GroupOverrides, TokenRulesOverrides};
use techy::core::{Lang, ParsingState, ParsingStateDelta, ParsingStateStack};
use techy::error::Diagnostic;
use techy::latexlike::Mode;
use techy::source::{Source, SourceSpan, TextContent};
use techy::transform::{Restage, RestageContext, RestageVisitor};

use crate::model::element::element_value;
use crate::lang::copy::macro_data;
use crate::lang::driver::{derived_outside_parse, leave_math_delta};
use crate::lang::flm::{Flm, FlmCallableType, FlmGroupType};
use crate::lang::mint::{unknown_keys, ArgumentValueReader, TemplateTextCommand};
use crate::lang::origin::{FlmDiagnostics, FlmOrigin, FlmSource, FlmSpan};
use crate::lang::guard::{self, GuardPolicy};
use crate::lang::rewrites::userdefs::diagnostics::{
    BadTruthValue, PlaceholderFunctionFailed, TextInFormula, UnwritablePlace, UnwritableValue,
};
use crate::lang::rewrites::userdefs::foreach::Foreach;
use crate::lang::rewrites::userdefs::function::FunctionCall;
use crate::lang::rewrites::userdefs::hook::{ExpandError, PlaceholderBindings, PlaceholderValue};
use crate::lang::rewrites::userdefs::template::{
    single_test_node, substitution_of, substitution_text_of, CompiledTemplate, Conditional,
    ConditionalTest, PlaceholderRef, PlaceholderTarget,
};
use crate::lang::rewrites::userdefs::values::TemplateValue;
use crate::lang::text::{collapse_whitespace, is_space, truth_value};

mod entries;

/// The context of the two passes, through which they build nodes into the new
/// tree: no annotations in or out.
type Cx<'t> = RestageContext<'t, Flm, (), ()>;

/// How deep the blankness test (`\ifblank`, `\notblank`) follows default values into
/// other default values before it stops and treats the content as not blank. The
/// default values of a definition cannot refer to each other in a cycle (the compiler
/// refuses one), but the placeholder bindings of an expansion hook are not covered by
/// that check.
const BLANK_TEST_DEPTH: usize = 32;

/// A visitor that copies a subtree exactly (positions, parsing states, node
/// extensions, records). The use site's parsed nodes enter an instance this way,
/// keeping the origin they were parsed with.
pub(crate) struct Verbatim;

impl RestageVisitor<Flm, (), ()> for Verbatim {
    type Error = ExpandError;

    fn restage(
        &mut self,
        _node: NodeRef<'_, Flm>,
        _cx: &mut Cx<'_>,
    ) -> Result<Restage<()>, ExpandError> {
        Ok(Restage::Descend(()))
    }
}

/// Copies the nodes of `slice` into the new tree, exactly.
fn copy_slice(cx: &mut Cx<'_>, slice: NodeSlice<'_, Flm>) -> Result<Vec<BuildId>, ExpandError> {
    let mut ids = Vec::new();
    for node in slice.iter() {
        ids.extend(cx.restage_subtree(node, &mut Verbatim)?);
    }
    Ok(ids)
}

/// Adds a text node that holds `text`, the characters written in place of a placeholder of the
/// template whose root is `root`.
///
/// The node has the parsing state `state`. For a text and a truth value, it is that of the place
/// where they are written ([`Surroundings::Characters`]); in a formula, they are written with
/// [`stage_text_command`] instead. For a number, it is that of the placeholder, so a number
/// written inside a formula of a template for text mode is notation of the formula. No source
/// holds these characters, so the
/// node has the empty span at the start of the template, as the characters of a value have
/// ([`ValuePiece::Text`](crate::lang::copy::ValuePiece::Text)): a reader of source text finds
/// nothing there, and never the placeholder as it is written.
fn stage_characters(
    root: &NodeRef<'_, Flm>,
    state: &Arc<ParsingState<Flm>>,
    text: String,
    cx: &mut Cx<'_>,
) -> Result<BuildId, ExpandError> {
    let kind = NodeKind::chars(TextContent::Owned(text.into_boxed_str()));
    stage_computed(kind, computed_span(root), Arc::clone(state), Vec::new(), cx)
}

/// The span of a node that the instantiation computes: the empty span at the start of the
/// template whose root is `root`.
fn computed_span(root: &NodeRef<'_, Flm>) -> FlmSpan {
    let start = root.span().start();
    SourceSpan::new(root.span().source(), start..start)
}

/// Adds a node of `kind` over the added `children`.
fn stage_computed(
    kind: NodeKind<Flm>,
    span: FlmSpan,
    state: Arc<ParsingState<Flm>>,
    children: Vec<BuildId>,
    cx: &mut Cx<'_>,
) -> Result<BuildId, ExpandError> {
    let builder = cx.builder();
    let ext = Flm::make_node_ext(&kind, &span, &state, builder.staged_children(&children))?;
    Ok(builder.add(kind, span, state, children, ext, ())?)
}

/// Adds a use of `command`, the text command of a formula, whose argument holds the characters
/// `text`, at a place of the template `template` with the enclosing parsing states `formula`, the
/// innermost first.
///
/// The nodes are those that the parse of the command, written there with `text` as its argument
/// in braces, gives: the command, the group of the argument and the characters, each under the
/// parsing state that the parse gives it. The declaration of the command has one form
/// ([`ElementDef::holds_template_text`](crate::lang::mint::ElementDef::holds_template_text)), so
/// its argument changes the state by leaving mathematics, and nothing else. The nodes have the
/// span of characters that no source holds ([`stage_characters`]).
fn stage_text_command(
    template: &CompiledTemplate,
    command: &TemplateTextCommand,
    formula: &ParsingStateStack<Flm>,
    text: String,
    cx: &mut Cx<'_>,
) -> Result<BuildId, ExpandError> {
    let (Some(place), [argument]) = (formula.iter().next(), command.spec.arguments()) else {
        return Err(ExpandError::Hook {
            detail: format!("Invalid specification of the text command ‘\\{}’", command.name),
        });
    };
    let outside = leave_math_delta(formula, template.standard_state());
    let outside = derived_outside_parse(formula, &outside, template.standard_state()).map_err(underivable)?;
    let inside = inside_braces(&outside)?;
    let span = computed_span(&template.tree().root());
    let characters = NodeKind::chars(TextContent::Owned(text.into_boxed_str()));
    let characters = stage_computed(characters, span.clone(), inside, Vec::new(), cx)?;
    let owned = |delimiter: &str| TextContent::Owned(Box::from(delimiter));
    let group = NodeKind::group(GroupData::new(FlmGroupType::Content, owned("{"), owned("}")));
    let group = stage_computed(group, span.clone(), outside, vec![characters], cx)?;
    let region = ChildRegion::new(0..1, ContentNodes::InChildrenOf(group, 0..1));
    let arguments = vec![ParsedArgument::provided(Arc::clone(argument), region, ())];
    let kind = NodeKind::callable(macro_data(&command.name, &command.spec, arguments));
    stage_computed(kind, span, Arc::clone(place), vec![group], cx)
}

/// The parsing state of the content of a group `{…}` that stands under the state `outside`.
fn inside_braces(outside: &Arc<ParsingState<Flm>>) -> Result<Arc<ParsingState<Flm>>, ExpandError> {
    let braces = (outside.rules().group_rules().iter())
        .find(|rule| rule.group_type == FlmGroupType::Content && rule.open == "{");
    let Some(rule) = braces else {
        return Ok(Arc::clone(outside));
    };
    let expecting_close = Some(Some(Arc::clone(rule)));
    let groups = GroupOverrides { expecting_close, ..GroupOverrides::default() };
    let rules = TokenRulesOverrides { groups, ..TokenRulesOverrides::default() };
    let delta = ParsingStateDelta::new().rules(rules);
    outside.derived(&delta).map(Arc::new).map_err(|error| underivable(error.to_string()))
}

/// The failure of a derivation of a parsing state for nodes that the instantiation computes,
/// with the text `detail` of its error.
fn underivable(detail: String) -> ExpandError {
    ExpandError::Hook { detail: format!("Failed to derive the parsing state of a written value: {detail}") }
}

/// The placeholder that is the whole test argument of the conditional node `node`,
/// whitespace and comments aside; `None` when the argument is anything else.
fn tested_placeholder<'n>(node: &NodeRef<'n, Flm>) -> Option<NodeRef<'n, Flm>> {
    single_test_node(node).filter(|tested| tested.callable_type() == Some(FlmCallableType::Placeholder))
}

/// Whether `node` counts as blank for the tests of a value (`\ifblank`, `\IfBoolean…`): a
/// comment, and nothing else. Whitespace, `~` and `\ ` included, is content for these tests (an
/// argument written as one space is not blank), which is why this differs from
/// [`is_noise`](super::template::is_noise).
pub(crate) fn is_blank_node(node: &NodeRef<'_, Flm>) -> bool {
    node.is_comment()
}

/// Whether content around `node` is kept as typed, such as a label or a verbatim argument.
fn is_kept_as_typed(node: &NodeRef<'_, Flm>) -> bool {
    std::iter::successors(Some(*node), |node| node.parent())
        .any(|node| node.group_type().is_some_and(FlmGroupType::is_opaque_in_any_mode))
}

/// What stands around a place where a value is written, which decides how a text is written.
#[derive(Debug, Clone)]
enum Surroundings {
    /// Text, or content kept as typed (a label, a verbatim argument): a text is written as its
    /// characters, under this parsing state, that of the place.
    Characters(Arc<ParsingState<Flm>>),
    /// A formula, by the parsing states that enclose the place, the innermost first: a text is
    /// written with the text command of the language.
    Formula(ParsingStateStack<Flm>),
}

/// Where a value stands among the values that the bindings give: the target and the path
/// under which they are asked for its written form.
#[derive(Debug, Clone)]
struct Place<'a> {
    target: &'a PlaceholderTarget,
    path: Vec<String>,
}

impl<'a> Place<'a> {
    /// The place of the whole value of `target`.
    fn of(target: &'a PlaceholderTarget) -> Place<'a> {
        Place { target, path: Vec::new() }
    }

    /// The place that the steps `path` lead to from this one.
    fn below(&self, path: &[String]) -> Self {
        Place { target: self.target, path: self.path.iter().chain(path).cloned().collect() }
    }
}

/// A value that the bindings give, and its place.
#[derive(Debug, Clone)]
struct PlacedValue<'a> {
    value: PlaceholderValue<'a>,
    place: Place<'a>,
}

/// What a placeholder stands for, or an item of a loop.
#[derive(Debug, Clone)]
enum Found<'a> {
    /// A value of the bindings, or what a path leads to in one. An absent value is
    /// [`PlaceholderValue::NoValue`]. It is neither [`PlaceholderValue::Unresolvable`] nor the
    /// value of an argument that is not content ([`Substitute::resolved`]).
    Bound(PlacedValue<'a>),
    /// What a placeholder function returned, the value of an argument that is not content, or
    /// a part of either. It has no written form. No content in it holds a node of a template
    /// ([`Substitute::given`]).
    Computed(Arc<TemplateValue>),
}

impl<'a> Found<'a> {
    /// What the path `path` leads to in this value.
    fn at(&self, path: &[String]) -> Found<'a> {
        let PlacedValue { value, place } = match self {
            Found::Bound(bound) => bound,
            Found::Computed(value) if path.is_empty() => return Found::Computed(Arc::clone(value)),
            Found::Computed(value) => return Found::Computed(Arc::new(value.at(path).clone())),
        };
        let value = match *value {
            PlaceholderValue::Data(value) => match value.at(path) {
                TemplateValue::Absent => PlaceholderValue::NoValue,
                found => PlaceholderValue::Data(found),
            },
            // Every other value is content or nothing, and content has no steps: a
            // path below it leads to no value.
            _ if !path.is_empty() => PlaceholderValue::NoValue,
            value => value,
        };
        Found::Bound(PlacedValue { value, place: place.below(path) })
    }

    /// The value, where it is data: a value of any type, content included, and not nodes of the
    /// document or a tree that the bindings give.
    fn data(&self) -> Option<&TemplateValue> {
        match self {
            Found::Bound(PlacedValue { value: PlaceholderValue::Data(value), .. }) => Some(value),
            Found::Bound(_) => None,
            Found::Computed(value) => Some(value),
        }
    }

    /// Whether this is no value, which the test `\IfNoValue…` asks.
    fn is_absent(&self) -> bool {
        match self {
            Found::Bound(bound) => matches!(bound.value, PlaceholderValue::NoValue),
            Found::Computed(value) => matches!(**value, TemplateValue::Absent),
        }
    }
}

/// The variable of a loop in one copy of the body.
#[derive(Debug, Clone)]
struct Variable<'a> {
    name: &'a str,
    item: Found<'a>,
    /// The number of this copy among those of all loops of the use, counted from 1.
    copy: usize,
}

/// The values computed in one use of a template: those that placeholder functions return, and
/// those of the default values that are not content. A placeholder can be read
/// several times in one use, such as one in a default value that a conditional tests and the
/// template writes, or one in a join text. Its function is called the first time only.
#[derive(Debug, Default)]
pub(crate) struct ComputedValues {
    /// What each placeholder with a function gave, by its node and the
    /// [copy](Variable::copy) of the innermost loop to whose variable its references refer; 0
    /// where they refer to no loop variable.
    results: HashMap<(NodeId, usize), Arc<TemplateValue>>,
    /// The value of each default value that is not content, by the root of its compiled tree.
    defaults: HashMap<NodeId, Arc<TemplateValue>>,
    /// The number of copies of loop bodies made.
    copies: usize,
}

/// The substitution pass (see the module documentation). It finds five problems in
/// the document. A list or a map that the place does not accept, a text or a truth value in a
/// formula where the language states no command for it, and a placeholder function that
/// returns an error are reported to `diags`, and nothing is written there. A value of
/// `\IfBoolean…` that is not a truth value is reported to `diags`, and the test does not hold.
/// A placeholder without a value is an error, which
/// [`Expander::instantiate`](super::Expander::instantiate) turns into the use site's
/// recovery; any other failure fails the whole expansion.
pub(crate) struct Substitute<'a> {
    bindings: &'a dyn PlaceholderBindings,
    /// The use site, where a problem is reported.
    site: &'a FlmSpan,
    diags: &'a mut FlmDiagnostics,
    /// The policy of the passes over the copies that a loop makes.
    guard: GuardPolicy,
    /// The variables of the loops around the content that the pass copies, by name, the
    /// innermost last.
    variables: Vec<Variable<'a>>,
    computed: &'a mut ComputedValues,
    /// The compiled trees the pass has entered: the template first, then every default
    /// value it instantiated or tested. The placeholder nodes are looked up in them,
    /// and the re-sourcing pass replaces their sources.
    templates: Vec<&'a CompiledTemplate>,
    /// What stands around the placeholder whose value the pass copies; `None` in the template
    /// itself, and in content that is finished on its own.
    around: Option<Surroundings>,
}

impl<'a> Substitute<'a> {
    /// The substitution of `template` under `bindings` for the use at `site`, which
    /// reports its problems to `diags`. The copies that a loop makes are instantiated
    /// under the recursion guard policy `guard`. `computed` holds the values computed in this use.
    pub(crate) fn new(
        site: &'a FlmSpan,
        template: &'a CompiledTemplate,
        bindings: &'a dyn PlaceholderBindings,
        guard: GuardPolicy,
        diags: &'a mut FlmDiagnostics,
        computed: &'a mut ComputedValues,
    ) -> Substitute<'a> {
        Substitute {
            bindings,
            site,
            diags,
            guard,
            variables: Vec::new(),
            computed,
            templates: vec![template],
            around: None,
        }
    }

    /// The compiled trees the pass entered: the template and the default values it
    /// instantiated or tested.
    pub(crate) fn templates(&self) -> &[&'a CompiledTemplate] {
        &self.templates
    }

    fn remember(&mut self, template: &'a CompiledTemplate) {
        if !self.templates.iter().any(|known| std::ptr::eq(*known, template)) {
            self.templates.push(template);
        }
    }

    /// The function that the placeholder at `node` applies, if `node` belongs to a compiled
    /// tree the pass has entered. A node identifier carries the tag of its tree, so one lookup
    /// per tree is the whole search.
    fn call_of(&self, node: &NodeRef<'_, Flm>) -> Option<&'a FunctionCall> {
        self.templates.iter().find_map(|template| template.function_call(node.id()))
    }

    /// The reference that the placeholder `node` holds, or [`ExpandError::BadPlaceholder`]
    /// for a placeholder node of no compiled tree the pass entered (content a hook
    /// synthesized with a placeholder left in it): nothing binds it.
    fn reference_of(&self, node: &NodeRef<'_, Flm>) -> Result<&'a PlaceholderRef, ExpandError> {
        let found = self.templates.iter().find_map(|template| template.placeholder(node.id()));
        found.ok_or_else(|| ExpandError::BadPlaceholder {
            reference: node.name().unwrap_or("").to_string(),
        })
    }

    /// The innermost loop variable called `name`.
    fn variable(&self, name: &str) -> Option<&Variable<'a>> {
        self.variables.iter().rev().find(|variable| variable.name == name)
    }

    /// What the placeholder node `node` stands for: what its function returns, or the value of
    /// its reference ([`resolved`](Substitute::resolved)). The error is
    /// [`ExpandError::BadPlaceholder`], when the pass cannot give a reference a value.
    fn found_at(&mut self, node: &NodeRef<'_, Flm>) -> Result<Found<'a>, ExpandError> {
        match self.call_of(node) {
            Some(call) => Ok(Found::Computed(self.result_of(node.id(), call)?)),
            None => self.resolved(self.reference_of(node)?, substitution_of(node)),
        }
    }

    /// The value of the reference `reference`: what its path leads to in the value of its name,
    /// which is an item for the variable of a loop. `substitution` is the substitution argument
    /// of its placeholder.
    ///
    /// The value of an argument that is not content is read here with the reader of the
    /// argument: that of an argument that the use writes from the nodes of the use, and that of
    /// a default value from its template, finished for this use.
    fn resolved(
        &mut self,
        reference: &'a PlaceholderRef,
        substitution: Option<NodeSlice<'_, Flm>>,
    ) -> Result<Found<'a>, ExpandError> {
        let unresolvable = || ExpandError::BadPlaceholder { reference: reference.written.clone() };
        if let PlaceholderTarget::LoopVariable(name) = &reference.target {
            return self.variable(name).map(|variable| variable.item.at(&reference.path)).ok_or_else(unresolvable);
        }
        let value = self.bindings.value(&reference.target, substitution);
        let found = match value {
            PlaceholderValue::Unresolvable => return Err(unresolvable()),
            PlaceholderValue::ProvidedArgument { site, index, reader } => {
                Found::Computed(Arc::new(reader.read(&site, index, self.guard)?))
            }
            PlaceholderValue::Default(template) => match template.value_reader() {
                Some(reader) => Found::Computed(self.default_value(template, reader)?),
                None => Found::Bound(PlacedValue { value, place: Place::of(&reference.target) }),
            },
            value => Found::Bound(PlacedValue { value, place: Place::of(&reference.target) }),
        };
        Ok(found.at(&reference.path))
    }

    /// The value of the default value `template`, which `reader` reads: that of its first
    /// reading in this use.
    fn default_value(
        &mut self,
        template: &'a CompiledTemplate,
        reader: &dyn ArgumentValueReader,
    ) -> Result<Arc<TemplateValue>, ExpandError> {
        let key = template.tree().root().id();
        if let Some(value) = self.computed.defaults.get(&key) {
            return Ok(Arc::clone(value));
        }
        let finished = self.finished_default(template)?;
        // The compiled tree holds one node, and the passes copy it as it is.
        let value = match finished.root().child(0) {
            Some(argument) => {
                // The keys that the default value writes were checked when it was compiled; those
                // that a placeholder gives are known only here.
                for error in unknown_keys(&argument, template.definition()) {
                    self.diags.push(error);
                }
                reader.read(&argument, 0, self.guard)?
            }
            None => TemplateValue::Absent,
        };
        let value = Arc::new(value);
        self.computed.defaults.insert(key, Arc::clone(&value));
        Ok(value)
    }

    /// The default value `template`, instantiated for this use.
    fn finished_default(&mut self, template: &'a CompiledTemplate) -> Result<NodeTree<Flm>, ExpandError> {
        let mut nested = self.nested(None);
        nested.remember(template);
        let substituted = nested.finished_content(template.tree())?;
        resource(nested.site, nested.templates(), nested.guard, &substituted)
    }

    /// What the function of `call` returns, for the placeholder at `node`: the result of the
    /// first call in this use. A function that returns an error is reported, and gives the
    /// absent value.
    fn result_of(&mut self, node: NodeId, call: &'a FunctionCall) -> Result<Arc<TemplateValue>, ExpandError> {
        // A loop inside the body of another makes copies of its own for each copy of this
        // body, so the innermost loop identifies the items of the loops around it.
        let copies = call.references.iter().filter_map(|reference| match &reference.target {
            PlaceholderTarget::LoopVariable(name) => self.variable(name).map(|variable| variable.copy),
            _ => None,
        });
        let key = (node, copies.max().unwrap_or(0));
        if let Some(result) = self.computed.results.get(&key) {
            return Ok(Arc::clone(result));
        }
        let values =
            call.references.iter().map(|reference| self.given(reference)).collect::<Result<Vec<_>, _>>()?;
        let result = call.function.call(&values).unwrap_or_else(|detail| {
            let definition = self.templates[0].definition();
            let placeholder = format!("#{}", call.written);
            let condition =
                PlaceholderFunctionFailed::new(definition, placeholder, call.function.name().to_string(), detail);
            self.diags.push(Diagnostic::error(condition, self.site.clone()));
            TemplateValue::Absent
        });
        let result = Arc::new(result);
        self.computed.results.insert(key, Arc::clone(&result));
        Ok(result)
    }

    /// The value of `reference` as a function receives it. Its content is finished: every
    /// placeholder, conditional and loop of a template is replaced, and the nodes of a default
    /// value stand on a source created for this use. The function can therefore read each node,
    /// and a node that it returns is copied as it is.
    fn given(&mut self, reference: &'a PlaceholderRef) -> Result<TemplateValue, ExpandError> {
        let value = match self.resolved(reference, None)? {
            Found::Computed(value) => return Ok((*value).clone()),
            Found::Bound(bound) => bound.value,
        };
        let content = match value {
            // A reference given to a function has no substitution argument.
            PlaceholderValue::NoValue
            | PlaceholderValue::Substitution
            | PlaceholderValue::ProvidedArgument { .. }
            | PlaceholderValue::Unresolvable => return Ok(TemplateValue::Absent),
            PlaceholderValue::Data(value) => return self.finished(value),
            PlaceholderValue::Provided(nodes) | PlaceholderValue::Marker(nodes) => {
                rooted(self.templates[0], self.guard, |cx| copy_slice(cx, nodes))?
            }
            PlaceholderValue::Tree(tree) => self.finished_content(tree)?,
            PlaceholderValue::Default(template) => self.finished_default(template)?,
        };
        Ok(TemplateValue::Content(Arc::new(content)))
    }

    /// A copy of `value` in which all content is finished ([`given`](Substitute::given)).
    fn finished(&mut self, value: &TemplateValue) -> Result<TemplateValue, ExpandError> {
        Ok(match value {
            TemplateValue::Content(tree) => TemplateValue::Content(Arc::new(self.finished_content(tree)?)),
            TemplateValue::List(items) => {
                TemplateValue::List(items.iter().map(|item| self.finished(item)).collect::<Result<_, _>>()?)
            }
            TemplateValue::Map(entries) => TemplateValue::Map(
                (entries.iter())
                    .map(|(key, value)| Ok((key.clone(), self.finished(value)?)))
                    .collect::<Result<_, ExpandError>>()?,
            ),
            TemplateValue::Absent
            | TemplateValue::Bool(_)
            | TemplateValue::Number(_)
            | TemplateValue::Text(_) => value.clone(),
        })
    }

    /// The tree `tree`, run through this pass as a tree of its own.
    fn finished_content(&mut self, tree: &NodeTree<Flm>) -> Result<NodeTree<Flm>, ExpandError> {
        let guard = self.guard;
        let around = self.around.take();
        let finished = guard::restager(self, guard).restage(tree).map_err(ExpandError::from);
        self.around = around;
        finished
    }

    /// Runs the children of the root of `tree`, the value of a placeholder written at a place
    /// with the surroundings `around`, through this pass, so that no placeholder node of the tree
    /// survives and its conditionals are evaluated.
    fn substitute_content(
        &mut self,
        around: Surroundings,
        tree: &NodeTree<Flm>,
        cx: &mut Cx<'_>,
    ) -> Result<Vec<BuildId>, ExpandError> {
        let outer = self.around.replace(around);
        let children: Result<Vec<_>, ExpandError> =
            (tree.root().children().iter()).map(|child| Ok(cx.restage_subtree(child, self)?)).collect();
        self.around = outer;
        Ok(children?.into_iter().flatten().collect())
    }

    /// What stands around the placeholder `node` ([`surroundings_at`](Self::surroundings_at)).
    fn surroundings_of(&self, node: &NodeRef<'_, Flm>) -> Surroundings {
        let states = ParsingStateStack::from_node_ancestors(*node);
        self.surroundings_at(node.parsing_state(), states, is_kept_as_typed(node))
    }

    /// What stands around a place under the parsing state `place`, with the enclosing states
    /// `states`, `place` first: a formula where `place` is in math mode, unless content around it
    /// is kept as typed (`as_typed`). In the value of another placeholder, a place whose mode is
    /// that of this whole value stands where that placeholder does.
    fn surroundings_at(
        &self,
        place: &Arc<ParsingState<Flm>>,
        states: ParsingStateStack<Flm>,
        as_typed: bool,
    ) -> Surroundings {
        if as_typed {
            return Surroundings::Characters(Arc::clone(place));
        }
        match &self.around {
            Some(around) if states.iter().all(|state| state.mode() == place.mode()) => around.clone(),
            _ if place.mode() == Mode::Math => Surroundings::Formula(states),
            _ => Surroundings::Characters(Arc::clone(place)),
        }
    }

    /// Builds the replacement of a placeholder node: the written form that the bindings give its
    /// value, or else what the value itself writes ([`write`](Self::write)).
    fn substitute(
        &mut self,
        node: NodeRef<'_, Flm>,
        cx: &mut Cx<'_>,
    ) -> Result<Vec<BuildId>, ExpandError> {
        let found = self.found_at(&node)?;
        let form = match &found {
            Found::Bound(PlacedValue { value: PlaceholderValue::Data(_), place }) => {
                self.bindings.written_form(place.target, &place.path, node.span())?
            }
            _ => None,
        };
        let around = self.surroundings_of(&node);
        match form {
            Some(form) => self.substitute_content(around, &form, cx),
            None => self.write(&node, around, &found, cx),
        }
    }

    /// Builds the nodes of `found`, the value of the placeholder node `node`, without a written
    /// form, at the place of the placeholder with the surroundings `around`.
    fn write(
        &mut self,
        node: &NodeRef<'_, Flm>,
        around: Surroundings,
        found: &Found<'a>,
        cx: &mut Cx<'_>,
    ) -> Result<Vec<BuildId>, ExpandError> {
        let state = node.parsing_state();
        let value = match found {
            Found::Bound(bound) => bound.value,
            Found::Computed(value) => {
                return match &**value {
                    TemplateValue::Content(tree) => copy_slice(cx, tree.root().children()),
                    value => self.write_at(node, state, around, UnwritablePlace::Shown, value, cx),
                }
            }
        };
        match value {
            PlaceholderValue::NoValue
            | PlaceholderValue::ProvidedArgument { .. }
            | PlaceholderValue::Unresolvable => Ok(Vec::new()),
            PlaceholderValue::Provided(content) | PlaceholderValue::Marker(content) => copy_slice(cx, content),
            PlaceholderValue::Substitution => match substitution_of(node) {
                Some(content) => copy_slice(cx, content),
                None => Ok(Vec::new()),
            },
            // Hook-computed content flows through this pass like a default; an
            // unknown placeholder in it is the use site's recovery.
            PlaceholderValue::Tree(tree) => self.substitute_content(around, tree, cx),
            PlaceholderValue::Default(template) => {
                // The default's own placeholders substitute in turn: its tree
                // flows through this pass.
                self.remember(template);
                self.substitute_content(around, template.tree(), cx)
            }
            PlaceholderValue::Data(value) => {
                self.write_at(node, state, around, UnwritablePlace::Shown, value, cx)
            }
        }
    }

    /// Builds the nodes of `value`, the value of the placeholder node `node` or a part of it: what
    /// the type of the value states. In a formula, a text and a truth value are written with the
    /// text command of the language ([`stage_text_command`]). A list and a map are reported, for
    /// the place `place`.
    ///
    /// The nodes stand under the parsing state `state`, with the surroundings `around`.
    fn write_at(
        &mut self,
        node: &NodeRef<'_, Flm>,
        state: &Arc<ParsingState<Flm>>,
        around: Surroundings,
        place: UnwritablePlace,
        value: &TemplateValue,
        cx: &mut Cx<'_>,
    ) -> Result<Vec<BuildId>, ExpandError> {
        match value {
            TemplateValue::Absent => Ok(Vec::new()),
            TemplateValue::Content(tree) => self.substitute_content(around, tree, cx),
            TemplateValue::Bool(value) => self.write_text(node, around, "truth value", value.to_string(), cx),
            TemplateValue::Number(number) => {
                let root = self.templates[0].tree().root();
                Ok(vec![stage_characters(&root, state, number.to_string(), cx)?])
            }
            // A node without characters would count as content in a test for blank content.
            TemplateValue::Text(text) if text.is_empty() => Ok(Vec::new()),
            TemplateValue::Text(text) => self.write_text(node, around, "text", text.clone(), cx),
            TemplateValue::List(_) | TemplateValue::Map(_) => {
                self.report_unwritable(node, value, place)?;
                Ok(Vec::new())
            }
        }
    }

    /// Reports `value`, a list or a map in the value of the placeholder node `node`, which the
    /// place `place` does not accept.
    fn report_unwritable(
        &mut self,
        node: &NodeRef<'_, Flm>,
        value: &TemplateValue,
        place: UnwritablePlace,
    ) -> Result<(), ExpandError> {
        let kind = if matches!(value, TemplateValue::Map(_)) { "map" } else { "list" };
        let definition = self.templates[0].definition();
        let condition = UnwritableValue::new(definition, self.written_at(node)?, kind, place);
        self.diags.push(Diagnostic::error(condition, self.site.clone()));
        Ok(())
    }

    /// Builds the nodes of the text `text`, of the kind `kind` for a report, in the value of the
    /// placeholder node `node`, at a place with the surroundings `around`: its characters, which a
    /// formula holds in a text command.
    fn write_text(
        &mut self,
        node: &NodeRef<'_, Flm>,
        around: Surroundings,
        kind: &str,
        text: String,
        cx: &mut Cx<'_>,
    ) -> Result<Vec<BuildId>, ExpandError> {
        let template = self.templates[0];
        let written = match (around, template.text_command()) {
            (Surroundings::Characters(state), _) => {
                stage_characters(&template.tree().root(), &state, text, cx)?
            }
            (Surroundings::Formula(states), Some(command)) => {
                stage_text_command(template, command, &states, text, cx)?
            }
            (Surroundings::Formula(_), None) => {
                let condition = TextInFormula::new(template.definition(), self.written_at(node)?, kind);
                self.diags.push(Diagnostic::error(condition, self.site.clone()));
                return Ok(Vec::new());
            }
        };
        Ok(vec![written])
    }

    /// The placeholder at `node` as a report shows it, with its `#`.
    fn written_at(&self, node: &NodeRef<'_, Flm>) -> Result<String, ExpandError> {
        Ok(match self.call_of(node) {
            Some(call) => format!("#{}", call.written),
            None => format!("#{{{}}}", self.reference_of(node)?.written),
        })
    }

    /// The placeholder that is the whole test argument of the conditional node `node`
    /// ([`tested_placeholder`]), with its value.
    fn tested_value<'n>(
        &mut self,
        node: &NodeRef<'n, Flm>,
    ) -> Result<Option<(NodeRef<'n, Flm>, Found<'a>)>, ExpandError> {
        match tested_placeholder(node) {
            Some(tested) => Ok(Some((tested, self.found_at(&tested)?))),
            None => Ok(None),
        }
    }

    /// Whether the use site writes what the placeholder node `tested` refers to, an argument
    /// or the body. The answer is read from the bindings, because a value that is read from
    /// an argument does not tell whether the use site or a default value gives it.
    fn is_provided(&mut self, tested: &NodeRef<'_, Flm>) -> Result<bool, ExpandError> {
        if self.call_of(tested).is_some() {
            return Ok(false);
        }
        let reference = self.reference_of(tested)?;
        match self.bindings.value(&reference.target, substitution_of(tested)) {
            PlaceholderValue::Unresolvable => {
                Err(ExpandError::BadPlaceholder { reference: reference.written.clone() })
            }
            PlaceholderValue::Provided(_)
            | PlaceholderValue::Marker(_)
            | PlaceholderValue::ProvidedArgument { .. } => Ok(true),
            _ => Ok(false),
        }
    }

    /// Whether `nodes`, with their placeholders substituted, are blank: nothing at
    /// all, or nothing but comments and placeholders whose values are blank.
    fn is_blank<'n>(
        &mut self,
        nodes: impl Iterator<Item = NodeRef<'n, Flm>>,
        depth: usize,
    ) -> Result<bool, ExpandError> {
        if depth > BLANK_TEST_DEPTH {
            return Ok(false);
        }
        for node in nodes {
            if is_blank_node(&node) {
                continue;
            }
            if node.callable_type() != Some(FlmCallableType::Placeholder) {
                return Ok(false);
            }
            let found = self.found_at(&node)?;
            if !self.is_blank_value(&node, &found, depth)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Whether `found`, the value of the placeholder node `node`, is blank: no value,
    /// blank content, or data that holds nothing ([`is_blank_data`](Substitute::is_blank_data)).
    fn is_blank_value(
        &mut self,
        node: &NodeRef<'_, Flm>,
        found: &Found<'a>,
        depth: usize,
    ) -> Result<bool, ExpandError> {
        let value = match found {
            Found::Bound(bound) => bound.value,
            Found::Computed(value) => return self.is_blank_data(value, depth),
        };
        match value {
            PlaceholderValue::NoValue
            | PlaceholderValue::ProvidedArgument { .. }
            | PlaceholderValue::Unresolvable => Ok(true),
            PlaceholderValue::Provided(nodes) | PlaceholderValue::Marker(nodes) => self.is_blank(nodes.iter(), depth + 1),
            PlaceholderValue::Default(template) => {
                // The test looks up the placeholders of the default value.
                self.remember(template);
                self.is_blank(template.tree().root().children().iter(), depth + 1)
            }
            PlaceholderValue::Tree(tree) => self.is_blank(tree.root().children().iter(), depth + 1),
            PlaceholderValue::Substitution => match substitution_of(node) {
                Some(nodes) => self.is_blank(nodes.iter(), depth + 1),
                None => Ok(true),
            },
            PlaceholderValue::Data(value) => self.is_blank_data(value, depth),
        }
    }

    /// Whether `value` is blank: absent, blank content, or an empty text, list or map. A truth
    /// value and a number are never blank.
    fn is_blank_data(&mut self, value: &TemplateValue, depth: usize) -> Result<bool, ExpandError> {
        match value {
            TemplateValue::Absent => Ok(true),
            TemplateValue::Content(tree) => self.is_blank(tree.root().children().iter(), depth + 1),
            TemplateValue::Text(text) => Ok(text.is_empty()),
            TemplateValue::List(items) => Ok(items.is_empty()),
            TemplateValue::Map(entries) => Ok(entries.is_empty()),
            TemplateValue::Bool(_) | TemplateValue::Number(_) => Ok(false),
        }
    }

    /// Whether `found`, the value of the placeholder node `tested`, holds when the conditional
    /// `node` reads it as a truth value ([`ConditionalTest::Boolean`]). A value that is not a
    /// truth value is reported, and does not hold.
    fn is_true(
        &mut self,
        node: &NodeRef<'_, Flm>,
        tested: &NodeRef<'_, Flm>,
        found: &Found<'a>,
    ) -> Result<bool, ExpandError> {
        // The text of the value, `None` for content that holds anything else, and the value as
        // a report shows it.
        let (text, shown) = match found.data() {
            Some(TemplateValue::Absent) => return Ok(false),
            Some(TemplateValue::Bool(value)) => return Ok(*value),
            Some(TemplateValue::Number(number)) => return Ok(number.as_f64() != Some(0.0)),
            Some(TemplateValue::List(items)) => return Ok(!items.is_empty()),
            Some(TemplateValue::Map(entries)) => return Ok(!entries.is_empty()),
            Some(TemplateValue::Text(text)) => (Some(text.clone()), text.clone()),
            _ if matches!(found, Found::Bound(PlacedValue { value: PlaceholderValue::Marker(_), .. })) => {
                return Ok(true)
            }
            Some(TemplateValue::Content(_)) | None => self.tested_text(tested, found)?,
        };
        if text.as_deref() == Some("") {
            return Ok(false);
        }
        let stated = text.and_then(|text| truth_value(text.trim_matches(is_space)));
        if stated.is_none() {
            let conditional = format!("\\{}", node.name().unwrap_or_default());
            let mut value = collapse_whitespace(&shown);
            if value.is_empty() {
                // The value holds only whitespace: it is shown as one space.
                value.push(' ');
            }
            let condition = BadTruthValue::new(self.templates[0].definition(), conditional, value);
            self.diags.push(Diagnostic::error(condition, self.site.clone()));
        }
        Ok(stated.unwrap_or(false))
    }

    /// The characters of the content `found`, the value of the placeholder node `tested`,
    /// without its comments, and the content as it is written. The characters are `None` where
    /// the content holds anything but text, such as a command, a group or a formula.
    ///
    /// The placeholders, the conditionals and the loops in the content are replaced first, so a
    /// default value `#2` is read as the argument to which it refers.
    fn tested_text(
        &mut self,
        tested: &NodeRef<'_, Flm>,
        found: &Found<'a>,
    ) -> Result<(Option<String>, String), ExpandError> {
        // In a formula too, a text in the content is read as its characters.
        let around = Surroundings::Characters(Arc::clone(tested.parsing_state()));
        let content =
            rooted(self.templates[0], self.guard, |cx| self.write(tested, around.clone(), found, cx))?;
        let nodes = || content.root().children().iter().filter(|node| !is_blank_node(node));
        let text = nodes().map(|node| node.chars().map(str::to_string)).collect();
        let shown = nodes().map(|node| node.chars().unwrap_or_else(|| node.span_content())).collect();
        Ok((text, shown))
    }

    /// Whether the test `test` holds for the test argument of the conditional node
    /// `node`.
    fn test_holds(
        &mut self,
        node: &NodeRef<'_, Flm>,
        test: ConditionalTest,
    ) -> Result<bool, ExpandError> {
        let Some(argument) = node.argument_content_nodes(0) else {
            return Ok(false);
        };
        Ok(match test {
            ConditionalTest::Provided => match tested_placeholder(node) {
                Some(tested) => self.is_provided(&tested)?,
                None => false,
            },
            ConditionalTest::NoValue => self.tested_value(node)?.is_some_and(|(_, found)| found.is_absent()),
            ConditionalTest::Value => !self.tested_value(node)?.is_some_and(|(_, found)| found.is_absent()),
            ConditionalTest::Boolean => match self.tested_value(node)? {
                Some((tested, found)) => self.is_true(node, &tested, &found)?,
                None => false,
            },
            ConditionalTest::Blank => self.is_blank(argument.iter(), 0)?,
            ConditionalTest::NotBlank => !self.is_blank(argument.iter(), 0)?,
        })
    }

    /// Builds the replacement of a conditional node: the content of the selected
    /// branch, itself substituted.
    fn select(
        &mut self,
        node: NodeRef<'_, Flm>,
        conditional: Conditional,
        cx: &mut Cx<'_>,
    ) -> Result<Vec<BuildId>, ExpandError> {
        let holds = self.test_holds(&node, conditional.test)?;
        let branch = conditional
            .branch_index(holds)
            .and_then(|index| node.argument_content_nodes(index));
        let mut ids = Vec::new();
        if let Some(branch) = branch {
            for child in branch.iter() {
                ids.extend(cx.restage_subtree(child, self)?);
            }
        }
        Ok(ids)
    }

    /// The compiled loop at `node`, with the compiled tree that holds it, if `node` is a
    /// loop of a compiled tree the pass has entered.
    fn foreach_of(&self, node: &NodeRef<'_, Flm>) -> Option<(&'a CompiledTemplate, &'a Foreach)> {
        self.templates.iter().find_map(|template| Some((*template, template.foreach(node.id())?)))
    }

    /// The items of a loop whose list is the placeholder node `list`: the items of a list,
    /// none for an absent value, and any other value itself.
    fn items_of(&mut self, list: &NodeRef<'a, Flm>) -> Result<Vec<Found<'a>>, ExpandError> {
        let PlacedValue { value, place } = match self.found_at(list)? {
            Found::Bound(bound) => bound,
            Found::Computed(value) => {
                return Ok(match &*value {
                    TemplateValue::Absent => Vec::new(),
                    TemplateValue::List(items) => {
                        items.iter().map(|item| Found::Computed(Arc::new(item.clone()))).collect()
                    }
                    _ => vec![Found::Computed(value)],
                })
            }
        };
        Ok(match value {
            PlaceholderValue::NoValue
            | PlaceholderValue::ProvidedArgument { .. }
            | PlaceholderValue::Unresolvable => Vec::new(),
            PlaceholderValue::Data(TemplateValue::List(items)) => items
                .iter()
                .enumerate()
                .map(|(position, item)| {
                    let place = place.below(&[position.to_string()]);
                    Found::Bound(PlacedValue { value: PlaceholderValue::Data(item), place })
                })
                .collect(),
            // The nodes are those of the list's placeholder, which a placeholder of the
            // body does not have.
            PlaceholderValue::Substitution => {
                let value = substitution_of(list).map_or(PlaceholderValue::NoValue, PlaceholderValue::Provided);
                vec![Found::Bound(PlacedValue { value, place })]
            }
            value => vec![Found::Bound(PlacedValue { value, place })],
        })
    }

    /// Builds the replacement of the loop `foreach` of `template`: the instances of the body, one
    /// for each item that remains, and those of the join texts between them.
    fn repeat(
        &mut self,
        template: &'a CompiledTemplate,
        foreach: &'a Foreach,
        cx: &mut Cx<'_>,
    ) -> Result<Vec<BuildId>, ExpandError> {
        let tree = template.tree();
        let Some(list) = tree.get(foreach.list) else {
            return Ok(Vec::new());
        };
        let mut instances = Vec::new();
        for item in self.items_of(&list)? {
            let instance = self.nested(Some((&foreach.variable, item))).instance_of(template, &foreach.body)?;
            let is_blank = || instance_nodes(&instance).iter().all(|node| is_blank_node(&node));
            if !(foreach.skip_blank && is_blank()) {
                instances.push(instance);
            }
        }
        let mut ids = Vec::new();
        for (index, instance) in instances.iter().enumerate() {
            if let Some(join) = foreach.join_before(index, instances.len()) {
                let joined = self.nested(None).instance_of(template, join)?;
                ids.extend(copy_slice(cx, instance_nodes(&joined))?);
            }
            ids.extend(copy_slice(cx, instance_nodes(instance))?);
        }
        Ok(ids)
    }

    /// The substitution of content that is instantiated on its own, such as a copy that a loop
    /// makes: this one, with the item of `variable` under its name as the innermost loop
    /// variable where one is given.
    fn nested<'b>(&'b mut self, variable: Option<(&'b str, Found<'b>)>) -> Substitute<'b> {
        let mut variables: Vec<Variable<'b>> = self.variables.clone();
        if let Some((name, item)) = variable {
            self.computed.copies += 1;
            variables.push(Variable { name, item, copy: self.computed.copies });
        }
        Substitute {
            bindings: self.bindings,
            site: self.site,
            diags: &mut *self.diags,
            guard: self.guard,
            variables,
            computed: &mut *self.computed,
            templates: self.templates.clone(),
            around: self.around.clone(),
        }
    }

    /// Instantiates `nodes`, the body or a join text of a loop of `template`, as a new tree on a
    /// source of its own: the two passes over these nodes alone. The instance is the children
    /// of the root.
    fn instance_of(
        mut self,
        template: &CompiledTemplate,
        nodes: &[NodeId],
    ) -> Result<NodeTree<Flm>, ExpandError> {
        let guard = self.guard;
        let substituted = rooted(template, guard, |cx| {
            let mut children = Vec::new();
            for node in nodes.iter().filter_map(|node| template.tree().get(*node)) {
                children.extend(cx.restage_subtree(node, &mut self)?);
            }
            Ok(children)
        })?;
        resource(self.site, self.templates(), guard, &substituted)
    }
}

/// Builds a tree whose root is a copy of the root of the tree of `template`, over the nodes that
/// `children` adds.
fn rooted(
    template: &CompiledTemplate,
    guard: GuardPolicy,
    children: impl FnMut(&mut Cx<'_>) -> Result<Vec<BuildId>, ExpandError>,
) -> Result<NodeTree<Flm>, ExpandError> {
    guard::restager(&mut Rooted { children }, guard).restage(template.tree()).map_err(ExpandError::from)
}

/// The visitor of [`rooted`], which is called once, at the root.
struct Rooted<F> {
    children: F,
}

impl<F> RestageVisitor<Flm, (), ()> for Rooted<F>
where
    F: FnMut(&mut Cx<'_>) -> Result<Vec<BuildId>, ExpandError>,
{
    type Error = ExpandError;

    fn restage(
        &mut self,
        root: NodeRef<'_, Flm>,
        cx: &mut Cx<'_>,
    ) -> Result<Restage<()>, ExpandError> {
        let children = (self.children)(cx)?;
        let (kind, span, state) = (root.kind().clone(), root.span().clone(), Arc::clone(root.parsing_state()));
        let id = cx.builder().add(kind, span, state, children, root.ext().clone(), ())?;
        Ok(Restage::Emit(vec![id]))
    }
}

impl RestageVisitor<Flm, (), ()> for Substitute<'_> {
    type Error = ExpandError;

    fn restage(
        &mut self,
        node: NodeRef<'_, Flm>,
        cx: &mut Cx<'_>,
    ) -> Result<Restage<()>, ExpandError> {
        if node.callable_type() == Some(FlmCallableType::Placeholder) {
            return Ok(Restage::Emit(self.substitute(node, cx)?));
        }
        if let Some(conditional) = element_value::<Conditional>(&node) {
            return Ok(Restage::Emit(self.select(node, *conditional, cx)?));
        }
        if let Some((template, foreach)) = self.foreach_of(&node) {
            return Ok(Restage::Emit(self.repeat(template, foreach, cx)?));
        }
        if let Some(entries) = self.entries_for(&node, cx)? {
            return Ok(Restage::Emit(entries));
        }
        if let Some(callable) = self.with_plain_forms(&node, cx)? {
            return Ok(Restage::Emit(vec![callable]));
        }
        Ok(Restage::Descend(()))
    }
}

/// Appends `added` to `children` and returns the range of positions they take
/// there.
fn append(
    children: &mut Vec<BuildId>,
    added: &[BuildId],
) -> Result<std::ops::Range<u32>, ExpandError> {
    let too_many = || ExpandError::Build(NodeBuildError::TooManyNodes);
    let start = u32::try_from(children.len()).map_err(|_| too_many())?;
    children.extend_from_slice(added);
    let end = u32::try_from(children.len()).map_err(|_| too_many())?;
    Ok(start..end)
}

// techy has no span-overriding restage primitive, and declined one: a swapped
// span would silently re-resolve byte-range payloads on another source. Copying
// the nodes here is FLM's own answer.
/// The re-sourcing pass: the copy of a compiled template onto the source
/// created for one use (see the module documentation).
pub(crate) struct Resource<'a> {
    site: FlmSpan,
    templates: &'a [&'a CompiledTemplate],
    /// The sources created for this use, each with the compiled source it replaces:
    /// (compiled source, source for this use).
    minted: Vec<(Arc<FlmSource>, Arc<FlmSource>)>,
}

impl<'a> Resource<'a> {
    /// The re-sourcing of the compiled trees `templates` for the use site at
    /// `site`.
    pub(crate) fn new(site: FlmSpan, templates: &'a [&'a CompiledTemplate]) -> Resource<'a> {
        Resource { site, templates, minted: Vec::new() }
    }

    /// The source for this use that replaces the compiled `source`, created the
    /// first time it is needed; `None` for a source that belongs to no compiled
    /// tree (that of a use site's node, or of a tree an expansion hook built).
    fn resourced(&mut self, source: &Arc<FlmSource>) -> Option<Arc<FlmSource>> {
        if let Some((_, minted)) = self.minted.iter().find(|(old, _)| Arc::ptr_eq(old, source)) {
            return Some(Arc::clone(minted));
        }
        let template =
            self.templates.iter().find(|template| Arc::ptr_eq(template.source(), source))?;
        // The label names the expansion in any diagnostic raised at an expanded
        // node; the source keys nothing (no canonical path).
        let minted = Arc::new(
            Source::synthesized(template.text(), template.label(), self.site.clone())
                .with_origin(FlmOrigin::synthetic(template.label())),
        );
        self.minted.push((Arc::clone(source), Arc::clone(&minted)));
        Some(minted)
    }

    /// The position that the copy of `node` takes: the same range on the source for
    /// this use, for a node of a compiled tree; the node's own position otherwise.
    fn span_of(&mut self, node: &NodeRef<'_, Flm>) -> FlmSpan {
        match self.resourced(node.span().source()) {
            Some(source) => SourceSpan::new(&source, node.span().range()),
            None => node.span().clone(),
        }
    }

    /// Copies a command node: its argument regions and its node slot regions (a
    /// node slot, techy's `ParsedSlot`, is a part of a node's content outside its
    /// arguments, such as an environment's body) go through this pass (each node
    /// copied once), the records are rebuilt over them, and the node is built
    /// with its new position.
    fn copy_callable(
        &mut self,
        node: NodeRef<'_, Flm>,
        data: &CallableData<Flm>,
        span: FlmSpan,
        cx: &mut Cx<'_>,
    ) -> Result<BuildId, ExpandError> {
        let mut children: Vec<BuildId> = Vec::new();
        let mut arguments = Vec::with_capacity(data.arguments.len());
        for index in 0..data.arguments.len() {
            let bundle = cx.restage_argument(node, index, self)?;
            let region = match bundle.content() {
                Some(content) if bundle.is_provided() => {
                    let range = append(&mut children, bundle.nodes())?;
                    Some(ChildRegion::new(range, content.clone()))
                }
                _ => None,
            };
            arguments.push(ParsedArgument {
                spec: Arc::clone(bundle.spec()),
                region,
                ext: bundle.ext().cloned(),
            });
        }
        let mut slots = Vec::with_capacity(data.slots.len());
        for index in 0..data.slots.len() {
            let bundle = cx.restage_slot(node, index, self)?;
            let range = append(&mut children, bundle.nodes())?;
            slots.push(ParsedSlot {
                name: bundle.name().map(Box::from),
                region: ChildRegion::new(range, bundle.content().clone()),
                role: bundle.role(),
                ext: *bundle.ext(),
            });
        }
        let kind = NodeKind::callable(CallableData {
            callable_type: data.callable_type,
            name: data.name.clone(),
            spec: Arc::clone(&data.spec),
            arguments: ParsedArguments::new(arguments),
            slots: ParsedSlots::new(slots),
            invocation_syntax: data.invocation_syntax.clone(),
        });
        let id = cx.builder().add(
            kind,
            span,
            Arc::clone(node.parsing_state()),
            children,
            node.ext().clone(),
            (),
        )?;
        Ok(id)
    }
}

impl RestageVisitor<Flm, (), ()> for Resource<'_> {
    type Error = ExpandError;

    fn restage(
        &mut self,
        node: NodeRef<'_, Flm>,
        cx: &mut Cx<'_>,
    ) -> Result<Restage<()>, ExpandError> {
        let span = self.span_of(&node);
        let id = match node.callable() {
            Some(data) => self.copy_callable(node, data, span, cx)?,
            None => {
                let children = cx.restage_children(node, self)?;
                cx.builder().add(
                    node.kind().clone(),
                    span,
                    Arc::clone(node.parsing_state()),
                    children,
                    node.ext().clone(),
                    (),
                )?
            }
        };
        Ok(Restage::Emit(vec![id]))
    }
}

/// Runs the re-sourcing pass over `substituted`, the result of the substitution pass over
/// the compiled trees `templates` for the use at `site`.
fn resource(
    site: &FlmSpan,
    templates: &[&CompiledTemplate],
    guard: GuardPolicy,
    substituted: &NodeTree<Flm>,
) -> Result<NodeTree<Flm>, ExpandError> {
    let mut resource = Resource::new(site.clone(), templates);
    guard::restager(&mut resource, guard).restage(substituted).map_err(ExpandError::from)
}

/// The nodes of an instantiated template, which the expand pass inserts in place
/// of the use site: the root's children, in order.
pub(crate) fn instance_nodes(instance: &NodeTree<Flm>) -> NodeSlice<'_, Flm> {
    instance.root().children()
}

/// Instantiates `template` as a new tree: the substitution pass under
/// `bindings`, then the re-sourcing pass onto a source created for the site
/// `site` (see the module documentation). The instance's nodes are the
/// children of the returned tree's root. The traversals run under the
/// [recursion guard](crate::lang::guard) policy `guard`.
///
/// A placeholder whose value is a list or a map without a written form, and which gives no
/// [entries of a list](mod@self#entries-of-a-list), is reported to
/// `diags` as an Error at `site` ([`UnwritableValue`],
/// `flm.userdefs.unwritable-value`), and nothing is written in its place. The instance
/// is returned all the same. In a loop, it is reported for each item. A placeholder
/// function that returns an error is reported in the same way, once for each call
/// ([`PlaceholderFunctionFailed`], `flm.userdefs.placeholder-function-failed`), and the
/// placeholder has no value. A text or a truth value in a formula, in a language whose
/// declarations state no command for it, is reported in the same way ([`TextInFormula`],
/// `flm.userdefs.text-in-formula`), and nothing is written in its place. A value of a
/// conditional `\IfBoolean…` that is not a truth value is reported in the same way, once for
/// each test ([`BadTruthValue`], `flm.userdefs.bad-truth-value`), and the test does not hold.
///
/// `site` is the span the instance is attributed to: a use site's span when
/// the template is instantiated for a use, or any span that says where the
/// content comes from (a lowering rule passes the node it lowers; the
/// numbering feature passes the source of the counter style).
///
/// This is the only function that runs the two passes, so every caller gets the
/// same result for the same template and bindings. The expand pass runs it at a use site and then expands the
/// result one level deeper ([`super::pass::expand`]);
/// [`ModeVariant::instantiate_default`](super::ModeVariant::instantiate_default)
/// runs it to give a default value's content outside an expansion, which the
/// kept-definition lowering rules write into a LaTeX call; the numbering
/// feature runs it to instantiate its own templates; and a feature outside the
/// library runs it with [`ValueBindings`] (or bindings of its own) to
/// instantiate a template it compiled ([`compile_template_with`](super::compile_template_with)).
/// The instance is not expanded: a user definition used in the template stays
/// a use site in it.
///
/// The traversals descend recursively, so the call must run on a [worker
/// thread](crate::lang::guard#the-worker-thread-requirement): a lowering
/// rule and an expansion hook already run on one; any other caller wraps the
/// call in [`on_worker_thread`](crate::lang::guard::on_worker_thread).
/// [`GuardPolicy::StackBudget`] is the policy for normal use.
///
/// # Errors
///
/// [`ExpandError::BadPlaceholder`] for a placeholder that `bindings` cannot give
/// a value, at any depth of the template (inside a conditional's branch,
/// inside a default value): a caller that has a recovery for it, as the expand
/// pass does, reads the placeholder from the error and recovers the use site.
/// A refusal of the recursion guard ([`ExpandError::descent_refusal`] answers
/// its detail) when the content nests too deeply. Any other [`ExpandError`] is
/// an implementation failure, and ends the caller's work.
pub fn instantiate(
    site: &FlmSpan,
    template: &CompiledTemplate,
    bindings: &dyn PlaceholderBindings,
    guard: GuardPolicy,
    diags: &mut FlmDiagnostics,
) -> Result<NodeTree<Flm>, ExpandError> {
    // Substitute: the use site's parsed nodes at the placeholders, the
    // conditionals' branches selected, the loops' items.
    let mut computed = ComputedValues::default();
    let mut substitute = Substitute::new(site, template, bindings, guard, diags, &mut computed);
    let substituted =
        guard::restager(&mut substitute, guard).restage(template.tree()).map_err(ExpandError::from)?;
    // Re-source: the compiled trees' nodes onto this use's synthesized sources.
    resource(site, substitute.templates(), guard, &substituted)
}

/// The values that `bindings` give to `targets` for the use at `site` of a definition whose template
/// is `template`, each as a placeholder function receives it ([`Substitute::given`]).
///
/// # Errors
///
/// As [`instantiate`], for a default value that a target stands for.
pub(crate) fn values_of(
    site: &FlmSpan,
    template: &CompiledTemplate,
    targets: impl IntoIterator<Item = PlaceholderTarget>,
    bindings: &dyn PlaceholderBindings,
    guard: GuardPolicy,
    diags: &mut FlmDiagnostics,
) -> Result<Vec<TemplateValue>, ExpandError> {
    let references: Vec<PlaceholderRef> = (targets.into_iter())
        .map(|target| PlaceholderRef { written: String::new(), target, path: Vec::new(), substitution: false })
        .collect();
    let mut computed = ComputedValues::default();
    let mut substitute = Substitute::new(site, template, bindings, guard, diags, &mut computed);
    references.iter().map(|reference| substitute.given(reference)).collect()
}

// --- values a feature computed, by name -----------------------------------------------------------

/// Placeholder bindings that give each extra placeholder of a template
/// (`#{name}`, a name whose value a feature computes) a value held by name, a
/// finished tree or a [value of another type](TemplateValue): the bindings with
/// which a feature instantiates a template it compiled, through [`instantiate`].
///
/// For an extra placeholder whose name it holds, the bindings answer a tree as
/// finished content ([`PlaceholderValue::Tree`]: the children of the tree's
/// root are substituted, with their own positions in their sources), and any
/// other value as [`PlaceholderValue::Data`]; a substitution argument written
/// on the placeholder (`#[…]{name}`) is not read. For an extra placeholder
/// whose name it does not hold, they answer [`PlaceholderValue::NoValue`]:
/// nothing is substituted and `\IfNoValueTF{#{name}}` takes its first branch.
/// For an argument (`#1`, a declared argument name) or the body (`#{body}`),
/// which a value template does not have, they answer
/// [`PlaceholderValue::Unresolvable`], and [`instantiate`] fails with
/// [`ExpandError::BadPlaceholder`].
///
/// ```
/// use flm_core::lang::rewrites::userdefs::{
///     PlaceholderBindings, PlaceholderTarget, PlaceholderValue, ValueBindings,
/// };
///
/// let bindings = ValueBindings::new();
/// let number = PlaceholderTarget::Extra("number".to_string());
/// assert!(matches!(bindings.value(&number, None), PlaceholderValue::NoValue));
/// assert!(matches!(bindings.value(&PlaceholderTarget::Argument(0), None), PlaceholderValue::Unresolvable));
/// ```
#[derive(Debug, Clone, Default)]
pub struct ValueBindings {
    /// The value of each name, by name.
    values: BTreeMap<String, TemplateValue>,
}

impl ValueBindings {
    /// Creates bindings that hold no value: every extra placeholder answers
    /// [`PlaceholderValue::NoValue`].
    pub fn new() -> ValueBindings {
        ValueBindings::default()
    }

    /// Builder: gives the extra placeholder `name` the finished tree `tree`,
    /// whose root's children are substituted. A name given twice keeps the
    /// later value.
    pub fn with(self, name: impl Into<String>, tree: Arc<NodeTree<Flm>>) -> ValueBindings {
        self.with_value(name, TemplateValue::Content(tree))
    }

    /// Builder: gives the extra placeholder `name` the value `value`, written as
    /// [`PlaceholderValue::Data`] states. A name given twice keeps the later value.
    pub fn with_value(mut self, name: impl Into<String>, value: TemplateValue) -> ValueBindings {
        self.values.insert(name.into(), value);
        self
    }
}

impl PlaceholderBindings for ValueBindings {
    fn value<'a>(
        &'a self,
        target: &PlaceholderTarget,
        _substitution: Option<NodeSlice<'_, Flm>>,
    ) -> PlaceholderValue<'a> {
        match target {
            PlaceholderTarget::Extra(name) => match self.values.get(name) {
                Some(TemplateValue::Content(tree)) => PlaceholderValue::Tree(tree),
                Some(value) => PlaceholderValue::Data(value),
                None => PlaceholderValue::NoValue,
            },
            PlaceholderTarget::Argument(_) | PlaceholderTarget::Body | PlaceholderTarget::LoopVariable(_) => {
                PlaceholderValue::Unresolvable
            }
        }
    }
}

// --- values a hook computed, by name and substitution argument -----------------------------------

/// The value [`ExtraValues`] holds for one extra placeholder.
#[derive(Debug, Clone)]
enum ExtraValue {
    /// A compiled template, instantiated in place.
    Template(Arc<CompiledTemplate>),
    /// Finished content: the children of the tree's root.
    Tree(Arc<NodeTree<Flm>>),
    /// A value of any type.
    Data(TemplateValue),
    /// Nothing to substitute.
    NoValue,
}

/// The values that an expansion hook computed for the extra placeholders of a
/// template at one use site, each held under the placeholder's name and the
/// text of its substitution argument. Laid over the use site's other bindings
/// with [`over`](ExtraValues::over), they give the bindings with which the hook
/// instantiates the template ([`Expander::instantiate`](super::Expander::instantiate)),
/// with no implementation of [`PlaceholderBindings`] of its own.
///
/// An *extra placeholder* is a name whose value the hook computes at each
/// use ([`Definition::extra_placeholder`](super::Definition::extra_placeholder)).
/// A template writes it as `#{name}` or, when the name accepts one, with a
/// bracketed *substitution argument* that the hook reads as data
/// (`#[\lvert]{DelimLeft}`: the delimiter to draw). One name may be written
/// several times with different substitution arguments, and each pair of a
/// name and a substitution argument has a value of its own here.
///
/// # The key of a value
///
/// A value is held under the placeholder's name and the text of its
/// substitution argument: the source text between the brackets, with the
/// whitespace around it removed (`Some("\\lvert")` for `#[ \lvert ]{DelimLeft}`,
/// `Some("")` for `#[]{DelimLeft}`), or `None` for a placeholder written
/// without one (`#{DelimLeft}`). [`CompiledTemplate::substitution_text`] gives
/// this text for each placeholder of a compiled template. A hook therefore
/// lists the placeholders of the template it instantiates and of the default
/// values of the arguments ([`CompiledTemplate::placeholders`],
/// [`ModeVariant::defaults`](super::ModeVariant::defaults)), computes a value
/// for each name and text it finds, and adds it here.
///
/// # The values
///
/// - [`template`](ExtraValues::template): a compiled template, instantiated in
///   place of the placeholder ([`PlaceholderValue::Default`]): one the hook
///   compiled ([`compile_template_with`](super::compile_template_with)), or a
///   definition's template or default value
///   ([`ModeVariant::template`](super::ModeVariant::template),
///   [`ModeVariant::default_of`](super::ModeVariant::default_of)). Its own
///   placeholders are given values by the same bindings, and its nodes are
///   copied onto the source created for the use, like the nodes of the template
///   being instantiated.
/// - [`tree`](ExtraValues::tree): finished content ([`PlaceholderValue::Tree`]):
///   the children of the tree's root are substituted, with their own positions
///   in their sources.
/// - [`value`](ExtraValues::value): a value of any type ([`PlaceholderValue::Data`]),
///   such as a text, a number or a list.
/// - [`no_value`](ExtraValues::no_value): nothing is substituted, and
///   `\IfNoValueTF{#{name}}` takes its first branch
///   ([`PlaceholderValue::NoValue`]).
///
/// A pair of a name and a substitution argument given twice keeps the later
/// value.
///
/// # The bindings
///
/// [`over`](ExtraValues::over) lays the values over base bindings, usually the
/// use site's [`DefinitionBindings`](super::DefinitionBindings). The resulting
/// [`LayeredBindings`] answer an extra placeholder from the values, and a pair
/// that the values do not hold as
/// [`Unresolvable`](PlaceholderValue::Unresolvable): the instantiation fails
/// with an error that gives the placeholder
/// ([`ExpandError::bad_placeholder`]), which
/// [`Expander::instantiate`](super::Expander::instantiate) handles by replacing
/// the use site by its literal source text and reporting
/// `flm.userdefs.bad-placeholder`.
/// An argument (`#1`, a declared argument name) and the body (`#{body}`) are
/// answered by the base bindings.
///
/// [`ValueBindings`] are the simpler form for a template that has no use site:
/// they hold one value per name, read no substitution argument, have no
/// base bindings, and give a name they do not hold no value.
///
/// # Examples
///
/// A template whose extra placeholder `side` takes a substitution argument,
/// instantiated with a compiled template for `#[ left ]{side}` and no value for
/// `#{side}`:
///
/// ```
/// use std::sync::Arc;
///
/// use flm_core::lang::guard::{on_worker_thread, GuardPolicy};
/// use flm_core::lang::rewrites::userdefs::{
///     compile_template_with, instantiate, CompiledTemplate, ExtraValues, PlaceholderVocabulary,
///     TemplateLanguage, TemplateSpec, ValueBindings,
/// };
/// use flm_core::lang::{build_language, FlmDiagnostics, LangInputs};
/// use flm_core::techy::latexlike::Mode;
///
/// let lang = build_language(LangInputs::new());
/// let language = TemplateLanguage::new(&lang).expect("the template language mints");
/// let compile = |text: &str, vocabulary: &PlaceholderVocabulary| -> CompiledTemplate {
///     let spec = TemplateSpec {
///         text,
///         mode: Mode::Text,
///         vocabulary,
///         offset: 0,
///         definition: "example",
///         label: "a template of the example",
///         origin_label: "a template of the example",
///         user_definition: false,
///     };
///     compile_template_with(&spec, &lang, &language).expect("the template compiles")
/// };
/// let vocabulary = PlaceholderVocabulary::new(0).extra("side", true);
/// let template = compile("(#[ left ]{side})(#{side})", &vocabulary);
///
/// // The keys of the template's placeholders.
/// let mut keys: Vec<Option<String>> =
///     template.placeholders().map(|(node, _)| template.substitution_text(node)).collect();
/// keys.sort();
/// assert_eq!(keys, [None, Some("left".to_string())]);
///
/// let values = ExtraValues::new()
///     .template("side", Some("left"), Arc::new(compile("L", &PlaceholderVocabulary::new(0))))
///     .no_value("side", None);
/// // The base bindings of a template without arguments; an expansion hook lays
/// // the values over the use site's `DefinitionBindings`.
/// let base = ValueBindings::new();
/// let instantiated = |template: &CompiledTemplate| {
///     let site = template.tree().root().span().clone();
///     let mut diags = FlmDiagnostics::new();
///     on_worker_thread(|| {
///         instantiate(&site, template, &values.over(&base), GuardPolicy::StackBudget, &mut diags)
///     })
///     .expect("the worker thread starts")
/// };
///
/// let instance = instantiated(&template).expect("every placeholder has a value");
/// let text: String = instance.root().descendants().filter_map(|node| node.chars()).collect();
/// assert_eq!(text, "(L)()");
///
/// // A substitution argument the values do not hold: no value can be given.
/// let other = compile("#[right]{side}", &vocabulary);
/// let error = instantiated(&other).expect_err("`#[right]{side}` has no value");
/// assert_eq!(error.bad_placeholder(), Some("side"));
/// ```
#[derive(Debug, Clone, Default)]
pub struct ExtraValues {
    /// The value of each pair, by name, then by the text of the substitution
    /// argument.
    values: BTreeMap<String, BTreeMap<Option<String>, ExtraValue>>,
}

impl ExtraValues {
    /// Creates values that hold nothing: laid over base bindings, they answer
    /// every extra placeholder as [`PlaceholderValue::Unresolvable`].
    pub fn new() -> ExtraValues {
        ExtraValues::default()
    }

    /// Builder: gives the extra placeholder `name`, written with the
    /// substitution argument whose text is `substitution` (`None` for a
    /// placeholder written without one; see [the key of a
    /// value](ExtraValues#the-key-of-a-value)), the compiled template
    /// `template`, instantiated in place ([`PlaceholderValue::Default`]).
    pub fn template(
        self,
        name: impl Into<String>,
        substitution: Option<&str>,
        template: Arc<CompiledTemplate>,
    ) -> ExtraValues {
        self.insert(name.into(), substitution, ExtraValue::Template(template))
    }

    /// Builder: gives the extra placeholder `name`, written with the
    /// substitution argument whose text is `substitution` (`None` for a
    /// placeholder written without one; see [the key of a
    /// value](ExtraValues#the-key-of-a-value)), the finished tree `tree`, whose
    /// root's children are substituted ([`PlaceholderValue::Tree`]).
    pub fn tree(
        self,
        name: impl Into<String>,
        substitution: Option<&str>,
        tree: Arc<NodeTree<Flm>>,
    ) -> ExtraValues {
        self.insert(name.into(), substitution, ExtraValue::Tree(tree))
    }

    /// Builder: gives the extra placeholder `name`, written with the
    /// substitution argument whose text is `substitution` (`None` for a
    /// placeholder written without one; see [the key of a
    /// value](ExtraValues#the-key-of-a-value)), the value `value`
    /// ([`PlaceholderValue::Data`]).
    pub fn value(
        self,
        name: impl Into<String>,
        substitution: Option<&str>,
        value: TemplateValue,
    ) -> ExtraValues {
        self.insert(name.into(), substitution, ExtraValue::Data(value))
    }

    /// Builder: gives the extra placeholder `name`, written with the
    /// substitution argument whose text is `substitution` (`None` for a
    /// placeholder written without one; see [the key of a
    /// value](ExtraValues#the-key-of-a-value)), no value
    /// ([`PlaceholderValue::NoValue`]).
    pub fn no_value(self, name: impl Into<String>, substitution: Option<&str>) -> ExtraValues {
        self.insert(name.into(), substitution, ExtraValue::NoValue)
    }

    /// The bindings that answer an extra placeholder from these values and
    /// every other placeholder from `base` (see [the
    /// bindings](ExtraValues#the-bindings)).
    pub fn over<'v>(&'v self, base: &'v dyn PlaceholderBindings) -> LayeredBindings<'v> {
        LayeredBindings { values: self, base }
    }

    /// Holds `value` under `name` and `substitution`, replacing any value held
    /// there.
    fn insert(mut self, name: String, substitution: Option<&str>, value: ExtraValue) -> ExtraValues {
        self.values.entry(name).or_default().insert(substitution.map(str::to_string), value);
        self
    }
}

/// The placeholder bindings that [`ExtraValues::over`] gives: the values that
/// an expansion hook computed for the extra placeholders of a template, laid
/// over base bindings. An extra placeholder is answered from the
/// [`ExtraValues`] by its name and the text of its substitution argument, and
/// as [`Unresolvable`](PlaceholderValue::Unresolvable) when they hold no value
/// for that pair; an argument and the body are answered by the base bindings.
#[derive(Clone, Copy)]
pub struct LayeredBindings<'v> {
    /// The values of the extra placeholders.
    values: &'v ExtraValues,
    /// The bindings of the arguments and the body.
    base: &'v dyn PlaceholderBindings,
}

impl fmt::Debug for LayeredBindings<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LayeredBindings").field("values", self.values).finish_non_exhaustive()
    }
}

impl PlaceholderBindings for LayeredBindings<'_> {
    fn value<'a>(
        &'a self,
        target: &PlaceholderTarget,
        substitution: Option<NodeSlice<'_, Flm>>,
    ) -> PlaceholderValue<'a> {
        let PlaceholderTarget::Extra(name) = target else {
            return self.base.value(target, substitution);
        };
        let key = substitution.map(|nodes| substitution_text_of(&nodes));
        match self.values.values.get(name).and_then(|values| values.get(&key)) {
            Some(ExtraValue::Template(template)) => PlaceholderValue::Default(template),
            Some(ExtraValue::Tree(tree)) => PlaceholderValue::Tree(tree),
            Some(ExtraValue::Data(value)) => PlaceholderValue::Data(value),
            Some(ExtraValue::NoValue) => PlaceholderValue::NoValue,
            None => PlaceholderValue::Unresolvable,
        }
    }

    fn written_form(
        &self,
        target: &PlaceholderTarget,
        path: &[String],
        at: &FlmSpan,
    ) -> Result<Option<Arc<NodeTree<Flm>>>, ExpandError> {
        match target {
            PlaceholderTarget::Extra(_) => Ok(None),
            _ => self.base.written_form(target, path, at),
        }
    }
}
