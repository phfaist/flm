//! The FLM specification types, of which every specification a parse can
//! resolve is one, and the element resolution they make possible.
//!
//! A specification tells techy's parser how to parse one command (see the
//! [module documentation](super)). techy resolves a command to a
//! `CallableSpec` trait object, and Rust can recover a concrete type from a
//! trait object only by testing for that type. So a specification can carry
//! an element only if it is one of a **closed list** of concrete types, each
//! holding its element. FLM builds every techy package and specification
//! provider itself ([`super::packages`]), so the list is exactly:
//!
//! - [`FlmCallable`], for a macro or a special character sequence. An inner
//!   specification does the parsing (techy's, built from the declared
//!   arguments, or the language's own for an unknown macro), and the element
//!   is held beside it.
//! - [`FlmEnvironment`], for an environment. Here the element is held by the
//!   *behavior* inside a techy `EnvironmentSpec`, because techy's handling of
//!   `\begin` reaches an environment's body behavior only through that
//!   concrete type; a wrapper around it would lose the body behavior without
//!   any error.
//! - [`FlmSynthesizedSpec`] and [`FlmPresentationSpec`], which are never
//!   parsed: the specifications of nodes that a program creates, of an
//!   element declared with no syntax and of a presentation tree (the tree
//!   that lowering builds), respectively.
//! - techy's own paragraph-break specification, which the parse driver puts
//!   on the node a blank line leaves behind.
//! - techy's specification of arguments recorded without an invocation
//!   (`StandaloneArgumentsSpec`), which techy's list parser creates for the
//!   node of each value of a key-value argument. Such a node receives the
//!   structural element
//!   [`KEY_VALS_VALUE`](crate::lang::structural::KEY_VALS_VALUE).
//!
//! A macro that no declaration defines resolves to an [`FlmCallable`] around
//! [`FlmUnknownMacroSpec`], and an environment that no declaration defines to
//! an [`FlmEnvironment`] around [`FlmUnknownEnvironmentBehavior`]. These are
//! the language's own two fallbacks, each reporting the name it could not
//! attribute to any feature; because of them, no specification of techy's own
//! ever reaches a node through a name lookup.
//!
//! [`resolve_element`] tests a node's specification against exactly this list.
//! It takes one test for every type except the environment, whose element is
//! held by the behavior inside techy's `EnvironmentSpec` and so takes two.
//!
//! The module also holds what a specification records of each argument's
//! declaration ([`ArgRecord`]: its layout, whether its content must be
//! movable, whether it is read as a list, and its mode), and the readers of
//! what a parsed node's specification records: [`arg_layout_of`],
//! [`arg_is_movable`], [`arg_is_key_vals`] and [`body_def_of`] for the
//! block-structure pass, and [`reads_text_in_math`] and
//! [`is_math_text_command`] for the writers of mathematics. The value of a key
//! of a key-value argument is an argument too: the specification of the command
//! that declares the list records it as well, and the same readers answer for
//! the node of a value. The crate's own `region_mode` is the one function that
//! says which mode a content region of a node has (the content of an argument or
//! of a body, the children of a group or of a container).

use std::any::Any;
use std::fmt;
use std::sync::Arc;

use techy::core::constructs::{
    ConstructParser, ConstructParserResult, EnvironmentBody, EnvironmentBodyParser, Invocation,
    ParseContext, StdInvocationParser, UnresolvableCommand,
};
use techy::core::node::{
    BuildId, CallableData, ChildRegion, NodeKind, NodeRef, ParsedArguments, ParsedSlots,
};
use techy::core::specs::{
    ArgumentSpec, CallableSpec, IntoCallableSpec, SpecProvenance, StandaloneArgumentsSpec,
};
use techy::core::token::{Token, TokenKind};
use techy::core::{FrameRole, ParsingState, ParsingStateDelta};
use techy::error::ParseError;
use techy::latexlike::{
    EnvironmentBehavior, EnvironmentInvocation, EnvironmentSpec, InvocationSyntaxData, MacroSpec,
    Mode, ParagraphBreakSpec, UnknownEnvironment,
};

use crate::model::element::ElementSpec;
use crate::lang::ext::FlmStateExt;
use crate::lang::flm::{Flm, FlmCallableType, FlmEvent, FlmGroupType};
use crate::lang::mint::decl::{ArgLayout, BodyDef};
use crate::lang::mint::opaque::OpaqueWrapperBodyParser;
use crate::lang::mint::parsers::FlmBodyParser;
use crate::lang::origin::FlmOrigin;

/// Returns the title of a traceback frame covering an FLM command: the
/// command's kind and name for the invocation (`unknown macro ‘\foo’`), and,
/// for an argument, its number counting from one and the command's name
/// (`argument 1 of ‘\foo’`).
fn frame_title(kind: &str, role: FrameRole, name: &str) -> String {
    match role {
        FrameRole::Argument { index } => format!("argument {} of ‘{}’", index + 1, name),
        _ => format!("{kind} ‘{name}’"),
    }
}

// --- argument records -----------------------------------------------------------------

/// What the specification of a command records of one argument's declaration
/// ([`ArgDef`](super::ArgDef)), for the [block-structure
/// pass](crate::lang::rewrites::blocks): the layout of its content, whether
/// its content must be movable, whether the argument is read as a list, and the
/// mode that the declaration states.
///
/// [`FlmCallable`] and [`FlmEnvironment`] hold one record per argument, in
/// argument order; [`arg_layout_of`], [`arg_is_movable`] and
/// [`arg_is_key_vals`] read them back from a parsed node. The default record,
/// for an argument past the end of the list, is inline, need not be movable,
/// is not read as a list and states no mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ArgRecord {
    /// How the block-structure pass lays out the argument's content: the
    /// declared layout ([`ArgDef::layout`](super::ArgDef::layout)), or inline
    /// where minting refused the declared one.
    pub layout: ArgLayout,
    /// Whether the argument's content must be [movable
    /// content](crate::guide::concepts_overview#movable-content), as declared
    /// with [`ArgDef::movable`](super::ArgDef::movable()); the block-structure
    /// pass checks it.
    pub movable: bool,
    /// Whether techy's list parser reads the argument: a key-value argument
    /// ([`ArgStdKind::KeyVals`](super::ArgStdKind::KeyVals)) or a
    /// comma-separated argument
    /// ([`ArgStdKind::CommaList`](super::ArgStdKind::CommaList)). The tree
    /// does not record which parser read an argument, so the reader of a list
    /// ([`key_vals_argument`](super::key_vals_argument)) and the
    /// block-structure pass ask this record.
    pub key_vals: bool,
    /// The mode in which the declaration reads the argument, or `None` where it
    /// keeps the mode of the place where the command is written: the declared
    /// mode ([`ArgDef::mode`](super::ArgDef::mode)), or text where the
    /// declaration states none and one of its state events
    /// ([`ArgDef::event`](super::ArgDef::event)) leaves mathematics.
    pub mode: Option<Mode>,
}

