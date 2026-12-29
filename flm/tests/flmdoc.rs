//! The extension `flmdoc`, compiled into the binary (cargo feature `bundled-extensions`):
//! the markup of documentation pages. Each document of `tests/documents/flmdoc/` lists
//! `flmdoc` in its `use` list; the tests render it with the profiles `text` and `html` (the
//! HTML without a compose template, `-t none`, so that the output is the content alone) and
//! compare the output to the goldens of `tests/goldens/flmdoc/` (`UPDATE_GOLDEN=1` rewrites
//! them).
#![cfg(feature = "bundled-extensions")]

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use flm_core::dump::golden::assert_text_golden;
use serde_json::json;

/// A fresh folder of the test's own, `NAME` under the cargo target's folder for tests,
/// holding a copy of the document `document` of `tests/documents/flmdoc/`.
fn folder(name: &str, document: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("flmdoc").join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/documents/flmdoc").join(document);
    std::fs::copy(source, dir.join(document)).unwrap();
    dir
}

/// The path of the golden `name`.
fn golden(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/goldens/flmdoc").join(name)
}

/// Runs `flm render` with `args` in `dir`, with no extension installed on the search path
/// (`HOME` is the folder, `FLMPATH` is unset).
fn flm(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_flm"))
        .arg("render")
        .args(args)
        .current_dir(dir)
        .env("HOME", dir)
        .env_remove("FLMPATH")
        .env_remove("USERPROFILE")
        .output()
        .unwrap()
}

