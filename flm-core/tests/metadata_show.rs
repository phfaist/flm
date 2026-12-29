//! The command `\metadata{path}` of the `metadata` feature: an inline text inside a
//! paragraph, a block text between paragraphs, a plain value; a command inside a text of
//! the metadata; a block text in a place that takes inline content only; and each of its
//! Errors (no value, a list, a map, a text that shows itself), reported under the `check`
//! workflow as under a render; and each LaTeX backend writes what the commands show.

mod common;

use std::sync::Arc;

use flm_core::core::artifact::ArtifactSet;
use flm_core::core::assembly::make_doc;
use flm_core::core::data::table::TableName;
use flm_core::core::plan::{Overrides, Plan};
use flm_core::core::registry::{FlmRegistry, PackageEntry, RegistryBuilder, RegistryInputs};
use flm_core::core::run::{Externals, Run, RunOptions};
use flm_core::lang::rewrites::blocks::BlockInInline;
use flm_core::lang::{parse_fragment, FlmOrigin, FlmSource, ParseOptions};
use flm_core::model::doc::{DocContent, FragmentLayout};
use flm_core::model::options::OptionValues;
use flm_core::stdlib::backends::html::DOCUMENT;
use flm_core::stdlib::backends::text::TEXT_DOCUMENT;
use flm_core::stdlib::features::metadata::{
    CyclicText, DeclaredFields, DocMeta, MetaPath, MetadataConfig, MissingValue, UnsupportedValue, PARSED,
};
use flm_core::stdlib::{add_features, StdlibConfig, CHECK_WORKFLOW};
use serde_json::{json, Value};
use techy::error::{DiagnosticInfo, Severity};

/// The registry of the standard features whose configuration declares the fields:
/// `summary`, a text in FLM laid out as blocks; `subtitle`, a text in FLM; `year`, a
/// number; `note`, a plain text; `keywords`, a list of plain texts; `venue`, a map whose
/// `name` is a text in FLM.
fn registry() -> Arc<FlmRegistry> {
    let config = MetadataConfig::new()
        .field(
            "summary",
            json!({"type": "string", "x-flm-marks": ["markup"], "x-flm-markup": {"layout": "blocks"}}),
        )
        .field("subtitle", json!({"type": "string", "x-flm-marks": ["markup"]}))
        .field("year", json!({"type": "integer"}))
        .field("note", json!({"type": ["string", "null"]}))
        .field("keywords", json!({"type": "array", "items": {"type": "string"}}))
        .field(
            "venue",
            json!({"type": "object", "properties": {"name": {"type": "string", "x-flm-marks": ["markup"]}}}),
        );
    registry_with(config)
}

/// The registry of the standard features whose configuration is `config`.
fn registry_with(config: MetadataConfig) -> Arc<FlmRegistry> {
    let mut builder = RegistryBuilder::new();
    builder.use_package(add_features(PackageEntry::new("std"), StdlibConfig::new().metadata(config)));
    builder.use_package(flm_core::math_passthrough::package());
    builder.build(&RegistryInputs::new()).expect("the registry builds")
}

/// The metadata written as `data`, read with the declared fields of `registry`.
fn read(registry: &FlmRegistry, data: Value) -> DocMeta {
    let fields = DeclaredFields::of(registry).expect("the `metadata` feature is registered");
    DocMeta::read(&fields, data.as_object().expect("a map"), |_| None, &common::metadata::AcceptAll)
        .expect("the metadata")
}

