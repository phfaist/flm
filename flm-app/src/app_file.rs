//! This module reads and writes the app's own file, `.flm/app.json` in the home folder
//! ([`flm::preview::home_folder`]). The file is a sibling of the author's settings file,
//! `.flm/settings.json`.
//!
//! The file contains one JSON object. Each module of the app that stores a value across runs
//! of the app uses one key of the object:
//!
//! - `recent`: the documents opened last ([`mod@crate::recent`]);
//! - `skipped_release`: the release that the check at a start of the app no longer offers
//!   ([`mod@crate::updates`]).
//!
//! [`fn@write`] changes the value of one key and leaves the other keys unchanged.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde_json::{Map, Value};

/// This lock serializes the calls of [`fn@write`]. A call reads the file, changes one key and
/// writes the file again, so two calls running at once could lose the change of one of them.
static WRITING: Mutex<()> = Mutex::new(());

/// Returns the path of the app's file, `.flm/app.json` in the home folder. Returns `None`
/// when the home folder is unknown.
pub fn path() -> Option<PathBuf> {
    flm::preview::home_folder().map(|home| home.join(".flm").join("app.json"))
}

/// Returns the value stored under `key` in the JSON object of `file`. Returns `None` when
/// `file` cannot be read, when `file` does not contain a JSON object, or when the object has
/// no key `key`.
pub fn read(file: &Path, key: &str) -> Option<Value> {
    read_object(file)?.remove(key)
}

/// Stores `value` under `key` in the JSON object of `file`. The other keys of the object are
/// left unchanged. A file that cannot be read, or that does not contain a JSON object, is
/// replaced. The folder of `file` is created when it does not exist.
///
/// # Errors
///
/// Returns the error of the file system when the folder cannot be created or `file` cannot
/// be written.
pub fn write(file: &Path, key: &str, value: Value) -> std::io::Result<()> {
    let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut object = read_object(file).unwrap_or_default();
    object.insert(key.to_owned(), value);
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut text = serde_json::to_string_pretty(&Value::Object(object)).map_err(std::io::Error::other)?;
    text.push('\n');
    std::fs::write(file, text)
}

/// Returns the JSON object that `file` contains. Returns `None` when `file` cannot be read or
/// does not contain a JSON object.
fn read_object(file: &Path) -> Option<Map<String, Value>> {
    match serde_json::from_slice::<Value>(&std::fs::read(file).ok()?).ok()? {
        Value::Object(object) => Some(object),
        _ => None,
    }
}
