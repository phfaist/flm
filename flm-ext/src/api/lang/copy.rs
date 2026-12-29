//! Mirrors [`flm_core::lang::copy`]: a value built from pieces.
//!
//! [`copy_pieces_into_value`] builds a synthesized value from value pieces
//! ([`ValuePiece`]): a node copied with its subtree, characters, a node of a
//! synthesized element around further pieces ([`SynthesizedPiece`]), a node of
//! a command of the language ([`CommandPiece`]), a node of an element that no
//! document writes and whose nodes take arguments ([`UnwrittenPiece`],
//! [`SyntaxDef::Unwritten`](crate::api::lang::mint::SyntaxDef::Unwritten)),
//! whose tack-on argument holds fields ([`FieldPiece`]), such as a heading
//! ([`heading_node`](crate::api::stdlib::features::headings::heading_node)). A
//! stage composes the content of a piece this way and writes it with
//! [`StageOut::piece`](crate::api::core::data::store::StageOut::piece). An
//! assembly stage composes a tree this way and adds it to the document as a
//! fragment ([`Fragment::new`](crate::api::model::doc::Fragment::new)): the
//! tree is a tree of the document, to which the rules of a value do not apply.
//! [`copy_run_into_value`](flm_core::lang::copy::copy_run_into_value) is not
//! mirrored: it is [`copy_pieces_into_value`] with every piece a node.
//!
//! A value an extension composes, and does not add to a document, follows the
//! rules of every value: a reference point inside it has no anchor, and a
//! numbered one shows the number of the point of the document it copies, or is
//! reported as an Error where it copies none (see
//! [`own_number`](flm_core::stdlib::features::numbering::own_number)).

use std::cell::{Cell, OnceCell};
use std::sync::Arc;

use flm_core::core::registry::FlmRegistry as CoreFlmRegistry;
use flm_core::lang::copy::{
    copy_pieces_into_value as core_copy_pieces_into_value, ArgumentPieces as CoreArgumentPieces,
    CommandPiece as CoreCommandPiece, CopyError, FieldPiece as CoreFieldPiece, SynthesizedPiece as CoreSynthesizedPiece,
    UnwrittenPiece as CoreUnwrittenPiece, ValuePiece as CoreValuePiece, WrittenPiece as CoreWrittenPiece,
};
use flm_core::lang::mint::FlmSynthesizedSpec;
use flm_core::lang::{guard, Flm, PresPayload};
use flm_core::techy::core::node::NodeRef;
use serde_json::Value;

use crate::adapter::node::TreeFacade;
use crate::adapter::payloads::DataPayload;
use crate::adapter::values::check_data;
use crate::api::core::registry::FlmRegistry;
use crate::api::techy::node::{Node, Tree};
use crate::runtime::ExtError;
use crate::sealed::Token;

pub use flm_core::lang::copy::ValueContent;

/// Mirrors [`WrittenPiece`](flm_core::lang::copy::WrittenPiece): one piece of
/// content as data: a node of a tree, or characters that are not a node of
/// their own. A [`FieldPiece`] holds the content of its arguments as such
/// pieces. What differs: the node is the extension API's [`Node`]; across a
/// binding `{"node": node}` or `{"text": text}`.
/// [`as_value_piece`](flm_core::lang::copy::WrittenPiece::as_value_piece) is
/// not mirrored: each variant is the [`ValuePiece`] of the same name, and
/// across a binding the two are written alike.
pub enum WrittenPiece<'t> {
    /// A node of a tree, shown as the content it is.
    Node(Box<dyn Node<'t> + 't>),
    /// Characters that are not a node of their own.
    Text(String),
}

