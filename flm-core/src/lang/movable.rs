//! This module provides the check of *movable content*: [`tied_nodes`], which
//! returns the nodes of some content that are tied to their place, and
//! [`TiedToPlace`], the error that reports such a node.
//!
//! **Movable content** is content of the document that is shown only away from
//! where it is written, possibly several times: for instance, the value of the
//! key `alt` of a heading, which the table of contents shows in place of the
//! heading's title. Such content is shown through a copy shown again
//! ([`ValueContent::Shown`]): a copy of the nodes in a synthesized value, made
//! by [`copy_pieces_into_value`](crate::lang::copy::copy_pieces_into_value).
//! Movable content must therefore not hold anything that belongs to one place of
//! the document. See [movable
//! content](crate::guide::concepts_overview#movable-content).
//!
//! # The rule
//!
//! A node is **tied to its place** when one of the following holds. They are
//! tested in this order, and the first that holds is the node's
//! [`TiedReason`]:
//!
//! 1. *Replaced*: a copy shown again does not hold the node as written. The
//!    node's element, through its [`InCopy`](crate::model::aspects::InCopy)
//!    aspect, puts nothing or a new node of its own in the node's place
//!    ([`copied_as`] returns [`CopiedAs::Nothing`] or [`CopiedAs::StandIn`]).
//!    A footnote is such a node: a copy shows its mark only. A node that a copy
//!    holds as written without some nodes inside it
//!    ([`CopiedAs::VerbatimWithout`]) is not replaced: a display-math
//!    environment, whose copy holds no `\label` of its lines, is tested for
//!    the next two conditions as any node is.
//! 2. *Numbered*: one of the node's reference points has a number source
//!    ([`RefPoint::number`]), as the line of a numbered `equation` has. The
//!    node's element declares its reference points through its
//!    [`Referenceable`] aspect.
//! 3. *Labeled*: one of the node's reference points has a label, computed or
//!    written ([`RefPoint::labels`]), or a text written as a label that is not
//!    of the form `type:label` ([`RefPoint::malformed`]). A line of an
//!    `equation` written with `\tag` and `\label` is such a node.
//!
//! Content is movable when none of its nodes, at any depth, is tied to its
//! place. For instance, `\emph{…}`, `\ref{…}`, `\cite{…}`, `\(…\)`, `\[…\]` and
//! `equation*` are movable. The rule reads nothing but the two aspects, so an
//! element declared in any feature or extension is checked like a standard
//! one, and declares nothing more for the check.
//!
//! # Who calls the check
//!
//! The check reports nothing itself. It has two callers, which report each
//! returned node as the Error [`TiedToPlace`], at the node, with the command
//! as the author wrote it and the part of the command that holds the content:
//!
//! - the [block-structure pass](crate::lang::rewrites::blocks), for the content
//!   of every argument, and of every value of a key of a key-value argument,
//!   that is declared movable
//!   ([`ArgDef::movable`](crate::lang::mint::ArgDef::movable())), naming the
//!   argument by its name, or by its position where it has none, and the value
//!   by its key;
//! - an element that itself checks a value that it shows only away from where
//!   it is written, for the nodes of the value, naming the key. The headings
//!   feature does so for the key `alt` of a heading, and the floats feature for
//!   the key `alt` of a float's `\caption`.
//!
//! Both callers check the tree the plan holds. A use site of a [user
//! definition](crate::stdlib::features::userdefs) that the plan expands is
//! checked through its expansion. A use site that the plan keeps (a plan for
//! the recomposed LaTeX keeps the use sites of the `per-plan` definitions) is
//! a command of that tree: the check looks at what the author wrote in its
//! arguments, and does not look into the definition's template.
//!
//! A node reported by the check is left as written. Movable content is
//! ordinary content of the document tree: every stage processes it, as it
//! processes any other content.

use std::fmt;

use techy::core::node::NodeRef;
use techy::error::{DiagnosticInfo, DiagnosticValue, ToDiagnosticValue};
use techy::latexlike::InvocationSyntaxData;

use crate::lang::copy::ValueContent;
use crate::lang::{Flm, FlmCallableType};
use crate::model::aspects::{copied_as, CopiedAs, RefPoint, Referenceable};

/// The reason why a node is tied to its place: the first condition of the
/// [rule](self#the-rule) that holds for the node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, ToDiagnosticValue)]
pub enum TiedReason {
    /// A copy shown again holds nothing or a new node in the node's place,
    /// as for a footnote.
    Replaced,
    /// One of the node's reference points has a number source, as for the
    /// line of a numbered equation.
    Numbered,
    /// One of the node's reference points has a label, or a text written as
    /// a label that is not of the form `type:label`.
    Labeled,
}

