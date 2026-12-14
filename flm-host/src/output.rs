//! This module writes the outputs of a build: it computes the path of each output file,
//! and passes the files to a *sink*, which writes them to disk or keeps them in memory.
//!
//! A run produces each output as an [`ArtifactSet`]. An
//! [artifact](flm_core::core::artifact::Artifact) is one output file held as a value,
//! such as an HTML page or a copy of an image. The *entry artifact* of an output represents
//! the output as a whole, such as the HTML page; the other artifacts are files that the
//! entry artifact uses. A *folder artifact* contains the files of a folder. The module
//! [`flm_core::core::artifact`] describes these terms.
//!
//! # Naming the files
//!
//! A *naming scheme* computes the path of each artifact, relative to the output folder.
//! The naming scheme of the host is [`Naming`]. The paths that [`Naming`] computes for a
//! build all begin with one *stem*, which is a file name without extension. For
//! instance, with `flm render -o out/paper.html`, the stem is `paper`: the HTML page is
//! written as `out/paper.html`, and a copy of an image as `out/paper-plot-3fa9c2d1.png`.
//!
//! An artifact that has a [fixed path](flm_core::core::artifact::Artifact::fixed_path) is
//! written at this path, for instance the style file that a LaTeX document loads by its
//! name. [`EntryNames`] gives the entry artifacts of selected outputs paths of their own;
//! the `write` feature uses it for the setting `write.output_names`.
//!
//! # Writing the files
//!
//! [`place`] computes the paths of the artifacts of one output, and returns the files with
//! their paths as [`NamedFile`]s. A [`Sink`] receives the named files of all outputs of a
//! build in one call. The files of one call are a *delivery*. [`DiskSink`] writes the
//! files under a folder on disk, and [`MemorySink`] keeps them in memory. A program can
//! implement its own sink: for instance, the `flm` program has a sink that prints one file
//! on standard output.
//!
//! The `write` feature ([`crate::stdpkg::write`]) calls [`place`] for each output of the
//! build, and passes the files to the sink of the request
//! ([`Request::sink`](crate::session::Request::sink)). When the files of an output cannot
//! be placed, the `write` feature passes no file to the sink, and no output of the build
//! is written. Two outputs can contain a file at the same path, for instance when the
//! compose templates of both outputs ship the same stylesheet. If the two files have the
//! same bytes and media type, they are one file, which is written once. If the two files
//! differ, the `write` feature reports an error and passes no file to the sink.
//!
//! A sink that keeps the files of earlier deliveries, such as [`DiskSink`] and
//! [`MemorySink`], removes stale files: when it receives an output again, it removes each
//! file of the previous delivery of this output that the new delivery does not contain.
//!
//! # Other files
//!
//! [`write_file`] writes one file that is not the output of a document, such as the schema
//! of the settings that `flm schema` writes. [`OutputFolder`] computes the address at which
//! an output refers to a file that it does not contain, such as an image under the
//! graphics strategy `reference`.
//!
//! [`DiskSink`], [`write_file`] and [`disk_destination`] require the cargo feature `fs`.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Component, Path};
use std::sync::Mutex;

use flm_core::core::artifact::{ArtifactData, ArtifactNamer, ArtifactRef, ArtifactSet, NamingScope, RelPath, media_type_of, path_of};
use flm_core::core::registry::RegisteredOutput;
use flm_core::progress::Scope;
#[cfg(feature = "fs")]
use flm_core::progress::{Counted, Kind, Unit};

use crate::files::{BuildFiles, resolved_as_text};
use crate::files::system::to_system;

/// A `Naming` is the naming scheme of the host: it computes the path of each artifact that
/// a build writes, relative to the output folder.
///
/// All paths that a `Naming` computes for a build begin with one *stem*, which is a file
/// name without extension. The stem is `index` for [`Naming::Folder`], and is derived
/// from a file name given by the user for [`Naming::File`]. The path of an artifact is the
/// following:
///
/// - `STEM.EXT` for the entry artifact of an output, as in `paper.html`;
/// - `STEM-NAME.EXT` for any other artifact, where `NAME` is the name of the artifact
///   ([`ArtifactId::name`](flm_core::core::artifact::ArtifactId::name)), as in
///   `paper-plot-3fa9c2d1.png`;
/// - `STEM-NAME` for a folder artifact ([`ArtifactRef::folder`]), with no extension.
///
/// `EXT` is the extension given in the description of the artifact
/// ([`ArtifactRef::extension`]), or, when none is given, the usual extension of the media
/// type of the artifact, such as `png` for `image/png`. When neither is known, the path
/// has no extension. For the entry artifact of an output, [`path_of`] gives the extension
/// declared for the output.
///
/// Set the naming scheme of a build in
/// [`Request::naming`](crate::session::Request::naming). The `write` feature
/// ([`crate::stdpkg::write`]) contributes it to the [service
/// slot](flm_core::core::services) `flm.artifacts.namer`, from which the stages obtain the
/// paths of the artifacts.
/// [`disk_destination`] returns the naming scheme for a path given by the user.
///
/// # Examples
///
/// ```
/// use flm_core::core::artifact::{ArtifactId, ArtifactNamer, ArtifactRef, NamingScope, ScopedOutput};
/// use flm_host::output::Naming;
///
/// let scope = NamingScope {
///     outputs: vec![
///         ScopedOutput { name: "html".into(), extension: "html".to_string() },
///         ScopedOutput { name: "text".into(), extension: "txt".to_string() },
///     ],
/// };
/// let id = ArtifactId::new("graphics", "plot-3fa9c2d1");
/// let copy = ArtifactRef { id: &id, entry: false, media_type: "image/png", extension: Some("png"), output: None, folder: false };
/// let naming = Naming::File { name: "paper.txt".to_string() };
/// assert_eq!(naming.url_of(&copy, &scope).as_str(), "paper-plot-3fa9c2d1.png");
/// assert_eq!(Naming::Folder.url_of(&copy, &scope).as_str(), "index-plot-3fa9c2d1.png");
/// // A folder artifact is named with no extension.
/// let id = ArtifactId::new("compose", "icons");
/// let icons = ArtifactRef { id: &id, entry: false, media_type: "", extension: None, output: None, folder: true };
/// assert_eq!(naming.url_of(&icons, &scope).as_str(), "paper-icons");
/// assert_eq!(Naming::Folder.url_of(&icons, &scope).as_str(), "index-icons");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Naming {
    /// The stem is `index`: the entry artifact of each output is written as `index.EXT`,
    /// and every other artifact as `index-NAME.EXT`. The `flm` program uses this variant
    /// for `-o FOLDER/`.
    Folder,
    /// The stem is derived from the file name `name` given by the user, as with the option
    /// `-o FILE` of the `flm` program. If `name` ends with `.` and the extension of an
    /// output of the build, the stem is `name` without this ending. Otherwise, the stem is
    /// `name`. For instance, for a build that produces the outputs `html` and `text`, the
    /// names `paper.html`, `paper.txt` and `paper` all give the stem `paper`. A name that
    /// consists only of such an ending, such as `.html`, is the stem as it is.
    ///
    /// The entry artifact of each output always has the extension of the output, even when
    /// `name` has another extension. For instance, for a build that produces only the
    /// output `html`, the name `notes.txt` gives the stem `notes.txt`, and the entry
    /// artifact is written as `notes.txt.html`.
    File {
        /// The file name, as the user gave it.
        name: String,
    },
}

