//! This module computes the answers to the requests `textDocument/definition` and
//! `textDocument/references`. The answers contain the place where the reference point at the
//! position is defined, and the places where the document refers to it.
//!
//! The position is on a reference, or on a label or a term where it is defined
//! ([`points`](super::points)). The place of the definition is that of the label. For a reference
//! point without a written label, such as a term, it is the place of the construct that defines the
//! reference point. The place of a reference is that of the label in it, or that of the whole
//! command when the label is not written in it.
//!
//! For content that a user definition expands to, the place is that of the use of the definition.
//! For a text in a front matter whose exact place is not known, such as the label that the front
//! matter gives an included file, the place is the start of the file. For a file in several
//! documents, each answer contains the places from all of them, without duplicates.

use flm_core::core::run::Run;
use flm_core::lang::FlmSpan;
use flm_core::model::aspects::{Label, PointId};
use flm_host::files::system::to_system;
use flm_host::report::Place;
use lsp_types::{GotoDefinitionParams, Position, ReferenceParams, TextDocumentPositionParams};
use serde_json::{Value, json};

use super::documents::Finished;
use super::locations::{Locations, written_place};
use super::place::place_at;
use super::points::{definition_of, point_at, references_to};
use super::requests::{FileBuilds, Question};
use super::texts::RealPath;

/// Reads the parameters of the request `textDocument/definition`.
pub(super) fn definition_question(params: Value) -> serde_json::Result<Question> {
    let GotoDefinitionParams { text_document_position_params, .. } = serde_json::from_value(params)?;
    Ok(question(text_document_position_params, |run, label, point| {
        definition_of(run, label, point).into_iter().collect()
    }))
}

/// Reads the parameters of the request `textDocument/references`.
pub(super) fn references_question(params: Value) -> serde_json::Result<Question> {
    let ReferenceParams { text_document_position, context, .. } = serde_json::from_value(params)?;
    Ok(question(text_document_position, move |run, label, point| {
        let definition = if context.include_declaration { definition_of(run, label, point) } else { None };
        definition.into_iter().chain(references_to(run, point)).collect()
    }))
}

/// Returns the question whose answer is the locations of the texts that `find` gives for the
/// reference point at the position `asked_at`, with the label by which the text there names it, if
/// it does by a label.
fn question(
    asked_at: TextDocumentPositionParams,
    find: impl Fn(&Run, Option<&Label>, PointId) -> Vec<FlmSpan> + 'static,
) -> Question {
    let TextDocumentPositionParams { text_document, position } = asked_at;
    let answer = move |asked: &FileBuilds<'_>| {
        let written = asked.union(|build| written(asked, build, position, &find).unwrap_or_default(), Written::is_same);
        let mut locations = Locations::new(asked.documents, asked.encoding);
        let location = |Written { file, place }: Written| {
            locations.location(&file, &to_system(place.file.as_deref()?).ok()?, &place)
        };
        json!(written.into_iter().filter_map(location).collect::<Vec<_>>())
    };
    Question { address: text_document.uri, valid_up_to: None, answer: Box::new(answer) }
}

/// A text of a document, by its place in a file.
struct Written {
    file: RealPath,
    place: Place,
}

impl Written {
    /// Whether two texts are the same place of the same file. Two documents can name the file by
    /// different paths.
    fn is_same(&self, other: &Written) -> bool {
        let range = |Place { offset, end, .. }: &Place| (*offset, end.as_ref().map(|end| end.offset));
        self.file == other.file && range(&self.place) == range(&other.place)
    }
}

/// Returns what `find` gives for the reference point at `position`, in the document that `build`
/// built, or `None` when there is no point.
fn written(
    asked: &FileBuilds<'_>,
    build: &Finished,
    position: Position,
    find: impl Fn(&Run, Option<&Label>, PointId) -> Vec<FlmSpan>,
) -> Option<Vec<Written>> {
    let run = build.built.run.as_deref()?;
    let contents = &build.built.content_offsets;
    let place = place_at(run, contents, asked.file, asked.lines.offset(position))?;
    let (label, point) = point_at(run, &place)?;
    let written = find(run, label.as_ref(), point).into_iter().filter_map(|span| {
        let (file, place) = written_place(asked.documents, contents, &span)?;
        Some(Written { file, place })
    });
    Some(written.collect())
}