/// Returns the mode that the declaration of an argument or of an environment's
/// body states, from the declared mode `mode` and the declared state events
/// `events`: `mode`, or text where the declaration has no mode and one of the
/// events leaves mathematics; `None` where the declaration keeps the mode of the
/// place where the command is written.
///
/// The two events that leave mathematics are [`FlmEvent::ExitMathContext`] and
/// [`FlmEvent::StandardState`]: the standard state of a parse is in text mode.
pub(crate) fn declared_mode(mode: Option<Mode>, events: &[FlmEvent]) -> Option<Mode> {
    let leaves_math = |event: &FlmEvent| match event {
        FlmEvent::ExitMathContext | FlmEvent::StandardState => true,
        FlmEvent::StandardScope => false,
    };
    mode.or_else(|| events.iter().any(leaves_math).then_some(Mode::Text))
}

/// What the specification of a construct records of a list: of an argument
/// that is a key-value argument
/// ([`ArgStdKind::KeyVals`](super::ArgStdKind::KeyVals)) or a comma-separated
/// argument ([`ArgStdKind::CommaList`](super::ArgStdKind::CommaList)), or of
/// the value of a key that is itself such a list.
///
/// The reader of a list, techy's list parser, holds the specifications of its
/// values without exposing them, so minting records them beside the reader. The
/// record of a value is found from its node ([`arg_record_of`]). A program that
/// adds an entry to a list takes from here what the parser would record for the
/// entry ([`list_at`]).
#[derive(Clone)]
pub(crate) struct ListRecord {
    /// The opening and the closing delimiter of the list.
    pub(crate) delimiters: (char, char),
    /// Whether the argument also takes a [plain
    /// form](super::ArgStdKind::KeyVals::plain_form).
    pub(crate) plain_form: bool,
    /// The values of the keys, or `None` for a comma-separated argument, whose
    /// entries have no value.
    pub(crate) values: Option<ListValues>,
}

impl ListRecord {
    /// Returns the record of the value whose argument specification is `spec`,
    /// a value of this list or of a list that is itself the value of a key.
    fn value_with(&self, spec: &Arc<ArgumentSpec<Flm>>) -> Option<&ValueRecord> {
        let ListValues { declared, other, .. } = self.values.as_ref()?;
        declared.iter().chain([&**other]).find_map(|value| {
            if Arc::ptr_eq(&value.spec, spec) {
                return Some(value);
            }
            value.list.as_ref()?.value_with(spec)
        })
    }
}

/// The values of the keys of a key-value argument ([`ListRecord`]).
#[derive(Clone)]
pub(crate) struct ListValues {
    /// The value of each key that the argument declares. Its argument
    /// specification has the name of the key.
    pub(crate) declared: Vec<ValueRecord>,
    /// The value of every other key.
    pub(crate) other: Box<ValueRecord>,
    /// Whether a use may write a key that is not declared
    /// ([`ArgStdKind::KeyVals::additional_keys`](super::ArgStdKind::KeyVals::additional_keys)).
    pub(crate) additional_keys: bool,
}

impl ListValues {
    /// Returns the record of the value of the key `key`.
    pub(crate) fn of(&self, key: &str) -> &ValueRecord {
        self.declared.iter().find(|value| value.spec.name.as_deref() == Some(key)).unwrap_or(&self.other)
    }
}

/// What the specification of a construct records of the value of a key of a
/// key-value argument.
///
/// The node of a value records the argument specification that minting built
/// for the value, and its own specification names the construct's
/// specification as its owner.
#[derive(Clone)]
pub(crate) struct ValueRecord {
    /// The argument specification of the value, as the list's reader holds
    /// it.
    pub(crate) spec: Arc<ArgumentSpec<Flm>>,
    /// The record of the value's declaration; the default record for the value
    /// of a key that the argument does not declare.
    pub(crate) record: ArgRecord,
    /// Whether the content of the value is kept as typed: the declaration asks
    /// for an opaque wrapper ([`ArgDef::opaque_wrapper`](super::ArgDef::opaque_wrapper)),
    /// or its kind reads content that is kept as typed.
    pub(crate) as_typed: bool,
    /// The record of the list that the value is, or `None` for a value that is
    /// no list.
    pub(crate) list: Option<ListRecord>,
}

/// A list among the arguments of a node, as [`list_at`] returns it.
#[derive(Clone, Copy)]
pub(crate) struct ListArgument<'t> {
    /// The specification of the construct whose declaration describes the
    /// list, which owns the specifications of the values of the list.
    pub(crate) owner: &'t Arc<dyn CallableSpec<Flm>>,
    /// The record of the list.
    pub(crate) record: &'t ListRecord,
}

/// What the specification of a construct records of one [tack-on
/// field](super::TackOnField) of one of its arguments: the position of the
/// tack-on argument, the field's name, and the field's specification, which
/// minting holds in the fields package.
///
/// techy's reader of a tack-on argument holds the specifications of its
/// fields without exposing them, so minting records them beside the reader:
/// [`FlmCallable`] and [`FlmEnvironment`] hold one record per field, and
/// [`field_spec_of`] reads them. A program that builds a field node
/// ([`FieldPiece`](crate::lang::copy::FieldPiece)) takes the field's
/// specification from there, so that the node records the specification that
/// a parse of the field records.
#[derive(Clone)]
pub(crate) struct FieldRecord {
    /// The position of the tack-on argument among the construct's arguments,
    /// counting from zero.
    pub(crate) index: usize,
    /// The field's name, without the escape character.
    pub(crate) name: String,
    /// The field's specification.
    pub(crate) spec: Arc<dyn CallableSpec<Flm>>,
}

/// Returns the specification of the field `name` of the tack-on argument at
/// position `index` of a construct whose specification is `spec`, or `None`
/// when `spec` records no such field: `spec` is not one of FLM's
/// specifications of a macro or an environment, the argument at `index` is
/// not a tack-on argument, or the argument declares no field of that name.
pub(crate) fn field_spec_of<'s>(
    spec: &'s dyn CallableSpec<Flm>,
    index: usize,
    name: &str,
) -> Option<&'s Arc<dyn CallableSpec<Flm>>> {
    let any = spec as &dyn Any;
    let fields = if let Some(callable) = any.downcast_ref::<FlmCallable>() {
        &callable.fields
    } else {
        let environment = any.downcast_ref::<EnvironmentSpec<Flm>>()?;
        &(environment.behavior() as &dyn Any).downcast_ref::<FlmEnvironment>()?.fields
    };
    fields.iter().find(|field| field.index == index && field.name == name).map(|field| &field.spec)
}

// --- macros and specials --------------------------------------------------------------