/// Mirrors [`ValuePiece`](flm_core::lang::copy::ValuePiece): one part of the
/// content [`copy_pieces_into_value`] copies: a node, copied with its
/// subtree; characters that are not a node of their own; or a new node of a
/// synthesized element, of a command, or of an element that no document
/// writes and whose nodes take arguments, holding pieces of its own.
///
/// What differs: the piece owns what it holds (the node is the extension
/// API's [`Node`], of any tree the call can reach); across a binding `{"node":
/// node}`, `{"text": text}`, `{"synthesized": …}` ([`SynthesizedPiece`]),
/// `{"command": …}` ([`CommandPiece`]) or `{"unwritten": …}`
/// ([`UnwrittenPiece`]).
pub enum ValuePiece<'t> {
    /// A node of any tree, copied with its subtree as the copy's purpose says
    /// ([`ValueContent`]).
    Node(Box<dyn Node<'t> + 't>),
    /// Characters, added as one new text node with an empty span at the
    /// anchor's start (or at the start of the enclosing piece's span).
    Text(String),
    /// A new node of a synthesized element, holding the copy of its own pieces.
    Synthesized(SynthesizedPiece<'t>),
    /// A new node of a command of the language, whose arguments hold the
    /// copies of pieces.
    Command(CommandPiece<'t>),
    /// A new node of an element that no document writes and whose nodes take
    /// arguments, whose arguments hold the copies of pieces.
    Unwritten(UnwrittenPiece<'t>),
}

/// Mirrors [`SynthesizedPiece`](flm_core::lang::copy::SynthesizedPiece): a new
/// node of a synthesized element (an element declared with
/// [`SyntaxDef::Synthesized`](crate::api::lang::mint::SyntaxDef::Synthesized),
/// which no document writes) with one content slot, which holds the copy of
/// `body`.
///
/// What differs: the element is named (`flm-core`'s specification is looked
/// up in the registry by [`copy_pieces_into_value`]); the node takes the span
/// and the parsing state of the node `at`, or of the anchor where `at` is
/// `None` (a span and a parsing state have no form across the boundary); the
/// payload is data, carried as a [`DataPayload`], which the element's lowering
/// rule reads back with [`Node::payload`]. Across a binding `{"element",
/// "slot", "at"?, "body"?, "payload"?}`, `body` a list of pieces.
pub struct SynthesizedPiece<'t> {
    /// The name of the node's element.
    pub element: String,
    /// The name of the node's content slot, which holds the copy of `body`.
    pub slot: String,
    /// The node whose span and parsing state the new node takes (where a
    /// diagnostic about the node points); `None` for the anchor's.
    pub at: Option<Box<dyn Node<'t> + 't>>,
    /// The pieces the node holds, in order.
    pub body: Vec<ValuePiece<'t>>,
    /// The node's own data; `None` for a node that carries none.
    pub payload: Option<Value>,
}

/// Mirrors [`CommandPiece`](flm_core::lang::copy::CommandPiece): a new node
/// for a command of the language (`\emph{…}`, `\href{…}{…}`) whose arguments
/// hold value pieces: the node a parse of the command written with those
/// arguments would produce, carrying the command's element, so that it is
/// read, rewritten and lowered like the written command.
///
/// What differs: the piece is data, built field by field;
/// [`copy_pieces_into_value`] looks the command up as
/// [`CommandPiece::new`](flm_core::lang::copy::CommandPiece::new) does, under
/// the parsing state of the node `at`, or of the anchor where `at` is `None`,
/// and a command the language does not define there fails the call. Across a
/// binding `{"name", "at"?, "arguments"?}`, each argument a list of pieces or
/// `null`.
pub struct CommandPiece<'t> {
    /// The command's name without its backslash: `emph`.
    pub name: String,
    /// The node whose span and parsing state the new node takes, and under
    /// whose parsing state the command is looked up; `None` for the anchor's.
    pub at: Option<Box<dyn Node<'t> + 't>>,
    /// The pieces of each argument, in the order in which the command
    /// declares its arguments; `None`, or no entry past the end of the list,
    /// for an argument not provided. More entries than the command has
    /// arguments make the copy fail.
    pub arguments: Vec<Option<Vec<ValuePiece<'t>>>>,
}

