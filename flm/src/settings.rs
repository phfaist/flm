//! The author's settings that the program reads itself, apart from the live preview.
//!
//! The author's settings are the JSON object of the file `.flm/settings.json` of the home
//! folder ([`flm_host::author_settings`] reads it, [`path_in`] gives it from the home folder,
//! [`home_folder`] gives the home folder). The viewer settings of the live preview are keys
//! at the top level of this object ([`flm_host::watch::viewer`]); so are the keys that the
//! program reads here:
//!
//! - `open_in`, the author's preference of where the short form `flm INPUT` opens a
//!   document: `"app"`, in the desktop app, or `"watch"`, in the live preview of `flm watch`.
//!   A value that is neither is an error, and the key then counts as absent;
//! - `citations_github_token`, the GitHub token with which the details of the repositories
//!   that a document cites are fetched ([`github`]), or `null` for no token; without the key
//!   there is no token either. Another value is an error, and the key then counts as absent.
//!
//! ```json
//! {
//!   "open_in": "watch",
//!   "citations_github_token": null,
//!   "theme": "dark"
//! }
//! ```
//!
//! This module only reads the file. A change of the viewer settings, made from a preview
//! page, keeps every key it does not name, `open_in` and `citations_github_token` among them.
//! The GitHub token is a secret: no message shows it.

use std::path::{Path, PathBuf};

use flm_host::author_settings::path_in;
use flm_host::citations::{GithubAccess, GithubToken};
use serde_json::{Map, Value};

use crate::services::home_folder;

/// The key of the author's preference of where the short form opens a document.
const OPEN_IN: &str = "open_in";

/// The key of the author's GitHub token.
const GITHUB_TOKEN: &str = "citations_github_token";

/// The source of the log lines about the author's settings.
pub(crate) const SOURCE: &str = "settings";

/// Where the short form `flm INPUT` opens a document, as the key `open_in` of the author's
/// settings asks: see the [module documentation](self).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OpenIn {
    /// In the desktop app (`"app"`).
    App,
    /// In the live preview of `flm watch` (`"watch"`).
    Watch,
}

impl OpenIn {
    /// Each value of the key, with its name in the file.
    const NAMES: [(&'static str, OpenIn); 2] = [("app", OpenIn::App), ("watch", OpenIn::Watch)];
}

/// Returns the path of the author's settings file in the home folder; `None` when there is
/// no home folder.
pub(crate) fn path() -> Option<PathBuf> {
    home_folder().map(|home| path_in(&home))
}

/// Returns the author's preference `open_in`, read from the settings file of the home
/// folder ([`path`]); `None` when there is no home folder, no file, or no such key in it.
///
/// # Errors
///
/// The reason, in one line, when the file cannot be read or the key has a value that is
/// neither `"app"` nor `"watch"`; the key then counts as absent.
pub(crate) fn open_in() -> Result<Option<OpenIn>, String> {
    path().map_or(Ok(None), |path| open_in_of(&path))
}

/// Returns the preference `open_in` of the settings file at `path`, as [`open_in`] does.
fn open_in_of(path: &Path) -> Result<Option<OpenIn>, String> {
    let object = flm_host::author_settings::read(path).map_err(|error| error.to_string())?;
    let Some(value) = object.get(OPEN_IN) else {
        return Ok(None);
    };
    match value.as_str().and_then(|name| OpenIn::NAMES.iter().find(|(known, _)| *known == name)) {
        Some((_, open_in)) => Ok(Some(*open_in)),
        None => {
            let written = match value {
                Value::String(text) => text.clone(),
                _ => value.to_string(),
            };
            Err(format!(
                "Invalid value ‘{written}’ of setting ‘{OPEN_IN}’ in ‘{}’ (‘app’ or ‘watch’)",
                path.display()
            ))
        }
    }
}

/// Returns how the requests to GitHub are made, as the key `citations_github_token` of the
/// settings file of the home folder ([`path`]) asks: with the token that the key holds, or
/// without a token when the key is `null` and when there is no such key, no file, or no home
/// folder.
///
/// # Errors
///
/// The reason, in one line, when the file cannot be read or the key has a value that is
/// neither `null` nor a text that can be a token; the key then counts as absent. The reason
/// does not show the value.
pub(crate) fn github() -> Result<GithubAccess, String> {
    path().map_or(Ok(GithubAccess::Anonymous), |path| github_of(&path))
}

/// Returns how the requests to GitHub are made, as the settings file at `path` asks, as
/// [`github`] does.
fn github_of(path: &Path) -> Result<GithubAccess, String> {
    let object = flm_host::author_settings::read(path).map_err(|error| error.to_string())?;
    github_in(&object, path)
}

/// Returns how the requests to GitHub are made, as `object`, the settings of the file at
/// `path`, asks, as [`github`] does.
fn github_in(object: &Map<String, Value>, path: &Path) -> Result<GithubAccess, String> {
    match object.get(GITHUB_TOKEN) {
        None | Some(Value::Null) => Ok(GithubAccess::Anonymous),
        Some(value) => match value.as_str().and_then(GithubToken::new) {
            Some(token) => Ok(GithubAccess::Token(token)),
            None => {
                let file = path.display();
                Err(format!("Invalid value of setting ‘{GITHUB_TOKEN}’ in ‘{file}’ (a GitHub token, or null)"))
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_github_token_is_read_from_the_settings() {
        let read = |text: &str| {
            let Value::Object(object) = serde_json::from_str(text).unwrap() else { panic!("an object") };
            github_in(&object, Path::new("settings.json"))
        };
        let token = GithubToken::new("github_pat_1").unwrap();
        assert_eq!(read(r#"{"citations_github_token": "github_pat_1"}"#), Ok(GithubAccess::Token(token)));
        assert_eq!(read(r#"{"citations_github_token": null}"#), Ok(GithubAccess::Anonymous));
        assert_eq!(read(r#"{"theme": "dark"}"#), Ok(GithubAccess::Anonymous));
        for value in ["false", "\"\"", "\"my secret\"", "12"] {
            let reason = read(&format!(r#"{{"citations_github_token": {value}}}"#)).expect_err(value);
            assert!(!reason.contains("secret"), "{reason}");
        }
    }

    #[test]
    fn open_in_is_read_from_the_settings_file() {
        let home = std::env::temp_dir().join(format!("flm-settings-open-in-{}", std::process::id()));
        let path = path_in(&home);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        assert_eq!(open_in_of(&path), Ok(None), "no file");
        for (text, expected) in [
            (r#"{"open_in": "app", "theme": "dark"}"#, Ok(Some(OpenIn::App))),
            (r#"{"open_in": "watch"}"#, Ok(Some(OpenIn::Watch))),
            (r#"{"theme": "dark"}"#, Ok(None)),
            (r#"{"open_in": "browser"}"#, Err(())),
            (r#"{"open_in": true}"#, Err(())),
            ("[1, 2]", Err(())),
        ] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(open_in_of(&path).map_err(|_| ()), expected, "{text}");
        }
        std::fs::remove_dir_all(&home).unwrap();
    }
}
