//! The `floats` feature on the recomposed LaTeX
//! (`flm_core::stdlib::features::floats::latex`): the hook environment
//! `\begin{flmFloat}{<type>}{<case>}` with its four cases, the caption and
//! the labels, an unnumbered float's labels showing its caption, each used
//! type's reference type for `zref-clever`, the definition piece and the
//! `caption` package it requests (test 18); a footnote and a reference
//! inside a caption (test 19, the LaTeX half); the defaults of the hooks
//! that the render options `float_placement` and `float_preamble` set, and
//! the form without the hook (`float_hook` off), each with an empty
//! placement too, and with content beginning with `[`; and the starred
//! environment of a float shown wider than `float_starred_past_width`, in
//! both forms. The goldens are compiled under
//! both engines by `tests/latex_compile.rs`; `floats-configured.tex`, whose
//! environment the author defines, by its own test there.

mod common;

use std::sync::Arc;

use flm_core::core::plan::Overrides;
use flm_core::model::options::OptionValues;
use flm_core::core::registry::FlmRegistry;
use flm_core::core::run::Run;
use flm_core::stdlib::StdlibConfig;
use flm_core::stdlib::backends::latex::{packages, preamble};
use flm_core::stdlib::backends::latex_recomposed::{
    self, FloatPlacement, LatexRecomposedRenderOptions, LatexText,
};
use flm_core::stdlib::backends::pres::PhysicalLength;
use flm_core::stdlib::features::floats::latex::{FloatCase, PIECE, definition_piece};
use flm_core::stdlib::features::floats::{FloatNumbering, FloatType, FloatsConfig};
use flm_core::stdlib::features::numbering::{PluralWords, PrefixWords};

use common::stdlib::{UNCHECKED_OUTPUT, identifiers, identifiers_but_unknown_size};

/// The standard package under its default configuration.
fn std() -> Arc<FlmRegistry> {
    common::stdlib::registry(StdlibConfig::new())
}

/// The run of the recomposed LaTeX of `registry` over `document`.
fn run(registry: &Arc<FlmRegistry>, document: &str) -> Run {
    run_with(registry, document, &Overrides::none())
}

/// The run of the recomposed LaTeX of `registry` over `document`, under
/// `overrides`.
fn run_with(registry: &Arc<FlmRegistry>, document: &str, overrides: &Overrides) -> Run {
    common::stdlib::run_workflow(registry, latex_recomposed::WORKFLOW, &[document], overrides)
}

/// A render request with the backend's options `options`.
fn with_options(options: LatexRecomposedRenderOptions) -> Overrides {
    Overrides { render_options: OptionValues::new().with(options), ..Overrides::none() }
}

/// The backend's options with `float_hook` off.
fn without_hook() -> LatexRecomposedRenderOptions {
    LatexRecomposedRenderOptions { float_hook: false, ..LatexRecomposedRenderOptions::default() }
}

/// The backend's options with an empty `float_placement`, the others as in
/// `options`.
fn empty_placement(options: LatexRecomposedRenderOptions) -> LatexRecomposedRenderOptions {
    LatexRecomposedRenderOptions { float_placement: FloatPlacement::new("").unwrap(), ..options }
}

/// The recomposed LaTeX and the style file of `document` under `registry`;
/// the run must report nothing but the Warning of its unchecked formulas,
/// and the text run nothing, so that the document is one FLM accepts on
/// every output (the Warnings of images of unknown size aside).
fn written(registry: &Arc<FlmRegistry>, document: &str) -> (String, String, Run) {
    written_with(registry, document, &Overrides::none())
}

/// What [`written`] returns, the recomposed LaTeX run under `overrides`.
fn written_with(registry: &Arc<FlmRegistry>, document: &str, overrides: &Overrides) -> (String, String, Run) {
    let text = common::stdlib::run_workflow(
        registry,
        flm_core::stdlib::backends::text::WORKFLOW,
        &[document],
        &Overrides::none(),
    );
    assert_eq!(identifiers_but_unknown_size(&text), Vec::<String>::new(), "{}", text.diagnostics().render_all());
    let run = run_with(registry, document, overrides);
    assert_eq!(identifiers_but_unknown_size(&run), [UNCHECKED_OUTPUT], "{}", run.diagnostics().render_all());
    let output = common::latex::output(&run);
    let style = common::latex::style(&run).0;
    (output, style, run)
}

