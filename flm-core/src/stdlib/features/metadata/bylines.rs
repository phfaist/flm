//! The command `\authorbylines{#{author}}`, which shows authors held in the document's
//! metadata, each author as a group of lines; and the building of the nodes of the authors.
//!
//! # The command
//!
//! The command is written in the content of a piece of the setting `pieces`
//! ([`template_pieces`](super::template_pieces)), and its argument is one placeholder of a
//! field that admits a list or a map, such as `author`. The placeholder is replaced by a value
//! node ([`value_node`](super::value_node)), from which the command reads the path of the
//! value, a single text included (`author: Ada Lovelace`).
//! The piece `author` that the feature declares by default is `\authorbylines{#{author}}`.
//! Another piece shows other people in the same way: with
//!
//! ```yaml
//! fields:
//!   editors: {type: array, items: {type: object}}
//! pieces:
//!   editors: {content: 'Edited by: \authorbylines{#{editors}}'}
//! ```
//!
//! the piece `flm.metadata.editors` shows the editors of a document as the authors piece
//! shows its authors.
//!
//! The value has the standard form of the authors ([`data`](super::data)): one author or a
//! list of authors, an author being a text (the name) or a map with `name` and, where they
//! are given, `affiliation`, `email` and `note`. The command builds one [`AUTHOR_ENTRY`]
//! node for each author, in the order given, with the parts that the element states, and
//! shows them as a value: the lowering rules of these elements write them ([`rules`],
//! [`text`](super::text), [`latex`](super::latex)). The distinct affiliations are numbered
//! over the authors of the value ([`AffiliationPayload`]).
//!
//! The command is a block, and stages nothing around the authors: the piece that holds it is
//! the block that a stylesheet selects. On the `latex-recomposed` backend, the authors are
//! joined by `\and` ([`BylinesLatexRule`](super::latex::BylinesLatexRule)).
//!
//! # The texts
//!
//! A name, an affiliation or a note is shown as the command `\metadata` shows a text: the
//! parsed tree where the declared field marks the text as FLM, its characters otherwise. The
//! email address is always characters. A text that could not be parsed, which the stage
//! [`PARSE`](super::PARSE) reports, is left out, and so is an author whose name it is.
//!
//! # Errors
//!
//! Two Errors are reported at the command, which then shows nothing:
//!
//! - [`InvalidBylinesArgument`], where the argument is not one value node;
//! - [`InvalidAuthors`], where the value does not have the standard form of the authors.
//!
//! The rule of the command finds both, so a render reports them, and checking a document
//! alone, which builds no piece, does not. The language of a document has the command too,
//! but no document can write a value node, so every use of the command in a document is an
//! [`InvalidBylinesArgument`]: `\authorbylines{Ada}` shows nothing.
//!
//! [`rules`]: super::rules

use std::fmt;
use std::sync::Arc;

use techy::core::node::{BuildId, NodeRef, NodeTree};
use techy::core::ParsingState;
use techy::error::{Diagnostic, DiagnosticInfo};
use techy::source::SourceSpan;

use crate::core::lowering::{
    DefaultMark, Lower, LowerCx, LowerError, Lowerer, Lowering, LoweringDecl, LoweringRule, UseSiteReason,
};
use crate::core::registry::{BuildError, FeatureBuilder};
use crate::lang::copy::{copy_pieces_into_value, CopyError, SynthesizedPiece, ValueContent, ValuePiece};
use crate::lang::guard::GuardPolicy;
use crate::lang::mint::{ArgDef, ArgLayout, ArgStdKind, ElementDef, FlmSynthesizedSpec, SyntaxDef};
use crate::lang::text::is_blank;
use crate::lang::{Flm, FlmCallableType, FlmDiagnostic, FlmSpan, PresPayload};
use crate::model::aspects::{BlockRole, BlockRoleAspect, FixedBlockRole};
use crate::model::element::ElementSpec;
use crate::model::names::Name;
use crate::stdlib::backends::pres;

use super::own::{Author, OwnText};
use super::parse::{source, ParsedMetadata, PARSED};
use super::rules::rule_name;
use super::show::written_text;
use super::{
    AffiliationPayload, EmailPayload, ValueRef, AUTHOR_AFFILIATION, AUTHOR_EMAIL, AUTHOR_ENTRY, AUTHOR_NAME,
    AUTHOR_NOTE, STYLE,
};

/// The name of the element of the command `\authorbylines`, `flm.metadata.author.bylines`.
pub const BYLINES: &str = "flm.metadata.author.bylines";

/// The name of the argument of `\authorbylines`, `authors`.
pub const AUTHORS_ARG: &str = "authors";

