//! This module defines the interface through which a part of a host reads the file at a path
//! with a root ([`flm_ext::paths`]): the reader [`QualifiedPathReader`], the file that it
//! returns ([`ReadFile`]) and its error ([`PathReadError`]).
//!
//! A *qualified path* says where its file comes from by its root: `ext+NAME` (an extension),
//! `std` (the program's own files), `doc` (the document's folder), `cwd` (the current
//! folder), `https` (an address on the network). The part that needs a file, such as the
//! template engine `minijinja`, holds a shared reader and knows no more of the host than
//! this interface. The host writes the reader, and so decides which roots it serves and
//! where the files of each are.
//!
//! # Examples
//!
//! A reader that serves the document's folder from files held in memory:
//!
//! ```
//! use std::collections::BTreeMap;
//!
//! use flm_ext::paths::{QualifiedPath, Root};
//! use flm_host::path_reader::{PathReadError, QualifiedPathReader, ReadFile};
//!
//! #[derive(Debug)]
//! struct InMemory(BTreeMap<String, Vec<u8>>);
//!
//! impl QualifiedPathReader for InMemory {
//!     fn read(&self, path: &QualifiedPath) -> Result<Option<ReadFile>, PathReadError> {
//!         match path.root() {
//!             Root::Doc => Ok(self.0.get(path.path()).map(|bytes| ReadFile::new(bytes.clone()))),
//!             _ => Err(PathReadError::new(format!("Unsupported root in the path ‘{path}’: use ‘doc’"))),
//!         }
//!     }
//! }
//!
//! let reader = InMemory(BTreeMap::from([(String::from("a.css"), b"p {}".to_vec())]));
//! let read = |root, path| reader.read(&QualifiedPath::new(root, path).unwrap());
//! assert_eq!(read(Root::Doc, "a.css").unwrap().unwrap().bytes, b"p {}");
//! assert_eq!(read(Root::Doc, "b.css").unwrap(), None);
//! assert!(read(Root::Cwd, "a.css").is_err());
//! ```

use std::fmt;

use flm_ext::paths::QualifiedPath;

/// Reads the file at a qualified path, for a part of a host that is given the reader when
/// it is made.
///
/// The host that implements the trait decides what each root means: where its files are,
/// whether a read is recorded or kept in a cache, and which roots it refuses. The table of
/// the roots in [`flm_ext::paths`] gives the meaning that the documentation of FLM states to
/// an author. A path that reaches the reader always has a root other than `self`, and under
/// the roots `ext+NAME` and `std` it is relative, with its `.` and `..` resolved; under
/// `doc` and `cwd` it is as written (`./a.css`, `../a.css`, `/home/me/a.css`), and the
/// reader resolves it. Under `https`, [`path.path()`](QualifiedPath::path) is the address
/// after `https:` (`//example.org/a.css`), and the text of the qualified path
/// (`path.to_string()`) is the whole address (`https://example.org/a.css`).
///
/// A reader is shared between threads, and may be called several times for one path.
pub trait QualifiedPathReader: fmt::Debug + Send + Sync {
    /// Returns the file at `path`, or `None` when there is no file at `path`. The caller
    /// then reports a missing file in its own words, or does without the file.
    ///
    /// # Errors
    ///
    /// A [`PathReadError`] when the reader refuses the path, or when the file cannot be
    /// read. The caller shows the error's text, unchanged, to the author of the document.
    fn read(&self, path: &QualifiedPath) -> Result<Option<ReadFile>, PathReadError>;
}

/// A file that a [`QualifiedPathReader`] read.
///
/// The fields `media_type` and `warning` accompany a file of the root `https` only. A reader
/// sets both to `None` for a file of any other root, as [`ReadFile::new`] does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadFile {
    /// The file's bytes.
    pub bytes: Vec<u8>,
    /// The media type that the server stated for the file (`font/woff2`); `None` when it
    /// stated none. The caller uses it when nothing else gives the file's media type.
    pub media_type: Option<String>,
    /// A text, for the author of the document, that says why the bytes may not be the
    /// current ones, for instance when a kept copy is used past its expiry because the
    /// address could not be reached. The caller reports it as a warning and uses the bytes.
    pub warning: Option<String>,
}

impl ReadFile {
    /// Returns the file of the bytes `bytes`, with no media type and no warning.
    pub fn new(bytes: Vec<u8>) -> ReadFile {
        ReadFile { bytes, media_type: None, warning: None }
    }
}

/// Why a [`QualifiedPathReader`] refused a path or could not read its file, in the words of
/// the host.
///
/// The host writes the whole message, because the reasons are the host's (an unknown
/// extension, a failed download, a file that the system does not let it read) and no single
/// sentence fits them all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathReadError {
    /// The complete message for the author of the document. It names the path or the address
    /// ("Failed to read ‘doc:a.css’: permission denied"), because the caller does not add
    /// them. The message is one line with no final period: the caller shows it unchanged, and
    /// may write after it where the file was asked for, as the template engine `minijinja`
    /// does ("(in std:templates/html/a/a.html:3)").
    pub message: String,
}

impl PathReadError {
    /// Returns an error with the complete message `message`.
    pub fn new(message: impl Into<String>) -> PathReadError {
        PathReadError { message: message.into() }
    }
}

impl fmt::Display for PathReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for PathReadError {}
