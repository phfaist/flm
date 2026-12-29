//! This module provides the checker of the *tree contract*, the set of rules
//! that every FLM document tree satisfies.
//!
//! The tree contract has two parts:
//!
//! - The *parse part* contains the rules that every tree satisfies after
//!   parsing and after each rewrite. [`check_parse_contract`] checks a tree
//!   against these rules.
//! - The *block-structure part* contains the further rules that a tree
//!   satisfies after the [block-structure pass](super) has divided its content
//!   into paragraphs and blocks and has resolved its text.
//!   [`check_block_contract`] checks a tree against these rules.
//!
//! Each of the two functions returns every violation that it finds as a
//! [`ContractViolation`], which contains the node concerned and a
//! [`ContractViolationKind`]. The `ContractViolationKind` identifies the
//! broken rule and contains the values that describe the violation.
//! [`ContractViolation::diagnostic`] returns the Error diagnostic
//! [`ContractViolated`] (`flm.blocks.contract-violated`) that reports a
//! violation. The two functions do not panic.
//!
//! A violation is caused by a faulty program, never by the document: for
//! instance by a rewrite stage, or by the [block-structure
//! hook](super::hook::BlockStructure) of an element. The check stage
//! `flm.blocks.check-contract` of the [`blocks`
//! feature](crate::stdlib::features::blocks) checks each [frozen
//! tree](crate::guide::concepts_overview#frozen-trees-and-computed-data) of a
//! run against the parse part, and each structured tree against the
//! block-structure part as well. This stage reports each violation as a
//! diagnostic. You can also call the two functions directly, for instance in
//! the tests of a feature.
//!
//! Both functions first check the tree with techy's [`validate_tree`], which
//! tests the rules that every techy node tree satisfies, for instance that each
//! node has exactly one parent. When the tree fails this test, the result
//! contains only this violation ([`ContractViolationKind::Tree`]), and no other
//! rule is checked: the other checks rely on these rules.
//!
//! # The parse part
//!
//! In the following rules, a *callable node* is the node of a macro, an
//! environment or a special character sequence.
//!
//! - **Elements.** The element of each node is the element that
//!   [`resolve_element`] returns for the node. This element depends on the kind
//!   of the node (text, comment, group of each group class, callable) and on
//!   the parsing state of the node
//!   ([`ElementMismatch`](ContractViolationKind::ElementMismatch)).
//! - **Specifications.** The specification of each callable node is of one of
//!   FLM's specification types, which contain the element of the node, or one
//!   of techy's that the language accepts: that of a paragraph-break marker,
//!   and that of the value of a key of a key-value argument
//!   ([`SpecNotMinted`](ContractViolationKind::SpecNotMinted)).
//! - **Undefined commands.** A macro without a declaration is parsed with a
//!   *fallback specification*: a fallback declared in a feature for the
//!   parsing mode ([`FallbackDef`](crate::lang::mint::FallbackDef)), or else
//!   the fallback of the language. A node parsed with the fallback of the
//!   language has the element
//!   [`flm.unknown.macro`](crate::lang::structural::UNKNOWN_MACRO). The node of
//!   a macro parsed with a fallback specification has no arguments and no
//!   children ([`FallbackShape`](ContractViolationKind::FallbackShape)). An
//!   environment without a declaration is parsed in the same way, and with the
//!   fallback of the language its node has the element
//!   [`flm.unknown.environment`](crate::lang::structural::UNKNOWN_ENVIRONMENT).
//!   Only a macro node may have the element `flm.unknown.macro`, and only an
//!   environment node may have the element `flm.unknown.environment`
//!   ([`UnknownCallableShape`](ContractViolationKind::UnknownCallableShape)).
//! - **Verbatim text.** The text of a verbatim group is parsed with commands,
//!   comments, special character sequences and paragraph breaks disabled
//!   ([`VerbatimInteriorRulesOn`](ContractViolationKind::VerbatimInteriorRulesOn)).
//!   See [verbatim regions](crate::guide::concepts_overview#verbatim-regions).
//! - **Opaque wrappers.** A group of the opaque-wrapper class
//!   ([`FlmGroupType::OpaqueWrapper`]) has empty delimiters
//!   ([`OpaqueWrapperDelimiters`](ContractViolationKind::OpaqueWrapperDelimiters)).
//!
//! # The block-structure part
//!
//! - **Expansion.** No template placeholder remains in the tree
//!   ([`PlaceholderSurvived`](ContractViolationKind::PlaceholderSurvived)), and
//!   no use of a user definition remains in the tree
//!   ([`UseSiteSurvived`](ContractViolationKind::UseSiteSurvived)). A use of a
//!   user definition is a node of an element with the [`Expand`] aspect. The
//!   check stage does not report a remaining use of a user definition in a plan
//!   in which these uses are kept for the lowering rules.
//! - **Paragraph-break markers.** No paragraph-break marker remains outside
//!   opaque regions
//!   ([`ParbreakSurvived`](ContractViolationKind::ParbreakSurvived)). A
//!   paragraph-break marker is the node that the parser creates for a blank
//!   line.
//! - **Paragraphs.** A paragraph has empty delimiters
//!   ([`ParagraphDelimiters`](ContractViolationKind::ParagraphDelimiters)), and
//!   contains something other than comments and whitespace
//!   ([`EmptyParagraph`](ContractViolationKind::EmptyParagraph)). No child of a
//!   paragraph has the block role [`Block`](BlockRole::Block)
//!   ([`BlockInParagraph`](ContractViolationKind::BlockInParagraph)).
//! - **Content laid out as blocks.** A [content region](super) laid out as
//!   blocks contains only paragraphs, nodes of block role `Block`, and comments
//!   ([`InlineInBlocksRegion`](ContractViolationKind::InlineInBlocksRegion)). A
//!   displayed item, which is a node of block role
//!   [`Displayed`](BlockRole::Displayed) such as `\[…\]`, is inline content:
//!   it is placed inside a paragraph.
//! - **Content laid out inline.** A content region laid out inline contains no
//!   paragraph
//!   ([`ParagraphInInlineContainer`](ContractViolationKind::ParagraphInInlineContainer)).
//! - **Decorators.** A decorator of placement [`Leads`](Placement::Leads) is
//!   preceded in its paragraph only by comments
//!   ([`LeadsNotFirst`](ContractViolationKind::LeadsNotFirst)). A decorator of
//!   placement [`Trails`](Placement::Trails) is followed in its paragraph only
//!   by comments ([`TrailsNotLast`](ContractViolationKind::TrailsNotLast)).
//! - **Text.** [Resolved text](self#resolved-text) contains no tab, carriage
//!   return, line feed or two consecutive spaces
//!   ([`WhitespaceNotCollapsed`](ContractViolationKind::WhitespaceNotCollapsed)).
//!   A paragraph does not begin or end with whitespace
//!   ([`ParagraphEdgeNotTrimmed`](ContractViolationKind::ParagraphEdgeNotTrimmed)),
//!   and no whitespace is placed directly before or after a displayed item in a
//!   content region that the block-structure pass lays out
//!   ([`WhitespaceBesideDisplayed`](ContractViolationKind::WhitespaceBesideDisplayed)).
//!   In these two rules, whitespace is the whitespace of resolved text and the
//!   nodes of elements that have the
//!   [`Whitespace`](crate::model::aspects::Whitespace) aspect, such as `~`.
//! - **Source maps.** A source map
//!   ([`TextSourceMap`](crate::lang::TextSourceMap)) is attached only to a text
//!   node ([`SourceMapOnNonText`](ContractViolationKind::SourceMapOnNonText)),
//!   and its pieces cover exactly the text of the node
//!   ([`SourceMapDoesNotTile`](ContractViolationKind::SourceMapDoesNotTile)).
//!
//! The typographic substitutions of text resolution, such as `--` to an en
//! dash, are not checked: the options with which they are enabled are not
//! stored in the tree.
//!
//! # The layout of content regions
//!
//! The rules on content laid out as blocks and on content laid out inline
//! depend on the layout of each content region. The checker determines this
//! layout as follows:
//!
//! - The children of a `{…}` group are laid out inline.
//! - The content of an argument is laid out as blocks when
//!   [`argument_holds_blocks`] returns `true`, and inline otherwise. The
//!   block-structure pass lays out arguments with the same function.
//! - The content of the body of an environment, or of another node slot, is
//!   laid out with the layout of its body declaration
//!   ([`BodyLayout`](crate::lang::mint::BodyLayout)). A *node slot* (techy's
//!   `ParsedSlot`) is a part of the content of a node outside its arguments.
//! - The layout of the root of the tree is not stored in the tree, and neither
//!   is the layout of a container node that a block-structure hook builds.
//!   Such a node is checked as laid out as blocks when one of its children is a
//!   paragraph, and as laid out inline otherwise.
//!
//! The content that a [block-structure hook](super::hook::BlockStructure) lays
//! out is checked in the same way: the layout of a body or an argument is
//! still determined from its declaration. Therefore, a container that a hook
//! builds to hold paragraphs and blocks in a body laid out as blocks must be a
//! node of an element of block role `Block`. In the same way, a hook must not
//! place a paragraph in an argument whose declared layout is inline.
//!
//! # Opaque regions
//!
//! The rules on paragraph-break markers and on content regions do not apply
//! inside an [opaque
//! region](crate::guide::concepts_overview#opaque-regions): the content of a
//! verbatim group or of an opaque wrapper, every node parsed in math mode, and
//! the entries of a key-value argument or of a comma-separated argument.
//! The block-structure pass copies these regions unchanged.
//!
//! Inside mathematics, an argument or a body that is parsed in text mode, such
//! as the argument of `\text{…}`, is not opaque, and all rules apply inside it.
//! Among the entries of a list, the content of the value of each key is not
//! opaque: it is laid out as the key declares, and is checked as the content of
//! an argument.
//! The content of a verbatim group or of an opaque wrapper is opaque in every
//! parsing mode.
//!
//! # Resolved text
//!
//! The rules on the characters of a text node apply to the text that the
//! block-structure pass resolves, and to no other text. The pass resolves the
//! text of the content regions that it lays out, and the checker finds these
//! regions with the functions that the pass uses. The place where a text node
//! stands decides, not only the mode in which the text was read:
//!
//! - The pass copies a formula unchanged, including the text that a template
//!   places directly in it. For instance, with a macro `\pair` defined for
//!   running text by the template `\(#1#2\)`, the two arguments of
//!   `\pair{x}{y}` are read in text mode. They stand in the formula as two
//!   neighboring text nodes, with the characters that the author wrote.
//! - The argument of a text command in a formula, such as `\text{…}`, is a
//!   content region that the pass lays out, so its text is resolved.
//! - The pass copies the entries of a key-value argument or of a comma-separated
//!   argument unchanged, except the content of the value of each key, which it
//!   lays out.
//! - Text read in math mode is copied unchanged wherever it stands.
//! - The source text that belongs to the syntax of a command, such as the
//!   whitespace before an argument or between two arguments, is not content. The
//!   pass copies it unchanged, and backends do not write it.
//!
//! The rule on the whitespace beside a displayed item applies in the same
//! content regions, to text and to whitespace nodes such as `~` alike. When a
//! template places a displayed item directly in a formula, the pass copies the
//! whitespace beside the item with the formula, and the checker accepts it.

