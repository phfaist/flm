//! The metadata written as data, and how a program reads it into the document's
//! [`DocMeta`] with [`DocMeta::read`].
//!
//! The metadata is a map from a root key to its value. A key that a field declares
//! ([`fields`](super::fields)) has the form that the field's JSON Schema states; the
//! value of any other key is kept as written, and nothing checks it.
//!
//! The configuration of the `metadata` feature declares four fields by default
//! ([`MetadataConfig`](super::MetadataConfig)):
//!
//! | Key | Its value |
//! |---|---|
//! | [`TITLE_KEY`] (`title`) | one text |
//! | [`AUTHOR_KEY`] (`author`) | one author, or a list of authors |
//! | [`DATE_KEY`] (`date`) | one text |
//! | [`ABSTRACT_KEY`] (`abstract`) | one text, laid out as blocks |
//!
//! The form of an author stated here is the standard form of the authors, which the command
//! `\authorbylines` reads ([`bylines`](super::bylines)).
//!
//! An author is a text, the author's name, or a map:
//!
//! | Key | Its value |
//! |---|---|
//! | [`NAME_KEY`] (`name`) | one text; required |
//! | [`AFFILIATION_KEY`] (`affiliation`) | one text, or a list of texts |
//! | [`EMAIL_KEY`] (`email`) | one text, a plain address |
//! | [`NOTE_KEY`] (`note`) | one text, or a list of texts |
//! | any other key | any data, kept as written |
//!
//! ```yaml
//! author:
//!   - name: 'Ada Lovelace'
//!     affiliation: ['University of X', 'Institute of Y']
//!     email: 'ada@example.com'
//!     note: 'Corresponding author'
//!   - 'Grace Hopper'
//! ```
//!
//! Where a text is expected, except for the abstract, a number or a truth value is accepted
//! and read as the text it is written as (`date: 2026` is the text `2026`). The texts are FLM,
//! parsed when the document is processed, except the email address, which is not parsed.

use std::collections::BTreeMap;
use std::fmt;

use serde_json::{Map, Value};

use crate::core::schema::{InvalidSchema, SchemaChecker, ValueStep};
use crate::model::names::FeatureName;

use super::{DeclaredFields, DocMeta, MetaPlace};

/// The key of the title, `title`: one text.
pub const TITLE_KEY: &str = "title";

/// The key of the authors, `author`: one author, or a list of authors, each a text
/// (the author's name) or a map (see the [module documentation](self)).
pub const AUTHOR_KEY: &str = "author";

/// The key of the date, `date`: one text, as the author writes the date.
pub const DATE_KEY: &str = "date";

/// The key of the abstract, `abstract`: one text, laid out as blocks.
pub const ABSTRACT_KEY: &str = "abstract";

/// The key of an author's name in an author's map, `name`: one text, required.
pub const NAME_KEY: &str = "name";

/// The key of an author's affiliations in an author's map, `affiliation`: one text,
/// or a list of texts.
pub const AFFILIATION_KEY: &str = "affiliation";

/// The key of an author's email address in an author's map, `email`: one text, a
/// plain address.
pub const EMAIL_KEY: &str = "email";

/// The key of the notes about an author in an author's map, `note`: one text, or a
/// list of texts.
pub const NOTE_KEY: &str = "note";

/// Where a value is in the metadata's data: its key, then the steps from the key's
/// value down to the value ([`ValueStep`]). It is displayed as the key and the steps
/// joined by `.`: `author.1` for the second author of a list, `author.0.affiliation`
/// for the affiliations of the first, and the key alone for the key's own value.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MetaPath {
    /// The key.
    pub key: String,
    /// The steps from the key's value down to the value, outermost first; none for
    /// the key's own value.
    pub steps: Vec<ValueStep>,
}

impl MetaPath {
    /// Returns the path of the value of `key`.
    pub fn of(key: impl Into<String>) -> MetaPath {
        MetaPath { key: key.into(), steps: Vec::new() }
    }

    /// Returns the path one step further down, at `step`.
    pub fn then(&self, step: ValueStep) -> MetaPath {
        let mut path = self.clone();
        path.steps.push(step);
        path
    }
}

impl fmt::Display for MetaPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.key)?;
        for step in &self.steps {
            match step {
                ValueStep::Index(index) => write!(f, ".{index}")?,
                ValueStep::Key(key) => write!(f, ".{key}")?,
            }
        }
        Ok(())
    }
}

/// A problem found when the metadata is read ([`DocMeta::read`]): a value that breaks the
/// schema of its field, or a field whose schema is not a valid JSON Schema.
///
/// A value's problem is displayed as the checker's sentence, then the path of the value in
/// brackets: `Missing key ‘name’ [at ‘author.1’]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetaDataError {
    /// A value of a declared field breaks the field's schema.
    Value {
        /// The value at fault: for a missing key, the map that lacks it.
        path: MetaPath,
        /// The problem, as the checker states it: a sentence for a person to read,
        /// which does not name the path.
        detail: String,
    },
    /// The schema of a declared field is not a valid JSON Schema, or refers to a schema
    /// the checker cannot read. Found when the metadata holds the field's key.
    Schema {
        /// The field's key.
        key: String,
        /// The feature that declares the field.
        feature: FeatureName,
        /// What is wrong with the schema, as the checker states it.
        invalid: InvalidSchema,
    },
}

