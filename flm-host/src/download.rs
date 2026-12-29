//! Downloads: the file at an `https` address, kept in the program's cache.
//!
//! The program that embeds the host gives what downloads a file, a [`Downloader`], in the
//! field [`downloads`](crate::session::Request::downloads) of its request, wrapped in a
//! [`Downloads`]. By default it gives none; [`Downloads::get`] then refuses every download
//! with the words of [`NO_NETWORK`] (this is what a compose template's `https` path
//! meets), and the loader does not offer the host service `download`
//! ([`crate::host_download`]), so a package that declares it does not load. Under the cargo
//! feature `download-ureq`, `network_downloader` connects to the internet; the `flm` program
//! gives it in every request.
//!
//! A download is one `GET` of an address that begins with `https://`. The downloader of
//! the feature `download-ureq` waits at most 60 seconds for the whole request, takes at most
//! 32 MiB, follows at most five redirects, each to an `https` address, and honors the
//! proxy variables of the environment (`ALL_PROXY`, `HTTPS_PROXY`, `HTTP_PROXY`, in
//! capitals or in lowercase), as the fetcher of the citations does. A status other than a
//! success is a failed request. The download answers the bytes and the media type that
//! the server states (the header `content-type`, without its parameters, in lowercase).
//!
//! # The cache
//!
//! [`Downloads::get`] keeps each downloaded file in one values cache shared by documents,
//! [`CACHE`] (`flm.host.download.files`), whose values have a lifetime of seven days:
//!
//! - a fresh value is answered without a request;
//! - a stale or expired value is requested again; when the request fails, the kept value is
//!   answered, with a warning when it is past its hard expiry;
//! - with no kept value, the failure of the request is the failure of the download.
//!
//! While the program runs, an address whose request failed is not requested again for five
//! minutes ([`RETRY_AFTER`]): the kept value is answered, or the failure again. The live
//! preview builds at each save, and each build would otherwise wait for the network. The
//! time is measured with the clock of the [`Downloads`] value ([`Downloads::with_clock`]);
//! a value without a clock records nothing, and requests again at each call.
//!
//! A request under way runs to its end: a cancelled build does not interrupt it.
//!
//! The citations do not download through this module: they keep their own fetcher, cache
//! and limits.
//!
//! # The offline mode
//!
//! In *offline mode*, [`Downloads::get`] returns files from the cache only, and sends no
//! request to the network. Set the field
//! [`Request::offline`](crate::session::Request::offline) to build a document in this mode,
//! for instance when the user of your program chose to work offline. The field applies to
//! the citations too. You do not have to remove the downloader from the request.
//!
//! - If the cache contains the file, the file is returned, however old it is. A file that
//!   is past its hard expiry is returned with a warning.
//! - If the cache does not contain the file, the download fails with the reason
//!   [`OFFLINE`].
//!
//! The extension loader offers the host service `download` in offline mode too, so the same
//! packages load. Without a downloader, every download fails with the reason
//! [`NO_NETWORK`], whether offline mode is on or not.
//!
//! A download that fails in offline mode is not recorded as a failed request. The next
//! build that is not in offline mode therefore requests the address, unless a request for
//! it failed less than five minutes earlier ([`RETRY_AFTER`]).

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::cache::cachette::{BlobName, BlobSelection, Cost, Freshness, PutOptions, Record, TtlPolicy, ValueSort};
use crate::cache::{Instance, ServiceCaches, ValuesDeclaration, ValuesEngine};

/// The words with which a download is refused when the program gave no downloader, the
/// words of the citations' fetch in the same case.
pub const NO_NETWORK: &str = "this program was given no access to the network";

/// The reason given in the error for a download that is not in the cache in [offline
/// mode](self#the-offline-mode). The same reason is given for a citation whose record
/// would have to be fetched from the network.
pub const OFFLINE: &str = "the network is off (offline mode)";

/// The time during which an address whose request failed is not requested again, measured
/// with the clock of the [`Downloads`] value.
pub const RETRY_AFTER: Duration = Duration::from_secs(5 * 60);

/// The name of the blob that holds a downloaded file's bytes.
const CONTENT: &str = "content";

