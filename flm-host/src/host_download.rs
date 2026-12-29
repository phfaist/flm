//! The host service `download`: the file at an `https` address, for an extension's
//! handlers.
//!
//! The service's name and its method are those of the extension interface
//! ([`flm_ext::host::download`]).
//!
//! A package declares the service in its `host` list; a handler calls it as
//! `cx.host("download").call("get", { url })`. The loader of a preparation offers it when the
//! program gave a downloader ([`Request::downloads`](crate::session::Request::downloads),
//! [`prepare`](crate::session::prepare)); without one, the loader refuses a
//! package that declares it, as it refuses any service the program does not offer.
//!
//! # The method `get`
//!
//! `get { url }` reads the file at `url`, an address that begins with `https://`, as the
//! path of the root `https` with this address, through the reader of qualified paths that
//! the host gives the service ([`QualifiedPathReader`]). The reader of a preparation,
//! [`Roots`](crate::roots::Roots), reads it through the program's downloads
//! ([`Downloads::get`](crate::download::Downloads::get)), by the rules of
//! [`crate::download`]: the file is kept in the program's cache, shared by documents. The
//! service answers:
//!
//! ```json
//! { "content": { "text": "…" }, "media_type": "text/css", "warning": "…" }
//! ```
//!
//! - `content` is `{ "text" }` when the bytes are UTF-8 text and `{ "base64" }` otherwise,
//!   in the standard alphabet with padding, as the host services `cache` and `programs`
//!   answer a content;
//! - `media_type` is the media type that the server stated, without its parameters, or
//!   `null` when it stated none;
//! - `warning` is there only when the file is a kept copy past its hard expiry that could
//!   not be downloaded again: the handler reports it as it sees fit. A file that a template
//!   module ships from an address is downloaded through this service, and its warning is
//!   reported as a warning of the compose template.
//!
//! A request under way runs to its end when the build is cancelled.
//!
//! # Failures
//!
//! An unknown method and an argument of the wrong shape are refused; so are an address that
//! does not begin with `https://`, a file that the reader fails to read, with the text of the
//! reader's error (for `Roots`, the text of
//! [`DownloadError`](crate::download::DownloadError): a failed request, or a build in
//! [offline mode](crate::download#the-offline-mode), with no kept copy), and an address
//! at which the reader finds no file.

use std::sync::Arc;

use flm_core::progress::Scope;
use flm_ext::host::{HostAnswer, HostCaller, HostService, HostServiceError, download};
use flm_ext::paths::{QualifiedPath, Root};
use serde_json::{Map, Value};

use crate::host_content::content_value;
use crate::path_reader::QualifiedPathReader;

/// The host service `download` over a reader of qualified paths. See the
/// [module documentation](self).
#[derive(Clone, Debug)]
pub struct DownloadService {
    /// The reader of qualified paths, which serves the root `https`.
    reader: Arc<dyn QualifiedPathReader>,
}

impl DownloadService {
    /// Returns the service reading the file at an address through `reader`, under the root
    /// `https`.
    pub fn new(reader: Arc<dyn QualifiedPathReader>) -> DownloadService {
        DownloadService { reader }
    }
}

impl HostService for DownloadService {
    /// `download`.
    fn name(&self) -> &str {
        download::NAME
    }

    /// `get { url }`.
    fn call(&self, _caller: &HostCaller, method: &str, args: &Value, _progress: &Scope) -> Result<HostAnswer, HostServiceError> {
        if method != download::GET {
            return Err(refused(format!("the method of the host service ‘download’ must be ‘get’, not ‘{method}’")));
        }
        let url = match args.get("url") {
            None => return Err(refused(String::from("missing argument ‘url’"))),
            Some(value) => value.as_str().ok_or_else(|| refused(String::from("‘url’ must be a text")))?,
        };
        let Some(address) = url.strip_prefix("https:").filter(|address| address.starts_with("//")) else {
            // The words of `DownloadErrorKind::Address` (its `Display` in `download.rs`), which
            // this module does not name.
            return Err(refused(format!("Unsupported address ‘{url}’: addresses must begin with ‘https://’")));
        };
        let path = QualifiedPath::new(Root::Https, address).map_err(|error| refused(error.to_string()))?;
        let Some(file) = self.reader.read(&path).map_err(|error| refused(error.to_string()))? else {
            return Err(refused(format!("Missing file ‘{url}’")));
        };
        let mut answer = Map::new();
        answer.insert(String::from("content"), content_value(file.bytes));
        answer.insert(String::from("media_type"), file.media_type.map_or(Value::Null, Value::String));
        if let Some(warning) = file.warning {
            answer.insert(String::from("warning"), Value::String(warning));
        }
        Ok(HostAnswer::Data(Value::Object(answer)))
    }
}

/// A refusal with the text `detail`.
fn refused(detail: String) -> HostServiceError {
    HostServiceError { detail }
}
