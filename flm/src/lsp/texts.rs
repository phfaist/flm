//! This module stores the texts of the open files, and reads files for the builds, with the texts
//! of the open files in place of the files on the disk.
//!
//! An *open file* is a file that the client has opened and not closed. The client sends its text,
//! which can differ from the file on the disk. The main thread owns the texts ([`OpenTexts`]) and
//! updates them when the client reports a change. The watch loop of a document reads files through
//! a [`LoopFiles`], which provides the same state of the texts during a whole build. A change made
//! during a build therefore has no effect on the files that this build still has to read.
//!
//! Whether a build may use the network depends on the texts. However, a watch loop receives the
//! two separately: it takes the texts at the start of a build, and the network setting with a
//! change of its request. A [`LoopFiles`] therefore takes new texts only for a build whose request
//! has the network setting that belongs to these texts.
//!
//! Each change increases the *generation* number of the texts. The generation of the texts that a
//! build read determines whether the build includes a given change.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use flm_core::lang::FlmSource;
use flm_host::files::system::to_system;
use flm_host::files::{DiskFiles, FileError, Files};
use lsp_types::Uri;
use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};
use url::Url;

/// The ASCII characters that RFC 3986 does not allow in the path of an address, except `%`,
/// `?` and `#`, which have a meaning in an address.
const NOT_IN_A_PATH: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'<')
    .add(b'>')
    .add(b'\\')
    .add(b'^')
    .add(b'`')
    .add(b'{')
    .add(b'|')
    .add(b'}')
    .add(b'[')
    .add(b']');

/// A file, identified by its real path: absolute, with every symbolic link and every `..`
/// resolved by the system. Two paths of one file give equal values.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct RealPath(PathBuf);

impl RealPath {
    /// Returns the file at the system's path `path`, which may be relative to the current
    /// folder. The file need not exist: an editor can open a file that is not on the disk
    /// yet. The part of the path that exists is then resolved, and the rest is kept as
    /// written.
    pub(super) fn of(path: &Path) -> RealPath {
        fn resolved(path: &Path) -> PathBuf {
            path.canonicalize().unwrap_or_else(|_| match (path.parent(), path.file_name()) {
                (Some(folder), Some(name)) => resolved(folder).join(name),
                _ => path.to_path_buf(),
            })
        }
        RealPath(resolved(&std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())))
    }

    /// Returns the file at the address `address`, as the client writes it, or `None` when
    /// the address is not that of a file on this system (`untitled:Untitled-1`).
    pub(super) fn of_address(address: &Uri) -> Option<RealPath> {
        path_of_address(address).map(|path| RealPath::of(&path))
    }

    /// Returns the file at the path `path` of the library, or `None` when the path has no form
    /// on this system.
    pub(super) fn of_library(path: &str) -> Option<RealPath> {
        to_system(path).ok().map(|path| RealPath::of(&path))
    }

    /// Returns the file that `source`, a text of a build, was read from, or `None` when it was
    /// read from no file on this system.
    pub(super) fn of_source(source: &FlmSource) -> Option<RealPath> {
        source.origin().canonical_path().and_then(RealPath::of_library)
    }

    /// Returns the address of the file for the client, when a document reads it at `path`. The
    /// address keeps the symbolic links of `path`, so that it is the one under which the client
    /// opens the file, but no `..`: where a link makes `folder/..` another folder than the one
    /// written before `folder`, the address is that of the real path. Returns `None` when the
    /// path has no address.
    pub(super) fn address(&self, path: &Path) -> Option<Uri> {
        let mut plain = PathBuf::new();
        for component in std::path::absolute(path).ok()?.components() {
            match component {
                Component::ParentDir => drop(plain.pop()),
                component => plain.push(component),
            }
        }
        let path = if RealPath::of(&plain) == *self { &plain } else { &self.0 };
        // `Url` leaves some characters that `Uri` refuses, such as `[`.
        valid_address(Url::from_file_path(path).ok()?.as_str()).parse().ok()
    }
}

/// Returns the address `address` in a form that [`Uri`] accepts. An address that is valid by
/// RFC 3986 is returned unchanged. In any other, each character that may not be in a path is
/// percent-encoded: `file:///a/[draft]/x.flm` becomes `file:///a/%5Bdraft%5D/x.flm`. An address
/// that is wrong in another way stays invalid.
///
/// Some clients leave such characters as they are in the addresses they send. A [`Uri`] cannot
/// hold the original text, so the server answers and publishes under the encoded form.
pub(super) fn valid_address(address: &str) -> Cow<'_, str> {
    match address.parse::<Uri>() {
        Ok(_) => Cow::Borrowed(address),
        Err(_) => utf8_percent_encode(address, NOT_IN_A_PATH).into(),
    }
}

/// Returns the path of the file at the address `address`, as the client writes it, or `None`
/// when the address is not that of a file on this system.
pub(super) fn path_of_address(address: &Uri) -> Option<PathBuf> {
    let address = Url::parse(address.as_str()).ok().filter(|address| address.scheme() == "file")?;
    address.to_file_path().ok()
}

/// One state of the texts of the open files.
#[derive(Debug, Clone, Default)]
struct Texts {
    generation: u64,
    texts: HashMap<RealPath, Arc<str>>,
}

/// The latest texts of the open files, which the main thread changes, and gives to the
/// [`LoopFiles`] of each watch loop.
#[derive(Debug, Default)]
pub(super) struct OpenTexts {
    latest: Arc<Texts>,
}