use std::any::Any;
use std::fmt;

use techy::core::node::{
    CallableData, ChildRegion, NodeId, NodeRef, NodeTree, TreeViolation, validate_tree,
};
use techy::error::{Diagnostic, DiagnosticInfo};
use techy::latexlike::{Mode, ParagraphBreakSpec};

use crate::model::aspects::{BlockRole, Placement, block_role_of, is_whitespace_of};
use crate::model::element::{ElementSpec, element_of};
use crate::model::names::ElementName;
use crate::lang::ext::RestrictedInterior;
use crate::lang::flm::{Flm, FlmCallableType, FlmGroupType};
use crate::lang::mint::specs::element_of_spec;
use crate::lang::mint::{FALLBACK_PACKAGE_NAME, body_def_of, is_key_vals_value, resolve_element};
use crate::lang::origin::FlmDiagnostic;
use crate::lang::rewrites::userdefs::Expand;
use crate::lang::text::is_space_byte;

use super::predicates::{
    Opacity, Region, argument_holds_blocks, content_regions, is_content, is_opaque_group,
    is_paragraph, is_raw_chars, slot_layout, top_level_opacity,
};

/// A `ContractViolationKind` identifies the rule of the [tree contract](self)
/// that a [`ContractViolation`] breaks, and contains the values that describe
/// the violation, such as the name of the element concerned.
///
/// Each variant corresponds to one rule; the [module documentation](self)
/// lists the rules. [`as_str`](ContractViolationKind::as_str) returns the name
/// of the variant. Use this name, and not the [`Display`](fmt::Display) text,
/// to test which rule a violation breaks: the `Display` text is a message for
/// a person, and its wording can change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContractViolationKind {
    /// The tree fails techy's [`validate_tree`], which checks the rules that
    /// every techy node tree satisfies. A result that contains this violation
    /// contains no other violation, because no other rule is checked.
    Tree(TreeViolation),
    /// The element of a node is not the element that [`resolve_element`]
    /// returns for the node. This element depends on the kind of the node
    /// (text, comment, group of each group class, callable) and on the parsing
    /// state of the node. The two elements are compared as values: they can be
    /// two different elements with the same name.
    ElementMismatch {
        /// The name of the element that [`resolve_element`] returns for the
        /// node.
        expected: ElementName,
        /// The name of the element of the node.
        found: ElementName,
    },
    /// The specification of a callable node is not of one of FLM's
    /// specification types, which contain the element of the node
    /// ([`element_of_spec`]). The specifications of template placeholders, of
    /// paragraph-break markers and of the values of the keys of a key-value
    /// argument are accepted as well.
    ///
    /// The specifications that the parser resolves are always of these types.
    /// This violation is caused by a program that builds a node with a
    /// specification of its own.
    SpecNotMinted {
        /// The name of the callable, for instance `emph` for `\emph`.
        name: String,
    },
    /// The element of a node is the element of an undefined macro or of an
    /// undefined environment, but the node does not have the matching form.
    /// When no fallback declared in a feature applies, a macro or an
    /// environment without a declaration is parsed into a node with one of
    /// these two elements.
    ///
    /// Only a macro node may have the element
    /// [`flm.unknown.macro`](crate::lang::structural::UNKNOWN_MACRO). Only an
    /// environment node with an FLM environment specification
    /// ([`FlmEnvironment`](crate::lang::mint::FlmEnvironment)) may have the
    /// element
    /// [`flm.unknown.environment`](crate::lang::structural::UNKNOWN_ENVIRONMENT).
    UnknownCallableShape {
        /// The name of the element of the node.
        element: ElementName,
    },
    /// A macro node that is parsed with a fallback specification has arguments
    /// or children.
    ///
    /// A *fallback specification* is the specification that the parser uses for
    /// a macro without a declaration. You can declare a fallback for some
    /// parsing modes in a feature, with
    /// [`FallbackDef`](crate::lang::mint::FallbackDef). The language has a
    /// fallback of its own, and a node parsed with it has the element
    /// `flm.unknown.macro`. A macro that is parsed with a fallback specification
    /// takes no arguments, so its node has no arguments and no children.
    FallbackShape {
        /// The name of the macro, without the backslash.
        name: String,
    },
    /// A text node of a verbatim group was parsed with some markup rules
    /// enabled. The text of a verbatim group must be parsed with commands,
    /// comments, special character sequences and paragraph breaks disabled.
    ///
    /// In the parse of a template, the rules for placeholders remain enabled
    /// under the [`RestrictedInterior::Template`] policy, and text parsed with
    /// these rules is accepted. Only the text nodes that come from the source of
    /// the group are checked, because text from another source can be placed in
    /// the verbatim content of a template when a user definition is expanded.
    VerbatimInteriorRulesOn,
    /// A group of the opaque-wrapper class ([`FlmGroupType::OpaqueWrapper`])
    /// has delimiters that are not empty. An opaque wrapper is not written in
    /// the source: the parser places it around the content of an argument or a
    /// body. Its delimiters must therefore be empty.
    OpaqueWrapperDelimiters {
        /// The opening delimiter of the group.
        open: String,
        /// The closing delimiter of the group.
        close: String,
    },
    /// A template placeholder remains in the tree: a callable node of the
    /// placeholder type ([`FlmCallableType::Placeholder`]), or a node of the
    /// placeholder element. Every placeholder is replaced when the user
    /// definitions are expanded.
    PlaceholderSurvived,
    /// A use of a user definition remains in the tree. A use of a user
    /// definition is a node of an element that has the [`Expand`] aspect. When
    /// the user definitions are expanded, each use is replaced with the
    /// expanded content of its definition.
    ///
    /// When the alternative `flm.userdefs.kept` is chosen for a plan, the uses
    /// of the user definitions whose expansion policy is
    /// [`ExpandPolicy::PerPlan`](crate::lang::rewrites::userdefs::ExpandPolicy::PerPlan)
    /// are kept in the tree for the lowering rules. In such a plan, the check
    /// stage `flm.blocks.check-contract` does not report this violation.
    /// [`check_block_contract`] reports it in every tree.
    UseSiteSurvived {
        /// The name of the element of the node.
        element: ElementName,
    },
    /// A paragraph-break marker remains outside an opaque region. A
    /// paragraph-break marker is the node that the parser creates for a blank
    /// line. The block-structure pass removes every marker outside opaque
    /// regions.
    ParbreakSurvived,
    /// A paragraph has delimiters that are not empty. A paragraph is a group of
    /// the paragraph class ([`FlmGroupType::Paragraph`]) that the
    /// block-structure pass creates. A paragraph is not written in the source,
    /// so its delimiters must be empty.
    ParagraphDelimiters {
        /// The opening delimiter of the paragraph.
        open: String,
        /// The closing delimiter of the paragraph.
        close: String,
    },
    /// A paragraph contains nothing but comments and whitespace. Whitespace
    /// includes text that consists only of whitespace, and the nodes of
    /// elements that have the [`Whitespace`](crate::model::aspects::Whitespace)
    /// aspect, such as `~`.
    EmptyParagraph,
    /// A child of a paragraph has the block role [`Block`](BlockRole::Block).
    /// A paragraph has this block role too, so a paragraph inside a paragraph
    /// is reported as well.
    BlockInParagraph {
        /// The name of the element of the child.
        element: ElementName,
    },
    /// A [content region](super) laid out as blocks contains a node of the
    /// wrong kind. In a content region laid out as blocks, each node must be a
    /// paragraph, a node of block role [`Block`](BlockRole::Block), or a
    /// comment. Any other node, for instance a text node or a displayed item,
    /// must be placed inside a paragraph.
    ///
    /// The [module documentation](self#the-layout-of-content-regions) states
    /// which content regions are laid out as blocks.
    InlineInBlocksRegion {
        /// The name of the element of the node.
        element: ElementName,
    },
    /// A paragraph is placed in content laid out inline: among the children of
    /// a `{…}` group, or in the content of an argument or a body laid out
    /// inline.
    ParagraphInInlineContainer {
        /// The name of the element of the group, or of the callable node whose
        /// argument or body contains the paragraph.
        element: ElementName,
    },
    /// A decorator of placement [`Leads`](Placement::Leads) is preceded in its
    /// paragraph by a node that is not a comment. Such a decorator must be the
    /// first child of its paragraph, apart from comments.
    LeadsNotFirst {
        /// The name of the element of the decorator.
        element: ElementName,
    },
    /// A decorator of placement [`Trails`](Placement::Trails) is followed in
    /// its paragraph by a node that is not a comment. Such a decorator must be
    /// the last child of its paragraph, apart from comments.
    TrailsNotLast {
        /// The name of the element of the decorator.
        element: ElementName,
    },
    /// [Resolved text](self#resolved-text) contains a tab, a carriage return, a
    /// line feed, or two consecutive spaces. During text resolution, each run of
    /// whitespace is replaced with one space.
    WhitespaceNotCollapsed,
    /// A paragraph begins or ends with whitespace.
    ///
    /// The first child of the paragraph that is neither a comment nor a
    /// [`Leads`](Placement::Leads) decorator must not be [resolved
    /// text](self#resolved-text) that begins with whitespace. The last child
    /// that is neither a comment nor a [`Trails`](Placement::Trails) decorator
    /// must not be resolved text that ends with whitespace. Neither of these two
    /// children may be a node of an element that has the
    /// [`Whitespace`](crate::model::aspects::Whitespace) aspect, such as `~`.
    ParagraphEdgeNotTrimmed,
    /// Whitespace is placed directly before or after a displayed item, a node
    /// of block role [`Displayed`](BlockRole::Displayed), in a content region
    /// that the block-structure pass [lays out](self#resolved-text).
    ///
    /// On each side of the displayed item, the nearest node that is not a
    /// comment is checked. The node before the item must not be [resolved
    /// text](self#resolved-text) that ends with whitespace, and the node after
    /// the item must not be resolved text that begins with whitespace. Neither
    /// node may be a node of an element that has the
    /// [`Whitespace`](crate::model::aspects::Whitespace) aspect. The violation
    /// concerns the node that breaks this rule, not the displayed item.
    WhitespaceBesideDisplayed {
        /// The name of the element of the displayed item.
        element: ElementName,
    },
    /// The source map of a text node does not cover the text of the node
    /// exactly: the total length of its pieces differs from the length of the
    /// text. A source map ([`TextSourceMap`](crate::lang::TextSourceMap))
    /// stores the source range of each part of the text of a text node.
    SourceMapDoesNotTile {
        /// The total length of the pieces of the source map, in bytes.
        mapped: u32,
        /// The length of the text, in bytes.
        text_len: usize,
    },
    /// A source map is attached to a node that is not a text node.
    SourceMapOnNonText,
}

