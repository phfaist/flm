//! The value node: the node that stands for a value of the metadata in the content of a
//! piece of the setting `pieces`, and by which a command receives a list or a map.
//!
//! A placeholder `#{path}` in the content of such a piece
//! ([`template_pieces`](super::template_pieces)) is replaced by the value at the path. The
//! declared field decides in which form: where its schema admits a list or a map at the path,
//! the placeholder is replaced by one node of the synthesized element [`VALUE`]
//! (`flm.metadata.value`), whatever the document writes there. The node holds no content; its
//! payload [`ValueRef`] holds the path of the value. A list or a map at a path whose schema
//! states no type is replaced by such a node too.
//!
//! One place takes no value node: an argument that is itself a list. A placeholder that stands
//! alone as an entry of such an argument (`\ref{#{keywords}}`) is replaced by the
//! [entries](mod@crate::lang::rewrites::userdefs::instantiate#entries-of-a-list) that the value
//! gives, for a single text as for a list or a map.
//!
//! For instance, the field `author` admits one author or a list of authors, and an author is
//! a text or a map. The placeholder `#{author}` is therefore always replaced by a value node,
//! for `author: Ada Lovelace` as for a list, and a command that reads it has one case to
//! handle. The placeholders `#{title}` and `#{author.0.name}`, whose schemas admit a text
//! alone, are replaced by the text.
//!
//! # A command that reads a value node
//!
//! A command written in Rust or in an extension is given the value by writing the
//! placeholder in its argument: `\mycommand{#{catalog}}`. Its lowering rule declares a read
//! of the table of parsed texts [`PARSED`] ([`LoweringDecl::reads`]), takes the content of
//! the argument, finds the node that carries a [`ValueRef`] ([`ValueRef::of`]), and reads
//! the value and the parsed texts below its path from the table. The rule does not lower the
//! argument. The command `\authorbylines` is such a command ([`bylines`](super::bylines)).
//!
//! The declared field decides whether the value node is a block, by the rule of the command
//! `\metadata` ([`show`](super::show#inline-content-or-a-block)), whatever the document writes
//! at the path. Where the field lays out a text at the path as blocks, the node is a block,
//! for a list or a map too, and an argument that takes inline content only reports it as any
//! block, for every document. A command for such a field declares its argument with the layout
//! [`InlineOrBlocks`](crate::lang::mint::ArgLayout::InlineOrBlocks). Everywhere else the node
//! is inline content, and an argument whose content is laid out as blocks holds it inside a
//! paragraph: with the layout `InlineOrBlocks`, a blank line in the braces is enough. The rule
//! of the command therefore looks for the node in the content of each paragraph of the argument
//! too.
//!
//! A command that reads an argument as characters treats the node as it treats any command
//! in that argument: `\url` reports an invalid address. This holds for a text too, where the
//! field admits a list or a map at the path: for a field `homepage` declared as a text or a list
//! of texts, `\url{#{homepage}}` reports an invalid address for every document. Such a command
//! needs a field of one form: a text alone, or a list of texts alone with the path of an item
//! (`#{homepage.0}`). For a field that admits both, the path of an item leads to nothing where
//! the document writes a single text: the placeholder shows nothing, and nothing is reported.
//!
//! # A value node that no command reads
//!
//! The element's lowering rule ([`ValueRule`]) serves a node that is lowered as content. It
//! shows a text, a number or a truth value as the command `\metadata` shows it
//! ([`show`](super::show)): the piece `#{author}` shows the name for `author: Ada Lovelace`. A
//! text that could not be parsed, which the stage [`PARSE`](super::PARSE) reports, shows
//! nothing.
//!
//! For a list or a map, such as the value of the piece `#{keywords}` for a list, the rule
//! reports the Error [`UnsupportedValue`], and the node shows nothing. The Error is reported
//! once for each such node, at the first placeholder of the path in the piece's content: every
//! placeholder written as one path is replaced by a node that has the position of the first.
//! For `\mycommand{#{catalog}} #{catalog}`, the Error for the second placeholder stands at the
//! first. A placeholder that refers to an item through the variable of a loop
//! (`\Foreach{a}{#{author}}{#{a}}`) is replaced by a node of the path of the item (`author.1`)
//! that has the position of the placeholder itself, in the copy of the body for this item.
//! A placeholder in the body of a loop that writes the full path of a value (`#{catalog}` in
//! `\Foreach{a}{#{author}}{#{a}: #{catalog}}`) gives one node in each copy of the body: the
//! Error is reported once for each item, each time at the first placeholder of the path.
//! A value node is content for the flag `skip_blank` of the loop: an item that is an empty
//! list or map, or an empty text at a path where the field admits a list or a map, is kept,
//! and the body `\notblank{#{a}}{#{a}}{}` leaves it out.
//!
//! A list or a map that no command reads is meant to be reported wherever its node stands, a
//! formula included, and a text to be shown there. In a formula this is not implemented yet:
//! the math features write the nodes of a formula back as their source and lower only the
//! text commands, so the element's rule does not run for a value node that stands directly in
//! a formula. The formula then holds an environment call under the element's name, which no
//! typesetter defines, and nothing is reported: `\(#{keywords}\)` gives
//! `\(\begin{flm.metadata.value}\end{flm.metadata.value}\)`.
//!
//! No document holds a value node: the element has no syntax, and the placeholder of a user
//! definition is replaced by the content of its argument.

use std::fmt;
use std::sync::Arc;

use techy::core::node::NodeRef;
use techy::error::Diagnostic;
use techy::serialize::SerialValue;