/// What downloads a file: one `GET` of an address that begins with `https://`. See the
/// [module documentation](self).
pub trait Downloader: Send + Sync {
    /// Requests `url` once and answers the file.
    ///
    /// # Errors
    ///
    /// The text, for a person to read, of why the request failed: the address cannot be
    /// reached, the server answered a status other than a success, a limit was passed.
    fn get(&self, url: &str) -> Result<Response, String>;
}

/// A file that a [`Downloader`] answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    /// The file's bytes.
    pub bytes: Vec<u8>,
    /// The media type that the server states, without its parameters, in lowercase
    /// (`text/css`); `None` when the server states none.
    pub media_type: Option<String>,
}

/// A file that [`Downloads::get`] answers: from the network or from the cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Downloaded {
    /// The file's bytes.
    pub bytes: Vec<u8>,
    /// The media type that the server stated; `None` when it stated none.
    pub media_type: Option<String>,
    /// The warning, when the file is a kept value past its hard expiry that could not be
    /// requested again: "Failed to refresh the expired download of ‘URL’: …".
    pub warning: Option<String>,
}

/// A download that [`Downloads::get`] refused or that failed: the address, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadError {
    /// The address, as given.
    pub url: String,
    /// Why there is no file.
    pub kind: DownloadErrorKind,
}

/// Why a download gave no file ([`DownloadError`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadErrorKind {
    /// The address does not begin with `https://`.
    Address,
    /// The program gave no downloader ([`NO_NETWORK`]).
    NoNetwork,
    /// The file is not in the cache, and was not requested because [offline
    /// mode](self#the-offline-mode) is on ([`OFFLINE`]).
    Offline,
    /// The request failed and no value was kept: the downloader's text.
    Failed(String),
}

impl fmt::Display for DownloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let url = &self.url;
        match &self.kind {
            // The host service `download` writes the same words (`host_download.rs`).
            DownloadErrorKind::Address => write!(f, "Unsupported address ‘{url}’: addresses must begin with ‘https://’"),
            DownloadErrorKind::NoNetwork => write!(f, "Failed to download ‘{url}’: {NO_NETWORK}"),
            DownloadErrorKind::Offline => write!(f, "Failed to download ‘{url}’: {OFFLINE}"),
            DownloadErrorKind::Failed(detail) => write!(f, "Failed to download ‘{url}’: {detail}"),
        }
    }
}

impl std::error::Error for DownloadError {}

/// The reason why [`Downloads::request`] returns no response.
enum NoResponse {
    /// No request was sent, because offline mode is on.
    Offline,
    /// The request failed, in this call or less than [`RETRY_AFTER`] ago. The text is the
    /// error text of the downloader.
    Failed(String),
}

impl NoResponse {
    /// Returns the reason as a text, for the warning about a kept file past its hard expiry.
    fn detail(&self) -> &str {
        match self {
            NoResponse::Offline => OFFLINE,
            NoResponse::Failed(detail) => detail,
        }
    }
}

impl From<NoResponse> for DownloadErrorKind {
    fn from(failure: NoResponse) -> DownloadErrorKind {
        match failure {
            NoResponse::Offline => DownloadErrorKind::Offline,
            NoResponse::Failed(detail) => DownloadErrorKind::Failed(detail),
        }
    }
}

/// The access to the network that the program gives the host for downloading files. It
/// consists of an optional [`Downloader`], the record of the requests that failed lately, and
/// a flag that is set in [offline mode](self#the-offline-mode). See the [module
/// documentation](self).
///
/// The default gives no downloader. The clones of a value share the record of the failed
/// requests, so every preparation made from one request, and every build of the live
/// preview, sees the same record.
///
/// The record measures time with the value's clock. The clock of [`Downloads::new`] and
/// of the default is the standard library's monotonic clock, except on
/// `wasm32-unknown-unknown`, whose standard library has no clock: there a value has no
/// clock until the program gives one with [`Downloads::with_clock`], and without one it
/// records no failed request.
#[derive(Clone)]
pub struct Downloads {
    /// The downloader; `None` for a program given no network.
    downloader: Option<Arc<dyn Downloader>>,
    /// The clock of the record; `None` keeps no record.
    clock: Option<Clock>,
    /// The failed requests: for each address, the time on `clock` when the request failed,
    /// and why.
    failed: Arc<Mutex<HashMap<String, (Duration, String)>>>,
    /// Whether no request is made.
    offline: bool,
}

