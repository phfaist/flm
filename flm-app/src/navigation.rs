//! Where the addresses that a window's page asks for go: the preview's own pages stay in the
//! window, the help browser opens in a window of the app, the Preferences page shows the
//! app's Preferences window ([`mod@crate::preferences`]), a web address of another origin
//! opens in the system's browser and a `mailto:` address in the system's mail program, and
//! every other address is refused with a message. A window downloads nothing.

use std::sync::{Arc, PoisonError, RwLock};

use flm_host::watch::server::{HELP, PREFERENCES};
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Url, WebviewUrl, WebviewWindowBuilder, Wry};

use crate::{documents::documents, preferences, report, window_size};

/// Where an address goes, from the window of a preview or from the Preferences window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Destination {
    /// A page of the preview's own origin, other than the help browser and the Preferences
    /// page.
    Preview,
    /// The help browser alone, `/.flm-preview/help` at the preview's own origin.
    HelpBrowser,
    /// The Preferences page, `/.flm-preview/preferences` at the origin of the window's
    /// server: the server of a document's preview, which does not serve it, or the server
    /// of the viewer settings alone, which the Preferences window shows. The app shows it in
    /// its Preferences window.
    Preferences,
    /// An empty page of the web view, `about:blank` or `about:srcdoc`, which loads nothing.
    Blank,
    /// An address of another origin whose scheme is `http` or `https`, or an address of
    /// the scheme `mailto`, which the system's browser or mail program opens.
    Elsewhere,
    /// Any other address outside the preview's origin (a file of this machine, the scheme of
    /// another program, `data:`, an `about:` address other than the empty pages), which is
    /// loaded nowhere and handed to no program.
    Refused,
}

/// The address of the tools page of a document's preview, which the windows of the document
/// share: the preview's origin, at which their navigation stays ([`guarded`]). It changes when
/// the document's preview starts again with other options, and so listens at another port.
#[derive(Clone)]
pub struct Origin(Arc<RwLock<Url>>);

impl Origin {
    /// The origin of the preview whose tools page is at `tools`.
    pub fn new(tools: Url) -> Origin {
        Origin(Arc::new(RwLock::new(tools)))
    }

    /// Returns the address of the tools page.
    pub fn get(&self) -> Url {
        self.0.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Makes `tools` the address of the tools page.
    pub fn set(&self, tools: Url) {
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = tools;
    }
}

/// Returns where the address `address` goes from a window whose server's pages have the
/// origin of `origin`: a window of the preview whose tools page is at `origin`, or the
/// Preferences window, whose page is at `origin` (any address of the server: only its
/// origin counts).
pub fn destination(address: &Url, origin: &Url) -> Destination {
    // An `about:` address has an origin of its own, which no server has.
    if address.origin() == origin.origin() {
        match address.path() {
            HELP => Destination::HelpBrowser,
            PREFERENCES => Destination::Preferences,
            _ => Destination::Preview,
        }
    } else {
        outside(address)
    }
}

/// Returns where the address `address`, outside a preview's origin, goes: [`Destination::Blank`],
/// [`Destination::Elsewhere`] or [`Destination::Refused`].
pub fn outside(address: &Url) -> Destination {
    if address.scheme() == "about" && matches!(address.path(), "blank" | "srcdoc") {
        Destination::Blank
    } else if matches!(address.scheme(), "http" | "https" | "mailto") {
        Destination::Elsewhere
    } else {
        Destination::Refused
    }
}

/// Returns whether `address` has the origin of `page`, the address of one of the app's own
/// pages: the same scheme, host and port. The app's own scheme is not one of the web's, whose
/// addresses alone have an origin that `Url::origin` compares.
pub fn same_origin(address: &Url, page: &Url) -> bool {
    address.scheme() == page.scheme() && address.host() == page.host() && address.port_or_known_default() == page.port_or_known_default()
}

/// Gives the window that `builder` makes the handlers of a preview's window, whose tools page
/// is at `origin` (as it is when an address is asked for) and whose document's window has
/// the label `document`: navigation stays at the preview's origin, a new window opens the
/// help browser in the app, the Preferences page, as a navigation or as a new window, shows
/// the app's Preferences window, a web address opens in the system's browser and a
/// `mailto:` address in the system's mail program, every other address is refused with a
/// message, downloads are refused, and the developer tools are available in a debug build.
pub fn guarded<'a>(builder: WebviewWindowBuilder<'a, Wry, AppHandle>, app: &AppHandle, origin: Origin, document: String) -> WebviewWindowBuilder<'a, Wry, AppHandle> {
    let navigating = (app.clone(), origin.clone());
    let opening = app.clone();
    builder
        .on_navigation(move |address| {
            let (app, origin) = &navigating;
            match destination(address, &origin.get()) {
                Destination::Preview | Destination::HelpBrowser | Destination::Blank => true,
                Destination::Preferences => {
                    show_preferences(app);
                    false
                }
                Destination::Elsewhere => {
                    open_in_browser(app, address);
                    false
                }
                Destination::Refused => {
                    refuse(app, address);
                    false
                }
            }
        })
        .on_new_window(move |address, _| {
            match destination(&address, &origin.get()) {
                Destination::HelpBrowser => {
                    // Made on a thread of its own: a window made in a handler of the web view
                    // blocks the web view on Windows.
                    let (app, origin, document) = (opening.clone(), origin.clone(), document.clone());
                    std::thread::spawn(move || open_help(&app, address, origin, document));
                }
                Destination::Preferences => show_preferences(&opening),
                Destination::Preview | Destination::Elsewhere => open_in_browser(&opening, &address),
                Destination::Blank => {}
                Destination::Refused => refuse(&opening, &address),
            }
            NewWindowResponse::Deny
        })
        .on_download(|_, _| false)
        .devtools(cfg!(debug_assertions))
}

