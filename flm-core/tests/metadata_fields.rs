//! The declared fields of the metadata: the default fields, a field declared by another
//! feature and one declared in the settings of the `metadata` feature are fields of the
//! registry, with their marks; a field of the configuration takes the place of a default one
//! of its key; the registry build refuses a key that two features declare, a key that holds
//! `.` and a schema whose marks cannot be read; a key no field declares is kept as data.

mod common;

use std::sync::Arc;

use flm_core::core::registry::{
    BuildError, FeatureBuilder, FeatureInfo, FlmFeature, FlmRegistry, PackageEntry, PackageFactory, RegistryBuilder,
    RegistryInputs, RegistryBuildError,
};
use flm_core::core::settings::{Mark, PackageSettings};
use flm_core::stdlib::features::metadata::{self, DeclaredFields, DocMeta, MetaPath};
use flm_core::stdlib::{self, add_features, StdlibConfig};
use serde_json::{json, Value};

/// A feature that declares the field `key` with the schema `schema`.
struct Declares {
    name: &'static str,
    key: &'static str,
    schema: Value,
}

impl FlmFeature for Declares {
    fn info(&self) -> FeatureInfo {
        FeatureInfo::new(self.name, "Declares a metadata field")
    }

    fn register(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        metadata::declare_field(b, self.key, self.schema.clone())
    }
}

/// The registry of the standard features configured by `config`, and of the feature that
/// declares `key` with `schema`.
fn build(config: StdlibConfig, key: &'static str, schema: Value) -> Result<Arc<FlmRegistry>, RegistryBuildError> {
    let mut builder = RegistryBuilder::new();
    let mut entry = add_features(PackageEntry::new("std"), config);
    entry.features.push(Arc::new(Declares { name: "catalog", key, schema }));
    builder.use_package(entry);
    builder.build(&RegistryInputs::new())
}

fn catalog() -> Value {
    json!({
        "type": "object",
        "properties": {
            "location": {"type": "string", "x-flm-marks": ["markup"]},
            "log": {"type": "array", "items": {"type": "string", "x-flm-marks": ["markup"]}},
        },
    })
}

#[test]
fn a_field_declared_by_another_feature_is_a_field_of_the_registry_with_its_marks() {
    let registry = build(StdlibConfig::new(), "catalog", catalog()).expect("the registry builds");
    let fields = DeclaredFields::of(&registry).expect("the `metadata` feature is registered");
    let keys: Vec<&str> = fields.iter().map(|field| field.key()).collect();
    assert_eq!(keys, ["title", "author", "date", "abstract", "catalog"]);
    let field = fields.get("catalog").expect("declared");
    assert_eq!(field.feature().as_str(), "catalog");
    let marked: Vec<&str> =
        field.marks().iter().filter(|mark| mark.has(Mark::Markup)).map(|mark| mark.path.as_str()).collect();
    assert_eq!(marked, ["catalog.location", "catalog.log.*"]);
}

#[test]
fn a_field_declared_in_the_settings_is_a_field_of_the_registry() {
    let factory = PackageFactory::new("std", |settings: &PackageSettings| {
        Ok(stdlib::add_features_from_settings(PackageEntry::new("std"), settings))
    })
    .unwrap();
    let decl = factory.settings(metadata::FEATURE).expect("the feature takes settings");
    // The data of the settings are complete: no source of settings adds the default entries.
    let data = json!({
        "fields": {"summary": {"type": "string", "x-flm-marks": ["markup"], "x-flm-markup": {"layout": "blocks"}}},
        "pieces": {"summary": {"content": "#{summary}"}},
    });
    let mut settings = PackageSettings::new();
    settings.insert(decl.read(data.as_object().unwrap()).expect("valid settings"));
    let mut builder = RegistryBuilder::new();
    builder.use_package(factory.build(&settings).unwrap());
    let registry = builder.build(&RegistryInputs::new()).expect("the registry builds");
    let fields = DeclaredFields::of(&registry).expect("the `metadata` feature is registered");
    assert_eq!(fields.iter().map(|field| field.key()).collect::<Vec<_>>(), ["summary"]);
    let field = fields.get("summary").expect("declared in the settings");
    assert_eq!(field.feature().as_str(), metadata::FEATURE);
    assert!(field.marks().iter().any(|mark| mark.path == "summary" && mark.has(Mark::Markup)));
}

#[test]
fn the_registry_build_refuses_a_key_declared_twice() {
    let error = build(StdlibConfig::new(), "title", json!({"type": "string"})).unwrap_err();
    let text = error.to_string();
    assert!(text.contains("title") && text.contains("catalog") && text.contains("metadata"), "{text}");
    let config = StdlibConfig::new().metadata(metadata::MetadataConfig::new().field("catalog", json!({})));
    assert!(build(config, "catalog", catalog()).is_err());
}

#[test]
fn a_field_of_the_configuration_takes_the_place_of_the_default_one_of_its_key() {
    let schema = json!({"type": "integer"});
    let config = StdlibConfig::new().metadata(metadata::MetadataConfig::new().field("date", schema.clone()));
    let registry = build(config, "catalog", catalog()).expect("the registry builds");
    let fields = DeclaredFields::of(&registry).expect("the `metadata` feature is registered");
    let keys: Vec<&str> = fields.iter().map(|field| field.key()).collect();
    assert_eq!(keys, ["title", "author", "date", "abstract", "catalog"]);
    assert_eq!(fields.get("date").expect("declared").schema(), &schema);
}

#[test]
fn the_registry_build_refuses_a_key_that_holds_a_dot() {
    let text = build(StdlibConfig::new(), "a.b", json!({})).unwrap_err().to_string();
    assert!(text.contains("a.b") && text.contains("catalog"), "{text}");
}

#[test]
fn the_registry_build_refuses_a_schema_whose_marks_cannot_be_read() {
    for schema in [
        json!({"type": "string", "x-flm-marks": ["no-such-mark"]}),
        json!({"type": "string", "x-flm-markup": {"layout": "blocks"}}),
    ] {
        let text = build(StdlibConfig::new(), "catalog", schema).unwrap_err().to_string();
        assert!(text.contains("catalog"), "{text}");
    }
}

#[test]
fn a_feature_that_declares_a_field_builds_without_the_metadata_feature() {
    let registry = flm_core::core::registry::build_registry([Arc::new(Declares {
        name: "catalog",
        key: "catalog",
        schema: catalog(),
    }) as Arc<dyn FlmFeature>])
    .expect("the registry builds");
    assert!(DeclaredFields::of(&registry).is_none());
}

#[test]
fn an_undeclared_key_is_kept_as_written() {
    let meta: DocMeta = common::metadata::read(json!({"title": "T", "draft": true, "tags": {"a": [1, 2]}}));
    assert_eq!(meta.data()["draft"], json!(true));
    assert_eq!(meta.value_at(&MetaPath::of("tags")), Some(&json!({"a": [1, 2]})));
    assert_eq!(meta.text_at(&MetaPath::of("title")).map(|text| text.text), Some(String::from("T")));
}