/// A clock of the record of failed requests: the time elapsed since an origin of the
/// clock's choosing.
type Clock = Arc<dyn Fn() -> Duration + Send + Sync>;

/// The standard library's monotonic clock, from an origin taken now; none on a target whose
/// standard library has no clock.
fn default_clock() -> Option<Clock> {
    #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
    {
        let origin = std::time::Instant::now();
        Some(Arc::new(move || origin.elapsed()))
    }
    #[cfg(all(target_family = "wasm", target_os = "unknown"))]
    {
        None
    }
}

impl Default for Downloads {
    fn default() -> Downloads {
        Downloads { downloader: None, clock: default_clock(), failed: Arc::default(), offline: false }
    }
}

impl Downloads {
    /// Returns the downloads through `downloader`, with no failed request. Its clock is the
    /// standard library's monotonic clock, whose origin is taken here; on
    /// `wasm32-unknown-unknown`, whose standard library has no clock, the value has none
    /// ([`Downloads::with_clock`] gives one).
    pub fn new(downloader: Arc<dyn Downloader>) -> Downloads {
        Downloads { downloader: Some(downloader), ..Downloads::default() }
    }

    /// These downloads with `clock`, which answers the time elapsed since an origin of its
    /// choosing, and measures the time during which an address whose request failed is not
    /// requested again ([`RETRY_AFTER`]). The clock must never go backward, and must be
    /// cheap: it is read when a request fails and at each later call for that address.
    ///
    /// The value answered has an empty record of its own, which its clones share: a program
    /// calls this when it makes the value, before it clones it or gives it in its request.
    ///
    /// A program for `wasm32-unknown-unknown` gives a clock for the record to be kept. A
    /// program built with `wasm-bindgen` meets `Send + Sync` with a closure that calls an
    /// imported free function, such as a binding of `performance.now()` converted to a
    /// [`Duration`], and captures no JavaScript value; it can give the same function to
    /// the JavaScript host.
    pub fn with_clock(self, clock: impl Fn() -> Duration + Send + Sync + 'static) -> Downloads {
        Downloads { clock: Some(Arc::new(clock)), failed: Arc::default(), ..self }
    }

    /// These downloads without a clock, as on a target whose standard library has none,
    /// with an empty record of their own. For the tests. Not part of the interface.
    #[doc(hidden)]
    pub fn without_clock(self) -> Downloads {
        Downloads { clock: None, failed: Arc::default(), ..self }
    }

    /// Returns these downloads in [offline mode](self#the-offline-mode), in which no request
    /// is sent. The record of the failed requests, which the clones of these downloads share,
    /// is neither read nor changed in this mode.
    ///
    /// The host calls this method when the field
    /// [`Request::offline`](crate::session::Request::offline) is set. You need to call it
    /// only if your program creates its own [`Roots`](crate::roots::Roots).
    pub fn offline(self) -> Downloads {
        Downloads { offline: true, ..self }
    }

    /// Whether the program gave a downloader: the host then offers the host service
    /// `download` ([`crate::host_download`]), also in [offline
    /// mode](self#the-offline-mode).
    pub fn is_given(&self) -> bool {
        self.downloader.is_some()
    }

