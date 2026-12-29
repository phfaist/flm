//! The definitions of a schema that the host assembles from parts: the schemas of the
//! features' settings, and those of the declared fields of the metadata.
//!
//! Each part is a schema of its own, whose references lead to the definitions under its
//! own `$defs`. [`take_definitions`] moves the definitions of the parts into one map, the
//! `$defs` of the assembled schema, and leads each reference to the new place of its
//! definition.
//!
//! The assembled schema holds the definitions to which a reference leads, from the schemas
//! of the parts directly or through other definitions, and no other.
//!
//! Two definitions of one name are equal when their contents are equal and when the
//! definitions that they refer to are equal in the same way. When every part that has a
//! definition named `NAME` has an equal one, the assembled schema holds it once, under the
//! name `NAME`. When two parts differ in it, each part keeps its own, under the name
//! `PART.NAME`, where `PART` is the name of the part. A definition is also named
//! `PART.NAME` when `NAME` alone is the name of a part (the name under which the caller
//! adds the entry of a feature to the definitions) or the name `PART.NAME` of another
//! definition.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use serde_json::{Map, Value};

/// A schema that is a part of the assembled one.
pub(super) struct Part {
    /// The name of the part, which begins the name `PART.NAME` of a definition.
    pub(super) name: String,
    /// The schema of the part, with its definitions under `$defs`.
    pub(super) schema: Value,
}

/// Moves the definitions of `parts` out of their schemas, and returns those to which a
/// reference leads, by the names that they have in the assembled schema (see the [module
/// documentation](self)). Each reference to a definition (`#/$defs/NAME`), or to a place in
/// one (`#/$defs/NAME/…`), is changed to follow the definition; any other reference is left
/// as it is.
///
/// Of several equal definitions, the one returned is that of the first part from which a
/// reference leads to it.
pub(super) fn take_definitions<'a>(parts: impl IntoIterator<Item = &'a mut Part>) -> BTreeMap<String, Value> {
    let parts: Vec<(&mut Part, Held)> = parts
        .into_iter()
        .map(|part| {
            let held = Held::take(&mut part.schema);
            (part, held)
        })
        .collect();

    let mut reserved = BTreeSet::new();
    let mut holders: BTreeMap<&str, Vec<&Held>> = BTreeMap::new();
    for (part, held) in &parts {
        reserved.insert(part.name.clone());
        for name in held.definitions.keys() {
            reserved.insert(qualified(&part.name, name));
            holders.entry(name).or_default().push(held);
        }
    }
    let shared: BTreeSet<String> = holders
        .into_iter()
        .filter(|(name, holders)| {
            !reserved.contains(*name) && holders.iter().all(|holder| holders[0].equals(holder, name))
        })
        .map(|(name, _)| name.to_string())
        .collect();

    let mut definitions = BTreeMap::new();
    for (Part { name: part, schema }, held) in parts {
        let assembled = |name: &str| match shared.contains(name) && held.definitions.contains_key(name) {
            true => name.to_string(),
            false => qualified(part, name),
        };
        // Leads the references of a schema to the new places of their definitions, and
        // returns the names that the part gives these definitions.
        let lead = |schema: &mut Value| {
            let mut names = Vec::new();
            each_reference(schema, &mut |reference| {
                if let Some((name, below)) = split_reference(reference) {
                    *reference = format!("{}{below}", definition_reference(&assembled(&name)));
                    names.push(name);
                }
            });
            names
        };
        let mut left = lead(schema);
        while let Some(name) = left.pop() {
            let place = definitions.entry(assembled(&name));
            if let (Entry::Vacant(place), Some(definition)) = (place, held.definitions.get(&name)) {
                let mut definition = definition.clone();
                left.extend(lead(&mut definition));
                place.insert(definition);
            }
        }
    }
    definitions
}

/// The name in the assembled schema of the definition `name` of the part `part`, where the
/// name alone does not tell it from another definition.
fn qualified(part: &str, name: &str) -> String {
    format!("{part}.{name}")
}

/// The definitions of one part.
struct Held {
    /// The definitions, by the names that the part gives them.
    definitions: Map<String, Value>,
    /// The names in the references of each definition.
    references: BTreeMap<String, Vec<String>>,
}

impl Held {
    /// Takes the definitions out of `schema`, the schema of a part.
    fn take(schema: &mut Value) -> Held {
        let mut definitions = match schema.as_object_mut().and_then(|object| object.remove("$defs")) {
            Some(Value::Object(definitions)) => definitions,
            _ => Map::new(),
        };
        let mut references = BTreeMap::new();
        for (name, definition) in &mut definitions {
            let mut names = Vec::new();
            each_reference(definition, &mut |reference| {
                names.extend(split_reference(reference).map(|(name, _)| name));
            });
            references.insert(name.clone(), names);
        }
        Held { definitions, references }
    }

