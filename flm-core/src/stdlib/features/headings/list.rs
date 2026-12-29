//! The heading of a list that a feature builds for each document, such as the
//! list of the xnotes of one xnote kind, the list of the cited works or the
//! table of contents (the list of the document's headings): its four settings
//! ([`ListHeadingSettings`]), checked and resolved when the registry is built
//! ([`ListHeading`]), and the errors of those checks ([`ListHeadingError`]).
//!
//! # The four settings
//!
//! A feature that builds such a list has four settings for its heading, with
//! the same names in every feature: in the `citations` feature, in the `toc`
//! feature, and in each xnote kind of the `xnotes` feature.
//!
//! - `heading_title`: the title, as FLM text; `null` for no heading, in either
//!   form.
//! - `heading_kind`: the name of a heading kind of the `headings` feature,
//!   [`backmatter`](super::BACKMATTER) by default.
//! - `heading_labels`: the labels of the heading, each written `type:label`;
//!   none by default.
//! - `document_heading`: which of the two forms the heading takes, `false` by
//!   default.
//!
//! # The two forms of the heading
//!
//! - **The title of the list** (`document_heading: false`). The heading is
//!   written with the list, when the list has entries. It has the level of its
//!   heading kind, and its presentation names the kind
//!   ([`HeadingPayload::name`]). It has no number, no anchor and no label, and
//!   no table of contents lists it, whatever its kind says: the numbering and
//!   the listing of the heading kind apply to a document heading alone.
//! - **A heading of the document** (`document_heading: true`). The node that
//!   stands for the list in a tree of the document, the list marker
//!   ([`pieces::marker`](crate::stdlib::backends::pieces::marker)),
//!   holds a heading of the kind ([`heading_node`]), with the title and the
//!   labels, which the [`ListHeading`] builds as the marker's own content
//!   ([`BuildMarkerContent`]). The heading is always present, also above a
//!   list with no entry. Its number, its anchor, its labels and its line in the
//!   table of contents are those of any heading of its kind, and it takes them
//!   where the list stands in the document: before the content for the table of
//!   contents, after the content for the other lists, or where the author
//!   places the list with a command. The list is then shown without its
//!   title. The setting has no effect for a list that a configuration shows in
//!   place, which is no list.
//!
//! # When the registry is built
//!
//! The four settings are part of the feature's configuration, bound when the
//! registry is built. [`ListHeading::declare`] checks them, and the build of
//! the registry fails with a [`ListHeadingError`] ([`BuildError::Refused`])
//! for a label given while `document_heading` is false, a label that does not
//! have the form `type:label`, and, when the list has a title, a
//! `heading_kind` that is not a heading kind of the `headings` feature, a
//! registry without that feature, or a label of a type that the heading kind
//! does not accept. The title is compiled once, and a title that is not valid
//! FLM fails the build ([`BuildError::LateInit`]). A list with a heading
//! therefore requires the `headings` feature: a registry without it sets
//! `heading_title` to `null`.

use std::fmt;
use std::sync::{Arc, OnceLock};

use techy::core::node::{BuildId, NodeTree};

use crate::core::lowering::{LowerCx, LowerError, Lowerer};
use crate::core::registry::{BuildError, FeatureBuilder, Finalizer, FlmRegistry, LateInit, LateInitError};
use crate::lang::copy::ValuePiece;
use crate::lang::rewrites::userdefs::template::{CompiledTemplate, PlaceholderVocabulary, TemplateLanguage};
use crate::lang::{BuiltLang, Flm, FlmDiagnostics};
use crate::model::aspects::Label;
use crate::model::names::{ElementName, Name};
use crate::stdlib::backends::pieces::{BuildMarkerContent, MakeMarker};
use crate::stdlib::backends::pres::{self, HeadingPayload};
use crate::stdlib::features::numbering::{compile_text, instantiate_fixed};

use super::{heading_kinds, heading_node, title_span, FEATURE};

/// The four settings of the heading of one list, as a feature's configuration
/// gives them (see the [module documentation](self)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListHeadingSettings {
    /// Where the four settings stand, as a message names them: `citations`,
    /// `toc`, `xnotes.kinds.footnote`.
    pub at: String,
    /// The title, as FLM text; `None` for no heading.
    pub title: Option<String>,
    /// The name of the heading kind.
    pub kind: String,
    /// The labels of the heading, each written `type:label`.
    pub labels: Vec<String>,
    /// Whether the heading is a heading of the document.
    pub document_heading: bool,
}

