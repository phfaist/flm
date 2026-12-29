//! The stage [`ParseMetadata`] (`flm.metadata.parse`), which parses every text of the
//! document's metadata that a declared field marks as FLM, and the table it writes,
//! [`ParsedMetadata`] (`flm.metadata.parsed`).
//!
//! # Which texts are parsed
//!
//! A text of the metadata is parsed when it is the value of a declared field at a node of
//! the field's schema marked `markup`, and the node applies to the value by its type
//! ([`KeyMark::applies_to`]): at such a node, a text, or a number or a truth value read as
//! the text it is written as; where the value at the node is a list or a map, every text
//! inside it. The value of an undeclared key is data, and nothing in it is parsed.
//!
//! Each text is parsed under the layout its node states ([`MarkupLayout`]): inline content
//! by default, or blocks. At the top level of an inline text, each paragraph break and
//! each block is reported, with the errors and the rule of the block-structure pass for
//! inline content ([`ParbreakInInline`], [`BlockInInline`]). The check reads the top level
//! of the text as parsed, before the rewrites, with the block role that each node's
//! element states. A paragraph break or a block inside an argument or a body of the text
//! is reported by the block-structure pass where the text is shown.
//!
//! # A text that shows itself
//!
//! A text may show another through the command `\metadata{path}` ([`show`](super::show)).
//! A text that shows itself, directly or through other texts, is reported at each command
//! that closes the cycle, as the Error [`CyclicText`]; the texts of the cycle have no
//! entry in the table.
//!
//! [`ParbreakInInline`]: crate::lang::rewrites::blocks::ParbreakInInline
//! [`BlockInInline`]: crate::lang::rewrites::blocks::BlockInInline

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use serde_json::Value;
use techy::core::node::{NodeRef, NodeTree};
use techy::error::{Diagnostic, DiagnosticInfo};
use techy::serialize::SerialValue;

use crate::core::data::store::StageOut;
use crate::core::data::table::{PieceClass, ProjectCx, SingletonTable, Table, TableName};
use crate::core::plan::PlanCx;
use crate::core::run::StageCx;
use crate::core::schema::ValueStep;
use crate::core::settings::{KeyMark, Mark, MarkupLayout, ValueType};
use crate::core::stage::{Effect, Needs, Scope, Stage, StageDecl};
use crate::lang::rewrites::blocks::inline_top_level_faults;
use crate::lang::rewrites::userdefs::position_of;
use crate::lang::{parse_fragment, Flm, FlmOrigin, FlmSource, FlmSpan, ParseOptions};

use super::build::failed;
use super::show::{is_show, shown_path};
use super::template_pieces::setting_path;
use super::{DeclaredFields, DocMeta, MetaPath, MetaText, PARSE, READ};

/// The label of the origin under which a text of the metadata without a place is parsed,
/// `metadata`.
pub(super) const NO_PLACE_LABEL: &str = "metadata";

/// The typed name of the table of parsed texts, `flm.metadata.parsed`
/// ([`ParsedMetadata`]), which the stage [`PARSE`] writes.
pub const PARSED: TableName<ParsedMetadata> = TableName::new(ParsedMetadata::NAME);

/// One text of the metadata, parsed under the layout its declaration states: its tree.
#[derive(Clone)]
pub struct ParsedText {
    tree: Arc<NodeTree<Flm>>,
}

impl ParsedText {
    /// The parsed tree. Its source is named after the file the text was written in and
    /// counted from the text's place there, or, for a text without a place, the
    /// synthetic origin `metadata`.
    pub fn tree(&self) -> &Arc<NodeTree<Flm>> {
        &self.tree
    }

    /// The content nodes of the text: the children of the tree's root, which a feature
    /// copies into a value of its own
    /// ([`copy_pieces_into_value`](crate::lang::copy::copy_pieces_into_value)).
    pub fn content(&self) -> Vec<NodeRef<'_, Flm>> {
        self.tree.root().children().iter().collect()
    }
}

/// The table of parsed texts `flm.metadata.parsed`, which the stage [`PARSE`]
/// ([`ParseMetadata`]) writes once per document: the document's metadata as data, and,
/// from the path of each text that a declared field marks as FLM, its parsed tree (see the
/// [module documentation](self)).
///
/// A feature that shows metadata reads this table alone: the trees of the texts, and the
/// values at their paths as data. A text that could not be parsed at all has no entry, and
/// neither has a text that shows itself.
#[derive(Clone, Default)]
pub struct ParsedMetadata {
    meta: DocMeta,
    texts: BTreeMap<MetaPath, ParsedText>,
    /// The texts marked as FLM that have no entry: those that could not be parsed, and
    /// those that show themselves. The stage reported each.
    unread: BTreeSet<MetaPath>,
}