impl fmt::Display for MetaDataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MetaDataError::Value { path, detail } => write!(f, "{detail} [at ‘{path}’]"),
            MetaDataError::Schema { key, feature, invalid } if invalid.path.steps.is_empty() => write!(
                f,
                "Misconfigured metadata field ‘{key}’ of feature ‘{feature}’: {}",
                invalid.detail
            ),
            MetaDataError::Schema { key, feature, invalid } => write!(
                f,
                "Misconfigured metadata field ‘{key}’ of feature ‘{feature}’: {} [at ‘{}’ in its schema]",
                invalid.detail, invalid.path
            ),
        }
    }
}

impl std::error::Error for MetaDataError {}

impl DocMeta {
    /// Returns the metadata written as `data`, a map from a key to its value, read with
    /// the declared fields `fields` and checked by `checker`.
    ///
    /// The value of each declared key is checked against the key's schema; the value of
    /// every other key is kept as written, unchecked. `place_of` returns where each value
    /// is written, when the caller knows it: the metadata keeps the place of each text, so
    /// that a problem in a text is reported there ([`DocMeta::text_at`]).
    ///
    /// This is the only way to make a `DocMeta` that holds something: every `DocMeta`
    /// agrees with the fields it was read with. A program that builds metadata in Rust
    /// writes it as JSON data.
    ///
    /// # Errors
    ///
    /// Every problem, with its path: a [`MetaDataError::Value`] for each problem the
    /// checker finds in the value of a declared key, and a [`MetaDataError::Schema`] for a
    /// declared key whose schema the checker finds not valid.
    ///
    /// # Examples
    ///
    /// With a checker that accepts every value (the crate `flm-host` has one that checks):
    ///
    /// ```
    /// use flm_core::core::schema::{InvalidSchema, SchemaChecker, SchemaProblem};
    /// use flm_core::stdlib::features::metadata::{DeclaredFields, DocMeta, MetaPath, MetaPlace};
    /// use serde_json::{json, Value};
    ///
    /// struct AcceptAll;
    /// impl SchemaChecker for AcceptAll {
    ///     fn check(&self, _: &Value, _: &Value) -> Result<Vec<SchemaProblem>, InvalidSchema> {
    ///         Ok(Vec::new())
    ///     }
    /// }
    ///
    /// let data = json!({
    ///     "title": "On \\emph{flexible} markup",
    ///     "author": [{"name": "Ada", "affiliation": "University of X"}, "Grace"],
    ///     "date": 2026,
    ///     "keywords": ["markup"],
    /// });
    /// let place_of = |path: &MetaPath| {
    ///     Some(MetaPlace::new("paper.flm", if path.key == "title" { 2 } else { 3 }, 8))
    /// };
    /// let fields = DeclaredFields::defaults();
    /// let meta = DocMeta::read(&fields, data.as_object().unwrap(), place_of, &AcceptAll).unwrap();
    /// let title = meta.text_at(&MetaPath::of("title")).unwrap();
    /// assert_eq!(title.place.unwrap().line, 2);
    /// assert_eq!(meta.text_at(&MetaPath::of("date")).unwrap().text, "2026");
    /// assert_eq!(meta.data()["keywords"], json!(["markup"]));
    /// ```
    pub fn read(
        fields: &DeclaredFields,
        data: &Map<String, Value>,
        place_of: impl Fn(&MetaPath) -> Option<MetaPlace>,
        checker: &dyn SchemaChecker,
    ) -> Result<DocMeta, Vec<MetaDataError>> {
        let mut errors = Vec::new();
        for (key, value) in data {
            let Some(field) = fields.get(key) else { continue };
            match checker.check(field.schema(), value) {
                Ok(problems) => errors.extend(problems.into_iter().map(|problem| MetaDataError::Value {
                    path: MetaPath { key: key.clone(), steps: problem.path.steps },
                    detail: problem.detail,
                })),
                Err(invalid) => {
                    errors.push(MetaDataError::Schema { key: key.clone(), feature: field.feature().clone(), invalid })
                }
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        let mut places = BTreeMap::new();
        for (key, value) in data {
            record_places(&MetaPath::of(key.as_str()), value, &place_of, &mut places);
        }
        Ok(DocMeta { data: data.clone(), places })
    }
}

/// Records into `places` the place of every text, number and truth value in `value`, the
/// value at `path`, that `place_of` knows.
fn record_places(
    path: &MetaPath,
    value: &Value,
    place_of: &dyn Fn(&MetaPath) -> Option<MetaPlace>,
    places: &mut BTreeMap<MetaPath, MetaPlace>,
) {
    match value {
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                record_places(&path.then(ValueStep::Index(index)), item, place_of, places);
            }
        }
        Value::Object(entries) => {
            for (key, entry) in entries {
                record_places(&path.then(ValueStep::Key(key.clone())), entry, place_of, places);
            }
        }
        Value::Null => {}
        _ => {
            if let Some(place) = place_of(path) {
                places.insert(path.clone(), place);
            }
        }
    }
}
