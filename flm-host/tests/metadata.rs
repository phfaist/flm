//! The document's metadata read by the session with the declared fields of the registry
//! and the host's checker: a field declared by a feature of a package and one declared in
//! the settings are checked, each problem at the place of its value; an undeclared key is
//! kept as written; a field declared under the reserved key `flm` is a problem of the
//! packages.

use std::sync::Arc;

use flm_core::core::registry::{BuildError, FeatureBuilder, FeatureInfo, FlmFeature, PackageEntry, PackageFactory};
use flm_core::progress::Scope;
use flm_core::stdlib::features::metadata::{self, DocMeta, MetaPath};
use flm_host::files::MemoryFiles;
use flm_host::place::Place;
use flm_host::seed::MathChoice;
use flm_host::session::{prepare, Input, PrepareError, PrepareErrorKind, Prepared, Request};
use serde_json::{json, Value};

/// A compiled package `catalog`, whose feature declares the field `key` with `schema`.
fn catalog_package(key: &'static str, schema: Value) -> PackageFactory {
    struct Catalog(&'static str, Value);
    impl FlmFeature for Catalog {
        fn info(&self) -> FeatureInfo {
            FeatureInfo::new("catalog", "Declares a metadata field")
        }
        fn register(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
            metadata::declare_field(b, self.0, self.1.clone())
        }
    }
    PackageFactory::new("catalog", move |_| {
        Ok(PackageEntry::new("catalog").feature(Arc::new(Catalog(key, schema.clone()))))
    })
    .unwrap()
    .uses("std")
}

/// The schema of the field `catalog`: a map whose `shelf` is a whole number.
fn catalog_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "location": {"type": "string", "x-flm-marks": ["markup"]},
            "shelf": {"type": "integer"},
        },
    })
}

/// Prepares the document `text`, `doc/paper.flm`, with the compiled packages `compiled`.
fn prepare_doc(text: &str, compiled: &[PackageFactory]) -> Result<Prepared, PrepareError> {
    let mut request = Request::new(Input::File(String::from("doc/paper.flm")));
    request.default_math = MathChoice::processor("passthrough");
    request.profile = Some(String::from("text"));
    prepare(request, Arc::new(MemoryFiles::new().with("doc/paper.flm", text)), compiled, &Scope::none())
}

fn meta(prepared: &Prepared) -> DocMeta {
    prepared.document_options().get::<DocMeta>().expect("the metadata").clone()
}

#[test]
fn a_field_declared_by_a_feature_of_a_package_is_checked() {
    let package = || catalog_package("catalog", catalog_schema());
    let valid = "---\nflm: {use: [catalog]}\ncatalog:\n  location: 'Hall \\emph{B}'\n  shelf: 4\n---\nHello.\n";
    let prepared = prepare_doc(valid, &[package()]).expect("prepared");
    assert_eq!(meta(&prepared).value_at(&MetaPath::of("catalog")), Some(&json!({"location": "Hall \\emph{B}", "shelf": 4})));
    let invalid = "---\nflm: {use: [catalog]}\ncatalog:\n  location: 'Hall B'\n  shelf: four\n---\nHello.\n";
    let error = prepare_doc(invalid, &[package()]).err().unwrap();
    assert_eq!(error.kind, PrepareErrorKind::FrontMatter, "{error:?}");
    assert_eq!(error.problems.len(), 1, "{error:?}");
    assert_eq!(error.problems[0].place, Some(Place { line: 5, column: 10 }), "{error:?}");
    assert!(error.problems[0].detail.contains("catalog.shelf"), "{error:?}");
}

#[test]
fn a_field_declared_in_the_settings_is_checked() {
    let settings = "flm:\n  features:\n    metadata:\n      fields:\n        keywords: {type: array, items: {type: string}}\n";
    let prepared = prepare_doc(&format!("---\n{settings}keywords: [codes, bounds]\n---\nHello.\n"), &[]).expect("prepared");
    assert_eq!(meta(&prepared).data()["keywords"], json!(["codes", "bounds"]));
    let error = prepare_doc(&format!("---\n{settings}keywords: [codes, 3]\n---\nHello.\n"), &[]).err().unwrap();
    assert_eq!(error.kind, PrepareErrorKind::FrontMatter, "{error:?}");
    assert_eq!(error.problems.len(), 1, "{error:?}");
    assert_eq!(error.problems[0].place, Some(Place { line: 7, column: 19 }), "{error:?}");
    assert!(error.problems[0].detail.contains("keywords.1"), "{error:?}");
}

#[test]
fn a_value_of_the_feature_s_own_fields_is_checked_at_its_place() {
    let error = prepare_doc("---\ntitle: A paper\nauthor:\n  - name: Ada\n  - affiliation: X\n---\nHello.\n", &[])
        .err()
        .unwrap();
    assert_eq!(error.kind, PrepareErrorKind::FrontMatter, "{error:?}");
    assert_eq!(error.problems.len(), 1, "{error:?}");
    assert_eq!(error.problems[0].place, Some(Place { line: 5, column: 5 }), "{error:?}");
    assert!(error.problems[0].detail.contains("author.1"), "{error:?}");
}

#[test]
fn an_undeclared_key_is_kept_as_written_and_unchecked() {
    let prepared = prepare_doc("---\ntitle: 2026\ndraft: true\ntags: {a: [1, x]}\n---\nHello.\n", &[]).expect("prepared");
    let meta = meta(&prepared);
    assert_eq!(meta.data()["tags"], json!({"a": [1, "x"]}));
    assert_eq!(meta.data()["draft"], json!(true));
    let title = meta.text_at(&MetaPath::of("title")).expect("a title");
    assert_eq!(title.text, "2026");
    assert_eq!(title.place.map(|place| (place.file, place.line)), Some((String::from("doc/paper.flm"), 2)));
}

#[test]
fn a_field_whose_schema_is_not_valid_is_a_problem_of_the_packages() {
    let package = catalog_package("catalog", json!({"type": "nosuchtype"}));
    let error = prepare_doc("---\nflm: {use: [catalog]}\ncatalog: 1\n---\nHello.\n", &[package]).err().unwrap();
    assert_eq!(error.kind, PrepareErrorKind::Packages, "{error:?}");
    assert!(error.problems[0].detail.contains("catalog"), "{error:?}");
}

#[test]
fn a_field_declared_under_the_reserved_key_is_a_problem_of_the_packages() {
    let package = catalog_package("flm", json!({"type": "object"}));
    let error = prepare_doc("---\nflm: {use: [catalog]}\n---\nHello.\n", &[package]).err().unwrap();
    assert_eq!(error.kind, PrepareErrorKind::Packages, "{error:?}");
    assert!(error.problems[0].detail.contains("‘flm’"), "{error:?}");
}
