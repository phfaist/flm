//! The connection between the standard provider
//! ([`StandardProvider`](super::StandardProvider)) and the crate `autocitefetch` for one
//! call of the provider: the fetcher that reads files and internet addresses, the report
//! of the crate's progress on the progress sheet of the build, and the loop that runs the
//! crate's work on the calling thread.
//!
//! The public items are [`FETCH_KIND`], the kind of the row in which the provider counts
//! the citation keys of one pass of a fetch, and [`network_fetcher`] (cargo feature
//! `citations-ureq`), the fetcher that connects to the internet, which goes into
//! [`CitationsHost`](super::CitationsHost).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::future::Future;
#[cfg(feature = "citations-ureq")]
use std::sync::Arc;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use autocitefetch::csl::cite_id;
use autocitefetch::{BoxFuture, Event, FetchError, Fetcher, Reporter, Request, Response, Timer, Wait};
use autocitefetch_std::BlockingTimer;
use flm_core::progress::{Counted, Kind, LogLevel, Scope, Unit};

use flm_ext::paths::{Root, WrittenPath};

use crate::path_reader::QualifiedPathReader;

/// The kind of the row of the progress sheet in which the standard provider counts the
/// citation keys of one pass of a fetch, `flm.citations.fetch`, titled "Fetching citation
/// data".
///
/// The crate `autocitefetch` fetches in passes: a pass sends the requests for the citation
/// keys whose records are not in the cache, and the next pass fetches the records that the
/// first pointed to (the published version of a preprint). Under the scope of the call
/// ([`ProviderCx::progress`](flm_core::stdlib::features::citations::ProviderCx::progress)),
/// the provider declares one row of this kind for each pass that has citation keys to
/// fetch. Its total is the number of those keys, the keys answered from the cache file not
/// counted. A source answers its keys in groups (one request for many arXiv identifiers,
/// one request for each DOI): the row advances by the number of keys of a group when the
/// source has answered that group, whether a record was found for a key or not.
pub const FETCH_KIND: Kind = Kind::titled("flm.citations.fetch", "Fetching citation data");

/// Returns a fetcher that connects to the internet (cargo feature `citations-ureq`): the
/// fetcher of the crate `autocitefetch-std`, built on the HTTP client `ureq`. It follows
/// redirections and gives up on an HTTP request that has not completed within two minutes.
/// The provider sends the program's name with every HTTP request it makes through it, in the
/// header `user-agent`
/// ([`ProviderConfig::user_agent`](super::ProviderConfig::user_agent)).
///
/// The fetcher uses the proxy that the environment variables set (such as `HTTPS_PROXY`
/// and `ALL_PROXY`), as programs that connect to the internet usually do.
///
/// A program embedding the host gives it in
/// [`CitationsHost::fetcher`](super::CitationsHost::fetcher); the `flm` program does.
#[cfg(feature = "citations-ureq")]
pub fn network_fetcher() -> Arc<dyn Fetcher + Send + Sync> {
    Arc::new(autocitefetch_std::UreqFetcher::new())
}

/// The report of the crate's progress events on the progress sheet, for one call of the
/// provider: a row [`FETCH_KIND`] for each pass that has citation keys to fetch, advanced
/// by the number of keys of each group of keys that a source has answered, and an `Info`
/// log line for each HTTP request and each wait, written under the row of the pass when
/// there is one. When the call may send no HTTP request, no line is written for a refused
/// request or for the wait before it. The wait for the cache to be written gets a line only
/// when the cache is a file. It also notes each kept record that the crate uses after a
/// failed fetch of it ([`take_served`](FetchProgress::take_served)).
pub(super) struct FetchProgress {
    /// The scope of the call of the provider.
    scope: Scope,
    /// Whether the cache of the call is a file.
    cache_file: bool,
    /// Whether the call may send HTTP requests.
    requests: bool,
    /// The row of the pass under way, when it has citation keys to fetch.
    pass: RefCell<Option<PassRow>>,
    /// The id of each kept record used after a failed fetch of it, with the failure.
    served: RefCell<Vec<(String, String)>>,
}

