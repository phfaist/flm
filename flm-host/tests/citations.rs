//! Citations on the host (cargo feature `citations`): the standard provider of the feature
//! `citations-standard` fetching records through the crate `autocitefetch`, over a server of
//! the tests' own standing for the arXiv, doi.org, Hexagon and GitHub, with its cache in a
//! folder under `target/`; the bibliography files read through the build's reading of files; the paths
//! of the settings, each given the root of the place where it is written, an extension
//! carried by the program among them; the row of a fetch on the
//! progress sheet; the central cache of the records of all documents, on a manager in
//! memory, and a kept record that stands in when its server cannot be reached;
//! the offline mode.
//!
//! No test opens a connection: the network is [`Server`], which answers from tables.

#[path = "support/files.rs"]
mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use flm_core::progress::{Count, Kind, LogLevel, LogRecord, LogSink, Observer, RowState, Scope, Sheet, Unit};
use flm_core::stdlib::features::citations::{CITATIONS, ENTRIES, MissingEntry, ProviderWarning, Retrieval};
use flm_host::bundled::{Bundled, BundledExtension, BundledFile};
use flm_host::cache::CacheHost;
use flm_host::cache::cachette::{DiscardReports, JsonlStore, Manager, ManagerSettings, StdFs, SystemClock};
use flm_host::citations::autocitefetch::{
    BoxFuture, CacheStore, FetchError, Request as FetchRequest, Response, StoreCache, Timestamp,
};
use flm_host::citations::{
    CACHE_BASE, CitationsHost, FETCH_KIND, Fetcher, GithubAccess, GithubToken, StandardProvider,
};
use flm_host::extensions::ExtensionFolder;
use flm_host::files::system::from_system;
use flm_host::files::{FileError, Files, MemoryFiles};
use flm_host::output::{MemorySink, Sink};
use flm_host::session::{Built, Input, PrepareErrorKind, Prepared, Request, build, prepare};
use flm_host::settings::CommandLineSetting;
use serde_json::Value;
use support::Written;

// --- the network of the tests ----------------------------------------------------------------

/// The arXiv, doi.org, Hexagon and GitHub as the tests stand them up: the arXiv and Hexagon
/// answer a query for a list of identifiers with an Atom feed of those they know; doi.org
/// answers a DOI it knows, in any letter case, with its record, and any other with the status
/// 404; GitHub answers for the file `CITATION.cff` of a repository that has one, and says of
/// a repository it knows that it exists. Every request is noted, with the name the program
/// presented itself by.
#[derive(Default)]
struct Server {
    /// The preprints: identifier, title, and the DOI of the published version.
    arxiv: BTreeMap<&'static str, (&'static str, Option<&'static str>)>,
    /// The articles: DOI in lowercase, and title.
    dois: BTreeMap<&'static str, &'static str>,
    /// The preprints of Hexagon: identifier, title, and the DOI that Hexagon gives.
    hexagon: BTreeMap<&'static str, (&'static str, Option<&'static str>)>,
    /// The repositories of GitHub: `owner/repo` in lowercase, and the file `CITATION.cff`.
    github: BTreeMap<&'static str, Option<&'static str>>,
    requests: Mutex<Vec<(String, Option<String>)>>,
    /// The address of each request that carried the header `authorization`, with the header.
    authorized: Mutex<Vec<(String, String)>>,
}

impl Server {
    fn standard() -> Arc<Server> {
        Arc::new(Server {
            arxiv: BTreeMap::from([
                ("2001.00001", ("First preprint", None)),
                ("2001.00002", ("Second preprint", None)),
                ("2001.00003", ("Third preprint", None)),
                ("2001.00004", ("Fourth preprint", Some("10.1000/Fourth"))),
            ]),
            dois: BTreeMap::from([
                ("10.1000/fourth", "Article four"),
                ("10.1000/one", "Article one"),
                ("10.1000/two", "Article two"),
            ]),
            hexagon: BTreeMap::from([
                ("2612.00001", ("Hexagon preprint", None)),
                ("2612.00002", ("Published Hexagon preprint", Some("10.1000/two"))),
            ]),
            github: BTreeMap::from([
                ("ann/tool", Some("cff-version: 1.2.0\ntitle: A tool\nauthors:\n  - family-names: Author\n    given-names: Ann\n")),
                ("ann/bare", None),
            ]),
            requests: Mutex::new(Vec::new()),
            authorized: Mutex::new(Vec::new()),
        })
    }

    /// The addresses requested so far that begin with `start`.
    fn requested(&self, start: &str) -> Vec<String> {
        let requests = self.requests.lock().unwrap();
        requests.iter().filter(|(url, _)| url.starts_with(start)).map(|(url, _)| url.clone()).collect()
    }

    fn answer(&self, url: &str) -> Response {
        let (status, body) = if let Some(query) = url.strip_prefix("https://export.arxiv.org/api/query?id_list=") {
            (200, feed("http://arxiv.org/abs/", &self.arxiv, query))
        } else if let Some(query) = url.strip_prefix("https://hexagonmath.org/api/query?id_list=") {
            (200, feed("https://hexagonmath.org/abs/", &self.hexagon, query))
        } else if let Some(path) = url.strip_prefix("https://raw.githubusercontent.com/") {
            let cff = path.strip_suffix("/HEAD/CITATION.cff").and_then(|repository| self.github.get(repository));
            cff.copied().flatten().map_or((404, String::new()), |cff| (200, String::from(cff)))
        } else if let Some(repository) = url.strip_prefix("https://api.github.com/repos/") {
            match self.github.contains_key(repository) {
                true => (200, serde_json::json!({ "full_name": repository }).to_string()),
                false => (404, String::from("{}")),
            }
        } else if let Some(doi) = url.strip_prefix("https://doi.org/") {
            let doi = decoded(doi).to_lowercase();
            match self.dois.get(doi.as_str()) {
                Some(title) => {
                    (200, serde_json::json!({"type": "article-journal", "title": title, "DOI": doi}).to_string())
                }
                None => (404, String::from("not found")),
            }
        } else {
            (404, String::new())
        };
        Response { status, headers: Default::default(), body: body.into_bytes() }
    }
}

