//! Building a synthesized value from nodes of an existing tree:
//! [`copy_run_into_value`] and [`copy_pieces_into_value`].
//!
//! A synthesized value is a small tree that a stage builds while a run is under
//! way, held outside the document's trees (see [synthesized
//! values](crate::guide::concepts_overview#synthesized-values)). Examples are
//! the content a `\ref` displays, a formatted citation entry, and the exact
//! source text an emitter has to print back. A synthesized value (a *value*
//! for short in this module) is lowered and rendered like document content,
//! but no stage that scans the document reads it.
//!
//! This module copies nodes *out of* a tree into a new value. Copying nodes
//! *into* a tree being built, as a lowering rule does when it adds a copy to
//! the presentation tree, belongs to the lowering driver and does not use this
//! module.
//!
//! # Copying a run of nodes
//!
//! [`copy_run_into_value`] builds a value from a run of sibling nodes of an
//! existing tree. Every copied node keeps its own span and its own source, so a
//! diagnostic raised about the value still points at the place in the document
//! where the content was written. The copies are the children of a new list
//! node (a container node, element
//! [`flm.container`](crate::lang::structural::CONTAINER)) spanning the run,
//! which is the value's root. The mode of the root, text or math, is that of the
//! content region from which the run is copied, which the first node of the run
//! can differ from.
//!
//! # Copying value pieces
//!
//! [`copy_pieces_into_value`] builds a value from a list of value pieces
//! ([`ValuePiece`]), each of one of five kinds:
//!
//! - a node, copied with its subtree;
//! - characters that are not a node of their own, which become a new text
//!   node. An example is a heading's number, which a rule writes as text. A
//!   reader returns content that mixes nodes and such characters as written
//!   pieces ([`WrittenPiece`]);
//! - a new node of a synthesized element around further pieces
//!   ([`SynthesizedPiece`]), for content that needs a structure of its own. Such
//!   a node may carry data of its own (a [payload](crate::lang::PresPayload))
//!   and may hold no piece at all. For example, an
//!   [xnote](crate::stdlib::features::xnotes) is a note set apart from the
//!   running text and shown elsewhere or in place (a footnote, an endnote, a
//!   side note); the list of an xnote kind is made of such nodes, each entry
//!   holding a node whose payload refers to the xnote whose content it shows,
//!   instead of a copy of that content;
//! - a new node of a command of the language around further pieces
//!   ([`CommandPiece`]), for content that needs a command such as emphasis or
//!   a link. The node is the one a parse of the command would produce, so it
//!   is read and lowered like the written command;
//! - a new node of an element that no document writes and whose nodes take
//!   arguments ([`UnwrittenPiece`],
//!   [`SyntaxDef::Unwritten`](crate::lang::mint::SyntaxDef::Unwritten)) around
//!   further pieces, such as a heading that a program places in a document
//!   ([`heading_node`](crate::stdlib::features::headings::heading_node)). The
//!   node records the specification that minting built for the element, so it
//!   is read, rewritten, lowered and stored like a parsed node of the element.
//!
//! The tack-on argument of an unwritten piece, which a parse of a command
//! fills with the field macros written after the command (the `\label` after
//! a heading), holds field pieces ([`ArgumentPieces::Fields`],
//! [`FieldPiece`]): each becomes the node of a field, which records the
//! field's specification, with the copies of the pieces of its own arguments.
//!
//! # Content shown again and content of the value's own
//!
//! Every copy is made for a purpose ([`ValueContent`]): to show content of the
//! document a second time, away from where it is written (what a reference
//! shows of the heading it refers to), or to hold content as the value's own.
//!
//! - A copy of the value's own ([`ValueContent::Own`]) copies every node as it
//!   is.
//! - A copy shown again ([`ValueContent::Shown`]) asks each node it copies, at
//!   every depth, what to put in its place: the element's
//!   [`InCopy`](crate::model::aspects::InCopy) aspect, read through
//!   [`copied_as`]. The aspect returns the node itself over the copies of its
//!   children (the default, for every element without the aspect), the node
//!   itself without some nodes inside it, which the answer lists, nothing, or
//!   one new node of the element's own, at the node's span and without
//!   children. An xnote, for example, is replaced by such a node, which the
//!   xnote's lowering rules write as the xnote's mark: a note shown again is
//!   not a second note. A display-math environment is copied without the
//!   `\label` fields of its lines: an equation shown again shows the number
//!   of the equation it copies, and holds no label of it.
//!
//! # Copies must run on a worker thread
//!
//! The copy is a guarded traversal ([`crate::lang::guard`]) that does not check
//! its thread: call these functions on a worker thread, for example inside
//! [`on_worker_thread`](crate::lang::guard::on_worker_thread).

use std::collections::HashSet;
use std::sync::Arc;

use techy::core::node::{
    BodySlotExt, BuildId, CallableData, ChildRegion, ContentNodes, NodeId, NodeKind, NodeRef,
    NodeTree, ParsedArgument, ParsedArguments, ParsedSlot, ParsedSlots, SlotRole,
};
use techy::core::specs::{CallableQuery, CallableSpec, CallableSyntax};
use techy::core::{Lang, ParsingState};
use techy::latexlike::{BodyMarker, InvocationSyntaxData};
use techy::source::{SourceSpan, TextContent};
use techy::transform::{Restage, RestageContext, RestageError, RestageVisitor};

use crate::lang::build::BuiltLang;
use crate::lang::guard::{self, GuardPolicy};
use crate::lang::mint::specs::{element_of_spec, field_spec_of, mode_around, state_in_mode};
use crate::lang::mint::FlmSynthesizedSpec;
use crate::lang::structural::UNKNOWN_MACRO;
use crate::lang::text::{is_blank, is_blank_text, is_space};
use crate::lang::{Flm, FlmCallableType, FlmSpan, PresPayload};
use crate::model::aspects::{CopiedAs, copied_as};
use crate::model::element::ElementSpec;

/// The reasons a run of nodes or a list of value pieces ([`ValuePiece`]) could
/// not be copied into a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CopyError {
    /// The [recursion guard](crate::lang::guard) refused to descend further: the
    /// content is nested too deeply.
    NestingTooDeep {
        /// techy's description of the limit that was reached.
        detail: String,
    },
    /// A new node of a [command piece](CommandPiece), of an [unwritten
    /// piece](UnwrittenPiece) or of a [field piece](FieldPiece) was given more
    /// arguments than its specification declares. This is an error in the
    /// program, not something a document causes.
    TooManyArguments {
        /// The command or the field as a document writes it (`\emph`,
        /// `\label`), or the name of the element of an unwritten piece
        /// (`flm.heading`).
        construct: String,
        /// The number of arguments the specification declares.
        declared: usize,
        /// The number of arguments given.
        given: usize,
    },
    /// A field piece ([`FieldPiece`]) names a field that the tack-on argument
    /// it is given in does not declare. This is an error in the program, not
    /// something a document causes.
    UnknownField {
        /// The field's name without its backslash: `label`.
        field: String,
        /// The position of the tack-on argument, counted from 1.
        argument: usize,
        /// The name of the element of the unwritten piece (`flm.heading`).
        construct: String,
    },
    /// Building the copy failed for another reason. This is an error in the
    /// program (for example, the nodes passed to [`copy_run_into_value`] did
    /// not belong to the tree of its `anchor` argument, or a node extension
    /// could not be built), not something a document causes.
    Failed {
        /// The description of what failed, most often techy's.
        detail: String,
    },
}

