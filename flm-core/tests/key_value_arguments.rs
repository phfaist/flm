//! Arguments written as a list of entries (`[key=value, key, …]`), and
//! arguments written as a list of items (`{item, item, …}`): the nodes
//! the parser records for the list form and for the plain form, the parser and
//! the mode that a key declares for its value, how the block-structure pass
//! treats a list, what a value that reaches a backend on its own reports, and
//! how the standard commands that take such an argument read what an author
//! writes.
//!
//! The records of a list's arguments, and its form stored and read back, are
//! tested in `lang_arg_layout.rs`.

mod common;

use std::sync::Arc;

use flm_core::core::lowering::{DefaultMark, Lowering, LoweringDecl};
use flm_core::core::plan::Overrides;
use flm_core::core::registry::FlmRegistry;
use flm_core::lang::mint::{ArgDef, ArgStdKind, KeyValsKey, key_vals_argument};
use flm_core::lang::rewrites::blocks::check_block_contract;
use flm_core::lang::rewrites::userdefs::Definition;
use flm_core::lang::{BuiltLang, Flm};
use flm_core::model::doc::FragmentLayout;
use flm_core::model::element::element_of;
use flm_core::stdlib::StdlibConfig;
use flm_core::stdlib::backends::{html, latex_recomposed, latex_rendered, text};
use flm_core::stdlib::features::refs::ref_targets;
use flm_core::stdlib::features::userdefs::UserdefsConfig;
use techy::core::node::{NodeRef, display_tree};
use techy::extract::{KeyValsArgument, ParsedKeyVals};
use techy::latexlike::Mode;

use common::blocks::{Laid, is_paragraph, run, toy_lang_with};
use common::lowering::rule;
use common::pipeline::feature;
use common::stdlib::{identifier_and_data, identifiers, registry, registry_with, run_workflow};

// --- helpers ---------------------------------------------------------------------------------

/// The toy language with `\opts[…]` and `\kept[…]`, which declare the same
/// key-value argument with a plain form, `\kept` under an opaque wrapper, each
/// key with a value of another kind, and accept additional keys.
fn lang() -> BuiltLang {
    let options = || {
        let list = ArgStdKind::KeyVals { plain_form: false, keys: vec![KeyValsKey::new("a")], additional_keys: true };
        let keys = vec![
            KeyValsKey::new("raw")
                .value(ArgDef::new(ArgStdKind::Verbatim { delimiters: Some(('|', '|')) })),
            KeyValsKey::new("formula").value(ArgDef::new(ArgStdKind::KeyValue).mode(Mode::Math)),
            KeyValsKey::new("inner").value(ArgDef::new(list)),
            KeyValsKey::new("long").value(ArgDef::new(ArgStdKind::KeyValue).blocks()),
        ];
        ArgDef::named("options", ArgStdKind::KeyVals { plain_form: true, keys, additional_keys: true })
    };
    toy_lang_with(vec![
        common::macro_with("s", "opts", vec![options()]),
        common::macro_with("s", "kept", vec![options().with_opaque_wrapper()]),
    ])
}

/// The first use of the command `\name` under `root`.
fn command<'t>(root: NodeRef<'t, Flm>, name: &str) -> NodeRef<'t, Flm> {
    root.descendants()
        .find(|node| node.is_callable() && node.name() == Some(name))
        .unwrap_or_else(|| panic!("no `\\{name}`"))
}

/// The nodes under `node`, one line each, indented by depth: the element's
/// name and the source text.
fn outline(node: NodeRef<'_, Flm>, depth: usize) -> String {
    let line = |node: NodeRef<'_, Flm>| {
        let indent = "  ".repeat(depth);
        format!("{indent}{} `{}`\n", element_of(&node).name, node.span_content())
    };
    node.children().iter().map(|child| line(child) + &outline(child, depth + 1)).collect()
}