/// The four cases, each holding an image and a label, and references to the
/// numbered ones and to the captioned unnumbered one.
const CASES: &str = "\\begin{figure}\\includegraphics{figures/a.png}\\caption{A photo}\\label{figure:a}\\end{figure}\n\n\
                     \\begin{figure}\\label{figure:b}\\includegraphics{figures/b.png}\\end{figure}\n\n\
                     \\begin{figure}\\nonumber\\includegraphics{figures/c.png}\\caption[alt=Photo C]{A photo of \\emph{C}}\\label{figure:c}\\end{figure}\n\n\
                     \\begin{figure}\\includegraphics{figures/d.png}\\end{figure}\n\n\
                     See \\ref{figure:a}, \\ref{figure:b} and \\ref{figure:c}. \\ref[S]{figure:a} is a photo.\n";

#[test]
fn the_four_cases_are_written_through_the_hook_environment() {
    let (output, style, run) = written(&std(), CASES);
    for expected in [
        "\\begin{flmFloat}{figure}{NumCap}\\flmIncludeGraphics{figures/a.png}\\caption{A photo}\\flmLabels{\\label{ref1}}\\end{flmFloat}",
        "\\begin{flmFloat}{figure}{NumOnly}\\flmIncludeGraphics{figures/b.png}\\caption{}\\flmLabels{\\label{ref2}}\\end{flmFloat}",
        "\\begin{flmFloat}{figure}{CapOnly}\\flmIncludeGraphics{figures/c.png}\\caption{A photo of \\emph{C}}\\phantomsection\\flmLabelsWithDisplayText{Photo C}{\\flmLabels{\\label{ref3}}}\\end{flmFloat}",
        "\\begin{flmFloat}{figure}{Bare}\\flmIncludeGraphics{figures/d.png}\\end{flmFloat}",
    ] {
        assert!(output.contains(expected), "{expected}\n{output}");
    }
    // `\nonumber` itself is never written.
    assert!(!output.contains("nonumber"), "{output}");
    // The piece, the `caption` package, the display-text hook and its type.
    for id in [PIECE, preamble::LABEL_DISPLAY_TEXT, preamble::ZREF_CLEVER_TYPE] {
        assert!(style.contains(&format!("% {id}\n")), "{id}: {style}");
    }
    for package in ["caption", "zref-clever", "hyperref"] {
        assert!(style.contains(&format!("{{{package}}}")), "{package}: {style}");
    }
    // The type's words for `zref-clever`, declared once, without the tie: the
    // capital variant for the capitalized keys, which `S` and `capital`
    // print, the base words for the lowercase ones, which a reference prints
    // by default.
    let setup = "\\ifcsname flm@float@reftype@figure\\endcsname\\else\
                 \\zcRefTypeSetup{figure}{Name-sg={Figure},name-sg={Fig.},Name-pl={Figures},name-pl={Figs.}}\
                 \\def\\flm@float@reftype@figure{}\\fi";
    assert_eq!(style.matches("\\zcRefTypeSetup{figure}").count(), 1, "{style}");
    assert!(style.contains(setup), "{style}");
    common::latex::assert_golden("floats-cases.tex", &run);
}

#[test]
fn an_unnumbered_float_with_no_alternative_text_shows_its_caption_and_a_bare_one_its_labels_plainly() {
    let (output, _, _) = written(
        &std(),
        "\\begin{figure}\\nonumber\\includegraphics{c.png}\\caption{A photo}\\label{figure:c}\\end{figure}\n\n\
         \\begin{figure}\\nonumber\\includegraphics{d.png}\\label{figure:d}\\end{figure}\n\n\\ref{figure:c}",
    );
    assert!(output.contains("\\caption{A photo}\\phantomsection\\flmLabelsWithDisplayText{A photo}{\\flmLabels{\\label{ref1}}}"), "{output}");
    assert!(output.contains("\\flmIncludeGraphics{d.png}\\flmLabels{\\label{ref2}}\\end{flmFloat}"), "{output}");
}

#[test]
fn the_piece_defines_the_environment_and_its_customization_points() {
    let piece = definition_piece();
    assert_eq!(piece.requires.iter().map(|id| id.as_str()).collect::<Vec<_>>(), [packages::CAPTION]);
    for case in FloatCase::ALL {
        let name = case.as_str();
        assert!(piece.content.contains(&format!("\\ProvideDocumentCommand\\flmFloatSetUseConfig{name}{{m m}}")), "{name}");
    }
    assert!(piece.content.contains("\\ProvideDocumentEnvironment{flmFloat}{m m}"));
}