/// The specification FLM registers for every macro and every special character
/// sequence: an inner specification that does the parsing, plus the element the
/// nodes carry.
///
/// Every method of techy's `CallableSpec` is passed to the inner specification
/// (the arguments, whether content is required, the invocation parser, the
/// frame titles), so a specification wrapped here parses exactly as it would
/// unwrapped. Only what the node records changes: the node's specification is
/// this value, which [`resolve_element`] recognizes.
///
/// Besides the element, it records each argument's [`ArgRecord`] (its declared
/// layout, whether its content must be movable, whether it is read as a list,
/// and its declared mode), which the [block-structure
/// pass](crate::lang::rewrites::blocks) reads back, for instance through
/// [`arg_layout_of`], [`arg_is_movable`] and [`arg_is_key_vals`].
/// When minting builds it, it also records the lists among its arguments, with
/// the same facts of the value of each key, and the specification of each tack-on
/// field of its arguments. Minting creates these values
/// ([`mint_packages`](super::mint_packages)), for a written command and for
/// an element that no document writes and whose nodes take arguments
/// ([`SyntaxDef::Unwritten`](super::SyntaxDef::Unwritten)); a serialized tree
/// refers to each by identity and reads it back as the value that minting
/// built ([`crate::lang::serialize`]). A caller that builds techy
/// packages by hand, outside minting, wraps its specifications with
/// [`FlmCallable::new`] so that their nodes carry an element.
pub struct FlmCallable {
    syntax: Arc<dyn CallableSpec<Flm>>,
    element: Arc<ElementSpec>,
    arg_records: Vec<ArgRecord>,
    fields: Vec<FieldRecord>,
    /// The record of each argument that is a list, in argument order.
    lists: Vec<Option<ListRecord>>,
    provenance: Option<SpecProvenance<Flm>>,
}

impl FlmCallable {
    /// Wraps `syntax` so that the nodes it produces carry `element`.
    ///
    /// `M` is techy's marker type for converting a specification given by
    /// value or already shared; a caller never writes it.
    ///
    /// Every argument has the default [`ArgRecord`] (inline, need not be
    /// movable) until [`with_arg_records`](FlmCallable::with_arg_records) sets
    /// the records.
    pub fn new<M>(syntax: impl IntoCallableSpec<Flm, M>, element: Arc<ElementSpec>) -> FlmCallable {
        FlmCallable {
            syntax: syntax.into_callable_spec(),
            element,
            arg_records: Vec::new(),
            fields: Vec::new(),
            lists: Vec::new(),
            provenance: None,
        }
    }

    /// Builder: sets the record of each argument, in argument order. An
    /// argument past the end of the list has the default record.
    pub fn with_arg_records(mut self, records: Vec<ArgRecord>) -> FlmCallable {
        self.arg_records = records;
        self
    }

    /// Builder: sets the records of the tack-on fields of the arguments.
    pub(crate) fn with_fields(mut self, fields: Vec<FieldRecord>) -> FlmCallable {
        self.fields = fields;
        self
    }

    /// Builder: sets the record of each argument that is a list, in argument
    /// order.
    pub(crate) fn with_lists(mut self, lists: Vec<Option<ListRecord>>) -> FlmCallable {
        self.lists = lists;
        self
    }

    /// Builder: sets the provenance stamp ([`SpecProvenance`]) that the techy
    /// package this specification is inserted into issued for it. The stamp
    /// records that package and the key the specification is held under, so a
    /// serialized tree ([`crate::lang::serialize`]) refers to the
    /// specification by that key and finds the same value again when it is
    /// read back.
    pub fn with_provenance(mut self, provenance: SpecProvenance<Flm>) -> FlmCallable {
        self.provenance = Some(provenance);
        self
    }

    /// Returns the inner specification that does the parsing.
    pub fn syntax(&self) -> &Arc<dyn CallableSpec<Flm>> {
        &self.syntax
    }

    /// Returns the element every node of this specification carries.
    pub fn element(&self) -> &Arc<ElementSpec> {
        &self.element
    }

    /// Returns the record of each argument, in argument order; an argument
    /// past the end has the default record. [`arg_layout_of`] and
    /// [`arg_is_movable`] read it off a parsed node.
    pub fn arg_records(&self) -> &[ArgRecord] {
        &self.arg_records
    }
}

impl fmt::Debug for FlmCallable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FlmCallable")
            .field("element", &self.element.name)
            .field("syntax", &self.syntax)
            .finish()
    }
}

impl CallableSpec<Flm> for FlmCallable {
    fn arguments(&self) -> &[Arc<ArgumentSpec<Flm>>] {
        self.syntax.arguments()
    }

    fn requires_content(&self) -> bool {
        self.syntax.requires_content()
    }

    fn make_invocation_parser<'a>(
        &'a self,
        invocation: Invocation<'a, Flm>,
    ) -> Result<Box<dyn ConstructParser<Flm, Output = BuildId> + 'a>, ParseError<FlmOrigin>> {
        self.syntax.make_invocation_parser(invocation)
    }

    fn stack_frame_title(&self, role: FrameRole, name: &str) -> String {
        self.syntax.stack_frame_title(role, name)
    }

    fn provenance(&self) -> Option<&SpecProvenance<Flm>> {
        self.provenance.as_ref()
    }
}

// --- environments ---------------------------------------------------------------------

/// The behavior FLM registers for every environment, wrapped in a techy
/// `EnvironmentSpec` by [`FlmEnvironment::into_spec`].
///
/// It holds the declared arguments; the change of parsing state the body is
/// read under, when the declaration asks for a mode, scoped packages or state
/// events ([`BodyDef::events`]); the
/// element the nodes carry; the [`ArgRecord`] of each argument (its declared
/// layout, whether its content must be movable, whether it is read as a list,
/// and its declared mode); when minting builds it, the lists among its
/// arguments, with the same facts of the value of each key, and the specification
/// of each tack-on field of its arguments; and the body declaration, whose
/// [parser](BodyDef::parser), when it declares one, reads the body (a verbatim
/// body is read this way). The [block-structure
/// pass](crate::lang::rewrites::blocks) reads the records and the body
/// declaration back, for instance through [`arg_layout_of`], [`arg_is_movable`],
/// [`arg_is_key_vals`] and [`body_def_of`].
///
/// The element is held here, by the behavior, rather than by a specification
/// of its own: see the [module documentation](self) for the reason.
pub struct FlmEnvironment {
    arguments: Vec<Arc<ArgumentSpec<Flm>>>,
    arg_records: Vec<ArgRecord>,
    fields: Vec<FieldRecord>,
    /// The record of each argument that is a list, in argument order.
    lists: Vec<Option<ListRecord>>,
    body_delta: Option<ParsingStateDelta<Flm>>,
    element: Arc<ElementSpec>,
    body: BodyDef,
}

impl FlmEnvironment {
    /// Creates an environment behavior with the given arguments, element and
    /// body declaration, no change of parsing state for the body, and every
    /// argument with the default [`ArgRecord`] (inline, need not be movable)
    /// until [`with_arg_records`](FlmEnvironment::with_arg_records) sets the
    /// records. The body is read by the body declaration's parser, or the
    /// ordinary way when it declares none.
    pub fn new(
        arguments: Vec<Arc<ArgumentSpec<Flm>>>,
        element: Arc<ElementSpec>,
        body: BodyDef,
    ) -> FlmEnvironment {
        FlmEnvironment {
            arguments,
            arg_records: Vec::new(),
            fields: Vec::new(),
            lists: Vec::new(),
            body_delta: None,
            element,
            body,
        }
    }

