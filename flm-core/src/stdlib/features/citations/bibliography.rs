//! The list of cited works: [`build_list`], the only function that builds
//! one, the two synthesized elements a list is made of with their general
//! lowering rules, and the bibliography, the piece that places the list of
//! every cited work after the document's content, or where the author writes
//! `\printbibliography` ([`PRINT_COMMAND`](super::PRINT_COMMAND)).
//!
//! A **list entry** is an entry of a list of cited works: one node per work,
//! labeled with the work's number and holding its citation entry. The
//! bibliography's builder stage ([`BUILD_BIBLIOGRAPHY`]) writes the list, a
//! document-level synthesized value ([`Piece`]), to the table
//! [`BIBLIOGRAPHY`].
//!
//! Under the listed placement, the bibliography is a piece that is a tree of
//! the document ([`PieceForm::Tree`](crate::core::piece::PieceForm::Tree)),
//! whose piece element is the **list marker** [`LIST_MARKER`]
//! (`flm.citations.list-marker`; see [`pieces::marker`]). The feature
//! contributes the piece's declaration to the `pieces` feature's service slot
//! ([`pieces::SLOT`]); the `pieces` feature adds a tree holding the marker to
//! every document, after the author's trees or at the use of
//! `\printbibliography`. The marker holds the document heading of the list
//! where [`document_heading`](super::CitationsConfig::document_heading) is on.
//! The marker's rule ([`LIST_MARKER_RULE`]) writes, where the marker stands,
//! the block of the list, which holds the marker's content, then the list read
//! from the table, lowered with the rule of its element: [`BibliographyRule`]
//! by default. On the recomposed LaTeX, the rules
//! of the marker, of the list and of its entries write nothing
//! ([`ListNotWritten`](super::latex::ListNotWritten)).
//!
//! Under the in-place placement there is no list: the bibliography is a piece
//! that is a value, read from the table, which the builder leaves empty.

use std::sync::Arc;

use techy::core::node::{BuildId, NodeRef, NodeTree};
use techy::serialize::SerialValue;

use crate::core::data::store::StageOut;
use crate::core::data::table::TableHandle;
use crate::core::lowering::{
    DefaultMark, Lower, LowerCx, LowerError, Lowerer, Lowering, LoweringDecl, LoweringRule,
};
use crate::core::piece::{Piece, PieceDecl, PiecePlace};
use crate::core::plan::PlanCx;
use crate::core::registry::{BuildError, FeatureBuilder, FlmRegistry};
use crate::core::run::StageCx;
use crate::core::stage::{Effect, Needs, Scope, Stage, StageDecl};
use crate::lang::copy::{copy_pieces_into_value, SynthesizedPiece, ValueContent, ValuePiece};
use crate::lang::mint::{ElementDef, FlmSynthesizedSpec, SyntaxDef};
use crate::lang::{Flm, FlmOrigin, FlmSource, ParseOptions, PresPayload, parse_fragment};
use crate::model::aspects::{BlockRole, BlockRoleAspect, FixedBlockRole};
use crate::model::doc::{Fragment, FragmentLayout};
use crate::model::element::ElementSpec;
use crate::model::names::{ElementName, FeatureName, Name, RuleName};
use crate::stdlib::backends::lowering::lower_blocks_with_edges;
use crate::stdlib::backends::pieces::{self, MarkerDecl};
use crate::stdlib::backends::pres::{
    self, BlockPayload, DocRole, DroppedPayload, ListPayload, SpanPayload, ITEM_SLOT, LABEL_SLOT,
    LIST_LABELED, LIST_NUMBERED,
};
use crate::stdlib::features::headings::ListHeading;
use crate::stdlib::features::numbering::{format_many, CounterValue, FormatOptions, NumberedValue};

use super::config::{CitationPlacement, MarkForm};
use super::entries::{CitationEntries, ENTRIES};
use super::html::STYLE;
use super::mark::MarkSettings;
use super::numbers::{stage_failed, CitedWorks, CITATIONS};
use super::providers::CitationEntry;

/// The name `flm.citations.bibliography`, used for four things: the
/// synthesized element of a list of cited works, the role of the block in
/// which the list is written, the piece that places the list of every cited
/// work after the content, and the table that holds that list
/// ([`bibliography_table`]).
pub const BIBLIOGRAPHY: &str = "flm.citations.bibliography";

