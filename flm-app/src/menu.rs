//! The app's menu: *File*, *Edit*, *View*, *Window*, and on macOS the application menu,
//! elsewhere *Help*. An item that needs a document (*Open in Editor*, *Print…*, *Build
//! Again*, *Back*, *Forward*) acts on the window that has the focus, a document's window or
//! a help browser's, and does nothing from the other windows; the other items of *View* act
//! on any window that has the focus.
//! *Window* exists on macOS and Windows; it is left out on Linux and the BSDs, where GTK
//! gives a window menu none of the system's items.
//!
//! *View > Zoom In*, *Zoom Out* and *Actual Size* (Cmd/Ctrl with `=`, `-` and `0`) zoom the
//! output of a document's window, and leave its controls at their size: the item sends its
//! command to the window's tools page ([`PageCommand`]), which runs it as its own keys do in
//! `flm watch`'s preview, on the HTML page, the text or the PDF's pages shown. In any other
//! window (a help browser's, the welcome window, the updates window, the Preferences window),
//! they zoom the whole page of the window ([`Zooms`]).
//!
//! *View > Back* and *Forward* (Cmd/Ctrl with `[` and `]`) step, in a document's window, the
//! history of the places that the links of the output shown left, in an HTML page as in a
//! PDF's pages ([`PageCommand::Back`]), as the keys and the mouse's buttons of the history do
//! in `flm watch`'s preview; in a help browser's window, the history of the help pages shown,
//! as the help browser's own *Back* and *Forward* do.
//!
//! *File > Print…* (Cmd/Ctrl+P) prints nothing: it shows a message that suggests exporting
//! the document to HTML or PDF and printing the export in another application, with the
//! buttons *Export…*, which brings the document's window to the front and opens its *Export*
//! tab ([`PageCommand::ShowExport`]), and *Cancel*.
//!
//! The last item of *File* ends the app, on Windows, Linux and the BSDs: *Exit* on Windows
//! and *Quit* (Ctrl+Q) elsewhere, as each system names it ([`quit_item`]). On these systems
//! every window shows the menu, so the item is in every window. On macOS the item *Quit FLM*
//! of the application menu ends the app.
//!
//! *File > New* lists the starter documents ([`mod@crate::starter`]), the shipped ones, a
//! separator, then the author's; Cmd/Ctrl+N is the first shipped one (the first entry
//! of the table of the module `starter::shipped`).
//!
//! *File > Open Recent* lists the documents opened last ([`mod@crate::recent`]), most recent
//! first, each by the path of its file, then *Clear Recent Files*; the welcome window shows
//! the same menu at its button *Open recent…* ([`pop_up_recent`]). *File > Show Welcome
//! Window*, between separators after it, shows the welcome window ([`mod@crate::welcome`])
//! or brings it to the front, with documents open or not.
//!
//! The item *About FLM* opens the system's panel on the app, with the data of
//! [`about_metadata`]. On macOS it is the first item of the application menu, whose items
//! *About*, *Hide* and *Quit* are named after the app (`About FLM`, `Hide FLM`, `Quit FLM`);
//! on Windows and Linux it is the first item of *Help*.
//!
//! *Check for Updates…*, the item after it, checks whether a newer release of FLM exists, and
//! shows the result in the updates window ([`crate::updates::check_now`]).
//!
//! *Third-Party Licenses*, the next item, opens the page of the licenses in the system's
//! browser. Only an app whose bundle contains that page has the item ([`licenses_page`]): the
//! app that Cargo alone builds does not.
//!
//! The Preferences window, which shows the viewer settings ([`mod@crate::preferences`]),
//! opens at *Settings…* (Cmd+,) of the application menu on macOS, after *Check for Updates…*
//! and *Third-Party Licenses*, and at *File > Preferences…* (Ctrl+,) on Windows and Linux,
//! before *Close Window*; the item acts from any window, and from none on macOS.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use flm::DocumentOptions;
use tauri::menu::{AboutMetadata, ContextMenu, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Manager, PhysicalPosition, Url, WebviewWindow, Wry};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

use crate::documents::{bring_to_front, documents};
use crate::navigation::open_in_browser;
use crate::open_chosen_document;
use crate::recent::{recent, shown};
use crate::starter::{Starter, new_document, starters};
use crate::{preferences, updates, welcome};