impl Naming {
    /// Returns the stem of the file names of a build that produces the outputs in `scope`
    /// (see [`Naming`]).
    pub(crate) fn stem(&self, scope: &NamingScope) -> String {
        match self {
            Naming::Folder => String::from("index"),
            Naming::File { name } => {
                let matched = scope.outputs.iter().find_map(|output| name.strip_suffix(&format!(".{}", output.extension)));
                match matched {
                    Some(stem) if !stem.is_empty() => stem.to_string(),
                    _ => name.clone(),
                }
            }
        }
    }
}

/// An `OutputFolder` stores the folder in which an output is written, together with the
/// current folder of the program. Its method [`address_of`](OutputFolder::address_of)
/// computes the address at which the output refers to a file that the output does not
/// contain, such as an image under the graphics strategy `reference`.
///
/// Such an address is relative to the output folder. For instance, a page written in the
/// folder `out` refers to the image `figures/plot.png` by the address
/// `../figures/plot.png`. The host reads a file at a path that is relative to the current
/// folder or absolute, with `/` between the names ([`crate::files`](crate::files#paths)).
/// The output folder is written in the same form.
///
/// When the output folder is above the current folder, as with the option
/// `-o ../site/page.html` of the `flm` program, the address contains the name of the
/// current folder. For instance, seen from the output folder `../site`, the file
/// `plot.png` of the current folder `/home/me/paper` has the address `../paper/plot.png`.
/// The host library does not read the current folder of the process, so the program gives
/// its absolute path with [`with_current`](OutputFolder::with_current).
///
/// Set the output folder of a build in
/// [`Request::output_folder`](crate::session::Request::output_folder).
///
/// # Examples
///
/// ```
/// use flm_host::output::OutputFolder;
///
/// let beside = OutputFolder::default();
/// assert_eq!(beside.address_of("doc/figures/plot.png"), "doc/figures/plot.png");
/// let out = OutputFolder::new("out");
/// assert_eq!(out.address_of("doc/figures/plot.png"), "../doc/figures/plot.png");
/// // The current folder, an absolute path, here written with a drive as on Windows.
/// let above = OutputFolder::new("../site").with_current("/C:/home/me/paper");
/// assert_eq!(above.address_of("plot.png"), "../paper/plot.png");
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct OutputFolder {
    /// The folder in which the output is written: a path relative to the current folder, or
    /// an absolute path. The empty path, which is the default, is the current folder. Use
    /// the empty path also for an output that is printed on standard output or kept in
    /// memory: the addresses are then relative to the current folder.
    pub folder: String,
    /// The program's current folder, as an absolute path; the empty path when the program
    /// does not give it.
    pub current: String,
}

impl OutputFolder {
    /// Returns an `OutputFolder` for the folder `folder`, a path relative to the current
    /// folder or an absolute path. The current folder is not given.
    pub fn new(folder: impl Into<String>) -> OutputFolder {
        OutputFolder { folder: folder.into(), current: String::new() }
    }

    /// Returns this value with [`current`](OutputFolder::current) set to `current`.
    pub fn with_current(mut self, current: impl Into<String>) -> OutputFolder {
        self.current = current.into();
        self
    }

    /// Returns the address of the file at `path`, relative to the output folder, with `/`
    /// between the names, such as `../figures/plot.png`. `path` is relative to the current
    /// folder, or absolute.
    ///
    /// The `.` and `..` names of both paths are resolved as text, without looking at the
    /// file system, as a web browser resolves the address in a page.
    ///
    /// In the following cases, no relative address can be computed, and the method returns
    /// `path` joined to the current folder ([`BuildFiles::resolve`]):
    ///
    /// - the output folder is above the current folder, and the current folder is not
    ///   given;
    /// - one of the two paths is absolute and the other is relative, which can happen only
    ///   when the current folder is not given;
    /// - the two paths are on different drives or network shares;
    /// - one of the two paths has no form on this system ([`to_system`]).
    pub fn address_of(&self, path: &str) -> String {
        // Both paths are taken from the current folder, whose names an output's folder
        // lying above it needs (`../site` seen from `/a/doc` leads back through `doc`).
        let file = BuildFiles::resolve(&self.current, path);
        let (Ok(folder_system), Ok(file_system)) =
            (to_system(&BuildFiles::resolve(&self.current, &self.folder)), to_system(&file))
        else {
            return file;
        };
        if folder_system.is_absolute() != file_system.is_absolute() {
            return file;
        }
        let folder = resolved(&folder_system);
        let names = resolved(&file_system);
        let common = folder.iter().zip(&names).take_while(|(a, b)| a == b).count();
        // Leaving a folder whose name is not known (`..`, or another drive) cannot be
        // written as an address.
        if !folder[common..].iter().all(|part| matches!(part, Component::Normal(_))) {
            return file;
        }
        let mut parts: Vec<String> = vec![String::from(".."); folder.len() - common];
        parts.extend(names[common..].iter().map(|part| part.as_os_str().to_string_lossy().into_owned()));
        parts.join("/")
    }
}

/// Returns the components of the system path `path`, with each `.` removed and each `..`
/// removed together with the name before it, without looking at the file system. A `..`
/// with no name before it is kept. For instance, `a/./b/../c` gives `a`, `c`, and `../c`
/// gives `..`, `c`.
fn resolved(path: &Path) -> Vec<Component<'_>> {
    let mut parts: Vec<Component<'_>> = Vec::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir if matches!(parts.last(), Some(Component::Normal(_))) => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts
}

/// Returns the usual file extension for the media type `media_type`, or `None` for a
/// media type that is not listed. Parameters of the media type, such as `charset=utf-8`,
/// are ignored.
fn extension_of(media_type: &str) -> Option<&'static str> {
    let essence = media_type.split(';').next().unwrap_or_default().trim();
    Some(match essence {
        "text/html" => "html",
        "text/css" => "css",
        "text/plain" => "txt",
        "text/javascript" | "application/javascript" => "js",
        "text/x-tex" | "application/x-tex" | "application/x-latex" => "tex",
        "application/json" | "application/vnd.citationstyles.csl+json" => "json",
        "application/x-bibtex" => "bib",
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/svg+xml" => "svg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "application/pdf" => "pdf",
        _ => return None,
    })
}

impl ArtifactNamer for Naming {
    /// Returns the path of `artifact` for a build that produces the outputs in `scope`. The
    /// documentation of [`Naming`] describes the paths.
    fn url_of(&self, artifact: &ArtifactRef<'_>, scope: &NamingScope) -> RelPath {
        let stem = self.stem(scope);
        let base = if artifact.entry { stem } else { format!("{stem}-{}", artifact.id.name) };
        if artifact.folder {
            return RelPath::new(base);
        }
        let extension = artifact.extension.or_else(|| extension_of(artifact.media_type)).filter(|extension| !extension.is_empty());
        RelPath::new(match extension {
            Some(extension) => format!("{base}.{extension}"),
            None => base,
        })
    }
}

