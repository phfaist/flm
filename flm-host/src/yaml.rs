//! Reading a YAML text into values that keep the place at which each is written.
//!
//! [`read`] reads a text into a [`Node`]: a value of plain data ([`NodeValue`]) with its
//! [`Place`] in the file, where each part of a list or of a map is a node with a place of its
//! own. A program that finds a problem in one of the values can thus say where the value is
//! written. A text that cannot be read gives a [`YamlError`], which has a place too.
//!
//! The front matter of a document, the manifest of an extension, a data file of an extension,
//! a bibliography file and a setting given on the command line are read with this function.
//! The module [`seed`](crate::seed) reads the keys of a front matter from the node.
//!
//! This module is given text and reads no file.

use std::fmt;

use saphyr::{LoadableYamlNode, MarkedYaml, Marker, Scalar, YamlData};
use serde_json::{Map, Number, Value};

use crate::place::Place;

/// A problem found in a YAML text, or in one of the values read from it: its place and its
/// message. The functions of the module [`seed`](crate::seed) return it too, for each problem
/// of a front matter. Its `Display` text is [`detail`](YamlError::detail).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YamlError {
    /// Where in the file the problem is, when it is known.
    pub place: Option<Place>,
    /// The problem, as a text for a reader.
    pub detail: String,
}

impl YamlError {
    /// Returns the problem `detail`, at `place`.
    pub fn at(place: Place, detail: impl Into<String>) -> YamlError {
        YamlError { place: Some(place), detail: detail.into() }
    }

    /// Returns the problem, without the opening that [`read`] gives a text that is not
    /// valid YAML ("the text must be valid YAML: "), for a message that words that rule
    /// itself.
    pub fn yaml_detail(&self) -> &str {
        self.detail.strip_prefix(INVALID_YAML).unwrap_or(&self.detail)
    }
}

/// The opening of the problem of a text that is not valid YAML, before the YAML reader's
/// own reason.
const INVALID_YAML: &str = "the text must be valid YAML: ";

impl fmt::Display for YamlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.detail)
    }
}

impl std::error::Error for YamlError {}

/// A value read from YAML ([`read`]), with the place in the file where it is
/// written; the parts of a list or a map are nodes with places of their own.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// The value.
    pub value: NodeValue,
    /// Where the value is written.
    pub place: Place,
}

/// The value of a [`Node`]: one of the shapes of plain data.
#[derive(Debug, Clone, PartialEq)]
pub enum NodeValue {
    /// No value (`null`, `~`, or nothing).
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A number.
    Number(Number),
    /// A text.
    Text(String),
    /// A list of values.
    List(Vec<Node>),
    /// A map from a key to a value, in the order written.
    Map(Vec<(String, Node)>),
}

impl Node {
    /// Returns the value as JSON data, without the places.
    pub fn to_json(&self) -> Value {
        match &self.value {
            NodeValue::Null => Value::Null,
            NodeValue::Bool(value) => Value::Bool(*value),
            NodeValue::Number(value) => Value::Number(value.clone()),
            NodeValue::Text(value) => Value::String(value.clone()),
            NodeValue::List(items) => Value::Array(items.iter().map(Node::to_json).collect()),
            NodeValue::Map(entries) => Value::Object(
                entries.iter().map(|(key, node)| (key.clone(), node.to_json())).collect::<Map<_, _>>(),
            ),
        }
    }

    /// Returns the entries of a map, in the order written, or `None` for a value of
    /// another shape.
    pub fn entries(&self) -> Option<&[(String, Node)]> {
        match &self.value {
            NodeValue::Map(entries) => Some(entries),
            _ => None,
        }
    }

    /// Returns the value under `key`, when the node is a map that holds that key.
    pub fn get(&self, key: &str) -> Option<&Node> {
        self.entries()?.iter().find(|(name, _)| name == key).map(|(_, node)| node)
    }

    /// Returns the value at `path`, a list of keys followed through nested maps.
    pub fn at<'n>(&'n self, path: &[&str]) -> Option<&'n Node> {
        path.iter().try_fold(self, |node, key| node.get(key))
    }

    /// Returns the text, when the value is a text.
    pub fn as_text(&self) -> Option<&str> {
        match &self.value {
            NodeValue::Text(text) => Some(text),
            _ => None,
        }
    }
}

