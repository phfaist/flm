//! This module holds the live preview of one document, as `flm watch` runs it, for a program
//! of your own that shows the preview: in a window of its own, for instance, or beside an
//! editor.
//!
//! A preview is two parts of the host library ([`flm_host::watch`]). The watch loop
//! ([`Watch`]) builds the document after each change of the files that the document reads.
//! The server ([`Server`]) serves the last build and the preview's pages on this machine's
//! loopback address, at a port of its own; a browser, or a web view, opens the tools page at
//! [`Preview::tools_url`]. [`Preview`] creates both parts as `flm watch` creates them, with
//! the program's services: the help pages, the `flm render` command line of an export, the
//! opening of an exported file in the system's default application, and, when the caller
//! gives one, the place chooser of *Export as…* ([`PreviewOptions::place_chooser`]).
//!
//! # Starting, running, stopping
//!
//! [`Preview::start`] makes the request to build the document from the build arguments
//! ([`BuildArgs`]), finds the editors installed on this machine, reads the schema of the
//! front matter, creates the watch loop and starts the server. Once it returns, the server
//! listens, and serves the waiting page until the first build is done.
//!
//! [`Preview::run`] runs the watch loop on the calling thread: it builds the document, tells
//! the server each event of the watch loop, and hands each event to its caller. It returns
//! when the watch loop's handle ([`Preview::handle`]) stops the watch loop
//! ([`Handle::stop`]), and the server stops then. A program that shows several documents
//! runs each preview on a thread of its own, and keeps each one's handle to stop it.
//!
//! The preview prints none of the lines of `flm watch` and handles no signal: what it has
//! to say is a value that it gives its caller (the events of the watch loop, the outcome of
//! each request to open a place in an editor, the editors found, the reason why the viewer
//! settings cannot be read), and the program decides what to show. The log lines of a build
//! (what extensions write on their console, the reports of the cache) and the warnings of
//! the cache's maintenance are written on standard error, as `flm watch` writes them, the
//! lines at the level `Info` under `-v` only ([`BuildArgs::verbose`]).
//!
//! # What a program gives once
//!
//! Two things belong to the process rather than to one preview:
//!
//! - The viewer settings ([`SharedViewer`]): how the author wants every preview shown (the
//!   theme, the editor, the side of the panel). [`viewer_settings`] reads them from the
//!   author's settings file, `.flm/settings.json` of the home folder ([`home_folder`]). A
//!   program gives the same
//!   value to each preview, so that a change made on the page of one preview reaches the
//!   pages of all of them.
//! - The maintenance of the program's cache, which [`Preview::maintain_cache`] starts. A
//!   program calls it once, when its first preview is served.
//!
//! # The viewer settings alone
//!
//! A program that shows the viewer settings in a window of their own, belonging to no
//! document (a Preferences window, as FLM's desktop application has), starts the server of
//! the viewer settings alone with [`serve_viewer_settings`], with the viewer settings it
//! gives its previews. The server serves the Preferences page at [`ViewerServer::url`], which
//! shows the viewer settings alone; a change made there reaches the pages of every preview,
//! and a change made on the page of a preview reaches the Preferences page. It builds
//! nothing, and runs until the program drops it.
//!
//! # Example
//!
//! A program that previews one document until the author presses a key:
//!
//! ```no_run
//! use flm::preview::{Preview, PreviewOptions, viewer_settings};
//!
//! let build = flm::BuildArgs { input: Some("/home/me/notes.flm".into()), ..Default::default() };
//! let options = PreviewOptions::new(build, viewer_settings());
//! let carried = flm::Carried { packages: Vec::new(), bundled: flm::shipped_extensions(), works_with_app: false };
//! let preview = Preview::start(options, &carried).expect("the preview starts");
//! preview.maintain_cache();
//! println!("Open {}", preview.tools_url());
//! let handle = preview.handle();
//! std::thread::spawn(move || {
//!     let _ = std::io::stdin().read_line(&mut String::new());
//!     handle.stop();
//! });
//! preview.run(|_event| (), |event| println!("{event:?}")).expect("the files can be watched");
//! ```

