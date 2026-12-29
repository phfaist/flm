//! This module implements the command `flm lsp`, a *language server* for FLM documents. A
//! *client* (a text editor, or a program that runs an AI agent) starts the server, and
//! exchanges messages with it over the standard input and the standard output of the process,
//! in the Language Server Protocol. The module is compiled under the cargo feature `lsp`.
//!
//! This module defines the arguments of the command ([`LspArgs`]) and the function that runs
//! it ([`run`]). The function sets up the signals and the standard streams, and returns the
//! exit status. The submodules are the following:
//!
//! - [`server`] contains the state of the server and handles the messages of the client. It
//!   works over any connection, so that a test can use a connection in memory.
//! - [`documents`] manages the documents that are built, each with its own watch loop.
//! - [`requests`] handles the requests about a file, which wait for the builds of the
//!   documents that contain the file.
//! - [`outline`], [`hover`], [`references`] and [`completion`] compute the answers to these
//!   requests. The answer to a request for a definition is computed in [`references`].
//! - [`problems`] collects the problems of the documents, and lists them by file for the
//!   client.
//! - [`texts`] stores the texts of the open files. The builds read these texts in place of
//!   the files on the disk.
//! - [`place`] finds the command, argument, key or value at a position of a document.
//! - [`points`] finds the reference point that a label or a term at a position refers to, the
//!   place where it is defined, and the references to it.
//! - [`values`] finds the values that an author can write in an argument with a role.
//! - [`rebuilds`] builds a document from a changed text, to answer requests while the text of the
//!   author has an error: with another front matter when that of the document has one, or with the
//!   text that [`unclosed`] gives.
//! - [`unclosed`] closes an argument at the cursor, for the completion of an argument whose closing
//!   delimiter is missing.
//! - [`positions`] converts between the positions of the protocol and byte offsets.
//! - [`locations`] converts places in the files of the documents into the locations of the
//!   protocol.
//!
//! Only the messages of the protocol are written on standard output. While the command runs,
//! a thread of the connection holds the lock of standard output, so nothing else may write on
//! it. As with every command, the log lines and the errors of the program are written on
//! standard error.

mod completion;
mod documents;
mod hover;
mod locations;
mod outline;
mod place;
mod points;
mod positions;
mod problems;
mod references;
mod rebuilds;
mod requests;
mod server;
#[cfg(test)]
mod tests;
mod texts;
mod unclosed;
mod values;

use std::num::NonZeroU64;
use std::path::PathBuf;
use std::sync::Arc;

use clap::{Args, ValueEnum};
use flm_host::bundled::Bundled;
use flm_host::cache::cachette::Manager;
use flm_host::host_programs::stop_running_programs;
use flm_host::session::Request;
use lsp_server::Connection;

use crate::services::HelpPages;
use crate::signals::{OnInterrupt, stop_programs_on_signals};
use crate::{BuildArgs, CANNOT_START, Carried, DONE, ProgramLog, reporter};
use documents::BuildSetup;

/// Exit status 1 of `flm lsp`: the session ended in another way than by the request
/// `shutdown` followed by the notification `exit`.
const NOT_SHUT_DOWN: u8 = 1;

/// The arguments of the command `flm lsp`.
///
/// The option `--network` specifies when the builds may use the network. The other options
/// have the same meaning as for `flm check` ([`BuildArgs`]). One server processes several
/// documents, so there are no options for the packages or the settings of a document. The
/// author writes them in the front matter of the document.
#[derive(Debug, Clone, Default, Args)]
pub struct LspArgs {
    /// When the server may use the network, to fetch the details of cited works and to
    /// download files.
    ///
    /// Without the network, the server uses the records and the files stored in the cache by
    /// earlier builds. It reports a missing record or file as a problem of the document.
    #[arg(long = "network", value_name = "WHEN", value_enum, default_value_t)]
    pub network: NetworkUse,
    /// A folder in which extensions are looked for, before the folders listed in `FLMPATH`
    /// and the folder `~/.flm/extensions`. Can be repeated.
    ///
    /// The extension NAME is the file `NAME.yaml` or `NAME/flmextension.yaml` in one of
    /// these folders. Each folder given must exist. Default: the folder `_flmextensions` in
    /// the folder of each document.
    #[arg(long = "extensions-dir", value_name = "DIR")]
    pub extensions_dirs: Vec<PathBuf>,
    /// Print on standard error the network requests sent to fetch the details of cited
    /// works, and the informational log lines of extensions. The warnings and errors of
    /// extensions are printed without `-v`.
    #[arg(short = 'v', long = "verbose")]
    pub verbose: bool,
    /// The cache folder, in which the program stores the results of expensive work from one
    /// run to the next. Default: as for `flm check`.
    #[arg(long = "cache-dir", value_name = "DIR", conflicts_with = "no_cache")]
    pub cache_dir: Option<PathBuf>,
    /// Do not use a cache on disk: the results are kept in memory until the program ends.
    #[arg(long = "no-cache")]
    pub no_cache: bool,
    /// The size limit of the cache: a number of bytes, or a number followed by `K`, `M` or
    /// `G` for KiB, MiB or GiB, as in `--cache-max-size 500M`. Default: as for `flm check`.
    #[arg(long = "cache-max-size", value_name = "SIZE", value_parser = crate::cache::parse_size, conflicts_with = "no_cache")]
    pub cache_max_size: Option<NonZeroU64>,
}