impl Fetcher for Server {
    fn fetch(&self, request: FetchRequest) -> BoxFuture<'_, Result<Response, FetchError>> {
        let agent = request.headers.get("user-agent").cloned();
        self.requests.lock().unwrap().push((request.url.clone(), agent));
        if let Some(authorization) = request.headers.get("authorization") {
            self.authorized.lock().unwrap().push((request.url.clone(), authorization.clone()));
        }
        let response = self.answer(&request.url);
        Box::pin(async move { Ok(response) })
    }
}

/// The Atom feed of the preprints of `known` that `query`, the rest of a query's address after
/// `id_list=`, asks for; the address of a preprint's page begins with `page`.
fn feed(page: &str, known: &BTreeMap<&'static str, (&'static str, Option<&'static str>)>, query: &str) -> String {
    let ids = decoded(query.split('&').next().unwrap_or_default());
    let entries: String = ids
        .split(',')
        .filter_map(|id| known.get(id).map(|entry| (id, entry)))
        .map(|(id, (title, doi))| {
            let doi = doi.map(|doi| format!("<arxiv:doi>{doi}</arxiv:doi>")).unwrap_or_default();
            format!(
                "<entry><id>{page}{id}v1</id><updated>2013-01-02T00:00:00Z</updated>\
                 <published>2012-11-05T00:00:00Z</published><title>{title}</title>\
                 <author><name>Ann Author</name></author>{doi}</entry>"
            )
        })
        .collect();
    format!(
        "<?xml version=\"1.0\"?><feed xmlns=\"http://www.w3.org/2005/Atom\" \
         xmlns:arxiv=\"http://arxiv.org/schemas/atom\">{entries}</feed>"
    )
}

/// `text` with its percent-encoded bytes decoded.
fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' && at + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[at + 1..at + 3]).unwrap();
            out.push(u8::from_str_radix(hex, 16).unwrap());
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

// --- the host, over files in memory --------------------------------------------------------

/// A folder of its own under `target/` for the cache of the test `name`, emptied.
fn cache_folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("citations").join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// A citation style that writes a work's title alone, as it stands in the record: these
/// tests look at which record each key was given, not at how an entry is set.
const TITLES: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<style xmlns="http://purl.org/net/xbiblio/csl" class="in-text" version="1.0">
  <info><title>Titles</title><id>titles</id><updated>2026-10-01T00:00:00+00:00</updated></info>
  <citation><layout><text variable="citation-number"/></layout></citation>
  <bibliography><layout><text variable="title"/></layout></bibliography>
</style>
"#;

/// Files in memory holding the style [`TITLES`], at `/titles.csl`.
fn memory() -> MemoryFiles {
    MemoryFiles::new().with("/titles.csl", TITLES)
}

/// The setting of the command line choosing the style [`TITLES`].
fn titles_style() -> CommandLineSetting {
    let assignment = "citations-standard.style={file: /titles.csl}";
    CommandLineSetting::new(assignment, format!("-O {assignment}"))
}

/// A request for `doc/paper.flm`, workflow `text`, over the server `server`, with the cache in
/// `cache`, the entries set in the style [`TITLES`].
fn request(server: &Arc<Server>, cache: Option<&Path>) -> Request {
    let mut request = Request::new(Input::File(String::from("doc/paper.flm")));
    request.default_math = flm_host::seed::MathChoice::processor("passthrough");
    request.profile = Some(String::from("text"));
    request.options = vec![titles_style()];
    request.citations = CitationsHost::new(
        Some(Arc::clone(server) as Arc<dyn Fetcher + Send + Sync>),
        cache.map(|cache| from_system(cache).expect("the path is text")),
    );
    request
}

/// The document citing `keys`, each in a `\cite` of its own, with `front` under the
/// settings of the feature `citations-standard` (indented by six spaces).
fn paper(front: &str, keys: &[&str]) -> String {
    let cites: String = keys.iter().map(|key| format!("\\cite{{{key}}} ")).collect();
    let front = if front.is_empty() { String::new() } else { format!("    citations-standard:\n{front}") };
    format!("---\nflm:\n  features:\n{front}    text: {{}}\n---\nSee {cites}.\n")
}

fn prepared(files: Arc<dyn Files>, request: Request) -> Prepared {
    prepare(request, files, &[], &Scope::none()).unwrap_or_else(|error| panic!("{error:?}"))
}

/// The build of `request` over `files`, and the text output.
fn rendered(files: Arc<dyn Files>, request: Request) -> (Built, String) {
    rendered_under(files, request, &Scope::none())
}

/// The build of `request` over `files`, prepared and built under `progress`, and the text
/// output.
fn rendered_under(files: Arc<dyn Files>, mut request: Request, progress: &Scope) -> (Built, String) {
    let sink = Arc::new(MemorySink::new());
    request.sink = Some(Arc::clone(&sink) as Arc<dyn Sink>);
    request.continue_with_errors = true;
    let prepared = prepare(request, files, &[], progress).unwrap_or_else(|error| panic!("{error:?}"));
    let built = build(&prepared, progress).unwrap_or_else(|error| panic!("{error:?}"));
    let entry = sink.files().into_values().find(|file| file.entry).expect("an output");
    (built, String::from_utf8(entry.bytes).unwrap())
}

/// The identity of the work `key` stands for.
fn identity(built: &Built, key: &str) -> String {
    let works = built.run.table(CITATIONS).unwrap().expect("the works");
    works.work(key).unwrap_or_else(|| panic!("no work for `{key}`")).identity.clone()
}

/// What the providers answered for `key`.
fn retrieval(built: &Built, key: &str) -> Retrieval {
    let entries = built.run.table(ENTRIES).unwrap().expect("the entries");
    entries.get(key).unwrap_or_else(|| panic!("no retrieval for `{key}`")).clone()
}

/// The reason `key` has no entry, as the check states it.
fn missing(built: &Built, key: &str) -> String {
    match retrieval(built, key) {
        Retrieval::Missing(reason) => reason.reason(),
        Retrieval::Found(_) => panic!("`{key}` has an entry"),
    }
}

