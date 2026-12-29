//! This module defines [`JsonSchemaChecker`], a checker of JSON Schemas built on the
//! crate `jsonschema`, which implements the interface [`SchemaChecker`] of `flm_core`.
//! A session of this crate passes it to [`read_metadata`](crate::seed::read_metadata),
//! which checks the value of each declared field of a document's metadata with it.
//!
//! The checker reads the drafts of JSON Schema that the crate `jsonschema` reads, and the
//! draft 2020-12 when a schema states none. It fetches no schema: a reference (`$ref`) to
//! a schema outside the checked one, at an address on the network or in a file, makes the
//! schema not valid. The keyword `format` states nothing about the form of a value, in
//! every draft, as the draft 2020-12 says; the keywords `contentEncoding` and
//! `contentMediaType` are checked in a schema of the draft 7 only. The keywords that the
//! checker does not know, the marks `x-flm-*` among them, are ignored.
//!
//! Each [`SchemaProblem`] is a sentence for the person who wrote the value, in the terms
//! of the data: a text, a number, a list, a map, a key. Its path is the value the
//! problem is about:
//!
//! - a missing key, at the map that lacks it;
//! - an unknown key, one problem for each, at that key;
//! - a value refused by every alternative of `anyOf` or `oneOf`: when exactly one
//!   alternative accepts the value's type, the problems of the value under that
//!   alternative, each at its own path; otherwise one problem at the value, which names
//!   the types the alternatives accept.
//!
//! An [`InvalidSchema`] is at the part of the schema at fault: for a reference that
//! cannot be followed, the part that holds the reference, or the schema itself when the
//! checker cannot find it.
//!
//! # Examples
//!
//! ```
//! use flm_core::core::schema::{SchemaChecker, ValueStep};
//! use flm_host::schema::JsonSchemaChecker;
//! use serde_json::json;
//!
//! let schema = json!({
//!     "type": "object",
//!     "properties": {"pages": {"type": "integer", "minimum": 1}},
//! });
//! let problems = JsonSchemaChecker.check(&schema, &json!({"pages": "twelve"})).unwrap();
//! assert_eq!(problems.len(), 1);
//! assert_eq!(problems[0].path.steps, [ValueStep::Key("pages".into())]);
//!
//! assert!(JsonSchemaChecker.check(&json!({"type": 3}), &json!(1)).is_err());
//! ```

use flm_core::core::schema::{InvalidSchema, SchemaChecker, SchemaProblem, ValuePath, ValueStep};
use jsonschema::error::{TypeKind, ValidationErrorKind};
use jsonschema::{JsonType, ReferencingError, ValidationError};
use serde_json::Value;

/// A checker of JSON Schemas built on the crate `jsonschema`; see the [module
/// documentation](self) for the drafts it reads and the paths of its problems.
#[derive(Debug, Clone, Copy, Default)]
pub struct JsonSchemaChecker;

impl SchemaChecker for JsonSchemaChecker {
    fn check(&self, schema: &Value, value: &Value) -> Result<Vec<SchemaProblem>, InvalidSchema> {
        let validator = jsonschema::options()
            .should_validate_formats(false)
            .build(schema)
            .map_err(|error| invalid_schema(schema, &error))?;
        let mut problems = Vec::new();
        for error in validator.iter_errors(value) {
            push_problems(value, &error, &mut problems);
        }
        Ok(problems)
    }
}

/// Returns the fault of `schema` that `error`, the refusal of the schema, states: a
/// reference that leads nowhere, or the first problem of the schema under the schema of
/// JSON Schemas.
fn invalid_schema(schema: &Value, error: &ValidationError<'_>) -> InvalidSchema {
    if let ValidationErrorKind::Referencing(failure) = error.kind() {
        let (detail, target) = reference_fault(failure);
        let path = target.and_then(|target| reference_path(schema, &target)).unwrap_or_default();
        return InvalidSchema { path, detail };
    }
    let mut problems = Vec::new();
    push_problems(schema, error, &mut problems);
    let first = problems.into_iter().next();
    match first {
        Some(SchemaProblem { path, detail }) => InvalidSchema { path, detail },
        None => InvalidSchema { path: value_path(schema, error.instance_path()), detail: describe(error) },
    }
}

