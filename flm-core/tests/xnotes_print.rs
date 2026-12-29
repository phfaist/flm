//! The command `\printxnotes`, with which an author places the lists of
//! xnotes in the document's content, over the standard package with the
//! setting `print_command` on: where each backend writes a list that the
//! author places, which lists a use shows, and the faults of a use.

mod common;

use std::sync::Arc;

use flm_core::core::plan::Overrides;
use flm_core::core::region::{CONTENT, Regions};
use flm_core::core::registry::FlmRegistry;
use flm_core::core::run::Run;
use flm_core::stdlib::StdlibConfig;
use flm_core::stdlib::backends::{html, latex_recomposed, text};
use flm_core::stdlib::features::numbering::PrefixWords;
use flm_core::stdlib::features::xnotes::{self, XnoteKind, XnotePlacement, XnotesConfig};

use common::stdlib::{assert_only_unchecked_output, diagnostic_lines, identifier_and_data, identifiers, run_workflow};

/// A note before the command, the command, and a note after it.
const AROUND: &str = "Alpha.\\footnote{Early note.}\n\n\\printxnotes\n\nBeta.\\footnote{Late note.}";

/// The standard package, its xnotes feature with the command on and the
/// kinds `footnote`, `endnote` (written `\endnote`) and `aside` (written
/// `\aside`, shown in place), in this order.
fn registry() -> Arc<FlmRegistry> {
    registry_with(None)
}

/// The registry of [`registry`], with the kind `more` after its kinds.
fn registry_with(more: Option<XnoteKind>) -> Arc<FlmRegistry> {
    let endnote = XnoteKind::numbered("endnote", PrefixWords::new("Endnote~", "Endnotes~"))
        .commands(["endnote"])
        .label_type("en");
    let aside = XnoteKind::unnumbered("aside", PrefixWords::new("Aside~", "Asides~"))
        .commands(["aside"])
        .label_type("as")
        .placement(XnotePlacement::InPlace);
    let config = XnotesConfig::new().kind(endnote).kind(aside);
    let config = more.into_iter().fold(config, XnotesConfig::kind).print_command(true);
    common::stdlib::registry(StdlibConfig::new().xnotes(config))
}

/// The run of `workflow` over the one tree `text`.
fn run(registry: &Arc<FlmRegistry>, workflow: &str, text: &str) -> Run {
    run_workflow(registry, workflow, &[text], &Overrides::none())
}

/// The plain text that the `text` workflow writes for `text`; a diagnostic
/// other than the Warnings of the unchecked outputs is a test failure.
fn printed(registry: &Arc<FlmRegistry>, text: &str) -> String {
    let run = run(registry, text::WORKFLOW, text);
    assert_only_unchecked_output(&run);
    common::lowering::text(&run)
}

/// Asserts that every text of `marks` is found in `out`, in this order.
#[track_caller]
fn in_order(out: &str, marks: &[&str]) {
    let found: Vec<usize> = marks.iter().map(|m| out.find(m).unwrap_or_else(|| panic!("{m} in {out}"))).collect();
    assert!(found.windows(2).all(|pair| pair[0] < pair[1]), "{marks:?} in {out}");
}

#[test]
fn the_list_is_written_at_the_command_with_the_notes_written_after_it() {
    let registry = registry();
    let run = run(&registry, html::WORKFLOW, AROUND);
    assert_only_unchecked_output(&run);
    let regions: &Regions = run.table(html::REGIONS).expect("declared").expect("written");
    let content = regions.get(CONTENT).expect("the content").text();
    in_order(&content, &["Alpha.", "Footnotes", "Early note.", "Late note.", "Beta."]);
    assert!(regions.get(xnotes::piece_name("footnote").as_str()).is_none(), "{regions:?}");
    let out = printed(&registry, AROUND);
    in_order(&out, &["Alpha.", "Footnotes", "Early note.", "Late note.", "Beta."]);
    assert_eq!(out.matches("Late note.").count(), 1, "{out}");
    let run = common::latex_rendered::render(&registry, &[AROUND], &Overrides::none());
    let written = common::latex_rendered::document(&run);
    in_order(&written, &["Alpha.", "\\begin{flmxBlock}[role=flm.xnotes.footnote.list", "Late note.", "Beta."]);
    assert_eq!(written.matches("flm.xnotes.footnote.list").count(), 1, "{written}");
}

