//! Settings declared from data (`SettingsDecl::config_data`,
//! `config_data_read`, `options_data`, and the marks on the nodes of their schemas) and the reads by name that go with them
//! (`OptionKey::Data`, `Needs::option_named`, `StageCx::option_named`,
//! `RewriteCx::option_named`, `LoweringDecl::option_named`, the lowering
//! façade's `option_named`): the keys a schema gives, the values kept as
//! written, the bindings, the declaration's own mistakes, the schema, and the
//! reads through a run.

mod common;

use std::sync::Arc;

use serde_json::{Map, Value, json};

use flm_core::core::lowering::{DefaultMark, Lowering};
use flm_core::core::plan::{Overrides, Plan, PlanError, PlanRequest};
use flm_core::core::registry::{BuildError, BuildPhase, FeatureBuilder, FeatureInfo, FlmFeature};
use flm_core::core::run::RunOptions;
use flm_core::core::settings::{
    KeyMark, Mark, MarkupLayout, MarkupReading, ReadError, SettingsDecl, SettingsError, SettingsErrorKind, ValueType,
};
use flm_core::core::stage::{Effect, Needs, RewriteDecl, Scope, StageDecl};
use flm_core::model::addr::TreeId;
use flm_core::model::options::{Bind, DataValue, OptionError, OptionKey, OptionValues};
use flm_core::stdlib::backends::{lowering, pieces, text};
use flm_core::stdlib::features::blocks::Blocks;
use flm_core::stdlib::features::math;
use flm_core::stdlib::features::userdefs::{Userdefs, UserdefsConfig};

use common::lowering::{lowered, produces, render_with, rule};
use common::macro_def;
use common::pipeline::{
    LOG, Log, Note, doc_with_options, plan_for, registry, registry_error, rewrite, run, span, stage,
};

// --- fixtures ----------------------------------------------------------------------------------

