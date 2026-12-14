//! The documents opened last, which File > Open Recent lists, most recent first: at most
//! [`BOUND`] documents, each by the absolute path of its file.
//!
//! The app keeps the list in its own file, `.flm/app.json` of the home folder
//! ([`mod@crate::app_file`]), under the key `recent` of the file's JSON object: an array of
//! paths. A file that cannot be read or understood gives an empty list, and is replaced at
//! the next change. Without a home folder, the app keeps the list for the run only.
//!
//! A document goes to the front of the list each time it opens, and leaves the list when
//! its file cannot be found or read. A path that is not Unicode text is not listed.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::{app_file, menu};

/// The largest number of documents in the list.
pub const BOUND: usize = 10;

/// The key of the list in the object of the file.
const KEY: &str = "recent";

/// The documents opened last, and the file that keeps them. The app keeps one value, in
/// Tauri's state.
pub struct Recent {
    /// The file `.flm/app.json` of the home folder; `None` without a home folder.
    file: Option<PathBuf>,
    /// The documents, most recent first.
    documents: Mutex<Vec<PathBuf>>,
}

impl Recent {
    /// The list kept in the file of the home folder.
    pub fn new() -> Recent {
        Recent::kept_in(app_file::path())
    }

    /// The list kept in `file`, or for the run only when `file` is `None`.
    fn kept_in(file: Option<PathBuf>) -> Recent {
        let documents = file.as_deref().map(read).unwrap_or_default();
        Recent { file, documents: Mutex::new(documents) }
    }

    /// The documents, most recent first.
    pub fn documents(&self) -> Vec<PathBuf> {
        self.lock().clone()
    }

    /// Puts `document`, the absolute path of a document that opened, at the front of the
    /// list; a path that is not Unicode text, which the file cannot hold, is left out.
    pub fn opened(&self, app: &AppHandle, document: &Path) {
        if document.to_str().is_some() {
            self.change(app, |documents| opened(documents, document));
        }
    }

    /// Takes `document` out of the list.
    pub fn remove(&self, app: &AppHandle, document: &Path) {
        self.change(app, |documents| documents.retain(|kept| kept != document));
    }

    /// Empties the list.
    pub fn clear(&self, app: &AppHandle) {
        self.change(app, Vec::clear);
    }

    /// Changes the list by `change`; when it changed, writes it to the file and shows it in
    /// the menu.
    fn change(&self, app: &AppHandle, change: impl FnOnce(&mut Vec<PathBuf>)) {
        if self.changed(change) {
            // The menu shows the list as it is when the main thread gets to it, so that the
            // last of several changes made at once is the one shown.
            let shown = app.clone();
            let _ = app.run_on_main_thread(move || menu::refresh(&shown));
        }
    }

    /// Changes the list by `change`; when it changed, writes it to the file. Returns whether
    /// it changed.
    fn changed(&self, change: impl FnOnce(&mut Vec<PathBuf>)) -> bool {
        let mut documents = self.lock();
        let before = documents.clone();
        change(&mut documents);
        if *documents == before {
            return false;
        }
        // The list is written while it is locked, so that the file holds the last change.
        // A file that cannot be written leaves the list kept for the run: the list only
        // spares the author a search for a file.
        if let Some(file) = &self.file {
            let _ = write(file, &documents);
        }
        true
    }

    fn lock(&self) -> MutexGuard<'_, Vec<PathBuf>> {
        self.documents.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Puts `document` at the front of `documents`, once, and keeps at most [`BOUND`] documents.
fn opened(documents: &mut Vec<PathBuf>, document: &Path) {
    documents.retain(|kept| kept != document);
    documents.insert(0, document.to_owned());
    documents.truncate(BOUND);
}

/// Returns the list that `file` keeps: each absolute path of its array, once, at most
/// [`BOUND`] of them; an empty list when the file cannot be read or holds no such object.
fn read(file: &Path) -> Vec<PathBuf> {
    let Some(Value::Array(paths)) = app_file::read(file, KEY) else {
        return Vec::new();
    };
    let mut documents: Vec<PathBuf> = Vec::new();
    for path in paths.iter().filter_map(Value::as_str).map(PathBuf::from) {
        if path.is_absolute() && !documents.contains(&path) && documents.len() < BOUND {
            documents.push(path);
        }
    }
    documents
}

/// Writes `documents` into the app's file `file` under the key of the list
/// ([`app_file::write`]).
fn write(file: &Path, documents: &[PathBuf]) -> std::io::Result<()> {
    let paths = documents.iter().map(|document| Value::from(document.to_string_lossy())).collect();
    app_file::write(file, KEY, Value::Array(paths))
}

/// Returns the text that shows `document`, a path of the list, to the author: the path, with
/// `~` in the place of the home folder for a document inside it.
pub fn shown(document: &Path) -> String {
    // The list holds canonical paths, so the home folder is compared by its own.
    let home = flm::preview::home_folder().and_then(|home| std::fs::canonicalize(home).ok());
    shown_from(document, home.as_deref())
}

/// Returns the text that shows `document` to an author whose home folder is `home`
/// ([`shown`]).
fn shown_from(document: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| document.strip_prefix(home).ok()) {
        Some(inside) => Path::new("~").join(inside).display().to_string(),
        None => document.display().to_string(),
    }
}