    /// Builder: sets the record of each argument, in argument order. An
    /// argument past the end of the list has the default record.
    pub fn with_arg_records(mut self, records: Vec<ArgRecord>) -> FlmEnvironment {
        self.arg_records = records;
        self
    }

    /// Builder: sets the records of the tack-on fields of the arguments.
    pub(crate) fn with_fields(mut self, fields: Vec<FieldRecord>) -> FlmEnvironment {
        self.fields = fields;
        self
    }

    /// Builder: sets the record of each argument that is a list, in argument
    /// order.
    pub(crate) fn with_lists(mut self, lists: Vec<Option<ListRecord>>) -> FlmEnvironment {
        self.lists = lists;
        self
    }

    /// Builder: sets the change of parsing state the body is read under.
    pub fn with_body_delta(mut self, delta: ParsingStateDelta<Flm>) -> FlmEnvironment {
        self.body_delta = Some(delta);
        self
    }

    /// Wraps this behavior in a techy `EnvironmentSpec`: the value that is
    /// registered in a techy package, and the only type through which techy's
    /// handling of `\begin` reaches a body behavior.
    pub fn into_spec(self) -> EnvironmentSpec<Flm> {
        EnvironmentSpec::from_behavior(Arc::new(self))
    }

    /// Returns the element every node of this environment carries.
    ///
    /// [`element_of_spec`] finds it from the registered specification.
    pub fn element(&self) -> &Arc<ElementSpec> {
        &self.element
    }

    /// Returns the body declaration.
    pub fn body(&self) -> &BodyDef {
        &self.body
    }

    /// Returns the record of each argument, in argument order; an argument
    /// past the end has the default record. [`arg_layout_of`] and
    /// [`arg_is_movable`] read it off a parsed node.
    pub fn arg_records(&self) -> &[ArgRecord] {
        &self.arg_records
    }
}

impl fmt::Debug for FlmEnvironment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FlmEnvironment")
            .field("element", &self.element.name)
            .field("arguments", &self.arguments.len())
            .field("body", &self.body)
            .finish_non_exhaustive()
    }
}

impl EnvironmentBehavior<Flm> for FlmEnvironment {
    /// The declared arguments.
    fn arguments(&self) -> &[Arc<ArgumentSpec<Flm>>] {
        &self.arguments
    }

    /// Returns the change of parsing state the body declaration asks for, if
    /// any, and never the body parser's own: the declaration's mode, scoped
    /// packages and state events apply around any parser that reads the body.
    fn body_state_delta(
        &self,
        _invocation: EnvironmentInvocation<'_, Flm>,
    ) -> Result<Option<ParsingStateDelta<Flm>>, ParseError<FlmOrigin>> {
        Ok(self.body_delta.clone())
    }

    /// Returns the body parser of the body declaration's
    /// [parser](BodyDef::parser), or else the ordinary body parser; when the
    /// body declaration asks for an opaque wrapper
    /// ([`BodyDef::opaque_wrapper`]), that parser wrapped so that the body's
    /// content is placed under one.
    fn make_body_parser<'p>(
        &'p self,
        invocation: EnvironmentInvocation<'p, Flm>,
    ) -> Box<dyn ConstructParser<Flm, Output = EnvironmentBody<Flm>> + 'p> {
        let parser: Box<dyn ConstructParser<Flm, Output = EnvironmentBody<Flm>> + 'p> =
            match &self.body.parser {
                Some(parser) => parser.make_body_parser(invocation),
                // The preset's default body handling, as its documentation constructs
                // it: content up to and including the rigid `\end{name}` terminator.
                None => Box::new(
                    EnvironmentBodyParser::new(
                        invocation.trigger_span.clone(),
                        invocation.name,
                        invocation.end_command_name,
                        FlmGroupType::Content,
                    )
                    .with_invocation_name_span(invocation.name_span),
                ),
            };
        if self.body.opaque_wrapper {
            Box::new(OpaqueWrapperBodyParser::new(parser))
        } else {
            parser
        }
    }
}

/// Returns whether `node` is a construct of mathematics that reads a content
/// region of its own (an argument's content, or the content of a node slot:
/// techy's `ParsedSlot`, a part of a node's content outside its arguments, such
/// as an environment's body) in **text** mode: the form of a text command such
/// as `\text{…}`, whose argument is document content although it is written
/// inside a formula.
///
/// The node itself must be in math mode, so a text-mode node inside a
/// verbatim region is never counted.
///
/// The mode of a region is that of what holds its content, such as the braces of
/// `\text{…}`, whatever content the template of a user definition placed there.
/// Where the node itself holds the content (an argument without braces, as in
/// `\text x`), it is the mode that the declaration of the argument states, or
/// without one the mode of the node. A region with no nodes at all
/// (`\text{}` written inside a formula) returns `false` and is carried over as
/// written; an empty region holds nothing to lay out.
///
/// The [block-structure pass](crate::lang::rewrites::blocks) uses it to find
/// the parts of a formula that hold document content, which it lays out like
/// any other content. A declaration asks for text mode with
/// [`ArgDef::mode`](super::ArgDef::mode) or
/// [`BodyDef::mode`](super::BodyDef::mode); this function reads the result
/// back off a parsed node. [`is_math_text_command`] excludes fields
/// and the values of keys; the writers of mathematics use that function.
pub fn reads_text_in_math(node: &NodeRef<'_, Flm>) -> bool {
    if node.parsing_state().mode() != Mode::Math {
        return false;
    }
    let Some(callable) = node.callable() else {
        return false;
    };
    let is_text = |region| region_mode(node, region) == Mode::Text;
    (0..callable.arguments.len()).any(|index| {
        node.argument_content_nodes(index).is_some_and(|content| !content.is_empty())
            && is_text(ContentRegion::Argument(index))
    }) || (0..callable.slots.len()).any(|index| {
        node.slot_content_nodes(index).is_some_and(|content| !content.is_empty())
            && is_text(ContentRegion::Slot(index))
    })
}

/// One content region of a node, named by its place in the node (see [content
/// regions](crate::lang::rewrites::blocks)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ContentRegion {
    /// The children of a group or of a container node. The top level of a tree
    /// is the children of its root, which is a container.
    Children,
    /// The content of a callable's argument at this position, counting from
    /// zero.
    Argument(usize),
    /// The content of a callable's node slot at this position (techy's
    /// `ParsedSlot`, a part of a node's content outside its arguments, such as
    /// an environment's body), counting from zero.
    Slot(usize),
}

impl ContentRegion {
    /// Returns the argument or the node slot of the callable `owner` that holds
    /// `node`, a descendant of `owner`, as content, or `None` when none does (or
    /// `owner` is not a callable).
    pub(crate) fn holding(owner: &NodeRef<'_, Flm>, node: &NodeRef<'_, Flm>) -> Option<ContentRegion> {
        let callable = owner.callable()?;
        let index = u32::try_from(node.id().index()).ok()?;
        let holds = |region: &ChildRegion| region.content_range().contains(&index);
        let argument = callable
            .arguments
            .iter()
            .position(|argument| argument.region.as_ref().is_some_and(holds));
        let slot = || callable.slots.iter().position(|slot| holds(&slot.region));
        argument.map(ContentRegion::Argument).or_else(|| slot().map(ContentRegion::Slot))
    }
}