type RegisterFn = dyn Fn(&mut FeatureBuilder<'_>) -> Result<(), BuildError> + Send + Sync;

/// A feature whose settings are the declaration `decl` and whose registration
/// the test supplies.
struct DataFeature {
    name: String,
    decl: SettingsDecl,
    register: Box<RegisterFn>,
}

impl FlmFeature for DataFeature {
    fn info(&self) -> FeatureInfo {
        FeatureInfo::new(self.name.as_str(), self.name.as_str())
    }

    fn register(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        (self.register)(b)
    }

    fn settings(&self) -> Option<SettingsDecl> {
        Some(self.decl.clone())
    }
}

fn data_feature(
    name: &str,
    decl: SettingsDecl,
    register: impl Fn(&mut FeatureBuilder<'_>) -> Result<(), BuildError> + Send + Sync + 'static,
) -> Arc<dyn FlmFeature> {
    Arc::new(DataFeature { name: name.to_string(), decl, register: Box::new(register) })
}

/// An object schema whose properties are `keys`, each of any value.
fn object_schema(keys: &[&str]) -> Value {
    let properties: Map<String, Value> =
        keys.iter().map(|key| (key.to_string(), json!({ "type": "integer" }))).collect();
    json!({ "type": "object", "properties": properties })
}

fn map(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        other => panic!("not a map: {other}"),
    }
}

fn invalid(result: Result<SettingsDecl, SettingsError>) -> SettingsError {
    match result {
        Ok(_) => panic!("the declaration was expected to be refused"),
        Err(error) => error,
    }
}

fn logged(run: &flm_core::core::run::Run) -> Vec<String> {
    run.table(LOG).unwrap().map(|log: &Log| log.0.clone()).unwrap_or_default()
}

// --- reading --------------------------------------------------------------------------------------

#[test]
fn a_data_configuration_keeps_the_keys_written_and_reads_as_an_empty_map_otherwise() {
    let decl = SettingsDecl::new("wc")
        .config_data(object_schema(&["min_length", "max_length"]), "The word count.")
        .expect("a sound declaration");
    assert_eq!(decl.keys().map(|key| key.name).collect::<Vec<_>>(), ["min_length", "max_length"]);
    assert!(decl.keys().all(|key| key.bind == Bind::Registry));
    assert_eq!(decl.option_types().collect::<Vec<_>>(), [(OptionKey::named("wc"), Bind::Registry)]);

    // The value written is kept as written, its type unchecked.
    let settings = decl.read(&map(json!({ "min_length": "three" }))).expect("a known key");
    assert_eq!(settings.config::<DataValue>(), Some(&DataValue(json!({ "min_length": "three" }))));
    assert!(settings.document_options().is_empty());
    assert!(settings.render_options().is_empty());

    // Nothing written: the empty map, not the schema's defaults.
    let empty = decl.read(&Map::new()).expect("nothing to refuse");
    assert_eq!(empty.config::<DataValue>(), Some(&DataValue(json!({}))));
}

#[test]
fn a_data_configuration_s_reader_answers_the_value_kept_or_the_value_at_fault() {
    let read = |data: Value| match &data["min_length"] {
        Value::Null => Ok(json!({ "min_length": 1 })),
        Value::Number(_) => Ok(data),
        other => Err(ReadError { path: "min_length".to_string(), detail: format!("must be a number, not `{other}`") }),
    };
    let decl = SettingsDecl::new("wc")
        .config_data_read(object_schema(&["min_length"]), "The word count.", Arc::new(read))
        .expect("a sound declaration");

    // The configuration kept is the reader's answer.
    let empty = decl.read(&Map::new()).expect("nothing to refuse");
    assert_eq!(empty.config::<DataValue>(), Some(&DataValue(json!({ "min_length": 1 }))));

    // A value at fault: its path below the feature's name, the reader's detail.
    let errors = decl.read(&map(json!({ "min_length": "three" }))).expect_err("a value at fault");
    let found: Vec<(&str, SettingsErrorKind)> =
        errors.iter().map(|error| (error.path.as_str(), error.kind)).collect();
    assert_eq!(found, [("wc.min_length", SettingsErrorKind::InvalidValue)]);
}

#[test]
fn a_key_outside_the_schema_s_properties_is_an_unknown_key() {
    let decl = SettingsDecl::new("wc")
        .config_data(object_schema(&["min_length"]), "")
        .and_then(|decl| decl.options_data("wc.display", Bind::Document, object_schema(&["size"]), ""))
        .expect("a sound declaration");
    let errors = decl
        .read(&map(json!({ "minlength": 3, "size": 2, "colour": 1 })))
        .expect_err("two unknown keys");
    let found: Vec<(&str, SettingsErrorKind)> =
        errors.iter().map(|error| (error.path.as_str(), error.kind)).collect();
    assert_eq!(
        found,
        [("wc.minlength", SettingsErrorKind::UnknownKey), ("wc.colour", SettingsErrorKind::UnknownKey)]
    );
}

#[test]
fn a_data_option_goes_to_the_document_or_the_render_request_by_its_binding() {
    let decl = SettingsDecl::new("wc")
        .options_data("wc.document", Bind::Document, object_schema(&["a"]), "")
        .and_then(|decl| decl.options_data("wc.render", Bind::Render, object_schema(&["b"]), ""))
        .and_then(|decl| decl.options_data("wc.either", Bind::Either, object_schema(&["c"]), ""))
        .and_then(|decl| decl.options_data("wc.unwritten", Bind::Either, object_schema(&["d"]), ""))
        .expect("a sound declaration");
    let settings = decl.read(&map(json!({ "a": 1, "b": 2, "c": 3 }))).expect("known keys");
    let document = settings.document_options();
    let render = settings.render_options();
    assert_eq!(document.get_named("wc.document"), Some(&json!({ "a": 1 })));
    assert_eq!(document.get_named("wc.either"), Some(&json!({ "c": 3 })));
    assert_eq!(render.get_named("wc.render"), Some(&json!({ "b": 2 })));
    assert_eq!(render.len(), 1);
    // An option none of whose keys is written gets no value.
    assert_eq!(document.len(), 2);
    assert_eq!(document.get_named("wc.unwritten"), None);
    assert_eq!(settings.config::<DataValue>(), None);
}

// --- the declaration's own mistakes ---------------------------------------------------------------

#[test]
fn a_data_declaration_that_contradicts_itself_is_an_error() {
    let check = |error: SettingsError, path: &str| {
        assert_eq!(error.kind, SettingsErrorKind::InvalidDeclaration, "{error}");
        assert_eq!(error.path, path);
    };
    // S1: a schema without `properties`, for the configuration and for an option.
    check(invalid(SettingsDecl::new("wc").config_data(json!({ "type": "object" }), "")), "wc");
    check(
        invalid(SettingsDecl::new("wc").options_data("wc.display", Bind::Document, json!(true), "")),
        "wc",
    );
    // S2: a key declared twice, across a configuration and an option.
    let configured = SettingsDecl::new("wc").config_data(object_schema(&["a", "b"]), "").unwrap();
    check(
        invalid(configured.clone().options_data("wc.display", Bind::Render, object_schema(&["b"]), "")),
        "wc.b",
    );
    // S3: a second configuration.
    check(invalid(configured.config_data(object_schema(&["c"]), "")), "wc");
    // S4: an option bound to the registry.
    check(
        invalid(SettingsDecl::new("wc").options_data("wc.fixed", Bind::Registry, object_schema(&["a"]), "")),
        "wc",
    );
}

// --- the schema -----------------------------------------------------------------------------------

#[test]
fn a_reference_that_leads_to_no_definition_is_refused() {
    let schema = |key: &str, reference: &str| {
        json!({ "type": "object", "properties": { key: { "items": { "$ref": reference } } } })
    };
    let refused = |result: Result<SettingsDecl, SettingsError>, path: &str, reference: &str| {
        let error = invalid(result);
        assert_eq!((error.path.as_str(), error.kind), (path, SettingsErrorKind::InvalidDeclaration));
        assert!(error.detail.contains(reference), "{}", error.detail);
    };
    let new = || SettingsDecl::new("wc");
    // A definition that the schema does not hold, and references of another form.
    for reference in ["#/$defs/missing", "#/properties/a", "#"] {
        refused(new().config_data(schema("a", reference), ""), "wc", reference);
        refused(new().options_data("wc.show", Bind::Document, schema("a", reference), ""), "wc", reference);
        refused(new().entry_data("other", "map.one", "map ‘one’", schema("a", reference)), "other.map.one", reference);
    }

    // The name of a definition may be written with escapes, and its marks are read.
    let reference = "#/$defs/length%20in%20words~1lines";
    let mut whole = schema("a", reference);
    whole["$defs"] = json!({ "length in words/lines": { "type": "string", "x-flm-marks": ["markup"] } });
    whole["default"] = json!({ "$ref": "#/$defs/missing" });
    let decl = new().config_data(whole.clone(), "").expect("the definition is in the schema");
    assert_eq!(decl.marks()[0].path, "a.*");
    // The definition of one part does not serve another.
    refused(decl.options_data("wc.show", Bind::Document, schema("b", reference), ""), "wc", reference);
    // In an entry in force, each reference leads to the definition under its name there, that
    // of a key named as a keyword of JSON Schema too.
    whole["properties"]["default"] = json!({ "items": { "$ref": reference } });
    let maps = json!({ "type": "object", "properties": { "map": { "additionalProperties": { "type": "object" } } } });
    let maps = SettingsDecl::new("other").config_data(maps, "").unwrap().open_entries("map.*");
    let entry = new().entry_data("other", "map.one", "map ‘one’", whole).expect("the definition is in the schema");
    let printed = maps.with_entries(entry.entries()).json_schema();
    for key in ["a", "default"] {
        let node = &printed["properties"]["map"]["properties"]["one"]["properties"][key]["items"];
        assert_eq!(node["$ref"], "#/$defs/map.one.length%20in%20words~1lines", "{key}");
    }
    assert_eq!(printed["$defs"]["map.one.length in words/lines"]["type"], "string");
}

#[test]
fn the_schema_of_a_data_part_is_the_schema_given_with_its_binding_marks_and_defaults() {
    let merged = json!(["merge-object-key-values", "remove-key-when-value-is-false"]);
    let schema = json!({
        "type": "object",
        "properties": {
            "kinds": {
                "type": "object",
                "description": "The [kinds](crate::Kind) of words.",
                "default": { "word": { "min": 1 } },
                "x-flm-marks": merged,
            },
            "label": { "$ref": "#/$defs/Label", "x-flm-marks": ["markup"] },
            "anything": true,
        },
        "$defs": { "Label": { "type": "string", "description": "A label, in `markup`." } },
    });
    let defaults = map(json!({ "word": { "min": 1 } }));
    let decl = SettingsDecl::new("wc")
        .config_data(schema, "The word count's configuration.")
        .and_then(|decl| {
            decl.options_data("wc.display", Bind::Render, object_schema(&["size"]), "How it shows.")
        })
        .expect("a sound declaration");
    assert_eq!(decl.default_entries("kinds"), Some(&defaults));
    assert!(decl.has_mark("kinds", Mark::MergeObjectKeyValues));
    assert!(decl.has_mark("kinds", Mark::RemoveKeyWhenValueIsFalse));
    // The schema's description is the documentation texts the declaration gives.
    #[cfg(feature = "docs")]
    assert_eq!(
        decl.json_schema(),
        json!({
            "description": "The word count's configuration.\n\nHow it shows.",
            "type": "object",
            "properties": {
                "kinds": {
                    "type": "object",
                    "description": "The kinds of words.",
                    "default": { "word": { "min": 1 } },
                    "x-flm-marks": merged,
                    "x-flm-bind": "registry",
                },
                "label": { "$ref": "#/$defs/Label", "x-flm-marks": ["markup"], "x-flm-bind": "registry" },
                "anything": { "x-flm-bind": "registry" },
                "size": { "type": "integer", "x-flm-bind": "render" },
            },
            "additionalProperties": false,
            "$defs": { "Label": { "type": "string", "description": "A label, in `markup`." } },
        })
    );
}

#[test]
fn each_mark_written_on_a_node_is_in_the_declaration_at_the_node_s_path_and_on_the_printed_node() {
    // Each mark, on a node at the top level, below a key, and under `*` (through a
    // definition of the schema's own `$defs`).
    for mark in Mark::ALL {
        let marks = json!([mark.name()]);
        let schema = json!({
            "type": "object",
            "properties": {
                "top": { "type": "object", "x-flm-marks": marks },
                "outer": {
                    "type": "object",
                    "properties": { "inner": { "type": "object", "x-flm-marks": marks } },
                },
                "entries": { "type": "object", "additionalProperties": { "$ref": "#/$defs/Entry" } },
            },
            "$defs": {
                "Entry": { "type": "object", "properties": { "text": { "type": "object", "x-flm-marks": marks } } },
            },
        });
        let decl = SettingsDecl::new("wc").config_data(schema, "").expect("a sound declaration");
        let paths: Vec<&str> = decl.marks().iter().map(|marked| marked.path.as_str()).collect();
        assert_eq!(paths, ["top", "outer.inner", "entries.*.text"], "{mark}");
        assert!(decl.marks().iter().all(|marked| marked.marks == [mark]), "{mark}");
        let printed = decl.json_schema();
        assert_eq!(printed["properties"]["top"]["x-flm-marks"], marks, "{mark}");
        assert_eq!(printed["properties"]["outer"]["properties"]["inner"]["x-flm-marks"], marks, "{mark}");
        assert_eq!(printed["$defs"]["Entry"]["properties"]["text"]["x-flm-marks"], marks, "{mark}");
        assert_eq!(printed["properties"]["entries"]["additionalProperties"], json!({ "$ref": "#/$defs/Entry" }));
        assert!(printed.get("x-flm-marks").is_none(), "{mark}");
    }
}

#[test]
fn the_schema_of_one_source_lets_an_entry_be_false_and_requires_no_key_where_the_sources_combine() {
    // A collection of records, `kinds`: its entries name the definition `Kind`, whose field
    // `mark` names the definition `Mark`. The definition `Size` is outside every place.
    let schema = json!({
        "type": "object",
        "properties": {
            "kinds": {
                "type": "object",
                "additionalProperties": { "$ref": "#/$defs/Kind", "x-flm-marks": ["merge-object-key-values"] },
                "x-flm-marks": ["merge-object-key-values", "remove-key-when-value-is-false"],
            },
            "size": { "$ref": "#/$defs/Size" },
        },
        "$defs": {
            "Kind": {
                "type": "object",
                "properties": { "title": { "type": "string" }, "mark": { "$ref": "#/$defs/Mark" } },
                "required": ["title"],
            },
            "Mark": { "type": "object", "properties": { "formats": { "type": "string" } }, "required": ["formats"] },
            "Size": { "type": "object", "properties": { "width": { "type": "integer" } }, "required": ["width"] },
        },
    });
    let decl = SettingsDecl::new("wc").config_data(schema, "").expect("a sound declaration");
    let combined = decl.json_schema();
    let source = decl.source_json_schema();
    // The value combined from every source: an entry is a record, which requires its title.
    assert_eq!(combined["properties"]["kinds"]["additionalProperties"]["$ref"], "#/$defs/Kind");
    assert_eq!(combined["$defs"]["Kind"]["required"], json!(["title"]));
    // One source: an entry may be `false`, and its record requires no field; the values
    // below it, replaced whole, and the definitions outside a place keep their `required`.
    let entry = &source["properties"]["kinds"]["additionalProperties"]["anyOf"];
    assert_eq!(entry[0]["const"], false);
    assert_eq!(entry[1]["$ref"], "#/$defs/Kind");
    assert_eq!(entry[1]["x-flm-marks"], json!(["merge-object-key-values"]));
    assert!(source["$defs"]["Kind"].get("required").is_none());
    assert_eq!(source["$defs"]["Mark"]["required"], json!(["formats"]));
    assert_eq!(source["$defs"]["Size"]["required"], json!(["width"]));
}

#[test]
fn the_schema_of_one_source_admits_null_where_null_gives_a_setting_its_default() {
    let schema = json!({
        "type": "object",
        "properties": {
            "width": { "type": "integer", "minimum": 1, "default": 80, "x-flm-marks": ["set-to-default-with-null"] },
            "height": { "type": "integer" },
        },
    });
    let decl = SettingsDecl::new("wc").config_data(schema, "").expect("a sound declaration");
    // The value combined from every source: a `null` there has become the default.
    assert_eq!(decl.json_schema()["properties"]["width"]["type"], "integer");
    // One source: the setting may be `null`; what constrained its value is the other
    // alternative, and its default and its marks stay on its node.
    let source = decl.source_json_schema();
    let width = &source["properties"]["width"];
    assert_eq!(width["anyOf"][0]["type"], "null");
    assert_eq!(width["anyOf"][1], json!({ "type": "integer", "minimum": 1 }));
    assert!(width.get("type").is_none());
    assert_eq!(width["default"], 80);
    assert_eq!(width["x-flm-marks"], json!(["set-to-default-with-null"]));
    // A setting without the mark is as in the combined schema.
    assert_eq!(source["properties"]["height"], decl.json_schema()["properties"]["height"]);
}

// --- marks by type, and how a text in markup is read ----------------------------------------------

/// The schema of a configuration whose key `author` is a text in markup, or a
/// map whose `name` is one and whose `email` is not; `abstract` is a text laid
/// out as blocks.
fn author_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "author": {
                "anyOf": [
                    { "type": "string", "x-flm-marks": ["markup"] },
                    {
                        "type": "object",
                        "properties": {
                            "name": { "type": "string", "x-flm-marks": ["markup"] },
                            "email": { "type": "string" },
                        },
                    },
                ],
            },
            "abstract": { "type": ["string", "null"], "x-flm-marks": ["markup"], "x-flm-markup": { "layout": "blocks" } },
        },
    })
}

