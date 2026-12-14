//! This module checks whether a newer release of FLM exists, and presents the result in the
//! updates window. The app downloads and installs nothing: the author installs the new
//! version from the files of the release page, as for a first installation.
//!
//! A *check* sends one request to GitHub for the latest release of FLM
//! ([`release::latest_release`]). The request is sent with
//! [`network_downloader`], which waits at most 60 seconds and honors the proxy variables of
//! the environment. The latest release is *newer* when its version is higher than the version
//! of the running app, in the order of Semantic Versioning. Pre-releases are not considered.
//!
//! The app runs two kinds of checks:
//!
//! - A *scheduled check* runs on the app's own, daily by default
//!   ([`start_scheduled_checks`]). The updates window opens only when the latest release is
//!   newer and the author did not skip it. In every other case, a failed check included,
//!   the app shows nothing.
//! - A *requested check* runs at the menu item *Check for Updates…* ([`check_now`]). The
//!   updates window always opens, with the newer release, with the fact that the app is up
//!   to date, or with the reason why the check failed. A requested check also offers a
//!   release that the author skipped.
//!
//! The submodules divide the work:
//!
//! - [`release`] requests the latest release and reads its version.
//! - [`schedule`] stores the frequency of the scheduled checks (weekly, daily or never), the
//!   time of the last check and the skipped release, and decides when a scheduled check is
//!   due.
//! - [`window`] shows the updates window, with the buttons *Install manually*, *Skip version*
//!   and *Not now*, and the select box of the frequency.

mod release;
mod schedule;
mod window;

use std::time::Duration;

use flm_host::download::network_downloader;
use tauri::AppHandle;

use release::latest_release;
use schedule::{Schedule, offered};
use window::Shown;

pub use window::LABEL;

/// The time between the start of the app and the first moment at which the app looks whether
/// a scheduled check is due. The updates window then opens after the windows that the app
/// shows at its start, and so in front of them.
const BEFORE_FIRST_LOOK: Duration = Duration::from_secs(5);

/// The time between two later moments at which the app looks whether a scheduled check is
/// due.
const BETWEEN_LOOKS: Duration = Duration::from_secs(60 * 60);

/// Starts the scheduled checks, on a thread that runs as long as the app.
///
/// The thread looks whether a scheduled check is due ([`Schedule::is_due`]) five seconds
/// after the start of the app, and then once an hour, so that an app that runs for days
/// checks too and a change of the frequency takes effect within the hour. A check that is due runs at once. A check
/// that got an answer is stored as the last check ([`Schedule::checked`]). A check that
/// failed is not stored, and so runs again at the next look.
///
/// The updates window opens when the latest release is newer than the app and the author did
/// not skip it ([`offered`]).
pub fn start_scheduled_checks(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(BEFORE_FIRST_LOOK);
        loop {
            let schedule = Schedule::new();
            if schedule.is_due()
                && let Ok(latest) = latest_release(network_downloader().as_ref())
            {
                schedule.checked();
                if offered(&latest, &app.package_info().version, schedule.skipped().as_ref()) {
                    window::show(&app, &Shown::Available(latest));
                }
            }
            std::thread::sleep(BETWEEN_LOOKS);
        }
    });
}

/// Runs a requested check on a thread of its own, and shows its result in the updates
/// window: the newer release, the fact that the app is up to date, or the reason why the
/// check failed. A check that got an answer is stored as the last check
/// ([`Schedule::checked`]).
pub fn check_now(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let shown = match latest_release(network_downloader().as_ref()) {
            Ok(latest) => {
                Schedule::new().checked();
                if latest > app.package_info().version { Shown::Available(latest) } else { Shown::UpToDate(latest) }
            }
            Err(failure) => Shown::Failed(failure),
        };
        window::show(&app, &shown);
    });
}
