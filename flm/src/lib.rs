//! This crate provides `flm`, the command-line program of FLM. The library of the crate
//! contains the whole command line, so that you can build a program of your own that runs
//! the same commands with additional compiled packages.
//!
//! FLM is a LaTeX-like markup language. The library [`flm_core`] transforms the text of a
//! document into outputs, such as an HTML page, plain text or a LaTeX document. The host
//! library [`flm_host`] reads the document and its settings from files, runs `flm_core`,
//! and writes the outputs to files. This crate parses the command line, calls `flm_host`,
//! writes the results and the problems found on the standard streams, and returns the exit
//! status of the process.
//!
//! The guide chapter "The flm command-line tool", in the documentation of `flm_core`,
//! describes every command and option of the program, with examples.
//!
//! # Commands
//!
//! The program has the following commands, and a short form. For each command except `flm dump`,
//! the arguments are parsed into the type given in parentheses below, and [`Cli`] is the
//! whole parsed command line.
//!
//! - `flm render INPUT` renders a document and writes its outputs to standard output, or
//!   to the file or the folder given with `-o` ([`RenderArgs`]).
//! - `flm check INPUT` reports the problems of a document and writes no output
//!   ([`BuildArgs`]).
//! - `flm app [INPUT…]` opens documents in the desktop app of FLM, with the options `-p`
//!   and `-O` ([`DocumentOptions`]) given, and ends once the app is started; with no
//!   document, it opens the app ([`AppArgs`]). The environment variable `FLM_APP` gives the
//!   app's program, in place of the app installed on this system.
//! - `flm watch INPUT` starts the live preview ([`WatchArgs`]). By
//!   default, the preview builds the document with the profile `html`, into an HTML page;
//!   another profile can be selected with `-p` or with the key `default_profile` of the
//!   front matter. The program opens the preview in a browser, unless `--no-browser` is
//!   given, and builds the document again whenever a file that the document reads changes.
//!   With `--no-server`, no preview is served: the program builds the document after each
//!   change and prints the outcome of each build. With `-o OUTPUT`, with a server or
//!   without one, the files of each build are written at OUTPUT, as `flm render -o OUTPUT`
//!   writes them. With `--final`, the program builds final files, with the defaults of
//!   `flm render`: no preview is served, the pages carry no place in the source unless the
//!   document's own settings ask for it, and each build stops at the document's errors.
//! - `flm lsp` runs a language server, a program that an editor or an AI agent starts and
//!   that communicates with it over standard input and output, with the Language Server
//!   Protocol ([`LspArgs`]). For the FLM files that are open in the editor, the server
//!   sends the problems that `flm check` reports, and provides the documentation of
//!   commands, the definitions of labels and terms and the references to them, the outline
//!   of a file, and completions. The command exists under the cargo feature `lsp`.
//! - `flm schema` prints the JSON Schema of the manifest of an extension or of the front
//!   matter of a document, with which a text editor can check these files ([`SchemaArgs`]).
//! - `flm info [PATH…]` describes the environment in which a document is processed (the
//!   packages, the features and the commands defined in them, the settings and the
//!   workflows) as pages of documentation, printed as text or as JSON ([`InfoArgs`]).
//! - `flm cache list` and `flm cache clean` list and remove the data of the program's
//!   cache, in which `flm render`, `flm check`, `flm watch` and `flm lsp` keep the results
//!   of costly work ([`CacheArgs`]).
//! - `flm dump FILE` processes one file with `flm_core` alone and prints one view of the
//!   result as JSON, for inspection. The module [`dump`] describes its arguments and exit
//!   statuses.
//!
//! The short form `flm [--json-messages] INPUT [-p PROFILE] [-O FEATURE.KEY=VALUE]… [-o
//! OUTPUT]` is a command line whose first argument is not a command name. It accepts these
//! options alone, and refuses every other one with status 2. With `-o`, it runs `flm render
//! INPUT -o OUTPUT`. Without `-o`, the input must be a file that can be read, and the key
//! `open_in` of the author's settings file, `~/.flm/settings.json`, chooses: with `"watch"`,
//! `flm watch INPUT` runs; with `"app"`, the document is handed to the desktop app, as `flm
//! app INPUT` does, and when the app is not available, an error says why and `flm watch
//! INPUT` runs; without the key, the document is handed to the app when it is available,
//! else a warning says why it is not used and `flm watch INPUT` runs. The `-p` and `-O` given
//! go to the command or to the app. The app is available when the program works with it
//! ([`Carried::works_with_app`]), the app is found and starts, and a screen can be reached:
//! the process does not run in an SSH session and, on Linux, the variable `DISPLAY` or
//! `WAYLAND_DISPLAY` is set. A program that does not work with the app runs `flm watch
//! INPUT`, with no warning and no error.
//!
//! # Running the command line from a program of your own
//!
//! [`run`] runs the program on a list of command-line arguments and returns the exit
//! status. Its second argument, a [`Carried`] value, lists what the executable carries:
//!
//! - [`Carried::packages`] contains the compiled packages ([`PackageFactory`] values) that
//!   the program carries in addition to the packages `std` and `math-passthrough`, which
//!   `flm_host` always provides. A document uses such a package when it lists the name of
//!   the package under `use` in its front matter.
//! - [`Carried::bundled`] contains the extensions that are compiled into the program.
//!   [`shipped_extensions`] returns the extensions shipped with FLM.
//! - [`Carried::works_with_app`] tells whether the program works with the desktop app,
//!   which carries the packages of the host and the extensions shipped with FLM alone. The
//!   command `flm app` needs it, and the short form `flm INPUT` opens a document in the app
//!   only with it.
//!
//! The `main` function of the `flm` binary calls `run` with no additional package, and
//! works with the desktop app. A program that carries packages of its own has the same
//! form, and does not work with the app:
//!
//! ```no_run
//! use std::process::ExitCode;
//!
//! fn main() -> ExitCode {
//!     // The factories of the program's own packages.
//!     let packages = Vec::new();
//!     let carried = flm::Carried { packages, bundled: flm::shipped_extensions(), works_with_app: false };
//!     flm::run(std::env::args_os().skip(1), carried)
//! }
//! ```
//!
//! The example `own_package` of this crate is such a program: it carries the package
//! `shout`, which defines the macro `\shout`.
//!
//! # Showing the live preview in a program of your own
//!
//! The module [`preview`] holds the live preview of one document as `flm watch` runs it:
//! the watch loop, which builds the document after each change of its files, and the
//! server, which serves the builds and the preview's pages on this machine.
//! [`preview::Preview`] starts it from build arguments ([`BuildArgs`], which a program
//! makes from its default value) and runs it on the calling thread until its handle stops
//! it. It prints none of the lines of `flm watch` and handles no signal: `flm watch` runs
//! on it and prints what the terminal shows, and a program that shows the preview in
//! windows of its own runs one preview per document, each on a thread of its own. The log
//! lines of a build and of the cache are written on standard error, as `flm watch` writes
//! them.
//!
//! # Installing the program, and its cargo features
//!
//! `cargo install flm` installs the program from the crates.io registry, once the crate is
//! published there, and `cargo install --path flm` installs it from a checkout of the
//! repository.
//!
//! The crate has four cargo features, all on by default:
//!
//! - `js`: the program runs extensions written in JavaScript.
//! - `wasm`: the program runs extensions compiled to WebAssembly.
//! - `bundled-extensions`: the program includes the extensions shipped with FLM, from the
//!   crate `flm-extensions`, so that a document can use them without installing them.
//! - `lsp`: the program has the command `flm lsp`.
//!
//! A program built without `js` or `wasm` refuses an extension that needs the missing
//! engine. Without `bundled-extensions`, [`shipped_extensions`] returns no extension, and
//! a document can use only the extensions installed in the folders in which the program
//! looks for extensions, such as the sibling folder `_flmextensions` of the document.
//! Without `lsp`, `lsp` is not the name of a command, and `flm lsp` is the short form for a
//! document named `lsp`.
//!
//! # Standard output and standard error
//!
//! The program writes on standard output only what the command produces: the output of
//! `flm render`, a schema, the pages of `flm info`, the messages of the protocol of `flm
//! lsp`, or the help text requested with `--help`. It writes on standard error the problems
//! found (except `flm lsp`, which sends the problems of a document to the editor), the usage
//! text for an invalid command line, and, under `-v`, log lines that describe what the
//! program does.
//!
//! While `flm render` or `flm check` builds a document, and standard error is a terminal,
//! the program shows the progress of the build on one line of standard error, which is
//! redrawn in place, as in `[########------------] 42% Converting graphics figure-3.pdf`.
//! The other lines written on standard error appear above this progress line.
//!
//! With the option `--json-messages`, the program writes JSON objects on standard error,
//! one per line, in place of text. These objects are called *records*
//! ([`flm_host::report::Record`]). The records contain the problems, the numbers of errors
//! and warnings, the log lines, the address of the live preview, the start of each build of
//! `flm watch` (`build`, with the build's number), the files of a build of `flm watch -o`
//! written to disk (`written`, with the build's number, the folder written into and the
//! files written in it, once they are written), and the progress of a build. Under this
//! option, no progress line is drawn. The option is accepted before or
//! after the name of every command except `flm dump`. The usage text for an invalid command
//! line, and everything that `flm dump` prints, are written as text in all cases.
//!
//! # Exit statuses
//!
//! `flm render`, `flm check`, `flm schema`, `flm info` and `flm cache` exit with these
//! statuses:
//!
//! - 0: the command did what was asked, possibly with warnings.
//! - 1: the command ran and reported errors. For `flm render` and `flm check`, the errors
//!   are errors in the document, an output that cannot be written, or a written output
//!   that `-V` cannot open. The status is 1 even when `--continue-with-errors` wrote the
//!   output. For `flm schema`, the file given with `-o` cannot be written. For
//!   `flm cache`, the cache cannot be read or cleaned.
//! - 2: the command could not start its work, for instance because an argument is
//!   invalid, the document cannot be read, or a name matches no package, profile or
//!   output.
//! - 3: the program itself failed. `flm schema`, `flm info` and `flm cache` also exit with
//!   3 when they cannot write on standard output.
//!
//! `flm watch` exits with 0 when Ctrl+C ends it. It exits with 2 when it cannot start, for
//! instance when the system cannot set up the watching of the files. An error in watching
//! the files while the preview runs is reported on standard error, and the preview
//! continues.
//!
//! The short form exits as the command it runs, and with 0 once it has handed the document
//! to the app. Without `-o`, it exits with 2 when the input is not a file that can be read.
//!
//! `flm app` exits with 0 once the program of the app is started, without waiting for it.
//! It exits with 2 when an input is not a readable file, when the app is not found or
//! cannot be started, or when the program does not work with the app
//! ([`Carried::works_with_app`]).
//!
//! `flm lsp` exits with 0 when the client (the editor that started it) asks it to shut down
//! and then to exit, with the request `shutdown` and the notification `exit` of the protocol.
//! It exits with 1 when the session ends in any other way: the client sends `exit` without
//! `shutdown`, or the connection is closed or fails before `exit`. It exits with 2 when it
//! cannot start.
//!
//! `flm --help` and `flm --version` exit with 0. An invalid command line, including an
//! empty one, exits with 2.
//!
//! On Unix, when a signal asks the program to end (the interrupt sent by Ctrl+C, the quit
//! signal sent by `Ctrl+\`, the hang-up sent when the terminal closes, or `SIGTERM`), the
//! program first stops the programs that extensions started, such as `latexmk` under
//! `-p pdf-latex`. Then `flm render`, `flm check`, `flm lsp` and `flm watch` end by this
//! signal, in the same way as a program that does not handle it: a shell reports the
//! status 128 plus the number of the signal, for instance 130 for Ctrl+C. For `flm watch`,
//! the interrupt is an exception: it ends `flm watch` with status 0. A signal that is
//! ignored when the program starts stays ignored, for instance the hang-up under `nohup`.