/// A run of `workflow` over the document `text` carrying `meta`.
fn run(registry: &Arc<FlmRegistry>, workflow: &str, text: &str, meta: DocMeta) -> Run {
    let source = Arc::new(FlmSource::new(text).with_origin(FlmOrigin::new("paper.flm")));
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

/// The entry artifact of the output table `table` of `run`, as text.
fn entry(run: &Run, table: TableName<ArtifactSet>) -> String {
    let set = run.table(table).expect("declared").unwrap_or_else(|| {
        panic!("no output; diagnostics:\n{}", run.diagnostics().render_all())
    });
    let entry = set.entry().expect("the entry artifact");
    String::from_utf8(entry.as_bytes().expect("bytes").to_vec()).expect("UTF-8")
}

/// The ids of the Error diagnostics of `run`.
fn errors(run: &Run) -> Vec<String> {
    (run.diagnostics().iter())
        .filter(|diagnostic| diagnostic.severity() == Severity::Error)
        .map(|diagnostic| diagnostic.identifier().to_string())
        .collect()
}

/// The conditions of type `T` that `run` reports.
fn conditions<T: DiagnosticInfo + Clone>(run: &Run) -> Vec<T> {
    run.diagnostics().iter().filter_map(|diagnostic| diagnostic.data().downcast_ref::<T>()).cloned().collect()
}

/// The metadata of most tests.
fn data() -> Value {
    json!({
        "summary": "First paragraph.\n\nSecond \\emph{paragraph}.",
        "subtitle": r"A \textbf{first} look",
        "year": 2026,
        "note": "plain & simple",
        "keywords": ["markup"],
        "venue": {"name": "The Workshop"},
    })
}

#[test]
fn an_inline_text_is_shown_inside_its_paragraph() {
    let registry = registry();
    let meta = read(&registry, data());
    let document = r"Read \metadata{subtitle} today, at \metadata{venue.name}.";
    let text = run(&registry, "text", document, meta.clone());
    assert!(errors(&text).is_empty(), "{}", text.diagnostics().render_all());
    let output = entry(&text, TEXT_DOCUMENT);
    assert!(output.contains("Read A first look today, at The Workshop."), "{output}");

    let html = run(&registry, "html", document, meta);
    let output = entry(&html, DOCUMENT);
    let paragraph = (output.split("<p").find(|part| part.contains("Read ")))
        .unwrap_or_else(|| panic!("a paragraph holding the text in:\n{output}"));
    assert!(paragraph.contains("first") && paragraph.contains("today, at The Workshop."), "{output}");
    assert!(paragraph.contains("<strong") || paragraph.contains("<b"), "{output}");
}

#[test]
fn a_block_text_is_shown_between_the_paragraphs_around_the_command() {
    let registry = registry();
    let document = "Before.\n\n\\metadata{summary}\n\nAfter.";
    let html = run(&registry, "html", document, read(&registry, data()));
    assert!(errors(&html).is_empty(), "{}", html.diagnostics().render_all());
    let output = entry(&html, DOCUMENT);
    let paragraphs: Vec<&str> = (output.split("<p").skip(1))
        .map(|part| part.split("</p>").next().unwrap_or_default())
        .filter(|part| ["Before.", "paragraph", "After."].iter().any(|word| part.contains(word)))
        .collect();
    assert_eq!(paragraphs.len(), 4, "{output}");
    assert!(paragraphs[0].ends_with(">Before."), "{output}");
    assert!(paragraphs[1].ends_with(">First paragraph."), "{output}");
    assert!(paragraphs[2].contains("Second <em") && paragraphs[2].contains("paragraph</em>."), "{output}");
    assert!(paragraphs[3].ends_with(">After."), "{output}");

    // A block text of one paragraph, and a plain value at the path of a block text, are a
    // paragraph of their own.
    let one = run(&registry, "html", document, read(&registry, json!({"summary": "Only \\emph{one}."})));
    assert!(errors(&one).is_empty(), "{}", one.diagnostics().render_all());
    let output = entry(&one, DOCUMENT);
    assert!(output.contains(">Only <em"), "{output}");
    let alone = output.split("<p").find(|part| part.contains("Only")).unwrap_or_default();
    assert!(!alone.contains("Before.") && !alone.contains("After."), "{output}");
}

#[test]
fn a_plain_value_is_shown_as_its_characters() {
    let registry = registry();
    let document = r"In \metadata{year}: \metadata{note}, \metadata{keywords.0}.";
    let text = run(&registry, "text", document, read(&registry, data()));
    assert!(errors(&text).is_empty(), "{}", text.diagnostics().render_all());
    let output = entry(&text, TEXT_DOCUMENT);
    assert!(output.contains("In 2026: plain & simple, markup."), "{output}");
}

#[test]
fn a_text_of_the_metadata_shows_another_through_the_command() {
    let registry = registry();
    let meta = read(&registry, json!({"subtitle": r"Written in \metadata{year}", "year": 2026}));
    let text = run(&registry, "text", r"\metadata{subtitle}.", meta);
    assert!(errors(&text).is_empty(), "{}", text.diagnostics().render_all());
    assert!(entry(&text, TEXT_DOCUMENT).contains("Written in 2026."));
}

#[test]
fn a_block_text_in_a_place_that_takes_inline_content_only_is_reported() {
    let registry = registry();
    let text = run(&registry, "text", r"See \emph{\metadata{summary}}.", read(&registry, data()));
    assert_eq!(errors(&text), [BlockInInline::IDENTIFIER], "{}", text.diagnostics().render_all());
    // An inline text there is inline content.
    let text = run(&registry, "text", r"See \emph{\metadata{subtitle}}.", read(&registry, data()));
    assert!(errors(&text).is_empty(), "{}", text.diagnostics().render_all());
}

#[test]
fn a_mark_decides_inline_or_block_only_for_the_types_it_applies_to() {
    // `f` is a block text when it is a text, and a list of inline texts when it is a list.
    let config = MetadataConfig::new().field(
        "f",
        json!({"anyOf": [
            {"type": "string", "x-flm-marks": ["markup"], "x-flm-markup": {"layout": "blocks"}},
            {"type": "array", "items": {"type": "string", "x-flm-marks": ["markup"]}},
        ]}),
    );
    let registry = registry_with(config);
    let meta = read(&registry, json!({"f": [r"An \textbf{inline} text"]}));
    let text = run(&registry, "text", r"See \emph{\metadata{f.0}}.", meta);
    assert!(errors(&text).is_empty(), "{}", text.diagnostics().render_all());
    assert!(entry(&text, TEXT_DOCUMENT).contains("See An inline text."));
    let meta = read(&registry, json!({"f": "A block text."}));
    let text = run(&registry, "text", r"See \emph{\metadata{f}}.", meta);
    assert_eq!(errors(&text), [BlockInInline::IDENTIFIER], "{}", text.diagnostics().render_all());
}

#[test]
fn a_path_without_a_value_or_with_a_list_or_a_map_is_reported_at_the_command() {
    let registry = registry();
    let document = r"A \metadata{nosuch}, \metadata{keywords}, \metadata{venue} and \metadata{note}.";
    let meta = read(&registry, json!({"keywords": ["markup"], "venue": {"name": "W"}, "note": null}));
    for workflow in [CHECK_WORKFLOW, "text"] {
        let run = run(&registry, workflow, document, meta.clone());
        let ids = [MissingValue::IDENTIFIER, UnsupportedValue::IDENTIFIER, UnsupportedValue::IDENTIFIER, MissingValue::IDENTIFIER];
        assert_eq!(errors(&run), ids, "{workflow}: {}", run.diagnostics().render_all());
        let missing: Vec<String> = conditions::<MissingValue>(&run).into_iter().map(|missing| missing.path).collect();
        assert_eq!(missing, ["nosuch", "note"]);
        let unsupported = |path: &str, kind: &str| UnsupportedValue { piece: None, path: path.into(), kind: kind.into() };
        assert_eq!(conditions::<UnsupportedValue>(&run), [unsupported("keywords", "list"), unsupported("venue", "map")]);
    }
    let text = run(&registry, "text", document, meta);
    let output = entry(&text, TEXT_DOCUMENT);
    assert!(output.contains("A , , and ."), "{output}");
}

#[test]
fn a_command_inside_a_text_of_the_metadata_is_checked() {
    let registry = registry();
    let meta = read(&registry, json!({"subtitle": r"About \metadata{nosuch}"}));
    let run = run(&registry, CHECK_WORKFLOW, "The content.", meta);
    assert_eq!(errors(&run), [MissingValue::IDENTIFIER], "{}", run.diagnostics().render_all());
}

#[test]
fn a_text_that_shows_itself_is_reported_and_has_no_entry() {
    let registry = registry();
    let meta = read(
        &registry,
        json!({
            "summary": r"See \metadata{summary}.",
            "subtitle": r"On \metadata{venue.name}",
            "venue": {"name": r"At \metadata{subtitle}"},
            "note": "outside",
        }),
    );
    let document = r"\metadata{subtitle} and \metadata{note}.";
    for workflow in [CHECK_WORKFLOW, "text"] {
        let run = run(&registry, workflow, document, meta.clone());
        assert_eq!(errors(&run), [CyclicText::IDENTIFIER; 3], "{workflow}: {}", run.diagnostics().render_all());
        let mut found: Vec<(String, String)> =
            conditions::<CyclicText>(&run).into_iter().map(|cyclic| (cyclic.text, cyclic.path)).collect();
        found.sort();
        let expected = [("subtitle", "venue.name"), ("summary", "summary"), ("venue.name", "subtitle")];
        assert_eq!(found, expected.map(|(text, path)| (text.to_string(), path.to_string())));
        let parsed = run.table(PARSED).expect("declared").expect("written");
        for path in ["summary", "subtitle"] {
            assert!(parsed.text(&MetaPath::of(path)).is_none(), "{path}");
        }
    }
    // A command that shows a text of a cycle shows nothing, and is not reported again.
    let text = run(&registry, "text", document, meta);
    let output = entry(&text, TEXT_DOCUMENT);
    assert!(output.trim_start().starts_with("and outside."), "{output}");
}

#[test]
fn each_latex_backend_writes_the_values_the_commands_show() {
    use flm_core::stdlib::backends::{latex_recomposed, latex_rendered};
    let registry = registry();
    let document = "Read \\metadata{subtitle} in \\metadata{year}.\n\n\\metadata{summary}\n\nAfter.";
    let backends = [
        (latex_rendered::WORKFLOW, latex_rendered::DOCUMENT, r"\flmxSpan[style=bold]{first}", r"\flmxSpan[style=emph]"),
        (latex_recomposed::WORKFLOW, latex_recomposed::DOCUMENT, r"\textbf{first}", r"\emph"),
    ];
    for (workflow, table, first, emph) in backends {
        let run = run(&registry, workflow, document, read(&registry, data()));
        assert!(errors(&run).is_empty(), "{workflow}: {}", run.diagnostics().render_all());
        let output = entry(&run, table);
        let at = |needle: &str| output.find(needle).unwrap_or_else(|| panic!("{workflow}: ‘{needle}’ in:\n{output}"));
        let read = format!("Read A {first} look in 2026.");
        let second = format!("Second {emph}{{paragraph}}.");
        assert!(at(&read) < at("\n\nFirst paragraph.\n\n"), "{workflow}: {output}");
        assert!(at("First paragraph.") < at(&second) && at(&second) < at("After."), "{workflow}: {output}");
    }
}
