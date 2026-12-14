//! This module defines the command `\ensuremath{…}`, which marks its argument
//! as mathematics in text mode and in math mode, as in LaTeX. In text mode,
//! `\ensuremath{x^2}` is an inline formula, like `\(x^2\)`. In math mode, the
//! command stands for its argument, so that `\(a + \ensuremath{b}\)` means
//! `\(a + b\)`. A user definition whose template contains `\ensuremath`
//! therefore produces mathematics whether it is used in text or inside a
//! formula.
//!
//! The command is declared once for each mode, and both declarations have the
//! element type [`ENSUREMATH`] (`flm.math.ensuremath`). Its lowering rule
//! [`RULE`] is the default on every backend, and lowers the content of the
//! argument. The [language guide](crate::guide::language_syntax#ensuremath)
//! describes the command for authors.
//!
//! # In text mode
//!
//! In text mode, the argument of `\ensuremath` must be written in braces. The
//! braces delimit a *math group*, a node of the structural element
//! [`flm.math`](crate::lang::structural::MATH) with the inline form
//! [`MathGroupForm::Inline`], whose content is parsed in math mode. This math
//! group is the only content node of the argument. If no `{` follows the
//! command, the parser reports a missing argument.
//!
//! A processing feature ([processing
//! mathematics](super#processing-mathematics)) therefore handles
//! `\ensuremath{X}` in text mode as it handles `\(X\)`. The formula is a math
//! group of the same form, and its lowering rule for `flm.math` lowers the
//! math group when [`RULE`] lowers the argument. Only the delimiters differ:
//! the delimiters of the math group are `{` and `}`
//! ([`group_delimiters`](techy::core::node::NodeRef::group_delimiters)). A
//! program that writes the delimiters of a formula must therefore derive them
//! from the form of the math group, and not copy them from the source.
//! [`math-passthrough`](crate::math_passthrough) does so.
//!
//! The recomposed LaTeX writes such a formula as `\ensuremath{X}`, and not as
//! `\(X\)` ([`group_opening`](super::latex::group_opening) and
//! [`group_closing`](super::latex::group_closing)). In LaTeX, the formula can
//! end up inside another formula, where `\(` is not allowed. For instance, a
//! user definition whose template contains `\ensuremath` can be kept as a
//! LaTeX definition and used inside a formula.
//!
//! # In math mode
//!
//! In math mode, `\ensuremath` takes one mandatory argument, which is parsed
//! in math mode like the formula around it. [`RULE`] lowers the content of the
//! argument, so that `\ensuremath{X}` is lowered like `X`. A program that
//! writes the TeX source of a formula from its nodes writes the content of the
//! argument and leaves out the command, as the functions of the
//! [`tex`](super::tex) module and the source walk of
//! [`math-passthrough`](crate::math_passthrough) do. The `latex-recomposed`
//! backend writes a formula as the author wrote it, including the command
//! `\ensuremath`.

// The command is this feature's, the owner of math mode, so that no formula
// renderer needs to know it: in text it is a math group whose delimiters are the
// command's braces, which every feature processing mathematics meets as an
// inline formula, and inside a formula a writer of the formula's TeX writes the
// argument in its place.

use std::sync::Arc;

use techy::core::constructs::{
    scan_argument_noise, stage_pre_space, ArgumentParser, ChildStateSpec, ConstructParserResult,
    GroupArgumentParser, ParseContext, ParsedArgumentNodes,
};
use techy::core::node::{ContentNodes, NodeRef};
use techy::core::specs::ArgumentSpec;
use techy::core::token::{GroupRule, TokenEdge, TokenKind};
use techy::latexlike::{MathGroupForm, Mode};

use crate::core::lowering::{
    DefaultMark, Lower, LowerCx, LowerError, Lowerer, Lowering, LoweringDecl, LoweringRule,
};
use crate::core::registry::{BuildError, FeatureBuilder};
use crate::lang::mint::{ArgDef, ArgStdKind, DefinitionShape, ElementDef, FlmArgumentParser, SyntaxDef};
use crate::lang::{Flm, FlmGroupType};
use crate::model::aspects::{BlockRole, BlockRoleAspect, FixedBlockRole};
use crate::model::element::ElementSpec;
use crate::model::names::FeatureName;
use crate::stdlib::backends::lowering::lower_arg_or_nothing;

/// The name of the command `\ensuremath`, without the backslash.
pub const COMMAND: &str = "ensuremath";

