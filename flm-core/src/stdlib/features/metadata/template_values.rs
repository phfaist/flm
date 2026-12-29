//! What the metadata gives to the template language for the pieces of the setting `pieces`
//! ([`template_pieces`](super::template_pieces)): the shape of each declared field, read from
//! its JSON Schema ([`vocabulary`]), and the values of a document ([`MetadataBindings`]).
//!
//! The nodes of a field's schema at one path are found along the keywords by which the marks of
//! the schema are read ([`SchemaNodes`]).

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use serde_json::Value;
use techy::core::node::{NodeSlice, NodeTree};

use crate::core::schema::ValueStep;
use crate::core::settings::{local_ref, ALTERNATIVES};
use crate::lang::copy::{copy_pieces_into_value, SynthesizedPiece, ValueContent, ValuePiece};
use crate::lang::guard::GuardPolicy;
use crate::lang::mint::FlmSynthesizedSpec;
use crate::lang::rewrites::userdefs::{
    position_of, CompiledTemplate, ExpandError, PlaceholderBindings, PlaceholderTarget, PlaceholderValue,
    PlaceholderVocabulary, Shape, StatedShape, TemplateValue,
};
use crate::lang::{Flm, FlmSpan};
use crate::stdlib::backends::pres;

use super::parse::{collection_kind, Found, ParsedMetadata};
use super::value_node::ValueRef;
use super::{DeclaredFields, MetaPath};

/// What a message says the placeholders of a piece's template may be.
const PLACEHOLDER_SET: &str = "a path into a declared metadata field";

/// Returns what the template of a piece may refer to: each field of `fields`, with the shape
/// that its schema gives. A field whose schema admits no value has no name.
pub(super) fn vocabulary(fields: &DeclaredFields) -> PlaceholderVocabulary {
    let vocabulary = PlaceholderVocabulary::new(0).accepting(PLACEHOLDER_SET);
    fields.iter().fold(vocabulary, |vocabulary, field| {
        let root = Arc::new(field.schema().clone());
        match FieldShape::of(&root, &SchemaNodes::root(&root)) {
            Some(shape) => vocabulary.extra_with_shape(field.key(), false, shape),
            None => vocabulary,
        }
    })
}

/// The nodes of a field's schema at one path: each node that says what a value there may be.
/// The alternatives of a node (`anyOf`, `oneOf`, `allOf`) and the definition that its `$ref`
/// names in the field's own `$defs` are nodes at the path of the node. A schema `true` is a
/// node, with no node below it; a schema `false` is none.
struct SchemaNodes<'s> {
    /// The schema of the field, which holds the definitions.
    root: &'s Value,
    nodes: Vec<&'s Value>,
}

impl<'s> SchemaNodes<'s> {
    /// The nodes at the path of the field itself, whose schema is `root`.
    fn root(root: &'s Value) -> SchemaNodes<'s> {
        SchemaNodes::from(root, [root])
    }

    /// The nodes at the path of `nodes`, those that they lead to at the same path included.
    fn from(root: &'s Value, nodes: impl IntoIterator<Item = &'s Value>) -> SchemaNodes<'s> {
        let mut found = SchemaNodes { root, nodes: Vec::new() };
        for node in nodes {
            found.enter(node);
        }
        found
    }

    /// Adds `node` and the nodes that it leads to at the same path, each once.
    fn enter(&mut self, node: &'s Value) {
        if !matches!(node, Value::Object(_) | Value::Bool(true))
            || self.nodes.iter().any(|known| std::ptr::eq(*known, node))
        {
            return;
        }
        self.nodes.push(node);
        for same_path in SchemaNodes::same_path(self.root, node) {
            self.enter(same_path);
        }
    }

    /// The schemas that the node `node` of the schema `root` leads to at its own path: its
    /// alternatives and the definition of its `$ref`.
    fn same_path(root: &'s Value, node: &'s Value) -> impl Iterator<Item = &'s Value> {
        let definition = local_ref(node).and_then(|name| root.get("$defs")?.get(&name));
        let alternatives = ALTERNATIVES.iter().filter_map(|keyword| node.get(*keyword)?.as_array()).flatten();
        definition.into_iter().chain(alternatives)
    }

    /// The nodes at the path one step further down: a key leads to the property of that name
    /// and to `additionalProperties`, and a position also to `items`. There are none for an
    /// empty step, which no path of the metadata has.
    fn step(&self, step: &str) -> SchemaNodes<'s> {
        let below = self.nodes.iter().flat_map(|node| {
            [
                node.get("properties").and_then(|properties| properties.get(step)),
                node.get("additionalProperties"),
                position_of(step).and_then(|_| node.get("items")),
            ]
        });
        SchemaNodes::from(self.root, below.flatten().filter(|_| !step.is_empty()))
    }

    /// The nodes at the path of the items of a list.
    fn items(&self) -> SchemaNodes<'s> {
        SchemaNodes::from(self.root, self.nodes.iter().filter_map(|node| node.get("items")))
    }

    /// Whether one of the nodes states the type `name`, alone or in a list of types.
    fn states_type(&self, name: &str) -> bool {
        self.nodes.iter().any(|node| match node.get("type") {
            Some(Value::Array(names)) => names.iter().any(|stated| stated == name),
            Some(stated) => stated == name,
            None => false,
        })
    }

    /// Whether a value there may be a list: one of the nodes states the type `array` or has
    /// the keyword `items`, or one of them states no type and leads to no other schema at the
    /// same path. The schema therefore excludes a list only where every alternative states a
    /// type and none admits a list.
    fn admits_list(&self) -> bool {
        self.states_type("array")
            || self.nodes.iter().any(|node| {
                let is_open =
                    || node.get("type").is_none() && SchemaNodes::same_path(self.root, node).next().is_none();
                node.get("items").is_some() || is_open()
            })
    }

    /// Whether one of the nodes states the type of a list or of a map: the placeholder is then
    /// replaced by a value node, whatever the document writes there.
    fn states_collection(&self) -> bool {
        self.states_type("array") || self.states_type("object")
    }
}

