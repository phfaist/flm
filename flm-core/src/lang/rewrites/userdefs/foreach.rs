//! The loop `\Foreach` of the template language: its declaration, and what a compiled
//! template holds of each loop.
//!
//! ```text
//! \Foreach{variable}{list}[keys]{body}
//! \Foreach{a}{#{author}}[join={, }, join_last={, and }, join_pair={ and }]{#{a.name}}
//! ```
//!
//! - The *loop variable* is a name of letters, digits and `_` that begins with a letter.
//!   In the body, `#{a}` is the item, and `#{a.name}` a path below it. The loop variable
//!   exists in the body only: not in the list, not in a join text, not after the loop.
//!   It may not be a name of the template's [vocabulary](super::PlaceholderVocabulary),
//!   nor the variable of an enclosing loop.
//! - The *list* is one placeholder, whitespace and comments aside, whose
//!   [shape](super::Shape) admits a list ([`Shape::items`](super::Shape::items)), such as a
//!   field of the metadata or a comma-separated argument. The
//!   shape of the loop variable is the shape of the items; it is unknown for a list that a
//!   [placeholder function](super::function) returns.
//! - The *keys* are a [key-value argument](crate::lang::mint::ArgStdKind::KeyVals). `join`,
//!   `join_last` and `join_pair` are the *join texts*: template content that may refer to the
//!   names available outside the loop. A join text is the content of the value: what stands
//!   between its braces, spaces included, or the value without the whitespace around it.
//!   `skip_blank` is a flag, written without a value. Where a key is written several times,
//!   the last one counts.
//! - The *body* is template content. Loops nest.
//!
//! The template compiler ([`compile_template`](super::compile_template)) reads each loop
//! once, into a [`Foreach`], and reports each problem as `flm.userdefs.bad-foreach`
//! ([`BadForeach`]).
//!
//! In a use of the template, the loop is replaced by a copy of its body for each item, with
//! the join texts between the copies. The [instantiation](mod@super::instantiate#loops)
//! states which items a value gives, and which of them `skip_blank` leaves out.

use std::sync::Arc;

use techy::core::node::{NodeId, NodeRef, NodeSlice};
use techy::error::Diagnostic;
use techy::extract::KeyValsArgument;
use techy::latexlike::Mode;

use crate::lang::flm::Flm;
use crate::lang::mint::value_reader::key_text;
use crate::lang::mint::{key_vals_argument, ArgDef, ArgStdKind, ElementDef, KeyValsKey, SyntaxDef};
use crate::lang::origin::{FlmDiagnostic, FlmSpan};
use crate::lang::rewrites::userdefs::diagnostics::{BadForeach, ForeachProblem};
use crate::lang::rewrites::userdefs::template::{
    is_placeholder, single_node, source_text_of, PlaceholderVocabulary, WrittenPlaceholder,
    TEMPLATE_PACKAGE_NAME,
};
use crate::lang::rewrites::userdefs::values::Shape;
use crate::lang::text::{chars_text, is_space};
use crate::model::element::ElementSpec;

/// The element type name of the macro `\Foreach`, `flm.userdefs.foreach`.
pub const FOREACH_ELEMENT: &str = "flm.userdefs.foreach";

/// The name of the macro `\Foreach`, without its backslash.
const FOREACH_MACRO: &str = "Foreach";

/// The positions of the arguments of `\Foreach`, in the order in which they are written.
const VARIABLE: usize = 0;
const LIST: usize = 1;
const BODY: usize = 3;

/// The name of the key-value argument of `\Foreach`.
const KEYS: &str = "keys";

/// One loop `\Foreach` of a compiled template
/// ([`CompiledTemplate::foreach`](super::CompiledTemplate::foreach)). Each node
/// identifier designates a node of the [tree](super::CompiledTemplate::tree) of this
/// template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Foreach {
    /// The name of the loop variable. A placeholder of the body that refers to it has the
    /// target [`PlaceholderTarget::LoopVariable`](super::PlaceholderTarget::LoopVariable)
    /// with this name.
    pub variable: String,
    /// The placeholder node of the list. It holds a reference
    /// ([`CompiledTemplate::placeholder`](super::CompiledTemplate::placeholder)) or applies a
    /// function ([`CompiledTemplate::function_call`](super::CompiledTemplate::function_call)).
    pub list: NodeId,
    /// The nodes of the join text `join`, between two items, in order; `None` where the key
    /// is not written.
    pub join: Option<Vec<NodeId>>,
    /// The nodes of the join text `join_last`, between the last two items of three or more,
    /// in order; `None` where the key is not written.
    pub join_last: Option<Vec<NodeId>>,
    /// The nodes of the join text `join_pair`, between the two items of exactly two, in
    /// order; `None` where the key is not written.
    pub join_pair: Option<Vec<NodeId>>,
    /// Whether the flag `skip_blank` is written: an item whose body is blank is left out.
    pub skip_blank: bool,
    /// The nodes of the body, in order.
    pub body: Vec<NodeId>,
}

