//! Instantiating a compiled template outside the expand pass
//! (`flm_core::lang::rewrites::userdefs::instantiate`) with values a feature
//! computed (`ValueBindings`): a held name gives its tree, a name not held has
//! no value, and an argument or the body cannot be resolved. A value of each type
//! is written as its type states, or as the written form that the bindings give; a
//! list or a map without a written form is reported, and a path to nothing writes
//! nothing.

mod common;

use std::sync::Arc;

use flm_core::lang::flm::Flm;
use flm_core::lang::guard::{on_worker_thread, GuardPolicy};
use flm_core::lang::rewrites::userdefs::{
    compile_template_with, instantiate, CompiledTemplate, ExpandError, PlaceholderBindings,
    PlaceholderTarget, PlaceholderValue, PlaceholderVocabulary, Shape, TemplateLanguage, TemplateSpec,
    TemplateValue, UnwritableValue, ValueBindings,
};
use flm_core::lang::{build_language, BuiltLang, FlmDiagnostics, FlmSpan, LangInputs};
use serde_json::json;
use techy::core::node::{NodeSlice, NodeTree};
use techy::error::{DiagnosticInfo as _, Severity};
use techy::latexlike::Mode;

/// The language of the tests: no element of its own.
fn language() -> BuiltLang {
    let lang = build_language(LangInputs::new());
    assert!(lang.is_sound(), "{:?}", lang.errors());
    lang
}

/// `text` compiled in text mode against `lang`, with the arguments and extra
/// names of `vocabulary`.
fn compiled(lang: &BuiltLang, text: &str, vocabulary: &PlaceholderVocabulary) -> CompiledTemplate {
    let language = TemplateLanguage::new(lang).expect("the template language mints");
    let spec = TemplateSpec {
        text,
        mode: Mode::Text,
        vocabulary,
        offset: 0,
        definition: "test",
        label: "a template of the test",
        origin_label: "a template of the test",
        user_definition: false,
    };
    compile_template_with(&spec, lang, &language).unwrap_or_else(|errors| panic!("{text}: {errors:?}"))
}

/// The text of a tree: its characters nodes, concatenated.
fn text_of(tree: &NodeTree<Flm>) -> String {
    tree.root().descendants().filter_map(|node| node.chars()).collect()
}

/// `template` instantiated with `bindings` on a worker thread, at the site of
/// the template's own root, under the stack budget, and the diagnostics.
fn instantiated_with(
    template: &CompiledTemplate,
    bindings: &(dyn PlaceholderBindings + Sync),
) -> (Result<NodeTree<Flm>, ExpandError>, FlmDiagnostics) {
    let site = template.tree().root().span().clone();
    let mut diags = FlmDiagnostics::new();
    let instance = on_worker_thread(|| {
        instantiate(&site, template, bindings, GuardPolicy::StackBudget, &mut diags)
    })
    .expect("the worker thread starts");
    (instance, diags)
}

/// [`instantiated_with`] for bindings that give no problem to report.
fn instantiated(template: &CompiledTemplate, bindings: &ValueBindings) -> Result<NodeTree<Flm>, ExpandError> {
    let (instance, diags) = instantiated_with(template, bindings);
    assert!(diags.is_empty(), "{}", diags.render_all());
    instance
}

/// The text of the template `text`, whose names `v` and `w` are given by `bindings`
/// and have an unknown shape, and the diagnostics of its instantiation.
fn written(text: &str, bindings: &(dyn PlaceholderBindings + Sync)) -> (String, FlmDiagnostics) {
    let vocabulary = PlaceholderVocabulary::new(0)
        .extra_with_shape("v", false, Shape::Unknown)
        .extra_with_shape("w", false, Shape::Unknown);
    let template = compiled(&language(), text, &vocabulary);
    let (instance, diags) = instantiated_with(&template, bindings);
    (text_of(&instance.expect("the template instantiates")), diags)
}

#[test]
fn a_held_name_gives_its_tree_and_a_name_not_held_has_no_value() {
    let lang = language();
    let number = Arc::clone(common::parse(&lang, "3.2").tree());
    let vocabulary = PlaceholderVocabulary::new(0).extra("number", false).extra("title", false);
    let template = compiled(&lang, r"No. #{number}\IfNoValueTF{#{title}}{ (untitled)}{ (titled)}", &vocabulary);
    let bindings = ValueBindings::new().with("number", number);
    let instance = instantiated(&template, &bindings).expect("the template instantiates");
    assert_eq!(text_of(&instance), "No. 3.2 (untitled)");
}

#[test]
fn the_bindings_answer_by_target() {
    let lang = language();
    let tree = Arc::clone(common::parse(&lang, "x").tree());
    let bindings = ValueBindings::new().with("number", tree);
    let extra = |name: &str| PlaceholderTarget::Extra(name.to_string());
    assert!(matches!(bindings.value(&extra("number"), None), PlaceholderValue::Tree(_)));
    assert!(matches!(bindings.value(&extra("title"), None), PlaceholderValue::NoValue));
    assert!(matches!(bindings.value(&PlaceholderTarget::Argument(0), None), PlaceholderValue::Unresolvable));
    assert!(matches!(bindings.value(&PlaceholderTarget::Body, None), PlaceholderValue::Unresolvable));
}

