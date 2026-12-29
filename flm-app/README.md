# FLM, the desktop application

The crate `flm-app` builds FLM's desktop application. The application shows a
live preview of an FLM document, which updates automatically as you edit the
document in your usual editor.

The application also provides tools to view any problems that occurred during
the build, to set the document metadata (title, date, authors), as well as to
edit the front matter FLM settings.  These tools are also those you find if
you run `flm watch`'s preview server.

## Installing the application

Each [release of FLM](https://github.com/phfaist/flm/releases) has the
application for download, in files whose names begin with `flm-app-X.Y.Z`, where
`X.Y.Z` is the version:

- macOS 14.5 or later, on Apple silicon and Intel: Open the disk image
  `flm-app-X.Y.Z-macos-universal.dmg` and move `FLM.app` to the Applications
  folder.  Open it once; then go to *System Settings > Privacy & Security >
  Open Anyway*.
- Windows 10 or later, on x86_64: run the installer
  `flm-app-X.Y.Z-windows-x86_64-setup.exe`.
- Debian 13, Ubuntu 24.04, or later:
  `sudo apt install ./flm-app-X.Y.Z-linux-x86_64.deb`
  (or `linux-arm64` on ARM).
- Fedora 40 or later: `sudo dnf install ./flm-app-X.Y.Z-linux-x86_64.rpm`
  (or `linux-arm64` on ARM).
- Linux simple tarball: download and unpack
  `flm-app-X.Y.Z-linux-x86_64.tar.gz`
  (or `linux-arm64` on ARM) and run `bin/flm-app`.

The files are not signed with a certificate, so macOS and Windows show a warning
the first time you start the FLM Desktop Application:

- macOS says that it could not verify the application. Close the message, open *System
  Settings > Privacy & Security*, and click *Open Anyway* beside the line on
  FLM. Alternatively, run
  `xattr -dr com.apple.quarantine /Applications/FLM.app`.
- Windows shows *Windows protected your PC* when you start the installer. Click
  *More info*, then *Run anyway*.

## Checking for updates

The application checks whether a newer release of FLM exists, and shows you
where to get it. The application does not download or install anything itself:
you install a new version from the files of its release page, as described
above, and the new version replaces the installed one.

A check sends one request to GitHub (`api.github.com`) for the latest release
of FLM, and compares the version of this release with the version of the
application. Pre-releases are not considered. There are two kinds of checks:

- A *scheduled check* runs without your asking, once a day by default. It
  shows a window only when a newer release exists. When there is none, or when
  the check fails (for instance, without a network connection), nothing is
  shown.
- A *requested check* runs when you choose the menu item *Check for Updates…*
  (in the application menu on macOS, in *Help* on Windows and Linux). It always
  shows its result: the newer release, the message *You're up to date*, or the
  reason why the check failed.

When a newer release exists, the window *New version available* shows the
version of the release, the installed version, and a link to the release page,
with three buttons:

- *Install manually* opens the release page in your browser. Download the file
  for your system from this page, and install it.
- *Skip version* makes the scheduled checks stop showing this release. They
  show the release after it again. A requested check still shows a skipped
  release.
- *Not now* closes the window. The next scheduled check shows the release
  again, and so does closing the window in any other way.

Every window of a check has the select box *Check for updates*, with which you
choose how often the scheduled checks run: *Weekly*, *Daily* or *Never*. The
choice is saved as the key `check_for_updates` of your settings file (see
below).

## Opening documents from a terminal

The application's command line is:

```text
flm-app [-p PROFILE] [-O FEATURE.KEY=VALUE]… [FILE…]
```

It opens a window on the live preview of each document `FILE`. The options `-p`
(the profile to build with) and `-O` (a setting of a feature) have the meaning
they have for `flm watch`, and apply to every document of the command line: for
instance, `flm-app -p text paper.flm` previews `paper.flm` as plain text. With no
file, the application shows its welcome window. An invalid command line is
reported in a message dialog, and `flm-app --help` prints the help of the
command line.

One process of the application runs at a time: a second start hands its command
line to the running application and ends. A document that is already open then
comes to the front; asked for again with options, its preview is built again
with these options, in the same window.

The `flm` command-line program opens documents in the application with
`flm app [-p PROFILE] [-O FEATURE.KEY=VALUE]… [FILE…]`: it finds the
application, starts it with the documents and ends, without waiting for it. The
environment variable `FLM_APP` gives the application's program, for instance one
built from the source:

```sh
FLM_APP=flm-app/target/debug/flm-app flm app paper.flm
```

The shortest command, `flm paper.flm`, opens the document in the application
when the application is installed, and otherwise in `flm watch`'s preview in the
browser, with a warning that says why. The key `open_in` of the settings file
(below) chooses: `"app"` always asks for the application, and `"watch"` always
opens the browser, with no warning. The guide chapter "The flm command-line
tool" describes `flm app` and this short form in full.

## Zooming

In a document's window, *View > Zoom In* (Ctrl+= or Cmd+=), *Zoom Out* (Ctrl+-
or Cmd+-) and *Actual Size* (Ctrl+0 or Cmd+0) zoom the output that the window
shows, the HTML page, the text or the PDF's pages, and leave the status bar and
the panel at their size. They act as the zoom keys of `flm watch`'s preview, and
the level shown in the status bar follows them. *Actual Size* brings an HTML
page or a text back to 100%, and a PDF back to the level that fits the width of
its first page in the view, at most 100%. The levels are viewer settings, shared
by every document (see "The settings file" below). In the other windows (the
help, the welcome window, the updates window, the Preferences window), the same
items zoom the whole window.