impl Foreach {
    /// The join text between the item at position `index`, counted from 0, and the item
    /// before it, where the loop writes `count` items; `None` for the first item and where
    /// no key gives a text. `join_pair` falls back to `join_last`, and `join_last` to `join`.
    pub(super) fn join_before(&self, index: usize, count: usize) -> Option<&[NodeId]> {
        let join = self.join.as_deref();
        let join_last = self.join_last.as_deref().or(join);
        match index {
            0 => None,
            1 if count == 2 => self.join_pair.as_deref().or(join_last),
            _ if index + 1 == count => join_last,
            _ => join,
        }
    }
}

/// A loop variable, as the references of the body of its loop find it.
#[derive(Debug, Clone)]
pub(super) struct LoopVariable {
    pub(super) name: String,
    /// The shape of the items of the list.
    pub(super) shape: Shape,
}

/// The declaration of the macro `\Foreach` in the package of the template language, in
/// text and math modes.
pub(super) fn foreach_declaration() -> ElementDef {
    let element = ElementSpec::new(FOREACH_ELEMENT).docs("the loop `\\Foreach` of the template language");
    let keys = vec![
        KeyValsKey::new("join").docs("The text between two items."),
        KeyValsKey::new("join_last").docs("The text between the last two items of three or more."),
        KeyValsKey::new("join_pair").docs("The text between the two items of exactly two."),
        KeyValsKey::new("skip_blank")
            .docs("Whether an item whose body is blank is left out: a key without a value."),
    ];
    let args = vec![
        ArgDef::named("variable", ArgStdKind::CharsGroup),
        ArgDef::mandatory("list"),
        ArgDef::named(KEYS, ArgStdKind::KeyVals { plain_form: false, keys, additional_keys: false }),
        ArgDef::mandatory("body"),
    ];
    ElementDef::new(TEMPLATE_PACKAGE_NAME, [FOREACH_MACRO], SyntaxDef::Macro { args }, Arc::new(element))
        .modes([Mode::Text, Mode::Math])
}

/// Whether `node` is a use of `\Foreach`.
pub(super) fn is_foreach(node: &NodeRef<'_, Flm>) -> bool {
    node.callable_type().is_some() && node.ext().element.name.as_str() == FOREACH_ELEMENT
}

/// The loop variable that the `\Foreach` node `node` writes, with the whitespace around it
/// removed: its characters, or its source text where it holds anything else. `None` where
/// the argument is missing.
pub(super) fn written_variable(node: &NodeRef<'_, Flm>) -> Option<String> {
    let argument = node.argument_content_nodes(VARIABLE)?;
    let characters = chars_text(argument.iter());
    Some(characters.map_or_else(|| source_text_of(&argument), |text| text.trim_matches(is_space).to_string()))
}

/// Whether `name` has the form of a loop variable.
fn is_variable_name(name: &str) -> bool {
    name.starts_with(char::is_alphabetic)
        && name.chars().all(|c| c.is_alphabetic() || c.is_ascii_digit() || c == '_')
}

/// What [`read_foreach`] finds at one loop.
pub(super) struct ReadForeach<'t> {
    /// The loop; `None` where an argument is missing, which the parse reports, or where
    /// the list is not one placeholder.
    pub(super) foreach: Option<Foreach>,
    /// The loop variable for the references of the body. The name is the one written, and
    /// the shape is unknown where the list or the variable has a problem, so that a problem
    /// of the loop is not reported again at the placeholders of the body.
    pub(super) variable: LoopVariable,
    /// The nodes of the body.
    pub(super) body: Option<NodeSlice<'t, Flm>>,
}

