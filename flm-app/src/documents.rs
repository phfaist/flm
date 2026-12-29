//! The open documents of the app: one entry per document, found by the canonical path of its
//! file, with the window that shows the document's tools page, the preview of `flm`
//! ([`Preview`]) whose watch loop runs on a thread of its own, and the windows of the help
//! browser opened from the document's window. The window loads the tools page with the
//! marker [`APP_MARKER`] in its address, so that the commands and their keys are the menu's
//! ([`mod@crate::menu`]).
//!
//! Every way a document comes in (the command line, a second start of the app, the system's
//! request, File > Open…, File > Open Recent, File > New) goes through [`Documents::open`],
//! which opens a window on the document or brings the window of a document that is open to
//! the front, and puts the document at the front of the documents opened last
//! ([`mod@crate::recent`]). A document comes in with the options `-p` and `-O` of the
//! command line that asks for it ([`DocumentOptions`]), and with none in every other way: its
//! preview builds with them. A document that is open and comes in with options starts its
//! preview again with them, in the same window.
//!
//! File > Open in Editor asks the preview of the document of the focused window, its own
//! window or a help browser's window opened from it, to open the document's file at its
//! first line in the editor of the viewer settings ([`Documents::open_in_editor`]).

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread::JoinHandle;

use flm::{Carried, DocumentOptions};
use flm::preview::{Preview, PreviewOptions, viewer_settings};
use flm_host::watch::editor::Spot;
use flm_host::watch::server::{Opener, Opening, Port};
use flm_host::watch::Handle;
use flm_host::watch::viewer::SharedViewer;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::chooser::DialogChooser;
use crate::navigation::{Origin, guarded};
use crate::recent::recent;
use crate::reveal::{TOOLS_PAGE, shown_at};
use crate::{welcome, window_size};
use crate::{report, report_and_close, warn, window_title};

/// The tabbing identifier of every document's window: macOS gathers windows that share one
/// into the tabs of one window when the author asks.
#[cfg(target_os = "macos")]
const DOCUMENTS_TABBING: &str = "io.github.phfaist.flm.documents";

/// The query of the address of a document's tools page and of the Preferences page: the
/// marker that the page is shown in a window of the app, whose menu carries the page's
/// commands and their keys, and which has a Preferences window (`PROTOCOL.md` of the watch
/// client, "In the window of a program").
pub const APP_MARKER: &str = "app";

/// The open documents, and what their previews share. The app keeps one value, in Tauri's
/// state.
pub struct Documents {
    /// The viewer settings of the process, given to each preview.
    viewer: SharedViewer,
    /// What the app carries: the extensions shipped with FLM.
    carried: Carried,
    /// Whether the maintenance of the cache is started (for the first preview served).
    cache_maintained: AtomicBool,
    /// Whether a document was asked for since the app started.
    asked: AtomicBool,
    /// The number of the next window, from which its label is made.
    next_number: AtomicU64,
    /// The entry of each open document.
    open: Mutex<Vec<Entry>>,
}

/// One open document.
struct Entry {
    /// The canonical path of the document's file, which finds the entry.
    file: PathBuf,
    /// The label of the document's window.
    label: String,
    /// The labels of the windows of the help browser opened from the document's window,
    /// those being built included.
    helps: Vec<String>,
    /// The origin of the document's preview, which its windows share.
    origin: Origin,
    /// The document's preview.
    preview: Running,
}

/// A preview that runs on a thread of its own ([`spawn_preview`]).
struct Running {
    /// The handle of the preview's watch loop.
    handle: Handle,
    /// The opener of the preview's server, which opens the document's file in the editor.
    opener: Opener,
    /// The thread that runs the preview; it ends when the watch loop stops, after the
    /// preview is dropped.
    thread: JoinHandle<()>,
}

impl Running {
    /// Stops the watch loop and waits for the thread.
    fn stop(self) {
        self.handle.stop();
        let _ = self.thread.join();
    }
}

impl Entry {
    /// Whether the window `label` is the document's window, or a help browser's window
    /// opened from it.
    fn has_window(&self, label: &str) -> bool {
        self.label == label || self.helps.iter().any(|help| help == label)
    }
}

impl Documents {
    /// The documents of a process that has none open yet, with the viewer settings of the
    /// author's home folder.
    pub fn new() -> Documents {
        Documents {
            viewer: viewer_settings(),
            carried: Carried { packages: Vec::new(), bundled: flm::shipped_extensions(), works_with_app: false },
            cache_maintained: AtomicBool::new(false),
            asked: AtomicBool::new(false),
            next_number: AtomicU64::new(1),
            open: Mutex::new(Vec::new()),
        }
    }