/// The entries of the argument `options` of `node`, written in its list form.
fn entries<'t>(node: &NodeRef<'t, Flm>) -> ParsedKeyVals<'t, Flm> {
    match key_vals_argument(node, "options") {
        Ok(Some(KeyValsArgument::List(list))) => list,
        other => panic!("not a list: {other:?}"),
    }
}

/// The content nodes of the value of `key` in `list`.
fn value<'t>(list: &ParsedKeyVals<'t, Flm>, key: &str) -> Vec<NodeRef<'t, Flm>> {
    let entry = list.get(key).unwrap_or_else(|| panic!("no key `{key}`"));
    entry.value().and_then(|value| value.content()).expect("a value").iter().collect()
}

/// `document` laid out as blocks under [`lang`], which must report nothing and
/// satisfy the tree contract.
fn laid(document: &str) -> Laid {
    let laid = run(&lang(), document, FragmentLayout::Blocks);
    assert_eq!(laid.identifiers(), Vec::<&str>::new(), "{}", laid.dump());
    let violations = check_block_contract(&laid.tree);
    assert!(violations.is_empty(), "{violations:?}\n{}", laid.dump());
    laid
}

/// The standard package with `definitions`.
fn with(definitions: Vec<Definition>) -> Arc<FlmRegistry> {
    registry(StdlibConfig::new().userdefs(UserdefsConfig::new().definitions(definitions)))
}

/// What `document` prints on the text backend of `registry`, and its
/// diagnostics, each its identifier and its data.
fn rendered(registry: &Arc<FlmRegistry>, document: &str) -> (String, Vec<String>) {
    let run = run_workflow(registry, text::WORKFLOW, &[document], &Overrides::none());
    let reported = run.diagnostics().iter().map(identifier_and_data).collect();
    (common::lowering::text(&run), reported)
}

/// What a one-item list prints whose item is written `\item[bracket] x`, and
/// the diagnostics.
fn item(bracket: &str) -> (String, Vec<String>) {
    let document = format!("\\begin{{itemize}}\\item[{bracket}] x\\end{{itemize}}");
    rendered(&with(Vec::new()), &document)
}

/// The diagnostic of the key `key`, which `command` does not have among its keys `declared`.
fn unknown_key(command: &str, key: &str, declared: &[&str]) -> String {
    let data = serde_json::json!({"key": key, "command": command, "within": null, "declared": declared});
    format!("flm.key-vals.unknown-key {data}")
}

/// The item's text beside `tag`, with nothing reported.
fn tagged(tag: &str) -> (String, Vec<String>) {
    (format!("{tag} x\n"), Vec::new())
}

// --- the nodes of an argument ----------------------------------------------------------------

#[test]
fn a_list_is_recorded_as_entries_with_a_key_and_a_value_each() {
    let registry = with(Vec::new());
    let fragment =
        common::parse(registry.lang(), "\\begin{itemize}\\item[tag={My tag}, x] a\\end{itemize}");
    let item = command(fragment.tree().root(), "item");
    assert_eq!(
        outline(item, 0),
        "\
flm.group `[tag={My tag}, x]`
  flm.group `tag={My tag},`
    flm.group `tag`
      flm.text `tag`
    flm.key-vals.value `={My tag}`
      flm.text `=`
      flm.group `{My tag}`
        flm.text `My tag`
  flm.group ` x`
    flm.text ` `
    flm.group `x`
      flm.text `x`
"
    );
}

#[test]
fn the_plain_form_is_recorded_as_an_optional_argument() {
    let tree = |kind: ArgStdKind, document: &str| {
        let lang = common::lang(vec![common::macro_with("s", "c", vec![ArgDef::new(kind)])]);
        display_tree(common::parse(&lang, document).tree().root())
    };
    let plain = || ArgStdKind::KeyVals { plain_form: true, keys: vec![KeyValsKey::new("tag")], additional_keys: false };
    for document in ["\\c[My tag]", "\\c[]", "\\c"] {
        assert_eq!(tree(plain(), document), tree(ArgStdKind::Optional, document), "{document}");
    }
}

