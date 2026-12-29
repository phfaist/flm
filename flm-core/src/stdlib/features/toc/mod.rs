//! The `toc` feature: the document's table of contents, as a table of entries
//! a program can read and as a piece a backend places before the content.
//!
//! # What it lists
//!
//! A *heading* is any node whose element carries the sectioning aspect
//! ([`Sectioning`](crate::model::aspects::Sectioning)): the standard headings
//! (`\section` to `\subparagraph`) and any heading kind an extension declares
//! alike. The feature lists, in the run's document order, every heading that
//! the aspect says is listed ([`in_toc`](crate::model::aspects::Sectioning::in_toc):
//! not of a kind declared `skip_toc`, not written `toc=false`) and whose level
//! ([`level`](crate::model::aspects::Sectioning::level)) is at most the
//! setting [`depth`](TocOptions::depth) (3 by default: sections, subsections
//! and subsubsections). A starred heading is listed like any other. A heading
//! inside a file brought in as a heading input comes where that file is placed.
//!
//! Each entry shows what the aspect returns for the heading
//! ([`toc_title`](crate::model::aspects::Sectioning::toc_title)): for a
//! standard heading, the alternative title written with the heading key
//! `alt=`, and the heading's title otherwise. A footnote inside the title
//! shows its mark in the entry, and its note is listed once, where the heading
//! stands.
//!
//! # The table and the piece
//!
//! The stage [`BUILD`] (`flm.toc.build`, [`BuildToc`]) writes two tables:
//!
//! - [`ENTRIES`] (`flm.toc.entries`, [`TocEntries`]): one [`TocEntry`] per
//!   listed heading, in document order: the heading's address, its level, its
//!   first reference point and the content its entry shows. The table holds no
//!   number and no anchor: a reader takes both from the counters and anchors
//!   tables at the point of use, as the heading's own lowering rule does, so
//!   that every output and the table agree. A program demands the table by its
//!   name and reads it without rendering anything.
//! - [`PIECE`] (`flm.toc`, a [`Piece`]): the entries as content, one
//!   synthesized value of nested lists.
//!
//! The table of contents is a *piece*, a part of the output that a backend
//! places beside the document's content (see
//! [pieces](crate::guide::concepts_overview#pieces)). The piece is a tree of
//! the document ([`PieceForm::Tree`](crate::core::piece::PieceForm::Tree)),
//! whose piece element is the **marker** [`MARKER`] (`flm.toc.marker`; see
//! [`pieces::marker`]): the `pieces` feature adds a tree holding the marker to
//! every document, before the author's trees. The marker's rule
//! ([`MARKER_RULE`]) writes, where the marker stands, the block of the table of
//! contents, which holds the marker's own content, then the value read from
//! the table [`PIECE`].
//!
//! The piece is placed before the content and **off by default**
//! ([`MarkerDecl::default_on`]): a render places it only when its pieces
//! option includes it (`pieces.include: [flm.toc]`), or when the compose
//! template of the output requires it. Among the pieces placed before the
//! content, it comes after the metadata's. The marker's tree is lowered as
//! every tree of the document is, also in a render that does not place the
//! piece: the stage runs, and its diagnostics are reported, in such a render
//! too. The recomposed LaTeX is the exception ([below](#the-shape-of-the-piece)).
//!
//! # The heading
//!
//! The feature writes the heading of the table of contents on every output but
//! the recomposed LaTeX, the title `Contents` by default. The heading has the
//! four settings of the heading of a generated list
//! ([`ListHeading`]), which are the feature's configuration ([`TocConfig`]),
//! and one of two forms:
//!
//! - With [`document_heading`](TocConfig::document_heading) false, the default,
//!   the heading is a title written above the entries, when a heading is
//!   listed. It has the level of its heading kind, no number and no anchor,
//!   and the table of contents does not list it.
//! - With `document_heading` true, the heading is a heading of the document,
//!   which the marker holds. It is numbered, labeled and listed as its heading
//!   kind says, in the table of contents itself too, where the marker stands:
//!   before the content. It is always present, also when no other heading is
//!   listed, and is a part of the document also in a render that does not place
//!   the piece.
//!
//! A compose template that shows the table of contents under a label of its own
//! prefers the rule [`UNTITLED_RULE`] (`flm.toc.lower.untitled`), which writes
//! the entries without the title.
//!
//! # The shape of the piece
//!
//! The value holds three synthesized elements, which no document can write:
//! [`PIECE`] (`flm.toc`), the root, holding one [`LIST`] (`flm.toc.list`);
//! a list holds [`ENTRY`] (`flm.toc.entry`) nodes, each carrying a
//! [`TocEntryPayload`] and holding the entry's title, then, where the entry
//! has sub-entries, one list of them. The entries are nested by relative
//! level: an entry whose level is greater than the level of the entry before
//! it at the same depth goes into a new list inside that entry; a level gap (a
//! subsubsection directly under a section) nests one list deeper, not two;
//! the first entry, at any level, is a top-level entry. A heading left out
//! (too deep, or not listed) is skipped: its listed sub-headings are nested
//! among the headings kept.
//!
//! The lowering rules ([`MARKER_RULE`] and those of [`rules`]) stage, on every
//! backend but the recomposed LaTeX:
//!
//! ```text
//! flm.pres.block { role: flm.toc, kinds: [toc], doc_role: Toc }
//!   ├ the marker's own content: the heading of the document, with `document_heading`
//!   ├ flm.pres.block-heading { name: <heading kind>, level: <its level>, in_toc: false }
//!   │                        the title, without `document_heading`
//!   └ flm.pres.list { kinds: [unnumbered, toc], entry_levels: [<each entry's level>] }
//!       per entry:  label ⇒ nothing
//!                   item  ⇒ flm.pres.link { href: "#<anchor>", kind: toc }
//!                             ├ flm.pres.span { role: flm.toc.entry.number }  the number
//!                             ├ " "
//!                             └ flm.pres.span { role: flm.toc.entry.title }  the title
//!                           the sub-list, where there is one
//! ```
//!
//! With no heading to list, the value is empty: the block then holds the
//! heading of the document alone, or there is no block.
//!
//! Each entry's level is its heading's level, from its [`TocEntryPayload`].
//! The number is the heading's number alone, without the word and the
//! delimiters a reference writes. An entry without a number has no number
//! span and no space; an entry whose title is empty has no title span; an
//! entry whose heading has no anchor has no link.
//!
//! On the HTML page ([`html`]), the block is a `<nav>` with the role
//! `doc-toc`, and the page carries the feature's stylesheet [`STYLE`]
//! (`flm.toc.style`). The plain-text backend prints the nested lists as it
//! prints every list whose labels are all empty: one entry per paragraph, at
//! the left margin, so the nesting shows only through the numbers. In the
//! rendered LaTeX the block is written through the backend's contract and the
//! requirement brings in the feature's definition piece
//! ([`latex_rendered`]): the entries linked to the headings, and each entry's
//! page number as LaTeX gives it. In the recomposed LaTeX the marker and the
//! three elements write nothing and read nothing ([`latex`]): LaTeX builds its
//! own table of contents, the heading of the document is not written, and the
//! piece is not placed on that output unless a render names it for that
//! backend.
//!
//! # Settings
//!
//! - The configuration [`TocConfig`], fixed when the registry is built: the
//!   heading of the table of contents (`heading_title`, `heading_kind`,
//!   `heading_labels`, `document_heading`).
//! - The option type [`TocOptions`] (`depth`), bound on the document or on the
//!   render request ([`Bind::Either`]).
//!
//! For instance, `flm: {features: {toc: {heading_title: Outline, depth: 2}}}`
//! in a front matter, `-O toc.depth=2` on the command line.
//!
//! # Interactions with other features
//!
//! - `index` and `refpoints`: the stage reads the element index, and the table
//!   of reference points where the `refpoints` feature is registered; without
//!   it, no entry has a point, and so no number and no link.
//! - `numbering` and `refs`: the rules read the counters and anchors tables
//!   where they are computed, under peer declarations
//!   ([`PeerName`](crate::core::registry::PeerName)), so the feature builds in
//!   a registry without either.
//! - `headings`: the title requires the `headings` feature, which declares its
//!   heading kind; a registry without that feature sets `heading_title` to
//!   `null`.
//! - `pieces`: the piece declaration is a peer contribution to the slot
//!   [`pieces::SLOT`]; without the `pieces` feature, no document holds the
//!   marker, and no backend places the piece.
//!
//! # Items
//!
//! - The feature: [`Toc`], [`feature`], [`FEATURE`], [`TocConfig`],
//!   [`TocOptions`].
//! - The table: [`ENTRIES`], [`TocEntries`], [`TocEntry`].
//! - The stage: [`BUILD`], [`BuildToc`], [`TocFailed`].
//! - The piece and its elements: [`PIECE`], [`MARKER`], [`LIST`], [`ENTRY`],
//!   [`TocEntryPayload`], [`KIND_TOC`], [`NUMBER_ROLE`], [`TITLE_ROLE`].
//! - The rules: [`MARKER_RULE`], [`UNTITLED_RULE`], [`rules`], [`latex`]. The
//!   style identifier, the stylesheet and the rendered LaTeX's definition
//!   piece: [`STYLE`], [`html`], [`latex_rendered`].

