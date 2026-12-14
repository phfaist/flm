//! This module implements the command `flm watch`, which starts the live preview; the short
//! form `flm INPUT` runs it too ([`crate::short_form`]). Under `--no-server`, the command
//! serves nothing: it builds the document after each change and prints the outcome of each
//! build. With `-o OUTPUT`, the command writes the files of each build at OUTPUT, as `flm
//! render -o OUTPUT` writes them, with or without a server. Under `--final`, the same watch
//! loop builds final files, with the defaults of `flm render`: no server, no source spans
//! unless the document's own settings ask for them, and each build stops at the document's
//! errors ([`WatchArgs::continues_with_errors`], [`WatchArgs::source_spans_choice`]).
//!
//! The live preview itself is the preview unit of this crate ([`Preview`]), over the host
//! library's watch loop and server ([`flm_host::watch`]): it builds the document again
//! whenever a file that the document reads changes, serves each build to the browser, and
//! opens the document's source in an editor at the place that the person clicks on the
//! page. This module adds the parts that belong to the terminal: it checks the
//! command-line arguments, starts the preview, starts the maintenance of the cache, opens
//! the browser, prints the address of the preview and the outcome of each build on standard
//! error, and ends the program on Ctrl+C. The viewer settings of the process
//! ([`viewer_settings`]) are read from the home folder, and given to the preview; without a
//! server, they are not read.

use std::sync::Arc;

use flm_host::cache::cachette::Manager;
use flm_host::files::DiskFiles;
use flm_host::watch::editor::{CUSTOM, EditorCommand, EditorName};
use flm_host::watch::server::{Opening, Port};
use flm_host::watch::{Built, Event, Handle, Watch};

use crate::args::WatchArgs;
use crate::preview::{Preview, PreviewOptions, preview_files_settings, viewer_settings, watch_request, writing_at};
use crate::progress::WatchRecords;
use crate::opener::{BROWSER_VARIABLE, open_address};
use crate::{CANNOT_START, Carried, DONE, ProgramLog, Reporter, reporter, stopped, tell_chosen, tell_read};

/// Returns the error message for an argument that the live preview does not accept, or
/// `None` when `args` contains no such argument. The live preview does not accept the
/// options `-V`, `-o -` (standard output) and `-c`, nor the input `-` (standard input).
///
/// The command-line parser accepts these arguments for `flm watch` (`-V` as a hidden
/// option) so that the program can report them with a useful message. A person may type
/// them out of habit from `flm render`, and the message gives the `flm render` command that
/// does what the person meant.
fn refused(args: &WatchArgs) -> Option<String> {
    if args.view {
        return Some(String::from(
            "Option ‘-V’ may not be used with the live preview (‘flm watch’); \
             use ‘flm render -V -o OUTPUT INPUT’ to write an output and open it",
        ));
    }
    if args.output.as_deref().is_some_and(|path| path.as_os_str() == "-") {
        return Some(String::from(
            "Standard output (‘-o -’) may not be used with the live preview (‘flm watch’); \
             use ‘flm render INPUT’ to write the output on standard output",
        ));
    }
    if args.build.content.is_some() {
        return Some(String::from(
            "Option ‘-c’ may not be used with the live preview (‘flm watch’); \
             use ‘flm render -c TEXT’ to render text given on the command line",
        ));
    }
    if args.build.input.as_deref().is_some_and(|path| path.as_os_str() == "-") {
        return Some(String::from(
            "Standard input (‘-’) may not be used with the live preview \
             (‘flm watch’); use ‘flm render -’ to render standard input",
        ));
    }
    None
}

/// Runs the command `flm watch` with `args`, and returns the exit status. `carried` contains
/// the compiled packages and the extensions that the program carries.
///
/// The command builds the document and serves the result on this machine ([`served`]), or,
/// under `--no-server` or `--final`, serves nothing ([`unserved`]). Then it builds the
/// document again whenever a file that the document reads changes, and prints the outcome
/// of each build ([`show`]). Once the watch loop is made, the maintenance of the program's
/// cache is carried out once, on a thread of its own.
///
/// The command runs until Ctrl+C, which ends the process at once with status 0, also during
/// a build ([`crate::signals`]). The function returns status 2, after it reports the error,
/// when the command cannot start: for instance, when an argument is invalid, when no port
/// is free, or when the system cannot watch the files.
pub(crate) fn watch(args: &WatchArgs, carried: &Carried) -> u8 {
    if let Some(message) = refused(args) {
        reporter().error(&message);
        return CANNOT_START;
    }
    let ran = if args.served() { served(args, carried) } else { unserved(args, carried) };
    match ran {
        Ok(()) => DONE,
        Err(message) => {
            reporter().error(&message);
            CANNOT_START
        }
    }
}