mod app;
mod args;
mod cache;
mod cache_command;
pub mod dump;
mod info;
#[cfg(feature = "lsp")]
mod lsp;
mod opener;
pub mod preview;
mod progress;
mod schema;
mod services;
mod settings;
mod short_form;
mod signals;
mod watch;

use std::ffi::OsString;
use std::io::{IsTerminal, Write};
use std::ops::ControlFlow;
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use flm_core::core::registry::PackageFactory;
use flm_core::lang::FlmDiagnostic;
use flm_core::progress::{Kind, LogLevel, LogRecord, LogSink, Observer, Scope, Sheet, Task};
use flm_host::bundled::Bundled;
use flm_host::files::system::to_system;
use flm_host::files::{BuildFiles, DiskFiles, FileRead};
use flm_host::output::{NamedFile, OutputError, Sink};
use flm_host::place::{ContentOffsets, Problem};
use flm_host::report::{self, Record, RecordSeverity};
use flm_host::session::{Built, PrepareError, PrepareErrorKind, Prepared, build, prepare};
use flm_host::watch::written::Written;

pub use args::{AppArgs, BuildArgs, Cli, Command, DocumentOptions, InfoArgs, RenderArgs, WatchArgs, default_math};
pub use cache_command::{CacheAction, CacheArgs, CacheCleanArgs, CacheListArgs};
pub use info::text_problems;
#[cfg(feature = "lsp")]
pub use lsp::{LspArgs, NetworkUse};
pub use opener::BROWSER_VARIABLE;
pub use schema::{SchemaArgs, SchemaOf};