/// Returns the mode of the content region `region` of `node`: the mode of what
/// holds the content, and never that of the nodes in it.
///
/// - A mathematics group holds mathematics.
/// - Any other group, and a container node, has the parsing state of the content
///   that it holds, and so its mode. These are the root of a tree, a `{…}` group,
///   the delimiters or the opaque wrapper of an argument, and the container of an
///   environment's body, which is read under the declaration of the body. A node
///   that is created around content takes a state of the mode of the region in which
///   the content stands ([`state_in_mode`]): a paragraph, and the root of a value
///   that is built from copies of nodes
///   ([`copy_pieces_into_value`](crate::lang::copy::copy_pieces_into_value)).
/// - A callable that holds the content of an argument or of a body directly, such as
///   that of an argument without braces, has the parsing state of the place where
///   it is written. The region has the mode that its declaration states
///   ([`ArgRecord::mode`], [`BodyDef::mode`]), or without one the mode of the
///   callable.
///
/// The nodes of the region can differ from it: the template of a user definition can
/// place content there that was read in the other mode, and those nodes keep their
/// parsing states.
pub(crate) fn region_mode(node: &NodeRef<'_, Flm>, region: ContentRegion) -> Mode {
    let callable = node.callable();
    let (content, declared) = match region {
        ContentRegion::Children => (None, None),
        ContentRegion::Argument(index) => (
            callable.and_then(|callable| callable.arguments.get(index)?.region.as_ref()),
            arg_record_of(node, index).and_then(|record| record.mode),
        ),
        ContentRegion::Slot(index) => (
            callable.and_then(|callable| Some(&callable.slots.get(index)?.region)),
            body_def_of(node).and_then(|body| declared_mode(body.mode, &body.events)),
        ),
    };
    let holder = content.and_then(|content| node.tree().get(content.content_parent()));
    if let Some(holder) = holder.filter(|holder| holder.id() != node.id()) {
        return region_mode(&holder, ContentRegion::Children);
    }
    declared.unwrap_or_else(|| match node.group_type() {
        Some(FlmGroupType::Math(_)) => Mode::Math,
        _ => node.parsing_state().mode(),
    })
}

/// Returns the mode of the content region in which `node` stands: that of what holds
/// `node` ([`region_mode`]), which the node's own mode can differ from. For a node
/// that nothing holds (the root of a tree, or a node that a
/// [hook](crate::lang::rewrites::blocks::BlockStructure) creates), it is the node's
/// own mode.
pub(crate) fn mode_around(node: &NodeRef<'_, Flm>) -> Mode {
    let Some(holder) = node.parent() else {
        return node.parsing_state().mode();
    };
    let region = ContentRegion::holding(&holder, node).unwrap_or(ContentRegion::Children);
    region_mode(&holder, region)
}

/// Returns the parsing state of a node that is created around content, where the
/// content stands in a region of the mode `mode`. The state is the first one with
/// this mode among `states`, the states of the nodes of the content in order, and
/// those of the nodes around `node`, one of these nodes, from the innermost outwards.
/// `None` when none has it.
///
/// The state of the first node of the content does not serve in every case, since the
/// template of a user definition can place content there that was read in the other
/// mode.
pub(crate) fn state_in_mode(
    mode: Mode,
    states: impl IntoIterator<Item = Arc<ParsingState<Flm>>>,
    node: &NodeRef<'_, Flm>,
) -> Option<Arc<ParsingState<Flm>>> {
    let around = std::iter::successors(node.parent(), NodeRef::parent)
        .map(|holder| Arc::clone(holder.parsing_state()));
    states.into_iter().chain(around).find(|state| state.mode() == mode)
}

/// Returns whether `node` is a **text command of mathematics**: a construct
/// that reads a region of its own in text mode ([`reads_text_in_math`]) and is
/// content where it is written, such as `\text{…}` and the other text commands
/// of math mode.
///
/// A [field](crate::lang::structural::FIELD) is not one, although it may read a region of its own
/// in text mode: a field is data of the construct that holds it, not content
/// at the place where it is written. `\tag{…}` reads its text in text mode,
/// and the equation line it belongs to reads the field and renders that text;
/// a writer of mathematics that reaches a field writes it back as it was
/// typed.
///
/// The value of a key of a key-value argument ([`is_key_vals_value`]) is not
/// one either, for the same reason: a key may declare that its value is read
/// in text mode, but the value is data of the construct that takes the list. A
/// writer of mathematics writes it back as it was typed.
///
/// A writer of mathematics tests each node it reaches with this function: the
/// HTML rules for mathematics and the recomposition of mathematics both use it
/// to find what, inside a formula, is document content.
pub fn is_math_text_command(node: &NodeRef<'_, Flm>) -> bool {
    reads_text_in_math(node) && super::field_name(node).is_none() && !is_key_vals_value(node)
}

/// Returns the body declaration of `node`'s environment, or `None` when `node`
/// is not a node of an FLM environment.
///
/// The [block-structure pass](crate::lang::rewrites::blocks) reads it to
/// decide how to lay out an environment's body. The declaration is recorded by
/// the node's specification, so the result is the same on a tree read back from
/// serialized form.
pub fn body_def_of<'t>(node: &NodeRef<'t, Flm>) -> Option<&'t BodyDef> {
    let spec = node.spec()?;
    let environment = (&**spec as &dyn Any).downcast_ref::<EnvironmentSpec<Flm>>()?;
    let behavior = (environment.behavior() as &dyn Any).downcast_ref::<FlmEnvironment>()?;
    Some(&behavior.body)
}

/// Returns the declared [layout](ArgLayout) of `node`'s argument at position
/// `index` (counting from zero, in the order the arguments are written), or
/// `None` when `node` is not an FLM macro, special character sequence or
/// environment, or has no argument at that position.
///
/// `node` may also be the node of a value of a key-value argument
/// ([`is_key_vals_value`]), whose one argument, at position 0, is the value:
/// the answer is then the layout declared for the key, or
/// [`ArgLayout::Inline`] for a key that the argument does not declare.
///
/// An argument for which the declaration gave no layout is
/// [`ArgLayout::Inline`]. The node's specification carries the layout, so the
/// result is the same on a tree read back from serialized form.
///
/// This is the counterpart of [`body_def_of`] for arguments: the
/// [block-structure pass](crate::lang::rewrites::blocks) reads it to decide how to
/// lay out each argument's content.
pub fn arg_layout_of(node: &NodeRef<'_, Flm>, index: usize) -> Option<ArgLayout> {
    arg_record_of(node, index).map(|record| record.layout)
}

