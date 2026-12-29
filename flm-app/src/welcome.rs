//! The welcome window: a page of the app's own (`index.html` in the folder `pages/` of the
//! crate, which Tauri embeds in the program and serves at the app's own origin). It shows the
//! starter documents as cards, in one row, then the buttons *Select file…* and *Open
//! recent…*.
//!
//! The app gives the page the list of the starters of the moment the window opens, as data
//! in a script that runs before the page's own ([`page_data`]); the page's script makes one
//! card per starter. The page reaches no command: a card, or a button, goes to an address of
//! the app's own origin that names a request ([`request`]), which the window's navigation
//! handler carries out, as the File menu's item does, before it refuses the navigation, so
//! that the page stays. The documents opened last are not given to the page: *Open recent…*
//! asks the app for the menu of *File > Open Recent*, which the app shows at the button.
//!
//! The window shows at a start with no document, first or second, at *File > Show Welcome
//! Window*, when the window of the last document closes, and on macOS at a click on the Dock
//! icon when no window is open ([`show`]); it closes when a document's window shows
//! ([`close`]).

use std::sync::OnceLock;

use serde_json::json;
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{AppHandle, Manager, PhysicalPosition, Url, WebviewUrl, WebviewWindowBuilder};

use crate::documents::bring_to_front;
use crate::menu::pop_up_recent;
use crate::navigation::{Destination, open_in_browser, outside, refuse, same_origin};
use crate::reveal::{OWN_PAGES, shown_at};
use crate::starter::{Starter, new_document, starters};
use crate::{open_chosen_document, report};

/// The label of the welcome window.
pub const LABEL: &str = "welcome";

/// The path of the request for a new document, whose query names the starter.
const NEW_PATH: &str = "/new";

/// The key of the query of [`NEW_PATH`] whose value is the starter's identifier
/// ([`Starter::id`]).
const STARTER_KEY: &str = "starter";

/// The path of the request for the opening of a document.
const OPEN_PATH: &str = "/open";

/// The path of the request for the menu of the documents opened last, whose query gives the
/// place of the menu ([`Request::OpenRecent`]) under the keys `left` and `bottom`.
const OPEN_RECENT_PATH: &str = "/open-recent";

/// What an address asks of the welcome window ([`request`]).
#[derive(Debug, PartialEq)]
pub enum Request {
    /// The welcome page itself, which the window loads.
    Page,
    /// A new document from the starter whose identifier is given ([`Starter::id`]).
    New(String),
    /// The opening of a document chosen in the system's dialog for opening a file.
    Open,
    /// The menu of the documents opened last, its upper left corner at the point of the page
    /// whose distances from the page's left and lower edges are `left` and `bottom`, each a
    /// fraction of the page's width.
    OpenRecent { left: f64, bottom: f64 },
    /// An address of the app's own origin that names no request.
    Unknown,
    /// An address of another origin.
    Outside,
}

/// Returns what the address `address` asks of the welcome window whose page is at `page`.
pub fn request(address: &Url, page: &Url) -> Request {
    if !same_origin(address, page) {
        return Request::Outside;
    }
    let query: Vec<_> = address.query_pairs().collect();
    match address.path() {
        NEW_PATH => match query.as_slice() {
            [(key, id)] if key == STARTER_KEY => Request::New(id.clone().into_owned()),
            _ => Request::Unknown,
        },
        OPEN_PATH if address.query().is_none() => Request::Open,
        OPEN_RECENT_PATH => match query.as_slice() {
            [(first, left), (second, bottom)] if first == "left" && second == "bottom" => match (left.parse(), bottom.parse()) {
                (Ok(left), Ok(bottom)) => Request::OpenRecent { left, bottom },
                _ => Request::Unknown,
            },
            _ => Request::Unknown,
        },
        path if path == page.path() && address.query().is_none() => Request::Page,
        _ => Request::Unknown,
    }
}

/// Shows the welcome window, or brings it to the front when it is open. The window shows once
/// its page is loaded ([`shown_at`]). A window that cannot be made is reported in a message
/// dialog.
pub fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        return bring_to_front(&window);
    }
    let starters = starters();
    let script = format!("window.flmWelcome = {};", page_data(&starters));
    // The page's own address, which gives the app's own origin: the first address that the
    // window loads, its page (`WebviewUrl::App`).
    let page = OnceLock::<Url>::new();
    let navigating = app.clone();
    let builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .title("Welcome to FLM")
        // The height of the page's content, and 32 points for the title bar, which Tauri
        // counts in the height on macOS.
        .inner_size(850.0, 602.0)
        .resizable(false)
        .maximizable(false)
        .center()
        .initialization_script(script)
        .on_navigation(move |address| navigate(&navigating, address, page.get_or_init(|| address.clone()), &starters))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|_, _| false)
        .devtools(cfg!(debug_assertions));
    match shown_at(builder, PageLoadEvent::Finished, OWN_PAGES, |_| {}).build() {
        Ok(_) => {}
        // Asked for twice at once: the window of the first request shows.
        Err(tauri::Error::WindowLabelAlreadyExists(_) | tauri::Error::WebviewLabelAlreadyExists(_)) => {}
        Err(error) => report(app, format!("Failed to open the welcome window: {error}")),
    }
}

