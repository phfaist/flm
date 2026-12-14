//! The program search path of the app (Unix): the `PATH` of the author's login shell.
//!
//! An application started from the desktop gets the environment of the desktop session, not
//! the one of the author's terminal. On macOS its `PATH` holds the system's folders alone, so
//! that the programs which the previews start (`latexmk`, `magick`, an editor's command)
//! are not found when they are installed elsewhere, while `flm watch` in a terminal finds
//! them. At its start, the app therefore asks the author's login shell (the environment
//! variable `SHELL`) for its `PATH` and sets the process's `PATH` to the answer, as code
//! editors with a window of their own do. On Windows the desktop session has the author's
//! `PATH`, and the app leaves it as it is.
//!
//! The shell runs as a login shell that also reads the files of an interactive shell, where
//! many authors set their `PATH`, and prints `PATH` between two markers, so that what the
//! shell's own files print does not count. The app waits for the answer at most
//! [`SHELL_BOUND`] and stops a shell that takes longer. It leaves `PATH` as it is when there
//! is no `SHELL`, when the shell fails or takes longer than the bound, and when the answer is
//! empty; it says nothing then.
//!
//! The shell runs in a session of its own, without a controlling terminal. An interactive
//! shell takes the terminal it finds for its job control: started in the app's session from
//! a terminal, it could stop the app (a start in the background), or leave the terminal to
//! its own process group once it is stopped at the bound, so that Ctrl-C no longer reaches
//! the app.
//!
//! The process's environment may only change while no other thread runs, so the app sets
//! `PATH` first thing in `main`, and this module starts no thread: the shell writes its answer
//! into a temporary file, which the app reads once the shell has ended. A pipe would need a
//! thread to read it while the app waits, and a program that the shell's files leave running
//! in the background could keep that pipe, and the thread, open.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How long the app waits at most for the shell's answer at its start.
pub const SHELL_BOUND: Duration = Duration::from_secs(5);

/// How often the app checks whether the shell has ended while it waits.
const POLL_INTERVAL: Duration = Duration::from_millis(10);

/// The marker that the shell prints before `PATH`.
const START_MARKER: &str = "_FLM_APP_PATH_START_";

/// The marker that the shell prints after `PATH`.
const END_MARKER: &str = "_FLM_APP_PATH_END_";

/// Sets the process's `PATH` to the `PATH` of the author's login shell, when the shell gives
/// one within [`SHELL_BOUND`]; leaves it as it is otherwise.
///
/// Call it before the process starts any thread.
pub fn set_from_login_shell() {
    let Some(shell) = std::env::var_os("SHELL").filter(|shell| !shell.is_empty()) else {
        return;
    };
    if let Some(path) = login_shell_path(&shell, SHELL_BOUND) {
        // SAFETY: the caller runs this before the process starts any thread, and this module
        // starts none, so no other thread reads or writes the environment.
        unsafe { std::env::set_var("PATH", path) };
    }
}

/// The `PATH` that the shell `shell`, run as an interactive login shell, prints within
/// `bound`; `None` when it fails, takes longer, or prints an empty one.
fn login_shell_path(shell: &OsStr, bound: Duration) -> Option<OsString> {
    let mut answer = answer_file()?;
    // The form that `sh`, `bash`, `zsh` and `fish` all accept.
    let command = format!("printf '%s' {START_MARKER}; printenv PATH; printf '%s' {END_MARKER}");
    let mut command_line = Command::new(shell);
    command_line
        .args(["-i", "-l", "-c", &command])
        .stdin(Stdio::null())
        .stdout(answer.try_clone().ok()?)
        .stderr(Stdio::null());
    // SAFETY: the closure only calls `setsid`, which may be called between `fork` and `exec`
    // (it is async-signal-safe), and reads `errno`.
    unsafe { command_line.pre_exec(start_session) };
    let mut child = command_line.spawn().ok()?;
    if !ended_within(&mut child, bound) {
        // The shell is stopped and reaped; its answer, if any, does not count.
        let _ = child.kill();
        let _ = child.wait();
        return None;
    }
    let mut output = Vec::new();
    answer.seek(SeekFrom::Start(0)).ok()?;
    answer.read_to_end(&mut output).ok()?;
    shell_answer(&output).map(|path| OsStr::from_bytes(path).to_owned())
}

