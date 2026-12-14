//! This module implements the short form of the command line, `flm [--json-messages] INPUT
//! [-p PROFILE] [-O FEATURE.KEY=VALUE]… [-o OUTPUT]`: a command line whose first argument is
//! not a command name ([`ShortArgs`]). The short form opens the document the way the author
//! prefers, or renders it:
//!
//! 1. With `-o`, it runs `flm render INPUT -o OUTPUT`, with the `-p` and `-O` given.
//! 2. Without `-o`, the input must be a file that can be read, and the key `open_in` of the
//!    author's settings ([`crate::settings`]) chooses: with `"watch"`, the short form runs
//!    `flm watch INPUT`; with `"app"`, it hands the document to the desktop app, as `flm app
//!    INPUT` does, and when the app is not available, it reports an error and runs `flm watch
//!    INPUT`; without the key, it hands the document to the app when the app is available,
//!    else it reports a warning that says why the app is not used, and runs `flm watch
//!    INPUT`. The `-p` and `-O` given go to the app or to `flm watch`.
//! 3. Any other option is refused ([`parse`]), with a message that points to `flm watch` and
//!    `flm render`.
//!
//! The app is available when the executable works with the app
//! ([`Carried::works_with_app`]), the app is found, a screen can be reached
//! ([`app::screen`]), and the app's program starts. An executable that does not work with the
//! app runs `flm watch INPUT`, with no warning and no error, and does not read `open_in`.
//!
//! [`choose`] is the choice, one function of its inputs; [`open`] gives it the inputs of this
//! process, and gives the command that the short form runs.

use std::ffi::OsString;
use std::ops::ControlFlow;
use std::path::Path;

use clap::Parser;
use clap::error::{ContextKind, ContextValue, ErrorKind};

use crate::app::{self, NoApp};
use crate::args::{Command, RenderArgs, ShortArgs, WatchArgs};
use crate::settings::{self, OpenIn};
use crate::{CANNOT_START, Carried, DONE, reporter};

/// Parses `line`, a command line of the short form whose first item is the program's name.
///
/// # Errors
///
/// The `clap` error for an invalid command line. An option outside the short form's own
/// (`-p`, `-O`, `-o` and `--json-messages`) is an error of the kind
/// [`ErrorKind::UnknownArgument`], whose message points to `flm watch` and `flm render`.
/// `clap` also returns an error for `--help`; printing this error prints the help.
pub(crate) fn parse(line: Vec<OsString>) -> Result<ShortArgs, clap::Error> {
    ShortArgs::try_parse_from(line).map_err(|error| {
        let option = match error.get(ContextKind::InvalidArg) {
            Some(ContextValue::String(argument)) if error.kind() == ErrorKind::UnknownArgument => {
                argument.strip_prefix('-').map(|_| argument.split('=').next().unwrap_or(argument).to_string())
            }
            _ => None,
        };
        match option {
            Some(option) => clap::Error::raw(
                ErrorKind::UnknownArgument,
                format!(
                    "Option ‘{option}’ may not be used with ‘flm INPUT’ (only ‘-p’, ‘-O’ and ‘-o’); \
                     use ‘flm watch’ or ‘flm render’\n"
                ),
            ),
            None => error,
        }
    })
}

/// What the short form does, as [`choose`] decides it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Choice {
    /// Run `flm render INPUT -o OUTPUT`.
    Render,
    /// Nothing more: the document was handed to the app.
    App,
    /// Run `flm watch INPUT`.
    Watch,
    /// Report the error that the app is not available, then run `flm watch INPUT`: `open_in`
    /// asks for the app.
    WatchAfterError(NoApp),
    /// Report the warning that the app is not used, then run `flm watch INPUT`: `open_in` is
    /// absent.
    WatchAfterWarning(NoApp),
}

/// Chooses what the short form does, from its inputs: whether `-o` is given (`output`),
/// whether the executable works with the app (`works_with_app`), the value of `open_in`, and
/// whether the app is available and, if not, why. The last two are looked up only when the
/// choice depends on them: `open_in` reads the key, and `hand_off` hands the document to the
/// app, which is available when it succeeds.
pub(crate) fn choose(
    output: bool,
    works_with_app: bool,
    open_in: impl FnOnce() -> Option<OpenIn>,
    hand_off: impl FnOnce() -> Result<(), NoApp>,
) -> Choice {
    if output {
        return Choice::Render;
    }
    if !works_with_app {
        return Choice::Watch;
    }
    match open_in() {
        Some(OpenIn::Watch) => Choice::Watch,
        Some(OpenIn::App) => hand_off().map_or_else(Choice::WatchAfterError, |()| Choice::App),
        None => hand_off().map_or_else(Choice::WatchAfterWarning, |()| Choice::App),
    }
}