pub mod html;
pub mod latex;
pub mod latex_rendered;
pub mod rules;
pub mod stage;

mod config;

use std::sync::Arc;

use techy::core::node::NodeRef;
use techy::serialize::SerialValue;

use crate::core::data::table::{PieceClass, ProjectCx, SingletonTable, Table, TableHandle, TableName};
use crate::core::piece::{Piece, PiecePlace};
use crate::core::registry::{BuildError, FeatureBuilder, FeatureInfo, FlmFeature};
use crate::core::settings::SettingsDecl;
use crate::lang::{Flm, PresPayload};
use crate::model::addr::NodeAddr;
use crate::model::aspects::{ContentRef, PointId};
use crate::model::names::{ElementName, Name, RuleName};
use crate::model::options::Bind;
use crate::stdlib::backends::pieces::{self, MarkerDecl};
use crate::stdlib::backends::pres::{BlockPayload, DocRole};
use crate::stdlib::features::headings::ListHeading;
use crate::stdlib::features::refpoints::{content_text, point_key};

pub use config::TocConfig;
pub use stage::{BuildToc, TocFailed};

/// The feature's registered name, `toc`; also its settings key.
pub const FEATURE: &str = "toc";

/// The typed name of the table of entries, `flm.toc.entries` ([`TocEntries`]);
/// like every table name, it is also the capability a caller demands to have
/// it computed.
pub const ENTRIES: TableName<TocEntries> = TableName::new("flm.toc.entries");