use std::path::{Path, PathBuf};
use std::sync::Arc;

use flm_host::cache::cachette::Manager;
use flm_host::files::DiskFiles;
use flm_host::output::{Naming, OutputFolder, disk_destination};
use flm_host::session::{Input, Request};
use flm_host::settings::CommandLineSetting;
use flm_host::watch::editor::{EditorCommand, EditorName, Editors};
use flm_host::watch::server::{Opener, Opening, Port, ServeError, Server, ViewerServer};
use flm_host::watch::services::PlaceChooser;
use flm_host::watch::settings::DocumentSettings;
use flm_host::watch::viewer::{SharedViewer, ViewerError};
use flm_host::watch::watcher::WatchError;
use flm_host::watch::{Event, Handle, Watch, required_definitions_setting, source_spans_setting};

use crate::app::application_folders;
use crate::schema::{SchemaOf, schema};
use crate::services::ProgramServices;
use crate::{BuildArgs, Carried};

pub use crate::services::{home_folder, viewer_settings};

/// What the caller of [`Preview::start`] gives for one preview, besides what the executable
/// carries.
///
/// [`PreviewOptions::new`] makes the options of a document with the defaults of `flm watch`;
/// each field can then be changed.
#[non_exhaustive]
pub struct PreviewOptions {
    /// The document and the options that control how it is built, as `flm watch` takes
    /// them. The document must be a file ([`BuildArgs::input`]); `flm watch` refuses
    /// `-c` and the input `-` before it starts a preview, and a preview started with them
    /// shows text that no file holds. A relative path is read relative to the process's
    /// current folder. [`PreviewOptions::new`] takes this field as its argument.
    pub build: BuildArgs,
    /// The port the server listens at. `Port::Exactly(0)` lets the system choose a free
    /// port. Default: [`Port::default`], the port 18910 or one of the ports that follow it,
    /// as for `flm watch`.
    pub port: Port,
    /// The editor in which a place of the document's source opens ([`EditorName`]: one of
    /// [`EDITORS`](flm_host::watch::editor::EDITORS), or
    /// [`CUSTOM`](flm_host::watch::editor::CUSTOM); [`EditorName::parse`] makes one from
    /// the name that a person types). It counts over the editor of the viewer settings
    /// until a page of the preview chooses an editor. Default: `None`, the editor of the
    /// viewer settings.
    pub editor: Option<EditorName>,
    /// The command that opens a place of the document's source in an editor of the author's
    /// own ([`EditorCommand`]; [`EditorCommand::parse`] makes one from the text that a
    /// person types). It counts over the editor command of the viewer settings. Default:
    /// `None`.
    pub editor_command: Option<EditorCommand>,
    /// The viewer settings of the process, shared by its previews ([`viewer_settings`]).
    pub viewer: SharedViewer,
    /// The function that receives the outcome of each request to open a place of the
    /// document's source in the editor ([`Opening`]), from a page or through
    /// [`Preview::opener`]. It is called on the server's own threads, or, for an opening
    /// asked through [`Opener::open`](flm_host::watch::server::Opener::open), on the calling
    /// thread, or on a thread of the opener's own when an editor was started. Default: a
    /// function that does nothing.
    pub openings: Box<dyn Fn(Opening) + Send + Sync>,
    /// The place chooser of an export ([`PlaceChooser`]): it asks the author where to save
    /// an export (*Export as…*), in a dialog of the caller's, such as the system's dialog
    /// for saving a file. The server calls it on the thread of the request, which waits as
    /// long as the author takes. Default: `None`, as for `flm watch`, and the tools page
    /// offers *Download* in its place.
    pub place_chooser: Option<Box<dyn PlaceChooser>>,
    /// Whether the pages carry each element's place in the document's source, through which
    /// the page script leads from an element to its source: the setting
    /// `html.source_spans=true`, or `false`, given before the settings of
    /// [`PreviewOptions::build`], so that a setting of `-O` wins over it
    /// ([`source_spans_setting`]). Default: `true`, as for `flm watch`; `flm watch
    /// --no-source-spans` sets it to `false`.
    pub source_spans: bool,
    /// Whether each build continues through the document's errors
    /// ([`Request::continue_with_errors`](flm_host::session::Request::continue_with_errors)).
    /// When it does not, a build of a document with errors stops at them and gives no output:
    /// the server keeps serving the last output, and the tools page lists the problems.
    /// Default: `true`, as for `flm watch`; `flm watch --no-continue-with-errors` sets it to
    /// `false`.
    pub continue_with_errors: bool,
    /// The file or the folder at which the files of each build are written, as `flm watch
    /// -o OUTPUT` takes it: named and placed as `flm render -o OUTPUT` names and places them
    /// ([`disk_destination`]), and served at those names, the entry file also at `/`. A
    /// relative path is read relative to the process's current folder. Default: `None`, as
    /// for `flm watch` without `-o`: nothing is written, and the files are named as in a
    /// folder (`index.html` and the files beside it).
    pub output: Option<PathBuf>,
}