/// Exit status 0: the command did what was asked.
const DONE: u8 = 0;
/// Exit status 1: the command ran and reported errors, for instance errors in the document,
/// an output file that cannot be written, or a written output that `-V` cannot open.
const DOCUMENT_ERRORS: u8 = 1;
/// Exit status 2: the command could not start its work, for instance because an argument
/// is invalid or the document cannot be read.
const CANNOT_START: u8 = 2;
/// Exit status 3: the program itself failed.
const PROGRAM_FAILURE: u8 = 3;

/// The command names and the options of the whole program. When the first argument is not
/// one of these, [`run`] parses the command line as the short form `flm INPUT`
/// ([`short_form`]). A leading `--json-messages` ([`JSON_MESSAGES`]) is skipped when `run`
/// looks for the first argument.
const LEADING_NAMES: &[&str] = &[
    "watch",
    "render",
    "check",
    "app",
    #[cfg(feature = "lsp")]
    "lsp",
    "schema",
    "info",
    "cache",
    "help",
    "--help",
    "-h",
    "--version",
];

/// The option that makes the program write JSON records on standard error
/// ([`Reporter::Json`]), accepted before or after the command's name.
const JSON_MESSAGES: &str = "--json-messages";

/// The form in which the program writes its messages on standard error: text for a person,
/// or JSON records. The messages are the problems found in a document, the numbers of
/// errors and warnings that end a report, the log lines, and the errors and warnings of the
/// program itself.
///
/// [`run`] selects the form once, from the option `--json-messages`, and every command
/// obtains it with [`reporter`]. The methods can be called from any thread. For instance,
/// the server of the live preview reports from its own thread the outcome of each request
/// to open the source of the document in an editor.
///
/// In the text form, each line goes through [`progress::write_line`], which removes the
/// progress line before writing the line and draws the progress line again after it.
///
/// The usage text that the parser prints for an invalid command line, and everything that
/// `flm dump` prints, are written directly, without a `Reporter`.
// One record per line on standard error, chosen by a global option: an editor or a script
// reads the problems from the stream it already captures, with no text written for a person
// to parse, standard output stays the document's, and one option serves every command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reporter {
    /// Text for a person.
    Text,
    /// One JSON record ([`Record`]) per line, selected with `--json-messages`. The first
    /// line that the process writes is a header ([`Record::meta`]).
    Json,
}

/// Whether the program writes JSON records ([`Reporter::Json`]); set by [`run`].
static JSON_RECORDS: AtomicBool = AtomicBool::new(false);

/// Whether the header of the JSON records ([`Record::meta`]) was written.
static HEADER_WRITTEN: AtomicBool = AtomicBool::new(false);

/// Returns the reporter selected by [`run`]: [`Reporter::Json`] when the command line
/// contains `--json-messages`, and [`Reporter::Text`] otherwise.
fn reporter() -> Reporter {
    if JSON_RECORDS.load(Ordering::Relaxed) { Reporter::Json } else { Reporter::Text }
}

impl Reporter {
    /// Writes `record` as one line of JSON on standard error. Before the first record of the
    /// process, writes the header ([`Record::meta`]). Standard error stays locked while the
    /// header and the record are written, so that the header is the first line even when
    /// several threads write records.
    fn record(record: &Record) {
        let mut stderr = std::io::stderr().lock();
        if !HEADER_WRITTEN.swap(true, Ordering::Relaxed)
            && let Ok(header) = serde_json::to_string(&Record::meta())
        {
            let _ = writeln!(stderr, "{header}");
        }
        if let Ok(line) = serde_json::to_string(record) {
            let _ = writeln!(stderr, "{line}");
        }
    }

