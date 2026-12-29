//! The program's downloads: the host service `download` in a handler written in
//! JavaScript, the cache of the downloaded files across builds and past a value's hard
//! expiry, the record of failed requests on the clock of the downloads, the offline mode, and
//! the refusal of a download by a program that gave no downloader. No test opens a connection to the
//! network: each gives the program a stand-in for it.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use flm_host::cache::ServiceCaches;
use flm_host::download::{DownloadErrorKind, Downloader, Downloads, RETRY_AFTER, Response};

/// The address that the handler of [`DOWNLOADING`] downloads.
const ADDRESS: &str = "https://example.org/notes.txt";

/// A stand-in for the network: it answers every address with the text `notes for print` as
/// `text/plain`, or fails with "the network is unreachable", and records each address
/// requested.
struct Network {
    reachable: bool,
    requested: Mutex<Vec<String>>,
}

impl Network {
    fn new(reachable: bool) -> Arc<Network> {
        Arc::new(Network { reachable, requested: Mutex::new(Vec::new()) })
    }

    fn requested(&self) -> Vec<String> {
        self.requested.lock().unwrap().clone()
    }
}

impl Downloader for Network {
    fn get(&self, url: &str) -> Result<Response, String> {
        self.requested.lock().unwrap().push(url.to_string());
        if !self.reachable {
            return Err(String::from("the network is unreachable"));
        }
        Ok(Response { bytes: b"notes for print".to_vec(), media_type: Some(String::from("text/plain")) })
    }
}

/// The extension `dl`, whose citation provider answers each key with the file at
/// [`ADDRESS`], downloaded through the host service `download`: its text, its media type
/// and the warning of the answer, or `none`.
#[cfg(feature = "js")]
const DOWNLOADING: &str = r#"
import { PROVIDERS_SLOT } from "flm:stdlib/features/citations";

export default function (ext) {
  ext.package("_", {
    host: ["download"],
    features: { bib: { register(b) {
      b.contribute_to(PROVIDERS_SLOT, { name: "dl.web", answer(request, cx) {
        const got = cx.host("download").call("get", { url: "https://example.org/notes.txt" });
        const warning = got.warning === undefined ? "none" : got.warning;
        return { entry: cx.build_entry([{ text: `got ${got.content.text} as ${got.media_type}; warning: ${warning}` }]) };
      } });
    } } } });
}
"#;

/// A clock whose time a test sets.
#[cfg(feature = "js")]
#[derive(Clone, Default)]
struct Clock(Arc<std::sync::atomic::AtomicI64>);

#[cfg(feature = "js")]
impl Clock {
    /// Sets the time to `days` days after an instant of 2001.
    fn set_days(&self, days: i64) {
        self.0.store(1_000_000_000_000 + days * 24 * 60 * 60 * 1000, std::sync::atomic::Ordering::SeqCst);
    }
}

#[cfg(feature = "js")]
impl flm_host::cache::cachette::Clock for Clock {
    fn now(&self) -> flm_host::cache::cachette::Timestamp {
        flm_host::cache::cachette::Timestamp::from_millis(self.0.load(std::sync::atomic::Ordering::SeqCst))
    }
}

/// A manager of the caches in memory, over `clock`.
#[cfg(feature = "js")]
fn in_memory(clock: &Clock) -> flm_host::cache::cachette::Manager {
    use flm_host::cache::cachette::{DiscardReports, Manager, ManagerSettings};
    Manager::in_memory(ManagerSettings::default(), clock.clone(), DiscardReports).unwrap()
}

/// The text output of the document `doc/paper.flm`, citing `k`, prepared afresh over
/// `manager` with the extension [`DOWNLOADING`], downloading through `network`.
#[cfg(feature = "js")]
fn downloaded(manager: &flm_host::cache::cachette::Manager, network: &Arc<Network>) -> String {
    downloaded_by(manager, network, false)
}

