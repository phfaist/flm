//! The loop `\Foreach` of the template language: each problem of a loop is reported when the
//! template is compiled, and the loop variable exists in the body of its loop only. In a use,
//! the loop writes its body for each item of a list, with the join texts between the items.

mod common;

use flm_core::lang::flm::Flm;
use flm_core::lang::guard::{on_worker_thread, GuardPolicy};
use flm_core::lang::rewrites::userdefs::{
    compile_template, instantiate, BadForeach, BadPlaceholder, CompiledTemplate, ForeachProblem,
    PlaceholderProblem, PlaceholderVocabulary, Shape, TemplateSpec, ValueBindings,
};
use flm_core::lang::{build_language, BuiltLang, FlmDiagnostic, FlmDiagnostics, LangInputs};
use flm_core::stdlib::StdlibConfig;
use serde_json::{json, Value};
use techy::core::node::{NodeRef, NodeSlice};
use techy::latexlike::Mode;

/// Compiles `text` in the mode `mode` for a definition `\foo` with the argument `title` and
/// the computed name `authors`, of an unknown shape.
fn compile_in(mode: Mode, text: &str) -> Result<CompiledTemplate, Vec<FlmDiagnostic>> {
    compile_against(&build_language(LangInputs::new()), mode, text)
}

/// [`compile_in`] against the language `lang`.
fn compile_against(lang: &BuiltLang, mode: Mode, text: &str) -> Result<CompiledTemplate, Vec<FlmDiagnostic>> {
    let vocabulary = PlaceholderVocabulary::new(1)
        .names(vec![Some("title".into())])
        .extra_with_shape("authors", false, Shape::Unknown);
    let spec = TemplateSpec {
        text,
        mode,
        vocabulary: &vocabulary,
        offset: 0,
        definition: "\\foo",
        label: "expansion of \\foo",
        origin_label: "template of \\foo",
        user_definition: true,
    };
    compile_template(&spec, lang)
}

/// The diagnostics of the template `text`, which does not compile.
fn problems(text: &str) -> Vec<FlmDiagnostic> {
    compile_in(Mode::Text, text).expect_err(text)
}

#[test]
fn each_problem_of_a_loop_is_reported() {
    let variable = |text: &str| text.to_string();
    let rows = [
        (r"\Foreach{1a}{#{authors}}{x}", ForeachProblem::InvalidVariable { variable: variable("1a") }),
        (r"\Foreach{a-b}{#{authors}}{x}", ForeachProblem::InvalidVariable { variable: variable("a-b") }),
        (r"\Foreach{title}{#{authors}}{x}", ForeachProblem::VariableIsPlaceholder { variable: variable("title") }),
        (
            r"\Foreach{a}{#{authors}}{\Foreach{a}{#{authors}}{x}}",
            ForeachProblem::VariableOfEnclosingLoop { variable: variable("a") },
        ),
        (r"\Foreach{a}{Ada, Bob}{x}", ForeachProblem::ListNotPlaceholder { list: "Ada, Bob".into() }),
        (
            r"\Foreach{a}{#{authors}#{authors}}{x}",
            ForeachProblem::ListNotPlaceholder { list: "#{authors}#{authors}".into() },
        ),
        (r"\Foreach{a}{#1}{x}", ForeachProblem::NotAList { list: "#1".into() }),
        (r"\Foreach{a}{#{authors}}[sep={, }]{x}", ForeachProblem::UnknownKey { key: "sep".into() }),
        (
            r"\Foreach{a}{#{authors}}[join={, }, skip_blank=true]{x}",
            ForeachProblem::ValueNotAccepted { key: "skip_blank".into() },
        ),
    ];
    for (text, reason) in rows {
        let found = problems(text);
        assert_eq!(found.len(), 1, "{text}: {found:?}");
        let condition = found[0].data().downcast_ref::<BadForeach>().expect("flm.userdefs.bad-foreach");
        assert_eq!(condition, &BadForeach::new("\\foo", reason), "{text}");
    }
}

#[test]
fn a_loop_variable_exists_in_the_body_of_its_loop_only() {
    for mode in [Mode::Text, Mode::Math] {
        compile_in(mode, r"\Foreach{a}{#{authors}}[join={, }]{#{a}#{a.name}}").expect("the template compiles");
    }
    // After the loop, in a join text, in the list.
    for text in [
        r"\Foreach{a}{#{authors}}{x}#{a.name}",
        r"\Foreach{a}{#{authors}}[join={#{a.name}}]{x}",
        r"\Foreach{a}{#{a.name}}{x}",
    ] {
        let found = problems(text);
        assert_eq!(found.len(), 1, "{text}: {found:?}");
        let condition = found[0].data().downcast_ref::<BadPlaceholder>().expect("flm.userdefs.bad-placeholder");
        assert_eq!(condition.reason, PlaceholderProblem::OutsideLoop { variable: "a".into() }, "{text}");
    }
}

