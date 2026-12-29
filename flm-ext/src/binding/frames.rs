//! The thread's frames: the state of the calls of extensions running on this
//! thread, innermost last. A call is a handler call, or the load of an instance
//! ([`run_load`](super::run_load)): the evaluation of a script's modules and its
//! default export, or a guest's load entry (`define`, `packages`). The one
//! module of the crate's shared binding code whose own code holds `unsafe`
//! (invariant 5 lists every site of the crate).
//!
//! # Why
//!
//! A native function the engine calls (the glue) must reach the call's handle
//! table, which lives on the stack of the Rust function running the handler
//! (or the load).
//! A closure given to rquickjs's `Function::new` cannot borrow it (its bound is
//! the `'js` lifetime of `Context::with`'s closure, which a borrow from outside
//! cannot be proven to outlive), and `Context::with` cannot be entered again on
//! a thread while it runs (it borrows the runtime's `RefCell` mutably). So the
//! running call is recorded here, on a thread-local stack, as a pointer whose
//! lifetime is erased: the table. (The live context a nested entry into a
//! QuickJS engine needs is kept by that engine itself, not by a frame.) The
//! engines `wasm` and `native` use the same frames: a guest's request reaches
//! the table of the call it was sent from through them, while the guest is
//! suspended in its request (in the import `flm.call`; compiled into the
//! program, in the guest client's `abi::typed`, the typed route of a
//! request, and `abi::in_frame`, that of a lending).
//!
//! # The invariants that make the `unsafe` blocks sound
//!
//! 1. A frame is pushed by [`enter`], after the table exists, and popped
//!    by [`enter`]'s guard before it goes away (also when the closure
//!    unwinds): for a handler call, inside [`Binding::enter`]'s closure (the
//!    one `with_engine` runs, for QuickJS); for a load, by
//!    [`run_load`](super::run_load). The table outlives [`enter`] (it is on
//!    the stack of the function that calls [`enter`]).
//! 2. Only the innermost frame's table is read, and only for a native of the
//!    frame's own extension: [`innermost`] compares the loaded extension
//!    that sent the native with the frame's ([`Binding::id`]) before it
//!    borrows the table. A nested handler call on this thread, and the load
//!    of an instance it needs, can only start
//!    from inside a native call of the innermost frame (`flm-core` calls the
//!    next handler from within the method the glue dispatched), so the outer
//!    frame's table is used by no other code while the inner frame is live.
//!    [`innermost`] releases the frame stack's borrow before it runs its
//!    closure, so a nested call can push its frame. The closure runs no code
//!    of the extension (JavaScript, a guest's WebAssembly, or a native
//!    extension's Rust) of the frame it reads: an extension's code runs again
//!    only in a nested handler call or a nested load, which pushes a frame of
//!    its own (with its own table). A request of the guest client's typed
//!    route runs inside the closure where the dispatcher's `call` runs for one sent as
//!    JSON: its conversions of the guest's values and the API's call, which
//!    may start a nested handler call (with its own frame). A lending of the
//!    typed route runs there too, where a lending native runs for one sent
//!    as JSON: the native's body builds the host's handler object over the
//!    frame's registration, and the API method that takes it is called in
//!    the same closure. Either body takes the guest's values prepared before
//!    the closure (an `impl Into` value converted, an `impl IntoIterator`
//!    collected, a recorded object's declaration, policy or name read, each
//!    of which may run the extension's code), and borrows a value that may
//!    hold the extension's handler objects, which is dropped after the
//!    closure ends. One case runs extension code inside the closure with no
//!    new frame: natively, the `Drop` of an object a native extension's
//!    instance recorded is the extension's code too, and the engine `native`
//!    drops an instance outside its entries (after a panic, at the outermost
//!    entry into it, possibly inside another extension's native; an instance
//!    of an extension no longer held; an instance whose `define` failed, or
//!    whose load's `packages` failed), with the instance's own state current,
//!    so that its natives are its own loaded extension's. No call of that
//!    loaded extension runs on the thread then (`native/instance.rs`,
//!    "Dropping an instance"), so such a native finds a frame of a different
//!    loaded extension innermost (or no frame), and [`innermost`] refuses it
//!    without borrowing the table.
//!
//!    So no two `&mut` to one table are ever live.
//! 3. An entry of a table borrows only what lives for the whole call.
//!    [`innermost`]'s closure is generic over the table's lifetime as well
//!    as the borrow's, so it can lend into the table only owned data or what it
//!    takes from the table's own entries: never a borrow of the frame's
//!    registration, which ends with the closure.
//! 4. Nothing is `Send`: the frame stack is thread-local; a frame never leaves
//!    its thread; the raw pointer keeps the erased frame out of `Send` by
//!    construction.
//! 5. `grep -rn unsafe flm-ext/src` finds the block of [`innermost`] here,
//!    `quickjs/engine.rs`'s one call of `Ctx::from_raw` in `reenter` (the
//!    engine's live context, whose own invariant is stated there), and the
//!    allocator `Limited` of `quickjs/memory.rs`; and, compiled only for
//!    `wasm32` without the feature `native`, the guest client's import block
//!    in `guest/abi.rs` (`unsafe extern "C"`, its two functions declared
//!    `safe`, whose account is given there),
//!    and, in an extension's crate, the attribute `#[unsafe(no_mangle)]` on
//!    the four exports the guest client's macro `extension!` writes
//!    (`guest/mod.rs`), each a call of a safe function of `guest/abi.rs`,
//!    and the attribute `#[unsafe(link_section = "flmextensions")]` on the
//!    static of plain bytes the macro `collection::record!` writes
//!    (`collection.rs`, whose account is given there); the adapter, the API
//!    and the runtime hold none.
//!
//! [`Binding::enter`]: super::Binding::enter
//! [`Binding::id`]: super::Binding::id