/// Opens the help browser at `address` in a window of the app, whose title follows the
/// page's, beside the window of the document `document`, and lists it under that document;
/// does nothing when the document is closed. A window whose document closed while it was
/// being made is closed.
fn open_help(app: &AppHandle, address: Url, origin: Origin, document: String) {
    let documents = documents(app);
    let label = format!("help-{}", documents.next_number());
    if !documents.add_help(&document, label.clone()) {
        return;
    }
    let builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(address))
        .title("Help – FLM")
        .on_document_title_changed(|window, title| {
            let _ = window.set_title(&title);
        });
    let builder = window_size::sized(builder, app, window_size::HELP);
    match guarded(builder, app, origin, document).build() {
        Ok(window) => {
            if !documents.lists_help(&label) {
                let _ = window.close();
            }
        }
        Err(error) => {
            documents.close(app, &label);
            report(app, format!("Failed to open a window for the help: {error}"));
        }
    }
}

/// Shows the Preferences window ([`preferences::show`]), on a thread of its own: a window made
/// in a handler of the web view blocks the web view on Windows.
fn show_preferences(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || preferences::show(&app));
}

/// Opens `address` in the system's browser for a web address, or in the system's mail
/// program for a `mailto:` address; a failure is reported in a message dialog.
pub fn open_in_browser(app: &AppHandle, address: &Url) {
    if let Err(error) = open::that_detached(address.as_str()) {
        report(app, format!("Failed to open ‘{address}’ in the system's browser: {error}"));
    }
}

/// Reports in a message dialog that `address`, which goes nowhere ([`Destination::Refused`]),
/// is not opened.
pub fn refuse(app: &AppHandle, address: &Url) {
    report(app, format!("Unsupported address ‘{address}’: an address outside the preview must begin with ‘http:’, ‘https:’ or ‘mailto:’"));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(address: &str) -> Url {
        address.parse().unwrap()
    }

    const TOOLS: &str = "http://127.0.0.1:18910/.flm-preview/";

    #[test]
    fn a_page_of_the_preview_s_own_origin_or_an_empty_page_stays_in_the_window() {
        let origin = url(TOOLS);
        assert_eq!(destination(&url("http://127.0.0.1:18910/"), &origin), Destination::Preview);
        assert_eq!(destination(&url("http://127.0.0.1:18910/.flm-preview/?tab=export"), &origin), Destination::Preview);
        assert_eq!(destination(&url("http://127.0.0.1:18910/figures/a.png#top"), &origin), Destination::Preview);
        assert_eq!(destination(&url("about:blank"), &origin), Destination::Blank);
    }

    #[test]
    fn the_help_browser_is_found_at_the_preview_s_own_origin_alone() {
        let origin = url(TOOLS);
        assert_eq!(destination(&url("http://127.0.0.1:18910/.flm-preview/help"), &origin), Destination::HelpBrowser);
        assert_eq!(destination(&url("http://127.0.0.1:18910/.flm-preview/help#guide/refs"), &origin), Destination::HelpBrowser);
        assert_eq!(destination(&url("http://127.0.0.1:18910/.flm-preview/help/index"), &origin), Destination::Preview);
        assert_eq!(destination(&url("http://127.0.0.1:18911/.flm-preview/help"), &origin), Destination::Elsewhere);
    }

    #[test]
    fn the_preferences_page_of_the_window_s_own_server_leads_to_the_preferences_window() {
        // From a document's window, whose preview's server does not serve the page.
        let document = url(TOOLS);
        assert_eq!(destination(&url("http://127.0.0.1:18910/.flm-preview/preferences"), &document), Destination::Preferences);
        // From the Preferences window, whose page the server of the viewer settings alone serves.
        let preferences = url("http://127.0.0.1:18920/.flm-preview/preferences?app");
        assert_eq!(destination(&preferences, &preferences), Destination::Preferences);
        assert_eq!(destination(&url("http://127.0.0.1:18920/.flm-preview/preferences"), &preferences), Destination::Preferences);
        // Any other address keeps its destination.
        assert_eq!(destination(&url("http://127.0.0.1:18910/.flm-preview/preferences/index"), &document), Destination::Preview);
        assert_eq!(destination(&url("http://127.0.0.1:18910/.flm-preview/viewer"), &document), Destination::Preview);
        assert_eq!(destination(&url("http://127.0.0.1:18920/.flm-preview/assets/tools.js"), &preferences), Destination::Preview);
        assert_eq!(destination(&url("https://example.org/.flm-preview/preferences"), &preferences), Destination::Elsewhere);
    }

    #[test]
    fn another_site_or_another_port_of_this_machine_goes_elsewhere() {
        let origin = url(TOOLS);
        assert_eq!(destination(&url("https://example.org/"), &origin), Destination::Elsewhere);
        assert_eq!(destination(&url("http://127.0.0.1:18911/"), &origin), Destination::Elsewhere);
        assert_eq!(destination(&url("http://localhost:18910/"), &origin), Destination::Elsewhere);
        assert_eq!(destination(&url("https://127.0.0.1:18910/"), &origin), Destination::Elsewhere);
        assert_eq!(destination(&url("mailto:someone@example.org"), &origin), Destination::Elsewhere);
    }

    #[test]
    fn a_file_or_the_address_of_another_program_is_refused() {
        let origin = url(TOOLS);
        assert_eq!(destination(&url("file:///etc/hosts"), &origin), Destination::Refused);
        assert_eq!(destination(&url("vscode://file/x"), &origin), Destination::Refused);
    }
}