impl ParsedMetadata {
    /// The document's metadata, as data.
    pub fn meta(&self) -> &DocMeta {
        &self.meta
    }

    /// The value at `path`, as data, if the metadata holds one there.
    pub fn value_at(&self, path: &MetaPath) -> Option<&Value> {
        self.meta.value_at(path)
    }

    /// The parsed text at `path`; `None` where no declared field marks a text as FLM, and
    /// for a text that could not be parsed or that shows itself.
    pub fn text(&self, path: &MetaPath) -> Option<&ParsedText> {
        self.texts.get(path)
    }

    /// The content nodes of the parsed text at `path` ([`ParsedText::content`]).
    pub fn content(&self, path: &MetaPath) -> Option<Vec<NodeRef<'_, Flm>>> {
        self.text(path).map(ParsedText::content)
    }

    /// Every parsed text with its path, in the order of the paths.
    pub fn texts(&self) -> impl Iterator<Item = (&MetaPath, &ParsedText)> + '_ {
        self.texts.iter()
    }

    /// Whether the text at `path` is marked as FLM and has no entry: the stage [`PARSE`]
    /// reported it.
    pub(super) fn is_unread(&self, path: &MetaPath) -> bool {
        self.unread.contains(path)
    }

    /// What the metadata holds at the path `written`, as an author writes it in a
    /// placeholder or in `\metadata{…}` ([`DocMeta::lookup`]), for one who shows it.
    pub(super) fn find(&self, written: &str) -> Found<'_> {
        self.meta.lookup(written).map_or(Found::Absent, |(path, _)| self.find_at(&path))
    }

    /// What the metadata holds at `path`, for one who shows it.
    pub(super) fn find_at(&self, path: &MetaPath) -> Found<'_> {
        match self.value_at(path) {
            None | Some(Value::Null) => Found::Absent,
            Some(value) => match (collection_kind(value), self.text(path)) {
                (Some(kind), _) => Found::Collection { kind },
                (None, Some(text)) => Found::Parsed(text),
                (None, None) if self.is_unread(path) => Found::Unread,
                (None, None) => Found::Plain(self.meta.text_at(path).map(|text| text.text).unwrap_or_default()),
            },
        }
    }

    /// Whether the value at `path` holds something to show, itself or at any depth: a text, a
    /// number or a truth value, a text that the stage [`PARSE`] reported and left without an
    /// entry not counting.
    pub(super) fn holds_text(&self, path: &MetaPath) -> bool {
        match self.value_at(path) {
            None | Some(Value::Null) => false,
            Some(Value::Array(items)) => {
                (0..items.len()).any(|index| self.holds_text(&path.then(ValueStep::Index(index))))
            }
            Some(Value::Object(entries)) => {
                entries.keys().any(|key| self.holds_text(&path.then(ValueStep::Key(key.clone()))))
            }
            Some(_) => !self.is_unread(path),
        }
    }
}

/// What `value` is, as a message says it: `list` or `map`; `None` for a value that is
/// neither.
pub(super) fn collection_kind(value: &Value) -> Option<&'static str> {
    match value {
        Value::Array(_) => Some("list"),
        Value::Object(_) => Some("map"),
        _ => None,
    }
}

/// What the metadata holds at a path, for one who shows it
/// ([`ParsedMetadata::find`]).
pub(super) enum Found<'t> {
    /// No value, or `null`.
    Absent,
    /// A list or a map, which one place does not show.
    Collection {
        /// What the value is ([`collection_kind`]).
        kind: &'static str,
    },
    /// A text marked as FLM with no entry in the table: the stage reported it.
    Unread,
    /// A text marked as FLM, parsed.
    Parsed(&'t ParsedText),
    /// A plain text, a number or a truth value: its characters.
    Plain(String),
}

impl Table for ParsedMetadata {
    fn absorb(&mut self, piece: ParsedMetadata) {
        *self = piece;
    }

    /// A map from the path of each parsed text to its tree ([`ProjectCx::tree`]).
    fn project(&self, cx: &dyn ProjectCx) -> SerialValue {
        SerialValue::Map(self.texts.iter().map(|(path, text)| (path.to_string(), cx.tree(&text.tree))).collect())
    }