/// Runs the choice of the short form for `args` ([`choose`]), with the inputs of this
/// process: the key `open_in` of the author's settings, and the app found on this system.
/// Reports the messages of the choice, and gives the command to run, `flm render` or `flm
/// watch`, with the `-p` and `-O` given. Ends with status 0 once the document is handed to
/// the app, and with status 2, after the error is reported, when `-o` is not given and the
/// input is not a file that can be read.
pub(crate) fn open(args: ShortArgs, carried: &Carried) -> ControlFlow<u8, Command> {
    let ShortArgs { input, options, output, .. } = args;
    if output.is_none()
        && let Err(message) = readable_input(&input)
    {
        reporter().error(&message);
        return ControlFlow::Break(CANNOT_START);
    }
    let open_in = || {
        settings::open_in().unwrap_or_else(|message| {
            reporter().error(&message);
            None
        })
    };
    let hand_off = || {
        let program = app::find()?;
        app::screen()?;
        app::start(&program, &app::arguments(std::slice::from_ref(&input), &options))
    };
    let choice = choose(output.is_some(), carried.works_with_app, open_in, hand_off);
    let build = options.build_args(input);
    let watch = |build| ControlFlow::Continue(Command::Watch(WatchArgs { build, ..Default::default() }));
    match choice {
        Choice::Render => ControlFlow::Continue(Command::Render(RenderArgs { build, output, ..Default::default() })),
        Choice::App => ControlFlow::Break(DONE),
        Choice::Watch => watch(build),
        Choice::WatchAfterError(no_app) => {
            reporter().error(&no_app.message(None));
            watch(build)
        }
        Choice::WatchAfterWarning(no_app) => {
            reporter().warning(&no_app.message(settings::path().as_deref()));
            watch(build)
        }
    }
}

/// Checks that `input`, the input of the short form without `-o`, is a file that can be read.
///
/// # Errors
///
/// The message to report for standard input (`-`), or for a path that is not a file or
/// cannot be read.
fn readable_input(input: &Path) -> Result<(), String> {
    if input.as_os_str() == "-" {
        return Err(String::from(
            "Standard input (‘-’) may not be used with ‘flm INPUT’ without ‘-o’; \
             use ‘flm render -’ to render standard input",
        ));
    }
    app::readable_file(input)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// The value of `open_in` for [`choose`], which must not be read.
    fn unread() -> Option<OpenIn> {
        panic!("open_in was read")
    }

    /// The hand-off for [`choose`], which must not happen.
    fn untried() -> Result<(), NoApp> {
        panic!("the app was tried")
    }

    #[test]
    fn the_short_form_renders_with_o_else_follows_open_in_and_the_app() {
        let available = || Ok(());
        let unavailable = || Err(NoApp::NotFound);
        // With `-o`: render, whatever the setting and the app.
        assert_eq!(choose(true, true, unread, untried), Choice::Render);
        // An executable that does not work with the app: `flm watch`, the setting unread.
        assert_eq!(choose(false, false, unread, untried), Choice::Watch);
        // `"watch"`: `flm watch`, the app untried.
        assert_eq!(choose(false, true, || Some(OpenIn::Watch), untried), Choice::Watch);
        // `"app"`: the app, else an error and `flm watch`.
        assert_eq!(choose(false, true, || Some(OpenIn::App), available), Choice::App);
        assert_eq!(choose(false, true, || Some(OpenIn::App), unavailable), Choice::WatchAfterError(NoApp::NotFound));
        // Absent: the app, else a warning that says why, and `flm watch`.
        assert_eq!(choose(false, true, || None, available), Choice::App);
        for reason in [NoApp::NotFound, NoApp::SshSession, NoApp::NoDisplay] {
            let why = reason.clone();
            assert_eq!(choose(false, true, || None, || Err(why)), Choice::WatchAfterWarning(reason));
        }
    }

    #[test]
    fn an_option_outside_the_narrow_set_is_refused() {
        let line = |args: &[&str]| std::iter::once("flm").chain(args.iter().copied()).map(OsString::from).collect();
        let accepted = parse(line(&["--json-messages", "paper.flm", "-p", "text", "-O", "text.width=60", "-o", "out.txt"]))
            .unwrap();
        assert_eq!(accepted.input, PathBuf::from("paper.flm"));
        for refused in [&["paper.flm", "--no-browser"][..], &["--port", "0", "paper.flm"], &["-V", "paper.flm"], &["-c", "Text."], &["paper.flm", "-t", "none"]] {
            let error = parse(line(refused)).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::UnknownArgument, "{refused:?}");
            assert!(error.use_stderr(), "{refused:?}");
        }
    }
}