/// The identifiers of the app's own items and submenus.
const FILE: &str = "file";
const NEW: &str = "new";
const OPEN: &str = "open";
const OPEN_RECENT: &str = "open-recent";
const CLEAR_RECENT: &str = "clear-recent";
const NO_RECENT: &str = "no-recent";
const SHOW_WELCOME: &str = "show-welcome";
const CHECK_FOR_UPDATES: &str = "check-for-updates";
const PREFERENCES: &str = "preferences";
const THIRD_PARTY_LICENSES: &str = "third-party-licenses";
const OPEN_IN_EDITOR: &str = "open-in-editor";
const PRINT: &str = "print";
const CLOSE_WINDOW: &str = "close-window";
const QUIT: &str = "quit";
const RELOAD: &str = "reload";
const BUILD_AGAIN: &str = "build-again";
const ZOOM_IN: &str = "zoom-in";
const ZOOM_OUT: &str = "zoom-out";
const ACTUAL_SIZE: &str = "actual-size";
const BACK: &str = "back";
const FORWARD: &str = "forward";

/// The beginning of the identifier of a document of *Open Recent*, which the path of the
/// document's file follows.
const RECENT_DOCUMENT: &str = "recent:";

/// The folder of the license files among the files of the app's bundle (the section
/// `resources` of `tauri.licenses.conf.json`), and the page of it that *Third-Party Licenses*
/// opens, which `scripts/third-party-licenses.py` writes.
const LICENSES_FOLDER: &str = "licenses";
const LICENSES_PAGE: &str = "THIRD-PARTY-LICENSES.html";

/// The zoom factors that Zoom In and Zoom Out go through in a window other than a document's,
/// as browsers have them.
const ZOOMS: [f64; 13] = [0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];

/// The message of *File > Print…*.
const PRINT_MESSAGE: &str = "To print this document, export it to HTML or PDF and print using your preferred application.";

/// The label of the button of [`PRINT_MESSAGE`] that opens the *Export* tab.
const PRINT_EXPORT: &str = "Export…";

/// The label of the button of [`PRINT_MESSAGE`] that changes nothing.
const PRINT_CANCEL: &str = "Cancel";

/// The name of the DOM event by which the app sends a command to a document's tools page
/// (`PROTOCOL.md` of the watch client, "In the window of a program").
const COMMAND_EVENT: &str = "flm-preview-command";