/// The declaration of the defaults of the hooks that the render options set,
/// for the placement `placement` and the preamble `preamble`.
fn defaults_declaration(placement: &str, preamble: &str) -> String {
    let mut line = String::from("\\ifcsname flm@float@defaults\\endcsname\\else");
    for case in FloatCase::ALL {
        line.push_str(&format!("\\providecommand\\flmFloatPlacementArgs{}{{{placement}}}", case.as_str()));
    }
    line.push_str(&format!("\\providecommand\\flmFloatPreamble{{{preamble}}}\\def\\flm@float@defaults{{}}\\fi\n"));
    line
}

#[test]
fn the_hook_form_declares_the_placement_and_the_preamble_of_the_options_once() {
    let (output, style, _) = written(&std(), CASES);
    assert_eq!(style.matches("flm@float@defaults\\endcsname").count(), 1, "{style}");
    assert!(style.contains(&defaults_declaration("[tbph]", "\\centering")), "{style}");
    // Other values change the declaration and nothing in the body.
    let options = LatexRecomposedRenderOptions {
        float_placement: FloatPlacement::new("!ht").unwrap(),
        float_preamble: LatexText::new("\\raggedright\\small").unwrap(),
        ..LatexRecomposedRenderOptions::default()
    };
    let (set_output, set_style, _) = written_with(&std(), CASES, &with_options(options));
    assert_eq!(set_output, output);
    assert!(set_style.contains(&defaults_declaration("[!ht]", "\\raggedright\\small")), "{set_style}");
}

#[test]
fn an_empty_placement_declares_empty_placement_hooks() {
    let (_, style, run) = written_with(&std(), CASES, &with_options(empty_placement(LatexRecomposedRenderOptions::default())));
    assert!(style.contains(&defaults_declaration("", "\\centering")), "{style}");
    common::latex::assert_golden("floats-empty-placement.tex", &run);
}

#[test]
fn without_the_hook_a_float_is_written_in_the_float_environment_of_its_type() {
    let (output, style, run) = written_with(&std(), CASES, &with_options(without_hook()));
    for expected in [
        "\\begin{figure}[tbph]\n\\centering\n\\flmIncludeGraphics{figures/a.png}\\caption{A photo}\\flmLabels{\\label{ref1}}\\end{figure}",
        "\\begin{figure}[tbph]\n\\centering\n\\flmIncludeGraphics{figures/b.png}\\caption{}\\flmLabels{\\label{ref2}}\\end{figure}",
        "\\begin{figure}[tbph]\n\\centering\n\\flmIncludeGraphics{figures/c.png}\\caption*{A photo of \\emph{C}}\\phantomsection\\flmLabelsWithDisplayText{Photo C}{\\flmLabels{\\label{ref3}}}\\end{figure}",
        "\\begin{figure}[tbph]\n\\centering\n\\flmIncludeGraphics{figures/d.png}\\end{figure}",
    ] {
        assert!(output.contains(expected), "{expected}\n{output}");
    }
    assert!(!output.contains("flmFloat"), "{output}");
    // No piece, no defaults of its hooks; `caption` for `\caption*`; the
    // type's reference type as with the hook.
    assert!(!style.contains(&format!("% {PIECE}\n")), "{style}");
    assert!(!style.contains("flm@float@defaults"), "{style}");
    assert!(style.contains("{caption}"), "{style}");
    assert_eq!(style.matches("\\zcRefTypeSetup{figure}").count(), 1, "{style}");
    common::latex::assert_golden("floats-no-hook.tex", &run);
}

#[test]
fn without_the_hook_the_caption_package_is_requested_only_for_an_unnumbered_caption() {
    let document = "\\begin{figure}\\includegraphics{a.png}\\caption{A photo}\\label{figure:a}\\end{figure}\n\n\
                    \\begin{figure}\\includegraphics{d.png}\\end{figure}\n";
    let (_, style, _) = written_with(&std(), document, &with_options(without_hook()));
    assert!(!style.contains("{caption}"), "{style}");
}

#[test]
fn without_the_hook_an_empty_placement_and_an_empty_preamble_write_only_relax() {
    let options = nothing_before_the_content(without_hook());
    let (output, _, run) = written_with(&std(), CASES, &with_options(options));
    assert!(
        output.contains("\\begin{figure}\\relax\\flmIncludeGraphics{figures/a.png}\\caption{A photo}\\flmLabels{\\label{ref1}}\\end{figure}"),
        "{output}"
    );
    common::latex::assert_golden("floats-no-hook-empty-placement.tex", &run);
}

