//! This module provides the splicing pass [`splice`], a [rewrite
//! pass](crate::lang::rewrites) that replaces the node of each `\input` command
//! with the content of the included file.
//!
//! When the parser reads an `\input` command that includes a [content
//! input](crate::lang::input#content-inputs-and-heading-inputs), it parses the
//! content of the included file and stores the resulting nodes in the node slot
//! [`ATTACHED_SLOT`](crate::lang::input::ATTACHED_SLOT) of the command node (see
//! [the content of a content input in the
//! tree](crate::lang::input#the-content-of-a-content-input-in-the-tree)). The
//! splicing pass removes the command node and inserts the included nodes in its
//! place, among the siblings of the command node. The included nodes keep their
//! spans, which refer to positions in the included file. An `\input` command in
//! the included content is replaced in the same way.
//!
//! The splicing pass leaves the node of an `\input` command unchanged in two
//! cases:
//!
//! - The file was not included, because the parser reported an error at the
//!   command.
//! - The file is a heading input. A heading input is parsed as a separate tree,
//!   which is placed in the document at the command node
//!   ([`is_placing`](crate::lang::placing::is_placing) returns `true` for this
//!   node).
//!
//! The `input` feature ([`crate::stdlib::features::input`]) runs the splicing
//! pass as its rewrite stage `flm.input.splice`, before the rewrite stages of
//! the `userdefs` and `blocks` features, which expand user definitions and
//! build the block structure. These stages, and every later stage, therefore
//! process the included content as if it were written in the including file.
//! For instance, a paragraph that begins before the `\input` command continues
//! into the included content, and a user definition used in the included
//! content is expanded.

use std::sync::Arc;

use techy::core::node::{NodeRef, NodeTree};
use techy::error::{Diagnostic, DiagnosticInfo};
use techy::transform::{Restage, RestageContext, RestageError, RestageVisitor};

use crate::lang::flm::Flm;
use crate::lang::guard::{self, GuardPolicy, NestingTooDeep};
use crate::lang::input::attached_content;
use crate::lang::origin::{FlmDiagnostic, FlmSpan};
use crate::lang::parse::WorkerThreadUnavailable;

/// The error that is reported when [`splice`] fails to build the new tree
/// (`flm.input.splice-failed`).
///
/// [`splice`] builds the new tree with techy's restage operation
/// ([`TreeRestager`](techy::transform::TreeRestager)). This error is reported
/// when the restage operation fails for a reason other than content that is
/// nested too deeply ([`NestingTooDeep`]), for instance when techy's tree
/// builder rejects a node. The error indicates a defect in the program that
/// processes the document, not a problem in the document.
///
/// Reported by [`splice`], in the variant [`SpliceFailure::Failed`], at the
/// root of the tree. When [`splice`] runs as the rewrite stage
/// `flm.input.splice` of the `input` feature, the tree is absent from the
/// output of the run.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.input.splice-failed",
    message = "{detail} [while inserting the content of included files]"
)]
pub struct SpliceFailed {
    /// The error message of the restage operation.
    pub detail: String,
}

/// The error that [`splice`] returns when it cannot produce a tree.
///
/// The variant tells why no tree was produced. Each variant contains an Error
/// diagnostic that reports the failure at the root of the tree that was passed
/// to [`splice`]. [`diagnostic`](SpliceFailure::diagnostic) returns this
/// diagnostic for every variant.
#[derive(Debug)]
pub enum SpliceFailure {
    /// The [recursion guard](crate::lang::guard) stopped the pass because the
    /// content of the tree is nested too deeply. The diagnostic reports the
    /// error [`NestingTooDeep`] (`flm.blocks.nesting-too-deep`).
    NestingTooDeep(FlmDiagnostic),
    /// The restage operation that builds the new tree failed for another
    /// reason. The diagnostic reports the error [`SpliceFailed`]
    /// (`flm.input.splice-failed`).
    Failed(FlmDiagnostic),
    /// The pass did not run because the calling thread is not a [worker
    /// thread](crate::lang::guard#the-worker-thread-requirement) and the
    /// operating system failed to create one. The diagnostic reports the error
    /// [`WorkerThreadUnavailable`] (`flm.lang.worker-thread-unavailable`).
    WorkerThread(FlmDiagnostic),
}

impl SpliceFailure {
    /// Returns the Error diagnostic that this failure contains.
    pub fn diagnostic(&self) -> &FlmDiagnostic {
        match self {
            SpliceFailure::NestingTooDeep(diagnostic)
            | SpliceFailure::Failed(diagnostic)
            | SpliceFailure::WorkerThread(diagnostic) => diagnostic,
        }
    }
}