/// Runs `flm watch` with a preview server, until Ctrl+C: starts the preview ([`Preview`])
/// with the viewer settings of the process, prints the address of the preview on standard
/// error, opens this address in the browser unless `--no-browser` is given, and prints the
/// outcome of each build. A failure to open the browser or to read the viewer settings is
/// reported as an error, and the preview continues.
///
/// # Errors
///
/// Returns the message to report when the preview cannot start or the files cannot be
/// watched.
fn served(args: &WatchArgs, carried: &Carried) -> Result<(), String> {
    let verbose = args.build.verbose;
    let command = args.editor_command.as_deref().map(EditorCommand::parse).transpose().map_err(|error| error.to_string())?;
    let editor = args.editor.as_deref().map(EditorName::parse).transpose().map_err(|error| error.to_string())?;
    let mut options = PreviewOptions::new(args.build.clone(), viewer_settings());
    options.port = args.port.map_or_else(Port::default, Port::Exactly);
    options.editor = editor;
    options.editor_command = command;
    options.openings = Box::new(told);
    // With a server, `--final` is not given: the source spans have a setting.
    options.source_spans = args.source_spans_choice().unwrap_or(true);
    options.continue_with_errors = args.continues_with_errors();
    options.output.clone_from(&args.output);
    let preview = Preview::start(options, carried)?;
    // The cache's maintenance runs once, while the preview serves its first build.
    preview.maintain_cache();
    stop_on_signals()?;
    reporter().preview_link(&preview.tools_url());
    if let Some(unreadable) = preview.viewer_unreadable() {
        reporter().error(&unreadable.to_string());
    }
    if verbose { reporter().log(&editors_found(&preview)); }
    if !args.no_browser
        && let Err(error) = open_address(&preview.tools_url(), std::env::var_os(BROWSER_VARIABLE))
    {
        reporter().error(&format!("Failed to open the browser: {error}"));
    }
    let records = records(preview.handle());
    let mut started: u64 = 0;
    preview
        .run(|event| records.as_ref().map(|records| records.told(event)), |event| show(&event, &mut started, verbose))
        .map_err(|error| error.to_string())
}

/// Runs `flm watch --no-server` or `flm watch --final` until Ctrl+C: builds the document
/// with the watch loop of [`unserved_watch`] after each change, and prints the outcome of
/// each build. No server starts, no address is printed, no browser opens, and the viewer
/// settings are not read; the options of the server (`--port`, `--editor`,
/// `--editor-command`, `--no-browser`) have no effect.
///
/// # Errors
///
/// Returns the message to report when the build arguments are not valid or the files
/// cannot be watched.
fn unserved(args: &WatchArgs, carried: &Carried) -> Result<(), String> {
    let verbose = args.build.verbose;
    let (watch, cache) = unserved_watch(args, carried)?;
    crate::cache::maintain_in_background(cache, Arc::new(ProgramLog { verbose }));
    stop_on_signals()?;
    let records = records(watch.handle());
    let mut started: u64 = 0;
    watch
        .run(|event| {
            let held = records.as_ref().map(|records| records.told(&event));
            show(&event, &mut started, verbose);
            drop(held);
        })
        .map_err(|error| error.to_string())
}

/// Returns the watch loop of `flm watch` without a server (`--no-server`, `--final`), set to
/// watch the document's files and, with `-o OUTPUT`, to write the files of each build at
/// OUTPUT ([`writing_at`]), and the manager of the program's cache. Its builds continue
/// through the document's errors as [`WatchArgs::continues_with_errors`] says, give the
/// source spans' setting of [`WatchArgs::source_spans_choice`], if any, before the settings
/// of the command line, and require none of the preview's definitions
/// ([`preview_files_settings`]): a page holds neither the page script nor its stylesheet.
/// Under `--final` with `-o OUTPUT`, the builds are then those of `flm render -o OUTPUT`, and
/// the files written are those that `flm render -o OUTPUT` writes.
///
/// # Errors
///
/// Returns the message of [`BuildArgs::request`](crate::BuildArgs::request) when the build
/// arguments are not valid, and of [`writing_at`] when OUTPUT is not.
fn unserved_watch(args: &WatchArgs, carried: &Carried) -> Result<(Watch, Manager), String> {
    let request = watch_request(&args.build, carried, args.continues_with_errors())?;
    let cache = request.cache.manager.clone();
    let watch = Watch::new(request, Arc::new(DiskFiles), carried.packages.clone())
        .preview_settings(preview_files_settings(args.source_spans_choice(), false))
        .watching_files();
    Ok((writing_at(watch, args.output.as_deref())?, cache))
}