impl OpenTexts {
    /// Gives the file `file` the text `text`, and counts it as open. Returns the generation
    /// of the texts with this change.
    pub(super) fn set(&mut self, file: RealPath, text: String) -> u64 {
        self.change(|texts| {
            texts.insert(file, Arc::from(text));
        })
    }

    /// Takes the text of the file `file` away: the file is closed, and is read from the disk.
    /// Returns the generation of the texts with this change.
    pub(super) fn remove(&mut self, file: &RealPath) -> u64 {
        self.change(|texts| {
            texts.remove(file);
        })
    }

    /// Whether the file `file` is open and its text equals the file on the disk. A byte order
    /// mark at the start of either is not part of the text: editors leave the one of the file
    /// out of the text they send.
    pub(super) fn equals_disk(&self, file: &RealPath) -> bool {
        let text = self.latest.texts.get(file);
        text.is_some_and(|text| {
            std::fs::read(&file.0).is_ok_and(|bytes| without_mark(&bytes) == without_mark(text.as_bytes()))
        })
    }

    /// Returns the text of the file `file`: that of the client when the file is open, else the
    /// one on the disk, or `None` when there is none.
    pub(super) fn text_of(&self, file: &RealPath) -> Option<Arc<str>> {
        let on_disk = || Some(Arc::from(std::fs::read_to_string(&file.0).ok()?));
        self.latest.texts.get(file).cloned().or_else(on_disk)
    }

    /// Returns the files that a new watch loop reads, with the latest texts. Its request is
    /// offline when `offline` is true.
    pub(super) fn files(&self, offline: bool) -> LoopFiles {
        let state = LoopState { texts: Arc::clone(&self.latest), offline };
        LoopFiles { next: Mutex::new(state.clone()), current: Mutex::new(state) }
    }

    fn change(&mut self, change: impl FnOnce(&mut HashMap<RealPath, Arc<str>>)) -> u64 {
        // The state that the builds under way read is left as it is.
        let texts = Arc::make_mut(&mut self.latest);
        change(&mut texts.texts);
        texts.generation += 1;
        texts.generation
    }
}

/// The files that one watch loop reads: an open file has the text of the editor, and every
/// other file is read from the disk, as [`DiskFiles`] reads it. A folder has the entries it
/// has on the disk.
///
/// The texts are those of one state, until the watch loop asks for the latest one
/// ([`take_latest`](LoopFiles::take_latest)).
#[derive(Debug)]
pub(super) struct LoopFiles {
    /// The latest state that the main thread gave.
    next: Mutex<LoopState>,
    /// The texts that the builds read, and whether the request of the watch loop is offline.
    current: Mutex<LoopState>,
}

/// One state of the texts, with whether the builds that read it are made without the network.
#[derive(Debug, Clone)]
struct LoopState {
    texts: Arc<Texts>,
    offline: bool,
}

impl LoopFiles {
    /// Gives the watch loop the latest texts, `texts`, which it builds without the network when
    /// `offline` is true. The main thread calls it before it asks the watch loop for the build.
    pub(super) fn give(&self, texts: &OpenTexts, offline: bool) {
        *lock(&self.next) = LoopState { texts: Arc::clone(&texts.latest), offline };
    }

    /// Takes into account that the request of the watch loop has become offline or not, as
    /// `offline` says. The watch loop calls it when it changes its request.
    pub(super) fn request_changed(&self, offline: bool) {
        lock(&self.current).offline = offline;
    }

    /// Replaces the texts by the latest ones, and returns the generation of the texts that the
    /// build reads. The watch loop calls it before each build, on its own thread
    /// ([`Event::Building`](flm_host::watch::Event::Building)), so that a build reads one
    /// state of the texts.
    ///
    /// The texts stay as they are when the latest ones belong to the other network setting than
    /// that of the request: the change of the request is about to reach the watch loop, and
    /// causes the build that reads them.
    pub(super) fn take_latest(&self) -> u64 {
        let next = lock(&self.next).clone();
        let mut current = lock(&self.current);
        if next.offline == current.offline {
            *current = next;
        }
        current.texts.generation
    }

    /// Returns files with the texts that the builds read now, with the text `text` in place of that of the
    /// file `file`, for a build without the network. The texts of this value stay as they are.
    pub(super) fn with_text(&self, file: &RealPath, text: String) -> LoopFiles {
        let mut texts = OpenTexts { latest: Arc::clone(&lock(&self.current).texts) };
        texts.set(file.clone(), text);
        texts.files(true)
    }
}

impl Files for LoopFiles {
    fn read(&self, path: &str) -> Result<Vec<u8>, FileError> {
        let texts = Arc::clone(&lock(&self.current).texts);
        // A path that names no file on this system is refused by the disk, with the reason.
        match RealPath::of_library(path).and_then(|file| texts.texts.get(&file)) {
            Some(text) => Ok(text.as_bytes().to_vec()),
            None => DiskFiles.read(path),
        }
    }

    fn entries(&self, path: &str) -> Result<Vec<String>, FileError> {
        DiskFiles.entries(path)
    }

    fn stays_within(&self, folder: &str, path: &str) -> Result<bool, FileError> {
        DiskFiles.stays_within(folder, path)
    }
}

/// Returns `text`, the bytes of a file or of a text in UTF-8, without the byte order mark that it
/// can start with.
fn without_mark(text: &[u8]) -> &[u8] {
    text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text)
}

/// Locks `state`. Every value behind these locks is replaced or changed as a whole, so it
/// is usable even after a thread that held the lock panicked.
fn lock(state: &Mutex<LoopState>) -> MutexGuard<'_, LoopState> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}