/// Returns a copy of `tree` in which the node of each `\input` command that
/// included a [content
/// input](crate::lang::input#content-inputs-and-heading-inputs) is replaced
/// with the included content.
///
/// The included nodes take the place of the command node among its siblings.
/// Commands at any depth of the tree are replaced, including commands in the
/// included content. The [module documentation](self) describes the pass and
/// the `\input` nodes that it leaves unchanged. If `tree` contains no command
/// to replace, the returned tree is an unchanged copy of `tree`.
///
/// `guard` is the policy of the recursion guard, usually the policy of the
/// built language ([`BuiltLang::guard`](crate::lang::BuiltLang::guard)).
///
/// The pass runs on a [worker
/// thread](crate::lang::guard#the-worker-thread-requirement): on the calling
/// thread if it is a worker thread, and otherwise on a new thread that is
/// created for the call.
///
/// # Errors
///
/// Returns a [`SpliceFailure`] when no tree can be produced:
///
/// - [`SpliceFailure::NestingTooDeep`] if the content of `tree` is nested too
///   deeply for the recursion guard;
/// - [`SpliceFailure::WorkerThread`] if a new thread is needed and the
///   operating system fails to create it;
/// - [`SpliceFailure::Failed`] if the restage operation that builds the new
///   tree fails for another reason.
///
/// Each variant contains the Error diagnostic that reports the failure.
pub fn splice(tree: &NodeTree<Flm>, guard: GuardPolicy) -> Result<Arc<NodeTree<Flm>>, SpliceFailure> {
    let at = tree.root().span().clone();
    let run = || run_pass(tree, guard);
    match guard::on_worker_thread(run) {
        Ok(result) => result,
        Err(error) => Err(SpliceFailure::WorkerThread(Diagnostic::error(
            WorkerThreadUnavailable::new(error.to_string()),
            at,
        ))),
    }
}

/// Runs the splicing pass over `tree` on the current thread, with a recursion
/// guard that applies `policy`.
///
/// The current thread must be a worker thread; [`splice`] calls this function
/// through [`guard::on_worker_thread`].
fn run_pass(tree: &NodeTree<Flm>, policy: GuardPolicy) -> Result<Arc<NodeTree<Flm>>, SpliceFailure> {
    let mut pass = SplicePass;
    match guard::restager(&mut pass, policy).restage(tree) {
        Ok(spliced) => Ok(Arc::new(spliced)),
        Err(error) => Err(failure(error, tree.root().span().clone())),
    }
}

/// Converts the error of a failed restage operation into a [`SpliceFailure`]
/// whose diagnostic is positioned at `at`.
///
/// The failure is classified by the innermost restage error (see
/// [`innermost`]). A refusal of the recursion guard becomes
/// [`SpliceFailure::NestingTooDeep`]. Every other error becomes
/// [`SpliceFailure::Failed`], whose detail is the message of the innermost
/// error, without the prefix that techy writes before the message of a
/// visitor error.
fn failure(error: RestageError<RestageFailure>, at: FlmSpan) -> SpliceFailure {
    match innermost(&error) {
        RestageError::DescentLimitExceeded { detail, .. } => {
            SpliceFailure::NestingTooDeep(Diagnostic::error(NestingTooDeep::new(detail.clone()), at))
        }
        other => SpliceFailure::Failed(Diagnostic::error(SpliceFailed::new(other.to_string()), at)),
    }
}

/// Returns the innermost restage error of `error`.
///
/// The visitor restages the content of an `\input` command with a restage
/// operation of its own, and returns the error of that operation inside a
/// [`RestageFailure`]; techy then wraps it in [`RestageError::Visitor`]. An
/// error inside content included at the `n`th level of `\input` is therefore
/// wrapped `n` times.
fn innermost(error: &RestageError<RestageFailure>) -> &RestageError<RestageFailure> {
    match error {
        RestageError::Visitor(RestageFailure(inner)) => innermost(inner),
        other => other,
    }
}

/// The error type of the visitor [`SplicePass`].
///
/// The visitor calls restage operations of techy, such as
/// [`RestageContext::restage_subtree`], which return a [`RestageError`]. A
/// `RestageFailure` contains such an error, so that the visitor can return it
/// with `?`. The error is boxed because its type contains `RestageFailure`
/// itself.
#[derive(Debug)]
struct RestageFailure(Box<RestageError<RestageFailure>>);

impl std::fmt::Display for RestageFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl From<RestageError<RestageFailure>> for RestageFailure {
    fn from(error: RestageError<RestageFailure>) -> RestageFailure {
        RestageFailure(Box::new(error))
    }
}

/// The visitor of the restage operation that performs the splicing pass.
///
/// At the node of an `\input` command with included content, the visitor
/// restages each included node, with its subtree, into the new tree, and
/// returns these nodes as the replacement of the command node. At every other
/// node, the visitor keeps a copy of the node, and the restage operation
/// visits the children of the node.
struct SplicePass;

impl RestageVisitor<Flm, (), ()> for SplicePass {
    type Error = RestageFailure;

    fn restage(
        &mut self,
        node: NodeRef<'_, Flm>,
        cx: &mut RestageContext<'_, Flm, (), ()>,
    ) -> Result<Restage<()>, RestageFailure> {
        let Some(content) = attached_content(&node) else { return Ok(Restage::Descend(())) };
        let mut ids = Vec::new();
        for child in content {
            ids.extend(cx.restage_subtree(child, self)?);
        }
        Ok(Restage::Emit(ids))
    }
}