/// The heading of one list, as the registry build resolves it from its four
/// settings (see the [module documentation](self)): the settings, the labels
/// read from them, the level of the heading kind, and the compiled title.
///
/// [`ListHeading::declare`] makes it for the feature that builds the list.
pub struct ListHeading {
    settings: ListHeadingSettings,
    labels: Vec<Label>,
    /// The level of the heading kind, set when the registry is built for a
    /// list with a title.
    level: OnceLock<u8>,
    /// The compiled title, set when the language is built; `None` inside for
    /// a list with no title.
    title: OnceLock<Option<Title>>,
}

/// The title of a list, compiled once: the template, which is copied onto a
/// source made for each document heading, and its instance for the title of
/// the list.
struct Title {
    template: CompiledTemplate,
    instance: Arc<NodeTree<Flm>>,
}

impl fmt::Debug for ListHeading {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ListHeading")
            .field("settings", &self.settings)
            .field("level", &self.level.get())
            .finish_non_exhaustive()
    }
}

impl ListHeading {
    /// Checks the settings `settings` of the heading of a list that the
    /// feature of `b` builds, and returns the heading, which the registry
    /// build resolves: on behalf of that feature, the function registers the
    /// hook that reads the heading kind from the `headings` feature (a
    /// [`Finalizer`]) and the hook that compiles the title (a [`LateInit`]).
    ///
    /// # Errors
    ///
    /// [`BuildError::Refused`] with a [`ListHeadingError`] for labels given
    /// while `document_heading` is false, or a label that does not have the
    /// form `type:label`; the error of a hook that the builder refuses. The
    /// hooks fail the build for the other faults of the [module
    /// documentation](self#when-the-registry-is-built).
    pub fn declare(b: &mut FeatureBuilder<'_>, settings: ListHeadingSettings) -> Result<Arc<ListHeading>, BuildError> {
        let refuse = |error: ListHeadingError| BuildError::refused(b.feature().clone(), error);
        if !settings.labels.is_empty() && !settings.document_heading {
            return Err(refuse(ListHeadingError::LabelsWithoutDocumentHeading { at: settings.at.clone() }));
        }
        let mut labels = Vec::with_capacity(settings.labels.len());
        for label in &settings.labels {
            match Label::parse(label) {
                Some(parsed) => labels.push(parsed),
                None => {
                    return Err(refuse(ListHeadingError::MalformedLabel {
                        at: settings.at.clone(),
                        label: label.clone(),
                    }));
                }
            }
        }
        let heading = Arc::new(ListHeading { settings, labels, level: OnceLock::new(), title: OnceLock::new() });
        b.finalizer(Arc::new(ResolveKind { heading: Arc::clone(&heading) }))?;
        b.late_init(Arc::new(CompileTitle { heading: Arc::clone(&heading) }))?;
        Ok(heading)
    }

    /// Returns the settings of the heading.
    pub fn settings(&self) -> &ListHeadingSettings {
        &self.settings
    }

    /// Returns whether the list has a document heading: a title, and
    /// `document_heading` on.
    pub fn is_document_heading(&self) -> bool {
        self.settings.document_heading && self.settings.title.is_some()
    }

    /// Returns the labels of the heading.
    pub fn labels(&self) -> &[Label] {
        &self.labels
    }

    /// Returns the compiled title, or a structure error before the registry
    /// build compiled it, which never happens with a built registry.
    fn title(&self) -> Result<Option<&Title>, LowerError> {
        self.title
            .get()
            .map(Option::as_ref)
            .ok_or_else(|| LowerError::structure(format!("Missing compiled title for ‘{}’", self.settings.at)))
    }

