//! The headings of the lists of xnotes and of cited works, in their two
//! forms: the title of a list, written with the list when it has entries, with
//! no number, anchor or line in the table of contents; and a heading of the
//! document (`document_heading`), numbered where the list stands, listed in
//! the table of contents, referred to by its labels, and present above an
//! empty list. The faults in the four settings of a heading fail the registry
//! build.

mod common;

use std::sync::Arc;

use flm_core::core::plan::Overrides;
use flm_core::core::registry::{FlmRegistry, RegistryBuildError};
use flm_core::model::options::OptionValues;
use flm_core::stdlib::backends::pieces::PiecesRenderOptions;
use flm_core::stdlib::backends::{html, text};
use flm_core::stdlib::features::citations::CitationsConfig;
use flm_core::stdlib::features::headings::{HeadingNumbering, HeadingsConfig, ListHeadingError};
use flm_core::stdlib::features::toc;
use flm_core::stdlib::features::xnotes::{XnoteKind, XnotesConfig};
use flm_core::stdlib::{StdlibConfig, add_features};

use common::stdlib::{assert_only_unchecked_output, diagnostic_lines, identifiers, run_workflow};

/// The standard features with numbered sections, the xnotes under `xnotes`.
fn numbered(xnotes: XnotesConfig) -> StdlibConfig {
    StdlibConfig::new().headings(HeadingsConfig::new().numbering(HeadingNumbering::AllNumbered)).xnotes(xnotes)
}

/// The footnote kind whose list has a document heading of the kind `section`
/// with the label `sec:notes`.
fn footnotes_under_a_section() -> XnotesConfig {
    let kind = XnoteKind::footnote().heading_kind("section").heading_labels(["sec:notes"]).document_heading(true);
    XnotesConfig::empty().kind(kind)
}

/// The render options that place the table of contents before the content.
fn with_toc() -> Overrides {
    Overrides {
        render_options: OptionValues::new().with(PiecesRenderOptions::default().include(toc::PIECE)),
        ..Overrides::none()
    }
}

/// The text output of `source`, the table of contents first, split where the
/// content starts, at `first`: the table of contents, then the content.
fn text_of(registry: &Arc<FlmRegistry>, source: &str, first: &str) -> (String, String) {
    let run = run_workflow(registry, text::WORKFLOW, &[source], &with_toc());
    assert_eq!(identifiers(&run), Vec::<String>::new(), "{}", diagnostic_lines(&run));
    let out = common::lowering::text(&run);
    let at = out.find(first).unwrap_or_else(|| panic!("{first} in {out}"));
    let (toc, body) = out.split_at(at);
    (toc.to_string(), body.to_string())
}

/// The position of `needle` in `text`; its absence is a test failure.
fn at(text: &str, needle: &str) -> usize {
    text.find(needle).unwrap_or_else(|| panic!("{needle} in {text}"))
}

#[test]
fn the_title_of_a_list_is_written_with_its_entries_alone_with_no_number_anchor_or_toc_line() {
    let registry = common::stdlib::registry(numbered(XnotesConfig::default()));
    let source = "\\section{A}\n\nText\\footnote{N}.\n";
    let (toc, body) = text_of(&registry, source, "1. A");
    assert!(at(&body, "Footnotes\n") > at(&body, "1. A"), "{body}");
    assert!(!body.contains("2. Footnotes"), "{body}");
    assert!(!toc.contains("Footnotes"), "{toc}");
    let run = run_workflow(&registry, html::WORKFLOW, &[source], &with_toc());
    assert_only_unchecked_output(&run);
    let page = common::html::page(&run);
    let title = "<h1 class=\"flm-pres-block--heading\" data-flm-heading=\"backmatter\" data-flm-level=\"1\" \
                 data-flm-toc=\"false\"><span class=\"flm-pres-span flm-heading-title\">Footnotes</span></h1>";
    assert!(page.contains(title), "{page}");
    // A list with no entry is written with no title.
    let (_, body) = text_of(&registry, "\\section{A}\n\nText.\n", "1. A");
    assert!(!body.contains("Footnotes"), "{body}");
}

