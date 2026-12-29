//! The authors at any path of the metadata, read in their standard form with types of the
//! feature's own ([`Author::list`]); and the metadata as a compose template reads it
//! ([`template_value`]).

use serde_json::{Map, Value};

use crate::core::schema::ValueStep;

use super::data::{AFFILIATION_KEY, AUTHOR_KEY, DATE_KEY, EMAIL_KEY, NAME_KEY, NOTE_KEY, TITLE_KEY};
use super::{DocMeta, MetaPath, MetaText};

/// One text of an author: its path in the metadata, and the
/// text as written, with its place.
pub(super) struct OwnText {
    pub path: MetaPath,
    pub text: MetaText,
}

/// One author: the name, the affiliations, the email address, the notes, and every other
/// key of the author's map.
pub(super) struct Author {
    pub name: OwnText,
    pub affiliations: Vec<OwnText>,
    pub email: Option<OwnText>,
    pub notes: Vec<OwnText>,
    pub other: Map<String, Value>,
}

/// A value that does not have the form expected of it in the standard form of the authors: its
/// path, and the form expected there, as a message says it.
pub(super) struct WrongForm {
    pub path: MetaPath,
    pub expected: &'static str,
}

impl Author {
    /// Returns the authors at `path` in `meta`, a value in the standard form of the authors
    /// ([`data`](super::data)): one author, or a list of authors. `None` where the metadata
    /// holds no value at `path`.
    ///
    /// # Errors
    ///
    /// The first value found that does not have the form expected of it.
    pub fn list(meta: &DocMeta, path: &MetaPath) -> Option<Result<Vec<Author>, WrongForm>> {
        Some(match meta.value_at(path)? {
            Value::Array(items) => items_of(path, items).map(|path| Author::at(meta, path)).collect(),
            _ => Author::at(meta, path.clone()).map(|author| vec![author]),
        })
    }

    /// Returns the author at `path`: a text, the author's name, or a map holding `name`.
    fn at(meta: &DocMeta, path: MetaPath) -> Result<Author, WrongForm> {
        let expected = "a text, or a map with the key ‘name’";
        let entries = match meta.value_at(&path) {
            Some(Value::Object(entries)) if entries.contains_key(NAME_KEY) => entries,
            Some(Value::Object(_)) => return Err(WrongForm { path, expected }),
            _ => {
                return Ok(Author {
                    name: text(meta, path, expected)?,
                    affiliations: Vec::new(),
                    email: None,
                    notes: Vec::new(),
                    other: Map::new(),
                })
            }
        };
        let at = |key: &str| path.then(ValueStep::Key(key.to_string()));
        let email = entries.contains_key(EMAIL_KEY).then(|| text(meta, at(EMAIL_KEY), "a text"));
        let other = (entries.iter())
            .filter(|(key, _)| ![NAME_KEY, AFFILIATION_KEY, EMAIL_KEY, NOTE_KEY].contains(&key.as_str()))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        Ok(Author {
            name: text(meta, at(NAME_KEY), "a text")?,
            affiliations: texts(meta, at(AFFILIATION_KEY))?,
            email: email.transpose()?,
            notes: texts(meta, at(NOTE_KEY))?,
            other,
        })
    }
}

/// Returns the path of each item of `items`, the list at `path`.
fn items_of(path: &MetaPath, items: &[Value]) -> impl Iterator<Item = MetaPath> {
    let path = path.clone();
    (0..items.len()).map(move |index| path.then(ValueStep::Index(index)))
}

/// Returns the text at `path`, where `expected` is the form expected.
fn text(meta: &DocMeta, path: MetaPath, expected: &'static str) -> Result<OwnText, WrongForm> {
    match meta.text_at(&path) {
        Some(text) => Ok(OwnText { path, text }),
        None => Err(WrongForm { path, expected }),
    }
}

/// Returns the texts at `path`: one text, or a list of texts; none where the metadata holds
/// no value there.
fn texts(meta: &DocMeta, path: MetaPath) -> Result<Vec<OwnText>, WrongForm> {
    match meta.value_at(&path) {
        Some(Value::Array(items)) => items_of(&path, items).map(|path| text(meta, path, "a text")).collect(),
        Some(_) => Ok(vec![text(meta, path, "a text, or a list of texts")?]),
        None => Ok(Vec::new()),
    }
}

/// Returns the document's metadata `meta` as the map that a compose template reads as
/// `metadata`: every key as written, in the order written, except for the values of three
/// keys that have the form that the feature's default fields give them ([`data`](super::data)):
/// `title` and `date` are each given as a text, a number or a truth value as the text it is
/// written as; and `author` is given as a list with one map per author, with the keys `name`,
/// `affiliation` (a list), `email` (if the author has one), `note` (a list), and the author's
/// other keys, each text in the same way. A value of another form, which a source of settings
/// allows by declaring another field for the key, is given as written.
///
/// # Examples
///
/// ```
/// use flm_core::core::schema::{InvalidSchema, SchemaChecker, SchemaProblem};
/// use flm_core::stdlib::features::metadata::{template_value, DeclaredFields, DocMeta};
/// use serde_json::{json, Value};
///
/// struct AcceptAll;
/// impl SchemaChecker for AcceptAll {
///     fn check(&self, _: &Value, _: &Value) -> Result<Vec<SchemaProblem>, InvalidSchema> {
///         Ok(Vec::new())
///     }
/// }
///
/// let data = json!({"author": "Ada", "date": 2026});
/// let fields = DeclaredFields::defaults();
/// let meta = DocMeta::read(&fields, data.as_object().unwrap(), |_| None, &AcceptAll).unwrap();
/// assert_eq!(
///     template_value(&meta),
///     json!({"author": [{"name": "Ada", "affiliation": [], "note": []}], "date": "2026"}),
/// );
/// ```
pub fn template_value(meta: &DocMeta) -> Value {
    let written = |(key, value): (&String, &Value)| {
        let path = MetaPath::of(key.as_str());
        let read = match key.as_str() {
            TITLE_KEY | DATE_KEY => meta.text_at(&path).map(|text| Value::String(text.text)),
            AUTHOR_KEY => (Author::list(meta, &path).and_then(Result::ok))
                .map(|authors| Value::Array(authors.iter().map(author_value).collect())),
            _ => None,
        };
        (key.clone(), read.unwrap_or_else(|| value.clone()))
    };
    Value::Object(meta.data().iter().map(written).collect())
}

/// Returns `author` as a compose template reads it (see [`template_value`]).
fn author_value(author: &Author) -> Value {
    let texts =
        |texts: &[OwnText]| Value::Array(texts.iter().map(|text| Value::String(text.text.text.clone())).collect());
    let mut map = Map::new();
    map.insert(String::from(NAME_KEY), Value::String(author.name.text.text.clone()));
    map.insert(String::from(AFFILIATION_KEY), texts(&author.affiliations));
    if let Some(email) = &author.email {
        map.insert(String::from(EMAIL_KEY), Value::String(email.text.text.clone()));
    }
    map.insert(String::from(NOTE_KEY), texts(&author.notes));
    for (key, value) in &author.other {
        map.insert(key.clone(), value.clone());
    }
    Value::Object(map)
}
