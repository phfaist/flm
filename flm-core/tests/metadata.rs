//! The document's metadata through the library alone: the `metadata` feature's
//! option value set on the document, the nodes of the authors that its authors piece shows,
//! its default pieces placed before the content by the text and HTML backends (the title
//! block of the text output), and a problem in a text of the metadata reported at
//! its place.

mod common;

use std::sync::{Arc, Mutex};

use flm_core::core::artifact::ArtifactSet;
use flm_core::core::assembly::make_doc;
use flm_core::core::data::table::TableName;
use flm_core::core::lowering::{DefaultMark, Lower, LowerCx, LowerError, Lowerer, Lowering, LoweringDecl, LoweringRule};
use flm_core::core::plan::{LoweringSelection, Overrides, Plan};
use flm_core::core::registry::{
    BuildError, FeatureBuilder, FeatureInfo, FlmFeature, FlmRegistry, PackageEntry, RegistryBuilder, RegistryInputs};
use flm_core::core::run::{Externals, Run, RunOptions};
use flm_core::lang::{parse_fragment, Flm, FlmOrigin, FlmSource, ParseOptions};
use flm_core::model::doc::{DocContent, FragmentLayout};
use flm_core::model::options::OptionValues;
use flm_core::stdlib::backends::html::DOCUMENT;
use flm_core::stdlib::backends::pieces::PiecesRenderOptions;
use flm_core::stdlib::backends::text::TEXT_DOCUMENT;
use flm_core::stdlib::features::metadata::{
    AffiliationPayload, DocMeta, MetaPlace, AUTHOR_AFFILIATION, AUTHOR_EMAIL, AUTHOR_ENTRY, AUTHOR_NAME,
    AUTHOR_NOTE,
};
use flm_core::stdlib::features::toc;
use flm_core::stdlib::{StdlibConfig, add_features, CHECK_WORKFLOW};
use techy::core::node::NodeRef;
use techy::error::Severity;

fn registry() -> Arc<FlmRegistry> {
    let mut builder = RegistryBuilder::new();
    builder.use_package(add_features(PackageEntry::new("std"), StdlibConfig::new()));
    builder.use_package(flm_core::math_passthrough::package());
    builder.build(&RegistryInputs::new()).expect("the registry builds")
}

/// A run of `workflow` over the document `text` carrying `meta`.
fn run(registry: &Arc<FlmRegistry>, workflow: &str, text: &str, meta: Option<DocMeta>) -> Run {
    run_with(registry, workflow, text, meta, &Overrides::none())
}

/// A run of `workflow` over the document `text` carrying `meta`, under `overrides`.
fn run_with(
    registry: &Arc<FlmRegistry>,
    workflow: &str,
    text: &str,
    meta: Option<DocMeta>,
    overrides: &Overrides,
) -> Run {
    let source = Arc::new(FlmSource::new(text).with_origin(FlmOrigin::new("paper.flm")));
    let fragment = parse_fragment(registry.lang(), source, FragmentLayout::default(), &ParseOptions::default())
        .expect("a parse");
    let mut content = DocContent::new();
    content.place(Arc::new(fragment));
    let options = meta.map_or_else(OptionValues::new, |meta| OptionValues::new().with(meta));
    let doc = Arc::new(make_doc(content, options, registry));
    let plan = Arc::new(Plan::for_workflow(registry, workflow, overrides).expect("a plan"));
    let mut run = Run::new(doc, plan, Externals::none()).expect("a run");
    run.execute(&RunOptions::sequential()).expect("the run executes");
    run
}

fn entry(run: &Run, table: TableName<ArtifactSet>) -> String {
    let set = run.table(table).expect("declared").unwrap_or_else(|| {
        panic!("no output; diagnostics:\n{}", run.diagnostics().render_all())
    });
    let entry = set.entry().expect("the entry artifact");
    String::from_utf8(entry.as_bytes().expect("bytes").to_vec()).expect("UTF-8")
}

fn meta() -> DocMeta {
    common::metadata::read(serde_json::json!({
        "title": r"On \emph{flexible} markup and \(x^2\)",
        "author": ["Ada Lovelace", r"Grace \textbf{Hopper}"],
        "date": "September 2026",
    }))
}

/// For each author lowered: the element of each part, and the number of each affiliation.
type Entries = Vec<(Vec<String>, Vec<usize>)>;

/// The name of the rule [`RecordEntry`].
const RECORD_RULE: &str = "t.record.author-entry";

