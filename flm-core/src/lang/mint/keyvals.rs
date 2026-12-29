//! Reading a key-value argument or a comma-separated argument back from a
//! parsed node: [`key_vals_argument`]. Checking the keys of a key-value
//! argument: [the check of the keys](self#the-check-of-the-keys).
//!
//! An argument declared as a key-value argument
//! ([`ArgStdKind::KeyVals`](super::ArgStdKind::KeyVals)) or as a
//! comma-separated argument
//! ([`ArgStdKind::CommaList`](super::ArgStdKind::CommaList)) is read as a list
//! during the parse, by techy's
//! [`KeyValsArgumentParser`](techy::core::constructs::KeyValsArgumentParser):
//! each entry, each key and each value is a node of the document's tree. The
//! [documentation of that parser](techy::core::constructs::KeyValsArgumentParser#the-tree-of-a-list)
//! shows the nodes.
//!
//! techy's reader, [`keyvals_argument`], returns the list as a view of those
//! nodes: the entries in the order written, and for each entry its key and,
//! when the key is written with `=`, its value. The reader takes the position
//! of the argument, and is to be called only for an argument that the list
//! parser read. [`key_vals_argument`] is that reader for an argument given by
//! its name, and it checks first that the argument is declared as a list.
//!
//! The list is data that the construct that declares the argument reads. The
//! parser reports what is wrong with the syntax of a list (content after a
//! value, a missing closing delimiter). A missing value, or a value that the
//! construct cannot read, is reported by the construct when it reads the
//! entries.
//!
//! # The check of the keys
//!
//! The keys that a use may write are stated by the declaration of the argument:
//! the declared [`keys`](super::ArgStdKind::KeyVals::keys), and any other key if
//! the argument accepts [additional
//! keys](super::ArgStdKind::KeyVals::additional_keys). An entry with another key
//! is reported as the Error [`UnknownKey`] (`flm.key-vals.unknown-key`) at the
//! entry, whichever construct declares the argument. The construct makes no check
//! of its own: it reads the keys it knows and skips every other entry. The
//! [value](super::value_reader) that the argument of a user definition gives to the
//! template leaves such an entry out.
//!
//! - Unless the argument accepts additional keys, an empty key (`[=x]`) and a
//!   key that holds a command are reported too: they are not declared keys. An
//!   entry in which nothing is written, such as a bare `~` or `{}` between
//!   commas, has no key.
//! - The value of a key that is itself declared as a key-value argument is
//!   checked in the same way.
//! - An argument written in its plain form has no entry, and an item of a
//!   comma-separated argument is not a key: neither is checked. `\ref{=x}`
//!   has the one target `=x`.
//! - A key written several times is not an error: the last entry counts.
//!
//! The entries of a use are final once every placeholder of a template around it is
//! replaced, and the check is made then. Two rewrites make it:
//!
//! - the [expand pass](crate::lang::rewrites::userdefs::expand), for each use of
//!   a definition that it replaces;
//! - the [block-structure pass](crate::lang::rewrites::blocks), for every other
//!   command and environment of the tree, which includes a use of a definition
//!   that the plan keeps. The recomposed LaTeX is written from trees that this pass
//!   does not lay out; the stage that keeps them as parsed
//!   ([`RAW`](crate::stdlib::features::blocks::RAW)) makes the check in its place.
//!
//! Some content is copied, and the copy goes through the rewrites again
//! ([`StageCx::resolve_value`](crate::core::run::StageCx::resolve_value)). A problem
//! in it is reported again with the copy. Two examples:
//!
//! - content that is shown away from its place, such as the title of a heading in a
//!   table of contents;
//! - in the recomposed LaTeX, the arguments of a use that is written expanded: an
//!   unknown key of `\includegraphics` in the argument of such a use is reported
//!   twice.
//!
//! A definition that passes its entries on (`\section[#{o}]{#2}`) accepts
//! additional keys; the command that receives an entry then reports it. The entries
//! that a placeholder gives have no place of their own in the source: such an entry
//! is reported at the use of the definition, and the trace of the diagnostic leads to
//! the placeholder in the template. The default value of an argument is checked when
//! the definition is compiled.
//!
//! ```
//! use std::sync::Arc;
//! use flm_core::lang::mint::{
//!     key_vals_argument, ArgDef, ArgStdKind, ElementDef, KeyValsKey, SyntaxDef,
//! };
//! use flm_core::lang::{build_language, parse_fragment, FlmSource, LangInputs, ParseOptions};
//! use flm_core::model::doc::FragmentLayout;
//! use flm_core::model::element::ElementSpec;
//! use flm_core::techy::extract::KeyValsArgument;
//!
//! // `\plot[…]`, with the declared keys `alt` and `draft`.
//! let keys = vec![KeyValsKey::new("alt"), KeyValsKey::new("draft")];
//! let options = ArgStdKind::KeyVals { plain_form: false, keys, additional_keys: false };
//! let mut inputs = LangInputs::new();
//! inputs.elements.push(ElementDef::new(
//!     "t",
//!     ["plot"],
//!     SyntaxDef::Macro { args: vec![ArgDef::named("options", options)] },
//!     Arc::new(ElementSpec::new("t.plot")),
//! ));
//! let lang = build_language(inputs);
//! let source = Arc::new(FlmSource::new(r"\plot[alt={Rise, then fall}, draft]"));
//! let fragment = parse_fragment(&lang, source, FragmentLayout::Inline, &ParseOptions::default())
//!     .expect("the input is shallow enough to parse");
//! let plot = fragment.tree().root().child(0).expect("the command");
//!
//! let Ok(Some(KeyValsArgument::List(list))) = key_vals_argument(&plot, "options") else {
//!     panic!("the argument is a list");
//! };
//! let alt = list.get("alt").expect("the key").value().expect("its value");
//! assert_eq!(alt.content().expect("a provided value").source_text(), Some("Rise, then fall"));
//! // A key written without `=` has no value.
//! assert!(list.get("draft").expect("the key").value().is_none());
//! ```

