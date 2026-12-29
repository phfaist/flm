//! This module defines [`SchemaChecker`], the interface of a checker of JSON Schemas,
//! which a program gives to the library to check a value written as data against its
//! schema.
//!
//! A JSON Schema states the form of a value written as data: its type, the keys of a
//! map, the items of a list, the texts it accepts. The library describes settings
//! with such schemas ([`SettingsDecl::json_schema`](crate::core::settings::SettingsDecl::json_schema)),
//! and the marks of [`settings`](crate::core::settings) are keywords of them. A field
//! of a document's metadata is declared with the JSON Schema of its value
//! ([`FieldDecl`](crate::stdlib::features::metadata::FieldDecl)), and
//! [`DocMeta::read`](crate::stdlib::features::metadata::DocMeta::read) checks the value
//! of each declared field with the checker it is given.
//!
//! A [`SchemaChecker`] checks a value against a schema and returns every
//! [`SchemaProblem`] of the value, each with the [path](ValuePath) of the value at
//! fault and a sentence for a person to read, or an [`InvalidSchema`] when the schema
//! itself is not valid.
//!
//! This crate implements no checker: a checker of JSON Schema is a large piece of code,
//! and a program chooses its own. The crate `flm-host` implements one
//! (`flm_host::schema::JsonSchemaChecker`).
//!
//! # Examples
//!
//! A checker that accepts every value:
//!
//! ```
//! use flm_core::core::schema::{InvalidSchema, SchemaChecker, SchemaProblem};
//! use serde_json::{Value, json};
//!
//! struct AcceptAll;
//!
//! impl SchemaChecker for AcceptAll {
//!     fn check(&self, _schema: &Value, _value: &Value) -> Result<Vec<SchemaProblem>, InvalidSchema> {
//!         Ok(Vec::new())
//!     }
//! }
//!
//! let problems = AcceptAll.check(&json!({"type": "string"}), &json!(3)).unwrap();
//! assert!(problems.is_empty());
//! ```

use std::fmt;

use serde_json::Value;

/// Checks a value against a JSON Schema.
///
/// A checker reads the schema on its own: a reference in the schema (`$ref`) leads to a
/// part of the same schema. The keywords whose names begin with `x-flm-`, the marks of
/// [`settings`](crate::core::settings) among them, state nothing about the form of a
/// value, and a checker ignores them.
pub trait SchemaChecker: Send + Sync {
    /// Returns the problems of `value` under `schema`, in the order the checker finds
    /// them; none when the value is valid.
    ///
    /// # Errors
    ///
    /// An [`InvalidSchema`] when `schema` is not a valid JSON Schema, or refers to a
    /// schema the checker cannot read.
    fn check(&self, schema: &Value, value: &Value) -> Result<Vec<SchemaProblem>, InvalidSchema>;
}

/// A problem of a value under its schema: where it is, and what is wrong. It is
/// displayed as its [`detail`](SchemaProblem::detail).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaProblem {
    /// The value at fault, inside the checked value: for a missing key, the map that
    /// lacks it.
    pub path: ValuePath,
    /// The problem, as a sentence for a person to read.
    pub detail: String,
}

impl fmt::Display for SchemaProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.detail)
    }
}

/// A schema that is not a valid JSON Schema: where it is wrong, and what is wrong. It is
/// displayed as its [`detail`](InvalidSchema::detail).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidSchema {
    /// The part of the schema at fault, inside the schema; the schema itself when the
    /// checker cannot place the fault.
    pub path: ValuePath,
    /// The problem, as a sentence for a person to read.
    pub detail: String,
}

impl fmt::Display for InvalidSchema {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.detail)
    }
}

impl std::error::Error for InvalidSchema {}

/// Where a value is inside another: the steps down to it ([`ValueStep`]), outermost
/// first; none for the value itself. It is displayed as the steps joined by `.`
/// (`author.0.name`), and as `.` alone when it has no step.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ValuePath {
    /// The steps, outermost first.
    pub steps: Vec<ValueStep>,
}

/// One step into a value: an item of a list, or the value of a key of a map. The steps
/// of a [`ValuePath`], and of a path in the metadata
/// ([`MetaPath`](crate::stdlib::features::metadata::MetaPath)).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ValueStep {
    /// The item at this position in a list, counted from 0.
    Index(usize),
    /// The value of this key in a map.
    Key(String),
}

impl fmt::Display for ValuePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.steps.is_empty() {
            return f.write_str(".");
        }
        for (position, step) in self.steps.iter().enumerate() {
            if position > 0 {
                f.write_str(".")?;
            }
            match step {
                ValueStep::Index(index) => write!(f, "{index}")?,
                ValueStep::Key(key) => f.write_str(key)?,
            }
        }
        Ok(())
    }
}