    /// Reports `diagnostics`, the diagnostics of a document's run, followed by the numbers of
    /// errors and warnings among them.
    ///
    /// In the text form, writes the text of [`report::report`]. In the JSON form, writes one
    /// record for each diagnostic ([`Record::of_diagnostic`]), and then the numbers of errors
    /// and warnings as a `summary` record ([`Record::summary`]). The places in the records
    /// contain the byte offsets given by `offsets`.
    fn diagnostics(self, diagnostics: &[FlmDiagnostic], offsets: &ContentOffsets) {
        match self {
            Reporter::Text => progress::write_line(&report::report(diagnostics)),
            Reporter::Json => {
                for diagnostic in diagnostics {
                    Reporter::record(&Record::of_diagnostic(diagnostic, offsets));
                }
                Reporter::record(&Record::summary(diagnostics));
            }
        }
    }

    /// Reports one diagnostic found before the work stopped, without the numbers of errors
    /// and warnings. In the text form, writes the text of [`report::diagnostic`]. In the
    /// JSON form, writes a `diagnostic` record whose places contain no byte offset.
    fn diagnostic(self, diagnostic: &FlmDiagnostic) {
        match self {
            Reporter::Text => progress::write_line(&report::diagnostic(diagnostic)),
            Reporter::Json => Reporter::record(&Record::of_diagnostic(diagnostic, &ContentOffsets::new())),
        }
    }

    /// Reports a problem that stopped the work: as text ([`report::problem`]) or as a
    /// record ([`Record::of_problem`]).
    fn problem(self, problem: &Problem) {
        match self {
            Reporter::Text => progress::write_line(&report::problem(problem)),
            Reporter::Json => Reporter::record(&Record::of_problem(problem)),
        }
    }

    /// Reports `text`, a log line that describes what the program does. In the text form,
    /// writes `flm: TEXT`. In the JSON form, writes a `log` record with the level `info` and
    /// the source `flm`.
    fn log(self, text: &str) {
        match self {
            Reporter::Text => progress::write_line(&format!("flm: {text}")),
            Reporter::Json => Reporter::record(&Record::Log {
                level: LogLevel::Info,
                source: String::from("flm"),
                text: text.to_string(),
            }),
        }
    }

    /// Reports `record`, a log line written during a build or by an extension on its
    /// console ([`ProgramLog`]). In the text form, writes `SOURCE: TEXT` for the level
    /// `Info`, `SOURCE: warning: TEXT` for the level `Warn`, and `SOURCE: error: TEXT` for
    /// the level `Error`. In the JSON form, writes a `log` record with the level, the source
    /// and the text of the line.
    fn log_line(self, record: &LogRecord<'_>) {
        let LogRecord { level, source, text, .. } = *record;
        match self {
            Reporter::Text => match level {
                LogLevel::Error => progress::write_line(&format!("{source}: error: {text}")),
                LogLevel::Warn => progress::write_line(&format!("{source}: warning: {text}")),
                LogLevel::Info => progress::write_line(&format!("{source}: {text}")),
            },
            Reporter::Json => {
                Reporter::record(&Record::Log { level, source: source.to_string(), text: text.to_string() })
            }
        }
    }

    /// Reports `message`, a warning of the program that does not stop the command. In the
    /// text form, writes `warning: MESSAGE`. In the JSON form, writes a `problem` record
    /// with the severity `warning` and no place.
    fn warning(self, message: &str) {
        match self {
            Reporter::Text => progress::write_line(&format!("warning: {message}")),
            Reporter::Json => Reporter::record(&Record::Problem {
                severity: RecordSeverity::Warning,
                message: message.to_string(),
                place: None,
            }),
        }
    }

    /// Reports `message`, an error of the program or of its arguments. In the text form,
    /// writes `error: MESSAGE`. In the JSON form, writes a `problem` record with the
    /// severity `error` and no place.
    fn error(self, message: &str) {
        match self {
            Reporter::Text => progress::write_line(&format!("error: {message}")),
            Reporter::Json => Reporter::record(&Record::Problem {
                severity: RecordSeverity::Error,
                message: message.to_string(),
                place: None,
            }),
        }
    }

    /// Reports `url`, the address of the tools page of the live preview, when the preview
    /// starts. In the text form, writes the address in a box ([`watch::link_box`]). In the
    /// JSON form, writes a `preview-link` record.
    fn preview_link(self, url: &str) {
        match self {
            Reporter::Text => progress::write_line(&watch::link_box(url)),
            Reporter::Json => Reporter::record(&Record::PreviewLink { url: url.to_string() }),
        }
    }

    /// Reports the files of build number `number` of `flm watch -o`, once they are written
    /// (`written`). In the JSON form, writes a `written` record with the number, the folder
    /// and the files. In the text form, writes nothing.
    fn written(self, number: u64, written: &Written) {
        if self == Reporter::Json {
            let Written { folder, files } = written;
            Reporter::record(&Record::Written { number, folder: folder.clone(), files: files.clone() });
        }
    }

    /// Reports the start of build number `number` of the live preview. In the JSON form,
    /// writes a `build` record with the current time. In the text form, writes nothing.
    fn build(self, number: u64) {
        if self == Reporter::Json {
            Reporter::record(&Record::build(number, std::time::SystemTime::now()));
        }
    }
}

/// The log sink of the program, which writes log lines on standard error with
/// [`Reporter::log_line`]. The lines at the levels `Error` and `Warn` are always written,
/// and the lines at the level `Info` only under `-v`.
///
/// Every command that prepares a document sets this sink as the log sink of its request
/// ([`Request::log_sink`](flm_host::session::Request::log_sink)). The sink then receives
/// the log lines of the extensions and, for `flm render` and `flm check`, the log lines of
/// the build ([`start_sheet`]). The maintenance of the program's cache also writes its log
/// lines to this sink.
pub(crate) struct ProgramLog {
    /// Whether `-v` was given.
    pub(crate) verbose: bool,
}

