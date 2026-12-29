//! This module manages the documents that the server builds, each with its own watch loop.
//!
//! A *document* is a primary file with all the files that its build reads. The main thread owns
//! the [`Documents`]. It calls [`Documents::open`], [`change`](Documents::change),
//! [`saved`](Documents::saved) and [`close`](Documents::close) when the client reports a change
//! of a file, and [`Documents::happened`] when a watch loop reports an event. After each of
//! these calls, [`Documents::update`] applies the following rules.
//!
//! **Which documents exist.** Every open FLM file belongs to at least one document. When an open
//! FLM file belongs to no document, a document is started with this file as its primary file. A
//! document ends when its primary file becomes a part of another document, or when none of its
//! files is open.
//!
//! The files of a document are its primary file and the files that its last finished build read.
//! A build can stop before the document is processed, for instance because of an error in the
//! front matter. Such a build does not read all the files. The files that belonged to the
//! document before it therefore remain in the document until a build processes the document. When the
//! front matter has an error, the document is also built with another front matter, from which the
//! requests are answered ([`rebuilds`](super::rebuilds)). The files that this build read belong to the
//! document too.
//!
//! For instance, with a file `main.flm` that includes `one.flm`:
//!
//! | Event | Documents |
//! |---|---|
//! | `one.flm` is opened | `one.flm` |
//! | `main.flm` is opened, and built | `main.flm`, which contains both files |
//! | `main.flm` is closed | `main.flm`, since `one.flm` is open |
//! | `one.flm` is closed | none |
//!
//! **When a document is built.** The watch loop of a document builds it again when a file changes
//! on the disk that the last build read, or looked for and did not find. The server requests a
//! build when the text of such a file changes in the client. The opening and the closing of the
//! file count as changes. No build is requested if the last build that was requested or finished
//! already includes the change, which is determined from the [generation](super::texts) of the
//! texts. After a build that stopped before the document was processed, the files that the
//! builds before it did not find still count.
//!
//! **The network.** With [`NetworkUse::OnSave`], the builds of a document may use the network only
//! while each open file of the document is saved, that is, while its text in the client equals the
//! file on the disk. The files of a document are not known until its first build has finished.
//! Until then, every open file must be saved.
//!
//! The texts of the client are compared with the disk when the client opens, changes or saves a
//! file, and when the disk watcher reports a change. The open files of a document are also
//! compared after each of its builds, because the watch loop does not report a file that was
//! saved before the first build that read it. The notification `textDocument/didSave` is not
//! sufficient to determine whether a file is saved: the disk watcher reports the saved file a
//! moment later and causes a second build, and a client that edits files directly may not send
//! this notification.

use std::collections::{HashMap, HashSet};
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use flm_core::core::registry::PackageFactory;
use flm_host::session::{Prepared, Request};
use flm_host::watch::watcher::WatchError;
use flm_host::watch::{Built, Event, Handle, Preparation, Watch};
use lsp_types::{TextDocumentItem, Uri};

use super::NetworkUse;
use super::rebuilds::{Rebuilds, Rebuilt};
use super::texts::{LoopFiles, OpenTexts, RealPath};
use crate::reporter;

/// The identifier of FLM among the languages of the protocol (`languageId`).
const FLM_LANGUAGE: &str = "flm";

/// How the server builds a document.
pub(super) struct BuildSetup {
    /// Returns the request of the builds of the document whose primary file has the given
    /// path, or the message that says why there is none.
    pub(super) request: Box<dyn FnMut(PathBuf) -> Result<Request, String> + Send>,
    /// The packages compiled into the program.
    pub(super) packages: Vec<PackageFactory>,
    /// When a build may use the network.
    pub(super) network: NetworkUse,
}

/// Something that happened on the watch loop of a document, for the main thread
/// ([`Documents::happened`]).
pub(super) struct DocumentEvent {
    /// The number of the document.
    document: u64,
    happened: Happened,
}

enum Happened {
    /// These files changed on the disk, as paths of the library. The build that they cause
    /// has started.
    ChangedOnDisk(Vec<String>),
    /// A build has finished, which read the texts of the generation `generation` through `files`.
    /// When the preparation of the build failed, `stand_in` is a build with another front matter, if
    /// there is one ([`Rebuilds::stand_in`]).
    Built { generation: u64, built: Box<Built>, stand_in: Option<Rebuilt>, files: Arc<LoopFiles> },
    /// The disk watcher has a problem. The watch loop continues.
    Watcher(WatchError),
    /// The watch loop could not start, or ended with a panic. The message says which.
    Ended(String),
}