use std::fmt;

use techy::core::node::{NamedAccessError, NodeRef};
use techy::error::{Diagnostic, DiagnosticInfo};
use techy::extract::{ExtractError, KeyValsArgument, ParsedKeyValEntry, keyvals_argument};
use techy::source::SourceSpan;

use crate::lang::flm::{Flm, FlmCallableType};
use crate::lang::mint::specs::{arg_is_key_vals, list_at};
use crate::lang::mint::value_reader::{is_accepted, is_nothing_written, key_text};
use crate::lang::origin::{FlmDiagnostic, FlmSpan};

/// The error of [`key_vals_argument`]: why the argument cannot be read as a
/// list.
///
/// Each case is a fault of the program that asks, or of a program that
/// changed the tree, and none is caused by what a document writes: a parse
/// records a list of any content in the structure that the reader expects.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum KeyValsError {
    /// The node is not a macro, an environment or a special character
    /// sequence, or its declaration has no argument of the requested name.
    Argument(NamedAccessError),
    /// The argument is declared neither as a key-value argument nor as a
    /// comma-separated argument, so no list was recorded for it.
    NotAList {
        /// The requested name of the argument.
        name: String,
    },
    /// The nodes of the argument do not have the structure in which the
    /// parser records a list. techy's reader names the first node that does
    /// not fit.
    Structure(ExtractError),
}

impl fmt::Display for KeyValsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KeyValsError::Argument(error) => write!(f, "{error}"),
            KeyValsError::NotAList { name } => write!(
                f,
                "Argument ‘{name}’ is not a key-value argument or a comma-separated argument"
            ),
            KeyValsError::Structure(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for KeyValsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            KeyValsError::Argument(error) => Some(error),
            KeyValsError::NotAList { .. } => None,
            KeyValsError::Structure(error) => Some(error),
        }
    }
}

