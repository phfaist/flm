//! The marks of a declaration on the nodes of a JSON Schema: reading them from
//! a schema given as data, finding the nodes at a path, writing them on the
//! nodes of a printed schema ([`SettingsDecl::json_schema`](super::SettingsDecl::json_schema)),
//! and changing a printed schema into the schema of what one source writes, by
//! the marks written on its nodes
//! ([`SettingsDecl::source_json_schema`](super::SettingsDecl::source_json_schema)).
//! Two more functions read the references of a schema: [`stray_reference`] finds one that
//! names no definition of the schema, and [`excerpt`] takes a node out of a schema with the
//! definitions it refers to.
//!
//! A path is a list of segments below the feature's name. From a node, a
//! segment `K` leads to the schema of the property `K`, and the segment `*` to
//! the schema of `additionalProperties` and of `items`. The alternatives of a
//! node (`anyOf`, `oneOf`, `allOf`) and the definition that its `$ref` names in
//! the schema's own `$defs` are nodes at the same path. A marked node's `type`
//! and its `x-flm-markup` are read with its marks.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::{KeyMark, MARKS_KEYWORD, MARKUP_KEYWORD, Mark, MarkupLayout, MarkupReading, ValueType};

/// The keywords whose values are data, not schemas.
const DATA_KEYWORDS: [&str; 4] = ["default", "const", "enum", "examples"];

/// The keywords whose values are maps from a name to a schema.
const SCHEMA_MAPS: [&str; 5] = ["properties", "patternProperties", "$defs", "definitions", "dependentSchemas"];

/// The keywords that hold alternatives: each is a node at the same path.
pub(crate) const ALTERNATIVES: [&str; 3] = ["anyOf", "oneOf", "allOf"];

/// The name of the definition that `node` refers to with a `$ref` into the
/// schema's own `$defs`, if it does.
pub(crate) fn local_ref(node: &Value) -> Option<String> {
    object_ref(node.as_object()?)
}

/// The name of the definition that the schema node `object` refers to with a
/// `$ref` into the schema's own `$defs`, if it does.
fn object_ref(object: &Map<String, Value>) -> Option<String> {
    ref_name(object.get("$ref")?.as_str()?)
}

/// The name of the definition that `reference`, the value of a `$ref`, names
/// in the schema's own `$defs`, if it has the form `#/$defs/NAME`. `NAME` is
/// read with the escapes of a URI (`%20` for a space), then with those of a
/// JSON pointer (`~1` for `/`, `~0` for `~`); [`def_ref`] writes it so.
pub(super) fn ref_name(reference: &str) -> Option<String> {
    let name = percent_decoded(reference.strip_prefix("#/$defs/")?)?;
    // A `/` leads below a definition.
    (!name.contains('/')).then(|| name.replace("~1", "/").replace("~0", "~"))
}

/// The value of a `$ref` to the definition `name` of a schema's own `$defs`,
/// with the escapes that [`ref_name`] reads.
fn def_ref(name: &str) -> String {
    let mut reference = String::from("#/$defs/");
    for byte in escape(name).bytes() {
        // The characters that the fragment of a URI may hold.
        if byte.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:@?".contains(&byte) {
            reference.push(char::from(byte));
        } else {
            reference.push_str(&format!("%{byte:02X}"));
        }
    }
    reference
}

/// `segment` escaped for a JSON pointer.
fn escape(segment: &str) -> String {
    segment.replace('~', "~0").replace('/', "~1")
}

/// The JSON pointer of the definition `name` in a schema's `$defs`.
fn def_pointer(name: &str) -> String {
    format!("/$defs/{}", escape(name))
}