impl LogSink for ProgramLog {
    fn enabled(&self, level: LogLevel) -> bool {
        level != LogLevel::Info || self.verbose
    }

    fn log(&self, record: &LogRecord<'_>) {
        if self.enabled(record.level) {
            reporter().log_line(record);
        }
    }
}

/// The kind of the root row of the progress sheet of a build of `flm render` or
/// `flm check`.
const ROOT_KIND: Kind = Kind::new("flm.cli.build");

/// Starts the progress sheet of one build of `flm render` or `flm check`, and returns the
/// sheet and its root row. The log lines written on the sheet go to `log_sink`. Each row of
/// the sheet is stamped, when it starts and when it ends, with the time elapsed since
/// `origin`.
fn start_sheet(origin: Instant, log_sink: Option<Arc<dyn LogSink>>) -> (Sheet, Task) {
    let observer = Observer {
        row_started: Some(Box::new(move |_row| Some(origin.elapsed()))),
        row_ended: Some(Box::new(move |_row| Some(origin.elapsed()))),
        ..Observer::default()
    };
    Sheet::start(&ROOT_KIND, None, observer, log_sink)
}

/// The compiled packages and the extensions that an executable carries, and whether it works
/// with the desktop app of FLM. The executable passes this value to [`run`].
///
/// The default value contains no compiled package and no extension, and does not work with
/// the desktop app.
#[derive(Clone, Default)]
pub struct Carried {
    /// The compiled packages that the executable carries in addition to the packages `std`
    /// and `math-passthrough`, which `flm_host` always provides. A document uses one of
    /// these packages when it lists the name of the package under `use` in its front
    /// matter, or when the command line gives the name with `--use`.
    pub packages: Vec<PackageFactory>,
    /// The tables of the extensions compiled into the executable ([`Bundled`]).
    /// [`shipped_extensions`] returns the tables of the extensions shipped with FLM.
    ///
    /// When a document uses an extension, the extension is looked for in the folders of the
    /// [search path](flm_host::session::Request::extension_folders) first, and in these
    /// tables after them. The program also checks these
    /// tables for the extensions `math-mathjax`, its default math processor
    /// ([`default_math`]), and `profile-tty`, with which `flm info` prints its pages on a
    /// terminal.
    pub bundled: Bundled,
    /// Whether the executable works with the desktop app of FLM: whether a document that
    /// the executable builds builds the same in the app, which carries the packages of the
    /// host and the extensions shipped with FLM. Without it, the command `flm app` is an
    /// error with status 2, and the short form `flm INPUT` never opens a document in the app.
    /// The binary `flm` sets it; an executable that carries packages or extensions of its own
    /// leaves it `false`.
    pub works_with_app: bool,
}

/// Returns the tables of the extensions shipped with FLM, from the crate `flm-extensions`,
/// for [`Carried::bundled`]. Without the cargo feature `bundled-extensions`, returns empty
/// tables.
pub fn shipped_extensions() -> Bundled {
    #[cfg(feature = "bundled-extensions")]
    return Bundled::new(flm_extensions::EXTENSIONS).with_code(flm_extensions::COMPILED_EXTENSIONS);
    #[cfg(not(feature = "bundled-extensions"))]
    Bundled::default()
}

/// Runs the `flm` program on `args`, the command-line arguments that follow the name of the
/// program, and returns the exit status of the process (see [Exit
/// statuses](crate#exit-statuses)). `carried` contains the compiled packages and the
/// extensions that the program carries, and whether the program works with the desktop app
/// of FLM ([`Carried::works_with_app`]).
///
/// When the first argument is `dump`, `run` passes the remaining arguments to the command
/// `flm dump` ([`dump`]). Otherwise, `run` parses the arguments as a [`Cli`] and runs the
/// command. When the first argument is neither a command name nor an option of the whole
/// program, such as `--help`, the arguments are the short form `flm INPUT` (see
/// [Commands](crate#commands)): `run` parses them apart and runs the command that the short
/// form chooses, or hands the document to the desktop app. A leading `--json-messages` is
/// skipped when `run` looks for the first argument.
///
/// The command writes its results on standard output, and its messages on standard error,
/// as text or, under `--json-messages`, as JSON records (see [Standard output and standard
/// error](crate#standard-output-and-standard-error)).
///
/// For the commands that build documents, such as `flm render`, `run` sets up the handling of
/// the signals that ask the program to end, for the whole process.
pub fn run(args: impl IntoIterator<Item = OsString>, carried: Carried) -> ExitCode {
    let args: Vec<OsString> = args.into_iter().collect();
    if args.first().is_some_and(|first| first == "dump") {
        return dump::main(&args[1..]);
    }
    // The first argument that names the command, after the global option that may precede it.
    let leading = args.iter().position(|arg| arg != JSON_MESSAGES).unwrap_or(args.len());
    if args.get(leading).is_some_and(|first| first == "dump") {
        // `flm dump` prints text only; its own parser refuses the option after its name.
        eprintln!("error: Option ‘{JSON_MESSAGES}’ may not be used with ‘flm dump’");
        return ExitCode::from(CANNOT_START);
    }
    let mut line: Vec<OsString> = vec![OsString::from("flm")];
    line.extend(args.iter().cloned());
    let short_form = match args.get(leading).and_then(|first| first.to_str()) {
        None => leading < args.len(),
        Some(first) => !LEADING_NAMES.contains(&first),
    };
    let command = if short_form {
        let short = match short_form::parse(line) {
            Ok(short) => short,
            Err(error) => return invalid_line(&error),
        };
        JSON_RECORDS.store(short.json_messages, Ordering::Relaxed);
        match short_form::open(short, &carried) {
            ControlFlow::Continue(command) => command,
            ControlFlow::Break(status) => return ExitCode::from(status),
        }
    } else {
        let cli = match Cli::parse_line(line) {
            Ok(cli) => cli,
            Err(error) => return invalid_line(&error),
        };
        JSON_RECORDS.store(cli.json_messages, Ordering::Relaxed);
        cli.command
    };
    if matches!(command, Command::Render(_) | Command::Check(_))
        && let Err(error) = signals::stop_programs_on_signals(signals::OnInterrupt::EndBySignal)
    {
        reporter().error(&format!("Failed to set up signal handling: {error}"));
        return ExitCode::from(CANNOT_START);
    }
    ExitCode::from(match command {
        Command::Watch(watch_args) => watch::watch(&watch_args, &carried),
        Command::Render(render_args) => render(&render_args, &carried, &opener::open_file),
        Command::Check(build_args) => check(&build_args, &carried),
        Command::App(app_args) => app::app(&app_args, &carried),
        #[cfg(feature = "lsp")]
        Command::Lsp(lsp_args) => lsp::run(lsp_args, carried),
        Command::Schema(schema_args) => schema::run(&schema_args, &carried),
        Command::Info(info_args) => info::run(&info_args, &carried),
        Command::Cache(cache_args) => cache_command::run(&cache_args),
    })
}

