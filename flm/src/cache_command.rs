//! This module implements the command `flm cache`, which lists and removes the data stored
//! in the program's cache.
//!
//! The program's cache is the folder in which `flm render`, `flm check`, `flm watch` and `flm lsp`
//! store the results of expensive work from one run to the next. This folder is given with
//! the option `--cache-dir`, or else found from the environment variables and the system
//! ([`crate::cache`]). The data in the cache folder is organized in *caches*, each
//! identified by a name, such as `flm.graphics-files.magick.converted`. The data of a cache
//! is divided into *instances*. Each instance is identified by its *instance key*, a JSON
//! value. For example, a cache whose data is kept per document has one instance for each
//! document.
//!
//! The command has two subcommands ([`CacheAction`]):
//!
//! - `flm cache list` prints the cache folder, then one line for each instance ([`list`]).
//! - `flm cache clean NAME…` removes every instance of the caches given, and
//!   `flm cache clean --all` removes every instance of every cache ([`remove`]).

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use clap::{Args, Subcommand};
use flm_host::cache::cachette::{
    CleaningStatus, InstanceInfo, InstanceSelection, Manager, ManagerError, ManagerErrorKind,
};

use crate::{CANNOT_START, DOCUMENT_ERRORS, DONE, PROGRAM_FAILURE, ProgramLog, reporter};

/// The arguments of `flm cache`, the command that lists and removes the data in the
/// program's cache. The only argument is the subcommand ([`CacheAction`]).
#[derive(Debug, Args)]
pub struct CacheArgs {
    /// The subcommand, with its arguments.
    #[command(subcommand)]
    pub action: CacheAction,
}

/// A subcommand of `flm cache`, with its arguments. The documentation comment of each
/// variant is the description of the subcommand that `flm cache --help` prints, and that
/// `flm info program` writes on its page: the first paragraph as the summary of the
/// subcommand, the others as its details.
#[derive(Debug, Subcommand)]
pub enum CacheAction {
    /// Print the cache folder, then one line for each instance of a cache, with the name of
    /// the cache, its version, the instance key as JSON text, the size of the instance, the
    /// time of its last use (in UTC), and `damaged` for an instance whose data cannot be read.
    List(CacheListArgs),
    /// Remove every instance of the caches given, or of every cache with `--all`, and print
    /// the number of instances removed and their total size.
    Clean(CacheCleanArgs),
}

/// The arguments of `flm cache list`.
#[derive(Debug, Args)]
pub struct CacheListArgs {
    /// The cache folder.
    ///
    /// Default: the same folder as for `flm render`. This is the folder given by the
    /// environment variable `FLM_CACHE_DIR`; else the subfolder `flm` of the folder given by
    /// `XDG_CACHE_HOME`, if this variable contains an absolute path; else the cache folder
    /// of the system.
    #[arg(long = "cache-dir", value_name = "DIR")]
    pub cache_dir: Option<PathBuf>,
}

/// The arguments of `flm cache clean`.
#[derive(Debug, Args)]
pub struct CacheCleanArgs {
    /// The names of the caches whose instances are removed, as `flm cache list` prints them.
    #[arg(value_name = "NAME", required_unless_present = "all", conflicts_with = "all")]
    pub names: Vec<String>,
    /// Remove every instance of every cache.
    #[arg(long = "all")]
    pub all: bool,
    /// The cache folder.
    ///
    /// Default: the same folder as for `flm render`. This is the folder given by the
    /// environment variable `FLM_CACHE_DIR`; else the subfolder `flm` of the folder given by
    /// `XDG_CACHE_HOME`, if this variable contains an absolute path; else the cache folder
    /// of the system.
    #[arg(long = "cache-dir", value_name = "DIR")]
    pub cache_dir: Option<PathBuf>,
}

/// Runs the command `flm cache` with `args`, and returns the exit status.
///
/// The command works on the cache folder given with `--cache-dir`, or else on the folder
/// found as for `flm render` ([`crate::cache::environment_root`]). It prints its result on
/// standard output. The exit status is:
///
/// - 0 when the command did what was asked, also when it left in place an instance in use;
/// - 1 when the cache cannot be read, an instance cannot be removed, or another program is
///   cleaning the cache or carrying out its maintenance;
/// - 2 when no cache folder is given or found, the path of the cache folder is not valid
///   Unicode text, or a name given to `flm cache clean` is not a valid cache name;
/// - 3 when standard output cannot be written.
pub(crate) fn run(args: &CacheArgs) -> u8 {
    let cache_dir = match &args.action {
        CacheAction::List(list) => list.cache_dir.as_deref(),
        CacheAction::Clean(clean) => clean.cache_dir.as_deref(),
    };
    let Some(root) = crate::cache::environment_root(cache_dir) else {
        reporter().error("Missing folder of the cache: use ‘--cache-dir DIR’, or set ‘FLM_CACHE_DIR’");
        return CANNOT_START;
    };
    let log = Arc::new(ProgramLog { verbose: false });
    let manager = match crate::cache::open(&root, None, log) {
        Ok(manager) => manager,
        Err(error) => return failed(&error),
    };
    let done = match &args.action {
        CacheAction::List(_) => list(&manager, &root),
        CacheAction::Clean(clean) => remove(&manager, clean),
    };
    match done {
        Ok(text) => print(&text),
        Err(Failure::Manager(error)) => failed(&error),
        Err(Failure::Busy { removed }) => {
            let printed = removed.as_deref().map_or(DONE, print);
            reporter().error("Failed to clean the cache: another program is cleaning it or doing its maintenance");
            if printed == DONE { DOCUMENT_ERRORS } else { printed }
        }
    }
}