    fn piece_class(&self) -> PieceClass {
        if self.meta.is_empty() { PieceClass::Empty } else { PieceClass::DocumentFact }
    }
}

impl SingletonTable for ParsedMetadata {
    const NAME: &'static str = "flm.metadata.parsed";
}

/// The stage [`PARSE`] (`flm.metadata.parse`), which parses the texts of the metadata
/// marked as FLM: a compute stage that runs once per document. It reads the option
/// [`DocMeta`] and the registry's declared fields ([`DeclaredFields::of`]), writes the
/// table [`PARSED`], and provides the capability [`READ`].
///
/// Each text (see the [module documentation](self)) is parsed with the registry's
/// language, under the layout its declaration states, as a source named after the file
/// the text was written in and counted from the text's line and column there, so that
/// each problem the parse finds is reported at its place in that file. Every problem the
/// parse finds is reported, and so is each paragraph break and each block at the top level
/// of an inline text, as parsed and before the rewrites, with the block role that each
/// node's element states; one inside an argument or a body of the text is reported by the
/// block-structure pass where the text is shown. A text that cannot be parsed at all is
/// reported as
/// [`MetadataFailed`](super::MetadataFailed) and has no entry in the table.
#[derive(Debug, Default, Clone, Copy)]
pub struct ParseMetadata;

impl Stage for ParseMetadata {
    fn decl(&self) -> StageDecl {
        StageDecl::new(PARSE, Effect::Compute, Scope::Document).writes(PARSED).provides(READ).docs(
            "Parses each text of the document's metadata that a declared field marks as FLM, under the \
             layout its declaration states, and writes the table `flm.metadata.parsed`.",
        )
    }

    fn needs(&self, _cx: &PlanCx<'_>) -> Needs {
        Needs::new().option::<DocMeta>()
    }

    fn run(&self, cx: &StageCx<'_>, out: &mut StageOut<'_>) {
        let meta = match cx.option::<DocMeta>() {
            Ok(meta) => meta,
            Err(error) => {
                failed(out, "the metadata", error.to_string());
                return;
            }
        };
        let fields = DeclaredFields::of(cx.registry()).unwrap_or_default();
        let mut texts = BTreeMap::new();
        let mut unread = BTreeSet::new();
        for marked in marked_texts(&fields, meta) {
            let layout = marked.layout.into();
            match parse_fragment(cx.registry().lang(), source(&marked.text), layout, &ParseOptions::default()) {
                Ok(fragment) => {
                    for diagnostic in fragment.diags().iter() {
                        out.diags.push(diagnostic.clone());
                    }
                    let text = ParsedText { tree: Arc::clone(fragment.tree()) };
                    if marked.layout == MarkupLayout::Inline {
                        for fault in inline_top_level_faults(&text.content()) {
                            out.diags.push(fault);
                        }
                    }
                    texts.insert(marked.path, text);
                }
                Err(error) => {
                    failed(out, &format!("the metadata text ‘{}’", marked.path), error.to_string());
                    unread.insert(marked.path);
                }
            }
        }
        for (cyclic, closing) in cycles(meta, &texts) {
            for (path, span) in closing {
                out.diags.push(Diagnostic::error(CyclicText { text: cyclic.to_string(), path }, span));
            }
            texts.remove(&cyclic);
            unread.insert(cyclic);
        }
        match out.table(PARSED) {
            Ok(table) => *table = ParsedMetadata { meta: meta.clone(), texts, unread },
            Err(error) => failed(out, "the metadata", error.to_string()),
        }
    }
}

/// Returns the source of `text`: named after the file the text was written in and counted
/// from the text's line and column there, or under the label [`NO_PLACE_LABEL`] for a text
/// without a place.
pub(super) fn source(text: &MetaText) -> Arc<FlmSource> {
    let source = FlmSource::new(text.text.clone());
    Arc::new(match &text.place {
        Some(place) => source
            .with_origin(FlmOrigin::new(place.file.clone()))
            .with_line_column_number_offsets(place.line as usize, place.column as usize),
        None => source.with_origin(FlmOrigin::synthetic(NO_PLACE_LABEL)),
    })
}

/// A text of the metadata that a declared field marks as FLM: its path, the text, and the
/// layout its node states.
struct MarkedText {
    path: MetaPath,
    text: MetaText,
    layout: MarkupLayout,
}

