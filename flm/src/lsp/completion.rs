//! This module computes the answer to the request `textDocument/completion`, a list of the names,
//! keys or values that an author can write at the cursor:
//!
//! - In the name of a command or of an environment: the names that the parser accepts there, each
//!   with the summary of its documentation. They depend on the parsing mode and on the constructs
//!   around the cursor.
//! - In a key: the keys that the argument declares and that its other entries do not contain, each
//!   with its documentation. The keys are also proposed in the content of a key-value argument in
//!   its plain form (`\begin{enumerate}[la]`), since this content can be the beginning of a key.
//! - In an argument with a role, or in the value of a key with a role: the values that the value
//!   provider of the role returns ([`values`](super::values)), such as the labels of the document. At
//!   most [`VALUES`] of them are listed. When there are more, the list is marked as incomplete, and
//!   the client sends the request again as the author types.
//! - Elsewhere, the list is empty.
//!
//! For a file in several documents, the list joins the candidates of the documents. The list is not
//! filtered by the text before the cursor, since the client selects the candidates that match this
//! text. Paths are an exception: only the entries of one folder are listed.
//!
//! **The text that a candidate replaces.** The text at the cursor is the name, the key or the value
//! of the [`place`](super::place). When the place contains the whole content of an argument, as in
//! the plain form, the whitespace around the content is not replaced. There is no completion when the
//! cursor is in this whitespace.
//!
//! **An argument that is not closed.** In an argument with a role or with keys, or in the name of an
//! environment after `\begin{`, whose closing delimiter is missing, the completions are computed from another build of the document, in which the argument
//! ends at the cursor ([`unclosed`](super::unclosed)). They therefore include the labels defined below
//! the cursor, and the text to replace ends at the cursor.
//!
//! The answer contains two ranges for the text to replace, and the user of the editor chooses between
//! them with a setting or a key. Both start at the beginning of the text. The first ends at the
//! cursor. The second ends at the end of the text, or at the end of the line when that comes first:
//! the protocol requires ranges on one line. A client that does not support two
//! ranges receives the first one.
//!
//! There is no completion when the text begins on an earlier line than the cursor. This is also the
//! case for a key below a comment in the same entry, since the text of the key then includes the
//! comment.
//!
//! **A lone `\`.** The parser reads the text after a `\` as the name of a command. The name is a word,
//! or one character that is not a letter, which can be a space or a line break. The list is therefore
//! the same as within a name, and the second range contains this character, such as the `}` after `\`
//! in `\emph{\}`. At the end of the document, the parser reads the `\` as text, and there is no
//! completion.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashMap;
use std::ops::Range;

use flm_core::core::run::Run;
use flm_core::lang::{FlmCallableType, FlmSpan};
use flm_core::lang::mint::KeyValsKey;
use flm_core::lang::mint::specs::element_of_spec;
use flm_info::summary_of;
use lsp_types::{
    CompletionItem, CompletionItemKind, CompletionList, CompletionParams, CompletionTextEdit, Documentation,
    InsertReplaceEdit, TextDocumentPositionParams, TextEdit,
};
use serde_json::{Value, json};

use super::documents::Finished;
use super::place::{Argument, ArgumentPart, Construct, Part, Place, declaration_of, place_at};
use super::positions::range_in_file;
use super::requests::{FileBuilds, Question};
use super::unclosed::{closed_at, open_begin};
use super::values::{ValueContext, Values, values};

/// The characters after which a client asks for a completion by itself: those that begin the name
/// of a command, that of an environment, a key and a value, and the `/` of a path, after which the
/// candidates are those of another folder. Within a word, a client asks without them.
pub(super) const TRIGGER_CHARACTERS: [&str; 6] = ["\\", "{", "[", ",", "=", "/"];

/// The number of values listed at most for one document.
const VALUES: usize = 500;

/// Something that the author can write at the cursor.
struct Candidate<'a> {
    kind: CompletionItemKind,
    /// The text to write.
    text: Cow<'a, str>,
    /// A few words that the client shows beside the text.
    detail: Option<String>,
    /// What the client shows about it, in FLM; empty when there is nothing.
    docs: &'a str,
}

