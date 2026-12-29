//! This module shows the updates window: the window that presents the result of a check for
//! updates, and in which the author chooses how often the app checks on its own.
//!
//! The window loads the page `updates.html` of the app's own pages (the folder `pages/` of
//! the crate, which Tauri embeds in the program). The app gives the page what to show as
//! data, in a script that runs before the page's own ([`page_data`]). The window shows one of
//! three results ([`Shown`]):
//!
//! - *New version available*: the version of the newer release, the version of the app, a
//!   link to the page of the release, and the buttons *Install manually*, *Skip version* and
//!   *Not now*.
//! - *You're up to date*: the version of the app, a link to the page of the latest release,
//!   and the button *OK*.
//! - A failed check: the reason of the failure, and the button *OK*.
//!
//! Every result shows the select box *Check for updates*, with the frequencies of the
//! scheduled checks ([`Frequency`]).
//!
//! The page calls none of Tauri's commands. A button, or a choice in the select box,
//! navigates to an address of the app's own origin that names a request ([`request`]). The
//! navigation handler of the window carries out the request and refuses the navigation, so
//! that the page stays loaded:
//!
//! - *Install manually* opens the page of the release in the system's browser, and closes
//!   the window. The author downloads the file for their system from this page and installs
//!   it.
//! - *Skip version* stores the version of the release as skipped ([`Schedule::skip`]), and
//!   closes the window.
//! - *Not now*, *OK* and the key Escape close the window. Nothing is stored, so the next
//!   scheduled check offers the release again.
//! - A choice in the select box stores the frequency chosen ([`Schedule::set_frequency`]). A
//!   settings file that cannot be read or written is reported in a message dialog.
//!
//! Closing the window in any other way has the effect of *Not now*.

use std::sync::OnceLock;

use semver::Version;
use serde_json::json;
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder};

use super::release::{Failure, release_page};
use super::schedule::{Frequency, Schedule};
use crate::documents::bring_to_front;
use crate::navigation::{Destination, open_in_browser, outside, refuse, same_origin};
use crate::reveal::{OWN_PAGES, shown_at};
use crate::{report, warn};

/// The label of the updates window.
pub const LABEL: &str = "updates";

/// The path of the request of the button *Install manually*, whose query gives the version
/// of the release under the key [`VERSION_KEY`].
const INSTALL_PATH: &str = "/install";

/// The path of the request of the button *Skip version*, whose query gives the version of
/// the release under the key [`VERSION_KEY`].
const SKIP_PATH: &str = "/skip";

/// The path of the request that closes the window: the buttons *Not now* and *OK*, and the
/// key Escape.
const CLOSE_PATH: &str = "/close";

/// The path of the request of the select box, whose query gives the name of the frequency
/// chosen ([`Frequency::name`]) under the key [`FREQUENCY_KEY`].
const FREQUENCY_PATH: &str = "/frequency";

/// The key of the version of a release in the query of a request.
const VERSION_KEY: &str = "version";

/// The key of the name of a frequency in the query of [`FREQUENCY_PATH`].
const FREQUENCY_KEY: &str = "value";

/// A `Shown` is the result of a check for updates that the updates window shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Shown {
    /// The latest release, whose version is given, is newer than the app.
    Available(Version),
    /// The app is up to date. The version of the latest release is given.
    UpToDate(Version),
    /// The check failed.
    Failed(Failure),
}

/// A `Request` is the action that an address stands for when the updates window navigates
/// to it ([`request`]).
#[derive(Debug, PartialEq)]
enum Request {
    /// The page of the window itself, which the window loads.
    Page,
    /// *Install manually*, for the release of the version given.
    Install(Version),
    /// *Skip version*, for the release of the version given.
    Skip(Version),
    /// The closing of the window (*Not now*, *OK*, the key Escape).
    Close,
    /// The choice of a frequency in the select box.
    Frequency(Frequency),
    /// An address of the app's own origin that names no request.
    Unknown,
    /// An address of another origin.
    Outside,
}

