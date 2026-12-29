//! This module provides the block-structure pass, which divides the content of
//! a document tree into paragraphs and blocks and resolves its text, along with
//! the checker of the tree contract.
//!
//! The *block-structure pass* ([`structure`]) takes a tree, as parsed or as
//! produced by an earlier rewrite, and returns a new tree, the *structured
//! tree*. In the structured tree, each paragraph is a group node of the
//! paragraph group class
//! ([`FlmGroupType::Paragraph`](crate::lang::FlmGroupType::Paragraph)), and each
//! block, such as a list or a quotation, is placed between the paragraphs. For
//! the concepts of paragraph, block and displayed item, see [paragraphs, blocks
//! and displayed
//! items](crate::guide::concepts_overview#paragraphs-blocks-and-displayed-items).
//!
//! # Content regions and their layout
//!
//! A *content region* is a run of sibling nodes that the pass lays out
//! together: the top level of the tree, the body of an environment, the content
//! of an argument, or the children of a `{…}` group. The pass lays out each
//! content region in one of three ways, called its *region layout*:
//!
//! - **Blocks.** Every maximal stretch of inline content becomes a paragraph.
//!   Each node whose element has the block role
//!   [`Block`](crate::model::aspects::BlockRole::Block) is placed on its own
//!   between the paragraphs. A displayed item, such as `\[…\]`, is inline
//!   content and stays inside its paragraph. The paragraph-break markers, which
//!   are the nodes that a blank line produces in the parsed tree, are removed.
//! - **Inline.** No paragraph is built. A block or a paragraph break in such a
//!   content region is reported as an error ([`BlockInInline`],
//!   [`ParbreakInInline`]).
//! - **Opaque.** The content is copied unchanged. Mathematics, verbatim content,
//!   the content of an opaque wrapper and the entries of a key-value or
//!   comma-separated argument are opaque (see [opaque
//!   regions](crate::guide::concepts_overview#opaque-regions)). Inside
//!   mathematics, an argument or a body that is read in text mode, such as the
//!   argument of `\text{…}`, is a content region of its own and is laid out.
//!   Among the entries of a key-value argument, the content of each value is
//!   one too.
//!
//! Nothing about paragraphs and blocks is decided while a document is parsed.
//! The pass decides the region layout of each content region from the
//! following declarations:
//!
//! - the block role of the element of each node
//!   ([`BlockRole`](crate::model::aspects::BlockRole), read with
//!   [`block_role_of`](crate::model::aspects::block_role_of));
//! - the layout declared for the body of an element
//!   ([`BodyLayout`](crate::lang::mint::BodyLayout)) and for each of its
//!   arguments ([`ArgLayout`](crate::lang::mint::ArgLayout));
//! - the layout of the top level of the tree
//!   ([`FragmentLayout`](crate::model::doc::FragmentLayout)), which the caller
//!   passes to [`structure`].
//!
//! The module [`pass`] gives the complete rules.
//!
//! # Text resolution
//!
//! In the same pass, the text of every content region that is not opaque is
//! *resolved*. Adjacent text nodes are merged into one text node, and each run
//! of whitespace becomes one space. The whitespace at the edges of each
//! paragraph is removed, and so is the whitespace on both sides of a displayed
//! item. The typographic substitutions that are enabled in [`BlocksConfig`] are
//! applied: for instance, `--` becomes an en dash. The module [`pass`] gives
//! the complete rules, including the rules for whitespace nodes such as `~`.
//!
//! When the text of a merged text node is not an exact copy of one range of the
//! source, the node records the source range of each part of its text in a
//! [`TextSourceMap`](crate::lang::TextSourceMap).
//!
//! # Arguments declared movable
//!
//! An argument can be declared to contain [movable
//! content](crate::guide::concepts_overview#movable-content), which is content
//! that is shown only away from where it is written
//! ([`ArgDef::movable`](crate::lang::mint::ArgDef::movable())). Before it lays
//! out the tree, the pass checks the content of every argument declared movable
//! with [`tied_nodes`](crate::lang::movable::tied_nodes). Each node that is
//! tied to its place, such as a footnote, is reported as the error
//! [`TiedToPlace`](crate::lang::movable::TiedToPlace) at the position of the
//! node. The check applies whatever the layout of the argument and wherever the
//! command stands, including inside mathematics. A reported node is laid out
//! like any other node.
//!
//! # Key-value arguments
//!
//! Before it lays out the tree, the pass also checks the keys of the key-value
//! arguments of every command and environment ([the check of the
//! keys](crate::lang::mint::keyvals#the-check-of-the-keys)). A key that the
//! argument does not accept is reported as the error
//! [`UnknownKey`](crate::lang::mint::UnknownKey) at its entry, and the entry stays
//! in the tree. The uses of a user definition that the [expand
//! pass](crate::lang::rewrites::userdefs::expand) replaced are not in the tree: that
//! pass checked them. A plan that keeps the trees as parsed makes this check
//! without the pass ([`RAW`](crate::stdlib::features::blocks::RAW)).
//!
//! # The cut step and the layout step
//!
//! The pass walks the tree twice.
//!
//! 1. The *cut step* processes the nodes of [block-transparent
//!    elements](crate::guide::concepts_overview#block-transparent-elements).
//!    The content of a block-transparent element is laid out as if it were
//!    written directly in the content around the element. For each node of
//!    such an element, the cut step calls the [`BlockTransparent`] aspect of the
//!    element. When the content of the node contains a paragraph break or a
//!    block, the node is replaced by *cut parts*: nodes that each contain one
//!    stretch of inline content or one block, with the paragraph breaks between
//!    them. The aspect builds the cut parts with the operations of
//!    [`BlockCutter`].
//! 2. The *layout step* then lays out every content region of the tree that the
//!    cut step produced, and resolves the text. A cut part is laid out by its
//!    block role, like any other node. The [block-structure
//!    hook](BlockStructure) of an element is called during this step, for each
//!    node of the element, before the default layout of the node.
//!
//! # Calling the pass
//!
//! [`structure`] and [`structure_with_guard`] are plain functions over a tree.
//! They need no registry, plan or run, so you can call them on the tree of a
//! fragment, on a snippet or on a synthesized value. They run the pass on a
//! [worker thread](crate::lang::guard::on_worker_thread), and create one when
//! the calling thread is not a worker thread.
//!
//! The errors found in the document are added as diagnostics to the collection
//! that the caller passes, and the pass still returns the structured tree. When
//! the pass fails and cannot return a tree, it returns a [`StructureError`]
//! (see the module [`error`]).
//!
//! In a plan, the pass runs as the rewrite stage `flm.blocks.structure` of the
//! [`blocks` feature](crate::stdlib::features::blocks). This feature also
//! provides the stage that checks the trees of a run against the tree contract
//! (see below).
//!
//! # Aspects that change the layout of an element
//!
//! The declarations described above are enough for most elements. When these
//! declarations cannot express the layout of an element, one of two aspects is
//! attached to the element. An aspect is a behavior attached to an element where
//! the element is declared (see [elements and
//! aspects](crate::guide::concepts_overview#elements-and-aspects)).
//!
//! - [`BlockTransparent`] is the aspect of an element whose content can cross
//!   paragraph boundaries, such as the highlight of a passage.
//! - [`BlockStructure`], the block-structure hook, is the aspect of an element
//!   whose content is laid out by the hook itself. This hook is not attached to
//!   any standard element.
//!
//! # The layout decisions of the pass
//!
//! The following functions return a layout decision exactly as the pass and the
//! checker make it. An aspect or a lowering rule calls them instead of deciding
//! the layout again.
//!
//! - [`argument_holds_blocks`] returns whether an argument of a node is laid
//!   out as blocks.
//! - [`slot_holds_blocks`] returns whether a node slot of a node is laid out as
//!   blocks. A node slot (techy's `ParsedSlot`) is a part of the content of a
//!   node outside its arguments, such as the body of an environment.
//! - [`stands_in_blocks`] returns whether a node is placed in a content region
//!   laid out as blocks.
//! - [`run_holds_blocks`] returns whether a run of nodes contains a paragraph
//!   break or a block. A [`BlockTransparent`] aspect calls this function to
//!   test whether the content of its node must be cut.
//!
//! # The tree contract
//!
//! The *tree contract* is the set of rules that every tree satisfies after
//! parsing, together with the further rules that a structured tree satisfies.
//! The module [`check`] lists these rules. [`check_parse_contract`] and
//! [`check_block_contract`] check a tree against them and return each violation
//! as a [`ContractViolation`].

pub mod check;
pub mod config;
mod cut;
pub mod error;
pub mod hook;
mod keys;
mod movable;
pub mod pass;
mod predicates;
mod text;
pub mod transparent;
mod typography;

pub use check::{
    ContractViolated, ContractViolation, ContractViolationKind, check_block_contract,
    check_parse_contract,
};
pub use config::BlocksConfig;
pub use error::{
    BlockInInline, DecoratorWithoutHome, NoWorkerThread, ParbreakInInline, StructureError,
    StructureFailed,
};
pub use hook::{
    BlockStructure, BlockStructurer, RegionLayout, StructureCx, Structuring, SynthesizedNode,
};
pub use pass::{structure, structure_with_guard};
pub use predicates::{argument_holds_blocks, run_holds_blocks, slot_holds_blocks, stands_in_blocks};
pub(crate) use keys::report_unknown_keys;
pub(crate) use predicates::inline_top_level_faults;
pub use transparent::{BlockCutter, BlockTransparent, CutItem, CutPart, Cutting};
