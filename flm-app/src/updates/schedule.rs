//! This module stores the schedule of the checks that the app runs on its own, and decides
//! when a scheduled check is due.
//!
//! The schedule consists of three values, in two files of the folder `.flm` of the home
//! folder:
//!
//! - The *frequency* of the scheduled checks ([`Frequency`]): weekly, daily or never. The
//!   author chooses it in the updates window. It is the key `check_for_updates` of the
//!   author's settings file, `.flm/settings.json` ([`flm_host::author_settings`]), with the
//!   value `"weekly"`, `"daily"` or `"never"`. When the key is absent or has another value,
//!   the frequency is daily.
//! - The time of the last check that got an answer, under the key `last_update_check` of the
//!   app's file, `.flm/app.json` ([`mod@crate::app_file`]), as a date and time in UTC
//!   (`2026-12-14T09:30:00Z`).
//! - The version of the release that the author skipped, under the key `skipped_release` of
//!   the app's file (`0.9.0`).
//!
//! A scheduled check is *due* when the frequency is not never and the time of one period of
//! the frequency has passed since the last check, or no last check is stored
//! ([`Schedule::is_due`]).
//!
//! Without a home folder, none of the values can be stored. The frequency is then never: the
//! app runs no scheduled check, and checks at the menu item *Check for Updates…* alone.

use std::path::PathBuf;

use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use flm_host::author_settings::{self, AuthorSettingsError};
use semver::Version;
use serde_json::Value;

use crate::app_file;

/// The key of the frequency in the author's settings file.
const FREQUENCY_KEY: &str = "check_for_updates";

/// The key of the time of the last check in the app's file.
const LAST_CHECK_KEY: &str = "last_update_check";

/// The key of the version of the skipped release in the app's file.
const SKIPPED_KEY: &str = "skipped_release";

/// A `Frequency` is how often the app runs a scheduled check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Frequency {
    /// Once a week (`"weekly"`).
    Weekly,
    /// Once a day (`"daily"`), the default.
    #[default]
    Daily,
    /// The app runs no scheduled check (`"never"`).
    Never,
}

impl Frequency {
    /// Each frequency with its name in the settings file.
    const NAMES: [(&'static str, Frequency); 3] = [("weekly", Frequency::Weekly), ("daily", Frequency::Daily), ("never", Frequency::Never)];

    /// Returns the name of the frequency in the settings file: `weekly`, `daily` or `never`.
    pub fn name(self) -> &'static str {
        Frequency::NAMES.iter().find(|(_, frequency)| *frequency == self).map_or("", |(name, _)| name)
    }

    /// Returns the frequency whose name in the settings file is `name`, or `None` when `name`
    /// is not the name of a frequency.
    pub fn from_name(name: &str) -> Option<Frequency> {
        Frequency::NAMES.iter().find(|(known, _)| *known == name).map(|(_, frequency)| *frequency)
    }

    /// Returns the time between two scheduled checks, or `None` for [`Frequency::Never`].
    fn period(self) -> Option<TimeDelta> {
        match self {
            Frequency::Weekly => Some(TimeDelta::days(7)),
            Frequency::Daily => Some(TimeDelta::days(1)),
            Frequency::Never => None,
        }
    }
}

/// A `Schedule` reads and stores the values of the schedule in the two files of the home
/// folder (see the [module documentation](self)).
pub struct Schedule {
    /// The author's settings file. `None` without a home folder.
    settings: Option<PathBuf>,
    /// The app's file. `None` without a home folder.
    app_file: Option<PathBuf>,
}

impl Schedule {
    /// Returns the schedule stored in the files of the home folder.
    pub fn new() -> Schedule {
        Schedule::stored_in(flm::preview::home_folder().map(|home| author_settings::path_in(&home)), app_file::path())
    }

    /// Returns the schedule stored in the settings file `settings` and the app's file
    /// `app_file`. A file that is `None` stores nothing.
    fn stored_in(settings: Option<PathBuf>, app_file: Option<PathBuf>) -> Schedule {
        Schedule { settings, app_file }
    }