/// Prints `error`, the error of the parser for a command line, and returns the exit status:
/// 2 for an invalid command line, and 0 for `--help` and `--version`, whose help or version
/// the error prints.
fn invalid_line(error: &clap::Error) -> ExitCode {
    let _ = error.print();
    ExitCode::from(if error.use_stderr() { CANNOT_START } else { DONE })
}

/// Reports the contents of `error` with [`stopped`], and returns the exit status: 3
/// ([`PROGRAM_FAILURE`]) when the error is of the kind [`PrepareErrorKind::Run`], and 2
/// ([`CANNOT_START`]) otherwise.
fn cannot_start(error: &PrepareError) -> u8 {
    stopped(error);
    // `Cancelled` gets the status 2 with the other kinds: no caller cancels a build of
    // `flm render` or `flm check`, which Ctrl+C ends by the signal.
    if error.kind == PrepareErrorKind::Run { PROGRAM_FAILURE } else { CANNOT_START }
}

/// Reports the contents of `error` on standard error: first the diagnostics found before
/// the work stopped ([`PrepareError::diagnostics`]), such as a warning about a setting, and
/// then each problem that stopped the work ([`PrepareError::problems`]).
fn stopped(error: &PrepareError) {
    for diagnostic in &error.diagnostics {
        reporter().diagnostic(diagnostic);
    }
    for problem in &error.problems {
        reporter().problem(problem);
    }
}

/// Writes the log line `read PATH` for each entry of `reads`, in order, for `-v`. A path
/// that was looked for and not found is followed by ` (not found)`. A path read twice is
/// written twice.
fn tell_read(reads: &[FileRead]) {
    for read in reads {
        reporter().log(&format!("read {}{}", read.path, if read.found { "" } else { " (not found)" }));
    }
}

/// Writes the log lines of `-v` for `prepared`, the result of [`prepare`]: the files read
/// ([`tell_read`]), the profile, and the lines of [`tell_chosen`]. When the profile is
/// defined in a package (`profile-NAME`) that is in use, the line of the profile also
/// gives the name of this package.
fn tell_prepared(prepared: &Prepared) {
    tell_read(&prepared.files_read());
    match prepared.profile_package() {
        Some(package) => reporter().log(&format!("profile {}, with the package {package}", prepared.profile())),
        None => reporter().log(&format!("profile {}", prepared.profile())),
    }
    tell_chosen(prepared.packages(), prepared.workflow(), prepared.outputs());
}

/// Writes the log lines of `-v` that list `packages`, the packages in use, and then
/// `workflow`, the workflow that runs, with its `outputs` when there are any.
fn tell_chosen(packages: &[String], workflow: &str, outputs: &[String]) {
    reporter().log(&format!("packages {}", packages.join(", ")));
    if outputs.is_empty() {
        reporter().log(&format!("workflow {workflow}"));
    } else {
        reporter().log(&format!("workflow {workflow}, outputs {}", outputs.join(", ")));
    }
}

/// Prepares and builds the document of `request` with the host library ([`prepare`], then
/// [`build`]), and reports the diagnostics of the build. Returns the build and the names of
/// the outputs selected during the preparation ([`Prepared::outputs`]); the first name is
/// that of the leading output. `packages` are the compiled packages that the program
/// carries.
///
/// The progress of both steps is recorded on a progress sheet ([`start_sheet`]), whose log
/// lines go to the log sink of `request`. The progress is shown with [`progress::Display`]:
/// as the progress line when standard error is a terminal and the program writes text, and
/// as `progress` records under `--json-messages`. The row of the build, of the kind
/// [`BUILD_KIND`](flm_host::session::BUILD_KIND), is declared before `prepare` runs, so
/// that the estimate of the progress includes the work of the build from the start.
///
/// Under `-v` (`args.verbose`), also writes the files read and the choices made during the
/// preparation ([`tell_prepared`], [`tell_read`]).
///
/// # Errors
///
/// When the work cannot start, reports the problems and returns the exit status given by
/// [`cannot_start`].
fn prepare_and_build(
    args: &BuildArgs,
    request: flm_host::session::Request,
    packages: &[PackageFactory],
) -> Result<(Built, Vec<String>), u8> {
    let origin = Instant::now();
    let (sheet, root) = start_sheet(origin, request.log_sink.clone());
    let shown = match reporter() {
        Reporter::Json => Some(progress::Shown::Records),
        Reporter::Text => std::io::stderr().is_terminal().then_some(progress::Shown::Line),
    };
    let display = progress::Display::start(&sheet, origin, shown);
    let progress = root.scope();
    // The build's row is declared before *prepare* runs, so that an estimate counts the
    // build's work from the start.
    let build_row = progress.child(&flm_host::session::BUILD_KIND, None);
    let prepared = match prepare(request, Arc::new(DiskFiles), packages, &progress) {
        Ok(prepared) => prepared,
        Err(error) => {
            drop(display);
            return Err(cannot_start(&error));
        }
    };
    if args.verbose {
        tell_prepared(&prepared);
    }
    let build_task = build_row.start();
    let built = build(&prepared, &build_task.scope());
    // The progress is shown no more once the build has ended, before anything is reported.
    drop(display);
    let built = built.map_err(|error| cannot_start(&error))?;
    build_task.finish();
    root.finish();
    if args.verbose {
        // `files_read` begins with *prepare*'s reads, printed above; the build's follow.
        tell_read(&built.files_read[prepared.files_read().len()..]);
    }
    if !built.diagnostics.is_empty() {
        reporter().diagnostics(&built.diagnostics, &built.content_offsets);
    }
    Ok((built, prepared.outputs().to_vec()))
}

