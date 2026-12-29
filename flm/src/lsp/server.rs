//! This module contains the state of the language server, and handles the messages of the
//! client.
//!
//! The function [`serve`] runs on one thread, the *main thread*. This thread owns the state of
//! the server ([`Server`]) and computes all the answers. It receives every message as an
//! [`Incoming`] value through a single channel. The messages of the client are forwarded into
//! the channel by a separate thread ([`forward`]), and the events of the documents are sent by
//! the threads of their watch loops ([`documents`](super::documents)).
//!
//! After each message, the server first sends the problems of the builds that have finished
//! ([`problems`](super::problems)). It then answers the requests that waited for these builds
//! ([`requests`](super::requests)).

use std::ops::ControlFlow;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};

use lsp_server::{Connection, ErrorCode, Message, Notification, Request, RequestId, Response};
use lsp_types::notification::{
    Cancel, DidChangeTextDocument, DidCloseTextDocument, DidOpenTextDocument, DidSaveTextDocument, Exit,
    Notification as _, PublishDiagnostics,
};
use lsp_types::request::{Initialize, Request as _, Shutdown};
use lsp_types::{
    CancelParams, ClientCapabilities, CompletionOptions, DidChangeTextDocumentParams, DidCloseTextDocumentParams,
    DidOpenTextDocumentParams, DidSaveTextDocumentParams, InitializeResult, NumberOrString, OneOf, ServerCapabilities,
    ServerInfo, TextDocumentSyncKind, TextDocumentSyncOptions, TextDocumentSyncSaveOptions,
};
use serde_json::Value;

use super::completion::TRIGGER_CHARACTERS;
use super::documents::{BuildSetup, DocumentEvent, Documents};
use super::positions::PositionEncoding;
use super::problems::PublishedProblems;
use super::requests::{FileRequest, FileRequests, WaitingRequests};
use super::texts::{RealPath, path_of_address, valid_address};
use crate::reporter;
use crate::services::HelpPages;

/// What the main thread receives through its channel.
enum Incoming {
    /// A message of the client.
    Client(Message),
    /// An event of the watch loop of a document.
    Document(DocumentEvent),
    /// The connection has ended: the client left, or the connection failed.
    Disconnected,
}

/// Serves the client of `connection` on the current thread, until the client sends the
/// notification `exit` or the connection ends. The documents are built with `setup`, `help`
/// gives the pages of `flm info` about their commands, and `file_requests` are the requests
/// about a file that the server answers. Returns whether the client had sent the request
/// `shutdown` and then sent `exit`, as the protocol asks of a client that ends the server.
pub(super) fn serve(
    connection: Connection,
    setup: BuildSetup,
    help: HelpPages,
    file_requests: FileRequests,
) -> bool {
    let Connection { sender, receiver } = connection;
    let (incoming, inbox) = channel();
    let events = {
        let incoming = incoming.clone();
        // The main thread has ended when an event cannot be sent; the watch loop ends too.
        Arc::new(move |event| drop(incoming.send(Incoming::Document(event))))
    };
    std::thread::spawn(move || forward(receiver, &incoming));
    let mut server = Server {
        // A message that cannot be sent is dropped: the client has closed its end, and the end
        // of the connection follows on the channel.
        client: Box::new(move |message| drop(sender.send(message))),
        phase: Phase::Starting,
        encoding: PositionEncoding::default(),
        insert_replace: false,
        documents: Documents::new(setup, events),
        help,
        file_requests,
        waiting: WaitingRequests::default(),
        problems: PublishedProblems::default(),
    };
    for message in inbox {
        match message {
            Incoming::Client(Message::Request(request)) => server.request(request),
            Incoming::Client(Message::Notification(notification)) => {
                if let ControlFlow::Break(shut_down) = server.notification(notification) {
                    return shut_down;
                }
            }
            // The server sends no request, so it waits for no response.
            Incoming::Client(Message::Response(_)) => {}
            Incoming::Document(event) => server.documents.happened(event),
            Incoming::Disconnected => break,
        }
        server.publish_problems();
        let Server { documents, encoding, insert_replace, help, waiting, .. } = &mut server;
        let answered = waiting.answered(documents, *encoding, *insert_replace, help);
        server.answer_all(answered);
    }
    false
}

/// Forwards each message of the client from `messages` into the channel of the main thread,
/// then the end of the connection. Returns early when the main thread has ended.
fn forward(messages: impl IntoIterator<Item = Message>, incoming: &Sender<Incoming>) {
    for message in messages {
        if incoming.send(Incoming::Client(message)).is_err() {
            return;
        }
    }
    let _ = incoming.send(Incoming::Disconnected);
}

/// Where the session with the client is, from its first message to its last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// The client has not sent the request `initialize`.
    Starting,
    /// The server has answered `initialize`, and answers every other request.
    Running,
    /// The server has answered `shutdown`, and waits for `exit`.
    ShutDown,
}

