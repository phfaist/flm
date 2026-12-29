//! The files of an extension held in the program ([`StaticFiles`]), and the two rules that
//! every reader of an extension's files shares: a path written in a file of the extension
//! stays inside the extension's folder, and a data file is read as YAML.
//!
//! The extensions compiled into the program, the extensions of a collection, and the
//! built-in compose templates are read from such files. A program that offers those compose
//! templates serves the root `std` of the qualified paths
//! ([`flm_ext::paths`]) from them, through the trait [`ExtensionFiles`].

use std::borrow::Cow;
use std::sync::Arc;

use flm_ext::source::{ExtensionFiles, FilesError, FilesErrorKind};
use serde_json::Value;

use crate::files::{BuildFiles, OutsideFolder, resolved_as_text};
use crate::yaml;

/// The value of the data file `path` of the extension `stem`, whose text is `text`, parsed
/// as the manifest is; `shown` is the file as the messages show it.
pub(crate) fn data_value(text: &str, path: &str, shown: &str, stem: &str) -> Result<Value, FilesError> {
    yaml::read(text, 1).map(|node| node.to_json()).map_err(|error| {
        let at = error.place.map(|place| format!(" (line {}, column {})", place.line, place.column)).unwrap_or_default();
        FilesError::new(
            path,
            FilesErrorKind::Unreadable(format!(
                "the file `{shown}` of the extension `{stem}` must be valid YAML: {}{at}",
                error.yaml_detail()
            )),
        )
    })
}

/// The path `path`, written in the file `from` of an extension (a path relative to the
/// extension's folder, the empty path for the folder itself), relative to the extension's
/// folder: joined to the folder of `from` ([`BuildFiles::resolve`]), then joined to `root`,
/// the extension's folder, when it stays inside it as text ([`BuildFiles::resolve_within`]).
///
/// # Errors
///
/// [`FilesErrorKind::Absolute`] for a path that is absolute, and [`FilesErrorKind::Above`] for
/// a path whose `..` climbs above the extension's folder, each with `path` as given.
pub(crate) fn within_extension(root: &str, from: &str, path: &str) -> Result<String, FilesError> {
    let relative = BuildFiles::resolve(BuildFiles::folder_of(from), path);
    BuildFiles::resolve_within(root, &relative).map_err(|outside| {
        let kind = match outside {
            OutsideFolder::Absolute => FilesErrorKind::Absolute,
            OutsideFolder::Above => FilesErrorKind::Above,
        };
        FilesError::new(path, kind)
    })
}

/// The files of one extension, or of the package `std`, held in the program: a table of paths
/// and bytes, each path relative to the extension's folder with `/` between the names. The
/// bytes are those of a static table compiled into the program or, under the cargo feature
/// `wasm`, shared bytes (the files of an extension of a collection that the program loaded).
///
/// The files are read through the trait [`ExtensionFiles`]. A path written in a file of the
/// extension is joined to its folder and refused when it does not stay inside the
/// extension's folder ([`BuildFiles::resolve_within`]), as in the files of a folder; it is
/// then looked up in the table as files held in memory are
/// ([`MemoryFiles`](crate::files::MemoryFiles)), its `..` resolved as text, each taking off
/// the name before it (the table holds no symbolic link). A file of the table never
/// changes: no read of one is recorded among the files a build read.
#[derive(Debug, Clone)]
pub struct StaticFiles {
    /// The files, each a path and its bytes; the files under one folder stand together.
    files: Vec<(Cow<'static, str>, HeldBytes)>,
    /// What the messages show before a file's path (`bundled:data/lecturenotes`, `std`).
    identity: String,
    /// The extension's stem, for the messages.
    stem: String,
}

impl StaticFiles {
    /// Returns the files `files`, each a path and its bytes, of the extension `stem`, the
    /// messages showing each file's path after `identity`. The files under one folder must
    /// stand together in `files`, as they do in path order.
    pub(crate) fn new(
        files: impl IntoIterator<Item = (&'static str, &'static [u8])>,
        identity: &str,
        stem: &str,
    ) -> StaticFiles {
        let files = files.into_iter().map(|(path, bytes)| (Cow::Borrowed(path), HeldBytes::Static(bytes))).collect();
        StaticFiles { files, identity: identity.to_string(), stem: stem.to_string() }
    }

    /// Returns the files `files`, each a path and its bytes, shared, of the extension `stem`,
    /// as [`StaticFiles::new`] does (cargo feature `wasm`: the files of an extension of a
    /// collection).
    #[cfg(feature = "wasm")]
    pub(crate) fn shared(files: impl IntoIterator<Item = (String, Arc<[u8]>)>, identity: &str, stem: &str) -> StaticFiles {
        let files = files.into_iter().map(|(path, bytes)| (Cow::Owned(path), HeldBytes::Shared(bytes))).collect();
        StaticFiles { files, identity: identity.to_string(), stem: stem.to_string() }
    }

    /// The path in the table of the file at `path`, written in `from`.
    ///
    /// # Errors
    ///
    /// The refusal of a path that does not stay inside the extension's folder.
    fn key(from: &str, path: &str) -> Result<String, FilesError> {
        let joined = within_extension("", from, path)?;
        Ok(resolved_as_text(&joined).into_owned())
    }

    /// The bytes of the file at the path `key` of the table.
    pub(crate) fn file(&self, key: &str) -> Option<&[u8]> {
        self.files.iter().find(|(at, _)| *at == key).map(|(_, bytes)| bytes.bytes())
    }