/// The row of a pass and, for each source prefix, the number of keys of the pass that the
/// source has answered and the row has counted.
struct PassRow {
    row: Counted,
    done: BTreeMap<String, u64>,
}

impl FetchProgress {
    /// Returns the report under `scope`, the scope of the call of the provider, for a cache
    /// that is a file when `cache_file` is true and kept in memory otherwise. `requests`
    /// is whether the call may send HTTP requests.
    pub(super) fn new(scope: &Scope, cache_file: bool, requests: bool) -> FetchProgress {
        FetchProgress {
            scope: scope.clone(),
            cache_file,
            requests,
            pass: RefCell::new(None),
            served: RefCell::new(Vec::new()),
        }
    }

    /// Returns the id of each kept record that the crate used after a failed fetch of it, as
    /// the crate writes it (`doi:10.1/x`), with the text of the failure, and forgets them.
    pub(super) fn take_served(&self) -> Vec<(String, String)> {
        self.served.take()
    }

    /// Writes the `Info` log line that `text` makes, when the host's log sink wants it.
    fn log(&self, text: impl FnOnce() -> String) {
        let pass = self.pass.borrow().as_ref().map(|pass| pass.row.scope());
        let scope = pass.as_ref().unwrap_or(&self.scope);
        if scope.log_enabled(LogLevel::Info) {
            scope.log(LogLevel::Info, &text());
        }
    }
}

impl Reporter for FetchProgress {
    fn report(&self, event: &Event<'_>) {
        match event {
            Event::PassStarted { to_fetch, .. } => {
                let pass = (*to_fetch > 0).then(|| PassRow {
                    row: self.scope.child(&FETCH_KIND, None).start_counted(Unit::Items, *to_fetch as u64),
                    done: BTreeMap::new(),
                });
                // The crate finishes each pass before it starts the next: a row still held
                // here would end as failed.
                drop(self.pass.replace(pass));
            }
            // Each event gives the number of keys the source has answered so far in this
            // pass; the events of different sources may interleave.
            Event::SourceProgress { prefix, done, .. } | Event::SourceFinished { prefix, done } => {
                if let Some(pass) = self.pass.borrow_mut().as_mut() {
                    let done = *done as u64;
                    let counted = match pass.done.get_mut(*prefix) {
                        Some(counted) => counted,
                        None => pass.done.entry(prefix.to_string()).or_insert(0),
                    };
                    pass.row.advance(done.saturating_sub(*counted));
                    *counted = (*counted).max(done);
                }
            }
            Event::PassFinished { .. } => {
                let pass = self.pass.borrow_mut().take();
                if let Some(pass) = pass {
                    pass.row.finish();
                }
            }
            Event::CiteFailed { prefix, key, err, grace_served: true } => {
                self.served.borrow_mut().push((cite_id(prefix, key), err.to_string()));
            }
            Event::RequestStarted { url, .. } if !self.requests && is_address(url) => {}
            Event::RequestStarted { url, .. } => self.log(|| format!("Fetching {url}")),
            Event::WaitStarted { what: Wait::CacheFlush, .. } if !self.cache_file => {}
            Event::WaitStarted { what: Wait::RateLimit { .. } | Wait::Backoff { .. }, .. } if !self.requests => {}
            Event::WaitStarted { what, expected } => self.log(|| waiting(what, *expected)),
            _ => {}
        }
    }
}

