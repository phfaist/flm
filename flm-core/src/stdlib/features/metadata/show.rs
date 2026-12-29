//! The command `\metadata{path}`, which shows a value of the document's metadata in the
//! content, and the stage [`CHECK`] (`flm.metadata.check-commands`), which reports the
//! commands that show nothing.
//!
//! # The command
//!
//! The argument is a path read as plain characters: the key, then each step below it,
//! joined by `.`, an item of a list written by its position from 0
//! (`\metadata{author.0.name}`). The command shows the value at that path, on every
//! backend:
//!
//! - a text at a node marked `markup`, as a value copied from its parsed tree, from the
//!   table of parsed texts ([`ParsedMetadata`]);
//! - a plain text, a number or a truth value, as its characters.
//!
//! What a value shows is limited as every value is: a metadata text holds no label and no
//! footnote, and a work it cites must also be cited in the content.
//!
//! # Inline content or a block
//!
//! The command is a block where its path is the path of a block text in the declared
//! fields ([`DeclaredFields`]): the first node marked `markup` met from the key down, at
//! the path or above it, states the layout `blocks`. Everywhere else it is inline content.
//! The element answers the block-structure pass from the declarations alone, read once the
//! registry is built, whatever the metadata holds. The rule of a block command shows the
//! text's blocks between the blocks around the command, each paragraph a paragraph of its
//! own, and shows a plain value as one paragraph. In a place that takes inline content
//! only (the argument of `\emph`), the block-structure pass reports the command as it
//! reports any block there.
//!
//! # Errors
//!
//! A command is reported, at the command:
//!
//! - with the Error [`MissingValue`] where the metadata holds no value at the path, or
//!   `null`;
//! - with the Error [`UnsupportedValue`] where the value is a list or a map.
//!
//! The command then shows nothing. Two parts of the program report it:
//!
//! - the stage [`CHECK`] reports each command of the content and of each parsed text of
//!   the metadata, once, under every workflow. The stage provides the capability
//!   [`CHECK`], a member of the collection [`flm.validated`](crate::stdlib::VALIDATED), so
//!   that checking a document reports them;
//! - the rule of the command ([`ShowRule`]) reports each command inside a synthesized
//!   value, where the value is lowered, whatever the value's content comes from: a piece
//!   of the metadata, a heading of a theorem, a value an extension composes, or a
//!   copy of a metadata text or of the content. No stage reads such a value, so a render
//!   reports the command, and checking a document alone, which lowers no value and builds
//!   no piece, does not.
//!
//! A command that a value copies from a metadata text or from the content (the title
//! piece copies the parsed title, for one) is therefore reported by the stage, and again at
//! each place the copy is shown. Each such report keeps the span where the command is
//! written and carries the frame that names where the copy is shown
//! ([`Lowerer::splice`]).
//!
//! A text that shows itself through `\metadata`, directly or
//! through other texts, is reported by the stage [`PARSE`](super::PARSE)
//! ([`CyclicText`](super::CyclicText)); a command that shows such a text, or a text that
//! could not be parsed, shows nothing and is not reported again.
//!
//! No pass replaces the command by the text it shows: the text is shown as a value, with
//! the limits of a value, and is never content of the document.

use std::fmt;
use std::sync::{Arc, OnceLock};

use techy::core::node::{NodeRef, NodeTree};
use techy::error::{Diagnostic, DiagnosticInfo};

use crate::core::data::store::StageOut;
use crate::core::lowering::{
    DefaultMark, Lower, LowerCx, LowerError, Lowerer, Lowering, LoweringDecl, LoweringRule, UseSiteReason,
};
use crate::core::plan::PlanCx;
use crate::core::registry::{BuildError, CapabilityDef, FeatureBuilder, Finalizer};
use crate::core::run::StageCx;
use crate::core::stage::{Effect, Needs, Scope, Stage, StageDecl};
use crate::lang::copy::{copy_pieces_into_value, SynthesizedPiece, ValueContent, ValuePiece};
use crate::lang::guard::GuardPolicy;
use crate::lang::mint::{ArgDef, ArgStdKind, ElementDef, FlmSynthesizedSpec, SyntaxDef};
use crate::lang::text::{is_space, read_chars};
use crate::lang::{Flm, FlmDiagnostic};
use crate::model::aspects::{ApartFromText, BlockRole, BlockRoleAspect, ContentRef, FixedBlockRole};
use crate::model::element::ElementSpec;
use crate::stdlib::backends::lowering::lower_blocks_with_edges;
use crate::stdlib::backends::pres;
use crate::stdlib::VALIDATED;

