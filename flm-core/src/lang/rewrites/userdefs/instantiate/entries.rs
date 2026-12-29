//! The entries that a placeholder gives to a list
//! (see [entries of a list](super#entries-of-a-list)).

use std::sync::Arc;

use techy::core::node::{
    BuildId, CallableData, ChildRegion, ContentNodes, GroupData, NodeBuildError, NodeId, NodeKind,
    NodeRef, ParsedArgument, ParsedArguments, ParsedSlots,
};
use techy::core::specs::StandaloneArgumentsSpec;
use techy::core::{ParsingState, ParsingStateStack};
use techy::latexlike::standalone_arguments_form;
use techy::source::TextContent;
use techy::transform::{Restage, RestageVisitor, RestagedArgument};

use super::{
    inside_braces, is_kept_as_typed, stage_characters, stage_computed, underivable, Cx, Substitute,
    Surroundings,
};
use crate::lang::driver::derived_outside_parse;
use crate::lang::flm::{Flm, FlmGroupType};
use crate::lang::mint::specs::{list_at, ContentRegion, ListArgument, ListRecord, ValueRecord};
use crate::lang::rewrites::userdefs::diagnostics::UnwritablePlace;
use crate::lang::rewrites::userdefs::hook::ExpandError;
use crate::lang::rewrites::userdefs::template::{is_placeholder, single_node};
use crate::lang::rewrites::userdefs::values::TemplateValue;
use crate::lang::text::is_blank_text;

/// The list of a template that receives entries, at the place where its placeholder stands.
struct Receiver<'n> {
    /// The placeholder whose value gives the entries. The groups of the entries take its span.
    placeholder: NodeRef<'n, Flm>,
    /// The list, as the construct that takes it as an argument declares it.
    list: ListArgument<'n>,
    /// The parsing states of the content of the list and of what encloses it, the innermost
    /// first.
    states: Vec<Arc<ParsingState<Flm>>>,
    /// Whether the content of the list is kept as typed.
    as_typed: bool,
}

impl<'n> Receiver<'n> {
    /// The list `list`, in whose content `placeholder` stands.
    fn at(placeholder: NodeRef<'n, Flm>, list: ListArgument<'n>) -> Receiver<'n> {
        Receiver {
            placeholder,
            list,
            states: ParsingStateStack::from_node_ancestors(placeholder).iter().cloned().collect(),
            as_typed: is_kept_as_typed(&placeholder),
        }
    }

    /// The parsing state of the content of the list.
    fn state(&self) -> &Arc<ParsingState<Flm>> {
        self.states.first().unwrap_or(self.placeholder.parsing_state())
    }

    /// Adds a group of `data` over the added `children`, under the parsing state `state`.
    fn group(
        &self,
        data: GroupData<Flm>,
        state: &Arc<ParsingState<Flm>>,
        children: Vec<BuildId>,
        cx: &mut Cx<'_>,
    ) -> Result<BuildId, ExpandError> {
        let span = self.placeholder.span().clone();
        stage_computed(NodeKind::group(data), span, Arc::clone(state), children, cx)
    }

    /// Adds an entry of the list for each of `contents`, the content of the entry. The last entry
    /// ends with the delimiter `close`.
    fn entries(
        &self,
        contents: Vec<Vec<BuildId>>,
        close: &TextContent,
        cx: &mut Cx<'_>,
    ) -> Result<Vec<BuildId>, ExpandError> {
        let count = contents.len();
        let entries = contents.into_iter().enumerate().map(|(position, content)| {
            let close = if position + 1 == count { close.clone() } else { TextContent::Owned(Box::from(",")) };
            self.group(GroupData::untyped("", close), self.state(), content, cx)
        });
        entries.collect()
    }
}

/// Whether `value` gives the entries of a list: a list or a map.
fn gives_entries(value: &TemplateValue) -> bool {
    matches!(value, TemplateValue::List(_) | TemplateValue::Map(_))
}

/// The nodes `nodes`, the content of an entry, or none if they hold only whitespace and comments.
/// The parser does not record such a stretch of a list as an entry.
fn unless_blank(nodes: Vec<BuildId>, cx: &mut Cx<'_>) -> Vec<BuildId> {
    let is_blank = cx.builder().staged_children(&nodes).iter().all(|node| match node.kind() {
        NodeKind::Comment { .. } => true,
        NodeKind::Chars { content } => is_blank_text(content.resolve(node.span().source())),
        _ => false,
    });
    if is_blank { Vec::new() } else { nodes }
}