/// Returns the app's menu.
///
/// # Errors
///
/// The error of Tauri when an item cannot be made.
pub fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let item = |id: &str, text: &str, shortcut: &str| MenuItem::with_id(app, id, text, true, Some(shortcut));
    let preferences = item(PREFERENCES, &format!("{}…", preferences::NAME), "CmdOrCtrl+,")?;
    let file = Submenu::with_id_and_items(
        app,
        FILE,
        "File",
        true,
        &[
            &Submenu::with_id(app, NEW, "New", true)?,
            &item(OPEN, "Open…", "CmdOrCtrl+O")?,
            &Submenu::with_id(app, OPEN_RECENT, "Open Recent", true)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, SHOW_WELCOME, "Show Welcome Window", true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &item(OPEN_IN_EDITOR, "Open in Editor", "CmdOrCtrl+E")?,
            &PredefinedMenuItem::separator(app)?,
            &item(PRINT, "Print…", "CmdOrCtrl+P")?,
            &PredefinedMenuItem::separator(app)?,
            #[cfg(not(target_os = "macos"))]
            &preferences,
            #[cfg(not(target_os = "macos"))]
            &PredefinedMenuItem::separator(app)?,
            &item(CLOSE_WINDOW, "Close Window", "CmdOrCtrl+W")?,
            #[cfg(not(target_os = "macos"))]
            &PredefinedMenuItem::separator(app)?,
            #[cfg(not(target_os = "macos"))]
            &quit_item(app)?,
        ],
    )?;
    let edit = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    let view = Submenu::with_items(
        app,
        "View",
        true,
        &[
            &item(RELOAD, "Reload", "CmdOrCtrl+R")?,
            &item(BUILD_AGAIN, "Build Again", "CmdOrCtrl+B")?,
            &PredefinedMenuItem::separator(app)?,
            &item(ZOOM_IN, "Zoom In", "CmdOrCtrl+=")?,
            &item(ZOOM_OUT, "Zoom Out", "CmdOrCtrl+-")?,
            &item(ACTUAL_SIZE, "Actual Size", "CmdOrCtrl+0")?,
            &PredefinedMenuItem::separator(app)?,
            &item(BACK, "Back", "CmdOrCtrl+[")?,
            &item(FORWARD, "Forward", "CmdOrCtrl+]")?,
        ],
    )?;
    let menu = Menu::with_items(app, &[&file, &edit, &view])?;
    let name = app.package_info().name.clone();
    let about = PredefinedMenuItem::about(app, Some(&format!("About {name}")), Some(about_metadata(app)))?;
    let check_for_updates = MenuItem::with_id(app, CHECK_FOR_UPDATES, "Check for Updates…", true, None::<&str>)?;
    let licenses = MenuItem::with_id(app, THIRD_PARTY_LICENSES, "Third-Party Licenses", true, None::<&str>)?;
    let mut on_the_app: Vec<&dyn IsMenuItem<Wry>> = vec![&about, &check_for_updates];
    if licenses_page(app).is_some() {
        on_the_app.push(&licenses);
    }
    #[cfg(target_os = "macos")]
    let application = Submenu::with_items(
        app,
        &name,
        true,
        &[
            &PredefinedMenuItem::separator(app)?,
            &preferences,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::services(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, Some(&format!("Hide {name}")))?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::quit(app, Some(&format!("Quit {name}")))?,
        ],
    )?;
    #[cfg(target_os = "macos")]
    application.prepend_items(&on_the_app)?;
    #[cfg(target_os = "macos")]
    menu.prepend(&application)?;
    // GTK gives a window menu none of the system's items.
    #[cfg(not(any(target_os = "linux", target_os = "dragonfly", target_os = "freebsd", target_os = "netbsd", target_os = "openbsd")))]
    menu.append(&Submenu::with_id_and_items(
        app,
        tauri::menu::WINDOW_SUBMENU_ID,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
            #[cfg(target_os = "macos")]
            &PredefinedMenuItem::separator(app)?,
            #[cfg(target_os = "macos")]
            &PredefinedMenuItem::bring_all_to_front(app, None)?,
        ],
    )?)?;
    #[cfg(not(target_os = "macos"))]
    menu.append(&Submenu::with_id_and_items(app, tauri::menu::HELP_SUBMENU_ID, "Help", true, &on_the_app)?)?;
    Ok(menu)
}

/// Returns the item of *File* that ends the app on Windows, Linux and the BSDs: *Exit* on
/// Windows, *Quit* with the shortcut Ctrl+Q elsewhere.
///
/// The item is the app's own: the predefined item of Tauri's menus does nothing with GTK,
/// and on Windows it ends the process without the app's exit events, so that the previews
/// would not stop the programs they started.
#[cfg(not(target_os = "macos"))]
fn quit_item(app: &AppHandle) -> tauri::Result<MenuItem<Wry>> {
    if cfg!(target_os = "windows") {
        MenuItem::with_id(app, QUIT, "Exit", true, None::<&str>)
    } else {
        MenuItem::with_id(app, QUIT, "Quit", true, Some("CmdOrCtrl+Q"))
    }
}

/// Returns the data of the About panel: the app's name and version, its authors, copyright
/// line, license and icon, and a line on what it is with the project's address. macOS's
/// panel shows the name, the version, the copyright line, the icon and the credits, which
/// hold the line and the address; the panels of Windows and Linux show the comments and the
/// website, named by its address, instead, and the authors and the license.
///
/// The copyright line and the line on what the app is are those of the `bundle` section of
/// `tauri.conf.json` (`copyright`, `shortDescription`), which the bundles of the app carry
/// too.
pub fn about_metadata(app: &AppHandle) -> AboutMetadata<'static> {
    let package = app.package_info();
    let bundle = &app.config().bundle;
    let description = bundle.short_description.clone().filter(|description| !description.is_empty());
    let website = env!("CARGO_PKG_REPOSITORY");
    let credits = match &description {
        Some(description) => format!("{description}\n{website}"),
        None => website.to_owned(),
    };
    AboutMetadata {
        name: Some(package.name.clone()),
        version: Some(package.version.to_string()),
        authors: Some(env!("CARGO_PKG_AUTHORS").split(':').map(str::to_owned).collect()),
        comments: description,
        copyright: bundle.copyright.clone(),
        license: Some(env!("CARGO_PKG_LICENSE").to_owned()),
        website: Some(website.to_owned()),
        website_label: Some(website.to_owned()),
        credits: Some(credits),
        icon: app.default_window_icon().map(|icon| icon.clone().to_owned()),
        ..AboutMetadata::default()
    }
}