#[test]
fn a_mark_applies_to_the_values_of_the_types_its_node_states() {
    let decl = SettingsDecl::new("meta").config_data(author_schema(), "").expect("a sound declaration");
    let author: Vec<&KeyMark> = decl.marks_at("author").collect();
    let [author] = author.as_slice() else { panic!("one mark on ‘author’: {author:?}") };
    assert_eq!(author.types, Some(vec![ValueType::String]));
    assert_eq!(author.markup, Some(MarkupReading::default()));
    assert!(author.applies_to(&json!("Ada")));
    // The text alternative's mark does not reach the map, nor the texts inside it.
    assert!(!author.applies_to(&json!({ "name": "Ada", "email": "ada@example.org" })));
    assert!(decl.has_mark("author.name", Mark::Markup));
    assert!(!decl.has_mark("author.email", Mark::Markup));
    let abstract_ = decl.marks_at("abstract").next().expect("a mark on ‘abstract’");
    assert_eq!(abstract_.types, Some(vec![ValueType::Null, ValueType::String]));
    assert_eq!(abstract_.markup.map(|reading| reading.layout), Some(MarkupLayout::Blocks));
    // The printed schema writes each mark on its own alternative, and reads back as written.
    let printed = decl.json_schema();
    let alternatives = &printed["properties"]["author"]["anyOf"];
    assert_eq!(alternatives[0]["x-flm-marks"], json!(["markup"]));
    assert!(alternatives[1].get("x-flm-marks").is_none());
    assert!(printed["properties"]["author"].get("x-flm-marks").is_none());
    assert_eq!(printed["properties"]["abstract"]["x-flm-markup"], json!({ "layout": "blocks" }));
    let reread = SettingsDecl::new("meta").config_data(printed, "").expect("the printed schema reads back");
    assert_eq!(reread.marks(), decl.marks());
}

