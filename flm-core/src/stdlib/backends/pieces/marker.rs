//! This module defines the *marker*: the node of a piece that is a tree of the
//! document whose content a stage builds as a value.
//!
//! The content of some pieces is built once for the whole document by a stage
//! of the feature that offers the piece, as a synthesized value written into a
//! table of type [`Piece`]: the lists of the xnotes, the list of the cited
//! works, and the table of contents, for instance. Such a piece is still a
//! tree of the document ([`PieceForm::Tree`]): its node is a *marker*, a node
//! of a synthesized element of the feature, which stands where the piece is
//! placed, before or after the author's trees or at a command with which the
//! author places it ([`trees`](super::trees)).
//!
//! - [`declare_marker`] makes, for the feature that offers such a piece, the
//!   declarations of the marker element, of the piece and of the marker's
//!   rule, from the names and texts that the feature gives ([`MarkerDecl`]).
//! - [`marker_node`] builds the marker for the function that builds the
//!   piece's node ([`BuildPieceNode`]), holding the marker's own content,
//!   which the feature gives ([`BuildMarkerContent`]), such as the document
//!   heading of a list, or no content.
//! - [`MarkerRule`] is the body of the marker's general lowering rule: it
//!   writes, where the marker stands, a block holding the marker's own content,
//!   lowered, then the value read from the table, spliced
//!   ([`Lowerer::splice`]). The rule reads the table, so the stage that writes
//!   it is scheduled wherever the marker is lowered. The tree of the piece is
//!   lowered as every tree of the document is, also in a render that leaves
//!   the piece out or whose template does not place it: the content of the
//!   table is built, and its diagnostics, [`PieceLoweringFailed`] among them,
//!   are reported in such a render too. The recomposed LaTeX is the exception:
//!   there, the rule of the marker writes nothing and reads no table.
//!
//! [`PieceForm::Tree`]: crate::core::piece::PieceForm::Tree
//! [`BuildPieceNode`]: crate::core::piece::BuildPieceNode

use std::fmt;
use std::sync::Arc;

use techy::core::node::{NodeRef, NodeTree};
use techy::error::Diagnostic;

use crate::core::data::store::StoreError;
use crate::core::data::table::TableHandle;
use crate::core::lowering::{
    DefaultMark, Lower, LowerCx, LowerError, Lowerer, Lowering, LoweringDecl, LoweringRule,
};
use crate::core::piece::{Piece, PieceDecl, PiecePlace};
use crate::core::registry::{BuildError, FeatureBuilder, FlmRegistry};
use crate::lang::copy::{SynthesizedPiece, ValueContent, ValuePiece, copy_pieces_into_value};
use crate::lang::mint::{ElementDef, FlmSynthesizedSpec, SyntaxDef};
use crate::lang::{
    Flm, FlmDiagnostics, FlmOrigin, FlmSource, ParseOptions, guard, nowhere, parse_fragment,
};
use crate::model::aspects::{BlockRole, BlockRoleAspect, FixedBlockRole};
use crate::model::doc::{Fragment, FragmentLayout};
use crate::model::element::ElementSpec;
use crate::model::names::{ElementName, Name, RuleName};
use crate::stdlib::backends::pres::{self, BlockPayload};

use super::error::{PieceLoweringFailed, PieceNodeFailed};
use super::feature::SLOT;

/// What a feature gives to declare, with [`declare_marker`], a piece that is a
/// tree of the document whose node is a marker, and whose content a stage of
/// the feature writes into a table of type [`Piece`].
#[derive(Debug, Clone)]
pub struct MarkerDecl {
    /// The name of the piece.
    pub piece: Name,
    /// Where the piece's own tree stands, before or after the author's trees.
    pub place: PiecePlace,
    /// The table that holds the piece's content.
    pub table: TableHandle<Piece>,
    /// The name of the marker element, a synthesized element, which is the
    /// piece element of the piece.
    pub element: ElementName,
    /// The name of the marker's general lowering rule.
    pub rule: RuleName,
    /// The payload of the block that the marker's rule stages.
    pub block: BlockPayload,
    /// What the piece holds, as a noun phrase, such as `the list of the cited
    /// works`: the descriptions of the marker element, of its element type, of
    /// the piece and of the rule are made from it.
    pub holds: String,
    /// The label of the source made for the marker ([`marker_node`]), such as
    /// `list of the cited works`.
    pub label: String,
    /// What builds the marker's own content, such as the document heading of
    /// a list.
    pub content: Arc<dyn BuildMarkerContent>,
    /// Whether every render places the piece unless the render options leave
    /// it out ([`PieceDecl::default_on`](PieceDecl#structfield.default_on)).
    pub default_on: bool,
}