/// Runs `flm render` with `args`, and returns the exit status.
///
/// It builds the document and writes the files of its outputs to standard output, or to the
/// file or the folder given with `-o`. Under `-v`, it lists the files written. Under `-V`,
/// it calls `view` with the path of the main file of the leading output. [`run`] passes
/// [`opener::open_file`], which opens the file with the system's default application; the
/// tests pass a function that records the path.
///
/// After the build, whether or not it succeeded, it carries out the maintenance of the
/// program's cache ([`cache::maintain`]).
fn render(args: &RenderArgs, carried: &Carried, view: &dyn Fn(&Path) -> Result<(), String>) -> u8 {
    // `-o -` names standard output, as no `-o` does.
    let output = args.output.as_deref().filter(|path| path.as_os_str() != "-");
    if args.view && output.is_none() {
        reporter().error("Option ‘-V’ must be used with ‘-o FILE’ or ‘-o FOLDER/’");
        return CANNOT_START;
    }
    let mut request = match args.build.request(carried.bundled) {
        Ok(request) => request,
        Err(message) => {
            reporter().error(&message);
            return CANNOT_START;
        }
    };
    let mut disk: Option<Arc<NotingSink>> = None;
    let (naming, folder, sink): (flm_host::output::Naming, String, Arc<dyn Sink>) = match output {
        None => (flm_host::output::Naming::Folder, String::new(), Arc::new(StdoutSink { newline: !args.no_newline })),
        Some(path) => {
            let path = match args::flm_path(path) {
                Ok(path) => path,
                Err(message) => {
                    reporter().error(&message);
                    return CANNOT_START;
                }
            };
            let (sink, naming) = flm_host::output::disk_destination(&path);
            let folder = sink.location().to_string();
            let noting = Arc::new(NotingSink { sink, written: Mutex::new(Vec::new()), entries: Mutex::new(Vec::new()) });
            disk = Some(Arc::clone(&noting));
            (naming, folder, noting)
        }
    };
    // The current folder is the process's, which the host library does not read: an
    // address from the output's folder to a file needs it where the output lies above it.
    // A current folder that is unknown, or not valid Unicode text, is not given.
    let current = std::env::current_dir().ok().and_then(|current| args::flm_path(&current).ok()).unwrap_or_default();
    request.output_folder = flm_host::output::OutputFolder::new(folder).with_current(current);
    request.naming = naming;
    request.sink = Some(sink);
    request.continue_with_errors = args.continue_with_errors;
    // `--source-spans` is the assignment of one `-O`, written before every other, so that an
    // `-O` of the same key wins over it.
    if let Some(setting) = args.source_spans_setting() {
        request.options.insert(0, setting);
    }
    let cache = request.cache.manager.clone();
    let done = prepare_and_build(&args.build, request, &carried.packages);
    cache::maintain(&cache, &ProgramLog { verbose: args.build.verbose });
    let (built, outputs) = match done {
        Ok(done) => done,
        Err(status) => return status,
    };
    if let (true, Some(disk)) = (args.build.verbose, &disk) {
        for path in disk.written.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).iter() {
            reporter().log(&format!("wrote {path}"));
        }
    }
    // `-V` opens the entry of the leading output, the first of the outputs chosen.
    let written_entry = disk.and_then(|disk| {
        let entries = disk.entries.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let leading = outputs.first()?;
        entries.iter().find(|(output, _)| output == leading).map(|(_, path)| path.clone())
    });
    if let (true, Some(entry)) = (args.view, written_entry)
        && let Err(error) = to_system(&entry).map_err(|reason| reason.to_string()).and_then(|system| view(&system))
    {
        reporter().error(&format!("‘{entry}’ cannot be opened with the system's default application: {error}"));
        return DOCUMENT_ERRORS;
    }
    if built.has_errors() { DOCUMENT_ERRORS } else { DONE }
}

/// Runs `flm check` with `args`, and returns the exit status.
///
/// It builds the document with the profile `check`, or with the profile given with `-p`,
/// reports the problems of the document, and writes no output. After the build, whether or
/// not it succeeded, it carries out the maintenance of the program's cache
/// ([`cache::maintain`]).
fn check(args: &BuildArgs, carried: &Carried) -> u8 {
    let mut request = match args.request(carried.bundled) {
        Ok(request) => request,
        Err(message) => {
            reporter().error(&message);
            return CANNOT_START;
        }
    };
    if request.profile.is_none() {
        request.profile = Some(String::from(flm_core::stdlib::CHECK_WORKFLOW));
    }
    let cache = request.cache.manager.clone();
    let done = prepare_and_build(args, request, &carried.packages);
    cache::maintain(&cache, &ProgramLog { verbose: args.verbose });
    match done {
        Ok((built, _)) if built.has_errors() => DOCUMENT_ERRORS,
        Ok(_) => DONE,
        Err(status) => status,
    }
}