/// The standard output of a render that succeeded with nothing reported.
fn rendered(dir: &Path, args: &[&str]) -> String {
    let output = flm(dir, args);
    assert!(output.status.success() && output.stderr.is_empty(), "{args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// `document` rendered with the profile `text`, and with the profile `html` without a
/// compose template, each after the options `options`.
fn text_and_html(dir: &Path, document: &str, options: &[&str]) -> (String, String) {
    let text = rendered(dir, &[&["-p", "text"], options, &[document]].concat());
    let html = rendered(dir, &[&["-p", "html", "-t", "none"], options, &[document]].concat());
    (text, html)
}

/// The code spans: one, two or three backticks, a run of backticks shorter than the
/// delimiters inside, the space removed at each end, the spaces kept, markup characters read
/// as raw text, and spans wrapped across lines, whose line endings are spaces. Each is
/// inline code: `<code>` in HTML, its characters in text.
#[test]
fn code_spans_render_as_inline_code() {
    let dir = folder("code-spans", "backticks.flm");
    let (text, html) = text_and_html(&dir, "backticks.flm", &[]);
    for expected in [
        "backtick: x.",
        "single one: a`b.",
        "a``b.",
        "removed: `a` holds",
        "and x holds",
        "only is kept:  x.",
        "\\emph{x} % y",
        "over two lines,",
        "and x has a line ending",
    ] {
        assert!(text.contains(expected), "{expected:?} in {text}");
    }
    let code = |content: &str| {
        format!("<code class=\"flm-pres-verbatim\" data-flm-kind=\"code\" data-flm-display=\"inline\">{content}</code>")
    };
    for content in ["x", "a`b", "a``b", "`a`", "x", " x", "  ", "\\emph{x} % y", "{", "}", "over two lines"] {
        assert!(html.contains(&code(content)), "{content:?} in {html}");
    }
    assert_text_golden(golden("backticks.txt"), &text);
    assert_text_golden(golden("backticks.html"), &html);
}

/// Inside mathematics a backtick is an ordinary character: the formula keeps its backticks,
/// and only the code span in text becomes inline code.
#[test]
fn a_backtick_inside_mathematics_is_an_ordinary_character() {
    let dir = folder("math", "math.flm");
    let text = rendered(&dir, &["-p", "text", "math.flm"]);
    // The document's processor is `math-passthrough`, whose formulas nothing checks on
    // the page: the render reports that Warning alone.
    let output = flm(&dir, &["-p", "html", "-t", "none", "math.flm"]);
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{stderr}");
    assert!(stderr.starts_with("warning: Unchecked output for the formula renderer"), "{stderr}");
    assert!(stderr.ends_with("(backend ‘html’)\n0 errors, 1 warning\n"), "{stderr}");
    let html = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("character, \\(a`b`c\\), while"), "{text}");
    let math = "<span class=\"flm-pres-math--passthrough flm-math-formula\" data-flm-display=\"inline\">\\(a`b`c\\)</span>";
    assert!(html.contains(math), "{html}");
    assert_eq!(html.matches("<code").count(), 1, "{html}");
    let code = "<code class=\"flm-pres-verbatim\" data-flm-kind=\"code\" data-flm-display=\"inline\">x</code>";
    assert!(html.contains(code), "{html}");
}

/// One documentation item with its signature, its summary, a paragraph, two lists of
/// parameters (the default title and a title given; a parameter with a name, with a role,
/// with neither, with no text and with paragraphs; one state event, and two) and three
/// labeled facts.
#[test]
fn a_documentation_item_renders_its_signature_summary_parameters_and_facts() {
    let dir = folder("item", "item.flm");
    let (text, html) = text_and_html(&dir, "item.flm", &[]);
    for expected in [
        "macro \\section\n\n\\section*[short]{title}\n\nStarts a section",
        "Arguments\n\n* star: The section is not numbered.",
        "{title} title (flm.headings.title): The title.",
        "<label>: (read under the state event standard-scope)",
        "Its second paragraph, with code.\n\n(read under the state events standard-state, exit-math-context)",
        "{body}\n\nThe first paragraph",
        "Fields\n\n\\label{…} label (flm.refs.defined-label): The label",
        "Declared by: the feature headings [features/headings]",
    ] {
        assert!(text.contains(expected), "{expected:?} in {text}");
    }
    for expected in [
        "<div class=\"flm-pres-block flmdoc-item\" id=\"macro-section\" data-flm-kind=\"macro\">",
        "<span class=\"flm-pres-span flmdoc-item-kind\">macro</span>",
        "<div class=\"flm-pres-block flmdoc-signature\">",
        "<span class=\"flm-pres-span flmdoc-summary\">",
        "<ul class=\"flm-pres-list\" data-flm-kind=\"flmdoc.params\">",
        "<span class=\"flm-pres-span flmdoc-param-role\">flm.headings.title</span>",
        "<strong class=\"flm-pres-span flmdoc-field-key\" data-flm-style=\"bold\">Declared by</strong>: ",
    ] {
        assert!(html.contains(expected), "{expected:?} in {html}");
    }
    assert_text_golden(golden("item.txt"), &text);
    assert_text_golden(golden("item.html"), &html);
}

/// The facts of each construct: a value in braces that holds a comma and an `=`, a value
/// that is an inline list whose items have facts of their own, a value written without
/// braces, a key given twice (its last value is in effect), a flag, a comma after the last
/// entry, and a bracket with no entry.
#[test]
fn facts_are_written_in_words() {
    let dir = folder("facts", "facts.flm");
    let (text, html) = text_and_html(&dir, "facts.flm", &[]);
    for expected in [
        "a b: Text (laid out as blocks; read under the state events one (written by x,\ny), two (may be absent); \
         read as a=b, c). It may be written more than once.",
        "c: No facts\n",
        "headings [features/headings], in the scoped package a,\nb\n",
        "Values, listed\n--------------\n\nAn introduction\n",
        "name (last, of all), which does not exist: A summary",
    ] {
        assert!(text.contains(expected), "{expected:?} in {text}");
    }
    assert_text_golden(golden("facts.txt"), &text);
    assert_text_golden(golden("facts.html"), &html);
}

/// Every problem of a construct's key–values is an Error, one for each key concerned: the ones
/// that FLM reports for a key that the construct does not declare, then those of the construct.
#[test]
fn the_problems_of_facts_are_errors_at_the_construct() {
    let dir = folder("facts-invalid", "facts-invalid.flm");
    let output = flm(&dir, &["-p", "text", "--json-messages", "facts-invalid.flm"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let records = common::records(&output);
    let reported: Vec<(u64, &str, serde_json::Value)> = records
        .iter()
        .filter(|record| record["kind"] == "diagnostic")
        .map(|record| (common::place(record).1, record["id"].as_str().unwrap(), record["data"].clone()))
        .collect();
    let unknown: Vec<(u64, &str, &str)> = reported
        .iter()
        .take_while(|(_, id, _)| *id == "flm.key-vals.unknown-key")
        .map(|(line, _, data)| (*line, data["command"].as_str().unwrap(), data["key"].as_str().unwrap()))
        .collect();
    assert_eq!(unknown, [(6, "docitem", "nokey"), (6, "docitem", ""), (9, "\\docparam", "\\emph{k}")]);
    let expected = [
        (6, "flmdoc.key-value", json!({ "construct": "docitem", "key": "anchor", "value": "a b" })),
        (6, "flmdoc.key-value", json!({ "construct": "docitem", "key": "plan", "value": "{\\emph{x}}" })),
        (6, "flmdoc.key-value", json!({ "construct": "docitem", "key": "modes" })),
        (6, "flmdoc.key-value", json!({ "construct": "docitem", "key": "places" })),
        (6, "flmdoc.key-value", json!({ "construct": "docitem", "key": "workflow" })),
        (6, "flmdoc.key-dependency", json!({ "construct": "docitem", "key": "by", "with": "plan" })),
        (9, "flmdoc.key-value", json!({ "construct": "\\docparam", "key": "kept" })),
        (12, "flmdoc.key-value", json!({ "construct": "docentries", "key": "level", "value": "300" })),
        (13, "flmdoc.key-dependency", json!({ "construct": "\\docentry", "keys": ["owner", "data"] })),
    ];
    assert_eq!(reported[unknown.len()..], expected);
}

/// The arguments read as raw text take any pair of delimiters, so that one holding a brace
/// alone is written between others: the name and the signature of `\{` between `|…|`, a
/// parameter's form between `+…+`, a page's path between `(…)`; braces still pair up.
#[test]
fn raw_text_between_other_delimiters_may_hold_a_brace_alone() {
    let dir = folder("delimiters", "delimiters.flm");
    let (text, html) = text_and_html(&dir, "delimiters.flm", &[]);
    for expected in [
        "macro \\{\n\n\\{\n\nWrites an opening brace.",
        "Forms\n\n{: A brace alone",
        "{text} text: A form",
        "See also: the closing brace [macros/close-brace]",
    ] {
        assert!(text.contains(expected), "{expected:?} in {text}");
    }
    for expected in [
        "<div class=\"flm-pres-block flmdoc-item\" id=\"macro-open-brace\" data-flm-kind=\"macro\">",
        "data-flm-display=\"inline\">\\{</code>",
        "data-flm-display=\"block\"><code>\\{</code></pre>",
        "data-flm-display=\"inline\">macros/close-brace</code>]</span></span>",
    ] {
        assert!(html.contains(expected), "{expected:?} in {html}");
    }
    assert_text_golden(golden("delimiters.txt"), &text);
    assert_text_golden(golden("delimiters.html"), &html);
}

/// `\docref` writes its text and the page's path in brackets by default, with no link, and a
/// link to the page's path followed by `.html` under `-O flmdoc.link_style=path`; `none` given
/// explicitly is the default. A reference with an empty text is its path alone.
#[test]
fn a_page_reference_is_written_as_the_link_style_says() {
    let dir = folder("links", "links.flm");
    let (text, html) = text_and_html(&dir, "links.flm", &[]);
    assert!(text.contains("headings [features/headings]"), "{text}");
    for role in ["flmdoc-ref", "flmdoc-ref-path"] {
        assert!(html.contains(&format!("<span class=\"flm-pres-span {role}\">")), "{role} in {html}");
    }
    assert!(!html.contains("href="), "{html}");
    assert_text_golden(golden("links.txt"), &text);
    assert_text_golden(golden("links.html"), &html);
    assert_eq!(text_and_html(&dir, "links.flm", &["-O", "flmdoc.link_style=none"]), (text, html));
    let (text, html) = text_and_html(&dir, "links.flm", &["-O", "flmdoc.link_style=path"]);
    assert!(text.contains("headings <features/headings.html>"), "{text}");
    assert!(html.contains("href=\"features/headings.html\" data-flm-kind=\"flmdoc.page\""), "{html}");
    assert_text_golden(golden("links-path.txt"), &text);
    assert_text_golden(golden("links-path.html"), &html);
    let dir = folder("links-empty-text", "empty-link-text.flm");
    let text = rendered(&dir, &["-p", "text", "empty-link-text.flm"]);
    assert_eq!(text.trim_end(), "See [features/headings].");
}

/// The path of `\docref` is taken as written: a space at its end is a part of the path, in
/// the brackets and in the address of the link alike.
#[test]
fn the_path_of_a_page_reference_is_taken_as_written() {
    let dir = folder("links-path-space", "path-with-space.flm");
    let text = rendered(&dir, &["-p", "text", "path-with-space.flm"]);
    assert_eq!(text.trim_end(), "See the macro [features/literals/macros/ ].");
    let text = rendered(&dir, &["-p", "text", "-O", "flmdoc.link_style=path", "path-with-space.flm"]);
    assert_eq!(text.trim_end(), "See the macro <features/literals/macros/ .html>.");
}

/// A value of `link_style` that is neither `none` nor `path` is an Error at each
/// `\docref`.
#[test]
fn a_link_style_of_another_value_is_an_error_at_each_link() {
    let dir = folder("links-unknown-style", "links.flm");
    let output = flm(&dir, &["-p", "text", "-O", "flmdoc.link_style=url", "--json-messages", "links.flm"]);
    let reported = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.code(), Some(1), "{reported}");
    assert_eq!(common::diagnostics(&output).0, [common::reported("error", "flmdoc.link-style"), common::reported("error", "flmdoc.link-style")]);
    let links = common::diagnostics_of(&output, "flmdoc.link-style");
    let places: Vec<(&str, u64, u64)> = links.iter().map(common::place).collect();
    assert_eq!(places, [("links.flm", 6, 17), ("links.flm", 6, 75)], "{reported}");
}

/// Raw text that a user definition's template fills with markup is reported as the library
/// reports any such raw text, once per command, and by nothing else.
#[test]
fn raw_text_holding_markup_is_reported_at_each_command() {
    let dir = folder("raw-markup", "raw-markup.flm");
    let output = flm(&dir, &["-p", "text", "--json-messages", "raw-markup.flm"]);
    let reported = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.code(), Some(1), "{reported}");
    let raw = common::diagnostics_of(&output, "flm.verbatim.content-not-characters");
    let names: Vec<&serde_json::Value> = raw.iter().map(|record| &record["data"]["name"]).collect();
    assert_eq!(names, ["\\`", "\\docsignature", "\\docref"], "{reported}");
    let (_, summary) = common::diagnostics(&output);
    assert!(summary["errors"] == 3 && summary["warnings"] == 0, "{reported}");
}

/// The rules stage presentation nodes, the default on every backend: the backend
/// `latex-rendered` writes them, with each role as an option, and the backend
/// `latex-recomposed`, which does not write them, refuses the plan.
#[test]
fn the_latex_rendered_backend_writes_the_constructs_and_latex_recomposed_refuses_them() {
    let dir = folder("latex", "item.flm");
    let output = flm(&dir, &["-p", "latex-rendered", "-o", "item.tex", "item.flm"]);
    assert!(output.status.success() && output.stderr.is_empty(), "{output:?}");
    let tex = std::fs::read_to_string(dir.join("item.tex")).unwrap();
    assert!(tex.contains("\\begin{flmxBlock}[role=flmdoc.item, kinds={macro}, anchor=macro-section]"), "{tex}");
    assert!(tex.contains("\\flmxSpan[role=flmdoc.ref]{headings \\flmxSpan[role=flmdoc.ref.path]{["), "{tex}");
    let output = flm(&dir, &["-p", "latex-recomposed", "-o", "recomposed.tex", "item.flm"]);
    let reported = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.code(), Some(2), "{reported}");
}