/// Returns the address of the page of the third-party licenses in the files of the app's
/// bundle, or `None` when the app has no such page.
fn licenses_page(app: &AppHandle) -> Option<Url> {
    // Not `app.path()`, which panics while the menu is made: Tauri sets it up after.
    let resources = tauri::utils::platform::resource_dir(app.package_info(), &tauri::Env::default()).ok()?;
    // Joined one name at a time: on Windows, Tauri gives the folder as a path that begins
    // with `\\?\`, in which `/` does not separate names.
    let page = resources.join(LICENSES_FOLDER).join(LICENSES_PAGE);
    if page.is_file() { Url::from_file_path(page).ok() } else { None }
}

/// Shows the starters ([`starters`]) in *File > New*, read again from the author's folder,
/// and the documents opened last in *File > Open Recent*. Called on the main thread.
pub fn refresh(app: &AppHandle) {
    // A submenu that cannot be filled is shown as far as it is: the documents are also found
    // with File > Open…, and the first shipped starter is the first item of
    // *New*.
    if let Some(new) = file_submenu(app, NEW) {
        let _ = starter_items(app, &new, &starters());
    }
    if let Some(open_recent) = file_submenu(app, OPEN_RECENT) {
        let _ = recent_items(app, &open_recent, &recent(app).documents());
    }
}

/// Shows the submenu *File > Open Recent* as a menu of its own in `window`, its upper left
/// corner at the point `at` of the window. A choice in it is a choice in *File > Open
/// Recent*.
pub fn pop_up_recent(app: &AppHandle, window: &WebviewWindow, at: PhysicalPosition<i32>) {
    if let Some(open_recent) = file_submenu(app, OPEN_RECENT) {
        let _ = open_recent.popup_at(window.as_ref().window(), at);
    }
}

/// The submenu `id` of *File*.
fn file_submenu(app: &AppHandle, id: &str) -> Option<Submenu<Wry>> {
    app.menu()?.get(FILE)?.as_submenu()?.get(id)?.as_submenu().cloned()
}

/// Replaces the items of the submenu `new` with an item for each of `starters`, and a
/// separator between the shipped ones and the author's. The first shipped starter
/// ([`Starter::is_first_shipped`]) has the shortcut Cmd/Ctrl+N.
fn starter_items(app: &AppHandle, new: &Submenu<Wry>, starters: &[Starter]) -> tauri::Result<()> {
    for item in new.items()? {
        new.remove(&item)?;
    }
    for (index, starter) in starters.iter().enumerate() {
        if index > 0 && !starter.is_shipped() && starters[index - 1].is_shipped() {
            new.append(&PredefinedMenuItem::separator(app)?)?;
        }
        let shortcut = starter.is_first_shipped().then_some("CmdOrCtrl+N");
        // `&` marks a letter of a keyboard shortcut in a menu's text; `&&` is `&` itself.
        let text = starter.name().replace('&', "&&");
        new.append(&MenuItem::with_id(app, starter.id(), text, true, shortcut)?)?;
    }
    Ok(())
}

/// Replaces the items of the submenu `recent` with an item for each of `documents`, then
/// *Clear Recent Files*; with no document, with one item that says so and does nothing.
fn recent_items(app: &AppHandle, recent: &Submenu<Wry>, documents: &[PathBuf]) -> tauri::Result<()> {
    for item in recent.items()? {
        recent.remove(&item)?;
    }
    for document in documents {
        // The list holds only paths that are Unicode text.
        let id = format!("{RECENT_DOCUMENT}{}", document.to_string_lossy());
        // `&` marks a letter of a keyboard shortcut in a menu's text; `&&` is `&` itself.
        let text = shown(document).replace('&', "&&");
        recent.append(&MenuItem::with_id(app, id, text, true, None::<&str>)?)?;
    }
    if documents.is_empty() {
        return recent.append(&MenuItem::with_id(app, NO_RECENT, "No Recent Files", false, None::<&str>)?);
    }
    recent.append(&PredefinedMenuItem::separator(app)?)?;
    recent.append(&MenuItem::with_id(app, CLEAR_RECENT, "Clear Recent Files", true, None::<&str>)?)
}

