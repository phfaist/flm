//! The lowering rules of the metadata on the `text` backend: the title piece set between two
//! rule lines, and each author's parts under the name.
//!
//! - The title piece ([`TitleTextRule`]) is the block of the general rule of a piece
//!   ([`TemplatePieceRule`]) holding a [`flm.pres.text.ruled`](RULED) node with a rule line
//!   above and under it, over the content of the piece, each paragraph's content in a span of
//!   style [`Bold`](SpanStyle::Bold):
//!
//!   ```text
//!   flm.pres.block { role: flm.metadata.title, kinds: [metadata] }
//!     └ flm.pres.text.ruled { above: true, below: true }
//!         └ flm.pres.par
//!             └ flm.pres.span { style: bold }
//!                 └ the title, lowered through the rules
//!   ```
//!
//!   Each rule line repeats the character of a heading at the root level
//!   ([`TextRenderOptions::heading_rules`](crate::stdlib::backends::text::TextRenderOptions::heading_rules))
//!   to the width of the title's widest printed line.
//! - One author ([`EntryTextRule`]) is the lines of the default rule ([`EntryRule`]),
//!   the name at the margin and each other part (each affiliation, the email address,
//!   each note) indented by `1em`, two columns:
//!
//!   ```text
//!   ===========================
//!   Bounds on approximate codes
//!   ===========================
//!
//!   First Author
//!     University of X and Z, Somewhere
//!     first@example.com
//!   ```
//!
//! Every other piece keeps the general rule.
//!
//! The rules are the defaults on the `text` backend only. The rule for the title stages
//! the construct element `flm.pres.text.ruled`; it is registered with the element of the
//! title piece, where the setting `pieces` has the entry `title`. The feature registers the
//! rules with peer declarations ([`PeerName`](crate::core::registry::PeerName)) of the backend and
//! of that element. A registry without the `text` feature therefore still builds, with
//! the rules set aside (excluded from rule selection).
//!
//! [`TemplatePieceRule`]: super::TemplatePieceRule
//! [`EntryRule`]: super::rules::EntryRule

use std::sync::Arc;

use techy::core::node::{BuildId, NodeRef};

use crate::core::lowering::{
    DefaultMark, Lower, LowerCx, LowerError, Lowerer, Lowering, LoweringDecl, LoweringRule,
};
use crate::core::registry::{BuildError, FeatureBuilder};
use crate::lang::{Flm, FlmGroupType};
use crate::model::aspects::{block_role_of, BlockRole};
use crate::model::names::{ElementName, Name};
use crate::stdlib::backends::pres::{self, I48F16, Length, LengthUnit, ParPayload, SpanPayload, SpanStyle};
use crate::stdlib::backends::text::construct::{RULED, RuledPayload};
use crate::stdlib::backends::text::BACKEND;

use super::rules::{block, each_child, entry_lines};
use super::{AUTHOR_ENTRY, AUTHOR_NAME, STYLE, TITLE};

/// Returns the name of the lowering rule of the element `element` on the `text`
/// backend, `<element>.lower.text`.
pub fn text_rule_name(element: &str) -> String {
    format!("{element}.lower.text")
}

/// The lowering rule of the title piece on the `text` backend: the block of the general rule
/// of a piece ([`TemplatePieceRule`](super::TemplatePieceRule)), holding a
/// `flm.pres.text.ruled` node with a rule line above and under it, over the content lowered as
/// blocks, the content of each paragraph in a span of style `bold` (see the [module
/// documentation](self)).
#[derive(Debug, Default)]
pub struct TitleTextRule;

impl Lower for TitleTextRule {
    fn lower(
        &self,
        node: NodeRef<'_, Flm>,
        cx: &mut LowerCx<'_>,
        lw: &mut dyn Lowerer,
    ) -> Result<Lowering, LowerError> {
        lw.require(&Name::from(STYLE));
        let body = bold_blocks(&node, cx, lw)?;
        let ruled = lw.pres_with(cx, &ElementName::from(RULED), RuledPayload { above: true, below: true }, body)?;
        Ok(Lowering::Emit(vec![lw.pres_with(cx, &ElementName::from(pres::BLOCK), block(TITLE), vec![ruled])?]))
    }
}