/// Whether `key` has no entry because the citation provider that claimed it could not
/// answer for it.
fn failed(built: &Built, key: &str) -> bool {
    matches!(retrieval(built, key), Retrieval::Missing(MissingEntry::Failed(_)))
}

// --- one request for many keys, the cache, the identities ------------------------------------

#[test]
fn three_arxiv_keys_make_one_request_and_a_second_run_makes_none() {
    let server = Server::standard();
    let cache = cache_folder("three-arxiv");
    let keys = ["arxiv:2001.00001", "arxiv:2001.00002", "arxiv:2001.00003"];
    let files: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", &paper("", &keys)));
    let (built, text) = rendered(Arc::clone(&files), request(&server, Some(&cache)));
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
    assert_eq!(server.requested("https://export.arxiv.org").len(), 1);
    for title in ["First preprint", "Second preprint", "Third preprint"] {
        assert!(text.contains(title), "{text}");
    }
    assert!(cache.join(".flm-citations.jsonl").is_file());
    // A second run, a new registry over the same cache, fetches nothing.
    let (again, text_again) = rendered(files, request(&server, Some(&cache)));
    assert!(!again.has_errors(), "{:?}", again.diagnostics);
    assert_eq!(server.requested("https://export.arxiv.org").len(), 1);
    assert_eq!(text_again, text);
}

#[test]
fn every_request_names_the_program() {
    let server = Server::standard();
    let files: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", &paper("", &["arxiv:2001.00001"])));
    rendered(Arc::clone(&files), request(&server, None));
    let front = "      user_agent: 'flm-test (someone@example.org)'\n";
    let named: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", &paper(front, &["arxiv:2001.00002"])));
    rendered(named, request(&server, None));
    let agents: Vec<Option<String>> = server.requests.lock().unwrap().iter().map(|(_, agent)| agent.clone()).collect();
    assert_eq!(agents.len(), 2);
    assert!(agents[0].as_deref().is_some_and(|agent| agent.starts_with("flm/")), "{agents:?}");
    assert_eq!(agents[1].as_deref(), Some("flm-test (someone@example.org)"));
}

#[test]
fn a_prefix_in_capitals_and_a_doi_in_two_cases_each_name_one_work() {
    let server = Server::standard();
    let keys = ["arXiv:2001.00001", "arxiv:2001.00001", "doi:10.1000/One", "DOI:10.1000/one"];
    let files: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", &paper("", &keys)));
    let (built, _) = rendered(files, request(&server, None));
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
    assert_eq!(identity(&built, "arXiv:2001.00001"), "arxiv:2001.00001");
    assert_eq!(identity(&built, "arxiv:2001.00001"), "arxiv:2001.00001");
    assert_eq!(identity(&built, "doi:10.1000/One"), "doi:10.1000/one");
    assert_eq!(identity(&built, "DOI:10.1000/one"), "doi:10.1000/one");
    // Each work is fetched once: the crate brings the spellings together.
    assert_eq!(server.requested("https://export.arxiv.org").len(), 1);
    assert_eq!(server.requested("https://doi.org").len(), 1);
}

// --- a preprint followed to its published version --------------------------------------------

#[test]
fn an_arxiv_key_whose_entry_names_a_doi_answers_with_the_article_s_record() {
    let server = Server::standard();
    let files: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", &paper("", &["arxiv:2001.00004"])));
    let (built, text) = rendered(files, request(&server, None));
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
    assert_eq!(identity(&built, "arxiv:2001.00004"), "arxiv:2001.00004");
    assert!(text.contains("Article four"), "{text}");
    assert!(!text.contains("Fourth preprint"), "{text}");
    assert_eq!(server.requested("https://doi.org").len(), 1);
}

#[test]
fn with_no_source_of_dois_an_arxiv_key_keeps_the_preprint_s_record() {
    let server = Server::standard();
    let front = "      sources:\n        doi: false\n";
    let files: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", &paper(front, &["arxiv:2001.00004"])));
    let (built, text) = rendered(files, request(&server, None));
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
    assert!(text.contains("Fourth preprint"), "{text}");
    assert!(server.requested("https://doi.org").is_empty());
}

#[test]
fn override_dois_replaces_the_doi_the_arxiv_names_and_null_keeps_the_preprint_s_record() {
    let server = Server::standard();
    let cache = cache_folder("override-dois");
    let front = "      sources:\n        arxiv:\n          kind: arxiv\n          \
                 override_dois: {'2001.00001': 10.1000/one, '2001.00004': null}\n";
    let keys = ["arxiv:2001.00001", "arxiv:2001.00004"];
    let files: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", &paper(front, &keys)));
    let (built, text) = rendered(files, request(&server, Some(&cache)));
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
    // The DOI given by hand: the article's record, under the arXiv key's identity.
    assert!(text.contains("Article one") && !text.contains("First preprint"), "{text}");
    assert_eq!(identity(&built, "arxiv:2001.00001"), "arxiv:2001.00001");
    // `null`: the arXiv's record, although the arXiv names a DOI.
    assert!(text.contains("Fourth preprint") && !text.contains("Article four"), "{text}");
    // The one request to doi.org is the DOI given by hand.
    assert_eq!(server.requested("https://doi.org").len(), 1);
}

#[test]
fn an_override_dois_file_is_found_beside_the_package_naming_it_and_read_through_the_build() {
    let server = Server::standard();
    let cache = cache_folder("override-dois-file");
    let package = "flm:\n  features:\n    citations-standard:\n      sources:\n        arxiv:\n          kind: arxiv\n          \
                   override_dois_file: dois.json\n";
    let document = "---\nflm:\n  use: [dois-pkg]\n---\nSee \\cite{arxiv:2001.00002}.\n";
    let files = memory()
        .extension("defs/dois-pkg/flmextension.yaml", package)
        .with("defs/dois-pkg/dois.json", "{\"2001.00002\": \"10.1000/two\"}")
        .with("doc/dois.json", "{\"2001.00002\": \"10.1000/one\"}")
        .document("doc/paper.flm", document);
    let mut request = request(&server, Some(&cache));
    request.extension_folders = vec![ExtensionFolder { path: String::from("defs"), required: false }];
    let (built, text) = rendered(Arc::new(files), request);
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
    assert!(text.contains("Article two") && !text.contains("Second preprint"), "{text}");
    assert!(built.files_read.iter().any(|read| read.path == "defs/dois-pkg/dois.json" && read.found));
}