/// Passes an event to the main thread. The watch loops call it on their threads.
pub(super) type Events = Arc<dyn Fn(DocumentEvent) + Send + Sync>;

/// The documents of the server, with the open files that decide which ones exist and when they
/// are built. See the [module documentation](self).
pub(super) struct Documents {
    setup: BuildSetup,
    events: Events,
    texts: OpenTexts,
    /// The generation of the latest texts.
    generation: u64,
    /// The open files, in the order in which they were opened, with one entry for each address
    /// under which a file is open.
    open: Vec<OpenFile>,
    /// The generation of the last change of each file that was opened, closed files included.
    changes: HashMap<RealPath, u64>,
    /// The documents, in the order in which they started.
    documents: Vec<Document>,
    /// The number of documents started so far.
    started: u64,
    /// Whether the lists of problems can have changed since [`Documents::take_lists_changed`]
    /// was last called.
    lists_changed: bool,
}

/// A file whose text the client has given under one address and not taken back. A client can
/// open one file under several addresses, that of its path and that of a symbolic link to it:
/// there is then an entry for each, and the file has the text that the client gave last.
pub(super) struct OpenFile {
    pub(super) file: RealPath,
    /// The address as the client writes it, in its valid form
    /// ([`valid_address`](super::texts::valid_address)).
    pub(super) address: Uri,
    /// The version of the text, a number that the client gives.
    pub(super) version: i32,
    /// The path as the client writes it. A document with this primary file resolves the paths
    /// in it from there, as `flm check` does with the path it is given.
    path: PathBuf,
    /// Whether the file is written in FLM. Another file starts no document.
    is_flm: bool,
    /// Whether the text equals the file on the disk.
    saved: bool,
}

/// A document: a primary file with everything that its build reads.
pub(super) struct Document {
    number: u64,
    pub(super) primary: RealPath,
    /// The path of the primary file, as the client writes it.
    pub(super) path: PathBuf,
    /// The watch loop; `None` when it could not start or ended with a panic. Such a document
    /// has no build.
    running: Option<Running>,
    /// Whether the builds are made without the network.
    offline: bool,
    /// The generation of the texts that the last build asked for reads at least, or that of
    /// the last finished build when it is later.
    asked: u64,
    /// The last finished build.
    last: Option<Finished>,
}

/// The watch loop of a document, which stops when this value is dropped.
struct Running {
    handle: Handle,
    /// The builds of the document from changed texts.
    rebuilds: Arc<Rebuilds>,
    /// The files that the watch loop reads.
    files: Arc<LoopFiles>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.handle.stop();
    }
}

/// A finished build of a document.
pub(super) struct Finished {
    generation: u64,
    /// The build from which the requests are answered. When the build of the text of the client stopped
    /// at its preparation, it is one with another front matter, if there is one
    /// ([`Rebuilds::stand_in`]).
    pub(super) built: Box<Built>,
    /// The build of the text of the client, when `built` is another one.
    stopped: Option<Box<Built>>,
    /// The last preparation of the document that succeeded: that of the build when it has a run.
    pub(super) prepared: Option<Arc<Prepared>>,
    /// The files that the builds of the document read, for a folder to list
    /// ([`completion`](super::completion)).
    pub(super) files: Arc<LoopFiles>,
    /// The files that the build read, and when it stopped before the document was processed,
    /// the files that the document held before it.
    read: HashSet<RealPath>,
    /// The files that the build looked for and did not find, and when it stopped before the
    /// document was processed, the files that the document missed before it.
    missing: HashSet<RealPath>,
}

impl Finished {
    /// Returns the build of the text of the client, whose problems are reported.
    pub(super) fn reported(&self) -> &Built {
        self.stopped.as_deref().unwrap_or(&self.built)
    }
}

impl Document {
    /// Whether `file` belongs to the document.
    pub(super) fn holds(&self, file: &RealPath) -> bool {
        *file == self.primary || self.last.as_ref().is_some_and(|last| last.read.contains(file))
    }

    /// Whether a change of the text of `file` can change what a build gives.
    fn depends_on(&self, file: &RealPath) -> bool {
        self.holds(file) || self.last.as_ref().is_some_and(|last| last.missing.contains(file))
    }

