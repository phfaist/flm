//! Placeholder functions in a use of a template: what a function receives, how its result is
//! written, tested, repeated and given to a command as its options, also in a formula, and what is
//! reported at the use.

mod common;

use flm_core::core::plan::Overrides;
use flm_core::core::registry::{BuildError, FeatureBuilder};
use flm_core::core::run::Run;
use flm_core::lang::copy::{copy_run_into_value, ValueContent};
use flm_core::lang::mint::{ArgDef, ArgStdKind, KeyValsKey};
use flm_core::lang::rewrites::userdefs::{
    Definition, PlaceholderFunctionFailed, TemplateValue, UnwritablePlace, UnwritableValue,
};
use flm_core::lang::text::chars_text;
use flm_core::lang::GuardPolicy;
use flm_core::stdlib::backends::latex_recomposed::WORKFLOW;
use flm_core::stdlib::backends::{html, latex_rendered, text};
use flm_core::stdlib::features::userdefs::UserdefsConfig;
use flm_core::stdlib::StdlibConfig;
use techy::error::DiagnosticInfo as _;

use common::latex::output;
use common::pipeline::feature;
use common::stdlib::{assert_only_unchecked_output, registry_with, run_workflow};

/// The characters of a value: of a text, or of content that holds characters only.
fn characters(value: &TemplateValue) -> Result<String, String> {
    match value {
        TemplateValue::Text(text) => Some(text.clone()),
        TemplateValue::Content(content) => chars_text(content.root().children().iter()),
        _ => None,
    }
    .ok_or_else(|| String::from("The value must hold characters only"))
}

/// The type of a value, with what a list or a map holds.
fn described(value: &TemplateValue) -> Result<String, String> {
    Ok(match value {
        TemplateValue::List(items) => {
            format!("list {}", items.iter().map(described).collect::<Result<Vec<_>, _>>()?.join(", "))
        }
        TemplateValue::Map(entries) => {
            let entry = |(key, value): &(String, TemplateValue)| Ok(format!("{key}: {}", described(value)?));
            format!("map {}", entries.iter().map(entry).collect::<Result<Vec<_>, String>>()?.join(", "))
        }
        TemplateValue::Bool(value) => value.to_string(),
        value => format!("({})", characters(value)?),
    })
}

/// A text whose characters have a meaning in FLM, in LaTeX or in HTML.
const SPECIAL: &str = r"a_b %c {d} \e #f ^g ~h & i";

/// The text [`SPECIAL`] as an author writes it, with the word `TILDE` for the character `~`,
/// which gives a space that does not break in FLM.
const SPECIAL_ESCAPED: &str = r"a_b \%c \{d\} \textbackslash{}e \#f ^g TILDEh \& i";

fn register(b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
    let docs = "A function of the tests.";
    b.placeholder_function("upper", docs, |values| {
        Ok(TemplateValue::Text(characters(&values[0])?.to_uppercase()))
    })?;
    // The words of a content, each as a map.
    b.placeholder_function("words", docs, |values| {
        let text = characters(&values[0])?;
        let word = |word: &str| TemplateValue::Map(vec![(String::from("word"), TemplateValue::Text(word.into()))]);
        Ok(TemplateValue::List(text.split_whitespace().map(word).collect()))
    })?;
    b.placeholder_function("pair", docs, |values| {
        let texts: Vec<String> = values.iter().map(characters).collect::<Result<_, _>>()?;
        Ok(TemplateValue::Text(texts.join("-")))
    })?;
    b.placeholder_function("answer", docs, |values| Ok(serde_json::json!(values.len()).into()))?;
    b.placeholder_function("source", docs, |_| Ok(TemplateValue::Text(String::from("\\emph{x}"))))?;
    // The content twice, then each of its commands.
    b.placeholder_function("parts", docs, |values| {
        let TemplateValue::Content(content) = &values[0] else {
            return Err(String::from("The value must be content"));
        };
        let root = content.root();
        let commands = root.children().iter().filter(|node| node.callable_type().is_some()).map(|node| {
            copy_run_into_value(&[node], &root, ValueContent::Own, GuardPolicy::StackBudget)
                .map(TemplateValue::Content)
                .map_err(|error| error.to_string())
        });
        let whole = [Ok(values[0].clone()), Ok(values[0].clone())];
        Ok(TemplateValue::List(whole.into_iter().chain(commands).collect::<Result<_, _>>()?))
    })?;
    // The type of each value, with what a list or a map holds.
    b.placeholder_function("describe", docs, |values| {
        let described: Vec<String> = values.iter().map(described).collect::<Result<_, _>>()?;
        Ok(TemplateValue::Text(described.join(" | ")))
    })?;
    b.placeholder_function("options", docs, |_| {
        let alt = TemplateValue::Text(String::from("a, b"));
        Ok(TemplateValue::Map(vec![(String::from("alt"), alt), (String::from("toc"), TemplateValue::Bool(false))]))
    })?;
    b.placeholder_function("special", docs, |_| Ok(TemplateValue::Text(String::from(SPECIAL))))?;
    b.placeholder_function("specials", docs, |_| {
        Ok(TemplateValue::List(vec![TemplateValue::Text(String::from(SPECIAL))]))
    })?;
    b.placeholder_function("isblank", docs, |values| Ok(TemplateValue::Bool(characters(&values[0])?.is_empty())))?;
    b.placeholder_function("fails", docs, |_| Err(String::from("the text of the error")))
}