/// What builds the own content of a marker ([`MarkerDecl::content`]): the
/// nodes that the marker holds before the value read from the table, such as
/// the document heading of a list.
///
/// [`marker_node`] calls [`build`](BuildMarkerContent::build) once for each
/// marker it builds, with the function that makes the marker around the
/// pieces of its own content and copies it into a tree. The pieces may borrow
/// from trees that the call makes, which last only as long as the call: the
/// implementation builds them, gives them to that function, and returns what
/// it returns. Giving it no piece makes a marker with no content of its own.
pub trait BuildMarkerContent: fmt::Debug + Send + Sync {
    /// Builds the pieces of the marker's own content with the registry
    /// `registry`, gives them to `marker` once, and returns what `marker`
    /// returns.
    ///
    /// # Errors
    ///
    /// Returns the error of `marker`, or the description of the failure to
    /// build the pieces, a fault of the program.
    fn build(&self, registry: &FlmRegistry, marker: &mut MakeMarker<'_>) -> Result<Arc<NodeTree<Flm>>, String>;
}

/// The function that makes a marker around the pieces of its own content and
/// copies it into a tree, which [`BuildMarkerContent::build`] calls; it
/// returns the tree, or the description of the failure of the copy.
pub type MakeMarker<'a> = dyn for<'n, 't> FnMut(Vec<ValuePiece<'n, 't>>) -> Result<Arc<NodeTree<Flm>>, String> + 'a;

/// Makes, on behalf of the feature that `b` builds, the declarations of the
/// piece of `decl`, a tree of the document whose node is a marker (see the
/// [module documentation](self)):
///
/// - the marker element, a synthesized block, which no document can write,
///   with its element type's text;
/// - the piece's declaration, a tree of the document whose piece element is
///   the marker, placed as `decl` says ([`MarkerDecl::place`],
///   [`MarkerDecl::default_on`]), with the function that builds the marker
///   ([`marker_node`]) with the own content that `decl` gives, contributed as
///   a peer to the service slot [`SLOT`]: in a registry without the `pieces`
///   feature, no tree holds the marker, and no backend places the piece;
/// - the marker's general lowering rule, whose body is [`MarkerRule`], marked
///   default on every backend.
///
/// The marker fails to be built only on a fault of the program: the assembly
/// stage [`ADD_TREES`](super::ADD_TREES) then reports [`PieceNodeFailed`], and
/// the document holds no node of the piece.
///
/// # Errors
///
/// Returns the error of a declaration that the builder refuses.
pub fn declare_marker(b: &mut FeatureBuilder<'_>, decl: MarkerDecl) -> Result<(), BuildError> {
    let MarkerDecl { piece, place, table, element, rule, block, holds, label, content, default_on } = decl;
    let spec = ElementSpec::new(element.clone())
        .docs(format!("The place of {holds}."))
        .with::<dyn BlockRoleAspect>(Arc::new(FixedBlockRole(BlockRole::Block)));
    b.element(
        ElementDef::new(b.feature().clone(), Vec::<&str>::new(), SyntaxDef::Synthesized, Arc::new(spec)).docs(
            format!(
                "The place of {holds} in a tree of the document. It is never written in a document: it is \
                 added when the document is made."
            ),
        ),
    )?;
    b.element_type_text(element.clone(), format!("The node where {holds} is shown."))?;
    let side = match place {
        PiecePlace::BeforeContent => "before",
        PiecePlace::AfterContent => "after",
    };
    let node = {
        let (piece, element) = (piece.clone(), element.clone());
        move |registry: &FlmRegistry| {
            marker_node(registry, &element, label.as_str(), &*content).map_err(|detail| {
                Diagnostic::error(PieceNodeFailed { piece: piece.to_string(), detail }, nowhere(FlmOrigin::none()))
            })
        }
    };
    b.peer_slot(
        SLOT,
        Arc::new(
            PieceDecl::tree(
                piece.clone(),
                element.clone(),
                place,
                Arc::new(node),
                format!("{holds}, placed {side} the document's content"),
            )
            .default_on(default_on),
        ),
    )?;
    let docs = format!(
        "the marker of {holds} lowers to a `flm.pres.block` holding the marker's content and the content \
         of the table `{}`; to nothing when both are empty",
        table.name()
    );
    let body = MarkerRule::new(piece, table, block);
    b.lowering_rule(
        LoweringRule::new(rule, element, body.decl(), Arc::new(body), DefaultMark::Everywhere).docs(docs),
    )
}

/// Returns a marker of the synthesized element `element`: a finished tree
/// whose top level holds one node of `element`, in a source made for this
/// use, whose label is `label`, such as `list of the cited works`. The
/// function that builds the node of a piece whose node is a marker
/// ([`BuildPieceNode`](crate::core::piece::BuildPieceNode)) calls it.
///
/// The marker holds the pieces that `content` gives, copied: its own content,
/// which is content of the tree. A heading in it, such as the document
/// heading of a list, is numbered and listed in a table of contents as its
/// kind says, where the tree stands in the document.
///
/// # Errors
///
/// Returns the description of the failure, a fault of the program: `element`
/// is not an element of the registry, `content` fails, or the tree cannot be
/// built.
pub fn marker_node(
    registry: &FlmRegistry,
    element: &ElementName,
    label: impl Into<String>,
    content: &dyn BuildMarkerContent,
) -> Result<Arc<Fragment>, String> {
    let element = match registry.element_value(element.as_str()) {
        Ok(Some(element)) => Arc::clone(element),
        Ok(None) => return Err(format!("Missing element ‘{element}’ in the registry")),
        Err(error) => return Err(error.to_string()),
    };
    let source = Arc::new(FlmSource::new("").with_origin(FlmOrigin::synthetic(label.into())));
    let lang = registry.lang();
    let parsed = parse_fragment(lang, source, FragmentLayout::Blocks, &ParseOptions::default())
        .map_err(|error| error.to_string())?;
    let spec = Arc::new(FlmSynthesizedSpec::new(element));
    let tree = guard::on_worker_thread(|| {
        let anchor = parsed.tree().root();
        content.build(registry, &mut |body| {
            let marker = SynthesizedPiece {
                spec: Arc::clone(&spec),
                slot: pres::BODY_SLOT,
                span: anchor.span().clone(),
                state: Arc::clone(lang.initial_state()),
                body,
                payload: None,
            };
            copy_pieces_into_value(&[ValuePiece::Synthesized(&marker)], &anchor, ValueContent::Own, lang.guard())
                .map_err(|error| error.to_string())
        })
    })
    .map_err(|error| error.to_string())??;
    Ok(Arc::new(Fragment::new(Arc::clone(parsed.source()), tree, FlmDiagnostics::new(), FragmentLayout::Blocks)))
}

/// The body of the general lowering rule of a marker (see the [module
/// documentation](self)), for the piece whose content a stage writes into a
/// table of type [`Piece`]. It stages
///
/// ```text
/// flm.pres.block { <the block payload given> }
///   ├ the marker's own content, lowered
///   └ the content of the table, spliced
/// ```
///
/// The rule stages nothing when the marker has no content and the table holds
/// no content: a piece with nothing to show writes nothing, so that the pieces
/// stage leaves it out, as it leaves out a piece that is a value with no
/// content ([`PiecesStage`](super::PiecesStage)).
///
/// When the content of the table cannot be brought up to date where the marker
/// stands ([value catch-up](crate::guide::concepts_overview#value-catch-up)),
/// for instance because it defines a label, the rule reports
/// [`PieceLoweringFailed`] at the content and writes the block without it, as
/// the pieces stage leaves out a piece that is a value in that case. Any other
/// error of the lowering is returned.
///
/// Register it with the declaration that [`decl`](MarkerRule::decl) returns,
/// which reads the table, so that the stage that writes the table is scheduled
/// wherever the marker is lowered.
#[derive(Debug, Clone)]
pub struct MarkerRule {
    piece: Name,
    table: TableHandle<Piece>,
    block: BlockPayload,
}

impl MarkerRule {
    /// Returns the rule of the marker of the piece `piece`, whose content is
    /// held in the table `table`, which stages the block of the payload
    /// `block`.
    pub fn new(piece: impl Into<Name>, table: TableHandle<Piece>, block: BlockPayload) -> MarkerRule {
        MarkerRule { piece: piece.into(), table, block }
    }

