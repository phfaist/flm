//! The table of parsed texts of the metadata: it holds the tree of each text that a
//! declared field marks as FLM, nested ones and items of lists included, and the values as
//! data; a text of a field whose declaration states the layout `blocks` is parsed as
//! blocks, and a paragraph break in an inline text is reported.

mod common;

use std::sync::Arc;

use flm_core::core::assembly::make_doc;
use flm_core::core::plan::{Overrides, Plan};
use flm_core::core::registry::{
    BuildError, FeatureBuilder, FeatureInfo, FlmFeature, FlmRegistry, PackageEntry, RegistryBuilder, RegistryInputs,
};
use flm_core::core::run::{Externals, Run, RunOptions};
use flm_core::lang::rewrites::blocks::ParbreakInInline;
use flm_core::lang::{parse_fragment, FlmOrigin, FlmSource, ParseOptions};
use flm_core::model::doc::{DocContent, FragmentLayout};
use flm_core::model::options::OptionValues;
use flm_core::stdlib::features::metadata::{self, DeclaredFields, DocMeta, MetaPath, ParsedMetadata, PARSED};
use flm_core::stdlib::{add_features, StdlibConfig, CHECK_WORKFLOW};
use serde_json::{json, Value};
use techy::error::{DiagnosticInfo, Severity};

/// A feature that declares the field `catalog`, a map whose `location` and each item of
/// whose `log` are FLM.
struct Catalog;

impl FlmFeature for Catalog {
    fn info(&self) -> FeatureInfo {
        FeatureInfo::new("catalog", "Declares a metadata field")
    }

    fn register(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        metadata::declare_field(
            b,
            "catalog",
            json!({
                "type": "object",
                "properties": {
                    "location": {"type": "string", "x-flm-marks": ["markup"]},
                    "log": {"type": "array", "items": {"type": "string", "x-flm-marks": ["markup"]}},
                    "shelf": {"type": "integer"},
                },
            }),
        )
    }
}

/// The registry of the standard features, whose default configuration declares the field
/// `abstract`, a text in FLM laid out as blocks, and of the feature [`Catalog`].
fn registry() -> Arc<FlmRegistry> {
    let mut entry = add_features(PackageEntry::new("std"), StdlibConfig::new());
    entry.features.push(Arc::new(Catalog));
    let mut builder = RegistryBuilder::new();
    builder.use_package(entry);
    builder.use_package(flm_core::math_passthrough::package());
    builder.build(&RegistryInputs::new()).expect("the registry builds")
}

/// The metadata written as `data`, read with the declared fields of `registry`.
fn read(registry: &FlmRegistry, data: Value) -> DocMeta {
    let fields = DeclaredFields::of(registry).expect("the `metadata` feature is registered");
    DocMeta::read(&fields, data.as_object().expect("a map"), |_| None, &common::metadata::AcceptAll)
        .expect("the metadata")
}

/// A run of `workflow` over a document of one paragraph carrying `meta`.
fn run(registry: &Arc<FlmRegistry>, workflow: &str, meta: DocMeta) -> Run {
    let source = Arc::new(FlmSource::new("The content.").with_origin(FlmOrigin::new("paper.flm")));
    let fragment = parse_fragment(registry.lang(), source, FragmentLayout::default(), &ParseOptions::default())
        .expect("a parse");
    let mut content = DocContent::new();
    content.place(Arc::new(fragment));
    let doc = Arc::new(make_doc(content, OptionValues::new().with(meta), registry));
    let plan = Arc::new(Plan::for_workflow(registry, workflow, &Overrides::none()).expect("a plan"));
    let mut run = Run::new(doc, plan, Externals::none()).expect("a run");
    run.execute(&RunOptions::sequential()).expect("the run executes");
    run
}

/// The table of parsed texts of `run`.
fn parsed(run: &Run) -> &ParsedMetadata {
    run.table(PARSED).expect("declared").expect("written")
}

/// The path written `written`, its steps joined by `.`, a step of digits an index.
fn path(written: &str) -> MetaPath {
    let mut segments = written.split('.');
    let mut path = MetaPath::of(segments.next().expect("a key"));
    for segment in segments {
        path = path.then(match segment.parse() {
            Ok(index) => flm_core::core::schema::ValueStep::Index(index),
            Err(_) => flm_core::core::schema::ValueStep::Key(segment.to_string()),
        });
    }
    path
}

#[test]
fn the_table_holds_the_tree_of_each_marked_text_and_the_values_as_data() {
    let registry = registry();
    let meta = read(
        &registry,
        json!({
            "title": r"On \emph{flexible} markup",
            "author": [{"name": "Ada", "affiliation": ["University of X", "Institute of Y"], "email": "ada@x.org"},
                       "Grace"],
            "date": 2026,
            "catalog": {"location": r"Shelf \textbf{3}", "log": ["Bought", "Lent"], "shelf": 4},
            "draft": r"not \parsed",
        }),
    );
    let run = run(&registry, CHECK_WORKFLOW, meta);
    assert!(!run.diagnostics().any_recorded(), "{}", run.diagnostics().render_all());
    let table = parsed(&run);
    let paths: Vec<String> = table.texts().map(|(path, _)| path.to_string()).collect();
    assert_eq!(
        paths,
        [
            "author.0.affiliation.0",
            "author.0.affiliation.1",
            "author.0.name",
            "author.1",
            "catalog.location",
            "catalog.log.0",
            "catalog.log.1",
            "date",
            "title",
        ]
    );
    let location = table.content(&path("catalog.location")).expect("parsed");
    assert!(location.iter().any(|node| node.ext().element.name.as_str() != "flm.chars"), "a command node");
    for (path, text) in table.texts() {
        assert!(!text.content().is_empty(), "{path}");
    }
    assert_eq!(table.value_at(&path("catalog.shelf")), Some(&json!(4)));
    assert_eq!(table.value_at(&path("author.0.email")), Some(&json!("ada@x.org")));
    assert_eq!(table.value_at(&path("draft")), Some(&json!(r"not \parsed")));
}

#[test]
fn a_block_text_is_parsed_as_blocks() {
    let registry = registry();
    let meta = read(&registry, json!({"abstract": "First paragraph.\n\nSecond paragraph."}));
    let run = run(&registry, "text", meta);
    assert!(!run.diagnostics().any_recorded(), "{}", run.diagnostics().render_all());
    let text = parsed(&run).text(&path("abstract")).expect("parsed");
    // The paragraph break is kept, and not reported as it is in an inline text.
    let names: Vec<&str> = text.content().iter().map(|node| node.ext().element.name.as_str()).collect();
    assert_eq!(names, ["flm.text", "flm.parbreak", "flm.text"]);
}

#[test]
fn a_paragraph_break_in_an_inline_text_is_reported() {
    let registry = registry();
    for (key, value) in [("title", json!("One.\n\nTwo.")), ("catalog", json!({"location": "One.\n\nTwo."}))] {
        let meta = read(&registry, json!({key: value}));
        let run = run(&registry, CHECK_WORKFLOW, meta);
        let rendered = run.diagnostics().render_all();
        let errors: Vec<_> =
            run.diagnostics().iter().filter(|diagnostic| diagnostic.severity() == Severity::Error).collect();
        assert_eq!(errors.len(), 1, "{key}: {rendered}");
        assert_eq!(errors[0].identifier(), ParbreakInInline::IDENTIFIER, "{key}: {rendered}");
    }
}
