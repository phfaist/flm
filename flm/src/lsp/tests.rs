//! Tests of the server, which a [`Client`] talks to over a connection in memory. The tests
//! find out what the server builds with a request of their own ([`BUILDS`]), which goes
//! through the table of the requests about a file as those of the protocol do.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use flm_core::lang::FlmDiagnostic;
use flm_core::techy::error::Severity;
use flm_host::citations::autocitefetch::{BoxFuture, FetchError, Request as FetchRequest, Response as FetchResponse};
use flm_host::citations::{CitationsHost, Fetcher};
use flm_host::report;
use lsp_server::{Connection, ErrorCode, Message, Notification, Request, RequestId, Response};
use lsp_types::{
    CompletionList, CompletionTextEdit, DocumentSymbol, Documentation, Hover, HoverContents, Location, MarkupContent, MarkupKind, Position, PublishDiagnosticsParams,
    Range, TextDocumentIdentifier, Uri,
};
use serde_json::{Value, json};
use url::Url;

use super::documents::BuildSetup;
use super::place::tests::probe_package;
use super::requests::{FILE_REQUESTS, FileRequest, Question};
use super::{LspArgs, NetworkUse, server};
use crate::Carried;
use crate::services::HelpPages;

/// How long a test waits for a message before it fails.
const PATIENCE: Duration = Duration::from_secs(120);

/// The method of the tests' request about a file: the result lists the documents of the file,
/// each with the name of its primary file (`primary`), whether it has errors (`errors`) and
/// the text of its nodes (`texts`), none when the build stopped before the document was
/// processed.
const BUILDS: &str = "test/builds";

/// Reads the parameters of the request [`BUILDS`].
fn builds_question(mut params: Value) -> serde_json::Result<Question> {
    let TextDocumentIdentifier { uri } = serde_json::from_value(params["textDocument"].take())?;
    let answer = Box::new(|asked: &super::requests::FileBuilds<'_>| {
        let builds = asked.union(|build| {
            let built = &build.built;
            let trees = built.run.iter().flat_map(|run| run.doc().content().trees());
            let nodes = trees.flat_map(|(_, tree)| tree.tree().iter_storage_order());
            let texts: Vec<_> = nodes.map(|node| node.span_content().to_owned()).collect();
            let primary = Path::new(&built.files_read[0].path).file_name().unwrap().to_str();
            let is_error = |problem: &FlmDiagnostic| problem.severity() == Severity::Error;
            let errors = build.reported().outcome.as_ref().map_or(true, |problems| problems.iter().any(is_error));
            vec![json!({"primary": primary, "errors": errors, "texts": texts})]
        }, Value::eq);
        Value::from(builds)
    });
    Ok(Question { address: uri, valid_up_to: None, answer })
}

/// A client of a server that runs on a thread of its own, with a folder for its files.
struct Client {
    connection: Connection,
    /// The real path of the folder, in the form that the address of a file gives ([`path_of`]):
    /// on Windows, `C:\x` and not `\\?\C:\x`.
    folder: PathBuf,
    requests: i32,
    /// The last list of problems received for each file.
    problems: HashMap<PathBuf, PublishDiagnosticsParams>,
}

impl Client {
    /// Starts a server and the session with it, with an empty folder for the test `name`. The
    /// name of the folder has a space and brackets. The brackets stay as they are in the
    /// addresses that the client sends, where the protocol asks for an encoded form. The builds
    /// use the network as `network` says, through `fetcher`.
    fn start(name: &str, network: NetworkUse, fetcher: Arc<dyn Fetcher + Send + Sync>) -> Client {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../target/flm-unit/lsp/{name} [draft]"));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let folder = Url::from_file_path(folder.canonicalize().unwrap()).unwrap().to_file_path().unwrap();

        let args = LspArgs { no_cache: true, ..LspArgs::default() };
        let mut requests = args.requests(crate::shipped_extensions());
        let request = Box::new(move |path| {
            let mut request = requests(path)?;
            request.citations = CitationsHost::new(Some(Arc::clone(&fetcher)), None);
            Ok(request)
        });
        let help = HelpPages::as_plain_text(&Carried { bundled: crate::shipped_extensions(), ..Carried::default() });
        let file_requests = [&[(BUILDS, builds_question as FileRequest)], FILE_REQUESTS].concat().leak();
        let (connection, other_end) = Connection::memory();
        let setup = BuildSetup { request, packages: vec![probe_package()], network };
        std::thread::spawn(move || server::serve(other_end, setup, help, file_requests));

        let mut client = Client { connection, folder, requests: 0, problems: HashMap::new() };
        let capabilities = json!({"textDocument": {
            "publishDiagnostics": {"relatedInformation": true},
            "completion": {"completionItem": {"insertReplaceSupport": true}},
        }});
        let root = client.address("");
        let initialize = client.send("initialize", json!({"capabilities": capabilities, "rootUri": root}));
        client.answer(initialize).response_result.unwrap();
        client.notify("initialized", json!({}));
        client
    }