/// The specifications of the elements of an author's entry and of its parts, from which
/// the nodes of the authors are made.
#[derive(Clone)]
pub(super) struct AuthorElements {
    entry: Arc<FlmSynthesizedSpec>,
    name: Arc<FlmSynthesizedSpec>,
    affiliation: Arc<FlmSynthesizedSpec>,
    email: Arc<FlmSynthesizedSpec>,
    note: Arc<FlmSynthesizedSpec>,
}

impl AuthorElements {
    /// Returns the specifications, each as `spec` gives it for the name of an element.
    pub fn new(spec: impl Fn(&str) -> Arc<FlmSynthesizedSpec>) -> AuthorElements {
        AuthorElements {
            entry: spec(AUTHOR_ENTRY),
            name: spec(AUTHOR_NAME),
            affiliation: spec(AUTHOR_AFFILIATION),
            email: spec(AUTHOR_EMAIL),
            note: spec(AUTHOR_NOTE),
        }
    }
}

/// The content of one text of an author: its pieces, and the span and the parsing state of
/// the node that holds them.
struct TextContent<'t> {
    pieces: Vec<ValuePiece<'t, 't>>,
    span: FlmSpan,
    state: Arc<ParsingState<Flm>>,
}

impl<'t> TextContent<'t> {
    /// Returns the content of `text`, a text of `table`: the content nodes of its parsed
    /// tree, or its characters where no declared field marks it as FLM, under the parsing
    /// state of `anchor`; `None` for a text that could not be parsed.
    fn of(table: &'t ParsedMetadata, text: &'t OwnText, anchor: &NodeRef<'_, Flm>) -> Option<TextContent<'t>> {
        match table.text(&text.path) {
            Some(parsed) => {
                let root = parsed.tree().root();
                Some(TextContent {
                    pieces: parsed.content().into_iter().map(ValuePiece::Node).collect(),
                    span: root.span().clone(),
                    state: Arc::clone(root.parsing_state()),
                })
            }
            None if table.is_unread(&text.path) => None,
            None => Some(TextContent {
                pieces: vec![ValuePiece::Text(&text.text.text)],
                span: span_of(text),
                state: Arc::clone(anchor.parsing_state()),
            }),
        }
    }

    /// Returns the node of the element of `spec` that holds the content and carries
    /// `payload`.
    fn node(self, spec: &Arc<FlmSynthesizedSpec>, payload: Option<Arc<dyn PresPayload>>) -> SynthesizedPiece<'t, 't> {
        SynthesizedPiece {
            spec: Arc::clone(spec),
            slot: pres::BODY_SLOT,
            span: self.span,
            state: self.state,
            body: self.pieces,
            payload,
        }
    }
}

/// Returns the span of the characters of `text`, at the place where it is written.
fn span_of(text: &OwnText) -> FlmSpan {
    SourceSpan::new(&source(&text.text), 0..text.text.text.len())
}

/// One value for each author shown, in order ([`author_values`]).
type AuthorValues = Vec<Arc<NodeTree<Flm>>>;

/// Returns one value for each author of `authors`, in order, holding the author's
/// [`AUTHOR_ENTRY`] node with its parts. An author whose name could not be parsed is left
/// out, and so is an affiliation or a note that could not be.
///
/// The distinct affiliations are numbered from 1 in the order in which they first appear,
/// two affiliations being the same when their texts are the same once the whitespace at
/// both ends is trimmed ([`AffiliationPayload`]). Each value is anchored at `anchor`.
fn author_values(
    elements: &AuthorElements,
    table: &ParsedMetadata,
    authors: &[Author],
    anchor: &NodeRef<'_, Flm>,
    guard: GuardPolicy,
) -> Result<AuthorValues, CopyError> {
    let mut distinct: Vec<&str> = Vec::new();
    let mut values = Vec::new();
    for author in authors {
        let Some(name) = TextContent::of(table, &author.name, anchor) else { continue };
        let (span, state) = (name.span.clone(), Arc::clone(&name.state));
        let mut parts = vec![name.node(&elements.name, None)];
        for text in &author.affiliations {
            let Some(content) = TextContent::of(table, text, anchor) else { continue };
            let affiliation = text.text.text.trim();
            let at = distinct.iter().position(|known| *known == affiliation).unwrap_or_else(|| {
                distinct.push(affiliation);
                distinct.len() - 1
            });
            parts.push(content.node(&elements.affiliation, Some(Arc::new(AffiliationPayload { number: at + 1 }))));
        }
        if let Some(email) = &author.email {
            let content = TextContent { pieces: Vec::new(), span: span_of(email), state: Arc::clone(&state) };
            let payload = EmailPayload { address: email.text.text.clone() };
            parts.push(content.node(&elements.email, Some(Arc::new(payload))));
        }
        for text in &author.notes {
            parts.extend(TextContent::of(table, text, anchor).map(|content| content.node(&elements.note, None)));
        }
        let entry = SynthesizedPiece {
            spec: Arc::clone(&elements.entry),
            slot: pres::BODY_SLOT,
            span,
            state,
            body: parts.iter().map(ValuePiece::Synthesized).collect(),
            payload: None,
        };
        values.push(copy_pieces_into_value(&[ValuePiece::Synthesized(&entry)], anchor, ValueContent::Own, guard)?);
    }
    Ok(values)
}

/// Lowers the authors of the command `node`: for each author, in order, the nodes that its
/// value became; none for a command that is reported (see the [module
/// documentation](self#errors)).
pub(super) fn lower_authors(
    elements: &AuthorElements,
    node: &NodeRef<'_, Flm>,
    cx: &mut LowerCx<'_>,
    lw: &mut dyn Lowerer,
) -> Result<Vec<Vec<BuildId>>, LowerError> {
    // The values are built before anything is staged or reported: reading a table borrows
    // the façade that the staging and the report need.
    match values_of(elements, node, &*lw)? {
        Ok(values) => values.iter().map(|value| lw.splice(cx, value)).collect(),
        Err(diagnostic) => {
            lw.diagnose(diagnostic);
            Ok(Vec::new())
        }
    }
}

/// One part of the argument of `\authorbylines`: the content of a paragraph, or one node that
/// stands in no paragraph.
struct ArgumentPart<'t> {
    nodes: Vec<NodeRef<'t, Flm>>,
    is_paragraph: bool,
}