/// Lowers the content of `node` as blocks, the content of each paragraph in a bold span;
/// inline content is one paragraph.
fn bold_blocks(node: &NodeRef<'_, Flm>, cx: &mut LowerCx<'_>, lw: &mut dyn Lowerer) -> Result<Vec<BuildId>, LowerError> {
    let is_paragraph = |child: &NodeRef<'_, Flm>| child.group_type() == Some(FlmGroupType::Paragraph);
    let is_block = |child: NodeRef<'_, Flm>| is_paragraph(&child) || block_role_of(&child) == BlockRole::Block;
    if !node.children().iter().any(is_block) {
        let content = lw.lower_children(cx, node)?;
        return Ok(vec![bold_paragraph(content, cx, lw)?]);
    }
    let mut body = Vec::new();
    for (one, child) in each_child(node)?.into_iter().zip(node.children().iter()) {
        if is_paragraph(&child) {
            let content = lw.lower_children(cx, &child)?;
            body.push(bold_paragraph(content, cx, lw)?);
        } else {
            body.extend(lw.lower_nodes(cx, one)?);
        }
    }
    Ok(body)
}

/// Stages one paragraph holding `content` in a bold span.
fn bold_paragraph(content: Vec<BuildId>, cx: &mut LowerCx<'_>, lw: &mut dyn Lowerer) -> Result<BuildId, LowerError> {
    let bold = SpanPayload { style: Some(SpanStyle::Bold), ..SpanPayload::default() };
    let span = lw.pres_with(cx, &ElementName::from(pres::SPAN), bold, content)?;
    lw.pres_with(cx, &ElementName::from(pres::PAR), ParPayload::default(), vec![span])
}

/// The lowering rule of one author on the `text` backend: the lines of the default
/// rule, the name at the margin and each other part indented by `1em`.
#[derive(Debug, Default)]
pub struct EntryTextRule;

impl Lower for EntryTextRule {
    fn lower(
        &self,
        node: NodeRef<'_, Flm>,
        cx: &mut LowerCx<'_>,
        lw: &mut dyn Lowerer,
    ) -> Result<Lowering, LowerError> {
        let indent = |element: &str| {
            if element == AUTHOR_NAME { Length::default() } else { Length::new(I48F16::ONE, LengthUnit::Ems) }
        };
        Ok(Lowering::Emit(vec![entry_lines(&node, cx, lw, indent)?]))
    }
}

/// Registers the rule of one author, and the peer declarations of the backend and of the
/// construct element that this rule and the title's need.
pub(super) fn register(b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
    b.peer_backend(BACKEND, "the text backend, on which the metadata's text rules are the default")?;
    b.peer_element::<RuledPayload>(RULED, "the text backend's ruled construct, which the title's rule stages")?;
    b.lowering_rule(
        LoweringRule::new(
            text_rule_name(AUTHOR_ENTRY),
            AUTHOR_ENTRY,
            LoweringDecl::new().produces(pres::LINES).produces(pres::LINE),
            Arc::new(EntryTextRule),
            DefaultMark::OnBackends(vec![BACKEND.into()]),
        )
        .docs(
            "on the text output, an author is a `flm.pres.lines`, the name at the margin and each other part \
             on a `flm.pres.line` indented by `1em`",
        ),
    )
}

/// Registers the rule of the title piece. The caller registers it with the element of the
/// piece, which the setting `pieces` declares: a rule for an element that no feature declares
/// fails the registry build. [`register`] makes the peer declarations.
pub(super) fn register_title_rule(b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
    b.lowering_rule(
        LoweringRule::new(
            text_rule_name(TITLE),
            TITLE,
            LoweringDecl::new().produces(pres::BLOCK).produces(RULED).produces(pres::PAR).produces(pres::SPAN),
            Arc::new(TitleTextRule),
            DefaultMark::OnBackends(vec![BACKEND.into()]),
        )
        .docs(
            "on the text output, the title is a `flm.pres.block` holding a `flm.pres.text.ruled` with a rule \
             above and under, over the content as blocks, the content of each paragraph in a bold span",
        ),
    )
}
