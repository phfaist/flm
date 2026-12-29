//! This module computes the answer to the request `textDocument/documentSymbol`, the outline of a
//! file.
//!
//! The outline lists the headings written in the file, nested by level, and under each heading the
//! labels defined there, except those of the headings themselves. The title of a heading is listed
//! with its number, such as `2.1`, and a label with the text of a reference to it, such as
//! `Theorem 1`. A label before the first heading is at the top level. The headings and the labels
//! that a user definition expands to are listed at the use of the definition.
//!
//! The range of a heading extends to the next heading of the same level or an outer one, else to
//! the end of the file. The range of a label is that of the construct it refers to.
//!
//! For a file in several documents, or that a document includes several times, each heading and each
//! label is listed once, with the title and the number of the first document that has it.

use std::iter::Peekable;
use std::ops::Range;

use flm_core::model::addr::NodeAddr;
use flm_host::report::lead_position;
use lsp_types::{DocumentSymbol, DocumentSymbolParams, SymbolKind};
use serde_json::{Value, json};

use super::documents::Finished;
use super::positions::{Lines, range_in_file};
use super::requests::{FileBuilds, Question};
use super::texts::RealPath;

/// Reads the parameters of the request.
pub(super) fn question(params: Value) -> serde_json::Result<Question> {
    let DocumentSymbolParams { text_document, .. } = serde_json::from_value(params)?;
    let answer = |asked: &FileBuilds<'_>| {
        let mut entries = asked.union(|build| entries(asked.file, build), Entry::is_same);
        entries.sort_by_key(|entry| entry.range.start);
        json!(nested(&mut entries.into_iter().peekable(), None, &asked.lines))
    };
    Ok(Question { address: text_document.uri, valid_up_to: None, answer: Box::new(answer) })
}

/// A heading or a label of the file.
struct Entry {
    /// The level of a heading: the smaller the number, the outer the heading. `None` for a label.
    level: Option<u32>,
    /// The bytes of the file that the heading covers, or the construct that the label refers to.
    range: Range<usize>,
    /// The bytes that it covers in its own text: those of the content of the file, or, for what a
    /// user definition expands to, those of the definition.
    own_range: Range<usize>,
    /// The title or the label.
    name: String,
    /// The number of the heading, or what a reference to the label shows.
    detail: Option<String>,
}

impl Entry {
    /// Whether two entries are the same heading, or the same label. The title of a heading can
    /// differ between two documents. Two headings that one use of a user definition makes have
    /// the same range in the file.
    fn is_same(&self, other: &Entry) -> bool {
        (&self.range, &self.own_range) == (&other.range, &other.own_range)
            && self.level.is_some() == other.level.is_some()
            && (self.level.is_some() || self.name == other.name)
    }
}

/// Returns the headings and the labels that `build` found in `file`, from the summary of the
/// document that comes with the build.
fn entries(file: &RealPath, build: &Finished) -> Vec<Entry> {
    let built = &build.built;
    // Without a run, the summary is that of an earlier build.
    let (Some(run), Some(processed)) = (&built.run, &built.snapshot.processed) else { return Vec::new() };
    // For the node at an address: the text written for it in the file, the range of this text, and
    // the range of the node in its own text.
    let written = |addr: NodeAddr| {
        let own = run.frozen_tree(addr.tree)?.get(addr.node)?.span();
        let span = lead_position(own)?;
        let is_in_file = RealPath::of_source(span.source()).as_ref() == Some(file);
        let range = range_in_file(&built.content_offsets, &span).filter(|_| is_in_file)?;
        Some((span.content().to_owned(), range, own.range()))
    };

    let headings = processed.headings();
    let entries = headings.iter().filter_map(|heading| {
        let (text, range, own_range) = written(heading.addr)?;
        // A symbol of the protocol has a name on one line, which is not empty.
        let title = if heading.title.trim().is_empty() { &text } else { &heading.title };
        let name = title.split_whitespace().collect::<Vec<_>>().join(" ");
        Some(Entry { level: Some(heading.level), range, own_range, name, detail: heading.number.clone() })
    });
    let labels = processed.labels().iter().filter_map(|label| {
        if label.heading.is_some_and(|heading| headings[heading].addr == label.point.addr) {
            return None;
        }
        let (_, range, own_range) = written(label.point.addr)?;
        let (name, detail) = (label.label.clone(), Some(label.designation.clone()));
        Some(Entry { level: None, range, own_range, name, detail })
    });
    entries.chain(labels).collect()
}

/// Takes the symbols from `entries`, which are in the order of the file, up to the first heading
/// whose level is `outer` or an outer one. `lines` are the lines of the file.
fn nested(entries: &mut Peekable<impl Iterator<Item = Entry>>, outer: Option<u32>, lines: &Lines) -> Vec<DocumentSymbol> {
    let mut symbols = Vec::new();
    let is_inside = |entry: &Entry| entry.level.is_none_or(|level| outer.is_none_or(|outer| level > outer));
    while let Some(Entry { level, range, name, detail, .. }) = entries.next_if(is_inside) {
        let selection_range = lines.range(range.clone());
        let (kind, range, children) = match level {
            Some(level) => {
                let children = nested(entries, Some(level), lines);
                // What remains begins with the heading that ends this one.
                let end = entries.peek().map_or(lines.end(), |next| next.range.start);
                (SymbolKind::MODULE, lines.range(range.start..end.max(range.end)), Some(children))
            }
            None => (SymbolKind::KEY, selection_range, None),
        };
        #[expect(deprecated, reason = "the type has no other constructor")]
        symbols.push(DocumentSymbol { name, detail, kind, tags: None, deprecated: None, range, selection_range, children });
    }
    symbols
}