/// Carries out the item of the app's menu that `event` names, on the window that has the
/// focus.
pub fn on_menu_event(app: &AppHandle, event: MenuEvent) {
    let id = event.id().as_ref();
    match id {
        OPEN => return open_chosen_document(app),
        CLEAR_RECENT => return recent(app).clear(app),
        SHOW_WELCOME => return welcome::show(app),
        CHECK_FOR_UPDATES => return updates::check_now(app),
        PREFERENCES => return preferences::show(app),
        // As at the end of the app's last window on Windows and Linux: the previews stop
        // with the app ([`RunEvent::Exit`](tauri::RunEvent::Exit) in `main`).
        QUIT => return app.exit(0),
        THIRD_PARTY_LICENSES => {
            if let Some(page) = licenses_page(app) {
                open_in_browser(app, &page);
            }
            return;
        }
        _ => {}
    }
    if let Some(starter) = Starter::from_id(id) {
        new_document(app, &starter);
        return;
    }
    if let Some(document) = id.strip_prefix(RECENT_DOCUMENT) {
        documents(app).open(app, Path::new(document).to_owned(), &DocumentOptions::default());
        return;
    }
    let Some(window) = app.webview_windows().into_values().find(|window| window.is_focused().unwrap_or(false)) else {
        return;
    };
    let shows_document = || documents(app).is_document_window(window.label());
    // A document's window, or a help browser's window opened from one.
    let belongs_to_document = || documents(app).document_window(window.label()).is_some();
    match id {
        CLOSE_WINDOW => {
            let _ = window.close();
        }
        RELOAD => {
            let _ = window.reload();
        }
        OPEN_IN_EDITOR => documents(app).open_in_editor(app, window.label()),
        PRINT => print(app, &window),
        BUILD_AGAIN => documents(app).build_again(window.label()),
        ZOOM_IN if shows_document() => PageCommand::ZoomIn.send(&window),
        ZOOM_OUT if shows_document() => PageCommand::ZoomOut.send(&window),
        ACTUAL_SIZE if shows_document() => PageCommand::ResetZoom.send(&window),
        ZOOM_IN => zooms(app).step(&window, 1),
        ZOOM_OUT => zooms(app).step(&window, -1),
        ACTUAL_SIZE => zooms(app).set(&window, 1.0),
        BACK if belongs_to_document() => PageCommand::Back.send(&window),
        FORWARD if belongs_to_document() => PageCommand::Forward.send(&window),
        _ => {}
    }
}

/// A command of the menu that a document's tools page carries out, as its own key or button
/// of the same command does in `flm watch`'s preview; the help browser carries out
/// [`Back`](PageCommand::Back) and [`Forward`](PageCommand::Forward) on its own history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PageCommand {
    /// One step in, on the level of the zoom of the output shown.
    ZoomIn,
    /// One step out, on the same level.
    ZoomOut,
    /// The same level back to its default.
    ResetZoom,
    /// Back, in the history of the places that the links of the output shown left: an HTML
    /// page's links within the page, or a PDF's links.
    Back,
    /// Forward, in the same history.
    Forward,
    /// Open the *Export* tab, with the focus in it.
    ShowExport,
}

impl PageCommand {
    /// The name of the command, the detail of the event that sends it.
    fn detail(self) -> &'static str {
        match self {
            PageCommand::ZoomIn => "zoom-in",
            PageCommand::ZoomOut => "zoom-out",
            PageCommand::ResetZoom => "zoom-reset",
            PageCommand::Back => "back",
            PageCommand::Forward => "forward",
            PageCommand::ShowExport => "show-export",
        }
    }

    /// The script that sends the command to the tools page in which it runs: it dispatches the
    /// event [`COMMAND_EVENT`] on the page's window, with the command's name as its detail.
    fn script(self) -> String {
        format!("window.dispatchEvent(new CustomEvent('{COMMAND_EVENT}', {{ detail: '{}' }}));", self.detail())
    }

    /// Sends the command to the page that `window`, a document's window or a help browser's,
    /// shows. A page that is not loaded, or does not listen for the event, does nothing.
    fn send(self, window: &WebviewWindow) {
        let _ = window.eval(self.script());
    }
}

