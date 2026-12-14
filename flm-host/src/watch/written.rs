//! The files of the watch loop's builds written to disk (cargo feature `watch`): the record
//! that the program running the preview keeps on disk of what it serves, as `flm watch -o
//! OUTPUT` writes it.
//!
//! A watch loop set to write its files ([`Watch::writing_to`](super::Watch::writing_to))
//! is given a place: the folder of a [`DiskSink`] and the naming of the files, the pair that
//! [`disk_destination`](crate::output::disk_destination) gives for a path. Its builds name
//! their files by that naming, and compute the address of a file outside the output from
//! that folder ([`OutputFolder::address_of`](crate::output::OutputFolder::address_of)), as
//! `flm render -o` does. After a build hands over its output, the files are written as an
//! export writes its own ([`export`](super::export)): the watch loop keeps the deliveries of
//! the build in memory; once the build has ended, it checks them against the files that the
//! build read, and then hands each delivery to the [`DiskSink`]. The outcome comes with the
//! build ([`Built::written`](super::Built::written)).
//!
//! **When nothing is written.** A build that is cancelled, that stops at its preparation or
//! at the document's errors, or whose output cannot be produced, hands over no output and
//! writes nothing: the files on disk stay those of the last build written. A build type that
//! declares no output writes nothing either. A file of the build that is a file that the
//! build read, the same file on disk whatever path reaches it, is not written over, and
//! nothing of the build is written ([`WriteError::ReadByBuild`]): such a write would change
//! a file of the document, and start a build.

use std::fmt;
use std::path::PathBuf;

use flm_core::progress::Scope;

use super::export::first_line;
use crate::files::system::to_system;
use crate::files::{BuildFiles, FileRead};
use crate::output::{DiskSink, NamedFile, OutputError, Sink};

/// The files of a build written to disk ([`Built::written`](super::Built::written)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    /// The folder the files were written into, as the host writes paths ([`crate::files`]),
    /// resolved against the program's current folder when the session request gives it
    /// ([`OutputFolder::current`](crate::output::OutputFolder::current)).
    pub folder: String,
    /// The path of each file written, relative to `folder`, each once, in the order written.
    pub files: Vec<String>,
}

/// Why the files of a build were not written, or not all of them. Its `Display` text is one
/// line for a reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteError {
    /// A file of the build is a file that the build read: their canonical paths are equal.
    /// Nothing is written.
    ReadByBuild {
        /// The file's path, as the host writes paths: the folder of the place joined with
        /// the file's path in it.
        path: String,
    },
    /// The sink could not write some of the files ([`DiskSink`]).
    NotWritten {
        /// What could not be written.
        errors: Vec<OutputError>,
    },
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WriteError::ReadByBuild { path } => {
                write!(f, "Invalid output file ‘{path}’: the document's build reads this file")
            }
            WriteError::NotWritten { errors } => {
                let detail: Vec<&str> = errors.iter().map(|error| first_line(&error.detail)).collect();
                f.write_str(&detail.join("; "))
            }
        }
    }
}

impl std::error::Error for WriteError {}

/// The place at which a watch loop writes the files of its builds: the sink, and the
/// program's current folder, against which the paths of the sink and of the files read are
/// resolved.
#[derive(Debug, Clone)]
pub(super) struct Destination {
    /// The sink, which writes under the place's folder.
    pub(super) sink: DiskSink,
    /// The program's current folder, as the session request gives it.
    pub(super) current: String,
}

impl Destination {
    /// Writes `deliveries`, the deliveries of a build that read `files_read`, through the
    /// sink, unless a file of them is a file that the build read ([`read_by_build`]).
    pub(super) fn write(&self, deliveries: &[Vec<NamedFile>], files_read: &[FileRead]) -> Result<Written, WriteError> {
        let folder = self.sink.location();
        if let Some(file) = read_by_build(&self.current, folder, deliveries.iter().flatten(), files_read) {
            return Err(WriteError::ReadByBuild { path: BuildFiles::resolve(folder, &file.path) });
        }
        let mut errors = Vec::new();
        for delivery in deliveries {
            if let Err(failed) = self.sink.receive(delivery, &Scope::none()) {
                errors.extend(failed);
            }
        }
        if !errors.is_empty() {
            return Err(WriteError::NotWritten { errors });
        }
        let mut files: Vec<String> = Vec::new();
        for file in deliveries.iter().flatten() {
            if !files.contains(&file.path) {
                files.push(file.path.clone());
            }
        }
        Ok(Written { folder: BuildFiles::resolve(&self.current, folder), files })
    }
}

/// The first of `files`, to be written into the folder `folder`, that is a file that the
/// build read (`files_read`, those found); `None` when there is none. Both are the same
/// file of the disk whatever path reaches each (a symbolic link, `..`, another letter case):
/// their canonical paths are equal. A file to write that does not exist replaces none. The
/// paths are resolved against the program's current folder `current`.
pub(super) fn read_by_build<'f>(
    current: &str,
    folder: &str,
    files: impl IntoIterator<Item = &'f NamedFile>,
    files_read: &[FileRead],
) -> Option<&'f NamedFile> {
    let canonical =
        |path: &str| to_system(&BuildFiles::resolve(current, path)).ok().and_then(|path| std::fs::canonicalize(path).ok());
    let read: Vec<PathBuf> = files_read.iter().filter(|read| read.found).filter_map(|read| canonical(&read.path)).collect();
    files
        .into_iter()
        .find(|file| canonical(&BuildFiles::resolve(folder, &file.path)).is_some_and(|written| read.contains(&written)))
}
