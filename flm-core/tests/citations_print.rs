//! The command `\printbibliography`, with which an author places the list of
//! cited works in the document's content, over the standard package with the
//! setting `print_command` on: where each backend writes the list that the
//! author places, and the faults of a use.

mod common;

use std::sync::Arc;

use flm_core::core::plan::Overrides;
use flm_core::core::region::{CONTENT, Regions};
use flm_core::core::registry::FlmRegistry;
use flm_core::core::run::Run;
use flm_core::stdlib::StdlibConfig;
use flm_core::stdlib::backends::{html, latex_recomposed, text};
use flm_core::stdlib::features::citations::{BIBLIOGRAPHY, CitationPlacement, CitationsConfig};

use common::citations::{FromMap, registry_with};
use common::stdlib::{assert_only_unchecked_output, diagnostic_lines, identifier_and_data, identifiers, run_workflow};

/// A work cited before the command, the command, and a work cited after it.
const AROUND: &str = "Alpha \\cite{a}.\n\n\\printbibliography\n\nBeta \\cite{b}.";

/// The standard package under `config` with the command on, and the entries
/// `a` (`Knuth, 1984`) and `b` (`Lamport, 1994`).
fn registry(config: CitationsConfig) -> Arc<FlmRegistry> {
    let config = StdlibConfig::new().citations(config.print_command(true));
    registry_with(config, vec![Arc::new(FromMap::of(&[("a", "Knuth, 1984"), ("b", "Lamport, 1994")]))])
}

/// The run of `workflow` over the one tree `text`.
fn run(registry: &Arc<FlmRegistry>, workflow: &str, text: &str) -> Run {
    run_workflow(registry, workflow, &[text], &Overrides::none())
}

/// Asserts that every text of `marks` is found in `out`, in this order.
#[track_caller]
fn in_order(out: &str, marks: &[&str]) {
    let found: Vec<usize> = marks.iter().map(|m| out.find(m).unwrap_or_else(|| panic!("{m} in {out}"))).collect();
    assert!(found.windows(2).all(|pair| pair[0] < pair[1]), "{marks:?} in {out}");
}

#[test]
fn the_list_is_written_at_the_command_with_the_works_cited_after_it() {
    let registry = registry(CitationsConfig::new());
    let page = run(&registry, html::WORKFLOW, AROUND);
    assert_only_unchecked_output(&page);
    let regions: &Regions = page.table(html::REGIONS).expect("declared").expect("written");
    let content = regions.get(CONTENT).expect("the content").text();
    in_order(&content, &["Alpha", "References", "Knuth, 1984", "Lamport, 1994", "Beta"]);
    assert!(regions.get(BIBLIOGRAPHY).is_none(), "{regions:?}");
    let printed = run(&registry, text::WORKFLOW, AROUND);
    assert_only_unchecked_output(&printed);
    let out = common::lowering::text(&printed);
    in_order(&out, &["Alpha", "References", "Knuth, 1984", "Lamport, 1994", "Beta"]);
    assert_eq!(out.matches("Lamport, 1994").count(), 1, "{out}");
    let rendered = common::latex_rendered::render(&registry, &[AROUND], &Overrides::none());
    let written = common::latex_rendered::document(&rendered);
    in_order(&written, &["Alpha", "\\begin{flmxBlock}[role=flm.citations.bibliography", "Lamport, 1994", "Beta"]);
    assert_eq!(written.matches("role=flm.citations.bibliography").count(), 1, "{written}");
}

#[test]
fn the_recomposed_latex_writes_no_list_at_the_command() {
    let run = run(&registry(CitationsConfig::new()), latex_recomposed::WORKFLOW, AROUND);
    assert_only_unchecked_output(&run);
    let written = common::latex::body(&run);
    assert!(!written.contains("References") && !written.contains("Knuth, 1984"), "{written}");
}

#[test]
fn citations_shown_in_place_show_nothing_at_the_command() {
    let registry = registry(CitationsConfig::new().placement(CitationPlacement::InPlace));
    let run = run(&registry, text::WORKFLOW, AROUND);
    assert_only_unchecked_output(&run);
    let out = common::lowering::text(&run);
    assert_eq!(out.matches("Knuth, 1984").count(), 1, "{out}");
    assert!(!out.contains("References"), "{out}");
}

#[test]
fn a_list_shown_a_second_time_is_an_error() {
    let text = "Alpha \\cite{a}.\n\n\\printbibliography\n\nMiddle.\n\n\\printbibliography\n\nBeta.";
    let run = run(&registry(CitationsConfig::new()), text::WORKFLOW, text);
    let reported: Vec<String> = run
        .diagnostics()
        .iter()
        .filter(|diagnostic| diagnostic.identifier() != common::stdlib::UNCHECKED_OUTPUT)
        .map(identifier_and_data)
        .collect();
    assert_eq!(
        reported,
        [r#"flm.pieces.shown-twice {"command":"printbibliography","piece":"flm.citations.bibliography","written":null}"#],
        "{}",
        diagnostic_lines(&run)
    );
    let out = common::lowering::text(&run);
    in_order(&out, &["Alpha", "Knuth, 1984", "Middle.", "Beta."]);
    assert_eq!(out.matches("Knuth, 1984").count(), 1, "{out}");
}

#[test]
fn with_the_setting_off_the_command_is_unknown() {
    let registry = registry_with(StdlibConfig::new(), Vec::new());
    let run = run(&registry, text::WORKFLOW, "Alpha.\n\n\\printbibliography\n\nBeta.");
    assert!(
        identifiers(&run).iter().any(|id| id == "core.specs.unresolvable-command"),
        "{}",
        diagnostic_lines(&run)
    );
}