/// Returns the value of each author of the command `node` ([`author_values`]), or the Error
/// that the command is reported with.
fn values_of(
    elements: &AuthorElements,
    node: &NodeRef<'_, Flm>,
    lw: &dyn Lowerer,
) -> Result<Result<AuthorValues, FlmDiagnostic>, LowerError> {
    let content = node.argument_content_nodes_named(AUTHORS_ARG).ok().flatten();
    // An argument laid out as blocks holds its inline content inside paragraphs.
    let paragraph = &lw.lang().structural().paragraph;
    let parts: Vec<ArgumentPart<'_>> = content
        .iter()
        .flat_map(|content| content.iter())
        .map(|node| match node.ext().element.name == paragraph.name {
            true => ArgumentPart { nodes: node.children().iter().collect(), is_paragraph: true },
            false => ArgumentPart { nodes: vec![node], is_paragraph: false },
        })
        .collect();
    let nodes: Vec<NodeRef<'_, Flm>> = parts.iter().flat_map(|part| part.nodes.iter().copied()).collect();
    // The argument of a command in the text of a definition is known where the definition is
    // used.
    let is_placeholder = |node: NodeRef<'_, Flm>| node.callable_type() == Some(FlmCallableType::Placeholder);
    if nodes.iter().any(|node| std::iter::once(*node).chain(node.descendants()).any(is_placeholder)) {
        return Err(LowerError::NeedsUseSite(UseSiteReason::PlaceholderCharacters));
    }
    let written: Vec<&NodeRef<'_, Flm>> =
        nodes.iter().filter(|node| !(node.is_comment() || is_blank(node))).collect();
    let [value] = written.as_slice() else { return Ok(Err(invalid_argument(node, &parts))) };
    let Some(ValueRef { path, .. }) = ValueRef::of(value) else { return Ok(Err(invalid_argument(node, &parts))) };
    let missing = || LowerError::structure(format!("no value at ‘{path}’ in the metadata"));
    let table = lw.get(PARSED)?.ok_or_else(missing)?;
    let authors = match Author::list(table.meta(), path).ok_or_else(missing)? {
        Ok(authors) => authors,
        Err(form) => {
            let condition = InvalidAuthors { path: form.path.to_string(), expected: form.expected.to_string() };
            return Ok(Err(Diagnostic::error(condition, node.span().clone())));
        }
    };
    // As for `\metadata`, the copy runs under the stack budget, the policy every registry
    // outside a test runs under.
    author_values(elements, table, &authors, node, GuardPolicy::StackBudget)
        .map(Ok)
        .map_err(|error| LowerError::other(format!("copying the authors failed: {error}")))
}

/// Returns the Error [`InvalidBylinesArgument`] for the command `node`, whose argument holds
/// `parts`; it quotes the paragraphs with a blank line after each.
fn invalid_argument(node: &NodeRef<'_, Flm>, parts: &[ArgumentPart<'_>]) -> FlmDiagnostic {
    let mut argument = String::new();
    for ArgumentPart { nodes, is_paragraph } in parts {
        argument.push_str(&written_text(nodes.iter().filter(|node| !node.is_comment()).copied()));
        if *is_paragraph {
            argument.push_str("\n\n");
        }
    }
    Diagnostic::error(InvalidBylinesArgument { argument: argument.trim().to_string() }, node.span().clone())
}