/// Returns each text of `texts` that shows itself through `\metadata`, directly or through
/// other texts, with the commands in it that close a cycle: each command's path as written
/// and its span.
fn cycles(meta: &DocMeta, texts: &BTreeMap<MetaPath, ParsedText>) -> Vec<(MetaPath, Vec<(String, FlmSpan)>)> {
    // From each text, the commands that show a parsed text: its path, the command's path
    // as written, and the command's span.
    let mut shows: BTreeMap<&MetaPath, Vec<(MetaPath, String, FlmSpan)>> = BTreeMap::new();
    for (path, text) in texts {
        for node in text.tree.root().descendants().filter(is_show) {
            let Some(written) = shown_path(&node) else { continue };
            let Some((target, _)) = meta.lookup(&written) else { continue };
            if texts.contains_key(&target) {
                shows.entry(path).or_default().push((target, written, node.span().clone()));
            }
        }
    }
    let reaches = |from: &MetaPath, to: &MetaPath| {
        let mut seen: BTreeSet<&MetaPath> = BTreeSet::new();
        let mut pending: Vec<&MetaPath> = vec![from];
        while let Some(at) = pending.pop() {
            for (target, _, _) in shows.get(at).into_iter().flatten() {
                if target == to {
                    return true;
                }
                if seen.insert(target) {
                    pending.push(target);
                }
            }
        }
        false
    };
    let mut found = Vec::new();
    for path in texts.keys() {
        if !reaches(path, path) {
            continue;
        }
        let closing = (shows.get(path).into_iter().flatten())
            .filter(|(target, _, _)| reaches(target, path))
            .map(|(_, written, span)| (written.clone(), span.clone()))
            .collect();
        found.push((path.clone(), closing));
    }
    found
}

/// Condition `flm.metadata.cyclic-text`, an Error: a text of the metadata shows itself
/// through `\metadata`, directly or through other texts. Reported at each command in the
/// text that closes the cycle. Recovery: the text has no entry in the table of parsed
/// texts, and nothing shows it.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(id = "flm.metadata.cyclic-text")]
pub struct CyclicText {
    /// The path of the text: `abstract`.
    pub text: String,
    /// The path the command writes: `summary`.
    pub path: String,
}

impl fmt::Display for CyclicText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let CyclicText { text, path } = self;
        write!(f, "Metadata text ‘{text}’ may not show itself through ‘\\metadata{{{path}}}’")
    }
}

/// Returns every text of `meta` that a field of `fields` marks as FLM (see the [module
/// documentation](self)), in the order written.
fn marked_texts(fields: &DeclaredFields, meta: &DocMeta) -> Vec<MarkedText> {
    let mut found = Vec::new();
    for (key, value) in meta.data() {
        let Some(field) = fields.get(key) else { continue };
        let marks: Vec<&KeyMark> = field.marks().iter().filter(|mark| mark.has(Mark::Markup)).collect();
        find_marked(meta, &marks, &MetaPath::of(key.as_str()), value, &mut found);
    }
    found
}

/// Adds to `found` the texts that `marks` mark as FLM in `value`, the value at `path`.
fn find_marked(meta: &DocMeta, marks: &[&KeyMark], path: &MetaPath, value: &Value, found: &mut Vec<MarkedText>) {
    if let Some(mark) = marks.iter().find(|mark| designates(&mark.path, path) && mark.applies_to(value)) {
        let layout = mark.markup.unwrap_or_default().layout;
        match value {
            Value::Array(_) | Value::Object(_) => texts_inside(meta, path, value, layout, found),
            _ => found.extend(meta.text_at(path).map(|text| MarkedText { path: path.clone(), text, layout })),
        }
        return;
    }
    match value {
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                find_marked(meta, marks, &path.then(ValueStep::Index(index)), item, found);
            }
        }
        Value::Object(entries) => {
            for (key, entry) in entries {
                find_marked(meta, marks, &path.then(ValueStep::Key(key.clone())), entry, found);
            }
        }
        _ => {}
    }
}

/// Adds to `found` every text inside `value`, the value at `path`, each read under
/// `layout`.
fn texts_inside(meta: &DocMeta, path: &MetaPath, value: &Value, layout: MarkupLayout, found: &mut Vec<MarkedText>) {
    match value {
        Value::String(_) => found.extend(meta.text_at(path).map(|text| MarkedText { path: path.clone(), text, layout })),
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                texts_inside(meta, &path.then(ValueStep::Index(index)), item, layout, found);
            }
        }
        Value::Object(entries) => {
            for (key, entry) in entries {
                texts_inside(meta, &path.then(ValueStep::Key(key.clone())), entry, layout, found);
            }
        }
        _ => {}
    }
}