/// Closes the welcome window, when it is open.
pub fn close(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.close();
    }
}

/// Answers whether the welcome window, whose page is at `page` and whose cards are those of
/// `starters`, goes to `address`: its page alone. A request is carried out on a thread of its
/// own, so that the web view's handler returns before a dialog shows; a starter that
/// `starters` does not hold, and an address of the app's own that names no request, do
/// nothing. Any other address goes where it goes from a preview's window ([`outside`]).
fn navigate(app: &AppHandle, address: &Url, page: &Url, starters: &[Starter]) -> bool {
    match request(address, page) {
        Request::Page => return true,
        Request::New(id) => {
            if let Some(starter) = Starter::from_id(&id).filter(|starter| starters.contains(starter)) {
                let app = app.clone();
                std::thread::spawn(move || new_document(&app, &starter));
            }
        }
        Request::Open => {
            let app = app.clone();
            std::thread::spawn(move || open_chosen_document(&app));
        }
        Request::OpenRecent { left, bottom } => {
            let app = app.clone();
            std::thread::spawn(move || show_recent(&app, left, bottom));
        }
        Request::Unknown => {}
        Request::Outside => match outside(address) {
            Destination::Elsewhere => open_in_browser(app, address),
            Destination::Refused => refuse(app, address),
            Destination::Preview | Destination::HelpBrowser | Destination::Preferences | Destination::Blank => {}
        },
    }
    false
}

/// Shows the menu of the documents opened last in the welcome window, at the point of its page
/// that `left` and `bottom` give ([`Request::OpenRecent`]).
fn show_recent(app: &AppHandle, left: f64, bottom: f64) {
    let Some(window) = app.get_webview_window(LABEL) else { return };
    let Ok(size) = window.inner_size() else { return };
    // The page has the window's width and ends at its lower edge; a bar above the page may
    // count in the window's height.
    let (width, height) = (f64::from(size.width), f64::from(size.height));
    let at = PhysicalPosition::new(left * width, height - bottom * width);
    pop_up_recent(app, &window, at.cast());
}

/// Returns the data that the welcome page reads, as JSON: for each of `starters`, its name,
/// its identifier, whether it is the author's own, and the address of its thumbnail, `null`
/// for a starter that has none ([`Starter::thumbnail`]).
fn page_data(starters: &[Starter]) -> String {
    let starters: Vec<_> = starters
        .iter()
        .map(|starter| json!({ "name": starter.name(), "id": starter.id(), "own": !starter.is_shipped(), "thumbnail": starter.thumbnail() }))
        .collect();
    json!({ "starters": starters }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(address: &str) -> Url {
        address.parse().unwrap()
    }

    /// The page's address on macOS and Linux, and on Windows.
    const PAGES: [&str; 2] = ["tauri://localhost/", "http://tauri.localhost/"];

    #[test]
    fn each_request_is_read_from_an_address_of_the_app_s_own() {
        for page in PAGES.map(url) {
            let at = |path: &str| page.join(path).unwrap();
            assert_eq!(request(&page, &page), Request::Page);
            assert_eq!(request(&at("open"), &page), Request::Open);
            assert_eq!(request(&at("open-recent?left=0.25&bottom=0.5"), &page), Request::OpenRecent { left: 0.25, bottom: 0.5 });
            assert_eq!(request(&at("new?starter=starter%3Ablank"), &page), Request::New("starter:blank".to_owned()));
            let file = "starter-file:/home/a/.flm/starters/Notes & more #1.flm";
            let address = at(&format!("new?{}", Url::parse_with_params("x:", [("starter", file)]).unwrap().query().unwrap()));
            assert_eq!(request(&address, &page), Request::New(file.to_owned()));
        }
    }

    #[test]
    fn an_address_of_the_app_s_own_that_names_no_request_is_unknown() {
        for page in PAGES.map(url) {
            let at = |path: &str| page.join(path).unwrap();
            assert_eq!(request(&at("new"), &page), Request::Unknown);
            assert_eq!(request(&at("new?starter=a&starter=b"), &page), Request::Unknown);
            assert_eq!(request(&at("new?file=a.flm"), &page), Request::Unknown);
            assert_eq!(request(&at("open?file=a.flm"), &page), Request::Unknown);
            assert_eq!(request(&at("open-recent"), &page), Request::Unknown);
            assert_eq!(request(&at("open-recent?left=a&bottom=0.5"), &page), Request::Unknown);
            assert_eq!(request(&at("welcome.css"), &page), Request::Unknown);
            assert_eq!(request(&at("?starter=starter:blank"), &page), Request::Unknown);
        }
    }

    #[test]
    fn an_address_of_another_origin_is_outside() {
        let page = url(PAGES[0]);
        assert_eq!(request(&url("https://localhost/open"), &page), Request::Outside);
        assert_eq!(request(&url("tauri://elsewhere/open"), &page), Request::Outside);
        assert_eq!(request(&url("about:blank"), &page), Request::Outside);
        let page = url(PAGES[1]);
        assert_eq!(request(&url("https://tauri.localhost/open"), &page), Request::Outside);
        assert_eq!(request(&url("http://tauri.localhost:8080/open"), &page), Request::Outside);
        assert_eq!(request(&url("http://127.0.0.1:18910/new?starter=starter:blank"), &page), Request::Outside);
    }
}