/// Returns the sentence that states `failure`, a reference of the schema that the checker
/// cannot follow, and the reference as the checker names it, when the failure names one.
fn reference_fault(failure: &ReferencingError) -> (String, Option<String>) {
    match failure {
        ReferencingError::Unretrievable { uri, .. } => (
            format!("Unresolved reference ‘{uri}’: a reference must lead to a part of the same schema"),
            Some(uri.clone()),
        ),
        ReferencingError::PointerToNowhere { pointer } => {
            (format!("Unresolved reference ‘#{pointer}’"), Some(format!("#{pointer}")))
        }
        ReferencingError::NoSuchAnchor { anchor } => {
            (format!("Unresolved reference ‘#{anchor}’"), Some(format!("#{anchor}")))
        }
        ReferencingError::InvalidAnchor { anchor } => (
            format!("Invalid reference ‘#{anchor}’: ‘{anchor}’ cannot be the name of an anchor"),
            Some(format!("#{anchor}")),
        ),
        ReferencingError::InvalidPercentEncoding { pointer, .. } => (
            format!("Invalid reference ‘#{pointer}’: its percent-encoded characters are not UTF-8 text"),
            Some(format!("#{pointer}")),
        ),
        ReferencingError::InvalidArrayIndex { pointer, index, .. } => (
            format!("Invalid reference ‘#{pointer}’: ‘{index}’ is not a position in a list"),
            Some(format!("#{pointer}")),
        ),
        ReferencingError::InvalidUri(_) => ("Invalid reference: an address in the schema is not a valid URI".to_string(), None),
        ReferencingError::UnknownSpecification { specification } => {
            (format!("Unknown draft of JSON Schema ‘{specification}’"), None)
        }
        ReferencingError::CircularMetaschema { uri } => {
            (format!("Circular meta-schema ‘{uri}’: the meta-schema refers to itself"), None)
        }
    }
}

/// Returns the path of the first part of `schema` that holds a reference (`$ref`,
/// `$dynamicRef` or `$recursiveRef`) to `target`, a reference that the checker could not
/// follow, as the checker names it; `None` when no part holds one.
///
/// A reference is to `target` when it is written as `target`, or when `target` is the
/// reference, without its fragment, resolved against an address of the schema.
fn reference_path(schema: &Value, target: &str) -> Option<ValuePath> {
    let leads_to_target = |reference: &str| {
        let resource = reference.split('#').next().unwrap_or_default();
        reference == target || (!resource.is_empty() && (resource == target || target.ends_with(&format!("/{resource}"))))
    };
    let refers = |map: &serde_json::Map<String, Value>| {
        ["$ref", "$dynamicRef", "$recursiveRef"]
            .iter()
            .any(|keyword| map.get(*keyword).and_then(Value::as_str).is_some_and(leads_to_target))
    };
    match schema {
        Value::Object(map) if refers(map) => Some(ValuePath::default()),
        Value::Object(map) => map.iter().find_map(|(key, inner)| {
            reference_path(inner, target).map(|mut path| {
                path.steps.insert(0, ValueStep::Key(key.clone()));
                path
            })
        }),
        Value::Array(items) => items.iter().enumerate().find_map(|(index, inner)| {
            reference_path(inner, target).map(|mut path| {
                path.steps.insert(0, ValueStep::Index(index));
                path
            })
        }),
        _ => None,
    }
}

/// Appends the problems that `error`, an error of the check of `root`, stands for.
///
/// An error of `anyOf` or `oneOf` whose value has the type of exactly one alternative
/// stands for the errors of that alternative: those say what is wrong inside the value.
/// An unknown key is one problem at the key's value.
fn push_problems(root: &Value, error: &ValidationError<'_>, problems: &mut Vec<SchemaProblem>) {
    let path = value_path(root, error.instance_path());
    match error.kind() {
        ValidationErrorKind::AnyOf { context } | ValidationErrorKind::OneOfNotValid { context } => {
            let mut of_its_type = context.iter().filter(|branch| refused_types(error, branch).is_none());
            if let (Some(branch), None) = (of_its_type.next(), of_its_type.next()) {
                for inner in branch {
                    push_problems(root, inner, problems);
                }
                return;
            }
        }
        ValidationErrorKind::AdditionalProperties { unexpected }
        | ValidationErrorKind::UnevaluatedProperties { unexpected } => {
            for key in unexpected {
                let mut path = path.clone();
                path.steps.push(ValueStep::Key(key.clone()));
                problems.push(SchemaProblem { path, detail: format!("Unknown key ‘{key}’") });
            }
            return;
        }
        _ => {}
    }
    problems.push(SchemaProblem { path, detail: describe(error) });
}