/// The shape of the values at one path of a field ([`StatedShape`]), which its schema gives.
///
/// The steps admitted are those that lead to a node of the schema; below a node that says
/// nothing of the values below it, no step is. A text, a number or a truth value has no step and
/// no item, whether it is marked `markup` or not.
struct FieldShape {
    /// The schema of the field.
    root: Arc<Value>,
    /// The nodes of the schema at the path ([`SchemaNodes`]), at least one.
    nodes: Vec<Value>,
}

impl FieldShape {
    /// The shape that `nodes`, nodes of the schema `root`, give; `None` where there is no node.
    fn of(root: &Arc<Value>, nodes: &SchemaNodes<'_>) -> Option<Shape> {
        let nodes: Vec<Value> = nodes.nodes.iter().copied().cloned().collect();
        (!nodes.is_empty()).then(|| Shape::stated(FieldShape { root: Arc::clone(root), nodes }))
    }

    fn nodes(&self) -> SchemaNodes<'_> {
        SchemaNodes { root: &self.root, nodes: self.nodes.iter().collect() }
    }
}

impl fmt::Debug for FieldShape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FieldShape").field("nodes", &self.nodes).finish_non_exhaustive()
    }
}

impl StatedShape for FieldShape {
    fn step(&self, step: &str) -> Option<Shape> {
        FieldShape::of(&self.root, &self.nodes().step(step))
    }

    /// A list is admitted wherever the schema does not exclude one
    /// ([`SchemaNodes::admits_list`]). Items of which the schema says nothing have the shape of a
    /// value under the schema `true`: they have no step, as a position of such a list has none
    /// ([`step`](FieldShape::step)), and may be lists themselves.
    fn items(&self) -> Option<Shape> {
        let nodes = self.nodes();
        nodes.admits_list().then(|| {
            let any = || Shape::stated(FieldShape { root: Arc::clone(&self.root), nodes: vec![Value::Bool(true)] });
            FieldShape::of(&self.root, &nodes.items()).unwrap_or_else(any)
        })
    }
}

/// The values that the metadata of a document gives to the placeholders of one piece: for each
/// field that the template names, the value of the field, a text marked `markup` as the content
/// of its parsed tree.
///
/// The written form of a value ([`PlaceholderBindings::written_form`]) is a node of the element
/// [`VALUE`](super::VALUE) that holds the path of the value, for a list or a map and for every
/// value at a path where the field's schema admits a list or a map.
pub(super) struct MetadataBindings<'a> {
    /// The name of the piece's entry in the setting `pieces`.
    piece: &'a str,
    template: &'a CompiledTemplate,
    parsed: &'a ParsedMetadata,
    fields: DeclaredFields,
    /// The specification of the element [`VALUE`](super::VALUE).
    value_node: Arc<FlmSynthesizedSpec>,
    guard: GuardPolicy,
    /// The value of each field that the template names, by key.
    values: BTreeMap<&'a str, TemplateValue>,
}

