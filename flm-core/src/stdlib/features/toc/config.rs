//! The configuration of the `toc` feature ([`TocConfig`]): the heading of the
//! table of contents.
//!
//! The doc comments of the configuration's type and fields are also the
//! descriptions of the feature's settings in the settings schema.

use crate::stdlib::features::headings::{ListHeadingSettings, BACKMATTER};

/// The configuration of the `toc` feature: the heading of the table of
/// contents.
///
/// It is the plain Rust value the feature is constructed from
/// ([`Toc::new`](super::Toc::new)), fixed when the registry is built
/// ([configuration](crate::guide::concepts_overview#settings-options-and-configuration)).
/// It enters the [registry digest](crate::model::digest)
/// ([`digest_bytes`](TocConfig::digest_bytes)). The four settings of the
/// heading are checked, and the title is compiled, when the registry is built:
/// a fault in one of them fails the build
/// ([`ListHeadingError`](crate::stdlib::features::headings::ListHeadingError)).
/// The standard features take the configuration as
/// [`StdlibConfig::toc`](crate::stdlib::StdlibConfig::toc).
///
/// The deepest heading level listed is not part of the configuration: it is
/// the option [`TocOptions::depth`](super::TocOptions::depth), set on the
/// document or on the render request.
///
/// # Examples
///
/// ```
/// use flm_core::stdlib::features::toc::TocConfig;
///
/// let config = TocConfig::new().heading_title("Outline");
/// assert_eq!(config.heading_title.as_deref(), Some("Outline"));
/// assert_eq!(config.heading_kind, "backmatter");
///
/// // The table of contents with no heading above it.
/// assert_eq!(TocConfig::new().without_heading().heading_title, None);
///
/// // The table of contents under a heading of the document, a section
/// // `Contents`, which `\ref{sec:contents}` refers to.
/// let config = TocConfig::new()
///     .heading_kind("section")
///     .heading_labels(["sec:contents"])
///     .document_heading(true);
/// assert!(config.document_heading);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Deserialize)]
#[derive(schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct TocConfig {
    /// The title of the heading of the table of contents, as FLM text:
    /// `Contents` by default; `None` for no heading, in either form
    /// ([`without_heading`](TocConfig::without_heading)).
    ///
    /// With [`document_heading`](TocConfig::document_heading) false, the title
    /// is written with the table of contents, when a heading is listed, at the
    /// level of the [heading kind](TocConfig::heading_kind); it has no number,
    /// no anchor and no label, and the table of contents does not list it.
    /// With `document_heading` true, it is the title of a heading of the
    /// document. The title is compiled when the registry is built. A title
    /// requires the `headings` feature: in a registry without it, the build
    /// fails unless the title is `None`.
    pub heading_title: Option<String>,
    /// The name of the heading kind of the heading of the table of contents,
    /// a heading kind of the `headings` feature: `backmatter` by default
    /// ([`BACKMATTER`]). The title has the level of the heading kind; a
    /// document heading is a heading of the kind in every respect. The
    /// numbering and the listing in a table of contents that the heading kind
    /// states apply to a document heading alone.
    pub heading_kind: String,
    /// The labels of the document heading of the table of contents, each
    /// written `type:label`, of a type that the [heading
    /// kind](TocConfig::heading_kind) accepts; none by default. Labels require
    /// [`document_heading`](TocConfig::document_heading): a heading that is
    /// not a heading of the document has no label.
    pub heading_labels: Vec<String>,
    /// Whether the heading of the table of contents is a heading of the
    /// document: `false` by default, and the heading is then a title written
    /// above the entries.
    ///
    /// With `true`, the node that stands for the table of contents in a tree
    /// of the document, before the content, holds a heading of the [heading
    /// kind](TocConfig::heading_kind), with the title and the labels. The
    /// heading is always present, also when no other heading is listed. Its
    /// number, its anchor, its labels and its own line in the table of
    /// contents are those of any heading of its kind. It is part of the
    /// document in every render, also in a render that does not place the
    /// table of contents: the headings that follow it are numbered after it.
    pub document_heading: bool,
}

impl Default for TocConfig {
    fn default() -> TocConfig {
        TocConfig {
            heading_title: Some("Contents".to_string()),
            heading_kind: String::from(BACKMATTER),
            heading_labels: Vec::new(),
            document_heading: false,
        }
    }
}

impl TocConfig {
    /// Returns the default configuration: the heading titled `Contents`, of
    /// the heading kind `backmatter`, with no label, a title written above the
    /// entries.
    pub fn new() -> TocConfig {
        TocConfig::default()
    }

    /// Builder: sets [`heading_title`](TocConfig::heading_title), the title of
    /// the heading of the table of contents.
    pub fn heading_title(mut self, title: impl Into<String>) -> TocConfig {
        self.heading_title = Some(title.into());
        self
    }

    /// Builder: no heading of the table of contents, in either form.
    pub fn without_heading(mut self) -> TocConfig {
        self.heading_title = None;
        self
    }

    /// Builder: sets [`heading_kind`](TocConfig::heading_kind).
    pub fn heading_kind(mut self, kind: impl Into<String>) -> TocConfig {
        self.heading_kind = kind.into();
        self
    }

    /// Builder: sets [`heading_labels`](TocConfig::heading_labels), each label
    /// written `type:label`.
    pub fn heading_labels(mut self, labels: impl IntoIterator<Item = impl Into<String>>) -> TocConfig {
        self.heading_labels = labels.into_iter().map(Into::into).collect();
        self
    }

    /// Builder: sets [`document_heading`](TocConfig::document_heading).
    pub fn document_heading(mut self, on: bool) -> TocConfig {
        self.document_heading = on;
        self
    }

    /// Returns the four settings of the heading of the table of contents,
    /// which stand at `toc`.
    pub(crate) fn heading_settings(&self) -> ListHeadingSettings {
        ListHeadingSettings {
            at: String::from(super::FEATURE),
            title: self.heading_title.clone(),
            kind: self.heading_kind.clone(),
            labels: self.heading_labels.clone(),
            document_heading: self.document_heading,
        }
    }

    /// Returns the bytes the feature gives to the registry digest
    /// ([`FeatureBuilder::digest_input`](crate::core::registry::FeatureBuilder::digest_input)):
    /// whether the table of contents has a heading and its title, the heading
    /// kind, the labels, and whether the heading is a heading of the document,
    /// each text preceded by its length.
    pub fn digest_bytes(&self) -> Vec<u8> {
        // Taken apart by name, so a field added and not written here fails
        // to compile.
        let TocConfig { heading_title, heading_kind, heading_labels, document_heading } = self;
        let mut out = Vec::new();
        let text = |out: &mut Vec<u8>, text: &String| {
            out.extend_from_slice(&(text.len() as u64).to_le_bytes());
            out.extend_from_slice(text.as_bytes());
        };
        match heading_title {
            Some(title) => {
                out.push(1);
                text(&mut out, title);
            }
            None => out.push(0),
        }
        text(&mut out, heading_kind);
        out.extend_from_slice(&(heading_labels.len() as u64).to_le_bytes());
        for label in heading_labels {
            text(&mut out, label);
        }
        out.push(u8::from(*document_heading));
        out
    }
}