#[test]
fn an_argument_placeholder_cannot_be_resolved() {
    let lang = language();
    let number = Arc::clone(common::parse(&lang, "3").tree());
    let vocabulary = PlaceholderVocabulary::new(1).extra("number", false);
    let template = compiled(&lang, "#{number}: #1", &vocabulary);
    let error = instantiated(&template, &ValueBindings::new().with("number", number))
        .expect_err("`#1` has no value");
    assert_eq!(error.bad_placeholder(), Some("1"), "{error:?}");
}

#[test]
fn a_name_given_twice_keeps_the_later_tree() {
    let lang = language();
    let first = Arc::clone(common::parse(&lang, "1").tree());
    let second = Arc::clone(common::parse(&lang, "2").tree());
    let vocabulary = PlaceholderVocabulary::new(0).extra("number", false);
    let template = compiled(&lang, "#{number}", &vocabulary);
    let bindings = ValueBindings::new().with("number", first).with("number", second);
    assert_eq!(text_of(&instantiated(&template, &bindings).unwrap()), "2");
}

#[test]
fn a_value_is_written_as_its_type_states() {
    let content = TemplateValue::Content(Arc::clone(common::parse(&language(), "some text").tree()));
    let rows = [
        (TemplateValue::Absent, ""),
        (content, "some text"),
        (json!("a % text").into(), "a % text"),
        (json!(true).into(), "true"),
        (json!(false).into(), "false"),
        (json!(3).into(), "3"),
        (json!(1.5).into(), "1.5"),
    ];
    for (value, expected) in rows {
        let described = format!("{value:?}");
        let (text, diags) = written("[#{v}]", &ValueBindings::new().with_value("v", value));
        assert_eq!(text, format!("[{expected}]"), "{described}");
        assert!(diags.is_empty(), "{described}: {}", diags.render_all());
    }
}

#[test]
fn a_list_or_a_map_without_a_written_form_is_reported_and_writes_nothing() {
    let bindings = ValueBindings::new()
        .with_value("v", json!({ "items": ["a"] }).into())
        .with_value("w", json!("kept").into());
    let (text, diags) = written("[#{v}][#{v.items}][#{w}]", &bindings);
    assert_eq!(text, "[][][kept]");
    let reported: Vec<_> = diags
        .iter()
        .map(|diagnostic| {
            assert_eq!(diagnostic.severity(), Severity::Error);
            assert_eq!(diagnostic.identifier(), UnwritableValue::IDENTIFIER);
            let condition = diagnostic.data().downcast_ref::<UnwritableValue>().expect("the condition");
            (condition.placeholder.clone(), condition.kind.clone())
        })
        .collect();
    assert_eq!(reported, [("#{v}".to_string(), "map".to_string()), ("#{v.items}".to_string(), "list".to_string())]);
}

/// Bindings that give the value of the name `v`, whose written form at each path is the
/// tree `form`.
struct WithForm {
    value: TemplateValue,
    form: Arc<NodeTree<Flm>>,
}

impl PlaceholderBindings for WithForm {
    fn value<'a>(
        &'a self,
        _target: &PlaceholderTarget,
        _substitution: Option<NodeSlice<'_, Flm>>,
    ) -> PlaceholderValue<'a> {
        PlaceholderValue::Data(&self.value)
    }

    fn written_form(
        &self,
        target: &PlaceholderTarget,
        path: &[String],
        _at: &FlmSpan,
    ) -> Result<Option<Arc<NodeTree<Flm>>>, ExpandError> {
        assert_eq!(target, &PlaceholderTarget::Extra("v".to_string()));
        assert_eq!(path, ["items"]);
        Ok(Some(Arc::clone(&self.form)))
    }
}

#[test]
fn a_list_is_written_as_the_written_form_that_the_bindings_give() {
    let form = Arc::clone(common::parse(&language(), "the form").tree());
    let bindings = WithForm { value: json!({ "items": ["a"] }).into(), form };
    let (text, diags) = written("[#{v.items}]", &bindings);
    assert_eq!(text, "[the form]");
    assert!(diags.is_empty(), "{}", diags.render_all());
}

#[test]
fn a_path_to_a_missing_key_or_past_the_end_gives_the_absent_value() {
    let bindings = ValueBindings::new().with_value("v", json!([{ "name": "Ada" }]).into());
    let template = r"[#{v.0.name}][#{v.0.email}][#{v.1.name}][#{v.0.name.x}]\IfNoValueT{#{v.1}}{none}";
    let (text, diags) = written(template, &bindings);
    assert_eq!(text, "[Ada][][][]none");
    assert!(diags.is_empty(), "{}", diags.render_all());
}