impl ContractViolationKind {
    /// Returns the name of the variant, for instance `"ElementMismatch"`. The
    /// name identifies the broken rule. The diagnostic [`ContractViolated`]
    /// contains it in its field `rule`.
    pub const fn as_str(&self) -> &'static str {
        match self {
            ContractViolationKind::Tree(_) => "Tree",
            ContractViolationKind::ElementMismatch { .. } => "ElementMismatch",
            ContractViolationKind::SpecNotMinted { .. } => "SpecNotMinted",
            ContractViolationKind::UnknownCallableShape { .. } => "UnknownCallableShape",
            ContractViolationKind::FallbackShape { .. } => "FallbackShape",
            ContractViolationKind::VerbatimInteriorRulesOn => "VerbatimInteriorRulesOn",
            ContractViolationKind::OpaqueWrapperDelimiters { .. } => "OpaqueWrapperDelimiters",
            ContractViolationKind::PlaceholderSurvived => "PlaceholderSurvived",
            ContractViolationKind::UseSiteSurvived { .. } => "UseSiteSurvived",
            ContractViolationKind::ParbreakSurvived => "ParbreakSurvived",
            ContractViolationKind::ParagraphDelimiters { .. } => "ParagraphDelimiters",
            ContractViolationKind::EmptyParagraph => "EmptyParagraph",
            ContractViolationKind::BlockInParagraph { .. } => "BlockInParagraph",
            ContractViolationKind::InlineInBlocksRegion { .. } => "InlineInBlocksRegion",
            ContractViolationKind::ParagraphInInlineContainer { .. } => {
                "ParagraphInInlineContainer"
            }
            ContractViolationKind::LeadsNotFirst { .. } => "LeadsNotFirst",
            ContractViolationKind::TrailsNotLast { .. } => "TrailsNotLast",
            ContractViolationKind::WhitespaceNotCollapsed => "WhitespaceNotCollapsed",
            ContractViolationKind::ParagraphEdgeNotTrimmed => "ParagraphEdgeNotTrimmed",
            ContractViolationKind::WhitespaceBesideDisplayed { .. } => "WhitespaceBesideDisplayed",
            ContractViolationKind::SourceMapDoesNotTile { .. } => "SourceMapDoesNotTile",
            ContractViolationKind::SourceMapOnNonText => "SourceMapOnNonText",
        }
    }
}