/// The documents opened last, from the app's state.
pub fn recent(app: &AppHandle) -> tauri::State<'_, Recent> {
    app.state::<Recent>()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of the test's own, empty, under the build folder.
    fn folder(name: &str) -> PathBuf {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tests/recent").join(name);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// The absolute path of the document `name`.
    fn document(name: &str) -> PathBuf {
        std::env::temp_dir().join(name)
    }

    #[test]
    fn a_document_of_the_home_folder_is_shown_with_a_tilde() {
        let home = std::env::temp_dir().join("ann");
        let tilde = Path::new("~").join("notes").join("a.flm").display().to_string();
        assert_eq!(shown_from(&home.join("notes").join("a.flm"), Some(&home)), tilde);
        // Another folder whose name begins with the home folder's, and no home folder.
        for (document, home) in [(document("anna").join("a.flm"), Some(home.as_path())), (home.join("a.flm"), None)] {
            assert_eq!(shown_from(&document, home), document.display().to_string());
        }
    }

    #[test]
    fn the_last_document_opened_comes_first() {
        let mut documents = Vec::new();
        opened(&mut documents, &document("a.flm"));
        opened(&mut documents, &document("b.flm"));
        assert_eq!(documents, [document("b.flm"), document("a.flm")]);
    }

    #[test]
    fn a_document_opened_again_moves_to_the_front_once() {
        let mut documents = vec![document("b.flm"), document("a.flm"), document("c.flm")];
        opened(&mut documents, &document("a.flm"));
        assert_eq!(documents, [document("a.flm"), document("b.flm"), document("c.flm")]);
    }

    #[test]
    fn the_list_keeps_the_last_documents_up_to_its_bound() {
        let mut documents = Vec::new();
        for number in 0..BOUND + 2 {
            opened(&mut documents, &document(&format!("{number}.flm")));
        }
        assert_eq!(documents.len(), BOUND);
        assert_eq!(documents.first(), Some(&document(&format!("{}.flm", BOUND + 1))));
        assert_eq!(documents.last(), Some(&document("2.flm")));
    }

    #[test]
    fn a_document_removed_leaves_the_list_and_the_file() {
        let file = folder("removed").join(".flm/app.json");
        let recent = Recent::kept_in(Some(file.clone()));
        assert!(recent.changed(|documents| opened(documents, &document("a.flm"))));
        assert!(recent.changed(|documents| opened(documents, &document("b.flm"))));
        assert_eq!(read(&file), [document("b.flm"), document("a.flm")]);
        assert!(recent.changed(|documents| documents.retain(|kept| *kept != document("b.flm"))));
        assert_eq!(recent.documents(), [document("a.flm")]);
        assert_eq!(Recent::kept_in(Some(file)).documents(), [document("a.flm")]);
        // Removing a document that the list does not hold changes nothing.
        assert!(!recent.changed(|documents| documents.retain(|kept| *kept != document("b.flm"))));
    }

    #[test]
    fn the_other_keys_of_the_file_are_kept() {
        let file = folder("other_keys").join("app.json");
        std::fs::write(&file, r#"{"recent": [], "other": 1}"#).unwrap();
        let recent = Recent::kept_in(Some(file.clone()));
        recent.changed(|documents| opened(documents, &document("a.flm")));
        let object: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(object["other"], 1);
        assert_eq!(read(&file), [document("a.flm")]);
    }

    #[test]
    fn a_file_that_cannot_be_read_or_understood_gives_an_empty_list() {
        let folder = folder("unreadable");
        assert_eq!(read(&folder.join("missing.json")), Vec::<PathBuf>::new());
        // A folder in the place of the file.
        assert_eq!(read(&folder), Vec::<PathBuf>::new());
        for text in ["not JSON", "[]", r#"{"recent": "a.flm"}"#] {
            let file = folder.join("app.json");
            std::fs::write(&file, text).unwrap();
            assert_eq!(read(&file), Vec::<PathBuf>::new(), "{text}");
            // The file is replaced at the next change.
            let recent = Recent::kept_in(Some(file.clone()));
            recent.changed(|documents| opened(documents, &document("a.flm")));
            assert_eq!(read(&file), [document("a.flm")], "{text}");
        }
    }
}