    /// Returns whether the definition `name` equals that of `other`, with every definition
    /// that it refers to.
    fn equals(&self, other: &Held, name: &str) -> bool {
        let mut compared = BTreeSet::new();
        let mut left = vec![name];
        while let Some(name) = left.pop() {
            if compared.insert(name) {
                if self.definitions.get(name) != other.definitions.get(name) {
                    return false;
                }
                left.extend(self.references.get(name).into_iter().flatten().map(String::as_str));
            }
        }
        true
    }
}

/// Calls `visit` on the value of each `$ref` of `schema`.
///
/// The values that are data (`default`, `const`, `enum`, `examples`) hold no reference, and
/// the entries of the maps from names to schemas (`properties`, `patternProperties`,
/// `$defs`, `definitions`, `dependentSchemas`) are schemas whatever their names.
pub(super) fn each_reference(schema: &mut Value, visit: &mut dyn FnMut(&mut String)) {
    match schema {
        Value::Object(object) => {
            for (keyword, value) in object {
                match (keyword.as_str(), value) {
                    ("$ref", Value::String(reference)) => visit(reference),
                    ("default" | "const" | "enum" | "examples", _) => {}
                    (
                        "properties" | "patternProperties" | "$defs" | "definitions" | "dependentSchemas",
                        Value::Object(schemas),
                    ) => schemas.values_mut().for_each(|schema| each_reference(schema, visit)),
                    (_, value) => each_reference(value, visit),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| each_reference(item, visit)),
        _ => {}
    }
}

/// The characters that [`escaped`] writes as `%XX`: every one that the fragment of a URI
/// may not hold.
const OUTSIDE_FRAGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~')
    .remove(b'!')
    .remove(b'$')
    .remove(b'&')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')')
    .remove(b'*')
    .remove(b'+')
    .remove(b',')
    .remove(b';')
    .remove(b'=')
    .remove(b':')
    .remove(b'@')
    .remove(b'?');

/// Returns `segment` as a reference writes it: with the escapes of a JSON pointer (`~0` for
/// `~`, `~1` for `/`), then with those of a URI (`%20` for a space).
pub(super) fn escaped(segment: &str) -> String {
    utf8_percent_encode(&segment.replace('~', "~0").replace('/', "~1"), OUTSIDE_FRAGMENT).to_string()
}

/// Returns the reference to the definition `name` of the schema that holds the reference.
pub(super) fn definition_reference(name: &str) -> String {
    format!("#/$defs/{}", escaped(name))
}

/// Splits `reference`, when it has the form `#/$defs/NAME` or `#/$defs/NAME/…`, into the
/// name of the definition, read with the escapes that [`escaped`] writes, and the rest, as
/// written: the path from the definition to a place in it, empty for the definition itself.
fn split_reference(reference: &str) -> Option<(String, &str)> {
    let path = reference.strip_prefix("#/$defs/")?;
    let (name, below) = path.split_at(path.find('/').unwrap_or(path.len()));
    let name = percent_decode_str(name).decode_utf8().ok()?;
    // A `/` written `%2F` separates two steps of the path as `/` does: not a form read here.
    (!name.contains('/')).then(|| (name.replace("~1", "/").replace("~0", "~"), below))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The definition `Kind` differs, so `Entry`, which refers to it, differs too; the
    /// definition whose name holds spaces is equal.
    #[test]
    fn two_features_with_different_definitions_under_one_name_keep_both() {
        let part = |name: &str, kind: &str| Part {
            name: name.to_string(),
            schema: json!({
                "properties": {
                    "entry": { "$ref": "#/$defs/Entry" },
                    "length": { "$ref": "#/$defs/length%20in%20words" },
                },
                "$defs": {
                    "Entry": { "items": { "$ref": "#/$defs/Kind" } },
                    "Kind": { "type": kind },
                    "length in words": { "type": "integer" },
                },
            }),
        };
        let mut parts = [part("a", "string"), part("b", "integer")];
        let definitions = take_definitions(&mut parts);
        let names: Vec<&str> = definitions.keys().map(String::as_str).collect();
        assert_eq!(names, ["a.Entry", "a.Kind", "b.Entry", "b.Kind", "length in words"]);
        for (Part { name, schema }, kind) in parts.iter().zip(["string", "integer"]) {
            assert_eq!(schema["properties"]["entry"]["$ref"], format!("#/$defs/{name}.Entry"));
            assert_eq!(schema["properties"]["length"]["$ref"], "#/$defs/length%20in%20words");
            assert_eq!(definitions[&format!("{name}.Entry")]["items"]["$ref"], format!("#/$defs/{name}.Kind"));
            assert_eq!(definitions[&format!("{name}.Kind")]["type"], kind);
        }
    }
}