/// The lowering rule of the command `\authorbylines`, `flm.metadata.author.bylines.lower.default`,
/// the default on every backend except `latex-recomposed`
/// ([`BylinesLatexRule`](super::latex::BylinesLatexRule)). It requires the feature's style
/// [`STYLE`], and shows the [`AUTHOR_ENTRY`] node of each author of the value that the
/// argument refers to, one after the other, each lowered through its rule (see the [module
/// documentation](self)). It reads the table of parsed texts [`PARSED`].
pub struct BylinesRule {
    elements: AuthorElements,
}

impl fmt::Debug for BylinesRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BylinesRule").finish_non_exhaustive()
    }
}

impl Lower for BylinesRule {
    fn lower(&self, node: NodeRef<'_, Flm>, cx: &mut LowerCx<'_>, lw: &mut dyn Lowerer) -> Result<Lowering, LowerError> {
        lw.require(&Name::from(STYLE));
        Ok(Lowering::Emit(lower_authors(&self.elements, &node, cx, lw)?.into_iter().flatten().collect()))
    }
}

/// Declares, for the feature that `b` registers, the command `\authorbylines`, its element
/// and its rules; `elements` are the elements of an author's entry and of its parts.
pub(super) fn declare(b: &mut FeatureBuilder<'_>, elements: AuthorElements) -> Result<(), BuildError> {
    let docs = "The authors at a value of the document's metadata, each author a group of lines.";
    let owner = b.feature().clone();
    b.element(
        ElementDef::new(
            owner,
            ["authorbylines"],
            SyntaxDef::Macro {
                // A value node is a block where the declared field lays out a text as blocks.
                args: vec![ArgDef::named(AUTHORS_ARG, ArgStdKind::Mandatory)
                    .layout(ArgLayout::InlineOrBlocks)
                    .docs(
                        "The authors, as one placeholder `#{path}` of a metadata field that admits a list or a \
                         map, in the content of a piece of the metadata (`#{author}`).",
                    )],
            },
            Arc::new(
                ElementSpec::new(BYLINES)
                    .docs(docs)
                    .with::<dyn BlockRoleAspect>(Arc::new(FixedBlockRole(BlockRole::Block))),
            ),
        )
        .docs(format!("{docs} It is written in the content of a piece of the setting `pieces`.")),
    )?;
    b.element_type_text(BYLINES, docs)?;
    b.lowering_rule(
        LoweringRule::new(
            rule_name(BYLINES),
            BYLINES,
            LoweringDecl::new().reads(PARSED),
            Arc::new(BylinesRule { elements: elements.clone() }),
            DefaultMark::Everywhere,
        )
        .docs("`\\authorbylines` shows each author of the value that its argument refers to, in order"),
    )?;
    super::latex::register_bylines_rule(b, elements)
}

/// Condition `flm.metadata.invalid-bylines-argument`, an Error: the argument of a command
/// `\authorbylines` is not one value node, that is, one placeholder of a field that admits a
/// list or a map, in the content of a piece of the setting `pieces`. Reported at the command
/// by its rule, so every use of the command in a document is reported (see the [module
/// documentation](self#errors)). Recovery: the command shows nothing.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(id = "flm.metadata.invalid-bylines-argument")]
pub struct InvalidBylinesArgument {
    /// The argument as written, without its comments and the whitespace at its ends: `Ada`;
    /// empty for an argument that holds nothing else, such as the placeholder of an absent
    /// value.
    pub argument: String,
}

impl fmt::Display for InvalidBylinesArgument {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.argument.as_str() {
            "" => write!(f, "Missing authors for ‘\\authorbylines’"),
            argument => write!(
                f,
                "Invalid argument ‘{argument}’ for ‘\\authorbylines’: the argument must be one placeholder, \
                 such as ‘#{{author}}’, of a metadata field declared to admit a list or a map, in the content of a \
                 metadata piece"
            ),
        }
    }
}

/// Condition `flm.metadata.invalid-authors`, an Error: the value that the argument of a
/// command `\authorbylines` refers to does not have the standard form of the authors
/// ([`data`](super::data)). Reported at the command by its rule. Recovery: the command shows
/// nothing.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(id = "flm.metadata.invalid-authors")]
pub struct InvalidAuthors {
    /// The path of the value at fault, the first one met: `author.1`; for a map without a
    /// name, the path of the map.
    pub path: String,
    /// The form expected at that path: `a text, or a list of texts`.
    pub expected: String,
}

impl fmt::Display for InvalidAuthors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let InvalidAuthors { path, expected } = self;
        write!(f, "Invalid metadata value ‘{path}’ for ‘\\authorbylines’ (expected {expected})")
    }
}
