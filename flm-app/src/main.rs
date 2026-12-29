//! The desktop application of FLM: `flm-app [-p PROFILE] [-O FEATURE.KEY=VALUE]… FILE…`
//! opens a window on the live preview of each document `FILE`, the tools page of `flm watch`
//! in a web view. The options `-p` and `-O`, those of `flm app` ([`DocumentOptions`]), apply
//! to every document of the command line: each preview builds with the profile and the
//! settings given. With no file, the app shows its welcome window ([`mod@welcome`]), which
//! offers the starter documents and the opening of a document. An invalid command line is
//! reported in a message dialog; `--help` prints the command line's help and ends.
//!
//! The app keeps one window per document ([`mod@documents`]): a document that is open again
//! brings its window to the front, and, asked for with options, its window shows the
//! preview built with them. One process of the app runs per user session: a second start
//! hands its command line to the running app and ends. On macOS the app also opens the files
//! that the system asks it to open, with no options.
//!
//! When the window of the last document closes, the welcome window shows. The author leaves
//! the app with no window by closing the welcome window: on macOS the app then keeps running,
//! and shows the welcome window at a click on the Dock icon; elsewhere it ends. The menu item
//! *Quit* (*Exit* on Windows) ends the app from any window, with the documents open: it is the
//! last item of *File* on Windows and Linux, and *Quit FLM* of the application menu on macOS.
//!
//! Each document's window shows the tools page that the preview's server serves on this
//! machine's loopback address, as a browser shows it. The app has two pages of its own, the
//! welcome page and the page of the updates window, and grants the pages it shows none of
//! Tauri's commands. A document's window stays on its preview's pages: the help browser
//! opens in a window of the app, the Preferences page in the Preferences window, and every
//! other address in the system's browser ([`navigation`]). *Export as…* asks for the place
//! in the system's dialog for saving a file ([`chooser`]).
//!
//! The viewer settings, which every document shares, are in the Preferences window
//! (*Settings* on macOS), which belongs to no document ([`mod@preferences`]); a document's
//! window offers no *Viewer* tab.
//!
//! File > New copies a starter document to a place chosen in the system's dialog for saving
//! a file, then opens its window ([`mod@starter`]). File > Open
//! Recent lists the documents opened last ([`mod@recent`]). File > Open in Editor opens the
//! file of the document of the window in the editor of the viewer settings.
//!
//! The app checks on its own, daily by default, whether a newer release of FLM exists, and
//! at the menu item *Check for Updates…*. The updates window shows a newer release, with a
//! link to the page from which the author installs it ([`mod@updates`]).
//!
//! On Unix the app first sets its program search path to the one of the author's login
//! shell, so that the programs which the previews start are found as in a terminal
//! (the module `search_path`, which exists on Unix alone).

// On Windows, the program built in release mode opens no console window beside its windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_file;
mod chooser;
mod documents;
mod menu;
mod navigation;
mod preferences;
mod recent;
mod reveal;
#[cfg(unix)]
mod search_path;
mod starter;
mod updates;
mod welcome;
mod window_size;

use std::path::{Path, PathBuf};

