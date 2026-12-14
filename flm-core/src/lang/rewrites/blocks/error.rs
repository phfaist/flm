//! This module defines the errors that the [block-structure pass](super)
//! reports.
//!
//! The pass reports a problem in one of two ways (see also
//! [diagnostics](crate::guide::concepts_overview#diagnostics)):
//!
//! - A problem in the content of the document is reported as an Error
//!   diagnostic at the position of the problem, and the pass continues. The
//!   pass then still returns the structured tree. This module defines two
//!   errors of this kind, [`BlockInInline`] and [`ParbreakInInline`]. The
//!   error [`DecoratorWithoutHome`], which is caused by a faulty
//!   block-structure hook, is reported in the same way.
//! - A failure after which the pass cannot continue is returned as a
//!   [`StructureError`], and the pass returns no tree.
//!   [`StructureError::diagnostic`] returns the Error diagnostic that reports
//!   the failure: [`NestingTooDeep`] when the content is nested too deeply,
//!   [`NoWorkerThread`] when no worker thread could be created, and
//!   [`StructureFailed`] when a program or an extension is faulty.
//!
//! The pass does not panic on any input document.
//!
//! The pass returns an error type of its own, [`StructureError`], and not
//! [`RewriteError`](crate::core::stage::RewriteError), the error type of
//! rewrite stages, because the pass can be called without any stage. The
//! rewrite stage of the [`blocks` feature](crate::stdlib::features::blocks)
//! converts a [`StructureError`] into a `RewriteError` with
//! [`StructureError::diagnostic`].

use std::fmt;

use techy::core::node::{NodeBuildError, NodeTree};
use techy::error::{Diagnostic, DiagnosticInfo};
use techy::transform::RestageError;

use crate::model::names::ElementName;
use crate::lang::flm::Flm;
use crate::lang::guard::NestingTooDeep;
use crate::lang::origin::FlmDiagnostic;

// --- recovered conditions -------------------------------------------------------------

/// The error that is reported when a block is placed inside inline content
/// (id `flm.blocks.block-in-inline`).
///
/// A block is a node whose element has the block role
/// [`Block`](crate::model::aspects::BlockRole::Block), such as a list or a
/// quotation. Inline content is the content of a [content region](super) that
/// is laid out inline, without paragraphs: for instance the argument of
/// `\emph{…}`, the title of a heading, a `{…}` group, or the top level of a
/// fragment laid out [`Inline`](crate::model::doc::FragmentLayout::Inline).
///
/// Reported by the [block-structure pass](super) at the position of the block.
/// The block is kept where it is written, among the inline content. A lowering
/// rule that renders such a block differently inside inline content can test
/// the position of the block with [`stands_in_blocks`](super::stands_in_blocks).
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.blocks.block-in-inline",
    message = "Block-level element ‘{element}’ may not be placed inside inline content"
)]
pub struct BlockInInline {
    /// The type name of the element of the block, for instance `flm.defterm`.
    pub element: String,
}

/// The error that is reported when a paragraph break is placed inside inline
/// content (id `flm.blocks.parbreak-in-inline`).
///
/// A paragraph break is a blank line. Inline content is the content of a
/// [content region](super) that is laid out inline, without paragraphs: for
/// instance the argument of `\emph{…}`, the title of a heading, a `{…}` group,
/// or the top level of a fragment laid out
/// [`Inline`](crate::model::doc::FragmentLayout::Inline).
///
/// Reported by the [block-structure pass](super) at the position of the blank
/// line. The paragraph break is then read as one space.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.blocks.parbreak-in-inline",
    message = "Paragraph breaks may not be placed inside inline content"
)]
pub struct ParbreakInInline {
    /// The kind of content region that contains the paragraph break:
    ///
    /// - `group`: a `{…}` group;
    /// - `argument`: the content of an argument;
    /// - `body`: the body of an environment, or another node slot;
    /// - `fragment`: the top level of the tree;
    /// - `list`: the content of a container node inside inline content;
    /// - `run`: a run of nodes that a block-structure hook lays out inline.
    pub context: String,
}

