//! The layout questions that the block-structure pass and the tree-contract
//! checker share: whether a node is paragraph content, whether a run of nodes
//! holds blocks, whether a content region is opaque, and which layout a
//! content region gets.
//!
//! A **content region** is a run of sibling nodes that is laid out together: a
//! fragment's top level, an environment body's content, an argument's content,
//! or the children of a `{…}` group. [`Region`] lists the three ways a content
//! region can be laid out; [`slot_layout`] returns the layout that a callable's
//! node slots (techy's `ParsedSlot`, the parts of its content outside its
//! arguments, such as an environment's body) take from the element's body declaration,
//! and [`argument_layout`] the
//! layout that an argument takes from its declared layout.
//!
//! An [opaque region](crate::guide::concepts_overview#opaque-regions) takes
//! no layout from a declaration: a region of mathematics, the content of a
//! verbatim group or of an opaque wrapper, a verbatim body, and the entries of a
//! key-value or comma-separated argument. Its three kinds ([`Opacity`]) differ in
//! what is content again inside them: inside mathematics, an argument or a body
//! read in text mode; inside a list of entries, the value of each key; inside a
//! verbatim group or an opaque wrapper, nothing, whatever its parsing mode.
//!
//! Each function that says whether a content region is opaque, and of which kind,
//! takes what holds the region: [`argument_opacity`] a callable and an argument,
//! [`slot_opacity`] a callable and a node slot, and [`children_opacity`] a group or
//! a container node. [`top_level_opacity`] takes the top level of a tree, whose
//! root may be a node that is no container, and [`run_opacity`] a run that an
//! element hands to the pass. [`enters_opaque`] says which nodes of an opaque
//! region the pass lays out, and [`content_regions`] and [`is_raw_chars`] which
//! text it resolves.
//!
//! **The mode of a region** decides whether it is mathematics, and it is the mode
//! of what holds the region ([`region_mode`]): the root of the tree for the top
//! level, the group for its children, and for an argument or a body its
//! delimiters or its container, or else its declaration. The nodes of the region
//! are not asked, since the template of a user definition can place text read in
//! math mode in a region of text, and text read in text mode in a formula. Such
//! text keeps its own mode for its own characters ([`is_raw_chars`]).
//!
//! The pass ([`super::pass`]) builds the tree that the checker
//! ([`super::check`]) checks, so both must decide these questions in exactly
//! the same way; this module decides them for both. Four of the functions are
//! public, so that an element or a lowering rule asks the same questions
//! instead of deciding them again: [`run_holds_blocks`],
//! [`argument_holds_blocks`], [`slot_holds_blocks`] and [`stands_in_blocks`].

use techy::core::node::{ChildRegion, NodeRef};
use techy::error::Diagnostic;
use techy::extract::{KeyValsArgument, keyvals_argument};
use techy::latexlike::Mode;

use crate::model::aspects::{BlockRole, block_role_of, is_whitespace_of};
use crate::model::element::{ElementSpec, element_of};
use crate::lang::flm::{Flm, FlmGroupType};
use crate::lang::FlmDiagnostic;
use crate::lang::mint::specs::{ContentRegion, mode_around, region_mode};
use crate::lang::mint::{
    ArgLayout, BodyLayout, arg_is_key_vals, arg_layout_of, body_def_of, is_key_vals_value,
    reads_text_in_math,
};
use crate::lang::text::is_blank;
use crate::model::doc::FragmentLayout;

use super::error::{BlockInInline, ParbreakInInline};

/// How a content region is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Region {
    /// As blocks: paragraphs are built here.
    Blocks,
    /// Inline: no paragraph is built here.
    Inline,
    /// Opaque: an [opaque
    /// region](crate::guide::concepts_overview#opaque-regions) (mathematics,
    /// verbatim content, the content of an opaque wrapper, the entries of a
    /// list), copied node for node. Its [`Opacity`] says what is laid out as
    /// content inside it.
    Raw(Opacity),
}

/// The three kinds of [opaque
/// region](crate::guide::concepts_overview#opaque-regions), which differ in
/// what is laid out as content inside them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Opacity {
    /// Mathematics: a region whose mode is math ([`region_mode`]), such as the
    /// content of a mathematics group, and an argument or a body read in math
    /// mode. An argument or a body that a construct of mathematics reads in text
    /// mode inside it is document content, laid out by its declaration
    /// ([`reads_text_in_math`](crate::lang::mint::reads_text_in_math)).
    Math,
    /// Opaque in any mode: the content of a group whose class is opaque in any
    /// mode, a verbatim group or an opaque wrapper
    /// ([`FlmGroupType::is_opaque_in_any_mode`]). Nothing inside it is laid
    /// out, whatever its parsing mode.
    AnyMode,
    /// The entries of a key-value argument or of a comma-separated argument
    /// in its list form ([`is_list_argument`]): the keys, the separators and
    /// the whitespace and comments around them are data that the construct
    /// reads, and are copied as written. The value of a key is an argument of
    /// its own, recorded on a node of its own
    /// ([`is_key_vals_value`](crate::lang::mint::is_key_vals_value)): its
    /// content is laid out by the declaration of the key.
    KeyVals,
}

