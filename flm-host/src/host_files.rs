//! The host service `files`: the files at a qualified path, read by an extension's handlers
//! at build time.
//!
//! An extension declares the host services its handlers call (the key `host` of a package,
//! [`flm_ext::host`]); the loader of every preparation offers this one under the name
//! `files` ([`prepare`](crate::session::prepare)). A handler reads a file with
//! `read_text` or `read_bytes` and the argument `{ path }`, a path with a root
//! ([`flm_ext::paths`]). The roots `self`, the extension's own folder, and `ext+NAME`, the
//! folder of the extension that the use name `NAME` found, are served in `flm_ext`, from the
//! files of the extensions that the loader loaded, and never reach this object, nor do a
//! path with no root and an `https` address; it refuses these as `flm_ext` does, an `https`
//! address with the words that name the host service `download`
//! ([`crate::host_download`]). The roots that reach it are `std`, `doc` and `cwd`, which
//! [`FilesService`] reads through the reader of qualified paths that the host gives it
//! ([`QualifiedPathReader`]). The reader of a preparation, [`Roots`](crate::roots::Roots),
//! reads them so:
//!
//! - `std`: the program's own files;
//! - `doc`: the document's folder (the folder of the input file; the current folder for a
//!   text given as the input), the path joined to it as a path written in the document is
//!   ([`BuildFiles::resolve`](crate::files::BuildFiles::resolve)). Any path is read: an
//!   absolute path, `~`, a `..` that climbs above the folder, a symbolic link leading
//!   anywhere. The root reads what the document's
//!   own `\input` and images may read, the files the user running the program may read;
//! - `cwd`: the folder in which the program runs, read the same way.
//!
//! The service answers so, whichever reader it is given:
//!
//! - nothing at the path answers `null`; any other failure answers its text;
//! - `read_text` answers the file's text, and refuses a file that is not UTF-8;
//!   `read_bytes` answers its bytes (to a Rust caller: the files a compose template ships).
//!
//! # Why the reads of `Roots` go through `ServiceFiles`
//!
//! The service is made once per preparation, and its handlers read during each build made
//! from it (a citation provider answering the cited keys, a template module rendering the
//! page). `Roots` reads each file of the document's folder through
//! [`ServiceFiles::reader`](crate::files::ServiceFiles::reader), the file reader of the build
//! under way, as the standard citation provider reads a style file and the graphics resolver
//! an image: the file is recorded among that build's files read
//! ([`Built::files_read`](crate::session::Built::files_read)), so the live preview watches
//! it, and a change to it builds again over the same preparation. `Roots` reads the files
//! of an extension found in a folder the same way.

use std::sync::Arc;

use flm_core::progress::Scope;
use flm_ext::host::{HostAnswer, HostCaller, HostService, HostServiceError, files};
use flm_ext::paths::{Root, WrittenPath};
use serde_json::Value;

use crate::path_reader::QualifiedPathReader;

/// The host service `files` over a reader of qualified paths. See the
/// [module documentation](self).
#[derive(Clone, Debug)]
pub struct FilesService {
    /// The reader of qualified paths.
    reader: Arc<dyn QualifiedPathReader>,
}

impl FilesService {
    /// Returns the service reading the files at a qualified path through `reader`.
    pub fn new(reader: Arc<dyn QualifiedPathReader>) -> FilesService {
        FilesService { reader }
    }
}

/// A refusal with the text `detail`.
fn refused(detail: String) -> HostServiceError {
    HostServiceError { detail }
}

impl HostService for FilesService {
    /// `files`.
    fn name(&self) -> &str {
        files::NAME
    }

    /// `read_text` or `read_bytes` with `{ path }`, a qualified path other than `self`;
    /// neither the caller nor the scope is read: a read is not slow work.
    fn call(&self, _caller: &HostCaller, method: &str, args: &Value, _progress: &Scope) -> Result<HostAnswer, HostServiceError> {
        if method != files::READ_TEXT && method != files::READ_BYTES {
            return Err(refused(format!(
                "the method of the host service ‘files’ must be ‘read_text’ or ‘read_bytes’, not ‘{method}’"
            )));
        }
        let Some(path) = args.get("path").and_then(Value::as_str) else {
            return Err(refused(String::from("Invalid arguments of the host service ‘files’: the arguments must be ‘{ path }’, a text")));
        };
        let qualified = match WrittenPath::parse(path).map_err(|error| refused(error.to_string()))? {
            WrittenPath::Qualified(qualified) if *qualified.root() == Root::Https => {
                return Err(refused(format!(
                    "Unsupported path ‘{path}’ for the host service ‘files’: an ‘https’ address is read through the \
                     host service ‘download’"
                )));
            }
            WrittenPath::Qualified(qualified) => qualified,
            WrittenPath::Own(_) | WrittenPath::Bare(_) => {
                return Err(refused(format!(
                    "Invalid path ‘{path}’ for the host service ‘files’: the path must have a root other than ‘self’"
                )));
            }
        };
        let Some(bytes) = self.reader.read(&qualified).map_err(|error| refused(error.to_string()))?.map(|file| file.bytes)
        else {
            return Ok(HostAnswer::Data(Value::Null));
        };
        if method == files::READ_BYTES {
            return Ok(HostAnswer::Bytes(bytes));
        }
        String::from_utf8(bytes)
            .map(|text| HostAnswer::Data(Value::String(text)))
            .map_err(|_| refused(format!("the file `{path}` must be UTF-8 text")))
    }
}