    /// Writes the file `name` on the disk.
    fn write(&self, name: &str, text: &str) {
        let path = self.folder.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn address(&self, name: &str) -> Value {
        Value::from(Url::from_file_path(self.folder.join(name)).unwrap().as_str())
    }

    fn notify(&self, method: &str, params: Value) {
        self.connection.sender.send(Notification::new(method.to_owned(), params).into()).unwrap();
    }

    fn open(&self, name: &str, language: &str, text: &str) {
        let document = json!({"uri": self.address(name), "languageId": language, "version": 1, "text": text});
        self.notify("textDocument/didOpen", json!({"textDocument": document}));
    }

    fn change(&self, name: &str, text: &str) {
        let document = json!({"uri": self.address(name), "version": 2});
        self.notify("textDocument/didChange", json!({"textDocument": document, "contentChanges": [{"text": text}]}));
    }

    /// Sends the notification that the file `name` was saved (`didSave`) or closed (`didClose`).
    fn tell(&self, method: &str, name: &str) {
        self.notify(&format!("textDocument/{method}"), json!({"textDocument": {"uri": self.address(name)}}));
    }

    /// Sends a request, and returns its number.
    fn send(&mut self, method: &str, params: Value) -> i32 {
        self.requests += 1;
        self.connection.sender.send(Request::new(self.requests.into(), method.to_owned(), params).into()).unwrap();
        self.requests
    }

    /// Waits for the response to the request with the number `id`. The lists of problems that
    /// come before it are recorded.
    fn answer(&mut self, id: i32) -> Response {
        loop {
            match self.connection.receiver.recv_timeout(PATIENCE).unwrap() {
                Message::Response(response) if response.id == RequestId::from(id) => return response,
                Message::Notification(notification) if notification.method == "textDocument/publishDiagnostics" => {
                    let list: PublishDiagnosticsParams = serde_json::from_value(notification.params).unwrap();
                    self.problems.insert(path_of(&list.uri), list);
                }
                _ => {}
            }
        }
    }

    /// Returns the problems that the client shows in the file `name`, once the builds of its
    /// latest text have finished: each as `flm check` writes it, up to its place (`error:
    /// MESSAGE at NAME:LINE:COLUMN`). The files must be in ASCII.
    fn problems(&mut self, name: &str) -> Vec<String> {
        self.builds(name);
        let list = self.problems.get(&self.folder.join(name)).map_or(&[][..], |list| &list.diagnostics);
        let text = |problem: &lsp_types::Diagnostic| {
            let severity = format!("{:?}", problem.severity.unwrap()).to_lowercase();
            let start = problem.range.start;
            format!("{severity}: {} at {name}:{}:{}", problem.message, start.line + 1, start.character + 1)
        };
        list.iter().map(text).collect()
    }

    /// Sends the request [`BUILDS`] about the file `name`.
    fn ask(&mut self, name: &str) -> i32 {
        let address = self.address(name);
        self.send(BUILDS, json!({"textDocument": {"uri": address}}))
    }

    /// Returns the documents of the file `name`, as [`BUILDS`] gives them.
    fn builds(&mut self, name: &str) -> Vec<Value> {
        let id = self.ask(name);
        serde_json::from_value(self.answer(id).response_result.unwrap()).unwrap()
    }

    /// Returns the names of the primary files of the documents of the file `name`.
    fn documents(&mut self, name: &str) -> Vec<String> {
        self.builds(name).iter().map(|build| build["primary"].as_str().unwrap().to_owned()).collect()
    }

    /// Returns the outline of the file `name`, each symbol on a line, indented by its depth:
    /// `NAME (DETAIL) FIRST-LAST`, with the lines of its range counted from 1.
    fn outline(&mut self, name: &str) -> String {
        fn write(symbols: &[DocumentSymbol], indent: &str, text: &mut String) {
            for symbol in symbols {
                let (name, detail) = (&symbol.name, symbol.detail.as_deref().unwrap_or("none"));
                let (first, last) = (symbol.range.start.line + 1, symbol.range.end.line + 1);
                text.push_str(&format!("{indent}{name} ({detail}) {first}-{last}\n"));
                write(symbol.children.as_deref().unwrap_or_default(), &format!("{indent}  "), text);
            }
        }
        let address = self.address(name);
        let id = self.send("textDocument/documentSymbol", json!({"textDocument": {"uri": address}}));
        let symbols: Vec<DocumentSymbol> = serde_json::from_value(self.answer(id).response_result.unwrap()).unwrap();
        let mut text = String::new();
        write(&symbols, "", &mut text);
        text
    }

    /// Returns the parameters of a request about the first occurrence of `at` in `text`, the text of
    /// the file `name`, in ASCII.
    fn at(&self, name: &str, text: &str, at: &str) -> Value {
        let before = &text[..text.find(at).unwrap()];
        let character = before.len() - before.rfind('\n').map_or(0, |end| end + 1);
        let position = Position::new(before.matches('\n').count() as u32, character as u32);
        json!({"textDocument": {"uri": self.address(name)}, "position": position})
    }

    /// Returns the definition of what is at the first occurrence of `at` in the file `name`, then the
    /// references to it, without the definition: each as `NAME:LINE TEXT`, with the text on the first
    /// line of its range. The files are read from the disk, and must be in ASCII.
    fn definition_and_references(&mut self, name: &str, at: &str) -> [Vec<String>; 2] {
        let text = std::fs::read_to_string(self.folder.join(name)).unwrap();
        let mut params = self.at(name, &text, at);
        params["context"] = json!({"includeDeclaration": false});
        ["textDocument/definition", "textDocument/references"].map(|method| {
            let id = self.send(method, params.clone());
            let locations: Vec<Location> = serde_json::from_value(self.answer(id).response_result.unwrap()).unwrap();
            let written = locations.iter().map(|Location { uri, range: Range { start, end } }| {
                let path = path_of(uri);
                let text = std::fs::read_to_string(&path).unwrap();
                let line = text.lines().nth(start.line as usize).unwrap();
                let end = if end.line == start.line { end.character as usize } else { line.len() };
                let name = path.file_name().unwrap().to_str().unwrap();
                format!("{name}:{} {}", start.line + 1, &line[start.character as usize..end])
            });
            written.collect()
        })
    }

    /// Returns the text that the client shows at the first occurrence of `at` in `text`, the text
    /// of the file `name`, in ASCII; `None` when it shows nothing.
    fn hover(&mut self, name: &str, text: &str, at: &str) -> Option<String> {
        let id = self.send("textDocument/hover", self.at(name, text, at));
        let shown: Option<Hover> = serde_json::from_value(self.answer(id).response_result.unwrap()).unwrap();
        shown.map(|shown| match shown.contents {
            HoverContents::Markup(MarkupContent { kind: MarkupKind::PlainText, value }) => value,
            other => panic!("{other:?}"),
        })
    }

    /// Returns what the client can write at the first occurrence of `at` in `text`, the text of the
    /// file `name`, in ASCII.
    fn completions(&mut self, name: &str, text: &str, at: &str) -> CompletionList {
        let id = self.send("textDocument/completion", self.at(name, text, at));
        serde_json::from_value(self.answer(id).response_result.unwrap()).unwrap()
    }

    /// Checks that the file `name` is in one document, with a node whose text begins with
    /// `text`.
    #[track_caller]
    fn assert_built(&mut self, name: &str, text: &str) {
        let builds = self.builds(name);
        let [build] = builds.as_slice() else { panic!("{builds:?}") };
        let texts = build["texts"].as_array().unwrap();
        assert!(texts.iter().any(|node| node.as_str().unwrap().starts_with(text)), "{texts:?}");
    }
}

fn path_of(address: &Uri) -> PathBuf {
    Url::parse(address.as_str()).unwrap().to_file_path().unwrap()
}

/// A network that knows every work. It passes on the address of each request, and waits before
/// it answers until the test sends a message to `held` or drops its sender.
struct Network {
    requested: Sender<String>,
    held: Mutex<Receiver<()>>,
}

impl Network {
    /// Returns the network, the addresses requested from it, and the sender that holds its
    /// answers back.
    fn new() -> (Arc<Network>, Receiver<String>, Sender<()>) {
        let (requested, requests) = channel();
        let (hold, held) = channel();
        (Arc::new(Network { requested, held: Mutex::new(held) }), requests, hold)
    }
}

impl Fetcher for Network {
    fn fetch(&self, request: FetchRequest) -> BoxFuture<'_, Result<FetchResponse, FetchError>> {
        let _ = self.requested.send(request.url);
        let _ = self.held.lock().unwrap().recv();
        let body = br#"{"type": "article-journal", "title": "A title", "DOI": "10.1000/any"}"#.to_vec();
        Box::pin(async move { Ok(FetchResponse { status: 200, headers: Default::default(), body }) })
    }
}

