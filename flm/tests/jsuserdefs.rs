//! The extension `jsuserdefs`, compiled into the program: placeholder functions, macros,
//! environments and special character sequences whose functions are JavaScript snippets in the
//! settings of a document and of the packages it uses.
#![cfg(all(feature = "js", feature = "bundled-extensions"))]

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A fresh folder for one test, under the build folder, holding the files `files`.
fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("jsuserdefs-{name}"));
    let _ = std::fs::remove_dir_all(&path);
    for (file, text) in files {
        let file = path.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    path
}

/// Renders `paper.flm` of the folder `dir` as plain text on standard output, with the
/// messages as JSON.
fn render(dir: &Path) -> Output {
    render_as("text", dir)
}

/// Renders `paper.flm` of the folder `dir` with the profile `profile` on standard output,
/// with the messages as JSON, also when the document has errors.
fn render_as(profile: &str, dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_flm"))
        .args(["render", "--json-messages", "--continue-with-errors", "-p", profile, "paper.flm"])
        .current_dir(dir)
        .env("HOME", dir)
        .env_remove("FLMPATH")
        .env_remove("USERPROFILE")
        .output()
        .unwrap()
}

/// The text of `paper.flm` rendered, with nothing reported.
fn rendered(dir: &Path) -> String {
    let output = render(dir);
    assert!(output.status.success() && common::diagnostics(&output).0.is_empty(), "{output:?}");
    String::from_utf8(output.stdout).unwrap().trim_end().to_string()
}

#[test]
fn a_snippet_defines_a_placeholder_function() {
    let paper = r##"---
flm:
  use: [jsuserdefs]
  features:
    jsuserdefs:
      placeholder_functions:
        myext.fullname: '(given, family) => `${chars_text(given)} ${read_chars(family).text.toUpperCase()}`'
        words: |
          // The words of a text, one item each.
          content => chars_text(content).split(" ")
    userdefs:
      macros:
        person:
          args: [{syntax: mandatory, name: given}, {syntax: mandatory, name: family}]
          content: '#[myext.fullname]{given, family}'
        listed:
          args: [{syntax: mandatory, name: items}]
          content: '\Foreach{word}{#[words]{items}}[join={, }]{#{word}}'
---
\person{Ada}{Lovelace}: \listed{one two three}.
"##;
    assert_eq!(rendered(&folder("snippet", &[("paper.flm", paper)])), "Ada LOVELACE: one, two, three.");
}

#[test]
fn an_entry_that_holds_no_function_is_reported_at_the_setting() {
    // A text that does not parse, and an expression whose value is not a function.
    for (at, entry) in ["'given =>'", "'\"Ada\" + \" Lovelace\"'"].iter().enumerate() {
        let paper = format!(
            "---\nflm:\n  use: [jsuserdefs]\n  features:\n    jsuserdefs:\n      placeholder_functions:\n        \
             myext.faulty: {entry}\n---\nHello.\n"
        );
        let output = render(&folder(&format!("faulty-{at}"), &[("paper.flm", &paper)]));
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let records = common::records(&output);
        let reported: Vec<_> = records.iter().filter(|record| record["place"].is_object()).collect();
        assert_eq!(reported.len(), 1, "{records:?}");
        let (file, line, _) = common::place(reported[0]);
        assert_eq!((file, line), ("paper.flm", 7), "{records:?}");
        assert!(reported[0]["message"].as_str().unwrap().contains("myext.faulty"), "{records:?}");
    }
}