// --- keys not this provider's, and keys it cannot answer -------------------------------------

#[test]
fn a_key_with_no_colon_or_an_unknown_prefix_is_not_the_provider_s() {
    let server = Server::standard();
    let files: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", &paper("", &["knuth84", "isbn:12345"])));
    let (built, _) = rendered(files, request(&server, None));
    let unknown = MissingEntry::UnknownProvider.reason();
    assert_eq!(missing(&built, "knuth84"), unknown);
    assert_eq!(missing(&built, "isbn:12345"), unknown);
    assert!(server.requests.lock().unwrap().is_empty());
}

#[test]
fn a_source_out_of_reach_and_a_source_without_the_key_are_reported_per_key() {
    let server = Server::standard();
    let keys = ["arxiv:2001.00001", "doi:10.1000/none", "bib:absent", "arxiv:2999.99999"];
    let files = memory()
        .document("doc/paper.flm", &paper("      bibliography: [refs.json]\n", &keys))
        .with("doc/refs.json", "[{\"id\": \"present\", \"title\": \"Present\"}]");
    let files: Arc<dyn Files> = Arc::new(files);
    let (built, _) = rendered(Arc::clone(&files), request(&server, None));
    for key in ["doi:10.1000/none", "bib:absent", "arxiv:2999.99999"] {
        assert!(failed(&built, key), "{key}: {}", missing(&built, key));
    }
    assert!(matches!(retrieval(&built, "arxiv:2001.00001"), Retrieval::Found(_)));
    // A program given no network: the keys fetched over it have no entry, the others do.
    let mut offline = request(&server, None);
    offline.citations.fetcher = None;
    let (built, _) = rendered(files, offline);
    assert!(failed(&built, "arxiv:2001.00001"), "{}", missing(&built, "arxiv:2001.00001"));
    assert!(failed(&built, "bib:absent"));
}

// --- bibliography files --------------------------------------------------------------------

/// Files in memory that a test changes between two builds.
struct Changing(Mutex<MemoryFiles>);

impl Files for Changing {
    fn read(&self, path: &str) -> Result<Vec<u8>, FileError> {
        self.0.lock().unwrap().read(path)
    }

    fn entries(&self, path: &str) -> Result<Vec<String>, FileError> {
        self.0.lock().unwrap().entries(path)
    }
}

#[test]
fn a_bibliography_file_in_each_format_is_read_through_the_build_and_listed() {
    let server = Server::standard();
    let front = "      bibliography: [refs.json, refs.yaml]\n";
    let files = memory()
        .document("doc/paper.flm", &paper(front, &["bib:knuth84", "bib:Lamport94"]))
        .with("doc/refs.json", "[{\"id\": \"knuth84\", \"title\": \"The TeXbook\"}]")
        .with("doc/refs.yaml", "- id: Lamport94\n  title: 'LaTeX: a document preparation system'\n");
    let (built, text) = rendered(Arc::new(files), request(&server, None));
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
    assert!(text.contains("The TeXbook"), "{text}");
    assert!(text.contains("LaTeX: a document preparation system"), "{text}");
    assert_eq!(identity(&built, "bib:Lamport94"), "bib:Lamport94");
    for file in ["doc/refs.json", "doc/refs.yaml"] {
        assert!(built.files_read.iter().any(|read| read.path == file && read.found), "{file}");
    }
    assert!(server.requests.lock().unwrap().is_empty());
}

#[test]
fn a_bibliography_file_changed_between_two_builds_changes_the_entry() {
    let server = Server::standard();
    let cache = cache_folder("changed-bib");
    let files = memory()
        .document("doc/paper.flm", &paper("      bibliography: [refs.json]\n", &["bib:knuth84"]))
        .with("doc/refs.json", "[{\"id\": \"knuth84\", \"title\": \"First title\"}]");
    let changing = Arc::new(Changing(Mutex::new(files)));
    let mut request = request(&server, Some(&cache));
    let sink = Arc::new(MemorySink::new());
    request.sink = Some(Arc::clone(&sink) as Arc<dyn Sink>);
    let prepared = prepared(Arc::clone(&changing) as Arc<dyn Files>, request);
    let text = |sink: &MemorySink| {
        String::from_utf8(sink.files().into_values().find(|file| file.entry).unwrap().bytes).unwrap()
    };
    build(&prepared, &Scope::none()).unwrap();
    assert!(text(&sink).contains("First title"));
    changing.0.lock().unwrap().insert("doc/refs.json", "[{\"id\": \"knuth84\", \"title\": \"Second title\"}]");
    let again = build(&prepared, &Scope::none()).unwrap();
    assert!(text(&sink).contains("Second title"), "{}", text(&sink));
    assert!(again.files_read.iter().any(|read| read.path == "doc/refs.json"));
}

#[test]
fn a_second_bibliography_source_answers_under_its_own_prefix() {
    let server = Server::standard();
    let front = "      bibliography: [refs.json]\n      sources:\n        thesis:\n          kind: bib\n          files: [theses.yaml]\n";
    let files = memory()
        .document("doc/paper.flm", &paper(front, &["bib:knuth84", "thesis:phd"]))
        .with("doc/refs.json", "[{\"id\": \"knuth84\", \"title\": \"The TeXbook\"}]")
        .with("doc/theses.yaml", "phd:\n  title: A thesis\n");
    let (built, text) = rendered(Arc::new(files), request(&server, None));
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
    assert!(text.contains("The TeXbook") && text.contains("A thesis"), "{text}");
    assert_eq!(identity(&built, "thesis:phd"), "thesis:phd");
}