    /// Stages the title of the list, a `flm.pres.block-heading` named after
    /// the heading kind, at the kind's level, out of any table of contents,
    /// with no number and no anchor, its alternate title the same title, each
    /// of the two in a `flm.pres.span` of role
    /// [`TITLE_ROLE`](super::TITLE_ROLE), as in every heading; or nothing for
    /// a list with no title, and for a list whose heading is a heading of the
    /// document. The calling rule must declare that it produces both elements.
    pub(crate) fn stage_title(&self, cx: &mut LowerCx<'_>, lw: &mut dyn Lowerer) -> Result<Option<BuildId>, LowerError> {
        if self.settings.document_heading {
            return Ok(None);
        }
        let Some(title) = self.title()? else { return Ok(None) };
        let level = *self
            .level
            .get()
            .ok_or_else(|| LowerError::structure(format!("Missing level of heading kind ‘{}’", self.settings.kind)))?;
        let body = lw.splice(cx, &title.instance)?;
        let body = title_span(cx, lw, body)?;
        // The title is shown away from the heading as it is at the heading:
        // its alternate title is the same value, spliced again.
        let alternate = lw.splice(cx, &title.instance)?;
        let alternate = title_span(cx, lw, alternate)?;
        let heading = HeadingPayload {
            name: Name::from(self.settings.kind.as_str()),
            level,
            in_toc: false,
            anchor: None,
            number: None,
        };
        let slots = vec![(pres::BODY_SLOT.to_string(), body), (pres::ALTERNATE_SLOT.to_string(), alternate)];
        lw.pres_slots_with(cx, &ElementName::from(pres::BLOCK_HEADING), heading, slots).map(Some)
    }

    /// Returns the title of a document heading, copied onto a source made for
    /// this use, as the template of a definition is at each use; `None` for a
    /// list that has no document heading.
    ///
    /// # Errors
    ///
    /// The description of the failure, a fault of the program: the title is
    /// not compiled, or the copy fails.
    fn document_title(&self) -> Result<Option<Arc<NodeTree<Flm>>>, String> {
        if !self.is_document_heading() {
            return Ok(None);
        }
        let title = self.title().map_err(|error| error.to_string())?;
        title.map(|title| instantiate_fixed(&title.template)).transpose()
    }
}

/// The own content of the list marker of a list, which the feature that
/// builds the list gives in its
/// [`MarkerDecl`](crate::stdlib::backends::pieces::MarkerDecl): the document
/// heading of the list ([`ListHeading::is_document_heading`]), a heading of
/// its heading kind ([`heading_node`]) with its labels, whose title is the
/// compiled title copied onto a source made for this use; no content for a
/// list with no document heading. The build fails only on a fault of the
/// program: the heading kind is checked when the registry is built.
impl BuildMarkerContent for ListHeading {
    fn build(&self, registry: &FlmRegistry, marker: &mut MakeMarker<'_>) -> Result<Arc<NodeTree<Flm>>, String> {
        let Some(title) = self.document_title()? else {
            return marker(Vec::new());
        };
        let root = title.root();
        let nodes = root.children().iter().map(ValuePiece::Node).collect();
        let state = Arc::clone(registry.lang().initial_state());
        let span = root.span().clone();
        let heading = heading_node(registry, self.settings.kind.as_str(), nodes, &self.labels, span, state)
            .map_err(|error| error.to_string())?;
        marker(vec![ValuePiece::Unwritten(&heading)])
    }
}

/// The finalizer of a [`ListHeading`] with a title: it reads the heading kind
/// from the `headings` feature, checks the labels' types, and keeps the
/// kind's level.
struct ResolveKind {
    heading: Arc<ListHeading>,
}

impl Finalizer for ResolveKind {
    fn finalize(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        let ListHeadingSettings { at, title, kind: name, .. } = &self.heading.settings;
        if title.is_none() {
            return Ok(());
        }
        let refuse = |error: ListHeadingError| BuildError::refused(b.feature().clone(), error);
        let Some(kinds) = b.services().and_then(heading_kinds) else {
            return Err(refuse(ListHeadingError::NoHeadings { at: at.clone(), kind: name.clone() }));
        };
        let Some(kind) = kinds.kind(name) else {
            return Err(refuse(ListHeadingError::UnknownKind { at: at.clone(), kind: name.clone() }));
        };
        for (written, label) in self.heading.settings.labels.iter().zip(&self.heading.labels) {
            if !kind.label_types.contains(&label.ref_type) {
                return Err(refuse(ListHeadingError::LabelTypeNotAccepted {
                    at: at.clone(),
                    label: written.clone(),
                    kind: name.clone(),
                    accepted: kind.label_types.clone(),
                }));
            }
        }
        // One hook per heading, run once.
        let _ = self.heading.level.set(kind.level);
        Ok(())
    }
}

