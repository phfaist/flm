//! This module defines artifacts, which are the output files that a run produces,
//! along with the artifact namer, which computes the path at which a host writes
//! each file.
//!
//! An *artifact* ([`Artifact`]) is one output file held as a value, such as an
//! HTML page, a stylesheet or a copy of an image. An *artifact set*
//! ([`ArtifactSet`]) contains the artifacts of one *output*, that is, of a result
//! that a caller requests by name, such as `text` or `html` ([`OutputDef`]). At
//! most one artifact of a set is the *entry artifact*: the artifact that
//! represents the output as a whole, such as the HTML page, the text or the LaTeX
//! document. The other artifacts of the set are files that the entry artifact
//! uses, such as images or a LaTeX style file.
//!
//! Each output has a table that contains its artifact set
//! ([`OutputDef::table`]). The stage that finishes the output, usually the final
//! stage of a backend, writes the artifact set into this table, and the caller
//! reads it from there. For the place of outputs in the processing of a document,
//! see [backends, lowering, and
//! outputs](crate::guide::concepts_overview#backends-lowering-and-outputs).
//!
//! # Identities and paths
//!
//! An artifact is identified by an [`ArtifactId`], which consists of the name of
//! the feature or backend that produced the artifact and the name of the artifact.
//! This library writes no files. A host that writes the artifacts to files obtains
//! the path of each artifact from an *artifact namer* ([`ArtifactNamer`]), which
//! implements the naming scheme of the host. The function [`path_of`] returns the
//! path of an artifact: its [fixed path](Artifact::fixed_path) if it has one,
//! otherwise the path that the artifact namer returns.
//!
//! An artifact namer computes the path from the identity of the artifact and from
//! facts known before the artifact is made: whether it is an entry artifact, its
//! media type and file extension, and the outputs that the run produces.
//! Therefore a stage can obtain the path of an artifact, and write a link to it,
//! before this artifact exists.
//!
//! # Folder artifacts
//!
//! A *folder artifact* contains the files of a folder under one identity, for
//! instance a folder of icons that a compose template uses. Its content is
//! [`ArtifactData::Files`]: each file with its path relative to the folder. The
//! artifact namer returns the path of the folder ([`ArtifactRef::folder`]), and a
//! host writes each file at its own path inside this folder. A folder artifact has
//! no file extension and no media type ([`Artifact::folder`]). A host derives the
//! media type of each file from the extension of the file, for instance with
//! [`media_type_of`].
//!
//! # The rules of an artifact set
//!
//! An artifact set contains at most one entry artifact, and no two artifacts of a
//! set have the same identity. An output that consists of one file is a set with
//! one artifact, which is the entry artifact. The media type and the file
//! extension of the entry artifact of each output are declared in the registry
//! ([`OutputEntry`](crate::core::registry::OutputEntry)), so that a caller can
//! read them from the registry before anything is rendered.
//!
//! Artifacts are added to a set in two ways, which handle an artifact that breaks
//! these rules differently:
//!
//! - [`ArtifactSet::insert`] adds one artifact. It returns an error
//!   ([`ArtifactSetViolation`]) for an artifact that breaks a rule, and leaves the
//!   set unchanged.
//! - [`Table::absorb`] adds the artifacts of another set. The runner calls it to
//!   combine the table pieces that a stage writes when it runs once for each
//!   document tree. This method cannot fail, so it repairs the set: it drops an
//!   artifact whose identity is already in the set, adds a second entry artifact
//!   as an ordinary artifact, and records each violation in
//!   [`ArtifactSet::violations`].
//!
//! [`Table::absorb`] accepts the same artifact twice. An artifact that is equal in
//! every field to an artifact of the set is dropped, and no violation is
//! recorded. For instance, when two document trees show the same image file, the
//! `graphics` feature makes the same copy of the file for each tree, and the set
//! contains this copy once.
//!
//! The stage that finishes an output makes the artifact set of the output with
//! [`ArtifactSet::insert_entry_with`]. This method adds the entry artifact and the
//! artifacts that other stages wrote for the output, and returns an error
//! diagnostic for each violation recorded in the set ([`DuplicateArtifact`],
//! [`SecondEntryArtifact`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use techy::error::{Diagnostic, DiagnosticInfo};
use techy::serialize::SerialValue;

use crate::core::data::table::{PieceClass, ProjectCx, Table};
use crate::core::registry::{FlmRegistry, OutputDef};
use crate::lang::origin::nowhere;
use crate::lang::{FlmDiagnostic, FlmOrigin};
use crate::model::digest::Fnv1a64;
use crate::model::names::{CapName, Name, OutputName};

/// A relative path, written with forward slashes and without a leading slash.
///
/// An [`ArtifactNamer`] returns a `RelPath` for each artifact, and a producer can
/// give an artifact a `RelPath` as its [fixed path](Artifact::fixed_path). Such a
/// path is relative to the location where the host writes the output, for
/// instance the output folder. The files of a folder artifact
/// ([`ArtifactData::Files`]) also have paths of this type, relative to the folder.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RelPath(String);

impl RelPath {
    /// Returns a relative path with the text `path`. The text is not checked.
    pub fn new(path: impl Into<String>) -> RelPath {
        RelPath(path.into())
    }