use std::cell::{Cell, RefCell};

use super::Registration;
use crate::adapter::handles::CallTable;

/// One call of an extension on this thread: a handler call, or the load of an
/// instance. Lives on the stack of the function that runs the call; the frame
/// stack holds its table's pointer meanwhile. `'f` is the borrow of the table,
/// `'c` the call's lifetime (the table's).
pub(crate) struct Frame<'f, 'c> {
    /// The loaded extension's number ([`Binding::id`](super::Binding::id)).
    load: u64,
    /// The registration a handler call belongs to: the extension, the package,
    /// the feature, the configuration. `None` for a load, which belongs to no
    /// feature.
    registration: Option<Registration>,
    /// The call's handle table.
    table: &'f mut CallTable<'c>,
}

impl<'f, 'c> Frame<'f, 'c> {
    /// The frame of a handler call of `registration`, whose table is `table`.
    pub(crate) fn of_handler(registration: Registration, table: &'f mut CallTable<'c>) -> Frame<'f, 'c> {
        Frame { load: registration.binding.id(), registration: Some(registration), table }
    }

    /// The frame of the load of an instance of the loaded extension of number
    /// `load`, whose table is `table`.
    pub(crate) fn of_load(load: u64, table: &'f mut CallTable<'c>) -> Frame<'f, 'c> {
        Frame { load, registration: None, table }
    }
}

/// What [`with_registration`] hands its closure: the innermost frame, a
/// handler call's, its table borrowed for the closure's run. `'v` is the
/// view's lifetime, `'c` the table's (the call's), which the closure cannot
/// name (invariant 3).
pub(crate) struct FrameView<'v, 'c> {
    /// The registration the call belongs to.
    pub registration: &'v Registration,
    /// The call's handle table.
    pub table: &'v mut CallTable<'c>,
}

/// A frame with its lifetimes erased, as the frame stack holds it.
struct ErasedFrame {
    load: u64,
    registration: Option<Registration>,
    table: *mut CallTable<'static>,
}

