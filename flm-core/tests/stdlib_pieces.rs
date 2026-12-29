//! Pieces end to end over the text backend: what a feature declares to offer a
//! piece, which pieces a render places, and where the text output prints them.
//!
//! The tests build a registry from the standard features plus the test
//! feature of `common::pieces`. For each piece it is given, that feature
//! declares the piece's table (of type `Piece`), a document-scope builder
//! stage writing it, and the piece's declaration, contributed to the slot
//! `flm.pieces` as a peer. What the builder writes is fixed per piece: a value
//! parsed from a given source, a copy of the first document tree's content,
//! nothing at all.

mod common;

use std::sync::Arc;

use techy::error::Severity;

use flm_core::core::plan::{Overrides, Plan};
use flm_core::core::registry::FlmRegistry;
use flm_core::core::run::{Externals, Run, RunOptions};
use flm_core::model::options::OptionValues;
use flm_core::stdlib::backends::pieces::{self, PiecesRenderOptions};
use flm_core::stdlib::backends::text::{self, TEXT_OUTPUT};
use flm_core::stdlib::features::numbering::OutsideDocument;
use flm_core::stdlib::features::xnotes;
use flm_core::stdlib::features::blocks::Blocks;
use flm_core::stdlib::features::headings::{HeadingNumbering, HeadingsConfig};
use flm_core::stdlib::{StdlibConfig, check_feature};

use common::pieces::{Content, TestPiece, registry, registry_under};
use common::stdlib::reports;

// ---------------------------------------------------------------------------------------------
// running a document
// ---------------------------------------------------------------------------------------------

/// Overrides setting the pieces option.
fn with_options(options: PiecesRenderOptions) -> Overrides {
    Overrides { render_options: OptionValues::new().with(options), ..Overrides::none() }
}

/// The text plan under `overrides`.
fn text_plan(registry: &Arc<FlmRegistry>, overrides: &Overrides) -> Arc<Plan> {
    common::stdlib::plan(registry, text::WORKFLOW, overrides)
}

/// A text run of one tree per text under `overrides`, executed `options`'s way.
fn render_under(
    registry: &Arc<FlmRegistry>,
    texts: &[&str],
    overrides: &Overrides,
    options: &RunOptions,
) -> Run {
    let doc = common::pipeline::doc(registry, texts);
    let plan = text_plan(registry, overrides);
    common::pipeline::run_with(&doc, &plan, Externals::none(), options)
}

/// A sequential text run of one tree per text under `overrides`.
fn render(registry: &Arc<FlmRegistry>, texts: &[&str], overrides: &Overrides) -> Run {
    render_under(registry, texts, overrides, &RunOptions::sequential())
}

/// The printed text of a run.
fn printed(run: &Run) -> String {
    run.table(&TEXT_OUTPUT)
        .expect("the text output is declared")
        .expect("the text output was written")
        .text
        .clone()
}

/// The printed text of one tree per text under the given pieces, with the
/// default options.
fn print(pieces: Vec<TestPiece>, texts: &[&str]) -> String {
    let run = render(&registry(pieces), texts, &Overrides::none());
    assert!(!run.diagnostics().any_recorded(), "{}", run.diagnostics().render_all());
    printed(&run)
}

// ---------------------------------------------------------------------------------------------
// placing a piece
// ---------------------------------------------------------------------------------------------

#[test]
fn a_piece_on_by_default_is_printed_after_the_content() {
    let out = print(vec![TestPiece::after("notes", Content::Source("Some notes."))], &["Body."]);
    assert_eq!(out, "Body.\n\nSome notes.\n");
}