    /// Returns the frequency of the scheduled checks: the value of the key
    /// `check_for_updates` of the settings file. Returns [`Frequency::Daily`] when the file
    /// cannot be read, or when the key is absent or has another value than the name of a
    /// frequency. Returns [`Frequency::Never`] without a home folder.
    pub fn frequency(&self) -> Frequency {
        let Some(settings) = &self.settings else { return Frequency::Never };
        let stored = author_settings::read(settings).ok().and_then(|object| Frequency::from_name(object.get(FREQUENCY_KEY)?.as_str()?));
        stored.unwrap_or_default()
    }

    /// Stores `frequency` under the key `check_for_updates` of the settings file. The other
    /// keys of the file are left unchanged. Stores nothing without a home folder.
    ///
    /// # Errors
    ///
    /// Returns the error of [`author_settings`] when the settings file cannot be read or
    /// written. The file is then unchanged.
    pub fn set_frequency(&self, frequency: Frequency) -> Result<(), AuthorSettingsError> {
        let Some(settings) = &self.settings else { return Ok(()) };
        let mut object = author_settings::read(settings)?;
        object.insert(FREQUENCY_KEY.to_owned(), Value::from(frequency.name()));
        author_settings::write(settings, &object)
    }

    /// Returns whether a scheduled check is due now ([`due`]).
    pub fn is_due(&self) -> bool {
        due(self.frequency(), self.last_check(), Utc::now())
    }

    /// Stores the present time as the time of the last check. A file that cannot be written
    /// leaves the earlier time, and the next scheduled check then runs sooner.
    pub fn checked(&self) {
        if let Some(file) = &self.app_file {
            let _ = app_file::write(file, LAST_CHECK_KEY, Value::from(Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)));
        }
    }

    /// Returns the time of the last check, or `None` when the app's file stores no valid
    /// time.
    fn last_check(&self) -> Option<DateTime<Utc>> {
        let stored = app_file::read(self.app_file.as_deref()?, LAST_CHECK_KEY)?;
        Some(DateTime::parse_from_rfc3339(stored.as_str()?).ok()?.with_timezone(&Utc))
    }

    /// Returns the version of the release that the author skipped, or `None` when the app's
    /// file stores no valid version.
    pub fn skipped(&self) -> Option<Version> {
        Version::parse(app_file::read(self.app_file.as_deref()?, SKIPPED_KEY)?.as_str()?).ok()
    }

    /// Stores `version` as the version of the release that the author skipped. A file that
    /// cannot be written leaves the release offered at the next scheduled check.
    pub fn skip(&self, version: &Version) {
        if let Some(file) = &self.app_file {
            let _ = app_file::write(file, SKIPPED_KEY, Value::from(version.to_string()));
        }
    }
}

/// Returns whether a scheduled check is due at the time `now`, with the frequency `frequency`
/// and the time `last` of the last check.
///
/// The check is due when one period of `frequency` has passed since `last`, when `last` is
/// `None`, or when `last` is later than `now` (the clock of the machine was set back). The
/// check is never due with [`Frequency::Never`].
fn due(frequency: Frequency, last: Option<DateTime<Utc>>, now: DateTime<Utc>) -> bool {
    let Some(period) = frequency.period() else { return false };
    last.is_none_or(|last| last > now || now - last >= period)
}