/// The name of the piece `flm.toc`: the name of its declaration, of the table
/// that holds its entries as content (of type [`Piece`]), and of the
/// synthesized element at the root of that content.
pub const PIECE: &str = "flm.toc";

/// The name of the marker of the table of contents, `flm.toc.marker`: a
/// synthesized element, which no document can write, and the piece element of
/// the piece [`PIECE`].
///
/// The `pieces` feature adds a tree holding one marker to every document,
/// before the author's trees. The marker holds the heading of the document
/// where [`document_heading`](TocConfig::document_heading) is on, and is empty
/// otherwise. The marker's rule ([`MARKER_RULE`]) writes the table of contents
/// where the marker stands.
pub const MARKER: &str = "flm.toc.marker";

/// The name of the general lowering rule of the marker ([`MARKER`]),
/// `flm.toc.marker.lower.default`, the default on every backend; the
/// recomposed LaTeX uses [`NothingRule`](latex::NothingRule), which writes
/// nothing.
///
/// Its body is the rule of a marker of the `pieces` feature
/// ([`MarkerRule`](pieces::MarkerRule)), which stages
///
/// ```text
/// flm.pres.block { role: flm.toc, kinds: [toc], doc_role: Toc }
///   ├ the marker's own content, lowered
///   └ the entries, spliced from the table flm.toc
/// ```
///
/// The entries are the synthesized value that the stage [`BUILD`] wrote to the
/// table [`PIECE`], lowered through the rules of its elements (the title, then
/// the lists; see [`RootRule`](rules::RootRule)). The rule stages nothing when
/// the marker has no content and the table holds none.
///
/// The rule reads the table [`PIECE`], so the stage is scheduled wherever the
/// marker is lowered.
pub const MARKER_RULE: &str = "flm.toc.marker.lower.default";