/// Reads `text`, YAML that starts at line `first_line` of its file (the front matter's
/// text, or a whole manifest of an extension), into a [`Node`]. Empty text reads as a null value,
/// and so does a value written as nothing (`logo:` alone on its line), as YAML reads it.
///
/// Each value's place is where its text begins; for a text written between quotes, it is
/// the first character after the quote. Its column counts bytes from the start of the line,
/// as every column the host reports does (the YAML reader counts characters, and this
/// function converts each column it gives). A place inside a text, such as the place of a
/// problem in the document's title, is counted from the text's place, byte by byte, which
/// is exact for a text written on one line, plain or between quotes, up to its first escape
/// sequence. It is not exact after an escape sequence in a text between double quotes
/// (`\\` is two characters in the file and one in the text) or after a doubled quote in a
/// text between single quotes, nor inside a text written over several lines or as a block
/// (`|`, `>`), whose lines YAML joins or re-indents.
///
/// # Errors
///
/// A [`YamlError`] when the text is not valid YAML, placed where the YAML reader found the
/// problem, and one for a part this function does not accept: an alias (`*name`), and a
/// number that is not finite (`.nan`, `.inf`), which JSON data cannot hold. A tag
/// (`!name`) is ignored: the value is read as if it had none. Only the first YAML document
/// of the text is read.
pub fn read(text: &str, first_line: u32) -> Result<Node, YamlError> {
    // The reader is `saphyr`, which gives every value the place it is written at, so that a
    // problem with any value is reported there: `serde_yaml_ng` places only its own errors,
    // and `serde-saphyr` needs a newer Rust than this workspace's minimum.
    let read = ReadText::new(text);
    let documents = MarkedYaml::load_from_str(text).map_err(|error| YamlError {
        place: Some(read.place(error.marker(), first_line - 1)),
        detail: format!("{INVALID_YAML}{}", error.info()),
    })?;
    match documents.first() {
        None => Ok(Node { value: NodeValue::Null, place: Place { line: first_line, column: 1 } }),
        Some(document) => node_of(document, first_line - 1, &read),
    }
}

/// A count of the YAML reader's as a line or a column. The reader counts lines from 1
/// and columns from 0; the caller adds 1 to a column.
fn narrow(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// The text that [`read`] reads, with the byte offset of each of its characters, to turn a
/// place the YAML reader gives into a [`Place`] whose column counts bytes.
struct ReadText<'t> {
    text: &'t str,
    /// The byte offset of each character of `text`, then the length of `text`.
    offsets: Vec<usize>,
}

