//! This module provides the recursion guard of FLM, which reports an error for
//! deeply nested content before the content overflows the stack, along with the
//! worker threads on which every guarded operation runs.
//!
//! Parsing, traversing, rewriting and serializing a tree are recursive
//! operations, so deeply nested content uses much stack. A stack overflow ends
//! the process, and the program that embeds FLM cannot recover from it. To
//! prevent the overflow, techy provides a *descent guard*: the guard measures
//! the stack that a recursive operation has used since it started, and stops the
//! operation when this amount exceeds a budget. The operation then reports an
//! error, for instance [`NestingTooDeep`] (`flm.blocks.nesting-too-deep`) for a
//! parse. See also [the recursion guard and worker
//! threads](crate::guide::concepts_overview#the-recursion-guard-and-worker-threads).
//!
//! # Guarded construction
//!
//! techy's default budget is small, and the budget of a language or of a
//! traversal can only be set when the language or the traversal is constructed.
//! FLM therefore constructs every recursive operation with one of the following
//! functions of this module, which install the guard:
//!
//! - [`language`], for parsing;
//! - [`walker`], [`restager`] and [`recomposer`], for traversals of a tree;
//! - [`serde_session`], for serialization.
//!
//! The limit is selected with the [`GuardPolicy`] argument that each function
//! takes.
//! [`GuardPolicy::StackBudget`] limits the stack use and is the policy for
//! normal use. [`GuardPolicy::DepthLimit`] limits the number of nested descents
//! and is used in tests only.
//!
//! # The worker-thread requirement
//!
//! The guard cannot ask the operating system how much stack a thread has.
//! Whoever creates a thread for guarded operations therefore declares the
//! thread's stack once, where the thread starts, with [`mark_worker_thread`]
//! and a [`WorkerStack`]. A thread marked in this way is a *worker thread*.
//! Every guarded operation must run on a worker thread.
//!
//! The declared stack has three parts, and each is stated by the party that
//! knows it:
//!
//! - The *reserved share* is for what the host runs on the thread outside the
//!   guarded operations, such as the stack of a JavaScript engine that a
//!   handler runs on. The host states it, in bytes
//!   ([`WorkerStack::with_reserved`]). If the host states none, the reserved
//!   share is one quarter of the declared size ([`WorkerStack::new`]).
//! - The *library's margin* is for the library's own work that the guard does
//!   not measure: the work between two checks of the guard, and the report of a
//!   refusal. The library states it, and takes it off in every case, so that
//!   deep content is refused rather than overflowing the stack even with a
//!   reserved share of zero.
//! - The rest is for the guarded operations, which together use at most that
//!   much, measured from the place where the thread was marked. Each guarded
//!   operation therefore gets, as its budget, the stack that remains on the
//!   thread when it starts, less the reserved share and the margin: an
//!   operation started inside another one gets less than one started at the top
//!   of the thread.
//!
//! On a thread that is not marked, a guarded operation gets techy's small
//! default budget (250 KiB), which fits in the stack of an ordinary thread but
//! refuses content that is only moderately nested.
//!
//! The entry points of the library meet this requirement for their callers. They
//! run each guarded operation through [`on_worker_thread`], which runs the
//! operation on the current thread if this thread is marked as a worker thread,
//! and otherwise on a new thread of [`WORKER_STACK_SIZE`] bytes of stack, marked
//! with this size and the default reserved share. The [parse functions](crate::lang::parse),
//! the [rewrite passes](crate::lang::rewrites), the run of a plan
//! ([`Run`](crate::core::run::Run)) and the emitters of the standard backends work
//! in this way. A program that embeds FLM therefore does not need to create
//! worker threads.
//!
//! If you construct a guarded operation with a function of this module, or if
//! you call [`copy_run_into_value`](crate::lang::copy::copy_run_into_value), run
//! the operation inside [`on_worker_thread`].
//!
//! # A host with one thread
//!
//! A program that cannot create threads, such as a WebAssembly module, marks
//! its one thread itself: call [`mark_worker_thread`] once, with the stack of
//! the thread, before the first call of the host into the library (where the
//! thread starts, or at the entry of that first call). Marking the thread again
//! at the entry of a later call is also allowed, and replaces the declaration.
//! [`on_worker_thread`] then runs every operation in place, and no thread is
//! created. The size declared is at most the stack that is really available
//! below the place of the mark; a WebAssembly module states the size that it is
//! linked with (the linker's `-z stack-size`), from the same number that the
//! build script gives to the linker. The reserved share declared is what the
//! host's extensions need on that stack, which the host measures in its
//! engine; a host that runs no JavaScript extension can declare a reserved
//! share of zero.
//!
//! On `wasm32`, the guard measures the addresses of local variables. These lie
//! in the stack inside the module's linear memory, so the guard protects that
//! stack. It does not see the call stack of the engine that runs the module, so
//! the host chooses a stack small enough that the guard refuses deep content
//! before the engine's call stack is used up, and verifies this in its engine.
//! The host links the stack that the guarded work needs together with the
//! reserved share that it declares.
//!
//! # Content that exceeds the limit
//!
//! When the guard stops an operation, the operation does not panic. It reports
//! an error and produces no result. For instance, a parse returns
//! [`FragmentError::NestingTooDeep`](crate::lang::FragmentError::NestingTooDeep),
//! which contains the error [`NestingTooDeep`]. A rewrite pass records the same
//! error, and the tree that the pass was rewriting is absent from the output of
//! the run.