/// An error that stops `flm cache list` or `flm cache clean`.
enum Failure {
    /// The cache manager returned an error.
    Manager(ManagerError),
    /// Another program is cleaning the cache or carrying out its maintenance
    /// ([`CleaningStatus::Busy`]).
    Busy {
        /// The text that `flm cache clean` prints for the instances removed before the
        /// refusal ([`remove`]); `None` when the first cleaning was refused.
        removed: Option<String>,
    },
}

impl From<ManagerError> for Failure {
    fn from(error: ManagerError) -> Failure {
        Failure::Manager(error)
    }
}

/// Reports `error`, an error returned by the cache manager, and returns the exit status. The
/// status is 2 for an error of the kind [`ManagerErrorKind::Configuration`], such as an
/// invalid cache name or a path of the cache folder that is not valid Unicode text, and 1
/// for every other error.
fn failed(error: &ManagerError) -> u8 {
    reporter().error(error.message());
    if error.kind() == ManagerErrorKind::Configuration { CANNOT_START } else { DOCUMENT_ERRORS }
}

/// Writes `text` on standard output, and returns the exit status: 0, or 3 when standard
/// output cannot be written.
fn print(text: &str) -> u8 {
    let mut stdout = std::io::stdout().lock();
    match stdout.write_all(text.as_bytes()).and_then(|()| stdout.flush()) {
        Ok(()) => DONE,
        Err(error) => {
            reporter().error(&format!("Failed to write standard output: {error}"));
            PROGRAM_FAILURE
        }
    }
}

/// An instance of a cache, as `flm cache` lists it.
struct Shown {
    /// The information on the instance that the cache manager returns in its listing.
    info: InstanceInfo,
    /// The size of the instance in bytes, or `None` when the size cannot be determined or
    /// the folder of the instance was removed after the listing.
    size: Option<u64>,
}

/// Returns the instances in the cache folder of `manager` whose cache name `selected`
/// accepts, with their sizes. The instances are sorted by the name of their cache, then by
/// their key (an instance without a readable key comes first), then by version. When the
/// size of an instance cannot be determined, the function prints a warning, and the size
/// of the instance is `None`.
///
/// Returns the error of the cache manager when the instances cannot be listed.
fn instances(manager: &Manager, selected: impl Fn(&str) -> bool) -> Result<Vec<Shown>, ManagerError> {
    let mut shown = Vec::new();
    for info in manager.instances()?.into_iter().filter(|info| selected(&info.cache)) {
        let size = match manager.instance_details(&info) {
            Ok(details) => details.map(|details| details.size),
            Err(error) => {
                let key = info.key.as_ref().map_or("-", |key| key.as_json());
                reporter().warning(&format!(
                    "Failed to determine the size of instance ‘{key}’ of cache ‘{}’: {}",
                    info.cache,
                    error.message()
                ));
                None
            }
        };
        shown.push(Shown { info, size });
    }
    shown.sort_by(|a, b| {
        let order = |shown: &Shown| {
            let info = &shown.info;
            (info.cache.clone(), info.key.as_ref().map(|key| key.as_json().to_owned()), info.version)
        };
        order(a).cmp(&order(b))
    });
    Ok(shown)
}

/// Returns the text that `flm cache list` prints for the cache of `manager`, whose folder
/// is `root`. The text begins with the line `Cache folder: ROOT`, followed by one line for
/// each instance, in the order of [`instances`]. The columns of these lines are aligned.
/// They contain the name of the cache, its version, the instance key as JSON text, the
/// size of the instance, the time of its last use in UTC, and `damaged` for an instance
/// marked as damaged ([`InstanceInfo::damaged`]). A value that is not known is written `-`.
fn list(manager: &Manager, root: &Path) -> Result<String, Failure> {
    let rows: Vec<[String; 6]> = instances(manager, |_| true)?
        .into_iter()
        .map(|shown| {
            let info = &shown.info;
            [
                info.cache.clone(),
                info.version.map_or_else(|| String::from("-"), |version| version.to_string()),
                info.key.as_ref().map_or_else(|| String::from("-"), |key| key.as_json().to_owned()),
                shown.size.map_or_else(|| String::from("-"), size_text),
                info.last_use.map_or_else(|| String::from("-"), |time| utc_text(time.0)),
                String::from(if info.damaged.is_some() { "damaged" } else { "" }),
            ]
        })
        .collect();
    let mut widths = [0; 6];
    for row in &rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    let mut text = format!("Cache folder: {}\n", root.display());
    for row in &rows {
        let mut line = String::new();
        for (cell, width) in row.iter().zip(widths) {
            line.push_str(&format!("{cell:width$}  "));
        }
        text.push_str(line.trim_end());
        text.push('\n');
    }
    Ok(text)
}