/// Returns whether `node`'s argument at position `index` (counting from zero,
/// in the order the arguments are written) is declared movable
/// ([`ArgDef::movable`](super::ArgDef::movable())): whether its content must
/// be [movable content](crate::guide::concepts_overview#movable-content).
/// `false` when `node` is not an FLM macro, special character sequence or
/// environment, or has no argument at that position.
///
/// `node` may also be the node of a value of a key-value argument
/// ([`is_key_vals_value`]), whose one argument, at position 0, is the value:
/// the answer is then whether the value of the key is declared movable, and
/// `false` for a key that the argument does not declare.
///
/// The node's specification carries the mark, as it carries the layout that
/// [`arg_layout_of`] reads, so the result is the same on a tree read back
/// from serialized form. The [block-structure
/// pass](crate::lang::rewrites::blocks) reads it to find the arguments whose
/// content it checks.
pub fn arg_is_movable(node: &NodeRef<'_, Flm>, index: usize) -> bool {
    arg_record_of(node, index).is_some_and(|record| record.movable)
}

/// Returns whether techy's list parser read `node`'s argument at position
/// `index` (counting from zero, in the order the arguments are written): a
/// key-value argument ([`ArgStdKind::KeyVals`](super::ArgStdKind::KeyVals)) or
/// a comma-separated argument
/// ([`ArgStdKind::CommaList`](super::ArgStdKind::CommaList)). `false` when
/// `node` is not an FLM macro, special character sequence or environment, or
/// has no argument at that position.
///
/// `node` may be the node of a value of a key-value argument, whose one
/// argument is the value: the answer is then whether the value is itself such
/// a list.
///
/// The node's specification carries the answer, as it carries the layout that
/// [`arg_layout_of`] reads. techy's reader of a recorded list is to be called
/// only for an argument that its list parser read, and the tree does not
/// record which parser read an argument, so the reader of a list
/// ([`key_vals_argument`](super::key_vals_argument)) and the [block-structure
/// pass](crate::lang::rewrites::blocks) ask this function first.
pub fn arg_is_key_vals(node: &NodeRef<'_, Flm>, index: usize) -> bool {
    arg_record_of(node, index).is_some_and(|record| record.key_vals)
}

/// Returns whether `node` is the node of a value of a key-value argument: a
/// callable node with an empty name whose one argument is the value, which
/// techy's list parser records for a key written with `=`. Such a node
/// carries the structural element
/// [`KEY_VALS_VALUE`](crate::lang::structural::KEY_VALS_VALUE).
///
/// The node is recognized by the type of its specification, techy's
/// specification of arguments recorded without an invocation.
pub fn is_key_vals_value(node: &NodeRef<'_, Flm>) -> bool {
    node.spec().is_some_and(|spec| (&**spec as &dyn Any).is::<StandaloneArgumentsSpec<Flm>>())
}

/// The records that the specification `spec` of a construct holds, in argument
/// order: of its arguments, and of those of them that are lists. `None` when
/// `spec` is not one of FLM's specifications of a macro, a special character
/// sequence or an environment.
fn records_of(spec: &dyn CallableSpec<Flm>) -> Option<(&[ArgRecord], &[Option<ListRecord>])> {
    let any = spec as &dyn Any;
    if let Some(callable) = any.downcast_ref::<FlmCallable>() {
        return Some((&callable.arg_records, &callable.lists));
    }
    let environment = any.downcast_ref::<EnvironmentSpec<Flm>>()?;
    let behavior = (environment.behavior() as &dyn Any).downcast_ref::<FlmEnvironment>()?;
    Some((&behavior.arg_records, &behavior.lists))
}

/// The record of the value whose argument specification is `spec`, a value of one of
/// `lists` or of a list that is itself the value of a key.
fn value_in<'s>(
    lists: &'s [Option<ListRecord>],
    spec: &Arc<ArgumentSpec<Flm>>,
) -> Option<&'s ValueRecord> {
    lists.iter().flatten().find_map(|list| list.value_with(spec))
}

/// Returns the list that `node`'s argument at position `index` is by its
/// declaration ([`arg_is_key_vals`]), or `None` for an argument that is no list.
///
/// `node` may be the node of a value of a key-value argument, whose one argument
/// is the value, as for [`arg_is_key_vals`].
pub(crate) fn list_at<'t>(node: &NodeRef<'t, Flm>, index: usize) -> Option<ListArgument<'t>> {
    let spec = node.spec()?;
    if let Some(standalone) = (&**spec as &dyn Any).downcast_ref::<StandaloneArgumentsSpec<Flm>>() {
        let owner = standalone.owner()?;
        let (_, lists) = records_of(&**owner)?;
        let record = value_in(lists, &node.arguments()?.get(index)?.spec)?.list.as_ref()?;
        return Some(ListArgument { owner, record });
    }
    let (_, lists) = records_of(&**spec)?;
    lists.get(index)?.as_ref().map(|record| ListArgument { owner: spec, record })
}

/// Returns the [`ArgRecord`] of `node`'s argument at position `index`, the
/// default record for an argument past the end of the specification's list,
/// or `None` when `node` is not an FLM macro, special character sequence or
/// environment, or has no argument at that position.
///
/// For the node of a value of a key-value argument, the record is the one
/// that the owner of the node's specification holds for the argument
/// specification of the value, and the default record when the owner holds
/// none (a list that no minting built).
fn arg_record_of(node: &NodeRef<'_, Flm>, index: usize) -> Option<ArgRecord> {
    let spec = node.spec()?;
    let argument = node.arguments()?.get(index)?;
    if let Some(standalone) = (&**spec as &dyn Any).downcast_ref::<StandaloneArgumentsSpec<Flm>>() {
        let (_, lists) = records_of(&**standalone.owner()?)?;
        return Some(value_in(lists, &argument.spec).map(|value| value.record).unwrap_or_default());
    }
    let (records, _) = records_of(&**spec)?;
    Some(records.get(index).copied().unwrap_or_default())
}

// --- unknown-callable recovery -----------------------------------------------------------

/// The specification of the language's own macro fallback: what `\name`
/// resolves to when no declaration defines `name`.
///
/// Minting installs it for every parsing mode, consulted after every fallback
/// a feature declares, wrapped in an [`FlmCallable`] carrying the element
/// [`UNKNOWN_MACRO`](crate::lang::structural::UNKNOWN_MACRO). Because it is
/// always installed, every command name resolves to a specification of FLM's
/// own types, and every node has an element.
///
/// Parsing one of these does two things. First it reports techy's
/// `UnresolvableCommand` as an Error diagnostic at the command token, in every
/// mode where no feature's fallback applies. Then it runs the ordinary parse
/// of a macro taking **no argument**: the node records the escape character
/// and the name as written, and a backend writes those back. Whitespace
/// after the name is handled as for any other macro with no argument.
#[derive(Debug, Default)]
pub struct FlmUnknownMacroSpec {
    syntax: MacroSpec<Flm>,
}

impl FlmUnknownMacroSpec {
    /// Creates the specification. The same as
    /// `FlmUnknownMacroSpec::default()`.
    pub fn new() -> FlmUnknownMacroSpec {
        FlmUnknownMacroSpec { syntax: MacroSpec::new(Vec::new()) }
    }
}

impl CallableSpec<Flm> for FlmUnknownMacroSpec {
    fn arguments(&self) -> &[Arc<ArgumentSpec<Flm>>] {
        self.syntax.arguments()
    }