/// A lowering rule of an author's node that records its parts, and writes nothing.
struct RecordEntry(Arc<Mutex<Entries>>);

impl Lower for RecordEntry {
    fn lower(&self, node: NodeRef<'_, Flm>, _cx: &mut LowerCx<'_>, _lw: &mut dyn Lowerer) -> Result<Lowering, LowerError> {
        let parts = node.children().iter().map(|part| part.ext().element.name.as_str().to_string()).collect();
        let numbers = node.children().iter();
        let numbers = numbers.filter_map(|part| AffiliationPayload::of(&part).map(|payload| payload.number)).collect();
        self.0.lock().unwrap().push((parts, numbers));
        Ok(Lowering::Emit(Vec::new()))
    }
}

/// The feature that registers [`RecordEntry`], which a render selects by its name.
struct Record(Arc<Mutex<Entries>>);

impl FlmFeature for Record {
    fn info(&self) -> FeatureInfo {
        FeatureInfo::new("t-record", "Records the authors lowered")
    }

    fn register(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        let rule = Arc::new(RecordEntry(Arc::clone(&self.0)));
        b.lowering_rule(LoweringRule::new(RECORD_RULE, AUTHOR_ENTRY, LoweringDecl::new(), rule, DefaultMark::Never))
    }
}

#[test]
fn an_author_s_node_holds_its_parts_in_order_and_one_affiliation_has_one_number() {
    let entries = Arc::new(Mutex::new(Entries::new()));
    let mut builder = RegistryBuilder::new();
    builder.use_package(add_features(PackageEntry::new("std"), StdlibConfig::new()));
    builder.use_package(flm_core::math_passthrough::package());
    builder.feature(Arc::new(Record(Arc::clone(&entries))));
    let registry = builder.build(&RegistryInputs::new()).expect("the registry builds");
    let meta = common::metadata::read(serde_json::json!({"author": [
        {"name": "Ada", "affiliation": ["University of X", "Institute of Y"], "email": "ada@example.com",
         "note": "Corresponding author"},
        {"name": "Grace", "affiliation": " Institute of Y "},
    ]}));
    let mut overrides = Overrides::none();
    overrides.lowering.insert("text".into(), LoweringSelection::new().prefer(RECORD_RULE));
    let run = run_with(&registry, "text", "The content.", Some(meta), &overrides);
    assert!(!run.diagnostics().any_recorded(), "{}", run.diagnostics().render_all());
    let entries = entries.lock().unwrap();
    assert_eq!(entries.len(), 2);
    let (parts, numbers) = &entries[0];
    assert_eq!(*parts, [AUTHOR_NAME, AUTHOR_AFFILIATION, AUTHOR_AFFILIATION, AUTHOR_EMAIL, AUTHOR_NOTE]);
    assert_eq!(*numbers, [1, 2]);
    let (parts, numbers) = &entries[1];
    assert_eq!(*parts, [AUTHOR_NAME, AUTHOR_AFFILIATION]);
    assert_eq!(*numbers, [2]);
}

#[test]
fn the_text_output_shows_the_title_the_authors_and_the_date_before_the_content() {
    let registry = registry();
    let run = run(&registry, "text", "The content.", Some(meta()));
    assert!(!run.diagnostics().any_recorded(), "{}", run.diagnostics().render_all());
    let text = entry(&run, TEXT_DOCUMENT);
    let at = |needle: &str| text.find(needle).unwrap_or_else(|| panic!("`{needle}` in:\n{text}"));
    assert!(at("On flexible markup and") < at("Ada Lovelace"), "{text}");
    assert!(at("x^2") < at("Ada Lovelace"), "{text}");
    assert!(at("Ada Lovelace") < at("Grace Hopper") && at("Grace Hopper") < at("September 2026"), "{text}");
    assert!(at("September 2026") < at("The content."), "{text}");
}

/// The metadata of the title block of the text output: a title, two authors, the
/// first with an affiliation and an email address, the second with an affiliation,
/// and a date unless `dated` is false.
fn title_block_meta(dated: bool) -> DocMeta {
    let mut data = serde_json::json!({
        "title": "Bounds on approximate codes",
        "author": [
            {"name": "First Author", "affiliation": "University of X and Z, Somewhere", "email": "first@example.com"},
            {"name": "Second Author", "affiliation": "Institute of Things"},
        ],
    });
    if dated {
        data["date"] = serde_json::json!("2026-11-30");
    }
    common::metadata::read(data)
}