/// The name of the element type of `\ensuremath` in both modes,
/// `flm.math.ensuremath`.
pub const ENSUREMATH: &str = "flm.math.ensuremath";

/// The name of the lowering rule of `\ensuremath`,
/// `flm.math.ensuremath.lower.default`, which is the default on every backend.
/// The rule is implemented by [`EnsureMathRule`].
pub const RULE: &str = "flm.math.ensuremath.lower.default";

/// The name of the argument of `\ensuremath` in both modes, `formula`.
pub const FORMULA_ARG: &str = "formula";

/// The argument parser of `\ensuremath` in text mode, which reads a `{…}`
/// group as an inline math group.
///
/// The parser skips whitespace and comments, and expects a `{` that opens a
/// content group. It parses the group up to the matching `}` as a group of the
/// type [`FlmGroupType::Math`] with the form [`MathGroupForm::Inline`], so
/// that the content of the group is parsed in math mode. The math group is the
/// only content node of the argument. If no `{` follows, the parser delegates
/// to a parser of a braced argument, which reports the missing argument.
#[derive(Debug)]
struct FormulaArgument {
    /// The group rule of the math group: the delimiters `{` and `}`, and the
    /// group type of inline math.
    rule: Arc<GroupRule<Flm>>,
    /// The parser of a braced argument that reports the missing argument when
    /// no `{` follows the command.
    missing: GroupArgumentParser<Flm>,
}

impl FormulaArgument {
    fn new() -> FormulaArgument {
        FormulaArgument {
            rule: Arc::new(GroupRule {
                group_type: FlmGroupType::Math(MathGroupForm::Inline),
                open: String::from("{"),
                close: String::from("}"),
            }),
            missing: GroupArgumentParser::new(FlmGroupType::Content).with_expression_fallback(false),
        }
    }
}

impl ArgumentParser<Flm> for FormulaArgument {
    fn parse_argument(
        &self,
        cx: &mut ParseContext<'_, '_, Flm>,
        spec: &ArgumentSpec<Flm>,
    ) -> ConstructParserResult<Flm, Option<ParsedArgumentNodes<Flm>>> {
        let noise = scan_argument_noise(cx)?;
        let open = noise.next.clone().filter(|token| {
            matches!(cx.tokens.token_kind(token), TokenKind::GroupOpen { rule, .. }
                if rule.group_type == FlmGroupType::Content && rule.open == self.rule.open)
        });
        let Some(open) = open else {
            // No brace group: the standard parser of a braced argument reads
            // the same position and reports the missing argument.
            noise.rewind(cx);
            return self.missing.parse_argument(cx, spec);
        };
        let mut nodes = noise.nodes;
        stage_pre_space(cx, &mut nodes, &open)?;
        cx.tokens.move_to(&open, TokenEdge::EndPastPostSpace);
        let base = Arc::clone(&cx.state);
        let (group, _) =
            cx.parse_group(base, &open, Arc::clone(&self.rule), ChildStateSpec::inherit(), None)?;
        let index = u32::try_from(nodes.len()).unwrap_or(u32::MAX);
        nodes.push(group);
        Ok(Some(ParsedArgumentNodes::new(
            nodes,
            ContentNodes::InRegion(index..index.saturating_add(1)),
            (),
        )))
    }

    /// Returns `false`: the argument is mandatory.
    fn can_match_empty(&self) -> bool {
        false
    }
}

impl FlmArgumentParser for FormulaArgument {
    fn identity(&self) -> Vec<u8> {
        b"flm.math.ensuremath.formula".to_vec()
    }

    /// No user definition can declare an argument read by this parser.
    fn definition_shape(&self) -> DefinitionShape {
        DefinitionShape::NoShape { token: "formula" }
    }

    fn description(&self) -> String {
        String::from("a `{…}` group read as an inline formula")
    }
}

/// Returns a new element value of `\ensuremath` for the parsing mode `mode`.
/// The element has the element type [`ENSUREMATH`] and the default block role,
/// which is inline content.
fn element(mode: Mode) -> Arc<ElementSpec> {
    let docs = match mode {
        Mode::Text => "An `\\ensuremath{…}` in text mode, which is an inline formula.",
        _ => "An `\\ensuremath{…}` in math mode, which stands for its argument.",
    };
    Arc::new(
        ElementSpec::new(ENSUREMATH)
            .docs(docs)
            .with::<dyn BlockRoleAspect>(Arc::new(FixedBlockRole(BlockRole::DEFAULT))),
    )
}

