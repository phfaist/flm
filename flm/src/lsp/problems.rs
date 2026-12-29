//! This module prepares the problems of the documents for the client.
//!
//! The problems are exactly those that `flm check` reports for the same texts, with the same
//! messages. They are made from the records of each build ([`Record`]). The server sends the client
//! the list of the problems of each file (the notification `textDocument/publishDiagnostics`)
//! whenever a document has finished a build or has ended ([`PublishedProblems::lists`]).
//!
//! **Which list a problem is in.** A problem is in the list of the file in which its place is.
//! When the problem has no place, or a place in no file of the document (the manifest of an
//! extension that the program carries, for example), it is at the start of the primary file.
//! The list of a file joins the problems of every document that holds the file. A problem
//! that several of them have at the same range, with the same message, is listed once, with the
//! traceback of the document that started first.
//!
//! **Which files have a list.** An open file that a document holds receives its list after
//! each build, an empty one included, with the version of the text that the builds read. When
//! the client has the file open under several addresses, the list is sent for the one opened
//! last. A file that is not open receives a list only when it has problems, and an empty one
//! when the last of them is gone.
//!
//! No list is sent for a file while the last build of one of its documents does not include the
//! last change of every file on which the document depends ([`Documents::builds_of`]). The
//! positions from this build would not be valid for the texts in the client, and another build
//! is about to follow.
//!
//! **The range.** The range of a problem is that of its place. A place without an end, as every
//! place in a front matter is, extends to the end of its line.

use std::collections::{BTreeMap, HashMap};

use flm_host::files::system::to_system;
use flm_host::report::{Frame, Place, Record, RecordSeverity};
use lsp_types::{
    ClientCapabilities, Diagnostic, DiagnosticRelatedInformation, DiagnosticSeverity, Location, NumberOrString,
    PublishDiagnosticsParams, Uri,
};

use super::documents::{Document, Documents};
use super::locations::Locations;
use super::positions::PositionEncoding;
use super::texts::RealPath;

/// The name of the program in each problem, by which the client tells the problems of several
/// servers apart.
const SOURCE: &str = "flm";

/// The problems that the client shows, which the lists sent to it replace.
#[derive(Default)]
pub(super) struct PublishedProblems {
    /// Whether the client shows the places related to a problem.
    related: bool,
    /// The files whose last list is not empty, each with the address the list was sent for.
    shown: HashMap<RealPath, Uri>,
}

impl PublishedProblems {
    /// Returns the state before the first list, for a client with the capabilities `client`.
    pub(super) fn new(client: &ClientCapabilities) -> PublishedProblems {
        let published = client.text_document.as_ref().and_then(|text| text.publish_diagnostics.as_ref());
        let related = published.and_then(|published| published.related_information).unwrap_or(false);
        PublishedProblems { related, shown: HashMap::new() }
    }

    /// Returns the lists to send for the last builds of `documents`, by the rules of the
    /// [module documentation](self), with the positions counted in `encoding`.
    pub(super) fn lists(&mut self, documents: &Documents, encoding: PositionEncoding) -> Vec<PublishDiagnosticsParams> {
        let mut locations = Locations::new(documents, encoding);
        let mut lists: BTreeMap<RealPath, Vec<Diagnostic>> = BTreeMap::new();
        for (document, built) in documents.built() {
            let mut of_build: BTreeMap<RealPath, Vec<Diagnostic>> = BTreeMap::new();
            let held = documents.open_files().filter(|open| document.holds(&open.file));
            for open in held {
                of_build.entry(open.file.clone()).or_default();
            }
            for reported in &built.snapshot.problems {
                if let Some((file, diagnostic)) = diagnostic(&mut locations, document, &reported.record, self.related) {
                    of_build.entry(file).or_default().push(diagnostic);
                }
            }
            for (file, mut diagnostics) in of_build {
                let list = lists.entry(file).or_default();
                // Equal problems of one build all stay, as `flm check` reports them.
                diagnostics.retain(|diagnostic| !list.iter().any(|listed| is_same_problem(listed, diagnostic)));
                list.append(&mut diagnostics);
            }
        }
        for file in self.shown.keys() {
            lists.entry(file.clone()).or_default();
        }

        let mut sent = Vec::new();
        for (file, diagnostics) in lists {
            if documents.builds_of(&file).is_none() {
                continue;
            }
            let open = documents.open_file(&file);
            let shown = self.shown.remove(&file);
            let address = open.map(|open| &open.address).or(locations.address(&file));
            let Some(address) = address.or(shown.as_ref()).cloned() else { continue };
            // The client opened or closed the file, and writes its address in another way.
            if let Some(shown) = shown.filter(|shown| *shown != address) {
                sent.push(PublishDiagnosticsParams::new(shown, Vec::new(), None));
            }
            if !diagnostics.is_empty() {
                self.shown.insert(file, address.clone());
            }
            sent.push(PublishDiagnosticsParams::new(address, diagnostics, open.map(|open| open.version)));
        }
        sent
    }
}

