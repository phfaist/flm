//! The values that the arguments of a use give to a template:
//! [`ArgumentValueReader`].
//!
//! In a use of a [user definition](crate::lang::rewrites::userdefs::Definition),
//! the value of an argument is [content](TemplateValue::Content): the nodes
//! that the author writes in it. A kind of argument whose syntax is a structure
//! can give another value, which a template then reads by a path (`#{o.alt}`),
//! by a loop `\Foreach`, or with a [placeholder
//! function](crate::lang::rewrites::userdefs::function). The parser object of
//! the kind states it
//! ([`FlmArgumentParser::value_reader`](super::FlmArgumentParser::value_reader)).
//! Two of the standard kinds do:
//!
//! - A **comma-separated argument**
//!   ([`ArgStdKind::CommaList`](super::ArgStdKind::CommaList)) gives a
//!   [list](TemplateValue::List). Each item is content. An item in which nothing
//!   is written is left out.
//! - A **key-value argument**
//!   ([`ArgStdKind::KeyVals`](super::ArgStdKind::KeyVals)) gives a
//!   [map](TemplateValue::Map): one entry for each key that the use writes. If the
//!   use writes a key several times, the last one counts. The value of a key is
//!   content, or what the kind declared for the value of this key gives; a key
//!   written without `=` has the value `true`, and `key=` gives empty content.
//!   The text of a key is its characters, or its source text for a key that
//!   contains a command; it is empty for `=x`. An entry in which nothing is
//!   written (`~` or `{}` alone) is left out, and so is an entry with a key that
//!   the argument does not accept. An argument that the use writes in
//!   the [plain form](super::ArgStdKind::KeyVals::plain_form) (`\item[My tag]`) is
//!   content.
//!
//! The content of an item or of a key is a tree of its own
//! ([`copy_run_into_value`]). Its nodes keep their positions in the document.
//!
//! The map of a use holds only the keys that the use writes. Its [shape](Shape)
//! admits the keys that the argument declares, and every key where the argument
//! accepts [additional keys](super::ArgStdKind::KeyVals::additional_keys). A
//! template that reads another key is refused. An entry of a use with a key that
//! the argument does not accept is reported by the [check of the
//! keys](super::keyvals#the-check-of-the-keys) and is not in the map: neither the
//! template, nor a command that receives the entries of the map, nor a placeholder
//! function reads it.

use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

use techy::core::node::{NodeRef, NodeSlice};
use techy::extract::{
    ExtractError, KeyValsArgument, ParsedKeyValEntry, ParsedKeyVals, keyvals_argument,
};

use crate::lang::copy::{copy_run_into_value, CopyError, ValueContent};
use crate::lang::flm::Flm;
use crate::lang::guard::GuardPolicy;
use crate::lang::mint::decl::KeyValsKey;
use crate::lang::rewrites::userdefs::values::{position_of, Shape, StatedShape, TemplateValue};
use crate::lang::text::is_blank;

/// Reads the value of an argument, for a kind of argument whose value in a use of a user
/// definition is not content. See the [module documentation](self).
///
/// The parser object of an argument returns its value reader from
/// [`FlmArgumentParser::value_reader`](super::FlmArgumentParser::value_reader).
/// The [template language](crate::lang::rewrites::userdefs::template) then checks the
/// references to the argument against [`shape`](ArgumentValueReader::shape) when it
/// compiles a template, and reads the value of each use with
/// [`read`](ArgumentValueReader::read). A default value of the argument is written in a
/// definition as the content between the [`delimiters`](ArgumentValueReader::delimiters);
/// it is parsed as an argument of the declared kind, and then read by the same method.
pub trait ArgumentValueReader: fmt::Debug + Send + Sync {
    /// Returns the shape of the values that [`read`](ArgumentValueReader::read) returns,
    /// against which the template compiler checks the paths below the argument and the loops
    /// over it.
    fn shape(&self) -> Shape;

    /// Returns the opening and the closing delimiter that a use writes around the content of
    /// the argument.
    fn delimiters(&self) -> (char, char);

    /// Returns the value of the argument at position `index` of `node` (counting from zero),
    /// which this kind declares and `node` writes.
    ///
    /// `node` is the node of a use, the node of a value of a key-value argument (whose one
    /// argument is the value), or a node that holds a default value. `guard` is the
    /// [recursion guard](crate::lang::guard) policy for the copies of content.
    ///
    /// # Errors
    ///
    /// Returns an [`ArgumentValueError`] if the nodes of the argument do not have the
    /// structure that the parser of this kind records, or if the copy of content fails.
    fn read(
        &self,
        node: &NodeRef<'_, Flm>,
        index: usize,
        guard: GuardPolicy,
    ) -> Result<TemplateValue, ArgumentValueError>;
}