/// Checks that a build reads the text of an open file and not the file on the disk, by
/// whatever path the document names it, that a request sent just after a change is answered
/// for the changed text, and that a closed file is read from the disk, once it is closed under
/// each of its addresses.
#[test]
fn a_request_is_answered_for_the_latest_text_of_an_open_file() {
    let mut client = Client::start("texts", NetworkUse::Never, Network::new().0);
    client.write("main.flm", "\\input{parts/../one.flm}\n");
    client.write("one.flm", "On the disk.\n");
    client.write("parts/other.flm", "Another.\n");

    client.open("main.flm", "flm", "\\input{parts/../one.flm}\n");
    client.assert_built("main.flm", "On the disk.");
    client.open("one.flm", "flm", "Opened.\n");
    client.assert_built("one.flm", "Opened.");
    client.change("one.flm", "Changed.\n");
    client.assert_built("one.flm", "Changed.");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(client.folder.join("one.flm"), client.folder.join("link.flm")).unwrap();
        client.open("link.flm", "flm", "Opened by its link.\n");
        client.assert_built("one.flm", "Opened by its link.");
        client.tell("didClose", "link.flm");
        client.change("one.flm", "Changed again.\n");
        client.assert_built("one.flm", "Changed again.");
    }
    client.tell("didClose", "one.flm");
    client.assert_built("one.flm", "On the disk.");
}

/// Checks which documents exist as files are opened and closed: a file that another document
/// reads has no document of its own, and a document lives while one of its files is open.
#[test]
fn a_document_holds_the_files_it_reads_and_lives_while_one_is_open() {
    let mut client = Client::start("documents", NetworkUse::Never, Network::new().0);
    let main = "First.\n\n\\input{one.flm}\n";
    client.write("main.flm", main);
    client.write("one.flm", "One.\n");
    client.write("works.bib", "");

    client.open("works.bib", "bibtex", "");
    assert!(client.documents("works.bib").is_empty());
    client.open("one.flm", "flm", "One.\n");
    assert_eq!(client.documents("one.flm"), ["one.flm"]);
    client.open("main.flm", "flm", main);
    assert_eq!(client.documents("main.flm"), ["main.flm"]);
    assert_eq!(client.documents("one.flm"), ["main.flm"]);

    // A build that stops at the front matter does not reach the `\input`, and removes no file.
    client.change("main.flm", "---\ntitle: [\n---\nFirst.\n");
    assert_eq!(client.builds("main.flm")[0]["errors"], true);
    assert_eq!(client.documents("one.flm"), ["main.flm"]);
    client.change("main.flm", main);

    // Once the document reads the file no more, the file has a document of its own.
    client.change("main.flm", "First.\n");
    assert_eq!(client.documents("main.flm"), ["main.flm"]);
    assert_eq!(client.documents("one.flm"), ["one.flm"]);
    client.change("main.flm", main);
    assert_eq!(client.documents("main.flm"), ["main.flm"]);

    client.tell("didClose", "main.flm");
    assert_eq!(client.documents("one.flm"), ["main.flm"]);
    client.tell("didClose", "one.flm");
    assert!(client.documents("one.flm").is_empty());
    assert!(client.documents("main.flm").is_empty());
}

/// Checks that a waiting request receives `ContentModified` when the text of its file changes,
/// and `RequestCanceled` when the client cancels it.
#[test]
fn a_waiting_request_is_refused_when_its_text_changes_or_it_is_canceled() {
    let (network, requested, hold) = Network::new();
    let mut client = Client::start("obsolete", NetworkUse::Always, network);
    client.open("main.flm", "flm", "\\cite{doi:10.1000/one}\n");
    // The first build waits for the network until the test lets it go on.
    requested.recv_timeout(PATIENCE).unwrap();

    let refused = |response: Response| response.response_result.unwrap_err().code;
    let obsolete = client.ask("main.flm");
    client.change("main.flm", "Changed.\n");
    assert_eq!(refused(client.answer(obsolete)), ErrorCode::ContentModified as i32);
    let canceled = client.ask("main.flm");
    client.notify("$/cancelRequest", json!({"id": canceled}));
    assert_eq!(refused(client.answer(canceled)), ErrorCode::RequestCanceled as i32);

    drop(hold);
    client.assert_built("main.flm", "Changed.");
}