use std::cell::Cell;
use std::thread;

use techy::core::Language;
use techy::core::StdDescentGuardInit;
use techy::error::DiagnosticInfo;
use techy::recompose::TreeRecomposer;
use techy::serialize::{SerdeSession, SerializableLang};
use techy::transform::TreeRestager;
use techy::visit::TreeWalker;

use crate::lang::flm::Flm;

/// The stack size of the threads that the library creates for guarded
/// operations, in bytes (64 MiB).
///
/// [`run_with_worker_stack`] and the thread pool of the runner create their
/// threads with this much stack, and mark them with this size and the default
/// reserved share (see [the
/// worker-thread requirement](self#the-worker-thread-requirement)).
pub const WORKER_STACK_SIZE: usize = 64 * 1024 * 1024;

/// The stack that the library keeps for its own work that the recursion guard
/// does not measure, in bytes: the work between two checks of the guard, and
/// the report of a refusal. Taken off every budget, whatever the reserved share.
const LIBRARY_MARGIN: usize = 256 * 1024;

/// A `WorkerStack` is what a worker thread declares about its stack: its size,
/// and the reserved share of it that guarded operations leave unused, both in
/// bytes.
///
/// The reserved share is for what the host runs on the thread outside the
/// guarded operations, such as the stack of a JavaScript engine that a handler
/// runs on. Pass the declaration to [`mark_worker_thread`]; [`worker_stack`]
/// answers it back (see [the worker-thread
/// requirement](self#the-worker-thread-requirement)).
///
/// No value is refused. A reserved share as large as the declared size leaves
/// no budget to guarded operations, and the recursion guard then refuses all
/// nesting.
///
/// ```
/// use flm_core::lang::guard::WorkerStack;
///
/// let stack = WorkerStack::new(8 * 1024 * 1024).with_reserved(0);
/// assert_eq!(stack.size(), 8 * 1024 * 1024);
/// assert_eq!(stack.reserved(), 0);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkerStack {
    size: usize,
    reserved: usize,
}

impl WorkerStack {
    /// Returns a stack of `size` bytes, with a reserved share of one quarter of
    /// it.
    pub const fn new(size: usize) -> WorkerStack {
        WorkerStack { size, reserved: size / 4 }
    }

    /// Returns the same stack with a reserved share of `reserved` bytes.
    pub const fn with_reserved(self, reserved: usize) -> WorkerStack {
        WorkerStack { reserved, ..self }
    }

    /// Returns the declared size of the stack, in bytes.
    pub const fn size(&self) -> usize {
        self.size
    }

    /// Returns the reserved share of the stack, in bytes.
    pub const fn reserved(&self) -> usize {
        self.reserved
    }
}

/// The stack that a worker thread declares, and the stack position where the
/// thread was marked.
#[derive(Debug, Clone, Copy)]
struct DeclaredStack {
    /// The declaration passed to [`mark_worker_thread`].
    stack: WorkerStack,
    /// The stack position recorded by [`mark_worker_thread`].
    top: usize,
}

thread_local! {
    /// The stack that the current thread declares; `None` on a thread that is
    /// not marked as a worker thread.
    static DECLARED_STACK: Cell<Option<DeclaredStack>> = const { Cell::new(None) };
}

/// Returns the address of a local of its own frame, as the current stack
/// position. Never inlined, so that the local lies in a frame of its own below
/// the caller's.
#[inline(never)]
fn stack_position() -> usize {
    let marker = 0u8;
    std::hint::black_box(&marker as *const u8 as usize)
}