## Back and Forward

In a document's window, a click on a link to another place of the output, such
as an entry of the table of contents or a reference to a section, scrolls there,
in an HTML page as in a PDF. *View > Back* (Ctrl+[ or Cmd+[) then returns to the
place of the click, and *View > Forward* (Ctrl+] or Cmd+]) goes to the link's
place again, as the mouse's back and forward buttons do, and, for a PDF, the
*Back* and *Forward* buttons above the pages. On Linux, the mouse's buttons do
nothing: WebKitGTK, the web view of the application there, passes them to the
page as the main button (version 2.52). A link of the PDF to a web address
opens in the system's browser, and a link to a `mailto:` address in the
system's mail program. In a help window, the two items go back and forward
among the help pages shown, as the window's own *Back* and *Forward* do. In the
other windows, they do nothing.

## Printing

The application prints nothing itself. *File > Print…* (Ctrl+P or Cmd+P), in a
document's window or in a help window opened from it, shows the message "To
print this document, export it to HTML or PDF and print using your preferred
application." Its button *Export…* brings the document's window to the front
and opens its *Export* tab, where you export the document; *Cancel* closes the
message. In the other windows, the item does nothing. In `flm watch`'s preview,
in a browser, Ctrl+P (or Cmd+P) prints the output.

## The Preferences window

The Preferences window holds the viewer settings: the theme, the size of the
controls, the editor in which the document opens, and the other choices of the
*Viewer* tab of `flm watch`'s preview. It opens at *File > Preferences…*
(Ctrl+,) on Windows and Linux, and at *Settings…* (Cmd+,) in the application
menu on macOS, where the window is named *Settings*. The window belongs to no
document: it opens with or without documents open, and a change made in it
applies at once to every document's window, and the reverse. A document's window
has no *Viewer* tab. When no editor is set, *Edit* in a document's window opens
the Preferences window, where you choose one.

## The settings file

The application and `flm watch` share the *viewer settings*: the editor in which
a clicked place of the document opens, the theme, the panel's place and size,
the levels of the zoom, and the other choices of the Preferences window (the
*Viewer* tab of `flm watch`). They are kept
in your settings file, `~/.flm/settings.json`, a JSON object whose keys are at
its top level. The same file holds the key `open_in` of the `flm` program, which
the application keeps as it is, the key `citations_github_token`, which both
read, and the application's own key `check_for_updates`:

```json
{
  "open_in": "app",
  "editor": "code",
  "theme": "dark",
  "check_for_updates": "daily"
}
```

The key `check_for_updates` sets how often the application checks for updates
on its own (see "Checking for updates" above): `"weekly"`, `"daily"` or
`"never"`. Without the key, the application checks daily.

The key `citations_github_token` holds the GitHub token with which the details
of cited repositories (`\cite{github:OWNER/REPO}`) are fetched, or `null` for no
token.

The application also keeps data of its own in `~/.flm/app.json`: the list of
the documents opened last, for *File > Open Recent*, the time of the last check
for updates, and the release that you skipped. It reads your own starter
documents from `~/.flm/starters/` (see below).

## Quick build & run of the application from source