/// Carries out *File > Print…* from `window`. For a document's window, or a help browser's
/// opened from it, shows the message [`PRINT_MESSAGE`] attached to `window`, with the buttons
/// [`PRINT_EXPORT`], which brings the document's window to the front and opens its *Export*
/// tab, and [`PRINT_CANCEL`], which changes nothing. Does nothing from any other window.
fn print(app: &AppHandle, window: &WebviewWindow) {
    let Some(document) = documents(app).document_window(window.label()) else {
        return;
    };
    let buttons = MessageDialogButtons::OkCancelCustom(PRINT_EXPORT.to_owned(), PRINT_CANCEL.to_owned());
    app.dialog().message(PRINT_MESSAGE).title("FLM").buttons(buttons).parent(window).show({
        let app = app.clone();
        move |export| {
            if !export {
                return;
            }
            if let Some(window) = app.get_webview_window(&document) {
                bring_to_front(&window);
                PageCommand::ShowExport.send(&window);
            }
        }
    });
}

/// The zoom factor of each window whose page is zoomed, which Tauri does not give. The app
/// keeps one value, in Tauri's state.
#[derive(Default)]
pub struct Zooms(Mutex<HashMap<String, f64>>);

impl Zooms {
    /// Sets the zoom of `window` to the factor after its own in [`ZOOMS`] (`direction` 1) or
    /// before it (`direction` -1), when there is one.
    fn step(&self, window: &WebviewWindow, direction: isize) {
        let current = self.lock().get(window.label()).copied().unwrap_or(1.0);
        let next = if direction > 0 { ZOOMS.iter().find(|&&zoom| zoom > current + 1e-6) } else { ZOOMS.iter().rev().find(|&&zoom| zoom < current - 1e-6) };
        if let Some(&zoom) = next {
            self.set(window, zoom);
        }
    }

    /// Sets the zoom of `window` to `zoom`.
    fn set(&self, window: &WebviewWindow, zoom: f64) {
        if window.set_zoom(zoom).is_ok() {
            self.lock().insert(window.label().to_owned(), zoom);
        }
    }

    /// Forgets the zoom of the window `label`, which closed.
    pub fn forget(&self, label: &str) {
        self.lock().remove(label);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, f64>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The zoom factors of the windows, from the app's state.
pub fn zooms(app: &AppHandle) -> tauri::State<'_, Zooms> {
    app.state::<Zooms>()
}

#[cfg(test)]
mod tests {
    use super::{COMMAND_EVENT, LICENSES_FOLDER, PageCommand};

    /// The `bundle` section of `tauri.conf.json`.
    fn bundle() -> serde_json::Value {
        let config: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        config["bundle"].clone()
    }

    #[test]
    fn the_about_panel_finds_its_lines_in_the_configuration() {
        let bundle = bundle();
        assert!(bundle["copyright"].as_str().is_some_and(|line| !line.is_empty()));
        assert!(bundle["shortDescription"].as_str().is_some_and(|line| !line.is_empty()));
    }

    #[test]
    fn the_first_png_of_the_icons_is_icons_icon_png() {
        // On Linux and macOS the windows' icon, which the About panel shows, is the first PNG
        // of the list.
        let bundle = bundle();
        let first_png = bundle["icon"].as_array().unwrap().iter().filter_map(|icon| icon.as_str()).find(|icon| icon.ends_with(".png"));
        assert_eq!(first_png, Some("icons/icon.png"));
    }

    #[test]
    fn the_bundle_puts_the_license_files_where_the_menu_looks_for_them() {
        let config: serde_json::Value = serde_json::from_str(include_str!("../tauri.licenses.conf.json")).unwrap();
        assert_eq!(config["bundle"]["resources"]["target/licenses/"], format!("{LICENSES_FOLDER}/"));
    }

    #[test]
    fn the_tools_page_handles_the_event_and_the_commands_that_the_menu_sends() {
        let source = include_str!("../../npm/flm-watchclient/src/tools/state/host.ts");
        let event = source.lines().find_map(|line| line.trim().strip_prefix("export const COMMAND_EVENT = '")?.strip_suffix("';"));
        assert_eq!(event, Some(COMMAND_EVENT));
        let handled: Vec<&str> = source.lines().filter_map(|line| line.trim().strip_prefix("case '")?.strip_suffix("':")).collect();
        let commands = [PageCommand::ZoomIn, PageCommand::ZoomOut, PageCommand::ResetZoom, PageCommand::Back, PageCommand::Forward, PageCommand::ShowExport];
        for command in commands {
            assert!(handled.contains(&command.detail()), "{command:?}");
            let script = command.script();
            assert!(script.contains(&format!("new CustomEvent('{COMMAND_EVENT}', ")), "{script}");
            assert!(script.contains(&format!("detail: '{}' ", command.detail())), "{script}");
        }
    }
}