/// The output of [`downloaded`], in offline mode when `offline`.
#[cfg(feature = "js")]
fn downloaded_by(manager: &flm_host::cache::cachette::Manager, network: &Arc<Network>, offline: bool) -> String {
    use flm_core::progress::Scope;
    use flm_host::cache::CacheHost;
    use flm_host::extensions::ExtensionFolder;
    use flm_host::files::MemoryFiles;
    use flm_host::output::{MemorySink, Sink};
    use flm_host::session::{Input, Request, build, prepare};

    let files = MemoryFiles::new()
        .with("defs/dl/flmextension.yaml", "extension:\n  engine: js\n  js:\n    main: main.js\n")
        .with("defs/dl/main.js", DOWNLOADING)
        .with("doc/paper.flm", "---\nflm:\n  use: [dl]\n---\nA \\cite{k}.\n");
    let mut request = Request::new(Input::File(String::from("doc/paper.flm")));
    request.default_math = flm_host::seed::MathChoice::processor("passthrough");
    request.profile = Some(String::from("text"));
    request.extension_folders = vec![ExtensionFolder { path: String::from("defs"), required: true }];
    request.cache = CacheHost { manager: manager.clone(), document: None };
    request.downloads = Downloads::new(Arc::clone(network) as Arc<dyn Downloader>);
    request.offline = offline;
    let sink = Arc::new(MemorySink::new());
    request.sink = Some(Arc::clone(&sink) as Arc<dyn Sink>);
    let prepared = prepare(request, Arc::new(files), &[], &Scope::none()).expect("prepared");
    let built = build(&prepared, &Scope::none()).expect("built");
    let diagnostics: Vec<String> = built.diagnostics.iter().map(|d| format!("{}: {}", d.identifier(), d.message())).collect();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let entry = sink.files().into_values().find(|file| file.entry).expect("an output");
    String::from_utf8(entry.bytes).unwrap()
}

#[cfg(feature = "js")]
#[test]
fn a_handler_in_javascript_receives_a_text_through_the_service() {
    let clock = Clock::default();
    clock.set_days(0);
    let network = Network::new(true);
    let text = downloaded(&in_memory(&clock), &network);
    assert!(text.contains("[1] got notes for print as text/plain; warning: none"), "{text}");
    assert_eq!(network.requested(), [ADDRESS]);
}

#[cfg(feature = "js")]
#[test]
fn a_second_build_within_the_lifetime_makes_no_request() {
    let clock = Clock::default();
    clock.set_days(0);
    let manager = in_memory(&clock);
    let network = Network::new(true);
    downloaded(&manager, &network);
    clock.set_days(1);
    let second = downloaded(&manager, &network);
    assert!(second.contains("got notes for print"), "{second}");
    assert_eq!(network.requested(), [ADDRESS]);
}

#[cfg(feature = "js")]
#[test]
fn a_value_past_its_hard_expiry_whose_request_fails_is_used_with_a_warning() {
    let clock = Clock::default();
    clock.set_days(0);
    let manager = in_memory(&clock);
    downloaded(&manager, &Network::new(true));
    // Past the lifetime of seven days, whatever its jitter.
    clock.set_days(30);
    let unreachable = Network::new(false);
    // The text output wraps its lines: the words are compared with single spaces.
    let text = downloaded(&manager, &unreachable).split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(text.contains("got notes for print as text/plain"), "{text}");
    // The answer carries a warning.
    assert!(!text.contains("; warning: none"), "{text}");
    assert_eq!(unreachable.requested(), [ADDRESS]);
}

#[cfg(feature = "js")]
#[test]
fn an_offline_build_loads_the_package_and_uses_the_kept_file_without_a_request() {
    let clock = Clock::default();
    clock.set_days(0);
    let manager = in_memory(&clock);
    let network = Network::new(true);
    downloaded(&manager, &network);
    // Past the lifetime of seven days, whatever its jitter.
    clock.set_days(30);
    let text = downloaded_by(&manager, &network, true);
    assert!(text.contains("got notes for print"), "{text}");
    assert_eq!(network.requested(), [ADDRESS]);
}