/// Reads the argument named `name` of `node`, a key-value argument
/// ([`ArgStdKind::KeyVals`](super::ArgStdKind::KeyVals)) or a comma-separated
/// argument ([`ArgStdKind::CommaList`](super::ArgStdKind::CommaList)), as the
/// list that the parser recorded.
///
/// The result is techy's view of the document's own nodes
/// ([`keyvals_argument`]); nothing is copied:
///
/// - `None` when the argument was not written;
/// - [`KeyValsArgument::Plain`] with the content nodes, for an argument
///   declared with a plain form that holds no comma and no `=` at its top
///   level, as `\item[My tag]`;
/// - [`KeyValsArgument::List`] otherwise: the entries in the order written,
///   repeated keys included
///   ([`iter`](techy::extract::ParsedKeyVals::iter)), or the last entry of a
///   key ([`get`](techy::extract::ParsedKeyVals::get)).
///
/// Of an entry, [`key`](techy::extract::ParsedKeyValEntry::key) is the text
/// of the key, and an error for a key that holds a command;
/// [`key_nodes`](techy::extract::ParsedKeyValEntry::key_nodes) are its nodes,
/// which are the item of a comma-separated argument; and
/// [`value`](techy::extract::ParsedKeyValEntry::value) is `None` for a key
/// written without `=`. The
/// [`content`](techy::extract::ParsedKeyValValue::content) of a value is the
/// nodes that the value's parser designated: for a value in the default form
/// ([`ArgStdKind::KeyValue`](super::ArgStdKind::KeyValue)), the content of
/// its `{…}` group, or the nodes up to the next comma without the whitespace
/// around them.
///
/// A value that is itself a list is read with techy's reader, from the node
/// of the value: `keyvals_argument(value.node(), 0)`.
///
/// # Errors
///
/// [`KeyValsError`], when `node` has no argument of that name, when the
/// argument is not declared as a list, and when its nodes do not have the
/// structure of a recorded list.
pub fn key_vals_argument<'t>(
    node: &NodeRef<'t, Flm>,
    name: &str,
) -> Result<Option<KeyValsArgument<'t, Flm>>, KeyValsError> {
    let callable = node.callable().ok_or(KeyValsError::Argument(NamedAccessError::NotACallable))?;
    let index = callable
        .arguments
        .iter()
        .position(|argument| argument.spec.name.as_deref() == Some(name))
        .ok_or_else(|| KeyValsError::Argument(NamedAccessError::UnknownArgumentName { name: name.into() }))?;
    if !arg_is_key_vals(node, index) {
        return Err(KeyValsError::NotAList { name: name.to_string() });
    }
    keyvals_argument(*node, index).map_err(KeyValsError::Structure)
}

/// The error that is reported when an entry of a key-value argument has a key
/// that the argument does not accept (`flm.key-vals.unknown-key`).
///
/// A command or an environment declares the keys of its key-value argument
/// ([`ArgStdKind::KeyVals`](super::ArgStdKind::KeyVals)): `\section` declares
/// `numbered`, `toc`, `alt` and `pdfbookmark`, so `\section[tco=false]{One}` is
/// reported. See [the check of the keys](self#the-check-of-the-keys) for the
/// rule and for the passes that apply it.
///
/// Reported at the entry, once for each entry. An entry that a placeholder of a
/// template gives (`\section[#{o}]{#2}`) is reported at the use of the definition,
/// with a trace to the placeholder. The entry stays in the document tree, and
/// nothing reads it. An unknown key in the default value of an argument
/// of a user definition is reported when the definition is compiled, and the
/// definition is refused.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(id = "flm.key-vals.unknown-key")]
pub struct UnknownKey {
    /// The key: its text, or its source text for a key that holds a command.
    /// Empty for an entry without a key (`=x`).
    pub key: String,
    /// The command or the environment that takes the argument, as the author
    /// wrote it (`\section`, `enumerate`).
    pub command: String,
    /// The key whose value is the list that holds the entry, or `None` for an
    /// entry of the argument itself.
    pub within: Option<String>,
    /// The keys that the argument, or the list, declares, in the order of the
    /// declaration.
    pub declared: Vec<String>,
}