    /// The file at the path `key` of the table as the messages show it.
    fn shown(&self, key: &str) -> String {
        format!("{}/{key}", self.identity)
    }
}

/// The bytes of a file of a [`StaticFiles`]: those of a static table, or shared bytes.
#[derive(Debug, Clone)]
enum HeldBytes {
    /// The bytes of a static table.
    Static(&'static [u8]),
    /// Shared bytes (cargo feature `wasm`: a file of a collection).
    #[cfg(feature = "wasm")]
    Shared(Arc<[u8]>),
}

impl HeldBytes {
    /// The bytes.
    fn bytes(&self) -> &[u8] {
        match self {
            HeldBytes::Static(bytes) => bytes,
            #[cfg(feature = "wasm")]
            HeldBytes::Shared(bytes) => bytes,
        }
    }
}

impl ExtensionFiles for StaticFiles {
    /// The file's bytes as text.
    fn read_text(&self, from: &str, path: &str) -> Result<Option<String>, FilesError> {
        let key = StaticFiles::key(from, path)?;
        let Some(bytes) = self.file(&key) else { return Ok(None) };
        match std::str::from_utf8(bytes) {
            Ok(text) => Ok(Some(text.to_string())),
            Err(_) => Err(FilesError::new(
                path,
                FilesErrorKind::Unreadable(format!("the file `{}` must be text encoded as UTF-8", self.shown(&key))),
            )),
        }
    }

    fn read_bytes(&self, from: &str, path: &str) -> Result<Option<Vec<u8>>, FilesError> {
        let key = StaticFiles::key(from, path)?;
        Ok(self.file(&key).map(<[u8]>::to_vec))
    }

    /// The file read as text, then as YAML, as the manifest is.
    fn read_value(&self, from: &str, path: &str) -> Result<Option<Value>, FilesError> {
        let Some(text) = self.read_text(from, path)? else { return Ok(None) };
        let key = StaticFiles::key(from, path)?;
        data_value(&text, path, &self.shown(&key), &self.stem).map(Some)
    }

    /// The names of the files and folders directly under `path`, each once, in the table's
    /// order; `None` when no file lies under `path` (a file, or nothing).
    fn list(&self, from: &str, path: &str) -> Result<Option<Vec<String>>, FilesError> {
        let key = StaticFiles::key(from, path)?;
        let prefix = if key.is_empty() { String::new() } else { format!("{key}/") };
        let mut names: Vec<String> = Vec::new();
        for (at, _) in &self.files {
            let Some(rest) = at.strip_prefix(&prefix) else { continue };
            let name = rest.split('/').next().unwrap_or(rest);
            if names.last().map(String::as_str) != Some(name) {
                names.push(name.to_string());
            }
        }
        Ok(if names.is_empty() { None } else { Some(names) })
    }

    fn shared(&self) -> Arc<dyn ExtensionFiles + Send + Sync> {
        Arc::new(self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_files_are_read_and_listed_from_their_table() {
        let table: [(&'static str, &'static [u8]); 4] = [
            ("templates/html/none.yaml", b"output: html\n"),
            ("templates/html/simple/flmtemplate.yaml", b"main: simple.html\n"),
            ("templates/html/simple/simple.html", b"<p>"),
            ("templates/text/bad.yaml", b"a: [b\n"),
        ];
        let files = StaticFiles::new(table, "std", "std");
        assert_eq!(files.list("", "").unwrap(), Some(vec![String::from("templates")]));
        assert_eq!(files.list("", "templates").unwrap(), Some(vec![String::from("html"), String::from("text")]));
        assert_eq!(
            files.list("", "templates/html").unwrap(),
            Some(vec![String::from("none.yaml"), String::from("simple")])
        );
        assert_eq!(files.list("", "templates/html/none.yaml").unwrap(), None);
        assert_eq!(files.list("", "nothing").unwrap(), None);
        assert_eq!(files.read_text("", "templates/html/simple/simple.html").unwrap().as_deref(), Some("<p>"));
        assert_eq!(files.read_text("", "templates/html/simple").unwrap(), None);
        assert_eq!(files.read_bytes("", "templates/html/simple/simple.html").unwrap(), Some(b"<p>".to_vec()));
        assert_eq!(files.read_bytes("", "nothing").unwrap(), None);
        assert_eq!(
            files.read_value("", "templates/html/simple/flmtemplate.yaml").unwrap(),
            Some(serde_json::json!({"main": "simple.html"}))
        );
        assert_eq!(files.read_value("", "templates/text/bad.yaml").unwrap_err().path, "templates/text/bad.yaml");
        assert_eq!(files.shared().read_text("", "templates/html/simple/simple.html").unwrap().as_deref(), Some("<p>"));
        // A path written in a file is relative to that file's folder, and stays inside the extension's.
        let description = "templates/html/simple/flmtemplate.yaml";
        assert_eq!(files.read_text(description, "simple.html").unwrap().as_deref(), Some("<p>"));
        assert_eq!(files.read_text(description, "../../text/../html/simple/simple.html").unwrap().as_deref(), Some("<p>"));
        assert_eq!(files.read_text(description, "../../../../x").unwrap_err().kind, FilesErrorKind::Above);
        assert_eq!(files.read_text(description, "/x").unwrap_err().kind, FilesErrorKind::Absolute);
    }
}