/// What the value of a placeholder gives to a list, in place of the entry that consists of this
/// placeholder.
enum Given {
    /// A list or a map gives the content of each of its entries.
    Entries(Vec<Vec<BuildId>>),
    /// A value of another type gives the content of one entry. An absent value, a blank text and
    /// blank content give no node, and so no entry.
    Content(Vec<BuildId>),
}

/// The visitor that copies content exactly, with the added nodes `by` in place of the node `node`.
struct Replace {
    node: NodeId,
    by: Vec<BuildId>,
}

impl RestageVisitor<Flm, (), ()> for Replace {
    type Error = ExpandError;

    fn restage(&mut self, node: NodeRef<'_, Flm>, _cx: &mut Cx<'_>) -> Result<Restage<()>, ExpandError> {
        if node.id() == self.node {
            return Ok(Restage::Emit(std::mem::take(&mut self.by)));
        }
        Ok(Restage::Descend(()))
    }
}

/// Whether `node` is a group without a class: a list, one of its entries, or a key.
fn is_classless_group(node: &NodeRef<'_, Flm>) -> bool {
    node.group().is_some_and(|group| group.group_type.is_none())
}

/// The list that has `node` as one of its entries, if this entry consists of one placeholder,
/// whitespace and comments aside.
fn receiver_of_entry<'n>(node: &NodeRef<'n, Flm>) -> Option<Receiver<'n>> {
    if !(is_classless_group(node) && is_classless_group(&node.parent()?)) {
        return None;
    }
    let key = single_node(node.children()).filter(is_classless_group)?;
    let placeholder = single_node(key.children()).filter(is_placeholder)?;
    let owner = std::iter::successors(node.parent(), |node| node.parent()).find(|node| node.is_callable())?;
    match ContentRegion::holding(&owner, node)? {
        ContentRegion::Argument(index) => Some(Receiver::at(placeholder, list_at(&owner, index)?)),
        _ => None,
    }
}

/// The list that the argument at position `index` of `node` can be, and the group of this argument,
/// if the argument is written in its plain form and consists of one placeholder, whitespace and
/// comments aside. Braces around the placeholder keep the plain form.
fn receiver_in_plain_form<'n>(
    node: &NodeRef<'n, Flm>,
    index: usize,
) -> Option<(Receiver<'n>, NodeRef<'n, Flm>)> {
    let list = list_at(node, index).filter(|list| list.record.plain_form)?;
    let placeholder = single_node(node.argument_content_nodes(index)?).filter(is_placeholder)?;
    let group = placeholder.parent()?;
    let (open, _) = group.group_delimiters()?;
    (open.chars().eq([list.record.delimiters.0])).then(|| (Receiver::at(placeholder, list), group))
}

impl<'a> Substitute<'a> {
    /// Builds the entries that replace `node`, or returns `None` if `node` is not an entry of a
    /// list that consists of one placeholder.
    pub(super) fn entries_for(
        &mut self,
        node: &NodeRef<'_, Flm>,
        cx: &mut Cx<'_>,
    ) -> Result<Option<Vec<BuildId>>, ExpandError> {
        let (Some(receiver), Some(entry)) = (receiver_of_entry(node), node.group()) else {
            return Ok(None);
        };
        let around = self.around_entry(&receiver);
        Ok(Some(match self.given_to(&receiver, around, cx)? {
            Given::Entries(contents) => receiver.entries(contents, &entry.close, cx)?,
            Given::Content(nodes) if nodes.is_empty() => Vec::new(),
            Given::Content(nodes) => {
                cx.restage_subtree(*node, &mut Replace { node: receiver.placeholder.id(), by: nodes })?
            }
        }))
    }

