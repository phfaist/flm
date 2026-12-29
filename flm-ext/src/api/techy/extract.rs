//! Mirrors techy's extraction helpers, reached as [`flm_core::techy::extract`]:
//! key-value lists.
//!
//! An argument declared as a key-value argument
//! ([`ArgStdKind::KeyVals`](crate::api::lang::mint::ArgStdKind::KeyVals)) or as
//! a comma-separated argument
//! ([`ArgStdKind::CommaList`](crate::api::lang::mint::ArgStdKind::CommaList)) is
//! read as a list during the parse. [`keyvals_argument`] returns that list, a
//! [`ParsedKeyVals`]: each entry, key and value is a node of the document. The
//! function [`key_vals_argument`](crate::api::lang::mint::key_vals_argument)
//! returns the same for an argument given by its name.
//!
//! [`parse_keyval_drop_annotations`] reads content that an extension splits
//! itself, which no argument declares as a list. Its [`KeyVals`] holds copies
//! of the nodes it was given.
//!
//! [`parsed_keyvals`](flm_core::techy::extract::parsed_keyvals) is not
//! mirrored: an extension reaches every list through its argument.

use flm_core::lang::Flm;
use flm_core::techy::extract::{ExtractError, KeyValsArgument as CoreKeyValsArgument};

use crate::adapter::node::{KeyValsFacade, ParsedKeyValsFacade};
use crate::api::techy::node::Node;
use crate::runtime::ExtError;
use crate::sealed::{Sealed, Token};

/// Mirrors [`KeyValsArgument`](flm_core::techy::extract::KeyValsArgument): what
/// a key-value argument holds, a list of entries or a plain value. What
/// differs: across a binding `{"plain": nodes}` or `{"list": list}`.
pub enum KeyValsArgument<'t> {
    /// The argument is a plain value, as in `\item[My tag]`: its content nodes.
    Plain(Vec<Box<dyn Node<'t> + 't>>),
    /// The argument is a list, as in `\item[tag=x, draft]`.
    List(Box<dyn ParsedKeyVals<'t> + 't>),
}

impl<'t> KeyValsArgument<'t> {
    /// `argument`, read from an argument of `node`, over nodes of the tree of
    /// `node`.
    pub(crate) fn of(node: &dyn Node<'t>, argument: CoreKeyValsArgument<'_, Flm>) -> KeyValsArgument<'t> {
        match argument {
            CoreKeyValsArgument::Plain(content) => {
                KeyValsArgument::Plain(content.iter().map(|content| node.relative(Token::new(), content.id())).collect())
            }
            CoreKeyValsArgument::List(list) => {
                KeyValsArgument::List(Box::new(ParsedKeyValsFacade::new(node.relative(Token::new(), list.list().id()))))
            }
        }
    }
}

/// Mirrors [`keyvals_argument`](flm_core::techy::extract::keyvals_argument):
/// the list, or the plain value, of the argument `index` of `node`; `None` for
/// an argument that was not written, and for an empty value without
/// delimiters, as in `[style=]`. A value that is itself a list is read this
/// way, from the node of the value ([`ParsedKeyValValue::node`]) with the index
/// `0`. What differs: an `ExtractError` is [`ExtError::Core`], of kind
/// `extract`.
///
/// Only for an argument that is read as a list during the parse. The function
/// does not check this: the `{…}` argument of another parser, as in
/// `\emph{a,b}`, is returned as a plain value, whose content is not split. The
/// function [`key_vals_argument`](crate::api::lang::mint::key_vals_argument)
/// checks the declaration of the argument.
///
/// # Errors
///
/// The node has no such argument, the argument has content that is not inside a
/// group, or a list does not have the structure of a list
/// ([`ExtError::Core`]).
pub fn keyvals_argument<'t>(node: &dyn Node<'t>, index: usize) -> Result<Option<KeyValsArgument<'t>>, ExtError> {
    let argument = flm_core::techy::extract::keyvals_argument(node.core_node_ref(Token::new()), index)
        .map_err(|error| extract_error(&error))?;
    Ok(argument.map(|argument| KeyValsArgument::of(node, argument)))
}

/// An `ExtractError` as the extension API reports it.
pub(crate) fn extract_error(error: &ExtractError) -> ExtError {
    ExtError::Core { kind: "extract".to_string(), detail: error.to_string(), data: serde_json::Value::Null }
}