/// Error representing a node that a block-structure hook created and did not
/// place (id `flm.blocks.decorator-without-home`).
///
/// A [block-structure hook](super::hook::BlockStructure) can create a node with
/// [`BlockStructurer::synthesize_callable`](super::hook::BlockStructurer::synthesize_callable),
/// for instance a decorator at the start of a paragraph. The hook must place
/// each node that it creates in a run of nodes that it lays out with
/// [`build_blocks`](super::hook::BlockStructurer::build_blocks) or
/// [`build_inline`](super::hook::BlockStructurer::build_inline).
///
/// A document cannot cause this error: it is caused by a faulty hook. Reported
/// by the [block-structure pass](super) when the hook returns, at the position
/// of the node for which the hook was called. The created node is dropped. This
/// error is reported as a diagnostic, and is not returned as a
/// [`StructureError`], so that the pass still returns a structured tree when one
/// hook is faulty.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.blocks.decorator-without-home",
    message = "Misconfigured block-structure hook ‘{hook}’: The hook failed to place a node for ‘{element}’"
)]
pub struct DecoratorWithoutHome {
    /// The type name of the element of the created node.
    pub element: String,
    /// The type name of the element whose hook created the node.
    pub hook: String,
}

// --- failures ---------------------------------------------------------------------------

/// Error representing a failure of the block-structure pass that is caused by
/// a faulty program or extension (id `flm.blocks.structure-failed`).
///
/// The pass fails in this way when the pass itself, the
/// [`BlockTransparent`](super::transparent::BlockTransparent) aspect of an
/// element or the [block-structure hook](super::hook::BlockStructure) of an
/// element is faulty. For instance, the pass, the aspect or the hook
/// stages nodes that techy's tree builder refuses, or the aspect or the hook
/// reports a failure of its own. Each variant of [`StructureError`] other than
/// `NestingTooDeep` and `WorkerThread` describes one such case.
///
/// A document cannot cause this error. [`StructureError::diagnostic`] returns
/// this error at the position of the root of the tree that the pass was called
/// on. The pass returns no structured tree. When the pass runs as a rewrite
/// stage, the tree is then absent from the output of the run.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.blocks.structure-failed",
    message = "{detail}"
)]
pub struct StructureFailed {
    /// The message of the diagnostic: the [`Display`](fmt::Display) text of the
    /// [`StructureError`].
    pub detail: String,
}

/// The error that is reported when the operating system fails to create a
/// worker thread for the block-structure pass (id
/// `flm.blocks.worker-thread-unavailable`).
///
/// The pass walks the tree recursively, so it runs on a worker thread, a thread
/// that is marked with the size of its stack (see [the recursion guard and
/// worker threads](crate::guide::concepts_overview#the-recursion-guard-and-worker-threads)).
/// When the calling thread is not a worker thread, the pass creates one with a
/// stack of [`WORKER_STACK_SIZE`](crate::lang::guard::WORKER_STACK_SIZE) bytes.
/// This error is reported when the operating system fails to create this
/// thread.
///
/// [`StructureError::diagnostic`] returns this error for
/// [`StructureError::WorkerThread`], at the position of the root of the tree.
/// The pass does not run and returns no structured tree.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.blocks.worker-thread-unavailable",
    message = "Failed to create a thread with a sufficiently large stack: {detail}"
)]
pub struct NoWorkerThread {
    /// The error message of the operating system.
    pub detail: String,
}