#[test]
fn a_bibliography_is_found_relative_to_the_file_naming_it() {
    let server = Server::standard();
    let refs = |title: &str| format!("[{{\"id\": \"x\", \"title\": \"{title}\"}}]");
    let files = || {
        memory()
            .extension(
                "defs/refs-pkg/flmextension.yaml",
                "flm:\n  features:\n    citations-standard:\n      bibliography: [refs.json]\n",
            )
            .with("defs/refs-pkg/refs.json", &refs("Beside the package"))
            .with("doc/refs.json", &refs("Beside the document"))
            .with("refs.json", &refs("In the current folder"))
    };
    let with_package = |front: &str| {
        let uses = format!("---\nflm:\n  use: [refs-pkg]\n{front}---\nSee \\cite{{bib:x}}.\n");
        let files = files().document("doc/paper.flm", &uses);
        let mut request = request(&server, None);
        request.extension_folders = vec![ExtensionFolder { path: String::from("defs"), required: false }];
        (Arc::new(files) as Arc<dyn Files>, request)
    };
    let (files, request_) = with_package("");
    assert!(rendered(files, request_).1.contains("Beside the package"));
    let (files, request_) =
        with_package("  features:\n    citations-standard:\n      bibliography: [refs.json]\n");
    assert!(rendered(files, request_).1.contains("Beside the document"));
    let (files, mut request_) = with_package("");
    let assignment = "citations-standard.bibliography=[refs.json]";
    request_.options.push(CommandLineSetting::new(assignment, format!("-O {assignment}")));
    assert!(rendered(files, request_).1.contains("In the current folder"));
}

/// The extension `refs-memory`, carried by the program: its files are held in memory, and
/// its manifest names its bibliography by a bare path.
static REFS_IN_MEMORY: [BundledExtension; 1] = [BundledExtension {
    folder: "data",
    stem: "refs-memory",
    files: &[
        BundledFile {
            path: "flmextension.yaml",
            bytes: b"flm:\n  features:\n    citations-standard:\n      bibliography: [refs/works.json]\n",
        },
        BundledFile { path: "refs/works.json", bytes: b"[{\"id\": \"x\", \"title\": \"Held in memory\"}]" },
    ],
}];

#[test]
fn a_bibliography_that_the_manifest_of_an_extension_held_in_memory_names_by_a_bare_path_is_read() {
    let server = Server::standard();
    let text = "---\nflm:\n  use: [refs-memory]\n---\nSee \\cite{bib:x}.\n";
    let mut request = request(&server, None);
    request.bundled = Bundled::new(&REFS_IN_MEMORY);
    let (built, text) = rendered(Arc::new(memory().document("doc/paper.flm", text)), request);
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
    assert!(text.contains("Held in memory"), "{text}");
}

#[test]
fn self_in_a_path_setting_of_the_front_matter_is_a_problem_at_its_place() {
    let server = Server::standard();
    let files = memory().document("doc/paper.flm", &paper("      bibliography: ['self:refs.json']\n", &["bib:x"]));
    let error = prepare(request(&server, None), Arc::new(files), &[], &Scope::none()).expect_err("a problem");
    assert_eq!(error.kind, PrepareErrorKind::Settings, "{error:?}");
    let problem = error.problems.iter().find(|problem| problem.detail.contains("self:refs.json")).expect("the path");
    assert_eq!((problem.file.as_deref(), problem.place.map(|place| place.line)), (Some("doc/paper.flm"), Some(5)));
}

#[test]
fn the_schema_marks_the_paths_of_the_feature() {
    let schema = support::front_matter();
    let feature = &schema["$defs"]["citations-standard"];
    for path in ["bibliography", "sources.*.files", "sources.*.override_dois_file", "style.file"] {
        let segments: Vec<&str> = path.split('.').collect();
        let mut found = Vec::new();
        marks_at(&schema, feature, &segments, &mut found);
        assert!(found.contains(&serde_json::json!(["path"])), "{path}: {found:?}");
    }
}

/// The marks written on each node of `schema` at the path `segments` below `node`: a
/// property, `*` for the values of a map or the items of a list, the alternatives of a node
/// and the definition its `$ref` names at the node's path.
fn marks_at(schema: &Value, node: &Value, segments: &[&str], found: &mut Vec<Value>) {
    let Some((first, rest)) = segments.split_first() else {
        found.push(node.get("x-flm-marks").cloned().unwrap_or(Value::Null));
        return;
    };
    if let Some(reference) = node.get("$ref").and_then(Value::as_str) {
        marks_at(schema, &schema["$defs"][reference.trim_start_matches("#/$defs/")], segments, found);
    }
    for keyword in ["anyOf", "oneOf", "allOf"] {
        for branch in node.get(keyword).and_then(Value::as_array).into_iter().flatten() {
            marks_at(schema, branch, segments, found);
        }
    }
    if *first == "*" {
        for inner in [node.get("additionalProperties"), node.get("items")].into_iter().flatten() {
            marks_at(schema, inner, rest, found);
        }
    } else if let Some(inner) = node.get("properties").and_then(|properties| properties.get(*first)) {
        marks_at(schema, inner, rest, found);
    }
}

// --- Hexagon and GitHub ----------------------------------------------------------------------

#[test]
fn a_hexagon_key_answers_with_hexagon_s_record_or_the_one_of_the_doi_it_gives() {
    let server = Server::standard();
    let keys = ["hexagon:2612.00001", "hexagon:2612.00002"];
    let files: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", &paper("", &keys)));
    let (built, text) = rendered(files, request(&server, None));
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
    assert!(text.contains("Hexagon preprint") && text.contains("Article two"), "{text}");
    assert!(!text.contains("Published Hexagon preprint"), "{text}");
    assert_eq!(identity(&built, "hexagon:2612.00002"), "hexagon:2612.00002");
    assert_eq!(server.requested("https://hexagonmath.org").len(), 1);
    // `null` keeps Hexagon's record.
    let front = "      sources:\n        hexagon: {kind: hexagon, chain_dois_to: null}\n";
    let kept: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", &paper(front, &["hexagon:2612.00002"])));
    let (built, text) = rendered(kept, request(&server, None));
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
    assert!(text.contains("Published Hexagon preprint"), "{text}");
}

