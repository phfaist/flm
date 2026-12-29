//! This module handles the requests about a file, which are answered from the builds of the
//! documents that contain the file.
//!
//! Such a request waits until every document of the file has finished a build that includes the
//! last change of every file on which the document depends ([`Documents::builds_of`]). The
//! answer is therefore computed for the text for which the client sent the request, and the
//! places in other files are places in their latest texts.
//!
//! If the text of the file changes while the request waits, the request is answered with the
//! error `ContentModified` of the protocol, with the following exception. A completion stays in the
//! queue as long as the text before its position is the same, and is answered from the build of the
//! latest text, with positions in the text for which it was sent. The reason is that some clients send
//! one request when the author types `{`, and wait for its answer while the author types the next
//! letters. They would show no candidates after an error. If the client cancels the request, it is answered
//! with the error `RequestCanceled`. A change of another file does not end the wait, since the
//! position in the request is still valid.
//!
//! The table [`FILE_REQUESTS`] contains a [`FileRequest`] function for each method. This
//! function parses the parameters, and returns the function that computes the answer.

use std::sync::Arc;

use lsp_server::{ErrorCode, RequestId, Response};
use lsp_types::{Position, Uri};
use lsp_types::request::{Completion, DocumentSymbolRequest, GotoDefinition, HoverRequest, References, Request};
use serde_json::Value;

use super::documents::{Documents, Finished};
use super::place::is_text_of_build;
use super::positions::{Lines, PositionEncoding};
use super::texts::RealPath;
use super::{completion, hover, outline, references};
use crate::services::HelpPages;

/// The methods of the requests about a file that the server answers. The answer to
/// `initialize` declares each of them ([`server`](super::server)).
pub(super) const FILE_REQUESTS: FileRequests = &[
    (DocumentSymbolRequest::METHOD, outline::question),
    (HoverRequest::METHOD, hover::question),
    (GotoDefinition::METHOD, references::definition_question),
    (References::METHOD, references::references_question),
    (Completion::METHOD, completion::question),
];

/// A table of requests about a file: the name of each method, and how it is answered.
pub(super) type FileRequests = &'static [(&'static str, FileRequest)];

/// Reads the parameters of a request about a file. The error says why they are not the
/// parameters of the method.
pub(super) type FileRequest = fn(Value) -> serde_json::Result<Question>;

/// What a request about a file asks.
pub(super) struct Question {
    /// The address of the file.
    pub(super) address: Uri,
    /// The position in the request, if the request stays valid when the text after this position
    /// changes.
    pub(super) valid_up_to: Option<Position>,
    /// Computes the result of the request from the builds of the file's documents.
    pub(super) answer: Answer,
}

/// Computes the result of a request.
pub(super) type Answer = Box<dyn FnOnce(&FileBuilds<'_>) -> Value>;

/// What the answer to a request about a file is computed from.
pub(super) struct FileBuilds<'a> {
    /// The file.
    pub(super) file: &'a RealPath,
    /// The lines of the text of the file for which the client sent the request. They convert between
    /// the positions of the client and the byte offsets of the file. The builds read this text, except
    /// for a request with [`Question::valid_up_to`], for which they can have read a later one
    /// ([`FileBuilds::offset_asked`]).
    pub(super) lines: Lines,
    /// The text of the file that the builds read.
    pub(super) text: Arc<str>,
    /// The documents, with the texts of the open files, for the places in other files
    /// ([`Locations`](super::locations::Locations)).
    pub(super) documents: &'a Documents,
    /// How the positions exchanged with the client are counted.
    pub(super) encoding: PositionEncoding,
    /// Whether the client accepts two ranges for the text that a completion replaces
    /// ([`completion`]).
    pub(super) insert_replace: bool,
    /// The pages of `flm info` about the commands of the documents.
    pub(super) help: &'a HelpPages,
    /// The last build of each document of the file, in the order in which the documents
    /// started. A build that stopped before the document was processed has no run
    /// ([`Built::run`](flm_host::watch::Built::run)). A build that read another text of the file
    /// than that of `lines` is left out: a file that is not open can have changed on the disk
    /// since. A request with a single answer takes the first one found in this order; for a
    /// list, see [`FileBuilds::union`].
    pub(super) builds: Vec<&'a Finished>,
}