use super::build::{body, failed};
use super::parse::{block_text, Found, ParsedMetadata, ParsedText, UnsupportedValue, PARSED};
use super::rules::rule_name;
use super::DeclaredFields;

/// The name of the element of the command `\metadata{path}`, `flm.metadata.show`.
pub const SHOW: &str = "flm.metadata.show";

/// The name of the synthesized element around the text that a block command shows,
/// `flm.metadata.show.blocks`: its content is lowered as blocks. No document can write it.
pub const SHOW_BLOCKS: &str = "flm.metadata.show.blocks";

/// The name of the argument of `\metadata`, `path`.
pub const PATH_ARG: &str = "path";

/// The name of the stage that reports the commands `\metadata` that show nothing,
/// `flm.metadata.check-commands` ([`CheckCommands`]), and of the capability it provides,
/// a member of the collection [`flm.validated`](crate::stdlib::VALIDATED).
pub const CHECK: &str = "flm.metadata.check-commands";

/// The declared fields of the registry, shared between the elements of `\metadata` and of a
/// value node ([`value_node`](super::value_node)), their rules, and the finalizer that sets
/// them once every feature has declared its fields.
pub(super) type Fields = Arc<OnceLock<DeclaredFields>>;

/// Whether `written`, a path as `\metadata{…}` writes it, is the path of a block text in the
/// shared fields `fields` ([`block_text`]); false before the fields are set.
pub(super) fn is_block_path(fields: &Fields, written: &str) -> bool {
    fields.get().is_some_and(|fields| block_text(fields, written))
}

/// Whether `node` is a command `\metadata`.
pub(super) fn is_show(node: &NodeRef<'_, Flm>) -> bool {
    node.ext().element.name.as_str() == SHOW
}

/// Returns the path that the command `node` writes, without the whitespace at its ends:
/// for an argument that is not made of characters, its source text, as written; `None` for
/// one that holds a placeholder of a user definition's template, which shows nothing until
/// the template is expanded.
pub(super) fn shown_path(node: &NodeRef<'_, Flm>) -> Option<String> {
    let text = match node.argument_content_nodes_named(PATH_ARG) {
        Ok(Some(content)) => match read_chars(content.iter()) {
            Ok(read) if read.has_placeholder() => return None,
            Ok(read) => read.text().unwrap_or_default(),
            Err(_) => written_text(content.iter()),
        },
        _ => String::new(),
    };
    Some(text.trim_matches(is_space).to_string())
}

/// Returns the text of a run of nodes, in order, for a report that quotes it: the characters
/// of a text node, and the source text of any other node.
///
/// No span is read across nodes, nor for characters: the nodes of a piece may come from
/// several sources and do not always follow each other in one, and a plain value that
/// replaced a placeholder is joined to the characters beside it, in a node whose span is
/// not their text.
pub(super) fn written_text<'t>(nodes: impl IntoIterator<Item = NodeRef<'t, Flm>>) -> String {
    nodes.into_iter().map(|node| node.chars().unwrap_or_else(|| node.span_content()).to_string()).collect()
}

/// The block role of the command: a block where its path is the path of a block text in
/// the declared fields, inline content everywhere else.
struct ShowBlockRole {
    fields: Fields,
}

impl BlockRoleAspect for ShowBlockRole {
    fn block_role(&self, node: &NodeRef<'_, Flm>) -> BlockRole {
        let is_block = shown_path(node).is_some_and(|path| is_block_path(&self.fields, &path));
        if is_block { BlockRole::Block } else { BlockRole::DEFAULT }
    }
}

/// The [`ApartFromText`] aspect of the command: the path names a value, and is not part
/// of the words of the text around it.
struct ShowText;

impl ApartFromText for ShowText {
    fn apart_from_text(&self, _node: &NodeRef<'_, Flm>) -> Vec<ContentRef> {
        vec![ContentRef::ArgumentNamed(PATH_ARG.to_string())]
    }
}

/// What the showing of a value needs, as [`declare`] hands it to the value node, which shows
/// a value as `\metadata` does.
pub(super) struct ShowParts {
    /// The declared fields, which decide whether a value is shown as blocks
    /// ([`is_block_path`]).
    pub fields: Fields,
    /// The element [`SHOW_BLOCKS`], around a text shown as blocks.
    pub blocks: Arc<ElementSpec>,
}