/// Tables, whose content may be any text, beginning with `[`: numbered (a
/// label), unnumbered with a caption, and bare; then a reference to the
/// numbered one.
const BRACKETED: &str = "\\begin{table}[A] opens the numbered table.\\caption{Numbered}\\label{table:a}\\end{table}\n\n\
                         \\begin{table}[B] opens the captioned table.\\caption{Unnumbered}\\end{table}\n\n\
                         \\begin{table}[C] opens the bare table.\\end{table}\n\n\
                         See \\ref{table:a}.\n";

/// The standard package with tables that accept any content.
fn any_table() -> Arc<FlmRegistry> {
    common::stdlib::registry(StdlibConfig::new().floats(FloatsConfig::new().float_type(FloatType::table().handlers(["any"]))))
}

/// The backend's options with an empty `float_placement` and an empty
/// `float_preamble`, the others as in `options`.
fn nothing_before_the_content(options: LatexRecomposedRenderOptions) -> LatexRecomposedRenderOptions {
    LatexRecomposedRenderOptions { float_preamble: LatexText::default(), ..empty_placement(options) }
}

#[test]
fn content_beginning_with_a_bracket_is_not_read_as_the_placement() {
    // Without the hook, `\relax` stands between the environment and the
    // content.
    let options = nothing_before_the_content(without_hook());
    let (output, _, run) = written_with(&any_table(), BRACKETED, &with_options(options));
    for expected in [
        "\\begin{table}\\relax[A] opens the numbered table.\\caption{Numbered}",
        "\\begin{table}\\relax[B] opens the captioned table.\\caption*{Unnumbered}",
        "\\begin{table}\\relax[C] opens the bare table.\\end{table}",
    ] {
        assert!(output.contains(expected), "{expected}\n{output}");
    }
    common::latex::assert_golden("floats-no-hook-bracketed-content.tex", &run);
    // With the hook, the environment `flmFloat` stands between them.
    let options = nothing_before_the_content(LatexRecomposedRenderOptions::default());
    let (output, style, run) = written_with(&any_table(), BRACKETED, &with_options(options));
    assert!(output.contains("\\begin{flmFloat}{table}{NumCap}[A] opens the numbered table."), "{output}");
    assert!(output.contains("\\begin{flmFloat}{table}{CapOnly}[B] opens the captioned table."), "{output}");
    assert!(output.contains("\\begin{flmFloat}{table}{Bare}[C] opens the bare table."), "{output}");
    assert!(style.contains(&defaults_declaration("", "")), "{style}");
    common::latex::assert_golden("floats-bracketed-content.tex", &run);
}

#[test]
fn without_the_hook_and_without_label_hooks_the_labels_are_bare() {
    let options = LatexRecomposedRenderOptions { label_hooks: false, ..without_hook() };
    let (output, _, _) = written_with(&std(), CASES, &with_options(options));
    assert!(output.contains("\\caption*{A photo of \\emph{C}}\\phantomsection\\label{ref3}\\end{figure}"), "{output}");
    assert!(output.contains("\\caption{A photo}\\label{ref1}\\end{figure}"), "{output}");
}

/// Floats whose images are shown at a width the author gives: wider than
/// 10cm, numbered (12cm), unnumbered with a caption (300pt, about 10.6cm) and
/// bare (12cm); exactly 10cm; and of unknown width; then references to the
/// labeled ones.
const SIZED: &str = "\\begin{figure}\\includegraphics[width=12cm]{figures/wide-a.png}\\caption{A wide photo}\\label{figure:a}\\end{figure}\n\n\
                     \\begin{figure}\\nonumber\\includegraphics[width=300pt]{figures/wide-c.png}\\caption{A wide photo of \\emph{C}}\\label{figure:c}\\end{figure}\n\n\
                     \\begin{figure}\\includegraphics[width=12cm]{figures/wide-d.png}\\end{figure}\n\n\
                     \\begin{figure}\\includegraphics[width=10cm]{figures/even.png}\\caption{A photo of the width}\\label{figure:e}\\end{figure}\n\n\
                     \\begin{figure}\\includegraphics{figures/unknown.png}\\caption{A photo of unknown width}\\end{figure}\n\n\
                     See \\ref{figure:a}, \\ref{figure:c} and \\ref{figure:e}.\n";

