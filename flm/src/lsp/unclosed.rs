//! This module builds a document again with the constructs closed that are still open at the cursor,
//! for the completion of an argument that the author has not finished.
//!
//! While an author types `\ref{sec:`, the closing brace is often missing. The parser then reads the
//! rest of the file as the content of the argument, so the build contains none of the labels
//! defined below the cursor. For a completion, the position of the cursor is known, and the author
//! most likely has not typed the closing brace yet. The function [`closed_at`] therefore inserts the
//! missing closing delimiter at the cursor, and builds the document with this text.
//!
//! **When.** Only when the argument at the cursor is itself not closed. In `\emph{See \ref{sec:}`, the
//! argument of `\ref` is closed, and a delimiter inserted at the cursor would become a part of the
//! label.
//!
//! The name of an environment (`\begin{enu`) is completed in the same way ([`open_begin`]).
//!
//! **What is inserted.** The diagnostics of the build specify which constructs extend to the end of
//! the file because their end is missing: groups, environments, and arguments with a terminator. Of
//! those that begin before the cursor, the innermost is closed first. If others are still open
//! in the new build, the next one is closed too, up to [`BUILDS`] builds. Closing all of them at once
//! would be wrong. For instance, the build of the following text reports that both `\ref` and
//! `enumerate` are open, because the argument of `\ref` contains the `\end`:
//!
//! ```text
//! \begin{enumerate}
//! \item See \ref{sec:
//! \end{enumerate}
//! ```
//!
//! **What the build is used for.** Only the answer to the request is computed from it. The problems,
//! the outline and the other answers are those of the text as it is. The text before the cursor is
//! the same in both, so the offsets up to the cursor are valid in both.

use flm_core::lang::FlmDiagnostic;
use flm_core::techy::core::constructs::{
    MissingArgumentTerminator, MissingEnvironmentTerminator, MissingTerminatorFound, UnclosedGroup,
    UnclosedGroupFound,
};
use flm_core::techy::latexlike::MalformedBegin;

use super::documents::Finished;
use super::positions::range_in_file;
use super::requests::FileBuilds;
use super::texts::RealPath;

/// The number of builds made at most for one request, and thus of constructs closed.
const BUILDS: usize = 3;

/// Returns the build of the document of `build` in which the constructs that are open at the byte
/// offset `offset` of the file are closed there. `begin` is the offset at which the command or the
/// environment begins whose argument or name contains `offset`. Returns `None` when these are closed, and
/// when the document cannot be processed with the constructs closed.
///
/// The builds are made on the current thread, without the network ([`rebuilds`](super::rebuilds)).
pub(super) fn closed_at(asked: &FileBuilds<'_>, build: &Finished, begin: usize, offset: usize) -> Option<Finished> {
    let text = asked.documents.text_of(asked.file)?;
    let (before, after) = text.split_at_checked(offset)?;
    let mut inserted = String::new();
    let mut closed: Option<Finished> = None;
    let mut last_start = None;
    for _ in 0..BUILDS {
        let Some((start, end)) = innermost_open(closed.as_ref().unwrap_or(build), asked.file, offset) else { break };
        let is_wanted = match last_start {
            // The delimiter of an argument is after the beginning of its command.
            None => begin < start,
            // Otherwise the last insertion had no effect, for instance in a comment.
            Some(last) => start < last,
        };
        if !is_wanted {
            break;
        }
        last_start = Some(start);
        inserted.push_str(&end);
        let Some(next) = asked.documents.build_with(build, asked.file, format!("{before}{inserted}{after}")) else {
            break;
        };
        closed = Some(next);
    }
    closed
}

/// Returns the byte offset of the `\begin` whose group for the name of the environment is open at the byte
/// offset `offset` of the file, on the same line. Without the closing delimiter of this group, the
/// parser reports a malformed `\begin`, and reads the group as an ordinary one, so the
/// [`place`](super::place) at the cursor is not in a name.
pub(super) fn open_begin(asked: &FileBuilds<'_>, build: &Finished, offset: usize) -> Option<usize> {
    let (group, _) = innermost_open(build, asked.file, offset)?;
    let text = asked.documents.text_of(asked.file)?;
    if text.get(group..offset)?.contains('\n') {
        return None;
    }
    build.built.outcome.as_ref().ok()?.iter().find_map(|diagnostic| {
        let malformed = diagnostic.data().downcast_ref::<MalformedBegin>()?;
        let span = diagnostic.span();
        if RealPath::of_source(span.source()).as_ref() != Some(asked.file) {
            return None;
        }
        let start = range_in_file(&build.built.content_offsets, span)?.start;
        (start + malformed.command.len() == group).then_some(start)
    })
}

/// Returns the innermost construct of the file `file` that begins before the byte offset `offset`
/// and extends to the end of the file because its end is missing in `build`: the offset at which it
/// begins, and the text that ends it.
fn innermost_open(build: &Finished, file: &RealPath, offset: usize) -> Option<(usize, String)> {
    let diagnostics = build.built.outcome.as_ref().ok()?;
    let open = diagnostics.iter().filter_map(|diagnostic| {
        let end = missing_end(diagnostic)?;
        let span = diagnostic.span();
        let is_in_file = RealPath::of_source(span.source()).as_ref() == Some(file);
        let start = is_in_file.then(|| range_in_file(&build.built.content_offsets, span)).flatten()?.start;
        (start < offset).then_some((start, end))
    });
    open.max_by_key(|(start, _)| *start)
}

/// Returns the text that ends the construct about which `diagnostic` reports that its end is missing
/// at the end of the file, or `None` for any other diagnostic.
fn missing_end(diagnostic: &FlmDiagnostic) -> Option<String> {
    let data = diagnostic.data();
    if let Some(group) = data.downcast_ref::<UnclosedGroup>() {
        return (group.found == UnclosedGroupFound::EndOfInput).then(|| group.expected_close.clone());
    }
    if let Some(environment) = data.downcast_ref::<MissingEnvironmentTerminator>() {
        let is_open = environment.found == MissingTerminatorFound::EndOfInput;
        return is_open.then(|| format!("\\end{{{}}}", environment.environment));
    }
    let argument = data.downcast_ref::<MissingArgumentTerminator>()?;
    (argument.found == MissingTerminatorFound::EndOfInput).then(|| argument.terminator.clone())
}
