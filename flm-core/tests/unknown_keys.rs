//! The check of the keys of a key-value argument (`flm_core::lang::mint::keyvals`):
//! which command an unknown key is reported for, once for each use on every
//! output, and what the check leaves alone (a comma-separated argument, the
//! wording variants of `\ref`, a repeated key).

mod common;

use std::sync::Arc;

use flm_core::core::plan::Overrides;
use flm_core::core::registry::FlmRegistry;
use flm_core::lang::mint::{ArgDef, ArgStdKind, KeyValsKey, UnknownKey};
use flm_core::lang::rewrites::userdefs::Definition;
use flm_core::stdlib::StdlibConfig;
use flm_core::stdlib::backends::{html, latex_recomposed, text};
use flm_core::stdlib::features::floats::{FloatType, FloatsConfig};
use flm_core::stdlib::features::graphics::GraphicsConfig;
use flm_core::stdlib::features::userdefs::UserdefsConfig;

use common::lowering::{lowered_projection, text as printed};
use common::stdlib::{UNCHECKED_OUTPUT, registry, run_workflow};

const WORKFLOWS: [&str; 3] = [text::WORKFLOW, html::WORKFLOW, latex_recomposed::WORKFLOW];

/// The kind of a key-value argument that declares `keys`.
fn list(keys: Vec<KeyValsKey>, additional_keys: bool) -> ArgStdKind {
    ArgStdKind::KeyVals { plain_form: false, keys, additional_keys }
}

fn comma_list() -> ArgStdKind {
    ArgStdKind::CommaList { optional: false, chars: false }
}

/// `\kv[o]{x}`, whose template shows the key `a` and the content `x`.
fn kv() -> Definition {
    let o = ArgDef::named("o", list(vec![KeyValsKey::new("a")], false));
    Definition::macro_("kv", vec![o, ArgDef::mandatory("x")]).content("#{o.a}#{x}")
}

/// `\name[o]{x}`, which accepts every key and passes its keys on to the command of
/// `template`.
fn wrapper(name: &str, template: &str) -> Definition {
    let o = ArgDef::named("o", list(Vec::new(), true));
    Definition::macro_(name, vec![o, ArgDef::mandatory("x")]).text(template)
}

/// The standard package with `definitions`, its `figure` admitting any content and
/// `\includegraphics` declared everywhere.
fn with(definitions: Vec<Definition>) -> Arc<FlmRegistry> {
    let floats = FloatsConfig::new().float_type(FloatType::figure().handlers(["any"]));
    let graphics = GraphicsConfig::new().global(true);
    registry(StdlibConfig::new().graphics(graphics).floats(floats).userdefs(UserdefsConfig::new().definitions(definitions)))
}

/// What a run of `document` reports, without the Warning of unchecked formulas: each
/// identifier, with the command and the key for an unknown key.
fn reported(registry: &Arc<FlmRegistry>, workflow: &str, document: &str) -> Vec<String> {
    let run = run_workflow(registry, workflow, &[document], &Overrides::none());
    let describe = |found: &flm_core::lang::FlmDiagnostic| {
        match found.data().downcast_ref::<UnknownKey>() {
            Some(UnknownKey { key, command, within, .. }) => {
                let within = within.iter().map(|key| format!("{key}.")).collect::<String>();
                format!("{command} {within}{key}")
            }
            None => found.identifier().to_string(),
        }
    };
    run.diagnostics().iter().map(describe).filter(|found| found != UNCHECKED_OUTPUT).collect()
}

/// Asserts that every output of `document` reports `expected`.
fn assert_reported(registry: &Arc<FlmRegistry>, document: &str, expected: &[&str]) {
    for workflow in WORKFLOWS {
        assert_eq!(reported(registry, workflow, document), expected, "{workflow}: {document}");
    }
}

/// The recomposed LaTeX keeps the use of a definition in its tree and expands it when it is
/// written: the use is reported once there too.
#[test]
fn an_unknown_key_of_a_user_definition_is_reported_once_on_every_output() {
    let registry = with(vec![kv()]);
    assert_reported(&registry, r"\kv[a=1, b=2]{x}", &[r"\kv b"]);
    assert_reported(&registry, r"\kv[=1, \emph{b}]{x}", &[r"\kv ", r"\kv \emph{b}"]);
    assert_reported(&registry, r"\kv[a=1,,~,{}]{x}", &[]);
    // A use that a template brings, and one in the argument of another use.
    let outer = Definition::macro_("outer", vec![ArgDef::mandatory("x")]).text(r"\kv[c=1]{#{x}}");
    let registry = with(vec![kv(), outer]);
    assert_reported(&registry, r"\outer{\kv[b=2]{x}}", &[r"\kv b", r"\kv c"]);
}