impl fmt::Display for ContractViolationKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ContractViolationKind::Tree(violation) => write!(f, "{violation}"),
            ContractViolationKind::ElementMismatch { expected, found } if expected == found => {
                write!(
                    f,
                    "Invalid element ‘{found}’: the element of this node must be \
                     another element named ‘{found}’"
                )
            }
            ContractViolationKind::ElementMismatch { expected, found } => {
                write!(
                    f,
                    "Invalid element ‘{found}’: the element of this node must be \
                     ‘{expected}’"
                )
            }
            ContractViolationKind::SpecNotMinted { name } => {
                write!(
                    f,
                    "Invalid specification for the command ‘{name}’: the \
                     specification must be of one of the FLM specification types"
                )
            }
            ContractViolationKind::UnknownCallableShape { element } => {
                write!(
                    f,
                    "Element ‘{element}’ on a node of the wrong kind \
                     (‘flm.unknown.macro’ requires a macro node, \
                     ‘flm.unknown.environment’ an environment node)"
                )
            }
            ContractViolationKind::FallbackShape { name } => {
                write!(
                    f,
                    "Unexpected arguments or children on the undeclared macro \
                     ‘\\{name}’"
                )
            }
            ContractViolationKind::VerbatimInteriorRulesOn => {
                write!(
                    f,
                    "Invalid parsing state for the text of a verbatim group: commands, comments, \
                     special character sequences and paragraph breaks must be disabled"
                )
            }
            ContractViolationKind::OpaqueWrapperDelimiters { open, close } => {
                write!(
                    f,
                    "Invalid delimiters ‘{open}’ and ‘{close}’ of an \
                     opaque wrapper: opaque wrappers must have empty delimiters"
                )
            }
            ContractViolationKind::PlaceholderSurvived => {
                write!(f, "Template placeholder left in the tree after expansion")
            }
            ContractViolationKind::UseSiteSurvived { element } => {
                write!(
                    f,
                    "Use of the user definition ‘{element}’ left in the tree after \
                     expansion"
                )
            }
            ContractViolationKind::ParbreakSurvived => {
                write!(
                    f,
                    "Paragraph-break marker left outside an opaque region after the \
                     block-structure pass"
                )
            }
            ContractViolationKind::ParagraphDelimiters { open, close } => {
                write!(
                    f,
                    "Invalid delimiters ‘{open}’ and ‘{close}’ of a \
                     paragraph: paragraphs must have empty delimiters"
                )
            }
            ContractViolationKind::EmptyParagraph => {
                write!(
                    f,
                    "Empty paragraph: a paragraph must contain something other than whitespace \
                     and comments"
                )
            }
            ContractViolationKind::BlockInParagraph { element } => {
                write!(
                    f,
                    "Block-level element ‘{element}’ may not be placed inside a \
                     paragraph"
                )
            }
            ContractViolationKind::InlineInBlocksRegion { element } => {
                write!(
                    f,
                    "Element ‘{element}’ may not be placed outside a paragraph in \
                     content laid out as blocks"
                )
            }
            ContractViolationKind::ParagraphInInlineContainer { element } => {
                write!(
                    f,
                    "Paragraphs may not be placed inside the inline content of \
                     ‘{element}’"
                )
            }
            ContractViolationKind::LeadsNotFirst { element } => {
                write!(
                    f,
                    "The decorator ‘{element}’ must come first in its paragraph"
                )
            }
            ContractViolationKind::TrailsNotLast { element } => {
                write!(
                    f,
                    "The decorator ‘{element}’ must come last in its paragraph"
                )
            }
            ContractViolationKind::WhitespaceNotCollapsed => {
                write!(
                    f,
                    "Tabs, line breaks and consecutive spaces may not remain in text after the \
                     block-structure pass"
                )
            }
            ContractViolationKind::ParagraphEdgeNotTrimmed => {
                write!(f, "Paragraphs may not begin or end with whitespace")
            }
            ContractViolationKind::WhitespaceBesideDisplayed { element } => {
                write!(
                    f,
                    "The displayed item ‘{element}’ must have no whitespace beside it"
                )
            }
            ContractViolationKind::SourceMapDoesNotTile { mapped, text_len } => {
                write!(
                    f,
                    "Invalid source map of a text node: the map covers {mapped} bytes and the \
                     text has {text_len} bytes"
                )
            }
            ContractViolationKind::SourceMapOnNonText => {
                write!(f, "Source maps may only be attached to text nodes")
            }
        }
    }
}

/// A `ContractViolation` is one violation of the [tree contract](self): the
/// node that it concerns and the rule that it breaks.
///
/// [`check_parse_contract`] and [`check_block_contract`] return the violations
/// that they find. [`diagnostic`](ContractViolation::diagnostic) returns the
/// diagnostic that reports a violation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractViolation {
    /// The node that the violation concerns, or `None` when the violation
    /// concerns no single node. Only a violation of techy's [`validate_tree`]
    /// ([`ContractViolationKind::Tree`]) can concern no node.
    pub node: Option<NodeId>,
    /// The broken rule, with the values that describe the violation.
    pub kind: ContractViolationKind,
}

impl ContractViolation {
    fn at(node: &NodeRef<'_, Flm>, kind: ContractViolationKind) -> ContractViolation {
        ContractViolation {
            node: Some(node.id()),
            kind,
        }
    }