/// The error of [`ArgumentValueReader::read`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ArgumentValueError {
    /// The nodes of the argument do not have the structure that the parser of the argument
    /// records. This is a fault of a program that changed the tree: no document causes it.
    Structure(ExtractError),
    /// The copy of the content of an item or of a key failed, for instance because the content
    /// is nested more deeply than the recursion guard allows.
    Copy(CopyError),
}

impl fmt::Display for ArgumentValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArgumentValueError::Structure(error) => write!(f, "{error}"),
            ArgumentValueError::Copy(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for ArgumentValueError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ArgumentValueError::Structure(error) => Some(error),
            ArgumentValueError::Copy(error) => Some(error),
        }
    }
}

impl From<ExtractError> for ArgumentValueError {
    fn from(error: ExtractError) -> ArgumentValueError {
        ArgumentValueError::Structure(error)
    }
}

impl From<CopyError> for ArgumentValueError {
    fn from(error: CopyError) -> ArgumentValueError {
        ArgumentValueError::Copy(error)
    }
}

/// The text of the key of `entry`: its characters, or its source text for a key that
/// contains a command.
pub(crate) fn key_text<'t>(entry: &ParsedKeyValEntry<'t, Flm>) -> Cow<'t, str> {
    entry.key().unwrap_or_else(|_| {
        let written = entry.key_nodes().source_text().map(|text| text.trim().to_string());
        Cow::Owned(written.unwrap_or_default())
    })
}

/// Whether nothing is written in `entry`, an entry of a key-value argument: it has no value,
/// and its key is empty (`{}`) or whitespace alone, such as `~`, which the parser records as
/// the content of a key.
pub(crate) fn is_nothing_written(entry: &ParsedKeyValEntry<'_, Flm>) -> bool {
    entry.value().is_none()
        && (key_text(entry).is_empty()
            || entry.key_nodes().iter().all(|node| node.is_comment() || is_blank(&node)))
}

/// Whether a key-value argument that declares the keys `declared`, and also accepts any other
/// key if `additional_keys` is true, accepts the key of `entry`. An empty key and a key that
/// contains a command are not declared keys.
///
/// The check of the keys reports the entries for which this is false, and the value of the
/// argument leaves them out.
pub(crate) fn is_accepted<'k>(
    entry: &ParsedKeyValEntry<'_, Flm>,
    mut declared: impl Iterator<Item = &'k str>,
    additional_keys: bool,
) -> bool {
    additional_keys || entry.key().is_ok_and(|key| declared.any(|name| name == key))
}

/// The value reader of the two standard kinds that the list parser of techy reads.
#[derive(Debug)]
pub(super) struct ListValueReader {
    delimiters: (char, char),
    /// The shape of the map of a key-value argument, with the keys that it accepts. `None`
    /// for a comma-separated argument, whose value is a list.
    entries: Option<EntriesShape>,
}

impl ListValueReader {
    /// The reader of a comma-separated argument between `delimiters`.
    pub(super) fn of_items(delimiters: (char, char)) -> ListValueReader {
        ListValueReader { delimiters, entries: None }
    }

    /// The reader of a key-value argument between `delimiters`, with the declared keys `keys`,
    /// which also accepts any other key if `additional_keys` is true.
    pub(super) fn of_entries(
        delimiters: (char, char),
        keys: &[KeyValsKey],
        additional_keys: bool,
    ) -> ListValueReader {
        ListValueReader { delimiters, entries: Some(EntriesShape { keys: keys.into(), additional_keys }) }
    }