/// Checks that the builds may use the network while the text of the client is the one on the
/// disk, and may not after an edit, until the file is saved, also when neither the client nor the
/// disk watcher tells that it was.
#[test]
fn a_build_uses_the_network_only_while_the_open_files_are_saved() {
    let (network, requested, _) = Network::new();
    let mut client = Client::start("network", NetworkUse::OnSave, network);
    let (saved, edited) = ("\\cite{doi:10.1000/one}\n", "\\cite{doi:10.1000/one}\\cite{doi:10.1000/two}\n");
    client.write("main.flm", saved);
    client.open("main.flm", "flm", saved);
    assert!(requested.recv_timeout(PATIENCE).unwrap().contains("one"));
    assert_eq!(client.builds("main.flm")[0]["errors"], false);
    while requested.try_recv().is_ok() {}

    client.change("main.flm", edited);
    assert_eq!(client.builds("main.flm")[0]["errors"], true);
    assert!(requested.try_recv().is_err());

    client.write("main.flm", edited);
    client.tell("didSave", "main.flm");
    assert!(requested.recv_timeout(PATIENCE).unwrap().contains("two"));

    let main = "\\input{one.flm}\n";
    client.write("main.flm", main);
    client.write("one.flm", "One.\n");
    client.change("main.flm", main);
    assert_eq!(client.builds("main.flm")[0]["errors"], false);
    client.open("one.flm", "flm", "One.\n");
    let edited = "\\cite{doi:10.1000/three}\n";
    client.change("one.flm", edited);
    assert_eq!(client.builds("one.flm")[0]["errors"], true);
    // While the build stops at the front matter, the watch loop does not watch the included file.
    client.change("main.flm", "---\ntitle: [\n---\n");
    assert_eq!(client.builds("main.flm")[0]["errors"], true);
    client.write("one.flm", edited);
    client.change("main.flm", main);
    while !requested.recv_timeout(PATIENCE).unwrap().contains("three") {}
}

/// Checks that the problems which the client shows are those that `flm check` reports for the
/// same texts, each in its file: in the body, in an included file, in a text of the front
/// matter, and with no place in a file, which is shown at the start of the primary file.
#[test]
fn the_problems_are_those_of_flm_check() {
    let mut client = Client::start("check", NetworkUse::Never, Network::new().0);
    let main = r"---
title: 'A \typo'
flm:
  features:
    userdefs:
      macros:
        twice: {args: '{', content: '#1 and \unknown'}
---
\one and \one. \emph{In \two} \twice{x} \ref{sec:nowhere} \ref{bad}

\input{one.flm}
";
    client.write("main.flm", main);
    client.write("one.flm", "One \\ref{none}.\n\n\\textbf{Bold \\three}\n");

    let args = LspArgs { no_cache: true, ..LspArgs::default() }.build_args(client.folder.join("main.flm"));
    let request = args.request(crate::shipped_extensions()).unwrap();
    let (built, _) = crate::prepare_and_build(&args, request, &[]).unwrap();
    let texts = built.diagnostics.iter().map(|problem| {
        let text = report::diagnostic(problem);
        let mut lines = text.lines();
        let message = lines.next().unwrap();
        let place = lines.next().and_then(|line| line.strip_prefix("  at ")).map(str::to_owned);
        let place = place.unwrap_or_else(|| String::from("main.flm:1:1"));
        format!("{message} at {}", place.rsplit('/').next().unwrap())
    });
    let mut expected: Vec<_> = texts.collect();
    assert!(expected.iter().any(|text| text.ends_with("at main.flm:1:1")), "{expected:?}");

    client.open("main.flm", "flm", main);
    let mut shown = client.problems("main.flm");
    shown.extend(client.problems("one.flm"));
    expected.sort();
    shown.sort();
    assert_eq!(shown, expected);
}

/// Checks that a problem in an included file is shown in that file, with the version of its text
/// when it is open and with the places through which the document reaches it, and that a file
/// which leaves a document, or whose document ends, has its problems cleared.
#[test]
fn a_problem_is_shown_in_its_file_until_the_file_leaves_the_document() {
    let mut client = Client::start("files", NetworkUse::Never, Network::new().0);
    let main = "First.\n\n\\input{one.flm}\n";
    client.write("main.flm", main);
    client.write("one.flm", "On the disk \\typo.\n");
    let one = client.folder.join("one.flm");

    client.open("main.flm", "flm", main);
    assert!(client.problems("main.flm").is_empty());
    assert_eq!(client.problems("one.flm").len(), 1);
    let list = &client.problems[&one];
    assert_eq!(list.version, None);
    let problem = &list.diagnostics[0];
    assert_eq!((problem.source.as_deref(), problem.code.is_some()), (Some("flm"), true));
    assert_eq!(problem.range.end.character, 17);
    let related = problem.related_information.as_ref().unwrap();
    let in_main = related.iter().find(|place| path_of(&place.location.uri) == client.folder.join("main.flm"));
    assert_eq!(in_main.unwrap().location.range.start.line, 2);

    client.change("main.flm", "First.\n");
    assert!(client.problems("main.flm").is_empty());
    assert!(client.problems[&one].diagnostics.is_empty());

    client.change("main.flm", main);
    client.open("one.flm", "flm", "Opened.\n\n\\typo\n");
    assert!(client.problems("one.flm")[0].ends_with("at one.flm:3:1"));
    assert_eq!(client.problems[&one].version, Some(1));
    client.change("one.flm", "\\typo\n");
    assert!(client.problems("one.flm")[0].ends_with("at one.flm:1:1"));
    assert_eq!(client.problems[&one].version, Some(2));

    client.tell("didClose", "main.flm");
    client.tell("didClose", "one.flm");
    assert!(client.problems("one.flm").is_empty());
}