/// What [`written_with`] returns for a document whose images are given a
/// width, which draws one Warning per `width=` besides.
fn written_sized(document: &str, overrides: &Overrides) -> (String, String, Run) {
    let run = run_with(&std(), document, overrides);
    let reported: Vec<String> =
        identifiers_but_unknown_size(&run).into_iter().filter(|id| id != "flm.graphics.resized").collect();
    assert_eq!(reported, [UNCHECKED_OUTPUT], "{}", run.diagnostics().render_all());
    let output = common::latex::output(&run);
    let style = common::latex::style(&run).0;
    (output, style, run)
}

/// The backend's options `options` with `float_starred_past_width` at 10cm.
fn starred_past_10cm(options: LatexRecomposedRenderOptions) -> LatexRecomposedRenderOptions {
    LatexRecomposedRenderOptions { float_starred_past_width: PhysicalLength::parse("10cm").ok(), ..options }
}

#[test]
fn a_float_shown_wider_than_the_option_is_starred_through_the_hook() {
    let options = starred_past_10cm(LatexRecomposedRenderOptions::default());
    let (output, style, run) = written_sized(SIZED, &with_options(options));
    for expected in [
        "\\begin{flmFloat}{figure*}{NumCap}\\flmIncludeGraphics[width=12cm]{figures/wide-a.png}",
        "\\begin{flmFloat}{figure*}{CapOnly}\\flmIncludeGraphics[width=300bp]{figures/wide-c.png}",
        "\\begin{flmFloat}{figure*}{Bare}\\flmIncludeGraphics[width=12cm]{figures/wide-d.png}",
        // A width equal to the option's, and an unknown width: not starred.
        "\\begin{flmFloat}{figure}{NumCap}\\flmIncludeGraphics[width=10cm]{figures/even.png}",
        "\\begin{flmFloat}{figure}{CapOnly}\\flmIncludeGraphics{figures/unknown.png}",
    ] {
        assert!(output.contains(expected), "{expected}\n{output}");
    }
    // The reference type of the type, never of the starred environment.
    assert_eq!(style.matches("\\zcRefTypeSetup{figure}").count(), 1, "{style}");
    assert!(!style.contains("\\zcRefTypeSetup{figure*}"), "{style}");
    common::latex::assert_golden("floats-starred.tex", &run);
}

#[test]
fn a_float_shown_wider_than_the_option_is_starred_without_the_hook() {
    let options = starred_past_10cm(without_hook());
    let (output, style, run) = written_sized(SIZED, &with_options(options));
    for expected in [
        "\\begin{figure*}[tbph]\n\\centering\n\\flmIncludeGraphics[width=12cm]{figures/wide-a.png}\\caption{A wide photo}\\flmLabels{\\label{ref1}}\\end{figure*}",
        "\\begin{figure*}[tbph]\n\\centering\n\\flmIncludeGraphics[width=300bp]{figures/wide-c.png}\\caption*{A wide photo of \\emph{C}}",
        "\\begin{figure*}[tbph]\n\\centering\n\\flmIncludeGraphics[width=12cm]{figures/wide-d.png}\\end{figure*}",
        "\\begin{figure}[tbph]\n\\centering\n\\flmIncludeGraphics[width=10cm]{figures/even.png}",
        "\\begin{figure}[tbph]\n\\centering\n\\flmIncludeGraphics{figures/unknown.png}",
    ] {
        assert!(output.contains(expected), "{expected}\n{output}");
    }
    assert_eq!(style.matches("\\zcRefTypeSetup{figure}").count(), 1, "{style}");
    common::latex::assert_golden("floats-no-hook-starred.tex", &run);
}

#[test]
fn with_the_option_unset_no_float_is_starred() {
    let (output, _, _) = written_sized(SIZED, &Overrides::none());
    assert!(!output.contains("figure*"), "{output}");
    let (output, _, _) = written_sized(SIZED, &with_options(without_hook()));
    assert!(!output.contains("figure*"), "{output}");
}