/// The recomposed LaTeX of `text`, where `\t` is a macro with one mandatory argument `a` and one
/// optional argument `b`, whose default value is `d`, and whose template is `template`.
fn run(template: &str, text: &str) -> Run {
    run_as(WORKFLOW, template, text)
}

/// The run of [`run`] with the workflow `workflow`.
fn run_as(workflow: &str, template: &str, text: &str) -> Run {
    run_definition(workflow, definition().default("b", "d").content(template), text)
}

/// The macro `\t` with its two arguments, without a default value and a template.
fn definition() -> Definition {
    Definition::macro_("t", vec![ArgDef::optional("b"), ArgDef::mandatory("a")])
}

/// The run of the document `text` with the workflow `workflow`, in a registry with `definition` and
/// the macro `\each`, which writes each item of its comma-separated argument.
fn run_definition(workflow: &str, definition: Definition, text: &str) -> Run {
    let items = ArgDef::named("items", ArgStdKind::CommaList { optional: false, chars: false });
    let each = Definition::macro_("each", vec![items]).content(r"\Foreach{i}{#{items}}{#{i}}");
    let config = StdlibConfig::new().userdefs(UserdefsConfig::new().definitions(vec![definition, each]));
    let registry = registry_with(config, vec![feature("functions", register)]);
    run_workflow(&registry, workflow, &[text], &Overrides::none())
}

/// What [`run`] writes, with nothing reported.
fn written(template: &str, text: &str) -> String {
    let run = run(template, text);
    assert_only_unchecked_output(&run);
    output(&run).trim_end_matches("%%\n").to_string()
}

#[test]
fn a_result_is_written_tested_and_repeated() {
    assert_eq!(written("<#[upper]{a}>", r"\t{some text}"), "<SOME TEXT>");
    let test = r"\IfBooleanTF{#[words]{a}}{yes}{no}";
    assert_eq!(written(test, r"\t{one}, \t{}"), "yes, no");
    let repeat = r"\Foreach{w}{#[words]{a}}[join={, }]{\emph{#{w.word}}}";
    assert_eq!(written(repeat, r"\t{one two}"), r"\emph{one}, \emph{two}");
}

#[test]
fn content_that_a_function_receives_is_placed_whole_and_in_part() {
    let template = r"\Foreach{p}{#[parts]{a}}[join={ | }]{#{p}}";
    assert_eq!(
        written(template, r"\t{u \emph{v} \textbf{w}}"),
        r"u \emph{v} \textbf{w} | u \emph{v} \textbf{w} | \emph{v} | \textbf{w}"
    );
}

#[test]
fn a_map_that_a_function_returns_gives_the_options_of_a_command() {
    let shown = |run: Run| {
        assert_only_unchecked_output(&run);
        let output = run.table(html::DOCUMENT).unwrap().expect("the output");
        String::from_utf8(output.entry().unwrap().as_bytes().unwrap().to_vec()).unwrap()
    };
    let computed = shown(run_as(html::WORKFLOW, r"\section[#[options]{}]{T}", r"\t{}"));
    assert_eq!(computed, shown(run_as(html::WORKFLOW, "", r"\section[alt={a, b}, toc=false]{T}")));
}

#[test]
fn a_text_that_a_function_returns_is_not_parsed() {
    assert_eq!(written("#[source]{}", r"\t{}"), r"\textbackslash{}emph\{x\}");
}

#[test]
fn a_function_receives_the_values_of_its_references_in_order() {
    // The argument `b` that is left out has its default value.
    for list in ["a,b", " a , b ", "2, 1"] {
        assert_eq!(written(&format!("#[pair]{{{list}}}"), r"\t{x}, \t[y]{x}"), "x-d, x-y", "{list}");
    }
    assert_eq!(written("#[answer]{}, #[answer]{a, b, a}", r"\t{x}"), "0, 3");
}