/// Makes the calling process the leader of a session of its own, without a controlling
/// terminal; run in the shell's process before it starts.
fn start_session() -> std::io::Result<()> {
    // SAFETY: `setsid` takes no argument and touches no memory of the process.
    if unsafe { libc::setsid() } == -1 { Err(std::io::Error::last_os_error()) } else { Ok(()) }
}

/// Whether `child` ends within `bound`.
fn ended_within(child: &mut Child, bound: Duration) -> bool {
    let deadline = Instant::now() + bound;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return true,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(POLL_INTERVAL),
            Ok(None) | Err(_) => return false,
        }
    }
}

/// A file in the system's temporary folder for the shell's answer, open for reading and
/// writing. Its name is removed at once: the file lives as long as the handles on it.
fn answer_file() -> Option<File> {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|time| time.subsec_nanos()).unwrap_or(0);
    let name: PathBuf = std::env::temp_dir().join(format!("flm-app-path-{}-{nanos}", std::process::id()));
    let file = File::options().read(true).write(true).create_new(true).open(&name).ok()?;
    std::fs::remove_file(&name).ok()?;
    Some(file)
}

/// The `PATH` in what the shell printed: the text between the first start marker and the
/// end marker after it, without the line end that ends it: a final `\n`, `\r\n` or lone
/// `\r` is dropped. `None` when a marker is missing or the text is empty.
fn shell_answer(output: &[u8]) -> Option<&[u8]> {
    let start = find(output, START_MARKER.as_bytes())? + START_MARKER.len();
    let rest = &output[start..];
    let path = &rest[..find(rest, END_MARKER.as_bytes())?];
    let path = path.strip_suffix(b"\n").unwrap_or(path);
    let path = path.strip_suffix(b"\r").unwrap_or(path);
    (!path.is_empty()).then_some(path)
}

/// The position of the first `needle` in `haystack`.
fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marked(path: &str) -> String {
        format!("{START_MARKER}{path}\n{END_MARKER}")
    }

    #[test]
    fn the_answer_is_the_text_between_the_markers() {
        let output = format!("Welcome!\n{}bye\n", marked("/opt/bin:/usr/bin"));
        assert_eq!(shell_answer(output.as_bytes()), Some(&b"/opt/bin:/usr/bin"[..]));
    }

    #[test]
    fn a_line_end_of_either_form_is_dropped() {
        let output = format!("{START_MARKER}/usr/bin\r\n{END_MARKER}");
        assert_eq!(shell_answer(output.as_bytes()), Some(&b"/usr/bin"[..]));
        let output = format!("{START_MARKER}/usr/bin\n{END_MARKER}");
        assert_eq!(shell_answer(output.as_bytes()), Some(&b"/usr/bin"[..]));
        let output = format!("{START_MARKER}/usr/bin{END_MARKER}");
        assert_eq!(shell_answer(output.as_bytes()), Some(&b"/usr/bin"[..]));
    }

    #[test]
    fn a_path_that_is_not_utf8_is_kept_as_it_is() {
        let mut output = START_MARKER.as_bytes().to_vec();
        output.extend_from_slice(b"/opt/\xff/bin\n");
        output.extend_from_slice(END_MARKER.as_bytes());
        assert_eq!(shell_answer(&output), Some(&b"/opt/\xff/bin"[..]));
    }

    #[test]
    fn a_missing_marker_or_an_empty_answer_gives_none() {
        assert_eq!(shell_answer(b""), None);
        assert_eq!(shell_answer(b"/usr/bin\n"), None);
        assert_eq!(shell_answer(format!("{START_MARKER}/usr/bin\n").as_bytes()), None);
        assert_eq!(shell_answer(format!("/usr/bin\n{END_MARKER}").as_bytes()), None);
        assert_eq!(shell_answer(marked("").as_bytes()), None);
    }

    #[test]
    fn an_end_marker_before_the_start_marker_does_not_count() {
        let output = format!("{END_MARKER}{}", marked("/usr/bin"));
        assert_eq!(shell_answer(output.as_bytes()), Some(&b"/usr/bin"[..]));
    }
}
