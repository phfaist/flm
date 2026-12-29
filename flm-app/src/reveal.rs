//! How a window opens with its page rather than empty: it is made hidden, and shows once the
//! page arrives in its web view ([`shown_at`]).
//!
//! The first web view of the app takes up to a second to start, during which a visible window
//! would be empty. A web view also paints its page only once its window shows, a tenth of a
//! second later; until then the window has the color of the page's background ([`Ground`]).

use std::sync::Once;

use tauri::webview::PageLoadEvent;
use tauri::window::Color;
use tauri::{AppHandle, Manager, Theme, WebviewWindow, WebviewWindowBuilder, Wry};

/// The color of the background of a window's page, in the system's light and dark
/// appearances.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ground {
    /// The color in the light appearance.
    pub light: Color,
    /// The color in the dark appearance.
    pub dark: Color,
}

/// The color of the background of the app's own pages, the welcome page and the page of the
/// updates window: the values of `--background` in `pages/base.css` (a test compares them).
pub const OWN_PAGES: Ground = Ground { light: Color(0xf7, 0xf6, 0xf4, 0xff), dark: Color(0x1e, 0x1d, 0x1c, 0xff) };

/// The color of the background of the tools page in the theme of the system, the values of
/// `--page` in `tools.css` (a test compares them): the ground of a document's window and of
/// the Preferences window.
pub const TOOLS_PAGE: Ground = Ground { light: Color(0xff, 0xff, 0xff, 0xff), dark: Color(0x15, 0x18, 0x1b, 0xff) };

/// Returns `builder` with its window hidden until the event `event` of the first load of its
/// page: the window then takes its color of `ground`, shows, and gets the focus, and `shown`
/// is called.
pub fn shown_at<'a>(
    builder: WebviewWindowBuilder<'a, Wry, AppHandle>,
    event: PageLoadEvent,
    ground: Ground,
    shown: impl Fn(&AppHandle) + Send + Sync + 'static,
) -> WebviewWindowBuilder<'a, Wry, AppHandle> {
    let first = Once::new();
    builder
        .visible(false)
        // On macOS, a web view made with a color paints no background of its own, and shows
        // the window's, which `reveal` sets.
        .background_color(ground.light)
        .on_page_load(move |window, load| {
            if load.event() == event {
                first.call_once(|| {
                    reveal(&window, ground);
                    shown(window.app_handle());
                });
            }
        })
}

/// Shows `window`, in the color of `ground` for the system's appearance.
fn reveal(window: &WebviewWindow, ground: Ground) {
    let dark = matches!(window.theme(), Ok(Theme::Dark));
    let _ = window.set_background_color(Some(if dark { ground.dark } else { ground.light }));
    let _ = window.show();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_windows_of_the_app_s_own_pages_have_the_colors_of_the_pages_background() {
        let values: Vec<_> = include_str!("../pages/base.css").lines().filter_map(|line| line.trim().strip_prefix("--background: ")).collect();
        let expected = [OWN_PAGES.light, OWN_PAGES.dark].map(|Color(red, green, blue, _)| format!("#{red:02x}{green:02x}{blue:02x};"));
        assert_eq!(values, expected);
    }

    #[test]
    fn a_window_of_the_tools_page_has_the_colors_of_its_background() {
        let values = include_str!("../../npm/flm-watchclient/src/tools/tools.css").lines().find_map(|line| line.trim().strip_prefix("--page: "));
        let [light, dark] = [TOOLS_PAGE.light, TOOLS_PAGE.dark].map(|Color(red, green, blue, _)| format!("#{red:02x}{green:02x}{blue:02x}"));
        assert_eq!(values, Some(format!("light-dark({light}, {dark});").as_str()));
    }
}
