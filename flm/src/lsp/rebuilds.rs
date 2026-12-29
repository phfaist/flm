//! This module builds a document from a text that differs from the one in the client, so that the
//! server can answer requests while the text of the author has an error that stops the parser or the
//! build.
//!
//! There are two cases:
//!
//! - **An error in the front matter** ([`Rebuilds::stand_in`]). The build of the document stops before
//!   its content is processed, for instance because a package cannot be found. The document is then
//!   built with another front matter: the last one with which a build processed the document, or an
//!   empty one when there is none or when it does not work either. With an empty front matter, the
//!   commands of the packages that the document uses are unknown, but the labels and the headings are
//!   found. There is no such build when the closing line of the front matter is missing, since the
//!   beginning of the content is then unknown.
//! - **An argument that is not closed** ([`unclosed`](super::unclosed)). The document is built with the
//!   closing delimiter inserted at the cursor ([`Rebuilds::with_text`]).
//!
//! Such a build is only used to answer requests. The problems that the client shows are always those of
//! the text of the author. A build is made on the thread of the caller, without the network.
//!
//! The content has another offset in the file when the front matter is replaced. The offset recorded in
//! the build is therefore replaced by that in the text of the author, so that every byte offset computed
//! from the build ([`positions`](super::positions)) is one in this text.

use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Mutex, PoisonError};

use flm_core::core::registry::PackageFactory;
use flm_host::files::Files;
use flm_host::seed::split;
use flm_host::session::{Input, Prepared, Request};
use flm_host::watch::{Built, Event, Watch};

use super::texts::{LoopFiles, RealPath};

/// A front matter without any entry.
const EMPTY: &str = "---\n---\n";

/// Builds one document from changed texts ([module documentation](self)).
pub(super) struct Rebuilds {
    /// The request of the document, without the network.
    request: Request,
    packages: Vec<PackageFactory>,
    /// The last front matter with which a build of the document processed it, with its two `---`
    /// lines.
    front_matter: Mutex<Option<String>>,
}

/// A build of a changed text. It has a run.
pub(super) struct Rebuilt {
    pub(super) built: Box<Built>,
    pub(super) prepared: Option<Arc<Prepared>>,
    /// The files that the build read.
    pub(super) files: Arc<LoopFiles>,
}

impl Rebuilds {
    /// Returns the value for the document of the request `request`, with the packages `packages`
    /// compiled into the program.
    pub(super) fn new(request: &Request, packages: Vec<PackageFactory>) -> Rebuilds {
        let request = Request { offline: true, ..request.clone() };
        Rebuilds { request, packages, front_matter: Mutex::new(None) }
    }

    /// Records the front matter of the document in the texts of `files`, with which a build has
    /// processed the document.
    pub(super) fn record_front_matter(&self, files: &LoopFiles) {
        let Some((_, text)) = self.primary(files) else { return };
        let Ok(parts) = split(&text) else { return };
        let written = text[..parts.content_offset()].to_owned();
        *self.front_matter.lock().unwrap_or_else(PoisonError::into_inner) = Some(written);
    }

    /// Builds the document from the texts of `files`, with another front matter
    /// ([module documentation](self)). Returns `None` when this is not possible.
    pub(super) fn stand_in(&self, files: &LoopFiles) -> Option<Rebuilt> {
        let (path, text) = self.primary(files)?;
        let parts = split(&text).ok()?;
        let file = RealPath::of_library(&path)?;
        let last = self.front_matter.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let last = last.filter(|last| !last.is_empty());
        last.as_deref().into_iter().chain([EMPTY]).find_map(|front_matter| {
            let text = format!("{front_matter}{}", parts.content);
            // The line at which the content begins is that in the text built, by which the content is
            // recognized.
            let line = split(&text).ok()?.content_line;
            let mut rebuilt = self.build(Arc::new(files.with_text(&file, text)))?;
            rebuilt.built.content_offsets.insert(path.as_str(), parts.content, parts.content_offset(), line);
            Some(rebuilt)
        })
    }

    /// Builds the document from the texts of `files`, with the text `text` in place of that of the file
    /// `file`, and with another front matter if that of the document has an error. Returns `None` when
    /// the document cannot be processed.
    pub(super) fn with_text(&self, files: &LoopFiles, file: &RealPath, text: String) -> Option<Rebuilt> {
        let files = Arc::new(files.with_text(file, text));
        self.build(Arc::clone(&files)).or_else(|| self.stand_in(&files))
    }

    /// Returns the path and the text of the primary file of the document.
    fn primary(&self, files: &LoopFiles) -> Option<(String, String)> {
        let Input::File(path) = &self.request.input else { return None };
        Some((path.clone(), String::from_utf8(files.read(path).ok()?).ok()?))
    }

    /// Makes one build of the document from the texts of `files`. Returns `None` when it stops before
    /// the document is processed.
    fn build(&self, files: Arc<LoopFiles>) -> Option<Rebuilt> {
        let watch = Watch::new(self.request.clone(), Arc::clone(&files) as _, self.packages.clone());
        let handle = watch.handle();
        let mut finished = None;
        let run = AssertUnwindSafe(|| {
            watch.run(|event| {
                if let Event::Built(built) = event {
                    finished = Some(built);
                    handle.stop();
                }
            })
        });
        // The author has not written this text, so a panic is not reported. The requests are then
        // answered without this build.
        std::panic::catch_unwind(run).ok()?.ok()?;
        let built = finished.filter(|built| built.run.is_some())?;
        let prepared = built.preparation.prepared().cloned();
        Some(Rebuilt { built, prepared, files })
    }
}