/// The state of the server, which the main thread owns.
struct Server {
    /// Sends a message to the client.
    client: Box<dyn Fn(Message)>,
    /// Where the session with the client is.
    phase: Phase,
    /// How the positions exchanged with the client are counted, agreed on in `initialize`.
    encoding: PositionEncoding,
    /// Whether the client accepts two ranges for the text that a completion replaces.
    insert_replace: bool,
    /// The documents, with the texts of the open files.
    documents: Documents,
    /// The pages of `flm info` about the commands of the documents.
    help: HelpPages,
    /// The requests about a file that the server answers.
    file_requests: FileRequests,
    /// The requests about a file that wait for the builds of its documents.
    waiting: WaitingRequests,
    /// The problems that the client shows.
    problems: PublishedProblems,
}

impl Server {
    /// Handles the request `request`. The first request must be `initialize`, which may be sent
    /// only once, and no request may follow `shutdown`. A request that breaks these rules, or
    /// whose method is unknown, is answered with the corresponding error of the protocol. A
    /// request about a file is answered once the builds of its documents have finished
    /// ([`requests`](super::requests)).
    fn request(&mut self, request: Request) {
        let Request { id, method, mut params } = request;
        match (self.phase, method.as_str()) {
            (Phase::Starting, Initialize::METHOD) => {
                // The other parameters are not used. They are not read, because the addresses of
                // the folders among them can be ones that the types of the protocol refuse
                // ([`valid_address`]).
                let capabilities = params.get_mut("capabilities").map(Value::take).unwrap_or_default();
                match serde_json::from_value::<ClientCapabilities>(capabilities) {
                    Ok(client) => {
                        self.phase = Phase::Running;
                        self.encoding = PositionEncoding::offered_by(&client);
                        self.insert_replace = accepts_two_ranges(&client);
                        self.problems = PublishedProblems::new(&client);
                        self.answer(Response::new_ok(id, initialized(self.encoding)));
                    }
                    Err(error) => self.refuse_parameters(id, &method, &error),
                }
            }
            (Phase::Starting, _) => {
                let message = format!("Request ‘{method}’ may not be sent before ‘{}’", Initialize::METHOD);
                self.refuse(id, ErrorCode::ServerNotInitialized, message);
            }
            (Phase::Running, Shutdown::METHOD) => {
                self.phase = Phase::ShutDown;
                self.documents.end();
                let refused = self.waiting.end();
                self.answer_all(refused);
                self.answer(Response::new_ok(id, ()));
            }
            (Phase::Running, Initialize::METHOD) => {
                self.refuse(id, ErrorCode::InvalidRequest, format!("Request ‘{method}’ may not be sent twice"));
            }
            (Phase::Running, _) => match self.file_requests.iter().find(|(name, _)| *name == method) {
                Some((_, read)) => self.file_request(id, &method, *read, params),
                None => self.refuse(id, ErrorCode::MethodNotFound, format!("Unknown request ‘{method}’")),
            },
            (Phase::ShutDown, _) => {
                let message = format!("Request ‘{method}’ may not be sent after ‘{}’", Shutdown::METHOD);
                self.refuse(id, ErrorCode::InvalidRequest, message);
            }
        }
    }

    /// Adds the request `id` with the method `method` to the requests that wait for the builds
    /// of their file. The function `read` parses the parameters `params`. If the address in the
    /// parameters is not that of a file on this system, the request is answered at once with
    /// the empty result.
    fn file_request(&mut self, id: RequestId, method: &str, read: FileRequest, mut params: Value) {
        encode_address(&mut params);
        match read(params) {
            Ok(question) => match RealPath::of_address(&question.address) {
                Some(file) => self.waiting.add(id, file, question, &self.documents, self.encoding),
                None => self.answer(Response::new_ok(id, Value::Null)),
            },
            Err(error) => self.refuse_parameters(id, method, &error),
        }
    }

    /// Handles the notification `notification`.
    ///
    /// The notification `exit` ends the server: the function returns [`ControlFlow::Break`],
    /// which contains whether the client had sent the request `shutdown` before. As the protocol
    /// requires, every other notification is ignored before `initialize` and after `shutdown`,
    /// and an unknown notification is always ignored.
    ///
    /// A notification has no answer. If its parameters are not valid, the error is therefore
    /// reported on standard error.
    fn notification(&mut self, notification: Notification) -> ControlFlow<bool> {
        if notification.method == Exit::METHOD {
            return ControlFlow::Break(self.phase == Phase::ShutDown);
        }
        if self.phase == Phase::Running {
            let Notification { method, params } = notification;
            if let Err(error) = self.known_notification(&method, params) {
                reporter().error(&format!("Failed to read the notification ‘{method}’ of the client: {error}"));
            }
        }
        ControlFlow::Continue(())
    }