/// Checks that a problem which stops the build in the front matter is shown from its place to
/// the end of the line.
#[test]
fn a_problem_in_the_front_matter_is_shown_to_the_end_of_its_line() {
    let mut client = Client::start("front-matter", NetworkUse::Never, Network::new().0);
    let main = "---\nflm:\n  nokey: some value\n---\nText.\n";
    client.open("main.flm", "flm", main);
    let problems = client.problems("main.flm");
    let [problem] = problems.as_slice() else { panic!("{problems:?}") };
    assert!(problem.starts_with("error: ") && problem.contains("at main.flm:3:"), "{problem}");
    let list = &client.problems[&client.folder.join("main.flm")];
    let range = list.diagnostics[0].range;
    assert!(range.start.character >= 2, "{range:?}");
    assert_eq!((range.end.line, range.end.character), (2, 19));
}

/// Checks the outline of two files of one document: each has its own headings, with the labels
/// defined under them. A label of a heading is not listed, and one before the first heading is at
/// the top level.
#[test]
fn the_outline_lists_the_headings_and_the_labels_of_one_file() {
    let mut client = Client::start("outline", NetworkUse::Never, Network::new().0);
    let main = r"---
title: Two files
---
\begin{theorem}
\label{thm:first}
One.
\end{theorem}

\section{Start}\label{sec:start}

\subsection{Inner}

\begin{equation}
\label{eq:one} a = b
\end{equation}

\input{one.flm}

\section{End}
";
    let one = "Text.\n\n\\subsection{Included}\n\n\\begin{theorem}\n\\label{thm:big}\nTwo.\n\\end{theorem}\n";
    client.write("one.flm", one);
    client.open("main.flm", "flm", main);
    let expected = [
        "thm:first (Theorem 1) 4-7",
        "Start (none) 9-19",
        "  Inner (none) 11-19",
        "    eq:one (Eq. (1)) 13-15",
        "End (none) 19-20\n",
    ];
    assert_eq!(client.outline("main.flm"), expected.join("\n"));
    assert_eq!(client.outline("one.flm"), "Included (none) 3-9\n  thm:big (Theorem 2) 5-8\n");
}

/// Checks what is shown on the name of a command, on its backslash, on the name of a field, on a
/// key, on each label of a reference, in the text of a link, and on a term; and nothing in the text.
#[test]
fn the_hover_shows_a_page_a_documentation_or_what_is_referred_to() {
    let mut client = Client::start("hover", NetworkUse::Never, Network::new().0);
    let text = r"---
title: Hover
---
\begin{theorem}
\label{thm:big} Words.
\end{theorem}
\section[numbered=false]{Alone}\label{sec:alone}

See~\ref{thm:big,sec:alone,sec:none} and \hyperref[thm:big]{here}.

\begin{defterm}{entropy}
Text.
\end{defterm}
About \term{entropy}.
";
    client.open("main.flm", "flm", text);
    let mut hover = |at: &str| client.hover("main.flm", text, at);

    let page = hover("ef{thm").unwrap();
    assert!(page.contains("\\ref[options]{target}\n"), "{page}");
    assert_eq!(hover("\\ref{").as_ref(), Some(&page));
    // The documentation of a declaration is one line of plain text.
    let is_documentation = |text: Option<String>| text.is_some_and(|text| !text.contains(['\n', '`']));
    assert!(is_documentation(hover("umbered=")));
    assert!(is_documentation(hover("bel{sec")));
    assert!(is_documentation(hover("ec:alone}")));
    // A label that is not defined.
    assert!(is_documentation(hover("ec:none")));

    assert_eq!(hover("hm:big,").as_deref(), Some("Theorem 1"));
    assert_eq!(hover("ec:alone,").as_deref(), Some("Alone"));
    assert_eq!(hover("hm:big]").as_deref(), Some("Theorem 1"));
    assert_eq!(hover("ere}").as_deref(), Some("Theorem 1"));
    assert_eq!(hover("ntropy}.").as_deref(), Some("entropy"));
    assert_eq!(hover("ords"), None);
    assert_eq!(hover("lone}\\label"), None);
}

/// Checks where the labels and the terms of a document are defined, and what refers to them: from each
/// label of a list, from a reference to the second line of an equation, from a term, and from a term
/// and a label where they are defined, in another file. The label can be given in the front matter of
/// that file, and can have moved by a change just before the request.
#[test]
fn the_definition_and_the_references_of_a_label_and_of_a_term() {
    let mut client = Client::start("references", NetworkUse::Never, Network::new().0);
    let main = r"---
title: Two files
---
\section{Start}\label{sec:start}

See \ref{sec:start,thm:big}.

\begin{align}
a &= b \label{eq:one} \\
c &= d \label{eq:two}
\end{align}
By \eqref{eq:two} and \eqref{eq:one}, and \ref{sec:two}.

\input{one.flm}
\input{two.flm}
";
    let one = r"\begin{theorem}\label{thm:big}
Two.
\end{theorem}
\begin{defterm}{entropy}
Text.
\end{defterm}
About \term{entropy} and \hyperref[thm:big]{the theorem}, not \ref{thm:none}.
";
    let two = r"---
flm:
  input_as: {heading: section, label: 'sec:two'}
title: Two   # the title of this part, with a comment behind it
---
Three.
";
    client.write("one.flm", one);
    client.write("two.flm", two);
    client.write("main.flm", main);
    client.open("main.flm", "flm", main);

    let start = client.definition_and_references("main.flm", "ec:start,");
    assert_eq!(start, [vec!["main.flm:4 sec:start"], vec!["main.flm:6 sec:start"]]);
    let theorem = [vec!["one.flm:1 thm:big"], vec!["main.flm:6 thm:big", "one.flm:7 thm:big"]];
    assert_eq!(client.definition_and_references("main.flm", "hm:big}"), theorem);
    assert_eq!(client.definition_and_references("one.flm", "hm:big}"), theorem);
    let line = client.definition_and_references("main.flm", "q:two} and");
    assert_eq!(line, [vec!["main.flm:10 eq:two"], vec!["main.flm:12 eq:two"]]);
    let term = client.definition_and_references("one.flm", "ntropy} and");
    assert_eq!(term, [vec!["one.flm:4 \\begin{defterm}{entropy}"], vec!["one.flm:7 \\term{entropy}"]]);
    assert_eq!(client.definition_and_references("one.flm", "ntropy}\n"), term);
    assert_eq!(client.definition_and_references("one.flm", "hm:none"), [vec![""; 0], vec![]]);
    let front_matter = client.definition_and_references("main.flm", "ec:two}");
    assert_eq!(front_matter, [vec!["two.flm:1 ---"], vec!["main.flm:12 sec:two"]]);

    client.open("one.flm", "flm", one);
    let moved = format!("First.\n\n{one}");
    client.write("one.flm", &moved);
    client.change("one.flm", &moved);
    let theorem = [vec!["one.flm:3 thm:big"], vec!["main.flm:6 thm:big", "one.flm:9 thm:big"]];
    assert_eq!(client.definition_and_references("main.flm", "hm:big}"), theorem);
}