/// Declares the command `\metadata{path}`, its elements and their rules, and the stage
/// [`CHECK`], on behalf of the feature that `b` registers (see the [module
/// documentation](self)), and returns what a value node shares with the command.
pub(super) fn declare(b: &mut FeatureBuilder<'_>) -> Result<ShowParts, BuildError> {
    let owner = b.feature().clone();
    let fields: Fields = Arc::new(OnceLock::new());
    let element = Arc::new(
        ElementSpec::new(SHOW)
            .docs("`\\metadata{path}`: the value at that path of the document's metadata.")
            .with::<dyn BlockRoleAspect>(Arc::new(ShowBlockRole { fields: Arc::clone(&fields) }))
            .with::<dyn ApartFromText>(Arc::new(ShowText)),
    );
    b.element(
        ElementDef::new(
            owner.clone(),
            ["metadata"],
            SyntaxDef::Macro {
                args: vec![ArgDef::named(PATH_ARG, ArgStdKind::CharsGroup).docs(
                    "The path of the value, as plain characters: the key, then each step below it, joined by \
                     `.` (`author.0.name`).",
                )],
            },
            element,
        )
        .docs("Shows a value of the document's metadata: inline content, or blocks for a block text."),
    )?;
    b.element_type_text(
        SHOW,
        "A value of the document's metadata, shown where the command is written: inline content, or the \
         blocks of a block text.",
    )?;
    let blocks = Arc::new(
        ElementSpec::new(SHOW_BLOCKS)
            .docs("The blocks of a text of the metadata, shown by `\\metadata`.")
            .with::<dyn BlockRoleAspect>(Arc::new(FixedBlockRole(BlockRole::Block))),
    );
    b.element(
        ElementDef::new(owner, Vec::<&str>::new(), SyntaxDef::Synthesized, Arc::clone(&blocks))
            .docs("The blocks of a text of the metadata, shown by `\\metadata`. No document can write it."),
    )?;
    b.element_type_text(SHOW_BLOCKS, "The blocks of a text of the metadata, shown by `\\metadata`.")?;
    b.lowering_rule(
        LoweringRule::new(
            rule_name(SHOW),
            SHOW,
            LoweringDecl::new().reads(PARSED),
            Arc::new(ShowRule { fields: Arc::clone(&fields), blocks: Arc::clone(&blocks) }),
            DefaultMark::Everywhere,
        )
        .docs(
            "`\\metadata{path}` shows the value at its path: a text marked as FLM as a copy of its parsed \
             tree, any other text, number or truth value as its characters",
        ),
    )?;
    b.lowering_rule(
        LoweringRule::new(
            rule_name(SHOW_BLOCKS),
            SHOW_BLOCKS,
            LoweringDecl::new().produces(pres::PAR),
            Arc::new(ShowBlocksRule),
            DefaultMark::Everywhere,
        )
        .docs("`flm.metadata.show.blocks` lowers to its content as blocks: each paragraph a `flm.pres.par`"),
    )?;
    super::latex::register_content_rule(b, SHOW_BLOCKS)?;
    b.capability(CapabilityDef::new(CHECK).docs(
        "Every command `\\metadata` of the document and of its metadata shows a value, or has been reported. \
         A member of `flm.validated`.",
    ))?;
    b.stage(Arc::new(CheckCommands))?;
    b.collection_member(VALIDATED, CHECK)?;
    b.finalizer(Arc::new(ShareFields { fields: Arc::clone(&fields) }))?;
    Ok(ShowParts { fields, blocks })
}

/// The finalizer that hands the declared fields to the elements of `\metadata` and of a value
/// node and to their rules, once every feature has declared its fields.
struct ShareFields {
    fields: Fields,
}

impl Finalizer for ShareFields {
    fn finalize(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        let services = b.services().expect("a finalizer runs after the slots are assembled");
        // One finalizer per registry, run once.
        let _ = self.fields.set(DeclaredFields::from_services(services));
        Ok(())
    }
}

/// What is shown for a value of the metadata, read from the table before anything is staged.
pub(super) enum Shown {
    Nothing,
    Tree(ParsedText),
    Chars(String),
}

impl Shown {
    /// What is shown for `found`: nothing for a list, a map, a text that could not be read
    /// and no value.
    pub(super) fn of(found: Found<'_>) -> Shown {
        match found {
            Found::Parsed(text) => Shown::Tree(text.clone()),
            Found::Plain(chars) => Shown::Chars(chars),
            Found::Absent | Found::Collection { .. } | Found::Unread => Shown::Nothing,
        }
    }

