//! A build on one thread: a program that builds this crate without its feature `parallel`
//! marks its thread as a worker thread, and each step of the build runs in place on it.
//!
//! Compiled only without the feature `parallel`. What the test needs is a build of
//! `flm-core` without its own feature `parallel`, and cargo joins the features that all
//! the crates a command builds ask for: run it with a command that selects this package
//! alone,
//!
//! ```text
//! cargo test -p flm-host --no-default-features --features session --test one_thread
//! ```
//!
//! A command that also builds a crate turning on the default features of `flm-core` (the
//! program `flm`, or the tests of `flm-info`) builds the library with its thread pool, and
//! the test then fails on a call from a thread of the pool.

#![cfg(not(feature = "parallel"))]

use std::sync::{Arc, Mutex};
use std::thread::{self, ThreadId};

use flm_core::lang::guard::{WORKER_STACK_SIZE, WorkerStack, mark_worker_thread};
use flm_core::progress::{Kind, Observer, RowSnapshot, Scope, Sheet};
use flm_host::files::MemoryFiles;
use flm_host::output::{NamedFile, Naming, OutputError, Sink};
use flm_host::seed::MathChoice;
use flm_host::session::{Input, Request, build, prepare};

/// The threads that called into the sink or the observer, one entry for each call.
#[derive(Default)]
struct Callers(Mutex<Vec<ThreadId>>);

impl Callers {
    /// Records a call from the current thread.
    fn record(&self) {
        self.0.lock().expect("the list of callers").push(thread::current().id());
    }

    /// The threads recorded, one entry for each call.
    fn threads(&self) -> Vec<ThreadId> {
        self.0.lock().expect("the list of callers").clone()
    }
}

/// A sink that keeps the paths of the files it receives and records the thread of each
/// call.
struct RecordingSink {
    callers: Arc<Callers>,
    paths: Mutex<Vec<String>>,
}

impl Sink for RecordingSink {
    fn receive(&self, files: &[NamedFile], _progress: &Scope) -> Result<(), Vec<OutputError>> {
        self.callers.record();
        self.paths.lock().expect("the paths received").extend(files.iter().map(|file| file.path.clone()));
        Ok(())
    }
}

/// An observer of the progress sheet that records the thread of each call.
fn recording_observer(callers: &Arc<Callers>) -> Observer {
    let row = |callers: Arc<Callers>| {
        move |_: &RowSnapshot| {
            callers.record();
            None
        }
    };
    let checkpoint = Arc::clone(callers);
    Observer {
        row_started: Some(Box::new(row(Arc::clone(callers)))),
        row_ended: Some(Box::new(row(Arc::clone(callers)))),
        checkpoint: Some(Box::new(move || checkpoint.record())),
    }
}

/// A document of two paragraphs, a footnote and a section, prepared and built on a thread
/// marked as a worker thread with its stack: the build ends without an error, the output
/// reaches the sink, and every call into the sink and the observer runs on that thread.
#[test]
fn a_build_on_a_marked_thread_runs_every_step_on_that_thread() {
    let worker = thread::Builder::new()
        .name(String::from("the program's thread"))
        .stack_size(WORKER_STACK_SIZE)
        .spawn(|| {
            mark_worker_thread(WorkerStack::new(WORKER_STACK_SIZE));
            let callers = Arc::new(Callers::default());
            let sink = Arc::new(RecordingSink { callers: Arc::clone(&callers), paths: Mutex::new(Vec::new()) });
            let files = MemoryFiles::new().with(
                "doc/paper.flm",
                "---\ntitle: Notes\n---\nHello\\footnote{A note.}.\n\n\\section{Next}\nA second paragraph.\n",
            );
            let mut request = Request::new(Input::File(String::from("doc/paper.flm")));
            request.default_math = MathChoice::processor("passthrough");
            request.naming = Naming::File { name: String::from("paper.html") };
            request.sink = Some(Arc::clone(&sink) as Arc<dyn Sink>);
            let (sheet, root) = Sheet::start(&Kind::new("test.build"), None, recording_observer(&callers), None);
            let prepared = prepare(request, Arc::new(files), &[], &root.scope()).expect("prepared");
            let built = build(&prepared, &root.scope()).expect("built");
            root.finish();
            assert!(!built.has_errors(), "{:?}", built.diagnostics);
            assert!(sheet.snapshot().rows.len() > 1, "the rows of the build: {:?}", sheet.snapshot());
            let paths = sink.paths.lock().expect("the paths received").clone();
            assert!(paths.iter().any(|path| path == "paper.html"), "the files received: {paths:?}");
            (thread::current().id(), callers.threads())
        })
        .expect("a thread for the build");
    let (marked, callers) = worker.join().expect("the build's thread ended");
    assert!(!callers.is_empty());
    let elsewhere = callers.iter().filter(|caller| **caller != marked).count();
    assert_eq!(elsewhere, 0, "{elsewhere} of {} calls from other threads", callers.len());
}