/// Whether `written` (a key, then the steps below it, joined by `.`, as an author writes it
/// in `\metadata{…}`) is the path of a block text in `fields`: the first node marked
/// `markup` met from the key down, at the path or above it, states the layout `blocks`.
/// The declarations alone decide, whatever the metadata holds: a mark above the path
/// counts only where its [types](KeyMark::types) admit a value that holds the next step (a
/// map, or a list for a step that is a number), and a mark at the path only where they
/// admit a text, as the parse stage designates a text only with a mark that applies to its
/// value.
pub(super) fn block_text(fields: &DeclaredFields, written: &str) -> bool {
    let segments: Vec<&str> = written.split('.').collect();
    let Some((key, below)) = segments.split_first() else { return false };
    let Some(field) = fields.get(key) else { return false };
    let marks: Vec<&KeyMark> = field.marks().iter().filter(|mark| mark.has(Mark::Markup)).collect();
    for depth in 0..=below.len() {
        let admits = |kind: &ValueType| match below.get(depth) {
            Some(next) => *kind == ValueType::Object || (*kind == ValueType::Array && position_of(next).is_some()),
            None => *kind == ValueType::String,
        };
        let designated = |mark: &&&KeyMark| {
            matches_pattern(&mark.path, key, below[..depth].iter().map(|segment| Some(*segment)))
                && mark.types.as_ref().is_none_or(|types| types.iter().any(admits))
        };
        if let Some(mark) = marks.iter().find(designated) {
            return mark.markup.unwrap_or_default().layout == MarkupLayout::Blocks;
        }
    }
    false
}

/// Whether the path of a mark, `pattern` (the key and the steps below it joined by `.`,
/// `*` for every item of a list and every entry of a map), designates `path`.
fn designates(pattern: &str, path: &MetaPath) -> bool {
    let steps = path.steps.iter().map(|step| match step {
        ValueStep::Index(_) => None,
        ValueStep::Key(key) => Some(key.as_str()),
    });
    matches_pattern(pattern, &path.key, steps)
}

/// Whether `pattern`, the path of a mark, designates the path made of `key` and `steps`,
/// each step the key of a map's entry, or `None` for the position of a list's item, which
/// only `*` designates.
fn matches_pattern<'a>(pattern: &str, key: &str, steps: impl ExactSizeIterator<Item = Option<&'a str>>) -> bool {
    let mut segments = pattern.split('.');
    if segments.next() != Some(key) {
        return false;
    }
    let below: Vec<&str> = segments.collect();
    below.len() == steps.len()
        && below.iter().zip(steps).all(|(segment, step)| *segment == "*" || Some(*segment) == step)
}

/// Condition `flm.metadata.unsupported-value`, an Error: a placeholder of a piece of the
/// setting `pieces`, or a command `\metadata{path}`, refers to a list or a map, which one
/// place does not show. Reported for a placeholder when the piece is lowered and no command
/// reads the value, by the rule [`ValueRule`](super::value_node::ValueRule), at the first
/// placeholder of the path in the piece's content (see [A value node that no command
/// reads](super::value_node#a-value-node-that-no-command-reads)); or at the command, by the stage
/// [`CHECK`](super::show::CHECK) and by the rule [`ShowRule`](super::show::ShowRule), a
/// command copied into a value by both (see the [Errors of the
/// command](super::show#errors)). Recovery: the placeholder or the command shows nothing.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(id = "flm.metadata.unsupported-value")]
pub struct UnsupportedValue {
    /// The piece whose placeholder refers to the value, as the name of its entry in the
    /// setting `pieces` (`keywords`); `None` for a command `\metadata`.
    pub piece: Option<String>,
    /// The path, as written between the braces: `keywords`.
    pub path: String,
    /// What the value is: `list` or `map`.
    pub kind: String,
}

impl fmt::Display for UnsupportedValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let UnsupportedValue { piece, path, kind } = self;
        match piece {
            Some(piece) => write!(
                f,
                "Unsupported {kind} for placeholder ‘#{{{path}}}’ in ‘{}’ (a placeholder shows a text, a number \
                 or a truth value)",
                setting_path(piece)
            ),
            None => write!(
                f,
                "Unsupported {kind} for ‘\\metadata{{{path}}}’ (‘\\metadata’ shows a text, a number or a truth value)"
            ),
        }
    }
}