impl<'t> ReadText<'t> {
    fn new(text: &'t str) -> ReadText<'t> {
        let offsets = text.char_indices().map(|(offset, _)| offset).chain([text.len()]).collect();
        ReadText { text, offsets }
    }

    /// The place of the reader's `marker`, its line moved down by `lines` and its column
    /// counted from 1 in bytes.
    fn place(&self, marker: &Marker, lines: u32) -> Place {
        // The reader gives the marker's position in the text and its column, both counted
        // in characters from 0: the line starts that many characters before the marker. A
        // marker outside the text, which the reader does not give, keeps its column in
        // characters.
        let column = marker
            .index()
            .checked_sub(marker.col())
            .and_then(|start| Some(self.offsets.get(marker.index())? - self.offsets.get(start)?));
        Place { line: narrow(marker.line()) + lines, column: narrow(column.unwrap_or(marker.col())) + 1 }
    }

    /// Whether the character at the reader's `marker` is a quote, `'` or `"`.
    fn quote_at(&self, marker: &Marker) -> bool {
        self.offsets.get(marker.index()).is_some_and(|&offset| self.text[offset..].starts_with(['\'', '"']))
    }

    /// Whether the reader's `marker` is where it places an empty text written as a
    /// block: on the block's header (`|`, `>`), after it, or at the start of a line,
    /// spaces and tabs aside.
    fn at_block(&self, marker: &Marker) -> bool {
        self.offsets.get(marker.index()).is_some_and(|&offset| {
            let before = self.text[..offset].trim_end_matches([' ', '\t']);
            let header = before.trim_end_matches(|c: char| c == '-' || c == '+' || c.is_ascii_digit());
            self.text[offset..].starts_with(['|', '>'])
                || before.is_empty()
                || before.ends_with(['\n', '\r'])
                || header.ends_with(['|', '>'])
        })
    }
}

/// The node of a value the YAML reader gives, its lines moved down by `lines`; `read` is
/// the text read.
///
/// The place of a text written between quotes is that of its first character, after the
/// quote, where the reader gives the quote's.
fn node_of(yaml: &MarkedYaml<'_>, lines: u32, read: &ReadText<'_>) -> Result<Node, YamlError> {
    let quoted = matches!(yaml.data, YamlData::Value(Scalar::String(_))) && read.quote_at(&yaml.span.start);
    let mut place = read.place(&yaml.span.start, lines);
    if quoted {
        // The quote is one byte.
        place.column = place.column.saturating_add(1);
    }
    let value = match &yaml.data {
        // A value written as nothing (`logo:` alone on its line) is null, as YAML reads
        // it; the reader gives the empty text, which an empty text between quotes or
        // written as a block (`|`, `>`, placed on the line after it) is.
        YamlData::Value(Scalar::String(text))
            if text.is_empty() && !quoted && !read.at_block(&yaml.span.start) =>
        {
            NodeValue::Null
        }
        YamlData::Value(scalar) => scalar_of(scalar, place)?,
        YamlData::Representation(text, _, _) => NodeValue::Text(text.to_string()),
        YamlData::Sequence(items) => {
            NodeValue::List(items.iter().map(|item| node_of(item, lines, read)).collect::<Result<_, _>>()?)
        }
        YamlData::Mapping(entries) => {
            let mut map = Vec::with_capacity(entries.len());
            for (key, value) in entries {
                let key = match &key.data {
                    YamlData::Value(Scalar::String(text)) => text.to_string(),
                    _ => node_of(key, lines, read)?.to_json().to_string(),
                };
                map.push((key, node_of(value, lines, read)?));
            }
            NodeValue::Map(map)
        }
        // A tag is dropped, and the value read as if it had none.
        YamlData::Tagged(_, inner) => return node_of(inner, lines, read),
        YamlData::Alias(_) | YamlData::BadValue => {
            return Err(YamlError::at(place, "a value must be plain data: a text, a number, `true`, `false`, an empty value, a list or a map; \
                 a YAML alias (`*name`) is not accepted"));
        }
    };
    Ok(Node { value, place })
}

/// The value of a YAML scalar written at `place`.
fn scalar_of(scalar: &Scalar<'_>, place: Place) -> Result<NodeValue, YamlError> {
    Ok(match scalar {
        Scalar::Null => NodeValue::Null,
        Scalar::Boolean(value) => NodeValue::Bool(*value),
        Scalar::Integer(value) => NodeValue::Number((*value).into()),
        Scalar::FloatingPoint(value) => match Number::from_f64(value.into_inner()) {
            Some(number) => NodeValue::Number(number),
            None => return Err(YamlError::at(place, "a number must be finite")),
        },
        Scalar::String(text) => NodeValue::Text(text.to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_that_is_not_finite_is_refused_at_its_place() {
        for value in [".nan", ".inf", "-.inf"] {
            let error = read(&format!("a: 1\nb: {value}\n"), 2).unwrap_err();
            assert_eq!(error.place, Some(Place { line: 3, column: 4 }), "{value}");
        }
    }

    #[test]
    fn a_tag_is_dropped_and_its_value_read() {
        let node = read("title: !custom Hello\n", 1).unwrap();
        assert_eq!(node.get("title").and_then(Node::as_text), Some("Hello"));
    }

    #[test]
    fn text_that_is_not_yaml_is_placed_in_the_file() {
        let error = read("title: [a\n", 2).unwrap_err();
        assert!(error.place.unwrap().line >= 2);
    }

    #[test]
    fn a_place_s_column_counts_bytes_on_a_line_with_characters_beyond_ascii() {
        // `é`, `à` and `ç` are one character and two bytes each.
        let node = read("title: Café\nflm: {features: {}, éé: 1}\nsee: [\"àb\", 'ç', x]\n", 2).unwrap();
        assert_eq!(node.get("title").unwrap().place, Place { line: 2, column: 8 });
        assert_eq!(node.at(&["flm", "éé"]).unwrap().place, Place { line: 3, column: 27 });
        let NodeValue::List(items) = &node.get("see").unwrap().value else { panic!("a list") };
        let places: Vec<Place> = items.iter().map(|item| item.place).collect();
        assert_eq!(places, [Place { line: 4, column: 8 }, Place { line: 4, column: 15 }, Place { line: 4, column: 20 }]);
        // A problem the YAML reader finds is placed the same way.
        let error = read("a: 1\nb: [é, }\n", 1).unwrap_err();
        assert_eq!(error.place, Some(Place { line: 2, column: 9 }));
    }
}
