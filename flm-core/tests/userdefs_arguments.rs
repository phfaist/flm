//! The argument layer of a user definition
//! (`flm_core::lang::rewrites::userdefs`): what an argument written empty
//! substitutes, how a default keyed by an argument's number reaches a named
//! argument, how a template reads a key-value argument and a comma-separated
//! argument, how it gives their entries to a command that reads a list, an
//! argument beside an environment's body, a specials taking arguments,
//! arguments written in running text that a template places in a formula, and
//! content regions that begin with an argument read in the other mode.

mod common;

use flm_core::core::plan::Overrides;
use flm_core::lang::mint::{ArgDef, ArgStdKind, KeyValsKey};
use flm_core::lang::rewrites::userdefs::{
    BadPlaceholder, Definition, PlaceholderProblem, UnwritablePlace, UnwritableValue,
};
use flm_core::stdlib::StdlibConfig;
use flm_core::stdlib::backends::{html, latex_rendered, text};
use flm_core::stdlib::features::headings::{HeadingNumbering, HeadingsConfig};
use flm_core::stdlib::features::userdefs::UserdefsConfig;

use techy::latexlike::Mode;

use common::stdlib::{registry, run_workflow};
use common::userdefs::{Setup, expanded, recomposed, setup_definitions};

fn with(definitions: Vec<Definition>) -> Setup {
    let setup = setup_definitions(definitions);
    assert!(setup.build_diagnostics.is_empty(), "{:?}", setup.build_diagnostics);
    setup
}

/// The text `input` expands to, the expansion reported clean.
fn text(setup: &Setup, input: &str) -> String {
    let (tree, diagnostics, _) = expanded(setup, input, 8);
    assert!(diagnostics.is_empty(), "{}", diagnostics.render_all());
    recomposed(&tree)
}

/// `\greet[greeting]{name}`, the greeting defaulting to `Salut`, the default
/// keyed by the argument's declared name.
fn greet_by_name() -> Definition {
    Definition::macro_("greet", vec![ArgDef::optional("greeting"), ArgDef::mandatory("name")])
        .text("[#{greeting}], [#2]!")
        .default("greeting", "Salut")
}

// --- a written argument, empty or not --------------------------------------------------------

// Ported from Python FLM's test/test_feature_substmacros.py::TestFeatureSubstMacros::test_with_arguments_3.
#[test]
fn an_argument_written_empty_substitutes_as_nothing_and_not_as_its_default() {
    let setup = with(vec![greet_by_name()]);
    assert_eq!(text(&setup, r"\greet[]{Albert}"), "[], [Albert]!");
}

#[test]
fn an_argument_left_out_substitutes_its_default() {
    let setup = with(vec![greet_by_name()]);
    assert_eq!(text(&setup, r"\greet{Albert}"), "[Salut], [Albert]!");
}

// Ported from Python FLM's test/test_feature_substmacros.py::TestFeatureSubstMacros::test_with_arguments_4.
#[test]
fn a_default_keyed_by_an_arguments_number_reaches_the_named_argument() {
    let setup = with(vec![
        Definition::macro_("greet", vec![ArgDef::optional("greeting"), ArgDef::mandatory("name")])
            .text("[#1], [#2]!")
            .default("1", "Salut"),
    ]);
    assert_eq!(text(&setup, r"\greet{Albert}"), "[Salut], [Albert]!");
    assert_eq!(text(&setup, r"\greet[]{Albert}"), "[], [Albert]!");
}

// --- a key-value argument and a comma-separated argument -------------------------------------

/// `\s[o]{keys}`, whose template is `template`: a key-value argument that accepts every key and
/// that a use can leave out, and a comma-separated argument.
fn entries(template: &str) -> Definition {
    let o = ArgStdKind::KeyVals { plain_form: false, keys: Vec::new(), additional_keys: true };
    let keys = ArgStdKind::CommaList { optional: false, chars: false };
    Definition::macro_("s", vec![ArgDef::named("o", o), ArgDef::named("keys", keys)]).text(template)
}