/// Whether `url`, as the crate gives it to a fetcher, is an internet address (`http://`,
/// `https://`), and not the path of a file.
fn is_address(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

/// The log line of a wait of the crate, `what`, expected to last `expected`.
fn waiting(what: &Wait<'_>, expected: Option<Duration>) -> String {
    let duration = seconds(expected);
    match what {
        Wait::RateLimit { prefix } => format!("Waiting {duration} before the next request for ‘{prefix}:’"),
        Wait::Backoff { url, attempt } => {
            format!("Waiting {duration} before trying {url} again (attempt {})", attempt + 2)
        }
        Wait::CacheFlush => format!("Waiting {duration} to write the citation cache file"),
        _ => format!("Waiting {duration}"),
    }
}

/// A duration as a log line writes it, in seconds with one decimal (`3.1 s`), or `a moment`
/// when the duration is unknown.
fn seconds(duration: Option<Duration>) -> String {
    duration.map_or_else(|| String::from("a moment"), |duration| format!("{:.1} s", duration.as_secs_f64()))
}

/// The fetcher of one call of the provider.
///
/// An internet address (`http://`, `https://`) is requested with the network fetcher in
/// `network`, with the header `user-agent` set to `user_agent`. When `network` is an error,
/// no request is sent, and the fetch fails with the text of this error.
///
/// Any other address is the qualified path of a file, such as a bibliography file, or a file
/// of DOIs given by hand for arXiv identifiers. It is read through the host's reader of
/// qualified paths ([`read_file`]).
pub(super) struct CallFetcher<'a> {
    pub(super) reader: &'a dyn QualifiedPathReader,
    pub(super) network: Result<&'a (dyn Fetcher + Send + Sync), &'static str>,
    pub(super) user_agent: &'a str,
}

impl Fetcher for CallFetcher<'_> {
    fn fetch(&self, request: Request) -> BoxFuture<'_, Result<Response, FetchError>> {
        if is_address(&request.url) {
            return match self.network {
                Ok(network) => network.fetch(request.header("user-agent", self.user_agent)),
                Err(reason) => Box::pin(async move { Err(FetchError::Other(String::from(reason))) }),
            };
        }
        let response = read_file(self.reader, &request.url)
            .map(|body| Response { status: 200, headers: Default::default(), body })
            .map_err(FetchError::Other);
        Box::pin(async move { response })
    }
}

/// The timer of one call of the provider. The crate uses it to wait between two requests to
/// one server, and before it repeats a failed request. A wait blocks the thread. When the
/// call may send no HTTP request, the waits take no time.
#[derive(Clone, Copy)]
pub(super) struct CallTimer {
    /// Whether the call may send HTTP requests, so that the waits are needed.
    pub(super) waits: bool,
}

impl Timer for CallTimer {
    fn sleep(&self, duration: Duration) -> BoxFuture<'_, ()> {
        BlockingTimer.sleep(if self.waits { duration } else { Duration::ZERO })
    }
}

/// The bytes of the file at `path`, a qualified path as the settings give it
/// ([`crate::settings`]), read through `reader`; or the text of why they cannot be read: the
/// path is an address (`http://`, `https://`, or the root `https`), it has no meaning, it
/// has no root or the root `self`, there is no file at it, or the reading's own text.
pub(super) fn read_file(reader: &dyn QualifiedPathReader, path: &str) -> Result<Vec<u8>, String> {
    let address = || format!("Invalid file ‘{path}’: the file may not be an address");
    if is_address(path) {
        return Err(address());
    }
    match WrittenPath::parse(path).map_err(|error| error.to_string())? {
        WrittenPath::Qualified(qualified) if *qualified.root() == Root::Https => Err(address()),
        WrittenPath::Qualified(qualified) => match reader.read(&qualified) {
            Ok(Some(file)) => Ok(file.bytes),
            Ok(None) => Err(format!("Missing file ‘{qualified}’")),
            Err(error) => Err(error.to_string()),
        },
        WrittenPath::Own(rest) => {
            Err(format!("Invalid root ‘self’ in the path ‘{path}’: write ‘doc:{rest}’ or ‘ext+NAME:{rest}’"))
        }
        WrittenPath::Bare(rest) => {
            Err(format!("Missing root in the path ‘{path}’: write ‘doc:{rest}’ or ‘ext+NAME:{rest}’"))
        }
    }
}

/// Runs `future` to completion on the calling thread and returns its output. A plain loop
/// polls the future again until it is ready, as the crate's documentation describes: the
/// crate's implementations for the disk, the clock and the network complete their work
/// when polled and never wait for a wake-up, so the loop needs no asynchronous runtime. A
/// fetcher whose future stays pending until something wakes it keeps this loop polling it,
/// with only a yield of the thread between two polls, until the future is ready.
pub(super) fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
            return output;
        }
        std::thread::yield_now();
    }
}