/// The text output of the document `text` carrying `meta`, under `overrides`.
fn text_output(text: &str, meta: DocMeta, overrides: &Overrides) -> String {
    let run = run_with(&registry(), "text", text, Some(meta), overrides);
    assert!(!run.diagnostics().any_recorded(), "{}", run.diagnostics().render_all());
    entry(&run, TEXT_DOCUMENT)
}

/// The authors of [`title_block_meta`] on the text output.
const AUTHORS: &str = "First Author\n  University of X and Z, Somewhere\n  first@example.com\n\n\
                       Second Author\n  Institute of Things\n\n";

/// The title of [`title_block_meta`] on the text output.
const TITLE_BLOCK: &str = "===========================\nBounds on approximate codes\n===========================\n\n";

#[test]
fn the_text_output_rules_the_title_and_indents_each_part_of_an_author_after_the_name() {
    let text = text_output("\\section{Introduction}", title_block_meta(true), &Overrides::none());
    let expected = format!("{TITLE_BLOCK}{AUTHORS}2026-11-30\n\nIntroduction\n============\n");
    assert_eq!(text, expected);
}

#[test]
fn without_a_date_the_content_follows_the_authors_after_one_blank_line() {
    let text = text_output("The content.", title_block_meta(false), &Overrides::none());
    assert_eq!(text, format!("{TITLE_BLOCK}{AUTHORS}The content.\n"));
}

#[test]
fn the_table_of_contents_follows_the_title_block() {
    let overrides = Overrides {
        render_options: OptionValues::new().with(PiecesRenderOptions::default().include(toc::PIECE)),
        ..Overrides::none()
    };
    let text = text_output("\\section{Introduction}", title_block_meta(true), &overrides);
    let expected = format!("{TITLE_BLOCK}{AUTHORS}2026-11-30\n\nContents\n========\n\nIntroduction\n\nIntroduction\n============\n");
    assert_eq!(text, expected);
}

#[test]
fn the_html_output_keeps_each_author_apart_and_the_title_formatted() {
    let registry = registry();
    let run = run(&registry, "html", "The content.", Some(meta()));
    common::stdlib::assert_only_unchecked_output(&run);
    let page = entry(&run, DOCUMENT);
    let at = |needle: &str| page.find(needle).unwrap_or_else(|| panic!("`{needle}` in:\n{page}"));
    assert!(page.contains("<em"), "{page}");
    assert!(at("flm-metadata-title") < at("flm-metadata-author"), "{page}");
    assert_eq!(page.matches("flm-metadata-author-name").count(), 2, "{page}");
    assert!(at("Grace") < at("September 2026"), "{page}");
    assert!(at("September 2026") < at("The content."), "{page}");
}

#[test]
fn a_document_with_no_metadata_places_nothing_and_reports_nothing() {
    let registry = registry();
    let without = run(&registry, "text", "The content.", None);
    let empty = run(&registry, "text", "The content.", Some(DocMeta::default()));
    assert!(!without.diagnostics().any_recorded());
    assert_eq!(entry(&without, TEXT_DOCUMENT), entry(&empty, TEXT_DOCUMENT));
    assert_eq!(entry(&without, TEXT_DOCUMENT), "The content.\n");
}

#[test]
fn a_problem_in_the_title_is_reported_at_its_line_in_the_file_even_when_only_checking() {
    let registry = registry();
    let meta = common::metadata::read_at(serde_json::json!({"title": r"A \nosuchcommand title"}), |_| {
        Some(MetaPlace::new("paper.flm", 2, 8))
    });
    for workflow in ["text", CHECK_WORKFLOW] {
        let run = run(&registry, workflow, "The content.", Some(meta.clone()));
        let error = run
            .diagnostics()
            .iter()
            .find(|diagnostic| diagnostic.severity() == Severity::Error)
            .unwrap_or_else(|| panic!("an error under `{workflow}`"));
        let rendered = run.diagnostics().render_all();
        let mut lines = techy::source::LineIndexCache::<FlmOrigin>::new();
        let span = error.span();
        assert_eq!(lines.line_col(span.source(), span.start()), Some((2, 10)), "{workflow}: {rendered}");
        assert_eq!(span.source().origin().canonical_path(), Some("paper.flm"), "{workflow}: {rendered}");
        assert!(error.span().content().contains("nosuchcommand"), "{workflow}: {rendered}");
    }
}