/// Mirrors [`ParsedKeyVals`](flm_core::techy::extract::ParsedKeyVals): a
/// key-value list of a parsed tree, whose entries are in the order written,
/// repeated keys included. What differs: a façade; [`iter`](ParsedKeyVals::iter)
/// answers a list. `'t` is the lifetime of the tree, as for [`Node`].
///
/// The trait is sealed: the adapter alone implements it.
pub trait ParsedKeyVals<'t>: Sealed {
    /// Mirrors [`ParsedKeyVals::list`](flm_core::techy::extract::ParsedKeyVals::list):
    /// the group node of the list.
    fn list(&self) -> Box<dyn Node<'t> + 't>;

    /// Mirrors [`ParsedKeyVals::len`](flm_core::techy::extract::ParsedKeyVals::len).
    fn len(&self) -> usize;

    /// Mirrors [`ParsedKeyVals::is_empty`](flm_core::techy::extract::ParsedKeyVals::is_empty).
    fn is_empty(&self) -> bool;

    /// Mirrors [`ParsedKeyVals::entry`](flm_core::techy::extract::ParsedKeyVals::entry):
    /// the entry at position `i`.
    fn entry(&self, i: usize) -> Option<Box<dyn ParsedKeyValEntry<'t> + 't>>;

    /// Mirrors [`ParsedKeyVals::iter`](flm_core::techy::extract::ParsedKeyVals::iter).
    /// What differs: a list.
    fn iter(&self) -> Vec<Box<dyn ParsedKeyValEntry<'t> + 't>>;

    /// Mirrors [`ParsedKeyVals::get`](flm_core::techy::extract::ParsedKeyVals::get):
    /// the last entry of key `key`.
    fn get(&self, key: &str) -> Option<Box<dyn ParsedKeyValEntry<'t> + 't>>;
}

/// Mirrors [`ParsedKeyValEntry`](flm_core::techy::extract::ParsedKeyValEntry):
/// one entry of a [`ParsedKeyVals`], its key and, when it has one, its value.
/// What differs: a façade. `'t` is the lifetime of the tree, as for [`Node`].
///
/// The trait is sealed: the adapter alone implements it.
pub trait ParsedKeyValEntry<'t>: Sealed {
    /// Mirrors [`ParsedKeyValEntry::node`](flm_core::techy::extract::ParsedKeyValEntry::node):
    /// the group node of the entry.
    fn node(&self) -> Box<dyn Node<'t> + 't>;

    /// Mirrors [`ParsedKeyValEntry::key_node`](flm_core::techy::extract::ParsedKeyValEntry::key_node):
    /// the group node of the key.
    fn key_node(&self) -> Box<dyn Node<'t> + 't>;

    /// Mirrors [`ParsedKeyValEntry::key_nodes`](flm_core::techy::extract::ParsedKeyValEntry::key_nodes):
    /// the nodes of the key, which are the item of a comma-separated argument.
    /// What differs: a list, which crosses a binding as a sequence of nodes.
    fn key_nodes(&self) -> Vec<Box<dyn Node<'t> + 't>>;

    /// Mirrors [`ParsedKeyValEntry::key`](flm_core::techy::extract::ParsedKeyValEntry::key):
    /// the text of the key. What differs: owned text.
    ///
    /// # Errors
    ///
    /// The key contains a command, and so has no text ([`ExtError::Core`], of
    /// kind `extract`).
    fn key(&self) -> Result<String, ExtError>;

    /// Mirrors [`ParsedKeyValEntry::value`](flm_core::techy::extract::ParsedKeyValEntry::value):
    /// the value, or `None` for a key written without `=`.
    fn value(&self) -> Option<Box<dyn ParsedKeyValValue<'t> + 't>>;
}

/// Mirrors [`ParsedKeyValValue`](flm_core::techy::extract::ParsedKeyValValue):
/// the value of a [`ParsedKeyValEntry`], an argument that the parser of the key
/// read. What differs: a façade;
/// [`spec`](flm_core::techy::extract::ParsedKeyValValue::spec) and
/// [`ext`](flm_core::techy::extract::ParsedKeyValValue::ext) are not mirrored,
/// since the specification and the extension data of an argument have no
/// façade. `'t` is the lifetime of the tree, as for [`Node`].
///
/// The trait is sealed: the adapter alone implements it.
pub trait ParsedKeyValValue<'t>: Sealed {
    /// Mirrors [`ParsedKeyValValue::node`](flm_core::techy::extract::ParsedKeyValValue::node):
    /// the node of the value, whose argument `0` is the value. Its element is
    /// [`KEY_VALS_VALUE`](crate::api::lang::structural::KEY_VALS_VALUE).
    fn node(&self) -> Box<dyn Node<'t> + 't>;

    /// Mirrors [`ParsedKeyValValue::nodes`](flm_core::techy::extract::ParsedKeyValValue::nodes):
    /// all nodes of the value, the `=` and the delimiters included. `None` only
    /// if the node records its argument as absent, which the parser never does:
    /// only a program that builds or changes the tree can. What differs: a
    /// list, which crosses a binding as a sequence of nodes.
    fn nodes(&self) -> Option<Vec<Box<dyn Node<'t> + 't>>>;

    /// Mirrors [`ParsedKeyValValue::content`](flm_core::techy::extract::ParsedKeyValValue::content):
    /// the content nodes of the value. `None` in the same case as for
    /// [`nodes`](Self::nodes). What differs: a list, which crosses a binding as a
    /// sequence of nodes.
    fn content(&self) -> Option<Vec<Box<dyn Node<'t> + 't>>>;
}

