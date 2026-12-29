//! The Preferences window, named *Settings* on macOS: the viewer settings alone, apart from
//! any document. A document's window offers no *Viewer* tab; the viewer settings are here.
//!
//! The window shows the Preferences page of the server of the viewer settings alone
//! ([`ViewerServer`], started with [`serve_viewer_settings`]), at its address with the marker
//! [`APP_MARKER`]. The app starts the server at the first request for the window, for the
//! viewer settings that it gives the previews of its documents
//! ([`Documents::viewer`](crate::documents::Documents::viewer)), and keeps it until it quits:
//! a change made in the window reaches every document's window at once, and a change made in
//! a document's window reaches this one.
//!
//! The window shows at the menu item *Settings…* (Cmd+,) of the application menu on macOS,
//! *File > Preferences…* (Ctrl+,) elsewhere ([`mod@crate::menu`]), and when a document's page
//! asks for the Preferences page ([`Destination::Preferences`]), as its *Edit* does with no
//! editor set; a request while the window is open brings it to the front ([`show`]). The
//! window belongs to no document: it stays open when documents close, and, as the updates
//! window, it does not count as a window open for the welcome window, which shows when the
//! last document's window closes even while it is open. Its navigation stays at the
//! server's origin; a web address opens in the system's browser and a `mailto:` address in
//! the system's mail program, and every other address is refused with a message
//! ([`mod@crate::navigation`]).

use std::sync::{Mutex, PoisonError};

use flm::preview::serve_viewer_settings;
use flm_host::watch::server::ViewerServer;
use flm_host::watch::viewer::SharedViewer;
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder};

use crate::documents::{APP_MARKER, bring_to_front, documents};
use crate::navigation::{Destination, destination, open_in_browser, refuse};
use crate::reveal::{TOOLS_PAGE, shown_at};
use crate::{report, window_size};

/// The label of the Preferences window.
pub const LABEL: &str = "preferences";

/// The name of the Preferences window as the system names it, its title: *Settings* on
/// macOS, *Preferences* elsewhere.
pub const NAME: &str = if cfg!(target_os = "macos") { "Settings" } else { "Preferences" };

/// The server of the Preferences page, once the window was asked for: the app keeps one
/// value, in Tauri's state.
#[derive(Default)]
pub struct Preferences(Mutex<Option<ViewerServer>>);

impl Preferences {
    /// Returns the address of the Preferences page, with the marker [`APP_MARKER`] as its
    /// query; starts the server for `viewer` when it does not run.
    ///
    /// # Errors
    ///
    /// The message of a server that cannot start, for a message dialog.
    fn page(&self, viewer: &SharedViewer) -> Result<Url, String> {
        let mut server = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let address = match &*server {
            Some(server) => server.url(),
            None => match serve_viewer_settings(viewer) {
                Ok(started) => server.insert(started).url(),
                Err(error) => return Err(format!("{error} [while opening the {NAME} window]")),
            },
        };
        let mut page = address.parse::<Url>().map_err(|error| format!("Invalid address ‘{address}’ of the Preferences page: {error}"))?;
        page.set_query(Some(APP_MARKER));
        Ok(page)
    }
}

/// Shows the Preferences window, or brings it to the front when it is open. The window shows
/// once its page is loaded ([`shown_at`]). A server that cannot start, and a window that
/// cannot be made, are reported in a message dialog.
pub fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        return bring_to_front(&window);
    }
    let page = match preferences(app).page(documents(app).viewer()) {
        Ok(page) => page,
        Err(error) => return report(app, error),
    };
    let (navigating, opening) = ((app.clone(), page.clone()), (app.clone(), page.clone()));
    let builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(page))
        .title(NAME)
        .center()
        .on_navigation(move |address| navigate(&navigating.0, address, &navigating.1))
        .on_new_window(move |address, _| {
            open(&opening.0, &address, &opening.1);
            NewWindowResponse::Deny
        })
        .on_download(|_, _| false)
        .devtools(cfg!(debug_assertions));
    let builder = window_size::sized(builder, app, window_size::PREFERENCES);
    match shown_at(builder, PageLoadEvent::Finished, TOOLS_PAGE, |_| {}).build() {
        Ok(_) => {}
        // Asked for twice at once: the window of the first request shows.
        Err(tauri::Error::WindowLabelAlreadyExists(_) | tauri::Error::WebviewLabelAlreadyExists(_)) => {}
        Err(error) => report(app, format!("Failed to open the {NAME} window: {error}")),
    }
}

/// Returns whether the Preferences window, whose page is at `page`, loads `address`: an
/// address of the server's origin, or an empty page. Any other address goes where it goes
/// from a preview's window ([`destination`]), and is not loaded.
fn navigate(app: &AppHandle, address: &Url, page: &Url) -> bool {
    match destination(address, page) {
        Destination::Preferences | Destination::Preview | Destination::HelpBrowser | Destination::Blank => true,
        Destination::Elsewhere => {
            open_in_browser(app, address);
            false
        }
        Destination::Refused => {
            refuse(app, address);
            false
        }
    }
}

/// Opens `address`, which the Preferences page, at `page`, asks to open in a new window: the
/// Preferences page is the window's own, and an empty page loads nothing; a page of the
/// server's origin, which serves no other page, and a web address open in the system's
/// browser, and every other address is refused with a message.
fn open(app: &AppHandle, address: &Url, page: &Url) {
    match destination(address, page) {
        Destination::Preferences | Destination::Blank => {}
        Destination::Preview | Destination::HelpBrowser | Destination::Elsewhere => open_in_browser(app, address),
        Destination::Refused => refuse(app, address),
    }
}

/// The server of the Preferences page, from the app's state.
fn preferences(app: &AppHandle) -> tauri::State<'_, Preferences> {
    app.state::<Preferences>()
}