impl std::fmt::Display for CopyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CopyError::NestingTooDeep { detail } => {
                write!(f, "the content nests too deeply to copy: {detail}")
            }
            CopyError::TooManyArguments { construct, declared, given } => {
                write!(f, "Too many arguments for ‘{construct}’ ({given} given, {declared} declared)")
            }
            CopyError::UnknownField { field, argument, construct } => {
                write!(f, "Unknown field ‘\\{field}’ for argument {argument} of ‘{construct}’")
            }
            CopyError::Failed { detail } => write!(f, "copying the content failed: {detail}"),
        }
    }
}

impl std::error::Error for CopyError {}

impl From<RestageError<CopyError>> for CopyError {
    fn from(error: RestageError<CopyError>) -> CopyError {
        match error {
            RestageError::Visitor(error) => error,
            RestageError::DescentLimitExceeded { detail, .. } => CopyError::NestingTooDeep { detail },
            other => CopyError::Failed { detail: other.to_string() },
        }
    }
}

/// A visitor that copies every node unchanged: the copy of the value's own
/// ([`ValueContent::Own`]).
struct Verbatim;

impl RestageVisitor<Flm, (), ()> for Verbatim {
    type Error = CopyError;

    fn restage(
        &mut self,
        _node: NodeRef<'_, Flm>,
        _cx: &mut RestageContext<'_, Flm, (), ()>,
    ) -> Result<Restage<()>, CopyError> {
        Ok(Restage::Descend(()))
    }
}

/// A visitor for a copy shown again ([`ValueContent::Shown`]): it asks each
/// node's element what to put in the node's place ([`copied_as`]) and adds
/// that to the copy: the node over the copies of its children, the same
/// without the nodes the answer lists, nothing, or one new node of the
/// element's own, at the node's span and under its parsing state, without
/// children.
///
/// One visitor copies one node with its subtree, which it visits in document
/// order, so a node an answer lists is visited after the node that answered.
#[derive(Default)]
struct AskEach {
    /// The nodes that an answer listed ([`CopiedAs::VerbatimWithout`]) and the
    /// visitor has not met yet; each is left out of the copy, with its
    /// descendants, when the visitor meets it.
    left_out: HashSet<NodeId>,
}

impl RestageVisitor<Flm, (), ()> for AskEach {
    type Error = CopyError;

    fn restage(
        &mut self,
        node: NodeRef<'_, Flm>,
        cx: &mut RestageContext<'_, Flm, (), ()>,
    ) -> Result<Restage<()>, CopyError> {
        if self.left_out.remove(&node.id()) {
            return Ok(Restage::Emit(Vec::new()));
        }
        match copied_as(&node, ValueContent::Shown) {
            CopiedAs::Verbatim => Ok(Restage::Descend(())),
            CopiedAs::VerbatimWithout(nodes) => {
                self.left_out.extend(nodes);
                Ok(Restage::Descend(()))
            }
            CopiedAs::Nothing => Ok(Restage::Emit(Vec::new())),
            CopiedAs::StandIn(stand_in) => {
                let kind = NodeKind::callable(stand_in.spec.callable_data());
                let span = node.span().clone();
                let state = Arc::clone(node.parsing_state());
                let staged = stage_node_with(cx, kind, span, state, Vec::new(), stand_in.payload)?;
                Ok(Restage::Emit(vec![staged]))
            }
        }
    }
}

/// The purpose of a copy: whether the copied content shows document content a
/// second time or belongs to the value. The code that builds the value passes it
/// to [`copy_run_into_value`] or [`copy_pieces_into_value`].
///
/// The purpose decides how each node is copied: a copy of the value's own
/// copies every node as it is, and a copy shown again asks each node's element
/// what to put in its place ([`copied_as`]); see the [module
/// documentation](self#content-shown-again-and-content-of-the-values-own).
///
/// The purpose affects the copy only: the value records nothing of it, and
/// every diagnostic its content raises when the value is brought up to date
/// and lowered is reported, regardless of the purpose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueContent {
    /// Content of the document shown a second time, away from where it is
    /// written: what a reference shows of the point it refers to (a heading's
    /// title, a list item's tag, the alternative text of a float's caption).
    /// Each node is copied as its element's
    /// [`InCopy`](crate::model::aspects::InCopy) aspect says.
    Shown,
    /// Content the value holds as its own: a structure the value builds
    /// around content lowered nowhere else (the list of an
    /// [xnote](crate::stdlib::features::xnotes) kind, the
    /// lead-in of a term definition), the use site of a user definition copied
    /// to be expanded in place, or content copied only to be read. Every node
    /// is copied as it is, regardless of what its element would put in its
    /// place for a copy shown again, because a use site copied to be expanded
    /// in place *is* the document's content there, and content copied to be
    /// read must be what was written.
    Own,
}