    /// Lowers what is shown at the place of `node`: inline, or, for `block`, as blocks inside
    /// one node of [`SHOW_BLOCKS`], the element `blocks` (see [`ShowRule`]).
    pub(super) fn lower(
        self,
        block: bool,
        blocks: &Arc<ElementSpec>,
        node: &NodeRef<'_, Flm>,
        cx: &mut LowerCx<'_>,
        lw: &mut dyn Lowerer,
    ) -> Result<Lowering, LowerError> {
        let value = match (self, block) {
            (Shown::Nothing, _) => return Ok(Lowering::Emit(Vec::new())),
            (Shown::Chars(chars), false) => return Ok(Lowering::Emit(vec![lw.text(cx, &chars)?])),
            (Shown::Tree(text), false) => copy(&body(&text.content()), node)?,
            (shown, true) => {
                let nodes = match &shown {
                    Shown::Tree(text) => text.content(),
                    _ => Vec::new(),
                };
                let content = match &shown {
                    Shown::Chars(chars) => vec![ValuePiece::Text(chars)],
                    _ => body(&nodes),
                };
                let piece = SynthesizedPiece {
                    spec: Arc::new(FlmSynthesizedSpec::new(Arc::clone(blocks))),
                    slot: pres::BODY_SLOT,
                    span: node.span().clone(),
                    state: Arc::clone(node.parsing_state()),
                    body: content,
                    payload: None,
                };
                copy(&[ValuePiece::Synthesized(&piece)], node)?
            }
        };
        Ok(Lowering::Emit(lw.splice(cx, &value)?))
    }
}

/// The lowering rule of the command `\metadata{path}`, `flm.metadata.show.lower.default`,
/// the default on every backend (see the [module documentation](self)). It reads the
/// table of parsed texts [`PARSED`].
///
/// - Inline content: a parsed text is spliced as a value holding a copy of its content
///   nodes; a plain value is its characters.
/// - A block: the value is one [`SHOW_BLOCKS`] node holding the copy of the content nodes,
///   or the characters, which lowers to blocks.
///
/// A path that holds no value, a list or a map, or a text the stage
/// [`PARSE`](super::PARSE) reported, shows nothing. The rule reports the first three for a
/// command inside a synthesized value, where the value is lowered, including one that the
/// value copies from a metadata text or from the content, which the stage [`CHECK`] also
/// reports; it leaves a command of a document tree to the stage (see the [module
/// documentation](self#errors)). The path it looks up and reports is the one the stage
/// reads, an argument that is not made of characters quoted as written.
pub struct ShowRule {
    fields: Fields,
    blocks: Arc<ElementSpec>,
}

impl fmt::Debug for ShowRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ShowRule").finish_non_exhaustive()
    }
}

impl Lower for ShowRule {
    fn lower(&self, node: NodeRef<'_, Flm>, cx: &mut LowerCx<'_>, lw: &mut dyn Lowerer) -> Result<Lowering, LowerError> {
        // A path that holds a placeholder is characters known only once the template is
        // expanded: the answer `chars_at_lowering` gives, returned to the rule that spliced
        // the template.
        let Some(written) = shown_path(&node) else {
            return Err(LowerError::NeedsUseSite(UseSiteReason::PlaceholderCharacters));
        };
        let in_value = lw.tree_id().is_value();
        // Read before anything is staged or reported: reading a table borrows the façade
        // the staging and the report need.
        let (shown, unshown) = match lw.get(PARSED)? {
            Some(parsed) => {
                let found = parsed.find(&written);
                let unshown = if in_value { unshown(&found, &written, &node) } else { None };
                (Shown::of(found), unshown)
            }
            None => (Shown::Nothing, None),
        };
        // A command of a document tree is reported by the stage `CHECK`; no stage reads a
        // synthesized value, so the rule reports a command there, where the value is
        // lowered, a command copied from a metadata text or the content included.
        if let Some(diagnostic) = unshown {
            lw.diagnose(diagnostic);
        }
        let block = is_block_path(&self.fields, &written);
        shown.lower(block, &self.blocks, &node, cx, lw)
    }
}

/// Returns a value holding the copy of `pieces`, anchored at `node`.
fn copy(
    pieces: &[ValuePiece<'_, '_>],
    node: &NodeRef<'_, Flm>,
) -> Result<Arc<NodeTree<Flm>>, LowerError> {
    // The copy runs under the stack budget, the policy every registry outside a test
    // runs under: the lowering façade exposes no guard policy, and the value is small.
    copy_pieces_into_value(pieces, node, ValueContent::Own, GuardPolicy::StackBudget)
        .map_err(|error| LowerError::other(format!("copying the metadata value failed: {error}")))
}