#[test]
fn a_table_and_a_configured_type_declare_their_own_words() {
    let config = FloatsConfig::new()
        .float_type(FloatType::table().handlers(["any"]))
        .float_type(
            FloatType::new("diagram", ["any"])
                .numbering(FloatNumbering::AutoNumbered)
                .words(
                    PrefixWords::new("Diagram~", "Diagrams~")
                        .with_variant("lowercase", PluralWords::new("diagram~", "diagrams~"))
                        .with_variant("abbreviated", PluralWords::new("Diag.~", "Diags.~")),
                ),
        );
    let registry = common::stdlib::registry(StdlibConfig::new().floats(config));
    let (output, style, run) = written(
        &registry,
        "\\begin{table}T.\\caption{A table}\\label{table:t}\\end{table}\n\n\
         \\begin{diagram}Boxes.\\caption{Arrows}\\label{diagram:x}\\end{diagram}\n\n\
         \\begin{diagram}More boxes.\\end{diagram}\n\n\
         See \\ref{table:t} and \\ref[abbreviated]{diagram:x}.\n",
    );
    assert!(output.contains("\\begin{flmFloat}{table}{NumCap}T.\\caption{A table}"), "{output}");
    // Auto-numbered: the labeled diagram is numbered, the other one not.
    assert!(output.contains("\\begin{flmFloat}{diagram}{NumCap}Boxes."), "{output}");
    assert!(output.contains("\\begin{flmFloat}{diagram}{Bare}More boxes.\\end{flmFloat}"), "{output}");
    assert!(style.contains("\\zcRefTypeSetup{table}{Name-sg={Table},name-sg={Tab.},Name-pl={Tables},name-pl={Tabs.}}"), "{style}");
    assert!(style.contains(
        "\\zcRefTypeSetup{diagram}{Name-sg={Diagram},name-sg={diagram},Name-pl={Diagrams},name-pl={diagrams},\
         Name-sg-ab={Diag.},name-sg-ab={Diag.},Name-pl-ab={Diags.},name-pl-ab={Diags.}}"
    ), "{style}");
    assert_eq!(style.matches("\\zcRefTypeSetup{diagram}").count(), 1, "{style}");
    // No environment is declared for the configured type: the author's.
    assert!(!style.contains("environment{diagram}"), "{style}");
    assert!(!style.contains("DeclareFloatingEnvironment"), "{style}");
    common::latex::assert_golden("floats-configured.tex", &run);
}

#[test]
fn a_footnote_and_a_reference_inside_a_caption_are_written_in_the_caption() {
    // The caption holds a note, so the caption as shown again, the reference
    // kept and the note left out, is its optional argument, for the list of
    // figures.
    let (output, _, run) = written(
        &std(),
        "\\section{Results}\\label{sec:results}\n\n\
         \\begin{figure}\\includegraphics{figures/plot.png}\\caption{A plot\\footnote{Measured twice.} of \
         \\ref{sec:results}.}\\label{figure:plot}\\end{figure}\n\n\
         See \\ref{figure:plot}.\n",
    );
    assert!(
        output.contains(
            "\\caption[{A plot of \\flmRef{ref1}.}]{A plot\\flmXNfootnote{Measured twice.} of \\flmRef{ref1}.}\\flmLabels{\\label{ref2}}"
        ),
        "{output}"
    );
    common::latex::assert_golden("floats-caption-notes.tex", &run);
}

#[test]
fn the_recomposed_latex_reports_as_the_other_outputs_do() {
    let registry = std();
    for document in [
        "\\begin{figure}\\includegraphics{a.png}\\caption{B}\\caption{C}\\caption[x=1]{D}\\nonumber\\nonumber\\end{figure}",
        "\\begin{figure}Text.\\end{figure}",
        "\\begin{table}\\label{fig:x}\\includegraphics{t.png}\\end{table}",
    ] {
        let latex = run(&registry, document);
        let text = common::stdlib::run_workflow(
            &registry,
            flm_core::stdlib::backends::text::WORKFLOW,
            &[document],
            &Overrides::none(),
        );
        // The same reports, after the Warning of the recomposed LaTeX's
        // unchecked formulas.
        let expected = [vec![UNCHECKED_OUTPUT.to_string()], identifiers(&text)].concat();
        assert_eq!(identifiers(&latex), expected, "{document}");
    }
}

#[test]
fn hard_documents_neither_panic_nor_loop() {
    let registry = std();
    let mut nested = String::from("\\includegraphics{x.png}");
    for _ in 0..10 {
        nested = format!("\\begin{{figure}}{nested}\\caption{{c}}\\end{{figure}}");
    }
    for document in [
        nested.as_str(),
        "\\begin{figure}\\caption{}\\end{figure}",
        "\\begin{figure}\\end{figure}",
        "\\begin{itemize}\\item \\begin{figure}\\includegraphics{x.png}\\caption{C}\\end{figure}\\end{itemize}",
        "Text.\\footnote{\\begin{figure}\\includegraphics{x.png}\\caption{C}\\end{figure}}",
        "\\begin{figure}",
        "\\begin{figure}\\caption[alt=",
    ] {
        let _ = common::latex::body(&run(&registry, document));
    }
}
