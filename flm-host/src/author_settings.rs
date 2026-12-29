//! The author's settings file: `settings.json` in the folder `.flm` of the home folder
//! ([`path_in`] gives its path from the home folder).
//!
//! The file holds one JSON object. Each reader of the file owns keys at the top level of
//! this object: the viewer settings of the live preview
//! ([`watch::viewer`](crate::watch::viewer)), and the keys that a program reads itself. A
//! reader ignores the keys it does not know, and a change keeps every key it does not name,
//! so that readers of the file never remove one another's keys. The file may hold a secret
//! (the `flm` program reads a GitHub token from it), so a change also keeps the permissions of
//! the file.
//!
//! This module reads the object ([`read()`]) and writes it ([`write()`]); what a key means is up
//! to its reader.

use std::fmt;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

/// The path of the author's settings file in the home folder `home`: `.flm/settings.json`,
/// beside the folder of the user's extensions (`.flm/extensions`).
pub fn path_in(home: &Path) -> PathBuf {
    home.join(".flm").join("settings.json")
}

/// Why the author's settings file could not be read or written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthorSettingsError {
    /// The file cannot be read, or does not hold a JSON object.
    Unreadable {
        /// The file.
        path: PathBuf,
        /// Why, in one line.
        reason: String,
    },
    /// The file cannot be written.
    Unwritable {
        /// The file.
        path: PathBuf,
        /// What the system said.
        reason: String,
    },
}

impl fmt::Display for AuthorSettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AuthorSettingsError::Unreadable { path, reason } => {
                write!(f, "Unreadable settings file ‘{}’: {reason}", path.display())
            }
            AuthorSettingsError::Unwritable { path, reason } => {
                write!(f, "Failed to write settings file ‘{}’: {reason}", path.display())
            }
        }
    }
}

impl std::error::Error for AuthorSettingsError {}

/// The JSON object of the settings file at `path`: an empty object when the file does not
/// exist.
///
/// # Errors
///
/// [`AuthorSettingsError::Unreadable`] when the file exists and cannot be read, is not JSON,
/// or does not hold a JSON object.
pub fn read(path: &Path) -> Result<Map<String, Value>, AuthorSettingsError> {
    let unreadable = |reason: String| AuthorSettingsError::Unreadable { path: path.to_owned(), reason };
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Map::new()),
        Err(error) => return Err(unreadable(error.to_string())),
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(object)) => Ok(object),
        Ok(_) => Err(unreadable(String::from("the file must hold a JSON object"))),
        Err(error) => Err(unreadable(format!("invalid JSON ({error})"))),
    }
}

/// Writes `object` into the settings file at `path`, as JSON over several lines, making its
/// folder when it does not exist. The text is written into a file beside it first, which
/// then replaces it, so that the file is never left written in part. The new file has the
/// permissions of the file that it replaces, from before the text is written into it.
///
/// # Errors
///
/// [`AuthorSettingsError::Unwritable`] when the folder or the file cannot be written.
pub fn write(path: &Path, object: &Map<String, Value>) -> Result<(), AuthorSettingsError> {
    let unwritable =
        |error: std::io::Error| AuthorSettingsError::Unwritable { path: path.to_owned(), reason: error.to_string() };
    let mut text = serde_json::to_string_pretty(object).unwrap_or_default();
    text.push('\n');
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(unwritable)?;
    }
    let mut part = path.as_os_str().to_owned();
    part.push(format!(".{}.part", std::process::id()));
    let part = PathBuf::from(part);
    if let Err(error) = write_through(&part, path, &text) {
        let _ = std::fs::remove_file(&part);
        return Err(unwritable(error));
    }
    Ok(())
}

/// Writes `text` into the new file `part`, with the permissions of the file at `path` when
/// there is one, then gives `part` the name `path`.
fn write_through(part: &Path, path: &Path, text: &str) -> std::io::Result<()> {
    let mut file = std::fs::File::create(part)?;
    match std::fs::metadata(path) {
        Ok(replaced) => file.set_permissions(replaced.permissions())?,
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    file.write_all(text.as_bytes())?;
    drop(file);
    std::fs::rename(part, path)
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn a_write_keeps_the_permissions_of_the_file() {
        let home = std::env::temp_dir().join(format!("flm-author-settings-{}", std::process::id()));
        let path = path_in(&home);
        write(&path, &Map::new()).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        let object = Map::from_iter([(String::from("theme"), Value::from("dark"))]);
        write(&path, &object).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(read(&path).unwrap(), object);
        std::fs::remove_dir_all(&home).unwrap();
    }
}