#[test]
fn a_github_key_answers_with_the_citation_file_or_the_name_of_the_repository() {
    let server = Server::standard();
    let manager = central();
    let keys = ["github:Ann/Tool", "github:ann/tool", "github:ann/bare", "github:ann/absent"];
    let files: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", &paper("", &keys)));
    let (built, text) = rendered(files, over(request(&server, None), &manager));
    assert!(text.contains("A tool") && text.contains("GitHub repository ann/bare"), "{text}");
    assert_eq!(identity(&built, "github:Ann/Tool"), "github:ann/tool");
    assert!(failed(&built, "github:ann/absent"));
    // Another document takes the record from the central cache.
    let requests = server.requests.lock().unwrap().len();
    let second: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", &paper("", &["github:ann/tool"])));
    let (built, text) = rendered(second, over(request(&server, None), &manager));
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
    assert!(text.contains("A tool"), "{text}");
    assert_eq!(server.requests.lock().unwrap().len(), requests);
}

#[test]
fn a_github_token_goes_to_github_alone_and_is_not_shown() {
    let server = Server::standard();
    let keys = ["github:ann/bare", "doi:10.1000/one", "arxiv:2001.00001", "hexagon:2612.00001"];
    let files: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", &paper("", &keys)));
    rendered(Arc::clone(&files), request(&server, None));
    assert!(server.authorized.lock().unwrap().is_empty());
    let mut request = request(&server, None);
    request.citations.github = GithubAccess::Token(GithubToken::new("secret-token").expect("a token"));
    assert!(!format!("{:?}", request.citations).contains("secret-token"));
    rendered(files, request);
    let authorized = server.authorized.lock().unwrap();
    let addresses: Vec<&str> = authorized.iter().map(|(url, _)| url.as_str()).collect();
    assert_eq!(
        addresses,
        ["https://raw.githubusercontent.com/ann/bare/HEAD/CITATION.cff", "https://api.github.com/repos/ann/bare"]
    );
    assert!(authorized.iter().all(|(_, header)| header == "Bearer secret-token"), "{authorized:?}");
    for text in ["", "two words", "line\n", "clé"] {
        assert_eq!(GithubToken::new(text), None, "{text:?}");
    }
}

// --- the progress sheet ------------------------------------------------------------------------

#[test]
fn a_fetch_counts_the_keys_it_fetches_and_not_those_of_the_cache() {
    let server = Server::standard();
    let cache = cache_folder("progress");
    let first: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", &paper("", &["doi:10.1000/one"])));
    rendered(first, request(&server, Some(&cache)));
    // `doi:10.1000/one` is in the cache file now; the two other keys are fetched.
    let keys = ["doi:10.1000/one", "doi:10.1000/two", "arxiv:2001.00001"];
    let files: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", &paper("", &keys)));
    let (sheet, root) = Sheet::start(&Kind::new("test.build"), None, Observer::default(), None);
    let (built, _) = rendered_under(files, request(&server, Some(&cache)), &root.scope());
    root.finish();
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
    let snapshot = sheet.snapshot();
    let rows: Vec<_> = snapshot.rows.iter().filter(|row| row.kind == FETCH_KIND.name()).collect();
    assert_eq!(rows.len(), 1, "{snapshot:?}");
    assert_eq!(rows[0].state, RowState::Finished);
    assert_eq!(rows[0].count, Some(Count { unit: Unit::Items, total: 2, done: 2 }));
}

// --- the sources combined entry by entry -----------------------------------------------------

#[test]
fn sources_written_in_a_package_add_one_and_false_removes_one() {
    let server = Server::standard();
    let package = "flm:\n  features:\n    citations-standard:\n      bibliography: [refs.yaml]\n      sources:\n        thesis:\n          \
                   kind: bib\n          files: [theses.yaml]\n        manual: false\n";
    let document = "---\nflm:\n  use: [more-sources]\n---\nSee \\cite{thesis:phd} \\cite{arxiv:2001.00001} \\cite{doi:10.1000/one} \
                    \\cite{bib:knuth84} \\cite{manual:{By hand}}.\n";
    let files = memory()
        .extension("defs/more-sources/flmextension.yaml", package)
        .with("defs/more-sources/theses.yaml", "phd:\n  title: A thesis\n")
        .with("defs/more-sources/refs.yaml", "knuth84:\n  title: The TeXbook\n")
        .document("doc/paper.flm", document);
    let mut request = request(&server, None);
    request.extension_folders = vec![ExtensionFolder { path: String::from("defs"), required: false }];
    let (built, text) = rendered(Arc::new(files), request);
    // The source added answers, and the three defaults not removed still answer.
    for title in ["A thesis", "First preprint", "Article one", "The TeXbook"] {
        assert!(text.contains(title), "{title}: {text}");
    }
    for key in ["thesis:phd", "arxiv:2001.00001", "doi:10.1000/one", "bib:knuth84"] {
        assert!(matches!(retrieval(&built, key), Retrieval::Found(_)), "{key}");
    }
    // The key is the FLM code written for it, braces included.
    assert_eq!(missing(&built, "manual:{By hand}"), MissingEntry::UnknownProvider.reason());
}

#[test]
fn a_sources_prefix_no_key_can_name_makes_a_registry_that_does_not_build() {
    let server = Server::standard();
    for prefix in ["x:y", "Thesis"] {
        let front = format!("      sources:\n        '{prefix}': {{kind: bib}}\n");
        let files: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", &paper(&front, &["bib:a"])));
        let error = match prepare(request(&server, None), files, &[], &Scope::none()) {
            Ok(_) => panic!("the prefix `{prefix}` is refused"),
            Err(error) => error,
        };
        assert_eq!(error.kind, PrepareErrorKind::Registry, "{error:?}");
    }
    assert!(server.requests.lock().unwrap().is_empty());
}

#[test]
fn a_manual_key_is_its_own_entry_in_flm() {
    let server = Server::standard();
    // A comma inside braces belongs to the key.
    let key = "manual:{X et al., Journal of Future Results (2034)}";
    let files: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", &paper("", &[key])));
    let (built, text) = rendered(files, request(&server, None));
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
    assert!(text.contains("[1] X et al., Journal of Future Results (2034)\n"), "{text}");
    assert_eq!(identity(&built, key), key);
    assert!(server.requests.lock().unwrap().is_empty());
}