#[test]
fn a_mark_set_in_rust_and_a_node_without_type_apply_to_every_value() {
    let schema = json!({ "type": "object", "properties": { "note": { "x-flm-marks": ["markup"] } } });
    let decl = SettingsDecl::new("meta").config_data(schema, "").expect("a sound declaration");
    let note = decl.marks_at("note").next().expect("a mark on ‘note’");
    assert_eq!(note.types, None);
    assert!(note.applies_to(&json!("text")) && note.applies_to(&json!(["a", "b"])) && note.applies_to(&json!(3)));
    // A mark set in Rust applies to every value, whatever `type` its node states.
    let schema = json!({ "type": "object", "properties": { "title": { "type": "string" } } });
    let decl = SettingsDecl::new("meta").config_data(schema, "").expect("a sound declaration").markup("title");
    let title = decl.marks_at("title").next().expect("a mark on ‘title’");
    assert_eq!((title.types.as_deref(), title.marks.as_slice()), (None, [Mark::Markup].as_slice()));
    assert!(title.applies_to(&json!("text")) && title.applies_to(&json!(["a", "b"])));
}

#[test]
fn two_nodes_at_one_path_that_apply_to_a_common_type_with_different_marks_are_refused() {
    let at = |alternatives: Value| {
        let schema = json!({ "type": "object", "properties": { "source": { "anyOf": alternatives } } });
        SettingsDecl::new("meta").config_data(schema, "")
    };
    let refused = |result: Result<SettingsDecl, SettingsError>| {
        let error = invalid(result);
        assert_eq!((error.kind, error.path.as_str()), (SettingsErrorKind::InvalidDeclaration, "meta.source"), "{error}");
    };
    refused(at(json!([
        { "type": "string", "x-flm-marks": ["markup"] },
        { "type": ["string", "array"], "x-flm-marks": ["path"] },
    ])));
    // `integer` is a kind of `number`; a node without `type` applies to every value.
    refused(at(json!([{ "type": "number", "x-flm-marks": ["markup"] }, { "type": "integer", "x-flm-marks": ["path"] }])));
    refused(at(json!([{ "x-flm-marks": ["markup"] }, { "type": "string", "x-flm-marks": ["path"] }])));
    // The same marks read differently.
    refused(at(json!([
        { "type": "string", "x-flm-marks": ["markup"] },
        { "type": "string", "x-flm-marks": ["markup"], "x-flm-markup": { "layout": "blocks" } },
    ])));
    // Different types, or the same marks: sound.
    at(json!([{ "type": "string", "x-flm-marks": ["markup"] }, { "type": "array", "x-flm-marks": ["path"] }]))
        .expect("different types");
    at(json!([{ "type": "string", "x-flm-marks": ["markup"] }, { "x-flm-marks": ["markup"] }])).expect("the same marks");
}

