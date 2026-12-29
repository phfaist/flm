//! Pieces declared from a template in the setting `pieces` of the `metadata` feature: a piece
//! with an inline text, a block text, a plain value, an absent value and a heading; a piece
//! whose values are all absent, or hold nothing to show, is not placed; a list that a piece
//! shows directly is reported, and a conditional takes it for a present value; a text of a
//! field that admits a list is shown, and is read by a command; the metadata at a path decides
//! what its placeholder writes; a block text in a place that takes inline content only is
//! reported; each LaTeX backend renders a document of a registry with such pieces; and the
//! registry build fails on a template that does not compile, a placeholder that leads to no
//! node of a declared field's schema, and a name the setting refuses. The command
//! `\authorbylines` in such a piece shows the authors of a value, and is reported for a value
//! of another form and in a document. A plain text in a formula of a piece is shown literally.
//! A loop in such a piece writes the items of a list environment, a command in a loop reads
//! each author, and a command that reads a list takes the items of a list of the metadata, or a
//! single text.

mod common;

use std::sync::Arc;

use flm_core::core::artifact::ArtifactSet;
use flm_core::core::assembly::make_doc;
use flm_core::core::data::table::{TableHandle, TableName};
use flm_core::core::piece::{Piece, PiecePlace};
use flm_core::core::plan::{Overrides, Plan};
use flm_core::core::registry::{
    BuildError, BuildPhase, FlmRegistry, PackageEntry, RegistryBuildError, RegistryBuilder, RegistryInputs,
};
use flm_core::core::run::{Externals, Run, RunOptions};
use flm_core::lang::rewrites::blocks::ParbreakInInline;
use flm_core::lang::{parse_fragment, FlmOrigin, FlmSource, ParseOptions};
use flm_core::model::doc::{DocContent, FragmentLayout};
use flm_core::model::options::OptionValues;
use flm_core::stdlib::backends::html::DOCUMENT;
use flm_core::stdlib::backends::text::TEXT_DOCUMENT;
use flm_core::stdlib::features::metadata::{
    DeclaredFields, DocMeta, InvalidAuthors, InvalidBylinesArgument, MetadataConfig, MissingValue, PieceConfig, UnsupportedValue, FEATURE,
};
use flm_core::stdlib::{add_features, StdlibConfig};
use serde_json::{json, Value};
use techy::error::{DiagnosticInfo, Severity};

/// The fields of the configurations of these tests beside the default ones: `subtitle`, a
/// text in FLM; `year`, a number; `keywords`, a list of plain texts; `related`, a plain text or
/// a list of plain texts; `venue`, a map whose `name` is a text in FLM; `note`, a plain text.
fn fields(config: MetadataConfig) -> MetadataConfig {
    config
        .field("subtitle", json!({"type": "string", "x-flm-marks": ["markup"]}))
        .field("year", json!({"type": "integer"}))
        .field("note", json!({"type": "string"}))
        .field("keywords", json!({"type": "array", "items": {"type": "string"}}))
        .field("related", json!({"type": ["array", "string"], "items": {"type": "string"}}))
        .field(
            "venue",
            json!({"type": "object", "properties": {"name": {"type": "string", "x-flm-marks": ["markup"]}}}),
        )
}

/// Builds the registry of the standard features with the metadata configuration `config`.
fn build(config: MetadataConfig) -> Result<Arc<FlmRegistry>, RegistryBuildError> {
    let mut builder = RegistryBuilder::new();
    builder.use_package(add_features(PackageEntry::new("std"), StdlibConfig::new().metadata(config)));
    builder.use_package(flm_core::math_passthrough::package());
    builder.build(&RegistryInputs::new())
}

/// The registry of the standard features whose configuration declares [`fields`] and the
/// pieces `pieces`.
fn registry(pieces: &[(&str, PieceConfig)]) -> Arc<FlmRegistry> {
    let config = pieces.iter().fold(fields(MetadataConfig::new()), |config, (name, piece)| {
        config.piece(*name, piece.clone())
    });
    build(config).expect("the registry builds")
}

/// The metadata written as `data`, read with the declared fields of `registry`.
fn read(registry: &FlmRegistry, data: Value) -> DocMeta {
    let fields = DeclaredFields::of(registry).expect("the `metadata` feature is registered");
    DocMeta::read(&fields, data.as_object().expect("a map"), |_| None, &common::metadata::AcceptAll)
        .expect("the metadata")
}