use flm::DocumentOptions;
use tauri::{AppHandle, Manager, RunEvent, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

use documents::{Documents, documents};
use menu::{Zooms, zooms};
use preferences::Preferences;
use recent::Recent;

fn main() {
    // First, before any thread starts (see the module).
    #[cfg(unix)]
    search_path::set_from_login_shell();
    let at_start = match DocumentOptions::parse_line(std::env::args_os()) {
        // `--help`, which `clap` gives as an error.
        Err(error) if !error.use_stderr() => error.exit(),
        parsed => asked(parsed, std::env::current_dir()),
    };
    let asks_at_start = at_start.as_ref().map_or(true, |asked| asked.documents.is_empty());
    let app = tauri::Builder::default()
        // First, so that a second start ends before anything else is set up.
        .plugin(tauri_plugin_single_instance::init(|app, args, folder| {
            // The folder is empty when the second start could not read its current folder.
            let folder = if folder.is_empty() { Err(std::io::Error::other("unknown current folder")) } else { Ok(PathBuf::from(folder)) };
            match asked(DocumentOptions::parse_line(args), folder) {
                Ok(asked) if asked.documents.is_empty() => welcome::show(app),
                Ok(asked) => open_documents(app, asked.documents, &asked.options),
                Err(message) => report(app, message),
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(Documents::new())
        .manage(Zooms::default())
        .manage(Recent::new())
        .manage(Preferences::default())
        .menu(menu::menu)
        .on_menu_event(menu::on_menu_event)
        .setup(move |app| {
            menu::refresh(app.handle());
            updates::start_scheduled_checks(app.handle());
            match at_start {
                Ok(asked) => open_documents(app.handle(), asked.documents, &asked.options),
                Err(message) => report(app.handle(), message),
            }
            Ok(())
        })
        .build(tauri::generate_context!());
    let app = match app {
        Ok(app) => app,
        Err(error) => {
            eprintln!("flm-app: Failed to start the app: {error}");
            std::process::exit(1);
        }
    };
    app.run(move |app, event| match event {
        // On macOS, a document that the system asks the app to open at its start arrives
        // (`RunEvent::Opened`) before `Ready`, so it is already asked for here and the
        // welcome window does not show.
        RunEvent::Ready if asks_at_start => {
            if !documents(app).asked() {
                welcome::show(app);
            }
        }
        #[cfg(target_os = "macos")]
        RunEvent::Opened { urls } => open_documents(app, urls.iter().map(opened_document).collect(), &DocumentOptions::default()),
        // The click on the Dock icon.
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => welcome_with_no_window(app),
        // On macOS the app keeps running when its last window closes, as applications do
        // there.
        #[cfg(target_os = "macos")]
        RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
        RunEvent::WindowEvent { label, event: WindowEvent::Destroyed, .. } => {
            documents(app).close(app, &label);
            zooms(app).forget(&label);
            // Off macOS, Tauri ends the app after this event when no window is open: the
            // welcome window is made here, before. The author leaves the app by closing the
            // welcome window, and the updates window or the Preferences window alone keeps
            // no app open.
            if label != welcome::LABEL && counts_as_open(&label) {
                welcome_with_no_window(app);
            }
        }
        RunEvent::Exit => {
            documents(app).close_all();
            flm_host::host_programs::stop_running_programs();
        }
        _ => {}
    });
}

/// What a command line of the app asks for: documents, and the options with which each of
/// them is opened.
#[derive(Debug, PartialEq)]
struct Asked {
    /// The options `-p` and `-O`, which apply to every document.
    options: DocumentOptions,
    /// Each document as an absolute path, or the message of its failure.
    documents: Vec<Result<PathBuf, String>>,
}

/// Returns what a command line of the app asks for, from `parsed`, the command line as
/// [`DocumentOptions::parse_line`] parses it: each document as an absolute path, a relative
/// path found from the current folder `folder` ([`document_paths`]).
///
/// # Errors
///
/// For an invalid command line, the message for a message dialog: the first line of
/// `clap`'s message.
fn asked(parsed: Result<(DocumentOptions, Vec<PathBuf>), impl std::fmt::Display>, folder: std::io::Result<PathBuf>) -> Result<Asked, String> {
    match parsed {
        Ok((options, documents)) => Ok(Asked { options, documents: document_paths(documents, folder) }),
        Err(error) => {
            let text = error.to_string();
            let first = text.lines().next().unwrap_or_default();
            Err(format!("Invalid command line of the app: {}", first.strip_prefix("error: ").unwrap_or(first)))
        }
    }
}

/// Returns the documents `documents` as absolute paths, a relative path found from the
/// current folder `folder`.
///
/// # Errors
///
/// For each relative path when the current folder cannot be read, the message of its
/// failure.
fn document_paths(documents: Vec<PathBuf>, folder: std::io::Result<PathBuf>) -> Vec<Result<PathBuf, String>> {
    documents
        .into_iter()
        .map(|document| {
            if document.is_absolute() {
                return Ok(document);
            }
            match &folder {
                // `components` leaves out the folders `.` inside the path.
                Ok(folder) => Ok(folder.join(&document).components().collect()),
                Err(error) => Err(format!("Failed to find the absolute path of ‘{}’: {error}", document.display())),
            }
        })
        .collect()
}

/// Returns the document of the file address `url`, which the system asks the app to open.
///
/// # Errors
///
/// The message of an address that is not a file's.
#[cfg(target_os = "macos")]
fn opened_document(url: &tauri::Url) -> Result<PathBuf, String> {
    url.to_file_path().map_err(|()| format!("Invalid document ‘{url}’: a document must be a file"))
}

/// Opens each document of `documents`, an absolute path, with `options` ([`Documents::open`]),
/// and reports each failure that `documents` holds in a message dialog.
fn open_documents(app: &AppHandle, documents: Vec<Result<PathBuf, String>>, options: &DocumentOptions) {
    for document in documents {
        match document {
            Ok(document) => self::documents(app).open(app, document, options),
            Err(error) => report(app, error),
        }
    }
}

/// Returns the title of the window of `document`: its file name followed by `– FLM`.
fn window_title(document: &Path) -> String {
    let name = document.file_name().map_or_else(|| document.display().to_string(), |name| name.to_string_lossy().into_owned());
    format!("{name} – FLM")
}

/// Shows the system's dialog for opening a file, and opens the document chosen in a window of
/// its own, beside the windows that are open, or brings its window to the front when it is
/// open. When the author cancels the dialog, nothing happens.
fn open_chosen_document(app: &AppHandle) {
    app.dialog().file().pick_file({
        let app = app.clone();
        move |chosen| {
            let Some(chosen) = chosen else { return };
            let name = chosen.to_string();
            match chosen.into_path() {
                Ok(document) => documents(&app).open(&app, document, &DocumentOptions::default()),
                Err(error) => report(&app, format!("Failed to open ‘{name}’: {error}")),
            }
        }
    });
}

/// Shows the welcome window when no window is open ([`counts_as_open`]) and no document is
/// being opened.
fn welcome_with_no_window(app: &AppHandle) {
    if documents(app).is_empty() && !app.webview_windows().keys().any(|label| counts_as_open(label)) {
        welcome::show(app);
    }
}

/// Whether the window `label` counts as a window open: every window but the updates window
/// and the Preferences window.
fn counts_as_open(label: &str) -> bool {
    label != updates::LABEL && label != preferences::LABEL
}

/// Shows `message` in a native message dialog. When the dialog closes and no window is
/// open, the welcome window shows.
fn report(app: &AppHandle, message: String) {
    show_error(app, message, None);
}

/// Shows `message` in a native message dialog, a warning that changes nothing of the
/// documents open.
fn warn(app: &AppHandle, message: String) {
    app.dialog().message(message).kind(MessageDialogKind::Warning).title("FLM").show(|_| {});
}

/// Shows `message` in a native message dialog, and closes the window `label` when the
/// dialog closes, with its preview. When no window is left open, the welcome window shows.
fn report_and_close(app: &AppHandle, label: String, message: String) {
    show_error(app, message, Some(label));
}

/// Shows `message` in a native message dialog; when the dialog closes, closes the window
/// `closing` and its preview, if given, and shows the welcome window when no window is left
/// open ([`welcome_with_no_window`]).
fn show_error(app: &AppHandle, message: String, closing: Option<String>) {
    app.dialog().message(message).kind(MessageDialogKind::Error).title("FLM").show({
        let app = app.clone();
        move |_| {
            if let Some(label) = &closing {
                documents(&app).close(&app, label);
                if let Some(window) = app.get_webview_window(label) {
                    let _ = window.close();
                }
            }
            welcome_with_no_window(&app);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(paths: &[&str]) -> Vec<PathBuf> {
        paths.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn the_app_s_command_line_gives_each_document_the_options() {
        let folder = std::env::temp_dir().join("notes");
        let line = ["flm-app", "-p", "latex-rendered", "paper.flm", "-O", "text.width=60", "--option=html.source_spans=false", "letter.flm"];
        let request = asked(DocumentOptions::parse_line(line), Ok(folder.clone())).unwrap();
        let options = DocumentOptions {
            profile: Some("latex-rendered".to_owned()),
            options: vec!["text.width=60".to_owned(), "html.source_spans=false".to_owned()],
        };
        assert_eq!(request, Asked { options: options.clone(), documents: vec![Ok(folder.join("paper.flm")), Ok(folder.join("letter.flm"))] });
        let build = request.options.build_args(folder.join("paper.flm"));
        assert_eq!((build.input, build.profile, build.options), (Some(folder.join("paper.flm")), options.profile, options.options));
        assert!(asked(DocumentOptions::parse_line(["flm-app", "--unknown", "paper.flm"]), Ok(folder)).is_err());
    }

    #[test]
    fn a_document_given_by_a_relative_path_is_found_from_the_current_folder() {
        let folder = std::env::temp_dir().join("notes");
        assert_eq!(
            document_paths(paths(&["chapters/paper.flm", "./paper.flm", "../paper.flm"]), Ok(folder.clone())),
            [Ok(folder.join("chapters/paper.flm")), Ok(folder.join("paper.flm")), Ok(folder.join("../paper.flm"))]
        );
    }

    #[test]
    fn a_document_given_by_an_absolute_path_is_kept() {
        let document = std::env::temp_dir().join("paper.flm");
        assert_eq!(document_paths(vec![document.clone()], Err(std::io::Error::other("unknown current folder"))), [Ok(document)]);
    }

    #[test]
    fn each_argument_gives_a_document_or_its_failure() {
        let document = std::env::temp_dir().join("paper.flm");
        assert_eq!(document_paths(Vec::new(), Ok(std::env::temp_dir())), []);
        let result = document_paths(vec![document.clone(), "notes.flm".into()], Err(std::io::Error::other("unknown current folder")));
        assert!(matches!(result.as_slice(), [Ok(first), Err(_)] if *first == document));
    }
}