    /// The value of the entries `list`, or of an argument without any entry for `None`.
    fn value_of(
        &self,
        list: Option<&ParsedKeyVals<'_, Flm>>,
        guard: GuardPolicy,
    ) -> Result<TemplateValue, ArgumentValueError> {
        let entries = list.into_iter().flat_map(ParsedKeyVals::iter);
        let Some(EntriesShape { keys, additional_keys }) = &self.entries else {
            let items = entries
                .filter(|entry| entry.key_nodes().iter().any(|node| !node.is_comment()))
                .map(|entry| content(entry.key_nodes(), entry.key_node(), guard))
                .collect::<Result<_, _>>()?;
            return Ok(TemplateValue::List(items));
        };
        let mut map: Vec<(String, TemplateValue)> = Vec::new();
        let is_read = |entry: &ParsedKeyValEntry<'_, Flm>| {
            let declared = keys.iter().map(|key| key.name.as_str());
            !is_nothing_written(entry) && is_accepted(entry, declared, *additional_keys)
        };
        for entry in entries.filter(is_read) {
            let key = key_text(&entry);
            let value = entry_value(&entry, keys, guard)?;
            match map.iter_mut().find(|(known, _)| *known == key) {
                Some((_, known)) => *known = value,
                None => map.push((key.into_owned(), value)),
            }
        }
        Ok(TemplateValue::Map(map))
    }
}

impl ArgumentValueReader for ListValueReader {
    fn shape(&self) -> Shape {
        match &self.entries {
            Some(entries) => Shape::stated(entries.clone()),
            None => Shape::stated(ItemsShape),
        }
    }

    fn delimiters(&self) -> (char, char) {
        self.delimiters
    }

    fn read(
        &self,
        node: &NodeRef<'_, Flm>,
        index: usize,
        guard: GuardPolicy,
    ) -> Result<TemplateValue, ArgumentValueError> {
        match keyvals_argument(*node, index)? {
            Some(KeyValsArgument::Plain(nodes)) => content(nodes, *node, guard),
            Some(KeyValsArgument::List(list)) => self.value_of(Some(&list), guard),
            // The value of a key that is written `key=` and declared as a list.
            None => self.value_of(None, guard),
        }
    }
}

/// The declaration of the key `name` among `keys`: the first one, which is the one that
/// minting builds.
fn declared<'k>(keys: &'k [KeyValsKey], name: &str) -> Option<&'k KeyValsKey> {
    keys.iter().find(|key| key.name == name)
}

/// The value of the key of `entry`, in an argument that declares the keys `keys`.
fn entry_value(
    entry: &ParsedKeyValEntry<'_, Flm>,
    keys: &[KeyValsKey],
    guard: GuardPolicy,
) -> Result<TemplateValue, ArgumentValueError> {
    let Some(value) = entry.value() else {
        return Ok(TemplateValue::Bool(true));
    };
    // The specification that the value was read with is named after the declared key. A key
    // that a placeholder of a default value gives was not known when the value was read, so
    // the text of the key does not tell how its value is recorded.
    let declaration = value.spec().name.as_deref().and_then(|name| declared(keys, name));
    if let Some(reader) = declaration.and_then(|key| key.value.kind.value_reader()) {
        return reader.read(&value.node(), 0, guard);
    }
    match value.content() {
        Some(nodes) => content(nodes, value.node(), guard),
        None => copy_of(&[], value.node(), guard),
    }
}

/// The nodes `nodes`, a part of the argument that `anchor` belongs to, as content.
fn content(
    nodes: NodeSlice<'_, Flm>,
    anchor: NodeRef<'_, Flm>,
    guard: GuardPolicy,
) -> Result<TemplateValue, ArgumentValueError> {
    copy_of(&nodes.iter().collect::<Vec<_>>(), anchor, guard)
}

fn copy_of(
    nodes: &[NodeRef<'_, Flm>],
    anchor: NodeRef<'_, Flm>,
    guard: GuardPolicy,
) -> Result<TemplateValue, ArgumentValueError> {
    Ok(TemplateValue::Content(copy_run_into_value(nodes, &anchor, ValueContent::Own, guard)?))
}

/// The shape of the value of a comma-separated argument: a list of content.
#[derive(Debug)]
struct ItemsShape;

impl StatedShape for ItemsShape {
    fn step(&self, step: &str) -> Option<Shape> {
        position_of(step).map(|_| Shape::Content)
    }

    fn items(&self) -> Option<Shape> {
        Some(Shape::Content)
    }
}

/// The shape of the value of a key-value argument: a map that may have the declared keys, and
/// any other key where the argument accepts additional keys.
#[derive(Debug, Clone)]
struct EntriesShape {
    keys: Arc<[KeyValsKey]>,
    additional_keys: bool,
}

impl StatedShape for EntriesShape {
    fn step(&self, step: &str) -> Option<Shape> {
        match declared(&self.keys, step) {
            Some(key) => Some(key.value.kind.value_reader().map_or(Shape::Content, |reader| reader.shape())),
            None => self.additional_keys.then_some(Shape::Content),
        }
    }

    fn items(&self) -> Option<Shape> {
        None
    }
}