/// Sets up the handling of Ctrl+C for `flm watch`, which ends the process at once with
/// status 0, a build under way or not, once the programs that the host service `programs`
/// runs are stopped.
///
/// # Errors
///
/// Returns the message to report when the signal handling cannot be set up.
// The process ends at once, without waiting for the watch loop: the watch loop writes
// files only between two builds (the files of a build under `-o`, and the files that the
// preview's page asks for: a change of the front matter, an export saved), and the system
// closes the connections and releases the watcher with the process. The handling exists
// for the programs that the service `programs` runs, which a signal sent to this program's
// process group does not reach (`crate::signals`), and for the status, which the
// system's own end of the process makes non-zero.
fn stop_on_signals() -> Result<(), String> {
    crate::signals::stop_programs_on_signals(crate::signals::OnInterrupt::ExitDone)
        .map_err(|error| format!("Failed to set up signal handling: {error}"))
}

/// Returns, under `--json-messages`, the writer of the progress of the build under way of
/// the watch loop of `handle` as records ([`WatchRecords`]), held back from the start of the
/// report of each event until its end; `None` on a terminal, which shows no progress line.
fn records(handle: Handle) -> Option<WatchRecords> {
    (reporter() == Reporter::Json).then(|| WatchRecords::start(handle))
}

/// The minimum width, in columns, of the inside of the box drawn by [`link_box`]. The box is
/// wider when one of its lines needs more space.
const BOX_WIDTH: usize = 72;

/// The minimum number of blank columns between a line of the box drawn by [`link_box`] and
/// each side of the border. The lines that are not centered start at this distance from the
/// left border.
const BOX_MARGIN: usize = 3;

/// Returns the box that the program prints on standard error when the live preview starts,
/// drawn with box-drawing characters. The box contains a title, the address `url` at which
/// the preview is viewed, and two lines that tell the person to open this address in a
/// browser and to press Ctrl+C to end the preview.
///
/// The inside of the box is [`BOX_WIDTH`] columns wide, or wider when a line needs more
/// space, so that a long address stays inside the box.
// Each character of the box takes one column of the terminal, the link's too (an address
// of this machine), so that counting characters gives the columns. An emoji would not:
// terminals do not agree on its width.
pub(crate) fn link_box(url: &str) -> String {
    let title = "FLM live preview";
    let link = format!("==>  {url}  <==");
    let text = ["Preview your document by opening this link in your browser;", "hit Ctrl+C here to quit."];
    let width = [title, link.as_str(), text[0], text[1]]
        .iter()
        .map(|line| line.chars().count() + 2 * BOX_MARGIN)
        .fold(BOX_WIDTH, usize::max);
    let row = |left: usize, line: &str| {
        let right = width - left - line.chars().count();
        format!("│{}{line}{}│", " ".repeat(left), " ".repeat(right))
    };
    let centered = |line: &str| row((width - line.chars().count()) / 2, line);
    let rule = "─".repeat(width);
    let blank = row(0, "");
    [
        format!("╭{rule}╮"),
        blank.clone(),
        centered(title),
        blank.clone(),
        centered(&link),
        blank.clone(),
        row(BOX_MARGIN, text[0]),
        row(BOX_MARGIN, text[1]),
        blank,
        format!("╰{rule}╯"),
    ]
    .join("\n")
}

/// Returns the log line about the editors that `flm watch -v` prints when the preview
/// starts. The line gives the editor in which a place clicked on the page opens. It also
/// lists the editors found, each with the path of its program, and the editor command, if
/// there is one. When there is no editor, the line is the message of
/// [`Editors::none_found`](flm_host::watch::editor::Editors::none_found), which states where the editors were looked for.
fn editors_found(preview: &Preview) -> String {
    let editors = preview.editors();
    let Some(chosen) = preview.editor() else {
        return editors.none_found();
    };
    let mut found: Vec<String> =
        editors.iter().map(|editor| format!("‘{}’ ({})", editor.name(), editor.program().display())).collect();
    if let Some(command) = preview.editor_command() {
        found.push(format!("‘{CUSTOM}’ ({})", command.text()));
    }
    format!("editor: ‘{chosen}’ [found {}]", found.join(", "))
}

/// Prints on standard error the lines for `event`, an event of the watch loop:
///
/// - for the start of a build, under `--json-messages`, a `build` record with the number of
///   the build, which `started` counts as the watch loop counts its builds (one for each
///   start, a build that is cancelled included); then the log line `changed FILE, …` with
///   the files whose change caused the build, or nothing when no file changed;
/// - for a finished build, the lines of [`shown_built`];
/// - for an error of the file watcher, this error.
///
/// Under `--json-messages`, [`WatchRecords`] writes the progress of the build under way.
fn show(event: &Event, started: &mut u64, verbose: bool) {
    if matches!(event, Event::Building { .. }) {
        *started += 1;
        reporter().build(*started);
    }
    match event {
        Event::Building { changed } if !changed.is_empty() => {
            reporter().log(&format!("changed {}", changed.join(", ")));
        }
        Event::Building { .. } => {}
        Event::Built(built) => shown_built(built, verbose),
        Event::Watcher(error) => reporter().error(&error.to_string()),
    }
}

