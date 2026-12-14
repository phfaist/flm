//! This module holds everything that concerns the desktop app of FLM as a program on this
//! machine: where the app is looked for ([`find`]), how it is started ([`start`]), and the
//! command `flm app`, which hands documents to it ([`app`]). No other code of the program
//! names a place of the app. The short form of the command line (`crate::short_form`) uses
//! the app through the same functions, once a screen can be reached ([`screen`]); [`NoApp`]
//! says why the app is not used.
//!
//! The app is looked for, in this order:
//!
//! 1. the program that the environment variable [`APP_VARIABLE`] (`FLM_APP`) gives, when it
//!    is set and not empty, for instance an app built from the source;
//! 2. the places where the app's installers put it on this system ([`PLACES`]): on macOS,
//!    the program inside the bundle `FLM.app` in the folders that [`application_folders`]
//!    gives; on Windows, the program `flm-app.exe` in the folders of `PATH`, and the folder
//!    `FLM` of the local application data folder (`%LOCALAPPDATA%`), where the installer for
//!    the current user puts it; on the other systems, the program `flm-app` in the folders of
//!    `PATH`, where the `.deb` and `.rpm` packages put it.
//!
//! The app's program is run directly, with the arguments, on every system: a running app
//! receives the arguments of a second start of its program through its hand-over to the
//! process that runs already. The program is detached from the terminal: it reads and
//! writes nothing of the terminal, and it keeps running after Ctrl+C in the terminal and
//! after the terminal closes. The program `flm` does not wait for it to end.
//!
//! Nothing here compares the versions of `flm` and of the app.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::args::{AppArgs, DocumentOptions};
use crate::{CANNOT_START, Carried, DONE, reporter};

/// The environment variable that gives the program of the desktop app, in place of the app
/// installed on this system: `FLM_APP`. An empty value counts as not set.
pub(crate) const APP_VARIABLE: &str = "FLM_APP";