impl FileBuilds<'_> {
    /// Returns the byte offset, in the text for which the client sent the request, of the place at the
    /// byte offset `offset` of the text that the builds read. `cursor` is the offset of the position of
    /// the request, before which both texts are the same, and `offset` is not before it. A place in a
    /// part that only the later text contains gives `cursor`.
    pub(super) fn offset_asked(&self, offset: usize, cursor: usize) -> usize {
        let after = self.text.get(offset..).unwrap_or_default();
        self.lines.text().strip_suffix(after).map_or(cursor, |before| before.len().max(cursor))
    }

    /// Returns the entries that `entries` gives for each build, in the order of the builds,
    /// each entry once: of the entries that are the same for `is_same`, the first is kept.
    pub(super) fn union<T>(&self, entries: impl Fn(&Finished) -> Vec<T>, is_same: impl Fn(&T, &T) -> bool) -> Vec<T> {
        let mut all: Vec<T> = Vec::new();
        for entry in self.builds.iter().flat_map(|build| entries(build)) {
            if !all.iter().any(|other| is_same(other, &entry)) {
                all.push(entry);
            }
        }
        all
    }
}

/// The requests about a file that wait for their builds, in the order in which they came.
#[derive(Default)]
pub(super) struct WaitingRequests(Vec<Waiting>);

struct Waiting {
    id: RequestId,
    file: RealPath,
    /// For a request with [`Question::valid_up_to`], the text of the file when the request came, and
    /// the byte offset of its position.
    asked: Option<(Arc<str>, usize)>,
    answer: Answer,
}

impl WaitingRequests {
    /// Adds the request `id` about the file `file`, which asks `question`. `documents` contains the text
    /// of the file, and the position in the request is counted in `encoding`.
    pub(super) fn add(
        &mut self,
        id: RequestId,
        file: RealPath,
        question: Question,
        documents: &Documents,
        encoding: PositionEncoding,
    ) {
        let asked = question.valid_up_to.map(|position| {
            let text = documents.text_of(&file).unwrap_or_default();
            let offset = Lines::new(Arc::clone(&text), encoding).offset(position);
            (text, offset)
        });
        self.0.push(Waiting { id, file, asked, answer: question.answer });
    }

    /// Takes out the requests whose builds have finished, and returns their responses, with
    /// the positions counted in `encoding`. `insert_replace` is that of [`FileBuilds`], and `help`
    /// gives the pages of `flm info`.
    pub(super) fn answered(
        &mut self,
        documents: &Documents,
        encoding: PositionEncoding,
        insert_replace: bool,
        help: &HelpPages,
    ) -> Vec<Response> {
        let mut responses = Vec::new();
        for Waiting { id, file, asked, answer } in std::mem::take(&mut self.0) {
            match documents.builds_of(&file) {
                Some(mut builds) => {
                    let text = documents.text_of(&file).unwrap_or_default();
                    builds.retain(|Finished { built, .. }| {
                        let run = built.run.as_deref();
                        run.is_none_or(|run| is_text_of_build(run, &built.content_offsets, &file, &text))
                    });
                    let text_asked = asked.map_or_else(|| Arc::clone(&text), |(text, _)| text);
                    let lines = Lines::new(text_asked, encoding);
                    let file = &file;
                    let asked = FileBuilds { file, lines, text, documents, encoding, insert_replace, help, builds };
                    responses.push(Response::new_ok(id, answer(&asked)));
                }
                None => self.0.push(Waiting { id, file, asked, answer }),
            }
        }
        responses
    }

    /// Takes out the requests about `file`, whose text has changed to the one in `documents`, and
    /// returns their responses. A request that is valid up to a position stays when the text before this
    /// position is the same ([`Question::valid_up_to`]).
    pub(super) fn modified(&mut self, file: &RealPath, documents: &Documents) -> Vec<Response> {
        let text = documents.text_of(file).unwrap_or_default();
        let is_valid = |request: &Waiting| {
            request.asked.as_ref().is_some_and(|(asked, offset)| text.get(..*offset) == asked.get(..*offset))
        };
        self.refused(|request| request.file == *file && !is_valid(request), ErrorCode::ContentModified, "The text of the file has changed")
    }

    /// Takes out the request `id`, which the client cancels, and returns its response, if the
    /// request waits.
    pub(super) fn canceled(&mut self, id: &RequestId) -> Vec<Response> {
        self.refused(|request| request.id == *id, ErrorCode::RequestCanceled, "The request was canceled")
    }

    /// Takes out every request, since the server shuts down, and returns their responses.
    pub(super) fn end(&mut self) -> Vec<Response> {
        self.refused(|_| true, ErrorCode::RequestCanceled, "The server is shutting down")
    }

    fn refused(&mut self, refused: impl Fn(&Waiting) -> bool, code: ErrorCode, message: &str) -> Vec<Response> {
        let (refused, waiting) = std::mem::take(&mut self.0).into_iter().partition(refused);
        self.0 = waiting;
        let response = |request: Waiting| Response::new_err(request.id, code as i32, message.to_owned());
        refused.into_iter().map(response).collect()
    }
}