/// The name of the lowering rule that writes the entries of the table of
/// contents without the title, `flm.toc.lower.untitled`, implemented by
/// [`UntitledRule`](rules::UntitledRule).
///
/// The rule lowers the element [`PIECE`] as its general rule does
/// ([`RootRule`](rules::RootRule)), except that it writes no title. A compose
/// template that shows the table of contents under a label of its own prefers
/// it ([`Template::lowering`](crate::stdlib::features::compose::Template::lowering)).
/// The rule leaves a heading of the document
/// ([`document_heading`](TocConfig::document_heading)) in place: that heading
/// is content of the document, and the target of its labels.
///
/// The rule is marked [`DefaultMark::Never`](crate::core::lowering::DefaultMark::Never),
/// so it is used only where a plan request prefers it by name.
pub const UNTITLED_RULE: &str = "flm.toc.lower.untitled";

/// The name of the synthesized element of a list of entries, `flm.toc.list`.
pub const LIST: &str = "flm.toc.list";

/// The name of the synthesized element of one entry, `flm.toc.entry`, which
/// carries a [`TocEntryPayload`].
pub const ENTRY: &str = "flm.toc.entry";

/// The name of the stage that writes the table of entries and the piece,
/// `flm.toc.build` ([`BuildToc`]).
pub const BUILD: &str = "flm.toc.build";

/// The feature's style identifier, `flm.toc.style`, which the rules of the root
/// ([`RootRule`](rules::RootRule), [`UntitledRule`](rules::UntitledRule))
/// require: the stylesheet on the HTML page ([`html::stylesheet`]).
pub const STYLE: &str = "flm.toc.style";

/// The kind token of the block and of the lists the rules stage, `toc`: a
/// stylesheet or a program's lowering rule can select on it.
pub const KIND_TOC: &str = "toc";

/// The role of the span holding an entry's number, `flm.toc.entry.number`.
pub const NUMBER_ROLE: &str = "flm.toc.entry.number";

/// The role of the span holding an entry's title, `flm.toc.entry.title`.
pub const TITLE_ROLE: &str = "flm.toc.entry.title";

/// The default of [`TocOptions::depth`], 3.
pub const DEFAULT_DEPTH: u32 = 3;

/// The options of the `toc` feature, bound on the document or on the render
/// request ([`Bind::Either`]); in data, the settings of the feature `toc`.
///
/// # Examples
///
/// ```
/// use flm_core::stdlib::features::toc::TocOptions;
///
/// assert_eq!(TocOptions::default().depth, 3);
/// ```
#[derive(Debug, Clone, Hash, serde::Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct TocOptions {
    /// The deepest heading level listed: a heading is listed when its level is at
    /// most this number. 3 by default (sections, subsections, subsubsections).
    pub depth: u32,
}

impl Default for TocOptions {
    fn default() -> TocOptions {
        TocOptions { depth: DEFAULT_DEPTH }
    }
}