/// Returns the request that the address `address` stands for, in the updates window whose
/// page is at `page`.
fn request(address: &Url, page: &Url) -> Request {
    if !same_origin(address, page) {
        return Request::Outside;
    }
    let query: Vec<_> = address.query_pairs().collect();
    let version = || match query.as_slice() {
        [(key, version)] if key == VERSION_KEY => Version::parse(version).ok(),
        _ => None,
    };
    match address.path() {
        INSTALL_PATH => version().map_or(Request::Unknown, Request::Install),
        SKIP_PATH => version().map_or(Request::Unknown, Request::Skip),
        CLOSE_PATH if address.query().is_none() => Request::Close,
        FREQUENCY_PATH => match query.as_slice() {
            [(key, name)] if key == FREQUENCY_KEY => Frequency::from_name(name).map_or(Request::Unknown, Request::Frequency),
            _ => Request::Unknown,
        },
        path if path == page.path() && address.query().is_none() => Request::Page,
        _ => Request::Unknown,
    }
}

/// Shows `shown`, the result of a check, in the updates window. Opens the window when it is
/// not open. A window that is open shows `shown` in the place of the earlier result, and
/// comes to the front. A window that cannot be made is reported in a message dialog.
pub fn show(app: &AppHandle, shown: &Shown) {
    let data = page_data(shown, &app.package_info().version, Schedule::new().frequency());
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.eval(format!("window.flmUpdates = {data}; window.flmShowUpdates();"));
        return bring_to_front(&window);
    }
    // The page's own address, which gives the app's own origin: the first address that the
    // window loads.
    let page = OnceLock::<Url>::new();
    let navigating = app.clone();
    let builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("updates.html".into()))
        .title("Check for Updates")
        // The height of the page's content, and 32 points for the title bar, which Tauri
        // counts in the height on macOS.
        .inner_size(540.0, 262.0)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .center()
        .initialization_script(format!("window.flmUpdates = {data};"))
        .on_navigation(move |address| navigate(&navigating, address, page.get_or_init(|| address.clone())))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|_, _| false)
        .devtools(cfg!(debug_assertions));
    match shown_at(builder, PageLoadEvent::Finished, OWN_PAGES, |_| {}).build() {
        Ok(_) => {}
        // Asked for twice at once: the window of the first request shows.
        Err(tauri::Error::WindowLabelAlreadyExists(_) | tauri::Error::WebviewLabelAlreadyExists(_)) => {}
        Err(error) => report(app, format!("Failed to open the updates window: {error}")),
    }
}

/// Closes the updates window, when it is open.
fn close(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.close();
    }
}

/// Returns whether the updates window, whose page is at `page`, loads `address`: only its
/// own page is loaded. A request ([`request`]) is carried out, and an address of the app's
/// own origin that names no request does nothing. Any other address goes where it goes from
/// the window of a preview ([`outside`]).
fn navigate(app: &AppHandle, address: &Url, page: &Url) -> bool {
    match request(address, page) {
        Request::Page => return true,
        Request::Install(version) => {
            if let Ok(release) = Url::parse(&release_page(&version)) {
                open_in_browser(app, &release);
            }
            close(app);
        }
        Request::Skip(version) => {
            Schedule::new().skip(&version);
            close(app);
        }
        Request::Close => close(app),
        Request::Frequency(frequency) => set_frequency(app, frequency),
        Request::Unknown => {}
        Request::Outside => match outside(address) {
            Destination::Elsewhere => open_in_browser(app, address),
            Destination::Refused => refuse(app, address),
            Destination::Preview | Destination::HelpBrowser | Destination::Preferences | Destination::Blank => {}
        },
    }
    false
}

/// Stores `frequency` as the frequency of the scheduled checks. A settings file that cannot
/// be read or written is reported in a message dialog.
fn set_frequency(app: &AppHandle, frequency: Frequency) {
    if let Err(error) = Schedule::new().set_frequency(frequency) {
        warn(app, error.to_string());
    }
}