/// Returns the sentence that states `error`.
fn describe(error: &ValidationError<'_>) -> String {
    let value = &**error.instance();
    let subject = subject(value);
    match error.kind() {
        ValidationErrorKind::Required { property } => format!("Missing key {}", quoted(property)),
        ValidationErrorKind::UniqueItems => "Duplicate items in the list".to_string(),
        ValidationErrorKind::OneOfMultipleValid { .. } => {
            format!("Ambiguous {subject}: the value matches more than one alternative of its schema")
        }
        ValidationErrorKind::PropertyNames { error: inner } => match expectation(inner) {
            Some(expected) => format!("Invalid key {}: expected {expected}", quoted(inner.instance())),
            None => format!("Invalid key {}", quoted(inner.instance())),
        },
        ValidationErrorKind::FromUtf8 { .. } => format!("Invalid {subject}: its decoded content is not UTF-8 text"),
        ValidationErrorKind::BacktrackLimitExceeded { .. } => {
            format!("Invalid {subject}: matching it against the pattern of its schema takes too long")
        }
        ValidationErrorKind::Referencing(_) => {
            format!("Invalid {subject}: a reference of its schema cannot be followed")
        }
        _ => match expectation(error) {
            Some(expected) => format!("Invalid {subject}: expected {expected}"),
            None => format!("Invalid {subject}"),
        },
    }
}

/// Returns what the value of `error` is expected to be, as a phrase that follows
/// "expected", for the errors that state one.
fn expectation(error: &ValidationError<'_>) -> Option<String> {
    Some(match error.kind() {
        ValidationErrorKind::Type { kind } => types(kind),
        ValidationErrorKind::AnyOf { context } | ValidationErrorKind::OneOfNotValid { context } => {
            match refused(error, context) {
                Some(names) => join_alternatives(&names),
                None => "one of the alternatives of its schema".to_string(),
            }
        }
        ValidationErrorKind::Enum { options } => match options.as_array() {
            Some(options) => format!("one of {}", options.iter().map(quoted).collect::<Vec<_>>().join(", ")),
            None => quoted(options),
        },
        ValidationErrorKind::Constant { expected_value } => quoted(expected_value),
        ValidationErrorKind::Minimum { limit } => format!("at least {limit}"),
        ValidationErrorKind::Maximum { limit } => format!("at most {limit}"),
        ValidationErrorKind::ExclusiveMinimum { limit } => format!("more than {limit}"),
        ValidationErrorKind::ExclusiveMaximum { limit } => format!("less than {limit}"),
        ValidationErrorKind::MultipleOf { multiple_of } => format!("a multiple of {multiple_of}"),
        ValidationErrorKind::MinLength { limit } => format!("at least {}", count(*limit, "character", "characters")),
        ValidationErrorKind::MaxLength { limit } => format!("at most {}", count(*limit, "character", "characters")),
        ValidationErrorKind::MinItems { limit } => format!("at least {}", count(*limit, "item", "items")),
        ValidationErrorKind::MaxItems { limit } => format!("at most {}", count(*limit, "item", "items")),
        ValidationErrorKind::AdditionalItems { limit } => format!("at most {}", count(*limit as u64, "item", "items")),
        ValidationErrorKind::MinProperties { limit } => format!("at least {}", count(*limit, "key", "keys")),
        ValidationErrorKind::MaxProperties { limit } => format!("at most {}", count(*limit, "key", "keys")),
        ValidationErrorKind::Pattern { pattern } => format!("a text matching the pattern ‘{pattern}’"),
        // Reached for a schema refused by the meta-schema of a draft that checks `format`.
        ValidationErrorKind::Format { format } => format!("a text of the format ‘{format}’"),
        ValidationErrorKind::ContentEncoding { content_encoding } => {
            format!("a text in the encoding ‘{content_encoding}’")
        }
        ValidationErrorKind::ContentMediaType { content_media_type } => {
            format!("a text of the media type ‘{content_media_type}’")
        }
        ValidationErrorKind::FalseSchema => "no value here".to_string(),
        ValidationErrorKind::Not { .. } => "a value its schema does not exclude".to_string(),
        ValidationErrorKind::Contains => "an item of the form its schema requires".to_string(),
        ValidationErrorKind::MinContains { limit } => {
            format!("at least {} of the form its schema requires", count(*limit, "item", "items"))
        }
        ValidationErrorKind::MaxContains { limit } => {
            format!("at most {} of the form its schema requires", count(*limit, "item", "items"))
        }
        ValidationErrorKind::UnevaluatedItems { unexpected } => {
            // Each item is given as JSON: quoted as `quoted` quotes the value, and a text
            // that a sentence does not quote named as a text.
            let items: Vec<String> = unexpected
                .iter()
                .map(|item| match serde_json::from_str::<Value>(item) {
                    Ok(Value::String(text)) if unquoted_text(&text) => "a text".to_string(),
                    Ok(value) => quoted(&value),
                    Err(_) => format!("‘{item}’"),
                })
                .collect();
            format!("no further items, not {}", items.join(", "))
        }
        _ => return None,
    })
}

