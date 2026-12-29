//! An assembly stage, a placing command and a piece through JavaScript: the
//! fixture `placer` of `tests/js/placer/`, whose stage adds before the
//! author's trees a tree that holds a node of its element `placer.aside`,
//! which no document writes, the node's argument holding the nodes parsed
//! from a text; and places a note at each use of `\placenote`, the note
//! holding the text of the use's argument; a use whose argument is `fail`
//! makes the handler fail. Its piece `placer.notes`, a tree of the document
//! placed after the content, holds a heading of the kind `backmatter`, "Placed
//! notes", with the label `sec:placed-notes`, and "Notes of the extension.";
//! the command `\placenotes` shows it where it stands.

#![cfg(feature = "quickjs")]

mod common;

use std::sync::Arc;

use flm_core::core::region::CONTENT;
use flm_core::core::registry::FlmRegistry;
use flm_core::core::settings::PackageSettings;
use flm_core::stdlib::backends::{html, text};
use flm_ext::quickjs::{JsHost, JsSettings};

use common::{js_extension, js_loader, js_manifest};

/// The fixture's main module, as `tests/js/placer/` holds it (its manifest is
/// [`js_manifest`]`("main.js")`, the JSON equal to `flmextension.yaml` but for
/// the description).
const PLACER_MAIN: &str = include_str!("js/placer/main.js");

/// The text of the fixture's piece `placer.notes`.
const NOTES_TEXT: &str = "Notes of the extension.";

/// The title of the heading of the fixture's piece `placer.notes`.
const HEADING: &str = "Placed notes";

/// The line under the heading of the fixture's piece in the text output.
const UNDERLINE: &str = "============";

/// The registry of the standard package and of the fixture's package `_`.
fn registry() -> Arc<FlmRegistry> {
    let loader =
        js_loader(&JsHost::new(JsSettings::default()), js_extension("placer", &[("main.js", PLACER_MAIN)], js_manifest("main.js")));
    common::registry_with([common::factory_of(&loader, "placer").build(&PackageSettings::new()).expect("the package builds")])
}

/// The lines of the text output of `source` that hold text, and the
/// diagnostics.
fn lines_of(source: &str) -> (Vec<String>, Vec<String>) {
    let (text, diagnostics) = common::text_of(&registry(), source);
    (text.lines().filter(|line| !line.is_empty()).map(str::to_string).collect(), diagnostics)
}

#[test]
fn the_stage_adds_a_composed_tree_before_the_content() {
    let (lines, diagnostics) = lines_of("The author writes.");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(lines, ["Added before the document.", "The author writes.", HEADING, UNDERLINE, NOTES_TEXT]);
}

#[test]
fn the_stage_places_a_tree_at_each_use_of_the_command() {
    let (lines, diagnostics) = lines_of("First.\n\n\\placenote\n\nSecond.");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(lines, ["Added before the document.", "First.", "Note: none.", "Second.", HEADING, UNDERLINE, NOTES_TEXT]);
}

#[test]
fn the_record_of_a_use_gives_the_text_of_the_argument() {
    let (lines, diagnostics) = lines_of("\\placenote[the \\emph{first} one]");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(lines, ["Added before the document.", "Note: the first one.", HEADING, UNDERLINE, NOTES_TEXT]);
}

#[test]
fn a_failing_handler_is_an_error_of_the_document_and_adds_no_tree() {
    let (lines, diagnostics) = lines_of("First.\n\n\\placenote[one]\n\n\\placenote[fail]");
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert!(diagnostics[0].starts_with("flm.ext.handler-failed: "), "{diagnostics:?}");
    assert_eq!(lines, ["First.", HEADING, UNDERLINE, NOTES_TEXT]);
}

#[test]
fn the_piece_is_a_region_of_its_own() {
    let run = common::run(&registry(), html::WORKFLOW, "The author writes.");
    assert!(common::identifiers(&run).iter().all(|id| id == common::UNCHECKED_OUTPUT), "{:?}", common::diagnostics(&run));
    let regions = run.table(html::REGIONS).expect("the table is declared").expect("the table is written");
    let piece = regions.get("placer.notes").expect("the region of the piece").text();
    assert!(piece.contains(NOTES_TEXT), "{piece}");
    let content = regions.get(CONTENT).expect("the content").text();
    assert!(content.contains("The author writes.") && !content.contains(NOTES_TEXT), "{content}");
}

#[test]
fn the_command_places_the_piece_in_the_content_where_it_stands() {
    let (lines, diagnostics) = lines_of("First.\n\n\\placenotes\n\nSecond.");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(lines, ["Added before the document.", "First.", HEADING, UNDERLINE, NOTES_TEXT, "Second."]);
}

#[test]
fn a_second_use_of_the_command_is_an_error() {
    let run = common::run(&registry(), text::WORKFLOW, "\\placenotes\n\nBetween.\n\n\\placenotes");
    assert_eq!(common::identifiers(&run), ["flm.pieces.shown-twice"]);
    let data = common::data_json(&run, "flm.pieces.shown-twice");
    assert_eq!((&data[0]["command"], &data[0]["piece"]), (&serde_json::json!("placenotes"), &serde_json::json!("placer.notes")));
}

#[test]
fn the_command_places_the_piece_s_heading_at_its_place_in_the_table_of_contents() {
    let source = "\\section{Alpha}\n\nFirst.\n\n\\placenotes\n\n\\section{Beta}\n\nSecond, see \\ref{sec:placed-notes}.";
    let (text, diagnostics) = common::text_with_toc(&registry(), source);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let (toc, content) = text.split_at(text.find("Added before the document.").expect("the content"));
    let at = |text: &str, needle: &str| text.find(needle).unwrap_or_else(|| panic!("{needle} in {text}"));
    assert!(at(toc, "Alpha") < at(toc, HEADING) && at(toc, HEADING) < at(toc, "Beta"), "{toc}");
    assert!(at(content, "First.") < at(content, HEADING) && at(content, NOTES_TEXT) < at(content, "Beta"), "{content}");
}

#[test]
fn the_rule_of_the_unwritten_element_writes_its_argument_where_the_node_stands() {
    let (html, diagnostics) = common::html_of(&registry(), "The author writes.");
    assert!(diagnostics.iter().all(|line| line.starts_with(common::UNCHECKED_OUTPUT)), "{diagnostics:?}");
    assert!(html.contains("<div class=\"flm-pres-block placer-aside\">Added before the document.</div>"), "{html}");
}