thread_local! {
    /// The frames of the calls of extensions running on this thread, innermost last.
    static FRAMES: RefCell<Vec<ErasedFrame>> = const { RefCell::new(Vec::new()) };
    /// The next call number on this thread.
    static NEXT_CALL: Cell<u64> = const { Cell::new(1) };
}

/// Pops the innermost frame when dropped.
struct PopGuard;

impl Drop for PopGuard {
    fn drop(&mut self) {
        FRAMES.with(|frames| {
            frames.borrow_mut().pop();
        });
    }
}

/// Pushes `frame`, runs `f`, pops the frame (also when `f` unwinds: a guard).
pub(crate) fn enter<R>(frame: Frame<'_, '_>, f: impl FnOnce() -> R) -> R {
    // Erasing the lifetimes is a pointer cast; nothing else changes. The
    // pointer is dereferenced only by `innermost`, under invariants 1 to 3.
    let table = (frame.table as *mut CallTable<'_>).cast::<CallTable<'static>>();
    FRAMES.with(|frames| {
        frames.borrow_mut().push(ErasedFrame { load: frame.load, registration: frame.registration, table });
    });
    let _guard = PopGuard;
    f()
}

/// Runs `f` on the table of the innermost frame, for a native that the loaded
/// extension of number `load` ([`Binding::id`](super::Binding::id)) sent:
/// `None` when no call of an extension runs on this thread, or when the
/// innermost one is a call of another loaded extension (a native that the
/// `Drop` of an object of `load` sends inside that call, say).
pub(crate) fn with_current<R>(load: u64, f: impl for<'c> FnOnce(&mut CallTable<'c>) -> R) -> Option<R> {
    innermost(load, |_, table| f(table))
}

/// [`with_current`] for what belongs to a feature's registration, the lending
/// of a handler object: `f` receives the registration of the innermost frame
/// with its table. `None` also when that frame is a load's, which has no
/// registration.
pub(crate) fn with_registration<R>(load: u64, f: impl for<'v, 'c> FnOnce(&mut FrameView<'v, 'c>) -> R) -> Option<R> {
    innermost(load, |registration, table| registration.map(|registration| f(&mut FrameView { registration, table }))).flatten()
}

/// Runs `f` on the innermost frame's registration, if it has one, and table,
/// when that frame is a call of the loaded extension of number `load`. The
/// loaded extensions are compared before the frame's table is borrowed
/// (invariant 2).
fn innermost<R>(load: u64, f: impl for<'v, 'c> FnOnce(Option<&'v Registration>, &'v mut CallTable<'c>) -> R) -> Option<R> {
    // Copy what `f` needs and release the borrow of the frame stack, so
    // that a nested call started from within `f` can push its frame.
    let (registration, table) = FRAMES.with(|frames| {
        frames.borrow().last().filter(|top| top.load == load).map(|top| (top.registration.clone(), top.table))
    })?;
    // SAFETY: `table` points to the table of the innermost frame, which is
    // live: the frame was pushed by `enter` after the table was created and is
    // popped by `enter`'s guard before the table goes away (invariant 1). The
    // innermost frame's table is the only one in use (invariant 2): the native
    // was sent by the frame's own extension (checked above), whose code that
    // sent it is suspended in this frame's call, so no other reference to the
    // table exists while `f` runs; `f` runs no code of this frame's extension,
    // which runs again only in a nested frame pushed from within `f`, whose
    // own table is a different one, and a native that another extension sends
    // from within `f` (an object dropped there) is refused above, before any
    // borrow. The borrow's lifetime is local to this call, and the table's
    // lifetime parameter is one `f` cannot name: `f` is generic over both
    // (invariant 3), so it can neither keep the reference beyond its own run
    // nor lend into the table anything that does not live as long as the
    // table's own entries.
    let table: &mut CallTable<'_> = unsafe { &mut *table.cast::<CallTable<'_>>() };
    Some(f(registration.as_ref(), table))
}

/// A fresh call number on this thread.
pub(crate) fn next_call() -> u64 {
    NEXT_CALL.with(|next| {
        let call = next.get();
        next.set(call.wrapping_add(1));
        call
    })
}