    /// Opens a window on the preview of `document`, an absolute path, built with `options`,
    /// closes the welcome window once the document's window shows ([`shown_at`]), and puts
    /// the document at the front of the documents opened last. When the document is open,
    /// brings its window to the front instead; with options, the window then shows the
    /// preview started again with them, and the windows of the help browser opened from it
    /// close. A file that cannot be found, a preview that cannot start, and a window that
    /// cannot be made are reported in a message dialog; a file that cannot be found or read
    /// leaves the documents opened last. An open document whose preview cannot start again
    /// keeps its preview.
    pub fn open(&self, app: &AppHandle, document: PathBuf, options: &DocumentOptions) {
        self.asked.store(true, Ordering::Relaxed);
        let file = match document_file(&document) {
            Ok(file) => file,
            Err(error) => {
                recent(app).remove(app, &document);
                return report(app, error);
            }
        };
        // The check and the listing hold the lock together, so that a document asked for
        // twice at once opens once; the lock is released before any window is touched.
        let window = {
            let mut open = self.lock();
            match open.iter().position(|entry| entry.file == file) {
                Some(index) if *options == DocumentOptions::default() => DocumentWindow::Open { label: open[index].label.clone() },
                Some(index) => match self.start(app, &document, &open[index].label, options) {
                    Ok((url, preview)) => {
                        let entry = &mut open[index];
                        let previous = std::mem::replace(&mut entry.preview, preview);
                        let helps = std::mem::take(&mut entry.helps);
                        DocumentWindow::Started { label: entry.label.clone(), origin: entry.origin.clone(), url, previous, helps }
                    }
                    Err(error) => {
                        drop(open);
                        return report(app, error);
                    }
                },
                None => {
                    // The label is chosen before the preview starts.
                    let label = format!("document-{}", self.next_number());
                    match self.start(app, &document, &label, options) {
                        Ok((url, preview)) => {
                            let origin = Origin::new(url.clone());
                            // Listed before the window exists, so that the window's closing
                            // always finds it.
                            open.push(Entry { file: file.clone(), label: label.clone(), helps: Vec::new(), origin: origin.clone(), preview });
                            DocumentWindow::ToMake { label, url, origin }
                        }
                        Err(error) => {
                            drop(open);
                            return report(app, error);
                        }
                    }
                }
            }
        };
        match window {
            DocumentWindow::Started { label, origin, url, previous, helps } => {
                // The origin first, so that the window's navigation to the preview's new
                // address stays in the window.
                origin.set(url.clone());
                if let Some(window) = app.get_webview_window(&label) {
                    let _ = window.navigate(url);
                    bring_to_front(&window);
                    welcome::close(app);
                }
                close_windows(app, &helps);
                previous.stop();
                recent(app).opened(app, &file);
            }
            DocumentWindow::Open { label } => {
                // A window still being built closes the welcome window itself, once it
                // shows.
                if let Some(window) = app.get_webview_window(&label) {
                    bring_to_front(&window);
                    welcome::close(app);
                }
                recent(app).opened(app, &file);
            }
            DocumentWindow::ToMake { label, url, origin } => {
                let builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url.clone())).title(window_title(&document));
                let builder = window_size::sized(builder, app, window_size::DOCUMENT);
                #[cfg(target_os = "macos")]
                let builder = builder.tabbing_identifier(DOCUMENTS_TABBING);
                let builder = guarded(builder, app, origin.clone(), label.clone());
                // The window shows as soon as the page arrives: the end of its load may wait
                // for the document in its frame, and for what that document loads.
                let made = shown_at(builder, PageLoadEvent::Started, TOOLS_PAGE, welcome::close).build();
                match made {
                    Ok(window) => {
                        // The preview started again with other options while the window
                        // was being made.
                        let current = origin.get();
                        if current != url {
                            let _ = window.navigate(current);
                        }
                        recent(app).opened(app, &file);
                    }
                    Err(error) => {
                        self.close(app, &label);
                        report(app, format!("Failed to open a window for ‘{}’: {error}", document.display()));
                    }
                }
            }
        }
    }

    /// Starts the preview of `document`, built with `options`, whose window has the label
    /// `label`, on a thread of its own; returns the address of its tools page, with the
    /// marker [`APP_MARKER`] as its query, and the running preview. An editor started from
    /// the preview that ends with failure is reported in a message dialog.
    ///
    /// # Errors
    ///
    /// The message of a preview that cannot start.
    fn start(&self, app: &AppHandle, document: &Path, label: &str, options: &DocumentOptions) -> Result<(Url, Running), String> {
        let mut options = PreviewOptions::new(options.build_args(document.to_owned()), self.viewer.clone());
        options.port = Port::Exactly(0);
        options.place_chooser = Some(Box::new(DialogChooser { app: app.clone(), label: label.to_owned() }));
        options.openings = Box::new({
            let app = app.clone();
            move |opening| {
                if let Opening::Failed(failure) = opening {
                    warn(&app, failure.to_string());
                }
            }
        });
        let preview = Preview::start(options, &self.carried)?;
        if !self.cache_maintained.swap(true, Ordering::Relaxed) {
            preview.maintain_cache();
        }
        let tools = preview.tools_url();
        let mut url = tools.parse::<Url>().map_err(|error| format!("Invalid address ‘{tools}’ of the preview: {error}"))?;
        url.set_query(Some(APP_MARKER));
        let handle = preview.handle();
        let opener = preview.opener();
        let thread = spawn_preview(app, preview, document, label.to_owned());
        Ok((url, Running { handle, opener, thread }))
    }

    /// The viewer settings of the process, which each preview and the Preferences window
    /// share.
    pub fn viewer(&self) -> &SharedViewer {
        &self.viewer
    }

    /// Asks the preview of the document of the window `label`, the document's window or a
    /// help browser's opened from it, to open the document's file at its first line in the
    /// editor of the viewer settings, on a thread of its own; when no editor opens, the
    /// reason is shown in a message dialog. Does nothing for any other window.
    pub fn open_in_editor(&self, app: &AppHandle, label: &str) {
        let opener = self.lock().iter().find(|entry| entry.has_window(label)).map(|entry| entry.preview.opener.clone());
        if let Some(opener) = opener {
            edit_on_a_thread(app, opener);
        }
    }

    /// Lists the window of the help browser `help`, about to be built, under the document
    /// whose window has the label `document`. Returns `false`, and lists nothing, when that
    /// document is not open.
    pub fn add_help(&self, document: &str, help: String) -> bool {
        let mut open = self.lock();
        let Some(entry) = open.iter_mut().find(|entry| entry.label == document) else {
            return false;
        };
        entry.helps.push(help);
        true
    }

    /// Whether the window `label` is the window of an open document, which shows the
    /// document's tools page.
    pub fn is_document_window(&self, label: &str) -> bool {
        self.lock().iter().any(|entry| entry.label == label)
    }

    /// The label of the window of the document of the window `label`: of the document's
    /// window itself, or of the one from which the help browser's window `label` was opened;
    /// `None` for any other window.
    pub fn document_window(&self, label: &str) -> Option<String> {
        self.lock().iter().find(|entry| entry.has_window(label)).map(|entry| entry.label.clone())
    }

    /// Whether an open document lists the window of the help browser `help`.
    pub fn lists_help(&self, help: &str) -> bool {
        self.lock().iter().any(|entry| entry.helps.iter().any(|label| label == help))
    }

    /// Takes the window `label` out of the open documents. For a document's window: stops its
    /// preview, waits for its thread, and so drops it, then closes the windows of the help
    /// browser opened from it; a help window being built closes when it is made
    /// ([`Documents::lists_help`]). For a help browser's window: takes it out of its
    /// document's list. Does nothing for any other label.
    pub fn close(&self, app: &AppHandle, label: &str) {
        let entry = {
            let mut open = self.lock();
            match open.iter().position(|entry| entry.label == label) {
                Some(index) => Some(open.remove(index)),
                None => {
                    open.iter_mut().for_each(|entry| entry.helps.retain(|help| help != label));
                    None
                }
            }
        };
        if let Some(entry) = entry {
            close_windows(app, &entry.helps);
            entry.preview.stop();
        }
    }

    /// Stops every preview, and waits for their threads.
    pub fn close_all(&self) {
        let entries = std::mem::take(&mut *self.lock());
        entries.iter().for_each(|entry| entry.preview.handle.stop());
        for entry in entries {
            entry.preview.stop();
        }
    }

    /// Asks the preview of the document of the window `label`, the document's window or a
    /// help browser's opened from it, for a build now ([`Handle::build_again`]); does
    /// nothing for any other window.
    pub fn build_again(&self, label: &str) {
        let open = self.lock();
        if let Some(entry) = open.iter().find(|entry| entry.has_window(label)) {
            entry.preview.handle.build_again();
        }
    }

    /// Returns a number that no window of the app had, from which a window's label is made.
    pub fn next_number(&self) -> u64 {
        self.next_number.fetch_add(1, Ordering::Relaxed)
    }

    /// Whether no document is open.
    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }

    /// Whether a document was asked for since the app started, whether it opened or not.
    pub fn asked(&self) -> bool {
        self.asked.load(Ordering::Relaxed)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Entry>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The window of a document that is asked for ([`Documents::open`]).
enum DocumentWindow {
    /// The document is open in the window `label`.
    Open { label: String },
    /// The document is open in the window `label`, whose navigation stays at `origin`, and
    /// its preview has started again, with the tools page at `url`: the window is to show
    /// this page, the preview `previous` to stop, and the windows of the help browser
    /// `helps`, opened from the window, to close.
    Started { label: String, origin: Origin, url: Url, previous: Running, helps: Vec<String> },
    /// The document's preview has started; its window, `label`, whose navigation stays at
    /// `origin`, is to be made on the address `url` of its tools page.
    ToMake { label: String, url: Url, origin: Origin },
}

/// Returns the canonical path of the file of `document`, which finds the document's entry:
/// two paths of one file give one path.
///
/// # Errors
///
/// The message of a path that names no file, names a folder, or cannot be read.
fn document_file(document: &Path) -> Result<PathBuf, String> {
    match std::fs::canonicalize(document) {
        Ok(file) if file.is_file() => Ok(file),
        Ok(_) => Err(format!("Invalid document ‘{}’: a document must be a file", document.display())),
        Err(error) if error.kind() == ErrorKind::NotFound => Err(format!("Missing file ‘{}’", document.display())),
        Err(error) => Err(format!("Failed to open ‘{}’: {error}", document.display())),
    }
}

/// Shows `window`, minimized or not, in front of the other windows, with the focus.
pub fn bring_to_front(window: &WebviewWindow) {
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

/// Closes each window of `labels` that is open.
fn close_windows(app: &AppHandle, labels: &[String]) {
    for label in labels {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.close();
        }
    }
}

/// Runs `preview` on a thread of its own, until its watch loop stops. A watch loop that
/// cannot start watching the files of the document's build is reported in a message dialog;
/// the window `label`, whose page nothing serves any more, closes when the dialog closes.
fn spawn_preview(app: &AppHandle, preview: Preview, document: &Path, label: String) -> JoinHandle<()> {
    let app = app.clone();
    let document = document.to_owned();
    std::thread::spawn(move || {
        let ran = preview.run(|_| (), |_| ());
        if let Err(error) = ran {
            report_and_close(&app, label, format!("Failed to start the preview of ‘{}’: {error}", document.display()));
        }
    })
}

/// Opens the document's file at its first line in the editor of the viewer settings with
/// `opener` ([`Opener::open`]); when no editor opens, shows the reason in a message dialog.
fn edit(app: &AppHandle, opener: &Opener) {
    match opener.open(opener.document(), Spot::LineColumn { line: 1, column: 1 }) {
        Opening::Opened { .. } => {}
        Opening::Unopened { place, reason } => warn(app, format!("{reason} (place to open: ‘{place}’)")),
        Opening::Refused { reason } => warn(app, reason),
        Opening::Failed(failure) => warn(app, failure.to_string()),
    }
}

/// Runs [`edit`] on a thread of its own: an editor's start does not hold the thread that
/// asks.
fn edit_on_a_thread(app: &AppHandle, opener: Opener) {
    let app = app.clone();
    std::thread::spawn(move || edit(&app, &opener));
}

/// The open documents of the app, from its state.
pub fn documents(app: &AppHandle) -> tauri::State<'_, Documents> {
    app.state::<Documents>()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The folder of the test documents of `flm`.
    fn documents_folder() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../flm/tests/documents")
    }

    #[test]
    fn two_paths_of_one_file_give_one_entry() {
        let folder = documents_folder();
        let direct = document_file(&folder.join("every-feature.flm")).unwrap();
        assert_eq!(document_file(&folder.join("./every-feature.flm")), Ok(direct.clone()));
        assert_eq!(document_file(&folder.join("../documents/every-feature.flm")), Ok(direct.clone()));
        assert!(direct.is_absolute());
    }

    #[test]
    fn two_files_give_two_entries() {
        let folder = documents_folder();
        let us = document_file(&folder.join("letter/us.flm")).unwrap();
        let europe = document_file(&folder.join("letter/europe.flm")).unwrap();
        assert_ne!(us, europe);
        assert_ne!(us, document_file(&folder.join("every-feature.flm")).unwrap());
    }

    #[test]
    fn a_missing_file_or_a_folder_gives_no_entry() {
        let folder = documents_folder();
        let missing = folder.join("missing.flm");
        assert!(document_file(&missing).is_err());
        assert!(document_file(&folder).is_err());
    }
}