/// An `EntryNames` is a naming scheme that gives the entry artifacts of selected outputs
/// the paths listed in a map, and computes the path of every other artifact with another
/// naming scheme. The `write` feature ([`crate::stdpkg::write`]) uses it to apply the
/// setting `write.output_names`.
///
/// The map `names` maps the name of an output to the path of the entry artifact of this
/// output, relative to the output folder. This path is used exactly as written: no stem is
/// added, and no extension is added or removed. An artifact receives the path from `names`
/// if it is an entry artifact ([`ArtifactRef::entry`]) and its output
/// ([`ArtifactRef::output`]) is a key of `names`. Every other artifact receives the path
/// that the wrapped naming scheme `namer` computes.
///
/// The other files of an output whose entry artifact is renamed therefore keep the paths
/// of the wrapped naming scheme. For instance, with the option `-o out/` of the `flm`
/// program and the setting `write.output_names.html=page.html`, the page is written as
/// `out/page.html`, and a stylesheet that its compose template ships as
/// `out/index-style.css`. The reason is that stages obtain the paths of these files during
/// the run, before the output to which each file belongs is known, and write the paths
/// into other files: for instance, a page refers to the copy of an image by its path. The
/// description of such a file ([`ArtifactRef`]) gives no output, so its path cannot depend
/// on the output.
///
/// # Examples
///
/// ```
/// use std::collections::BTreeMap;
/// use flm_core::core::artifact::{ArtifactId, ArtifactNamer, ArtifactRef, NamingScope, ScopedOutput};
/// use flm_host::output::{EntryNames, Naming};
///
/// let scope = NamingScope { outputs: vec![ScopedOutput { name: "bibtex".into(), extension: "bib".to_string() }] };
/// let names = BTreeMap::from([(String::from("bibtex"), String::from("refs.bib"))]);
/// let naming = EntryNames::new(&names, &Naming::Folder);
/// let id = ArtifactId::new("bibtex", "document");
/// let entry = ArtifactRef { id: &id, entry: true, media_type: "application/x-bibtex", extension: Some("bib"), output: Some("bibtex"), folder: false };
/// assert_eq!(naming.url_of(&entry, &scope).as_str(), "refs.bib");
/// let id = ArtifactId::new("graphics", "plot-3fa9c2d1");
/// let copy = ArtifactRef { id: &id, entry: false, media_type: "image/png", extension: Some("png"), output: Some("bibtex"), folder: false };
/// assert_eq!(naming.url_of(&copy, &scope).as_str(), "index-plot-3fa9c2d1.png");
/// ```
#[derive(Clone, Copy)]
pub struct EntryNames<'n> {
    names: &'n BTreeMap<String, String>,
    namer: &'n dyn ArtifactNamer,
}

impl<'n> EntryNames<'n> {
    /// Returns a naming scheme that gives the entry artifact of each output listed in
    /// `names` the path that `names` maps this output to, and computes the path of every
    /// other artifact with `namer`.
    pub fn new(names: &'n BTreeMap<String, String>, namer: &'n dyn ArtifactNamer) -> EntryNames<'n> {
        EntryNames { names, namer }
    }
}

impl fmt::Debug for EntryNames<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EntryNames").field("names", self.names).finish_non_exhaustive()
    }
}

impl ArtifactNamer for EntryNames<'_> {
    /// Returns the path that `names` maps the output of `artifact` to, if `artifact` is the
    /// entry artifact of an output listed in `names`. Otherwise, returns the path that the
    /// wrapped naming scheme computes.
    fn url_of(&self, artifact: &ArtifactRef<'_>, scope: &NamingScope) -> RelPath {
        // Only an output's entry file is renamed, at the path exactly as the setting writes
        // it: the output's other files are named during the run, before the output they
        // belong to is known (`artifact.output` is `None` for them).
        let own = artifact.output.filter(|_| artifact.entry).and_then(|output| self.names.get(output));
        match own {
            Some(path) => RelPath::new(path.clone()),
            None => self.namer.url_of(artifact, scope),
        }
    }
}

/// A `NamedFile` is one file of an output, together with the path at which it is written.
/// [`place`] creates the named files of an output, and a [`Sink`] receives them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedFile {
    /// The path of the file, relative to the output folder, with `/` between the names. A
    /// path returned by [`place`] contains no `.`, `..` or empty names.
    pub path: String,
    /// The name of the output the file belongs to, such as `html`.
    pub output: String,
    /// Whether the file is its output's entry artifact.
    pub entry: bool,
    /// The media type of the content.
    pub media_type: String,
    /// The content.
    pub bytes: Vec<u8>,
}

/// An `OutputError` describes an error that occurs while the files of an output are placed
/// ([`place`]) or written ([`Sink::receive`], [`write_file`]). Its `Display` text is its
/// message, [`detail`](OutputError::detail).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputError {
    /// The path of the file concerned, relative to the output folder, or `None` if the
    /// error does not concern one file. For an error of [`write_file`], this is the path
    /// given to [`write_file`].
    pub path: Option<String>,
    /// The message that describes the error to the person who runs the build, such as
    /// `Failed to write the file ‘index.html’: Permission denied (os error 13)`.
    pub detail: String,
}

impl OutputError {
    fn at(path: &str, detail: impl Into<String>) -> OutputError {
        OutputError { path: Some(path.to_string()), detail: detail.into() }
    }
}

impl fmt::Display for OutputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.detail)
    }
}

impl std::error::Error for OutputError {}

/// Returns `path` resolved as text ([`resolved_as_text`]), if it is the path of a file
/// inside the output folder. `path` is relative to the output folder, with `/` between the
/// names. The resolved path contains no `.` or empty names, and each `..` is removed
/// together with the name before it: `a/./b.css`, `a//b.css` and `c/../a/b.css` all give
/// `a/b.css`.
///
/// # Errors
///
/// An [`OutputError`] for `path` in the following cases:
///
/// - `path` is absolute ([`BuildFiles::is_absolute`]);
/// - a `..` of `path` leads above the output folder ([`BuildFiles::depth_within`]);
/// - `path` resolves to the output folder itself.
fn inside(path: &str) -> Result<String, OutputError> {
    let leaves = || OutputError::at(path, format!("Invalid path ‘{path}’: the path must stay inside the output folder"));
    if BuildFiles::is_absolute(path) {
        return Err(leaves());
    }
    match BuildFiles::depth_within(path) {
        None => Err(leaves()),
        Some(0) => Err(OutputError::at(path, format!("Invalid path ‘{path}’: the path must refer to a file inside the output folder"))),
        Some(_) => Ok(resolved_as_text(path).into_owned()),
    }
}