/// Reads the `\Foreach` node `node` of the template of `definition`, whose placeholders are
/// resolved against `vocabulary`, the argument number offset `offset` and the variables
/// `enclosing` of the loops around the node. Adds the problems of the loop itself to
/// `diagnostics`; a reference that cannot be resolved is not among them.
pub(super) fn read_foreach<'t>(
    node: &NodeRef<'t, Flm>,
    definition: &str,
    vocabulary: &PlaceholderVocabulary,
    offset: usize,
    enclosing: &[LoopVariable],
    diagnostics: &mut Vec<FlmDiagnostic>,
) -> ReadForeach<'t> {
    let mut report_at = |span: FlmSpan, reason: ForeachProblem| {
        diagnostics.push(Diagnostic::error(BadForeach::new(definition, reason), span));
    };
    let mut report = |argument: usize, reason: ForeachProblem| {
        let written = node.argument_content_nodes(argument).and_then(|nodes| nodes.span());
        report_at(written.unwrap_or_else(|| node.span().clone()), reason);
    };

    let variable = written_variable(node);
    let variable_problem = variable.clone().and_then(|variable| {
        if !is_variable_name(&variable) {
            Some(ForeachProblem::InvalidVariable { variable })
        } else if enclosing.iter().any(|outer| outer.name == variable) {
            Some(ForeachProblem::VariableOfEnclosingLoop { variable })
        } else if vocabulary.has_name(&variable, offset) {
            Some(ForeachProblem::VariableIsPlaceholder { variable })
        } else {
            None
        }
    });
    let variable_accepted = variable_problem.is_none();
    if let Some(problem) = variable_problem {
        report(VARIABLE, problem);
    }

    let argument = node.argument_content_nodes(LIST);
    let list = argument.and_then(single_node).filter(is_placeholder);
    let mut shape = Shape::Unknown;
    if let (Some(argument), None) = (&argument, &list) {
        report(LIST, ForeachProblem::ListNotPlaceholder { list: source_text_of(argument) });
    }
    if let (Some(argument), Some(list)) = (&argument, &list) {
        // The reference that cannot be resolved is reported at its placeholder.
        let list_shape = match vocabulary.read(list, offset, enclosing) {
            WrittenPlaceholder::Reference { written, .. } => {
                vocabulary.resolve_in(&written, offset, enclosing).ok().map(|reference| reference.shape)
            }
            WrittenPlaceholder::Function { .. } => Some(Shape::Unknown),
        };
        if let Some(list_shape) = list_shape {
            match list_shape.items() {
                Some(items) if variable_accepted => shape = items,
                Some(_) => {}
                None => report(LIST, ForeachProblem::NotAList { list: source_text_of(argument) }),
            }
        }
    }

    let keys = read_keys(node, report_at);
    let body = node.argument_content_nodes(BODY);
    let foreach = match (&variable, &list, &body) {
        (Some(variable), Some(list), Some(body)) => Some(Foreach {
            variable: variable.clone(),
            list: list.id(),
            join: keys.join,
            join_last: keys.join_last,
            join_pair: keys.join_pair,
            skip_blank: keys.skip_blank,
            body: body.iter().map(|node| node.id()).collect(),
        }),
        _ => None,
    };
    ReadForeach { foreach, variable: LoopVariable { name: variable.unwrap_or_default(), shape }, body }
}

/// The keys of one loop.
#[derive(Default)]
struct Keys {
    join: Option<Vec<NodeId>>,
    join_last: Option<Vec<NodeId>>,
    join_pair: Option<Vec<NodeId>>,
    skip_blank: bool,
}

/// Reads the keys of the `\Foreach` node `node`, and passes each problem to `report`, with the
/// place of the key.
fn read_keys(node: &NodeRef<'_, Flm>, mut report: impl FnMut(FlmSpan, ForeachProblem)) -> Keys {
    let mut keys = Keys::default();
    // An argument that is written is a list: the declaration admits no plain form.
    let Ok(Some(KeyValsArgument::List(list))) = key_vals_argument(node, KEYS) else {
        return keys;
    };
    for entry in list.iter() {
        let mut report = |problem| report(entry.key_node().span().clone(), problem);
        // A key that holds a command has no text, and is named as it is written.
        let key = key_text(&entry).into_owned();
        let text = match key.as_str() {
            "join" => &mut keys.join,
            "join_last" => &mut keys.join_last,
            "join_pair" => &mut keys.join_pair,
            "skip_blank" => {
                keys.skip_blank = true;
                if entry.value().is_some() {
                    report(ForeachProblem::ValueNotAccepted { key });
                }
                continue;
            }
            _ => {
                report(ForeachProblem::UnknownKey { key });
                continue;
            }
        };
        match entry.value().and_then(|value| value.content()) {
            Some(content) => *text = Some(content.iter().map(|node| node.id()).collect()),
            None => report(ForeachProblem::MissingValue { key }),
        }
    }
    keys
}