/// The general lowering rule of [`SHOW_BLOCKS`], `flm.metadata.show.blocks.lower.default`,
/// the default on every backend: the content, lowered as blocks, each paragraph a
/// `flm.pres.par`.
#[derive(Debug)]
pub struct ShowBlocksRule;

impl Lower for ShowBlocksRule {
    fn lower(&self, node: NodeRef<'_, Flm>, cx: &mut LowerCx<'_>, lw: &mut dyn Lowerer) -> Result<Lowering, LowerError> {
        let content: Vec<NodeRef<'_, Flm>> = node.children().iter().collect();
        Ok(Lowering::Emit(lower_blocks_with_edges(cx, lw, &content, Vec::new(), Vec::new())?))
    }
}

/// The stage [`CHECK`] (`flm.metadata.check-commands`): a check stage that runs once per
/// document. It reads the table of parsed texts [`PARSED`] and reports, at each command
/// `\metadata` of the content, then of each parsed text of the metadata, the Error
/// [`MissingValue`] or the Error [`UnsupportedValue`] (see the [module
/// documentation](self#errors)). It reads no synthesized value: a command inside one is
/// reported by the rule [`ShowRule`] where the value is lowered, so checking a document
/// alone does not report it, and a command of a metadata text that a value copies is
/// reported again by the rule where the copy is shown.
#[derive(Debug, Default, Clone, Copy)]
pub struct CheckCommands;

impl Stage for CheckCommands {
    fn decl(&self) -> StageDecl {
        StageDecl::new(CHECK, Effect::Check, Scope::Document).provides(CHECK).docs(
            "Reports each command `\\metadata` of the document and of its metadata whose path holds no value, or \
             a list or a map.",
        )
    }

    fn needs(&self, _cx: &PlanCx<'_>) -> Needs {
        Needs::new().reads(PARSED)
    }

    fn run(&self, cx: &StageCx<'_>, out: &mut StageOut<'_>) {
        let parsed = match cx.get(PARSED) {
            Ok(Some(parsed)) => parsed,
            Ok(None) => return,
            Err(error) => {
                failed(out, "the commands ‘\\metadata’", error.to_string());
                return;
            }
        };
        for (_, node) in cx.walk() {
            check(parsed, &node, out);
        }
        for (_, text) in parsed.texts() {
            for node in text.tree().root().descendants() {
                check(parsed, &node, out);
            }
        }
    }
}

/// Reports the command `node`, if it is one, where its path holds no value, or a list or
/// a map.
fn check(parsed: &ParsedMetadata, node: &NodeRef<'_, Flm>, out: &mut StageOut<'_>) {
    if !is_show(node) {
        return;
    }
    let Some(path) = shown_path(node) else { return };
    if let Some(diagnostic) = unshown(&parsed.find(&path), &path, node) {
        out.diags.push(diagnostic);
    }
}

/// Returns the Error that the command `node`, whose path `path` holds `found`, is reported
/// with, at the command: [`MissingValue`] for no value, [`UnsupportedValue`] for a list or
/// a map, and `None` for a value it shows or a text the stage [`PARSE`](super::PARSE)
/// reported.
fn unshown(found: &Found<'_>, path: &str, node: &NodeRef<'_, Flm>) -> Option<FlmDiagnostic> {
    let path = path.to_string();
    match found {
        Found::Absent => Some(Diagnostic::error(MissingValue { path }, node.span().clone())),
        Found::Collection { kind, .. } => {
            let condition = UnsupportedValue { piece: None, path, kind: kind.to_string() };
            Some(Diagnostic::error(condition, node.span().clone()))
        }
        Found::Unread | Found::Parsed(_) | Found::Plain(_) => None,
    }
}

/// Condition `flm.metadata.missing-value`, an Error: the path of a command
/// `\metadata{path}` holds no value of the metadata, or `null`. Reported at the command
/// by the stage [`CHECK`] and by the rule [`ShowRule`], a command copied into a value by
/// both (see the [module documentation](self#errors)). Recovery: the command shows
/// nothing.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(id = "flm.metadata.missing-value")]
pub struct MissingValue {
    /// The path, as written between the braces: `abstract`.
    pub path: String,
}

impl fmt::Display for MissingValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Missing metadata value for ‘\\metadata{{{}}}’", self.path)
    }
}