    /// Returns the file at `url`, from the cache [`CACHE`] opened through `caches` or from
    /// the network, by the rules of the [module documentation](self#the-cache); in [offline
    /// mode](self#the-offline-mode), from the cache alone.
    ///
    /// # Errors
    ///
    /// [`DownloadErrorKind::Address`] for an address that does not begin with `https://`;
    /// [`DownloadErrorKind::NoNetwork`] when the program gave no downloader;
    /// [`DownloadErrorKind::Offline`] in offline mode, when the program gave a downloader and
    /// no value is kept;
    /// [`DownloadErrorKind::Failed`] for a failed request with no kept value.
    pub fn get(&self, caches: &ServiceCaches, url: &str) -> Result<Downloaded, DownloadError> {
        let refused = |kind| DownloadError { url: url.to_string(), kind };
        let Some(downloader) = &self.downloader else { return Err(refused(DownloadErrorKind::NoNetwork)) };
        if !url.starts_with("https://") {
            return Err(refused(DownloadErrorKind::Address));
        }
        // A failure of the cache is answered as without a cache.
        let session = caches.open_values(&CACHE, &Instance::Shared(serde_json::Value::Null)).ok();
        let key = key_of(url);
        let kept = session.as_deref().and_then(|session| Kept::read(session, &key));
        if let Some(kept) = kept.as_ref().filter(|kept| kept.freshness == Some(Freshness::Fresh)) {
            return Ok(kept.answer(None));
        }
        let failure = match self.request(&**downloader, url) {
            Ok(response) => {
                if let Some(session) = &session {
                    store(session, &key, url, &response);
                }
                let Response { bytes, media_type } = response;
                return Ok(Downloaded { bytes, media_type, warning: None });
            }
            Err(failure) => failure,
        };
        match kept {
            Some(kept) => {
                let warning = (kept.freshness == Some(Freshness::Expired))
                    .then(|| format!("Failed to refresh the expired download of ‘{url}’: {}", failure.detail()));
                Ok(kept.answer(warning))
            }
            None => Err(refused(failure.into())),
        }
    }

    /// Requests `url` through `downloader`, and updates the record of the failed requests. No
    /// request is sent in offline mode, or when a request for `url` failed less than
    /// [`RETRY_AFTER`] ago.
    fn request(&self, downloader: &dyn Downloader, url: &str) -> Result<Response, NoResponse> {
        if self.offline {
            return Err(NoResponse::Offline);
        }
        if let Some(error) = self.failed_lately(url) {
            return Err(NoResponse::Failed(error));
        }
        match downloader.get(url) {
            Ok(response) => {
                lock(&self.failed).remove(url);
                Ok(response)
            }
            Err(error) => {
                if let Some(clock) = &self.clock {
                    lock(&self.failed).insert(url.to_string(), (clock(), error.clone()));
                }
                Err(NoResponse::Failed(error))
            }
        }
    }

    /// The text of the failure of the request of `url`, when it failed less than
    /// [`RETRY_AFTER`] ago on the clock; `None` without a clock, which records nothing.
    fn failed_lately(&self, url: &str) -> Option<String> {
        let clock = self.clock.as_ref()?;
        let failed = lock(&self.failed);
        let (at, error) = failed.get(url)?;
        (clock().saturating_sub(*at) < RETRY_AFTER).then(|| error.clone())
    }
}

impl fmt::Debug for Downloads {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Downloads")
            .field("downloader", &self.downloader.as_ref().map(|_| "…"))
            .field("clock", &self.clock.is_some())
            .field("offline", &self.offline)
            .finish_non_exhaustive()
    }
}

/// The values cache of the downloaded files, shared by documents: each value is the record
/// `{ "url", "media_type" }` with the file's bytes as its blob `content`, under the SHA-256
/// of the address. A value lives seven days; a kept value past its hard expiry stays, to be
/// answered when its address cannot be requested again.
pub const CACHE: ValuesDeclaration = ValuesDeclaration {
    name: Cow::Borrowed("flm.host.download.files"),
    version: 1,
    engine: ValuesEngine::Sqlite,
    blobs: true,
    sort: ValueSort::Volatile {
        lifetime: Duration::from_secs(7 * 24 * 60 * 60),
        policy: TtlPolicy { grace: Duration::MAX, ..TtlPolicy::DEFAULT },
    },
    default_cost: Cost::new(1000).unwrap(),
};

/// A value of [`CACHE`] as read: the file, and where it stands in its lifetime.
struct Kept {
    bytes: Vec<u8>,
    media_type: Option<String>,
    freshness: Option<Freshness>,
}