/// Two packages write the function `mark`: the package that uses the other wins, the entry
/// that the other alone writes stays, and the document's own entry wins over both.
#[test]
fn a_later_entry_replaces_an_earlier_one_of_the_same_name() {
    let package = |uses: &str, entries: &str| {
        format!("flm:\n  use: [{uses}]\n  features:\n    jsuserdefs:\n      placeholder_functions: {{{entries}}}\n")
    };
    let base = package("jsuserdefs", r#"mark: '() => "base"', other: '() => "other"'"#);
    let style = package("base", r#"mark: '() => "style"'"#);
    let paper = |features: &str| {
        format!(
            "---\nflm:\n  use: [style, base]\n  features:\n    userdefs: {{macros: {{marks: {{content: '#[mark]{{}}, \
             #[other]{{}}'}}}}}}\n{features}---\n\\marks\n"
        )
    };
    let files = |paper: &str, name: &str| {
        folder(name, &[("paper.flm", paper), ("_flmextensions/base.yaml", &base), ("_flmextensions/style.yaml", &style)])
    };
    assert_eq!(rendered(&files(&paper(""), "packages")), "style, other");
    let own = "    jsuserdefs: {placeholder_functions: {mark: '() => \"paper\"'}}\n";
    assert_eq!(rendered(&files(&paper(own), "document")), "paper, other");
}

/// The document `body` whose settings of `jsuserdefs` are `settings`, lines indented under
/// the feature's name.
fn paper(settings: &str, body: &str) -> String {
    let settings: String = settings.lines().map(|line| format!("      {line}\n")).collect();
    format!("---\nflm:\n  use: [jsuserdefs]\n  features:\n    jsuserdefs:\n{settings}---\n{body}\n")
}

/// The text of the document `paper` rendered in the folder `name`, with nothing reported.
fn rendered_paper(name: &str, settings: &str, body: &str) -> String {
    rendered(&folder(name, &[("paper.flm", &paper(settings, body))]))
}

#[test]
fn a_macro_computes_a_text_and_a_list_from_its_argument() {
    let settings = r##"macros:
  initials:
    args: [{syntax: chars-group, name: who}]
    function: 'args => chars_text(args.who).split(" ").map(w => w[0]).join("")'
  authors:
    args: [{syntax: chars-group, name: names}]
    function: 'args => chars_text(args.names).split(";").map(n => n.trim())'
    content: '\Foreach{a}{#{result}}[join={, }, join_last={ and }]{``#{a}''''}'
  coordinate:
    args: [{syntax: chars-group, name: axis}]
    function: 'args => "xyz".indexOf(chars_text(args.axis)) + 1'
    content: '\(x_{#{result}}\)'"##;
    let body = r"\initials{Ada Lovelace}: \authors{Ada Lovelace; Bob Noyce}. \coordinate{z}";
    assert_eq!(rendered_paper("macros", settings, body), r"AL: “Ada Lovelace” and “Bob Noyce”. \(x_{3}\)");
}

#[test]
fn a_function_joins_the_contents_of_its_arguments() {
    let settings = r##"macros:
  swap:
    args: [{syntax: mandatory, name: first}, {syntax: mandatory, name: second}]
    function: 'args => Nodes.from([args.second, args.first])'"##;
    assert_eq!(rendered_paper("joined", settings, r"\swap{\emph{Ada}}{Bob and }."), "Bob and Ada.");
}

/// `chars_text` answers the characters of an argument of each kind, a backslash included
/// where the argument holds no command, and `null` where it holds one.
#[test]
fn a_function_reads_the_characters_of_an_argument() {
    let settings = r##"macros:
  group: {args: [{syntax: chars-group, name: x}], function: 'args => `<${chars_text(args.x)}>`'}
  verb: {args: [{syntax: verbatim, name: x}], function: 'args => `<${chars_text(args.x)}>`'}
  plain: {args: [{syntax: mandatory, name: x}], function: 'args => `<${chars_text(args.x)}>`'}"##;
    let body = r"\group{a\b} \verb+a%\b+ \plain{a b} \plain{a \emph{b}}";
    assert_eq!(rendered_paper("characters", settings, body), r"<a\b> <a%\b> <a b> <null>");
}

/// A key-value argument is an object with the keys that the use writes, and a comma-separated
/// argument an array, also where the value is a default value.
#[test]
fn a_function_receives_an_object_and_an_array() {
    let settings = r##"macros:
  axes:
    args: [{syntax: key-vals, name: o, keys: [{name: unit}, {name: log}]}, {syntax: comma-list, name: names, optional: true}]
    defaults: {names: 'time, frequency'}
    function: |
      ({o, names}) => {
        const shown = value => value instanceof Nodes ? chars_text(value) : value;
        const entries = o && Object.entries(o).map(([key, value]) => `${key}:${shown(value)}`);
        return `${names.map(shown).join("+")} (${entries})`;
      }"##;
    let body = r"\axes[unit=km, log][width, height]; \axes[][]; \axes{}";
    let expected = "width+height (unit:km,log:true); (); time+frequency (null)";
    assert_eq!(rendered_paper("entries", settings, body), expected);
}

#[test]
fn an_environment_and_a_special_character_sequence_have_a_function() {
    let settings = r##"environments:
  aside:
    args: [{syntax: mandatory, name: mark}]
    function: 'args => ({mark: chars_text(args.mark).toUpperCase(), content: args.body})'
    content: '#{result.mark}(#{result.content})'
specials:
  '!!': {args: [{syntax: mandatory}], function: 'args => chars_text(args[1]).length'}"##;
    let body = r"\begin{aside}{n}One \emph{x} two.\end{aside} !!{four}";
    assert_eq!(rendered_paper("environment", settings, body), "N(One x two.) 4");
}

/// The number of an argument is the one that the template writes, and an argument that a use
/// leaves out has its default value, or none.
#[test]
fn an_argument_has_a_number_and_a_default_value() {
    let settings = r##"macros:
  offset:
    args: [{syntax: mandatory, name: first}, {syntax: mandatory, name: second}]
    argument_number_offset: 1
    function: 'args => [args[1], args.second, args.first].map(chars_text).join("/") + "/" + (args[2] === undefined)'
  greet:
    args: [{syntax: optional, name: word}, {syntax: optional, name: mark}, {syntax: mandatory, name: who}]
    defaults: {word: 'Hello #{who}'}
    function: 'args => `${chars_text(args.word)}, ${args.mark === null}`'"##;
    let body = r"\offset{a}{b} \greet{Ada} \greet[Bye][.]{Ada}";
    assert_eq!(rendered_paper("numbers", settings, body), "b/b/a/true Hello Ada, true Bye, false");
}

/// An entry without a function, and one with the key `expand`, are reported at the setting; an
/// argument named `result`, and a
/// default value that refers to `result`, make the registry build fail with an error that
/// names the entry. A faulty argument is reported with its place in the entry.
#[test]
fn a_faulty_definition_is_reported() {
    let missing = "macros:\n  faulty: {content: 'x'}";
    let argument = "macros:\n  faulty: {args: [{syntax: mandatory, name: result}], function: 'args => 1'}";
    let default = "macros:\n  faulty: {args: [{syntax: optional, name: x}], defaults: {x: 'a #{result}'}, \
                   function: 'args => 1'}";
    let policy = "macros:\n  faulty: {function: 'args => 1', expand: per-plan}";
    let syntax = "macros:\n  faulty: {args: [{syntax: unknown}], function: 'args => 1'}";
    for (at, settings) in [missing, policy, syntax, argument, default].into_iter().enumerate() {
        let output = render(&folder(&format!("definition-{at}"), &[("paper.flm", &paper(settings, "Hello."))]));
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let records = common::records(&output);
        let named = |record: &&serde_json::Value| {
            record["message"].as_str().is_some_and(|message| message.contains("jsuserdefs.macros.faulty"))
        };
        let reported: Vec<_> = records.iter().filter(named).collect();
        assert_eq!(reported.len(), 1, "{records:?}");
        assert_eq!(reported[0]["message"].as_str().unwrap().contains("args[0]: "), settings == syntax, "{records:?}");
        if [missing, policy, syntax].contains(&settings) {
            let (file, line, _) = common::place(reported[0]);
            assert_eq!((file, line), ("paper.flm", 7), "{records:?}");
        }
    }
}

/// A function that fails is reported at the use, and the rest of the template is written,
/// with `result` absent.
#[test]
fn a_function_that_fails_is_reported_at_the_use() {
    let settings = r##"macros:
  fails:
    function: 'args => { throw new Error("boom") }'
    content: 'a\IfNoValueTF{#{result}}{b}{c}'"##;
    let output = render(&folder("fails", &[("paper.flm", &paper(settings, r"One \fails."))]));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), "One ab.", "{output:?}");
    assert_eq!(common::diagnostics(&output).0, [common::reported("error", "jsuserdefs.function-failed")]);
    let reported = &common::diagnostics_of(&output, "jsuserdefs.function-failed")[0];
    let message = reported["message"].as_str().unwrap();
    assert!(message.contains(r"\fails") && message.contains("boom"), "{message}");
    let (file, line, _) = common::place(reported);
    assert_eq!((file, line), ("paper.flm", 11), "{reported:?}");
}

/// The recomposed LaTeX holds the expansion of a use.
#[test]
fn the_recomposed_latex_holds_the_expansion_of_a_use() {
    let settings = r##"macros:
  twice:
    args: [{syntax: mandatory, name: x}]
    function: 'args => chars_text(args.x).repeat(2)'
    content: '\emph{#{result}} of #{x}'"##;
    let dir = folder("recomposed", &[("paper.flm", &paper(settings, r"One \twice{ab}."))]);
    let output = render_as("latex-recomposed", &dir);
    assert!(output.status.success() && common::diagnostics(&output).0.is_empty(), "{output:?}");
    let latex = String::from_utf8(output.stdout).unwrap();
    assert!(latex.contains(r"One \emph{abab} of ab.") && !latex.contains("twice"), "{latex}");
}

/// A document with a macro of `userdefs` and a macro of `jsuserdefs` recomposes: the first is a
/// LaTeX definition, and each use of the second, also in the template of the first, is written
/// as its expansion. A macro of `userdefs` that passes its argument to the second gives its
/// function the argument of each use, in every output.
#[test]
fn definitions_of_userdefs_and_of_jsuserdefs_stand_in_one_document() {
    let paper = r##"---
flm:
  use: [jsuserdefs]
  features:
    jsuserdefs:
      macros:
        initials:
          args: [{syntax: chars-group, name: who}]
          function: 'args => chars_text(args.who).split(" ").map(w => w[0]).join("")'
    userdefs:
      macros:
        signed:
          args: [{syntax: mandatory, name: x}]
          content: '\emph{#1} (\initials{Bob Noyce})'
        short:
          args: [{syntax: mandatory, name: x}]
          content: 'Dr. \initials{#1}'
---
\initials{Ada Lovelace} \signed{Hello} \short{Grace Hopper} \short{Alan Turing}
"##;
    let dir = folder("both-features", &[("paper.flm", paper)]);
    let html = render_as("html", &dir);
    assert!(html.status.success() && common::diagnostics(&html).0.is_empty(), "{html:?}");
    let page = String::from_utf8(html.stdout).unwrap();
    assert!(page.contains("(BN) Dr. GH Dr. AT"), "{page}");
    // The document and the style file, which holds the LaTeX definition, make two files.
    let output = Command::new(env!("CARGO_BIN_EXE_flm"))
        .args(["render", "--json-messages", "-p", "latex-recomposed", "paper.flm", "-o", "out/"])
        .current_dir(&dir)
        .env("HOME", &dir)
        .env_remove("FLMPATH")
        .output()
        .unwrap();
    assert!(output.status.success() && common::diagnostics(&output).0.is_empty(), "{output:?}");
    let latex = std::fs::read_to_string(dir.join("out/index.tex")).unwrap();
    assert!(latex.contains(r"AL \flmUDsigned{Hello} Dr. GH Dr. AT"), "{latex}");
}

/// A string that a function returns is shown literally in a formula, in HTML output and in the
/// rendered LaTeX, and the argument of a text command of a template for math mode is text.
#[test]
fn a_text_in_a_formula_is_shown_literally() {
    let paper = r##"---
flm:
  use: [jsuserdefs]
  math: mathjax
  features:
    jsuserdefs:
      macros:
        special: {function: '() => "a_b %c {d} \\e #f ^g ~h & i"'}
    userdefs:
      macros:
        kind: {content: {math: '\text{\emph{k}}'}}
---
\(x_{\special}\) \(\kind\)
"##;
    let dir = folder("formula", &[("paper.flm", paper)]);
    let output = render_as("html", &dir);
    assert!(output.status.success() && common::diagnostics(&output).0.is_empty(), "{output:?}");
    let page = String::from_utf8(output.stdout).unwrap();
    assert!(page.contains(r">a_b %c {d} \e #f ^g ~h &amp; i</span></tex-html>}\)"), "{page}");
    assert!(page.contains(">k</em>"), "{page}");
    let output = Command::new(env!("CARGO_BIN_EXE_flm"))
        .args(["render", "--json-messages", "-p", "latex-rendered", "paper.flm", "-o", "out/"])
        .current_dir(&dir)
        .env("HOME", &dir)
        .env_remove("FLMPATH")
        .output()
        .unwrap();
    assert!(output.status.success() && common::diagnostics(&output).0.is_empty(), "{output:?}");
    let latex = std::fs::read_to_string(dir.join("out/index.tex")).unwrap();
    let literal = r"\(x_{\text{a\_b \%c \{d\} \textbackslash{}e \#f \textasciicircum{}g \textasciitilde{}h \& i}}\)";
    assert!(latex.contains(literal), "{latex}");
}

/// The schema of the front matter of `paper.flm` of the folder `dir`, as `flm schema` prints
/// it.
fn printed_schema(dir: &Path) -> serde_json::Value {
    let output = Command::new(env!("CARGO_BIN_EXE_flm"))
        .args(["schema", "--of", "front-matter", "paper.flm"])
        .current_dir(dir)
        .env("HOME", dir)
        .env_remove("FLMPATH")
        .env_remove("USERPROFILE")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

/// The schema of a document that uses the extension describes the keys of a definition of
/// `userdefs` and the key `function` for an entry of `macros`, and refuses the key `expand`.
#[test]
fn the_printed_schema_describes_each_key_of_a_definition() {
    let schema = printed_schema(&folder("schema", &[("paper.flm", &paper("macros: {}", "Hello."))]));
    let resolved = |node: &serde_json::Value| {
        let reference = node["$ref"].as_str().unwrap_or_else(|| panic!("a reference: {node}"));
        schema.pointer(&reference[1..]).unwrap_or_else(|| panic!("a definition: {reference}")).clone()
    };
    // An entry is `false` or a definition.
    let entry = resolved(&schema["$defs"]["jsuserdefs"]["properties"]["macros"]["additionalProperties"]["anyOf"][1]);
    assert_eq!(entry["properties"]["function"]["type"], "string");
    assert_eq!(entry["properties"]["content"]["default"], "#{result}");
    assert!(resolved(&entry["properties"]["args"]).is_object());
    assert!(entry["properties"].get("expand").is_none());
    assert_eq!((&entry["required"], &entry["additionalProperties"]), (&serde_json::json!(["function"]), &false.into()));
}

/// The features `userdefs`, `phfqit` and `jsuserdefs` each declare the fields of an argument
/// in their settings: the printed schema holds this definition once, each of its references
/// leads to a definition, and a reference leads to each definition.
#[test]
fn the_printed_schema_holds_a_definition_of_several_features_once() {
    let paper = "---\nflm:\n  use: [phfpack, jsuserdefs]\n---\nHello.\n";
    let schema = printed_schema(&folder("schema-shared", &[("paper.flm", paper)]));
    let definitions = schema["$defs"].as_object().unwrap();
    for feature in ["userdefs", "phfqit", "jsuserdefs"] {
        assert!(definitions.contains_key(feature), "{feature}");
    }
    let of_arguments: Vec<&String> = definitions.keys().filter(|name| name.ends_with("ArgDataFields")).collect();
    assert_eq!(of_arguments, ["ArgDataFields"]);

    // The definitions that the references lead to, from the schema outside `$defs`.
    let mut nodes = vec![&schema["properties"]];
    let mut reached = BTreeSet::new();
    while let Some(node) = nodes.pop() {
        if let Some(reference) = node.get("$ref") {
            let name = reference.as_str().and_then(|reference| reference.strip_prefix("#/$defs/")).unwrap_or_default();
            let definition = definitions.get(name).unwrap_or_else(|| panic!("a definition: {reference}"));
            if reached.insert(name) {
                nodes.push(definition);
            }
        }
        nodes.extend(node.as_object().into_iter().flat_map(|object| object.values()));
        nodes.extend(node.as_array().into_iter().flatten());
    }
    assert_eq!(reached, definitions.keys().map(String::as_str).collect());
}