#[test]
fn an_excluded_piece_is_left_out_and_its_builder_is_not_scheduled() {
    let piece = TestPiece::after("notes", Content::Source("Some notes."));
    let registry = registry(vec![piece.clone()]);
    let placed = text_plan(&registry, &Overrides::none());
    assert!(placed.stage_names().iter().any(|stage| stage.as_str() == piece.builder()));
    let overrides = with_options(PiecesRenderOptions::default().exclude(piece.name()));
    let left_out = text_plan(&registry, &overrides);
    assert!(!left_out.stage_names().iter().any(|stage| stage.as_str() == piece.builder()));
    let run = render(&registry, &["Body."], &overrides);
    assert!(!run.diagnostics().any_recorded(), "{}", run.diagnostics().render_all());
    assert_eq!(printed(&run), "Body.\n");
}

#[test]
fn a_piece_off_by_default_is_placed_only_when_included() {
    let piece = TestPiece::after("toc", Content::Source("Contents.")).off();
    let registry = registry(vec![piece.clone()]);
    let plan = text_plan(&registry, &Overrides::none());
    assert!(!plan.stage_names().iter().any(|stage| stage.as_str() == piece.builder()));
    assert_eq!(printed(&render(&registry, &["Body."], &Overrides::none())), "Body.\n");
    let overrides = with_options(PiecesRenderOptions::default().include(piece.name()));
    assert_eq!(printed(&render(&registry, &["Body."], &overrides)), "Body.\n\nContents.\n");
}

#[test]
fn a_piece_holding_no_content_places_nothing_and_reports_nothing() {
    let out = print(vec![TestPiece::after("notes", Content::Nothing)], &["Body."]);
    assert_eq!(out, "Body.\n");
}

#[test]
fn a_piece_whose_value_is_empty_places_nothing_and_reports_nothing() {
    let out = print(vec![TestPiece::after("notes", Content::Source(""))], &["Body."]);
    assert_eq!(out, "Body.\n");
}

#[test]
fn a_piece_placed_before_the_content_prints_before_the_trees() {
    let out = print(
        vec![TestPiece::before("title", Content::Source("A title."))],
        &["First tree.", "Second tree."],
    );
    assert_eq!(out, "A title.\n\nFirst tree.\n\nSecond tree.\n");
}

#[test]
fn two_pieces_print_in_the_order_they_were_declared() {
    let out = print(
        vec![
            TestPiece::after("second", Content::Source("Declared first.")),
            TestPiece::after("first", Content::Source("Declared second.")),
            TestPiece::before("head", Content::Source("Before.")),
        ],
        &["Body."],
    );
    assert_eq!(out, "Before.\n\nBody.\n\nDeclared first.\n\nDeclared second.\n");
}

// ---------------------------------------------------------------------------------------------
// what a piece's value may hold
// ---------------------------------------------------------------------------------------------

#[test]
fn a_reference_inside_a_piece_resolves_to_a_label_of_the_document() {
    let document = "\\section{Intro}\\label{sec:a}\n\nSee \\ref{sec:a}.";
    let body = print(Vec::new(), &[document]);
    let with_piece =
        print(vec![TestPiece::after("notes", Content::Source("Also \\ref{sec:a}."))], &[document]);
    let shown = body.lines().last().expect("a last line").trim_start_matches("See ");
    assert_eq!(with_piece, format!("{body}\nAlso {shown}\n"));
}

#[test]
fn a_piece_stating_a_labeled_point_is_refused_and_the_run_goes_on() {
    let registry = registry(vec![TestPiece::after(
        "notes",
        Content::Source("\\section{Inside}\\label{sec:inside}"),
    )]);
    let run = render(&registry, &["Body."], &Overrides::none());
    assert!(
        reports(&run).contains(&("flm.pieces.lowering-failed".to_string(), Severity::Error)),
        "{}",
        run.diagnostics().render_all()
    );
    assert_eq!(printed(&run), "Body.\n");
}

#[test]
fn a_piece_holding_another_features_elements_is_lowered_by_that_features_rules() {
    let out = print(
        vec![TestPiece::after(
            "paragraphs",
            Content::Source("First paragraph.\n\nSecond \\emph{one}, \\textbf{bold}."),
        )],
        &["Body."],
    );
    assert_eq!(out, "Body.\n\nFirst paragraph.\n\nSecond one, bold.\n");
}

