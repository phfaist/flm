//! The list marker of an xnote kind: the node that stands for the kind's
//! list in a tree of the document, its element, the function that builds it,
//! and its general lowering rule.
//!
//! The list of an xnote kind that has a list is a piece that is a tree of the
//! document ([`PieceForm::Tree`](crate::core::piece::PieceForm::Tree)). Its
//! piece element is the kind's **list marker**, `flm.xnotes.<kind>.list-marker`
//! ([`marker_element_name`]; see [`pieces::marker`]). The `pieces` feature adds
//! a tree holding the marker to every document when the document is made:
//! after the author's trees, or at the use of `\printxnotes` that shows the
//! list ([`crate::stdlib::backends::pieces`]). The marker's content is empty,
//! or holds the document heading of the list, for a kind whose
//! [`document_heading`](super::XnoteKind::document_heading) is on.
//!
//! The marker's rule ([`marker_rule_name`]) writes the list where the marker
//! stands: the block of the list, holding the marker's own content, lowered,
//! then the list that the kind's builder ([`ListBuilder`](super::ListBuilder))
//! wrote to the kind's table `flm.xnotes.list.<kind>`
//! ([`piece_table`](super::piece_table)), spliced as a synthesized value
//! ([`Lowerer::splice`](crate::core::lowering::Lowerer::splice)).

use std::sync::Arc;

use crate::core::piece::PiecePlace;
use crate::core::registry::{BuildError, FeatureBuilder};
use crate::stdlib::features::headings::ListHeading;
use crate::model::names::{ElementName, Name, RuleName};
use crate::stdlib::backends::pieces::{self, MarkerDecl};
use crate::stdlib::backends::pres::{BlockPayload, DocRole};

use super::config::XnoteKind;
use super::{list_element_name, piece_name, piece_table, KIND_XNOTES};

/// The name of the list marker of the xnote kind `kind`,
/// `flm.xnotes.<kind>.list-marker`: a synthesized element, which no document
/// can write, with one element value per xnote kind that has a list.
///
/// The list of such a kind is a piece that is a tree of the document
/// ([`PieceForm::Tree`](crate::core::piece::PieceForm::Tree)), named
/// `flm.xnotes.list.<kind>` ([`piece_name`]), whose piece element is the
/// marker. The `pieces` feature adds a tree holding one marker to every
/// document: after the author's trees, or at the use of `\printxnotes` that
/// shows the list
/// ([`PRINT_COMMAND`](super::PRINT_COMMAND)). The marker holds the document
/// heading of the list, for a kind whose
/// [`document_heading`](super::XnoteKind::document_heading) is on, and is
/// empty otherwise. The marker's rule ([`marker_rule_name`]) writes the list
/// where the marker stands.
pub fn marker_element_name(kind: &str) -> ElementName {
    ElementName::from(format!("flm.xnotes.{kind}.list-marker"))
}

/// The name of the general lowering rule of the list marker of the xnote
/// kind `kind`, `flm.xnotes.<kind>.list-marker.lower.default`, registered
/// for every xnote kind that has a list by
/// [`contribute_kind`](super::contribute_kind) and marked default on every
/// backend; the `latex-recomposed` backend uses
/// [`MarkerLatexRule`](super::latex::MarkerLatexRule), which writes nothing.
///
/// Its body is the rule of a marker of the `pieces` feature
/// ([`MarkerRule`](pieces::MarkerRule)), which stages
///
/// ```text
/// flm.pres.block { role: flm.xnotes.<kind>.list, kinds: [xnotes, <kind>], doc_role: Endnotes }
///   ├ the marker's own content, lowered
///   └ the list, spliced from the table flm.xnotes.list.<kind>
/// ```
///
/// The list is the synthesized value that the kind's builder
/// ([`ListBuilder`](super::ListBuilder)) wrote to the table
/// `flm.xnotes.list.<kind>` ([`piece_table`]), lowered where the marker
/// stands through the rules of the list element (the title, then the entries;
/// see [`ListRule`](super::ListRule)). The marker's own content is the
/// document heading of the list, for a kind whose
/// [`document_heading`](super::XnoteKind::document_heading) is on: the block
/// then holds the heading, then the list, shown without its title, and the
/// heading alone when the list has no entry. The rule stages nothing when the
/// marker has no content and the table holds no list: a document with no
/// xnote of the kind, and a list that the builder left empty, write nothing.
///
/// The rule reads the table `flm.xnotes.list.<kind>`, so the kind's builder
/// is scheduled wherever the marker is lowered.
pub fn marker_rule_name(kind: &str) -> RuleName {
    RuleName::from(format!("{}.lower.default", marker_element_name(kind)))
}

/// Makes the declarations of the list marker of the xnote kind `kind`, a kind
/// that has a list, on behalf of the feature that `b` registers, through
/// [`pieces::declare_marker`]: the marker element ([`marker_element_name`]),
/// with its element type's text; the declaration of the kind's piece
/// ([`piece_name`]), a tree of the document whose piece element is the
/// marker, placed after the content and on by default, whose marker holds the
/// document heading of `heading`, if the list has one; and the marker's
/// general rule ([`marker_rule_name`]), which stages the block of the list.
pub(super) fn declare_marker(
    b: &mut FeatureBuilder<'_>,
    kind: &XnoteKind,
    heading: Arc<ListHeading>,
) -> Result<(), BuildError> {
    let name = kind.name.as_str();
    let block = BlockPayload {
        role: Some(Name::from(list_element_name(name).as_str())),
        kinds: vec![Name::from(KIND_XNOTES), kind.name.clone()],
        anchor: None,
        doc_role: Some(DocRole::Endnotes),
    };
    pieces::declare_marker(
        b,
        MarkerDecl {
            piece: piece_name(name),
            place: PiecePlace::AfterContent,
            table: piece_table(name),
            element: marker_element_name(name),
            rule: marker_rule_name(name),
            block,
            holds: format!("the list of the `{name}` xnotes"),
            label: format!("list of the {name} xnotes"),
            content: heading,
            default_on: true,
        },
    )
}