/// One value piece: a part of the content [`copy_pieces_into_value`] copies: a
/// node, copied with its subtree; characters that are not a node of their own;
/// or a new node of a synthesized element, of a command, or of an element that
/// no document writes and whose nodes take arguments, holding pieces of its
/// own.
#[derive(Debug, Clone, Copy)]
pub enum ValuePiece<'n, 't> {
    /// A node of any tree, copied with its subtree as the copy's purpose says
    /// ([`ValueContent`]).
    Node(NodeRef<'t, Flm>),
    /// Characters, added as one new text node with an empty span at the
    /// anchor's start (or at the start of the enclosing piece's span).
    Text(&'n str),
    /// A new node of a synthesized element, holding the copy of its own pieces
    /// ([`SynthesizedPiece`]).
    Synthesized(&'n SynthesizedPiece<'n, 't>),
    /// A new node of a command of the language, whose arguments hold the
    /// copies of pieces ([`CommandPiece`]).
    Command(&'n CommandPiece<'n, 't>),
    /// A new node of an element that no document writes and whose nodes take
    /// arguments, whose arguments hold the copies of pieces
    /// ([`UnwrittenPiece`]).
    Unwritten(&'n UnwrittenPiece<'n, 't>),
}

/// A new node that [`copy_pieces_into_value`] creates around value pieces
/// ([`ValuePiece`]): a node of a [synthesized
/// element](crate::lang::mint::SyntaxDef::Synthesized) (an element no document
/// writes) with one content slot, which holds the copy of `body`.
///
/// `body` is copied like any other pieces, except that a text piece in it gets
/// an empty span at the start of `span` instead of at the anchor's start. The
/// node carries `payload`, when there is one, as its own data
/// ([`FlmNodeExt::payload`](crate::lang::FlmNodeExt::payload)).
///
/// This is how a value gets a structure of its own. For example, the list of an
/// [xnote](crate::stdlib::features::xnotes) kind (a kind of footnote, endnote
/// or side note) is one list node holding one entry node per xnote, each
/// holding a node whose payload refers to the xnote whose content the entry
/// shows.
#[derive(Clone)]
pub struct SynthesizedPiece<'n, 't> {
    /// The specification of the node, which carries its synthesized element.
    pub spec: Arc<FlmSynthesizedSpec>,
    /// The name of the node's content slot, which holds the copy of `body`.
    pub slot: &'n str,
    /// The node's span: where a diagnostic about the node points.
    pub span: FlmSpan,
    /// The parsing state the node is added under.
    pub state: Arc<ParsingState<Flm>>,
    /// The pieces the node holds, in order.
    pub body: Vec<ValuePiece<'n, 't>>,
    /// The node's own data, set in its extension; `None` for a node that
    /// carries none.
    pub payload: Option<Arc<dyn PresPayload>>,
}

impl std::fmt::Debug for SynthesizedPiece<'_, '_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SynthesizedPiece")
            .field("element", &self.spec.element().name)
            .field("slot", &self.slot)
            .field("span", &self.span)
            .field("body", &self.body)
            .finish_non_exhaustive()
    }
}

/// A new node that [`copy_pieces_into_value`] creates for a command of the
/// language (`\emph{…}`, `\href{…}{…}`) whose arguments hold value pieces
/// ([`ValuePiece`]): the node a parse of the command written with those
/// arguments would produce, carrying the command's element, so that it is read,
/// rewritten and lowered like the written command.
///
/// Build one with [`CommandPiece::new`], which looks the command up in the
/// language as a parsing state defines it, then fill
/// [`arguments`](CommandPiece::arguments). The node is recorded as written with
/// a backslash and nothing after the name. Each provided argument's content is
/// the copies of its pieces, as direct children of the node; a text piece gets
/// an empty span at the start of the node's span.
#[derive(Clone)]
pub struct CommandPiece<'n, 't> {
    /// The command's name without its backslash: `emph`.
    name: String,
    /// The command's specification in the language.
    spec: Arc<dyn CallableSpec<Flm>>,
    /// The node's span: where a diagnostic about the node points.
    pub span: FlmSpan,
    /// The parsing state the node is added under, and in which the command
    /// was looked up.
    pub state: Arc<ParsingState<Flm>>,
    /// The pieces of each argument, in the order in which the command declares
    /// its arguments; `None`, or no entry past the end of the list, for an
    /// argument not provided. More entries than the command has arguments make
    /// the copy fail ([`CopyError::TooManyArguments`]).
    pub arguments: Vec<Option<Vec<ValuePiece<'n, 't>>>>,
}

impl<'n, 't> CommandPiece<'n, 't> {
    /// Returns the command `\name` as the language defines it under `state`,
    /// at `span`, with no argument provided yet: `Ok(Some(_))` for a command
    /// the language defines there; `Ok(None)` where it defines no such command
    /// (the feature that defines it is not in the registry, and a parse would
    /// treat the command as unknown, [`UNKNOWN_MACRO`]).
    ///
    /// # Errors
    ///
    /// [`CopyError::Failed`] when looking the command up fails: a provider of
    /// command definitions on the state's scope stack returned an error.
    pub fn new(name: &str, span: FlmSpan, state: Arc<ParsingState<Flm>>) -> Result<Option<CommandPiece<'n, 't>>, CopyError> {
        let query = CallableQuery::new(FlmCallableType::Macro, name, CallableSyntax::Command { escape_char: '\\' });
        // A source of command definitions that cannot answer is a failure,
        // never a command the language does not define.
        let spec = match state.scopes().retrieve_spec(&query, &state) {
            Ok(Some(spec)) => spec,
            Ok(None) => return Ok(None),
            Err(error) => {
                return Err(CopyError::Failed { detail: format!("looking up the command `\\{name}` failed: {error}") })
            }
        };
        match element_of_spec(&*spec) {
            Some(element) if element.name.as_str() != UNKNOWN_MACRO => {
                Ok(Some(CommandPiece { name: name.to_string(), spec, span, state, arguments: Vec::new() }))
            }
            _ => Ok(None),
        }
    }

    /// Returns the command's name without its backslash.
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl std::fmt::Debug for CommandPiece<'_, '_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommandPiece")
            .field("name", &self.name)
            .field("span", &self.span)
            .field("arguments", &self.arguments)
            .finish_non_exhaustive()
    }
}

/// A new node that [`copy_pieces_into_value`] creates for an element that no
/// document writes and whose nodes take arguments
/// ([`SyntaxDef::Unwritten`](crate::lang::mint::SyntaxDef::Unwritten)), whose
/// arguments hold value pieces ([`ValuePiece`]) or fields ([`FieldPiece`]).
///
/// Build one with [`UnwrittenPiece::new`], which takes the element's
/// specification from the language
/// ([`BuiltLang::unwritten_spec`](crate::lang::BuiltLang::unwritten_spec)),
/// then fill [`arguments`](UnwrittenPiece::arguments). The node records that
/// specification and carries its element value. It is recorded as a
/// synthesized node is ([`FlmSynthesizedSpec`]): as a special character
/// sequence named after its element, with an empty record of how it was
/// written. Each provided argument's content is the copies of its pieces, or
/// the nodes of its fields, as direct children of the node; a text piece gets
/// an empty span at the start of the node's span.
#[derive(Clone)]
pub struct UnwrittenPiece<'n, 't> {
    /// The element's specification in the language.
    spec: Arc<dyn CallableSpec<Flm>>,
    /// The node's span: where a diagnostic about the node points.
    pub span: FlmSpan,
    /// The parsing state the node is added under.
    pub state: Arc<ParsingState<Flm>>,
    /// The content of each argument, in the order in which the declaration
    /// lists its arguments; `None`, or no entry past the end of the list, for
    /// an argument not provided. More entries than the declaration has
    /// arguments make the copy fail ([`CopyError::TooManyArguments`]).
    pub arguments: Vec<Option<ArgumentPieces<'n, 't>>>,
}

/// The content of one argument of an [`UnwrittenPiece`]: value pieces, or the
/// fields of a tack-on argument.
#[derive(Debug, Clone)]
pub enum ArgumentPieces<'n, 't> {
    /// The pieces of the argument, copied as direct children of the node.
    Content(Vec<ValuePiece<'n, 't>>),
    /// The fields of a tack-on argument, each becoming the node of a field
    /// as a direct child of the node. A field that the argument does not
    /// declare makes the copy fail ([`CopyError::UnknownField`]).
    Fields(Vec<FieldPiece<'t>>),
}

impl<'n, 't> UnwrittenPiece<'n, 't> {
    /// Returns a node of the element named `element` that the feature `owner`
    /// declares with the form
    /// [`SyntaxDef::Unwritten`](crate::lang::mint::SyntaxDef::Unwritten) and
    /// the key `key` in the language `lang`, at `span` and under `state`, with
    /// no argument provided yet; `None` when `lang` holds no such declaration.
    pub fn new(
        lang: &BuiltLang,
        owner: &str,
        element: &str,
        key: &str,
        span: FlmSpan,
        state: Arc<ParsingState<Flm>>,
    ) -> Option<UnwrittenPiece<'n, 't>> {
        let spec = Arc::clone(lang.unwritten_spec(owner, element, key)?);
        Some(UnwrittenPiece { spec, span, state, arguments: Vec::new() })
    }

    /// Returns the element value the node carries.
    pub fn element(&self) -> &Arc<ElementSpec> {
        element_of_spec(&*self.spec).expect("minting builds an unwritten specification with its element")
    }
}

impl std::fmt::Debug for UnwrittenPiece<'_, '_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UnwrittenPiece")
            .field("element", &self.element().name)
            .field("span", &self.span)
            .field("arguments", &self.arguments)
            .finish_non_exhaustive()
    }
}

/// A field node in a tack-on argument of an [`UnwrittenPiece`]
/// ([`ArgumentPieces::Fields`]): the node that a parse produces for a field
/// macro written after a command, such as `\label{sec:intro}` after a heading,
/// whose arguments hold pieces of content.
///
/// The copy takes the field's specification from the specification of the
/// enclosing piece, which records the fields of its tack-on arguments, so
/// that the node records the specification a parse of the field records. The
/// node is recorded as written with a backslash and nothing after the name.
/// Each provided argument's content is the copies of its pieces, as direct
/// children of the node; a text piece gets an empty span at the start of the
/// enclosing piece's span. A field is data, so its content is given as
/// written pieces ([`WrittenPiece`]), which own their characters.
#[derive(Debug, Clone)]
pub struct FieldPiece<'t> {
    /// The field's name without its backslash: `label`.
    pub name: String,
    /// The pieces of each of the field's arguments, in the order in which the
    /// field declares them; `None`, or no entry past the end of the list, for
    /// an argument not provided. More entries than the field has arguments
    /// make the copy fail ([`CopyError::TooManyArguments`]).
    pub arguments: Vec<Option<Vec<WrittenPiece<'t>>>>,
}