/// Prints on standard error the outcome of a request of the preview's page to open a place
/// of the document's source in the editor. The server calls this function, on its own
/// threads, for each such request ([`Opening`]):
///
/// - When the editor was started, prints the log line `opened FILE at line L, column C, in
///   ‘EDITOR’`.
/// - When the place could not be opened, prints the reason as an error. When the place was
///   found but no editor could be started, the error also gives the place, as
///   `PATH:LINE:COLUMN`, so that the person can open it by hand.
/// - When the editor ended with a failure after it was started, prints this failure as an
///   error.
fn told(opening: Opening) {
    match opening {
        Opening::Opened { editor, file, line, column } => {
            reporter().log(&format!("opened {file} at line {line}, column {column}, in ‘{editor}’"));
        }
        Opening::Unopened { place, reason } => reporter().error(&format!("{reason} (place to open: ‘{place}’)")),
        Opening::Refused { reason } => reporter().error(&reason),
        Opening::Failed(failure) => reporter().error(&failure.to_string()),
    }
}

/// Prints on standard error the lines for `built`, a finished build of the live preview:
///
/// 1. When `verbose` is true (option `-v`), the files that the build read ([`tell_read`])
///    and, when the build prepared the document again, the packages and the workflow in use
///    ([`tell_chosen`]), as `flm render -v` prints them.
/// 2. The problems found in the document, as `flm render` prints them, or the error that
///    stopped the build.
/// 3. Under `-o`, when the build's files were written, under `--json-messages` a `written`
///    record with the number of the build, and, when `verbose` is true, the files written,
///    as `flm render -v` prints them; when they were not all written, the error.
/// 4. The log line `build N done`, where N is the number of the build.
fn shown_built(built: &Built, verbose: bool) {
    if verbose {
        tell_read(&built.files_read);
        if let Some(chosen) = built.preparation.prepared() {
            tell_chosen(chosen.packages(), chosen.workflow(), chosen.outputs());
        }
    }
    match &built.outcome {
        Ok(diagnostics) if !diagnostics.is_empty() => reporter().diagnostics(diagnostics, &built.content_offsets),
        Ok(_) => {}
        Err(error) => stopped(error),
    }
    match &built.written {
        Some(Ok(written)) => {
            reporter().written(built.update.build, written);
            if verbose {
                for path in &written.files {
                    reporter().log(&format!("wrote {path}"));
                }
            }
        }
        Some(Err(error)) => reporter().error(&error.to_string()),
        None => {}
    }
    reporter().log(&format!("build {} done", built.update.build));
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::{Cli, Command};

    /// Checks that the page of a build of `flm watch --no-server` holds neither the page
    /// script nor its stylesheet. The test runs the watch loop of the command in process
    /// until its first build is done.
    #[test]
    fn without_a_server_the_page_holds_no_page_script() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/flm-unit/watch-no-server");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("paper.flm"), "---\ntitle: A paper\n---\nHello world.\n").unwrap();
        let paper = dir.join("paper.flm").display().to_string();
        let Command::Watch(args) = Cli::parse_line(["flm", "watch", "--no-server", &paper]).unwrap().command else {
            panic!("`watch`");
        };
        let (watch, _) = unserved_watch(&args, &Carried::default()).unwrap();
        let handle = watch.handle();
        let mut page = String::new();
        watch
            .run(|event| {
                if let Event::Built(built) = event {
                    let entry = built.output.as_ref().and_then(|output| output.entry().cloned()).expect("a page");
                    page = String::from_utf8(entry.bytes).unwrap();
                    handle.stop();
                }
            })
            .unwrap();
        assert!(page.contains("Hello world."), "{page}");
        assert!(!page.contains("flm.preview.script") && !page.contains("flm.preview.style"), "{page}");
    }

    /// Checks that all lines of the box have the same width, for a short and for a long
    /// address, and that the address is on one of the lines.
    #[test]
    fn the_link_box_s_lines_are_as_wide_as_each_other() {
        for url in ["http://127.0.0.1:18910/.flm-preview/", &format!("http://{}.example:8080/.flm-preview/", "a".repeat(90))] {
            let drawn = link_box(url);
            let widths: Vec<usize> = drawn.lines().map(|line| line.chars().count()).collect();
            assert!(widths.iter().all(|width| *width == widths[0]), "{drawn}");
            assert!(drawn.lines().any(|line| line.contains(url)), "{drawn}");
        }
    }
}