/// A key without `=` is true, a key that is not written has no value, and the last entry of a
/// key counts.
#[test]
fn a_path_reads_the_value_of_a_key() {
    let setup = with(vec![entries(r"<#{o.alt}>\IfBooleanTF{#{o.wide}}{wide}{narrow}")]);
    for (used, expected) in [
        (r"\s[alt={a, \emph{b}}, wide]{}", r"<a, \emph{b}>wide"),
        (r"\s[width=2]{}", "<>narrow"),
        (r"\s[wide, alt=a, alt=b]{}", "<b>wide"),
        (r"\s{}", "<>narrow"),
    ] {
        assert_eq!(text(&setup, used), expected, "{used}");
    }
}

/// A template reads the declared keys of an argument, and any key of an argument that accepts
/// additional keys. The whole argument is read in either case.
#[test]
fn a_template_that_reads_a_key_which_its_argument_does_not_accept_is_refused() {
    let refused = |template: &str, additional_keys: bool| {
        let list = |keys| ArgStdKind::KeyVals { plain_form: false, keys, additional_keys };
        let size = KeyValsKey::new("size").value(ArgDef::new(list(vec![KeyValsKey::new("width")])));
        let o = ArgDef::named("o", list(vec![KeyValsKey::new("alt"), size]));
        let setup = setup_definitions(vec![Definition::macro_("s", vec![o]).text(template)]);
        let problems = setup.build_diagnostics.iter().map(|found| {
            found.data().downcast_ref::<BadPlaceholder>().expect("a bad placeholder").reason.clone()
        });
        problems.collect::<Vec<_>>()
    };
    let invalid = |admitted: &[&str], step: &str| PlaceholderProblem::InvalidStep {
        name: "o".into(),
        admitted: admitted.iter().map(ToString::to_string).collect(),
        step: step.into(),
    };
    for (template, problems) in [
        ("#{o.alt}#{o.size.width}", vec![]),
        ("#{o}", vec![]),
        ("#{o.atl}", vec![invalid(&[], "atl")]),
        (r"\IfValueT{#{o.atl}}{x}", vec![invalid(&[], "atl")]),
        ("#{o.size.height}", vec![invalid(&["size"], "height")]),
    ] {
        assert_eq!(refused(template, false), problems, "{template}");
        assert_eq!(refused(template, true), [], "{template}");
    }
}

#[test]
fn a_loop_reads_the_items_of_a_comma_separated_argument() {
    let setup = with(vec![entries(r"(\Foreach{k}{#{keys}}[join={; }]{<#{k}>})")]);
    for (used, expected) in [
        (r"\s{a, \emph{b} ,,{c,d}}", r"(<a>; <\emph{b}>; <{c,d}>)"),
        (r"\s{}", "()"),
        (r"\s{ , }", "()"),
    ] {
        assert_eq!(text(&setup, used), expected, "{used}");
    }
}

/// The default value of an argument is the text that a use would write between the delimiters
/// of the argument.
#[test]
fn a_default_value_is_read_as_the_argument_that_it_stands_for() {
    let keys = vec![KeyValsKey::new("wide"), KeyValsKey::new("alt")];
    let o = ArgStdKind::KeyVals { plain_form: false, keys, additional_keys: false };
    let keys = ArgStdKind::CommaList { optional: true, chars: false };
    let args = vec![ArgDef::mandatory("x"), ArgDef::named("o", o), ArgDef::named("keys", keys)];
    let definition = Definition::macro_("s", args)
        .text(r"<#{o.alt}>\IfBooleanT{#{o.wide}}{wide}\Foreach{k}{#{keys}}{(#{k})}")
        .default("o", "wide, alt={#{x}, b}")
        .default("keys", r"#{x}1, {c}, #{o.alt}");
    let setup = with(vec![definition]);
    assert_eq!(text(&setup, r"\s{a}"), r"<a, b>wide(a1)({c})(a, b)");
    assert_eq!(text(&setup, r"\s{a}[alt=z][u]"), "<z>(u)");
    assert_eq!(text(&setup, r"\s{a}[][u]"), "<>(u)");
}

#[test]
fn a_whole_list_or_map_has_no_written_form() {
    let setup = with(vec![entries("[#{o}#{keys}]")]);
    let (tree, diagnostics, _) = expanded(&setup, r"\s[alt=a]{b}", 8);
    assert_eq!(recomposed(&tree), "[]");
    let conditions: Vec<_> =
        diagnostics.iter().filter_map(|found| found.data().downcast_ref::<UnwritableValue>()).collect();
    let unwritable =
        |placeholder, kind| UnwritableValue::new(r"\s", placeholder, kind, UnwritablePlace::Shown);
    assert_eq!(conditions, [&unwritable("#{o}", "map"), &unwritable("#{keys}", "list")]);
}