    /// Whether the texts of the generation `generation` include the last change of every file on
    /// which the document depends. `changes` gives the generation of the last change of each file.
    fn is_current(&self, generation: u64, changes: &HashMap<RealPath, u64>) -> bool {
        !changes.iter().any(|(file, &change)| change > generation && self.depends_on(file))
    }
}

impl Documents {
    /// Returns no document, for documents that are built with `setup` and whose watch loops
    /// report through `events`.
    pub(super) fn new(setup: BuildSetup, events: Events) -> Documents {
        Documents {
            setup,
            events,
            texts: OpenTexts::default(),
            generation: 0,
            open: Vec::new(),
            changes: HashMap::new(),
            documents: Vec::new(),
            started: 0,
            lists_changed: false,
        }
    }

    /// Takes into account that the client opened the file at `path`, as `opened` says. Returns
    /// the file.
    pub(super) fn open(&mut self, path: PathBuf, opened: TextDocumentItem) -> RealPath {
        let TextDocumentItem { uri: address, language_id, version, text } = opened;
        let file = RealPath::of(&path);
        self.open.retain(|open| open.address != address);
        let is_flm = language_id == FLM_LANGUAGE;
        self.open.push(OpenFile { file: file.clone(), address, version, path, is_flm, saved: false });
        self.set_text(file.clone(), text);
        file
    }

    /// Takes into account that the text of the file open under `address` has become `text` in
    /// the client, with the version `version`. Returns the file. An address under which no file
    /// is open is ignored.
    pub(super) fn change(&mut self, address: &Uri, version: i32, text: String) -> Option<RealPath> {
        let open = self.open.iter_mut().find(|open| open.address == *address)?;
        open.version = version;
        let file = open.file.clone();
        self.set_text(file.clone(), text);
        Some(file)
    }

    /// Takes into account that the client saved the file `file`.
    pub(super) fn saved(&mut self, file: &RealPath) {
        self.compare_with_disk(file);
        self.update();
    }

    /// Takes into account that the client closed the file open under `address`. Returns the file
    /// when it is open under no other address: its text is then that of the disk. Otherwise its
    /// text stays as it is.
    pub(super) fn close(&mut self, address: &Uri) -> Option<RealPath> {
        let index = self.open.iter().position(|open| open.address == *address)?;
        let OpenFile { file, .. } = self.open.remove(index);
        if self.open_file(&file).is_some() {
            // The problems of the file are shown under another address.
            self.lists_changed = true;
            return None;
        }
        self.generation = self.texts.remove(&file);
        self.changes.insert(file.clone(), self.generation);
        self.update();
        Some(file)
    }

    /// Ends every document and forgets the open files.
    pub(super) fn end(&mut self) {
        self.open.clear();
        self.update();
    }

    /// Takes `event` into account. An event of a document that has ended is ignored.
    pub(super) fn happened(&mut self, event: DocumentEvent) {
        let DocumentEvent { document: number, happened } = event;
        let Some(document) = self.documents.iter_mut().find(|document| document.number == number) else { return };
        match happened {
            Happened::ChangedOnDisk(paths) => {
                for file in paths.iter().filter_map(|path| RealPath::of_library(path)) {
                    self.compare_with_disk(&file);
                }
            }
            Happened::Built { generation, built, stand_in, files } => {
                let before = document.last.take();
                let of_before = || before.as_ref().and_then(|before| before.prepared.clone());
                let prepared = built.preparation.prepared().cloned().or_else(of_before);
                let is_processed = built.run.is_some();
                let (built, prepared, files, stopped) = match stand_in {
                    Some(stand_in) => (stand_in.built, stand_in.prepared, stand_in.files, Some(built)),
                    None => (built, prepared, files, None),
                };
                let (mut read, mut missing) = (HashSet::new(), HashSet::new());
                let of_stopped = stopped.iter().flat_map(|stopped| &stopped.files_read);
                for looked in built.files_read.iter().chain(of_stopped) {
                    if let Some(file) = RealPath::of_library(&looked.path) {
                        if looked.found { &mut read } else { &mut missing }.insert(file);
                    }
                }
                // A build that stopped before the document was processed does not know all the
                // files of the document, so it removes none.
                if let (false, Some(before)) = (is_processed, before) {
                    read.extend(before.read);
                    missing.extend(before.missing);
                }
                document.asked = document.asked.max(generation);
                let last = document.last.insert(Finished { generation, built, stopped, prepared, files, read, missing });
                let read = last.read.clone();
                self.documents.retain(|other| other.number == number || !read.contains(&other.primary));
                self.lists_changed = true;
                // The watch loop watches these files from this build on. A change on the disk
                // before it can have gone unreported.
                for open in self.open.iter_mut().filter(|open| read.contains(&open.file)) {
                    open.saved = self.texts.equals_disk(&open.file);
                }
            }
            Happened::Watcher(error) => reporter().error(&error.to_string()),
            Happened::Ended(message) => {
                document.running = None;
                document.last = None;
                self.lists_changed = true;
                reporter().error(&message);
            }
        }
        self.update();
    }