    /// Returns the Error diagnostic [`ContractViolated`] that reports this
    /// violation.
    ///
    /// `tree` is the tree that was checked. The diagnostic is placed at the
    /// span of the node that the violation concerns, or at the span of the root
    /// of `tree` when the violation concerns no node.
    pub fn diagnostic(&self, tree: &NodeTree<Flm>) -> FlmDiagnostic {
        let span = self
            .node
            .and_then(|id| tree.get(id))
            .map_or_else(|| tree.root().span().clone(), |node| node.span().clone());
        let condition = ContractViolated::new(self.kind.as_str(), self.kind.to_string());
        Diagnostic::error(condition, span)
    }
}

impl fmt::Display for ContractViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.node {
            Some(node) => write!(f, "{} (node {})", self.kind, node.index()),
            None => write!(f, "{}", self.kind),
        }
    }
}

/// The error that is reported when a document tree breaks a rule of the
/// [tree contract](self) (`flm.blocks.contract-violated`).
///
/// A document cannot cause this error: it is caused by a faulty program, for
/// instance a rewrite stage or the [block-structure
/// hook](super::hook::BlockStructure) of an element.
///
/// Reported by the check stage `flm.blocks.check-contract` of the [`blocks`
/// feature](crate::stdlib::features::blocks), once for each violation, at the
/// position of the node that the violation concerns.
/// [`ContractViolation::diagnostic`] creates this diagnostic. The check stage
/// does not change the tree.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.blocks.contract-violated",
    message = "{detail} (tree contract rule ‘{rule}’)"
)]
pub struct ContractViolated {
    /// The name of the broken rule, as returned by
    /// [`ContractViolationKind::as_str`], for instance
    /// `ParagraphInInlineContainer`.
    pub rule: String,
    /// The description of the violation: the [`Display`](fmt::Display) text of
    /// the [`ContractViolationKind`].
    pub detail: String,
}

// --- per-node facts ---------------------------------------------------------------------

/// Where a node stands with respect to the content regions of its tree, that is,
/// what the block-structure pass does with the content that holds the node
/// ([`regions_of`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NodeRegion {
    /// The node stands in content that the pass lays out.
    LaidOut,
    /// The node stands in an opaque region of this kind, which the pass copies.
    Opaque(Opacity),
    /// The node stands in the source text around an argument or a body, such as
    /// the whitespace between two arguments, which is in no content region.
    AroundArgument,
}

/// Facts about each node of a tree, which are used by the checks of the
/// block-structure part. Each vector is indexed by the storage index of the
/// node.
///
/// [`regions_of`] computes `region` in a walk through the content regions.
/// [`Facts::of`] computes the other facts in one walk in storage order. These
/// facts of a node are derived from its content region and from the facts of its
/// parent. In a techy tree, each node is stored after its parent, so the facts of
/// the parent are known when the walk reaches the node.
struct Facts {
    /// Whether the node is inside an opaque region: under a verbatim group or
    /// an opaque wrapper, parsed in math mode, or among the entries of a
    /// key-value or comma-separated argument and outside the content of every
    /// value of that list.
    opaque: Vec<bool>,
    /// Whether the node is the content parent of an argument or a node slot of
    /// a callable, that is, the node whose children are the content of the
    /// argument or the slot (techy's `ChildRegion::content_parent`). The
    /// children of such a node are checked with the layout of the argument or
    /// the slot ([`check_callable_regions`]), not as the children of a group or
    /// of a container.
    content_parent: Vec<bool>,
    /// Where the node stands with respect to the content regions
    /// ([`regions_of`]).
    region: Vec<NodeRegion>,
}

impl Facts {
    fn of(tree: &NodeTree<Flm>) -> Facts {
        let count = tree.node_count();
        let mut facts = Facts {
            opaque: vec![false; count],
            content_parent: vec![false; count],
            region: regions_of(tree),
        };
        // Some ancestor is a group opaque in any mode (a verbatim group, an
        // opaque wrapper), per node: what `opaque` is derived from.
        let mut under_opaque_group = vec![false; count];
        // The node is among the entries of a list and outside the content of
        // every value of that list.
        let mut in_list = vec![false; count];
        for node in tree.iter_storage_order() {
            let i = node.id().index();
            let math_mode = node.parsing_state().mode() == Mode::Math;
            if let Some(parent) = node.parent() {
                let p = parent.id().index();
                under_opaque_group[i] = under_opaque_group[p] || is_opaque_group(&parent);
                in_list[i] = match facts.region[i] {
                    NodeRegion::LaidOut => false,
                    NodeRegion::Opaque(opacity) => opacity == Opacity::KeyVals,
                    // Source text around an argument is where its parent is.
                    NodeRegion::AroundArgument => in_list[p],
                };
            }
            // The content of a verbatim group or of an opaque wrapper is
            // opaque whatever its parsing mode: a verbatim region changes no
            // mode as it is read, and an opaque wrapper keeps everything under
            // it as written, a formula's text command included. Everywhere
            // else the node's own mode decides: math mode is opaque, and text
            // mode is content — which is what a text command's argument inside
            // mathematics is.
            facts.opaque[i] = under_opaque_group[i] || math_mode || in_list[i];
            if let Some(callable) = node.callable() {
                for region in regions(callable) {
                    let parent = region.content_parent().index();
                    if let Some(flag) = facts.content_parent.get_mut(parent) {
                        *flag = true;
                    }
                }
            }
        }
        facts
    }

    fn index(node: &NodeRef<'_, Flm>) -> usize {
        node.id().index()
    }

    fn opaque(&self, node: &NodeRef<'_, Flm>) -> bool {
        self.opaque[Facts::index(node)]
    }

    fn is_content_parent(&self, node: &NodeRef<'_, Flm>) -> bool {
        self.content_parent[Facts::index(node)]
    }

    /// Returns whether `node` stands in a content region that the
    /// block-structure pass lays out.
    fn is_laid_out(&self, node: &NodeRef<'_, Flm>) -> bool {
        self.region[Facts::index(node)] == NodeRegion::LaidOut
    }

    /// Returns whether `node` is a text node that the block-structure pass
    /// resolves (see [the module documentation](self#resolved-text)): text of a
    /// content region that the pass lays out, other than [raw
    /// text](is_raw_chars).
    fn is_resolved(&self, node: &NodeRef<'_, Flm>) -> bool {
        node.is_chars() && self.is_laid_out(node) && !is_raw_chars(node)
    }
}

/// Returns, for each node of `tree`, by its storage index, where it stands with
/// respect to the content regions of the tree (see [the module
/// documentation](self#resolved-text)).
///
/// The walk goes from the root through the content regions of each node, as the
/// pass does, and with the same function ([`content_regions`]). It does not
/// reach the source text around an argument or a body: the answer for these
/// nodes is [`NodeRegion::AroundArgument`].
fn regions_of(tree: &NodeTree<Flm>) -> Vec<NodeRegion> {
    let mut regions = vec![NodeRegion::AroundArgument; tree.node_count()];
    // The pass lays out the children of a root that is a container, and any
    // other root as a run of one node.
    let root = tree.root();
    let opacity = if root.is_list() { None } else { top_level_opacity(&[root]) };
    let mut reached = vec![(root, opacity)];
    while let Some((node, opacity)) = reached.pop() {
        regions[Facts::index(&node)] = opacity.map_or(NodeRegion::LaidOut, NodeRegion::Opaque);
        for (run, opacity) in content_regions(&node, opacity) {
            reached.extend(run.into_iter().map(|node| (node, opacity)));
        }
    }
    regions
}