/// The name of the list marker of the cited works,
/// `flm.citations.list-marker`: a synthesized element, which no document can
/// write, declared under the listed placement.
///
/// The bibliography ([`BIBLIOGRAPHY`]) is then a piece that is a tree of the
/// document whose piece element is the marker. The `pieces` feature adds a
/// tree holding one marker to every document: after the author's trees, or at
/// the use of `\printbibliography` that shows the list
/// ([`PRINT_COMMAND`](super::PRINT_COMMAND)). The marker holds the document
/// heading of the list where
/// [`document_heading`](super::CitationsConfig::document_heading) is on, and
/// is empty otherwise. The marker's rule ([`LIST_MARKER_RULE`]) writes the list
/// where the marker stands.
pub const LIST_MARKER: &str = "flm.citations.list-marker";

/// The name of the general lowering rule of the list marker
/// ([`LIST_MARKER`]), `flm.citations.list-marker.lower.default`, the default
/// on every backend; the recomposed LaTeX uses
/// [`ListNotWritten`](super::latex::ListNotWritten), which writes nothing.
///
/// Its body is the rule of a marker of the `pieces` feature
/// ([`MarkerRule`](pieces::MarkerRule)), which stages
///
/// ```text
/// flm.pres.block { role: flm.citations.bibliography, kinds: [citations],
///                  doc_role: Bibliography }
///   ├ the marker's own content, lowered
///   └ the list, spliced from the table flm.citations.bibliography
/// ```
///
/// The list is the synthesized value that the builder stage
/// ([`BUILD_BIBLIOGRAPHY`]) wrote to the table [`BIBLIOGRAPHY`], lowered where
/// the marker stands through the rules of the list element (the title, then
/// the entries; see [`BibliographyRule`]). The marker's own content is the
/// document heading of the list where
/// [`document_heading`](super::CitationsConfig::document_heading) is on: the
/// block then holds the heading, then the list, shown without its title, and
/// the heading alone when the list has no entry. The rule stages nothing when
/// the marker has no content and the table holds no list: a document that
/// cites nothing writes nothing.
///
/// The block carries the document role [`DocRole::Bibliography`] (written
/// `role="doc-bibliography"` on the HTML page).
///
/// The rule reads the table [`BIBLIOGRAPHY`], so the builder stage is
/// scheduled wherever the marker is lowered.
pub const LIST_MARKER_RULE: &str = "flm.citations.list-marker.lower.default";

/// The label of the sources made for the list of cited works: the source of
/// the list marker ([`LIST_MARKER`]), and the source in which the builder
/// stage anchors the list's nodes ([`BUILD_BIBLIOGRAPHY`]).
const LIST_LABEL: &str = "list of the cited works";

/// The name of the synthesized element of one entry of a list of cited works,
/// `flm.citations.bibliography.entry`: a node of it holds the citation
/// entry's content and carries a [`ListedEntry`] as its payload.
pub const BIBLIOGRAPHY_ENTRY: &str = "flm.citations.bibliography.entry";

/// The name of the bibliography's builder stage,
/// `flm.citations.build-bibliography`, which writes the piece table
/// [`BIBLIOGRAPHY`].
pub const BUILD_BIBLIOGRAPHY: &str = "flm.citations.build-bibliography";

/// The role of the span that holds an entry's label in a list of cited works
/// (its number written through the citation counter style),
/// `flm.citations.entry.number`.
pub const ENTRY_NUMBER_ROLE: &str = "flm.citations.entry.number";

/// The kind token that a list of cited works carries on its block and on its
/// list, `citations`.
pub const KIND_CITATIONS: &str = "citations";

/// The name of the general lowering rule of the list element,
/// `flm.citations.bibliography.lower.default` ([`BibliographyRule`]), the
/// default on every backend.
pub const BIBLIOGRAPHY_RULE: &str = "flm.citations.bibliography.lower.default";

/// The name of the general lowering rule of the entry element,
/// `flm.citations.bibliography.entry.lower.default`. A list entry is lowered
/// by its list's rule; this rule fails with a structure error when a list
/// entry is lowered on its own.
pub const BIBLIOGRAPHY_ENTRY_RULE: &str = "flm.citations.bibliography.entry.lower.default";