/// A node that is tied to its place, as [`tied_nodes`] returns it, with the
/// reason.
#[derive(Debug, Clone, Copy)]
pub struct TiedNode<'t> {
    /// The node.
    pub node: NodeRef<'t, Flm>,
    /// The first condition of the [rule](self#the-rule) that holds for the
    /// node.
    pub reason: TiedReason,
}

impl TiedNode<'_> {
    /// Returns the error [`TiedToPlace`] that reports this node as written in
    /// `part` of the node `holder`, the command or environment that holds the
    /// content as the author wrote it.
    ///
    /// The names in the error are those the author wrote (see
    /// [`TiedToPlace::name`]). The caller reports the error at the span of
    /// this node.
    pub fn condition(&self, holder: &NodeRef<'_, Flm>, part: CommandPart) -> TiedToPlace {
        TiedToPlace {
            name: as_written(&self.node),
            reason: self.reason,
            command: as_written(holder),
            part,
        }
    }
}

/// Returns the nodes tied to their place among `nodes` and their descendants,
/// each with its reason, in document order.
///
/// The [rule](self#the-rule) is tested on every node of `nodes` and on its
/// descendants, whatever their kind and parsing mode: arguments, bodies and
/// groups, math mode included. A node tied to its place is returned, and
/// nothing inside it is tested. The nodes may belong to different trees.
/// Content is movable when this function returns an empty list.
///
/// The function reports nothing. The walk keeps the nodes still to be tested
/// in a list rather than recursing, so content nested at any depth is tested
/// without growing the stack, and the function may be called on any thread.
///
/// # Examples
///
/// In content parsed under the standard package, the footnote inside `\emph`
/// is tied to its place; the emphasis and the unnumbered `\[…\]` are not.
///
/// ```
/// use std::sync::Arc;
/// use flm_core::core::registry::{PackageEntry, RegistryBuilder, RegistryInputs};
/// use flm_core::lang::movable::{tied_nodes, TiedReason};
/// use flm_core::lang::{parse_fragment, FlmOrigin, FlmSource, ParseOptions};
/// use flm_core::model::doc::FragmentLayout;
/// use flm_core::stdlib::{self, StdlibConfig};
///
/// let mut builder = RegistryBuilder::new();
/// builder.use_package(stdlib::add_features(PackageEntry::new("std"), StdlibConfig::new()));
/// let registry = builder.build(&RegistryInputs::new())?;
/// let source = FlmSource::new(r"A \emph{short\footnote{A note.}} title \[x^2\]");
/// let fragment = parse_fragment(
///     registry.lang(),
///     Arc::new(source.with_origin(FlmOrigin::none())),
///     FragmentLayout::Inline,
///     &ParseOptions::default(),
/// )?;
/// let tied = tied_nodes(fragment.tree().root().children().iter());
/// assert_eq!(tied.len(), 1);
/// assert_eq!(tied[0].node.name(), Some("footnote"));
/// assert_eq!(tied[0].reason, TiedReason::Replaced);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn tied_nodes<'t>(nodes: impl IntoIterator<Item = NodeRef<'t, Flm>>) -> Vec<TiedNode<'t>> {
    let mut tied = Vec::new();
    // Document order without recursion: the nodes still to test, the next one
    // last.
    let mut pending: Vec<NodeRef<'t, Flm>> = nodes.into_iter().collect();
    pending.reverse();
    while let Some(node) = pending.pop() {
        if let Some(reason) = tied_reason(&node) {
            tied.push(TiedNode { node, reason });
            continue;
        }
        let first = pending.len();
        pending.extend(node.children().iter());
        pending[first..].reverse();
    }
    tied
}

/// Returns the first condition of the [rule](self#the-rule) that holds for
/// `node`, or `None` where none holds.
fn tied_reason(node: &NodeRef<'_, Flm>) -> Option<TiedReason> {
    match copied_as(node, ValueContent::Shown) {
        // A copy without some nodes inside the node still holds the node as
        // written: its points are tested below, as those of any node.
        CopiedAs::Verbatim | CopiedAs::VerbatimWithout(_) => {}
        CopiedAs::Nothing | CopiedAs::StandIn(_) => return Some(TiedReason::Replaced),
    }
    let points: Vec<RefPoint> = node
        .ext()
        .element
        .aspect::<dyn Referenceable>()
        .map(|aspect| aspect.points(node))
        .unwrap_or_default();
    if points.iter().any(|point| point.number.is_some()) {
        return Some(TiedReason::Numbered);
    }
    if points.iter().any(|point| !point.labels.is_empty() || !point.malformed.is_empty()) {
        return Some(TiedReason::Labeled);
    }
    None
}

