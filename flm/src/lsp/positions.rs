//! This module converts between the positions of the protocol and the byte offsets of the library.
//!
//! A place in a file is expressed in three ways:
//!
//! - The protocol uses a line and a character of that line, both counted from 0. The unit in which
//!   characters are counted is agreed on by the client and the server ([`PositionEncoding`]).
//! - The server uses a byte offset from the beginning of the file. [`Lines`] converts between this
//!   offset and the positions of the protocol.
//! - The library uses a byte offset in the *content* of the file, which is the text below the front
//!   matter. [`range_in_file`] and [`offset_in_content`] convert between this offset and the offset
//!   from the beginning of the file.
//!
//! # Line ends
//!
//! The library does not convert the line ends of a file. The line end CRLF is two bytes in the text
//! that it parses and in every byte offset. Offsets therefore need no correction for line ends.
//!
//! Line numbers, however, can differ. In the protocol, a line ends at LF, at CRLF and at a CR alone.
//! In the library, a line of the content ends only at LF. The position of a place in the content is
//! therefore computed from its byte offset, and never from its line number.
//!
//! For a place in the front matter, only a line and a column are available, which come from the YAML
//! reader. The YAML reader ends a line at the same places as the protocol, so the line number can be
//! used ([`Lines::offset_of_place`]).

use std::ops::Range;
use std::sync::Arc;

use flm_core::lang::{FlmSource, FlmSpan};
use flm_host::place::ContentOffsets;
use lsp_types::{ClientCapabilities, Position, PositionEncodingKind};

/// The unit in which the client and the server count the characters of a line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum PositionEncoding {
    /// Bytes of the text in UTF-8, as the library counts.
    Utf8,
    /// Code units of the text in UTF-16, which every client knows: a character outside the
    /// Basic Multilingual Plane, such as `𝄞`, counts for two.
    #[default]
    Utf16,
}

impl PositionEncoding {
    /// Returns the encoding for a client with the capabilities `client`: UTF-8 when the
    /// client offers it, else UTF-16.
    pub(super) fn offered_by(client: &ClientCapabilities) -> PositionEncoding {
        let offered = client.general.as_ref().and_then(|general| general.position_encodings.as_deref());
        match offered {
            Some(encodings) if encodings.contains(&PositionEncodingKind::UTF8) => PositionEncoding::Utf8,
            _ => PositionEncoding::Utf16,
        }
    }

    /// Returns the protocol's name for the encoding.
    pub(super) fn kind(self) -> PositionEncodingKind {
        match self {
            PositionEncoding::Utf8 => PositionEncodingKind::UTF8,
            PositionEncoding::Utf16 => PositionEncodingKind::UTF16,
        }
    }

    /// Returns the length of `character` in this encoding.
    fn length(self, character: char) -> usize {
        match self {
            PositionEncoding::Utf8 => character.len_utf8(),
            PositionEncoding::Utf16 => character.len_utf16(),
        }
    }
}

/// The text of a file, front matter included, with the place where each of its lines starts:
/// it converts between the positions of the protocol and the byte offsets counted from the
/// top of the file.
pub(super) struct Lines {
    text: Arc<str>,
    encoding: PositionEncoding,
    /// The byte offset at which each line starts; the first is 0.
    starts: Vec<usize>,
}

impl Lines {
    /// Returns the lines of `text`, the whole text of a file, for positions counted in
    /// `encoding`.
    pub(super) fn new(text: Arc<str>, encoding: PositionEncoding) -> Lines {
        let bytes = text.as_bytes();
        let ends = (0..bytes.len()).filter(|&at| match bytes[at] {
            b'\n' => true,
            // The CR of a CRLF ends no line itself.
            b'\r' => bytes.get(at + 1) != Some(&b'\n'),
            _ => false,
        });
        let starts = std::iter::once(0).chain(ends.map(|at| at + 1)).collect();
        Lines { text, encoding, starts }
    }

    /// Returns the position of the byte offset `offset`. An offset inside a character gives
    /// the position of the character; one inside a line end, that of the end of the line; one
    /// after the end of the text, that of the end of the text.
    pub(super) fn position(&self, offset: usize) -> Position {
        let line = self.starts.partition_point(|&start| start <= offset) - 1;
        let start = self.starts[line];
        let before = self.line(line).char_indices().take_while(|(at, character)| start + at + character.len_utf8() <= offset);
        let character: usize = before.map(|(_, character)| self.encoding.length(character)).sum();
        let narrow = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
        Position { line: narrow(line), character: narrow(character) }
    }

    /// Returns the byte offset of `position`. As the protocol asks, a character after the end
    /// of the line gives the end of the line. A position inside a character gives the start of
    /// the character, and a line after the last one gives the end of the text.
    pub(super) fn offset(&self, position: Position) -> usize {
        let line = position.line as usize;
        let Some(&start) = self.starts.get(line) else { return self.text.len() };
        let mut left = position.character as usize;
        let before = self.line(line).chars().take_while(|&character| {
            let length = self.encoding.length(character);
            let whole = length <= left;
            left = left.saturating_sub(length);
            whole
        });
        start + before.map(char::len_utf8).sum::<usize>()
    }

    /// Returns the text.
    pub(super) fn text(&self) -> &str {
        &self.text
    }

    /// Returns the byte offset of the end of the text.
    pub(super) fn end(&self) -> usize {
        self.text.len()
    }

    /// Returns the byte offset of the end of the line that holds the byte offset `offset`, before
    /// its line end.
    pub(super) fn end_of_line(&self, offset: usize) -> usize {
        let line = self.starts.partition_point(|&start| start <= offset) - 1;
        self.starts[line] + self.line(line).len()
    }