// --- a list placed in a list -----------------------------------------------------------------

/// `\each{keys}`, which shows each item of its comma-separated argument between parentheses.
fn each() -> Definition {
    let keys = ArgStdKind::CommaList { optional: false, chars: false };
    Definition::macro_("each", vec![ArgDef::named("keys", keys)]).text(r"\Foreach{k}{#{keys}}{(#{k})}")
}

/// `\s` gives its two lists to a command that reads a list: each output shows `used` as it shows
/// the use `written` of this command. An argument that a use leaves out gives no entry.
#[test]
fn a_list_placed_in_a_list_gives_its_entries() {
    let section = r"\section[numbered=false, #{o}]{T}";
    let item = r"\begin{enumerate}\item[#{o}] x\end{enumerate}";
    for (template, used, written) in [
        (r"\ref{#{keys}}", r"\s{sec:a, sec:b}", r"\ref{sec:a, sec:b}"),
        (r"\ref{#{keys}, sec:b}", r"\s{sec:b, sec:a}", r"\ref{sec:b, sec:a, sec:b}"),
        (r"\ref{sec:a, #{o}}", r"\s{}", r"\ref{sec:a}"),
        (section, r"\s[numbered=true]{}", r"\section[numbered=true]{T}"),
        (section, r"\s[toc=false]{}", r"\section[numbered=false, toc=false]{T}"),
        (section, r"\s[numbered]{}", r"\section[numbered]{T}"),
        (item, r"\s[tag={a, \emph{b}}]{}", r"\begin{enumerate}\item[tag={a, \emph{b}}] x\end{enumerate}"),
        (item, r"\s{}", r"\begin{enumerate}\item[] x\end{enumerate}"),
    ] {
        for workflow in OUTPUTS {
            let output = |source: &str| {
                let sections = r"\section{A}\label{sec:a}\section{B}\label{sec:b}";
                output(workflow, entries(template), &format!("{sections}\n\n{source}"))
            };
            assert_eq!(output(used), output(written), "{workflow}: {template}");
        }
    }
}

#[test]
fn a_list_passes_through_several_definitions_and_content_with_a_comma_is_one_entry() {
    let content = Definition::macro_("c", vec![ArgDef::mandatory("a")]).text(r"\each{#{a}}");
    let setup = with(vec![each(), entries(r"\each{z, #{keys}}"), content]);
    assert_eq!(text(&setup, r"\s{a, \emph{b}, {c,d}}"), r"(z)(a)(\emph{b})({c,d})");
    assert_eq!(text(&setup, r"\c{a,b}"), "(a,b)");
}

#[test]
fn a_map_in_a_comma_separated_argument_is_reported() {
    let setup = with(vec![each(), entries(r"\each{a, #{o}}")]);
    let (tree, diagnostics, _) = expanded(&setup, r"\s[alt=x]{}", 8);
    assert_eq!(recomposed(&tree), "(a)");
    let conditions: Vec<_> =
        diagnostics.iter().filter_map(|found| found.data().downcast_ref::<UnwritableValue>()).collect();
    assert_eq!(conditions, [&UnwritableValue::new(r"\s", "#{o}", "map", UnwritablePlace::CommaList)]);
}

// --- an argument beside an environment's body ------------------------------------------------

// Ported from Python FLM's test/test_feature_substmacros.py::TestFeatureSubstMacros::test_env_arg.
#[test]
fn an_environment_substitutes_an_argument_beside_its_body() {
    let setup = with(vec![
        Definition::environment("myenv", vec![ArgDef::mandatory("kind")])
            .text("[#1][[[#{body}]]]"),
    ]);
    assert_eq!(
        text(&setup, "Test \\begin{myenv}{ccc}Hello.\\end{myenv}"),
        "Test [ccc][[[Hello.]]]"
    );
}

// --- a specials taking arguments ---------------------------------------------------------------