#[test]
fn a_key_declares_the_parser_and_the_mode_of_its_value() {
    let source = "\\opts[raw=|a,b=c|, formula = x_1, inner=[a=1,b], other=y]";
    let fragment = common::parse(&lang(), source);
    assert!(fragment.diags().iter().next().is_none(), "{}", fragment.diags().render_all());
    let list = entries(&command(fragment.tree().root(), "opts"));
    let keys: Vec<String> = list.iter().map(|entry| entry.key().unwrap().into_owned()).collect();
    assert_eq!(keys, ["raw", "formula", "inner", "other"]);
    // The key's own parser reads past the separators of the list.
    let raw = value(&list, "raw");
    assert_eq!(raw.iter().filter_map(|node| node.chars()).collect::<Vec<_>>(), ["a,b=c"]);
    // The mode holds for the value of its key alone.
    let mode = |key: &str| value(&list, key)[0].parsing_state().mode();
    assert_eq!([mode("formula"), mode("other")], [Mode::Math, Mode::Text]);
    // A value that is itself a list is read back in the same way.
    let inner = list.get("inner").and_then(|entry| entry.value()).expect("a value");
    let Ok(Some(KeyValsArgument::List(inner))) = techy::extract::keyvals_argument(inner.node(), 0)
    else {
        panic!("the value of `inner` is not a list");
    };
    let read: Vec<(String, bool)> = inner
        .iter()
        .map(|entry| (entry.key().unwrap().into_owned(), entry.value().is_some()))
        .collect();
    assert_eq!(read, [("a".to_string(), true), ("b".to_string(), false)]);
}

// --- the block-structure pass ----------------------------------------------------------------

#[test]
fn a_key_is_kept_as_written_and_a_value_is_laid_out_as_its_key_declares() {
    let laid = laid("\\opts[a  key =  b   c , long={p\n\nq}, inner=[z  z = r  s], formula=x  y]");
    let list = entries(&command(laid.root(), "opts"));
    let written = |nodes: Vec<NodeRef<'_, Flm>>| -> Vec<String> {
        nodes.iter().filter_map(|node| node.chars().map(String::from)).collect()
    };
    assert_eq!(list.iter().next().unwrap().key().unwrap(), "a  key");
    assert_eq!(written(value(&list, "a  key")), ["b c"]);
    let long = value(&list, "long");
    assert_eq!(long.len(), 2, "{}", laid.dump());
    assert!(long.iter().all(is_paragraph), "{}", laid.dump());
    let inner = list.get("inner").and_then(|entry| entry.value()).expect("a value");
    assert!(outline(inner.node(), 0).contains("flm.text `z  z`\n"), "{}", laid.dump());
    assert!(laid.dump().contains("chars(r s)"), "{}", laid.dump());
    // Mathematics is kept as written, the value of a key too.
    assert_eq!(written(value(&list, "formula")), ["x  y"]);
}

#[test]
fn a_list_under_an_opaque_wrapper_is_kept_as_written() {
    let document = "\\kept[a  key =  b   c , long={p\n\nq}]";
    let fragment = common::parse(&lang(), document);
    let laid = laid(document);
    assert_eq!(
        display_tree(command(laid.root(), "kept")),
        display_tree(command(fragment.tree().root(), "kept"))
    );
}

// --- a value in content ----------------------------------------------------------------------

/// The standard package with a feature that has a command `\show[…]`, whose key-value argument
/// declares `keys` and accepts additional keys. On every backend, the command writes its argument as content.
fn showing(keys: Vec<KeyValsKey>) -> Arc<FlmRegistry> {
    let options = ArgDef::named("options", ArgStdKind::KeyVals { plain_form: false, keys, additional_keys: true });
    let show = feature("show", move |b| {
        b.element(common::macro_with("show", "show", vec![options.clone()]))?;
        b.lowering_rule(rule(
            "show.show.lower.default",
            "show.show",
            LoweringDecl::new(),
            DefaultMark::Everywhere,
            |node, cx, lw| Ok(Lowering::Emit(lw.lower_arg_named(cx, &node, "options")?)),
        ))
    });
    registry_with(StdlibConfig::new(), vec![show])
}