    /// Builds the copy of the callable `node` in which each argument that is written in its plain
    /// form, as one placeholder, holds what the value of this placeholder gives. Returns `None` if
    /// `node` has no such argument.
    pub(super) fn with_plain_forms(
        &mut self,
        node: &NodeRef<'_, Flm>,
        cx: &mut Cx<'_>,
    ) -> Result<Option<BuildId>, ExpandError> {
        let Some(data) = node.callable() else {
            return Ok(None);
        };
        let receivers: Vec<_> =
            (0..data.arguments.len()).map(|index| receiver_in_plain_form(node, index)).collect();
        if receivers.iter().all(Option::is_none) {
            return Ok(None);
        }
        let mut arguments = Vec::with_capacity(receivers.len());
        for (index, receiver) in receivers.iter().enumerate() {
            arguments.push(match receiver {
                Some((receiver, group)) => self.plain_argument(node, index, receiver, group, cx)?,
                None => cx.restage_argument(*node, index, self)?,
            });
        }
        let mut slots = Vec::with_capacity(data.slots.len());
        for index in 0..data.slots.len() {
            slots.push(cx.restage_slot(*node, index, self)?);
        }
        Ok(Some(cx.restage_invocation::<ExpandError>(*node, arguments, slots, ())?))
    }

    /// Builds the argument at position `index` of `node`, whose plain form `group` holds the
    /// placeholder of `receiver`: the list form if the value of the placeholder gives the entries of
    /// a list or a map, and otherwise the plain form, which is empty if the value gives no entry.
    fn plain_argument(
        &mut self,
        node: &NodeRef<'_, Flm>,
        index: usize,
        receiver: &Receiver<'_>,
        group: &NodeRef<'_, Flm>,
        cx: &mut Cx<'_>,
    ) -> Result<RestagedArgument<Flm>, ExpandError> {
        let around = self.surroundings_of(&receiver.placeholder);
        let nodes = match self.given_to(receiver, around, cx)? {
            Given::Entries(contents) if !contents.is_empty() => {
                return list_argument(node, index, receiver, group, contents, cx);
            }
            Given::Entries(_) => Vec::new(),
            Given::Content(nodes) => nodes,
        };
        let mut replace = Replace { node: receiver.placeholder.id(), by: nodes };
        Ok(cx.restage_argument(*node, index, &mut replace)?)
    }

    /// Builds what the value of the placeholder of `receiver` gives to the list, by the type of the
    /// value. Whether the bindings have a written form for the value has no effect. `around` is
    /// what stands around the content of the one entry that a value other than a list or a map
    /// gives.
    fn given_to(
        &mut self,
        receiver: &Receiver<'_>,
        around: Surroundings,
        cx: &mut Cx<'_>,
    ) -> Result<Given, ExpandError> {
        let found = self.found_at(&receiver.placeholder)?;
        Ok(match found.data() {
            Some(value) if gives_entries(value) => Given::Entries(self.contents(receiver, value, cx)?),
            Some(value) => {
                Given::Content(self.content_of_entry(receiver, around, UnwritablePlace::Shown, value, cx)?)
            }
            None => Given::Content(unless_blank(self.write(&receiver.placeholder, around, &found, cx)?, cx)),
        })
    }

    /// Builds the content of the one entry that `value` gives: its nodes, or its characters, with
    /// the surroundings `around`. The result is empty for a value that gives no entry, and for a
    /// list or a map, which is reported for the place `place`.
    fn content_of_entry(
        &mut self,
        receiver: &Receiver<'_>,
        around: Surroundings,
        place: UnwritablePlace,
        value: &TemplateValue,
        cx: &mut Cx<'_>,
    ) -> Result<Vec<BuildId>, ExpandError> {
        // In a formula, a blank text would be written as a command.
        if matches!(value, TemplateValue::Text(text) if is_blank_text(text)) {
            return Ok(Vec::new());
        }
        let nodes = self.write_at(&receiver.placeholder, receiver.state(), around, place, value, cx)?;
        Ok(unless_blank(nodes, cx))
    }

    /// What stands around the content of an entry of the list of `receiver` that has no value. In a
    /// key-value argument, this content is a key, which is data and never part of a formula.
    fn around_entry(&self, receiver: &Receiver<'_>) -> Surroundings {
        if receiver.list.record.values.is_some() {
            return Surroundings::Characters(Arc::clone(receiver.state()));
        }
        let states = ParsingStateStack::from_states(receiver.states.clone());
        self.surroundings_at(receiver.state(), states, receiver.as_typed)
    }

