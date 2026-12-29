//! The sizes of the windows of documents, of the help browser and of the Preferences
//! window, in points (logical pixels). A window opens at the size wanted for it
//! ([`DOCUMENT`], [`HELP`], [`PREFERENCES`]), made smaller to fit the work area of its
//! monitor less a margin ([`MARGIN`]), and cannot be made smaller than [`MINIMUM`]. A
//! window's size is not kept from one start of the app to the next.

use tauri::{AppHandle, LogicalSize, Manager, WebviewWindowBuilder, Wry};

/// The size wanted for a document's window.
pub const DOCUMENT: LogicalSize<f64> = LogicalSize { width: 1100.0, height: 800.0 };

/// The size wanted for a window of the help browser.
pub const HELP: LogicalSize<f64> = LogicalSize { width: 760.0, height: 800.0 };

/// The size wanted for the Preferences window.
pub const PREFERENCES: LogicalSize<f64> = LogicalSize { width: 640.0, height: 560.0 };

/// The size below which a window cannot be made smaller.
pub const MINIMUM: LogicalSize<f64> = LogicalSize { width: 480.0, height: 360.0 };

/// The space, in total across the work area's width and across its height, that a window
/// opening at its largest leaves free; it also leaves room for the window's title bar and
/// borders.
pub const MARGIN: f64 = 40.0;

/// Returns the size at which a window opens: the size `wanted`, made smaller where it
/// exceeds the work area `work_area` less [`MARGIN`], and never smaller than [`MINIMUM`].
/// With no work area known, the size wanted.
pub fn window_size(wanted: LogicalSize<f64>, work_area: Option<LogicalSize<f64>>) -> LogicalSize<f64> {
    let Some(area) = work_area else {
        return wanted;
    };
    LogicalSize {
        width: wanted.width.min(area.width - MARGIN).max(MINIMUM.width),
        height: wanted.height.min(area.height - MARGIN).max(MINIMUM.height),
    }
}

/// Returns `builder` with the size at which its window opens, from the size `wanted` and the
/// work area of the monitor it opens on ([`window_size`]), and with [`MINIMUM`] as its
/// smallest size.
pub fn sized<'a>(builder: WebviewWindowBuilder<'a, Wry, AppHandle>, app: &AppHandle, wanted: LogicalSize<f64>) -> WebviewWindowBuilder<'a, Wry, AppHandle> {
    let size = window_size(wanted, work_area(app));
    builder.inner_size(size.width, size.height).min_inner_size(MINIMUM.width, MINIMUM.height)
}

/// The work area, in points (the monitor's area less the system's bars and docks), of the
/// monitor a window opens on: that of the window that has the focus, where the system
/// usually places a window that opens, else the primary monitor, when one is known.
fn work_area(app: &AppHandle) -> Option<LogicalSize<f64>> {
    let focused = app.webview_windows().into_values()
        .find(|window| window.is_focused().unwrap_or(false))
        .and_then(|window| window.current_monitor().ok().flatten());
    let monitor = match focused {
        Some(monitor) => monitor,
        None => app.primary_monitor().ok()??,
    };
    Some(monitor.work_area().size.to_logical(monitor.scale_factor()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(width: f64, height: f64) -> LogicalSize<f64> {
        LogicalSize { width, height }
    }

    #[test]
    fn a_window_that_fits_the_work_area_opens_at_the_size_wanted() {
        assert_eq!(window_size(DOCUMENT, Some(size(1440.0, 875.0))), DOCUMENT);
        assert_eq!(window_size(HELP, Some(size(1440.0, 875.0))), HELP);
    }

    #[test]
    fn a_window_larger_than_the_work_area_is_made_smaller_in_that_direction() {
        assert_eq!(window_size(DOCUMENT, Some(size(1024.0, 700.0))), size(984.0, 660.0));
        assert_eq!(window_size(DOCUMENT, Some(size(1440.0, 700.0))), size(1100.0, 660.0));
    }

    #[test]
    fn a_window_is_never_smaller_than_the_minimum() {
        assert_eq!(window_size(DOCUMENT, Some(size(400.0, 300.0))), MINIMUM);
    }

    #[test]
    fn with_no_work_area_known_a_window_opens_at_the_size_wanted() {
        assert_eq!(window_size(DOCUMENT, None), DOCUMENT);
    }
}