/// For a piece holding `source`: the text the run prints, and each
/// diagnostic, in the order reported, with its identifier, its severity and
/// the reference kind it names (for `flm.numbering.outside-document`; empty
/// for any other).
fn print_piece(source: &'static str) -> (String, Vec<(String, Severity, String)>) {
    let registry = registry(vec![TestPiece::after("value", Content::Source(source))]);
    let run = render(&registry, &["Body."], &Overrides::none());
    let reported = run
        .diagnostics()
        .iter()
        .map(|d| {
            let kind = d
                .data()
                .downcast_ref::<OutsideDocument>()
                .map(|condition| condition.kind.clone())
                .unwrap_or_default();
            (d.identifier().to_string(), d.severity(), kind)
        })
        .collect();
    (printed(&run), reported)
}

/// A numbered point of the reference kind `kind` outside the document, as
/// [`print_piece`] lists it.
fn outside(kind: &str) -> (String, Severity, String) {
    ("flm.numbering.outside-document".to_string(), Severity::Error, kind.to_string())
}

#[test]
fn a_bulleted_list_inside_a_piece_has_no_anchors_and_is_not_reported() {
    // A list item is a reference point. A point inside a value has no
    // anchor, since nothing can link to it, and nothing reports it: the items
    // print without a diagnostic. (Content of the document shown in a piece —
    // an xnote's in its list — is pointed at rather than copied, and finds its
    // entries.)
    let (out, reported) =
        print_piece("\\begin{itemize}\\item One\\item Two\\end{itemize}");
    assert_eq!(out, "Body.\n\n• One\n\n• Two\n");
    assert!(reported.is_empty(), "{reported:?}");
}

#[test]
fn a_heading_that_is_not_numbered_inside_a_piece_is_written_without_a_diagnostic() {
    // A heading is a reference point: inside a value it has no anchor, and
    // nothing reports it. The heading is written as in the content.
    for source in ["\\paragraph{Heading} Text.", "\\paragraph*{Heading} Text."] {
        let (out, reported) = print_piece(source);
        assert!(out.contains("Heading"), "{source}: {out}");
        assert!(reported.is_empty(), "{source}: {reported:?}");
    }
}

#[test]
fn a_numbered_list_inside_a_piece_has_no_numbers_and_reports_each_item() {
    // As above, and the counters table holds no number for the value's items,
    // which copy no item of the document: the items print unnumbered, and
    // each is reported once.
    let (out, reported) =
        print_piece("\\begin{enumerate}\\item One\\item Two\\end{enumerate}");
    assert_eq!(out, "Body.\n\nOne\n\nTwo\n");
    assert_eq!(reported, [outside("item"), outside("item")]);
}

#[test]
fn a_numbered_equation_inside_a_piece_has_no_number_and_is_reported() {
    let (out, reported) = print_piece("\\begin{equation}x = 1\\end{equation}");
    assert!(!out.contains("(1)"), "{out}");
    assert_eq!(reported, [outside("equation")]);
    // The starred form is not numbered: written without a report.
    let (_, reported) = print_piece("\\begin{equation*}x = 1\\end{equation*}");
    assert!(reported.is_empty(), "{reported:?}");
}

#[test]
fn a_theorem_of_a_numbered_kind_inside_a_piece_has_no_number_and_is_reported() {
    let (out, reported) = print_piece("\\begin{theorem}A statement.\\end{theorem}");
    assert!(out.contains("Theorem"), "{out}");
    assert!(!out.contains("Theorem 1"), "{out}");
    assert_eq!(reported, [outside("theorem")]);
}