// --- the parse-level part ---------------------------------------------------------------

/// Checks `tree` against the parse part of the [tree contract](self), and
/// returns every violation found.
///
/// The parse part contains the rules that every tree satisfies after parsing
/// and after each rewrite; the [module documentation](self#the-parse-part)
/// lists them. The result is empty when `tree` satisfies all of these rules.
/// When `tree` fails techy's [`validate_tree`], the result contains only this
/// violation, and no other rule is checked.
///
/// To check a tree after the block-structure pass, call
/// [`check_block_contract`] as well.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
/// use flm_core::model::doc::FragmentLayout;
/// use flm_core::lang::rewrites::blocks::check_parse_contract;
/// use flm_core::lang::{
///     build_language, parse_fragment, FlmSource, LangInputs, ParseOptions,
/// };
///
/// let lang = build_language(LangInputs::new());
/// let source = Arc::new(FlmSource::new("a {b} \\emph{c}\n\nd"));
/// let fragment = parse_fragment(
///     &lang, source, FragmentLayout::default(), &ParseOptions::default(),
/// ).expect("the input is shallow enough to parse");
///
/// assert!(check_parse_contract(fragment.tree()).is_empty());
/// ```
pub fn check_parse_contract(tree: &NodeTree<Flm>) -> Vec<ContractViolation> {
    let mut out = Vec::new();
    if let Err(violation) = validate_tree(tree) {
        out.push(ContractViolation {
            node: violation.node,
            kind: ContractViolationKind::Tree(violation),
        });
        return out;
    }
    for node in tree.iter_storage_order() {
        let ext = node.parsing_state().ext();
        let element = element_of(&node);

        // A spec that is none of the flm-minted types carries no element at all;
        // `SpecNotMinted` below is that node's report, so no comparison is made.
        if let Ok(expected) = resolve_element(node.kind(), ext) {
            if !ElementSpec::same_value(&expected, element) {
                let kind = ContractViolationKind::ElementMismatch {
                    expected: expected.name.clone(),
                    found: element.name.clone(),
                };
                out.push(ContractViolation::at(&node, kind));
            }
        }

        if let Some(spec) = node.spec() {
            let minted = node.callable_type() == Some(FlmCallableType::Placeholder)
                || element_of_spec(&**spec).is_some()
                || (&**spec as &dyn Any)
                    .downcast_ref::<ParagraphBreakSpec>()
                    .is_some()
                || is_key_vals_value(&node);
            if !minted {
                let name = node.name().unwrap_or_default().to_string();
                out.push(ContractViolation::at(
                    &node,
                    ContractViolationKind::SpecNotMinted { name },
                ));
            }
            let from_fallback = spec
                .provenance()
                .and_then(|provenance| provenance.provider())
                .is_some_and(|provider| provider.name() == FALLBACK_PACKAGE_NAME);
            if from_fallback && node.callable_type() == Some(FlmCallableType::Macro) {
                let has_arguments = node
                    .arguments()
                    .is_some_and(|arguments| !arguments.is_empty());
                if has_arguments || node.child_count() > 0 {
                    let name = node.name().unwrap_or_default().to_string();
                    out.push(ContractViolation::at(
                        &node,
                        ContractViolationKind::FallbackShape { name },
                    ));
                }
            }
        }

        if ElementSpec::same_value(element, &ext.structural.unknown_macro)
            && node.callable_type() != Some(FlmCallableType::Macro)
        {
            out.push(ContractViolation::at(
                &node,
                ContractViolationKind::UnknownCallableShape {
                    element: element.name.clone(),
                },
            ));
        }
        if ElementSpec::same_value(element, &ext.structural.unknown_environment) {
            let recovery = node.callable_type() == Some(FlmCallableType::Environment)
                && body_def_of(&node).is_some();
            if !recovery {
                out.push(ContractViolation::at(
                    &node,
                    ContractViolationKind::UnknownCallableShape {
                        element: element.name.clone(),
                    },
                ));
            }
        }

        if node.group_type() == Some(FlmGroupType::Verbatim) {
            for child in node.children().iter() {
                let own = child.is_chars() && child.span().same_source(node.span());
                if own && !interior_rules_off(&child) {
                    out.push(ContractViolation::at(
                        &child,
                        ContractViolationKind::VerbatimInteriorRulesOn,
                    ));
                }
            }
        }

        if node.group_type() == Some(FlmGroupType::OpaqueWrapper) {
            if let Some((open, close)) = node.group_delimiters() {
                if !open.is_empty() || !close.is_empty() {
                    let kind = ContractViolationKind::OpaqueWrapperDelimiters {
                        open: open.to_string(),
                        close: close.to_string(),
                    };
                    out.push(ContractViolation::at(&node, kind));
                }
            }
        }
    }
    out
}

/// Returns whether `node` was parsed with the markup rules of verbatim content
/// disabled.
///
/// Comments and paragraph breaks must be disabled. Commands and special
/// character sequences must be disabled as well, except in the parse of a
/// template. In the parse of a template, the field `restricted_interior` of
/// the parsing state is [`Template`](RestrictedInterior::Template). The fields
/// of its [`TemplateInteriorRules`](crate::lang::ext::TemplateInteriorRules)
/// determine which rules remain enabled: commands when the list `commands` is
/// not empty, and special character sequences when `specials` is `true`. The text nodes of
/// a verbatim group in a template are parsed in this state. When the template
/// is expanded, the copies of the group in the document contain these text
/// nodes with their parsing state.
fn interior_rules_off(node: &NodeRef<'_, Flm>) -> bool {
    let state = node.parsing_state();
    let rules = state.rules();
    let (commands_listed, specials_listed) = match &state.ext().restricted_interior {
        RestrictedInterior::Template(template) => (!template.commands.is_empty(), template.specials),
        RestrictedInterior::Document => (false, false),
    };
    !rules.comments.enabled
        && !rules.paragraphs.enabled
        && (commands_listed || !rules.commands.enabled)
        && (specials_listed || !rules.specials.enabled)
}

/// Returns the regions of the arguments and the node slots of `callable`, in
/// the order in which they are stored in `callable`: the arguments first, then
/// the node slots. An argument that is not written in the source has no region and
/// is skipped.
fn regions(callable: &CallableData<Flm>) -> impl Iterator<Item = &ChildRegion> {
    callable
        .arguments
        .iter()
        .filter_map(|argument| argument.region.as_ref())
        .chain(callable.slots.iter().map(|slot| &slot.region))
}

// --- the block-structure part -----------------------------------------------------------