#[test]
fn a_mark_markup_set_in_rust_over_a_node_that_reads_the_text_otherwise_is_refused() {
    let declaration = |layout: &str| {
        let node = json!({ "type": "string", "x-flm-marks": ["markup"], "x-flm-markup": { "layout": layout } });
        let schema = json!({ "type": "object", "properties": { "text": node } });
        SettingsDecl::new("meta").config_data(schema, "").expect("a sound declaration")
    };
    // The mark set in Rust reads the text as inline content, as the node does.
    declaration("inline").markup("text");
    let refused = std::panic::catch_unwind(|| declaration("blocks").markup("text"));
    assert!(refused.is_err(), "two readings of the text at ‘text’");
}

#[test]
fn the_keyword_x_flm_markup_is_refused_without_the_mark_markup_and_with_a_key_or_value_it_does_not_have() {
    let refused = |node: Value| {
        let schema = json!({ "type": "object", "properties": { "text": node } });
        let error = invalid(SettingsDecl::new("meta").config_data(schema, ""));
        assert_eq!((error.kind, error.path.as_str()), (SettingsErrorKind::InvalidDeclaration, "meta.text"), "{error}");
    };
    refused(json!({ "type": "string", "x-flm-markup": { "layout": "blocks" } }));
    refused(json!({ "type": "string", "x-flm-marks": ["path"], "x-flm-markup": { "layout": "blocks" } }));
    refused(json!({ "type": "string", "x-flm-marks": ["markup"], "x-flm-markup": { "parsing": {} } }));
    refused(json!({ "type": "string", "x-flm-marks": ["markup"], "x-flm-markup": { "layout": "auto" } }));
    refused(json!({ "type": "string", "x-flm-marks": ["markup"], "x-flm-markup": "blocks" }));
    refused(json!({ "type": "text", "x-flm-marks": ["markup"] }));
    let schema = json!({
        "type": "object",
        "properties": { "text": { "type": "string", "x-flm-marks": ["markup"], "x-flm-markup": { "layout": "inline" } } },
    });
    let decl = SettingsDecl::new("meta").config_data(schema, "").expect("a sound declaration");
    let text = decl.marks_at("text").next().expect("a mark on ‘text’");
    assert_eq!(text.markup.map(|reading| reading.layout), Some(MarkupLayout::Inline));
}