/// The sink of `flm render -o`. It writes the files of the outputs to the disk with a
/// [`DiskSink`](flm_host::output::DiskSink), and records two lists: the distinct paths of
/// the files written, which `-v` lists, and, for each output, the path of its main file
/// (its entry), which `-V` opens. The files of a call to [`receive`](Sink::receive) are
/// recorded only when all of them were written.
struct NotingSink {
    sink: flm_host::output::DiskSink,
    written: Mutex<Vec<String>>,
    entries: Mutex<Vec<(String, String)>>,
}

impl Sink for NotingSink {
    fn receive(&self, files: &[NamedFile], progress: &Scope) -> Result<(), Vec<OutputError>> {
        self.sink.receive(files, progress)?;
        let mut written = self.written.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        for file in files {
            if !written.contains(&file.path) {
                written.push(file.path.clone());
            }
        }
        let mut entries = self.entries.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        for file in files.iter().filter(|file| file.entry) {
            entries.push((file.output.clone(), BuildFiles::resolve(self.sink.location(), &file.path)));
        }
        Ok(())
    }
}

/// The sink of `flm render` without `-o`, or with `-o -`. It prints one file on standard
/// output. The line endings at the end of the file are replaced by one newline, or removed
/// under `-n` (when `newline` is `false`).
///
/// A call to [`receive`](Sink::receive) must give files at exactly one path. Several files
/// at this path, from several outputs, are printed once. When the files are at more than
/// one path, `receive` returns an [`OutputError`], which the host reports as an error of the
/// document's run.
struct StdoutSink {
    newline: bool,
}

impl Sink for StdoutSink {
    fn receive(&self, files: &[NamedFile], _progress: &Scope) -> Result<(), Vec<OutputError>> {
        let mut paths: Vec<&str> = Vec::new();
        let mut outputs: Vec<&str> = Vec::new();
        for file in files {
            if !paths.contains(&file.path.as_str()) {
                paths.push(&file.path);
            }
            if !outputs.contains(&file.output.as_str()) {
                outputs.push(&file.output);
            }
        }
        let [_] = paths.as_slice() else {
            let via = if outputs.len() == 1 {
                format!("output ‘{}’", outputs[0])
            } else {
                format!("outputs ‘{}’", outputs.join("’, ‘"))
            };
            return Err(vec![OutputError {
                path: None,
                detail: format!(
                    "Multiple outputs (‘{}’ via {via}) cannot be sent simultaneously to stdout; use \
                     ‘-o FILE’ or ‘-o FOLDER/’",
                    paths.join("’, ‘")
                ),
            }]);
        };
        // Standard output may be the terminal of the progress line.
        progress::close_line();
        let file = &files[0];
        let end = file.bytes.iter().rposition(|byte| !matches!(byte, b'\n' | b'\r')).map_or(0, |last| last + 1);
        let mut stdout = std::io::stdout().lock();
        let written = stdout
            .write_all(&file.bytes[..end])
            .and_then(|()| if self.newline { stdout.write_all(b"\n") } else { Ok(()) })
            .and_then(|()| stdout.flush());
        written.map_err(|error| {
            vec![OutputError { path: None, detail: format!("Standard output cannot be written: {error}") }]
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Checks that `flm render -V -o FOLDER/` passes the written main file
    /// `FOLDER/index.html` to the opener, and not the folder. The test calls [`render`] with
    /// an opener that records its argument, so that no window opens.
    #[test]
    fn view_hands_over_the_written_entry() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/flm-unit/view");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("paper.flm"), "---\ntitle: A paper\n---\nHello world.\n").unwrap();
        let given: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
        let view = |path: &Path| {
            given.lock().unwrap().push(path.to_path_buf());
            Ok(())
        };
        let site = format!("{}/", dir.join("site").display());
        let paper = dir.join("paper.flm").display().to_string();
        let Command::Render(args) = Cli::parse_line(["flm", "render", "-V", "-o", &site, &paper]).unwrap().command
        else {
            panic!("`render`");
        };
        assert_eq!(render(&args, &Carried::default(), &view), DONE);
        let entry = dir.join("site").join("index.html");
        assert_eq!(*given.lock().unwrap(), std::slice::from_ref(&entry));
        assert!(entry.is_file());
    }

    /// Checks that, for a workflow with the outputs `html` and `text`,
    /// `flm render -V -o paper` passes the main file of the leading output to the opener:
    /// `paper.html` by default, since `html` is the first output of the workflow, and
    /// `paper.txt` with `-f text`.
    #[test]
    fn view_hands_over_the_leading_output_s_entry() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/flm-unit/view-leading");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("_flmextensions")).unwrap();
        std::fs::write(
            dir.join("_flmextensions/both.yaml"),
            "flm:\n  workflows:\n    both:\n      extends: html\n      outputs: [html, text]\n",
        )
        .unwrap();
        std::fs::write(dir.join("paper.flm"), "---\nflm: {use: [both]}\n---\nHello world.\n").unwrap();
        let paper = dir.join("paper.flm").display().to_string();
        let named = dir.join("paper").display().to_string();
        for (format, opened) in [(None, "paper.html"), (Some("text"), "paper.txt")] {
            let given: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
            let view = |path: &Path| {
                given.lock().unwrap().push(path.to_path_buf());
                Ok(())
            };
            let mut line = vec!["flm", "render", "-p", "both", "-V", "-o", &named, &paper];
            if let Some(format) = format {
                line.extend(["-f", format]);
            }
            let Command::Render(args) = Cli::parse_line(line).unwrap().command else {
                panic!("`render`");
            };
            assert_eq!(render(&args, &Carried::default(), &view), DONE);
            assert_eq!(*given.lock().unwrap(), [dir.join(opened)], "{format:?}");
        }
        assert!(dir.join("paper.html").is_file() && dir.join("paper.txt").is_file());
    }
}