/// The late-initialization hook of a [`ListHeading`]: it compiles the title,
/// in the language of a counter style's number template with no placeholder
/// available, so that a literal `#` is written `\#` or `##`.
// A feature's configured text is read one way, as the mark of an xnote kind
// is, and a mistake in it is reported once, when the registry is built.
struct CompileTitle {
    heading: Arc<ListHeading>,
}

impl LateInit for CompileTitle {
    fn late_init(&self, lang: &BuiltLang, _diags: &mut FlmDiagnostics) -> Result<(), LateInitError> {
        let ListHeadingSettings { at, title, .. } = &self.heading.settings;
        let title = match title {
            None => None,
            Some(text) => {
                let failed = |error: &dyn fmt::Display| LateInitError::new(format!("{error} [in ‘{at}.heading_title’]"));
                let language = TemplateLanguage::new(lang).map_err(|errors| {
                    failed(&errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "))
                })?;
                let what = format!("‘{at}.heading_title’");
                let template = compile_text(text, &what, &PlaceholderVocabulary::new(0), lang, &language)
                    .map_err(|error| failed(&error))?;
                let instance = instantiate_fixed(&template).map_err(|error| failed(&error))?;
                Some(Title { template, instance })
            }
        };
        // One hook per heading, run once.
        let _ = self.heading.title.set(title);
        Ok(())
    }
}

/// A fault in the four settings of the heading of a list (see the [module
/// documentation](self#when-the-registry-is-built)), with which the build of
/// the registry fails ([`BuildError::Refused`]). Each variant holds where the
/// settings stand (`at`, such as `citations` or `xnotes.kinds.footnote`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListHeadingError {
    /// The list has a title, and the registry has no `headings` feature.
    NoHeadings {
        /// Where the settings stand.
        at: String,
        /// The heading kind of the setting `heading_kind`.
        kind: String,
    },
    /// The list has a title, and the setting `heading_kind` names no heading
    /// kind of the `headings` feature.
    UnknownKind {
        /// Where the settings stand.
        at: String,
        /// The heading kind as written.
        kind: String,
    },
    /// The setting `heading_labels` holds labels, and `document_heading` is
    /// false.
    LabelsWithoutDocumentHeading {
        /// Where the settings stand.
        at: String,
    },
    /// A label of the setting `heading_labels` does not have the form
    /// `type:label`.
    MalformedLabel {
        /// Where the settings stand.
        at: String,
        /// The label as written.
        label: String,
    },
    /// A label of the setting `heading_labels` has a type that the heading
    /// kind does not accept.
    LabelTypeNotAccepted {
        /// Where the settings stand.
        at: String,
        /// The label as written.
        label: String,
        /// The heading kind.
        kind: String,
        /// The label types that the heading kind accepts.
        accepted: Vec<String>,
    },
}

impl fmt::Display for ListHeadingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ListHeadingError::NoHeadings { at, kind } => {
                write!(f, "Missing feature ‘{FEATURE}’ for heading kind ‘{kind}’ of ‘{at}.heading_kind’")
            }
            ListHeadingError::UnknownKind { at, kind } => {
                write!(f, "Unknown heading kind ‘{kind}’ for ‘{at}.heading_kind’")
            }
            ListHeadingError::LabelsWithoutDocumentHeading { at } => {
                write!(f, "Invalid labels in ‘{at}.heading_labels’: ‘{at}.document_heading’ must be true")
            }
            ListHeadingError::MalformedLabel { at, label } => {
                write!(f, "Invalid label ‘{label}’ in ‘{at}.heading_labels’: labels must have the form ‘type:label’")
            }
            ListHeadingError::LabelTypeNotAccepted { at, label, kind, accepted } if accepted.is_empty() => {
                write!(f, "Invalid label ‘{label}’ in ‘{at}.heading_labels’: heading kind ‘{kind}’ accepts no label")
            }
            ListHeadingError::LabelTypeNotAccepted { at, label, kind, accepted } => {
                let forms = accepted.iter().map(|prefix| format!("‘{prefix}:…’")).collect::<Vec<_>>().join(", ");
                write!(
                    f,
                    "Invalid label ‘{label}’ in ‘{at}.heading_labels’: heading kind ‘{kind}’ labels must be of the \
                     form {forms}"
                )
            }
        }
    }
}

impl std::error::Error for ListHeadingError {}