/// A `StructureError` is the error that the [block-structure pass](super::pass)
/// returns when it fails and returns no structured tree.
///
/// [`structure`](super::structure) and
/// [`structure_with_guard`](super::structure_with_guard) return this error. The
/// [`BlockTransparent`](super::transparent::BlockTransparent) aspect or the
/// [block-structure hook](super::hook::BlockStructure) of an element returns it
/// to end the pass with a failure of its own ([`StructureError::cut`],
/// [`StructureError::hook`]). The operations of
/// [`BlockCutter`](super::transparent::BlockCutter) and
/// [`BlockStructurer`](super::hook::BlockStructurer), which these aspects call,
/// also return it when they fail.
///
/// [`diagnostic`](StructureError::diagnostic) returns the Error diagnostic that
/// reports the failure.
#[derive(Debug, Clone)]
pub enum StructureError {
    /// The content is nested too deeply: the [recursion
    /// guard](crate::lang::guard) stopped the pass. The diagnostic of this error
    /// is [`NestingTooDeep`] (`flm.blocks.nesting-too-deep`).
    NestingTooDeep {
        /// techy's description of the limit that was reached.
        detail: String,
    },
    /// The operating system failed to create a worker thread, so the pass did
    /// not run. The diagnostic of this error is [`NoWorkerThread`]
    /// (`flm.blocks.worker-thread-unavailable`).
    WorkerThread {
        /// The error message of the operating system.
        detail: String,
    },
    /// techy rejected an operation that the pass itself, a
    /// [`BlockTransparent`](super::transparent::BlockTransparent) aspect or a
    /// [block-structure hook](super::hook::BlockStructure) performed through
    /// the restage context ([`StructureCx`](super::hook::StructureCx)) or its
    /// tree builder. The diagnostic of this error is [`StructureFailed`].
    ///
    /// The techy error is boxed because the type is recursive: a
    /// [`RestageError`] can contain an error of this type.
    Restage(Box<RestageError<StructureError>>),
    /// A [block-structure hook](super::hook::BlockStructure) reported a failure
    /// of its own with [`StructureError::hook`]. The diagnostic of this error is
    /// [`StructureFailed`].
    Hook {
        /// The type name of the element whose hook failed.
        element: ElementName,
        /// The description of the failure that the hook passed to
        /// [`StructureError::hook`].
        detail: String,
    },
    /// A block-structure hook called
    /// [`body_run`](super::hook::BlockStructurer::body_run) or
    /// [`with_body`](super::hook::BlockStructurer::with_body) for a node that
    /// has no body. The diagnostic of this error is [`StructureFailed`].
    ///
    /// The body of a node is the node slot that is marked as the body, such as
    /// the body of an environment (see
    /// [`FlmNodeExts`](crate::lang::flm::FlmNodeExts)). A node slot (techy's
    /// `ParsedSlot`) is a part of the content of a node outside its arguments.
    NoBody {
        /// The type name of the element of the node that has no body. This node
        /// is the node that the hook passed to `body_run` or `with_body`, which
        /// is not always the node for which the hook was called.
        element: ElementName,
    },
    /// A [`BlockTransparent`](super::transparent::BlockTransparent) aspect
    /// reported a failure of its own with [`StructureError::cut`]. This error
    /// is also returned when the aspect calls an operation of
    /// [`BlockCutter`](super::transparent::BlockCutter) with arguments that the
    /// operation rejects, for instance a part to rebuild that the node does not
    /// have. The diagnostic of this error is [`StructureFailed`].
    Cut {
        /// The type name of the element whose aspect failed.
        element: ElementName,
        /// The description of the failure.
        detail: String,
    },
}

impl StructureError {
    /// Returns a [`StructureError::Hook`] error for the element `element`,
    /// with the description `detail` of the failure.
    ///
    /// A block-structure hook returns this error to report a failure of its
    /// own, which ends the pass with no tree. To report a problem in the
    /// document and let the pass continue, a hook calls
    /// [`BlockStructurer::diagnose`](super::hook::BlockStructurer::diagnose)
    /// instead.
    ///
    /// The message of the error consists of `detail` followed by the element in
    /// brackets: `<detail> [in the block-structure hook of ‘<element>’]`.
    /// Therefore, write `detail` as a complete message, with a capital letter
    /// first and no final period, for instance `"Missing title argument"`.
    pub fn hook(element: ElementName, detail: impl Into<String>) -> StructureError {
        StructureError::Hook {
            element,
            detail: detail.into(),
        }
    }