#[test]
fn a_function_receives_a_key_value_argument_as_a_map_and_a_comma_separated_argument_as_a_list() {
    let keys = vec![KeyValsKey::new("alt"), KeyValsKey::new("wide")];
    let o = ArgStdKind::KeyVals { plain_form: false, keys, additional_keys: false };
    let keys = ArgStdKind::CommaList { optional: false, chars: false };
    let definition = Definition::macro_("t", vec![ArgDef::named("o", o), ArgDef::named("keys", keys)])
        .content("#[describe]{o, keys}");
    let run = run_definition(WORKFLOW, definition, r"\t[alt=a, wide]{x, y}");
    assert_only_unchecked_output(&run);
    assert!(output(&run).starts_with("map alt: (a), wide: true | list (x), (y)%"), "{}", output(&run));
}

#[test]
fn a_function_that_fails_is_reported_and_its_placeholder_has_no_value() {
    let run = run(r"[#[fails]{a}]\IfNoValueT{#[fails]{}}{none}", r"\t{x}");
    assert!(output(&run).starts_with("[]none"), "{}", output(&run));
    let failures: Vec<_> = (run.diagnostics().iter())
        .filter_map(|diagnostic| {
            let failure = diagnostic.data().downcast_ref::<PlaceholderFunctionFailed>()?;
            Some((diagnostic.span().content().to_string(), failure.clone()))
        })
        .collect();
    let failure = |placeholder: &str| {
        let failure = PlaceholderFunctionFailed::new(r"\t", placeholder, "fails", "the text of the error");
        (String::from(r"\t{x}"), failure)
    };
    assert_eq!(failures, [failure("#[fails]{a}"), failure("#[fails]{}")]);
}

#[test]
fn a_list_that_a_function_returns_has_no_written_form() {
    let run = run("[#[words]{a}]", r"\t{x}");
    assert!(output(&run).starts_with("[]"), "{}", output(&run));
    let reported = run.diagnostics().iter().filter(|found| found.identifier() == UnwritableValue::IDENTIFIER);
    let conditions: Vec<_> =
        reported.filter_map(|found| found.data().downcast_ref::<UnwritableValue>()).collect();
    let expected = UnwritableValue::new(r"\t", "#[words]{a}", "list", UnwritablePlace::Shown);
    assert_eq!(conditions, [&expected]);
}

/// The formula of the document in the output of `run`, a run of `workflow`; the formula stands
/// between the words `BEGIN` and `END`.
fn formula(workflow: &str, run: &Run) -> String {
    let table = match workflow {
        html::WORKFLOW => html::DOCUMENT,
        text::WORKFLOW => text::TEXT_DOCUMENT,
        latex_rendered::WORKFLOW => latex_rendered::DOCUMENT,
        _ => flm_core::stdlib::backends::latex_recomposed::DOCUMENT,
    };
    let output = run.table(table).unwrap().unwrap_or_else(|| panic!("{}", run.diagnostics().render_all()));
    let output = String::from_utf8(output.entry().unwrap().as_bytes().unwrap().to_vec()).unwrap();
    let (_, after) = output.split_once("BEGIN").unwrap_or_else(|| panic!("{output}"));
    String::from(after.split_once("END").unwrap().0)
}

/// A text in a formula is shown as the same characters are in a `\text` of an author, in each
/// output, also where a default value that is read as mathematics gives it to the argument of a
/// `\text`, and as an item of a list given to a command; a truth value is shown as a text, and a
/// number is notation.
#[test]
fn a_text_and_a_truth_value_in_a_formula_are_shown_literally() {
    for workflow in [html::WORKFLOW, text::WORKFLOW, latex_rendered::WORKFLOW, WORKFLOW] {
        let formula = |run: Run| formula(workflow, &run);
        let tilde = if workflow.starts_with("latex") { r"\textasciitilde{}" } else { "~" };
        let computed = formula(run_as(workflow, r"BEGIN\(x_{#[special]{}}\)END", r"\t{}"));
        let written = format!(r"BEGIN\(x_{{\text{{{SPECIAL_ESCAPED}}}}}\)END");
        assert_eq!(computed, formula(run_as(workflow, "", &written)).replace("TILDE", tilde), "{workflow}");
        let with_default = definition().default("b", "#[special]{}").math(r"\text{#{b}}");
        let computed = formula(run_definition(workflow, with_default, r"BEGIN\(\t{}\)END"));
        let written = format!(r"BEGIN\(\text{{{SPECIAL_ESCAPED}}}\)END");
        assert_eq!(computed, formula(run_as(workflow, "", &written)).replace("TILDE", tilde), "{workflow}");
        assert_eq!(formula(run_as(workflow, r"BEGIN\(\each{#[specials]{}}\)END", r"\t{}")), computed, "{workflow}");
        let computed = formula(run_as(workflow, r"BEGIN\(#[isblank]{a} x_{#[answer]{a, b}}\)END", r"\t{}"));
        let written = formula(run_as(workflow, "", r"BEGIN\(\text{true} x_{2}\)END"));
        assert_eq!(computed, written, "{workflow}");
    }
}