impl PreviewOptions {
    /// Returns the options of the preview of the document of `build`, with the viewer
    /// settings `viewer`, and the default of every other field.
    pub fn new(build: BuildArgs, viewer: SharedViewer) -> PreviewOptions {
        PreviewOptions {
            build,
            port: Port::default(),
            editor: None,
            editor_command: None,
            viewer,
            openings: Box::new(|_| {}),
            place_chooser: None,
            source_spans: true,
            continue_with_errors: true,
            output: None,
        }
    }
}

/// The live preview of one document: a watch loop and the server that serves its builds.
/// See the [module documentation](self).
pub struct Preview {
    /// The watch loop, which [`Preview::run`] runs.
    watch: Watch,
    /// The server, which stops when the preview is dropped.
    server: Server,
    /// The manager of the program's cache, which [`Preview::maintain_cache`] maintains.
    cache: Manager,
    /// Whether `-v` was given ([`BuildArgs::verbose`]), for the log lines of the cache's
    /// maintenance.
    verbose: bool,
}

// A program that shows several documents runs each preview on a thread of its own.
const _: fn() = || {
    fn sent<T: Send>() {}
    sent::<Preview>();
};

impl Preview {
    /// Starts the preview of `options`, built with what the executable carries
    /// (`carried`, as [`run`](crate::run) takes it).
    ///
    /// The preview builds the document as `flm watch` does: its output is named as in a
    /// folder (`index.html` and the files beside it), or, with [`PreviewOptions::output`],
    /// written and named as `flm render -o` writes and names it; its pages carry the page
    /// script and its stylesheet, the stylesheet of the error marks, and, unless
    /// [`PreviewOptions::source_spans`] is `false`, each element's place in the source,
    /// through settings given before those of the command line, so that a setting of `-O`
    /// wins over them; and an export, written in the document's folder, reaches a file from
    /// there as `flm render -o` does. The editors are
    /// looked for in the folders of the environment variable `PATH` and, on macOS, in the
    /// folders of applications `/Applications` and `~/Applications`. The settings of the
    /// document are read from and written to its front matter, on disk.
    ///
    /// # Errors
    ///
    /// Returns the message that `flm watch` prints when the preview cannot start: the build
    /// arguments are not valid ([`BuildArgs::request`]), the path of
    /// [`PreviewOptions::output`] is not valid Unicode text, the schema of the front matter
    /// cannot be made, or the server cannot listen at the port.
    pub fn start(options: PreviewOptions, carried: &Carried) -> Result<Preview, String> {
        let PreviewOptions {
            build,
            port,
            editor,
            editor_command,
            viewer,
            openings,
            place_chooser,
            source_spans,
            continue_with_errors,
            output,
        } = options;
        let request = watch_request(&build, carried, continue_with_errors)?;
        let editors = find_editors(editor).with_command(editor_command);
        let document = match &request.input {
            Input::File(path) => path.clone(),
            Input::Text(_) => String::new(),
        };
        // The preview's settings start with the front matter's schema made without a
        // document, suggesting what the document's search path holds; each build that
        // prepares the document again replaces it with the schema of the packages the
        // document uses (`Server::tell`, before the caller is handed the build).
        let schema = schema(SchemaOf::FrontMatter, carried, request.extension_folders.clone())?;
        let settings = DocumentSettings::on_disk(schema, &document);
        let services = ProgramServices::new(carried, &build, &request.input, place_chooser);
        let cache = request.cache.manager.clone();
        let watch = Watch::new(request, Arc::new(DiskFiles), carried.packages.clone())
            .preview_settings(preview_files_settings(Some(source_spans), true))
            .watching_files();
        let watch = writing_at(watch, output.as_deref())?;
        let server = Server::start(port, document, watch.handle(), editors, &viewer, openings, settings, services)
            .map_err(|error| error.to_string())?;
        Ok(Preview { watch, server, cache, verbose: build.verbose })
    }