/// Mirrors [`UnwrittenPiece`](flm_core::lang::copy::UnwrittenPiece): a new
/// node of an element that no document writes and whose nodes take arguments
/// ([`SyntaxDef::Unwritten`](crate::api::lang::mint::SyntaxDef::Unwritten)),
/// whose arguments hold value pieces or fields ([`ArgumentPieces`]). The node
/// carries the element value of the declaration, so that it is read,
/// rewritten, lowered and stored like a parsed node of the element.
///
/// What differs: the piece is data, built field by field; it names the
/// declaration by the feature that makes it, the element's name and the key,
/// which [`copy_pieces_into_value`] looks up as
/// [`UnwrittenPiece::new`](flm_core::lang::copy::UnwrittenPiece::new) does, and
/// a declaration that the language does not hold fails the call; the node takes
/// the span and the parsing state of the node `at`, or of the anchor where `at`
/// is `None`. Left out: the method
/// [`element`](flm_core::lang::copy::UnwrittenPiece::element), which answers
/// the element value that the node carries; the piece names its element in the
/// field `element`. Across a binding `{"owner", "element", "key", "at"?,
/// "arguments"?}`, each argument `{"content": pieces}`, `{"fields": fields}` or
/// `null`.
pub struct UnwrittenPiece<'t> {
    /// The feature that declares the element with the form
    /// [`SyntaxDef::Unwritten`](crate::api::lang::mint::SyntaxDef::Unwritten).
    pub owner: String,
    /// The name of the element.
    pub element: String,
    /// The key of the declaration.
    pub key: String,
    /// The node whose span and parsing state the new node takes (where a
    /// diagnostic about the node points); `None` for the anchor's.
    pub at: Option<Box<dyn Node<'t> + 't>>,
    /// The content of each argument, in the order in which the declaration
    /// lists its arguments; `None`, or no entry past the end of the list, for
    /// an argument not provided. More entries than the declaration has
    /// arguments make the copy fail.
    pub arguments: Vec<Option<ArgumentPieces<'t>>>,
}

/// Mirrors [`ArgumentPieces`](flm_core::lang::copy::ArgumentPieces): the
/// content of one argument of an [`UnwrittenPiece`]: value pieces, or the
/// fields of a tack-on argument. What differs: across a binding
/// `{"content": pieces}` or `{"fields": fields}`.
pub enum ArgumentPieces<'t> {
    /// The pieces of the argument, copied as direct children of the node.
    Content(Vec<ValuePiece<'t>>),
    /// The fields of a tack-on argument, each becoming the node of a field
    /// as a direct child of the node. A field that the argument does not
    /// declare makes the copy fail.
    Fields(Vec<FieldPiece<'t>>),
}

/// Mirrors [`FieldPiece`](flm_core::lang::copy::FieldPiece): a field node in
/// a tack-on argument of an [`UnwrittenPiece`]: the node that a parse
/// produces for a field macro written after a command, such as
/// `\label{sec:intro}` after a heading, whose arguments hold pieces of
/// content given as written pieces ([`WrittenPiece`]).
///
/// What differs: across a binding `{"name", "arguments"?}`, each argument a
/// list of written pieces or `null`. Left out: `new`, since the piece is
/// built field by field.
pub struct FieldPiece<'t> {
    /// The field's name without its backslash: `label`.
    pub name: String,
    /// The pieces of each of the field's arguments, in the order in which
    /// the field declares them; `None`, or no entry past the end of the list,
    /// for an argument not provided. More entries than the field has
    /// arguments make the copy fail.
    pub arguments: Vec<Option<Vec<WrittenPiece<'t>>>>,
}