/// Marks the current thread as a worker thread with the declared `stack`.
/// [`on_worker_thread`] then runs guarded operations directly on this thread,
/// and their budget is derived from `stack`.
///
/// The current stack position is recorded as the top of the thread's stack:
/// guarded operations together use at most the declared size less the reserved
/// share and the library's margin, measured from this place. Call this function
/// where the thread starts, or at the entry of the host's call into the
/// library, and never inside a guarded operation. The declared size must be at
/// most the stack that is really available below that place, for instance the
/// size given to `std::thread::Builder::stack_size`, to the corresponding
/// setting of a thread pool, or to the linker of a WebAssembly module. With a
/// larger value, a guarded operation can overflow the stack before the
/// recursion guard stops it (see [the worker-thread
/// requirement](self#the-worker-thread-requirement)). A small size, or a large
/// reserved share, is safe: the guard then refuses content that is less deeply
/// nested.
///
/// Marking a thread again replaces its declaration. [`run_with_worker_stack`]
/// marks the thread that it creates, so you do not need to call this function
/// on that thread.
///
/// ```
/// use flm_core::lang::guard::{self, WorkerStack};
///
/// let stack = WorkerStack::new(16 * 1024 * 1024).with_reserved(4 * 1024 * 1024);
/// let declared = std::thread::Builder::new()
///     .stack_size(stack.size())
///     .spawn(move || {
///         guard::mark_worker_thread(stack);
///         guard::worker_stack()
///     })
///     .unwrap()
///     .join()
///     .unwrap();
/// assert_eq!(declared, Some(stack));
/// ```
pub fn mark_worker_thread(stack: WorkerStack) {
    let top = stack_position();
    DECLARED_STACK.with(|declared| declared.set(Some(DeclaredStack { stack, top })));
}

/// Returns the stack that the current thread declared with
/// [`mark_worker_thread`], or `None` if the current thread is not marked as a
/// worker thread.
pub fn worker_stack() -> Option<WorkerStack> {
    DECLARED_STACK.with(|declared| declared.get()).map(|declared| declared.stack)
}

/// Returns the stack, in bytes, that remains on the current thread for guarded
/// operations: the declared size, less the stack used since the thread was
/// marked, less the reserved share, less [`LIBRARY_MARGIN`], saturating at
/// zero. Returns `None` if the current thread is not marked as a worker thread.
///
/// The distance between the two positions is taken as an absolute difference,
/// so no direction of stack growth is assumed.
pub(crate) fn stack_budget() -> Option<usize> {
    let declared = DECLARED_STACK.with(|declared| declared.get())?;
    let used = declared.top.abs_diff(stack_position());
    Some(
        declared
            .stack
            .size()
            .saturating_sub(used)
            .saturating_sub(declared.stack.reserved())
            .saturating_sub(LIBRARY_MARGIN),
    )
}

/// Returns the number of levels that a recursive walk started here may open
/// when one level uses at most `level_stack` bytes of stack: [`stack_budget`]
/// divided by `level_stack`, or zero if the current thread is not marked as a
/// worker thread.
///
/// The emitters, which count their own levels rather than use the guard of
/// techy, read their limit with it once, when a walk starts.
pub(crate) fn levels_within_budget(level_stack: usize) -> usize {
    stack_budget().map_or(0, |budget| budget / level_stack)
}

/// Runs `f` on a worker thread and returns its result.
///
/// If the current thread is marked as a worker thread ([`worker_stack`]
/// answers a declaration), `f` runs on the current thread. Otherwise, `f` runs on a
/// new thread created with [`run_with_worker_stack`].
///
/// The entry points of the library call this function before they run a
/// guarded operation (see [the worker-thread
/// requirement](self#the-worker-thread-requirement)). Call it yourself around a
/// guarded operation that you construct with the functions of this module.
///
/// # Errors
///
/// Returns the error of the operating system if a new thread is needed and the
/// operating system fails to create it. In this case, `f` does not run.
///
/// # Panics
///
/// A panic inside `f` propagates to the caller, on whichever thread `f` ran.
pub fn on_worker_thread<T, F>(f: F) -> std::io::Result<T>
where
    T: Send,
    F: FnOnce() -> T + Send,
{
    if worker_stack().is_some() {
        Ok(f())
    } else {
        run_with_worker_stack(f)
    }
}