    /// Builds the content of each entry that `value` gives to the list of `receiver`: one for each
    /// item of a list, and one for each key of a map. A value of another type, which the value of a
    /// key declared as a list can be, gives one entry.
    fn contents(
        &mut self,
        receiver: &Receiver<'_>,
        value: &TemplateValue,
        cx: &mut Cx<'_>,
    ) -> Result<Vec<Vec<BuildId>>, ExpandError> {
        let mut contents = Vec::new();
        match (value, &receiver.list.record.values) {
            (TemplateValue::Map(map), Some(values)) => {
                for (key, value) in map {
                    contents.extend(self.keyed_entry(receiver, key, value, values.of(key), cx)?);
                }
            }
            (TemplateValue::Map(_), None) => {
                self.report_unwritable(&receiver.placeholder, value, UnwritablePlace::CommaList)?;
            }
            (TemplateValue::List(items), _) => {
                for (position, item) in items.iter().enumerate() {
                    contents.extend(self.item_entry(receiver, position, item, cx)?);
                }
            }
            (value, _) => contents.extend(self.item_entry(receiver, 0, value, cx)?),
        }
        Ok(contents)
    }

    /// Builds the content of the entry that holds `item`, the item at position `position` of a
    /// list, alone. Returns `None` for an item that gives no entry.
    fn item_entry(
        &mut self,
        receiver: &Receiver<'_>,
        position: usize,
        item: &TemplateValue,
        cx: &mut Cx<'_>,
    ) -> Result<Option<Vec<BuildId>>, ExpandError> {
        let around = self.around_entry(receiver);
        let nodes = self.content_of_entry(receiver, around, UnwritablePlace::Item { position }, item, cx)?;
        if nodes.is_empty() {
            return Ok(None);
        }
        Ok(Some(vec![receiver.group(GroupData::untyped("", ""), receiver.state(), nodes, cx)?]))
    }

    /// Builds the content of the entry for the key `key` with the value `value`, which `declared`
    /// describes: the key alone for the value `true`, and otherwise the key and its value. Returns
    /// `None` for a key that gives no entry.
    fn keyed_entry(
        &mut self,
        receiver: &Receiver<'_>,
        key: &str,
        value: &TemplateValue,
        declared: &ValueRecord,
        cx: &mut Cx<'_>,
    ) -> Result<Option<Vec<BuildId>>, ExpandError> {
        let value = match value {
            TemplateValue::Absent => return Ok(None),
            TemplateValue::Bool(true) => None,
            value => match self.value_of_key(receiver, key, value, declared, cx)? {
                Some(value) => Some(value),
                None => return Ok(None),
            },
        };
        let root = self.templates[0].tree().root();
        // The parser records an empty key as a group without content.
        let characters = match key {
            "" => Vec::new(),
            key => vec![stage_characters(&root, receiver.state(), key.to_string(), cx)?],
        };
        let key = receiver.group(GroupData::untyped("", ""), receiver.state(), characters, cx)?;
        Ok(Some(std::iter::once(key).chain(value).collect()))
    }