    /// Returns a [`StructureError::Cut`] error for the element `element`, with
    /// the description `detail` of the failure.
    ///
    /// A [`BlockTransparent`](super::transparent::BlockTransparent) aspect
    /// returns this error to report a failure of its own, which ends the pass
    /// with no tree. To report a problem in the document and let the pass
    /// continue, an aspect calls
    /// [`BlockCutter::diagnose`](super::transparent::BlockCutter::diagnose)
    /// instead.
    ///
    /// The message of the error consists of `detail` followed by the element in
    /// brackets: `<detail> [in the block-transparent aspect of ‘<element>’]`.
    /// Therefore, write `detail` as a complete message, with a capital letter
    /// first and no final period, for instance `"Missing content argument"`.
    pub fn cut(element: ElementName, detail: impl Into<String>) -> StructureError {
        StructureError::Cut {
            element,
            detail: detail.into(),
        }
    }

    /// Returns the Error diagnostic that reports this error, at the position
    /// of the root of `tree`, the tree that the pass was called on.
    ///
    /// The condition of the diagnostic is [`NestingTooDeep`] for
    /// [`StructureError::NestingTooDeep`], [`NoWorkerThread`] for
    /// [`StructureError::WorkerThread`], and [`StructureFailed`] for every
    /// other variant. The message of [`StructureFailed`] is the
    /// [`Display`](fmt::Display) text of this error.
    ///
    /// A rewrite stage records this diagnostic in place of the tree.
    pub fn diagnostic(&self, tree: &NodeTree<Flm>) -> FlmDiagnostic {
        let span = tree.root().span().clone();
        match self {
            StructureError::NestingTooDeep { detail } => {
                Diagnostic::error(NestingTooDeep::new(detail.clone()), span)
            }
            StructureError::WorkerThread { detail } => {
                Diagnostic::error(NoWorkerThread::new(detail.clone()), span)
            }
            other => Diagnostic::error(StructureFailed::new(other.to_string()), span),
        }
    }
}

impl fmt::Display for StructureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StructureError::NestingTooDeep { detail } => {
                write!(f, "Content too deeply nested: {detail}")
            }
            StructureError::WorkerThread { detail } => {
                write!(f, "The operating system failed to create a thread with a sufficiently large stack: {detail}")
            }
            StructureError::Restage(error) => write!(f, "{error} [in the block-structure pass]"),
            StructureError::Hook { element, detail } => {
                write!(
                    f,
                    "{detail} [in the block-structure hook of ‘{element}’]"
                )
            }
            StructureError::NoBody { element } => {
                write!(
                    f,
                    "Misconfigured block-structure hook: ‘{element}’ has no body"
                )
            }
            StructureError::Cut { element, detail } => {
                write!(f, "{detail} [in the block-transparent aspect of ‘{element}’]")
            }
        }
    }
}

impl std::error::Error for StructureError {}

impl From<RestageError<StructureError>> for StructureError {
    /// Converts the error of a techy restage, the walk that builds a new tree
    /// from an old one, into a `StructureError`.
    ///
    /// An error that the visitor of the walk returned
    /// ([`RestageError::Visitor`]) is returned unchanged. A stop by the
    /// recursion guard becomes [`StructureError::NestingTooDeep`]. Every other
    /// error becomes [`StructureError::Restage`].
    fn from(error: RestageError<StructureError>) -> StructureError {
        match error {
            RestageError::Visitor(error) => error,
            RestageError::DescentLimitExceeded { detail, .. } => {
                StructureError::NestingTooDeep { detail }
            }
            other => StructureError::Restage(Box::new(other)),
        }
    }
}

impl From<NodeBuildError> for StructureError {
    /// Wraps a failure of techy's tree builder as
    /// [`Restage`](StructureError::Restage).
    fn from(error: NodeBuildError) -> StructureError {
        StructureError::Restage(Box::new(RestageError::Build(error)))
    }
}
