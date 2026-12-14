//! This module defines the check stage of the [`math-passthrough`](super)
//! feature, along with the error that the stage reports.
//!
//! The check stage [`PassthroughCheck`], registered under the name [`CHECK`],
//! provides the capability
//! [`flm.math.content`](crate::stdlib::features::math::CONTENT). The feature
//! adds this capability to the collection
//! [`flm.validated`](crate::stdlib::VALIDATED), so that every workflow that
//! validates a document runs the check.
//!
//! The `math-passthrough` feature does not interpret the content of a formula,
//! so the check accepts every formula. The check only requires that each
//! equation line of a display-math environment contains mathematics. It
//! reports each line without mathematics as an [`EmptyLine`] error.

use techy::error::{Diagnostic, DiagnosticInfo};

use crate::core::data::store::StageOut;
use crate::core::plan::PlanCx;
use crate::core::run::StageCx;
use crate::core::stage::{Effect, Needs, Scope, Stage, StageDecl};
use crate::model::element::{element_of, element_value};
use crate::stdlib::features::math::{CONTENT, ENVIRONMENT, MathEnvironment, lines};

/// The name `flm.math-passthrough.check` of the check stage
/// [`PassthroughCheck`].
pub const CHECK: &str = "flm.math-passthrough.check";

/// The error that is reported when an equation line of a display-math
/// environment contains no mathematics (`flm.math-passthrough.empty-line`).
///
/// Whitespace, comments, and the commands `\label`, `\tag` and `\nonumber` do
/// not count as mathematics. A line that contains nothing else is empty, and
/// so is the only line of an environment with an empty body.
///
/// Each line must contain mathematics. The `\label`, `\tag` or `\nonumber` of
/// a line is written before the `\\` that ends the line, as in
/// `\begin{align} a &= b \label{eq:ab} \\ c &= d \end{align}`. A `\\` at the
/// end of the body does not begin a further line.
///
/// Reported by the check stage [`CHECK`] when it runs, once for each empty
/// line. The error is located at the `\label`, `\tag` and `\nonumber` commands
/// of the line. For a line without these commands, the error is located at the
/// `\\` that ends the line, or at the body of the environment for the last
/// line. The environment is otherwise lowered as usual, and the empty line is
/// written to the output like the other lines.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.math-passthrough.empty-line",
    message = "Missing mathematics on line {line} of the ‘{environment}’ environment; \
               ‘\\label’, ‘\\tag’ and ‘\\nonumber’ do not count as mathematics"
)]
pub struct EmptyLine {
    /// The name of the environment as written, such as `align` or `align*`.
    pub environment: String,
    /// The number of the empty line among the lines of the environment,
    /// counting from 1. The lines are those that
    /// [`equation_lines`](crate::stdlib::features::math::lines::equation_lines)
    /// returns.
    pub line: usize,
}

/// The check stage of the `math-passthrough` feature, registered under the
/// name [`CHECK`].
///
/// The stage provides the capability [`CONTENT`] (`flm.math.content`). It
/// accepts every formula, and reports an [`EmptyLine`] error for each equation
/// line that contains no mathematics.
#[derive(Debug, Default, Clone, Copy)]
pub struct PassthroughCheck;

impl Stage for PassthroughCheck {
    fn decl(&self) -> StageDecl {
        StageDecl::new(CHECK, Effect::Check, Scope::PerTree).provides(CONTENT).docs(
            "Checks the mathematics of a document for the `math-passthrough` feature, and \
             provides `flm.math.content`. The check accepts every formula and reports each \
             equation line that contains no mathematics as the error \
             `flm.math-passthrough.empty-line`.",
        )
    }

    fn needs(&self, _cx: &PlanCx<'_>) -> Needs {
        Needs::new()
    }

    fn run(&self, cx: &StageCx<'_>, out: &mut StageOut<'_>) {
        // A tree whose rewrite failed is absent; its one diagnostic stands.
        let Some(tree) = cx.my_tree() else { return };
        for node in tree.root().descendants() {
            if element_of(&node).name != ENVIRONMENT {
                continue;
            }
            let Some(value) = element_value::<MathEnvironment>(&node) else { continue };
            for (index, span) in lines::empty_lines(&node) {
                let condition = EmptyLine { environment: value.name.to_string(), line: index + 1 };
                out.diags.push(Diagnostic::error(condition, span));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stage_is_a_per_tree_check_providing_content() {
        let decl = PassthroughCheck.decl();
        assert_eq!(decl.name, CHECK);
        assert_eq!(decl.effect, Effect::Check);
        assert_eq!(decl.scope, Scope::PerTree);
        assert_eq!(decl.provides, [crate::model::names::CapName::from(CONTENT)]);
        assert!(decl.writes.is_empty());
    }
}