#[test]
fn a_numbered_heading_inside_a_piece_has_no_number_and_is_reported_once() {
    // Under a configuration that numbers every heading. The heading's number
    // is asked for once, though the rule writes it in three places.
    let config = StdlibConfig::new().headings(HeadingsConfig::new().numbering(HeadingNumbering::AllNumbered));
    let registry = registry_under(config, vec![TestPiece::after("notes", Content::Source("\\section{Inside} Text."))]);
    let run = render(&registry, &["\\section{Body} Text."], &Overrides::none());
    assert_eq!(reports(&run), [("flm.numbering.outside-document".to_string(), Severity::Error)]);
    let out = printed(&run);
    assert!(out.contains("1 Body") || out.contains("1. Body"), "{out}");
    assert!(!out.contains("2 Inside") && !out.contains("1 Inside"), "{out}");
}

#[test]
fn the_conditions_of_a_number_and_of_a_note_inside_a_piece_name_what_the_author_wrote() {
    let registry = registry(vec![TestPiece::after(
        "notes",
        Content::Source("A\\footnote{f}.\n\n\\begin{equation}x\\end{equation}"),
    )]);
    let run = render(&registry, &["Body."], &Overrides::none());
    assert_eq!(
        reports(&run),
        [
            ("flm.xnotes.outside-document".to_string(), Severity::Error),
            ("flm.numbering.outside-document".to_string(), Severity::Error),
        ]
    );
    let note = run.diagnostics().iter().find_map(|d| d.data().downcast_ref::<xnotes::OutsideDocument>());
    assert_eq!(note.map(|condition| condition.name.as_str()), Some("\\footnote"));
    let number = run.diagnostics().iter().find_map(|d| d.data().downcast_ref::<OutsideDocument>());
    assert_eq!(number.map(|condition| condition.kind.as_str()), Some("equation"));
}

#[test]
fn a_copy_of_the_document_shows_the_numbers_of_what_it_copies() {
    // A value copying the document's content finds each numbered point of
    // the document at its place: its equation and its list items show the
    // document's numbers, and nothing is reported.
    let document = "\\begin{equation}x = 1\\end{equation}\n\n\\begin{enumerate}\\item One\\end{enumerate}";
    let body = print(Vec::new(), &[document]);
    assert!(body.contains("(1)"), "{body}");
    let out = print(vec![TestPiece::after("again", Content::CopyOfFirstTree)], &[document]);
    assert_eq!(out, format!("{body}\n{body}"));
}

#[test]
fn a_piece_placing_a_tree_prints_nothing_there_and_is_reported() {
    // `\tpplace` stages a node placing the first tree; inside a piece it
    // places nothing, and the tree is printed where it stands, once.
    let registry = registry(vec![TestPiece::after("notes", Content::Source("Before.\n\n\\tpplace"))]);
    let run = render(&registry, &["Body."], &Overrides::none());
    assert_eq!(reports(&run), [("flm.text.piece-placement".to_string(), Severity::Error)]);
    assert_eq!(printed(&run), "Body.\n\nBefore.\n");
}

#[test]
fn a_piece_copied_from_the_document_prints_the_copy() {
    let out = print(vec![TestPiece::before("again", Content::CopyOfFirstTree)], &["Body."]);
    assert_eq!(out, "Body.\n\nBody.\n");
}

// ---------------------------------------------------------------------------------------------
// the option, the registry, the execution
// ---------------------------------------------------------------------------------------------

#[test]
fn a_name_in_the_option_no_feature_declares_is_a_warning_and_ignored() {
    let registry = registry(vec![TestPiece::after("notes", Content::Source("Notes."))]);
    let overrides = with_options(PiecesRenderOptions::default().include("tp.nothing"));
    let run = render(&registry, &["Body."], &overrides);
    assert_eq!(reports(&run), [("flm.pieces.unknown-piece".to_string(), Severity::Warning)]);
    assert_eq!(printed(&run), "Body.\n\nNotes.\n");
}