/// Removes from the cache of `manager` the instances that the person running
/// `flm cache clean` selects with the arguments `args`: every instance of the caches given
/// by name, or of every cache with `--all`. Returns the text that `flm cache clean` prints,
/// `Removed N instances (SIZE)`. When the size of a removed instance is not known, the text
/// gives the total size as `at least SIZE`.
///
/// The function checks every name in `args` before it removes any instance, so that an
/// invalid name leaves the cache unchanged. The function leaves in place an instance that a
/// running program uses, and prints a warning for it, which names the instance's key and
/// cache as the listing made before the removal gives them, or else its folder and the
/// cache given by name.
///
/// Returns [`Failure::Busy`] when another program is cleaning the cache or carrying out its
/// maintenance, with the text for the instances removed before, when the caches of earlier
/// names were cleaned; and [`Failure::Manager`] for an invalid cache name or another error
/// of the cache manager.
fn remove(manager: &Manager, args: &CacheCleanArgs) -> Result<String, Failure> {
    // Every name is checked before any instance is removed, so that an invalid name stops
    // the command with nothing removed. A manager that keeps nothing only checks the name.
    for name in &args.names {
        Manager::none().remove_instances(InstanceSelection::Cache(name))?;
    }
    let selected = |cache: &str| args.all || args.names.iter().any(|name| name == cache);
    let known: HashMap<String, Shown> =
        instances(manager, selected)?.into_iter().map(|shown| (shown.info.folder.clone(), shown)).collect();
    // Each cleaning with the name of its cache, when it removes the instances of one cache.
    let selections: Vec<(Option<&str>, InstanceSelection<'_>)> = if args.all {
        vec![(None, InstanceSelection::All)]
    } else {
        args.names.iter().map(|name| (Some(name.as_str()), InstanceSelection::Cache(name))).collect()
    };
    let (mut count, mut size, mut unmeasured) = (0usize, 0u64, false);
    for (done, (cache, selection)) in selections.into_iter().enumerate() {
        let outcome = manager.remove_instances(selection)?;
        if outcome.status == CleaningStatus::Busy {
            let removed = (done > 0).then(|| removed_text(count, size, unmeasured));
            return Err(Failure::Busy { removed });
        }
        for folder in &outcome.removed {
            count += 1;
            match known.get(folder).and_then(|shown| shown.size) {
                Some(bytes) => size += bytes,
                None => unmeasured = true,
            }
        }
        for folder in &outcome.in_use {
            let message = match (known.get(folder), cache) {
                (Some(shown), _) => format!(
                    "Instance ‘{}’ of cache ‘{}’ not removed: the instance is in use",
                    shown.info.key.as_ref().map_or("-", |key| key.as_json()),
                    shown.info.cache
                ),
                (None, Some(cache)) => {
                    format!("Instance of cache ‘{cache}’ in folder ‘{folder}’ not removed: the instance is in use")
                }
                (None, None) => format!("Instance in folder ‘{folder}’ not removed: the instance is in use"),
            };
            reporter().warning(&message);
        }
    }
    Ok(removed_text(count, size, unmeasured))
}

/// Returns the text that `flm cache clean` prints for `count` instances removed, of total
/// size `size` in bytes, `Removed N instances (SIZE)`: `at least SIZE` when the size of an
/// instance removed is not known (`unmeasured`).
fn removed_text(count: usize, size: u64, unmeasured: bool) -> String {
    let instances = if count == 1 { "instance" } else { "instances" };
    let bound = if unmeasured { "at least " } else { "" };
    format!("Removed {count} {instances} ({bound}{})\n", size_text(size))
}

/// Returns the size `bytes` in a form for a person to read: in bytes below 1 KiB
/// (`512 B`), and otherwise in KiB, MiB, GiB or TiB (powers of 1024) with one decimal
/// (`1.5 MiB`).
fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KiB", "MiB", "GiB", "TiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// Returns the time `millis`, given in milliseconds since the Unix epoch, as a date and a
/// time in UTC, to the minute, as in `2026-11-24 13:05`.
fn utc_text(millis: i64) -> String {
    let minutes = millis.div_euclid(60_000);
    let (days, minute) = (minutes.div_euclid(1440), minutes.rem_euclid(1440));
    // The civil date of a day count (the algorithm `civil_from_days` of Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {:02}:{:02}", minute / 60, minute % 60)
}