impl<'t> FieldPiece<'t> {
    /// Returns the field `\name` with the pieces of its arguments.
    pub fn new(name: impl Into<String>, arguments: Vec<Option<Vec<WrittenPiece<'t>>>>) -> FieldPiece<'t> {
        FieldPiece { name: name.into(), arguments }
    }
}

/// One piece of content as data: a node of a tree, or characters that are not
/// a node of their own.
///
/// The readers of a key-value argument return the content of a value as such
/// pieces, each a node of the document; examples are the tag of an `\item`, a
/// list's own label, the alternative text of a float's `\caption`. A [field
/// piece](FieldPiece) holds the content of its arguments as such pieces. Unlike
/// a [`ValuePiece`], it owns its characters, so a reader can pass it on; a copy
/// takes each piece as a [`ValuePiece`] ([`WrittenPiece::as_value_piece`]).
#[derive(Debug, Clone)]
pub enum WrittenPiece<'t> {
    /// A node of a tree, shown as the content it is.
    Node(NodeRef<'t, Flm>),
    /// Characters that are not a node of their own.
    Text(String),
}

impl<'t> WrittenPiece<'t> {
    /// Returns the piece as [`copy_pieces_into_value`] takes it: the node, or
    /// the characters.
    pub fn as_value_piece(&self) -> ValuePiece<'_, 't> {
        match self {
            WrittenPiece::Node(node) => ValuePiece::Node(*node),
            WrittenPiece::Text(text) => ValuePiece::Text(text),
        }
    }

    /// Returns the node of the piece, or `None` for a piece that is
    /// characters.
    ///
    /// A reader that needs the nodes of a value keeps the pieces that have
    /// one (`pieces.iter().filter_map(WrittenPiece::node)`). An element does
    /// so to check that the value of a key is [movable
    /// content](crate::lang::movable): characters are never tied to a place,
    /// so the check takes the nodes alone.
    pub fn node(&self) -> Option<NodeRef<'t, Flm>> {
        match self {
            WrittenPiece::Node(node) => Some(*node),
            WrittenPiece::Text(_) => None,
        }
    }
}

/// Returns `pieces` (value pieces, [`ValuePiece`]) with the whitespace at
/// either end dropped: the blank pieces at each end (text holding only
/// whitespace, [`is_blank_text`], and a blank node, [`is_blank`]: a text node
/// holding only whitespace, or a node that is whitespace, such as `~` and
/// `\ `), and the whitespace ([`is_space`]) a text piece at either end begins
/// or ends with.
pub(crate) fn trim_pieces(mut pieces: Vec<WrittenPiece<'_>>) -> Vec<WrittenPiece<'_>> {
    let blank = |piece: &WrittenPiece<'_>| match piece {
        WrittenPiece::Text(text) => is_blank_text(text),
        WrittenPiece::Node(node) => is_blank(node),
    };
    while pieces.first().is_some_and(blank) {
        pieces.remove(0);
    }
    while pieces.last().is_some_and(blank) {
        pieces.pop();
    }
    if let Some(WrittenPiece::Text(text)) = pieces.first_mut() {
        *text = text.trim_start_matches(is_space).to_string();
    }
    if let Some(WrittenPiece::Text(text)) = pieces.last_mut() {
        *text = text.trim_end_matches(is_space).to_string();
    }
    pieces
}

/// The visitor that produces the value. It is called once, at the tree's root,
/// and returns a new list node holding the copies of the pieces; nothing else
/// is visited.
struct CopyRun<'n, 't> {
    pieces: &'n [ValuePiece<'n, 't>],
    anchor: NodeRef<'t, Flm>,
    content: ValueContent,
}

impl RestageVisitor<Flm, (), ()> for CopyRun<'_, '_> {
    type Error = CopyError;

    fn restage(
        &mut self,
        _root: NodeRef<'_, Flm>,
        cx: &mut RestageContext<'_, Flm, (), ()>,
    ) -> Result<Restage<()>, CopyError> {
        let at = self.anchor.span();
        let text_at = SourceSpan::new(at.source(), at.start()..at.start());
        let children = stage_pieces(cx, self.pieces, self.content, &text_at, self.anchor.parsing_state())?;
        let (span, state) = where_pieces_stand(self.pieces).unwrap_or_else(|| {
            let at = self.anchor.span();
            (
                SourceSpan::new(at.source(), at.start()..at.start()),
                Arc::clone(self.anchor.parsing_state()),
            )
        });
        let root = stage_node(cx, NodeKind::list(), span, state, children)?;
        Ok(Restage::Emit(vec![root]))
    }
}

/// Adds the copy of each of `pieces`, in order: a node with its subtree, as
/// `purpose` says (unchanged for a copy of the value's own, as each element
/// says for a copy shown again, [`AskEach`]); a text as a new text node at the
/// empty span `text_at` under `text_state`; a synthesized, command or
/// unwritten piece as a new node holding the copy of its own pieces, made the
/// same way, whose texts get the empty span at the piece's own start.
fn stage_pieces(
    cx: &mut RestageContext<'_, Flm, (), ()>,
    pieces: &[ValuePiece<'_, '_>],
    purpose: ValueContent,
    text_at: &FlmSpan,
    text_state: &Arc<ParsingState<Flm>>,
) -> Result<Vec<BuildId>, CopyError> {
    let failed = |error: &dyn std::fmt::Display| CopyError::Failed { detail: error.to_string() };
    let mut children = Vec::with_capacity(pieces.len());
    for piece in pieces {
        match piece {
            ValuePiece::Node(node) => {
                let copied = match purpose {
                    ValueContent::Own => cx.restage_subtree(*node, &mut Verbatim)?,
                    ValueContent::Shown => cx.restage_subtree(*node, &mut AskEach::default())?,
                };
                children.extend(copied);
            }
            ValuePiece::Text(text) => {
                let kind = NodeKind::chars(TextContent::Owned(Box::from(*text)));
                let state = Arc::clone(text_state);
                children.push(stage_node(cx, kind, text_at.clone(), state, Vec::new())?);
            }
            ValuePiece::Synthesized(piece) => {
                let start = SourceSpan::new(piece.span.source(), piece.span.start()..piece.span.start());
                let body = stage_pieces(cx, &piece.body, purpose, &start, &piece.state)?;
                let count = u32::try_from(body.len()).map_err(|error| failed(&error))?;
                let mut data = piece.spec.callable_data();
                data.slots = ParsedSlots::new(vec![ParsedSlot::new(
                    ChildRegion::new(0..count, ContentNodes::InRegion(0..count)),
                    piece.slot,
                    SlotRole::Content,
                    BodyMarker::make_body(),
                )]);
                let kind = NodeKind::callable(data);
                let state = Arc::clone(&piece.state);
                let payload = piece.payload.clone();
                children.push(stage_node_with(cx, kind, piece.span.clone(), state, body, payload)?);
            }
            ValuePiece::Command(piece) => children.push(stage_command(cx, piece, purpose)?),
            ValuePiece::Unwritten(piece) => children.push(stage_unwritten(cx, piece, purpose)?),
        }
    }
    Ok(children)
}