/// Returns the problem `record` of the last build of `document`, with its file. `related`
/// tells whether the frames of its traceback are given, as related places.
fn diagnostic(
    locations: &mut Locations<'_>,
    document: &Document,
    record: &Record,
    related: bool,
) -> Option<(RealPath, Diagnostic)> {
    let (severity, message, id, place, frames) = match record {
        Record::Diagnostic { severity, message, id, place, frames, .. } => {
            (*severity, message, Some(id), place, frames.as_slice())
        }
        Record::Problem { severity, message, place } => (*severity, message, None, place, &[][..]),
        // The other records are not problems.
        _ => return None,
    };
    let located = place.as_ref().and_then(|place| location_in_document(locations, document, place));
    let (file, location) = located.or_else(|| {
        let location = locations.location(&document.primary, &document.path, &Place::default())?;
        Some((document.primary.clone(), location))
    })?;
    let related = related.then(|| {
        let frames = frames.iter().map(|Frame { place, title }| match location_in_document(locations, document, place) {
            Some((_, location)) => DiagnosticRelatedInformation { location, message: title.clone() },
            // A frame in a text that is in no file of the document, such as the definition
            // of a macro, is given at the problem, with the name of that text.
            None => {
                let name = place.label.as_ref().or(place.file.as_ref());
                let message = name.map_or_else(|| title.clone(), |name| format!("{name}: {title}"));
                DiagnosticRelatedInformation { location: location.clone(), message }
            }
        });
        frames.collect()
    });
    let diagnostic = Diagnostic {
        range: location.range,
        severity: Some(match severity {
            RecordSeverity::Error => DiagnosticSeverity::ERROR,
            RecordSeverity::Warning => DiagnosticSeverity::WARNING,
            RecordSeverity::Note => DiagnosticSeverity::INFORMATION,
        }),
        code: id.cloned().map(NumberOrString::String),
        source: Some(String::from(SOURCE)),
        message: message.clone(),
        related_information: related.filter(|related: &Vec<_>| !related.is_empty()),
        ..Diagnostic::default()
    };
    Some((file, diagnostic))
}

/// Returns the file and the location of `place`, or `None` when it is in no file of
/// `document`.
fn location_in_document(
    locations: &mut Locations<'_>,
    document: &Document,
    place: &Place,
) -> Option<(RealPath, Location)> {
    let path = to_system(place.file.as_deref()?).ok()?;
    let file = RealPath::of(&path);
    let location = if document.holds(&file) { locations.location(&file, &path, place) } else { None };
    location.map(|location| (file, location))
}

/// Whether two problems of different documents, in the same file, are the same one. Their
/// tracebacks can differ: each leads to the file through its own document.
fn is_same_problem(one: &Diagnostic, other: &Diagnostic) -> bool {
    let compared = |problem: &Diagnostic| (problem.range, problem.severity, problem.code.clone());
    compared(one) == compared(other) && one.message == other.message
}