    /// Returns the path's text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RelPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The identity of an artifact: the name of the feature or backend that produced
/// the artifact, and the name of the artifact.
///
/// The developer of the feature or backend chooses the names of its artifacts, for
/// instance `document`, `style` or `fig-3`; this library does not interpret them.
/// Two different artifacts of one output must have different identities. The
/// identity is used wherever an artifact is referred to: [`ArtifactSet::get`]
/// returns an artifact by its identity, an artifact refers to other artifacts by
/// their identities ([`Artifact::refs`]), and an [`ArtifactNamer`] computes the
/// path of an artifact from its identity.
///
/// If a stage can produce the same artifact several times, for instance once for
/// each document tree, derive the name from the content of the artifact, not from
/// a counter. The artifacts that the stage produces are then equal, and the
/// artifact set contains the artifact once (see the [module
/// documentation](self#the-rules-of-an-artifact-set)).
///
/// The [`Display`](fmt::Display) form of an identity is `owner:name`.
///
/// # Examples
///
/// ```
/// use flm_core::core::artifact::ArtifactId;
///
/// let id = ArtifactId::new("text", "document");
/// assert_eq!(id.to_string(), "text:document");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ArtifactId {
    /// The name of the feature or backend that produced the artifact.
    pub owner: Name,
    /// The name of the artifact, such as `document` or `style`.
    pub name: String,
}

impl ArtifactId {
    /// Returns the identity with the owner `owner` and the name `name`.
    pub fn new(owner: impl Into<Name>, name: impl Into<String>) -> ArtifactId {
        ArtifactId { owner: owner.into(), name: name.into() }
    }
}

impl fmt::Display for ArtifactId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.owner, self.name)
    }
}

/// Returns `text` with `_` in place of each character that is not an ASCII letter, an
/// ASCII digit, `-` or `_`. The result can be used in the name of an artifact, which an
/// artifact namer may write into a path.
pub(crate) fn name_safe(text: &str) -> String {
    text.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') { c } else { '_' }).collect()
}

/// Returns an artifact name derived from the content of the artifact: `stem`, a hyphen,
/// and the upper 32 bits of `digest` as eight hexadecimal digits. The name contains no
/// counter, so that the same content produced twice gives two equal artifacts, which an
/// artifact set contains once.
pub(crate) fn digest_name(stem: &str, digest: &Fnv1a64) -> String {
    format!("{stem}-{:08x}", digest.value() >> 32)
}

/// A file reference: the location of a file that contains the content of an
/// artifact ([`ArtifactData::FileRef`]).
///
/// A host can use a file reference to keep a large artifact out of memory, for
/// instance the result of an external converter. The location is not a
/// [`RelPath`]: this library does not interpret it and never opens the file.
///
/// No feature of this library creates file references. The `flm-host` crate does
/// not accept them either: it reports an error for an artifact with a file
/// reference when it writes the files of an output.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FileRef {
    /// The location of the file, written in the form that the host that created
    /// the file reference uses for paths.
    pub location: String,
}

/// The content of an artifact: the bytes of a file, a reference to a file, or the
/// files of a folder.
///
/// [`Artifact::as_bytes`] returns the bytes of the variant [`ArtifactData::Bytes`],
/// and `None` for the other variants.
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum ArtifactData {
    /// The bytes of the file, in memory.
    Bytes(Vec<u8>),
    /// A reference to a file that contains the bytes.
    FileRef(FileRef),
    /// The files of a folder artifact (see the [module
    /// documentation](self#folder-artifacts)), in the order in which they were
    /// given to [`Artifact::folder`]. Each file is given with its path relative
    /// to the folder, written with forward slashes, and with its bytes. No two
    /// files may have the same path.
    Files(Vec<(RelPath, Vec<u8>)>),
}

impl fmt::Debug for ArtifactData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArtifactData::Bytes(bytes) => write!(f, "Bytes({} bytes)", bytes.len()),
            ArtifactData::FileRef(file) => write!(f, "FileRef({:?})", file.location),
            ArtifactData::Files(files) => {
                let paths: Vec<&str> = files.iter().map(|(path, _)| path.as_str()).collect();
                write!(f, "Files({paths:?})")
            }
        }
    }
}

/// An artifact is one output file held as a value, such as an HTML page or a
/// copy of an image.
///
/// An artifact has an identity, a media type and a content, and it can be the
/// entry artifact of its artifact set (see the [module documentation](self)). A
/// folder artifact ([`Artifact::folder`]) contains the files of a folder in place
/// of the bytes of one file.
///
/// A stage creates an artifact with [`Artifact::bytes`] or [`Artifact::folder`],
/// and adds it to an [`ArtifactSet`]. A host program that writes the artifact to a
/// file obtains its path with [`path_of`].
///
/// # Examples
///
/// ```
/// use flm_core::core::artifact::{Artifact, ArtifactId};
///
/// let artifact = Artifact::bytes(
///     ArtifactId::new("text", "document"),
///     "text/plain",
///     b"Hello.".to_vec(),
/// )
/// .as_entry();
///
/// assert!(artifact.entry);
/// assert_eq!(artifact.as_bytes(), Some(&b"Hello."[..]));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artifact {
    /// The identity of the artifact.
    pub id: ArtifactId,
    /// Whether the artifact is the entry artifact of its artifact set (see the
    /// [module documentation](self)).
    pub entry: bool,
    /// The media type of the artifact, such as `text/plain` or `text/html`. It
    /// is empty for a folder artifact.
    pub media_type: String,
    /// The content of the artifact.
    pub data: ArtifactData,
    /// The path at which the artifact must be written, or `None` if the
    /// artifact namer computes the path. [`path_of`] returns a fixed path
    /// without calling the artifact namer.
    /// For instance, the LaTeX backends give their style file a fixed path,
    /// because the LaTeX document loads the style file by its file name.
    pub fixed_path: Option<RelPath>,
    /// The identities of the other artifacts that the content of this artifact
    /// refers to. For instance, the final stages of the standard backends set
    /// this field on the entry artifact, from the
    /// [`Regions::refs`](crate::core::region::Regions::refs) of the output.
    pub refs: Vec<ArtifactId>,
    /// The file extension of the artifact, without the dot, such as `sty` or
    /// `png`. If it is `None`, the artifact namer computes the extension,
    /// usually from the media type. For the entry artifact of an output,
    /// [`path_of`] uses the extension declared for the output in place of this
    /// one. Set it with [`Artifact::with_extension`]. It is `None` for a folder
    /// artifact.
    pub extension: Option<String>,
}