/// A place where an installer of the app puts the app's program.
enum Place {
    /// The program at this path in each of the folders of [`application_folders`]: inside an
    /// application bundle of macOS.
    InApplicationFolders(&'static str),
    /// The program of this name in each of the folders of the search path `PATH`.
    OnSearchPath(&'static str),
    /// The program at this path in the folder that the environment variable (the first
    /// field) gives.
    UnderVariable(&'static str, &'static str),
}

/// The places where the app's installers put the app's program on this system, in the
/// order in which they are looked at. The bundle and the installers are made by Tauri's
/// tool from the app's `tauri.conf.json`, with the product name `FLM` and the program
/// `flm-app`: a bundle `FLM.app` on macOS, which the person moves to an applications folder;
/// on Windows, an installer for the current user, which installs into the folder of the
/// product name in the local application data folder; on Linux, `.deb` and `.rpm` packages,
/// which install the program into a folder of the search path.
const PLACES: &[Place] = if cfg!(target_os = "macos") {
    &[Place::InApplicationFolders("FLM.app/Contents/MacOS/flm-app")]
} else if cfg!(windows) {
    &[Place::OnSearchPath("flm-app.exe"), Place::UnderVariable("LOCALAPPDATA", "FLM/flm-app.exe")]
} else {
    &[Place::OnSearchPath("flm-app")]
};

impl Place {
    /// The paths at which the program is looked for, in order.
    fn candidates(&self) -> Vec<PathBuf> {
        match self {
            Place::InApplicationFolders(path) => {
                application_folders().into_iter().map(|folder| folder.join(path)).collect()
            }
            Place::OnSearchPath(name) => std::env::var_os("PATH")
                .map(|path| std::env::split_paths(&path).map(|folder| folder.join(name)).collect())
                .unwrap_or_default(),
            Place::UnderVariable(variable, path) => std::env::var_os(variable)
                .filter(|folder| !folder.is_empty())
                .map(|folder| vec![PathBuf::from(folder).join(path)])
                .unwrap_or_default(),
        }
    }

    /// The place, as the message of an app not found names it.
    fn described(&self) -> String {
        match self {
            Place::InApplicationFolders(path) => {
                let folders: Vec<String> =
                    application_folders().iter().map(|folder| format!("‘{}’", folder.display())).collect();
                format!("‘{path}’ in {}", folders.join(", "))
            }
            Place::OnSearchPath(name) => format!("‘{name}’ in the folders of ‘PATH’"),
            Place::UnderVariable(variable, path) => format!("‘{path}’ in ‘%{variable}%’"),
        }
    }
}

/// Returns the folders in which applications are installed on this system, in which the
/// bundle of the app and those of the editors are looked for. On macOS, these folders are
/// `/Applications` and the folder `Applications` in the home folder, which is given by the
/// environment variable `HOME` when this variable is set and not empty. On other systems,
/// the list is empty.
// The program, not the host library, gives these folders: where a platform keeps its
// applications stays out of the library, and the library's tests can use folders of their own.
pub(crate) fn application_folders() -> Vec<PathBuf> {
    if !cfg!(target_os = "macos") {
        return Vec::new();
    }
    let mut folders = vec![PathBuf::from("/Applications")];
    if let Some(home) = std::env::var_os("HOME").filter(|home| !home.is_empty()) {
        folders.push(PathBuf::from(home).join("Applications"));
    }
    folders
}

/// Why the desktop app is not used: it is not found, it cannot be started, or no screen can
/// be reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NoApp {
    /// The app is found nowhere ([`find`]).
    NotFound,
    /// The app's program cannot be started ([`start`]).
    NotStarted {
        /// The app's program.
        program: PathBuf,
        /// The reason the system gives.
        error: String,
    },
    /// The process runs in an SSH session ([`screen`]).
    SshSession,
    /// On Linux, no display is set ([`screen`]).
    NoDisplay,
}

impl NoApp {
    /// The message that reports why the app is not used. With `settings`, the path of the
    /// author's settings file, the message also gives the fix that leaves the app out: the
    /// key `open_in` set to `"watch"` in that file.
    pub(crate) fn message(&self, settings: Option<&Path>) -> String {
        let open_in = settings.map(|path| format!("set ‘open_in’ to ‘watch’ in ‘{}’", path.display()));
        // The same fix, after a message that gives no other fix.
        let or_open_in = open_in.as_ref().map(|fix| format!("; {fix}")).unwrap_or_default();
        match self {
            NoApp::NotFound => match &open_in {
                None => format!(
                    "Missing desktop app of FLM ({}); install the app, or set ‘{APP_VARIABLE}’ to its program",
                    described_places()
                ),
                Some(fix) => format!(
                    "Missing desktop app of FLM ({}); install the app, set ‘{APP_VARIABLE}’ to its program, or {fix}",
                    described_places()
                ),
            },
            NoApp::NotStarted { program, error } => {
                format!("Failed to start the desktop app ‘{}’: {error}{or_open_in}", program.display())
            }
            NoApp::SshSession => format!("Missing screen for the desktop app of FLM (SSH session){or_open_in}"),
            NoApp::NoDisplay => format!(
                "Missing screen for the desktop app of FLM (‘{DISPLAY}’ and ‘{WAYLAND_DISPLAY}’ not set){or_open_in}"
            ),
        }
    }
}

/// The places of [`PLACES`], as the message of an app not found names them.
fn described_places() -> String {
    let places: Vec<String> = PLACES.iter().map(Place::described).collect();
    places.join("; ")
}

/// Returns the program of the desktop app: the program of [`APP_VARIABLE`] when the variable
/// is set and not empty, else the first executable file among the places of [`PLACES`].
///
/// # Errors
///
/// [`NoApp::NotFound`] when the app is found nowhere.
pub(crate) fn find() -> Result<PathBuf, NoApp> {
    if let Some(program) = std::env::var_os(APP_VARIABLE).filter(|program| !program.is_empty()) {
        return Ok(PathBuf::from(program));
    }
    PLACES.iter().flat_map(Place::candidates).find(|candidate| executable(candidate)).ok_or(NoApp::NotFound)
}

/// The environment variables of an SSH session, one of which the SSH server sets.
const SSH_VARIABLES: [&str; 3] = ["SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY"];

/// The environment variable of the X display, on Linux.
const DISPLAY: &str = "DISPLAY";

/// The environment variable of the Wayland display, on Linux.
const WAYLAND_DISPLAY: &str = "WAYLAND_DISPLAY";

/// Checks that a window of the app can reach a screen: the process does not run in an SSH
/// session (none of the variables of [`SSH_VARIABLES`] is set), and, on Linux, a display is
/// set ([`DISPLAY`] or [`WAYLAND_DISPLAY`]). A variable with an empty value counts as not
/// set. The short form of the command line checks this before it starts the app; the command
/// `flm app`, which asks for the app by name, does not.
///
/// # Errors
///
/// [`NoApp::SshSession`] or [`NoApp::NoDisplay`].
pub(crate) fn screen() -> Result<(), NoApp> {
    let set = |variable: &str| std::env::var_os(variable).is_some_and(|value| !value.is_empty());
    if SSH_VARIABLES.iter().any(|variable| set(variable)) {
        return Err(NoApp::SshSession);
    }
    if cfg!(target_os = "linux") && !set(DISPLAY) && !set(WAYLAND_DISPLAY) {
        return Err(NoApp::NoDisplay);
    }
    Ok(())
}

/// Whether `path` is a file that can be executed: on Unix, a file with a permission to
/// execute it; elsewhere, any file.
fn executable(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    let permitted = std::os::unix::fs::PermissionsExt::mode(&metadata.permissions()) & 0o111 != 0;
    #[cfg(not(unix))]
    let permitted = true;
    metadata.is_file() && permitted
}

/// Starts `program`, the program of the app, with the arguments `args`, detached from the
/// terminal, and returns once it has started, without waiting for it to end.
///
/// The program's standard streams are the null device. On Unix, it runs in a session of
/// its own, without a controlling terminal: the signals of the terminal (Ctrl+C, the
/// hang-up of a closed terminal) do not reach it. On Windows, it runs without a console, in
/// a process group of its own.
///
/// # Errors
///
/// [`NoApp::NotStarted`] when the program cannot be started.
pub(crate) fn start(program: &Path, args: &[OsString]) -> Result<(), NoApp> {
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: the closure runs in the child between `fork` and `exec`, and calls only
        // `setsid`, which is async-signal-safe and touches no memory of the process.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 { Err(std::io::Error::last_os_error()) } else { Ok(()) }
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// The creation flags `DETACHED_PROCESS` and `CREATE_NEW_PROCESS_GROUP` of Windows.
        const DETACHED: u32 = 0x0000_0008 | 0x0000_0200;
        command.creation_flags(DETACHED);
    }
    match command.spawn() {
        Ok(mut child) => {
            // Waited for on a thread of its own, so that it leaves nothing behind once it
            // ends while `flm` still runs.
            std::thread::spawn(move || child.wait());
            Ok(())
        }
        Err(error) => Err(NoApp::NotStarted { program: program.to_owned(), error: error.to_string() }),
    }
}