/// Returns the types that the alternatives of `error`, an error of `anyOf` or `oneOf`, accept,
/// when each alternative refuses the value for its type.
fn refused(error: &ValidationError<'_>, context: &[Vec<ValidationError<'static>>]) -> Option<Vec<&'static str>> {
    let mut names: Vec<&'static str> = Vec::new();
    for branch in context {
        for name in refused_types(error, branch)? {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    Some(names)
}

/// Returns the types that `branch`, the errors of one alternative of `error`, accepts, when
/// the alternative refuses the value of `error` for its type: by the keyword `type`, or by
/// alternatives of its own that each refuse the value for its type.
fn refused_types(error: &ValidationError<'_>, branch: &[ValidationError<'static>]) -> Option<Vec<&'static str>> {
    let own_path = error.instance_path().as_str();
    branch.iter().filter(|inner| inner.instance_path().as_str() == own_path).find_map(|inner| {
        match inner.kind() {
            ValidationErrorKind::Type { kind } => Some(type_names(kind)),
            ValidationErrorKind::AnyOf { context } | ValidationErrorKind::OneOfNotValid { context } => {
                refused(inner, context)
            }
            _ => None,
        }
    })
}

/// Returns the types of `kind` as a phrase: `a text or a number`.
fn types(kind: &TypeKind) -> String {
    join_alternatives(&type_names(kind))
}

/// Returns the name of each type of `kind`, in the terms of the data.
fn type_names(kind: &TypeKind) -> Vec<&'static str> {
    match kind {
        TypeKind::Single(single) => vec![type_name(*single)],
        TypeKind::Multiple(set) => set.iter().map(type_name).collect(),
    }
}

/// Returns the name of `kind` in the terms of the data, with its article.
fn type_name(kind: JsonType) -> &'static str {
    match kind {
        JsonType::Null => "null",
        JsonType::Boolean => "a truth value",
        JsonType::Integer => "a whole number",
        JsonType::Number => "a number",
        JsonType::String => "a text",
        JsonType::Array => "a list",
        JsonType::Object => "a map",
    }
}

/// Joins `names` as alternatives: `a`, `a or b`, `a, b or c`.
fn join_alternatives(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [only] => (*only).to_string(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    }
}

/// Returns `count` followed by the noun, singular for one.
fn count(count: u64, one: &str, several: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { several })
}

/// Returns what a sentence calls `value`: the value quoted when it is short, on one line
/// and holds no other value, the kind of value otherwise.
fn subject(value: &Value) -> String {
    match value {
        Value::Array(_) => "list".to_string(),
        Value::Object(_) => "map".to_string(),
        Value::String(text) if unquoted_text(text) => "text".to_string(),
        _ => format!("value {}", quoted(value)),
    }
}

/// Whether a sentence names `text` as a text rather than quoting it: a text longer than 40
/// characters, or one that holds a line break.
fn unquoted_text(text: &str) -> bool {
    text.chars().count() > 40 || text.contains('\n')
}

/// Returns `value` between quotes: a text as written, another value as JSON.
fn quoted(value: &Value) -> String {
    match value {
        Value::String(text) => format!("‘{text}’"),
        other => format!("‘{other}’"),
    }
}

/// Returns the path of the value at `location`, a JSON Pointer into `root`: a step into a
/// list where the value there is a list, a key otherwise.
fn value_path(root: &Value, location: &jsonschema::paths::Location) -> ValuePath {
    let mut steps = Vec::new();
    let mut current = Some(root);
    for token in location.as_str().split('/').skip(1) {
        let key = token.replace("~1", "/").replace("~0", "~");
        let index = match current {
            Some(Value::Array(_)) => key.parse::<usize>().ok(),
            _ => None,
        };
        match index {
            Some(index) => {
                current = current.and_then(|list| list.get(index));
                steps.push(ValueStep::Index(index));
            }
            None => {
                current = current.and_then(|map| map.get(&key));
                steps.push(ValueStep::Key(key));
            }
        }
    }
    ValuePath { steps }
}