impl Artifact {
    /// Returns an artifact with the identity `id`, the media type `media_type`
    /// and the content `bytes`.
    ///
    /// The artifact is not the entry artifact, and it has no fixed path, no
    /// references to other artifacts and no file extension. Use
    /// [`Artifact::as_entry`] to make it the entry artifact.
    pub fn bytes(id: ArtifactId, media_type: impl Into<String>, bytes: Vec<u8>) -> Artifact {
        Artifact {
            id,
            entry: false,
            media_type: media_type.into(),
            data: ArtifactData::Bytes(bytes),
            fixed_path: None,
            refs: Vec::new(),
            extension: None,
        }
    }

    /// Returns a folder artifact with the identity `id` that contains `files`
    /// (see the [module documentation](self#folder-artifacts)). Each file is
    /// given with its path relative to the folder ([`ArtifactData::Files`]).
    ///
    /// The artifact is not the entry artifact, and it has no fixed path, no
    /// references to other artifacts, no file extension and an empty media
    /// type.
    ///
    /// # Examples
    ///
    /// ```
    /// use flm_core::core::artifact::{Artifact, ArtifactData, ArtifactId, RelPath};
    ///
    /// let icons = Artifact::folder(
    ///     ArtifactId::new("compose", "icons"),
    ///     vec![(RelPath::new("check.svg"), b"<svg/>".to_vec())],
    /// );
    /// assert!(matches!(icons.data, ArtifactData::Files(_)));
    /// assert_eq!((icons.media_type.as_str(), icons.extension), ("", None));
    /// ```
    pub fn folder(id: ArtifactId, files: Vec<(RelPath, Vec<u8>)>) -> Artifact {
        Artifact {
            id,
            entry: false,
            media_type: String::new(),
            data: ArtifactData::Files(files),
            fixed_path: None,
            refs: Vec::new(),
            extension: None,
        }
    }

    /// Sets the artifact's file extension to `extension`, written without the
    /// dot (`sty`), and returns it. See [`Artifact::extension`].
    pub fn with_extension(mut self, extension: impl Into<String>) -> Artifact {
        self.extension = Some(extension.into());
        self
    }

    /// Marks the artifact as the entry artifact of its artifact set, and returns
    /// the artifact.
    ///
    /// An artifact set contains at most one entry artifact. The [module
    /// documentation](self#the-rules-of-an-artifact-set) describes how a second
    /// entry artifact is handled.
    pub fn as_entry(mut self) -> Artifact {
        self.entry = true;
        self
    }

    /// Returns the bytes, or `None` when the content is a [`FileRef`] or the
    /// files of a folder.
    pub fn as_bytes(&self) -> Option<&[u8]> {
        match &self.data {
            ArtifactData::Bytes(bytes) => Some(bytes),
            ArtifactData::FileRef(_) | ArtifactData::Files(_) => None,
        }
    }
}

/// An error that represents an artifact that breaks a rule of an
/// [`ArtifactSet`]: an artifact with the identity of another artifact of the set,
/// or a second entry artifact.
///
/// [`ArtifactSet::insert`] returns this error and leaves the set unchanged.
/// [`Table::absorb`] cannot fail: it repairs the set as described for each
/// variant, and records the violation in [`ArtifactSet::violations`].
/// [`ArtifactSet::insert_entry_with`] reports each recorded violation as an error
/// diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArtifactSetViolation {
    /// The artifact has the identity of an artifact of the set.
    /// [`Table::absorb`] records this violation only if the two artifacts
    /// differ. It keeps the artifact that is already in the set, and drops the
    /// other one.
    DuplicateId(ArtifactId),
    /// The artifact is marked as the entry artifact, and the set already has an
    /// entry artifact. [`Table::absorb`] keeps the first entry artifact, and
    /// adds the second one as an ordinary artifact.
    SecondEntry {
        /// The identity of the entry artifact of the set.
        first: ArtifactId,
        /// The identity of the other artifact marked as the entry artifact.
        second: ArtifactId,
    },
}

impl fmt::Display for ArtifactSetViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArtifactSetViolation::DuplicateId(id) => {
                write!(f, "Duplicate artifact identity ‘{id}’")
            }
            ArtifactSetViolation::SecondEntry { first, second } => write!(
                f,
                "Multiple entry artifacts ‘{first}’ and ‘{second}’: an artifact set may contain \
                 only one entry artifact"
            ),
        }
    }
}

impl std::error::Error for ArtifactSetViolation {}

