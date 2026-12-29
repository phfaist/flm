//! Positions in the files of a document: the types that the modules of this crate share to say
//! where something is.
//!
//! - [`Place`]: a line and a column in a file, for instance those at which a value of a front
//!   matter is written.
//! - [`Problem`]: a problem that stopped the work, with its file and its place when they are
//!   known.
//! - [`ContentOffsets`]: where the content of each parsed file starts, with which a position
//!   in the content is counted from the top of the file.
//!
//! The module [`report`](crate::report) formats a [`Problem`], and counts the places of a
//! diagnostic with the [`ContentOffsets`] of a build. A host that reads the files of its
//! documents itself, with or without a front matter, can make both values without the other
//! modules of this crate.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use flm_core::lang::FlmSource;

/// A place in a file: its line and its column, both counted from 1, the column in bytes. It
/// is displayed as `line:column`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Place {
    /// The line, counted from 1 at the top of the file.
    pub line: u32,
    /// The column, counted from 1 at the start of the line, in bytes.
    pub column: u32,
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.column)
    }
}

/// A problem that stopped [`prepare`](crate::session::prepare) or [`build`](crate::session::build)
/// before the document was processed: the message, and the file and the place of the problem
/// when they are known.
/// [`crate::report::problem`] formats a problem as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The file that contains the problem, if any.
    pub file: Option<String>,
    /// The place of the problem in the file, if known.
    pub place: Option<Place>,
    /// The message.
    pub detail: String,
}

/// The content of each file the library parsed, by the file's name: where the content starts
/// in the file, and its text. [`Record::of_diagnostic`](crate::report::Record::of_diagnostic)
/// reads it to count the byte offsets of a diagnostic's places from the top of each file.
///
/// The library parses a file's content, the text below its front matter, into a source of
/// its own, and counts the byte offsets of a place in that source from the start of the
/// content. The content starts after the front matter's closing `---` line
/// ([`Split::content_offset`](crate::seed::Split::content_offset)). The library also parses,
/// under the file's name, texts that are not the file's content: the texts of the document's
/// metadata, written in the front matter, and the heading that a file included with `\input`
/// opens with, made from the file's title. A place in such a text gets no byte offset, since
/// the library counts its byte offsets from the start of that text
/// ([`ContentOffsets::offset_of`]).
/// [`session::build`](crate::session::build) records the content of the input and of every
/// file it included ([`Built::content_offsets`](crate::session::Built::content_offsets)).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContentOffsets {
    files: BTreeMap<String, FileContent>,
}

/// The content of one file, as [`ContentOffsets`] records it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FileContent {
    /// The byte offset in the file at which the content starts.
    offset: usize,
    /// The line of the file at which the content starts, counted from 1.
    line: usize,
    /// The content's text.
    text: Arc<str>,
}

impl ContentOffsets {
    /// Returns an empty list, with which no place gets a byte offset.
    pub fn new() -> ContentOffsets {
        ContentOffsets::default()
    }

    /// Records the content of the file `file`: its text `content`, the byte offset `offset` in
    /// the file at which it starts, and the line `line` of the file at which it starts, counted
    /// from 1. It replaces what was recorded for that file. `file` is the file's name as a
    /// diagnostic shows it: the canonical path of the source the library parses the content
    /// into. For a file split by [`seed::split`](crate::seed::split), the three values are
    /// [`content`](crate::seed::Split::content),
    /// [`content_offset`](crate::seed::Split::content_offset) and
    /// [`content_line`](crate::seed::Split::content_line).
    pub fn insert(&mut self, file: impl Into<String>, content: &str, offset: usize, line: u32) {
        self.files.insert(file.into(), FileContent { offset, line: line as usize, text: Arc::from(content) });
    }

    /// Records every file of `other`, replacing what was recorded for the same files.
    pub fn extend(&mut self, other: ContentOffsets) {
        self.files.extend(other.files);
    }

    /// Returns the byte offset in its file at which the text of `source` starts, when
    /// `source` holds the content recorded for that file: its canonical path is the file's
    /// name, its text is the content, and its first character is at the line and the column
    /// where the content starts (the content's first line, column 1). The byte offset in the
    /// file of a place in `source` is then its byte offset in `source` plus the offset
    /// returned, and it agrees with the place's line and column. Returns `None` for any
    /// other source.
    pub fn offset_of(&self, source: &FlmSource) -> Option<usize> {
        let content = self.files.get(source.origin().canonical_path()?)?;
        let holds = source.line_number_offset() == content.line
            && source.column_number_offset() == 1
            && source.content() == &*content.text;
        holds.then_some(content.offset)
    }
}