/// Whether the entry answered for `key` holds an emphasis.
fn emphasized(built: &Built, key: &str) -> bool {
    match retrieval(built, key) {
        Retrieval::Found(answer) => {
            answer.entry.content.root().descendants().any(|node| node.name() == Some("emph"))
        }
        Retrieval::Missing(reason) => panic!("`{key}` has no entry: {}", reason.reason()),
    }
}

#[test]
fn a_manual_key_holding_a_command_is_an_entry_holding_it() {
    let server = Server::standard();
    let document = "---\nflm:\n  features:\n    userdefs:\n      macros:\n        \
                    man: {content: '\\cite{manual:\\emph{#1}}', args: ['{']}\n    text: {}\n---\n\
                    See \\cite{manual:\\emph{Title}} and \\man{Other}.\n";
    let files: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", document));
    let (built, _) = rendered(files, request(&server, None));
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
    // Written, and synthesized by a user definition's expansion.
    assert!(emphasized(&built, "manual:\\emph{Title}"));
    assert!(emphasized(&built, "manual:\\emph{Other}"));
}

#[test]
fn a_ready_entry_in_a_bibliography_file_is_flm_or_literal_characters() {
    let server = Server::standard();
    let refs = "[{\"id\": \"a\", \"_ready_formatted\": {\"flm\": \"Entry \\\\emph{a}\"}},\
                 {\"id\": \"b\", \"_ready_formatted\": {\"html\": \"<i>b</i> \\\\emph\"}},\
                 {\"id\": \"c\", \"_formatted_flm_text\": \"Old \\\\textbf{c}\"}]";
    let files = memory()
        .document("doc/paper.flm", &paper("      bibliography: [refs.json]\n", &["bib:a", "bib:b", "bib:c"]))
        .with("doc/refs.json", refs);
    let (built, text) = rendered(Arc::new(files), request(&server, None));
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
    assert!(text.contains("Entry a"), "{text}");
    assert!(text.contains("<i>b</i> \\emph"), "{text}");
    assert!(text.contains("Old c"), "{text}");
}

// --- a preprint and its published version cited side by side ----------------------------------

/// The Warnings `flm.citations.provider-warning` of `built`, each its citation key and the
/// text it stands at.
fn chain_warnings(built: &Built) -> Vec<(String, String)> {
    built
        .diagnostics
        .iter()
        .filter(|d| d.identifier() == "flm.citations.provider-warning")
        .map(|d| {
            assert_eq!(d.severity(), flm_core::techy::error::Severity::Warning);
            let warning = d.data().downcast_ref::<ProviderWarning>().expect("the condition");
            (warning.key.clone(), d.span().content().to_string())
        })
        .collect()
}

/// The build of `document` over the standard server, the cache in `cache`, its Warnings of
/// a chain, and the text output.
fn chained(server: &Arc<Server>, document: &str, cache: Option<&Path>) -> (Built, Vec<(String, String)>, String) {
    let files: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", document));
    let (built, text) = rendered(files, request(server, cache));
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
    let warnings = chain_warnings(&built);
    (built, warnings, text)
}

#[test]
fn a_preprint_cited_beside_its_published_version_is_two_works_and_a_warning() {
    let server = Server::standard();
    let document = "---\nflm:\n  features:\n    text: {}\n---\n\
                    See \\cite{arxiv:2001.00004}, \\cite{doi:10.1000/fourth} and \\cite{arxiv:2001.00004}.\n";
    let (built, warnings, text) = chained(&server, document, None);
    assert_eq!(warnings, [(String::from("arxiv:2001.00004"), String::from("\\cite{arxiv:2001.00004}"))]);
    // The first citation of the arXiv key, not the second.
    let at = built.diagnostics.iter().find(|d| d.identifier() == "flm.citations.provider-warning").unwrap();
    assert_eq!(at.span().source().content().find("\\cite{arxiv"), Some(at.span().start()));
    // Still two works, two numbers, two lines.
    let works = built.run.table(CITATIONS).unwrap().expect("the works");
    assert_eq!(works.work("arxiv:2001.00004").unwrap().number, 1);
    assert_eq!(works.work("doi:10.1000/fourth").unwrap().number, 2);
    assert_eq!(text.matches("Article four").count(), 2, "{text}");
}

#[test]
fn keys_not_chained_to_each_other_give_no_warning() {
    let server = Server::standard();
    for keys in [["doi:10.1000/one", "doi:10.1000/two"], ["arxiv:2001.00001", "doi:10.1000/one"]] {
        let (_, warnings, _) = chained(&server, &paper("", &keys), None);
        assert!(warnings.is_empty(), "{keys:?}: {warnings:?}");
    }
    // The preprint alone, its published version not cited.
    let (_, warnings, _) = chained(&server, &paper("", &["arxiv:2001.00004"]), None);
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn the_two_keys_in_one_cite_or_the_doi_in_another_letter_case_give_the_same_warning() {
    let server = Server::standard();
    let document = "---\nflm:\n  features:\n    text: {}\n---\nSee \\cite{arxiv:2001.00004,doi:10.1000/fourth}.\n";
    let (_, warnings, _) = chained(&server, document, None);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0].0, "arxiv:2001.00004");
    let (_, warnings, _) = chained(&server, &paper("", &["arxiv:2001.00004", "doi:10.1000/FOURTH"]), None);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0].0, "arxiv:2001.00004");
}

#[test]
fn a_preprint_answered_from_the_cache_gives_the_same_warning() {
    let server = Server::standard();
    let cache = cache_folder("chain-warning");
    let document = paper("", &["arxiv:2001.00004", "doi:10.1000/fourth"]);
    let (_, first, _) = chained(&server, &document, Some(&cache));
    let (_, again, _) = chained(&server, &document, Some(&cache));
    assert_eq!(server.requested("https://export.arxiv.org").len(), 1);
    assert_eq!(first.len(), 1, "{first:?}");
    assert_eq!(again, first);
}

// --- the central cache of the citation records of all documents -------------------------------

/// A manager in memory, which every request of a test shares.
fn central() -> Manager {
    Manager::in_memory(ManagerSettings::default(), SystemClock::new(), DiscardReports).unwrap()
}

/// `request` with its caches kept by `manager`.
fn over(mut request: Request, manager: &Manager) -> Request {
    request.cache = CacheHost { manager: manager.clone(), document: None };
    request
}