/// An artifact set: the artifacts of one output, at most one of which is the
/// entry artifact.
///
/// The table of an output ([`OutputDef::table`]) contains the artifact set of the
/// output; see the [module documentation](self). Other tables of this type contain
/// artifacts that stages write beside the entry artifact of an output, such as
/// the copies of images that the `graphics` feature makes. The stage that
/// finishes the output adds them to the artifact set of the output with
/// [`ArtifactSet::insert_entry_with`].
///
/// An artifact set contains at most one artifact for each identity.
/// [`ArtifactSet::iter`] returns the artifacts in the order of their identities.
///
/// `ArtifactSet` implements [`Table`]. A stage that runs once for each document
/// tree can write one table piece for each tree, and the runner combines the
/// pieces with [`Table::absorb`].
///
/// # Examples
///
/// ```
/// use flm_core::core::artifact::{Artifact, ArtifactId, ArtifactSet, ArtifactSetViolation};
///
/// let page = |name: &str| {
///     Artifact::bytes(ArtifactId::new("html", name), "text/html", b"<p>x</p>".to_vec())
/// };
///
/// let mut set = ArtifactSet::new();
/// set.insert(page("index").as_entry()).unwrap();
/// set.insert(page("chapter-1")).unwrap();
///
/// assert_eq!(set.len(), 2);
/// assert_eq!(set.entry().map(|a| a.id.name.as_str()), Some("index"));
///
/// // A second entry artifact is refused, and the set is unchanged.
/// let refused = set.insert(page("chapter-2").as_entry()).unwrap_err();
/// assert!(matches!(refused, ArtifactSetViolation::SecondEntry { .. }));
/// assert_eq!(set.len(), 2);
/// ```
#[derive(Debug, Clone, Default)]
pub struct ArtifactSet {
    artifacts: BTreeMap<ArtifactId, Artifact>,
    entry: Option<ArtifactId>,
    violations: Vec<ArtifactSetViolation>,
}

impl ArtifactSet {
    /// Returns an empty artifact set.
    pub fn new() -> ArtifactSet {
        ArtifactSet::default()
    }

    /// Adds `artifact` to the set.
    ///
    /// # Errors
    ///
    /// Returns [`ArtifactSetViolation::DuplicateId`] if the set already contains
    /// an artifact with the identity of `artifact`, even an artifact equal to
    /// `artifact`. Returns [`ArtifactSetViolation::SecondEntry`] if `artifact` is
    /// marked as the entry artifact and the set already has an entry artifact.
    /// In both cases, the set is unchanged.
    ///
    /// [`Table::absorb`] adds the artifacts of another set, and records each
    /// violation in [`ArtifactSet::violations`] in place of returning an error.
    pub fn insert(&mut self, artifact: Artifact) -> Result<(), ArtifactSetViolation> {
        if self.artifacts.contains_key(&artifact.id) {
            return Err(ArtifactSetViolation::DuplicateId(artifact.id));
        }
        if artifact.entry {
            if let Some(first) = &self.entry {
                return Err(ArtifactSetViolation::SecondEntry {
                    first: first.clone(),
                    second: artifact.id,
                });
            }
            self.entry = Some(artifact.id.clone());
        }
        self.artifacts.insert(artifact.id.clone(), artifact);
        Ok(())
    }

    /// Adds the entry artifact `entry` of an output and the artifacts of the sets
    /// in `beside` to this set, and returns an error diagnostic for each
    /// violation recorded in the set.
    ///
    /// The stage that finishes an output, usually the final stage of a backend,
    /// makes the artifact set of the output with this method. The sets in
    /// `beside` contain the other artifacts of the output, such as the copies of
    /// the images that a page shows. They are added in order, with
    /// [`Table::absorb`]: an artifact equal to an artifact of the set is dropped,
    /// and an artifact that breaks a rule of the set is recorded in
    /// [`ArtifactSet::violations`] (see the [module
    /// documentation](self#the-rules-of-an-artifact-set)).
    ///
    /// The returned diagnostics are [`DuplicateArtifact`] and
    /// [`SecondEntryArtifact`] errors, one for each violation in
    /// [`ArtifactSet::violations`]. This includes the violations that were
    /// recorded in the sets of `beside`. The caller must report the diagnostics,
    /// usually by adding them to the diagnostics of its stage.
    ///
    /// # Errors
    ///
    /// If `entry` cannot be added ([`ArtifactSet::insert`]), returns the
    /// violation and adds none of the artifacts of `beside`.
    #[must_use = "the returned diagnostics describe the violations of the artifact set \
                  and must be reported"]
    pub fn insert_entry_with(
        &mut self,
        entry: Artifact,
        beside: &[&ArtifactSet],
    ) -> Result<Vec<FlmDiagnostic>, ArtifactSetViolation> {
        self.insert(entry)?;
        for set in beside {
            self.absorb((*set).clone());
        }
        let mut reports = Vec::new();
        for violation in &self.violations {
            let at = nowhere(FlmOrigin::synthetic(REPORT_LABEL));
            reports.push(match violation {
                ArtifactSetViolation::DuplicateId(id) => {
                    Diagnostic::error(DuplicateArtifact { id: id.to_string() }, at)
                }
                ArtifactSetViolation::SecondEntry { first, second } => Diagnostic::error(
                    SecondEntryArtifact { first: first.to_string(), second: second.to_string() },
                    at,
                ),
            });
        }
        Ok(reports)
    }