/// Returns the named files of the artifact set `set` of the output `output`, in the order
/// of the set.
///
/// The path of each artifact is the path that [`path_of`] returns: the fixed path of the
/// artifact if it has one, or else the path that the naming scheme `namer` computes. Pass
/// in `scope` the outputs of the build, obtained with [`NamingScope::of`] from the registry
/// and the demands of the plan. Then `namer` returns the same paths as during the run.
///
/// A folder artifact ([`ArtifactData::Files`]) gives one named file for each of its files,
/// at the path `FOLDER/PATH`, where `FOLDER` is the path of the folder artifact and `PATH`
/// is the path of the file inside the folder. The media type of such a file is derived
/// from its extension with [`media_type_of`]. A file with no extension, or with an
/// extension that [`media_type_of`] does not list, has the media type
/// `application/octet-stream`. No file of a folder artifact is an entry file.
///
/// Each path is resolved as text: its `.` and empty names are removed, and each `..` is
/// removed together with the name before it. For instance, `FOLDER/../x.svg` gives `x.svg`.
/// The [`path`](NamedFile::path) of each named file is the resolved path.
///
/// # Errors
///
/// The list of all errors found, one [`OutputError`] for each error. An error is reported
/// in the following cases:
///
/// - the path of an artifact, or of a file of a folder artifact, is absolute, or a `..` of
///   the path leads above the output folder, or the path resolves to the output folder
///   itself;
/// - two named files have the same resolved path;
/// - the content of an artifact is a file reference ([`ArtifactData::FileRef`]);
/// - a folder artifact contains no file.
///
/// The [`path`](OutputError::path) of each error is the path before it is resolved.
pub fn place(
    output: &RegisteredOutput,
    set: &ArtifactSet,
    namer: &dyn ArtifactNamer,
    scope: &NamingScope,
) -> Result<Vec<NamedFile>, Vec<OutputError>> {
    let name = output.def.name.to_string();
    // Each file placed, with the path its artifact gives it.
    let mut files: Vec<(String, NamedFile)> = Vec::new();
    let mut errors = Vec::new();
    for artifact in set.iter() {
        let path = path_of(artifact, Some(&output.def), namer, scope).as_str().to_string();
        // Each file of the artifact: the path the artifact gives it, its media type and bytes.
        let placed: Vec<(String, String, &Vec<u8>)> = match &artifact.data {
            ArtifactData::Bytes(bytes) => vec![(path, artifact.media_type.clone(), bytes)],
            ArtifactData::FileRef(_) => {
                errors.push(OutputError::at(&path, format!("Unsupported file reference in artifact ‘{}’ (path ‘{path}’)", artifact.id)));
                continue;
            }
            ArtifactData::Files(within) if within.is_empty() => {
                errors.push(OutputError::at(&path, format!("Empty folder artifact ‘{}’: a folder artifact must contain at least one file", artifact.id)));
                continue;
            }
            ArtifactData::Files(within) => within
                .iter()
                .map(|(file, bytes)| {
                    (BuildFiles::resolve(&path, file.as_str()), media_type_by_extension(file.as_str()).to_string(), bytes)
                })
                .collect(),
        };
        for (given, media_type, bytes) in placed {
            let path = match inside(&given) {
                Ok(path) => path,
                Err(error) => {
                    errors.push(error);
                    continue;
                }
            };
            if let Some((earlier, _)) = files.iter().find(|(_, file)| file.path == path) {
                let detail = if *earlier == given {
                    format!("Duplicate path ‘{given}’ for two files")
                } else {
                    format!("Duplicate path ‘{path}’ for two files (given as ‘{earlier}’ and ‘{given}’)")
                };
                errors.push(OutputError::at(&given, detail));
                continue;
            }
            let file = NamedFile { path, output: name.clone(), entry: artifact.entry, media_type, bytes: bytes.clone() };
            files.push((given, file));
        }
    }
    if errors.is_empty() { Ok(files.into_iter().map(|(_, file)| file).collect()) } else { Err(errors) }
}

/// Returns the media type of the file of a folder artifact at `path`, derived from its
/// extension with [`media_type_of`]. The extension is the text after the last `.` of the
/// last name of `path`, if this `.` is neither the first nor the last character of the
/// name. A file with no extension, or with an extension that [`media_type_of`] does not
/// list, has the media type `application/octet-stream`.
fn media_type_by_extension(path: &str) -> &'static str {
    let last = path.rsplit('/').next().unwrap_or(path);
    let extension = match last.rfind('.') {
        Some(dot) if dot > 0 && dot + 1 < last.len() => &last[dot + 1..],
        _ => "",
    };
    media_type_of(extension).unwrap_or("application/octet-stream")
}

/// A sink is the destination of the files that a build writes. It receives the
/// [`NamedFile`]s of all outputs of the build. [`DiskSink`] writes the files to disk, and
/// [`MemorySink`] keeps them in memory. A program can implement its own sink, for instance
/// to print a file on standard output, as the `flm` program does.
///
/// Set the sink of a build in [`Request::sink`](crate::session::Request::sink). The `write`
/// feature ([`crate::stdpkg::write`]) places the files of all outputs of the build with
/// [`place`], and then passes them to the sink in one call to [`receive`](Sink::receive).
/// The files of one call are a *delivery*.
///
/// A sink that keeps the files of earlier deliveries should remove the files that an
/// output does not contain any more. [`DiskSink`] and [`MemorySink`] do this with one
/// *record* for each output of a delivery. The record lists the paths of the files of the
/// output, and is identified by the path of the entry file of the output, or of its first
/// file if the output has no entry file. When a delivery contains an output that has a
/// record, the sink removes the files of the record that the delivery does not contain
/// ([`stale`]), and then replaces the record.
///
/// A sink is shared between threads, and must therefore implement `Send` and `Sync`.
pub trait Sink: Send + Sync {
    /// Receives `files`, the files of all outputs of one build. A file that two outputs
    /// share appears once for each output, with the same path, bytes and media type.
    ///
    /// `progress` is the scope of the progress row of the stage that writes the files
    /// ([`flm_core::progress`]). A sink whose work takes time declares rows of its own
    /// under this scope, as [`DiskSink`] does. A sink that keeps the files in memory needs
    /// no row.
    ///
    /// # Errors
    ///
    /// One [`OutputError`] for each file that cannot be written or removed, and for each
    /// problem that concerns no single file, such as a folder that cannot be created. The
    /// `write` feature reports each error as a diagnostic `flm.write.failed`. When the
    /// [`path`](OutputError::path) of the error is the path of a file of the delivery, the
    /// message of the diagnostic ends with the name of the output that contains this file,
    /// as in `… [in output ‘html’]`. Otherwise, the message is the
    /// [`detail`](OutputError::detail) of the error, unchanged.
    fn receive(&self, files: &[NamedFile], progress: &Scope) -> Result<(), Vec<OutputError>>;
}

/// Returns the paths of `previous` at which the delivery `files` contains no file: the
/// files of an earlier delivery that are not part of the delivery `files`. A sink that
/// keeps files removes these files (see [`Sink`]).
pub fn stale<'p>(previous: &'p [String], files: &[NamedFile]) -> Vec<&'p String> {
    previous.iter().filter(|path| !files.iter().any(|file| &file.path == *path)).collect()
}

/// Returns the records of the delivery `files`, one for each output, in the order in which
/// the outputs first appear. Each record consists of its name, which is the path of the
/// entry file of the output or else of its first file, and the paths of the files of the
/// output.
fn records_of(files: &[NamedFile]) -> Vec<(String, Vec<String>)> {
    let mut outputs: Vec<&str> = Vec::new();
    for file in files {
        if !outputs.contains(&file.output.as_str()) {
            outputs.push(&file.output);
        }
    }
    outputs
        .into_iter()
        .map(|output| {
            let own: Vec<&NamedFile> = files.iter().filter(|file| file.output == output).collect();
            let record = own.iter().find(|file| file.entry).unwrap_or(&own[0]).path.clone();
            (record, own.iter().map(|file| file.path.clone()).collect())
        })
        .collect()
}

/// Returns the files of the delivery `files` that have distinct paths: for each path, the
/// first file at this path.
fn distinct(files: &[NamedFile]) -> Vec<&NamedFile> {
    let mut seen: Vec<&NamedFile> = Vec::new();
    for file in files {
        if !seen.iter().any(|kept| kept.path == file.path) {
            seen.push(file);
        }
    }
    seen
}

/// A [`Sink`] that keeps the files in memory, by path. [`files`](MemorySink::files) returns
/// the files. Use it to obtain the output files without a disk, for instance in a program
/// for WebAssembly.
///
/// Like [`DiskSink`], a `MemorySink` keeps a record for each output, and removes the files
/// of an output that a later delivery of this output does not contain (see [`Sink`]).
#[derive(Debug, Default)]
pub struct MemorySink {
    files: Mutex<BTreeMap<String, NamedFile>>,
    records: Mutex<BTreeMap<String, Vec<String>>>,
}