impl fmt::Display for UnknownKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let UnknownKey { key, command, within, declared } = self;
        match key.as_str() {
            "" => write!(f, "Missing key before ‘=’ in ")?,
            key => write!(f, "Unknown key ‘{key}’ of ")?,
        }
        if let Some(within) = within {
            write!(f, "the value of key ‘{within}’ of ")?;
        }
        write!(f, "‘{command}’")?;
        match declared.as_slice() {
            [] => Ok(()),
            [only] => write!(f, ": the only key is ‘{only}’"),
            [keys @ .., last] => write!(f, ": the keys are ‘{}’ and ‘{last}’", keys.join("’, ‘")),
        }
    }
}

/// Returns an [`UnknownKey`] error for each entry of the key-value arguments of
/// `node` that has a key the argument does not accept, by the rule of [the check of the
/// keys](self#the-check-of-the-keys), in the order written. The lists that are
/// the values of keys are included, at any depth; the commands written in the
/// arguments of `node` are not. `command` is the name of the command or
/// environment `node` in the errors.
///
/// A key that holds a placeholder is passed over: `node` then stands in a
/// template, and its entries are final only at a use.
pub(crate) fn unknown_keys(node: &NodeRef<'_, Flm>, command: &str) -> Vec<FlmDiagnostic> {
    let mut errors = Vec::new();
    for index in 0..node.arguments().map_or(0, |arguments| arguments.len()) {
        unknown_keys_of_list(node, index, command, None, &mut errors);
    }
    errors
}

/// Adds the errors of [`unknown_keys`] for the argument at position `index` of
/// `node`: a command, or the node of the value of the key `within`. The function
/// calls itself for a list that is a value, so its depth is that of the
/// declaration.
fn unknown_keys_of_list(
    node: &NodeRef<'_, Flm>,
    index: usize,
    command: &str,
    within: Option<&str>,
    errors: &mut Vec<FlmDiagnostic>,
) {
    let Some(values) = list_at(node, index).and_then(|list| list.record.values.as_ref()) else {
        return;
    };
    let Ok(Some(KeyValsArgument::List(list))) = keyvals_argument(*node, index) else {
        return;
    };
    let declared = || values.declared.iter().filter_map(|value| value.spec.name.as_deref());
    for entry in list.iter().filter(|entry| !is_nothing_written(entry) && !has_placeholder_in_key(entry)) {
        if !is_accepted(&entry, declared(), values.additional_keys) {
            let condition = UnknownKey {
                key: key_text(&entry).into_owned(),
                command: command.to_string(),
                within: within.map(str::to_string),
                declared: declared().map(str::to_string).collect(),
            };
            errors.push(Diagnostic::error(condition, entry_span(&entry)));
        } else if let Some(value) = entry.value() {
            unknown_keys_of_list(&value.node(), 0, command, Some(&key_text(&entry)), errors);
        }
    }
}

/// Whether an entry of a key-value argument of `node` has a key that holds a placeholder of
/// a template, so that its key is known only at a use. `node` may be the node of a value
/// that is itself a list.
pub(crate) fn has_key_known_at_use(node: &NodeRef<'_, Flm>) -> bool {
    (0..node.arguments().map_or(0, |arguments| arguments.len())).any(|index| {
        list_at(node, index).is_some_and(|list| list.record.values.is_some())
            && matches!(
                keyvals_argument(*node, index),
                Ok(Some(KeyValsArgument::List(list))) if list.iter().any(|entry| has_placeholder_in_key(&entry))
            )
    })
}

/// Whether the key of `entry` holds a placeholder of a template.
fn has_placeholder_in_key(entry: &ParsedKeyValEntry<'_, Flm>) -> bool {
    entry.key_node().descendants().any(|node| node.callable_type() == Some(FlmCallableType::Placeholder))
}

/// The place of `entry` in the source, without the separator after it.
fn entry_span(entry: &ParsedKeyValEntry<'_, Flm>) -> FlmSpan {
    let key = entry.key_node().span().clone();
    match entry.value().map(|value| value.node().span().clone()) {
        Some(value) if value.same_source(&key) && value.end() >= key.start() => {
            SourceSpan::new(key.source(), key.start()..value.end())
        }
        _ => key,
    }
}