    /// The address of the tools page, `http://127.0.0.1:PORT/.flm-preview/`, which a browser
    /// or a web view opens: the document in a frame, beside the preview's tools.
    pub fn tools_url(&self) -> String {
        self.server.tools_url()
    }

    /// The handle of the watch loop: it asks for a build now, and stops the watch loop
    /// ([`Handle::stop`]), which ends [`Preview::run`]. It can be used from any thread.
    pub fn handle(&self) -> Handle {
        self.watch.handle()
    }

    /// The opener of the preview's server ([`Opener`]): it opens a place of the document's
    /// files in the editor of the viewer settings, as a page of the preview does, and
    /// returns the outcome. The document's file is named [`Opener::document`]. Like the
    /// handle, it is taken before [`Preview::run`], and can be used from any thread.
    pub fn opener(&self) -> Opener {
        self.server.opener()
    }

    /// The name of the editor in which a place opens now ([`Server::editor`]); `None` when
    /// there is no editor.
    pub fn editor(&self) -> Option<&'static str> {
        self.server.editor()
    }

    /// The editors found on this machine, with the editor and the editor command of the
    /// options ([`Server::editors`]).
    pub fn editors(&self) -> &Editors {
        self.server.editors()
    }

    /// The editor command in effect ([`Server::editor_command`]): the one of the options,
    /// else the one of the viewer settings; `None` when there is neither.
    pub fn editor_command(&self) -> Option<EditorCommand> {
        self.server.editor_command()
    }

    /// Why the file of the viewer settings cannot be read ([`Server::viewer_unreadable`]);
    /// `None` when it can, or does not exist, or there is no file. The preview goes on;
    /// `flm watch` reports the reason as an error.
    pub fn viewer_unreadable(&self) -> Option<ViewerError> {
        self.server.viewer_unreadable()
    }

    /// Starts the maintenance of the program's cache, on a thread of its own, while the
    /// preview serves its builds. The maintenance ([`Manager::maintain`]) does its work at
    /// most once a day; its failure is a warning written on standard error. A program calls
    /// it once, for its first preview.
    pub fn maintain_cache(&self) {
        crate::cache::maintain_in_background(self.cache.clone(), Arc::new(crate::ProgramLog { verbose: self.verbose }));
    }

    /// Runs the watch loop on the calling thread until its handle stops it
    /// ([`Handle::stop`]), then stops the server.
    ///
    /// For each event of the watch loop, the preview calls `before` with the event, tells the
    /// server the event ([`Server::tell`]), calls `after` with the event, and then drops the
    /// value that `before` returned. When `after` is called, the server holds the event: a
    /// page that asks for the build is served the build of an [`Event::Built`]. The value
    /// that `before` returns can hold something back until `after` is done: `flm watch`
    /// holds back the records of a build's progress this way, so that no record of a build
    /// comes after the record of its end.
    ///
    /// # Errors
    ///
    /// Returns a [`WatchError`] when the system's file watching cannot be started; nothing
    /// is built then.
    pub fn run<T>(self, mut before: impl FnMut(&Event) -> T, mut after: impl FnMut(Event)) -> Result<(), WatchError> {
        let Preview { watch, server, .. } = self;
        watch.run(|event| {
            let held = before(&event);
            server.tell(&event);
            after(event);
            drop(held);
        })
    }
}