impl MemorySink {
    /// Returns an empty sink.
    pub fn new() -> MemorySink {
        MemorySink::default()
    }

    /// Returns a copy of the files in the sink, by path. A file that two outputs share is
    /// stored once, as the first of these outputs in the delivery gives it.
    pub fn files(&self) -> BTreeMap<String, NamedFile> {
        self.files.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }
}

impl Sink for MemorySink {
    fn receive(&self, files: &[NamedFile], _progress: &Scope) -> Result<(), Vec<OutputError>> {
        let mut held = self.files.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut records = self.records.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let delivered = records_of(files);
        for (record, _) in &delivered {
            if let Some(previous) = records.get(record) {
                for path in stale(previous, files) {
                    held.remove(path);
                }
            }
        }
        for file in distinct(files) {
            held.insert(file.path.clone(), file.clone());
        }
        records.extend(delivered);
        Ok(())
    }
}

/// The kind of the progress row in which a [`DiskSink`] counts the files that it writes.
/// The name of the kind is `flm.output.files`, and its title is "Writing files".
#[cfg(feature = "fs")]
pub const FILES_KIND: Kind = Kind::titled("flm.output.files", "Writing files");

/// A [`Sink`] that writes the files under a folder on disk, which is the output folder. It
/// requires the cargo feature `fs`.
///
/// Each file is first written into a temporary folder inside the output folder, and then
/// moved to its path. The temporary folder is removed afterwards. A file that two outputs
/// share is written once. When a file cannot be written, the sink still writes the other
/// files of the delivery, and returns an error for this file.
///
/// The record of each output (see [`Sink`]) is a hidden file next to the entry file of the
/// output, named `.ENTRY.flm-written`, where `ENTRY` is the name of the entry file: for
/// instance, `.paper.html.flm-written`. For an output without an entry file, the first
/// file of the output takes the place of the entry file. The record file lists the paths
/// of the files of the output, one per line. A later delivery of the same output reads
/// this list, removes the listed files that the delivery does not contain, and writes the
/// list again.
///
/// A delivery that contains only some of the outputs, such as the delivery of the `flm`
/// program narrowed to one output with `-f`, reads and writes only the records of these
/// outputs. The files of the other outputs stay in place. The exception is a file that a
/// delivered output shared with another output in an earlier delivery, and that the
/// delivered output does not contain any more: the sink removes this file, and the next
/// delivery of the other output writes it again.
///
/// Under the progress scope that it receives, the sink declares one row of the kind
/// [`FILES_KIND`], labeled with the output folder. The row counts the distinct files of the
/// delivery, and advances by one for each file, whether the file was written or not. The
/// sink does not check whether the build was cancelled: it writes a delivery completely.
#[cfg(feature = "fs")]
#[derive(Debug, Clone)]
pub struct DiskSink {
    location: String,
}

#[cfg(feature = "fs")]
impl DiskSink {
    /// Returns a sink that writes under the folder `location`, a path with `/` between the
    /// names ([`crate::files`](crate::files#paths)). The empty path is the current folder.
    /// If the folder does not exist, the sink creates it when it receives files.
    pub fn new(location: impl Into<String>) -> DiskSink {
        DiskSink { location: location.into() }
    }

    /// Returns the folder the sink writes under, as it was given.
    pub fn location(&self) -> &str {
        &self.location
    }

    /// Returns the folder of the sink as messages quote it: `.` for the current folder, and
    /// otherwise the folder as given to [`new`](DiskSink::new).
    fn shown(&self) -> &str {
        if self.location.is_empty() { "." } else { &self.location }
    }

    /// Returns the system path ([`to_system`]) of the file at `path`, a path relative to
    /// the folder of the sink.
    fn system(&self, path: &str) -> Result<std::path::PathBuf, crate::files::system::ToSystemError> {
        to_system(&BuildFiles::resolve(&self.location, path))
    }

    /// Returns the path of the record file of the record named `record`, relative to the
    /// folder of the sink. The record file is `.NAME.flm-written` in the folder of
    /// `record`, where `NAME` is the last name of `record`.
    fn record_file(record: &str) -> String {
        let (folder, name) = match record.rfind('/') {
            Some(slash) => (&record[..=slash], &record[slash + 1..]),
            None => ("", record),
        };
        // The list is a hidden file beside the output's entry, named after it, so that the
        // next run finds it from the entry's name alone.
        format!("{folder}.{name}.flm-written")
    }

    fn write_all(&self, scratch: &Path, files: &[&NamedFile], row: &Counted) -> Vec<OutputError> {
        let mut errors = Vec::new();
        let failed = |path: &str, error: &dyn fmt::Display| {
            OutputError::at(path, format!("Failed to write the file ‘{path}’: {error}"))
        };
        for (index, file) in files.iter().enumerate() {
            let target = match self.system(&file.path) {
                Ok(target) => target,
                Err(reason) => {
                    errors.push(failed(&file.path, &reason));
                    row.advance(1);
                    continue;
                }
            };
            let temporary = scratch.join(index.to_string());
            let result = std::fs::write(&temporary, &file.bytes)
                .and_then(|()| match target.parent() {
                    Some(parent) => std::fs::create_dir_all(parent),
                    None => Ok(()),
                })
                .and_then(|()| std::fs::rename(&temporary, &target));
            if let Err(error) = result {
                errors.push(failed(&file.path, &error));
            }
            row.advance(1);
        }
        errors
    }
}

