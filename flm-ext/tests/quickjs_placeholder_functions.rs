//! Placeholder functions registered from JavaScript, in a use of a template: the values of
//! the references as positional parameters, content received as a `Nodes`, read, and
//! placed in the answer whole and in part, and an array of the answer as a list.

#![cfg(feature = "quickjs")]

mod common;

use std::sync::Arc;

use flm_core::core::registry::{FlmRegistry, PackageEntry, RegistryBuilder, RegistryInputs};
use flm_core::core::settings::PackageSettings;
use flm_core::lang::mint::ArgDef;
use flm_core::lang::rewrites::userdefs::Definition;
use flm_core::stdlib::features::userdefs::UserdefsConfig;
use flm_core::stdlib::{self, StdlibConfig};
use flm_ext::quickjs::{JsHost, JsSettings};

use common::{js_factory, latex_of};

/// The main module of the extension: the feature `functions`, with the function `fullname` of
/// two values, and the function `parts` of one content, which answers the content, its
/// commands, and its text, then its first command joined with the content's `Nodes`; the
/// function `listed`, which answers its content in a list, and `quoted`, which reads one; the
/// functions `commands`, the array of the commands of a content, and `first`, its first
/// node; and the function `joined`, which builds contents with `Nodes.from`, `push` and
/// `push_all`, passes one to the interface inside an array, and reads another,
/// also at an index that a sequence of the host refuses.
const MAIN: &str = r#"
import { chars_text } from "flm:lang/text";
import { Nodes } from "flm:techy/node";

function register(b) {
  b.placeholder_function("fullname", "The two names, the second in capitals.",
    (given, family) => `${chars_text(given)} ${chars_text(family).toUpperCase()}`);
  b.placeholder_function("parts", "The content, its commands and its text.", content => {
    const commands = [...content].filter(node => node.is_callable());
    const texts = commands.map(node => chars_text(node.argument_content_nodes(0)));
    return [content, ...commands, texts.join("+"), Nodes.from([commands[0], content])];
  });
  b.placeholder_function("commands", "The commands of the content.",
    content => [...content].filter(node => node.is_callable()));
  b.placeholder_function("first", "The first node of the content.", content => content.get(0));
  b.placeholder_function("joined", "Contents that the function builds.", content => {
    const [first] = content;
    const joined = Nodes.from([first, content]);
    const extended = Nodes.from([]);
    extended.push(first);
    extended.push_all(joined);
    const passed = chars_text([first, Nodes.from([first])]);
    // The host refuses a fraction in any call, as a value that cannot cross.
    const refused = nodes => [-1, 0.5].every(i => {
      try { nodes.get(i); return false; } catch (error) { return ["argument", "value"].includes(error.kind); }
    });
    const read = [joined.len(), [...joined].length, joined.get(1).is_chars(), joined.get(joined.len()), passed, refused(joined), refused(content)];
    return [{ empty: Nodes.from([]), joined, extended, read: read.join("/") }];
  });
  b.placeholder_function("listed", "A list of the content.", content => [content]);
  b.placeholder_function("quoted", "The text between parentheses.", content => `(${chars_text(content)})`);
}

export default function (ext) {
  ext.package("_", { features: { functions: { register } } });
}
"#;

/// The registry of the standard package, with the macro `\t{a}{b}` of the template
/// `template`, and of the extension.
fn registry(template: &str) -> Arc<FlmRegistry> {
    let definition = Definition::macro_("t", vec![ArgDef::mandatory("a"), ArgDef::mandatory("b")]).content(template);
    let config = StdlibConfig::new().userdefs(UserdefsConfig::new().definitions(vec![definition]));
    let mut builder = RegistryBuilder::new();
    builder.use_package(stdlib::add_features(PackageEntry::new("std"), config));
    let factory = js_factory(&JsHost::new(JsSettings::default()), MAIN);
    builder.use_package(factory.build(&PackageSettings::new()).expect("the package builds"));
    builder.build(&RegistryInputs::new()).expect("the registry builds")
}

/// The recomposed LaTeX of `text`, with nothing reported.
fn written(template: &str, text: &str) -> String {
    let (latex, diagnostics) = latex_of(&registry(template), text);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    latex.trim_end_matches("%%\n").to_string()
}

#[test]
fn a_function_receives_its_values_as_positional_parameters() {
    assert_eq!(written("#[fullname]{a, b}; #[fullname]{b, a}", r"\t{Ada}{Lovelace}"), "Ada LOVELACE; Lovelace ADA");
}

#[test]
fn content_is_read_and_placed_whole_and_in_part() {
    let template = r"\Foreach{p}{#[parts]{a}}[join={ | }]{#{p}}";
    assert_eq!(
        written(template, r"\t{u \emph{v} \textbf{w}}{}"),
        r"u \emph{v} \textbf{w} | \emph{v} | \textbf{w} | v+w | \emph{v}u \emph{v} \textbf{w}"
    );
}

#[test]
fn empty_content_that_a_function_returns_stays_content() {
    assert_eq!(written(r"\Foreach{p}{#[listed]{a}}{#[quoted]{p}}", r"\t{}{}"), "()");
}

#[test]
fn an_array_of_nodes_is_a_list_of_contents() {
    let template = r"\Foreach{c}{#[commands]{a}}[join={ | }]{#{c}}";
    assert_eq!(written(template, r"\t{u \emph{v} \textbf{w}}{}"), r"\emph{v} | \textbf{w}");
    // A selection that finds no node is the empty list.
    assert_eq!(written(&format!("<{template}>"), r"\t{u}{}"), "<>");
}

#[test]
fn a_node_and_a_built_sequence_are_one_content() {
    assert_eq!(written("#[first]{a}", r"\t{\emph{v} w}{}"), r"\emph{v}");
    let template = r"\Foreach{j}{#[joined]{a}}{#[quoted]{j.empty} (#{j.joined}) (#{j.extended}) (#{j.read})}";
    assert_eq!(written(template, r"\t{x y}{}"), "() (x yx y) (x yx yx y) (2/2/true//x yx y/true/true)");
}