impl Kept {
    /// The value under `key` in `session`, `None` when there is none or it cannot be read.
    fn read(session: &crate::cache::cachette::ValuesSession, key: &str) -> Option<Kept> {
        let name = BlobName::new(CONTENT).expect("a blob name");
        let found = session.get_with_blobs(key, BlobSelection::Named(std::slice::from_ref(&name)))?;
        let record: serde_json::Value = found.value.record.deserialize().ok()?;
        let bytes = found.bytes.into_iter().find(|(blob, _)| *blob == name).map(|(_, bytes)| bytes)?;
        let media_type = record.get("media_type").and_then(serde_json::Value::as_str).map(str::to_string);
        Some(Kept { bytes, media_type, freshness: found.value.freshness })
    }

    /// The kept file as answered, with `warning`.
    fn answer(&self, warning: Option<String>) -> Downloaded {
        Downloaded { bytes: self.bytes.clone(), media_type: self.media_type.clone(), warning }
    }
}

/// Stores `response`, the file at `url`, under `key` in `session`.
fn store(session: &crate::cache::cachette::ValuesSession, key: &str, url: &str, response: &Response) {
    let record = serde_json::json!({ "url": url, "media_type": response.media_type });
    let Ok(record) = Record::from_serialize(&record) else { return };
    let blob = (BlobName::new(CONTENT).expect("a blob name"), response.bytes.clone());
    session.put(key, record, vec![blob], PutOptions::default());
}

/// The key of the value of `url`: the SHA-256 of the address, in lowercase hexadecimal
/// digits.
fn key_of(url: &str) -> String {
    Sha256::digest(url.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Locks `mutex`, also after a panic of another holder: the data it guards stays valid.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Returns the downloader that connects to the internet (cargo feature `download-ureq`),
/// by the limits of the [module documentation](self).
#[cfg(feature = "download-ureq")]
pub fn network_downloader() -> Arc<dyn Downloader> {
    Arc::new(network::NetworkDownloader::new())
}

/// The downloader over the crate `ureq` (cargo feature `download-ureq`).
#[cfg(feature = "download-ureq")]
mod network {
    use std::io::Read;
    use std::time::Duration;

    use super::{Downloader, Response};

    /// The most bytes that a download takes: 32 MiB.
    const MAX_BYTES: u64 = 32 * 1024 * 1024;

    /// The program's name sent to servers.
    const USER_AGENT: &str = concat!("flm/", env!("CARGO_PKG_VERSION"), " (+https://github.com/phfaist/flm)");

    /// A blocking downloader over a `ureq` agent.
    pub(super) struct NetworkDownloader {
        agent: ureq::Agent,
    }

    impl NetworkDownloader {
        pub(super) fn new() -> NetworkDownloader {
            let agent = ureq::AgentBuilder::new()
                .timeout(Duration::from_secs(60))
                // `ureq` counts the first request among its redirects: six allow five
                // redirects.
                .redirects(6)
                // Refuses an address, and a redirect, that is not `https`.
                .https_only(true)
                // Off by default in `ureq` 2: the proxy variables of the environment.
                .try_proxy_from_env(true)
                .user_agent(USER_AGENT)
                .build();
            NetworkDownloader { agent }
        }
    }

    impl Downloader for NetworkDownloader {
        fn get(&self, url: &str) -> Result<Response, String> {
            let response = match self.agent.get(url).call() {
                Ok(response) => response,
                Err(ureq::Error::Status(status, response)) => {
                    return Err(format!("the server answered the status {status} ({})", response.status_text()));
                }
                Err(ureq::Error::Transport(transport)) => return Err(transport.to_string()),
            };
            // `ureq` answers a status below 400 as a success, a redirect it did not follow
            // among them.
            if !(200..300).contains(&response.status()) {
                return Err(format!("the server answered the status {} ({})", response.status(), response.status_text()));
            }
            let media_type = response
                .header("content-type")
                .map(|stated| stated.split(';').next().unwrap_or("").trim().to_ascii_lowercase())
                .filter(|stated| !stated.is_empty());
            let mut bytes = Vec::new();
            response
                .into_reader()
                .take(MAX_BYTES + 1)
                .read_to_end(&mut bytes)
                .map_err(|error| format!("the answer cannot be read: {error}"))?;
            if bytes.len() as u64 > MAX_BYTES {
                return Err(String::from("the file is larger than 32 MiB"));
            }
            Ok(Response { bytes, media_type })
        }
    }
}