/// Mirrors [`copy_pieces_into_value`](flm_core::lang::copy::copy_pieces_into_value):
/// copies `pieces` into a new value tree and returns it: a list node holding,
/// in order, a copy of each node with its subtree, a new text node for each
/// text, and a new node for each synthesized piece, command piece and unwritten
/// piece, holding the copy of that piece's own pieces. `anchor` supplies the
/// span and the parsing state where no piece has a place in a source; `content`
/// is the purpose of the copy.
///
/// What differs: the call takes the registry `registry`, which holds the
/// elements the synthesized pieces name, and whose language's guard policy
/// applies ([`StageCx::registry`](crate::api::core::run::StageCx::registry),
/// [`AssemblyCx::registry`](crate::api::core::assembly::AssemblyCx::registry));
/// the new tree is a façade, which a stage writes as the content of a piece
/// ([`StageOut::piece`](crate::api::core::data::store::StageOut::piece)), a
/// rule splices ([`Lowerer::splice`](crate::api::core::lowering::Lowerer::splice)),
/// and an assembly stage adds to the document as a fragment
/// ([`Fragment::new`](crate::api::model::doc::Fragment::new)). The copy runs
/// on a [worker thread](flm_core::lang::guard#the-worker-thread-requirement),
/// a new one where the calling thread is none.
///
/// # Errors
///
/// A synthesized piece names an element that no feature registers, or that
/// several register; a command piece names a command that the language does
/// not define under its parsing state; an unwritten piece names a
/// declaration that the language does not hold ([`ExtError::Argument`]). The
/// payload of a synthesized piece cannot cross as data (a floating-point
/// number, a reserved key): [`ExtError::Value`]. The copy fails (the content
/// nests too deeply, a command piece, an unwritten piece or a field piece has
/// more arguments than its declaration, a field piece names a field that its
/// argument does not declare): [`ExtError::Core`] of kind `copy`. No worker
/// thread can be made: [`ExtError::Core`] of kind `copy`.
pub fn copy_pieces_into_value(
    registry: &dyn FlmRegistry,
    pieces: &[ValuePiece<'_>],
    anchor: &dyn Node<'_>,
    content: ValueContent,
) -> Result<Box<dyn Tree>, ExtError> {
    let anchor = anchor.core_node_ref(Token::new());
    copy_with(registry.core_registry(Token::new()), pieces, &anchor, content)
}

/// [`copy_pieces_into_value`] with `flm-core`'s registry `registry`.
fn copy_with(
    registry: &CoreFlmRegistry,
    pieces: &[ValuePiece<'_>],
    anchor: &NodeRef<'_, Flm>,
    content: ValueContent,
) -> Result<Box<dyn Tree>, ExtError> {
    let counts = count(pieces);
    let arena = Arena {
        registry,
        anchor: *anchor,
        synthesized: (0..counts.synthesized).map(|_| OnceCell::new()).collect(),
        commands: (0..counts.commands).map(|_| OnceCell::new()).collect(),
        unwritten: (0..counts.unwritten).map(|_| OnceCell::new()).collect(),
        next: Cell::new(Counts::default()),
    };
    let core_pieces = arena.pieces(pieces)?;
    let guard = registry.lang().guard();
    let tree = guard::on_worker_thread(|| core_copy_pieces_into_value(&core_pieces, anchor, content, guard))
        .map_err(|error| ExtError::Core { kind: "copy".to_string(), detail: error.to_string(), data: Value::Null })?
        .map_err(copy_failed)?;
    Ok(Box::new(TreeFacade::new(tree)))
}

/// The error of an argument [`copy_pieces_into_value`] cannot take.
fn argument(detail: impl Into<String>) -> ExtError {
    ExtError::Argument { method: "copy_pieces_into_value".to_string(), detail: detail.into() }
}

/// The error of a copy that failed.
fn copy_failed(error: CopyError) -> ExtError {
    ExtError::Core { kind: "copy".to_string(), detail: error.to_string(), data: Value::Null }
}

/// A number of synthesized pieces, of command pieces and of unwritten
/// pieces.
#[derive(Debug, Clone, Copy, Default)]
struct Counts {
    synthesized: usize,
    commands: usize,
    unwritten: usize,
}

impl Counts {
    /// The sum of two counts.
    fn plus(self, other: Counts) -> Counts {
        Counts {
            synthesized: self.synthesized + other.synthesized,
            commands: self.commands + other.commands,
            unwritten: self.unwritten + other.unwritten,
        }
    }
}

/// The number of synthesized pieces, of command pieces and of unwritten
/// pieces in `pieces`, at every depth.
fn count(pieces: &[ValuePiece<'_>]) -> Counts {
    pieces.iter().fold(Counts::default(), |total, piece| {
        let inner = match piece {
            ValuePiece::Node(_) | ValuePiece::Text(_) => Counts::default(),
            ValuePiece::Synthesized(piece) => {
                let inner = count(&piece.body);
                Counts { synthesized: inner.synthesized + 1, ..inner }
            }
            ValuePiece::Command(piece) => {
                let inner = piece.arguments.iter().flatten().fold(Counts::default(), |sum, pieces| sum.plus(count(pieces)));
                Counts { commands: inner.commands + 1, ..inner }
            }
            ValuePiece::Unwritten(piece) => {
                let inner = piece.arguments.iter().flatten().fold(Counts::default(), |sum, argument| match argument {
                    ArgumentPieces::Content(pieces) => sum.plus(count(pieces)),
                    ArgumentPieces::Fields(_) => sum,
                });
                Counts { unwritten: inner.unwritten + 1, ..inner }
            }
        };
        total.plus(inner)
    })
}

/// The storage of the `flm-core` pieces that [`copy_pieces_into_value`]
/// builds: a `flm-core` piece refers to the synthesized, command and
/// unwritten pieces it holds, so each of those is placed, once built, in a
/// cell of its own, which lives as long as the copy. A piece is built after
/// the pieces it holds.
struct Arena<'n> {
    /// The registry that holds the elements of the synthesized pieces and the
    /// declarations of the unwritten pieces.
    registry: &'n CoreFlmRegistry,
    /// The anchor of the copy.
    anchor: NodeRef<'n, Flm>,
    /// One cell per synthesized piece.
    synthesized: Vec<OnceCell<CoreSynthesizedPiece<'n, 'n>>>,
    /// One cell per command piece.
    commands: Vec<OnceCell<CoreCommandPiece<'n, 'n>>>,
    /// One cell per unwritten piece.
    unwritten: Vec<OnceCell<CoreUnwrittenPiece<'n, 'n>>>,
    /// The index of the next free cell of each list.
    next: Cell<Counts>,
}

impl<'n> Arena<'n> {
    /// The `flm-core` pieces of `pieces`.
    fn pieces<'t: 'n>(&'n self, pieces: &'n [ValuePiece<'t>]) -> Result<Vec<CoreValuePiece<'n, 'n>>, ExtError> {
        pieces.iter().map(|piece| self.piece(piece)).collect()
    }

    /// The `flm-core` piece of `piece`.
    fn piece<'t: 'n>(&'n self, piece: &'n ValuePiece<'t>) -> Result<CoreValuePiece<'n, 'n>, ExtError> {
        Ok(match piece {
            ValuePiece::Node(node) => CoreValuePiece::Node(node.core_node_ref(Token::new())),
            ValuePiece::Text(text) => CoreValuePiece::Text(text),
            ValuePiece::Synthesized(piece) => {
                let body = self.pieces(&piece.body)?;
                let at = self.at(piece.at.as_deref());
                let element = match self.registry.element_value(&piece.element) {
                    Ok(Some(element)) => element,
                    Ok(None) => return Err(argument(format!("Unknown element ‘{}’ in a synthesized piece", piece.element))),
                    Err(error) => return Err(argument(error.to_string())),
                };
                let payload = match &piece.payload {
                    Some(value) => {
                        check_data(value)?;
                        Some(Arc::new(DataPayload(value.clone())) as Arc<dyn PresPayload>)
                    }
                    None => None,
                };
                let built = CoreSynthesizedPiece {
                    spec: Arc::new(FlmSynthesizedSpec::new(Arc::clone(element))),
                    slot: &piece.slot,
                    span: at.span().clone(),
                    state: Arc::clone(at.parsing_state()),
                    body,
                    payload,
                };
                CoreValuePiece::Synthesized(self.synthesized[self.take(|next| &mut next.synthesized)].get_or_init(|| built))
            }
            ValuePiece::Command(piece) => {
                let arguments = piece
                    .arguments
                    .iter()
                    .map(|argument| argument.as_ref().map(|pieces| self.pieces(pieces)).transpose())
                    .collect::<Result<Vec<_>, _>>()?;
                let at = self.at(piece.at.as_deref());
                let looked_up =
                    CoreCommandPiece::new(&piece.name, at.span().clone(), Arc::clone(at.parsing_state())).map_err(copy_failed)?;
                let Some(mut built) = looked_up else {
                    return Err(argument(format!("Unknown command ‘\\{}’ in a command piece", piece.name)));
                };
                built.arguments = arguments;
                CoreValuePiece::Command(self.commands[self.take(|next| &mut next.commands)].get_or_init(|| built))
            }
            ValuePiece::Unwritten(piece) => {
                let arguments = piece
                    .arguments
                    .iter()
                    .map(|argument| argument.as_ref().map(|argument| self.argument(argument)).transpose())
                    .collect::<Result<Vec<_>, _>>()?;
                let at = self.at(piece.at.as_deref());
                let looked_up = CoreUnwrittenPiece::new(
                    self.registry.lang(),
                    &piece.owner,
                    &piece.element,
                    &piece.key,
                    at.span().clone(),
                    Arc::clone(at.parsing_state()),
                );
                let Some(mut built) = looked_up else {
                    return Err(argument(format!(
                        "Unknown unwritten element ‘{}’ (key ‘{}’, feature ‘{}’) in an unwritten piece",
                        piece.element, piece.key, piece.owner
                    )));
                };
                built.arguments = arguments;
                CoreValuePiece::Unwritten(self.unwritten[self.take(|next| &mut next.unwritten)].get_or_init(|| built))
            }
        })
    }

    /// The `flm-core` content of the argument `argument` of an unwritten
    /// piece.
    fn argument<'t: 'n>(&'n self, argument: &'n ArgumentPieces<'t>) -> Result<CoreArgumentPieces<'n, 'n>, ExtError> {
        Ok(match argument {
            ArgumentPieces::Content(pieces) => CoreArgumentPieces::Content(self.pieces(pieces)?),
            ArgumentPieces::Fields(fields) => CoreArgumentPieces::Fields(
                fields
                    .iter()
                    .map(|field| {
                        let arguments = field
                            .arguments
                            .iter()
                            .map(|argument| argument.as_ref().map(|pieces| pieces.iter().map(written_piece).collect()))
                            .collect();
                        CoreFieldPiece::new(field.name.as_str(), arguments)
                    })
                    .collect(),
            ),
        })
    }

    /// The node whose span and parsing state a new node takes: `at`, or the
    /// anchor.
    fn at<'t: 'n>(&self, at: Option<&'n (dyn Node<'t> + 't)>) -> NodeRef<'n, Flm> {
        at.map_or(self.anchor, |node| node.core_node_ref(Token::new()))
    }

    /// The index of the next free cell of the list that `list` picks out of
    /// the counts, taken.
    fn take(&self, list: impl FnOnce(&mut Counts) -> &mut usize) -> usize {
        let mut next = self.next.get();
        let index = list(&mut next);
        let taken = *index;
        *index += 1;
        self.next.set(next);
        taken
    }
}

/// The `flm-core` written piece of `piece`.
fn written_piece<'n, 't: 'n>(piece: &'n WrittenPiece<'t>) -> CoreWrittenPiece<'n> {
    match piece {
        WrittenPiece::Node(node) => CoreWrittenPiece::Node(node.core_node_ref(Token::new())),
        WrittenPiece::Text(text) => CoreWrittenPiece::Text(text.clone()),
    }
}