// --- reads by name through a run ------------------------------------------------------------------

/// The feature `t`: the data option `t.display`, either-bound, and a stage
/// `t.report` that logs what it reads of it with `reads` declared.
fn display_feature(needs: Needs) -> Arc<dyn FlmFeature> {
    let decl = SettingsDecl::new("t")
        .options_data("t.display", Bind::Either, object_schema(&["size"]), "")
        .expect("a sound declaration");
    data_feature("t", decl, move |b| {
        b.table(LOG, "what the stage read")?;
        b.stage(stage(
            StageDecl::new("t.report", Effect::Compute, Scope::Document).writes(LOG),
            needs.clone(),
            |cx, out| {
                let seen = match cx.option_named("t.display") {
                    Ok(value) => value.to_string(),
                    Err(OptionError::UndeclaredRead { stage, option, declared }) => {
                        format!("undeclared read: {stage} {option} {declared:?}")
                    }
                    Err(other) => format!("{other:?}"),
                };
                out.table(LOG).expect("declared").0.push(seen);
            },
        ))
    })
}

fn display(size: u32) -> OptionValues {
    let mut values = OptionValues::new();
    values.set_named("t.display", json!({ "size": size }));
    values
}

#[test]
fn a_stage_reads_a_data_option_by_name_from_the_document_the_render_request_or_its_default() {
    let registry = registry(vec![display_feature(Needs::new().option_named("t.display"))]);
    let seen = |document: OptionValues, render: OptionValues| {
        let doc = doc_with_options(&registry, &["x"], document);
        let request = PlanRequest::new().demand("t.log").render_options(render);
        logged(&run(&doc, &plan_for(&registry, &request), &RunOptions::new()))
    };
    assert_eq!(seen(display(1), display(2)), [r#"{"size":2}"#]);
    assert_eq!(seen(display(1), OptionValues::new()), [r#"{"size":1}"#]);
    assert_eq!(seen(OptionValues::new(), OptionValues::new()), ["{}"]);
    // The value enters the plan's identity like any render option value.
    let key = |render: OptionValues| {
        plan_for(&registry, &PlanRequest::new().demand("t.log").render_options(render)).key()
    };
    assert_eq!(key(display(1)), key(display(1)));
    assert_ne!(key(display(1)), key(display(2)));
}

#[test]
fn a_read_by_name_the_stage_did_not_declare_is_refused_with_the_name() {
    // At run time, a read the stage did not declare.
    let undeclared = registry(vec![display_feature(Needs::new())]);
    let doc = doc_with_options(&undeclared, &["x"], display(1));
    let request = PlanRequest::new().demand("t.log");
    assert_eq!(
        logged(&run(&doc, &plan_for(&undeclared, &request), &RunOptions::new())),
        ["undeclared read: t.report t.display []"]
    );
    // At plan time, a declared read of a name no feature declares.
    let registry = registry(vec![display_feature(Needs::new().option_named("t.nothing"))]);
    match Plan::build(&registry, &PlanRequest::new().demand("t.log")).expect_err("undeclared") {
        PlanError::NeedsUndeclared { stage, kind, name, roster, .. } => {
            assert_eq!(stage, "t.report");
            assert_eq!(kind, "option type");
            assert_eq!(name, "t.nothing");
            assert_eq!(roster, ["t.display"]);
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn a_rewrite_stage_reads_a_data_option_by_name() {
    let decl = SettingsDecl::new("t")
        .options_data("t.display", Bind::Document, object_schema(&["size"]), "")
        .expect("a sound declaration");
    let registry = registry(vec![data_feature("t", decl, |b| {
        b.rewrite_stage(rewrite(
            RewriteDecl::new("t.rw", "t.rewritten"),
            Needs::new().option_named("t.display"),
            |_, tree, cx, diags| {
                let detail = cx.option_named("t.display").unwrap().to_string();
                diags.push(techy::error::Diagnostic::note(Note { detail }, span()));
                Ok(Arc::clone(tree))
            },
        ))
    })]);
    let doc = doc_with_options(&registry, &["x"], display(4));
    let run = run(&doc, &plan_for(&registry, &PlanRequest::new().demand("t.rewritten")), &RunOptions::new());
    let seen: Vec<String> =
        run.pipeline_diagnostics().conditions::<Note>().map(|note| note.detail.clone()).collect();
    assert_eq!(seen, [r#"{"size":4}"#]);
}

#[test]
fn two_features_declaring_one_data_option_name_are_a_duplicate() {
    let declaring = |feature: &str| {
        let decl = SettingsDecl::new(feature)
            .options_data("shared.display", Bind::Document, object_schema(&["size"]), "")
            .expect("a sound declaration");
        data_feature(feature, decl, |_| Ok(()))
    };
    let error = registry_error(vec![declaring("t.a"), declaring("t.b")]);
    assert_eq!(error.phase, BuildPhase::Validate);
    match &error.errors[0] {
        BuildError::Duplicate { kind, name, first, second } => {
            assert_eq!(*kind, "option type");
            assert_eq!(name, "shared.display");
            assert_eq!(first, "t.a");
            assert_eq!(second, "t.b");
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn a_declaration_with_a_key_named_enabled_is_refused() {
    let check = |error: SettingsError| {
        assert_eq!(error.kind, SettingsErrorKind::InvalidDeclaration, "{error}");
        assert_eq!(error.path, "t.enabled");
    };
    check(invalid(SettingsDecl::new("t").config_data(object_schema(&["size", "enabled"]), "")));
    check(invalid(SettingsDecl::new("t").options_data(
        "t.display",
        Bind::Document,
        object_schema(&["enabled"]),
        "",
    )));
}

#[test]
fn a_lowering_rule_reads_a_data_option_by_name() {
    let reading = rule(
        "t.foo.lower.default",
        "t.foo",
        produces(&[]).option_named("w.width"),
        DefaultMark::Everywhere,
        |_, cx, lw| {
            let width = lw.option_named("w.width")?["w"].to_string();
            Ok(Lowering::Emit(vec![lw.text(cx, &width)?]))
        },
    );
    let decl = SettingsDecl::new("w")
        .options_data("w.width", Bind::Render, object_schema(&["w"]), "")
        .expect("a sound declaration");
    // The registry of `common::lowering::registry`, with the feature `w`.
    let features: Vec<Arc<dyn FlmFeature>> = vec![
        lowering::feature(),
        pieces::feature(),
        text::feature(),
        flm_core::stdlib::check_feature(),
        Arc::new(Blocks::default()),
        Arc::new(Userdefs::new(UserdefsConfig::new())),
        math::feature(),
        flm_core::math_passthrough::feature(),
        common::pipeline::feature("t", move |b| {
            b.element(macro_def("t", "foo", 1))?;
            b.lowering_rule(reading.clone())
        }),
        data_feature("w", decl, |_| Ok(())),
    ];
    let registry = registry(features);
    let mut render_options = OptionValues::new();
    render_options.set_named("w.width", json!({ "w": 7 }));
    let run = render_with(&registry, &["\\foo{b}"], &Overrides { render_options, ..Overrides::none() });
    let lowered = &lowered(&run, TreeId::tree(0)).tree;
    let texts: Vec<String> =
        lowered.iter_storage_order().filter_map(|node| node.chars().map(String::from)).collect();
    assert_eq!(texts, ["7"]);
}

// --- both kinds of parts --------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Hash, serde::Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
struct PageOptions {
    /// The page's width, in characters.
    width: u32,
}

#[test]
fn a_rust_part_and_a_data_part_live_in_one_declaration() {
    let decl = SettingsDecl::new("page")
        .options::<PageOptions>(Bind::Render, "The page.")
        .options_data("page.extra", Bind::Document, object_schema(&["note"]), "Extra.")
        .expect("a sound declaration");
    let keys: Vec<(String, Bind)> = decl.keys().map(|key| (key.name, key.bind)).collect();
    assert_eq!(keys, [("width".to_string(), Bind::Render), ("note".to_string(), Bind::Document)]);
    assert_eq!(
        decl.option_types().collect::<Vec<_>>(),
        [(OptionKey::of::<PageOptions>(), Bind::Render), (OptionKey::named("page.extra"), Bind::Document)]
    );
    let settings = decl.read(&map(json!({ "width": 72, "note": 5 }))).expect("known keys");
    assert_eq!(settings.render_options().get::<PageOptions>().map(|page| page.width), Some(72));
    assert_eq!(settings.document_options().get_named("page.extra"), Some(&json!({ "note": 5 })));
    let schema = decl.json_schema();
    assert_eq!(schema["properties"]["width"]["x-flm-bind"], json!("render"));
    assert_eq!(schema["properties"]["note"]["x-flm-bind"], json!("document"));

    // A data part may not declare a key of the Rust part.
    let error = invalid(
        SettingsDecl::new("page")
            .options::<PageOptions>(Bind::Render, "")
            .options_data("page.extra", Bind::Document, object_schema(&["width"]), ""),
    );
    assert_eq!((error.kind, error.path.as_str()), (SettingsErrorKind::InvalidDeclaration, "page.width"));

    // The registry declares both option types.
    let registry = registry(vec![data_feature("page", decl, |_| Ok(()))]);
    let extra = registry.option_decl(&OptionKey::named("page.extra")).expect("declared");
    assert_eq!((extra.bind, extra.owner.as_str()), (Bind::Document, "page"));
    #[cfg(feature = "docs")]
    assert_eq!(extra.docs, "Extra.");
    assert!(registry.option_decl(&OptionKey::of::<PageOptions>()).is_some());
}