/// Checks what can be written in the name of a command and of an environment, with commands that
/// exist only in text or only in mathematics, and in a key, in a list and in the plain form of the
/// argument, on one line and on several, where the keys of the other entries are left out. Each
/// candidate has a documentation, and replaces the text before the cursor or all of it.
#[test]
fn the_completions_are_the_names_and_the_keys_that_can_be_written() {
    let mut client = Client::start("completion", NetworkUse::Never, Network::new().0);
    let text = r"---
title: Completion
---
\section{One} \emp and \(\alp x\).

\begin{enumerate}[la]
\item One.
\end{enumerate}
\begin{enumerate}[label=x, re=y]
\item One.
\end{enumerate}
\begin{enumerate}[
  la
]
\item One.
\end{enumerate}
\begin{enu}
\end{enu}
";
    client.open("main.flm", "flm", text);

    // The lines after an insertion and after a replacement of the candidate `name`, for the
    // cursor at `at`.
    let mut accepted = |at: &str, name: &str| {
        let items = client.completions("main.flm", text, at).items;
        let item = items.iter().find(|item| item.label == name)?;
        assert!(matches!(&item.documentation, Some(Documentation::String(docs)) if !docs.is_empty()), "{item:?}");
        let Some(CompletionTextEdit::InsertAndReplace(edit)) = &item.text_edit else { panic!("{item:?}") };
        Some([edit.insert, edit.replace].map(|Range { start, end }| {
            assert_eq!(start.line, end.line);
            let line = text.lines().nth(start.line as usize).unwrap();
            format!("{}{}{}", &line[..start.character as usize], edit.new_text, &line[end.character as usize..])
        }))
    };
    let both = |line: &str| Some([line.to_owned(), line.to_owned()]);

    assert_eq!(accepted(" and", "emph"), both(r"\section{One} \emph and \(\alp x\)."));
    let [inserted, replaced] = accepted("tion{One}", "emph").unwrap();
    assert!(inserted.starts_with(r"\emphtion{One}") && replaced.starts_with(r"\emph{One}"), "{inserted} {replaced}");
    assert_eq!(accepted(" and", "alpha"), None);
    assert_eq!(accepted(" and", "enumerate"), None);
    assert_eq!(accepted(r" x\)", "alpha"), both(r"\section{One} \emp and \(\alpha x\)."));
    assert_eq!(accepted(r" x\)", "emph"), None);
    assert_eq!(accepted("}\n\\end{enu}", "enumerate"), both(r"\begin{enumerate}"));
    assert_eq!(accepted("}\n\\end{enu}", "emph"), None);

    assert_eq!(accepted("]\n", "label"), both(r"\begin{enumerate}[label]"));
    assert_eq!(accepted("\n]\n", "label"), both("  label"));
    assert_eq!(accepted("=y", "ref"), both(r"\begin{enumerate}[label=x, ref=y]"));
    assert_eq!(accepted("=y", "label"), None);
    assert_eq!(accepted("ne}", "emph"), None);
}