To build the FLM desktop application from source, you'll need a sufficiently recent
Rust version (as of writing these lines this is Rust 1.94 or later; see the
`rust-version` value of `flm-app/Cargo.toml`).

To build and run the application in one go:

```sh
cargo run --manifest-path flm-app/Cargo.toml -- paper.flm
```

This command builds the application in the folder `flm-app/target/` and opens a
window on the preview of `paper.flm`. The program `flm-app/target/debug/flm-app`
can then be run directly, with one or several documents: `flm-app paper.flm
notes.flm` opens one window per document. With no document, the application
shows its welcome window (see below).

On Linux, the application needs the libraries of the system's web view
(WebKitGTK) and of the windows (GTK), with their development files. On Debian
and Ubuntu, they are in the packages `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`,
`libsoup-3.0-dev`, `libjavascriptcoregtk-4.1-dev`, `librsvg2-dev`,
`libayatana-appindicator3-dev` and `libxdo-dev`. On macOS and Windows, the
application uses the web view of the system and needs no other library.

On macOS and Linux, the application sets its program search path (the
environment variable `PATH`) at its start to the search path of your login
shell. The programs that a build starts, such as `latexmk`, and the command of
your editor are then found as in a terminal, also when the application is
started from the desktop (on macOS, from the Finder or the Dock), whose search
path contains the system's folders alone. When the environment variable `SHELL`
is not set, or when the login shell fails, gives no answer within five seconds
or gives an empty one, the application keeps the search path it was started
with.

## Building the application bundle on macOS

On macOS, Tauri's command-line tool builds the application as a bundle,
`FLM.app`, which the Finder shows with its icon and starts like any other
application. The tool is installed once, with cargo:

```sh
cargo install tauri-cli --version "^2" --locked
```

The bundle is then built from the folder `flm-app/`:

```sh
cd flm-app
cargo tauri build --bundles app
```

This command builds the program in release mode and writes the bundle to
`flm-app/target/release/bundle/macos/FLM.app`. You can move the bundle to the
Applications folder. The bundle declares that the application opens the files
with the extension `.flm` (as a viewer): the Finder then offers FLM in *Open
With* for these files, and a file dropped on the application's icon in the Dock
opens in a window.

## Building the application installer

To build a full release installer, one uses the same command `cargo tauri build --bundles ...`
as above, with a different option value:

- For a disk image on macOS: `--bundles dmg`;
- For an installer on Windows: `--bundles nsis`;
- For packages on Linux: `--bundles deb,rpm`.

The packages are placed within `flm-app/target/release/bundle/`.

The packages are also more directly generated with the github workflow
`.github/workflows/release.yml`.

The desktop entry of the Linux packages does not declare the `.flm` files: a
declaration there names a media type, and `.flm` files have none. The tool is
not set up to make updates of the application.

The bundle has an ad-hoc signature (the setting `signingIdentity`, `-`) with no
developer and which is not notarized (see above for how to run it nevertheless).

The setting `minimumSystemVersion` is the first version of macOS whose web view
has the CSS function `light-dark()` (WebKit of Safari 17.5), with which the
tools page sets its colors.

## The app's starter documents

A starter document is an FLM file that *File > New* copies to make a new
document. The copy is the starter's text with four variables replaced:

- `@@NAME@@` is the new file's name without `.flm` (`notes` for `notes.flm`);
- `@@DATE@@` is the day of the copy in your time zone, written `YYYY-MM-DD`
  (`2026-12-12`);
- `@@NAME_YAML_SQ_ESCAPED@@` and `@@DATE_YAML_SQ_ESCAPED@@` are the same two values
  escaped for a text of the front matter between single quotation marks: each
  single quotation mark of the value doubled, and no quotation mark added around
  it. The starter writes the quotation marks:
  `title: '@@NAME_YAML_SQ_ESCAPED@@'` gives `title: 'John''s notes'` for the file
  `John's notes.flm`, and `title: 'Notes on @@NAME_YAML_SQ_ESCAPED@@'` gives
  `title: 'Notes on John''s notes'`. The front matter is read without an error
  whatever the file's name.