/// Whether a node counts as paragraph content: every node except a comment
/// and a blank node ([`is_blank`]: text that is only whitespace, and a
/// whitespace node, a node whose element carries the
/// [`Whitespace`](crate::model::aspects::Whitespace) aspect, such as `~`); a
/// decorator counts. A run holding no content starts no paragraph, and between
/// blocks its whitespace is removed.
pub(crate) fn is_content(node: &NodeRef<'_, Flm>) -> bool {
    !(node.is_comment() || is_blank(node))
}

/// The layout of `node`'s node slot at `index` (techy's `ParsedSlot`, a part
/// of its content outside its arguments, such as an environment's body).
///
/// The slot is [`Region::Raw`] when it is opaque ([`slot_opacity`]): when its
/// content stands in a verbatim group or an opaque wrapper (a verbatim body, a
/// body declared with an opaque wrapper, a body of a callable inside an opaque
/// wrapper), and when the body is read in math mode, by its declaration or
/// because the environment stands in mathematics.
/// Otherwise the layout is taken from the element's body declaration: blocks
/// or inline where the declaration says so; the element's block role where
/// the declaration follows it (`BodyLayout::FromRole`, the default) or where
/// the callable has no FLM body declaration at all (blocks for an element
/// whose role is `Block`, inline otherwise).
pub(crate) fn slot_layout(node: &NodeRef<'_, Flm>, index: usize) -> Region {
    if let Some(opacity) = slot_opacity(node, index) {
        return Region::Raw(opacity);
    }
    let from_role = || match block_role_of(node) {
        BlockRole::Block => Region::Blocks,
        BlockRole::Inline(_) | BlockRole::Displayed | BlockRole::BlockDecorator(_) => Region::Inline,
    };
    match body_def_of(node) {
        Some(body) => match body.layout {
            BodyLayout::Blocks => Region::Blocks,
            BodyLayout::Inline => Region::Inline,
            BodyLayout::FromRole => from_role(),
        },
        None => from_role(),
    }
}

/// Whether `node`'s node slot at `index` is an opaque region, and of which
/// kind: [`Opacity::AnyMode`] when its content stands in a group opaque in
/// any mode (the verbatim group of a verbatim body, the opaque wrapper of a
/// body declared with one, an opaque wrapper that holds `node`);
/// [`Opacity::Math`] when the mode of the body is math ([`region_mode`]);
/// `None` otherwise, and when `node` has no slot at `index`.
pub(crate) fn slot_opacity(node: &NodeRef<'_, Flm>, index: usize) -> Option<Opacity> {
    let region = &node.callable()?.slots.get(index)?.region;
    let content = node.slot_content_nodes(index)?;
    if region_in_opaque_group(node, region, content.iter()) {
        return Some(Opacity::AnyMode);
    }
    math_opacity(region_mode(node, ContentRegion::Slot(index)))
}

/// The kind of opaque region that a region whose mode is `mode` is by its mode
/// alone: [`Opacity::Math`] for mathematics, and `None` for text.
fn math_opacity(mode: Mode) -> Option<Opacity> {
    (mode == Mode::Math).then_some(Opacity::Math)
}

/// Whether `node` is a paragraph, a group of the paragraph class
/// ([`FlmGroupType::Paragraph`]).
pub(crate) fn is_paragraph(node: &NodeRef<'_, Flm>) -> bool {
    node.group_type() == Some(FlmGroupType::Paragraph)
}

/// Whether `node` is a group of a class whose content is opaque in any mode
/// ([`FlmGroupType::is_opaque_in_any_mode`]): a verbatim group or an opaque
/// wrapper.
pub(crate) fn is_opaque_group(node: &NodeRef<'_, Flm>) -> bool {
    node.group_type().is_some_and(FlmGroupType::is_opaque_in_any_mode)
}

/// Whether the children of `node`, a group or a container node, are an opaque
/// region, and of which kind: [`Opacity::AnyMode`] for a group opaque in any mode
/// ([`is_opaque_group`]), [`Opacity::Math`] when the mode of the children as a
/// region is math ([`region_mode`]), as in a mathematics group; `None` otherwise.
pub(crate) fn children_opacity(node: &NodeRef<'_, Flm>) -> Option<Opacity> {
    if is_opaque_group(node) {
        return Some(Opacity::AnyMode);
    }
    math_opacity(region_mode(node, ContentRegion::Children))
}