/// Returns whether a scheduled check offers the release of version `latest` to the author.
/// `current` is the version of the running app, and `skipped` the version of the release
/// that the author skipped, if any. The release is offered when `latest` is higher than
/// both, in the order of Semantic Versioning.
pub fn offered(latest: &Version, current: &Version, skipped: Option<&Version>) -> bool {
    latest > current && skipped.is_none_or(|skipped| latest > skipped)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// A schedule stored in the files of a folder of the test's own, empty, under the build
    /// folder.
    fn schedule(name: &str) -> (Schedule, PathBuf, PathBuf) {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tests/updates").join(name);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let (settings, app_file) = (folder.join("settings.json"), folder.join("app.json"));
        (Schedule::stored_in(Some(settings.clone()), Some(app_file.clone())), settings, app_file)
    }

    fn time(text: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(text).unwrap().with_timezone(&Utc)
    }

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn the_frequency_is_daily_until_the_author_chooses_another() {
        let (schedule, settings, _) = schedule("frequency");
        assert_eq!(schedule.frequency(), Frequency::Daily);
        std::fs::write(&settings, r#"{"open_in": "app", "check_for_updates": "monthly"}"#).unwrap();
        assert_eq!(schedule.frequency(), Frequency::Daily);
        for frequency in [Frequency::Weekly, Frequency::Never, Frequency::Daily] {
            schedule.set_frequency(frequency).unwrap();
            assert_eq!(schedule.frequency(), frequency);
        }
        // The other keys of the settings file are kept.
        assert_eq!(author_settings::read(&settings).unwrap()["open_in"], "app");
    }

    #[test]
    fn a_settings_file_that_cannot_be_read_is_left_unchanged() {
        let (schedule, settings, _) = schedule("unreadable");
        std::fs::write(&settings, "not JSON").unwrap();
        assert_eq!(schedule.frequency(), Frequency::Daily);
        assert!(schedule.set_frequency(Frequency::Never).is_err());
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), "not JSON");
    }

    #[test]
    fn without_a_home_folder_no_scheduled_check_runs() {
        let schedule = Schedule::stored_in(None, None);
        assert_eq!(schedule.frequency(), Frequency::Never);
        assert!(!schedule.is_due());
        assert_eq!(schedule.set_frequency(Frequency::Daily), Ok(()));
        assert_eq!(schedule.frequency(), Frequency::Never);
    }

    #[test]
    fn a_check_is_due_after_one_period_of_the_frequency() {
        let now = time("2026-12-14T12:00:00Z");
        assert!(due(Frequency::Weekly, None, now));
        assert!(!due(Frequency::Weekly, Some(time("2026-12-08T12:00:00Z")), now));
        assert!(due(Frequency::Weekly, Some(time("2026-12-07T12:00:00Z")), now));
        assert!(!due(Frequency::Daily, Some(time("2026-12-13T12:00:01Z")), now));
        assert!(due(Frequency::Daily, Some(time("2026-12-13T12:00:00Z")), now));
        // A last check later than the present time.
        assert!(due(Frequency::Daily, Some(time("2027-01-01T00:00:00Z")), now));
        assert!(!due(Frequency::Never, None, now));
    }

    #[test]
    fn a_check_that_got_an_answer_is_not_due_again_at_once() {
        let (schedule, _, app_file) = schedule("checked");
        std::fs::write(&app_file, r#"{"recent": ["/notes/a.flm"]}"#).unwrap();
        assert!(schedule.is_due());
        schedule.checked();
        assert!(!schedule.is_due());
        // The other keys of the app's file are kept.
        assert_eq!(app_file::read(&app_file, "recent"), Some(serde_json::json!(["/notes/a.flm"])));
    }

    #[test]
    fn a_scheduled_check_offers_a_release_above_the_app_s_version_and_the_skipped_one() {
        let offered = |latest, current, skipped: Option<&str>| offered(&version(latest), &version(current), skipped.map(version).as_ref());
        assert!(offered("0.9.0", "0.8.0", None));
        assert!(!offered("0.8.0", "0.8.0", None));
        assert!(!offered("0.8.0", "0.9.0", None));
        // A pre-release comes before the release of its version.
        assert!(offered("0.9.0", "0.9.0-beta.1", None));
        assert!(!offered("0.8.0", "0.9.0-beta.1", None));
        // A skipped release is not offered; the release after it is.
        assert!(!offered("0.9.0", "0.8.0", Some("0.9.0")));
        assert!(offered("0.9.1", "0.8.0", Some("0.9.0")));
    }

    #[test]
    fn a_skipped_release_is_read_from_the_app_s_file() {
        let (schedule, _, _) = schedule("skipped");
        assert_eq!(schedule.skipped(), None);
        schedule.skip(&version("0.9.0"));
        assert_eq!(schedule.skipped(), Some(version("0.9.0")));
    }
}