/// Reads the parameters of the request.
pub(super) fn question(params: Value) -> serde_json::Result<Question> {
    let CompletionParams { text_document_position, .. } = serde_json::from_value(params)?;
    let TextDocumentPositionParams { text_document, position } = text_document_position;
    let answer = move |asked: &FileBuilds<'_>| {
        let offset = asked.lines.offset(position);
        let is_same = |a: &CompletionItem, b: &CompletionItem| (a.kind, &a.label) == (b.kind, &b.label);
        let is_incomplete = Cell::new(false);
        let of_build = |build: &Finished| {
            let list = items(asked, build, offset).unwrap_or_default();
            is_incomplete.set(is_incomplete.get() || list.is_incomplete);
            list.items
        };
        let items = asked.union(of_build, is_same);
        json!(CompletionList { is_incomplete: is_incomplete.get(), items })
    };
    Ok(Question { address: text_document.uri, valid_up_to: Some(position), answer: Box::new(answer) })
}

/// Returns the completions at the byte offset `offset` of the file, in the document that `build`
/// built.
fn items(asked: &FileBuilds<'_>, build: &Finished, offset: usize) -> Option<CompletionList> {
    let contents = &build.built.content_offsets;
    let place = place_at(build.built.run.as_deref()?, contents, asked.file, offset)?;
    let construct = place.construct.as_ref().filter(|construct| has_candidates(construct));
    let begin = construct.and_then(|construct| range_in_file(contents, construct.node.span())).map(|range| range.start);
    let begin = begin.or_else(|| open_begin(asked, build, offset));
    let closed = begin.and_then(|begin| closed_at(asked, build, begin, offset));
    let build = closed.as_ref().unwrap_or(build);
    let (run, prepared) = (build.built.run.as_deref()?, build.prepared.as_deref()?);
    let contents = &build.built.content_offsets;
    let place = place_at(run, contents, asked.file, offset)?;
    let replaced = Replaced::new(asked, range_in_file(contents, &text_at(&place)?)?, offset)?;
    // Many commands of mathematics have the same documentation, so each text is converted once.
    let mut plain_texts = HashMap::new();
    let mut plain_text = |docs| {
        plain_texts.entry(docs).or_insert_with(|| asked.help.plain_text(prepared, docs)).clone()
    };
    let item = |Candidate { kind, text, detail, docs }| CompletionItem {
        documentation: (!docs.is_empty()).then(|| Documentation::String(plain_text(docs))),
        text_edit: Some(replaced.edit(text.to_string())),
        label: text.into_owned(),
        detail,
        kind: Some(kind),
        ..CompletionItem::default()
    };
    let Values { values, has_more } = values_at(run, build, &place);
    let values = values.into_iter().map(|value| Candidate {
        kind: CompletionItemKind::VALUE,
        text: value.text.into(),
        detail: value.detail,
        docs: "",
    });
    let items = names_and_keys(run, &place).into_iter().chain(values).map(item).collect();
    Some(CompletionList { is_incomplete: has_more, items })
}

/// Whether the position in `construct` is in an argument for which there can be values or keys: one
/// with a role, or with declared keys.
fn has_candidates(construct: &Construct<'_>) -> bool {
    let Part::Argument(argument) = &construct.part else { return false };
    argument.declaration.is_some_and(|declaration| {
        declaration.role.is_some() || declaration.kind.key_vals_keys().is_some_and(|keys| !keys.is_empty())
    })
}

/// Returns the text that a candidate replaces at `place`: that of the place, without the whitespace
/// around it for the content of an argument. In a content of whitespace alone it is empty, at the
/// cursor. Returns `None` when the cursor is in the whitespace before or after a text
/// ([module documentation](self)).
fn text_at(place: &Place<'_>) -> Option<FlmSpan> {
    let part = place.construct.as_ref().map(|construct| &construct.part);
    if !matches!(part, Some(Part::Argument(Argument { part: ArgumentPart::Content, .. }))) {
        return Some(place.span.clone());
    }
    let content = place.span.content();
    let cursor = place.before.len();
    let written = match content.trim() {
        "" => cursor..cursor,
        _ => content.len() - content.trim_start().len()..content.trim_end().len(),
    };
    let start = place.span.start();
    let is_at_text = written.start <= cursor && cursor <= written.end;
    is_at_text.then(|| FlmSpan::new(place.span.source(), start + written.start..start + written.end))
}