/// Checks the values that can be written in an argument of each role that has its own values, those of a
/// folder with more files than a list holds included, and in the arguments of roles without an entry in
/// the table: that of a standard command, and one that only the package of the tests declares, in an
/// item and in the value of a key.
#[test]
fn the_completions_of_a_value_are_those_of_its_role() {
    let mut client = Client::start("values", NetworkUse::Never, Network::new().0);
    let main = r"---
title: Values
flm:
  use: [probe]
  features:
    graphics-files: {search_path: [figures, .]}
---
\section{Start}\label{sec:start}
\begin{theorem}\label{thm:big}
Words.
\end{theorem}
\begin{defterm}{entropy}\aliasterm{thermal %% a comment
  disorder}\label{topic:heat}
Text.
\end{defterm}

See \ref{sec:start,s}, \ref{thm:none}, \term[entropy]{a} and \term[chaos]{b}.
\section{End}\label{n}
\begin{defterm}{ent}
Text.
\end{defterm}

\begin{figure}
\includegraphics{pl} \includegraphics{sub/x} \includegraphics{./many/f500}
\end{figure}
\input{parts/one.flm} \input{parts/on}

\cite{doi:10.1000/one,arxiv:2101.00001} and \cite{doi:} and \cite{doi:10.1000/one}.
\href{https://example.org/a}{a} \href{ht}{b}
\probe[near=some]{thing, other} \probe[near=x]{y}
";
    client.write("main.flm", main);
    client.write("parts/one.flm", "\\input{../fig} \\ref{thm:elsewhere}\n");
    client.write("figures/plot.png", "");
    client.write("figures/sub/deep.png", "");
    (0..501).for_each(|number| client.write(&format!("many/f{number:03}.png"), ""));
    client.open("main.flm", "flm", main);

    // The candidates at the first occurrence of `at`: each with its detail, when it has one.
    let mut values = |name: &str, text: &str, at: &str| {
        let list = client.completions(name, text, at);
        assert!(!list.is_incomplete, "{at}");
        let written = list.items.into_iter().map(|item| match item.detail {
            Some(detail) => format!("{} ({detail})", item.label),
            None => item.label,
        });
        written.collect::<Vec<_>>()
    };
    let labels = ["sec:start (Start)", "thm:big (Theorem 1)", "topic:heat (entropy)"];
    assert_eq!(values("main.flm", main, "}, \\ref{thm:none"), labels);
    // `s` is no label, and `chaos` is a term.
    assert_eq!(values("main.flm", main, "}\n\\begin{defterm}{ent}"), ["thm:none", "thm:elsewhere"]);
    let terms = ["entropy", "thermal disorder", "ent"];
    assert_eq!(values("main.flm", main, "]{b}"), terms);
    assert_eq!(values("main.flm", main, "}\nText.\n\\end{defterm}\n\n\\begin{fig"), [""; 0]);

    // The setting names the folder `figures` first, then the folder of the file.
    let images = ["plot.png", "sub/", "figures/", "main.flm", "many/", "parts/"];
    assert_eq!(values("main.flm", main, "} \\includegraphics{sub"), images);
    assert_eq!(values("main.flm", main, "x} \\include"), ["sub/deep.png"]);
    assert_eq!(values("main.flm", main, "}\n\n\\cite"), ["parts/one.flm"]);
    let one = "\\input{../fig} \\ref{thm:elsewhere}\n";
    let beside = ["../figures/", "../main.flm", "../many/", "../parts/"];
    assert_eq!(values("parts/one.flm", one, "} \\ref"), beside);

    let cited = ["doi:10.1000/one", "arxiv:2101.00001"];
    assert_eq!(values("main.flm", main, "} and \\cite{doi:10"), cited);
    assert_eq!(values("main.flm", main, "}{b}\n"), ["https://example.org/a"]);
    assert_eq!(values("main.flm", main, "]{y}"), ["some", "thing", "other", "y"]);

    let many = client.completions("main.flm", main, "}\n\\end{figure}");
    assert!(many.is_incomplete && many.items.len() == 500, "{}", many.items.len());
    assert_eq!(many.items[0].label, "./many/f500.png");

    // In a file that a document includes twice, the value at the cursor is in both inclusions.
    let twice = "\\input{cited.flm} \\input{cited.flm}\n";
    let cited = "\\cite{doi:1} \\cite{doi:10.1000/two}\n";
    client.write("twice.flm", twice);
    client.write("cited.flm", cited);
    client.open("twice.flm", "flm", twice);
    client.assert_built("twice.flm", "doi:1");
    let labels = client.completions("cited.flm", cited, "} \\cite").items.into_iter().map(|item| item.label);
    assert_eq!(labels.collect::<Vec<_>>(), ["doi:10.1000/two"]);
}

/// Checks the completions in an argument whose closing delimiter is missing: they include what is
/// defined below the cursor, and replace the text up to the cursor. The argument can be followed by the
/// end of an environment, and be in mathematics that is not closed either. In an argument that is closed,
/// inside a construct that is not, nothing changes.
#[test]
fn the_completions_in_an_unclosed_argument_include_what_is_defined_below() {
    let mut client = Client::start("unclosed", NetworkUse::Never, Network::new().0);
    let below = "\n\\section{B}\\label{sec:b}\n\n\\begin{defterm}{entropy}\nText.\n\\end{defterm}\n";
    // The cursor is at `|`. The end of the text that a replacement leaves on the line comes last.
    let cases = [
        ("\\ref{s| for details.", "s", " for details."),
        ("\\ref{|", "", ""),
        ("\\begin{enumerate}\n\\item See \\ref{sec:|\n\\end{enumerate}\n", "sec:", ""),
        ("\\(x + \\text{\\ref{sec:|", "sec:", ""),
        ("\\begin{enumerate}\n\\item See \\ref{sec:|}\n", "sec:", "}"),
        ("\\emph{See \\ref{sec:|} there", "sec:", "} there"),
    ];
    for (index, (written, before, after)) in cases.into_iter().enumerate() {
        let name = format!("main{index}.flm");
        let text = format!("\\section{{A}}\\label{{sec:a}}\n\n{written}\n{below}");
        let (start, end) = text.split_once('|').unwrap();
        let text = format!("{start}{end}");
        client.open(&name, "flm", &text);
        let line = start.lines().last().unwrap();
        let position = Position::new(start.matches('\n').count() as u32, line.len() as u32);
        let params = json!({"textDocument": {"uri": client.address(&name)}, "position": position});
        let id = client.send("textDocument/completion", params);
        let list: CompletionList = serde_json::from_value(client.answer(id).response_result.unwrap()).unwrap();
        let labels: Vec<_> = list.items.iter().map(|item| item.label.as_str()).collect();
        assert_eq!(labels, ["sec:a", "sec:b"], "{written}");
        let Some(CompletionTextEdit::InsertAndReplace(edit)) = &list.items[1].text_edit else { panic!() };
        let written_line = text.lines().nth(position.line as usize).unwrap();
        let columns = |range: Range| (range.start.character as usize, range.end.character as usize);
        let ((from, to), (_, replaced_to)) = (columns(edit.insert), columns(edit.replace));
        assert_eq!((&written_line[from..to], &written_line[replaced_to..]), (before, after), "{written}");
    }

    // The problems are those of the text as it is.
    let problems = client.problems("main1.flm");
    assert!(problems[0].contains("Missing closing delimiter"), "{problems:?}");

    // The other delimiters, and a key.
    let text = format!("\\term[en{below}");
    client.open("term.flm", "flm", &text);
    let labels = client.completions("term.flm", &text, "\n").items.into_iter().map(|item| item.label);
    assert_eq!(labels.collect::<Vec<_>>(), ["entropy"]);
    let text = "\\begin{enumerate}[la\n\\item One.\n\\end{enumerate}\n";
    client.open("key.flm", "flm", text);
    let keys = client.completions("key.flm", text, "\n\\item").items;
    assert!(keys.iter().any(|item| item.label == "label"), "{keys:?}");

    // The name of an environment.
    let text = "\\begin{enumerate}\n\\item \\begin{enu\n\\end{enumerate}\n\nText \\emph{x}.\n";
    client.open("name.flm", "flm", text);
    let list = client.completions("name.flm", text, "\n\\end");
    let names: Vec<_> = list.items.iter().map(|item| item.label.as_str()).collect();
    assert!(names.contains(&"enumerate") && !names.contains(&"emph"), "{names:?}");
    let Some(CompletionTextEdit::InsertAndReplace(edit)) = &list.items[0].text_edit else { panic!() };
    assert_eq!(edit.replace, Range::new(Position::new(1, 13), Position::new(1, 16)));
}

/// Checks the answers for a document whose front matter has an error. A document that never had a valid
/// front matter is built with an empty one, and any other with its last valid one, whose packages stay
/// known. The positions are those in the text as it is, and so are the problems.
#[test]
fn a_document_with_an_invalid_front_matter_is_answered_from_another_build() {
    let mut client = Client::start("stand-in", NetworkUse::Never, Network::new().0);
    let content = "\\section{A}\\label{sec:a}\n\nSee \\ref{s} and \\pro.\n\n\\section{B}\\label{sec:b}\n";
    let with = |front_matter: &str| format!("---\n{front_matter}\n---\n{content}");
    let names = |list: CompletionList| list.items.into_iter().map(|item| item.label).collect::<Vec<_>>();

    // Without a valid front matter before.
    let missing = with("title: X\nflm:\n  use: [probe, nosuch]");
    client.open("main.flm", "flm", &missing);
    let list = client.completions("main.flm", &missing, "} and");
    let Some(CompletionTextEdit::InsertAndReplace(edit)) = &list.items[0].text_edit else { panic!() };
    assert_eq!(edit.insert, Range::new(Position::new(7, 9), Position::new(7, 10)));
    assert_eq!(names(list), ["sec:a", "sec:b"]);
    assert!(!names(client.completions("main.flm", &missing, ".\n")).contains(&String::from("probe")));
    assert_eq!(client.outline("main.flm"), "A (none) 6-10\nB (none) 10-11\n");
    let problems = client.problems("main.flm");
    let [problem] = problems.as_slice() else { panic!("{problems:?}") };
    assert!(problem.contains("nosuch") && problem.contains(" at main.flm:4:"), "{problem}");

    // With one, of another length.
    let valid = with("flm: {use: [probe]}");
    client.change("main.flm", &valid);
    assert!(names(client.completions("main.flm", &valid, ".\n")).contains(&String::from("probe")));
    for front_matter in ["flm: {use: [probe}\ntitle: X", "title: X\nflm:\n  use: [probe]\n  foo: 1"] {
        let broken = with(front_matter);
        client.change("main.flm", &broken);
        assert!(names(client.completions("main.flm", &broken, ".\n")).contains(&String::from("probe")));
        assert_eq!(names(client.completions("main.flm", &broken, "} and")), ["sec:a", "sec:b"]);
        assert_eq!(client.problems("main.flm").len(), 1);
        // An argument that is not closed either.
        let unclosed = broken.replace("\\ref{s}", "\\ref{s");
        client.change("main.flm", &unclosed);
        assert_eq!(names(client.completions("main.flm", &unclosed, " and")), ["sec:a", "sec:b"]);
    }

    // Without its closing line, the content is unknown.
    let open = format!("---\ntitle: X\n{content}");
    client.change("main.flm", &open);
    assert_eq!(names(client.completions("main.flm", &open, "} and")), [""; 0]);
    assert_eq!(client.problems("main.flm").len(), 1);
}

/// Checks that a completion that waits is answered when the text after its position changes, with the
/// ranges of the text for which it was sent, and refused when the text before changes.
#[test]
fn a_waiting_completion_is_answered_after_the_author_types_on() {
    let (network, requested, hold) = Network::new();
    let mut client = Client::start("typing", NetworkUse::Always, network);
    let text = |typed: &str| format!("\\cite{{doi:10.1000/one}}\n\n\\section{{A}}\\label{{sec:a}}\n\nSee \\ref{{{typed}}}.\n");
    let asked = text("");
    client.open("main.flm", "flm", &asked);
    // The first build waits for the network until the test lets it go on.
    requested.recv_timeout(PATIENCE).unwrap();
    let kept = client.send("textDocument/completion", client.at("main.flm", &asked, "}.\n"));
    client.change("main.flm", &text("se"));
    let refused = client.send("textDocument/completion", client.at("main.flm", &text("se"), "}.\n"));
    client.change("main.flm", &text("e"));
    let code = client.answer(refused).response_result.unwrap_err().code;
    assert_eq!(code, ErrorCode::ContentModified as i32);
    drop(hold);

    let list: CompletionList = serde_json::from_value(client.answer(kept).response_result.unwrap()).unwrap();
    let [item] = list.items.as_slice() else { panic!("{:?}", list.items) };
    assert_eq!(item.label, "sec:a");
    let Some(CompletionTextEdit::InsertAndReplace(edit)) = &item.text_edit else { panic!("{item:?}") };
    let cursor = Position::new(4, 9);
    assert_eq!((edit.insert, edit.replace), (Range::new(cursor, cursor), Range::new(cursor, cursor)));
}