/// One entry of the table of contents: a listed heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TocEntry {
    /// The heading.
    pub addr: NodeAddr,
    /// Its level, as the sectioning aspect returns it.
    pub level: u32,
    /// Its first reference point, where the reference points table holds one.
    pub point: Option<PointId>,
    /// What an entry shows: the content the sectioning aspect returns.
    pub title: Option<ContentRef>,
}

/// The table of entries, `flm.toc.entries` ([`ENTRIES`]): one [`TocEntry`] per
/// listed heading, in the run's document order. See the [module
/// documentation](self).
///
/// The table is a document fact ([`PieceClass::DocumentFact`]) when it holds
/// an entry: it describes the document's own headings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TocEntries {
    /// The entries, in document order.
    pub entries: Vec<TocEntry>,
}

impl Table for TocEntries {
    /// Appends the piece's entries after this table's.
    fn absorb(&mut self, piece: TocEntries) {
        self.entries.extend(piece.entries);
    }

    /// A list, one map per entry: `node` (the heading), `level`, `point`
    /// (where there is one, keyed `<node>#<index>` as the table of reference
    /// points keys a point) and `title` (where there is one: the reference as
    /// text, or the plain text of a tree the aspect built).
    fn project(&self, cx: &dyn ProjectCx) -> SerialValue {
        SerialValue::List(
            self.entries
                .iter()
                .map(|entry| {
                    let mut map = vec![
                        ("node".to_string(), cx.node_ref(entry.addr)),
                        ("level".to_string(), SerialValue::Int(i64::from(entry.level))),
                    ];
                    if let Some(point) = entry.point {
                        map.push(("point".to_string(), SerialValue::Str(point_key(cx, point))));
                    }
                    if let Some(title) = &entry.title {
                        map.push(("title".to_string(), SerialValue::Str(content_text(cx, entry.addr.tree, title))));
                    }
                    SerialValue::Map(map)
                })
                .collect(),
        )
    }

    fn piece_class(&self) -> PieceClass {
        if self.entries.is_empty() { PieceClass::Empty } else { PieceClass::DocumentFact }
    }
}

impl SingletonTable for TocEntries {
    const NAME: &'static str = "flm.toc.entries";
}

/// The payload of an [`ENTRY`] node: the heading's first reference point,
/// where it has one, and its level. The entry's rule reads the number and the
/// anchor of the point from the counters and anchors tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TocEntryPayload {
    /// The heading's first reference point, where the reference points table
    /// holds one.
    pub point: Option<PointId>,
    /// The heading's level.
    pub level: u32,
}

impl PresPayload for TocEntryPayload {
    /// `{point?, level}`: the point as `<tree>/<node>#<index>`, then the level.
    fn project(&self) -> SerialValue {
        let mut map = Vec::with_capacity(2);
        if let Some(point) = self.point {
            map.push((
                "point".to_string(),
                SerialValue::Str(format!("{}/{}#{}", point.addr.tree, point.addr.node.index(), point.index)),
            ));
        }
        map.push(("level".to_string(), SerialValue::Int(i64::from(self.level))));
        SerialValue::Map(map)
    }
}

impl TocEntryPayload {
    /// The payload of the entry node `node`, or `None` for a node that carries
    /// none.
    pub fn of<'n>(node: &'n NodeRef<'_, Flm>) -> Option<&'n TocEntryPayload> {
        node.ext().payload.as_deref()?.downcast_ref::<TocEntryPayload>()
    }
}

/// The declaration of the feature's settings: the fields of [`TocConfig`] and
/// the field of [`TocOptions`] (`depth`) are its settings keys, and the title
/// of the heading is FLM markup.
fn settings() -> SettingsDecl {
    SettingsDecl::new(FEATURE)
        .config::<TocConfig>(
            "The heading of the table of contents (`heading_title`, or null for no heading, \
             `heading_kind`, `heading_labels` and `document_heading`). Fixed when the registry is \
             built: it cannot vary per document or per render.",
        )
        .options::<TocOptions>(
            Bind::Either,
            "The deepest heading level the table of contents lists (`depth`, 3 by default). Set on \
             the document; a render request may set it again, and its value then replaces the \
             document's for that render.",
        )
        .markup("heading_title")
}