/// Returns the declaration of `\ensuremath` in text mode, for the feature named
/// `owner`. The command has one argument, an inline formula in braces, which
/// [`FormulaArgument`] parses.
fn text_def(owner: &FeatureName) -> ElementDef {
    ElementDef::new(
        owner.clone(),
        [COMMAND],
        SyntaxDef::Macro {
            args: vec![ArgDef::named(
                FORMULA_ARG,
                Arc::new(FormulaArgument::new()) as Arc<dyn FlmArgumentParser>,
            )
            .docs("The formula, written in braces. Its content is parsed in math mode.")],
        },
        element(Mode::Text),
    )
    .modes([Mode::Text])
    .docs(
        "Writes an inline formula, like `\\(…\\)`. The formula must be written in braces, as \
         in `\\ensuremath{x^2}`.",
    )
}

/// Returns the declaration of `\ensuremath` in math mode, for the feature named
/// `owner`. The command has one mandatory argument, which is parsed in math
/// mode.
fn math_def(owner: &FeatureName) -> ElementDef {
    ElementDef::new(
        owner.clone(),
        [COMMAND],
        SyntaxDef::Macro {
            args: vec![ArgDef::named(FORMULA_ARG, ArgStdKind::Mandatory)
                .docs("The mathematics that the command stands for.")],
        },
        element(Mode::Math),
    )
    .modes([Mode::Math])
    .docs("Stands for its argument, as if the argument were written in place of the command.")
}

/// The implementation of the lowering rule [`RULE`] of `\ensuremath`.
///
/// The rule lowers the content of the argument and adds no node of its own.
/// In text mode, the content is the math group of the inline formula. In math
/// mode, the content is the mathematics of the argument.
///
/// If the argument is missing, the rule produces nothing. The parser has
/// already reported the missing argument.
///
/// # Errors
///
/// Returns a [`LowerError`] when the content of the argument cannot be
/// lowered.
#[derive(Debug, Default, Clone, Copy)]
pub struct EnsureMathRule;

impl Lower for EnsureMathRule {
    fn lower(
        &self,
        node: NodeRef<'_, Flm>,
        cx: &mut LowerCx<'_>,
        lw: &mut dyn Lowerer,
    ) -> Result<Lowering, LowerError> {
        Ok(Lowering::Emit(lower_arg_or_nothing(cx, lw, &node, 0)?))
    }
}

/// Registers `\ensuremath` with the feature builder `b` of the `math`
/// feature: the declarations of the command in text mode and in math mode,
/// the description of the element type [`ENSUREMATH`], and the lowering rule
/// [`RULE`].
///
/// # Errors
///
/// Returns the [`BuildError`] of a method of the feature builder that fails.
/// The methods called here never fail: a problem with these declarations,
/// such as a duplicate name, is reported when the registry is built.
pub(super) fn register(b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
    let owner: FeatureName = b.feature().clone();
    b.element(text_def(&owner))?;
    b.element(math_def(&owner))?;
    b.element_type_text(
        ENSUREMATH,
        "The command `\\ensuremath{…}`, which marks its argument as mathematics in text mode \
         and in math mode. In text mode, it is an inline formula. In math mode, it stands for \
         its argument.",
    )?;
    b.lowering_rule(
        LoweringRule::new(
            RULE,
            ENSUREMATH,
            LoweringDecl::new(),
            Arc::new(EnsureMathRule),
            DefaultMark::Everywhere,
        )
        .docs(
            "an `\\ensuremath` lowers to the lowered content of its argument: an inline formula \
             in text mode, and the mathematics of the argument in math mode",
        ),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_is_declared_once_per_mode_with_one_argument() {
        let owner = FeatureName::from("math");
        let text = text_def(&owner);
        assert_eq!(text.modes, vec![Mode::Text]);
        let math = math_def(&owner);
        assert_eq!(math.modes, vec![Mode::Math]);
        for def in [text, math] {
            let SyntaxDef::Macro { args } = &def.syntax else { panic!("a macro") };
            assert_eq!(args.len(), 1);
            assert_eq!(args[0].name.as_deref(), Some(FORMULA_ARG));
            assert_eq!(args[0].mode, None, "the mode comes from the group or the formula");
        }
    }

    #[test]
    fn both_declarations_carry_the_one_element_type() {
        assert_eq!(element(Mode::Text).name, ENSUREMATH);
        assert_eq!(element(Mode::Math).name, ENSUREMATH);
    }
}