/// Checks `tree` against the block-structure part of the [tree
/// contract](self), and returns every violation found.
///
/// The block-structure part contains the rules that a tree satisfies after the
/// [block-structure pass](super::structure); the [module
/// documentation](self#the-block-structure-part) lists them. This function
/// checks only these rules, and assumes that `tree` satisfies the parse part.
/// Call [`check_parse_contract`] to check the parse part.
///
/// The result is empty when `tree` satisfies all of these rules. When `tree`
/// fails techy's [`validate_tree`], the result contains only this violation,
/// and no other rule is checked. A remaining use of a user definition is
/// reported in every tree
/// ([`UseSiteSurvived`](ContractViolationKind::UseSiteSurvived)), also in a
/// tree in which these uses are kept for the lowering rules.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
/// use flm_core::model::doc::FragmentLayout;
/// use flm_core::lang::rewrites::blocks::{check_block_contract, structure, BlocksConfig};
/// use flm_core::lang::{
///     build_language, parse_fragment, FlmDiagnostics, FlmSource, LangInputs, ParseOptions,
/// };
///
/// let lang = build_language(LangInputs::new());
/// let source = Arc::new(FlmSource::new("One paragraph.\n\nAnother one."));
/// let fragment = parse_fragment(
///     &lang, source, FragmentLayout::Blocks, &ParseOptions::default(),
/// ).expect("the input is shallow enough to parse");
///
/// let mut diags = FlmDiagnostics::new();
/// let tree = structure(
///     fragment.tree(), FragmentLayout::Blocks, &BlocksConfig::new(), &mut diags,
/// ).expect("the input is shallow enough to structure");
///
/// // The tree that the pass returns satisfies the block-structure part.
/// assert!(check_block_contract(&tree).is_empty());
/// ```
pub fn check_block_contract(tree: &NodeTree<Flm>) -> Vec<ContractViolation> {
    let mut out = Vec::new();
    if let Err(violation) = validate_tree(tree) {
        out.push(ContractViolation {
            node: violation.node,
            kind: ContractViolationKind::Tree(violation),
        });
        return out;
    }
    let facts = Facts::of(tree);
    for node in tree.iter_storage_order() {
        let ext = node.parsing_state().ext();
        let element = element_of(&node);

        // Expansion is complete: no placeholder, and no use site of an element
        // carrying the `Expand` aspect.
        if node.callable_type() == Some(FlmCallableType::Placeholder)
            || ElementSpec::same_value(element, &ext.structural.placeholder)
        {
            out.push(ContractViolation::at(
                &node,
                ContractViolationKind::PlaceholderSurvived,
            ));
        }
        if element.has_aspect::<dyn Expand>() {
            out.push(ContractViolation::at(
                &node,
                ContractViolationKind::UseSiteSurvived { element: element.name.clone() },
            ));
        }
        // Paragraphs and regions: markers appear nowhere outside opaque regions.
        if !facts.opaque(&node) && ElementSpec::same_value(element, &ext.structural.parbreak) {
            out.push(ContractViolation::at(
                &node,
                ContractViolationKind::ParbreakSurvived,
            ));
        }
        // Paragraphs, their containers, decorator placement, edge trimming.
        if node.is_callable() {
            check_callable_regions(&node, &facts, &mut out);
        } else if node.group_type() == Some(FlmGroupType::Paragraph) {
            check_paragraph(&node, &facts, &mut out);
        } else if node.group_type() == Some(FlmGroupType::Content) {
            if !facts.is_content_parent(&node) {
                check_inline_container(&node, element, &facts, &mut out);
            }
        } else if node.is_list() && !facts.is_content_parent(&node) {
            check_list(&node, &facts, &mut out);
        }
        // Text is final.
        if facts.is_resolved(&node) {
            let text = node.chars().unwrap_or("");
            let raw = text
                .bytes()
                .any(|byte| matches!(byte, b'\t' | b'\r' | b'\n'))
                || text.contains("  ");
            if raw {
                out.push(ContractViolation::at(
                    &node,
                    ContractViolationKind::WhitespaceNotCollapsed,
                ));
            }
        }
        // Provenance.
        if let Some(map) = node.ext().source_map.as_ref() {
            match node.chars() {
                None => out.push(ContractViolation::at(
                    &node,
                    ContractViolationKind::SourceMapOnNonText,
                )),
                Some(text) if map.total_len() as usize != text.len() => {
                    let kind = ContractViolationKind::SourceMapDoesNotTile {
                        mapped: map.total_len(),
                        text_len: text.len(),
                    };
                    out.push(ContractViolation::at(&node, kind));
                }
                Some(_) => {}
            }
        }
    }
    out
}

/// Checks one paragraph and adds each violation to `out`: its delimiters, its
/// content, the block role of each child, the position of its decorators, the
/// whitespace beside its displayed items, and the whitespace at its edges.
fn check_paragraph(
    paragraph: &NodeRef<'_, Flm>,
    facts: &Facts,
    out: &mut Vec<ContractViolation>,
) {
    if let Some((open, close)) = paragraph.group_delimiters() {
        if !open.is_empty() || !close.is_empty() {
            let kind = ContractViolationKind::ParagraphDelimiters {
                open: open.to_string(),
                close: close.to_string(),
            };
            out.push(ContractViolation::at(paragraph, kind));
        }
    }
    let children: Vec<NodeRef<'_, Flm>> = paragraph.children().iter().collect();
    if !children.iter().any(is_content) {
        out.push(ContractViolation::at(
            paragraph,
            ContractViolationKind::EmptyParagraph,
        ));
    }
    for (index, child) in children.iter().enumerate() {
        match block_role_of(child) {
            BlockRole::Block => {
                let kind = ContractViolationKind::BlockInParagraph {
                    element: element_of(child).name.clone(),
                };
                out.push(ContractViolation::at(child, kind));
            }
            BlockRole::BlockDecorator(Placement::Leads) => {
                if children[..index].iter().any(|before| !before.is_comment()) {
                    let kind = ContractViolationKind::LeadsNotFirst {
                        element: element_of(child).name.clone(),
                    };
                    out.push(ContractViolation::at(child, kind));
                }
            }
            BlockRole::BlockDecorator(Placement::Trails) => {
                if children[index + 1..]
                    .iter()
                    .any(|after| !after.is_comment())
                {
                    let kind = ContractViolationKind::TrailsNotLast {
                        element: element_of(child).name.clone(),
                    };
                    out.push(ContractViolation::at(child, kind));
                }
            }
            BlockRole::Displayed => check_beside_displayed(&children, index, facts, out),
            BlockRole::BlockDecorator(Placement::Free) | BlockRole::Inline(_) => {}
        }
    }
    let leads = |node: &NodeRef<'_, Flm>| {
        node.is_comment()
            || matches!(
                block_role_of(node),
                BlockRole::BlockDecorator(Placement::Leads)
            )
    };
    let trails = |node: &NodeRef<'_, Flm>| {
        node.is_comment()
            || matches!(
                block_role_of(node),
                BlockRole::BlockDecorator(Placement::Trails)
            )
    };
    // A whitespace node at an edge is edge whitespace too: the pass removes it
    // with the whitespace-only text there.
    if let Some(head) = children.iter().find(|child| !leads(child)) {
        if whitespace_at(head, Edge::Start, facts) {
            out.push(ContractViolation::at(
                head,
                ContractViolationKind::ParagraphEdgeNotTrimmed,
            ));
        }
    }
    if let Some(tail) = children.iter().rev().find(|child| !trails(child)) {
        if whitespace_at(tail, Edge::End, facts) {
            out.push(ContractViolation::at(
                tail,
                ContractViolationKind::ParagraphEdgeNotTrimmed,
            ));
        }
    }
}