    fn make_invocation_parser<'a>(
        &'a self,
        invocation: Invocation<'a, Flm>,
    ) -> Result<Box<dyn ConstructParser<Flm, Output = BuildId> + 'a>, ParseError<FlmOrigin>> {
        Ok(Box::new(UnknownMacroInvocationParser {
            token: invocation.token,
            name: invocation.name,
            inner: StdInvocationParser::new(invocation),
        }))
    }

    fn stack_frame_title(&self, role: FrameRole, name: &str) -> String {
        frame_title("unknown macro", role, name)
    }
}

/// The invocation parser of [`FlmUnknownMacroSpec`]: it reports the
/// unresolvable command, then runs the ordinary parse of a macro with no
/// argument.
struct UnknownMacroInvocationParser<'p> {
    token: &'p Token<Flm>,
    name: &'p str,
    inner: StdInvocationParser<'p, Flm>,
}

impl ConstructParser<Flm> for UnknownMacroInvocationParser<'_> {
    type Output = BuildId;

    fn parse(
        &mut self,
        cx: &mut ParseContext<'_, '_, Flm>,
    ) -> ConstructParserResult<Flm, (BuildId, Option<Box<ParsingStateDelta<Flm>>>)> {
        let span = cx.tokens.source_span_of(self.token);
        // Only a command token reaches a macro fallback: the gate answers
        // `FlmCallableType::Macro` queries, and only the command dispatch raises
        // those (a specials trigger carries its own spec on the token).
        let TokenKind::Command { escape_char, .. } = cx.tokens.token_kind(self.token) else {
            return Err(cx.implementation_error(
                "the fallback for unknown macros was invoked for a token that is not a command",
                span,
            ));
        };
        cx.recover(UnresolvableCommand::new(self.name, escape_char, None), span.clone())?;
        self.inner.parse(cx)
    }
}

/// The body behavior of the language's own environment fallback: what
/// `\begin{name}…\end{name}` resolves to when no declaration defines `name`.
///
/// Minting installs it for every parsing mode, consulted after every fallback
/// a feature declares, as the [body parser](BodyDef::parser) of an [`FlmEnvironment`]
/// carrying the element
/// [`UNKNOWN_ENVIRONMENT`](crate::lang::structural::UNKNOWN_ENVIRONMENT). It is
/// the environment counterpart of [`FlmUnknownMacroSpec`].
///
/// Parsing one reports techy's `UnknownEnvironment` as an Error diagnostic at
/// the name, in every mode where no feature's fallback applies, and then
/// parses the body as usual up to `\end{name}`, so the content is kept under
/// the node. The body is declared as a region of blocks
/// ([`BodyLayout::Blocks`](super::BodyLayout::Blocks)), so a blank line inside
/// it becomes a paragraph break rather than a second problem.
#[derive(Debug, Default)]
pub struct FlmUnknownEnvironmentBehavior;

impl FlmUnknownEnvironmentBehavior {
    /// Creates the behavior. It holds no data, so this is the same as
    /// `FlmUnknownEnvironmentBehavior::default()`.
    pub fn new() -> FlmUnknownEnvironmentBehavior {
        FlmUnknownEnvironmentBehavior
    }
}

impl FlmBodyParser for FlmUnknownEnvironmentBehavior {
    fn identity(&self) -> Vec<u8> {
        b"flm.unknown.environment".to_vec()
    }

    fn description(&self) -> String {
        String::from("content up to `\\end{name}` of an environment that no feature defines")
    }
}

impl EnvironmentBehavior<Flm> for FlmUnknownEnvironmentBehavior {
    fn make_body_parser<'p>(
        &'p self,
        invocation: EnvironmentInvocation<'p, Flm>,
    ) -> Box<dyn ConstructParser<Flm, Output = EnvironmentBody<Flm>> + 'p> {
        Box::new(UnknownEnvironmentBodyParser { invocation })
    }
}

/// The body parser of [`FlmUnknownEnvironmentBehavior`]: it reports the
/// unknown environment, then runs techy's ordinary body parse.
struct UnknownEnvironmentBodyParser<'p> {
    invocation: EnvironmentInvocation<'p, Flm>,
}

impl ConstructParser<Flm> for UnknownEnvironmentBodyParser<'_> {
    type Output = EnvironmentBody<Flm>;

    fn parse(
        &mut self,
        cx: &mut ParseContext<'_, '_, Flm>,
    ) -> ConstructParserResult<Flm, (EnvironmentBody<Flm>, Option<Box<ParsingStateDelta<Flm>>>)> {
        let invocation = &self.invocation;
        cx.recover(UnknownEnvironment::new(invocation.name), invocation.name_span.clone())?;
        let mut body = EnvironmentBodyParser::new(
            invocation.trigger_span.clone(),
            invocation.name,
            invocation.end_command_name,
            FlmGroupType::Content,
        )
        .with_invocation_name_span(invocation.name_span.clone());
        body.parse(cx)
    }
}

// --- never-parsed specs ----------------------------------------------------------------

/// The specification of a node of an element declared with no syntax
/// ([`SyntaxDef::Synthesized`](super::SyntaxDef::Synthesized)): an element that
/// nothing in the source produces and only a program creates.
///
/// It belongs to no techy package, so no parse resolves it. A program creates
/// such a node in one of two ways: it stages the node (builds it into the tree
/// it produces) with [`FlmSynthesizedSpec::callable_data`], as block
/// structuring does; or it describes the node with a
/// [`SynthesizedPiece`](crate::lang::copy::SynthesizedPiece), which
/// [`copy_pieces_into_value`](crate::lang::copy::copy_pieces_into_value)
/// stages in the tree that it composes, as an assembly stage or the function
/// that builds the node of a piece does. The declaration form lists the
/// programs that create such nodes.
///
/// Such a node is recorded as a special character sequence, with an empty
/// record of how it was written, and named after its element, as the
/// paragraph-break node is: neither was written in the source, so there is
/// nothing to record. Recognize such a node by its element, never by its
/// recorded form.
pub struct FlmSynthesizedSpec {
    element: Arc<ElementSpec>,
}

impl FlmSynthesizedSpec {
    /// Creates the specification of nodes carrying `element`.
    pub fn new(element: Arc<ElementSpec>) -> FlmSynthesizedSpec {
        FlmSynthesizedSpec { element }
    }

    /// Returns the element every node of this specification carries.
    pub fn element(&self) -> &Arc<ElementSpec> {
        &self.element
    }

    /// Returns the node data for staging a node of this specification, with
    /// no arguments and no node slots (techy's `ParsedSlot`, a part of a node's
    /// content outside its arguments, such as an environment's body). A program
    /// that puts content under such a node builds the slot records itself.
    pub fn callable_data(self: &Arc<Self>) -> CallableData<Flm> {
        let spec: Arc<dyn CallableSpec<Flm>> = self.clone();
        CallableData {
            callable_type: FlmCallableType::Specials,
            name: self.element.name.as_str().into(),
            spec,
            arguments: ParsedArguments::empty(),
            slots: ParsedSlots::empty(),
            invocation_syntax: InvocationSyntaxData::Specials,
        }
    }
}