#[cfg(feature = "fs")]
impl Sink for DiskSink {
    fn receive(&self, files: &[NamedFile], progress: &Scope) -> Result<(), Vec<OutputError>> {
        let distinct = distinct(files);
        let row = progress.child(&FILES_KIND, Some(self.shown())).start_counted(Unit::Items, distinct.len() as u64);
        let cannot_write = |error: &dyn fmt::Display| {
            vec![OutputError { path: None, detail: format!("Failed to write to the folder ‘{}’: {error}", self.shown()) }]
        };
        let location = to_system(&self.location).map_err(|reason| cannot_write(&reason))?;
        let location = if location.as_os_str().is_empty() { std::path::PathBuf::from(".") } else { location };
        let scratch = location.join(format!(".flm-scratch-{}", std::process::id()));
        let prepared = std::fs::create_dir_all(&location)
            .and_then(|()| {
                let _ = std::fs::remove_dir_all(&scratch);
                std::fs::create_dir(&scratch)
            });
        prepared.map_err(|error| cannot_write(&error))?;
        let mut errors = self.write_all(&scratch, &distinct, &row);
        let _ = std::fs::remove_dir_all(&scratch);
        for (record, paths) in records_of(files) {
            let record_file = DiskSink::record_file(&record);
            let record_system = self.system(&record_file);
            let previous: Vec<String> = record_system
                .as_ref()
                .ok()
                .and_then(|system| std::fs::read_to_string(system).ok())
                .map(|text| text.lines().map(str::to_string).collect())
                .unwrap_or_default();
            for path in stale(&previous, files) {
                // A path that names no file inside the folder, or that has no system's form,
                // was never written.
                let Some(system) = inside(path).ok().and_then(|path| self.system(&path).ok()) else { continue };
                match std::fs::remove_file(system) {
                    Err(error) if error.kind() != std::io::ErrorKind::NotFound => errors.push(
                        OutputError::at(path, format!("Failed to remove the stale file ‘{path}’: {error}")),
                    ),
                    _ => {}
                }
            }
            let listing: String = paths.iter().map(|path| format!("{path}\n")).collect();
            let written = record_system.map_err(|reason| reason.to_string()).and_then(|system| {
                std::fs::write(system, listing).map_err(|error| error.to_string())
            });
            if let Err(error) = written {
                let shown = BuildFiles::resolve(&self.location, &record_file);
                errors.push(OutputError {
                    path: None,
                    detail: format!("Failed to write the list of written files ‘{shown}’: {error}"),
                });
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        row.finish();
        Ok(())
    }
}

/// Writes `bytes` to the file at `path`, a path with `/` between the names
/// ([`crate::files`](crate::files#paths)), and replaces the file if it exists. It requires
/// the cargo feature `fs`.
///
/// Use this function for a single file that is not the output of a document, such as the
/// schema of the settings that `flm schema -o` writes. The function writes no record of the
/// file, and does not create the folder of the file.
///
/// # Errors
///
/// An [`OutputError`] when `path` has no form on this system ([`to_system`]), or when the
/// file cannot be written, for instance because its folder does not exist.
#[cfg(feature = "fs")]
pub fn write_file(path: &str, bytes: &[u8]) -> Result<(), OutputError> {
    let failed = |error: &dyn fmt::Display| OutputError {
        path: Some(path.to_string()),
        detail: format!("Failed to write the file ‘{path}’: {error}"),
    };
    let system = to_system(path).map_err(|reason| failed(&reason))?;
    std::fs::write(system, bytes).map_err(|error| failed(&error))
}

/// Returns the sink and the naming scheme that write the files of a build at `path`, a
/// path given by the user, as the option `-o` of the `flm` program does. It requires the
/// cargo feature `fs`.
///
/// - If `path` ends with `/` or is an existing folder, the files are written into this
///   folder, with the stem `index` ([`Naming::Folder`]). For instance, `out/` gives the
///   page `out/index.html`.
/// - Otherwise, the files are written into the folder of `path`
///   ([`BuildFiles::folder_of`]), with names derived from the last name of `path`
///   ([`Naming::File`]). For instance, `out/paper.html` gives the page `out/paper.html`
///   and the image `out/paper-plot-3fa9c2d1.png`.
///
/// `path` has `/` between the names ([`crate::files`](crate::files#paths)).
#[cfg(feature = "fs")]
pub fn disk_destination(path: &str) -> (DiskSink, Naming) {
    if path.ends_with('/') || to_system(path).is_ok_and(|system| system.is_dir()) {
        return (DiskSink::new(path), Naming::Folder);
    }
    let name = path.rsplit('/').next().unwrap_or(path).to_string();
    (DiskSink::new(BuildFiles::folder_of(path)), Naming::File { name })
}

#[cfg(test)]
mod tests {
    use super::*;
    use flm_core::core::artifact::{Artifact, ArtifactId, ScopedOutput};
    use flm_core::core::data::table::TableId;
    use flm_core::core::registry::{CapId, OutputDef};

    fn scope(extensions: &[(&str, &str)]) -> NamingScope {
        NamingScope {
            outputs: extensions
                .iter()
                .map(|(name, extension)| ScopedOutput { name: (*name).into(), extension: extension.to_string() })
                .collect(),
        }
    }

    fn both() -> NamingScope {
        scope(&[("html", "html"), ("latex-recomposed", "tex")])
    }

    fn output(name: &str, extension: &str) -> RegisteredOutput {
        RegisteredOutput {
            def: OutputDef::new(name, "cap", "table", "text/html", extension),
            owner: "test".into(),
            table: TableId(0),
            capability: CapId(0),
        }
    }

    fn set(fixed: Option<&str>) -> ArtifactSet {
        let mut set = ArtifactSet::new();
        set.insert(Artifact::bytes(ArtifactId::new("html", "document"), "text/html", b"<p>".to_vec()).as_entry())
            .unwrap();
        let mut style = Artifact::bytes(ArtifactId::new("html", "style"), "text/css", b"p{}".to_vec());
        style.fixed_path = fixed.map(RelPath::new);
        set.insert(style).unwrap();
        set
    }

    fn paths(files: &[NamedFile]) -> Vec<&str> {
        files.iter().map(|file| file.path.as_str()).collect()
    }

    fn file(path: &str, output: &str, entry: bool, bytes: &[u8]) -> NamedFile {
        NamedFile {
            path: path.to_string(),
            output: output.to_string(),
            entry,
            media_type: String::from("text/plain"),
            bytes: bytes.to_vec(),
        }
    }

    fn named(naming: &Naming, id: &ArtifactId, entry: bool, media_type: &str, extension: Option<&str>, scope: &NamingScope) -> String {
        let artifact = ArtifactRef { id, entry, media_type, extension, output: None, folder: false };
        naming.url_of(&artifact, scope).as_str().to_string()
    }

    #[test]
    fn an_address_climbs_out_of_the_output_s_folder_to_the_file() {
        let address = |folder: &str, current: &str, file: &str| {
            OutputFolder::new(folder).with_current(current).address_of(file)
        };
        assert_eq!(address("", "", "a/b.png"), "a/b.png");
        assert_eq!(address("out/x", "", "./a/../b.png"), "../../b.png");
        // Absolute paths with a drive, which have a system's form on every system.
        assert_eq!(address("../site", "/C:/home/me/doc", "b.png"), "../doc/b.png");
        assert_eq!(address("/C:/srv/site", "/C:/home/me", "b.png"), "../../home/me/b.png");
        // Where the current folder is not given, a folder above it has no known name.
        assert_eq!(address("../site", "", "b.png"), "b.png");
        assert_eq!(address("out", "", "/C:/pics/b.png"), "/C:/pics/b.png");
    }

    #[test]
    fn the_stem_drops_the_extension_of_any_of_the_command_s_outputs() {
        let stem = |name: &str| Naming::File { name: name.to_string() }.stem(&both());
        assert_eq!(stem("paper.html"), "paper");
        assert_eq!(stem("paper.tex"), "paper");
        assert_eq!(stem("paper"), "paper");
        assert_eq!(stem("index.htm"), "index.htm");
        assert_eq!(stem(".html"), ".html");
        assert_eq!(Naming::Folder.stem(&both()), "index");
        // An extension of an output the command does not produce is kept.
        assert_eq!(Naming::File { name: "paper.tex".into() }.stem(&scope(&[("html", "html")])), "paper.tex");
    }

    #[test]
    fn an_entry_is_stem_dot_extension_and_a_side_artifact_stem_dash_name() {
        let file = Naming::File { name: "paper.html".into() };
        let document = ArtifactId::new("html", "document");
        let plot = ArtifactId::new("graphics", "plot-3fa9c2d1");
        let blob = ArtifactId::new("x", "blob");
        assert_eq!(named(&file, &document, true, "text/html", Some("html"), &both()), "paper.html");
        assert_eq!(named(&file, &document, true, "application/x-latex", Some("tex"), &both()), "paper.tex");
        assert_eq!(named(&file, &plot, false, "image/png", Some("png"), &both()), "paper-plot-3fa9c2d1.png");
        // The extension of the media type, when the artifact gives none.
        assert_eq!(named(&file, &plot, false, "image/png", None, &both()), "paper-plot-3fa9c2d1.png");
        // An artifact without a known extension.
        assert_eq!(named(&file, &blob, false, "application/x-unknown", None, &both()), "paper-blob");
        assert_eq!(named(&Naming::Folder, &document, true, "text/html", Some("html"), &both()), "index.html");
        assert_eq!(named(&Naming::Folder, &plot, false, "image/png", Some("png"), &both()), "index-plot-3fa9c2d1.png");
        // A file named by the user always carries its output's extension.
        let notes = Naming::File { name: "notes.txt".into() };
        assert_eq!(named(&notes, &document, true, "text/html", Some("html"), &scope(&[("html", "html")])), "notes.txt.html");
        let htm = Naming::File { name: "index.htm".into() };
        assert_eq!(named(&htm, &document, true, "application/x-latex", Some("tex"), &both()), "index.htm.tex");
    }

    #[test]
    fn place_names_the_files_under_the_scope_and_keeps_a_fixed_path() {
        let html = output("html", "html");
        let file = Naming::File { name: "paper.tex".into() };
        let placed = place(&html, &set(None), &file, &both()).unwrap();
        assert_eq!(paths(&placed), ["paper.html", "paper-style.css"]);
        assert!(placed.iter().all(|file| file.output == "html"));
        let folder = place(&html, &set(None), &Naming::Folder, &both()).unwrap();
        assert_eq!(paths(&folder), ["index.html", "index-style.css"]);
        let fixed = place(&html, &set(Some("flmstyle.sty")), &file, &both()).unwrap();
        assert_eq!(paths(&fixed), ["paper.html", "flmstyle.sty"]);
    }

    #[test]
    fn entry_names_renames_the_entry_of_a_listed_output_alone() {
        let html = output("html", "html");
        let names = BTreeMap::from([(String::from("html"), String::from("site/page"))]);
        let naming = Naming::File { name: "paper.tex".into() };
        let placed = place(&html, &set(None), &EntryNames::new(&names, &naming), &both()).unwrap();
        assert_eq!(paths(&placed), ["site/page", "paper-style.css"]);
        // An output the map does not list keeps the scheme's names.
        let other = BTreeMap::from([(String::from("text"), String::from("notes.txt"))]);
        let placed = place(&html, &set(None), &EntryNames::new(&other, &Naming::Folder), &both()).unwrap();
        assert_eq!(paths(&placed), ["index.html", "index-style.css"]);
        // A path leaving the output folder is refused, as any other.
        let leaving = BTreeMap::from([(String::from("html"), String::from("../page.html"))]);
        assert!(place(&html, &set(None), &EntryNames::new(&leaving, &Naming::Folder), &both()).is_err());
    }

    /// The paths of the problems `place` finds in `set`, named with `p.html`.
    fn refused_at(set: &ArtifactSet) -> Vec<String> {
        let file = Naming::File { name: "p.html".into() };
        let errors = place(&output("html", "html"), set, &file, &both()).unwrap_err();
        errors.into_iter().map(|error| error.path.unwrap_or_default()).collect()
    }

    #[test]
    fn a_path_is_resolved_as_text_and_refused_when_it_names_no_file_inside_the_location() {
        let html = output("html", "html");
        let file = Naming::File { name: "p.html".into() };
        let placed = |fixed: &str| paths(&place(&html, &set(Some(fixed)), &file, &both()).unwrap())[1].to_string();
        assert_eq!(placed("a/./b.css"), "a/b.css");
        assert_eq!(placed("a//b.css"), "a/b.css");
        assert_eq!(placed("./a/x/../b.css"), "a/b.css");
        assert_eq!(placed("x/../b.css"), "b.css");
        // An absolute path, a `..` climbing above the folder, and the folder itself.
        for fixed in ["/x.css", "~", "~/x.css", "../x.css", "a/../../x.css", "", ".", "a/.."] {
            assert_eq!(refused_at(&set(Some(fixed))), [fixed], "{fixed}");
        }
        // Two paths of one file.
        assert_eq!(refused_at(&set(Some("p.html"))), ["p.html"]);
        assert_eq!(refused_at(&set(Some("a/../p.html"))), ["a/../p.html"]);
        let mut two = set(Some("b.css"));
        let mut theme = Artifact::bytes(ArtifactId::new("html", "theme"), "text/css", b"q{}".to_vec());
        theme.fixed_path = Some(RelPath::new("a/../b.css"));
        two.insert(theme).unwrap();
        assert_eq!(refused_at(&two), ["a/../b.css"]);
    }

    /// The set of a page and the folder artifact `compose:icons` holding `within`.
    fn with_folder(within: &[(&str, &[u8])]) -> ArtifactSet {
        let mut set = ArtifactSet::new();
        set.insert(Artifact::bytes(ArtifactId::new("html", "document"), "text/html", b"<p>".to_vec()).as_entry())
            .unwrap();
        let files = within.iter().map(|(path, bytes)| (RelPath::new(*path), bytes.to_vec())).collect();
        set.insert(Artifact::folder(ArtifactId::new("compose", "icons"), files)).unwrap();
        set
    }

    #[test]
    fn a_folder_is_named_with_no_extension() {
        let icons = ArtifactId::new("compose", "icons");
        let named = |naming: &Naming| {
            let artifact = ArtifactRef { id: &icons, entry: false, media_type: "", extension: None, output: None, folder: true };
            naming.url_of(&artifact, &both()).as_str().to_string()
        };
        assert_eq!(named(&Naming::File { name: "paper.html".into() }), "paper-icons");
        assert_eq!(named(&Naming::Folder), "index-icons");
        // An extension given with a folder is not used.
        let artifact = ArtifactRef { id: &icons, entry: false, media_type: "image/png", extension: Some("png"), output: None, folder: true };
        assert_eq!(Naming::Folder.url_of(&artifact, &both()).as_str(), "index-icons");
    }

    #[test]
    fn place_writes_one_file_per_file_of_a_folder_with_its_media_type() {
        let html = output("html", "html");
        let set = with_folder(&[("check.svg", b"<svg/>"), ("more/x.png", b"png"), ("data.weird", b"w"), ("LICENSE", b"l")]);
        // `-o out/paper.html`: the stem `paper`.
        let placed = place(&html, &set, &Naming::File { name: "paper.html".into() }, &both()).unwrap();
        let described: Vec<(&str, &str, bool, &[u8])> = placed
            .iter()
            .map(|file| (file.path.as_str(), file.media_type.as_str(), file.entry, file.bytes.as_slice()))
            .collect();
        assert_eq!(
            described,
            [
                ("paper-icons/check.svg", "image/svg+xml", false, &b"<svg/>"[..]),
                ("paper-icons/more/x.png", "image/png", false, &b"png"[..]),
                ("paper-icons/data.weird", "application/octet-stream", false, &b"w"[..]),
                ("paper-icons/LICENSE", "application/octet-stream", false, &b"l"[..]),
                ("paper.html", "text/html", true, &b"<p>"[..]),
            ]
        );
        // `-o out/`: the stem `index`.
        let placed = place(&html, &set, &Naming::Folder, &both()).unwrap();
        assert_eq!(
            paths(&placed),
            ["index-icons/check.svg", "index-icons/more/x.png", "index-icons/data.weird", "index-icons/LICENSE", "index.html"]
        );
        // The record of the output lists each file.
        let sink = MemorySink::new();
        sink.receive(&placed, &Scope::none()).unwrap();
        let records = sink.records.lock().unwrap().clone();
        assert_eq!(
            records["index.html"],
            ["index-icons/check.svg", "index-icons/more/x.png", "index-icons/data.weird", "index-icons/LICENSE", "index.html"]
        );
    }

    #[test]
    fn an_empty_folder_and_a_file_leaving_the_output_folder_are_refused() {
        let html = output("html", "html");
        let file = Naming::File { name: "p.html".into() };
        // The number of problems.
        let refused = |set: &ArtifactSet| place(&html, set, &file, &both()).unwrap_err().len();
        assert_eq!(refused(&with_folder(&[])), 1);
        // A file leaving its folder and staying inside the output folder is placed.
        let set = with_folder(&[("../x.svg", b"x"), ("a/./b.svg", b"b"), ("a//c.svg", b"c")]);
        let placed = place(&html, &set, &file, &both()).unwrap();
        assert_eq!(paths(&placed), ["x.svg", "p-icons/a/b.svg", "p-icons/a/c.svg", "p.html"]);
        assert_eq!(refused_at(&with_folder(&[("../../x.svg", b"x")])), ["p-icons/../../x.svg"]);
        assert_eq!(refused_at(&with_folder(&[("/x.svg", b"x")])), ["/x.svg"]);
        // The folder's file comes first, and the page is refused at its path.
        assert_eq!(refused_at(&with_folder(&[("../p.html", b"x")])), ["p.html"]);
    }

    #[cfg(feature = "fs")]
    #[test]
    fn a_disk_sink_writes_a_folder_s_files_and_removes_a_stale_one() {
        let folder = std::env::temp_dir().join(format!("flm-output-folder-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let html = output("html", "html");
        let naming = Naming::File { name: "paper.html".into() };
        let sink = DiskSink::new(crate::files::system::from_system(&folder).unwrap());
        let set = with_folder(&[("check.svg", b"<svg/>"), ("more/x.png", b"png")]);
        sink.receive(&place(&html, &set, &naming, &both()).unwrap(), &Scope::none()).unwrap();
        let read = |name: &str| std::fs::read_to_string(folder.join(name)).ok();
        assert_eq!(read("paper-icons/more/x.png").as_deref(), Some("png"));
        assert_eq!(read(".paper.html.flm-written").as_deref(), Some("paper-icons/check.svg\npaper-icons/more/x.png\npaper.html\n"));
        let set = with_folder(&[("check.svg", b"<svg/>")]);
        sink.receive(&place(&html, &set, &naming, &both()).unwrap(), &Scope::none()).unwrap();
        assert_eq!(read("paper-icons/more/x.png"), None);
        assert_eq!(read("paper-icons/check.svg").as_deref(), Some("<svg/>"));
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A delivery of the outputs `html` and `tex` sharing the file `shared.png`.
    fn delivery() -> Vec<NamedFile> {
        vec![
            file("p.html", "html", true, b"<p>"),
            file("shared.png", "html", false, b"png"),
            file("p.tex", "tex", true, b"\\x"),
            file("shared.png", "tex", false, b"png"),
            file("p-style.sty", "tex", false, b"sty"),
        ]
    }

    #[test]
    fn a_memory_sink_keeps_one_record_per_output() {
        let sink = MemorySink::new();
        sink.receive(&delivery(), &Scope::none()).unwrap();
        let held = sink.files();
        assert_eq!(held.keys().collect::<Vec<_>>(), ["p-style.sty", "p.html", "p.tex", "shared.png"]);
        // The shared file is held once, as the first output gave it.
        assert_eq!(held["shared.png"].output, "html");
        let records = sink.records.lock().unwrap().clone();
        assert_eq!(records["p.html"], ["p.html", "shared.png"]);
        assert_eq!(records["p.tex"], ["p.tex", "shared.png", "p-style.sty"]);
        // The output `tex` drops its style file and its image; the image is still the
        // output `html`'s, and stays.
        let next = vec![
            file("p.html", "html", true, b"<p>"),
            file("shared.png", "html", false, b"png"),
            file("p.tex", "tex", true, b"\\x"),
        ];
        sink.receive(&next, &Scope::none()).unwrap();
        assert_eq!(sink.files().keys().collect::<Vec<_>>(), ["p.html", "p.tex", "shared.png"]);
        // A delivery narrowed to the output `html` leaves the output `tex`'s files.
        sink.receive(&next[..2], &Scope::none()).unwrap();
        assert_eq!(sink.files().keys().collect::<Vec<_>>(), ["p.html", "p.tex", "shared.png"]);
        // The output `html` drops the image; no file of the delivery holds it: it goes.
        sink.receive(&next[..1], &Scope::none()).unwrap();
        assert_eq!(sink.files().keys().collect::<Vec<_>>(), ["p.html", "p.tex"]);
    }

    #[cfg(feature = "fs")]
    #[test]
    fn a_disk_sink_writes_a_shared_file_once_and_keeps_one_record_per_output() {
        let folder = std::env::temp_dir().join(format!("flm-output-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let sink = DiskSink::new(crate::files::system::from_system(&folder).unwrap());
        sink.receive(&delivery(), &Scope::none()).unwrap();
        let read = |name: &str| std::fs::read_to_string(folder.join(name)).ok();
        assert_eq!(read("shared.png").as_deref(), Some("png"));
        assert_eq!(read(".p.html.flm-written").as_deref(), Some("p.html\nshared.png\n"));
        assert_eq!(read(".p.tex.flm-written").as_deref(), Some("p.tex\nshared.png\np-style.sty\n"));
        // The output `html` no longer holds the image, which the output `tex` still writes:
        // it is kept. The output `tex` drops its style file: it is removed.
        let next = vec![
            file("p.html", "html", true, b"<p>"),
            file("p.tex", "tex", true, b"\\x"),
            file("shared.png", "tex", false, b"png"),
        ];
        sink.receive(&next, &Scope::none()).unwrap();
        assert_eq!(read("shared.png").as_deref(), Some("png"));
        assert_eq!(read("p-style.sty"), None);
        assert_eq!(read(".p.html.flm-written").as_deref(), Some("p.html\n"));
        // A delivery narrowed to the output `html` leaves the output `tex`'s files.
        sink.receive(&next[..1], &Scope::none()).unwrap();
        assert_eq!(read("p.tex").as_deref(), Some("\\x"));
        assert_eq!(read("shared.png").as_deref(), Some("png"));
        // A stale path of the output's own record is removed.
        sink.receive(&[file("p.tex", "tex", true, b"\\x")], &Scope::none()).unwrap();
        assert_eq!(read("shared.png"), None);
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// The row `flm.output.files` counts the distinct files of a delivery, and is done
    /// once they are written.
    #[cfg(feature = "fs")]
    #[test]
    fn a_disk_sink_counts_the_distinct_files_it_writes() {
        use flm_core::progress::{Count, Observer, RowState, Sheet};
        let folder = std::env::temp_dir().join(format!("flm-output-count-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let sink = DiskSink::new(crate::files::system::from_system(&folder).unwrap());
        let (sheet, root) = Sheet::start(&Kind::new("test.write"), None, Observer::default(), None);
        sink.receive(&delivery(), &root.scope()).unwrap();
        root.finish();
        let snapshot = sheet.snapshot();
        let row = snapshot.rows.iter().find(|row| row.kind == FILES_KIND.name()).expect("the row of the files");
        assert_eq!(row.state, RowState::Finished);
        // Five files, of which one is shared by the two outputs.
        assert_eq!(row.count, Some(Count { unit: Unit::Items, total: 4, done: 4 }));
        let _ = std::fs::remove_dir_all(&folder);
    }
}