/// A mistake in the marks of a schema given as data.
pub(super) enum Fault {
    /// `x-flm-marks` at the path is not a list of texts.
    NotAList(String),
    /// The text at the path names no mark.
    Unknown(String, String),
    /// The `default` of an object at the path marked
    /// [`Mark::MergeObjectKeyValues`] is not a map.
    DefaultNotAMap(String),
    /// The keyword, named second (`x-flm-marks` or `x-flm-markup`), at the JSON
    /// pointer lies at no settings path: the root of the schema, or a node that
    /// no property, `additionalProperties`, `items`, alternative or reference
    /// reaches.
    Outside(String, &'static str),
    /// A mark at the path was read while the definition, named second, was
    /// being read, and that definition refers to itself: the mark stands at
    /// every depth of the definition, which no path names.
    Recursive(String, String),
    /// The `type` of a marked node at the path is not a type name or a
    /// non-empty list of type names.
    Type(String),
    /// Two marked nodes at the path apply to a common type of value, `shared`
    /// (`None` when both apply to every value), and differ in what they write
    /// under `keyword`.
    Conflict { path: String, keyword: &'static str, shared: Option<ValueType> },
    /// `x-flm-markup` is written at the path on a node without the mark
    /// `markup`.
    MarkupWithoutMark(String),
    /// `x-flm-markup` at the path is not a map.
    MarkupNotAMap(String),
    /// `x-flm-markup` at the path writes the key, named second, that it does
    /// not have.
    MarkupKey(String, String),
    /// `x-flm-markup` at the path writes the layout, shown second, that it
    /// does not accept.
    MarkupLayout(String, String),
}

/// The marks written on one node of a schema given as data.
pub(super) struct ReadMark {
    /// The node's path, its segments joined by `.`.
    pub path: String,
    /// The types of value the marks apply to: the node's `type`, each once,
    /// in the order of [`ValueType::ALL`]; `None` for a node without `type`.
    pub types: Option<Vec<ValueType>>,
    /// The marks, each once, in the order of [`Mark::ALL`].
    pub marks: Vec<Mark>,
    /// How each text is read, for a node marked [`Mark::Markup`]: its
    /// `x-flm-markup`, or the default reading.
    pub markup: Option<MarkupReading>,
    /// The `default` of the node, for a node marked
    /// [`Mark::MergeObjectKeyValues`]: its default entries.
    pub default: Option<Map<String, Value>>,
}

impl ReadMark {
    /// The marks of the node as the declaration keeps them.
    pub fn key_mark(&self) -> KeyMark {
        KeyMark { path: self.path.clone(), types: self.types.clone(), marks: self.marks.clone(), markup: self.markup }
    }
}

/// The types that `node`, a node of a schema, states under `type`, each once,
/// in the order of [`ValueType::ALL`]: `Ok(None)` when it states none, and
/// `Err(())` when `type` is not a type name or a non-empty list of them.
fn stated_types(node: &Map<String, Value>) -> Result<Option<Vec<ValueType>>, ()> {
    let names: Vec<&Value> = match node.get("type") {
        None => return Ok(None),
        Some(Value::Array(names)) if !names.is_empty() => names.iter().collect(),
        Some(name) => vec![name],
    };
    let mut types = names
        .into_iter()
        .map(|name| name.as_str().and_then(ValueType::from_name).ok_or(()))
        .collect::<Result<Vec<_>, ()>>()?;
    types.sort();
    types.dedup();
    Ok(Some(types))
}

/// How the texts of a node marked `marks`, at the path `at`, are read: the
/// node's `x-flm-markup`, if `object` writes it, or the default reading, for a
/// node marked [`Mark::Markup`]; `None` for another node.
fn markup_reading(object: &Map<String, Value>, at: &str, marks: &[Mark]) -> Result<Option<MarkupReading>, Fault> {
    let written = object.get(MARKUP_KEYWORD);
    if !marks.contains(&Mark::Markup) {
        return match written {
            Some(_) => Err(Fault::MarkupWithoutMark(at.to_string())),
            None => Ok(None),
        };
    }
    let mut reading = MarkupReading::default();
    match written {
        None => {}
        Some(Value::Object(keys)) => {
            for (key, value) in keys {
                match key.as_str() {
                    "layout" => {
                        reading.layout = value.as_str().and_then(MarkupLayout::from_name).ok_or_else(|| {
                            let shown = value.as_str().map_or_else(|| value.to_string(), str::to_string);
                            Fault::MarkupLayout(at.to_string(), shown)
                        })?;
                    }
                    _ => return Err(Fault::MarkupKey(at.to_string(), key.clone())),
                }
            }
        }
        Some(_) => return Err(Fault::MarkupNotAMap(at.to_string())),
    }
    Ok(Some(reading))
}

/// A type of value that both `a` and `b`, the types of two marked nodes
/// (`None` for every value), apply to: `Some(None)` when both apply to every
/// value, `None` when no value has a type of both.
pub(super) fn shared_type(a: Option<&[ValueType]>, b: Option<&[ValueType]>) -> Option<Option<ValueType>> {
    match (a, b) {
        (None, None) => Some(None),
        (None, Some(types)) | (Some(types), None) => types.first().map(|kind| Some(*kind)),
        (Some(a), Some(b)) => a
            .iter()
            .find_map(|first| b.iter().find(|second| first.meets(**second)))
            // `number` and `integer` meet on the integers.
            .map(|second| Some(if a.contains(second) { *second } else { ValueType::Integer })),
    }
}

/// The first two nodes of `found` at one path that apply to a common type of
/// value and differ in their marks or in their reading of markup.
fn conflict(found: &[ReadMark]) -> Option<Fault> {
    for (at, first) in found.iter().enumerate() {
        for second in &found[at + 1..] {
            if first.path != second.path {
                continue;
            }
            let Some(shared) = shared_type(first.types.as_deref(), second.types.as_deref()) else { continue };
            let keyword = if first.marks != second.marks {
                MARKS_KEYWORD
            } else if first.markup != second.markup {
                MARKUP_KEYWORD
            } else {
                continue;
            };
            return Some(Fault::Conflict { path: first.path.clone(), keyword, shared });
        }
    }
    None
}

/// The marks written on the nodes of `schema`, a part's schema given as data,
/// each with its path, in the order of the schema.
pub(super) fn read(schema: &Value) -> Result<Vec<ReadMark>, Fault> {
    let mut reader = Reader { defs: schema.get("$defs").and_then(Value::as_object), found: Vec::new(), visited: BTreeSet::new() };
    if let Some(Value::Object(properties)) = schema.get("properties") {
        for (key, property) in properties {
            let pointer = format!("/properties/{}", escape(key));
            reader.walk(property, pointer, &mut vec![key.clone()], &mut Vec::new())?;
        }
    }
    let mut written = Vec::new();
    marked_pointers(schema, String::new(), &mut written);
    if let Some((outside, keyword)) = written.into_iter().find(|(pointer, _)| !reader.visited.contains(pointer)) {
        return Err(Fault::Outside(outside, keyword));
    }
    if let Some(fault) = conflict(&reader.found) {
        return Err(fault);
    }
    Ok(reader.found)
}

/// The walk of [`read`].
struct Reader<'s> {
    defs: Option<&'s Map<String, Value>>,
    found: Vec<ReadMark>,
    /// The JSON pointers of the nodes whose marks were read.
    visited: BTreeSet<String>,
}

impl<'s> Reader<'s> {
    /// Reads the marks of `node`, at the JSON pointer `pointer` and the path
    /// `path`, and of the nodes below it; `entered` holds the definitions
    /// entered on the way to `node`, each with whether it was met again while
    /// being read. A definition met again is not entered a second time, and
    /// one met again whose walk read a mark is a [`Fault::Recursive`].
    fn walk(
        &mut self,
        node: &'s Value,
        pointer: String,
        path: &mut Vec<String>,
        entered: &mut Vec<(String, bool)>,
    ) -> Result<(), Fault> {
        let Value::Object(object) = node else { return Ok(()) };
        if let Some(written) = object.get(MARKS_KEYWORD) {
            let at = path.join(".");
            let names = written.as_array().ok_or_else(|| Fault::NotAList(at.clone()))?;
            let mut marks = Vec::new();
            for name in names {
                let name = name.as_str().ok_or_else(|| Fault::NotAList(at.clone()))?;
                marks.push(Mark::from_name(name).ok_or_else(|| Fault::Unknown(at.clone(), name.to_string()))?);
            }
            marks.sort();
            marks.dedup();
            let types = stated_types(object).map_err(|()| Fault::Type(at.clone()))?;
            let markup = markup_reading(object, &at, &marks)?;
            let default = match object.get("default") {
                _ if !marks.contains(&Mark::MergeObjectKeyValues) => None,
                None => Some(Map::new()),
                Some(Value::Object(entries)) => Some(entries.clone()),
                Some(_) => return Err(Fault::DefaultNotAMap(at)),
            };
            self.visited.insert(pointer.clone());
            self.found.push(ReadMark { path: at, types, marks, markup, default });
        } else if object.contains_key(MARKUP_KEYWORD) {
            return Err(Fault::MarkupWithoutMark(path.join(".")));
        }
        for keyword in ALTERNATIVES {
            if let Some(Value::Array(items)) = object.get(keyword) {
                for (index, item) in items.iter().enumerate() {
                    self.walk(item, format!("{pointer}/{keyword}/{index}"), path, entered)?;
                }
            }
        }
        if let Some(name) = local_ref(node) {
            if let Some(definition) = self.defs.and_then(|defs| defs.get(&name)) {
                if let Some(entry) = entered.iter_mut().find(|(entered_name, _)| *entered_name == name) {
                    entry.1 = true;
                } else {
                    let before = self.found.len();
                    entered.push((name.clone(), false));
                    self.walk(definition, def_pointer(&name), path, entered)?;
                    let recursive = entered.pop().is_some_and(|(_, met_again)| met_again);
                    if recursive && self.found.len() > before {
                        return Err(Fault::Recursive(self.found[before].path.clone(), name));
                    }
                }
            }
        }
        if let Some(Value::Object(properties)) = object.get("properties") {
            for (key, property) in properties {
                path.push(key.clone());
                self.walk(property, format!("{pointer}/properties/{}", escape(key)), path, entered)?;
                path.pop();
            }
        }
        for keyword in ["additionalProperties", "items"] {
            if let Some(inner) = object.get(keyword) {
                path.push("*".to_string());
                self.walk(inner, format!("{pointer}/{keyword}"), path, entered)?;
                path.pop();
            }
        }
        Ok(())
    }
}

/// Adds to `found` the JSON pointer of every node below `node` (at `pointer`)
/// that writes `x-flm-marks` or `x-flm-markup`, with the first of the two it
/// writes.
fn marked_pointers(node: &Value, pointer: String, found: &mut Vec<(String, &'static str)>) {
    match node {
        Value::Object(object) => {
            if object.contains_key(MARKS_KEYWORD) {
                found.push((pointer.clone(), MARKS_KEYWORD));
            } else if object.contains_key(MARKUP_KEYWORD) {
                found.push((pointer.clone(), MARKUP_KEYWORD));
            }
            for (keyword, value) in object {
                let at = format!("{pointer}/{}", escape(keyword));
                match (keyword.as_str(), value) {
                    (keyword, _)
                        if DATA_KEYWORDS.contains(&keyword) || keyword == MARKS_KEYWORD || keyword == MARKUP_KEYWORD => {}
                    (keyword, Value::Object(schemas)) if SCHEMA_MAPS.contains(&keyword) => {
                        for (name, schema) in schemas {
                            marked_pointers(schema, format!("{at}/{}", escape(name)), found);
                        }
                    }
                    (_, value) => marked_pointers(value, at, found),
                }
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                marked_pointers(item, format!("{pointer}/{index}"), found);
            }
        }
        _ => {}
    }
}

/// The first `$ref` of `root`, a whole schema, that refers into the schema (it begins with
/// `#`) and names no definition of its own `$defs` ([`ref_name`]): the JSON pointer of the
/// node that writes the reference, and the reference as written.
pub(super) fn stray_reference(root: &Value) -> Option<(String, String)> {
    fn search(root: &Value, node: &Value, map: bool, pointer: &str) -> Option<(String, String)> {
        match node {
            Value::Object(object) => {
                if let Some(reference) = object.get("$ref").and_then(Value::as_str).filter(|_| !map) {
                    let definition = ref_name(reference).and_then(|name| root.pointer(&def_pointer(&name)));
                    if reference.starts_with('#') && definition.is_none() {
                        return Some((pointer.to_string(), reference.to_string()));
                    }
                }
                object.iter().filter(|(keyword, _)| map || !DATA_KEYWORDS.contains(&keyword.as_str())).find_map(
                    |(keyword, value)| {
                        let map = !map && SCHEMA_MAPS.contains(&keyword.as_str());
                        search(root, value, map, &format!("{pointer}/{}", escape(keyword)))
                    },
                )
            }
            Value::Array(items) => {
                items.iter().enumerate().find_map(|(index, item)| search(root, item, false, &format!("{pointer}/{index}")))
            }
            _ => None,
        }
    }
    search(root, root, false, "")
}

/// `text`, a part of a URI, with each `%XX` replaced by the byte it stands for; `None`
/// where these bytes are not UTF-8.
fn percent_decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let digit = |offset: usize| char::from(*bytes.get(at + offset)?).to_digit(16);
        match (bytes[at], digit(1), digit(2)) {
            (b'%', Some(high), Some(low)) => {
                decoded.push((high * 16 + low) as u8);
                at += 3;
            }
            (byte, _, _) => {
                decoded.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8(decoded).ok()
}

/// The node of `root` at the path `path`, a schema as [`reaches`] reads it, as a schema
/// of its own: the node, written out where it is a reference to a definition, with the
/// definitions that it refers to under `$defs`, theirs in turn included, in the order of
/// `root`. The path is followed through properties, entries and references, and not
/// through alternatives. `None` when it reaches no object schema.
pub(super) fn excerpt(root: &Value, path: &str) -> Option<Value> {
    let resolved = |node: &Value| -> Option<Map<String, Value>> {
        let mut object = node.as_object()?.clone();
        let mut entered = BTreeSet::new();
        while let Some(name) = object_ref(&object).filter(|name| entered.insert(name.clone())) {
            object = written_out(&object, root.pointer(&def_pointer(&name))?.as_object()?.clone());
        }
        Some(object)
    };
    let mut node = resolved(root)?;
    for segment in path.split('.') {
        let child = match segment {
            "*" => node.get("additionalProperties").or_else(|| node.get("items")),
            key => node.get("properties").and_then(|properties| properties.get(key)),
        };
        node = resolved(child?)?;
    }
    let mut node = Value::Object(node);
    let reached = reached(root, &node);
    let definitions: Map<String, Value> = root
        .get("$defs")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(name, _)| reached.contains(*name))
        .map(|(name, definition)| (name.clone(), definition.clone()))
        .collect();
    if !definitions.is_empty() {
        node["$defs"] = Value::Object(definitions);
    }
    Some(node)
}

/// `node`, which refers to the definition `definition`, with that definition written out
/// in place: the keywords of the definition, and those that `node` writes beside its
/// `$ref` (its description), which replace the definition's.
fn written_out(node: &Map<String, Value>, mut definition: Map<String, Value>) -> Map<String, Value> {
    let own = node.iter().filter(|(keyword, _)| *keyword != "$ref");
    definition.extend(own.map(|(keyword, value)| (keyword.clone(), value.clone())));
    definition
}

/// Removes `x-flm-marks` and `x-flm-markup` from every node of `node`.
fn strip(node: &mut Value) {
    match node {
        Value::Object(object) => {
            object.remove(MARKS_KEYWORD);
            object.remove(MARKUP_KEYWORD);
            for (keyword, value) in object.iter_mut() {
                match (keyword.as_str(), value) {
                    (keyword, _) if DATA_KEYWORDS.contains(&keyword) => {}
                    (keyword, Value::Object(schemas)) if SCHEMA_MAPS.contains(&keyword) => {
                        schemas.values_mut().for_each(strip);
                    }
                    (_, value) => strip(value),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(strip),
        _ => {}
    }
}

/// Whether the path `path` reaches at least one node of `root`, an object
/// schema whose `properties` are the settings keys and whose `$defs` hold the
/// definitions its nodes refer to.
pub(super) fn reaches(root: &Value, path: &str) -> bool {
    let segments: Vec<&str> = path.split('.').collect();
    reaches_from(root, root, &segments, &mut Vec::new())
}

fn reaches_from(root: &Value, node: &Value, segments: &[&str], entered: &mut Vec<String>) -> bool {
    let Some((first, rest)) = segments.split_first() else { return !matches!(node, Value::Bool(false)) };
    let Value::Object(object) = node else { return false };
    let alternatives = ALTERNATIVES
        .iter()
        .filter_map(|keyword| object.get(*keyword).and_then(Value::as_array))
        .flatten()
        .any(|item| reaches_from(root, item, segments, entered));
    if alternatives {
        return true;
    }
    if let Some(name) = local_ref(node) {
        if !entered.contains(&name) {
            if let Some(definition) = root.pointer(&def_pointer(&name)) {
                entered.push(name);
                let found = reaches_from(root, definition, segments, entered);
                entered.pop();
                if found {
                    return true;
                }
            }
        }
    }
    let children: Vec<&Value> = if *first == "*" {
        ["additionalProperties", "items"].iter().filter_map(|keyword| object.get(*keyword)).collect()
    } else {
        object.get("properties").and_then(|properties| properties.get(*first)).into_iter().collect()
    };
    children.into_iter().any(|child| reaches_from(root, child, rest, &mut Vec::new()))
}

/// The types of value that the nodes of `root` at the place `place` (each segment
/// the name of a key, or the position of an item of a list) state: the node there,
/// its alternatives and the definition that its `$ref` names, in turn. `root` is an
/// object schema whose `$defs` hold the definitions its nodes refer to. A node states
/// the types of its `type`, or else those of the values of its `const` and its
/// `enum`; a node with none of the three states none.
pub(super) fn types_at(root: &Value, place: &[String]) -> BTreeSet<ValueType> {
    let mut types = BTreeSet::new();
    types_from(root, root, place, &mut Vec::new(), &mut types);
    types
}

fn types_from(
    root: &Value,
    node: &Value,
    place: &[String],
    entered: &mut Vec<String>,
    types: &mut BTreeSet<ValueType>,
) {
    let Value::Object(object) = node else { return };
    for item in ALTERNATIVES.iter().filter_map(|keyword| object.get(*keyword)?.as_array()).flatten() {
        types_from(root, item, place, entered, types);
    }
    if let Some(name) = object_ref(object).filter(|name| !entered.contains(name)) {
        if let Some(definition) = root.pointer(&def_pointer(&name)) {
            entered.push(name);
            types_from(root, definition, place, entered, types);
        }
    }
    let Some((first, rest)) = place.split_first() else {
        match stated_types(object) {
            Ok(None) => {
                let values = object.get("enum").and_then(Value::as_array).into_iter().flatten();
                types.extend(values.chain(object.get("const")).filter_map(ValueType::of));
            }
            stated => types.extend(stated.ok().flatten().unwrap_or_default()),
        }
        return;
    };
    let children: Vec<&Value> = match object.get("properties").and_then(|properties| properties.get(first)) {
        Some(property) => vec![property],
        None => ["additionalProperties", "items"].iter().filter_map(|keyword| object.get(*keyword)).collect(),
    };
    for child in children {
        types_from(root, child, rest, &mut Vec::new(), types);
    }
}

/// Writes `schema`, the schema of the entry at `path` (each segment the name
/// of an entry), at its place in `root`, a schema as [`reaches`] reads it:
/// down the path, each map above the entry gets the property of the entry's
/// name, made from its `additionalProperties` (a definition met on the way is
/// written out in place), and the entry's property is `schema`, whose `$defs`
/// join those of `root`, each definition named by the entry's path, a `.` and
/// its own name, and each `$ref` of `schema` to it renamed to match, so that
/// the definitions of two entries never meet. A path that leaves the schema
/// writes nothing.
pub(super) fn graft(root: &mut Value, path: &str, schema: &Value) {
    let segments: Vec<&str> = path.split('.').collect();
    let Some((key, below)) = segments.split_first() else { return };
    let mut schema = schema.clone();
    if let Some(Value::Object(definitions)) = schema.as_object_mut().and_then(|object| object.remove("$defs")) {
        let names: Vec<String> = definitions.keys().cloned().collect();
        refer_within(&mut schema, false, path, &names);
        if let Value::Object(object) = root {
            if let Value::Object(defs) = object.entry("$defs").or_insert_with(|| Value::Object(Map::new())) {
                for (name, mut definition) in definitions {
                    refer_within(&mut definition, false, path, &names);
                    defs.insert(format!("{path}.{name}"), definition);
                }
            }
        }
    }
    let mut pointer = format!("/properties/{}", escape(key));
    for (at, name) in below.iter().enumerate() {
        let mut entered = Vec::new();
        while let Some(name) = root.pointer(&pointer).and_then(local_ref).filter(|name| !entered.contains(name)) {
            let Some(Value::Object(definition)) = root.pointer(&def_pointer(&name)).cloned() else { break };
            if let Some(Value::Object(node)) = root.pointer_mut(&pointer) {
                *node = written_out(node, definition);
            }
            entered.push(name);
        }
        let Some(Value::Object(node)) = root.pointer_mut(&pointer) else { return };
        let child = if at + 1 == below.len() {
            schema.clone()
        } else {
            match node.get("properties").and_then(|properties| properties.get(*name)) {
                Some(existing) => existing.clone(),
                None => match node.get("additionalProperties") {
                    Some(Value::Object(inner)) => Value::Object(inner.clone()),
                    _ => Value::Object(Map::new()),
                },
            }
        };
        if let Value::Object(properties) = node.entry("properties").or_insert_with(|| Value::Object(Map::new())) {
            properties.insert(name.to_string(), child);
        }
        pointer = format!("{pointer}/properties/{}", escape(name));
    }
}

/// Renames each `$ref` of `node` to a definition of `names`, the definitions
/// of the entry at `path`, to the name [`graft`] gives that definition: the
/// entry's path, a `.` and the definition's name. The values of the data
/// keywords are left as written; `map` says that `node` is a map from a name to
/// a schema.
fn refer_within(node: &mut Value, map: bool, path: &str, names: &[String]) {
    match node {
        Value::Object(object) if map => {
            object.values_mut().for_each(|schema| refer_within(schema, false, path, names));
        }
        Value::Object(object) => {
            let name = object.get("$ref").and_then(Value::as_str).and_then(ref_name);
            if let Some(name) = name.filter(|name| names.contains(name)) {
                object.insert("$ref".into(), Value::from(def_ref(&format!("{path}.{name}"))));
            }
            for (keyword, value) in object.iter_mut() {
                if keyword != "$ref" && !DATA_KEYWORDS.contains(&keyword.as_str()) {
                    refer_within(value, SCHEMA_MAPS.contains(&keyword.as_str()), path, names);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| refer_within(item, false, path, names)),
        _ => {}
    }
}

/// Writes every mark of `marks` on its nodes in `root`, a schema as
/// [`reaches`] reads it, after removing every mark the schema holds: a mark
/// that applies to every value on the node at its path, and a mark that
/// applies to some types of value on the nodes at its path that state those
/// types, alternatives and definitions included. A node marked
/// [`Mark::MergeObjectKeyValues`] gets the default entries that `defaults`
/// gives for its path as its `default`, and a node marked [`Mark::Markup`]
/// whose texts are not read by the default reading gets its `x-flm-markup`.
///
/// Where the path of a mark passes through a definition of `$defs` that
/// another place of the schema refers to as well, and the marks below the two
/// places differ, the definition is written out in place along the path, so
/// that no mark reaches a place that its path does not name.
pub(super) fn print<'d>(root: &mut Value, marks: &[KeyMark], defaults: impl Fn(&str) -> Option<&'d Map<String, Value>>) {
    strip(root);
    let shared = shared(root, marks, &defaults);
    for mark in marks {
        let segments: Vec<&str> = mark.path.split('.').collect();
        let mut targets = Vec::new();
        place(root, String::new(), &segments, mark.types.as_deref(), &shared, &mut Vec::new(), &mut targets);
        for target in targets {
            let Some(node) = root.pointer_mut(&target) else { continue };
            if *node == Value::Bool(true) {
                *node = Value::Object(Map::new());
            }
            let Value::Object(object) = node else { continue };
            if mark.has(Mark::MergeObjectKeyValues) {
                if let Some(entries) = defaults(&mark.path) {
                    object.insert("default".into(), Value::Object(entries.clone()));
                }
            }
            // The marks that another mark of the path wrote on the node stay.
            let mut written: Vec<Mark> = object
                .get(MARKS_KEYWORD)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|name| name.as_str().and_then(Mark::from_name))
                .chain(mark.marks.iter().copied())
                .collect();
            written.sort();
            written.dedup();
            let names: Vec<Value> = written.iter().map(|mark| Value::from(mark.name())).collect();
            object.insert(MARKS_KEYWORD.into(), Value::Array(names));
            if let Some(reading) = mark.markup.filter(|reading| *reading != MarkupReading::default()) {
                let mut keys = Map::new();
                keys.insert("layout".into(), Value::from(reading.layout.name()));
                object.insert(MARKUP_KEYWORD.into(), Value::Object(keys));
            }
        }
    }
}

/// Adds to `targets` the JSON pointer of every node of `root` at `segments`
/// below the node at `pointer`, writing out in place each definition that the
/// walk passes through and that `shared` does not hold; `entered` holds the
/// definitions entered at this path. With `types`, the nodes at the end of
/// the path are those that state these types: the node there, or else its
/// alternatives and the definition it refers to, searched in turn.
fn place(
    root: &mut Value,
    pointer: String,
    segments: &[&str],
    types: Option<&[ValueType]>,
    shared: &BTreeSet<String>,
    entered: &mut Vec<String>,
    targets: &mut Vec<String>,
) {
    let Some(node) = root.pointer(&pointer) else { return };
    if segments.is_empty() {
        let stated = node.as_object().and_then(|object| stated_types(object).ok().flatten());
        match types {
            None if !matches!(node, Value::Bool(false)) => return targets.push(pointer),
            None => return,
            Some(types) if stated.as_deref() == Some(types) => return targets.push(pointer),
            Some(_) => {}
        }
    }
    if let Some(name) = local_ref(node).filter(|name| !entered.contains(name)) {
        if let Some(definition) = root.pointer(&def_pointer(&name)).cloned() {
            entered.push(name.clone());
            if !shared.contains(&name) {
                let definition = match definition {
                    Value::Object(object) => object,
                    _ => Map::new(),
                };
                if let Some(Value::Object(node)) = root.pointer_mut(&pointer) {
                    *node = written_out(node, definition);
                }
                place(root, pointer, segments, types, shared, entered, targets);
                entered.pop();
                return;
            }
            place(root, def_pointer(&name), segments, types, shared, entered, targets);
            entered.pop();
        }
    }
    let Some(Value::Object(object)) = root.pointer(&pointer) else { return };
    let mut alternatives = Vec::new();
    for keyword in ALTERNATIVES {
        if let Some(Value::Array(items)) = object.get(keyword) {
            alternatives.extend((0..items.len()).map(|index| format!("{pointer}/{keyword}/{index}")));
        }
    }
    let children: Vec<String> = match segments.first() {
        None => Vec::new(),
        Some(&"*") => ["additionalProperties", "items"]
            .iter()
            .filter(|keyword| object.contains_key(**keyword))
            .map(|keyword| format!("{pointer}/{keyword}"))
            .collect(),
        Some(first) if object.get("properties").and_then(|properties| properties.get(*first)).is_some() => {
            vec![format!("{pointer}/properties/{}", escape(first))]
        }
        Some(_) => Vec::new(),
    };
    for alternative in alternatives {
        place(root, alternative, segments, types, shared, entered, targets);
    }
    for child in children {
        place(root, child, &segments[1..], types, shared, &mut Vec::new(), targets);
    }
}

/// The marks below one place of a definition, relative to the place: each
/// mark's path below the place, its types, its marks, its reading of markup
/// and its default entries.
type Below<'m> =
    Vec<(String, Option<&'m [ValueType]>, &'m [Mark], Option<MarkupReading>, Option<&'m Map<String, Value>>)>;

/// The paths of `marks`, each split into its segments, with whether the mark
/// applies to some types of value only: such a mark is written on a node that
/// states its types, which may lie inside a definition the place refers to.
type Paths<'m> = Vec<(Vec<&'m str>, bool)>;

/// Whether the mark at `marked`, of the kind `typed` ([`Paths`]), is written
/// inside the definitions that the place `place` refers to: its path lies
/// below the place, or at the place for a mark that applies to some types of
/// value only.
fn inside(marked: &[&str], typed: bool, place: &[String]) -> bool {
    (marked.len() > place.len() || (typed && marked.len() == place.len()))
        && marked.iter().zip(place).all(|(a, b)| a == b)
}

/// The definitions of `root` whose places all have the same marks inside
/// them ([`inside`]; none, for a place inside which no mark lies): the marks
/// inside a place can then be written in the definition itself.
fn shared<'d>(
    root: &Value,
    marks: &[KeyMark],
    defaults: &impl Fn(&str) -> Option<&'d Map<String, Value>>,
) -> BTreeSet<String> {
    let paths: Paths<'_> = marks.iter().map(|mark| (mark.path.split('.').collect(), mark.types.is_some())).collect();
    let mut places: BTreeMap<String, Vec<Option<Vec<String>>>> = BTreeMap::new();
    if let Some(Value::Object(properties)) = root.get("properties") {
        for (key, node) in properties {
            enter(root, node, vec![key.clone()], &paths, &mut Vec::new(), &mut places);
        }
    }
    let below = |place: &Option<Vec<String>>| -> Below<'_> {
        let Some(place) = place else { return Vec::new() };
        marks
            .iter()
            .zip(&paths)
            .filter(|(_, (path, typed))| inside(path, *typed, place))
            .map(|(mark, (path, _))| {
                let below = path[place.len()..].join(".");
                (below, mark.types.as_deref(), mark.marks.as_slice(), mark.markup, defaults(&mark.path))
            })
            .collect()
    };
    places
        .into_iter()
        .filter(|(_, places)| places.windows(2).all(|pair| below(&pair[0]) == below(&pair[1])))
        .map(|(name, _)| name)
        .collect()
}

/// Records in `places` each place, at `path`, of every definition that `node`
/// refers to, or that the definitions it refers to refer to; `None` for a
/// place inside which no mark of `paths` lies ([`inside`]). `entered` holds the
/// definitions entered on the way, each entered once.
fn enter(
    root: &Value,
    node: &Value,
    path: Vec<String>,
    paths: &[(Vec<&str>, bool)],
    entered: &mut Vec<String>,
    places: &mut BTreeMap<String, Vec<Option<Vec<String>>>>,
) {
    let marked_below = paths.iter().any(|(marked, typed)| inside(marked, *typed, &path));
    if !marked_below {
        for name in reached(root, node) {
            places.entry(name).or_default().push(None);
        }
        return;
    }
    let Value::Object(object) = node else { return };
    if let Some(name) = local_ref(node) {
        places.entry(name.clone()).or_default().push(Some(path.clone()));
        if let Some(definition) = root.pointer(&def_pointer(&name)).filter(|_| !entered.contains(&name)) {
            entered.push(name);
            enter(root, definition, path.clone(), paths, entered, places);
            entered.pop();
        }
    }
    for keyword in ALTERNATIVES {
        for item in object.get(keyword).and_then(Value::as_array).into_iter().flatten() {
            enter(root, item, path.clone(), paths, entered, places);
        }
    }
    if let Some(Value::Object(properties)) = object.get("properties") {
        for (key, property) in properties {
            let mut below = path.clone();
            below.push(key.clone());
            enter(root, property, below, paths, entered, places);
        }
    }
    for keyword in ["additionalProperties", "items"] {
        if let Some(inner) = object.get(keyword) {
            let mut below = path.clone();
            below.push("*".to_string());
            enter(root, inner, below, paths, entered, places);
        }
    }
}

/// The names of the definitions that `node` refers to, and of those that these
/// definitions, found in the `$defs` of `root`, refer to in turn.
fn reached(root: &Value, node: &Value) -> BTreeSet<String> {
    let mut found = Vec::new();
    refs(node, false, &mut found);
    let mut reached = BTreeSet::new();
    while let Some(name) = found.pop() {
        if reached.insert(name.clone()) {
            if let Some(definition) = root.pointer(&def_pointer(&name)) {
                refs(definition, false, &mut found);
            }
        }
    }
    reached
}

/// Adds to `found` the definition named by every `$ref` of `node`; `map` says
/// that `node` is a map from a name to a schema.
fn refs(node: &Value, map: bool, found: &mut Vec<String>) {
    match node {
        Value::Object(object) if map => object.values().for_each(|schema| refs(schema, false, found)),
        Value::Object(object) => {
            if let Some(name) = local_ref(node) {
                found.push(name);
            }
            for (keyword, value) in object {
                match keyword.as_str() {
                    keyword if DATA_KEYWORDS.contains(&keyword) || keyword == "$defs" => {}
                    keyword => refs(value, SCHEMA_MAPS.contains(&keyword), found),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| refs(item, false, found)),
        _ => {}
    }
}

/// Lets each entry of every object of `schema` marked
/// [`remove-key-when-value-is-false`](Mark::RemoveKeyWhenValueIsFalse) be `false`, which
/// removes the entry that the lower sources give: the object's `additionalProperties`
/// becomes `anyOf` the value `false` and the entry's schema.
pub(super) fn removable_entries(schema: &mut Value) {
    match schema {
        Value::Object(object) => {
            if lists_mark(object, Mark::RemoveKeyWhenValueIsFalse) {
                if let Some(entry) = object.remove("additionalProperties") {
                    let removal = serde_json::json!({
                        "const": false,
                        "description": "`false` removes the entry of this name that the feature's defaults or a package used here give.",
                    });
                    object.insert("additionalProperties".into(), serde_json::json!({ "anyOf": [removal, entry] }));
                }
            }
            for (keyword, value) in object.iter_mut() {
                match (keyword.as_str(), value) {
                    (keyword, _) if DATA_KEYWORDS.contains(&keyword) => {}
                    (keyword, Value::Object(schemas)) if SCHEMA_MAPS.contains(&keyword) => {
                        schemas.values_mut().for_each(removable_entries);
                    }
                    (_, value) => removable_entries(value),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(removable_entries),
        _ => {}
    }
}

/// The keywords that describe a node or name it, and the definitions that a root
/// holds: they constrain no value. A keyword that begins with `x-` is one of them too
/// ([`describes`]).
const DESCRIBING_KEYWORDS: [&str; 13] = [
    "title",
    "description",
    "default",
    "examples",
    "deprecated",
    "readOnly",
    "writeOnly",
    "$comment",
    "$schema",
    "$id",
    "$anchor",
    "$defs",
    "definitions",
];

/// Whether `keyword` describes its node and constrains no value
/// ([`DESCRIBING_KEYWORDS`], and every keyword that begins with `x-`, the marks among
/// them).
fn describes(keyword: &str) -> bool {
    DESCRIBING_KEYWORDS.contains(&keyword) || keyword.starts_with("x-")
}

/// Lets every node of `schema` marked
/// [`set-to-default-with-null`](Mark::SetToDefaultWithNull) be `null`, which gives the
/// setting its default: the node becomes `anyOf` the value `null` and the keywords that
/// constrained its value. The keywords that describe the node ([`describes`]) stay on
/// it, its marks among them, in their order.
pub(super) fn null_gives_default(schema: &mut Value) {
    match schema {
        Value::Object(object) => {
            if lists_mark(object, Mark::SetToDefaultWithNull) {
                let mut constraints = Map::new();
                for (keyword, value) in std::mem::take(object) {
                    if describes(&keyword) {
                        object.insert(keyword, value);
                    } else {
                        constraints.insert(keyword, value);
                    }
                }
                let null = serde_json::json!({
                    "type": "null",
                    "description": "`null` gives this setting its default.",
                });
                object.insert("anyOf".into(), Value::Array(vec![null, Value::Object(constraints)]));
            }
            for (keyword, value) in object.iter_mut() {
                match (keyword.as_str(), value) {
                    (keyword, _) if DATA_KEYWORDS.contains(&keyword) => {}
                    (keyword, Value::Object(schemas)) if SCHEMA_MAPS.contains(&keyword) => {
                        schemas.values_mut().for_each(null_gives_default);
                    }
                    (_, value) => null_gives_default(value),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(null_gives_default),
        _ => {}
    }
}

/// Whether `object`, a node of a schema, lists `mark` under [`MARKS_KEYWORD`].
fn lists_mark(object: &Map<String, Value>, mark: Mark) -> bool {
    object
        .get(MARKS_KEYWORD)
        .and_then(Value::as_array)
        .is_some_and(|marks| marks.iter().any(|name| name == mark.name()))
}

/// Removes the keyword `required` at every place of `schema`, the schema of a feature's
/// settings as [`SettingsDecl::json_schema`](super::SettingsDecl::json_schema) returns
/// it, that is marked [`merge-object-key-values`](Mark::MergeObjectKeyValues).
///
/// The sources of the settings are combined key by key at such a place, so one source may
/// write some of the keys there and leave the others to the lower sources. A schema of one
/// source cannot know what the lower sources give: the keys required there hold for the
/// value combined from every source, which the program checks when it reads the settings.
///
/// A place is the marked node, its alternatives (`anyOf`, `oneOf`, `allOf`, and theirs in
/// turn) and the definition of `schema`'s own `$defs` that the node or one of its
/// alternatives names with `$ref`, with that definition's alternatives and the definitions
/// they name in turn, each definition entered once. The nodes below a place keep their
/// `required`: the value of one key there is replaced whole.
///
/// A definition is changed where it stands in `$defs`, so a node without the mark that
/// names the same definition requires none of its keys either.
pub(super) fn optional_keys_where_combined(schema: &mut Value) {
    let mut names = Vec::new();
    optional_keys_at_marks(schema, &mut names);
    let mut entered = BTreeSet::new();
    while let Some(name) = names.pop() {
        if !entered.insert(name.clone()) {
            continue;
        }
        if let Some(Value::Object(definition)) = schema.get_mut("$defs").and_then(|defs| defs.get_mut(&name)) {
            optional_keys_at(definition, &mut names);
        }
    }
}

/// Removes `required` from each node of `schema` marked
/// [`merge-object-key-values`](Mark::MergeObjectKeyValues) and from its alternatives
/// ([`optional_keys_at`]), and adds to `names` the definitions that they name.
fn optional_keys_at_marks(schema: &mut Value, names: &mut Vec<String>) {
    match schema {
        Value::Object(object) => {
            if lists_mark(object, Mark::MergeObjectKeyValues) {
                optional_keys_at(object, names);
            }
            for (keyword, value) in object.iter_mut() {
                match (keyword.as_str(), value) {
                    (keyword, _) if DATA_KEYWORDS.contains(&keyword) => {}
                    (keyword, Value::Object(schemas)) if SCHEMA_MAPS.contains(&keyword) => {
                        schemas.values_mut().for_each(|schema| optional_keys_at_marks(schema, names));
                    }
                    (_, value) => optional_keys_at_marks(value, names),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| optional_keys_at_marks(item, names)),
        _ => {}
    }
}

/// Removes `required` from `node` and from its alternatives, theirs in turn, and adds to
/// `names` the definition of the schema's own `$defs` that each of them names with `$ref`.
fn optional_keys_at(node: &mut Map<String, Value>, names: &mut Vec<String>) {
    node.remove("required");
    if let Some(name) = object_ref(node) {
        names.push(name);
    }
    for keyword in ALTERNATIVES {
        if let Some(Value::Array(items)) = node.get_mut(keyword) {
            for item in items {
                if let Value::Object(item) = item {
                    optional_keys_at(item, names);
                }
            }
        }
    }
}