    /// Returns the entry artifact, or `None` when no artifact of the set is
    /// marked as the entry artifact.
    pub fn entry(&self) -> Option<&Artifact> {
        self.entry.as_ref().and_then(|id| self.artifacts.get(id))
    }

    /// Returns the artifact with the identity `id`, or `None` if the set
    /// contains no such artifact.
    pub fn get(&self, id: &ArtifactId) -> Option<&Artifact> {
        self.artifacts.get(id)
    }

    /// Returns an iterator over the artifacts of the set, in the order of their
    /// identities.
    pub fn iter(&self) -> impl Iterator<Item = &Artifact> + '_ {
        self.artifacts.values()
    }

    /// Returns the number of artifacts in the set.
    pub fn len(&self) -> usize {
        self.artifacts.len()
    }

    /// Returns `true` if the set contains no artifact.
    pub fn is_empty(&self) -> bool {
        self.artifacts.is_empty()
    }

    /// Returns the violations that were recorded when artifacts were added with
    /// [`Table::absorb`], in the order in which they were found.
    ///
    /// [`ArtifactSet::insert`] records no violation; it returns the violation to
    /// its caller. [`ArtifactSet::insert_entry_with`] reports each recorded
    /// violation as an error diagnostic.
    pub fn violations(&self) -> &[ArtifactSetViolation] {
        &self.violations
    }
}

impl Table for ArtifactSet {
    /// Adds the artifacts of the table piece `piece` to this set, and appends the
    /// violations recorded in `piece` to the violations of this set.
    ///
    /// An artifact that is equal in every field to an artifact of the set is
    /// dropped, and no violation is recorded: it is the same artifact,
    /// contributed twice. This method cannot fail, so it repairs the set for an
    /// artifact that breaks a rule of the set, and records the violation in
    /// [`ArtifactSet::violations`]:
    ///
    /// - An artifact with the identity of a different artifact of the set is
    ///   dropped ([`ArtifactSetViolation::DuplicateId`]).
    /// - A second entry artifact is added as an ordinary artifact
    ///   ([`ArtifactSetViolation::SecondEntry`]).
    fn absorb(&mut self, piece: ArtifactSet) {
        self.violations.extend(piece.violations);
        for (_, mut artifact) in piece.artifacts {
            if self.artifacts.get(&artifact.id) == Some(&artifact) {
                continue;
            }
            if artifact.entry {
                if let Some(first) = &self.entry {
                    self.violations.push(ArtifactSetViolation::SecondEntry {
                        first: first.clone(),
                        second: artifact.id.clone(),
                    });
                    artifact.entry = false;
                }
            }
            if let Err(violation) = self.insert(artifact) {
                self.violations.push(violation);
            }
        }
    }

    /// Serializes the artifact set as a map with two entries. `violations` is the
    /// list of the messages of the recorded violations
    /// ([`ArtifactSet::violations`]). `artifacts` is a list with one map for each
    /// artifact, in the order of the identities, with the following entries:
    ///
    /// - `id`: the identity of the artifact, such as `html:document`.
    /// - `entry`: whether the artifact is the entry artifact.
    /// - `media_type`: the media type, which is empty for a folder artifact.
    /// - `data`: the bytes of the file. For a folder artifact, `data` is a map from
    ///   the path of each file, relative to the folder, to the bytes of the file.
    ///   For a file reference, it is the location of the file.
    fn project(&self, _cx: &dyn ProjectCx) -> SerialValue {
        let artifacts = self
            .artifacts
            .values()
            .map(|artifact| {
                SerialValue::Map(vec![
                    ("id".to_string(), SerialValue::Str(artifact.id.to_string())),
                    ("entry".to_string(), SerialValue::Bool(artifact.entry)),
                    ("media_type".to_string(), SerialValue::Str(artifact.media_type.clone())),
                    (
                        "data".to_string(),
                        match &artifact.data {
                            ArtifactData::Bytes(bytes) => SerialValue::Bytes(bytes.clone()),
                            ArtifactData::FileRef(file) => SerialValue::Str(file.location.clone()),
                            ArtifactData::Files(files) => SerialValue::Map(
                                files
                                    .iter()
                                    .map(|(path, bytes)| (path.to_string(), SerialValue::Bytes(bytes.clone())))
                                    .collect(),
                            ),
                        },
                    ),
                ])
            })
            .collect();
        SerialValue::Map(vec![
            ("artifacts".to_string(), SerialValue::List(artifacts)),
            (
                "violations".to_string(),
                SerialValue::List(
                    self.violations.iter().map(|v| SerialValue::Str(v.to_string())).collect(),
                ),
            ),
        ])
    }

    fn piece_class(&self) -> PieceClass {
        if self.is_empty() { PieceClass::Empty } else { PieceClass::DocumentFact }
    }
}

/// The source label of the diagnostics that [`ArtifactSet::insert_entry_with`]
/// returns. These diagnostics concern the files of an output and have no
/// position in a document.
const REPORT_LABEL: &str = "the files of the output";