/// Returns the handle of the table [`BIBLIOGRAPHY`], which holds the list of
/// every cited work: the builder stage writes it, and the rule of the list
/// marker reads it ([`LIST_MARKER_RULE`]); under the in-place placement, the
/// pieces stage of a backend reads it, and finds no content.
pub fn bibliography_table() -> TableHandle<Piece> {
    TableHandle::new(BIBLIOGRAPHY)
}

/// One cited work of a list, as [`build_list`] takes it: its citation key,
/// number and identifier, and its citation entry, or `None` for a work with
/// no citation entry.
#[derive(Debug, Clone, Copy)]
pub struct ListedWork<'w> {
    /// The citation key.
    pub key: &'w str,
    /// The work's number, which the label of its entry in the list shows.
    pub number: usize,
    /// The work's identifier, which its entry in the list carries.
    pub identifier: &'w str,
    /// The work's citation entry; `None` for a citation key with no citation
    /// entry.
    pub entry: Option<&'w CitationEntry>,
}

/// The payload of a node of the entry element ([`BIBLIOGRAPHY_ENTRY`]): the
/// work's citation key, number and identifier, and whether its citation entry
/// is missing (the node then holds nothing).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedEntry {
    /// The citation key.
    pub key: String,
    /// The number that the label of the list entry shows.
    pub number: usize,
    /// The identifier that the list entry carries.
    pub identifier: String,
    /// Whether the citation key has no citation entry.
    pub missing: bool,
}

impl PresPayload for ListedEntry {
    fn project(&self) -> SerialValue {
        let mut entries = vec![
            ("key".to_string(), SerialValue::Str(self.key.clone())),
            ("number".to_string(), SerialValue::Int(self.number as i64)),
            ("id".to_string(), SerialValue::Str(self.identifier.clone())),
        ];
        if self.missing {
            entries.push(("missing".to_string(), SerialValue::Bool(true)));
        }
        SerialValue::Map(entries)
    }
}

impl ListedEntry {
    /// Returns the payload of the entry node `node`, or `None` for a node that
    /// carries none.
    pub fn of<'n>(node: &'n NodeRef<'_, Flm>) -> Option<&'n ListedEntry> {
        node.ext().payload.as_deref()?.downcast_ref::<ListedEntry>()
    }
}