/// Returns `node` as the author wrote it: a command with its escape character
/// (`\footnote`), an environment by its name (`equation`), a special character
/// sequence as written (`~`), and any other node by the name of its element.
pub(crate) fn as_written(node: &NodeRef<'_, Flm>) -> String {
    written_name(node).unwrap_or_else(|| node.ext().element.name.to_string())
}

/// Returns the name of `node` as the author wrote it, for messages: a command
/// with its escape character (`\footnote`), an environment by its name
/// (`equation`), a special character sequence as written (`~`); `None` for a
/// node that has no name, such as a group or a synthesized element.
pub(crate) fn written_name(node: &NodeRef<'_, Flm>) -> Option<String> {
    let name = node.name()?;
    Some(match (node.callable_type(), node.invocation_syntax()) {
        (Some(FlmCallableType::Macro), Some(InvocationSyntaxData::Macro { escape_char, .. })) => {
            format!("{escape_char}{name}")
        }
        (Some(FlmCallableType::Macro), _) => format!("\\{name}"),
        _ => name.to_string(),
    })
}

/// The part of a command or an environment that holds movable content, as
/// [`TiedToPlace`] reports it: a key of a key-value argument, an argument
/// with a name, or an argument with none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandPart {
    /// The value of a key of a key-value argument: the key as written
    /// (`alt`).
    Key(String),
    /// An argument, by the name it is declared with (`title`).
    Argument(String),
    /// An argument declared without a name, by its position among the
    /// arguments of the command, counted from one.
    Position(usize),
}

impl CommandPart {
    /// The stable token of the part in diagnostic data, which a test or a
    /// tool matches on.
    pub fn kind(&self) -> &'static str {
        match self {
            CommandPart::Key(_) => "key",
            CommandPart::Argument(_) => "argument",
            CommandPart::Position(_) => "position",
        }
    }
}

/// Diagnostic data: a map holding the [`kind`](CommandPart::kind) token and
/// the part's own fact (`key`, `name` or `position`), never the displayed
/// text.
impl ToDiagnosticValue for CommandPart {
    fn to_diagnostic_value(&self) -> DiagnosticValue {
        let mut fields = vec![(String::from("kind"), self.kind().to_diagnostic_value())];
        match self {
            CommandPart::Key(key) => fields.push((String::from("key"), key.to_diagnostic_value())),
            CommandPart::Argument(name) => {
                fields.push((String::from("name"), name.to_diagnostic_value()))
            }
            CommandPart::Position(position) => {
                fields.push((String::from("position"), position.to_diagnostic_value()))
            }
        }
        DiagnosticValue::Map(fields)
    }
}

/// The error that is reported when content that must be movable holds a node
/// tied to its place (`flm.movable.tied-to-place`).
///
/// Content that must be movable is shown only away from where it is written,
/// such as the value of the key `alt` of a heading or of a `\caption`, or the
/// content of an argument declared movable (see [movable
/// content](crate::guide::concepts_overview#movable-content)). It may not hold
/// a footnote, numbered content or labeled content ([the
/// rule](self#the-rule)). The element that holds the value of a key, or the
/// block-structure pass for an argument declared movable, reports this error
/// for each node that [`tied_nodes`] returns, at the node;
/// [`TiedNode::condition`] builds it.
///
/// The node is left as written: a footnote written in the value of `alt` of a
/// heading is still numbered and listed with the other footnotes.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(id = "flm.movable.tied-to-place")]
pub struct TiedToPlace {
    /// The node as the author wrote it: a command with its escape character
    /// (`\footnote`), an environment by its name (`equation`), a special
    /// character sequence as written, any other node by the name of its
    /// element.
    pub name: String,
    /// Why the node is tied to its place.
    pub reason: TiedReason,
    /// The command or the environment that holds the content, written as for
    /// [`name`](Self::name) (`\section`).
    pub command: String,
    /// The part of [`command`](Self::command) that holds the content.
    pub part: CommandPart,
}

impl fmt::Display for TiedToPlace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let TiedToPlace { name, reason, command, part } = self;
        let place = match part {
            CommandPart::Key(key) => format!("the value of key ‘{key}’ of ‘{command}’"),
            CommandPart::Argument(argument) => format!("argument ‘{argument}’ of ‘{command}’"),
            CommandPart::Position(position) => format!("argument {position} of ‘{command}’"),
        };
        match reason {
            TiedReason::Replaced => write!(f, "‘{name}’ may not be placed in {place}"),
            TiedReason::Numbered => write!(f, "Numbered ‘{name}’ may not be placed in {place}"),
            TiedReason::Labeled => write!(f, "Labeled ‘{name}’ may not be placed in {place}"),
        }
    }
}