/// Adds the new node of a command piece, each provided argument holding the
/// copies of its pieces.
fn stage_command(
    cx: &mut RestageContext<'_, Flm, (), ()>,
    piece: &CommandPiece<'_, '_>,
    purpose: ValueContent,
) -> Result<BuildId, CopyError> {
    let construct = Construct {
        label: format!("\\{}", piece.name),
        spec: &piece.spec,
        span: &piece.span,
        state: &piece.state,
    };
    let start = construct.start();
    let (children, arguments) = stage_arguments(cx, &construct, &piece.arguments, |cx, _, pieces| {
        stage_pieces(cx, pieces, purpose, &start, &piece.state)
    })?;
    let kind = NodeKind::callable(macro_data(&piece.name, &piece.spec, arguments));
    stage_node(cx, kind, piece.span.clone(), Arc::clone(&piece.state), children)
}

/// Adds the new node of an unwritten piece, each provided argument holding
/// the copies of its pieces or the nodes of its fields. The node is recorded
/// as a synthesized node is: as a special character sequence named after its
/// element, with an empty record of how it was written.
fn stage_unwritten(
    cx: &mut RestageContext<'_, Flm, (), ()>,
    piece: &UnwrittenPiece<'_, '_>,
    purpose: ValueContent,
) -> Result<BuildId, CopyError> {
    let name = piece.element().name.as_str();
    let construct = Construct {
        label: name.to_string(),
        spec: &piece.spec,
        span: &piece.span,
        state: &piece.state,
    };
    let start = construct.start();
    let (children, arguments) =
        stage_arguments(cx, &construct, &piece.arguments, |cx, index, argument| match argument {
            ArgumentPieces::Content(pieces) => stage_pieces(cx, pieces, purpose, &start, &piece.state),
            ArgumentPieces::Fields(fields) => {
                fields.iter().map(|field| stage_field(cx, &construct, index, field, purpose)).collect()
            }
        })?;
    let kind = NodeKind::callable(CallableData {
        callable_type: FlmCallableType::Specials,
        name: Box::from(name),
        spec: Arc::clone(&piece.spec),
        arguments: ParsedArguments::new(arguments),
        slots: ParsedSlots::empty(),
        invocation_syntax: InvocationSyntaxData::Specials,
    });
    stage_node(cx, kind, piece.span.clone(), Arc::clone(&piece.state), children)
}

/// Adds the node of one field of a tack-on argument, at position `index` of
/// `construct`, each provided argument of the field holding the copies of its
/// pieces.
fn stage_field(
    cx: &mut RestageContext<'_, Flm, (), ()>,
    construct: &Construct<'_>,
    index: usize,
    field: &FieldPiece<'_>,
    purpose: ValueContent,
) -> Result<BuildId, CopyError> {
    let Some(spec) = field_spec_of(&**construct.spec, index, &field.name) else {
        return Err(CopyError::UnknownField {
            field: field.name.clone(),
            argument: index + 1,
            construct: construct.label.clone(),
        });
    };
    let within = Construct { label: format!("\\{}", field.name), spec, ..*construct };
    let start = construct.start();
    let (children, arguments) = stage_arguments(cx, &within, &field.arguments, |cx, _, pieces| {
        let pieces: Vec<ValuePiece<'_, '_>> = pieces.iter().map(WrittenPiece::as_value_piece).collect();
        stage_pieces(cx, &pieces, purpose, &start, construct.state)
    })?;
    let kind = NodeKind::callable(macro_data(&field.name, spec, arguments));
    stage_node(cx, kind, construct.span.clone(), Arc::clone(construct.state), children)
}

/// What the staging of a piece's arguments needs to know of the piece: how a
/// message names it (`\emph`, `flm.heading`), its specification, and its span
/// and parsing state, which the texts of its arguments and the nodes of its
/// fields take.
struct Construct<'p> {
    label: String,
    spec: &'p Arc<dyn CallableSpec<Flm>>,
    span: &'p FlmSpan,
    state: &'p Arc<ParsingState<Flm>>,
}

impl Construct<'_> {
    /// Returns the empty span at the start of the piece's span, which the
    /// texts of its arguments take.
    fn start(&self) -> FlmSpan {
        SourceSpan::new(self.span.source(), self.span.start()..self.span.start())
    }
}