impl<'a> MetadataBindings<'a> {
    /// The values of `parsed` for the placeholders of `template`, the template of the piece
    /// `piece`, where `fields` are the declared fields; `value_node` is the specification of the
    /// element [`VALUE`](super::VALUE).
    ///
    /// # Errors
    ///
    /// The failure to build a tree, a fault in the program.
    pub(super) fn new(
        piece: &'a str,
        template: &'a CompiledTemplate,
        parsed: &'a ParsedMetadata,
        fields: DeclaredFields,
        value_node: Arc<FlmSynthesizedSpec>,
        guard: GuardPolicy,
    ) -> Result<MetadataBindings<'a>, String> {
        let nothing = copy_pieces_into_value(&[], &template.tree().root(), ValueContent::Own, guard)
            .map_err(|error| error.to_string())?;
        let mut values = BTreeMap::new();
        for (_, reference) in template.placeholders() {
            let PlaceholderTarget::Extra(key) = &reference.target else { continue };
            let Some(field) = fields.get(key).filter(|_| !values.contains_key(key.as_str())) else { continue };
            let value = value_of(parsed, &MetaPath::of(key), &SchemaNodes::root(field.schema()), &nothing);
            values.insert(key.as_str(), value);
        }
        Ok(MetadataBindings { piece, template, parsed, fields, value_node, guard, values })
    }

    /// Whether the piece is placed: its template names no value, or one of the values that it
    /// names holds something to show. A placeholder that refers to the variable of a loop counts
    /// as the list of its loop, whose own placeholder is in the template too.
    pub(super) fn is_placed(&self) -> bool {
        let references = self.template.placeholders().map(|(_, reference)| reference);
        let mut named =
            references.filter(|reference| matches!(reference.target, PlaceholderTarget::Extra(_))).peekable();
        named.peek().is_none()
            || named.any(|reference| {
                let found = self.parsed.meta().lookup(&reference.written);
                found.is_some_and(|(path, _)| self.parsed.holds_text(&path))
            })
    }

    /// Whether the declared field `key` admits a list or a map at `path` below it.
    fn admits_collection(&self, key: &str, path: &[String]) -> bool {
        self.fields.get(key).is_some_and(|field| {
            let root = SchemaNodes::root(field.schema());
            path.iter().fold(root, |nodes, step| nodes.step(step)).states_collection()
        })
    }

    /// The position of the value node of the path `written` for the placeholder at `at`. The
    /// placeholders written as the path share the position of the first of them; one that
    /// reaches the path through the variable of a loop has its own.
    fn node_position(&self, written: &str, at: &FlmSpan) -> FlmSpan {
        let is_written = |node| self.template.placeholder(node).is_some_and(|found| found.written == written);
        let root = self.template.tree().root();
        let mut positions = root.descendants().filter(|node| is_written(node.id())).map(|node| node.span().clone());
        match positions.next() {
            Some(first) if first == *at || positions.any(|position| position == *at) => first,
            _ => at.clone(),
        }
    }
}

impl PlaceholderBindings for MetadataBindings<'_> {
    fn value<'v>(
        &'v self,
        target: &PlaceholderTarget,
        _substitution: Option<NodeSlice<'_, Flm>>,
    ) -> PlaceholderValue<'v> {
        match target {
            PlaceholderTarget::Extra(key) => {
                self.values.get(key.as_str()).map_or(PlaceholderValue::NoValue, PlaceholderValue::Data)
            }
            PlaceholderTarget::Argument(_) | PlaceholderTarget::Body | PlaceholderTarget::LoopVariable(_) => {
                PlaceholderValue::Unresolvable
            }
        }
    }

    fn written_form(
        &self,
        target: &PlaceholderTarget,
        path: &[String],
        at: &FlmSpan,
    ) -> Result<Option<Arc<NodeTree<Flm>>>, ExpandError> {
        let PlaceholderTarget::Extra(key) = target else { return Ok(None) };
        let written = std::iter::once(key).chain(path).map(String::as_str).collect::<Vec<_>>().join(".");
        let Some((found, value)) = self.parsed.meta().lookup(&written) else { return Ok(None) };
        if collection_kind(value).is_none() && !self.admits_collection(key, path) {
            return Ok(None);
        }
        let root = self.template.tree().root();
        let node = SynthesizedPiece {
            spec: Arc::clone(&self.value_node),
            slot: pres::BODY_SLOT,
            span: self.node_position(&written, at),
            state: Arc::clone(root.parsing_state()),
            body: Vec::new(),
            payload: Some(Arc::new(ValueRef { path: found, piece: self.piece.to_string() })),
        };
        copy_pieces_into_value(&[ValuePiece::Synthesized(&node)], &root, ValueContent::Own, self.guard)
            .map(Some)
            .map_err(|error| ExpandError::Hook { detail: error.to_string() })
    }
}

/// Returns the value that `parsed` holds at `path`, at which `nodes` are the nodes of the
/// field's schema. A text marked `markup` is its parsed tree. Where it could not be read, which
/// the parse reported, it is content that holds nothing, `nothing`, at a path that admits a
/// list or a map, whose value node stands for it, and no value elsewhere.
fn value_of(
    parsed: &ParsedMetadata,
    path: &MetaPath,
    nodes: &SchemaNodes<'_>,
    nothing: &Arc<NodeTree<Flm>>,
) -> TemplateValue {
    match (parsed.find_at(path), parsed.value_at(path)) {
        (Found::Parsed(text), _) => TemplateValue::Content(Arc::clone(text.tree())),
        (Found::Unread, _) if nodes.states_collection() => TemplateValue::Content(Arc::clone(nothing)),
        (Found::Absent | Found::Unread, _) | (_, None) => TemplateValue::Absent,
        (_, Some(Value::Array(items))) => TemplateValue::List(
            (0..items.len())
                .map(|index| {
                    value_of(parsed, &path.then(ValueStep::Index(index)), &nodes.step(&index.to_string()), nothing)
                })
                .collect(),
        ),
        (_, Some(Value::Object(entries))) => TemplateValue::Map(
            entries
                .keys()
                .map(|key| {
                    let below = path.then(ValueStep::Key(key.clone()));
                    (key.clone(), value_of(parsed, &below, &nodes.step(key), nothing))
                })
                .collect(),
        ),
        (_, Some(scalar)) => TemplateValue::from(scalar.clone()),
    }
}