/// Starts the server of the viewer settings alone ([`ViewerServer`]) for `viewer`, the viewer
/// settings of the process, on a port of this machine's loopback address that the system
/// chooses: see the [module documentation](self), "The viewer settings alone". The editors
/// that its page offers are found as [`Preview::start`] finds them, in the folders of the
/// environment variable `PATH` and, on macOS, in the folders of applications
/// `/Applications` and `~/Applications`; no editor counts over the one of the viewer
/// settings.
///
/// # Errors
///
/// Returns a [`ServeError`] when the server cannot listen at a port.
pub fn serve_viewer_settings(viewer: &SharedViewer) -> Result<ViewerServer, ServeError> {
    ViewerServer::start(Port::Exactly(0), find_editors(None), viewer)
}

/// The editors found on this machine ([`Editors::find`]), with `editor`, the one the program's
/// command line asks for: in the folders of the environment variable `PATH` and in the
/// folders of applications ([`application_folders`]).
fn find_editors(editor: Option<EditorName>) -> Editors {
    Editors::find(editor, std::env::var_os("PATH").as_deref(), &application_folders())
}

/// Returns the session request of the builds of `flm watch`, made from the build arguments
/// `build` with what the executable carries (`carried`), with or without a preview server.
/// Each build continues through the document's errors when `continue_with_errors` is true.
/// The output is named as in a folder (`index.html` and the files beside it), unless the
/// watch loop writes its files at a place of its own ([`writing_at`]), and the
/// current folder of the request's output folder is the process's current folder, as `flm
/// render` gives it.
///
/// # Errors
///
/// Returns the message of [`BuildArgs::request`] when the build arguments are not valid.
pub(crate) fn watch_request(build: &BuildArgs, carried: &Carried, continue_with_errors: bool) -> Result<Request, String> {
    let mut request = build.request(carried.bundled)?;
    request.continue_with_errors = continue_with_errors;
    // Without `-o`, the output is named as in a folder (`index.html` and the files beside
    // it), so that the preview's addresses do not depend on the document's name; `-o`
    // names it as `flm render -o` does (`writing_at`).
    request.naming = Naming::Folder;
    // The current folder, as `flm render` gives it: an export of the preview, written in
    // the document's folder, reaches a file from there as `flm render -o` does, and so do
    // the files of `-o`. The watch loop keeps it for those alone (`Watch::new`).
    let current = std::env::current_dir().ok().and_then(|current| crate::args::flm_path(&current).ok()).unwrap_or_default();
    request.output_folder = OutputFolder::default().with_current(current);
    Ok(request)
}

/// Returns `watch`, set to write the files of each build at `output`, a file or a folder,
/// as `flm render -o OUTPUT` writes them ([`disk_destination`], [`Watch::writing_to`]); the
/// same watch loop when `output` is `None`.
///
/// # Errors
///
/// Returns the message to report when `output` is not valid Unicode text.
pub(crate) fn writing_at(watch: Watch, output: Option<&Path>) -> Result<Watch, String> {
    let Some(output) = output else { return Ok(watch) };
    let (sink, naming) = disk_destination(&crate::args::flm_path(output)?);
    Ok(watch.writing_to(sink, naming))
}

/// Returns the settings of preview files, which the watch loop of `flm watch` gives before
/// the settings of the command line, so that a setting of `-O` wins over them
/// ([`Watch::preview_settings`]); the exports leave them out. The pages carry each
/// element's place in the document's source when `source_spans` is `Some(true)`, and carry
/// none when it is `Some(false)` ([`source_spans_setting`]); when it is `None`, no setting
/// is given, as `flm render` gives none by default. When `served` is true, the pages are
/// served by a preview server, and require the page script, its stylesheet and the
/// stylesheet of the error marks ([`required_definitions_setting`]); without a server, they
/// require none of them: a page holds the stylesheet of the error marks only when it has an
/// error mark, as a page of `flm render` does.
pub(crate) fn preview_files_settings(source_spans: Option<bool>, served: bool) -> Vec<CommandLineSetting> {
    let mut settings: Vec<CommandLineSetting> = source_spans.map(source_spans_setting).into_iter().collect();
    if served {
        settings.push(required_definitions_setting());
    }
    settings
}
