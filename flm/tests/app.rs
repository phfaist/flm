//! `flm app`, run as the binary: the documents and the options it gives the desktop app's
//! program, here a program standing for the app (the environment variable `FLM_APP`), and
//! the status without an app. No window opens.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// A fresh folder for one test, under the build folder.
fn folder(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("flm-app-{name}"));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

/// Checks that `flm app` gives the app's program the document as an absolute path, with
/// the options `-p` and `-O`, in a form that the app's command line parses back
/// ([`flm::DocumentOptions::parse_line`]), and ends with status 0.
#[cfg(unix)]
#[test]
fn the_app_is_given_the_document_as_an_absolute_path_with_the_options() {
    use std::os::unix::fs::PermissionsExt;
    let dir = folder("given");
    std::fs::write(dir.join("paper.flm"), "Hello world.\n").unwrap();
    // The stand-in writes its arguments, a line each, beside it once it has all of them.
    let record = dir.join("given.txt");
    let program = dir.join("app.sh");
    let script = format!(
        "#!/bin/sh\nfor word in \"$@\"; do printf '%s\\n' \"$word\"; done > '{record}.part'\nmv '{record}.part' '{record}'\n",
        record = record.display()
    );
    std::fs::write(&program, script).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_flm"))
        .args(["app", "-p", "text", "-O", "text.width=60", "paper.flm"])
        .current_dir(&dir)
        .env("FLM_APP", &program)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(0));
    let start = Instant::now();
    while !record.exists() {
        assert!(start.elapsed() < Duration::from_secs(60), "the app's program was not started");
        std::thread::sleep(Duration::from_millis(20));
    }
    let given = std::fs::read_to_string(&record).unwrap();
    let line = std::iter::once("flm-app").chain(given.lines());
    let (options, documents) = flm::DocumentOptions::parse_line(line).unwrap();
    assert_eq!(options.profile.as_deref(), Some("text"));
    assert_eq!(options.options, ["text.width=60"]);
    assert_eq!(documents, [dir.join("paper.flm")]);
}

/// Checks that `flm app` ends with status 2 when the app cannot be started (a program of
/// `FLM_APP` that does not exist) and, on Linux, when no app is found on the search path.
#[test]
fn without_an_app_the_status_is_2() {
    let dir = folder("none");
    std::fs::write(dir.join("paper.flm"), "Hello world.\n").unwrap();
    let missing = Command::new(env!("CARGO_BIN_EXE_flm"))
        .args(["app", "paper.flm"])
        .current_dir(&dir)
        .env("FLM_APP", dir.join("no-such-app"))
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(2));
    if cfg!(target_os = "linux") {
        let unfound = Command::new(env!("CARGO_BIN_EXE_flm"))
            .args(["app", "paper.flm"])
            .current_dir(&dir)
            .env_remove("FLM_APP")
            .env("PATH", &dir)
            .output()
            .unwrap();
        assert_eq!(unfound.status.code(), Some(2));
    }
}