use crate::core::lowering::{
    DefaultMark, Lower, LowerCx, LowerError, Lowerer, Lowering, LoweringDecl, LoweringRule,
};
use crate::core::registry::{BuildError, FeatureBuilder};
use crate::lang::mint::{ElementDef, SyntaxDef};
use crate::lang::{Flm, PresPayload};
use crate::model::aspects::{BlockRole, BlockRoleAspect};
use crate::model::element::ElementSpec;

use super::data::MetaPath;
use super::parse::{Found, UnsupportedValue, PARSED};
use super::rules::rule_name;
use super::show::{is_block_path, Fields, ShowParts, Shown};

/// The name of the synthesized element of a value node, `flm.metadata.value`: the node that,
/// in the content of a piece of the setting `pieces`, replaces a placeholder at whose path
/// the declared field admits a list or a map, or whose value is one. It holds no content, and
/// carries the path of the value ([`ValueRef`]). See the [module documentation](self).
pub const VALUE: &str = "flm.metadata.value";

/// The payload of a [`VALUE`] node: which value of the metadata the node stands for, and
/// the piece whose placeholder it replaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueRef {
    /// The path of the value in the document's metadata: `author`.
    pub path: MetaPath,
    /// The piece whose content holds the placeholder, as the name of its entry in the
    /// setting `pieces`: `keywords`.
    pub piece: String,
}

impl PresPayload for ValueRef {
    /// `{path, piece}`, the path in its written form (`catalog.processing_log`).
    fn project(&self) -> SerialValue {
        SerialValue::Map(vec![
            (String::from("path"), SerialValue::Str(self.path.to_string())),
            (String::from("piece"), SerialValue::Str(self.piece.clone())),
        ])
    }
}

impl ValueRef {
    /// The payload of the value node `node`, or `None` for a node that carries none.
    pub fn of<'n>(node: &'n NodeRef<'_, Flm>) -> Option<&'n ValueRef> {
        node.ext().payload.as_deref()?.downcast_ref::<ValueRef>()
    }
}

/// The block role of a value node: a block where its path is the path of a block text in the
/// declared fields, whatever the value there, inline content everywhere else.
struct ValueBlockRole {
    fields: Fields,
}

impl BlockRoleAspect for ValueBlockRole {
    fn block_role(&self, node: &NodeRef<'_, Flm>) -> BlockRole {
        let is_block = ValueRef::of(node).is_some_and(|value| is_block_path(&self.fields, &value.path.to_string()));
        if is_block { BlockRole::Block } else { BlockRole::DEFAULT }
    }
}

/// The lowering rule of the element [`VALUE`], `flm.metadata.value.lower.default`, the
/// default on every backend. It serves a value node that no command read (see the [module
/// documentation](self#a-value-node-that-no-command-reads)): it shows a text, a number or a
/// truth value as the command `\metadata` shows it ([`ShowRule`](super::ShowRule)), as blocks
/// where its path is the path of a block text in the declared fields, and for a list or a map
/// it reports the Error [`UnsupportedValue`] at the node and stages nothing. It reads the
/// table of parsed texts [`PARSED`].
pub struct ValueRule {
    fields: Fields,
    /// The element [`SHOW_BLOCKS`](super::SHOW_BLOCKS), around a text shown as blocks.
    blocks: Arc<ElementSpec>,
}

impl fmt::Debug for ValueRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ValueRule").finish_non_exhaustive()
    }
}

impl Lower for ValueRule {
    fn lower(&self, node: NodeRef<'_, Flm>, cx: &mut LowerCx<'_>, lw: &mut dyn Lowerer) -> Result<Lowering, LowerError> {
        let ValueRef { path, piece } =
            ValueRef::of(&node).ok_or_else(|| LowerError::structure("missing ‘ValueRef’ on a metadata value node"))?;
        let found = lw.get(PARSED)?.map_or(Found::Absent, |parsed| parsed.find_at(path));
        match found {
            Found::Absent => Err(LowerError::structure(format!("no value at ‘{path}’ in the metadata"))),
            Found::Collection { kind } => {
                let condition =
                    UnsupportedValue { piece: Some(piece.clone()), path: path.to_string(), kind: kind.to_string() };
                lw.diagnose(Diagnostic::error(condition, node.span().clone()));
                Ok(Lowering::Emit(Vec::new()))
            }
            found => {
                let block = is_block_path(&self.fields, &path.to_string());
                Shown::of(found).lower(block, &self.blocks, &node, cx, lw)
            }
        }
    }
}

/// Declares, for the feature that `b` registers, the element [`VALUE`] and its rule;
/// `show` is what the command `\metadata` shares with it.
pub(super) fn declare(b: &mut FeatureBuilder<'_>, show: ShowParts) -> Result<(), BuildError> {
    let ShowParts { fields, blocks } = show;
    let docs = "A value of the document's metadata, at a placeholder of a piece's content.";
    let owner = b.feature().clone();
    b.element_type_text(VALUE, docs)?;
    b.element(
        ElementDef::new(
            owner,
            Vec::<&str>::new(),
            SyntaxDef::Synthesized,
            Arc::new(
                ElementSpec::new(VALUE)
                    .docs(docs)
                    .with::<dyn BlockRoleAspect>(Arc::new(ValueBlockRole { fields: Arc::clone(&fields) })),
            ),
        )
        .docs(format!("{docs} No document can write it: the stage that builds the piece makes it.")),
    )?;
    b.lowering_rule(
        LoweringRule::new(
            rule_name(VALUE),
            VALUE,
            LoweringDecl::new().reads(PARSED),
            Arc::new(ValueRule { fields, blocks }),
            DefaultMark::Everywhere,
        )
        .docs(
            "a value that no command reads is shown as `\\metadata` shows it; a list or a map is reported and \
             shows nothing",
        ),
    )
}