#[test]
fn a_second_document_is_answered_from_the_central_cache_and_its_file_gets_the_record() {
    let server = Server::standard();
    let manager = central();
    let folders = [cache_folder("central-first"), cache_folder("central-second")];
    let files: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", &paper("", &["doi:10.1000/one"])));
    for folder in &folders {
        let (built, text) = rendered(Arc::clone(&files), over(request(&server, Some(folder)), &manager));
        assert!(!built.has_errors(), "{:?}", built.diagnostics);
        assert!(text.contains("Article one"), "{text}");
    }
    assert_eq!(server.requested("https://doi.org/").len(), 1);
    let file = std::fs::read_to_string(folders[1].join(".flm-citations.jsonl")).unwrap();
    assert!(file.contains("Article one"), "{file}");
}

#[test]
fn a_record_of_a_bibliography_file_enters_no_instance_of_the_central_cache() {
    let server = Server::standard();
    let manager = central();
    let files = memory()
        .document("doc/paper.flm", &paper("      bibliography: [refs.json]\n", &["bib:present", "doi:10.1000/one"]))
        .with("doc/refs.json", "[{\"id\": \"present\", \"title\": \"Present work\"}]");
    let (built, text) = rendered(Arc::new(files), over(request(&server, None), &manager));
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
    assert!(text.contains("Present work"), "{text}");
    let mut lines = Vec::new();
    for instance in manager.instances().unwrap() {
        if instance.cache == StandardProvider::CACHE.name {
            manager
                .export(&instance, |line| {
                    lines.push(line.to_string());
                    Ok(())
                })
                .unwrap();
        }
    }
    assert!(lines.iter().any(|line| line.contains("Article one")), "{lines:?}");
    assert!(!lines.iter().any(|line| line.contains("Present work") || line.contains("bib:")), "{lines:?}");
}

#[test]
fn a_document_with_doi_under_another_prefix_reads_a_record_another_document_fetched() {
    let server = Server::standard();
    let manager = central();
    let fetching: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", &paper("", &["doi:10.1000/one"])));
    let (built, _) = rendered(fetching, over(request(&server, None), &manager));
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
    let front = "      sources:\n        doi: false\n        ref: {kind: doi}\n";
    let reading: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", &paper(front, &["ref:10.1000/one"])));
    let (built, text) = rendered(reading, over(request(&server, None), &manager));
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
    assert!(text.contains("Article one"), "{text}");
    assert_eq!(server.requested("https://doi.org/").len(), 1);
}

/// A network fetcher whose every request fails with an error that the crate does not try
/// again.
struct Unreachable;

impl Fetcher for Unreachable {
    fn fetch(&self, _request: FetchRequest) -> BoxFuture<'_, Result<Response, FetchError>> {
        Box::pin(async { Err(FetchError::Other(String::from("the network is unreachable"))) })
    }
}

#[test]
fn a_record_past_its_hard_expiry_that_cannot_be_fetched_again_is_used_with_a_warning() {
    let folder = cache_folder("expired");
    let file = StoreCache::new(JsonlStore::<StdFs>::open_path(&folder, CACHE_BASE).unwrap());
    let record = serde_json::json!({"type": "article-journal", "title": "Kept article", "DOI": "10.1000/one"});
    // Written in 2001 with a lifetime of one day.
    let written = Timestamp::from_millis(1_000_000_000_000);
    file.put("doi:10.1000/one", &record, Duration::from_secs(24 * 60 * 60), written).unwrap();
    file.flush().unwrap();
    drop(file);
    let files: Arc<dyn Files> = Arc::new(memory().document("doc/paper.flm", &paper("", &["doi:10.1000/one"])));
    let mut request = request(&Server::standard(), Some(&folder));
    request.citations.fetcher = Some(Arc::new(Unreachable));
    let (built, text) = rendered(files, request);
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
    assert!(text.contains("Kept article"), "{text}");
    let warnings: Vec<String> = built
        .diagnostics
        .iter()
        .filter(|d| d.identifier() == "flm.citations.provider-warning")
        .map(|d| d.data().downcast_ref::<ProviderWarning>().expect("the condition").detail.clone())
        .collect();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("doi:10.1000/one"), "{warnings:?}");
    assert!(warnings[0].contains("the network is unreachable"), "{warnings:?}");
}

/// A log sink that keeps the text of the lines.
#[derive(Default)]
struct Lines(Mutex<Vec<String>>);

impl LogSink for Lines {
    fn enabled(&self, _level: LogLevel) -> bool {
        true
    }

    fn log(&self, record: &LogRecord<'_>) {
        self.0.lock().unwrap().push(record.text.to_string());
    }
}

#[test]
fn offline_a_kept_record_is_used_and_a_key_without_one_is_an_error() {
    let server = Server::standard();
    let folder = cache_folder("offline");
    let paper_citing = |keys: &[&str]| -> Arc<dyn Files> { Arc::new(memory().document("doc/paper.flm", &paper("", keys))) };
    rendered(paper_citing(&["doi:10.1000/one"]), request(&server, Some(&folder)));
    let requested = server.requested("").len();
    let mut offline = request(&server, Some(&folder));
    offline.offline = true;
    let lines = Arc::new(Lines::default());
    let log_sink = Arc::clone(&lines) as Arc<dyn LogSink>;
    let (_sheet, root) = Sheet::start(&Kind::new("test.build"), None, Observer::default(), Some(log_sink));
    let keys = ["doi:10.1000/one", "doi:10.1000/two", "doi:10.1000/fourth", "arxiv:2001.00001"];
    let (built, text) = rendered_under(paper_citing(&keys), offline, &root.scope());
    assert!(text.contains("Article one"), "{text}");
    for key in ["doi:10.1000/two", "doi:10.1000/fourth", "arxiv:2001.00001"] {
        assert!(failed(&built, key), "{key}");
    }
    assert!(built.has_errors());
    assert_eq!(server.requested("").len(), requested);
    // The log announces no request and no wait before one.
    let lines = lines.0.lock().unwrap();
    assert!(!lines.iter().any(|line| line.contains("https://") || line.contains("before")), "{lines:?}");
}