/// What the template `text` writes where `authors` is `authors`, as the source of its nodes.
fn written(text: &str, authors: Value) -> String {
    let registry = common::stdlib::registry(StdlibConfig::new());
    let template = compile_against(registry.lang(), Mode::Text, text).expect(text);
    let bindings = ValueBindings::new().with_value("authors", authors.into());
    let mut diags = FlmDiagnostics::new();
    let site = template.tree().root().span().clone();
    let instance = on_worker_thread(|| {
        instantiate(&site, &template, &bindings, GuardPolicy::StackBudget, &mut diags)
    });
    let instance = instance.expect("the worker thread starts").expect("the template instantiates");
    assert!(diags.is_empty(), "{text}: {}", diags.render_all());
    written_nodes(instance.root().children())
}

/// The characters of `nodes`, with each macro written as its name and its arguments in braces.
fn written_nodes(nodes: NodeSlice<'_, Flm>) -> String {
    let of_node = |node: NodeRef<'_, Flm>| match (node.chars(), node.name()) {
        (Some(text), _) => text.to_string(),
        (None, Some(name)) => format!("\\{name}{}", written_nodes(node.children())),
        (None, None) => format!("{{{}}}", written_nodes(node.children())),
    };
    nodes.iter().map(of_node).collect()
}

#[test]
fn the_join_texts_stand_between_the_items() {
    // The keys, then what one, two and three items give.
    let rows = [
        ("[join={, }, join_last={, and }, join_pair={ and }]", ["Ada", "Ada and Bob", "Ada, Bob, and Cy"]),
        ("[join={, }, join_last={, and }]", ["Ada", "Ada, and Bob", "Ada, Bob, and Cy"]),
        ("[join={, }, join_pair={ and }]", ["Ada", "Ada and Bob", "Ada, Bob, Cy"]),
        ("[join={, }]", ["Ada", "Ada, Bob", "Ada, Bob, Cy"]),
        ("[join_last={, and }]", ["Ada", "Ada, and Bob", "AdaBob, and Cy"]),
        ("[join_pair={ and }]", ["Ada", "Ada and Bob", "AdaBobCy"]),
        ("", ["Ada", "AdaBob", "AdaBobCy"]),
    ];
    let authors = [json!({"name": "Ada"}), json!({"name": "Bob"}), json!({"name": "Cy"})];
    for (keys, expected) in rows {
        let template = format!(r"\Foreach{{a}}{{#{{authors}}}}{keys}{{#{{a.name}}}}");
        for (index, expected) in expected.iter().enumerate() {
            assert_eq!(written(&template, json!(authors[..=index])), *expected, "{template}");
        }
    }
}

#[test]
fn a_join_text_is_the_content_of_the_value_of_its_key() {
    let rows = [
        // The value without the whitespace around it.
        ("[join= ; , join_last=/]", "Ada;Bob/Cy"),
        // What stands between the braces, with its spaces and its comma.
        ("[join={ , }, join_last={ and }]", "Ada , Bob and Cy"),
        // A command and a placeholder.
        (r"[join={ \emph{#{authors.0}}, }, join_last=\emph{and}]", r"Ada \emph{Ada}, Bob\emph{and}Cy"),
    ];
    for (keys, expected) in rows {
        let template = format!(r"\Foreach{{a}}{{#{{authors}}}}{keys}{{#{{a}}}}");
        assert_eq!(written(&template, json!(["Ada", "Bob", "Cy"])), expected, "{template}");
    }
}

#[test]
fn a_value_that_is_not_a_list_gives_one_item_and_an_absent_one_none() {
    let template = r"[\Foreach{a}{#{authors}}[join={, }]{<#{a}>}]";
    assert_eq!(written(template, json!([])), "[]");
    assert_eq!(written(template, Value::Null), "[]");
    assert_eq!(written(template, json!("Ada")), "[<Ada>]");
    // A map is one item.
    let template = r"[\Foreach{a}{#{authors}}{<#{a.name}>}]";
    assert_eq!(written(template, json!({"name": "Ada", "email": "a@b.c"})), "[<Ada>]");
}

#[test]
fn skip_blank_leaves_out_the_items_whose_body_writes_nothing() {
    let authors = json!(["Ada", null, "Cy"]);
    let rows = [
        (r"\Foreach{a}{#{authors}}[join={, }]{#{a}}", "Ada, , Cy"),
        // The two items that remain are joined as a pair.
        (r"\Foreach{a}{#{authors}}[join={, }, join_pair={ and }, skip_blank]{#{a}}", "Ada and Cy"),
        (r"\Foreach{a}{#{authors}}[skip_blank]{\emph{#{a}}}", r"\emph{Ada}\emph{}\emph{Cy}"),
        (r"\Foreach{a}{#{authors}}[skip_blank]{\notblank{#{a}}{\emph{#{a}}}{}}", r"\emph{Ada}\emph{Cy}"),
    ];
    for (template, expected) in rows {
        assert_eq!(written(template, authors.clone()), expected, "{template}");
    }
}

#[test]
fn a_nested_loop_reads_the_item_of_the_loop_around_it() {
    let authors = json!([
        {"name": "Ada", "places": ["X", "Y"]},
        {"name": "Bob", "places": "Z"},
    ]);
    let template =
        r"\Foreach{a}{#{authors}}[join={; }]{\Foreach{p}{#{a.places}}[join={#{a.name}}]{#{a.name} at #{p}}}";
    assert_eq!(written(template, authors), "Ada at XAdaAda at Y; Bob at Z");
}