// Ported from Python FLM's test/test_feature_substmacros.py::TestFeatureSubstMacros::test_specials_arg.
#[test]
fn a_specials_takes_arguments_and_their_defaults() {
    let setup = with(vec![
        Definition::specials("!", vec![ArgDef::optional("arg1"), ArgDef::mandatory("arg2")])
            .text("[exclamation mark, #{arg1}, #{arg2}]")
            .default("1", "|-|"),
    ]);
    assert_eq!(text(&setup, "Test!+ Hello."), "Test[exclamation mark, |-|, +] Hello.");
    assert_eq!(
        text(&setup, "Test![hi]{x} Hello."),
        "Test[exclamation mark, hi, x] Hello."
    );
}

// --- the mode of an argument and the mode of its place ---------------------------------------

/// The workflows whose outputs show the content of a document.
const OUTPUTS: [&str; 3] = [html::WORKFLOW, text::WORKFLOW, latex_rendered::WORKFLOW];

/// The output of `workflow` for the document `source`, in which `definition` is defined.
fn output(workflow: &str, definition: Definition, source: &str) -> String {
    let config = StdlibConfig::new()
        .headings(HeadingsConfig::new().numbering(HeadingNumbering::UpToDepth(1)))
        .userdefs(UserdefsConfig::new().definitions(vec![definition]));
    let run = run_workflow(&registry(config), workflow, &[source], &Overrides::none());
    assert!(!run.diagnostics().has_errors(), "{}", run.diagnostics().render_all());
    let table = match workflow {
        html::WORKFLOW => html::DOCUMENT,
        text::WORKFLOW => text::TEXT_DOCUMENT,
        _ => latex_rendered::DOCUMENT,
    };
    let output = run.table(table).unwrap().expect("the output");
    String::from_utf8(output.entry().unwrap().as_bytes().unwrap().to_vec()).unwrap()
}

/// Each output shows the formula as it shows the same formula written in the document.
#[test]
fn arguments_that_a_template_places_in_a_formula_are_written_in_it() {
    for (template, arguments, written) in [
        (r"\(#1#2\)", "{x}{y}", r"\(xy\)"),
        (r"\(\ensuremath{#1#2}\)", "{x}{y}", r"\(xy\)"),
        (r"\(\frac{#1#2}{2}\)", "{x}{y}", r"\(\frac{xy}{2}\)"),
        (r"\(x_{#1}\)", "{a  b}{}", r"\(x_{a  b}\)"),
    ] {
        for workflow in OUTPUTS {
            let output = |source: String| {
                let args = vec![ArgDef::mandatory("a"), ArgDef::mandatory("b")];
                output(workflow, Definition::macro_("pp", args).text(template), &source)
            };
            let placed = output(format!(r"see \pp{arguments}."));
            let expected = output(format!("see {written}."));
            assert_eq!(placed, expected, "{workflow}: {template}");
        }
    }
}

/// Each output shows `source`, in which a content region begins with `\pp{x}`, as it shows the
/// same source with `x` written there. `definition` defines `\pp`, which writes its argument.
fn assert_shown_as_written(definition: &Definition, source: &str) {
    for workflow in OUTPUTS {
        let placed = output(workflow, definition.clone(), source);
        let expected = output(workflow, definition.clone(), &source.replace(r"\pp{x}", "x"));
        assert_eq!(placed, expected, "{workflow}: {source}");
    }
}

#[test]
fn a_region_of_text_that_begins_with_an_argument_read_as_mathematics_is_laid_out() {
    let definition = Definition::macro_("pp", vec![ArgDef::mandatory("a").mode(Mode::Math)]).text("#1");
    for source in [
        "\\pp{x} b -- c  d, \"q\".",
        "\\pp{x} b -- c  d.\n\nSecond -- one.",
        "See {\\pp{x} b -- c  d}.",
        "\\begin{theorem}\\pp{x} b -- c  d.\\end{theorem}",
    ] {
        assert_shown_as_written(&definition, source);
    }
}

#[test]
fn a_region_of_mathematics_that_begins_with_an_argument_read_as_text_is_copied() {
    let definition = Definition::macro_("pp", vec![ArgDef::mandatory("a").mode(Mode::Text)]).math("#1");
    for source in [
        r"\(\pp{x} -- b  c\)",
        r"\({\pp{x} -- b  c}\)",
        r"\begin{align}\pp{x} -- b  c\end{align}",
        r"\(\begin{aligned}\pp{x} -- b  c\end{aligned}\)",
    ] {
        assert_shown_as_written(&definition, source);
    }
}