/// Mirrors [`parse_keyval_drop_annotations`](flm_core::techy::extract::parse_keyval_drop_annotations):
/// reads `nodes`, content that an extension splits itself, as a key-value
/// list. An argument declared as a list is read with [`keyvals_argument`]. What
/// differs: the nodes are the extension API's, and must be consecutive siblings
/// of one tree; an `ExtractError` is [`ExtError::Core`].
///
/// # Errors
///
/// The nodes are not consecutive siblings of one tree
/// ([`ExtError::Argument`]), or they do not read as a key-value list
/// ([`ExtError::Core`]).
pub fn parse_keyval_drop_annotations<'t>(nodes: &[Box<dyn Node<'t> + 't>]) -> Result<Box<dyn KeyVals<'t> + 't>, ExtError> {
    let method = "parse_keyval_drop_annotations";
    let not_a_run = || ExtError::Argument {
        method: method.to_string(),
        detail: "the nodes must be consecutive children of one node".to_string(),
    };
    let refs: Vec<_> = nodes.iter().map(|node| node.core_node_ref(Token::new())).collect();
    let Some(first) = refs.first() else {
        return Ok(Box::new(KeyValsFacade::empty()));
    };
    let tree = first.tree();
    let start = first.id().index();
    let consecutive = refs
        .iter()
        .enumerate()
        .all(|(i, node)| std::ptr::eq(node.tree(), tree) && node.id().index() == start + i);
    if !consecutive {
        return Err(not_a_run());
    }
    let range = u32::try_from(start).ok().zip(u32::try_from(start + refs.len()).ok()).ok_or_else(not_a_run)?;
    let slice = tree.slice(range.0..range.1).ok_or_else(not_a_run)?;
    let list = flm_core::techy::extract::parse_keyval_drop_annotations(slice)
        .map_err(|error| extract_error(&error))?;
    Ok(Box::new(KeyValsFacade::new(list)))
}

/// Mirrors [`KeyVals`](flm_core::techy::extract::KeyVals): a key-value list
/// read from content that an extension split itself. What differs: a façade;
/// [`iter`](KeyVals::iter) answers a list. The list owns the nodes of its
/// values, so `'t`, the lifetime of the nodes its entries answer, is not bound
/// to the tree it was read from.
///
/// The trait is sealed: the adapter alone implements it.
pub trait KeyVals<'t>: Sealed {
    /// Mirrors [`KeyVals::len`](flm_core::techy::extract::KeyVals::len).
    fn len(&self) -> usize;

    /// Mirrors [`KeyVals::is_empty`](flm_core::techy::extract::KeyVals::is_empty).
    fn is_empty(&self) -> bool;

    /// Mirrors [`KeyVals::keyval`](flm_core::techy::extract::KeyVals::keyval):
    /// the entry at position `i`.
    fn keyval(&self, i: usize) -> Option<Box<dyn KeyValEntry<'t> + 't>>;

    /// Mirrors [`KeyVals::get`](flm_core::techy::extract::KeyVals::get): the
    /// entry of key `key`.
    fn get(&self, key: &str) -> Option<Box<dyn KeyValEntry<'t> + 't>>;

    /// Mirrors [`KeyVals::iter`](flm_core::techy::extract::KeyVals::iter).
    /// What differs: a list.
    fn iter(&self) -> Vec<Box<dyn KeyValEntry<'t> + 't>>;
}

/// Mirrors [`KeyValEntry`](flm_core::techy::extract::KeyValEntry): one entry
/// of a [`KeyVals`]. What differs: a façade; its value nodes are nodes of
/// the tree the key-value list owns, kept alive as long as a node of it is.
///
/// The trait is sealed: the adapter alone implements it.
pub trait KeyValEntry<'t>: Sealed {
    /// Mirrors [`KeyValEntry::key`](flm_core::techy::extract::KeyValEntry::key).
    /// What differs: owned text.
    fn key(&self) -> String;

    /// Mirrors [`KeyValEntry::value`](flm_core::techy::extract::KeyValEntry::value).
    /// What differs: a list.
    fn value(&self) -> Option<Vec<Box<dyn Node<'t> + 't>>>;

    /// Mirrors [`KeyValEntry::value_content`](flm_core::techy::extract::KeyValEntry::value_content).
    /// What differs: a list.
    fn value_content(&self) -> Option<Vec<Box<dyn Node<'t> + 't>>>;
}

fn _object_safe(
    _: &dyn KeyVals<'_>,
    _: &dyn KeyValEntry<'_>,
    _: &dyn ParsedKeyVals<'_>,
    _: &dyn ParsedKeyValEntry<'_>,
    _: &dyn ParsedKeyValValue<'_>,
) {
}
