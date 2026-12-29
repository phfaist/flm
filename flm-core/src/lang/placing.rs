//! This module provides the placing form of a command: the specification of a
//! *placing command* ([`PlacingSpec`]), a command of the language whose node
//! places a tree of the document; the mark that every placing node carries
//! ([`PLACED_SLOT`], [`is_placing`]); and the error conditions reported for a
//! use of a placing command.
//!
//! # Placing nodes and their mark
//!
//! The walk of a document enters some of its trees at a node of another tree,
//! the node that *places* the tree ([the walk](crate::model::doc#the-walk)).
//! The parser gives such a node a mark: the empty node slot [`PLACED_SLOT`]
//! (`placed`). A *node slot* (techy's `ParsedSlot`) is a part of the content
//! of a node that is not an argument; this one holds no node. [`is_placing`]
//! holds for every node that has the mark. Two kinds of node have it:
//!
//! - the node of an `\input` command that included a file that opens with a
//!   heading (a [heading
//!   input](crate::lang::input#content-inputs-and-heading-inputs)): the
//!   assembly of a document from its files ([`crate::model::assemble`]) places
//!   the tree of the file there;
//! - the node of a placing command (below): the function that makes a
//!   document places there the tree that an assembly stage returns for that
//!   use ([`crate::core::assembly`]).
//!
//! The mark is a part of the tree. A tree that is stored and read back
//! ([`crate::lang::serialize`]), and a fragment that a program makes from a
//! tree of its own ([`Fragment::new`](crate::model::doc::Fragment::new)), keep
//! it.
//!
//! # Placing commands
//!
//! A placing command is a macro declared with the syntax
//! [`SyntaxDef::Placing`](crate::lang::mint::SyntaxDef::Placing). It has the
//! arguments that its declaration lists, and its parser ([`PlacingSpec`])
//! reads them as the parser of a macro does, then marks the node. Every parse
//! marks the node: the parse of a single fragment
//! ([`parse_fragment`](crate::lang::parse_fragment)) as well as the assembly
//! of a document from its files.
//!
//! A use of a placing command in one of the author's trees is a *site*. The
//! function that makes a document ([`make_doc`](crate::core::assembly::make_doc))
//! collects the sites of a document, and gives each to the assembly stage
//! that names the command; the stage may return a tree that is placed there.
//! A feature declares a placing command, with its element and its lowering
//! rule, through [`crate::stdlib::placing`].
//!
//! # Errors
//!
//! - [`PlacingInDefinition`]: the command is written in a user definition. The
//!   parser reports it, and the node has no mark.
//! - [`PlacingOutsideDocument`]: the command is written in a text that is not
//!   one of the author's trees: a synthesized value, such as a text of the
//!   document's metadata that `\metadata` shows, or a tree that an assembly
//!   stage adds.

use std::any::Any;
use std::sync::Arc;

use techy::core::constructs::{
    parse_declared_arguments, ConstructParser, ConstructParserResult, Invocation, ParseContext,
};
use techy::core::node::{
    BuildId, ChildRegion, ContentNodes, NodeRef, ParsedArguments, ParsedSlot, ParsedSlots,
    SlotRole,
};
use techy::core::specs::{ArgumentSpec, CallableSpec};
use techy::core::token::TokenEdge;
use techy::core::ParsingStateDelta;
use techy::error::{DiagnosticInfo, ParseError};
use techy::latexlike::BodyMarker;
use techy::serialize::SerializableObject;

use crate::lang::flm::Flm;
use crate::lang::mint::specs::FlmCallable;
use crate::lang::origin::FlmOrigin;

/// The name of the empty node slot that marks a placing node (`placed`).
///
/// The node of an `\input` command that included a heading input has it, and
/// so has the node of a placing command; see the [module
/// documentation](self#placing-nodes-and-their-mark).
pub const PLACED_SLOT: &str = "placed";

/// Returns whether `node` is a placing node: a node that has the mark, the
/// empty node slot [`PLACED_SLOT`].
///
/// The node of an `\input` command that included a heading input has the
/// mark, and so has the node of a placing command. The tree placed at such a
/// node is recorded in the document
/// ([`DocContent::resolve`](crate::model::doc::DocContent::resolve)).
pub fn is_placing(node: &NodeRef<'_, Flm>) -> bool {
    node.slot_content_nodes_named(PLACED_SLOT).is_ok()
}

/// Returns the node slots of a placing node: the one empty node slot
/// [`PLACED_SLOT`], after the node's `children` first children.
///
/// The parsers of the two kinds of placing node mark their node with it: the
/// parser of a placing command ([`PlacingSpec`]) and the parser of `\input`
/// ([`crate::lang::input`]).
pub(crate) fn placed_mark(children: usize) -> ParsedSlots<Flm> {
    let offset = children as u32;
    ParsedSlots::new(vec![ParsedSlot::new(
        ChildRegion::new(offset..offset, ContentNodes::InRegion(0..0)),
        PLACED_SLOT,
        SlotRole::Hidden,
        BodyMarker::not_body(),
    )])
}