/// Builds the list of `works`, in the order given, and returns it as a
/// synthesized value's tree. The tree holds one node of the list element
/// [`BIBLIOGRAPHY`], whose children are one node of the entry element
/// [`BIBLIOGRAPHY_ENTRY`] per work. Each entry node carries its
/// [`ListedEntry`] and holds a copy of its citation entry's content as the
/// synthesized value's own content ([`ValueContent::Own`]), or nothing for a
/// work with no citation entry. The new nodes take `anchor`'s span and
/// parsing state.
///
/// This is the only function that builds a list of cited works. The
/// bibliography's builder stage calls it over every cited work of the
/// document; a caller that lists the works of one part of a document calls it
/// over that part's works, numbered with
/// [`number_works`](super::number_works). Wherever the list is placed, the
/// rule of its element lowers it and writes each number through the citation
/// counter style ([`BibliographyRule`]).
///
/// Call it on a worker thread (a thread that declared its stack size; see
/// [`on_worker_thread`](crate::lang::guard::on_worker_thread)), as
/// [`copy_pieces_into_value`](crate::lang::copy::copy_pieces_into_value)
/// requires.
///
/// # Errors
///
/// A text that says what went wrong: an element the registry does not hold
/// (the `citations` feature is not registered), content nesting too deeply,
/// or the copy failing.
pub fn build_list(
    works: &[ListedWork<'_>],
    registry: &FlmRegistry,
    anchor: &NodeRef<'_, Flm>,
) -> Result<Arc<NodeTree<Flm>>, String> {
    let spec = |name: &str| match registry.element_value(name) {
        Ok(Some(element)) => Ok(Arc::new(FlmSynthesizedSpec::new(Arc::clone(element)))),
        Ok(None) => Err(format!("Missing element ‘{name}’ in the registry")),
        Err(error) => Err(error.to_string()),
    };
    let (list_spec, entry_spec) = (spec(BIBLIOGRAPHY)?, spec(BIBLIOGRAPHY_ENTRY)?);
    let contents: Vec<Vec<NodeRef<'_, Flm>>> = works
        .iter()
        .map(|work| work.entry.map_or_else(Vec::new, |entry| entry.content.root().children().iter().collect()))
        .collect();
    let entries: Vec<SynthesizedPiece<'_, '_>> = works
        .iter()
        .zip(&contents)
        .map(|(work, content)| SynthesizedPiece {
            spec: Arc::clone(&entry_spec),
            slot: pres::BODY_SLOT,
            span: anchor.span().clone(),
            state: Arc::clone(anchor.parsing_state()),
            body: content.iter().copied().map(ValuePiece::Node).collect(),
            payload: Some(Arc::new(ListedEntry {
                key: work.key.to_string(),
                number: work.number,
                identifier: work.identifier.to_string(),
                missing: work.entry.is_none(),
            })),
        })
        .collect();
    let list = SynthesizedPiece {
        spec: list_spec,
        slot: pres::BODY_SLOT,
        span: anchor.span().clone(),
        state: Arc::clone(anchor.parsing_state()),
        body: entries.iter().map(ValuePiece::Synthesized).collect(),
        payload: None,
    };
    copy_pieces_into_value(&[ValuePiece::Synthesized(&list)], anchor, ValueContent::Own, registry.lang().guard())
        .map_err(|error| error.to_string())
}

/// The bibliography's builder stage, [`BUILD_BIBLIOGRAPHY`]: a compute stage
/// of document scope. It reads the cited works ([`CITATIONS`]) and their
/// citation entries ([`ENTRIES`]) and writes the table [`BIBLIOGRAPHY`]: the
/// list of every cited work in the order of the numbers ([`build_list`]).
/// The table of cited works holds no place in the document for the list, so
/// the list's nodes take the span and parsing state of the root of an empty
/// source made for the list, labeled `list of the cited works`. Where the
/// document cites nothing, or under the in-place placement, the table has no
/// content, and nothing is written for the list.
#[derive(Debug)]
pub(super) struct BuildBibliography {
    pub(super) placement: CitationPlacement,
}

impl BuildBibliography {
    /// Returns the list's synthesized value, or `None` for nothing to place;
    /// a failure is reported into `out`.
    fn build(&self, cx: &StageCx<'_>, out: &mut StageOut<'_>) -> Option<Arc<NodeTree<Flm>>> {
        if self.placement == CitationPlacement::InPlace {
            return None;
        }
        let (citations, entries): (&CitedWorks, Option<&CitationEntries>) =
            match (cx.get(CITATIONS), cx.get(ENTRIES)) {
                (Ok(Some(citations)), Ok(entries)) => (citations, entries),
                (Err(error), _) | (_, Err(error)) => {
                    stage_failed(out, BUILD_BIBLIOGRAPHY, error);
                    return None;
                }
                (Ok(None), _) => return None,
            };
        if citations.is_empty() {
            return None;
        }
        let works: Vec<ListedWork<'_>> = citations
            .works()
            .map(|(key, work)| ListedWork {
                key,
                number: work.number,
                identifier: &work.identifier,
                entry: entries.and_then(|entries| entries.entry(key)),
            })
            .collect();
        let anchor = match list_anchor(cx.registry()) {
            Ok(anchor) => anchor,
            Err(detail) => {
                stage_failed(out, BUILD_BIBLIOGRAPHY, detail);
                return None;
            }
        };
        match build_list(&works, cx.registry(), &anchor.tree().root()) {
            Ok(value) => Some(value),
            Err(detail) => {
                stage_failed(out, BUILD_BIBLIOGRAPHY, detail);
                None
            }
        }
    }
}

/// Returns an empty fragment, parsed in a source made for the list of cited
/// works and labeled [`LIST_LABEL`], on whose root the builder stage anchors
/// the list's nodes.
///
/// # Errors
///
/// Returns the description of the failure of the parse, a fault of the
/// program.
fn list_anchor(registry: &FlmRegistry) -> Result<Fragment, String> {
    let source = Arc::new(FlmSource::new("").with_origin(FlmOrigin::synthetic(LIST_LABEL)));
    parse_fragment(registry.lang(), source, FragmentLayout::Blocks, &ParseOptions::default())
        .map_err(|error| error.to_string())
}

impl Stage for BuildBibliography {
    fn decl(&self) -> StageDecl {
        StageDecl::new(BUILD_BIBLIOGRAPHY, Effect::Compute, Scope::Document)
            .writes(bibliography_table())
            .docs(
                "Builds the list of the cited works, in the order of their numbers, each with its \
                 citation entry, and writes the list to the table `flm.citations.bibliography`.",
            )
    }

    fn needs(&self, _cx: &PlanCx<'_>) -> Needs {
        Needs::new().reads(CITATIONS).reads(ENTRIES)
    }

    fn run(&self, cx: &StageCx<'_>, out: &mut StageOut<'_>) {
        let content = self.build(cx, out);
        match out.table(&bibliography_table()) {
            Ok(table) => *table = Piece { content },
            Err(error) => stage_failed(out, BUILD_BIBLIOGRAPHY, error),
        }
    }
}

/// The body of the general rule of the list element [`BIBLIOGRAPHY`],
/// [`BIBLIOGRAPHY_RULE`], the default on every backend except the recomposed
/// LaTeX. It stages (builds into the lowered tree; see [`Lowerer`]) the
/// heading, then the list, in this order; the rule of the list marker places
/// them in the block of the list ([`LIST_MARKER_RULE`]):
///
/// ```text
/// flm.pres.block-heading { name: <the heading kind>, level: <the heading kind's level>, in_toc: false }
///   ├ body ⇒ flm.pres.span { role: flm.heading.title } holding the configured title (`References`)
///   └ alternate ⇒ the same title, in a span of the same role
/// flm.pres.list { kinds: [numbered, citations, labeled],
///                 entry_anchors: [<each work's identifier>] }
///   per list entry:  label ⇒ flm.pres.span { role: flm.citations.entry.number }
///                              holding the number written through the citation counter style
///                    item  ⇒ the citation entry's content, as one paragraph
/// ```
///
/// The heading is the title of the list
/// ([`ListHeading`](crate::stdlib::features::headings::ListHeading)): it is
/// staged where the configuration gives the list a title
/// ([`heading_title`](super::CitationsConfig::heading_title)), named after its
/// [`heading_kind`](super::CitationsConfig::heading_kind), at the level of that
/// heading kind, out of any table of contents, with no number and no anchor.
/// The rule stages the list alone where the configuration sets no title, and
/// where the heading is a heading of the document
/// ([`document_heading`](super::CitationsConfig::document_heading)), which the
/// list marker holds.
///
/// The list entries carry no document role, because the role
/// `doc-biblioentry` is deprecated in the Digital Publishing ARIA module.
///
/// A list entry's label is the work's number written through the citation
/// counter style: with the citation counter style's delimiters under the
/// bracketed form (`[1]`), and bare under the superscript form (`1`). The item of a work with no citation
/// entry is a dropped mark (`flm.pres.dropped`, condition
/// `flm.citations.no-entry`; see
/// [recovery](crate::stdlib::backends::lowering::error)) in a paragraph of
/// its own; the check stage has reported the citation key. A child of the
/// list that is not a list entry is not written.
///
/// The rule first requires the feature's style identifier
/// [`STYLE`](super::html::STYLE) (`flm.citations.style`), which each backend
/// resolves as it resolves requirements: on the `html` backend, the
/// stylesheet that sets the space above the list.
#[derive(Debug)]
pub struct BibliographyRule {
    settings: Arc<MarkSettings>,
    heading: Arc<ListHeading>,
}

impl BibliographyRule {
    /// Stages the label of the work numbered `number`.
    fn label(&self, cx: &mut LowerCx<'_>, lw: &mut dyn Lowerer, number: usize) -> Result<BuildId, LowerError> {
        let style = self.settings.style()?;
        let value = CounterValue::new(number as i64);
        let numbered = [NumberedValue::new(&value)];
        let options = match self.settings.config().mark {
            MarkForm::Bracketed => FormatOptions::new().without_word(),
            MarkForm::Superscript => FormatOptions::new().without_word().without_delimiters(),
        };
        let segments = format_many(style, &numbered, &options)
            .map_err(|error| LowerError::structure(error.to_string()))?;
        let mut body = Vec::new();
        for segment in &segments {
            body.extend(lw.splice(cx, segment.content())?);
        }
        let payload = SpanPayload { role: Some(Name::from(ENTRY_NUMBER_ROLE)), ..SpanPayload::default() };
        lw.pres_with(cx, &ElementName::from(pres::SPAN), payload, body)
    }
}

impl Lower for BibliographyRule {
    fn lower(
        &self,
        node: NodeRef<'_, Flm>,
        cx: &mut LowerCx<'_>,
        lw: &mut dyn Lowerer,
    ) -> Result<Lowering, LowerError> {
        lw.require(&Name::from(STYLE));
        let entries: Vec<NodeRef<'_, Flm>> = node
            .children()
            .iter()
            .filter(|child| child.ext().element.name.as_str() == BIBLIOGRAPHY_ENTRY)
            .collect();
        let mut slots: Vec<(String, Vec<BuildId>)> = Vec::with_capacity(2 * entries.len());
        let mut entry_anchors = Vec::with_capacity(entries.len());
        for entry in &entries {
            let Some(listed) = ListedEntry::of(entry) else { continue };
            let label = self.label(cx, lw, listed.number)?;
            let item = if listed.missing {
                let dropped = DroppedPayload {
                    condition: Name::from("flm.citations.no-entry"),
                    detail: "bibliography entry".to_string(),
                };
                let mark = lw.pres_with(cx, &ElementName::from(pres::DROPPED), dropped, Vec::new())?;
                lower_blocks_with_edges(cx, lw, &[], Vec::new(), vec![mark])?
            } else {
                let content: Vec<NodeRef<'_, Flm>> = entry.children().iter().collect();
                lower_blocks_with_edges(cx, lw, &content, Vec::new(), Vec::new())?
            };
            slots.push((LABEL_SLOT.to_string(), vec![label]));
            slots.push((ITEM_SLOT.to_string(), item));
            entry_anchors.push(Some(listed.identifier.clone()));
        }
        let list = ListPayload {
            kinds: vec![Name::from(LIST_NUMBERED), Name::from(KIND_CITATIONS), Name::from(LIST_LABELED)],
            anchor: None,
            entry_anchors,
            entry_levels: Vec::new(),
        };
        let list = lw.pres_slots_with(cx, &ElementName::from(pres::LIST), list, slots)?;
        let mut body = Vec::with_capacity(2);
        body.extend(self.heading.stage_title(cx, lw)?);
        body.push(list);
        Ok(Lowering::Emit(body))
    }
}

/// The body of the general rule of the entry element, which runs only when a
/// list entry is lowered outside its list (no builder of this feature produces
/// such a tree): it fails with a structure error, because the list's rule
/// lowers the content of its entries itself.
#[derive(Debug, Default)]
struct EntryOutsideList;

impl Lower for EntryOutsideList {
    fn lower(
        &self,
        _node: NodeRef<'_, Flm>,
        _cx: &mut LowerCx<'_>,
        _lw: &mut dyn Lowerer,
    ) -> Result<Lowering, LowerError> {
        Err(LowerError::structure("an entry of a list of cited works must be inside its list"))
    }
}

/// Declares the list of cited works and the bibliography for the feature that
/// `b` registers: the heading of the list, from the four settings of a
/// heading ([`ListHeading::declare`]), the two synthesized elements of the
/// list and their general rules, the table [`BIBLIOGRAPHY`], its builder
/// stage, and the piece's declaration, contributed as a peer contribution to
/// the `pieces` feature's service slot ([`pieces::SLOT`]).
///
/// Under the listed placement, the piece is a tree of the document whose piece
/// element is the list marker, and the function also declares the marker
/// ([`declare_marker`]). Under the in-place placement, there is no list: the
/// piece is a value read from the table, which the builder leaves empty, so
/// that naming the piece in a render's selection of pieces stays valid.
/// Without the `pieces` feature, no document holds the list, and no backend
/// places it.
pub(super) fn declare(
    b: &mut FeatureBuilder<'_>,
    owner: &FeatureName,
    settings: &Arc<MarkSettings>,
) -> Result<(), BuildError> {
    let heading = ListHeading::declare(b, settings.config().heading_settings())?;
    let block = || Arc::new(FixedBlockRole(BlockRole::Block)) as Arc<dyn BlockRoleAspect>;
    b.element(
        ElementDef::new(
            owner.clone(),
            Vec::<&str>::new(),
            SyntaxDef::Synthesized,
            Arc::new(ElementSpec::new(BIBLIOGRAPHY).docs("A list of cited works.").with(block())),
        )
        .docs("A list of cited works. An author never writes it: a stage builds it."),
    )?;
    b.element(
        ElementDef::new(
            owner.clone(),
            Vec::<&str>::new(),
            SyntaxDef::Synthesized,
            Arc::new(ElementSpec::new(BIBLIOGRAPHY_ENTRY).docs("One entry of a list of cited works.").with(block())),
        )
        .docs("One entry of a list of cited works. An author never writes it: a stage builds it."),
    )?;
    b.element_type_text(BIBLIOGRAPHY, "The list of the works a document cites, one entry per work.")?;
    b.element_type_text(
        BIBLIOGRAPHY_ENTRY,
        "One entry of the list of cited works: the mark of one work and its reference.",
    )?;
    b.lowering_rule(
        LoweringRule::new(
            BIBLIOGRAPHY_RULE,
            BIBLIOGRAPHY,
            LoweringDecl::new()
                .produces(pres::BLOCK_HEADING)
                .produces(pres::LIST)
                .produces(pres::SPAN)
                .produces(pres::PAR)
                .produces(pres::DROPPED),
            Arc::new(BibliographyRule { settings: Arc::clone(settings), heading: Arc::clone(&heading) }),
            DefaultMark::Everywhere,
        )
        .docs(
            "a list of cited works lowers to the title as a `flm.pres.block-heading` and a \
             labeled `flm.pres.list` with one entry per work, its number as the label",
        ),
    )?;
    b.lowering_rule(
        LoweringRule::new(
            BIBLIOGRAPHY_ENTRY_RULE,
            BIBLIOGRAPHY_ENTRY,
            LoweringDecl::new(),
            Arc::new(EntryOutsideList),
            DefaultMark::Everywhere,
        )
        .docs("an entry of a list of cited works is lowered by its list's rule; lowered on its own, it fails"),
    )?;
    b.table_named::<Piece>(
        BIBLIOGRAPHY,
        "The list of the cited works of the document, as a synthesized value, or nothing to place.",
    )?;
    b.stage(Arc::new(BuildBibliography { placement: settings.config().placement }))?;
    match settings.config().placement {
        CitationPlacement::Listed => declare_marker(b, heading),
        // The pieces feature owns the slot, and may be absent.
        CitationPlacement::InPlace => b.peer_slot(
            pieces::SLOT,
            Arc::new(PieceDecl::new(
                BIBLIOGRAPHY,
                PiecePlace::AfterContent,
                "the list of the cited works, which are shown in place: always empty",
            )),
        ),
    }
}

/// Declares, for the feature that `b` registers, through
/// [`pieces::declare_marker`]: the list marker [`LIST_MARKER`], with its
/// element type's text; the declaration of the bibliography, a tree of the
/// document whose piece element is the marker, placed after the content and on
/// by default, whose marker holds the document heading of `heading`, if the
/// list has one; and the marker's general rule ([`LIST_MARKER_RULE`]), which
/// stages the block of the list.
fn declare_marker(b: &mut FeatureBuilder<'_>, heading: Arc<ListHeading>) -> Result<(), BuildError> {
    let block = BlockPayload {
        role: Some(Name::from(BIBLIOGRAPHY)),
        kinds: vec![Name::from(KIND_CITATIONS)],
        anchor: None,
        doc_role: Some(DocRole::Bibliography),
    };
    pieces::declare_marker(
        b,
        MarkerDecl {
            piece: Name::from(BIBLIOGRAPHY),
            place: PiecePlace::AfterContent,
            table: bibliography_table(),
            element: ElementName::from(LIST_MARKER),
            rule: RuleName::from(LIST_MARKER_RULE),
            block,
            holds: String::from("the list of the cited works"),
            label: String::from(LIST_LABEL),
            content: heading,
            default_on: true,
        },
    )
}