    /// Returns the last build of each document of `file`, in the order in which the documents
    /// started, once each has finished a build that knows the last change of every file on which
    /// the document depends; `None` until then. All that is read from these builds, the places
    /// in other files too, is thus valid for the latest texts of the client. A document without a
    /// watch loop is left out. For a file in no document, there is no build to wait for.
    pub(super) fn builds_of(&self, file: &RealPath) -> Option<Vec<&Finished>> {
        let documents = self.documents.iter().filter(|document| document.running.is_some() && document.holds(file));
        documents
            .map(|document| document.last.as_ref().filter(|last| document.is_current(last.generation, &self.changes)))
            .collect()
    }

    /// Builds the document whose last build is `build` once more, with the text `text` in place of that
    /// of the file `file`, and returns the build ([`Rebuilds::with_text`]). Returns `None` when the
    /// document cannot be processed. The documents and the texts stay as they are.
    pub(super) fn build_with(&self, build: &Finished, file: &RealPath, text: String) -> Option<Finished> {
        let is_last = |document: &&Document| document.last.as_ref().is_some_and(|last| std::ptr::eq(last, build));
        let running = self.documents.iter().find(is_last)?.running.as_ref()?;
        let Rebuilt { built, prepared, files } = running.rebuilds.with_text(&self.texts.files(true), file, text)?;
        let (read, missing) = (HashSet::new(), HashSet::new());
        Some(Finished { generation: build.generation, built, stopped: None, prepared, files, read, missing })
    }

    /// Returns each document that has finished a build, with the last one of the text of the client, in
    /// the order in which the documents started.
    pub(super) fn built(&self) -> impl Iterator<Item = (&Document, &Built)> {
        self.documents.iter().filter_map(|document| document.last.as_ref().map(|last| (document, last.reported())))
    }

    /// Whether the lists of problems can have changed since the last call: a build has finished,
    /// a document has ended, or a file is closed under one of its addresses.
    pub(super) fn take_lists_changed(&mut self) -> bool {
        std::mem::take(&mut self.lists_changed)
    }

    /// Returns the open file `file`, under the address opened last, or `None` when it is not
    /// open.
    pub(super) fn open_file(&self, file: &RealPath) -> Option<&OpenFile> {
        self.open.iter().rfind(|open| open.file == *file)
    }

    /// Returns the open files, in the order in which they were opened, a file once for each
    /// address under which it is open.
    pub(super) fn open_files(&self) -> impl Iterator<Item = &OpenFile> {
        self.open.iter()
    }

    /// Returns the latest text of the file `file`, or `None` when it cannot be read
    /// ([`OpenTexts::text_of`]).
    pub(super) fn text_of(&self, file: &RealPath) -> Option<Arc<str>> {
        self.texts.text_of(file)
    }

    /// Gives the open file `file` the text `text`.
    fn set_text(&mut self, file: RealPath, text: String) {
        self.generation = self.texts.set(file.clone(), text);
        self.compare_with_disk(&file);
        self.changes.insert(file, self.generation);
        self.update();
    }

    /// Finds out whether the text of `file` equals the file on the disk, when `file` is open.
    fn compare_with_disk(&mut self, file: &RealPath) {
        for open in self.open.iter_mut().filter(|open| open.file == *file) {
            open.saved = self.texts.equals_disk(file);
        }
    }