    /// Builds the node of the value `value` of the key `key`, as the parser of the list records the
    /// value of an entry `key={…}`, or `key=[…]` for a key that is declared as a list between
    /// brackets. The declaration `declared` of the key states the parsing state of the value, and
    /// whether it is kept as typed. Returns `None` for a list or a map that the declaration does
    /// not accept, which is reported.
    fn value_of_key(
        &mut self,
        receiver: &Receiver<'_>,
        key: &str,
        value: &TemplateValue,
        declared: &ValueRecord,
        cx: &mut Cx<'_>,
    ) -> Result<Option<BuildId>, ExpandError> {
        let list = declared.list.as_ref();
        let is_accepted = match value {
            TemplateValue::List(_) => list.is_some(),
            TemplateValue::Map(_) => list.is_some_and(|list| list.values.is_some()),
            _ => true,
        };
        let place = UnwritablePlace::Key { key: key.to_string() };
        if !is_accepted {
            self.report_unwritable(&receiver.placeholder, value, place)?;
            return Ok(None);
        }

        let template = self.templates[0];
        let state = match &declared.spec.parsing_state_delta {
            Some(delta) => {
                let states = ParsingStateStack::from_states(receiver.states.clone());
                derived_outside_parse(&states, delta, template.standard_state()).map_err(underivable)?
            }
            None => Arc::clone(receiver.state()),
        };
        let as_typed = receiver.as_typed || declared.as_typed;
        let (open, close) = list.map_or(('{', '}'), |list| list.delimiters);
        let inside = if open == '{' { inside_braces(&state)? } else { Arc::clone(&state) };
        let states = receiver.states.iter().cloned();
        let states: Vec<_> = [&inside, &state].into_iter().cloned().chain(states).collect();
        let plain = GroupData::new(FlmGroupType::Content, open.to_string(), close.to_string());
        let (group, content) = match list {
            Some(record) if gives_entries(value) || !record.plain_form => {
                let list = ListArgument { owner: receiver.list.owner, record };
                let nested = Receiver { placeholder: receiver.placeholder, list, states, as_typed };
                let contents = self.contents(&nested, value, cx)?;
                let is_plain = contents.is_empty() && record.plain_form;
                let content = nested.entries(contents, &TextContent::empty(), cx)?;
                (if is_plain { plain } else { list_group(record) }, content)
            }
            _ => {
                let around = self.surroundings_at(&inside, ParsingStateStack::from_states(states), as_typed);
                (plain, self.write_at(&receiver.placeholder, &inside, around, place, value, cx)?)
            }
        };

        let root = template.tree().root();
        let separator = stage_characters(&root, receiver.state(), String::from("="), cx)?;
        let count = count_of(&content)?;
        let mut group = receiver.group(group, &state, content, cx)?;
        let content = ContentNodes::InChildrenOf(group, 0..count);
        if declared.as_typed {
            group = receiver.group(GroupData::new(FlmGroupType::OpaqueWrapper, "", ""), &state, vec![group], cx)?;
        }
        let region = ChildRegion::new(0..2, content);
        let argument = ParsedArgument::provided(Arc::clone(&declared.spec), region, ());
        let form = standalone_arguments_form::<Flm>();
        let owner = Some(Arc::clone(receiver.list.owner));
        let kind = NodeKind::callable(CallableData {
            callable_type: form.callable_type,
            name: "".into(),
            spec: Arc::new(StandaloneArgumentsSpec::new(owner, [Arc::clone(&declared.spec)])),
            arguments: ParsedArguments::from(vec![argument]),
            slots: ParsedSlots::empty(),
            invocation_syntax: form.invocation_syntax,
        });
        let span = receiver.placeholder.span().clone();
        Ok(Some(stage_computed(kind, span, Arc::clone(receiver.state()), vec![separator, group], cx)?))
    }
}

/// The group of the list that `record` describes: one without a class, with its delimiters.
fn list_group(record: &ListRecord) -> GroupData<Flm> {
    let (open, close) = record.delimiters;
    GroupData::untyped(open.to_string(), close.to_string())
}

/// The number of the nodes `children`, for a record of a node that holds them.
fn count_of(children: &[BuildId]) -> Result<u32, ExpandError> {
    u32::try_from(children.len()).map_err(|_| ExpandError::Build(NodeBuildError::TooManyNodes))
}

/// Builds the argument at position `index` of `node`, whose plain form `group` holds the placeholder
/// of `receiver`, in its list form with an entry for each of `contents`: the group of a list takes
/// the place of `group`.
fn list_argument(
    node: &NodeRef<'_, Flm>,
    index: usize,
    receiver: &Receiver<'_>,
    group: &NodeRef<'_, Flm>,
    contents: Vec<Vec<BuildId>>,
    cx: &mut Cx<'_>,
) -> Result<RestagedArgument<Flm>, ExpandError> {
    let entries = receiver.entries(contents, &TextContent::empty(), cx)?;
    let count = count_of(&entries)?;
    let list = NodeKind::group(list_group(receiver.list.record));
    let list = stage_computed(list, group.span().clone(), Arc::clone(group.parsing_state()), entries, cx)?;
    let mut replace = Replace { node: group.id(), by: vec![list] };
    let restaged = cx.restage_argument(*node, index, &mut replace)?;
    // The driver keeps the range of the one child that the group of the plain form had.
    let content = ContentNodes::InChildrenOf(list, 0..count);
    Ok(RestagedArgument::provided(Arc::clone(restaged.spec()), restaged.nodes().to_vec(), content, ()))
}