/// The `toc` feature: the configuration [`TocConfig`], the option type
/// [`TocOptions`], the table [`ENTRIES`], the stage [`BUILD`], the piece
/// [`PIECE`] with its elements, lowering rules and stylesheet (see the [module
/// documentation](self)).
///
/// Construct it with [`Toc::new`] from a [`TocConfig`], or take the default
/// configuration with [`feature()`];
/// [`stdlib::add_features`](crate::stdlib::add_features) constructs it from
/// [`StdlibConfig::toc`](crate::stdlib::StdlibConfig::toc).
#[derive(Debug, Default, Clone)]
pub struct Toc {
    config: TocConfig,
}

impl Toc {
    /// The feature constructed from `config`, which stays fixed for the life
    /// of every registry the feature is built into.
    pub fn new(config: TocConfig) -> Toc {
        Toc { config }
    }

    /// The configuration this feature was constructed with.
    pub fn config(&self) -> &TocConfig {
        &self.config
    }
}

impl FlmFeature for Toc {
    fn info(&self) -> FeatureInfo {
        FeatureInfo::new(FEATURE, "Table of contents").docs(
            "The document's table of contents: the table `flm.toc.entries` of the listed \
             headings, and the piece `flm.toc` (off by default) that shows them before the \
             content, as nested lists under a title.",
        )
    }

    fn settings(&self) -> Option<SettingsDecl> {
        Some(settings())
    }

    fn register(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        b.table(
            ENTRIES,
            "The document's listed headings, in document order: each heading's address, level, \
             first reference point and the content its entry shows.",
        )?;
        b.table_named::<Piece>(PIECE, "The table of contents as nested lists, or nothing to place.")?;
        b.stage(Arc::new(BuildToc))?;
        let heading = ListHeading::declare(b, self.config.heading_settings())?;
        rules::declare(b, &heading)?;
        html::register(b)?;
        latex_rendered::register(b)?;
        latex::register(b)?;
        declare_marker(b, heading)?;
        b.digest_input(&self.config.digest_bytes())?;
        Ok(())
    }
}

/// Declares, for the feature that `b` registers, through
/// [`pieces::declare_marker`]: the marker [`MARKER`], with its element type's
/// text; the declaration of the piece [`PIECE`], a tree of the document whose
/// piece element is the marker, placed before the content and off by default,
/// whose marker holds the heading of the document of `heading`, if there is
/// one; and the marker's general rule ([`MARKER_RULE`]), which stages the block
/// of the table of contents.
fn declare_marker(b: &mut FeatureBuilder<'_>, heading: Arc<ListHeading>) -> Result<(), BuildError> {
    let block = BlockPayload {
        role: Some(Name::from(PIECE)),
        kinds: vec![Name::from(KIND_TOC)],
        anchor: None,
        doc_role: Some(DocRole::Toc),
    };
    pieces::declare_marker(
        b,
        MarkerDecl {
            piece: Name::from(PIECE),
            place: PiecePlace::BeforeContent,
            table: TableHandle::new(PIECE),
            element: ElementName::from(MARKER),
            rule: RuleName::from(MARKER_RULE),
            block,
            holds: String::from("the table of contents"),
            label: String::from("table of contents"),
            content: heading,
            default_on: false,
        },
    )
}

/// Returns the [`Toc`] feature with the default configuration
/// ([`TocConfig::new`]), ready to be listed in a package entry.
///
/// # Examples
///
/// ```
/// use flm_core::stdlib::features::toc;
///
/// assert_eq!(toc::feature().info().name.as_str(), toc::FEATURE);
/// ```
pub fn feature() -> Arc<dyn FlmFeature> {
    Arc::new(Toc::default())
}
