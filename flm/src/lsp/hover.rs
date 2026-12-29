//! This module computes the answer to the request `textDocument/hover`, a plain text about the
//! place under the pointer that the client shows to the user:
//!
//! - On a label or a term that refers to a reference point, or on the text of a link to one
//!   reference point: the text of the reference in the output, such as `Theorem 1`.
//! - On a key, or in an argument that has a role: the documentation of its declaration.
//! - On the name of a command, an environment or a special character sequence: its page of
//!   `flm info`.
//! - Elsewhere, nothing.
//!
//! For a file in several documents, the answer is that of the first document that has one.
//!
//! The position in the request is between two characters. A client that shows what is under the
//! pointer sends the position before the character that the pointer is on, but a
//! [`place`](super::place) belongs to the character before its position. The answer is therefore
//! that of the place after the next character: on the `\` of a command, its page. When there is
//! nothing to show there, as at the end of a name, it is that of the place at the position sent.

use flm_core::core::registry::FlmRegistry;
use flm_core::core::run::Run;
use flm_core::lang::mint::ArgDef;
use flm_core::lang::text::plain_text;
use flm_core::stdlib::features::numbering::COUNTERS;
use flm_core::stdlib::features::refs::{RefTarget, Resolution, designation};
use flm_host::watch::services::Help;
use lsp_types::{Hover, HoverContents, HoverParams, MarkupContent, MarkupKind, TextDocumentPositionParams};
use serde_json::{Value, json};

use super::documents::Finished;
use super::place::{Argument, ArgumentPart, Construct, Part, Place, place_at};
use super::points::reference_at;
use super::positions::range_in_file;
use super::requests::{FileBuilds, Question};
use crate::services::HelpPages;

/// Reads the parameters of the request.
pub(super) fn question(params: Value) -> serde_json::Result<Question> {
    let HoverParams { text_document_position_params, .. } = serde_json::from_value(params)?;
    let TextDocumentPositionParams { text_document, position } = text_document_position_params;
    let answer = move |asked: &FileBuilds<'_>| {
        let offset = asked.lines.offset(position);
        json!(asked.builds.iter().find_map(|build| {
            let next = asked.lines.after(offset).and_then(|next| hover_at(asked, build, next));
            next.or_else(|| hover_at(asked, build, offset))
        }))
    };
    Ok(Question { address: text_document.uri, valid_up_to: None, answer: Box::new(answer) })
}

/// Returns what is shown for the place at the byte offset `offset` of the file, in the document that
/// `build` built.
fn hover_at(asked: &FileBuilds<'_>, build: &Finished, offset: usize) -> Option<Hover> {
    let run = build.built.run.as_deref()?;
    let contents = &build.built.content_offsets;
    let place = place_at(run, contents, asked.file, offset)?;
    let value = shown(run, build, asked.help, &place)?;
    Some(Hover {
        contents: HoverContents::Markup(MarkupContent { kind: MarkupKind::PlainText, value }),
        range: range_in_file(contents, &place.span).map(|range| asked.lines.range(range)),
    })
}

/// Returns the text shown for `place`, a place of the document `run` that `build` built.
fn shown(run: &Run, build: &Finished, help: &HelpPages, place: &Place<'_>) -> Option<String> {
    let prepared = build.prepared.as_deref()?;
    let construct = place.construct.as_ref()?;
    let docs = match &construct.part {
        Part::Name => match construct.field {
            Some(field) => &field.docs,
            None => return page(build, help, construct),
        },
        Part::Argument(Argument { part: ArgumentPart::Key { declaration, .. }, .. }) => &(*declaration)?.docs,
        Part::Argument(Argument { declaration, .. }) => {
            if let Some(text) = designated(run, place) {
                return Some(text);
            }
            documentation(prepared.registry(), (*declaration)?)?
        }
        Part::Elsewhere => return None,
    };
    (!docs.is_empty()).then(|| help.plain_text(prepared, docs))
}

/// Returns the page of `flm info` about `construct`, which the document of `build` holds, or `None`
/// when it has none, as an unknown command.
fn page(build: &Finished, help: &HelpPages, construct: &Construct<'_>) -> Option<String> {
    let prepared = build.prepared.as_deref()?;
    let span = construct.node.span();
    let written = build.built.snapshot.processed.as_ref()?.constructs(span.source().origin().canonical_path()?);
    let is_it = |other: &&flm_host::watch::snapshot::Construct| {
        (other.start..other.end) == span.range() && construct.node.name() == Some(other.name.as_str())
    };
    let path = help.construct_page(prepared, written.iter().find(is_it)?)?;
    // The problems of a page that cannot be rendered are already on standard error.
    help.page(prepared, &path).ok().map(|page| page.content)
}

/// Returns what the reference at `place` shows, when it refers to something: the number of a
/// reference point with the word before it, or its content.
fn designated(run: &Run, place: &Place<'_>) -> Option<String> {
    let (label, resolution) = reference_at(run, place)?;
    let Resolution::Resolved { point, href, display } = resolution else { return None };
    let Some(point) = *point else { return display.content.as_deref().map(plain_text) };
    let target = RefTarget { point, href: href.clone(), display: display.clone() };
    let counters = run.table(COUNTERS).ok().flatten();
    designation(&target, &label, counters).ok().map(|designation| designation.plain_text())
}

/// Returns the documentation of an argument that has a role: that of its declaration, `declaration`,
/// or when it has none, that of its role in `registry`. Returns `None` when the argument has no
/// role.
fn documentation<'a>(registry: &'a FlmRegistry, declaration: &'a ArgDef) -> Option<&'a String> {
    let role = declaration.role.as_ref()?;
    let of_role = || registry.argument_role_named(role).map(|role| &role.docs);
    Some(&declaration.docs).filter(|docs| !docs.is_empty()).or_else(of_role)
}