    /// Returns the declaration of the rule's reads and productions: it reads
    /// the table of the piece and produces `flm.pres.block`.
    pub fn decl(&self) -> LoweringDecl {
        LoweringDecl::new().reads(self.table.clone()).produces(pres::BLOCK)
    }
}

impl Lower for MarkerRule {
    fn lower(
        &self,
        node: NodeRef<'_, Flm>,
        cx: &mut LowerCx<'_>,
        lw: &mut dyn Lowerer,
    ) -> Result<Lowering, LowerError> {
        let own = lw.lower_children(cx, &node)?;
        let value = lw.get(&self.table)?.and_then(|piece| piece.content.clone());
        let content = match value {
            Some(value) => {
                // The detail is the one that the pieces stage gives for a
                // piece that is a value, from the store's error.
                let refused = match lw.splice(cx, &value) {
                    Ok(content) => Ok(content),
                    Err(LowerError::CatchUp { detail }) => Err(detail),
                    Err(LowerError::DocumentFactInValue { stage, table }) => {
                        Err(StoreError::DocumentFactInValue { stage, table }.to_string())
                    }
                    Err(error) => return Err(error),
                };
                refused.unwrap_or_else(|detail| {
                    let failed =
                        PieceLoweringFailed { piece: self.piece.to_string(), backend: lw.backend().to_string(), detail };
                    lw.diagnose(Diagnostic::error(failed, value.root().span().clone()));
                    Vec::new()
                })
            }
            None => Vec::new(),
        };
        if own.is_empty() && content.is_empty() {
            return Ok(Lowering::Emit(Vec::new()));
        }
        let children = [own, content].concat();
        Ok(Lowering::Emit(vec![lw.pres_with(cx, &ElementName::from(pres::BLOCK), self.block.clone(), children)?]))
    }
}