#[test]
fn a_registry_with_a_backend_and_without_the_pieces_feature_fails_every_plan() {
    let registry = common::stdlib::registry_over(vec![
        flm_core::stdlib::backends::lowering::feature(),
        text::feature(),
        flm_core::stdlib::backends::html::feature(),
        Arc::new(Blocks::default()),
        check_feature(),
    ]);
    // Every registered stage is asked what it needs whatever the plan
    // schedules, so the check workflow fails as the two backends' do.
    for workflow in
        [text::WORKFLOW, flm_core::stdlib::backends::html::WORKFLOW, flm_core::stdlib::CHECK_WORKFLOW]
    {
        let error = common::stdlib::try_plan(&registry, workflow, &Overrides::none())
            .expect_err("the plan must fail without the pieces feature");
        assert!(
            matches!(&error, flm_core::core::plan::PlanError::NeedsUndeclared { kind: "option type", name, .. }
                if name.as_str() == "PiecesRenderOptions"),
            "{workflow}: {error:?}"
        );
    }
}

#[test]
fn the_check_workflow_schedules_no_pieces_stage_and_no_builder() {
    let piece = TestPiece::after("notes", Content::Source("Notes."));
    let registry = registry(vec![piece.clone()]);
    let plan = common::stdlib::plan(&registry, flm_core::stdlib::CHECK_WORKFLOW, &Overrides::none());
    for stage in plan.stage_names() {
        assert!(!stage.as_str().ends_with(".pieces"), "{stage}");
        assert_ne!(stage.as_str(), piece.builder());
    }
}

#[test]
fn the_parallel_and_the_sequential_runs_print_the_same_bytes_with_pieces() {
    let registry = registry(vec![
        TestPiece::before("head", Content::Source("Before \\ref{sec:a}.")),
        TestPiece::after("notes", Content::Source("After.\n\nAnd \\emph{more}.")),
        TestPiece::after("again", Content::CopyOfFirstTree),
    ]);
    // The first tree, which one piece copies, states no labeled point.
    let texts = ["One.", "\\section{A}\\label{sec:a}\n\nTwo \\ref{sec:a}.", "Three."];
    let sequential = render_under(&registry, &texts, &Overrides::none(), &RunOptions::sequential());
    let parallel = render_under(&registry, &texts, &Overrides::none(), &RunOptions::new());
    assert_eq!(printed(&sequential), printed(&parallel));
    // Every table the run computed, the lowered pieces among them, and every
    // diagnostic.
    let expected = common::spine::snapshot(&sequential);
    assert_eq!(common::spine::snapshot(&parallel), expected);
    assert!(expected.contains("flm.lowered.text.pieces = "), "{expected}");
    assert!(!sequential.diagnostics().any_recorded(), "{}", sequential.diagnostics().render_all());
}

#[test]
fn a_registry_declaring_no_piece_prints_what_it_printed_before() {
    let texts = ["\\section{A}\\label{sec:a}\n\nOne \\ref{sec:a}.", "Two."];
    // The standard package without the three features declaring pieces.
    let without = common::stdlib::registry_over(
        common::stdlib::package_features_but(StdlibConfig::new(), "xnotes")
            .into_iter()
            .filter(|feature| !["citations", "metadata"].contains(&feature.info().name.as_str()))
            .collect(),
    );
    let run = render(&without, &texts, &Overrides::none());
    let with = render(&registry(Vec::new()), &texts, &Overrides::none());
    assert_eq!(printed(&run), printed(&with));
    assert!(pieces::selected_pieces(&without, &PiecesRenderOptions::default(), &"text".into(), false).is_empty());
    // The standard package itself declares the list of footnotes, the
    // bibliography and the pieces of the metadata, which a document holding
    // no footnote, no citation and no metadata leaves empty: nothing is placed.
    let standard = render(&common::stdlib::registry(StdlibConfig::new()), &texts, &Overrides::none());
    assert_eq!(printed(&standard), printed(&with));
}