#[test]
fn the_recomposed_latex_writes_no_list_at_the_command() {
    let run = run(&registry(), latex_recomposed::WORKFLOW, AROUND);
    assert_only_unchecked_output(&run);
    let written = common::latex::body(&run);
    assert!(!written.contains("Footnotes") && !written.contains("flm.xnotes.footnote.list"), "{written}");
    assert_eq!(written.matches("Early note.").count(), 1, "{written}");
}

#[test]
fn two_names_show_two_lists_in_the_order_written_and_no_argument_shows_every_list() {
    let registry = registry();
    let notes = "Alpha.\\footnote{Foot text.} Gamma.\\endnote{End text.} Delta.\\aside{Side text.}";
    let out = printed(&registry, &format!("{notes}\n\n\\printxnotes[endnote, footnote]\n\nBeta."));
    in_order(&out, &["Side text.", "Endnotes", "End text.", "Footnotes", "Foot text.", "Beta."]);
    let out = printed(&registry, &format!("{notes}\n\n\\printxnotes\n\nBeta."));
    in_order(&out, &["Side text.", "Footnotes", "Foot text.", "Endnotes", "End text.", "Beta."]);
    assert_eq!(out.matches("Side text.").count(), 1, "{out}");
}

#[test]
fn a_name_that_is_no_kind_is_an_error_and_the_other_names_are_shown() {
    let text = "Alpha.\\footnote{Foot text.}\n\n\\printxnotes[nokind, footnote]\n\nBeta.";
    let run = run(&registry(), text::WORKFLOW, text);
    let reported: Vec<String> = run
        .diagnostics()
        .iter()
        .filter(|diagnostic| diagnostic.identifier() != common::stdlib::UNCHECKED_OUTPUT)
        .map(identifier_and_data)
        .collect();
    assert_eq!(
        reported,
        [r#"flm.xnotes.unknown-kind {"command":"printxnotes","name":"nokind","kinds":"footnote’, ‘endnote’, ‘aside"}"#]
    );
    in_order(&common::lowering::text(&run), &["Alpha.", "Footnotes", "Foot text.", "Beta."]);
}

#[test]
fn a_kind_shown_in_place_shows_nothing() {
    let out = printed(&registry(), "Alpha.\\aside{Side text.}\n\n\\printxnotes[aside]\n\nBeta.");
    assert_eq!(out.matches("Side text.").count(), 1, "{out}");
    assert!(!out.contains("Asides"), "{out}");
}

/// A footnote that shows the list of endnotes, and an endnote after it.
const IN_A_NOTE: &str =
    "A claim.\\footnote{A footnote that shows the endnotes: \\printxnotes[endnote]}\nAnother claim.\\endnote{An endnote.}";

#[test]
fn a_list_shown_in_a_listed_note_is_printed_once_in_the_note_s_entry() {
    let out = printed(&registry(), IN_A_NOTE);
    in_order(&out, &["A claim.", "Another claim.", "Footnotes", "A footnote that shows", "Endnotes", "An endnote."]);
    assert_eq!(out.matches("An endnote.").count(), 1, "{out}");
}

#[test]
fn a_list_shown_in_a_listed_note_is_written_once_in_the_region_of_the_note_s_list() {
    let run = run(&registry(), html::WORKFLOW, IN_A_NOTE);
    assert_only_unchecked_output(&run);
    let regions: &Regions = run.table(html::REGIONS).expect("declared").expect("written");
    let content = regions.get(CONTENT).expect("the content").text();
    assert!(!content.contains("An endnote."), "{content}");
    let footnotes = regions.get(xnotes::piece_name("footnote").as_str()).expect("the list of footnotes").text();
    in_order(&footnotes, &["A footnote that shows", "Endnotes", "An endnote."]);
    assert_eq!(footnotes.matches("An endnote.").count(), 1, "{footnotes}");
}

#[test]
fn a_list_shown_a_second_time_is_an_error() {
    let text = "Alpha.\\footnote{Foot text.}\n\n\\printxnotes[footnote]\n\nMiddle.\n\n\\printxnotes\n\nBeta.";
    let run = run(&registry(), text::WORKFLOW, text);
    let reported: Vec<String> = run
        .diagnostics()
        .iter()
        .filter(|diagnostic| diagnostic.identifier() != common::stdlib::UNCHECKED_OUTPUT)
        .map(identifier_and_data)
        .collect();
    assert_eq!(
        reported,
        [r#"flm.pieces.shown-twice {"command":"printxnotes","piece":"flm.xnotes.list.footnote","written":"footnote"}"#],
        "{}",
        diagnostic_lines(&run)
    );
    let out = common::lowering::text(&run);
    in_order(&out, &["Alpha.", "Foot text.", "Middle.", "Beta."]);
    assert_eq!(out.matches("Foot text.").count(), 1, "{out}");
}

/// Each diagnostic of `run` but the Warnings of the unchecked outputs: its
/// identifier and data, and the text where it is reported. Sorted: the order
/// of two Errors is no fact that a test checks.
fn reported_at(run: &Run) -> Vec<(String, String)> {
    let mut reported: Vec<(String, String)> = run
        .diagnostics()
        .iter()
        .filter(|diagnostic| diagnostic.identifier() != common::stdlib::UNCHECKED_OUTPUT)
        .map(|diagnostic| (identifier_and_data(diagnostic), diagnostic.span().content().to_string()))
        .collect();
    reported.sort();
    reported
}

#[test]
fn two_notes_that_each_show_the_other_list_are_two_errors_and_neither_list_is_written() {
    let text = "Alpha.\\footnote{Foot text. \\printxnotes[endnote]}\n\nBeta.\\endnote{End text. \\printxnotes[footnote]}";
    let run = run(&registry(), text::WORKFLOW, text);
    let error = |kind: &str, note_kind: &str, at: &str| {
        (
            format!(
                r#"flm.xnotes.list-inside-note {{"command":"printxnotes","kind":"{kind}","note_kind":"{note_kind}","between":[]}}"#
            ),
            at.to_string(),
        )
    };
    assert_eq!(
        reported_at(&run),
        [
            error("endnote", "footnote", "\\printxnotes[endnote]"),
            error("footnote", "endnote", "\\printxnotes[footnote]"),
        ],
        "{}",
        diagnostic_lines(&run)
    );
    let out = common::lowering::text(&run);
    in_order(&out, &["Alpha.", "Beta."]);
    for text in ["Foot text.", "End text.", "Footnotes", "Endnotes"] {
        assert!(!out.contains(text), "{text} in {out}");
    }
}

#[test]
fn three_kinds_whose_notes_show_the_lists_in_a_circle_are_three_errors() {
    let sidenote = XnoteKind::numbered("sidenote", PrefixWords::new("Sidenote~", "Sidenotes~"))
        .commands(["sidenote"])
        .label_type("sn");
    let text = "Alpha.\\footnote{Foot text. \\printxnotes[endnote]}\n\n\
                Beta.\\endnote{End text. \\printxnotes[sidenote]}\n\n\
                Gamma.\\sidenote{Side text. \\printxnotes[footnote]}";
    let run = run(&registry_with(Some(sidenote)), text::WORKFLOW, text);
    let error = |kind: &str, note_kind: &str, between: &str, at: &str| {
        (
            format!(
                r#"flm.xnotes.list-inside-note {{"command":"printxnotes","kind":"{kind}","note_kind":"{note_kind}","between":["{between}"]}}"#
            ),
            at.to_string(),
        )
    };
    assert_eq!(
        reported_at(&run),
        [
            error("endnote", "footnote", "sidenote", "\\printxnotes[endnote]"),
            error("footnote", "sidenote", "endnote", "\\printxnotes[footnote]"),
            error("sidenote", "endnote", "footnote", "\\printxnotes[sidenote]"),
        ],
        "{}",
        diagnostic_lines(&run)
    );
    let out = common::lowering::text(&run);
    in_order(&out, &["Alpha.", "Beta.", "Gamma."]);
    for text in ["Foot text.", "End text.", "Side text."] {
        assert!(!out.contains(text), "{text} in {out}");
    }
}

#[test]
fn with_the_setting_off_the_command_is_unknown() {
    let registry = common::stdlib::registry(StdlibConfig::new());
    let run = run(&registry, text::WORKFLOW, "Alpha.\n\n\\printxnotes\n\nBeta.");
    assert!(
        identifiers(&run).iter().any(|id| id == "core.specs.unresolvable-command"),
        "{}",
        diagnostic_lines(&run)
    );
}