#[test]
fn a_document_heading_is_numbered_after_the_last_section_listed_and_referred_to() {
    let registry = common::stdlib::registry(numbered(footnotes_under_a_section()));
    let source = "\\section{A}\n\nText\\footnote{N}. See \\ref{sec:notes}.\n\n\\section{B}\n\nMore.\n";
    let (toc, body) = text_of(&registry, source, "1. A");
    assert!(at(&body, "2. B") < at(&body, "3. Footnotes"), "{body}");
    let reference = body.lines().find(|line| line.starts_with("Text"));
    assert!(reference.is_some_and(|line| line.ends_with("3.")), "{body}");
    assert!(at(&toc, "2 B") < at(&toc, "3 Footnotes"), "{toc}");
}

#[test]
fn a_document_heading_stands_above_an_empty_list() {
    let registry = common::stdlib::registry(numbered(footnotes_under_a_section()));
    let (toc, body) = text_of(&registry, "\\section{A}\n\nText.\n", "1. A");
    assert!(at(&body, "1. A") < at(&body, "2. Footnotes"), "{body}");
    assert!(at(&toc, "1 A") < at(&toc, "2 Footnotes"), "{toc}");
}

#[test]
fn a_document_heading_placed_by_printbibliography_takes_the_number_of_its_place() {
    let citations =
        CitationsConfig::new().print_command(true).heading_kind("section").document_heading(true);
    let registry = common::citations::registry(numbered(XnotesConfig::default()).citations(citations));
    let source = "\\section{A}\n\nX \\cite{k}.\n\n\\printbibliography\n\n\\section{B}\n\nY.\n";
    let (toc, body) = text_of(&registry, source, "1. A");
    assert!(at(&body, "1. A") < at(&body, "2. References"), "{body}");
    assert!(at(&body, "2. References") < at(&body, "3. B"), "{body}");
    assert!(at(&toc, "1 A") < at(&toc, "2 References") && at(&toc, "2 References") < at(&toc, "3 B"), "{toc}");
}

/// The failure of the build of the standard features under `config`.
fn build_error(config: StdlibConfig) -> RegistryBuildError {
    let mut builder = flm_core::core::registry::RegistryBuilder::new();
    builder.use_package(add_features(flm_core::core::registry::PackageEntry::new("std"), config));
    builder.use_package(flm_core::math_passthrough::package());
    match builder.build(&flm_core::core::registry::RegistryInputs::new()) {
        Ok(_) => panic!("the registry build was expected to fail"),
        Err(error) => error,
    }
}

/// The errors of the list headings that refused the failed build `error`.
fn refusals(error: &RegistryBuildError) -> Vec<ListHeadingError> {
    error.errors.iter().filter_map(|error| error.refusal::<ListHeadingError>()).cloned().collect()
}

#[test]
fn each_fault_in_the_settings_of_a_heading_fails_the_registry_build() {
    let at = || String::from("xnotes.kinds.footnote");
    let footnote = |kind: XnoteKind| numbered(XnotesConfig::empty().kind(kind));

    let error = build_error(footnote(XnoteKind::footnote().heading_kind("appendix")));
    assert_eq!(refusals(&error), [ListHeadingError::UnknownKind { at: at(), kind: "appendix".into() }]);

    let error = build_error(numbered(XnotesConfig::empty()).citations(CitationsConfig::new().heading_kind("appendix")));
    let unknown = ListHeadingError::UnknownKind { at: "citations".into(), kind: "appendix".into() };
    assert_eq!(refusals(&error), [unknown]);

    let error = build_error(footnote(XnoteKind::footnote().heading_labels(["sec:notes"])));
    assert_eq!(refusals(&error), [ListHeadingError::LabelsWithoutDocumentHeading { at: at() }]);

    let error = build_error(footnote(XnoteKind::footnote().heading_labels(["notes"]).document_heading(true)));
    assert_eq!(refusals(&error), [ListHeadingError::MalformedLabel { at: at(), label: "notes".into() }]);

    let kind = XnoteKind::footnote().heading_kind("section").heading_labels(["fig:notes"]).document_heading(true);
    let error = build_error(footnote(kind));
    let refused = refusals(&error);
    assert!(
        matches!(&refused[..], [ListHeadingError::LabelTypeNotAccepted { label, kind, .. }] if label == "fig:notes" && kind == "section"),
        "{refused:?}"
    );

    // A registry without the `headings` feature.
    let features = common::stdlib::package_features_but(StdlibConfig::new(), "headings");
    let error = common::pipeline::registry_error(features);
    let missing = ListHeadingError::NoHeadings { at: at(), kind: "backmatter".into() };
    assert!(refusals(&error).contains(&missing), "{}", error.render());
}