/// Whether a node is a paragraph-break marker (the node a blank line leaves in
/// the parsed tree), recognized by comparing its element value with the
/// paragraph-break element of the structural elements its parsing state
/// carries.
pub(crate) fn is_parbreak(node: &NodeRef<'_, Flm>) -> bool {
    ElementSpec::same_value(element_of(node), &node.parsing_state().ext().structural.parbreak)
}

/// The node that says in which content region a run of sibling nodes stands, for a
/// run that an element hands to the pass, or that a caller holds without what holds
/// it: the first node of the run that has a parent. A node that a hook or an aspect
/// creates has none, and can be placed before the content. Where no node of the run
/// has a parent, it is the first node: the root of a tree that is no container, or a
/// created node. `None` for an empty run.
pub(super) fn placed_node<'t>(run: &[NodeRef<'t, Flm>]) -> Option<NodeRef<'t, Flm>> {
    run.iter().find(|node| node.parent().is_some()).or(run.first()).copied()
}

/// The mode of the content region in which a run of sibling nodes stands
/// ([`placed_node`], [`mode_around`]). The mode of an empty run is text.
fn run_mode(run: &[NodeRef<'_, Flm>]) -> Mode {
    placed_node(run).map_or(Mode::Text, |node| mode_around(&node))
}

/// Whether a run is opaque in any mode ([`Opacity::AnyMode`]): whether the run
/// stands ([`placed_node`]) under a group opaque in any mode ([`is_opaque_group`]),
/// as the content of a verbatim argument, of an argument or a body placed under an
/// opaque wrapper, and of every region of a callable inside such a wrapper do, or
/// whether its first content node ([`is_content`]) is such a group, as in the run
/// of a verbatim body. A node without a parent is not asked in a run that holds a
/// node with one.
pub(crate) fn is_opaque_run(run: &[NodeRef<'_, Flm>]) -> bool {
    let holder = placed_node(run).and_then(|node| node.parent());
    let content = run.iter().filter(|node| holder.is_none() || node.parent().is_some());
    in_opaque_group(holder, content.copied())
}

/// Whether a run is an opaque region, and of which kind: [`Opacity::AnyMode`]
/// when it is opaque in any mode ([`is_opaque_run`]), [`Opacity::Math`] when
/// it stands in a region of mathematics ([`run_mode`]); `None` otherwise.
pub(crate) fn run_opacity(run: &[NodeRef<'_, Flm>]) -> Option<Opacity> {
    if is_opaque_run(run) {
        return Some(Opacity::AnyMode);
    }
    math_opacity(run_mode(run))
}

/// Whether the top level of a tree is an opaque region: [`Opacity::Math`] when it is
/// mathematics ([`run_mode`]), as for a snippet of mathematics, and `None`
/// otherwise. `run` is the children of a root that is a container, or any other root
/// alone. No group holds a top level, so it is never opaque in any mode.
pub(crate) fn top_level_opacity(run: &[NodeRef<'_, Flm>]) -> Option<Opacity> {
    math_opacity(run_mode(run))
}

/// Whether the pass lays out `node`, a node that it reaches in an opaque region
/// of the kind `opacity`. It copies every other node of the region with
/// everything in it.
///
/// Inside mathematics, it lays out a construct of mathematics that reads a
/// region of its own in text mode ([`reads_text_in_math`]), such as `\text{…}`,
/// and among the entries of a list the value of a key ([`is_key_vals_value`]). In
/// both, it also lays out a group opaque in any mode, whose content is then opaque
/// in any mode. In a region opaque in any mode, it lays out nothing.
pub(crate) fn enters_opaque(opacity: Opacity, node: &NodeRef<'_, Flm>) -> bool {
    match opacity {
        Opacity::Math => is_opaque_group(node) || reads_text_in_math(node),
        Opacity::KeyVals => is_opaque_group(node) || is_key_vals_value(node),
        Opacity::AnyMode => false,
    }
}

/// The content regions of `node`, each as its run of nodes, with the kind of
/// the opaque region that the run is or stands in, or `None` for a run that the
/// pass lays out. `opacity` is the same answer for the run in which the pass
/// reaches `node`.
///
/// - A node of an opaque region that the pass does not lay out
///   ([`enters_opaque`]) has one run, all its children, in the same opaque
///   region.
/// - Any other callable has a run for the content of each argument
///   ([`argument_opacity`]) and of each node slot ([`slot_opacity`]). The source
///   text around them, such as the whitespace between two arguments, is not
///   content.
/// - Any other group or container has one run, all its children
///   ([`children_opacity`]).
pub(crate) fn content_regions<'t>(
    node: &NodeRef<'t, Flm>,
    opacity: Option<Opacity>,
) -> Vec<(Vec<NodeRef<'t, Flm>>, Option<Opacity>)> {
    let children = || node.children().iter().collect::<Vec<_>>();
    if opacity.is_some_and(|opacity| !enters_opaque(opacity, node)) {
        return vec![(children(), opacity)];
    }
    let Some(callable) = node.callable() else {
        return vec![(children(), children_opacity(node))];
    };
    let arguments = (0..callable.arguments.len()).filter_map(|index| {
        let run: Vec<_> = node.argument_content_nodes(index)?.iter().collect();
        let opacity = argument_opacity(node, index, &run);
        Some((run, opacity))
    });
    let slots = (0..callable.slots.len()).filter_map(|index| {
        let run: Vec<_> = node.slot_content_nodes(index)?.iter().collect();
        Some((run, slot_opacity(node, index)))
    });
    arguments.chain(slots).collect()
}

/// Whether the content of `region`, a region of the callable `owner` (one of
/// its arguments or node slots) whose content nodes are `content`, is opaque
/// in any mode: [`is_opaque_run`] for that content, read from the node that
/// holds the region's content, so that an empty region answers as a written
/// one does.
fn region_in_opaque_group<'t>(
    owner: &NodeRef<'t, Flm>,
    region: &ChildRegion,
    content: impl Iterator<Item = NodeRef<'t, Flm>>,
) -> bool {
    in_opaque_group(owner.tree().get(region.content_parent()), content)
}

/// Whether content whose nodes are `content`, children of `parent`, is opaque
/// in any mode: `parent` or one of its ancestors is a group opaque in any
/// mode, or the first content node of `content` is one.
///
/// The walk goes past every callable up to the root: the pass carries a
/// callable that stands inside an opaque wrapper over as written, its own
/// arguments and slots included, so the content of these is opaque too, as
/// it is for the checker.
fn in_opaque_group<'t>(
    parent: Option<NodeRef<'t, Flm>>,
    mut content: impl Iterator<Item = NodeRef<'t, Flm>>,
) -> bool {
    std::iter::successors(parent, NodeRef::parent).any(|node| is_opaque_group(&node))
        || content.find(is_content).is_some_and(|node| is_opaque_group(&node))
}

/// Whether `run`, a run of sibling nodes, holds blocks: whether one of the
/// run's own nodes is a paragraph-break marker or a node whose block role is
/// [`Block`](BlockRole::Block) (a paragraph is one). A run that is an [opaque
/// region](crate::guide::concepts_overview#opaque-regions) returns `false`:
/// a run that stands in a region of mathematics, whatever the mode in which its
/// nodes were read, and a run that stands in a verbatim group or an opaque
/// wrapper, or begins with one.
///
/// This is the only test by which the block-structure pass decides a layout
/// from content: it lays out a fragment declared
/// [`InlineOrBlocks`](crate::model::doc::FragmentLayout::InlineOrBlocks), and
/// an argument declared [`ArgLayout::InlineOrBlocks`], as blocks exactly when
/// this function returns `true`. It reads the run as it is: before the pass,
/// a blank line is a paragraph-break marker; after the pass, the paragraphs it
/// built are nodes of block role `Block`. A run laid out as blocks therefore
/// still returns `true` after the pass.
///
/// It is also the test for a **cut point** of a
/// [block-transparent](super::transparent) element: when the runs of all the
/// parts an element cuts return `false`, there is nothing to cut, and the
/// element's aspect leaves the node as it is. Unlike
/// [`argument_holds_blocks`], it reads a run of nodes rather than an argument
/// and ignores every declared layout: a paragraph break with no content around
/// it is still a cut point.
pub fn run_holds_blocks(run: &[NodeRef<'_, Flm>]) -> bool {
    run_opacity(run).is_none() && has_block_node(run)
}

/// Whether one of the nodes of `run`, a run that is no opaque region, is a
/// paragraph-break marker or a node of block role [`Block`](BlockRole::Block).
fn has_block_node(run: &[NodeRef<'_, Flm>]) -> bool {
    run.iter().any(|node| is_parbreak(node) || matches!(block_role_of(node), BlockRole::Block))
}

/// Whether text resolution must leave this text node of a run laid out inline
/// alone: text read in math mode, or a child of a group opaque in any mode (a
/// verbatim group, an opaque wrapper).
///
/// The layout step lays out no opaque region inline, but the template of a user
/// definition can place text read in math mode in a run that is laid out, such as
/// the argument of a `\text{…}`. The test of the parent is for a run that a hook
/// assembles itself. It reads the immediate parent only, which covers the flat
/// content of a verbatim group (the group's children are the raw text).
///
/// The [checker](super::check) asks the same question of the text of the runs
/// that [`content_regions`] gives.
pub(crate) fn is_raw_chars(node: &NodeRef<'_, Flm>) -> bool {
    node.parsing_state().mode() != Mode::Text
        || node.parent().is_some_and(|parent| is_opaque_group(&parent))
}

/// The error that the pass reports for `node`, a node of a content region laid out
/// inline whose kind of region is `context` (`paragraph`, `fragment`, …), or `None`
/// when the node is no fault there: a [`ParbreakInInline`] for a paragraph break, a
/// [`BlockInInline`] for a node of block role [`Block`](BlockRole::Block) that is not a
/// comment, a text node (other than [raw text](is_raw_chars)) or a whitespace node
/// ([`is_whitespace_of`]).
///
/// This is the one rule of the faults of inline content: the pass's inline layout
/// reports what it returns for each node of the run, and
/// [`inline_top_level_faults`] applies it to the top level of a tree.
pub(crate) fn inline_fault(node: &NodeRef<'_, Flm>, context: &'static str) -> Option<FlmDiagnostic> {
    if is_parbreak(node) {
        return Some(Diagnostic::error(ParbreakInInline::new(context), node.span().clone()));
    }
    if node.is_comment() || (node.is_chars() && !is_raw_chars(node)) || is_whitespace_of(node) {
        return None;
    }
    matches!(block_role_of(node), BlockRole::Block).then(|| {
        let condition = BlockInInline::new(element_of(node).name.as_str());
        Diagnostic::error(condition, node.span().clone())
    })
}

/// Returns the errors that the block-structure pass reports in `run`, the top level of a
/// tree laid out [`Inline`](FragmentLayout::Inline): none where the top level is
/// mathematics ([`top_level_opacity`]), which the pass copies as an opaque region;
/// otherwise the faults that [`inline_fault`] finds in the run's nodes, in the region
/// `fragment`. This is the pass's own rule for that case, applied without laying the
/// tree out.
///
/// A caller that keeps a parsed tree to be shown later, under a layout of the top level
/// that the tree does not record, reports these where the tree is parsed.
pub(crate) fn inline_top_level_faults(run: &[NodeRef<'_, Flm>]) -> Vec<FlmDiagnostic> {
    if top_level_opacity(run).is_some() {
        return Vec::new();
    }
    run.iter().filter_map(|node| inline_fault(node, "fragment")).collect()
}

/// Whether the argument of `node` at position `index` (counting from zero, in
/// the order the arguments are declared, written or not) holds block content
/// (paragraphs, or block-level constructs such as a list) rather than inline
/// content.
///
/// The result follows the argument's declared [layout](ArgLayout)
/// ([`arg_layout_of`]):
///
/// - [`Inline`](ArgLayout::Inline), and an argument with no declared layout:
///   `false`, regardless of the content;
/// - [`Blocks`](ArgLayout::Blocks): `true`, even for an empty argument;
/// - [`InlineOrBlocks`](ArgLayout::InlineOrBlocks): whether the content holds a
///   node whose block role is [`Block`](BlockRole::Block) (a paragraph is one),
///   or a paragraph-break marker together with some content (text that is not
///   only whitespace, or any node but a comment or a node whose element carries
///   the [`Whitespace`](crate::model::aspects::Whitespace) aspect). This is the
///   test that the top level of a fragment laid out
///   [`InlineOrBlocks`](crate::model::doc::FragmentLayout::InlineOrBlocks)
///   uses, and the block-structure pass lays out the argument by it, except for
///   an argument holding no content at all (below).
///
/// It is `false` when `node` has no argument at `index`, when the argument was
/// not written (an omitted optional argument), and when its content is an
/// [opaque region](crate::guide::concepts_overview#opaque-regions), which the
/// pass never lays out: an argument read in mathematics mode, the content of a
/// verbatim argument or of an argument placed under an opaque wrapper (one
/// declared with
/// [`ArgDef::opaque_wrapper`](crate::lang::mint::ArgDef::opaque_wrapper), a
/// characters-only group), the entries of a key-value or comma-separated
/// argument, and every argument of a callable that stands inside an opaque
/// wrapper.
///
/// The result is computed on the tree as it is, and it is the same before
/// the block-structure pass and after it: before, a blank line is a
/// paragraph-break marker in the content; after, the pass has built paragraphs,
/// which are nodes of block role `Block`. An element that must know the shape
/// of its argument (to choose its own block role, which the pass reads, and
/// again to choose its rendering, after the pass) therefore calls this
/// function both times and never decides the question itself. An argument
/// declared `InlineOrBlocks` that holds no content (only blank lines,
/// whitespace and comments) returns `false` both times: the pass lays such a
/// run out as an empty content region and reports nothing, and the argument
/// holds nothing either way, so it does not hold blocks.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
/// use flm_core::model::doc::FragmentLayout;
/// use flm_core::model::element::ElementSpec;
/// use flm_core::lang::mint::{ArgDef, ArgLayout, ElementDef, SyntaxDef};
/// use flm_core::lang::rewrites::blocks::{argument_holds_blocks, structure, BlocksConfig};
/// use flm_core::lang::{
///     build_language, parse_fragment, FlmDiagnostics, FlmSource, LangInputs, ParseOptions,
/// };
///
/// // `\note{…}`, whose one argument is inline or blocks as its content shows.
/// let mut inputs = LangInputs::new();
/// inputs.elements.push(ElementDef::new(
///     "t",
///     ["note"],
///     SyntaxDef::Macro {
///         args: vec![ArgDef::mandatory("text").layout(ArgLayout::InlineOrBlocks)],
///     },
///     Arc::new(ElementSpec::new("t.note")),
/// ));
/// let lang = build_language(inputs);
/// let source = Arc::new(FlmSource::new("\\note{one line} \\note{a\n\nb}"));
/// let fragment = parse_fragment(
///     &lang, source, FragmentLayout::Blocks, &ParseOptions::default(),
/// ).expect("the input is shallow enough to parse");
/// let answers = |tree: &flm_core::techy::core::node::NodeTree<flm_core::lang::Flm>| {
///     tree.root()
///         .descendants()
///         .filter(|node| node.name() == Some("note"))
///         .map(|node| argument_holds_blocks(&node, 0))
///         .collect::<Vec<bool>>()
/// };
/// assert_eq!(answers(fragment.tree()), [false, true]);
///
/// let mut diags = FlmDiagnostics::new();
/// let tree = structure(fragment.tree(), FragmentLayout::Blocks, &BlocksConfig::new(), &mut diags)
///     .expect("the input is shallow enough to structure");
/// assert_eq!(answers(&tree), [false, true]);
/// ```
pub fn argument_holds_blocks(node: &NodeRef<'_, Flm>, index: usize) -> bool {
    let Some(content) = node.argument_content_nodes(index) else {
        return false;
    };
    let run: Vec<NodeRef<'_, Flm>> = content.iter().collect();
    if argument_layout(node, index, &run) != Region::Blocks {
        return false;
    }
    // A run with no content — blank lines, whitespace and comments — is laid
    // out by the pass as an empty region, and holds nothing after it; only a
    // declared `Blocks` makes it blocks, so that the answer does not change
    // across the pass.
    arg_layout_of(node, index) == Some(ArgLayout::Blocks)
        || run.iter().any(|node| is_content(node) && !is_parbreak(node))
}

/// Whether the block-structure pass lays out the content of `node`'s node
/// slot at `index` as blocks (a sequence of
/// paragraphs and block-level nodes) rather than as inline content. This is the
/// counterpart of [`argument_holds_blocks`] for node slots.
///
/// A node slot (techy's `ParsedSlot`) is a part of a node's content outside
/// its arguments, such as an environment's body; a node slot may be unnamed.
/// `index` counts the node's slots from zero, in source order. Every slot of a node takes the
/// layout of the element's body declaration ([`BodyLayout`]): blocks or inline
/// where the declaration says so, and otherwise blocks for an element whose block role is
/// [`Block`](BlockRole::Block) and inline for any other. A body whose content
/// stands in a verbatim group or an opaque wrapper (a verbatim body, a body
/// declared with
/// [`BodyDef::opaque_wrapper`](crate::lang::mint::BodyDef::opaque_wrapper)),
/// every body of a callable that stands inside an opaque wrapper, and a body
/// read in math mode are opaque, and return `false`. The result is
/// the one the pass acts on, and it is the same before and after the pass. It
/// is `false` when `node` is not a callable or has no slot at `index`.
pub fn slot_holds_blocks(node: &NodeRef<'_, Flm>, index: usize) -> bool {
    node.slot_content_nodes(index).is_some() && slot_layout(node, index) == Region::Blocks
}

/// The layout of `node`'s argument at `index`, whose content is `run`.
///
/// The argument is [`Region::Raw`] when it is opaque ([`argument_opacity`]):
/// when its content stands in a verbatim group or an opaque wrapper, when it is
/// a list of entries, and when it was read in math mode, whatever the
/// declared layout. Otherwise the layout is the argument's declared layout
/// ([`arg_layout_of`]): inline or blocks where declared so, and for
/// [`ArgLayout::InlineOrBlocks`] blocks exactly when the content holds a
/// paragraph-break marker or a node of block role [`Block`](BlockRole::Block), as
/// [`run_holds_blocks`] tests. An argument with no declared layout is inline.
pub(crate) fn argument_layout(node: &NodeRef<'_, Flm>, index: usize, run: &[NodeRef<'_, Flm>]) -> Region {
    if let Some(opacity) = argument_opacity(node, index, run) {
        return Region::Raw(opacity);
    }
    match arg_layout_of(node, index).unwrap_or_default() {
        ArgLayout::Inline => Region::Inline,
        ArgLayout::Blocks => Region::Blocks,
        ArgLayout::InlineOrBlocks if has_block_node(run) => Region::Blocks,
        ArgLayout::InlineOrBlocks => Region::Inline,
    }
}

/// Whether `node`'s argument at `index`, whose content is `run`, is an opaque
/// region, and of which kind: [`Opacity::AnyMode`] when its content stands in
/// a group opaque in any mode, among the nodes the argument's reader staged
/// (the verbatim group of a verbatim argument, the opaque wrapper of an
/// argument placed under one) or above `node` (a callable inside an opaque
/// wrapper); [`Opacity::KeyVals`] when the argument is a list of entries
/// ([`is_list_argument`]); [`Opacity::Math`] when the mode of the argument is math
/// ([`region_mode`]); `None` otherwise, and when the argument was not written.
pub(crate) fn argument_opacity(
    node: &NodeRef<'_, Flm>,
    index: usize,
    run: &[NodeRef<'_, Flm>],
) -> Option<Opacity> {
    let region = node.callable()?.arguments.get(index)?.region.as_ref()?;
    if region_in_opaque_group(node, region, run.iter().copied()) {
        return Some(Opacity::AnyMode);
    }
    if is_list_argument(node, index) {
        return Some(Opacity::KeyVals);
    }
    math_opacity(region_mode(node, ContentRegion::Argument(index)))
}

/// Whether `node`'s argument at `index` is a key-value argument or a
/// comma-separated argument in its **list form**: an argument that techy's
/// list parser read ([`arg_is_key_vals`]) and recorded as a list of entries,
/// which techy's reader of a recorded list tells from a plain form
/// ([`keyvals_argument`]).
///
/// The content of such an argument is its entries, which are data and not
/// content ([`Opacity::KeyVals`]). The plain form of a key-value argument is
/// one content, laid out by the argument's declared layout.
fn is_list_argument(node: &NodeRef<'_, Flm>, index: usize) -> bool {
    arg_is_key_vals(node, index)
        && matches!(keyvals_argument(*node, index), Ok(Some(KeyValsArgument::List(_))))
}

/// Whether `node` is placed in a content region laid out as blocks (among
/// paragraphs and other blocks) rather than in one laid out inline, in a tree
/// the block-structure pass has laid out.
///
/// A node of block role [`Block`](BlockRole::Block) is normally placed in a
/// content region laid out as blocks. The pass also keeps one where it was
/// written inside inline content (a heading's title, the argument of
/// `\textbf{…}`, `\text{…}` inside a formula) and reports it there
/// ([`BlockInInline`](super::BlockInInline)). A lowering rule that renders such
/// a node differently in inline content calls this function, so that it reads
/// the layout the pass gave the content region instead of deciding it again.
///
/// `root` is the layout the tree's top level was structured with: for a
/// fragment's tree, the fragment's [`layout`](crate::model::doc::Fragment::layout);
/// at lowering, [`Lowerer::layout`](crate::core::lowering::Lowerer::layout).
///
/// The content region is the one holding `node` as content:
///
/// - an argument's content is laid out as [`argument_holds_blocks`] says for
///   that argument;
/// - the content of a node slot (techy's `ParsedSlot`, a part of a node's
///   content outside its arguments, such as an environment's body) is laid out as the
///   element's body declaration says, as [`slot_holds_blocks`] answers;
/// - the content of a `{…}` group or of a paragraph is inline;
/// - the content of a verbatim group or of an opaque wrapper, and a region of
///   mathematics, are [opaque
///   regions](crate::guide::concepts_overview#opaque-regions), which are never
///   laid out as blocks;
/// - the content of a container node is laid out as the content region that
///   holds the container;
/// - the top level of the tree (the root's content, or the root itself when it
///   is not a container) is laid out as `root` says: blocks for
///   [`Blocks`](FragmentLayout::Blocks), inline for
///   [`Inline`](FragmentLayout::Inline), and for
///   [`InlineOrBlocks`](FragmentLayout::InlineOrBlocks) blocks exactly when the
///   top level holds a paragraph break or a block-level node (the pass's own
///   test, which gives the same result before and after the pass).
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
///
/// use flm_core::model::aspects::{BlockRole, BlockRoleAspect, FixedBlockRole};
/// use flm_core::model::doc::FragmentLayout;
/// use flm_core::model::element::ElementSpec;
/// use flm_core::lang::mint::{ArgDef, ElementDef, SyntaxDef};
/// use flm_core::lang::rewrites::blocks::{stands_in_blocks, structure, BlocksConfig};
/// use flm_core::lang::{
///     build_language, parse_fragment, FlmDiagnostics, FlmSource, LangInputs, ParseOptions,
/// };
///
/// // `\aside{…}`, a block of its own, and `\em{…}`, whose argument is inline.
/// let mut inputs = LangInputs::new();
/// inputs.elements.push(ElementDef::new(
///     "t",
///     ["aside"],
///     SyntaxDef::Macro { args: vec![ArgDef::mandatory("text")] },
///     Arc::new(
///         ElementSpec::new("t.aside")
///             .with::<dyn BlockRoleAspect>(Arc::new(FixedBlockRole(BlockRole::Block))),
///     ),
/// ));
/// inputs.elements.push(ElementDef::new(
///     "t",
///     ["em"],
///     SyntaxDef::Macro { args: vec![ArgDef::mandatory("text")] },
///     Arc::new(ElementSpec::new("t.em")),
/// ));
/// let lang = build_language(inputs);
/// let answers = |text: &str, layout: FragmentLayout| {
///     let source = Arc::new(FlmSource::new(text));
///     let fragment = parse_fragment(&lang, source, layout, &ParseOptions::default())
///         .expect("the input is shallow enough to parse");
///     let mut diags = FlmDiagnostics::new();
///     let tree = structure(fragment.tree(), layout, &BlocksConfig::new(), &mut diags)
///         .expect("the input is shallow enough to structure");
///     tree.root()
///         .descendants()
///         .filter(|node| node.name() == Some("aside"))
///         .map(|node| stands_in_blocks(&node, layout))
///         .collect::<Vec<bool>>()
/// };
/// // Among paragraphs, and inside the inline argument of `\em`.
/// assert_eq!(answers(r"x \aside{a} \em{y \aside{b}}", FragmentLayout::Blocks), [true, false]);
/// // Alone at the top level: the fragment's layout decides.
/// assert_eq!(answers(r"\aside{a}", FragmentLayout::Blocks), [true]);
/// assert_eq!(answers(r"\aside{a}", FragmentLayout::Inline), [false]);
/// ```
pub fn stands_in_blocks(node: &NodeRef<'_, Flm>, root: FragmentLayout) -> bool {
    // The tree alone cannot tell a top level laid out inline that holds only a
    // kept block from a top level laid out as blocks that holds that block, so
    // the caller passes the root's layout.
    let Some(parent) = node.parent() else { return top_level_holds_blocks(std::slice::from_ref(node), root) };
    // The content of an argument or of a slot sits directly under the
    // callable, or under the group that delimits it.
    for owner in std::iter::successors(Some(parent), NodeRef::parent).take(2) {
        if let Some(region) = region_holding(&owner, node) {
            return region == Region::Blocks;
        }
    }
    if !parent.is_list() {
        return false;
    }
    match parent.parent() {
        // A list inside a region is laid out in that region.
        Some(_) => stands_in_blocks(&parent, root),
        None => {
            let run: Vec<NodeRef<'_, Flm>> = parent.children().iter().collect();
            top_level_holds_blocks(&run, root)
        }
    }
}

/// Whether the top level of a tree, the run `run`, is laid out as blocks
/// under the tree's layout `root`: as `root` says, or, for
/// [`InlineOrBlocks`](FragmentLayout::InlineOrBlocks), by the pass's test
/// [`run_holds_blocks`].
fn top_level_holds_blocks(run: &[NodeRef<'_, Flm>], root: FragmentLayout) -> bool {
    match root {
        FragmentLayout::Blocks => true,
        FragmentLayout::Inline => false,
        FragmentLayout::InlineOrBlocks => run_holds_blocks(run),
    }
}

/// The layout of the content region of the callable `owner` (one of its
/// arguments or one of its node slots, techy's `ParsedSlot`, the parts of its
/// content outside the arguments) that holds `node` as content
/// ([`ContentRegion::holding`]), or `None` when no content region of `owner`
/// holds `node` (or `owner` is not a callable).
fn region_holding(owner: &NodeRef<'_, Flm>, node: &NodeRef<'_, Flm>) -> Option<Region> {
    match ContentRegion::holding(owner, node)? {
        ContentRegion::Argument(index) if argument_holds_blocks(owner, index) => Some(Region::Blocks),
        ContentRegion::Argument(_) => Some(Region::Inline),
        ContentRegion::Slot(index) => Some(slot_layout(owner, index)),
        ContentRegion::Children => None,
    }
}