/// The error that is reported when two different artifacts of an output have
/// the same identity (`flm.artifacts.duplicate`).
///
/// Two artifacts that are equal in every field count as one artifact, which the
/// output contains once.
///
/// A document cannot cause this error: it is caused by a feature or an extension
/// that gives the same identity to two different artifacts of an output.
///
/// Reported by the stage that finishes the output, usually the final stage of a
/// backend, through [`ArtifactSet::insert_entry_with`]. The error has no position
/// in the document. The output contains the artifact with this identity that was
/// added first. Each other artifact with this identity is dropped, and the error
/// is reported once for each dropped artifact.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.artifacts.duplicate",
    message = "Duplicate identity ‘{id}’ for two different artifacts of the output"
)]
pub struct DuplicateArtifact {
    /// The identity of the two artifacts, written `owner:name` ([`ArtifactId`]).
    pub id: String,
}

/// The error that is reported when two artifacts of an output are marked as the
/// entry artifact (`flm.artifacts.second-entry`).
///
/// The entry artifact of an output is the artifact that represents the output as
/// a whole, such as the HTML page. An output has at most one entry artifact.
///
/// A document cannot cause this error: it is caused by a feature or an extension
/// that marks a second artifact of the output as the entry artifact.
///
/// Reported by the stage that finishes the output, usually the final stage of a
/// backend, through [`ArtifactSet::insert_entry_with`]. The error has no position
/// in the document. The artifact that was added first remains the entry artifact.
/// Each other artifact marked as the entry artifact is added to the output as an
/// ordinary artifact, and the error is reported once for each of these artifacts.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.artifacts.second-entry",
    message = "Multiple entry artifacts ‘{first}’ and ‘{second}’: an output may have \
               only one entry artifact"
)]
pub struct SecondEntryArtifact {
    /// The identity of the entry artifact of the output, written `owner:name`.
    pub first: String,
    /// The identity of the other artifact marked as the entry artifact, written
    /// `owner:name`.
    pub second: String,
}

/// The description of an artifact that an [`ArtifactNamer`] receives: the
/// identity of the artifact and the facts about it that are known before the
/// artifact is made.
///
/// [`path_of`] creates an `ArtifactRef` from an [`Artifact`]. A stage that needs
/// the path of an artifact before it makes the artifact creates the `ArtifactRef`
/// itself. For instance, the `graphics` feature does this for the copy of an
/// image, and the LaTeX backends for their style file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArtifactRef<'a> {
    /// The identity of the artifact.
    pub id: &'a ArtifactId,
    /// Whether the artifact is the entry artifact of its output.
    pub entry: bool,
    /// The media type of the artifact, such as `text/html`. It is empty for a
    /// folder artifact.
    pub media_type: &'a str,
    /// The file extension of the artifact, without the dot, if the producer
    /// gives one. If it is `None`, the artifact namer computes the extension,
    /// usually from the media type. It is `None` for a folder artifact.
    pub extension: Option<&'a str>,
    /// The name of the output whose artifact set contains the artifact, or
    /// `None` if the output is unknown. A stage that creates an `ArtifactRef`
    /// for an artifact that it is about to make usually gives `None`.
    pub output: Option<&'a str>,
    /// Whether the artifact is a folder artifact (see the [module
    /// documentation](self#folder-artifacts)). For a folder artifact, the
    /// artifact namer returns the path of the folder, without an extension and
    /// without a trailing slash. The host writes each file of the folder at its
    /// own path inside this folder.
    pub folder: bool,
}

/// One output of a [`NamingScope`]: its name and the file extension of its
/// entry artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopedOutput {
    /// The output's name, such as `html`.
    pub name: OutputName,
    /// The file extension of the entry artifact of the output, without the dot,
    /// as declared in the registry
    /// ([`OutputEntry::extension`](crate::core::registry::OutputEntry::extension)).
    pub extension: String,
}

/// A naming scope: the outputs that a run produces, which an [`ArtifactNamer`]
/// receives at every call.
///
/// With the naming scope, a naming scheme can make the path of an artifact depend
/// on the outputs of the run, for instance on the file extensions of their entry
/// artifacts. The artifact namer is contributed when the registry is built, and
/// the outputs of a run are known only when the plan is made. Therefore the
/// artifact namer receives the outputs as an argument.
///
/// Build the naming scope of a run with [`NamingScope::of`], from the registry and
/// the demands of the plan. Then all calls of the artifact namer in one run
/// receive the same naming scope, and return the same path for the same artifact.
///
/// # Examples
///
/// ```
/// use flm_core::core::artifact::{NamingScope, ScopedOutput};
///
/// let scope = NamingScope {
///     outputs: vec![ScopedOutput { name: "html".into(), extension: "html".to_string() }],
/// };
/// assert_eq!(scope.outputs[0].extension, "html");
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NamingScope {
    /// The outputs, each with the file extension of its entry artifact, in the
    /// order of the registry.
    pub outputs: Vec<ScopedOutput>,
}

impl NamingScope {
    /// Returns the naming scope of a run: the outputs declared in `registry`
    /// whose capability is in `demands`, in the order of the registry.
    ///
    /// Pass the demands of the plan of the run
    /// ([`Plan::demands`](crate::core::plan::Plan::demands)) in `demands`. If no
    /// output is demanded, the naming scope is empty.
    pub fn of(registry: &FlmRegistry, demands: &BTreeSet<CapName>) -> NamingScope {
        NamingScope {
            outputs: registry
                .outputs()
                .filter(|output| demands.contains(&output.def.capability))
                .map(|output| ScopedOutput {
                    name: output.def.name.clone(),
                    extension: output.def.entry.extension.clone(),
                })
                .collect(),
        }
    }
}