/// Adds the content of each argument of `construct` that `arguments` provides,
/// as `stage` adds it from the argument's position and its entry, as direct
/// children of the node to come, and returns those children with the parsed
/// arguments that record them, an argument not provided being absent.
fn stage_arguments<A>(
    cx: &mut RestageContext<'_, Flm, (), ()>,
    construct: &Construct<'_>,
    arguments: &[Option<A>],
    mut stage: impl FnMut(&mut RestageContext<'_, Flm, (), ()>, usize, &A) -> Result<Vec<BuildId>, CopyError>,
) -> Result<(Vec<BuildId>, Vec<ParsedArgument<Flm>>), CopyError> {
    let failed = |detail: String| CopyError::Failed { detail };
    let specs = construct.spec.arguments();
    if arguments.len() > specs.len() {
        return Err(CopyError::TooManyArguments {
            construct: construct.label.clone(),
            declared: specs.len(),
            given: arguments.len(),
        });
    }
    let mut children: Vec<BuildId> = Vec::new();
    let mut parsed = Vec::with_capacity(specs.len());
    for (index, spec) in specs.iter().enumerate() {
        let Some(Some(argument)) = arguments.get(index) else {
            parsed.push(ParsedArgument::absent(Arc::clone(spec)));
            continue;
        };
        let staged = stage(cx, index, argument)?;
        let from = u32::try_from(children.len()).map_err(|error| failed(error.to_string()))?;
        let count = u32::try_from(staged.len()).map_err(|error| failed(error.to_string()))?;
        children.extend(staged);
        let region = ChildRegion::new(from..from + count, ContentNodes::InRegion(0..count));
        parsed.push(ParsedArgument::provided(Arc::clone(spec), region, ()));
    }
    Ok((children, parsed))
}

/// Returns the node data of a macro named `name` of the specification `spec`
/// with the parsed `arguments`, recorded as written with a backslash and
/// nothing after the name.
pub(crate) fn macro_data(name: &str, spec: &Arc<dyn CallableSpec<Flm>>, arguments: Vec<ParsedArgument<Flm>>) -> CallableData<Flm> {
    CallableData {
        callable_type: FlmCallableType::Macro,
        name: Box::from(name),
        spec: Arc::clone(spec),
        arguments: ParsedArguments::new(arguments),
        slots: ParsedSlots::empty(),
        invocation_syntax: InvocationSyntaxData::Macro {
            escape_char: '\\',
            post_space: TextContent::Owned(Box::from("")),
        },
    }
}

/// Adds one new node of `kind` over the already added `children`.
fn stage_node(
    cx: &mut RestageContext<'_, Flm, (), ()>,
    kind: NodeKind<Flm>,
    span: FlmSpan,
    state: Arc<ParsingState<Flm>>,
    children: Vec<BuildId>,
) -> Result<BuildId, CopyError> {
    stage_node_with(cx, kind, span, state, children, None)
}

/// Adds one new node of `kind` over the already added `children`, carrying
/// `payload` when there is one.
fn stage_node_with(
    cx: &mut RestageContext<'_, Flm, (), ()>,
    kind: NodeKind<Flm>,
    span: FlmSpan,
    state: Arc<ParsingState<Flm>>,
    children: Vec<BuildId>,
    payload: Option<Arc<dyn PresPayload>>,
) -> Result<BuildId, CopyError> {
    let failed = |error: &dyn std::fmt::Display| CopyError::Failed { detail: error.to_string() };
    let mut ext = Flm::make_node_ext(&kind, &span, &state, cx.builder().staged_children(&children))
        .map_err(|error| failed(&error))?;
    if let Some(payload) = payload {
        ext = ext.with_payload(payload);
    }
    cx.builder().add(kind, span, state, children, ext, ()).map_err(|error| failed(&error))
}

/// Returns the span covering the pieces that have a place in a source (the
/// nodes, the synthesized pieces, the command pieces and the unwritten pieces,
/// from the first to the last) and the parsing state for the node that holds their
/// copies; `None` when there is none.
///
/// The state is that of the first of these pieces, unless this piece is a node read
/// in another mode than the content region in which it stands ([`mode_around`]), such
/// as an argument read in math mode that the template of a user definition places at
/// the start of running text. The state is then the first one with the mode of the
/// region, among those of the pieces, in order, and those of the nodes around the
/// first piece, from the innermost outwards ([`state_in_mode`]). Where none has this
/// mode, it is the state of the first piece: a mathematics group does not record the
/// state in which its content is read, so a run in it whose nodes were all read in text
/// mode has no state in math mode to take.
fn where_pieces_stand(pieces: &[ValuePiece<'_, '_>]) -> Option<(FlmSpan, Arc<ParsingState<Flm>>)> {
    let located = |piece: &ValuePiece<'_, '_>| match piece {
        ValuePiece::Node(node) => Some((node.span().clone(), Arc::clone(node.parsing_state()))),
        ValuePiece::Synthesized(piece) => Some((piece.span.clone(), Arc::clone(&piece.state))),
        ValuePiece::Command(piece) => Some((piece.span.clone(), Arc::clone(&piece.state))),
        ValuePiece::Unwritten(piece) => Some((piece.span.clone(), Arc::clone(&piece.state))),
        ValuePiece::Text(_) => None,
    };
    let (first, state) = pieces.iter().find_map(located)?;
    let (last, _) = pieces.iter().rev().find_map(located)?;
    let span = covering(&first, &last);
    let Some(ValuePiece::Node(node)) = pieces.iter().find(|piece| located(piece).is_some()) else {
        return Some((span, state));
    };
    let of_pieces = pieces.iter().filter_map(located).map(|(_, state)| state);
    Some((span, state_in_mode(mode_around(node), of_pieces, node).unwrap_or(state)))
}

/// Returns the span covering a run from `first` to `last`, or `first` alone
/// when the two are in different sources or in reverse order.
fn covering(first: &FlmSpan, last: &FlmSpan) -> FlmSpan {
    if first.same_source(last) && first.start() <= last.end() {
        SourceSpan::new(first.source(), first.start()..last.end())
    } else {
        first.clone()
    }
}

/// Copies `nodes` into a new value tree and returns it: a list node, spanning
/// the whole run, holding a copy of each node. This is
/// [`copy_pieces_into_value`] with every piece a node.
///
/// `nodes` must be nodes of `anchor`'s tree. `anchor` also supplies the span
/// and the parsing state when `nodes` is empty: the root then gets an empty
/// span at `anchor`'s start. Each copy keeps the span, source and parsing state
/// of the node it was made from. `content` is the purpose of the copy
/// ([`ValueContent`]), which decides whether each node is copied unchanged or
/// as its element says.
///
/// The traversal runs under the recursion guard of `guard` and does not check
/// its thread: call this function on a worker thread
/// ([`on_worker_thread`](crate::lang::guard::on_worker_thread)), as the example
/// does.
///
/// # Errors
///
/// [`CopyError::NestingTooDeep`] when the content is nested deeper than `guard`
/// allows; [`CopyError::Failed`] when building the copy fails, which means the
/// arguments did not meet this function's requirements.
///
/// # Examples
///
/// The copy is guarded, so the example does its work on a worker thread, as
/// every caller must.
///
/// ```
/// use std::sync::Arc;
/// use flm_core::model::doc::FragmentLayout;
/// use flm_core::lang::copy::{copy_run_into_value, CopyError, ValueContent};
/// use flm_core::lang::guard::run_with_worker_stack;
/// use flm_core::lang::{
///     build_language, parse_fragment, FlmOrigin, FlmSource, GuardPolicy, LangInputs,
///     ParseOptions,
/// };
///
/// let lang = build_language(LangInputs::new());
/// let source = Arc::new(FlmSource::new("ab {cd}").with_origin(FlmOrigin::none()));
/// let fragment = parse_fragment(
///     &lang, source, FragmentLayout::default(), &ParseOptions::default(),
/// ).expect("a parse");
///
/// run_with_worker_stack(|| -> Result<(), CopyError> {
///     let root = fragment.tree().root();
///     let run: Vec<_> = root.children().iter().collect();
///     let value = copy_run_into_value(&run, &root, ValueContent::Own, GuardPolicy::StackBudget)?;
///
///     // A list root over one copy per node, each keeping its original span.
///     assert!(value.root().is_list());
///     assert_eq!(value.root().child_count(), run.len());
///     assert_eq!(value.root().children().iter().next().unwrap().span(), run[0].span());
///     Ok(())
/// }).expect("a worker thread")?;
/// # Ok::<(), CopyError>(())
/// ```
pub fn copy_run_into_value(
    nodes: &[NodeRef<'_, Flm>],
    anchor: &NodeRef<'_, Flm>,
    content: ValueContent,
    guard: GuardPolicy,
) -> Result<Arc<NodeTree<Flm>>, CopyError> {
    let pieces: Vec<ValuePiece<'_, '_>> = nodes.iter().copied().map(ValuePiece::Node).collect();
    copy_pieces_into_value(&pieces, anchor, content, guard)
}

/// Copies `pieces` (value pieces, [`ValuePiece`]) into a new value tree and
/// returns it: a list node holding, in order, a copy of each node with its
/// subtree, a new text node for each text, and a new node for each [synthesized
/// piece](SynthesizedPiece), [command piece](CommandPiece) and [unwritten
/// piece](UnwrittenPiece), holding the copy of that piece's own pieces.
///
/// The root spans the pieces that have a place in a source (nodes, synthesized
/// pieces, command pieces and unwritten pieces), from the first to the last, or
/// is an empty span
/// at `anchor`'s start when there is none. A text piece has no place in the
/// document and gets an empty span at `anchor`'s start.
///
/// The first of the pieces that have a place decides the mode, text or math, of
/// the root. For a node, it is the mode of the content region in which the node
/// stands, so a copy of running text that begins with an argument read in math mode
/// is text. A copy of nodes of a formula is mathematics, unless every one of them was
/// read in text mode. For a new node, it is the mode of its parsing state. Without
/// such a piece, it is the mode of `anchor`.
///
/// The nodes may belong to any tree (the tree a node was parsed in, or a tree
/// derived from it, such as the one techy's key-value reader builds), and each copy
/// keeps the span, source, parsing state and element of the node it was made from.
///
/// `content` is the purpose of the copy ([`ValueContent`]). For a copy of the
/// value's own, every node is copied unchanged. For a copy shown again, each
/// node (including the nodes inside the pieces of a synthesized, command or
/// unwritten piece) is copied as its element says ([`copied_as`]): itself over
/// the copies of its children, itself without some nodes inside it, nothing, or
/// one new node in its place, at its span and under its parsing state. The node
/// of a synthesized, command, unwritten or field piece itself is added as
/// given: the elements are asked only about nodes copied out of a tree, not
/// about the nodes the caller creates.
///
/// Call this function on a worker thread, as for [`copy_run_into_value`].
///
/// # Errors
///
/// [`CopyError::NestingTooDeep`] when the content is nested deeper than `guard`
/// allows; [`CopyError::Failed`] when building the copy fails, which is an
/// error in the program, not something a document causes.
pub fn copy_pieces_into_value(
    pieces: &[ValuePiece<'_, '_>],
    anchor: &NodeRef<'_, Flm>,
    content: ValueContent,
    guard: GuardPolicy,
) -> Result<Arc<NodeTree<Flm>>, CopyError> {
    let mut visitor = CopyRun { pieces, anchor: *anchor, content };
    let tree = guard::restager(&mut visitor, guard).restage(anchor.tree())?;
    Ok(Arc::new(tree))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::doc::FragmentLayout;
    use crate::lang::{FlmOrigin, LangInputs, ParseOptions, build_language, parse_fragment};
    use techy::source::Source;

    #[test]
    fn a_copied_run_becomes_a_list_root_over_copies_keeping_their_spans() {
        let lang = build_language(LangInputs::new());
        let source = Arc::new(Source::new("ab {cd}").with_origin(FlmOrigin::none()));
        let fragment =
            parse_fragment(&lang, source, FragmentLayout::default(), &ParseOptions::default())
                .expect("a parse");
        let root = fragment.tree().root();
        let nodes: Vec<_> = root.children().iter().collect();
        let value = copy_run_into_value(&nodes, &root, ValueContent::Own, GuardPolicy::StackBudget).expect("copied");
        let copied = value.root();
        assert!(copied.is_list());
        assert_eq!(copied.child_count(), nodes.len());
        let spans: Vec<_> = copied.children().iter().map(|n| n.span().clone()).collect();
        let originals: Vec<_> = nodes.iter().map(|n| n.span().clone()).collect();
        assert_eq!(spans, originals);
    }

    #[test]
    fn a_text_piece_becomes_a_text_node_beside_the_copied_nodes() {
        let lang = build_language(LangInputs::new());
        let source = Arc::new(Source::new("ab {cd}").with_origin(FlmOrigin::none()));
        let fragment =
            parse_fragment(&lang, source, FragmentLayout::default(), &ParseOptions::default())
                .expect("a parse");
        let root = fragment.tree().root();
        let group = root.children().iter().next_back().expect("the group");
        let pieces = [ValuePiece::Text("xy"), ValuePiece::Node(group)];
        let value = copy_pieces_into_value(&pieces, &root, ValueContent::Own, GuardPolicy::StackBudget).expect("copied");
        let children: Vec<_> = value.root().children().iter().collect();
        assert_eq!(children.len(), 2);
        assert_eq!(children[0].chars(), Some("xy"));
        assert!(children[1].is_group());
        assert_eq!(value.root().span(), group.span());
    }

    #[test]
    fn a_synthesized_piece_becomes_a_fresh_node_holding_its_own_pieces_in_its_slot() {
        use crate::model::element::ElementSpec;
        let lang = build_language(LangInputs::new());
        let source = Arc::new(Source::new("ab {cd}").with_origin(FlmOrigin::none()));
        let fragment =
            parse_fragment(&lang, source, FragmentLayout::default(), &ParseOptions::default())
                .expect("a parse");
        let root = fragment.tree().root();
        let group = root.children().iter().next_back().expect("the group");
        let spec = Arc::new(FlmSynthesizedSpec::new(Arc::new(ElementSpec::new("t.box"))));
        let span = SourceSpan::new(group.span().source(), 1..2);
        let boxed = SynthesizedPiece {
            spec,
            slot: "body",
            span: span.clone(),
            state: Arc::clone(root.parsing_state()),
            body: vec![ValuePiece::Text("xy"), ValuePiece::Node(group)],
            payload: None,
        };
        let value = copy_pieces_into_value(&[ValuePiece::Synthesized(&boxed)], &root, ValueContent::Own, GuardPolicy::StackBudget)
            .expect("copied");
        // The root spans the synthesized node, which holds the text — at its
        // own start, not the anchor's — and the copied group in its slot.
        assert_eq!(value.root().span(), &span);
        let node = value.root().children().iter().next().expect("the node");
        assert_eq!(node.ext().element.name.as_str(), "t.box");
        let body: Vec<_> = node.children().iter().collect();
        assert_eq!(body.len(), 2);
        assert_eq!(body[0].chars(), Some("xy"));
        assert_eq!(body[0].span().start(), 1);
        assert!(body[1].is_group());
        assert_eq!(body[1].span(), group.span());
    }

    #[test]
    fn a_synthesized_piece_carries_its_payload_and_may_hold_nothing() {
        use crate::model::element::ElementSpec;
        use techy::serialize::SerialValue;
        #[derive(Debug)]
        struct Named(&'static str);
        impl PresPayload for Named {
            fn project(&self) -> SerialValue {
                SerialValue::Str(self.0.to_string())
            }
        }
        let lang = build_language(LangInputs::new());
        let source = Arc::new(Source::new("ab").with_origin(FlmOrigin::none()));
        let fragment =
            parse_fragment(&lang, source, FragmentLayout::default(), &ParseOptions::default())
                .expect("a parse");
        let root = fragment.tree().root();
        let spec = Arc::new(FlmSynthesizedSpec::new(Arc::new(ElementSpec::new("t.mark"))));
        let marked = SynthesizedPiece {
            spec,
            slot: "body",
            span: root.span().clone(),
            state: Arc::clone(root.parsing_state()),
            body: Vec::new(),
            payload: Some(Arc::new(Named("here"))),
        };
        let value = copy_pieces_into_value(&[ValuePiece::Synthesized(&marked)], &root, ValueContent::Own, GuardPolicy::StackBudget)
            .expect("built");
        let node = value.root().children().iter().next().expect("the node");
        assert_eq!(node.child_count(), 0);
        let payload = node.ext().payload.as_deref().expect("a payload");
        assert_eq!(payload.downcast_ref::<Named>().map(|named| named.0), Some("here"));
    }

    #[test]
    fn an_empty_run_becomes_an_empty_list_at_the_anchor_s_start() {
        let lang = build_language(LangInputs::new());
        let source = Arc::new(Source::new("x").with_origin(FlmOrigin::none()));
        let fragment =
            parse_fragment(&lang, source, FragmentLayout::default(), &ParseOptions::default())
                .expect("a parse");
        let root = fragment.tree().root();
        let value = copy_run_into_value(&[], &root, ValueContent::Own, GuardPolicy::StackBudget).expect("copied");
        assert_eq!(value.root().child_count(), 0);
        assert_eq!(value.root().span().start(), root.span().start());
    }

    /// A language where `\gone{…}` answers nothing in a copy shown again and
    /// `\held{…}` a stand-in of the element `t.stand-in` carrying the payload
    /// `Named("held")`.
    mod asking {
        use super::*;
        use crate::lang::mint::{ArgDef, ElementDef, SyntaxDef};
        use crate::lang::BuiltLang;
        use crate::model::aspects::{InCopy, StandIn};
        use crate::model::element::ElementSpec;
        use techy::serialize::SerialValue;

        #[derive(Debug)]
        struct Named(&'static str);

        impl PresPayload for Named {
            fn project(&self) -> SerialValue {
                SerialValue::Str(self.0.to_string())
            }
        }

        struct Gone;

        impl InCopy for Gone {
            fn in_copy(&self, _node: &NodeRef<'_, Flm>, _purpose: ValueContent) -> CopiedAs {
                CopiedAs::Nothing
            }
        }

        struct Held;

        impl InCopy for Held {
            fn in_copy(&self, _node: &NodeRef<'_, Flm>, _purpose: ValueContent) -> CopiedAs {
                let spec = FlmSynthesizedSpec::new(Arc::new(ElementSpec::new("t.stand-in")));
                CopiedAs::StandIn(StandIn { spec: Arc::new(spec), payload: Some(Arc::new(Named("held"))) })
            }
        }

        fn language() -> BuiltLang {
            let mut inputs = LangInputs::new();
            let aspects: [(&str, Arc<dyn InCopy>); 2] = [("gone", Arc::new(Gone)), ("held", Arc::new(Held))];
            for (name, aspect) in aspects {
                inputs.elements.push(ElementDef::new(
                    "t",
                    [name],
                    SyntaxDef::Macro { args: vec![ArgDef::mandatory("text")] },
                    Arc::new(ElementSpec::new(format!("t.{name}")).with::<dyn InCopy>(aspect)),
                ));
            }
            build_language(inputs)
        }

        fn parse(lang: &BuiltLang, text: &str) -> crate::model::doc::Fragment {
            let source = Arc::new(Source::new(text).with_origin(FlmOrigin::none()));
            parse_fragment(lang, source, FragmentLayout::Inline, &ParseOptions::default()).expect("a parse")
        }

        /// `node` and its descendants, in document order.
        fn subtree<'t>(node: &NodeRef<'t, Flm>) -> Vec<NodeRef<'t, Flm>> {
            std::iter::once(*node).chain(node.descendants()).collect()
        }

        /// The element names of `node`'s subtree, `node` included, in document
        /// order.
        fn elements(node: &NodeRef<'_, Flm>) -> Vec<String> {
            subtree(node).iter().map(|node| node.ext().element.name.to_string()).collect()
        }

        #[test]
        fn a_copy_shown_again_copies_each_node_as_its_element_answers_at_every_depth() {
            let lang = language();
            let fragment = parse(&lang, r"a\gone{b}{c\held{d}}");
            let root = fragment.tree().root();
            let nodes: Vec<_> = root.children().iter().collect();
            let value = copy_run_into_value(&nodes, &root, ValueContent::Shown, GuardPolicy::StackBudget)
                .expect("copied");
            let copied: Vec<_> = value.root().children().iter().collect();
            // The text and the group are copied, keeping their spans; `\gone`
            // is not there at all.
            assert_eq!(copied.len(), 2);
            assert_eq!(copied[0].chars(), Some("a"));
            assert_eq!(copied[0].span(), nodes[0].span());
            assert!(copied[1].is_group());
            assert_eq!(copied[1].span(), nodes[2].span());
            // Inside the group, `\held` is one fresh node of the stand-in
            // element, at the original's span, holding no child and carrying
            // the payload; what `\held` held is not copied.
            let inner: Vec<_> = copied[1].children().iter().collect();
            assert_eq!(inner.len(), 2);
            let original = nodes[2].children().iter().nth(1).expect("the original");
            assert_eq!(inner[1].ext().element.name.as_str(), "t.stand-in");
            assert_eq!(inner[1].span(), original.span());
            assert_eq!(inner[1].child_count(), 0);
            let payload = inner[1].ext().payload.as_deref().expect("a payload");
            assert_eq!(payload.downcast_ref::<Named>().map(|named| named.0), Some("held"));
            assert!(!elements(&value.root()).iter().any(|name| name == "t.gone" || name == "t.held"));
        }

        #[test]
        fn a_copy_of_the_value_s_own_is_verbatim_whatever_the_elements_answer() {
            let lang = language();
            let fragment = parse(&lang, r"a\gone{b}{c\held{d}}");
            let root = fragment.tree().root();
            let nodes: Vec<_> = root.children().iter().collect();
            let value = copy_run_into_value(&nodes, &root, ValueContent::Own, GuardPolicy::StackBudget)
                .expect("copied");
            let originals: Vec<String> = nodes.iter().flat_map(elements).collect();
            let copied: Vec<String> = value.root().children().iter().flat_map(|node| elements(&node)).collect();
            assert_eq!(copied, originals);
            let spans: Vec<_> = value.root().descendants().map(|node| node.span().clone()).collect();
            let original_spans: Vec<_> =
                nodes.iter().flat_map(subtree).map(|node| node.span().clone()).collect();
            assert_eq!(spans, original_spans);
        }

        #[test]
        fn a_copy_shown_again_asks_the_pieces_of_a_synthesized_piece_and_stages_the_piece_as_given() {
            let lang = language();
            let fragment = parse(&lang, r"\held{x}\gone{y}");
            let root = fragment.tree().root();
            let nodes: Vec<_> = root.children().iter().collect();
            let spec = Arc::new(FlmSynthesizedSpec::new(Arc::new(ElementSpec::new("t.box"))));
            let boxed = SynthesizedPiece {
                spec,
                slot: "body",
                span: root.span().clone(),
                state: Arc::clone(root.parsing_state()),
                body: nodes.iter().copied().map(ValuePiece::Node).collect(),
                payload: None,
            };
            let value = copy_pieces_into_value(
                &[ValuePiece::Synthesized(&boxed)],
                &root,
                ValueContent::Shown,
                GuardPolicy::StackBudget,
            )
            .expect("copied");
            let node = value.root().children().iter().next().expect("the box");
            assert_eq!(node.ext().element.name.as_str(), "t.box");
            let body: Vec<String> = node.children().iter().map(|n| n.ext().element.name.to_string()).collect();
            assert_eq!(body, ["t.stand-in"]);
        }

        #[test]
        fn the_recursion_guard_answers_over_a_copy_shown_again() {
            let lang = language();
            let depth = 40;
            let text = format!("{}x{}", "{".repeat(depth), "}".repeat(depth));
            let fragment = parse(&lang, &text);
            let root = fragment.tree().root();
            let nodes: Vec<_> = root.children().iter().collect();
            let shown = copy_run_into_value(&nodes, &root, ValueContent::Shown, GuardPolicy::DepthLimit(10));
            assert!(matches!(shown, Err(CopyError::NestingTooDeep { .. })), "{shown:?}");
            let own = copy_run_into_value(&nodes, &root, ValueContent::Own, GuardPolicy::DepthLimit(10));
            assert!(matches!(own, Err(CopyError::NestingTooDeep { .. })), "{own:?}");
        }
    }
}