/// Returns the values that the author can write at `place`, a place of the document `run` that `build`
/// built: those of the role of the argument, when the place is in one of its values.
fn values_at(run: &Run, build: &Finished, place: &Place<'_>) -> Values {
    let part = place.construct.as_ref().map(|construct| &construct.part);
    let is_value =
        matches!(part, Some(Part::Argument(Argument { part: ArgumentPart::Content | ArgumentPart::Item, .. })));
    match (&build.prepared, &build.built.snapshot.processed) {
        (Some(prepared), Some(summary)) if is_value => {
            let (settings, files) = (prepared.package_settings(), &*build.files);
            let context = ValueContext { run, summary, settings, files, place };
            values(&context, place.before.trim_start(), VALUES)
        }
        _ => Values::default(),
    }
}

/// Returns the names or the keys that the author can write at `place`, a place of the document `run`.
fn names_and_keys<'a>(run: &'a Run, place: &Place<'a>) -> Vec<Candidate<'a>> {
    match place.construct.as_ref().map(|construct| &construct.part) {
        Some(Part::Name) => names(run, place),
        Some(Part::Argument(Argument { declaration, part })) => {
            let keys = declaration.and_then(|declaration| declaration.kind.key_vals_keys()).unwrap_or_default();
            match part {
                ArgumentPart::Key { others, .. } => {
                    keys.iter().filter(|key| !others.contains(&key.name)).map(key_candidate).collect()
                }
                ArgumentPart::Content => keys.iter().map(key_candidate).collect(),
                ArgumentPart::Item | ArgumentPart::Between => Vec::new(),
            }
        }
        Some(Part::Elsewhere) | None => Vec::new(),
    }
}

/// Returns the names that can stand at `place`, the place of a name: those of the commands, or those
/// of the environments, that are visible there. For a special character sequence, there is none.
fn names<'a>(run: &'a Run, place: &Place<'a>) -> Vec<Candidate<'a>> {
    let (callable_type, kind) = match place.node.callable_type() {
        Some(FlmCallableType::Macro) => (FlmCallableType::Macro, CompletionItemKind::FUNCTION),
        Some(FlmCallableType::Environment) => (FlmCallableType::Environment, CompletionItemKind::MODULE),
        _ => return Vec::new(),
    };
    let declarations = run.plan().registry().declarations();
    let (state, mode) = (place.node.parsing_state(), place.node.parsing_state().mode());
    let mut visible = state.scopes().iter_symbols(callable_type, mode);
    visible.sort_by_key(|symbol| symbol.name);
    let candidates = visible.into_iter().map(|symbol| {
        let element = element_of_spec(&**symbol.spec);
        let declaration =
            element.and_then(|element| declaration_of(declarations, element, callable_type, symbol.name, mode));
        let docs = declaration.map_or("", |declaration| summary_of(&declaration.docs));
        Candidate { kind, text: symbol.name.into(), detail: None, docs }
    });
    candidates.collect()
}

fn key_candidate(key: &KeyValsKey) -> Candidate<'_> {
    Candidate { kind: CompletionItemKind::PROPERTY, text: Cow::Borrowed(&key.name), detail: None, docs: &key.docs }
}

/// The text that a candidate replaces ([module documentation](self)).
struct Replaced {
    /// The part of the text before the cursor.
    insert: lsp_types::Range,
    /// The text up to its end or that of the line; `None` for a client that does not support two
    /// ranges.
    replace: Option<lsp_types::Range>,
}

impl Replaced {
    /// Returns what replaces the text in the bytes `text` of the file, with the cursor at `offset`,
    /// or `None` when the text begins on an earlier line.
    fn new(asked: &FileBuilds<'_>, text: Range<usize>, offset: usize) -> Option<Replaced> {
        let insert = asked.lines.range(text.start..offset);
        if insert.start.line != insert.end.line {
            return None;
        }
        let end = asked.offset_asked(text.end, offset).min(asked.lines.end_of_line(offset));
        let replace = asked.insert_replace.then(|| asked.lines.range(text.start..end));
        Some(Replaced { insert, replace })
    }

    /// Returns the edit that writes `new_text` in place of the text.
    fn edit(&self, new_text: String) -> CompletionTextEdit {
        let insert = self.insert;
        match self.replace {
            Some(replace) => InsertReplaceEdit { new_text, insert, replace }.into(),
            None => TextEdit { range: insert, new_text }.into(),
        }
    }
}
