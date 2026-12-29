//! A definition of a script whose hook computes the value of an extra placeholder from the
//! values of the arguments: the shape of the placeholder, a value laid over the bindings of
//! the use, and the value of each argument and of the body.

#![cfg(feature = "quickjs")]

mod common;

use std::sync::Arc;

use flm_core::core::registry::{FlmRegistry, PackageEntry, RegistryBuilder, RegistryInputs};
use flm_core::core::settings::PackageSettings;
use flm_core::stdlib::{self, StdlibConfig};
use flm_ext::quickjs::{JsHost, JsSettings};

use common::{js_factory, latex_of};

/// The main module of the extension: the environment `values`, each argument of which has the
/// number that the argument number offset 1 gives it. The hook lays the list `result` over
/// the bindings: for each argument, and for the body, its name, its number and its value as
/// `[name, number, kind of value, value]`, and a number that is not an integer.
const MAIN: &str = r##"
import { ArgDef } from "flm:lang/mint";
import { Definition, DefinitionBindings, Expansion, ExtraValues, UserDefinition } from "flm:lang/rewrites/userdefs";
import { element_name_under, expand_in_tree_rule_for } from "flm:stdlib/features/userdefs";
import { Nodes } from "flm:techy/node";

function register(b) {
  const args = [ArgDef.optional("star"), ArgDef.mandatory("given"), ArgDef.optional("family"), ArgDef.optional("nick")];
  const definition = new UserDefinition(
    Definition.environment("values", args)
      .argument_number_offset(1)
      .default("family", "of #1")
      .extra_placeholder_with_shape("result", false, "unknown")
      .content("\\Foreach{r}{#{result}}[join={; }]{#{r.name}/#{r.number}/#{r.kind}\\IfValueT{#{r.value}}{/#{r.value}}}"));
  const element = element_name_under("wc", definition.definition());
  b.element(definition.element_def_with(b.feature(), element, {
    expand(node, cx, xp) {
      const variant = cx.definition().variant_for_use(node);
      const { arguments: args, body } = xp.argument_values(node, variant);
      const described = value => ({ kind: value === null ? "absent" : value instanceof Nodes ? "content" : typeof value, value });
      const result = args.map(({ name, number, value }) => ({ name, number, ...described(value) }));
      result.push({ name: "body", ...described(body) }, { name: "half", ...described(6.5) });
      const bindings = new ExtraValues().value("result", null, result).over(new DefinitionBindings(node, variant));
      return Expansion.Emit(xp.instantiate(cx, node, variant.template(), bindings));
    },
  }));
  b.lowering_rule(expand_in_tree_rule_for(element, definition.definition()));
}

export default function (ext) {
  ext.package("_", { features: { values: { register } } });
}
"##;

/// The registry of the standard package and of the extension.
fn registry() -> Arc<FlmRegistry> {
    let mut builder = RegistryBuilder::new();
    builder.use_package(stdlib::add_features(PackageEntry::new("std"), StdlibConfig::new()));
    let factory = js_factory(&JsHost::new(JsSettings::default()), MAIN);
    builder.use_package(factory.build(&PackageSettings::new()).expect("the package builds"));
    builder.build(&RegistryInputs::new()).expect("the registry builds")
}

#[test]
fn a_hook_computes_a_list_from_the_values_of_the_arguments() {
    let (latex, diagnostics) = latex_of(&registry(), r"\begin{values}{\emph{Ada}}B\textbf{o}\end{values}");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(
        latex.trim_end_matches("%%\n"),
        r"star//absent; given/1/content/\emph{Ada}; family/2/content/of \emph{Ada}; nick/3/absent; body//content/B\textbf{o}; half//number/6.5"
    );
}