/// The error that is reported when content is nested too deeply to be
/// processed (`flm.blocks.nesting-too-deep`).
///
/// Reported by a parse and by the rewrite passes when the recursion guard stops
/// them (see the [module documentation](self)).
///
/// A parse that reports this error returns no fragment. When a rewrite pass
/// reports this error, the tree that the pass was rewriting is absent from the
/// output of the run.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.blocks.nesting-too-deep",
    message = "Content too deeply nested: {detail}"
)]
pub struct NestingTooDeep {
    /// techy's description of the limit that was reached.
    pub detail: String,
}

/// A `GuardPolicy` is the kind of limit that the recursion guard sets on a
/// guarded operation. The default policy,
/// [`StackBudget`](GuardPolicy::StackBudget), is the policy for normal use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GuardPolicy {
    /// Stops the operation once it has used the stack that remained for
    /// guarded operations on its thread when it started (see [the
    /// worker-thread requirement](self#the-worker-thread-requirement)).
    #[default]
    StackBudget,
    /// Stops the operation when it would open more than the given number of
    /// descents at the same time. A parse opens about two descents for each
    /// level of nesting, and a traversal opens one descent for each level of the
    /// tree.
    ///
    /// Use this policy in tests only. It stops an operation at the same input on
    /// every platform and with every build profile, which a test needs. However,
    /// the number of descents does not measure the stack that each level uses, so
    /// this policy does not protect against a stack overflow.
    DepthLimit(usize),
}

impl GuardPolicy {
    /// Returns this policy as a [`StdDescentGuardInit`], the configuration of
    /// the descent guard that techy's constructors take.
    ///
    /// For [`StackBudget`](GuardPolicy::StackBudget), the budget is resolved on
    /// the thread that runs the operation, when the operation starts: it is the
    /// stack that remains there for guarded operations, less techy's own
    /// headroom, or techy's default budget on a thread that is not marked as a
    /// worker thread (see [the worker-thread
    /// requirement](self#the-worker-thread-requirement)).
    pub fn init(self) -> StdDescentGuardInit {
        match self {
            GuardPolicy::StackBudget => StdDescentGuardInit::computed_stack_budget(stack_budget),
            GuardPolicy::DepthLimit(levels) => StdDescentGuardInit::depth_limit(levels),
        }
    }
}

/// Returns `language` with a recursion guard that applies `policy` to every
/// parse with this language.
///
/// [`build_language`](crate::lang::build_language) calls this function on the
/// language that it builds.
pub fn language(language: Language<Flm>, policy: GuardPolicy) -> Language<Flm> {
    language.with_descent_guard_init(policy.init())
}

/// Returns a [`TreeWalker`] for `visitor`, with a recursion guard that applies
/// `policy`.
///
/// A tree walker traverses a tree without changing it. Use this function in
/// place of `TreeWalker::new`, which installs techy's small default budget.
pub fn walker<V: ?Sized>(visitor: &mut V, policy: GuardPolicy) -> TreeWalker<'_, V> {
    TreeWalker::new(visitor).with_descent_guard_init(policy.init())
}

/// Returns a [`TreeRestager`] for `visitor`, with a recursion guard that
/// applies `policy`.
///
/// A tree restager traverses a tree and builds a new tree from it, with
/// changes applied. Use this function in place of `TreeRestager::new`, which
/// installs techy's small default budget.
pub fn restager<V: ?Sized>(visitor: &mut V, policy: GuardPolicy) -> TreeRestager<'_, V> {
    TreeRestager::new(visitor).with_descent_guard_init(policy.init())
}

/// Returns a [`TreeRecomposer`] for `recomposer`, with a recursion guard that
/// applies `policy`.
///
/// A tree recomposer traverses a tree and combines it into one value, for
/// instance a string of source text. Use this function in place of
/// `TreeRecomposer::new`, which installs techy's small default budget.
pub fn recomposer<R: ?Sized>(recomposer: &mut R, policy: GuardPolicy) -> TreeRecomposer<'_, R> {
    TreeRecomposer::new(recomposer).with_descent_guard_init(policy.init())
}

/// Returns `session` with a recursion guard that applies `policy` when the
/// session serializes or deserializes a tree.
pub fn serde_session<L: SerializableLang>(
    session: SerdeSession<L>,
    policy: GuardPolicy,
) -> SerdeSession<L> {
    session.with_descent_guard_init(policy.init())
}