/// A run of `workflow` over a document of one paragraph carrying `meta`.
fn run(registry: &Arc<FlmRegistry>, workflow: &str, meta: DocMeta) -> Run {
    run_over(registry, workflow, "The content.", meta)
}

/// A run of `workflow` over the document `text` carrying `meta`.
fn run_over(registry: &Arc<FlmRegistry>, workflow: &str, text: &str, meta: DocMeta) -> Run {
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

/// The pieces of the test of the four kinds of values: a heading and a block text after
/// the content, an inline text and a plain value before it, and a piece of an absent value.
fn four_pieces() -> Vec<(&'static str, PieceConfig)> {
    vec![
        ("abstract", PieceConfig::new(r"\paragraph*{Abstract.} #{abstract}").place(PiecePlace::AfterContent)),
        ("subtitle", PieceConfig::new(r"\emph{#{subtitle}}, at \textbf{#{venue.name}}")),
        ("year", PieceConfig::new(r"Written in #{year}\IfValueT{#{keywords.0}}{ (#{keywords.0})}.")),
        ("missing", PieceConfig::new(r"Missing: #{note}")),
    ]
}

#[test]
fn a_piece_shows_an_inline_text_a_block_text_a_plain_value_and_a_heading() {
    let registry = registry(&four_pieces());
    let meta = read(
        &registry,
        json!({
            "title": "On pieces",
            "abstract": "First paragraph.\n\nSecond \\emph{paragraph}.",
            "subtitle": r"A \textbf{first} look",
            "year": 2026,
            "keywords": ["markup"],
            "venue": {"name": "The Workshop"},
        }),
    );
    let text = run(&registry, "text", meta.clone());
    assert!(errors(&text).is_empty(), "{}", text.diagnostics().render_all());
    let output = entry(&text, TEXT_DOCUMENT);
    let at = |needle: &str| output.find(needle).unwrap_or_else(|| panic!("‘{needle}’ in:\n{output}"));
    assert!(at("On pieces") < at("A first look, at The Workshop"), "{output}");
    assert!(at("A first look") < at("Written in 2026 (markup)."), "{output}");
    assert!(at("Written in 2026") < at("The content."), "{output}");
    assert!(at("The content.") < at("Abstract."), "{output}");
    assert!(at("Abstract.") < at("First paragraph.") && at("First paragraph.") < at("Second paragraph."), "{output}");
    assert!(!output.contains("Missing"), "{output}");

    let html = run(&registry, "html", meta);
    assert!(errors(&html).is_empty(), "{}", html.diagnostics().render_all());
    let page = entry(&html, DOCUMENT);
    assert!(page.contains("flm-metadata-abstract"), "{page}");
    // The heading is written without anchor, and the block text's paragraphs follow it as
    // blocks of their own.
    let piece = &page[page.find("flm-metadata-abstract").expect("the abstract")..];
    let heading = &piece[piece.find("<h4").expect("the heading")..];
    assert!(!heading[..heading.find('>').expect("a tag")].contains(" id="), "{page}");
    assert_eq!(piece.matches("<p class=\"flm-pres-par\">").count(), 2, "{page}");
    assert!(page.contains("<em"), "{page}");
}

#[test]
fn a_piece_whose_values_are_all_absent_holds_no_content() {
    let registry = registry(&four_pieces());
    let run = run(&registry, "text", read(&registry, json!({"title": "On pieces"})));
    assert!(errors(&run).is_empty(), "{}", run.diagnostics().render_all());
    for name in ["flm.metadata.abstract", "flm.metadata.subtitle", "flm.metadata.year", "flm.metadata.missing"] {
        let piece = run.table(&TableHandle::<Piece>::new(name)).expect("declared").expect("written");
        assert!(piece.content.is_none(), "{name}");
    }
    assert_eq!(entry(&run, TEXT_DOCUMENT).matches("The content.").count(), 1);
}

#[test]
fn a_plain_text_in_a_formula_of_a_piece_is_shown_as_a_text() {
    let registry = registry(&[("shown", PieceConfig::new(r"BEGIN\(x_{#{note}} + #{year}\)END"))]);
    let run = run(&registry, "text", read(&registry, json!({"note": "a_b & c", "year": 2026})));
    assert!(errors(&run).is_empty(), "{}", run.diagnostics().render_all());
    let output = entry(&run, TEXT_DOCUMENT);
    assert!(output.contains(r"BEGIN\(x_{\text{a_b & c}} + 2026\)END"), "{output}");
}

#[test]
fn a_list_that_a_piece_shows_directly_is_reported_where_the_piece_is_placed() {
    let registry = registry(&[("keywords", PieceConfig::new(r"Keywords: #{keywords}."))]);
    let run = run(&registry, "text", read(&registry, json!({"keywords": ["a", "b"]})));
    assert_eq!(errors(&run), [UnsupportedValue::IDENTIFIER], "{}", run.diagnostics().render_all());
    let reported: Vec<&UnsupportedValue> =
        run.diagnostics().iter().filter_map(|diagnostic| diagnostic.data().downcast_ref()).collect();
    let expected = UnsupportedValue { piece: Some("keywords".into()), path: "keywords".into(), kind: "list".into() };
    assert_eq!(reported, [&expected]);
    assert!(entry(&run, TEXT_DOCUMENT).contains("Keywords: ."));
}

#[test]
fn a_conditional_on_a_placeholder_of_a_list_selects_the_branch_of_a_present_value() {
    let content = r"\IfValueTF{#{keywords}}{With}{Without} keywords (#{year}).";
    let registry = registry(&[("keywords", PieceConfig::new(content))]);
    for (data, expected) in [
        (json!({"keywords": ["a"], "year": 2026}), "With keywords (2026)."),
        (json!({"year": 2026}), "Without keywords (2026)."),
    ] {
        let run = run(&registry, "text", read(&registry, data));
        assert!(errors(&run).is_empty(), "{}", run.diagnostics().render_all());
        assert!(entry(&run, TEXT_DOCUMENT).contains(expected), "{expected}");
    }
}

#[test]
fn each_test_answers_by_the_type_of_the_metadata_value() {
    let content = r"\IfValueTF{#{any}}{y}{n}\IfBooleanTF{#{any}}{y}{n}\ifblank{#{any}}{y}{n}.#{year}";
    // The field `any` admits a value of every type, a text as plain characters.
    let config = fields(MetadataConfig::new())
        .field("any", json!({"type": ["null", "boolean", "number", "string", "array", "object"]}))
        .piece("shown", PieceConfig::new(content));
    let every_type = build(config).expect("the registry builds");
    // The field `any` is a text marked as markup.
    let config = fields(MetadataConfig::new())
        .field("any", json!({"type": "string", "x-flm-marks": ["markup"]}))
        .piece("shown", PieceConfig::new(content));
    let markup = build(config).expect("the registry builds");
    // The answers, in order: value, boolean, blank.
    let rows = [
        (&every_type, json!({}), "nny"),
        (&every_type, json!({"any": null}), "nny"),
        (&every_type, json!({"any": false}), "ynn"),
        (&every_type, json!({"any": 0}), "ynn"),
        (&every_type, json!({"any": 0.0}), "ynn"),
        (&every_type, json!({"any": ""}), "yny"),
        (&every_type, json!({"any": []}), "yny"),
        (&every_type, json!({"any": {}}), "yny"),
        (&every_type, json!({"any": true}), "yyn"),
        (&every_type, json!({"any": 0.5}), "yyn"),
        (&every_type, json!({"any": "false"}), "ynn"),
        (&every_type, json!({"any": "true"}), "yyn"),
        (&every_type, json!({"any": [null]}), "yyn"),
        (&every_type, json!({"any": {"key": null}}), "yyn"),
        (&markup, json!({"any": ""}), "yny"),
        (&markup, json!({"any": "false"}), "ynn"),
        (&markup, json!({"any": "true"}), "yyn"),
    ];
    for (registry, data, expected) in rows {
        let mut data = data;
        data["year"] = json!(2026);
        let run = run(registry, "text", read(registry, data.clone()));
        assert!(errors(&run).is_empty(), "{data}: {}", run.diagnostics().render_all());
        let output = entry(&run, TEXT_DOCUMENT);
        assert!(output.contains(&format!("{expected}.2026")), "{data}: {output}");
    }
}

#[test]
fn the_registry_build_fails_on_a_provided_test_of_a_metadata_value() {
    let piece = |test: &str| {
        let content = format!(r"{test}{{#{{year}}}}{{a}}{{b}}\emph{{{test}{{ #{{venue.name}} }}{{a}}{{b}}}}");
        build(fields(MetadataConfig::new()).piece("tested", PieceConfig::new(content)))
    };
    let error = piece(r"\IfProvidedTF").expect_err("a metadata value is no argument");
    assert_eq!(error.phase, BuildPhase::LateInit);
    assert!(piece(r"\IfValueTF").is_ok());
}

/// The output of a document whose metadata is `data` on the text output, with one piece of the
/// content `content` in a registry whose configuration also declares the field `mixed`, a
/// block text or a list; the run reports no Error.
fn text_with(content: &str, data: Value) -> String {
    let mixed = json!({"anyOf": [
        {"type": "string", "x-flm-marks": ["markup"], "x-flm-markup": {"layout": "blocks"}},
        {"type": "array"},
    ]});
    let config = MetadataConfig::new().field("mixed", mixed).piece("shown", PieceConfig::new(content));
    let registry = build(config).expect("the registry builds");
    let run = run(&registry, "text", read(&registry, data));
    assert!(errors(&run).is_empty(), "{content}: {}", run.diagnostics().render_all());
    entry(&run, TEXT_DOCUMENT)
}

#[test]
fn a_text_at_a_placeholder_whose_field_admits_a_list_is_shown_and_read_by_a_command() {
    let author = json!({"author": r"Ada \emph{Lovelace}"});
    let shown = text_with("By #{author}.", author.clone());
    assert!(shown.contains("By Ada Lovelace."), "{shown}");
    let shown = text_with(r"By: \authorbylines{#{author}}", author);
    assert!(shown.contains("By:\n\nAda Lovelace\n"), "{shown}");
    let shown = text_with("By #{author.0}.", json!({"author": ["Grace Hopper"]}));
    assert!(shown.contains("By Grace Hopper."), "{shown}");
    // A block text stands between the blocks around the placeholder.
    let shown = text_with("Mixed: #{mixed}", json!({"mixed": "One.\n\nTwo."}));
    assert!(shown.contains("Mixed:\n\nOne.\n\nTwo.\n"), "{shown}");
}

#[test]
fn the_metadata_at_a_path_decides_what_its_placeholder_writes() {
    // Each path is shown, and tested for a value.
    let paths = ["draft", "year", "note", "subtitle", "venue.name", "marked.0", "marked.1", "marked.2", "author", "keywords"];
    let content: String =
        paths.map(|path| format!("{path}: \\IfValueTF{{#{{{path}}}}}{{y}}{{n}}<#{{{path}}}>; ")).concat();
    let config = fields(MetadataConfig::new())
        .field("draft", json!({"type": "boolean"}))
        .field("marked", json!({"type": "array", "items": {"type": "string", "x-flm-marks": ["markup"]}}))
        .piece("shown", PieceConfig::new(content));
    let registry = build(config).expect("the registry builds");
    // The second text of `marked` and the author show themselves, so neither can be read.
    let meta = read(
        &registry,
        json!({
            "draft": false,
            "year": 3,
            "note": r"\emph{x}",
            "subtitle": r"\emph{x}",
            "venue": {"name": null},
            "marked": ["a", r"\metadata{marked.1}"],
            "author": r"\metadata{author}",
            "keywords": ["k"],
        }),
    );
    let run = run(&registry, "text", meta);
    let output = entry(&run, TEXT_DOCUMENT).split_whitespace().collect::<Vec<_>>().join(" ");
    let expected = r"draft: y<false>; year: y<3>; note: y<\emph{x}>; subtitle: y<x>; venue.name: n<>; marked.0: y<a>; marked.1: n<>; marked.2: n<>; author: y<>; keywords: y<>;";
    assert!(output.contains(expected), "{output}");
    let lists: Vec<&UnsupportedValue> =
        run.diagnostics().iter().filter_map(|diagnostic| diagnostic.data().downcast_ref()).collect();
    assert_eq!(lists.iter().map(|value| value.path.as_str()).collect::<Vec<_>>(), ["keywords"]);
}

#[test]
fn a_piece_whose_values_hold_nothing_to_show_is_not_placed() {
    for data in [json!({"mixed": []}), json!({"mixed": [null, {}]})] {
        assert_eq!(text_with("Mixed: #{mixed}", data), "The content.\n");
    }
}

#[test]
fn a_metadata_command_with_no_value_in_a_placed_piece_is_reported_under_a_render() {
    let registry = registry(&[("note", PieceConfig::new(r"#{note}, \metadata{nosuch}."))]);
    let run = run(&registry, "text", read(&registry, json!({"note": "A note"})));
    assert_eq!(errors(&run), [MissingValue::IDENTIFIER], "{}", run.diagnostics().render_all());
    assert!(entry(&run, TEXT_DOCUMENT).contains("A note, ."));
}

#[test]
fn a_block_text_in_a_place_that_takes_inline_content_only_is_reported() {
    let registry = registry(&[("abstract", PieceConfig::new(r"\emph{#{abstract}}"))]);
    let run = run(&registry, "text", read(&registry, json!({"abstract": "One.\n\nTwo."})));
    assert!(errors(&run).contains(&ParbreakInInline::IDENTIFIER.to_string()), "{}", run.diagnostics().render_all());
}

#[test]
fn the_registry_build_fails_on_a_template_that_does_not_compile_or_names_no_declared_value() {
    for content in [r"\emph{#{abstract}", "#{nosuch}", "#{venue.city}", "#{year.0}", "#{keywords.first}"] {
        let config = fields(MetadataConfig::new()).piece("broken", PieceConfig::new(content));
        assert!(build(config).is_err(), "{content}");
    }
    for content in [r"\emph{#{abstract}", "#{nosuch}"] {
        let config = fields(MetadataConfig::new()).piece("broken", PieceConfig::new(content));
        let error = build(config).expect_err(content);
        assert_eq!(error.phase, BuildPhase::LateInit, "{content}");
        assert!(
            matches!(error.errors.as_slice(), [BuildError::LateInit { feature, .. }] if feature == FEATURE),
            "{content}: {error:?}"
        );
    }
    for content in ["#{keywords.3}", "#{venue}", "#{venue.name}", "fixed text"] {
        let config = fields(MetadataConfig::new()).piece("fine", PieceConfig::new(content));
        assert!(build(config).is_ok(), "{content}");
    }
}

#[test]
fn the_registry_build_fails_on_a_name_the_setting_refuses() {
    for name in ["read", "check-commands", "parsed", "show", "value", "two words", "dotted.name", ""] {
        let config = MetadataConfig::new().piece(name, PieceConfig::new("fixed text"));
        assert!(build(config).is_err(), "{name}");
    }
}

#[test]
fn a_title_piece_of_several_blocks_has_each_paragraph_in_the_text_output() {
    let registry = registry(&[("title", PieceConfig::new("#{title}\n\n#{subtitle}"))]);
    let run = run(&registry, "text", read(&registry, json!({"title": "A paper", "subtitle": "On things"})));
    assert!(errors(&run).is_empty(), "{}", run.diagnostics().render_all());
    let output = entry(&run, TEXT_DOCUMENT);
    assert!(output.contains("A paper\n\nOn things\n"), "{output}");
}

#[test]
fn a_registry_without_the_title_piece_builds() {
    let mut config = MetadataConfig::new();
    config.pieces.retain(|entry| entry.name != "title");
    config.fields.retain(|field| field.key != "title");
    assert!(build(config).is_ok());
}

#[test]
fn a_piece_not_on_by_default_is_left_out_of_a_default_render() {
    let registry = registry(&[("year", PieceConfig::new("Written in #{year}.").default_on(false))]);
    let run = run(&registry, "text", read(&registry, json!({"year": 2026})));
    assert!(!entry(&run, TEXT_DOCUMENT).contains("Written in"));
}

#[test]
fn each_latex_backend_renders_a_document_of_a_registry_with_pieces_from_a_template() {
    use flm_core::stdlib::backends::{latex_recomposed, latex_rendered};
    let registry = registry(&four_pieces());
    let data = json!({"abstract": "One.\n\nTwo.", "year": 2026, "subtitle": "S", "venue": {"name": "V"}});
    for workflow in [latex_rendered::WORKFLOW, latex_recomposed::WORKFLOW] {
        let run = run(&registry, workflow, read(&registry, data.clone()));
        assert!(errors(&run).is_empty(), "{workflow}: {}", run.diagnostics().render_all());
    }
}


/// Two authors in the standard form, the second with an affiliation of the first.
fn two_authors() -> Value {
    json!([
        {"name": r"Ada \emph{Lovelace}", "affiliation": ["University of X", "Institute of Y"],
         "email": "ada@example.com", "note": r"See \textbf{her} page"},
        {"name": "Grace Hopper", "affiliation": "Institute of Y"},
    ])
}

#[test]
fn authorbylines_shows_the_lines_of_each_author_of_a_value() {
    use flm_core::stdlib::backends::{latex_recomposed, latex_rendered};
    let registry = registry(&[("bylines", PieceConfig::new(r"\authorbylines{#{author}}").place(PiecePlace::AfterContent))]);
    let lines = "Ada Lovelace\n  University of X\n  Institute of Y\n  ada@example.com\n  See her page\n\n\
                 Grace Hopper\n  Institute of Y\n";
    let text = run(&registry, "text", read(&registry, json!({"author": two_authors()})));
    assert!(errors(&text).is_empty(), "{}", text.diagnostics().render_all());
    // The piece of the authors shows them before the content, and the command after it.
    assert_eq!(entry(&text, TEXT_DOCUMENT), format!("{lines}\nThe content.\n\n{lines}"));
    for workflow in ["html", latex_rendered::WORKFLOW, latex_recomposed::WORKFLOW] {
        let run = run(&registry, workflow, read(&registry, json!({"author": two_authors()})));
        assert!(errors(&run).is_empty(), "{workflow}: {}", run.diagnostics().render_all());
    }
}

#[test]
fn authorbylines_shows_a_text_not_marked_as_flm_as_its_characters() {
    let config = MetadataConfig::new()
        .field("editors", json!({"type": "array"}))
        .piece("editors", PieceConfig::new(r"\authorbylines{#{editors}}"));
    let registry = build(config).expect("the registry builds");
    let run = run(&registry, "text", read(&registry, json!({"editors": [{"name": r"Ada \nosuch", "note": 7}, "Grace"]})));
    assert!(errors(&run).is_empty(), "{}", run.diagnostics().render_all());
    assert_eq!(entry(&run, TEXT_DOCUMENT), "Ada \\nosuch\n  7\n\nGrace\n\nThe content.\n");
}

#[test]
fn authorbylines_reports_a_value_of_another_form() {
    let registry = registry(&[("bylines", PieceConfig::new(r"\authorbylines{#{venue}}"))]);
    let run = run(&registry, "text", read(&registry, json!({"venue": {"city": "Zurich"}})));
    assert_eq!(errors(&run), [InvalidAuthors::IDENTIFIER], "{}", run.diagnostics().render_all());
    let error = run.diagnostics().iter().next().expect("the error");
    assert_eq!(error.data().downcast_ref::<InvalidAuthors>().expect("the condition").path, "venue");
    assert!(error.span().content().starts_with(r"\authorbylines"));
}

#[test]
fn authorbylines_in_a_document_is_reported() {
    let registry = registry(&[]);
    let run = run_over(&registry, "text", r"\authorbylines{Ada}", read(&registry, json!({"author": two_authors()})));
    assert_eq!(errors(&run), [InvalidBylinesArgument::IDENTIFIER], "{}", run.diagnostics().render_all());
    let error = run.diagnostics().iter().next().expect("the error");
    assert_eq!(error.span().content(), r"\authorbylines{Ada}");
}

#[test]
fn an_invalid_argument_in_a_piece_is_quoted_as_written() {
    let data = json!({"author": two_authors(), "title": r"My \emph{title}", "note": "Zurich"});
    for (content, expected) in [
        // The span of a value node is the one of the first placeholder of its path, here
        // the one of the conditional.
        (r"\IfValueT{#{author}}{\authorbylines{By #{author}}}", "By #{author}"),
        (r"\authorbylines{by #{note}}", "by Zurich"),
        (r"\authorbylines{#{title} by}", r"My \emph{title} by"),
        // A piece is placed only where one of its values is present: here the title.
        ("#{title} \\authorbylines{%% A comment\n  #{subtitle}}", ""),
        ("#{title} \\authorbylines{%% A comment\n\n  #{subtitle}\n\n}", ""),
        ("\\authorbylines{\n\nby #{note}\n\n#{title} %% c\n\n}", "by Zurich\n\nMy \\emph{title}"),
    ] {
        let registry = registry(&[("bylines", PieceConfig::new(content))]);
        let run = run(&registry, "text", read(&registry, data.clone()));
        assert_eq!(errors(&run), [InvalidBylinesArgument::IDENTIFIER], "{}", run.diagnostics().render_all());
        let error = run.diagnostics().iter().next().expect("the error");
        let condition = error.data().downcast_ref::<InvalidBylinesArgument>().expect("the condition");
        assert_eq!(condition.argument, expected, "{content}");
    }
}

#[test]
fn an_invalid_path_of_a_metadata_command_in_a_piece_is_quoted_as_written() {
    let content = r"\IfValueT{#{author}}{\metadata{x\emph{a}#{author}}}";
    let registry = registry(&[("shown", PieceConfig::new(content))]);
    let run = run(&registry, "text", read(&registry, json!({"author": two_authors()})));
    assert_eq!(errors(&run), [MissingValue::IDENTIFIER], "{}", run.diagnostics().render_all());
    let error = run.diagnostics().iter().next().expect("the error");
    assert_eq!(error.data().downcast_ref::<MissingValue>().expect("the condition").path, r"x\emph{a}#{author}");
}

#[test]
fn authorbylines_takes_a_placeholder_beside_a_comment_or_a_paragraph_break() {
    for content in [
        "\\authorbylines{%% The authors\n  #{author}}",
        "\\authorbylines{\n\n#{author}\n\n}",
        "\\authorbylines{%% The authors\n\n  %% follow\n  #{author}}",
    ] {
        let registry = registry(&[("bylines", PieceConfig::new(content).place(PiecePlace::AfterContent))]);
        let run = run(&registry, "text", read(&registry, json!({"author": two_authors()})));
        assert!(errors(&run).is_empty(), "{content}: {}", run.diagnostics().render_all());
        assert_eq!(entry(&run, TEXT_DOCUMENT).matches("Grace Hopper").count(), 2, "{content}");
    }
}

#[test]
fn a_loop_writes_the_items_of_a_list_environment() {
    let content = r"\begin{itemize}\Foreach{a}{#{author}}{\item #{a.name}}\end{itemize}";
    let shown = text_with(content, json!({"author": two_authors()}));
    assert!(shown.contains("• Ada Lovelace\n\n• Grace Hopper\n"), "{shown}");
}

#[test]
fn a_piece_whose_list_holds_nothing_to_show_is_not_placed() {
    // The key `a` is no declared field: `#{a}` is an item of the list alone.
    let content = r"\paragraph*{Mixed} \Foreach{a}{#{mixed}}{#{a}}";
    for mixed in [json!([]), json!([null, {}])] {
        assert_eq!(text_with(content, json!({"mixed": mixed, "a": "A"})), "The content.\n");
    }
}

#[test]
fn a_command_that_reads_a_list_takes_the_items_of_a_list_and_a_single_text() {
    let content = r"See \ref{#{keywords}, sec:c}, and \ref{#{related}}.";
    let registry = registry(&[("shown", PieceConfig::new(content))]);
    let meta = read(&registry, json!({"keywords": ["sec:a", "sec:b"], "related": "sec:c"}));
    let text = r"\section{A}\label{sec:a}\section{B}\label{sec:b}\section{C}\label{sec:c}";
    let run = run_over(&registry, "text", text, meta);
    assert!(errors(&run).is_empty(), "{}", run.diagnostics().render_all());
    let shown = entry(&run, TEXT_DOCUMENT);
    assert!(shown.contains("See A, B, and C, and C."), "{shown}");
}

#[test]
fn a_command_in_a_loop_reads_each_author() {
    let content = r"\Foreach{a}{#{author}}{\authorbylines{#{a}}}";
    let lines = "University of X\n  Institute of Y\n  ada@example.com\n  See her page\n\nGrace Hopper\n  Institute of Y\n";
    let shown = text_with(content, json!({"author": two_authors()}));
    assert!(shown.contains(lines), "{shown}");
    // The one item of a value that is not a list has the place of this value.
    let shown = text_with(content, json!({"author": "Grace Hopper"}));
    assert_eq!(shown.matches("Grace Hopper").count(), 2, "{shown}");
}