#[test]
fn a_value_that_no_command_read_is_reported_on_every_backend() {
    let registry = showing(Vec::new());
    for backend in [
        text::WORKFLOW,
        html::WORKFLOW,
        latex_recomposed::WORKFLOW,
        latex_rendered::WORKFLOW,
    ] {
        let run = run_workflow(&registry, backend, &["\\show[a=1]"], &Overrides::none());
        let reported: Vec<(String, &str)> = run
            .diagnostics()
            .iter()
            .filter(|d| d.identifier() == "flm.lowering.key-value-not-read")
            .map(|d| (identifier_and_data(d), d.span().content()))
            .collect();
        let expected =
            format!(r#"flm.lowering.key-value-not-read {{"backend":"{backend}","key":"a"}}"#);
        assert_eq!(reported, [(expected, "=1")], "{backend}");
    }
}

// --- a list inside mathematics ---------------------------------------------------------------

#[test]
fn a_list_inside_a_formula_is_written_as_typed() {
    // `note` declares a value read in text mode, which is data of the list and
    // not a text command.
    let note = KeyValsKey::new("note").value(ArgDef::new(ArgStdKind::KeyValue).mode(Mode::Text));
    let registry = showing(vec![note]);
    for formula in [
        "\\(\\show[a=1, b]\\)",
        "\\(\\show[a={x \\text{q}}, b = 2]\\)",
        "\\(\\show[note=abc, b=2]\\)",
    ] {
        let printed = rendered(&registry, formula);
        assert_eq!(printed, (format!("{formula}\n"), Vec::new()), "{formula}");
        for backend in [html::WORKFLOW, latex_recomposed::WORKFLOW, latex_rendered::WORKFLOW] {
            let run = run_workflow(&registry, backend, &[formula], &Overrides::none());
            // The feature that writes formulas as source warns of its unchecked
            // output on the page backend, whatever the formula holds.
            let mut reported = identifiers(&run);
            reported.retain(|identifier| identifier != "flm.run.unchecked-output");
            assert_eq!(reported, Vec::<String>::new(), "{backend}: {formula}");
        }
    }
}

// --- what the standard commands read ---------------------------------------------------------

#[test]
fn a_brace_pair_around_the_whole_argument_protects_its_separators() {
    assert_eq!(item("{a=b}"), tagged("a=b"));
    assert_eq!(item("{a, b}"), tagged("a, b"));
    let (_, reported) =
        rendered(&with(Vec::new()), "\\begin{enumerate}[{label=(a)}]\\item x\\end{enumerate}");
    assert_eq!(reported, [r#"flm.lists.not-a-label-form {"environment":"enumerate","written":"label=(a)"}"#]);
    let (_, reported) = rendered(&with(Vec::new()), &reference("\\ref[{noprefix,S}]{eq:a}"));
    assert_eq!(reported, [UNDECLARED]);
}

/// A numbered equation labeled `eq:a`, then `reference`.
fn reference(reference: &str) -> String {
    format!("\\begin{{equation}}\\label{{eq:a}}x\\end{{equation}} {reference}")
}

/// The diagnostic of a reference that asks for the wording `noprefix,S`.
const UNDECLARED: &str =
    r#"flm.refs.undeclared-variant {"variant":"noprefix,S","style":"flm.math.style.equation"}"#;

/// `\rr[options]{target}`, whose template writes both into a `\ref`.
fn forwarding() -> Arc<FlmRegistry> {
    with(vec![
        Definition::macro_("rr", vec![ArgDef::optional("options"), ArgDef::mandatory("target")])
            .content("\\ref[#1]{#2}"),
    ])
}

#[test]
fn a_list_forwarded_through_a_placeholder_is_one_key() {
    let registry = forwarding();
    let (_, reported) = rendered(&registry, &reference("\\rr[noprefix,S]{eq:a}"));
    assert_eq!(reported, [UNDECLARED]);
    // One option forwarded in the same way is that option.
    let one = rendered(&registry, &reference("\\rr[noprefix]{eq:a}"));
    assert_eq!(one, rendered(&registry, &reference("\\ref[noprefix]{eq:a}")));
    assert_eq!(one.1, Vec::<String>::new());
}

#[test]
fn a_key_that_holds_a_separator_is_written_to_latex_as_one_key() {
    let written = |reference_command: &str| {
        let document = reference(reference_command);
        let run =
            run_workflow(&forwarding(), latex_recomposed::WORKFLOW, &[&document], &Overrides::none());
        common::latex::output(&run)
    };
    // LaTeX takes one pair of braces off an argument that is one brace group.
    for command in ["\\ref[{noprefix,S}]{eq:a}", "\\rr[noprefix,S]{eq:a}"] {
        let latex = written(command);
        assert!(latex.contains("\\flmRef[{{noprefix,S}}]{ref1}"), "{latex}");
    }
    let latex = written("\\ref[{a=b},S]{eq:a}");
    assert!(latex.contains("\\flmRef[{a=b},S]{ref1}"), "{latex}");
    // An argument that holds a `]` is written in braces, which LaTeX takes off.
    let latex = written("\\ref[{a,]b}]{eq:a}");
    assert!(latex.contains("\\flmRef[{{a,]b}}]{ref1}"), "{latex}");
    let latex = written("\\ref[{a,]b},S]{eq:a}");
    assert!(latex.contains("\\flmRef[{{a,]b},S}]{ref1}"), "{latex}");
    let latex = written("\\ref[S,{a,b}=c]{eq:a}");
    assert!(latex.contains("\\flmRef[S,{a,b}={c}]{ref1}"), "{latex}");
}

#[test]
fn content_after_a_braced_value_is_an_error_and_the_value_is_kept() {
    // The report is the parser's own, for the syntax of a list.
    let after = r#"core.arguments.unexpected-content-after-value {"key":"tag"}"#;
    for bracket in ["tag={a} b", "tag={a}{b}"] {
        assert_eq!(item(bracket), ("a x\n".to_string(), vec![after.to_string()]), "{bracket}");
    }
    // Whitespace around a braced value is no content.
    assert_eq!(item("tag = {a} , "), tagged("a"));
}

#[test]
fn a_bracket_with_a_comma_outside_braces_is_a_list_of_keys() {
    let (_, reported) = item("a, b");
    assert_eq!(reported, [unknown_key("\\item", "a", &["tag"]), unknown_key("\\item", "b", &["tag"])]);
}

#[test]
fn the_typographic_substitutions_apply_to_a_value_on_its_own_and_not_to_a_key() {
    let (_, reported) = item("a--b=c");
    assert_eq!(reported, [unknown_key("\\item", "a--b", &["tag"])]);
    assert_eq!(item("tag=a--b"), tagged("a\u{2013}b"));
    // A straight quote at the start of a value opens, as at the start of a
    // plain form.
    assert_eq!(item("tag=\"a\""), tagged("\u{201c}a\u{201d}"));
    assert_eq!(item("tag=\"a\""), item("\"a\""));
}

#[test]
fn a_no_break_space_at_an_end_of_a_key_or_of_an_unbraced_value_is_not_part_of_it() {
    assert_eq!(item("\u{a0}tag\u{a0}=\u{a0}T\u{a0}"), tagged("T"));
    // Inside braces, and in a plain form, it is a character of the text.
    assert_eq!(item("tag={\u{a0}T\u{a0}}"), tagged("\u{a0}T\u{a0}"));
    assert_eq!(item("\u{a0}T\u{a0}"), tagged("\u{a0}T\u{a0}"));
    let run = run_workflow(
        &with(Vec::new()),
        text::WORKFLOW,
        &[&reference("\\ref[\u{a0}noprefix\u{a0}]{eq:a}")],
        &Overrides::none(),
    );
    assert_eq!(identifiers(&run), Vec::<String>::new());
}

// --- comma-separated arguments ---------------------------------------------------------------

#[test]
fn a_comma_separated_argument_is_recorded_as_entries_with_a_key_each() {
    let registry = with(Vec::new());
    let fragment = common::parse(registry.lang(), "\\ref{eq:a, sec:b}");
    let reference = command(fragment.tree().root(), "ref");
    assert_eq!(
        outline(reference, 0),
        "\
flm.opaque-wrapper `{eq:a, sec:b}`
  flm.group `{eq:a, sec:b}`
    flm.group `eq:a,`
      flm.group `eq:a`
        flm.text `eq:a`
    flm.group ` sec:b`
      flm.text ` `
      flm.group `sec:b`
        flm.text `sec:b`
"
    );
}

#[test]
fn a_comma_separated_argument_is_kept_as_written() {
    // Under an opaque wrapper, which a list of plain characters always has,
    // and in a list of content without one.
    let list = |chars: bool| ArgDef::new(ArgStdKind::CommaList { optional: false, chars });
    let lang = toy_lang_with(vec![
        common::macro_with("s", "chars", vec![list(true)]),
        common::macro_with("s", "kept", vec![list(false).with_opaque_wrapper()]),
        common::macro_with("s", "open", vec![list(false)]),
    ]);
    for name in ["chars", "kept", "open"] {
        let document = format!("\\{name}{{a  b , c \"d\",\n e}}");
        let laid = run(&lang, &document, FragmentLayout::Blocks);
        let violations = check_block_contract(&laid.tree);
        assert!(violations.is_empty(), "{violations:?}\n{}", laid.dump());
        let fragment = common::parse(&lang, &document);
        assert_eq!(
            display_tree(command(laid.root(), name)),
            display_tree(command(fragment.tree().root(), name))
        );
    }
}

/// The texts of the targets of the `\ref` that `document` is.
fn targets(document: &str) -> Vec<String> {
    let registry = with(Vec::new());
    let fragment = common::parse(registry.lang(), document);
    let targets = ref_targets(&command(fragment.tree().root(), "ref")).expect("plain characters");
    targets.into_iter().map(|target| target.text).collect()
}

#[test]
fn an_empty_item_is_no_target_and_an_argument_with_no_item_is_one_empty_target() {
    assert_eq!(targets("\\ref{eq:a,,eq:b}"), ["eq:a", "eq:b"]);
    assert_eq!(targets("\\ref{ eq:a , eq:b, }"), ["eq:a", "eq:b"]);
    for document in ["\\ref{}", "\\ref{ }", "\\ref{ , }"] {
        assert_eq!(targets(document), [""], "{document}");
    }
}

#[test]
fn a_comma_inside_braces_belongs_to_its_target() {
    assert_eq!(targets("\\ref{{eq:a,b},eq:c}"), ["eq:a,b", "eq:c"]);
}

#[test]
fn a_placeholder_in_an_item_is_completed_by_the_use() {
    let registry = with(vec![
        Definition::macro_("rr", vec![ArgDef::mandatory("label")]).content("\\ref{eq:#1}"),
        Definition::macro_("two", vec![ArgDef::mandatory("label")]).content("\\ref{eq:#1, eq:a}"),
    ]);
    for (used, written) in [("\\rr{a}", "\\ref{eq:a}"), ("\\two{a}", "\\ref{eq:a, eq:a}")] {
        let printed = rendered(&registry, &reference(used));
        assert_eq!(printed, rendered(&registry, &reference(written)), "{used}");
        assert_eq!(printed.1, Vec::<String>::new(), "{used}");
    }
}

#[test]
fn a_comma_separated_list_forwarded_through_a_placeholder_is_one_item() {
    let (_, reported) = rendered(&forwarding(), &reference("\\rr{eq:a,eq:b}"));
    assert_eq!(reported, [r#"flm.refs.unresolved {"label":"eq:a,eq:b"}"#]);
}