/// Returns the data that the page of the updates window reads, as JSON:
///
/// - `heading` and `message`: the texts that present `shown` to the author of an app of
///   version `installed`;
/// - `page`: the address of the page of the release that `shown` gives, or `null` for a
///   failed check;
/// - `offered`: the version of the release that the buttons *Install manually* and *Skip
///   version* act on, or `null` when `shown` offers no release (the page then shows the
///   button *OK*);
/// - `frequency`: the name of `frequency`, which the select box shows as chosen.
fn page_data(shown: &Shown, installed: &Version, frequency: Frequency) -> String {
    let (heading, message, release, offered) = match shown {
        Shown::Available(latest) => ("New version available", format!("FLM {latest} is available. The installed version is FLM {installed}."), Some(latest), Some(latest)),
        Shown::UpToDate(latest) if latest == installed => ("You're up to date", format!("FLM {installed} is the latest version."), Some(latest), None),
        Shown::UpToDate(latest) => ("You're up to date", format!("The installed version is FLM {installed}. The latest release is FLM {latest}."), Some(latest), None),
        Shown::Failed(failure) => ("Check for updates", failure.to_string(), None, None),
    };
    json!({
        "heading": heading,
        "message": message,
        "page": release.map(release_page),
        "offered": offered.map(Version::to_string),
        "frequency": frequency.name(),
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    fn url(address: &str) -> Url {
        address.parse().unwrap()
    }

    /// The page's address on macOS and Linux, and on Windows.
    const PAGES: [&str; 2] = ["tauri://localhost/updates.html", "http://tauri.localhost/updates.html"];

    #[test]
    fn each_request_is_read_from_an_address_of_the_app_s_own() {
        for page in PAGES.map(url) {
            let at = |path: &str| page.join(path).unwrap();
            assert_eq!(request(&page, &page), Request::Page);
            assert_eq!(request(&at("install?version=0.9.0"), &page), Request::Install(Version::new(0, 9, 0)));
            assert_eq!(request(&at("skip?version=0.9.0"), &page), Request::Skip(Version::new(0, 9, 0)));
            assert_eq!(request(&at("close"), &page), Request::Close);
            for frequency in [Frequency::Weekly, Frequency::Daily, Frequency::Never] {
                assert_eq!(request(&at(&format!("frequency?value={}", frequency.name())), &page), Request::Frequency(frequency));
            }
        }
    }

    #[test]
    fn an_address_of_the_app_s_own_that_names_no_request_is_unknown() {
        for page in PAGES.map(url) {
            let at = |path: &str| page.join(path).unwrap();
            for path in ["install", "install?version=latest", "skip?version=0.9.0&version=1.0.0", "close?x=1", "frequency?value=monthly", "frequency", "updates.css", "index.html"] {
                assert_eq!(request(&at(path), &page), Request::Unknown, "{path}");
            }
        }
    }

    #[test]
    fn an_address_of_another_origin_is_outside() {
        let page = url(PAGES[0]);
        assert_eq!(request(&url("https://github.com/phfaist/flm/releases/tag/v0.9.0"), &page), Request::Outside);
        assert_eq!(request(&url("https://localhost/close"), &page), Request::Outside);
    }

    #[test]
    fn only_a_newer_release_is_offered_to_the_page() {
        let installed = Version::new(0, 8, 0);
        let data = |shown: &Shown| serde_json::from_str::<Value>(&page_data(shown, &installed, Frequency::Daily)).unwrap();
        let available = data(&Shown::Available(Version::new(0, 9, 0)));
        assert_eq!(available["offered"], "0.9.0");
        assert_eq!(available["page"], release_page(&Version::new(0, 9, 0)));
        assert_eq!(available["frequency"], "daily");
        let up_to_date = data(&Shown::UpToDate(installed.clone()));
        assert_eq!(up_to_date["offered"], Value::Null);
        assert_eq!(up_to_date["page"], release_page(&installed));
        let failed = data(&Shown::Failed(Failure::MissingTag));
        assert_eq!((&failed["offered"], &failed["page"]), (&Value::Null, &Value::Null));
    }
}