/// An artifact namer: the naming scheme of a host program, which computes the
/// path of each artifact.
///
/// An artifact namer returns a relative path ([`RelPath`]) for the description
/// of an artifact ([`ArtifactRef`]) and the naming scope of the run
/// ([`NamingScope`]). A host that writes files uses it, through [`path_of`], to
/// obtain the path of each artifact of an [`ArtifactSet`] that has no [fixed
/// path](Artifact::fixed_path). Stages also call the artifact namer during the
/// run, to write the path of one artifact into another artifact. For instance,
/// the `graphics` feature obtains the address of the copy of an image file in
/// this way, and the page refers to the image by this address.
///
/// The path must depend only on the arguments and on the configuration of the
/// artifact namer. It must not depend on which artifacts exist or on the
/// progress of the run. Then a stage can obtain the path of an artifact before
/// the artifact is made, and the stage and the host obtain the same path for the
/// same artifact.
///
/// This library contains no implementation of this trait; the `flm-host` crate
/// provides one. A host contributes its artifact namer to the service slot
/// `flm.artifacts.namer`
/// ([`NAMER_SLOT`](crate::stdlib::backends::lowering::NAMER_SLOT)), which is
/// declared in the standard `lowering` feature (see [`crate::core::services`]
/// for service slots). If no artifact namer is contributed, a stage that needs
/// the path of an artifact cannot obtain it. For instance, the `graphics`
/// feature then cannot copy image files, and reports
/// [`NeedsNamer`](crate::stdlib::features::graphics::publish::NeedsNamer).
pub trait ArtifactNamer: Send + Sync {
    /// Returns the path at which the artifact `artifact` is written, relative to
    /// the location of the output, for a run that produces the outputs in
    /// `scope`.
    ///
    /// For a folder artifact ([`ArtifactRef::folder`]), returns the path of the
    /// folder, without an extension and without a trailing slash.
    fn url_of(&self, artifact: &ArtifactRef<'_>, scope: &NamingScope) -> RelPath;
}

/// Returns the path at which a host writes the artifact `artifact`, relative to the
/// location of the output.
///
/// If the artifact has a [fixed path](Artifact::fixed_path), returns this path. Otherwise,
/// returns the path that the artifact namer `namer` gives the artifact, for a run that
/// produces the outputs in the naming scope `scope`.
///
/// Pass in `output` the declaration of the output whose artifact set contains the
/// artifact, or `None` if the output is unknown. If `output` is given, the artifact namer
/// receives the name of the output ([`ArtifactRef::output`]). In addition, for the entry
/// artifact, the artifact namer receives the file extension declared for the entry artifact
/// of the output
/// ([`OutputEntry::extension`](crate::core::registry::OutputEntry::extension)), whatever
/// the extension of the artifact itself. For every other artifact, and for the
/// entry artifact if `output` is `None`, the artifact namer receives the extension of the
/// artifact ([`Artifact::extension`]). For a folder artifact, the artifact namer returns
/// the path of a folder ([`ArtifactRef::folder`]).
///
/// A host uses this function to obtain the path of each artifact that it writes. A stage
/// that passes the files of an output to another program uses it to obtain the paths that
/// the links between the files expect. Both build `scope` with [`NamingScope::of`] from
/// the registry and the demands of the plan, so that they obtain the same path.
///
/// # Examples
///
/// ```
/// use flm_core::core::artifact::{
///     path_of, Artifact, ArtifactId, ArtifactNamer, ArtifactRef, NamingScope, RelPath,
/// };
/// use flm_core::core::registry::OutputDef;
///
/// /// Names an entry artifact `paper.EXT` and any other `paper-NAME.EXT`.
/// struct Paper;
/// impl ArtifactNamer for Paper {
///     fn url_of(&self, artifact: &ArtifactRef<'_>, _: &NamingScope) -> RelPath {
///         let extension = artifact.extension.unwrap_or("bin");
///         match artifact.entry {
///             true => RelPath::new(format!("paper.{extension}")),
///             false => RelPath::new(format!("paper-{}.{extension}", artifact.id.name)),
///         }
///     }
/// }
///
/// let output = OutputDef::new("html", "flm.artifacts.html", "flm.artifacts.html", "text/html", "html");
/// let page = Artifact::bytes(ArtifactId::new("html", "page"), "text/html", Vec::new()).as_entry();
/// let figure = Artifact::bytes(ArtifactId::new("graphics", "fig"), "image/png", Vec::new())
///     .with_extension("png");
/// let scope = NamingScope::default();
/// assert_eq!(path_of(&page, Some(&output), &Paper, &scope).as_str(), "paper.html");
/// assert_eq!(path_of(&figure, Some(&output), &Paper, &scope).as_str(), "paper-fig.png");
/// ```
pub fn path_of(
    artifact: &Artifact,
    output: Option<&OutputDef>,
    namer: &dyn ArtifactNamer,
    scope: &NamingScope,
) -> RelPath {
    if let Some(path) = &artifact.fixed_path {
        return path.clone();
    }
    let extension = match output {
        Some(output) if artifact.entry => Some(output.entry.extension.as_str()),
        _ => artifact.extension.as_deref(),
    };
    let named = ArtifactRef {
        id: &artifact.id,
        entry: artifact.entry,
        media_type: &artifact.media_type,
        extension,
        output: output.map(|output| output.name.as_str()),
        folder: matches!(artifact.data, ArtifactData::Files(_)),
    };
    namer.url_of(&named, scope)
}

/// Returns the media type of a file with the extension `extension`, written
/// without the dot, or `None` for an extension that is not listed below.
///
/// This function returns a media type for the extensions `html`, `css`, `js`,
/// `txt`, `json`, `svg`, `png`, `jpg`, `jpeg`, `gif`, `webp`, `pdf`, `tex`,
/// `sty`, `bib`, `woff`, `woff2` and `ico`. The letter case of `extension` is
/// ignored. For instance, the `compose` feature uses this function for a file of
/// a compose template whose description gives no media type.
///
/// # Examples
///
/// ```
/// use flm_core::core::artifact::media_type_of;
///
/// assert_eq!(media_type_of("css"), Some("text/css"));
/// assert_eq!(media_type_of("PNG"), Some("image/png"));
/// assert_eq!(media_type_of("webmanifest"), None);
/// ```
pub fn media_type_of(extension: &str) -> Option<&'static str> {
    Some(match extension.to_ascii_lowercase().as_str() {
        "html" => "text/html",
        "css" => "text/css",
        "js" => "text/javascript",
        "txt" => "text/plain",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "pdf" => "application/pdf",
        "tex" | "sty" => "application/x-latex",
        "bib" => "application/x-bibtex",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ico" => "image/vnd.microsoft.icon",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn artifact(name: &str) -> Artifact {
        Artifact::bytes(ArtifactId::new("text", name), "text/plain", b"x".to_vec())
    }

    #[test]
    fn a_second_entry_is_refused_at_insert_and_recorded_at_absorb() {
        let mut set = ArtifactSet::new();
        set.insert(artifact("document").as_entry()).unwrap();
        let refused = set.insert(artifact("other").as_entry()).unwrap_err();
        assert!(matches!(refused, ArtifactSetViolation::SecondEntry { .. }));
        let mut piece = ArtifactSet::new();
        piece.insert(artifact("also").as_entry()).unwrap();
        set.absorb(piece);
        assert_eq!(set.violations().len(), 1);
        assert_eq!(set.entry().map(|a| a.id.name.as_str()), Some("document"));
        assert_eq!(set.len(), 2);
    }

    #[test]
    fn the_same_artifact_twice_is_one_and_two_under_one_identity_are_reported() {
        let mut first = ArtifactSet::new();
        first.insert(artifact("copy")).unwrap();
        let mut again = ArtifactSet::new();
        again.insert(artifact("copy")).unwrap();
        let mut other = ArtifactSet::new();
        other.insert(Artifact::bytes(ArtifactId::new("text", "copy"), "text/plain", b"y".to_vec())).unwrap();
        let mut set = ArtifactSet::new();
        let reports = set.insert_entry_with(artifact("document").as_entry(), &[&first, &again]).unwrap();
        assert!(reports.is_empty());
        assert_eq!(set.len(), 2);
        let mut set = ArtifactSet::new();
        let reports = set.insert_entry_with(artifact("document").as_entry(), &[&first, &other]).unwrap();
        assert_eq!(set.violations(), [ArtifactSetViolation::DuplicateId(ArtifactId::new("text", "copy"))]);
        assert_eq!(reports.len(), 1);
        assert_eq!(set.get(&ArtifactId::new("text", "copy")).and_then(Artifact::as_bytes), Some(&b"x"[..]));
    }

    /// Writes what it is asked: `NAME.EXT`, `NAME/` for a folder, `!` before the name of an
    /// entry artifact and `@OUTPUT/` before an artifact of a known output.
    struct Echo;

    impl ArtifactNamer for Echo {
        fn url_of(&self, artifact: &ArtifactRef<'_>, _: &NamingScope) -> RelPath {
            let output = artifact.output.map(|output| format!("@{output}/")).unwrap_or_default();
            let entry = if artifact.entry { "!" } else { "" };
            let tail = match (artifact.folder, artifact.extension) {
                (true, _) => String::from("/"),
                (false, Some(extension)) => format!(".{extension}"),
                (false, None) => String::new(),
            };
            RelPath::new(format!("{output}{entry}{}{tail}", artifact.id.name))
        }
    }

    #[test]
    fn the_path_of_an_artifact_is_its_fixed_path_else_the_namer_s_answer() {
        let output = OutputDef::new("paper", "x.paper", "x.paper", "application/pdf", "pdf");
        let scope = NamingScope::default();
        let path = |artifact: &Artifact, output: Option<&OutputDef>| path_of(artifact, output, &Echo, &scope).to_string();
        let entry = Artifact::bytes(ArtifactId::new("x", "doc"), "text/plain", Vec::new()).with_extension("txt").as_entry();
        // An entry artifact takes its output's extension; without an output, its own.
        assert_eq!(path(&entry, Some(&output)), "@paper/!doc.pdf");
        assert_eq!(path(&entry, None), "!doc.txt");
        let other = Artifact::bytes(ArtifactId::new("x", "fig"), "image/png", Vec::new()).with_extension("png");
        assert_eq!(path(&other, Some(&output)), "@paper/fig.png");
        let folder = Artifact::folder(ArtifactId::new("x", "icons"), vec![(RelPath::new("a.svg"), Vec::new())]);
        assert_eq!(path(&folder, None), "icons/");
        let mut fixed = other.clone();
        fixed.fixed_path = Some(RelPath::new("fixed/fig.png"));
        assert_eq!(path(&fixed, Some(&output)), "fixed/fig.png");
    }
}
