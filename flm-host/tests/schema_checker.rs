//! The checker of JSON Schemas (`flm_host::schema::JsonSchemaChecker`): the problems of a
//! value, each at its path, and a schema that is not valid.

use flm_core::core::schema::{SchemaChecker, SchemaProblem, ValueStep};
use flm_host::schema::JsonSchemaChecker;
use serde_json::{Value, json};

fn key(name: &str) -> ValueStep {
    ValueStep::Key(name.to_string())
}

fn problems(schema: &Value, value: &Value) -> Vec<SchemaProblem> {
    JsonSchemaChecker.check(schema, value).expect("a valid schema")
}

/// The schema of a list of authors: each a name, or a map with a name and other texts.
fn authors_schema() -> Value {
    json!({
        "type": "array",
        "items": {
            "anyOf": [
                {"type": "string", "x-flm-marks": ["markup"]},
                {
                    "type": "object",
                    "properties": {
                        "name": {"type": "string", "x-flm-marks": ["markup"]},
                        "email": {"type": "string"},
                    },
                    "required": ["name"],
                    "additionalProperties": false,
                },
            ],
        },
    })
}

#[test]
fn a_valid_value_has_no_problem() {
    let value = json!(["Ada", {"name": "Grace", "email": "grace@example.org"}]);
    assert_eq!(problems(&authors_schema(), &value), []);
}

#[test]
fn a_value_that_breaks_its_schema_is_reported_at_its_path() {
    let schema = json!({
        "type": "object",
        "properties": {
            "pages": {"type": "integer", "minimum": 1},
            "parts": {"type": "array", "items": {"type": "object", "properties": {"title": {"type": "string"}}}},
        },
    });
    let value = json!({"pages": 0, "parts": [{"title": "One"}, {"title": 2}]});
    let found = problems(&schema, &value);
    let paths: Vec<_> = found.iter().map(|problem| problem.path.steps.clone()).collect();
    assert_eq!(paths.len(), 2, "{found:?}");
    assert!(paths.contains(&vec![key("pages")]), "{found:?}");
    assert!(paths.contains(&vec![key("parts"), ValueStep::Index(1), key("title")]), "{found:?}");
    assert!(found.iter().all(|problem| !problem.detail.is_empty()));
}

#[test]
fn a_value_of_one_alternative_is_reported_inside_that_alternative() {
    let value = json!(["Ada", {"email": "grace@example.org", "office": "B12"}]);
    let found = problems(&authors_schema(), &value);
    let paths: Vec<_> = found.iter().map(|problem| problem.path.steps.clone()).collect();
    // The map lacks its `name`, at the map, and holds a key not declared, at that key.
    assert_eq!(paths.len(), 2, "{found:?}");
    assert!(paths.contains(&vec![ValueStep::Index(1)]), "{found:?}");
    assert!(paths.contains(&vec![ValueStep::Index(1), key("office")]), "{found:?}");
}

#[test]
fn a_value_of_no_alternative_is_reported_at_the_value() {
    let found = problems(&authors_schema(), &json!(["Ada", 3]));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].path.steps, [ValueStep::Index(1)]);
}

#[test]
fn a_key_written_as_a_number_is_a_key_of_its_map() {
    let schema = json!({"type": "object", "additionalProperties": {"type": "string"}});
    let found = problems(&schema, &json!({"0": 1}));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].path.steps, [key("0")]);
}

#[test]
fn a_schema_that_is_not_valid_is_reported_as_such() {
    let invalid = JsonSchemaChecker.check(&json!({"type": "text"}), &json!("A")).unwrap_err();
    assert_eq!(invalid.path.steps, [key("type")]);
    assert!(!invalid.detail.is_empty());
    assert!(JsonSchemaChecker.check(&json!({"minimum": "one"}), &json!(1)).is_err());
}

#[test]
fn a_schema_outside_the_checked_one_is_not_fetched() {
    for reference in ["https://example.org/schema.json", "file:///schema.json", "#/$defs/missing"] {
        let schema = json!({"$ref": reference});
        assert!(JsonSchemaChecker.check(&schema, &json!(1)).is_err(), "{reference}");
    }
}

#[test]
fn a_reference_to_a_part_of_the_schema_is_followed() {
    let schema = json!({
        "$defs": {"name": {"type": "string"}},
        "type": "object",
        "properties": {"name": {"$ref": "#/$defs/name"}},
    });
    assert_eq!(problems(&schema, &json!({"name": "Ada"})), []);
    let found = problems(&schema, &json!({"name": 1}));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].path.steps, [key("name")]);
}

#[test]
fn a_reference_that_cannot_be_followed_is_reported_where_it_is_written() {
    let schema = json!({
        "type": "object",
        "properties": {"name": {"$ref": "#/$defs/missing"}},
    });
    let invalid = JsonSchemaChecker.check(&schema, &json!({})).unwrap_err();
    assert_eq!(invalid.path.steps, [key("properties"), key("name")]);
    let schema = json!({"allOf": [{"type": "array"}, {"$ref": "https://example.org/schema.json"}]});
    let invalid = JsonSchemaChecker.check(&schema, &json!([])).unwrap_err();
    assert_eq!(invalid.path.steps, [key("allOf"), ValueStep::Index(1)]);
}

#[test]
fn a_format_constrains_no_value_in_any_draft() {
    for draft in ["http://json-schema.org/draft-07/schema#", "https://json-schema.org/draft/2020-12/schema"] {
        let schema = json!({"$schema": draft, "type": "string", "format": "email"});
        assert_eq!(problems(&schema, &json!("not an address")), [], "{draft}");
    }
}

#[test]
fn a_content_encoding_of_the_draft_7_is_stated_in_the_terms_of_the_data() {
    let schema = json!({"$schema": "http://json-schema.org/draft-07/schema#", "contentEncoding": "base64"});
    let found = problems(&schema, &json!("not base64!"));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].detail, "Invalid value ‘not base64!’: expected a text in the encoding ‘base64’");
}