`@@NAME@@` and `@@DATE@@` are replaced as plain text, wherever they stand: a
file name with a character that FLM reads as markup, such as `%` or `\`, gives a
document with a problem, which the preview shows. The four variables are
replaced in one pass, so that a file name that holds `@@DATE@@` is copied as
written. No further variables are defined and any other occurrences of `@@` are
left unchanged.

The application has a few built-in starters, bundled in the application itself.
You may place your own starter files in `~/.flm/starters/`, and they will be offered
alongside the built-in ones.

## The `flm-app` crate and its checks

The crate stands outside the repository's cargo workspace: it has a
`[workspace]` table and a lock file of its own, and its build folder is
`flm-app/target/`. Its dependencies require a version of Rust above the floor of
the workspace, and the system's libraries listed above, which the checks of the
workspace do not need. The crate depends on the crates `flm` and `flm-host` of
the repository by path, and runs each document's preview with
[`flm::preview`](../flm/src/preview.rs).

The checks for `flm-app` can be run with the repository's `script/check.sh` script.
Run our checks by requesting the `app` part:

```sh
scripts/check.sh app
```

When the version or the dependencies of the workspace's crates change, the lock
file of the application is regenerated with the packages already downloaded, so
that cargo takes no newer version of the other packages from the registry:

```sh
cargo generate-lockfile --manifest-path flm-app/Cargo.toml --offline
```


## Further maintainer/developer notes

### bundling

The bundle's settings are in the section `bundle` of `flm-app/tauri.conf.json`:
the icons, the category, the short description, the copyright line and the file
types. The *About FLM* panel shows the same short description and copyright
line, read from this section. The windows' icon on Linux and macOS is the first
PNG file of the list of icons, which is why `icons/icon.png`, the largest, comes
first.

The icons in `flm-app/icons/` are made from one source, `icons/app-icon.svg`:
the letters of FLM's logo on a light plate in the shape of macOS's icons, on a
canvas of 1024 by 1024 pixels. The file `icons/app-icon.png` is the picture of
this source at 1024 by 1024, with a transparent ground. After a change of the
source, make the picture again, for instance with Google Chrome on macOS, from
the folder `flm-app/icons/`:

```sh
"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" --headless \
  --hide-scrollbars --default-background-color=00000000 --window-size=1024,1024 \
  --screenshot=app-icon.png app-icon.svg
```

Then make the set of icons from the picture, from the folder `flm-app/`:

```sh
cargo tauri icon icons/app-icon.png
```

Tauri's tool also reads the SVG source directly
(`cargo tauri icon icons/app-icon.svg`), with the same result. The tool writes
the icons for phones and for the Windows store too (the folders `icons/android/`
and `icons/ios/`, the files `icons/Square*Logo.png`, `icons/StoreLogo.png` and
`icons/64x64.png`); the application does not use them, and they are deleted. The
files kept are `icon.icns` (macOS), `icon.ico` (Windows), `32x32.png`,
`128x128.png`, `128x128@2x.png` and `icon.png`.

### license files

The applications of a release contain the licenses of the third-party code and
data that they hold. The menu item *Third-Party Licenses*, beside *About FLM*,
opens them in the browser. An application built with the commands above does not
contain them, and does not have the menu item.

To build an application or an installer that contains them, install cargo-about,
write the license files into `flm-app/target/licenses/`, and add the
configuration file `flm-app/tauri.licenses.conf.json` to the build. From the
repository's root:

```sh
cargo install --locked --features cli cargo-about@0.9.3
scripts/third-party-licenses.py flm-app flm-app/target/licenses
cd flm-app
cargo tauri build --bundles app --config tauri.licenses.conf.json
```

The bundle holds these files in its folder `licenses`. The Linux packages also
install them in `/usr/share/doc/flm/`.

The script collects the licenses of the Rust libraries by itself. It stops when a
library's license is not among the accepted ones, which are listed in
`scripts/licenses/about.toml`. Any other third-party file that the application
embeds, such as a font or a JavaScript library, must be added to the list
`EMBEDDED` of the script.

Tauri's setting `licenseFile` is left unset on purpose: with it, the Windows
installer and the macOS disk image ask the user to accept the license.

### starters

The built-in starters live in `flm-app/starters/` and are declared in the table
of `flm-app/src/starter/shipped.rs`. The pictures on their cards are SVG files
placed in `flm-app/pages/thumbnails/`. A script makes from the starters
and which are committed with them. After a change of a built-in starter, make
the pictures again, from the repository's root:

```sh
flm-app/make-thumbnails.sh
```

The script renders each starter to HTML with the `flm` of the repository, and
converts the upper part of the page to SVG. It needs Google Chrome or Chromium,
Poppler's `pdftocairo` and a network connection.