#[test]
fn a_key_passed_on_is_reported_for_the_command_that_receives_it_alone() {
    let topic = wrapper("topic", r"\section[numbered=false, #{o}]{#{x}}");
    let outer = wrapper("outer", r"\kv[#{o}]{#{x}}");
    let registry = with(vec![topic, kv(), outer]);
    assert_reported(&registry, r"\topic[tco=false]{One}", &[r"\section tco"]);
    assert_reported(&registry, r"\topic[toc=false]{One}", &[]);
    assert_reported(&registry, r"\topic[=x]{One}", &[r"\section "]);
    assert_reported(&registry, r"\topic[~, {}]{One}", &[]);
    assert_reported(&registry, r"\outer[a=1, b=2]{x}", &[r"\kv b"]);
    // A definition that lists its keys reports a wrong key itself, and does not pass it on.
    let o = ArgDef::named("o", list(vec![KeyValsKey::new("toc")], false));
    let head = Definition::macro_("head", vec![o, ArgDef::mandatory("x")]).text(r"\section[#{o}]{#{x}}");
    let registry = with(vec![head]);
    assert_reported(&registry, r"\head[tco=false, =x, \emph{b}]{One}", &[r"\head tco", r"\head ", r"\head \emph{b}"]);
    let shown = |document: &str| printed(&run_workflow(&registry, text::WORKFLOW, &[document], &Overrides::none()));
    assert_eq!(reported(&registry, text::WORKFLOW, r"\head[numbered=false]{One}"), [r"\head numbered"]);
    assert_eq!(shown(r"\head[numbered=false]{One}"), shown(r"\head{One}"));
    // A key that a template writes with a placeholder is known at the use.
    let keyed = Definition::macro_("keyed", vec![ArgDef::mandatory("k")]).text(r"\section[#1=false]{One}");
    let registry = with(vec![keyed]);
    assert_reported(&registry, r"\keyed{tco}", &[r"\section tco"]);
    assert_reported(&registry, r"\keyed{toc}", &[]);
}

#[test]
fn a_list_that_is_the_value_of_a_key_is_checked() {
    let size = KeyValsKey::new("size").value(ArgDef::new(list(vec![KeyValsKey::new("width")], false)));
    let o = ArgDef::named("o", list(vec![size], false));
    let registry = with(vec![Definition::macro_("s", vec![o]).text("#{o.size.width}")]);
    assert_reported(&registry, r"\s[size=[width=1, depth=2]]", &[r"\s size.depth"]);
}

#[test]
fn an_unknown_key_in_a_default_value_refuses_the_definition() {
    let build = |default: &str| {
        let o = ArgDef::named("o", list(vec![KeyValsKey::new("a")], false));
        let registry = with(vec![Definition::macro_("s", vec![o]).text("#{o.a}").default("o", default)]);
        let found: Vec<String> =
            registry.build_diagnostics().iter().map(|found| found.identifier().to_string()).collect();
        (found, reported(&registry, text::WORKFLOW, r"\s"))
    };
    assert_eq!(build("a=1"), (vec![], vec![]));
    assert_eq!(
        build("a=1, b=2"),
        (vec!["flm.key-vals.unknown-key".to_string()], vec!["flm.userdefs.bad-definition".to_string()])
    );
}

/// The keys of `\ref` that it does not declare are the wording variants of a counter style.
#[test]
fn the_check_reports_no_variant_of_a_reference() {
    let registry = with(Vec::new());
    let document = r"\begin{equation}\label{eq:a}x\end{equation} \ref[lowercase]{eq:a}";
    assert_eq!(reported(&registry, text::WORKFLOW, document), ["flm.refs.undeclared-variant"]);
}

#[test]
fn an_item_of_a_comma_separated_argument_is_no_key() {
    let names = Definition::macro_("names", vec![ArgDef::named("names", comma_list())])
        .text(r"\Foreach{n}{#{names}}{(#{n})}");
    let styles = KeyValsKey::new("styles").value(ArgDef::new(comma_list()));
    let styled = Definition::macro_("styled", vec![ArgDef::named("o", list(vec![styles], false))])
        .text(r"\Foreach{n}{#{o.styles}}{(#{n})}");
    let registry = with(vec![names, styled]);
    for document in [r"\names{a, =b, c=d, =}", r"\styled[styles={a, =b, c=d, =}]"] {
        assert_reported(&registry, document, &[]);
        let run = run_workflow(&registry, text::WORKFLOW, &[document], &Overrides::none());
        assert_eq!(printed(&run).trim_end(), "(a)(=b)(c=d)(=)", "{document}");
    }
    assert_eq!(reported(&registry, text::WORKFLOW, r"\ref{=x}"), ["flm.refs.bad-label"]);
}

/// The last entry of a repeated key counts, so a template gives a default by an entry before
/// the entries of the use.
#[test]
fn the_last_entry_of_a_repeated_key_counts() {
    let registry = with(vec![
        wrapper("pic", r"\includegraphics[width=3cm, #{o}]{#{x}}"),
        wrapper("fig", r"\begin{figure}\nonumber\label{figure:a}X.\caption[alt=A, #{o}]{#{x}}\end{figure}"),
    ]);
    let image = |document: &str| {
        let reported = reported(&registry, text::WORKFLOW, document);
        assert_eq!(reported, ["flm.graphics.resized"], "{document}");
        lowered_projection(&run_workflow(&registry, text::WORKFLOW, &[document], &Overrides::none()))
    };
    let written = image(r"\includegraphics[width=5cm]{p.png}");
    assert_eq!(image(r"\includegraphics[width=3cm, width=5cm]{p.png}"), written);
    assert_eq!(image(r"\pic[width=5cm]{p.png}"), written);
    assert_ne!(image(r"\pic{p.png}"), written);
    assert_eq!(image(r"\pic{p.png}"), image(r"\includegraphics[width=3cm]{p.png}"));

    let shown = |figure: &str| {
        let document = format!("{figure}\n\n\\ref{{figure:a}}");
        assert_eq!(reported(&registry, text::WORKFLOW, &document), Vec::<String>::new(), "{figure}");
        let output = printed(&run_workflow(&registry, text::WORKFLOW, &[&document], &Overrides::none()));
        output.trim_end().rsplit('\n').next().unwrap().to_string()
    };
    let figure = r"\begin{figure}\nonumber\label{figure:a}X.\caption[alt=A, alt=B]{Long}\end{figure}";
    assert_eq!(shown(figure), "B");
    assert_eq!(shown(r"\fig[alt=B]{Long}"), "B");
    assert_eq!(shown(r"\fig{Long}"), "A");
}