    /// Ends and starts documents, and asks for builds, by the rules of the [module
    /// documentation](self).
    fn update(&mut self) {
        let before = self.documents.len();
        self.documents.retain(|document| self.open.iter().any(|open| document.holds(&open.file)));
        self.lists_changed |= self.documents.len() < before;
        while let Some((primary, path)) = self.next_primary() {
            self.start(primary, path);
        }

        for document in &mut self.documents {
            let Some(Running { handle, files, .. }) = &document.running else { continue };
            let offline = is_offline(self.setup.network, &self.open, document);
            files.give(&self.texts, offline);
            if offline != document.offline {
                let files = Arc::clone(files);
                handle.change_request(move |request| {
                    request.offline = offline;
                    files.request_changed(offline);
                });
                document.offline = offline;
            } else if !document.is_current(document.asked, &self.changes) {
                handle.build_again();
            } else {
                continue;
            }
            document.asked = self.generation;
        }
    }

    /// Returns the first open FLM file that is in no document, with its path for the client, or
    /// `None` when every one is in a document.
    fn next_primary(&self) -> Option<(RealPath, PathBuf)> {
        let is_held = |open: &OpenFile| self.documents.iter().any(|document| document.holds(&open.file));
        let open = self.open.iter().find(|open| open.is_flm && !is_held(open))?;
        Some((open.file.clone(), open.path.clone()))
    }

    /// Starts a document with the primary file `primary`, whose path is `path` for the client.
    /// When it cannot be built, the reason is reported, and the document remains without a
    /// build until its file is closed.
    fn start(&mut self, primary: RealPath, path: PathBuf) {
        self.started += 1;
        let number = self.started;
        let mut document =
            Document { number, primary, path, running: None, offline: false, asked: self.generation, last: None };
        match (self.setup.request)(document.path.clone()) {
            Ok(mut request) => {
                document.offline = is_offline(self.setup.network, &self.open, &document);
                request.offline = document.offline;
                document.running = Some(self.run(number, &document.path, request));
            }
            Err(message) => reporter().error(&message),
        }
        self.documents.push(document);
    }

    /// Starts the watch loop of the document with the number `number`, on a thread of its own.
    /// Its event function only passes the events on, except that a starting build takes the
    /// latest texts of the open files, which it reads to its end. When a build panics, the
    /// thread ends and tells it, since a request would otherwise wait for its next build.
    fn run(&self, number: u64, path: &Path, request: Request) -> Running {
        let files = Arc::new(self.texts.files(request.offline));
        let packages = self.setup.packages.clone();
        let rebuilds = Arc::new(Rebuilds::new(&request, packages.clone()));
        let watch = Watch::new(request, Arc::clone(&files) as _, packages).watching_files();
        let handle = watch.handle();
        let events = Arc::clone(&self.events);
        let running = Running { handle, rebuilds: Arc::clone(&rebuilds), files: Arc::clone(&files) };
        let name = path.display().to_string();
        std::thread::spawn(move || {
            let pass = |happened| events(DocumentEvent { document: number, happened });
            let mut generation = 0;
            let run = || {
                watch.run(|event| match event {
                    Event::Building { changed } => {
                        generation = files.take_latest();
                        if !changed.is_empty() {
                            pass(Happened::ChangedOnDisk(changed));
                        }
                    }
                    Event::Built(built) => {
                        let stand_in = match &built.preparation {
                            Preparation::Failed(_) => rebuilds.stand_in(&files),
                            _ => None,
                        };
                        if built.run.is_some() {
                            rebuilds.record_front_matter(&files);
                        }
                        pass(Happened::Built { generation, built, stand_in, files: Arc::clone(&files) });
                    }
                    Event::Watcher(error) => pass(Happened::Watcher(error)),
                })
            };
            // Nothing that the panic could leave half changed is used after it.
            match std::panic::catch_unwind(AssertUnwindSafe(run)) {
                Ok(Ok(())) => {}
                Ok(Err(error)) => pass(Happened::Ended(error.to_string())),
                Err(_) => pass(Happened::Ended(format!("Failed to build ‘{name}’: internal error"))),
            }
        });
        running
    }
}

/// Whether the builds of `document` are made without the network, for the option `network` and
/// the open files `open`.
fn is_offline(network: NetworkUse, open: &[OpenFile], document: &Document) -> bool {
    match network {
        NetworkUse::Always => false,
        NetworkUse::Never => true,
        NetworkUse::OnSave => {
            open.iter().any(|open| !open.saved && (document.last.is_none() || document.holds(&open.file)))
        }
    }
}
