//! This module converts places in the files of the documents into *locations* of the protocol. A
//! location consists of the address of a file and a range in this file.
//!
//! A place of the library ([`Place`]) contains the path of its file and counts in bytes. To convert
//! it, [`Locations`] needs the text of that file, which is not always the file that the request is
//! about.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::path::Path;
use std::sync::Arc;

use flm_core::lang::FlmSpan;
use flm_core::techy::source::LineIndexCache;
use flm_host::place::ContentOffsets;
use flm_host::report::{Place, PlaceEnd, lead_position};
use lsp_types::{Location, Position, Range, Uri};

use super::documents::Documents;
use super::positions::{Lines, PositionEncoding, range_in_file};
use super::texts::RealPath;

/// What the places are converted with. Each file met is read once.
pub(super) struct Locations<'a> {
    documents: &'a Documents,
    encoding: PositionEncoding,
    files: HashMap<RealPath, FileMet>,
}

struct FileMet {
    address: Uri,
    lines: Lines,
}

impl<'a> Locations<'a> {
    /// Returns the value for the texts of `documents`, with the positions counted in `encoding`.
    pub(super) fn new(documents: &'a Documents, encoding: PositionEncoding) -> Locations<'a> {
        Locations { documents, encoding, files: HashMap::new() }
    }

    /// Returns the location of `place` in the file `file`, whose path is `path` for the document.
    /// The address is the one under which the client has the file open, else that of the path. A
    /// place without an end extends to the end of its line, and one without a line is at the start
    /// of the file. Returns `None` when the path has no address.
    pub(super) fn location(&mut self, file: &RealPath, path: &Path, place: &Place) -> Option<Location> {
        let FileMet { address, lines } = match self.files.entry(file.clone()) {
            Entry::Occupied(met) => met.into_mut(),
            Entry::Vacant(entry) => {
                let open = self.documents.open_file(file);
                let address = open.map_or_else(|| file.address(path), |open| Some(open.address.clone()))?;
                let text = self.documents.text_of(file).unwrap_or_else(|| Arc::from(""));
                entry.insert(FileMet { address, lines: Lines::new(text, self.encoding) })
            }
        };
        Some(Location::new(address.clone(), range(lines, place)))
    }

    /// Returns the address of `file`, when a location in it was asked for.
    pub(super) fn address(&self, file: &RealPath) -> Option<&Uri> {
        self.files.get(file).map(|met| &met.address)
    }
}

/// Returns the range of `place` in its file, whose lines are `lines`.
fn range(lines: &Lines, place: &Place) -> Range {
    let offset = place.offset.unwrap_or_else(|| {
        let from_top = |count: Option<usize>| count.unwrap_or(1);
        lines.offset_of_place(from_top(place.line), from_top(place.column))
    });
    let start = lines.position(offset);
    let end = match &place.end {
        Some(end) => end.offset,
        None => lines.offset(Position::new(start.line, u32::MAX)),
    };
    Range::new(start, lines.position(end))
}

/// Returns the place where the author wrote the text of `span`, a span of the build whose files
/// have the contents `contents`, with its file. `documents` give the texts of the files. For a text
/// that the library made, such as the expansion of a user definition, it is the place that it was
/// made for: the use of the definition. For a text of a front matter whose exact place is not known,
/// it is the start of the file. Returns `None` when no file holds the text.
pub(super) fn written_place(
    documents: &Documents,
    contents: &ContentOffsets,
    span: &FlmSpan,
) -> Option<(RealPath, Place)> {
    let span = lead_position(span)?;
    let path = span.source().origin().canonical_path()?;
    let file = RealPath::of_library(path)?;
    let range = range_in_file(contents, &span).or_else(|| {
        // In a front matter, the library gives a line and a column alone. They are not those of
        // every text: the label of the heading of an included file has the line of the title.
        let (line, column) = LineIndexCache::new().line_col(span.source(), span.start())?;
        let text = documents.text_of(&file)?;
        let start = Lines::new(Arc::clone(&text), PositionEncoding::Utf8).offset_of_place(line, column);
        let is_there = text.get(start..).is_some_and(|text| text.starts_with(span.content()));
        is_there.then(|| start..start + span.content().len())
    });
    let end = range.as_ref().map(|range| PlaceEnd { offset: range.end, line: None, column: None });
    let offset = range.map(|range| range.start);
    let place = Place { file: Some(path.to_owned()), offset, end, ..Place::default() };
    Some((file, place))
}