impl fmt::Debug for FlmSynthesizedSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FlmSynthesizedSpec").field("element", &self.element.name).finish()
    }
}

impl CallableSpec<Flm> for FlmSynthesizedSpec {
    fn stack_frame_title(&self, role: FrameRole, name: &str) -> String {
        frame_title("synthesized element", role, name)
    }
}

/// The specification of a node of a presentation tree, the tree that lowering
/// builds for one backend from a frozen document tree.
///
/// It is never parsed. A lowering stage stages such a node with
/// [`FlmPresentationSpec::callable_data`] and puts the node's typed payload in
/// its extension ([`PresPayload`](crate::lang::PresPayload)).
pub struct FlmPresentationSpec {
    element: Arc<ElementSpec>,
}

impl FlmPresentationSpec {
    /// Creates the specification of nodes carrying the presentation element
    /// `element`.
    pub fn new(element: Arc<ElementSpec>) -> FlmPresentationSpec {
        FlmPresentationSpec { element }
    }

    /// Returns the presentation element every node of this specification
    /// carries.
    pub fn element(&self) -> &Arc<ElementSpec> {
        &self.element
    }

    /// Returns the node data for staging a presentation node with the given
    /// argument records and node slot records (a node slot, techy's
    /// `ParsedSlot`, is a part of a node's content outside its arguments, such
    /// as an environment's body).
    ///
    /// Those records must cover the node's children exactly, in order, with no
    /// gap and no overlap; techy requires this of every command node.
    pub fn callable_data(
        self: &Arc<Self>,
        arguments: ParsedArguments<Flm>,
        slots: ParsedSlots<Flm>,
    ) -> CallableData<Flm> {
        let spec: Arc<dyn CallableSpec<Flm>> = self.clone();
        CallableData {
            callable_type: FlmCallableType::Presentation,
            name: self.element.name.as_str().into(),
            spec,
            arguments,
            slots,
            invocation_syntax: InvocationSyntaxData::Specials,
        }
    }
}

impl fmt::Debug for FlmPresentationSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FlmPresentationSpec").field("element", &self.element.name).finish()
    }
}

impl CallableSpec<Flm> for FlmPresentationSpec {
    fn stack_frame_title(&self, role: FrameRole, name: &str) -> String {
        frame_title("presentation element", role, name)
    }
}

// --- resolution ---------------------------------------------------------------------

/// Returns the element `spec` carries, found by testing it against the closed
/// list of FLM's specification types: one test for each of them, and two for
/// an environment, whose element is held by the behavior inside techy's
/// `EnvironmentSpec`.
///
/// Returns `None` when `spec` is none of these types, which means that FLM's
/// minting did not build it.
pub fn element_of_spec(spec: &dyn CallableSpec<Flm>) -> Option<&Arc<ElementSpec>> {
    let any = spec as &dyn Any;
    if let Some(callable) = any.downcast_ref::<FlmCallable>() {
        return Some(&callable.element);
    }
    if let Some(environment) = any.downcast_ref::<EnvironmentSpec<Flm>>() {
        return (environment.behavior() as &dyn Any)
            .downcast_ref::<FlmEnvironment>()
            .map(|behavior| &behavior.element);
    }
    if let Some(synthesized) = any.downcast_ref::<FlmSynthesizedSpec>() {
        return Some(&synthesized.element);
    }
    if let Some(presentation) = any.downcast_ref::<FlmPresentationSpec>() {
        return Some(&presentation.element);
    }
    None
}

/// The only error [`resolve_element`] returns: a command node was staged with
/// a specification that is none of FLM's types and none of those of techy's
/// that the language accepts (the paragraph break, a placeholder, and the
/// arguments recorded without an invocation).
///
/// This is a fault of the program, never a consequence of document input.
/// Minting builds every specification provider on a parse's scope stack, the
/// language's own two fallbacks included, so a parse resolves nothing else;
/// only a caller that builds a tree by hand with a specification of its own
/// can cause it.
///
/// When the FLM language ([`Flm`]) builds a node's extension data
/// ([`FlmNodeExt`](crate::lang::FlmNodeExt)), it turns this error into techy's
/// `NodeBuildError::ExtMintFailed`, the error techy provides for this case,
/// instead of panicking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnmintedSpec {
    /// The name of the callable whose specification could not be recognized.
    pub name: String,
}

impl fmt::Display for UnmintedSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the specification of the command ‘{}’ must be one of the FLM \
             specification types, which carry an element",
            self.name
        )
    }
}

/// Returns the element a node of kind `kind` receives. This is the only place
/// where a node is given its element; [`Flm`] calls it for every node when it
/// builds the node's extension data ([`FlmNodeExt`](crate::lang::FlmNodeExt)).
///
/// It covers every node shape a parse produces:
///
/// - text, comments, containers and groups of each group class receive the
///   matching [structural
///   element](crate::lang::structural::StructuralElements) from `ext`, the
///   state extension of the node's parsing state;
/// - a command receives the element its specification carries
///   ([`element_of_spec`]);
/// - a placeholder receives the placeholder element, and the paragraph-break
///   node the parse driver creates receives `flm.parbreak`;
/// - the node of a value of a key-value argument, which techy's list parser
///   creates with its own specification of arguments recorded without an
///   invocation, receives `flm.key-vals.value`;
/// - a macro or an environment that no declaration defines receives
///   `flm.unknown.macro` or `flm.unknown.environment`, through the language's
///   own fallback specifications ([`FlmUnknownMacroSpec`],
///   [`FlmUnknownEnvironmentBehavior`]).
///
/// # Errors
///
/// [`UnmintedSpec`] for a command node whose specification is none of FLM's
/// types, which no document input can produce; see that type.
pub fn resolve_element(
    kind: &NodeKind<Flm>,
    ext: &FlmStateExt,
) -> Result<Arc<ElementSpec>, UnmintedSpec> {
    let structural = &ext.structural;
    let element = match kind {
        NodeKind::Chars { .. } => &structural.text,
        NodeKind::Comment(_) => &structural.comment,
        NodeKind::List => &structural.container,
        NodeKind::Group(group) => match group.group_type {
            Some(FlmGroupType::Math(_)) => &structural.math,
            Some(FlmGroupType::Verbatim) => &structural.verbatim,
            Some(FlmGroupType::OpaqueWrapper) => &structural.opaque_wrapper,
            Some(FlmGroupType::Paragraph) => &structural.paragraph,
            Some(FlmGroupType::Content) | None => &structural.group,
        },
        NodeKind::Callable(data) => {
            if data.callable_type == FlmCallableType::Placeholder {
                &structural.placeholder
            } else if let Some(element) = element_of_spec(&*data.spec) {
                element
            } else if (&*data.spec as &dyn Any).downcast_ref::<ParagraphBreakSpec>().is_some() {
                &structural.parbreak
            } else if (&*data.spec as &dyn Any).is::<StandaloneArgumentsSpec<Flm>>() {
                &structural.key_vals_value
            } else {
                return Err(UnmintedSpec { name: data.name.to_string() });
            }
        }
    };
    Ok(Arc::clone(element))
}