    /// Handles the notification `method` with the parameters `params`, if it reports that the
    /// client opened, changed, saved or closed a file, or if it cancels a request. Any other
    /// notification is ignored. A notification about a text that is not a file on this system,
    /// such as a text that the author has never saved, is ignored too.
    ///
    /// # Errors
    ///
    /// The reason why `params` are not the parameters of `method`.
    fn known_notification(&mut self, method: &str, mut params: Value) -> serde_json::Result<()> {
        encode_address(&mut params);
        // The file whose text changes, if any.
        let changed = match method {
            DidOpenTextDocument::METHOD => {
                let DidOpenTextDocumentParams { text_document } = serde_json::from_value(params)?;
                path_of_address(&text_document.uri).map(|path| self.documents.open(path, text_document))
            }
            DidChangeTextDocument::METHOD => {
                let DidChangeTextDocumentParams { text_document, content_changes } = serde_json::from_value(params)?;
                // Each change is a whole text ([`initialized`]), so the last one is the text.
                let change = content_changes.into_iter().last();
                change.and_then(|change| {
                    self.documents.change(&text_document.uri, text_document.version, change.text)
                })
            }
            DidCloseTextDocument::METHOD => {
                let DidCloseTextDocumentParams { text_document } = serde_json::from_value(params)?;
                self.documents.close(&text_document.uri)
            }
            DidSaveTextDocument::METHOD => {
                let DidSaveTextDocumentParams { text_document, .. } = serde_json::from_value(params)?;
                if let Some(file) = RealPath::of_address(&text_document.uri) {
                    self.documents.saved(&file);
                }
                None
            }
            Cancel::METHOD => {
                let CancelParams { id } = serde_json::from_value(params)?;
                let id = match id {
                    NumberOrString::Number(id) => RequestId::from(id),
                    NumberOrString::String(id) => RequestId::from(id),
                };
                let refused = self.waiting.canceled(&id);
                self.answer_all(refused);
                None
            }
            _ => None,
        };
        if let Some(file) = changed {
            let refused = self.waiting.modified(&file, &self.documents);
            self.answer_all(refused);
        }
        Ok(())
    }

    /// Sends the client the lists of problems, when they can have changed since the last
    /// call ([`Documents::take_lists_changed`]). After `shutdown`, none is sent.
    fn publish_problems(&mut self) {
        if self.documents.take_lists_changed() && self.phase == Phase::Running {
            for list in self.problems.lists(&self.documents, self.encoding) {
                (self.client)(Notification::new(PublishDiagnostics::METHOD.to_owned(), list).into());
            }
        }
    }

    /// Sends the response `response` to the client.
    fn answer(&self, response: Response) {
        (self.client)(Message::Response(response));
    }

    /// Sends each of `responses` to the client.
    fn answer_all(&self, responses: Vec<Response>) {
        for response in responses {
            self.answer(response);
        }
    }

    /// Answers the request `id` with the error for parameters that are not those of its
    /// method, `method`. `error` says why.
    fn refuse_parameters(&self, id: RequestId, method: &str, error: &serde_json::Error) {
        self.refuse(id, ErrorCode::InvalidParams, format!("Invalid parameters of the request ‘{method}’: {error}"));
    }

    /// Answers the request `id` with the error `code` and `message`, a message for a person.
    fn refuse(&self, id: RequestId, code: ErrorCode, message: String) {
        self.answer(Response::new_err(id, code as i32, message));
    }
}

/// Puts the address of the file that the parameters `params` of a message are about, if there is
/// one, in the form that the types of the protocol accept ([`valid_address`]).
fn encode_address(params: &mut Value) {
    if let Some(Value::String(address)) = params.pointer_mut("/textDocument/uri") {
        *address = valid_address(address).into_owned();
    }
}

/// Whether the client with the capabilities `client` accepts two ranges for the text that a completion
/// replaces.
fn accepts_two_ranges(client: &ClientCapabilities) -> bool {
    let completion = client.text_document.as_ref().and_then(|text| text.completion.as_ref());
    let item = completion.and_then(|completion| completion.completion_item.as_ref());
    item.and_then(|item| item.insert_replace_support).unwrap_or(false)
}

/// Returns the answer to `initialize`: what the server can do, with the positions counted in
/// `encoding`, and its name and version. The client sends the whole text of an open file at
/// each change, and tells when it saves the file.
fn initialized(encoding: PositionEncoding) -> InitializeResult {
    let sync = TextDocumentSyncOptions {
        open_close: Some(true),
        change: Some(TextDocumentSyncKind::FULL),
        save: Some(TextDocumentSyncSaveOptions::Supported(true)),
        ..TextDocumentSyncOptions::default()
    };
    InitializeResult {
        capabilities: ServerCapabilities {
            position_encoding: Some(encoding.kind()),
            text_document_sync: Some(sync.into()),
            document_symbol_provider: Some(OneOf::Left(true)),
            hover_provider: Some(true.into()),
            definition_provider: Some(OneOf::Left(true)),
            references_provider: Some(OneOf::Left(true)),
            completion_provider: Some(CompletionOptions {
                trigger_characters: Some(TRIGGER_CHARACTERS.map(String::from).to_vec()),
                ..CompletionOptions::default()
            }),
            ..ServerCapabilities::default()
        },
        server_info: Some(ServerInfo {
            name: String::from("flm"),
            version: Some(String::from(env!("CARGO_PKG_VERSION"))),
        }),
    }
}