/// Checks that `path` is a file that can be read.
///
/// # Errors
///
/// The message to report when `path` is not a file or cannot be read.
pub(crate) fn readable_file(path: &Path) -> Result<(), String> {
    match std::fs::metadata(path) {
        Ok(metadata) if !metadata.is_file() => Err(format!("Input ‘{}’ must be a file", path.display())),
        Ok(_) => std::fs::File::open(path)
            .map(drop)
            .map_err(|error| format!("Failed to read ‘{}’: {error}", path.display())),
        Err(error) => Err(format!("Failed to read ‘{}’: {error}", path.display())),
    }
}

/// Returns the arguments with which the app's program opens `documents` with `options`: the
/// options ([`DocumentOptions::to_args`]) and then each document as an absolute path. With
/// no document, there is no argument.
pub(crate) fn arguments(documents: &[PathBuf], options: &DocumentOptions) -> Vec<OsString> {
    let mut args: Vec<OsString> = Vec::new();
    if !documents.is_empty() {
        args.extend(options.to_args().into_iter().map(OsString::from));
        // A path that cannot be made absolute (an empty one) is refused by `readable_file`
        // before this point; it is given as it is.
        args.extend(documents.iter().map(|document| {
            std::path::absolute(document).unwrap_or_else(|_| document.clone()).into_os_string()
        }));
    }
    args
}

/// Runs the command `flm app` with `args`, and returns the exit status: 0 once the app's
/// program is started, and 2, after the error is reported, when an input is not a readable
/// file, when the app is not found or cannot be started, or when the executable does not
/// work with the app ([`Carried::works_with_app`]). Each input is checked before anything
/// starts.
pub(crate) fn app(args: &AppArgs, carried: &Carried) -> u8 {
    if !carried.works_with_app {
        reporter().error("Command ‘flm app’ may not be used with this program (it does not work with the desktop app)");
        return CANNOT_START;
    }
    let checked = args.inputs.iter().try_for_each(|input| readable_file(input));
    let started = checked.and_then(|()| {
        let program = find().map_err(|no_app| no_app.message(None))?;
        let arguments = arguments(&args.inputs, &args.options);
        start(&program, &arguments).map_err(|no_app| no_app.message(None))
    });
    match started {
        Ok(()) => DONE,
        Err(message) => {
            reporter().error(&message);
            CANNOT_START
        }
    }
}