/// Returns whether `node` is the node of a placing command, whether or not
/// the parser marked it.
///
/// The node of a placing command written in a user definition has no mark
/// ([`PlacingInDefinition`]); [`is_placing`] tells the two apart.
pub fn is_placing_command(node: &NodeRef<'_, Flm>) -> bool {
    let Some(spec) = node.spec() else { return false };
    (&**spec as &dyn Any)
        .downcast_ref::<FlmCallable>()
        .is_some_and(|callable| (&**callable.syntax() as &dyn Any).is::<PlacingSpec>())
}

// --- the conditions -------------------------------------------------------------------

/// The error that is reported when a placing command is written in the
/// definition of a user-defined command or environment
/// (`flm.placing.in-definition`).
///
/// This is the case when the command is written in the template of a [user
/// definition](crate::lang::rewrites::userdefs::Definition), or in the default
/// value of one of its arguments. The template is copied at each use of the
/// definition, and a placing command places one tree, at one place.
///
/// Reported by the parser of the placing command when it parses the command.
/// The node has no mark, and places nothing.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.placing.in-definition",
    message = "‘\\{command}’ may not appear in the template or default argument values of a \
               user-defined command or environment"
)]
pub struct PlacingInDefinition {
    /// The name of the command, as written, without the backslash.
    pub command: String,
}

/// The error that is reported when a placing command is written in a text
/// that is not one of the author's trees (`flm.placing.outside-document`).
///
/// A placing command places a tree at a use in one of the author's trees: the
/// trees of the content from which a document is made. A use in a synthesized
/// value, such as a text of the document's metadata that `\metadata` shows,
/// or in a tree that an assembly stage adds to the document, places nothing.
///
/// Reported by the function that makes a document
/// ([`make_doc`](crate::core::assembly::make_doc)) for a use in a tree that an
/// assembly stage adds, and by the lowering rule of the command
/// ([`crate::stdlib::placing`]) for a use in a synthesized value, at the
/// command. The command writes nothing.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.placing.outside-document",
    message = "‘\\{command}’ may only be used in the text of the document"
)]
pub struct PlacingOutsideDocument {
    /// The name of the command, as written, without the backslash.
    pub command: String,
}

// --- the specification ----------------------------------------------------------------

/// A `PlacingSpec` is the specification of a placing command. It contains the
/// arguments of the command and provides the parser that marks its node (see
/// the [module documentation](self)).
///
/// To define a placing command in a feature, declare an element with the
/// syntax [`SyntaxDef::Placing`](crate::lang::mint::SyntaxDef::Placing).
/// [Minting](crate::lang::mint) then creates the `PlacingSpec`, and wraps it in
/// an [`FlmCallable`] like the specification of every macro.
#[derive(Debug)]
pub struct PlacingSpec {
    arguments: Vec<Arc<ArgumentSpec<Flm>>>,
}

impl PlacingSpec {
    /// Returns the specification of a placing command with the arguments
    /// `arguments`, in the order in which they are written.
    pub fn new(arguments: Vec<Arc<ArgumentSpec<Flm>>>) -> PlacingSpec {
        PlacingSpec { arguments }
    }
}

impl SerializableObject<Flm> for PlacingSpec {}

impl CallableSpec<Flm> for PlacingSpec {
    fn arguments(&self) -> &[Arc<ArgumentSpec<Flm>>] {
        &self.arguments
    }

    fn make_invocation_parser<'a>(
        &'a self,
        invocation: Invocation<'a, Flm>,
    ) -> Result<Box<dyn ConstructParser<Flm, Output = BuildId> + 'a>, ParseError<FlmOrigin>> {
        Ok(Box::new(PlacingParser { invocation }))
    }
}

/// The parser of one invocation of a placing command: it reads the declared
/// arguments, and stages the node with the mark, unless the command is
/// written in a user definition.
struct PlacingParser<'a> {
    invocation: Invocation<'a, Flm>,
}

impl ConstructParser<Flm> for PlacingParser<'_> {
    type Output = BuildId;

    fn parse(
        &mut self,
        cx: &mut ParseContext<'_, '_, Flm>,
    ) -> ConstructParserResult<Flm, (BuildId, Option<Box<ParsingStateDelta<Flm>>>)> {
        let token = self.invocation.token;
        let name = cx.tokens.source_span_between(token, TokenEdge::Start, TokenEdge::End);
        let (children, arguments) = parse_declared_arguments(cx, self.invocation.spec, &name)?;
        let slots = if name.source().origin().is_definition() {
            let end = cx.tokens.position_here();
            let at = cx.source_span_within(&cx.tokens.position_at(token, TokenEdge::Start), &end)?;
            cx.recover(PlacingInDefinition { command: self.invocation.name.to_string() }, at)?;
            ParsedSlots::empty()
        } else {
            placed_mark(children.len())
        };
        let id = cx.stage_invocation(&self.invocation, ParsedArguments::from(arguments), slots, children, None)?;
        Ok((id, None))
    }
}