#[test]
fn a_program_that_gave_no_download_refuses_an_address() {
    use flm_ext::paths::WrittenPath;
    use flm_host::files::{MemoryFiles, ServiceFiles};
    use flm_host::roots::{Roots, RootsErrorKind};

    let files = ServiceFiles::new(Arc::new(MemoryFiles::new()));
    let roots = Roots::new(Default::default(), Arc::new(flm_ext::MemoryFiles::new()), files, String::new());
    let WrittenPath::Qualified(path) = WrittenPath::parse(ADDRESS).unwrap() else { panic!("a qualified path") };
    let error = roots.read(&path).unwrap_err();
    assert!(
        matches!(&error.kind, RootsErrorKind::Download(refused) if refused.kind == DownloadErrorKind::NoNetwork),
        "{error:?}"
    );
}

/// A clock of the downloads whose time a test sets: a shared count of milliseconds.
#[derive(Clone, Default)]
struct Millis(Arc<AtomicU64>);

impl Millis {
    /// Sets the time to `at` after the clock's origin.
    fn set(&self, at: Duration) {
        self.0.store(u64::try_from(at.as_millis()).unwrap(), Ordering::SeqCst);
    }

    /// The clock, as `Downloads::with_clock` takes it.
    fn clock(&self) -> impl Fn() -> Duration + Send + Sync + 'static {
        let millis = Arc::clone(&self.0);
        move || Duration::from_millis(millis.load(Ordering::SeqCst))
    }
}

/// Whether `downloads` answers [`ADDRESS`] with the failure of a request, over caches that
/// keep nothing.
fn fails(downloads: &Downloads) -> bool {
    let error = downloads.get(&ServiceCaches::default(), ADDRESS).unwrap_err();
    matches!(error.kind, DownloadErrorKind::Failed(_))
}

#[test]
fn a_failed_address_is_requested_again_only_after_the_retry_time_on_the_clock_of_the_downloads() {
    let millis = Millis::default();
    millis.set(Duration::from_secs(1000));
    let network = Network::new(false);
    let downloads = Downloads::new(Arc::clone(&network) as Arc<dyn Downloader>).with_clock(millis.clock());
    assert!(fails(&downloads));
    assert_eq!(network.requested().len(), 1);
    // A clone shares the record.
    millis.set(Duration::from_secs(1000) + RETRY_AFTER - Duration::from_millis(1));
    assert!(fails(&downloads.clone()));
    assert_eq!(network.requested().len(), 1);
    millis.set(Duration::from_secs(1000) + RETRY_AFTER);
    assert!(fails(&downloads));
    assert_eq!(network.requested().len(), 2);
}

#[test]
fn downloads_without_a_clock_request_again_at_each_call() {
    let network = Network::new(false);
    let downloads = Downloads::new(Arc::clone(&network) as Arc<dyn Downloader>).without_clock();
    for _ in 0..3 {
        assert!(fails(&downloads));
    }
    assert_eq!(network.requested(), [ADDRESS, ADDRESS, ADDRESS]);
}

/// Whether `downloads` refuses [`ADDRESS`] for the offline mode, over caches that keep
/// nothing.
fn is_offline(downloads: &Downloads) -> bool {
    let error = downloads.get(&ServiceCaches::default(), ADDRESS).unwrap_err();
    error.kind == DownloadErrorKind::Offline
}

#[test]
fn an_address_refused_offline_is_requested_by_the_next_build_that_is_not_offline() {
    let network = Network::new(true);
    let downloads = Downloads::new(Arc::clone(&network) as Arc<dyn Downloader>);
    assert!(is_offline(&downloads.clone().offline()));
    assert!(network.requested().is_empty());
    assert!(downloads.get(&ServiceCaches::default(), ADDRESS).is_ok());
    assert_eq!(network.requested(), [ADDRESS]);
}

#[test]
fn the_offline_mode_keeps_the_record_of_a_failed_request() {
    let millis = Millis::default();
    let network = Network::new(false);
    let downloads = Downloads::new(Arc::clone(&network) as Arc<dyn Downloader>).with_clock(millis.clock());
    assert!(fails(&downloads));
    assert!(is_offline(&downloads.clone().offline()));
    millis.set(RETRY_AFTER - Duration::from_millis(1));
    assert!(fails(&downloads));
    assert_eq!(network.requested().len(), 1);
}