    /// Returns the byte offset after the character at `offset`, or `None` at the end of the
    /// text. `offset` must be the start of a character or the end of the text.
    pub(super) fn after(&self, offset: usize) -> Option<usize> {
        self.text[offset..].chars().next().map(|character| offset + character.len_utf8())
    }

    /// Returns the range that the bytes `range` cover.
    pub(super) fn range(&self, range: Range<usize>) -> lsp_types::Range {
        lsp_types::Range::new(self.position(range.start), self.position(range.end))
    }

    /// Returns the byte offset of a place in the front matter, for which the host gives the
    /// line `line` and the column `column` alone, both counted from 1, the column in bytes. A
    /// column after the end of the line gives the end of the line, and a line after the last
    /// one gives the end of the text.
    pub(super) fn offset_of_place(&self, line: usize, column: usize) -> usize {
        let line = line.saturating_sub(1);
        let Some(&start) = self.starts.get(line) else { return self.text.len() };
        start + column.saturating_sub(1).min(self.line(line).len())
    }

    /// Returns the text of the line `line`, counted from 0, without its line end. The line
    /// must exist.
    fn line(&self, line: usize) -> &str {
        let end = self.starts.get(line + 1).copied().unwrap_or(self.text.len());
        self.text[self.starts[line]..end].trim_end_matches(['\r', '\n'])
    }
}

/// Returns the range of bytes, counted from the top of its file, that `span` covers.
/// `contents` are the contents of the files of the build that made `span`. Returns `None`
/// when `span` is not in the content of one of these files: a text of the metadata, or a
/// text that the library made ([`ContentOffsets::offset_of`]).
pub(super) fn range_in_file(contents: &ContentOffsets, span: &FlmSpan) -> Option<Range<usize>> {
    let start = contents.offset_of(span.source())?;
    Some(start + span.start()..start + span.end())
}

/// Returns the byte offset in `source` of the byte offset `offset` of its file, the inverse of
/// [`range_in_file`]. The end of the content counts as inside it. Returns `None` when `source`
/// does not hold the content of its file, and when `offset` is not in the content: it is in
/// the front matter, or after the end of the file.
pub(super) fn offset_in_content(contents: &ContentOffsets, source: &FlmSource, offset: usize) -> Option<usize> {
    let offset = offset.checked_sub(contents.offset_of(source)?)?;
    (offset <= source.content().len()).then_some(offset)
}

#[cfg(test)]
mod tests {
    use flm_host::files::MemoryFiles;
    use flm_core::progress::Scope;
    use flm_host::session::{Input, Request, build, prepare};
    use serde_json::{from_value, json};

    use super::*;

    /// Checks the way from the span of a command, on a line with characters outside ASCII and
    /// outside the Basic Multilingual Plane below a front matter, to its positions in both
    /// encodings and back, in a file with the line ends LF and in one with CRLF.
    #[test]
    fn a_span_below_a_front_matter_has_its_position_in_both_encodings() {
        let encoding = |offered| PositionEncoding::offered_by(&from_value(offered).unwrap());
        let utf8 = encoding(json!({"general": {"positionEncodings": ["utf-16", "utf-8"]}}));
        let utf16 = encoding(json!({}));
        assert_eq!((utf8.kind().as_str(), utf16.kind().as_str()), ("utf-8", "utf-16"));

        for line_end in ["\n", "\r\n"] {
            let text = ["---", "title: é𝄞", "---", "First.", "é𝄞 \\typo 𝄞.", ""].join(line_end);
            let mut request = Request::new(Input::File(String::from("main.flm")));
            request.profile = Some(String::from(flm_core::stdlib::CHECK_WORKFLOW));
            let files = Arc::new(MemoryFiles::new().with("main.flm", &text));
            let built = build(&prepare(request, files, &[], &Scope::none()).unwrap(), &Scope::none()).unwrap();
            let [problem] = built.diagnostics.as_slice() else { panic!("{:?}", built.diagnostics) };
            let span = problem.span();

            let contents = &built.content_offsets;
            let range = range_in_file(contents, span).unwrap();
            assert!(text[range.clone()].starts_with("\\typo"), "{range:?}");
            assert_eq!(offset_in_content(contents, span.source(), range.start), Some(span.start()));
            assert_eq!(offset_in_content(contents, span.source(), 0), None);

            // `é` is two bytes and one UTF-16 code unit, `𝄞` four and two.
            for (encoding, before, clef) in [(utf8, 7, 4), (utf16, 4, 2)] {
                let lines = Lines::new(Arc::from(text.as_str()), encoding);
                let start = Position::new(4, before);
                assert_eq!(lines.position(range.start), start);
                assert_eq!(lines.offset(start), range.start);
                // The end of the line, after the second `𝄞`, for a character past it too.
                let end = Position::new(4, before + 6 + clef + 1);
                let end_offset = range.start + "\\typo 𝄞.".len();
                assert_eq!(lines.position(end_offset), end);
                assert_eq!(lines.position(end_offset + line_end.len() - 1), end);
                assert_eq!(lines.offset(Position::new(4, u32::MAX)), end_offset);
                // Inside the first `𝄞`.
                assert_eq!(lines.offset(Position::new(4, before - 2)), range.start - "𝄞 ".len());
                // The title's `𝄞`, by the line and the column in bytes of the front matter.
                assert_eq!(lines.offset_of_place(2, 10), text.find('𝄞').unwrap());
                assert_eq!(lines.position(text.len()), Position::new(5, 0));
            }
        }
    }
}