/// Runs `f` on a new worker thread and returns its result.
///
/// The new thread is created with [`WORKER_STACK_SIZE`] bytes of stack, and it
/// is marked as a worker thread with this size and the default reserved share
/// (`WorkerStack::new(WORKER_STACK_SIZE)`, [`mark_worker_thread`]) as its first
/// action. This function always creates a thread. In most cases, prefer
/// [`on_worker_thread`], which creates a thread only if the current thread is
/// not a worker thread.
///
/// # Errors
///
/// Returns the error of the operating system if the operating system fails to
/// create the thread. In this case, `f` does not run.
///
/// # Panics
///
/// A panic inside `f` is caught on the new thread and resumed on the calling
/// thread. The caller therefore observes the panic as if `f` had run on the
/// calling thread.
pub fn run_with_worker_stack<T, F>(f: F) -> std::io::Result<T>
where
    T: Send,
    F: FnOnce() -> T + Send,
{
    thread::scope(|scope| {
        let handle = thread::Builder::new().stack_size(WORKER_STACK_SIZE).spawn_scoped(scope, || {
            mark_worker_thread(WorkerStack::new(WORKER_STACK_SIZE));
            f()
        })?;
        match handle.join() {
            Ok(value) => Ok(value),
            Err(payload) => std::panic::resume_unwind(payload),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worker_run_returns_its_value() {
        assert_eq!(run_with_worker_stack(|| 41 + 1).unwrap(), 42);
    }

    #[test]
    fn a_worker_run_is_marked_and_the_caller_is_not() {
        assert_eq!(worker_stack(), None);
        let declared = run_with_worker_stack(worker_stack).unwrap().unwrap();
        assert_eq!(declared.size(), WORKER_STACK_SIZE);
        assert_eq!(worker_stack(), None);
    }

    /// Marks the current thread with `stack` and answers what it declares and
    /// its budget, on a thread of the library.
    fn marked_with(stack: WorkerStack) -> (Option<WorkerStack>, usize) {
        run_with_worker_stack(move || {
            mark_worker_thread(stack);
            (worker_stack(), stack_budget().unwrap())
        })
        .unwrap()
    }

    #[test]
    fn a_thread_answers_the_declaration_that_it_made() {
        let default = WorkerStack::new(WORKER_STACK_SIZE);
        assert_eq!(marked_with(default).0, Some(default));
        let given = WorkerStack::new(WORKER_STACK_SIZE).with_reserved(1024 * 1024);
        let declared = marked_with(given).0.unwrap();
        assert_eq!(declared, given);
        assert_eq!(declared.size(), WORKER_STACK_SIZE);
        assert_eq!(declared.reserved(), 1024 * 1024);
    }

    #[test]
    fn a_larger_reserved_share_gives_a_smaller_budget() {
        let small = marked_with(WorkerStack::new(WORKER_STACK_SIZE).with_reserved(1024 * 1024)).1;
        let large =
            marked_with(WorkerStack::new(WORKER_STACK_SIZE).with_reserved(16 * 1024 * 1024)).1;
        assert!(large < small, "{large} is not below {small}");
    }

    #[test]
    fn a_reserved_share_of_the_whole_size_leaves_no_budget() {
        let whole = WorkerStack::new(WORKER_STACK_SIZE).with_reserved(WORKER_STACK_SIZE);
        assert_eq!(marked_with(whole).1, 0);
    }

    #[test]
    fn a_marked_thread_runs_the_closure_in_place() {
        let outside = thread::current().id();
        let (ran_on, spawned) = run_with_worker_stack(|| {
            let inner = thread::current().id();
            let ran_on = on_worker_thread(|| thread::current().id()).unwrap();
            (ran_on == inner, inner != outside)
        })
        .unwrap();
        assert!(ran_on);
        assert!(spawned);
    }

    #[test]
    fn a_thread_that_is_not_marked_has_no_budget() {
        assert_eq!(stack_budget(), None);
    }

    /// Descends `levels` frames of about 1 KiB each, then answers the budget.
    #[inline(never)]
    fn budget_below(levels: usize) -> Option<usize> {
        let frame = std::hint::black_box([0u8; 1024]);
        if levels == 0 {
            stack_budget()
        } else {
            let budget = budget_below(levels - 1);
            std::hint::black_box(&frame);
            budget
        }
    }

    #[test]
    fn an_operation_started_deeper_gets_a_smaller_budget() {
        let (top, deep) =
            run_with_worker_stack(|| (stack_budget().unwrap(), budget_below(64).unwrap())).unwrap();
        assert!(deep < top, "{deep} is not below {top}");
        assert!(top <= WORKER_STACK_SIZE);
    }
}