/// Checks the content of each argument and each node slot of the callable node
/// `node` against the layout of the argument or the slot, and adds each
/// violation to `out`.
///
/// The content of an argument is checked as laid out as blocks when
/// [`argument_holds_blocks`] returns `true`, and as laid out inline otherwise.
/// The content of a node slot is checked with the layout that [`slot_layout`]
/// returns; the content of an opaque slot, such as a verbatim body, is not
/// checked. In [`check_region`], the rules on paragraphs and blocks skip the
/// nodes inside an opaque region.
fn check_callable_regions(
    node: &NodeRef<'_, Flm>,
    facts: &Facts,
    out: &mut Vec<ContractViolation>,
) {
    let Some(callable) = node.callable() else {
        return;
    };
    for i in 0..callable.arguments.len() {
        let Some(content) = node.argument_content_nodes(i) else {
            continue;
        };
        let layout = if argument_holds_blocks(node, i) { Region::Blocks } else { Region::Inline };
        check_region(node, content.iter(), layout, facts, out);
    }
    for i in 0..callable.slots.len() {
        let Some(content) = node.slot_content_nodes(i) else {
            continue;
        };
        check_region(node, content.iter(), slot_layout(node, i), facts, out);
    }
}

/// Checks the nodes `content` of one argument or node slot of the callable node
/// `node` against `layout`, and adds each violation to `out`.
///
/// - [`Region::Blocks`]: each node must be a paragraph, a node of block role
///   `Block`, or a comment.
/// - [`Region::Inline`]: no node may be a paragraph, and no whitespace may be
///   placed beside a displayed item. A paragraph is reported with the element
///   of `node`.
/// - [`Region::Raw`]: the content is opaque, and nothing is checked.
///
/// The rules on paragraphs and blocks skip the nodes inside an opaque region.
/// [`check_beside_displayed`] decides where the rule on whitespace applies.
fn check_region<'t>(
    node: &NodeRef<'t, Flm>,
    content: impl Iterator<Item = NodeRef<'t, Flm>>,
    layout: Region,
    facts: &Facts,
    out: &mut Vec<ContractViolation>,
) {
    let content: Vec<NodeRef<'t, Flm>> = content.collect();
    for (index, child) in content.iter().enumerate() {
        match layout {
            Region::Inline if is_displayed(child) => {
                check_beside_displayed(&content, index, facts, out);
            }
            _ if facts.opaque(child) => {}
            Region::Blocks if !is_block_child(child) => {
                let kind = ContractViolationKind::InlineInBlocksRegion {
                    element: element_of(child).name.clone(),
                };
                out.push(ContractViolation::at(child, kind));
            }
            Region::Inline if is_paragraph(child) => {
                let kind = ContractViolationKind::ParagraphInInlineContainer {
                    element: element_of(node).name.clone(),
                };
                out.push(ContractViolation::at(child, kind));
            }
            Region::Blocks | Region::Inline | Region::Raw(_) => {}
        }
    }
}

/// Checks the children of the `{…}` group `group`, whose content is always laid
/// out inline, and adds each violation to `out`. No child may be a paragraph,
/// and no whitespace may be placed beside a displayed item. `element` is the
/// element of `group`.
///
/// [`check_block_contract`] does not call this function for a group that is
/// the content parent of an argument: [`check_callable_regions`] checks the
/// children of such a group.
fn check_inline_container(
    group: &NodeRef<'_, Flm>,
    element: &ElementSpec,
    facts: &Facts,
    out: &mut Vec<ContractViolation>,
) {
    let children: Vec<NodeRef<'_, Flm>> = group.children().iter().collect();
    for (index, child) in children.iter().enumerate() {
        if is_paragraph(child) {
            let kind = ContractViolationKind::ParagraphInInlineContainer {
                element: element.name.clone(),
            };
            out.push(ContractViolation::at(child, kind));
        } else if is_displayed(child) {
            check_beside_displayed(&children, index, facts, out);
        }
    }
}

/// Checks the children of the container node `list`, whose layout is not
/// stored in the tree, and adds each violation to `out`. Such a container is
/// the root of the tree, or a container that a block-structure hook builds.
///
/// When a child of `list` is a paragraph, `list` is checked as laid out as
/// blocks: each child must be a paragraph, a node of block role `Block`, or a
/// comment. Otherwise, no whitespace may be placed beside a displayed item
/// among the children.
///
/// [`check_block_contract`] does not call this function for a container that
/// is the content parent of an argument or a node slot:
/// [`check_callable_regions`] checks the children of such a container.
fn check_list(list: &NodeRef<'_, Flm>, facts: &Facts, out: &mut Vec<ContractViolation>) {
    let children: Vec<NodeRef<'_, Flm>> = list.children().iter().collect();
    let blocks = children.iter().any(is_paragraph);
    for (index, child) in children.iter().enumerate() {
        if blocks && !is_block_child(child) {
            let kind = ContractViolationKind::InlineInBlocksRegion {
                element: element_of(child).name.clone(),
            };
            out.push(ContractViolation::at(child, kind));
        } else if !blocks && is_displayed(child) {
            check_beside_displayed(&children, index, facts, out);
        }
    }
}

/// Checks the whitespace beside the displayed item `run[index]`, a node of
/// block role [`Displayed`](BlockRole::Displayed) among the sibling nodes
/// `run`, and adds each violation to `out`.
///
/// On each side of the item, the nearest node that is not a comment is
/// checked. This neighbor must not be resolved text with whitespace on the side
/// of the item, and must not be a node of an element that has the
/// [`Whitespace`](crate::model::aspects::Whitespace) aspect. A violation is
/// reported at the neighbor. A neighbor in a content region that the
/// block-structure pass does not lay out is not checked: the pass removes no
/// whitespace there.
fn check_beside_displayed(
    run: &[NodeRef<'_, Flm>],
    index: usize,
    facts: &Facts,
    out: &mut Vec<ContractViolation>,
) {
    let before = run[..index]
        .iter()
        .rev()
        .find(|node| !node.is_comment())
        .filter(|node| whitespace_at(node, Edge::End, facts));
    let after = run[index + 1..]
        .iter()
        .find(|node| !node.is_comment())
        .filter(|node| whitespace_at(node, Edge::Start, facts));
    for neighbor in before.into_iter().chain(after) {
        if facts.is_laid_out(neighbor) {
            let kind = ContractViolationKind::WhitespaceBesideDisplayed {
                element: element_of(&run[index]).name.clone(),
            };
            out.push(ContractViolation::at(neighbor, kind));
        }
    }
}

/// One edge of a node.
#[derive(Clone, Copy)]
enum Edge {
    Start,
    End,
}

/// Returns whether `node` has whitespace at its edge `edge`: whether it is
/// resolved text whose first or last character is whitespace, or a node of an
/// element that has the [`Whitespace`](crate::model::aspects::Whitespace)
/// aspect.
fn whitespace_at(node: &NodeRef<'_, Flm>, edge: Edge, facts: &Facts) -> bool {
    is_whitespace_of(node)
        || node.chars().filter(|_| facts.is_resolved(node)).is_some_and(|text| {
            let byte = match edge {
                Edge::Start => text.bytes().next(),
                Edge::End => text.bytes().next_back(),
            };
            byte.is_some_and(is_space_byte)
        })
}

/// Whether a node is a displayed item: a node of block role
/// [`Displayed`](BlockRole::Displayed).
fn is_displayed(node: &NodeRef<'_, Flm>) -> bool {
    block_role_of(node) == BlockRole::Displayed
}

/// Returns whether `node` may be placed in a content region laid out as
/// blocks: a paragraph, a node of block role `Block`, or a comment.
fn is_block_child(node: &NodeRef<'_, Flm>) -> bool {
    is_paragraph(node) || node.is_comment() || matches!(block_role_of(node), BlockRole::Block)
}
