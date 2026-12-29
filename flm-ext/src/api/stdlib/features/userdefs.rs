//! Mirrors [`flm_core::stdlib::features::userdefs`]: the helpers of the
//! user-definitions feature an extension declares definitions with, and the
//! reader of a definition written as data.

use flm_core::lang::Flm;
use flm_core::techy::core::node::NodeRef;
use serde_json::Value;

use crate::api::core::lowering::{LowerCx, Lowerer, Staged};
use crate::api::lang::rewrites::userdefs::{Definition, DefinitionKind};
use crate::api::techy::node::Node;
use crate::runtime::ExtError;
use crate::sealed::Token;

pub use crate::api::core::lowering::LoweringRule;

/// Mirrors [`DefinitionData`](flm_core::stdlib::features::userdefs::DefinitionData):
/// a user definition as data gives it, under its name in a map of definitions
/// such as the settings `macros`, `environments` and `specials` of the
/// feature `userdefs`.
///
/// An extension whose settings hold definitions reads each entry with it, so
/// that an entry has the keys, the meaning and the refusals that it has in
/// `userdefs`, and composes the schema of its entries from
/// [`entry_schema`](DefinitionData::entry_schema) while it loads.
///
/// What differs: an opaque value, made from the entry with
/// [`DefinitionData::new`]; its fields are read in the definitions that
/// [`definitions`](DefinitionData::definitions) answers.
#[derive(Debug, Clone)]
pub struct DefinitionData {
    entry: flm_core::stdlib::features::userdefs::DefinitionData,
}

impl DefinitionData {
    /// Mirrors [`DefinitionData::read`](flm_core::stdlib::features::userdefs::DefinitionData::read):
    /// reads the entry `data`.
    ///
    /// # Errors
    ///
    /// `data` is not an entry ([`ExtError::Core`], of the kind
    /// `definition-data`, with the text of `flm-core`): it is not a map, a key is
    /// not one of an entry's, or the value of a key is not of its form. The text
    /// begins with the path of the value at fault, where it is not the entry
    /// itself: `args[0]: …`.
    pub fn new(data: Value) -> Result<DefinitionData, ExtError> {
        let entry = flm_core::stdlib::features::userdefs::DefinitionData::read(data).map_err(|error| ExtError::Core {
            kind: String::from("definition-data"),
            detail: if error.path.is_empty() { error.detail } else { format!("{}: {}", error.path, error.detail) },
            data: Value::Null,
        })?;
        Ok(DefinitionData { entry })
    }

    /// Mirrors [`DefinitionData::entry_schema`](flm_core::stdlib::features::userdefs::DefinitionData::entry_schema):
    /// the JSON Schema of an entry as data, with the types it refers to under
    /// `$defs` and the marks written on its nodes (`x-flm-marks`).
    pub fn entry_schema() -> Value {
        flm_core::stdlib::features::userdefs::DefinitionData::entry_schema()
    }

    /// Mirrors [`DefinitionData::definitions`](flm_core::stdlib::features::userdefs::DefinitionData::definitions):
    /// the definitions the entry declares, of the kind `kind`, with the name
    /// `name`: one, or one per parsing mode for which the key `content` gives a
    /// template.
    pub fn definitions(&self, kind: DefinitionKind, name: &str) -> Vec<Definition> {
        self.entry.clone().definitions(kind, name)
    }
}

/// Mirrors [`element_name_under`](flm_core::stdlib::features::userdefs::element_name_under):
/// the element name of `definition` under the prefix `prefix`. What differs:
/// the name as text.
pub fn element_name_under(prefix: &str, definition: &Definition) -> String {
    flm_core::stdlib::features::userdefs::element_name_under(prefix, definition).to_string()
}

/// Mirrors [`expand_in_tree_rule_for`](flm_core::stdlib::features::userdefs::expand_in_tree_rule_for):
/// the lowering rule that has the element `element` of `definition` expanded
/// in the tree before lowering. What differs: the rule is the extension API's
/// [`LoweringRule`], which holds the rule `flm-core` built.
pub fn expand_in_tree_rule_for(element: &str, definition: &Definition) -> LoweringRule {
    LoweringRule::from_core(flm_core::stdlib::features::userdefs::expand_in_tree_rule_for(element, definition))
}

/// Mirrors [`write_math_run`](flm_core::stdlib::features::userdefs::kept::write_math_run):
/// writes a run of nodes in mathematics mode for the recomposed LaTeX, the
/// mathematics writer of the `userdefs` feature (the source byte for byte,
/// a use of a user definition written as its call or its expansion, a text
/// command and a comment lowered through the rules), the content writer of a
/// processing feature's rules on that backend.
///
/// What differs: the parts the writer wrote are staged and answered as the
/// call's own staged nodes, each text part as a raw LaTeX node, as
/// [`stage_math_run`](flm_core::stdlib::features::userdefs::kept::stage_math_run)
/// does: a script cannot stage the raw construct itself, whose payload is not
/// among the presentation payloads given as data. The calling rule declares
/// that it produces the raw construct and the definition construct
/// (`flm.pres.latex.raw`, `flm.pres.latex.definition`), with peer
/// declarations of them.
///
/// # Errors
///
/// `cx` is not the call's context ([`ExtError::Argument`]), or `flm-core`
/// refuses a node ([`ExtError::Core`]).
pub fn write_math_run<'t>(
    cx: &mut dyn LowerCx,
    lw: &mut dyn Lowerer,
    nodes: &[Box<dyn Node<'t> + 't>],
) -> Result<Vec<Staged>, ExtError> {
    const METHOD: &str = "write_math_run";
    let nodes: Vec<NodeRef<'_, Flm>> = nodes.iter().map(|node| node.core_node_ref(Token::new())).collect();
    lw.stage_core(Token::new(), METHOD, cx, &mut |cx, lw| {
        flm_core::stdlib::features::userdefs::kept::stage_math_run(cx, lw, &nodes)
    })
}