/// The values of the option `--network` of `flm lsp`, which specifies when a build may use the
/// network.
// The names of the values are those of the command line; the documentation comments are
// their help texts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ValueEnum)]
pub enum NetworkUse {
    /// Only while every open file of the document is saved, so that no request is sent for a
    /// citation that you are still typing.
    #[default]
    OnSave,
    /// At any time, also while you are typing.
    Always,
    /// At no time.
    Never,
}

impl LspArgs {
    /// Returns the [`BuildArgs`] with which the server builds the document `input`. They are
    /// those of the command `flm check INPUT` with the options given here.
    ///
    /// The option `--network` has no counterpart in [`BuildArgs`]. Whether a build may use the
    /// network can change from one build to the next, so the server sets the field
    /// [`Request::offline`](flm_host::session::Request::offline) of the request itself.
    pub fn build_args(&self, input: PathBuf) -> BuildArgs {
        BuildArgs {
            input: Some(input),
            profile: Some(String::from(flm_core::stdlib::CHECK_WORKFLOW)),
            extensions_dirs: self.extensions_dirs.clone(),
            verbose: self.verbose,
            cache_dir: self.cache_dir.clone(),
            no_cache: self.no_cache,
            cache_max_size: self.cache_max_size,
            ..Default::default()
        }
    }

    /// Returns a function that takes the path of the primary file of a document, and returns the
    /// request for the builds of this document. The request is made from
    /// [`LspArgs::build_args`] and the extensions `bundled`.
    ///
    /// All documents share one cache, which is opened for the first document. Its maintenance
    /// then runs once, on a separate thread.
    fn requests(self, bundled: Bundled) -> impl FnMut(PathBuf) -> Result<Request, String> + Send {
        let mut cache: Option<Manager> = None;
        move |path| {
            let mut request = self.build_args(path).request(bundled)?;
            let shared = cache.get_or_insert_with(|| {
                let log = Arc::new(ProgramLog { verbose: self.verbose });
                crate::cache::maintain_in_background(request.cache.manager.clone(), log);
                request.cache.manager.clone()
            });
            request.cache.manager = shared.clone();
            Ok(request)
        }
    }
}

/// Runs the command `flm lsp` with `args` until the client ends it or the connection ends, and
/// returns the exit status. `carried` contains the compiled packages and the extensions that
/// are included in the program. The exit status is:
///
/// - 0 ([`DONE`]) after the request `shutdown` followed by the notification `exit`;
/// - 1 ([`NOT_SHUT_DOWN`]) when the session ends in any other way: the client sends `exit`
///   without `shutdown`, or the connection is closed or fails before `exit`;
/// - 2 ([`CANNOT_START`]) when the handling of the signals cannot be set up.
///
/// The programs that extensions run are stopped before the function returns, and also when a
/// signal ends the process ([`crate::signals`]); an interrupt ends the process as it ends
/// `flm check`. A failure of the connection (a message that is not one of the protocol, a
/// stream that cannot be read or written) is reported as an error on standard error.
pub(crate) fn run(args: LspArgs, carried: Carried) -> u8 {
    if let Err(error) = stop_programs_on_signals(OnInterrupt::EndBySignal) {
        reporter().error(&format!("Failed to set up signal handling: {error}"));
        return CANNOT_START;
    }
    let (connection, threads) = Connection::stdio();
    let network = args.network;
    let help = HelpPages::as_plain_text(&carried);
    let setup = BuildSetup { request: Box::new(args.requests(carried.bundled)), packages: carried.packages, network };
    let shut_down = server::serve(connection, setup, help, requests::FILE_REQUESTS);
    stop_running_programs();
    // The threads of the connection end with it: the reader has read `exit` or the end of
    // the input, or failed, and the writer has no more sender.
    if let Err(error) = threads.join() {
        reporter().error(&format!("Failed to communicate with the client: {error}"));
    }
    if shut_down { DONE } else { NOT_SHUT_DOWN }
}
