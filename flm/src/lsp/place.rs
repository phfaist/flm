//! This module finds what the text of a document is at a given position, as the parser read it.
//!
//! The function [`place_at`] takes a finished build and an offset in one of its files, and returns
//! a [`Place`]. The place contains the *construct* at the position, which is a command, an
//! environment or a special character sequence. It also specifies whether the position is in the
//! name of the construct or in one of its arguments, and in which item, key or value of the
//! argument. The answer to every request about a position starts with this function.
//!
//! **The source of the place.** The place is determined from the nodes of the document as parsed,
//! before the rewrite passes, so every construct is found as the author wrote it. The content of
//! an argument is interpreted from the declaration of the argument ([`ArgDef`]), which contains its
//! role and its keys. This module does not parse the text of an argument itself, and does not treat
//! any construct specially by its name.
//!
//! **The node at a position.** A position lies between two characters. It belongs to the node of the
//! character *before* it, since the cursor is there after typing. In `\emph{a}|b`, the position `|`
//! is at the end of `\emph{a}`; in `a|\emph{b}`, it is in the text `a`. Every position between the
//! delimiters of an argument belongs to the argument, also when the argument has no content yet.
//!
//! **Text being typed.** An argument whose closing delimiter is missing extends to the end of the
//! text, so its last item contains all the text up to there. The place contains this item as the
//! parser read it. A completion uses a build in which the argument is closed
//! ([`unclosed`](super::unclosed)).

use std::ops::Range;
use std::sync::Arc;

use flm_core::core::registry::Declarations;
use flm_core::core::run::Run;
use flm_core::lang::mint::{
    ArgDef, CallableKind, ElementDef, KeyValsKey, SyntaxDef, TackOnField, arg_is_key_vals, field_name,
    is_key_vals_value,
};
use flm_core::lang::structural::PARBREAK;
use flm_core::lang::{Flm, FlmCallableType, FlmSource, FlmSpan};
use flm_core::model::addr::NodeAddr;
use flm_core::model::element::ElementSpec;
use flm_core::techy::core::node::{NodeRef, NodeSlice, NodeTree};
use flm_core::techy::extract::{KeyValsArgument, ParsedKeyVals, keyvals_argument};
use flm_core::techy::latexlike::{InvocationSyntaxData, Mode};
use flm_core::techy::source::{SourcePos, TextContent};
use flm_host::place::ContentOffsets;

use super::positions::offset_in_content;
use super::texts::RealPath;

/// What a position of a file is in.
#[derive(Debug, Clone)]
pub(super) struct Place<'a> {
    /// The innermost node that holds the position. Its parsing state tells which commands an
    /// author can write there.
    pub(super) node: NodeRef<'a, Flm>,
    /// The innermost construct that holds the position; `None` in text that is in none.
    pub(super) construct: Option<Construct<'a>>,
    /// The text of the innermost of what holds the position: the item, the key or the content of
    /// an argument, else the name of the construct, else the construct, else the node. An item
    /// that is not written yet has an empty span.
    pub(super) span: FlmSpan,
    /// The part of the text of `span` before the position.
    pub(super) before: &'a str,
}

/// A command, an environment or a special character sequence that holds a position.
#[derive(Debug, Clone)]
pub(super) struct Construct<'a> {
    pub(super) node: NodeRef<'a, Flm>,
    /// The declaration of the tack-on field that the construct is, such as the `\label` after a
    /// heading.
    pub(super) field: Option<&'a TackOnField>,
    /// Where in the construct the position is.
    pub(super) part: Part<'a>,
}

/// The part of a construct that holds a position.
#[derive(Debug, Clone)]
pub(super) enum Part<'a> {
    /// Its name, without the escape character: that of a command, that in the `\begin` or the
    /// `\end` of an environment, or the special character sequence itself.
    Name,
    /// One of its arguments.
    Argument(Argument<'a>),
    /// Anything else, such as the body of an environment, or a delimiter.
    Elsewhere,
}

/// An argument that holds a position, or, when the position is in the value of a key, this value,
/// which is declared as an argument.
#[derive(Debug, Clone)]
pub(super) struct Argument<'a> {
    /// The declaration of the argument, or of the value; `None` when there is none, for the
    /// value of a key that the argument does not declare.
    pub(super) declaration: Option<&'a ArgDef>,
    /// Where in the argument the position is.
    pub(super) part: ArgumentPart<'a>,
}

/// The part of an argument that holds a position.
#[derive(Debug, Clone)]
pub(super) enum ArgumentPart<'a> {
    /// The content of an argument that is not a list. A key-value argument in its plain form
    /// (`\item[My tag]`) is one, so its content can be the beginning of a key.
    Content,
    /// An item of a comma-separated argument.
    Item,
    /// A key of a key-value argument.
    Key {
        /// The declaration of the key written, if the argument declares it.
        declaration: Option<&'a KeyValsKey>,
        /// The names of the keys in the other entries of the argument.
        others: Vec<String>,
    },
    /// Between the items, the keys and the values: a separator, or the whitespace and the
    /// comments around them.
    Between,
}

/// Returns the place at the byte offset `offset` of the file `file`, counted from the top of the
/// file, in the document that `run` processed. `contents` are the contents of the files of the
/// same build, and the offset is one in the text that this build read ([`is_text_of_build`]).
/// Returns `None` when the document does not include the file, and for an offset in the front matter
/// or past the end of the file. In a file that the document includes several times, the place is
/// the one in its first inclusion.
pub(super) fn place_at<'a>(
    run: &'a Run,
    contents: &ContentOffsets,
    file: &RealPath,
    offset: usize,
) -> Option<Place<'a>> {
    let (node, position) = run.doc().content().trees().find_map(|(_, fragment)| {
        let tree = fragment.tree();
        sources(tree).into_iter().find_map(|source| {
            let is_file = RealPath::of_source(source).as_ref() == Some(file);
            let position = is_file.then(|| offset_in_content(contents, source, offset)).flatten()?;
            // At the start of the content, no character is before the position.
            let before = source.content()[..position].char_indices().next_back().map_or(0, |(at, _)| at);
            Some((tree.node_at(&SourcePos::new(source, before))?, position))
        })
    })?;
    let source = node.span().source();
    let search = Search { declarations: run.plan().registry().declarations(), position };
    let (construct, range) = match around(node).find(is_construct) {
        Some(node) => {
            let (part, range) = search.part_of(node);
            let field = field_declaration(search.declarations, node);
            (Some(Construct { node, field, part }), range)
        }
        None => (None, node.span().range()),
    };
    let before = source.content().get(range.start..position).unwrap_or_default();
    Some(Place { node, construct, span: FlmSpan::new(source, range), before })
}

/// Whether `run` read the text `text` from the file `file`: each content of the file in the document is
/// that of `text`, a text of the whole file. A file that is not open can have changed on the disk
/// since the build. `contents` are the contents of the files of the build.
pub(super) fn is_text_of_build(run: &Run, contents: &ContentOffsets, file: &RealPath, text: &str) -> bool {
    run.doc().content().trees().flat_map(|(_, fragment)| sources(fragment.tree())).all(|source| {
        let start = contents.offset_of(source).filter(|_| RealPath::of_source(source).as_ref() == Some(file));
        start.is_none_or(|start| text.get(start..) == Some(source.content()))
    })
}

/// A value written in an argument of a construct ([`written_values`]).
#[derive(Debug, Clone)]
pub(super) struct WrittenValue<'a> {
    /// The declaration of the argument, or of the value of the key; `None` when there is none.
    pub(super) declaration: Option<&'a ArgDef>,
    pub(super) text: FlmSpan,
    /// Whether it is the whole content of an argument of the construct itself: neither an item of a
    /// list, nor in the value of a key.
    pub(super) is_own_content: bool,
}

/// Returns the values in the frozen trees of `run` that are the text of `place`, in document order,
/// each after the address of its construct and the construct. `place` is in the same run. The tables of the
/// run and the summary of the build name the nodes of these trees.
///
/// Only the content or an item of an argument, that of the value of a key included, is a value; at any
/// other place there is none. An argument of a user definition is found where the definition puts it:
/// for `thm:big` in `\myref{thm:big}`, with a definition that writes `\ref{#1}`, it is the item of this
/// `\ref`.
///
/// **Not covered yet.** A value that is not one text of one source is not found:
///
/// - a text that a user definition joins with its own, such as `big` in `\two{big}` with
///   `\ref{thm:#1}`;
/// - a content that begins or ends with the use of a user definition, such as the text shown for the
///   link `\hyperref[thm:big]{\foo and more}`.
pub(super) fn frozen_values<'a>(
    run: &'a Run,
    place: &Place<'_>,
) -> impl Iterator<Item = (NodeAddr, NodeRef<'a, Flm>, WrittenValue<'a>)> {
    let part = place.construct.as_ref().map(|construct| &construct.part);
    let is_value = |part: &&Part<'_>| {
        matches!(part, Part::Argument(Argument { part: ArgumentPart::Content | ArgumentPart::Item, .. }))
    };
    let text = part.filter(is_value).map(|_| place.span.clone());
    let declarations = run.plan().registry().declarations();
    text.into_iter().flat_map(move |text| {
        run.walk().filter(|(_, node)| is_construct(node)).flat_map(move |(addr, node)| {
            let mut values = written_values(declarations, node);
            values.retain(|value| value.text == text);
            values.into_iter().map(move |value| (addr, node, value))
        })
    })
}

/// Returns the values written in the arguments of the construct `node`, in their order: the content of
/// each argument that is not a list, each item of a list, and the value of each key. A value that is
/// not one text of one source is left out: an empty one, or one that a user definition puts together
/// from its own text and an argument.
pub(super) fn written_values<'a>(declarations: &'a Declarations, node: NodeRef<'_, Flm>) -> Vec<WrittenValue<'a>> {
    fn add<'a>(
        node: NodeRef<'_, Flm>,
        index: usize,
        declaration: Option<&'a ArgDef>,
        is_own: bool,
        values: &mut Vec<WrittenValue<'a>>,
    ) {
        let text = |nodes: NodeSlice<'_, Flm>| {
            let (start, end) = (nodes.first()?.span().clone(), nodes.last()?.span().clone());
            let is_one = Arc::ptr_eq(start.source(), end.source());
            is_one.then(|| FlmSpan::new(start.source(), start.start()..end.end()))
        };
        let list = arg_is_key_vals(&node, index).then(|| keyvals_argument(node, index));
        let Some(Ok(Some(KeyValsArgument::List(entries)))) = list else {
            let content = node.argument_content_nodes(index).and_then(text);
            values.extend(content.map(|text| WrittenValue { declaration, text, is_own_content: is_own }));
            return;
        };
        let keys = declaration.and_then(|declaration| declaration.kind.key_vals_keys());
        for entry in entries.iter() {
            match (keys, entry.value()) {
                (None, _) => {
                    let item = text(entry.key_nodes());
                    values.extend(item.map(|text| WrittenValue { declaration, text, is_own_content: false }));
                }
                (Some(keys), Some(value)) => {
                    let name = entry.key().ok();
                    let key = keys.iter().find(|key| name.as_ref().is_some_and(|name| *key.name == **name));
                    add(value.node(), 0, key.map(|key| &key.value), false, values);
                }
                (Some(_), None) => {}
            }
        }
    }

    let written = argument_declarations(declarations, node);
    let mut values = Vec::new();
    for index in 0..node.arguments().map_or(0, |arguments| arguments.len()) {
        add(node, index, written.get(index), true, &mut values);
    }
    values
}

/// Returns the texts that the nodes of `tree` are written in, in the order in which they are
/// first met: that of the tree, and those of the files included in it.
fn sources(tree: &NodeTree<Flm>) -> Vec<&Arc<FlmSource>> {
    let mut sources: Vec<&Arc<FlmSource>> = Vec::new();
    for node in tree.iter_storage_order() {
        let source = node.span().source();
        if !sources.iter().rev().any(|met| Arc::ptr_eq(met, source)) {
            sources.push(source);
        }
    }
    sources
}

/// Returns `node` and the nodes around it in the same text, from the innermost outward. The
/// command that includes a file is not around the content of the file.
fn around(node: NodeRef<'_, Flm>) -> impl Iterator<Item = NodeRef<'_, Flm>> {
    let source = node.span().source();
    std::iter::successors(Some(node), |node| node.parent()).take_while(|node| Arc::ptr_eq(node.span().source(), source))
}

/// Whether `node` is a construct: neither text, nor a group, nor the value of a key, nor a
/// paragraph break, which the parser records in the form of a special character sequence.
fn is_construct(node: &NodeRef<'_, Flm>) -> bool {
    node.is_callable() && !is_key_vals_value(node) && node.ext().element.name != PARBREAK
}

/// Returns the declaration of the construct `node` in `declarations`, or `None` when no feature
/// declares it. When a feature declares one element under one name several times, it is the
/// declaration for the parsing mode in which the construct is written.
fn declaration<'a>(declarations: &'a Declarations, node: NodeRef<'_, Flm>) -> Option<&'a ElementDef> {
    let mode = node.parsing_state().mode();
    declaration_of(declarations, &node.ext().element, node.callable_type()?, node.name()?, mode)
}

/// Returns the declaration in `declarations` of the element `element` as a construct of the type
/// `callable_type`, written `name` in the parsing mode `mode`, or `None` when no feature declares it.
pub(super) fn declaration_of<'a>(
    declarations: &'a Declarations,
    element: &Arc<ElementSpec>,
    callable_type: FlmCallableType,
    name: &str,
    mode: Mode,
) -> Option<&'a ElementDef> {
    let kind = match callable_type {
        FlmCallableType::Macro => CallableKind::Macro,
        FlmCallableType::Environment => CallableKind::Environment,
        FlmCallableType::Specials => CallableKind::Specials,
        FlmCallableType::Placeholder | FlmCallableType::Presentation => return None,
    };
    let is_it = |def: &&ElementDef| {
        let is_named = match &def.syntax {
            SyntaxDef::Specials { trigger, .. } => trigger == name,
            _ => def.names.iter().any(|written| written == name),
        };
        Arc::ptr_eq(&def.element, element)
            && def.syntax.kind() == Some(kind)
            && def.modes.contains(&mode)
            && is_named
    };
    let scoped = declarations.scoped_packages().iter().flat_map(|package| &package.elements);
    declarations.elements().iter().chain(scoped).rfind(is_it)
}

/// Returns the declaration of the tack-on field `node`, from the construct that absorbs it, or
/// `None` when `node` is no field.
fn field_declaration<'a>(declarations: &'a Declarations, node: NodeRef<'_, Flm>) -> Option<&'a TackOnField> {
    let name = field_name(&node)?;
    let mut inner = node;
    let holder = std::iter::successors(node.parent(), |node| node.parent()).find(|outer| {
        let found = outer.is_callable();
        if !found {
            inner = *outer;
        }
        found
    })?;
    let at = inner.id().index() as u32;
    let index = (0..holder.arguments()?.len())
        .find(|&index| holder.argument_nodes(index).is_some_and(|nodes| nodes.range().contains(&at)))?;
    let fields = argument_declarations(declarations, holder).get(index)?.kind.tack_on_fields()?;
    fields.iter().find(|field| field.name == name)
}

/// Returns the declarations of the arguments of the construct `node`, in the order of the
/// arguments; none when the construct has no declaration.
pub(super) fn argument_declarations<'a>(declarations: &'a Declarations, node: NodeRef<'_, Flm>) -> &'a [ArgDef] {
    match field_declaration(declarations, node) {
        Some(field) => &field.args,
        None => declaration(declarations, node).map_or(&[], |def| def.syntax.args()),
    }
}

/// Whether the argument with the declaration `declaration` has the role `role`.
pub(super) fn has_role(declaration: &ArgDef, role: &str) -> bool {
    declaration.role.as_ref().is_some_and(|declared| **declared == *role)
}

/// The search for the part of a construct that holds the position `position`, a byte offset in the
/// text of the construct. Each step returns the part with its range in this text.
struct Search<'a> {
    declarations: &'a Declarations,
    position: usize,
}

impl<'a> Search<'a> {
    /// Whether `range` holds the position, its two ends included.
    fn is_in(&self, range: &Range<usize>) -> bool {
        range.start <= self.position && self.position <= range.end
    }

    /// Returns the part of the construct `node` that holds the position.
    fn part_of(&self, node: NodeRef<'a, Flm>) -> (Part<'a>, Range<usize>) {
        if let Some(name) = names(node).into_iter().find(|name| self.is_in(name)) {
            return (Part::Name, name);
        }
        let declarations = argument_declarations(self.declarations, node);
        let mut arguments = 0..node.arguments().map_or(0, |arguments| arguments.len());
        let found = arguments.find_map(|index| self.argument(node, index, declarations.get(index)));
        match found {
            Some((argument, range)) => (Part::Argument(argument), range.unwrap_or_else(|| node.span().range())),
            None => (Part::Elsewhere, node.span().range()),
        }
    }

    /// Returns the argument of `node` with the index `index`, whose declaration is `declaration`,
    /// when it holds the position. `node` is a construct, or the value of a key, which has one
    /// argument. The range is `None` when the position is between the items of a list, or in the
    /// whitespace around a content.
    fn argument(
        &self,
        node: NodeRef<'a, Flm>,
        index: usize,
        declaration: Option<&'a ArgDef>,
    ) -> Option<(Argument<'a>, Option<Range<usize>>)> {
        inside(node, index).filter(|inside| self.is_in(inside))?;
        let list = arg_is_key_vals(&node, index).then(|| keyvals_argument(node, index));
        if let Some(Ok(Some(KeyValsArgument::List(entries)))) = list {
            return Some(self.entry(entries, declaration));
        }
        let range = self.range_of(node.argument_content_nodes(index)?);
        let part = if range.is_some() { ArgumentPart::Content } else { ArgumentPart::Between };
        Some((Argument { declaration, part }, range))
    }

    /// Returns the part that holds the position in the list `entries`, an argument with the
    /// declaration `declaration`. Where nothing is written between two separators, there is an
    /// empty item, or an empty key.
    fn entry(
        &self,
        entries: ParsedKeyVals<'a, Flm>,
        declaration: Option<&'a ArgDef>,
    ) -> (Argument<'a>, Option<Range<usize>>) {
        // Each entry extends to the separator after it, which is the closing delimiter of its group.
        let held = entries.list().children().iter().find(|group| {
            let separator = group.group_delimiters().map_or(0, |(_, close)| close.len());
            self.is_in(&(group.span().start()..group.span().end() - separator))
        });
        let entry = held.and_then(|held| entries.iter().find(|entry| entry.node().id() == held.id()));
        let keys = declaration.and_then(|declaration| declaration.kind.key_vals_keys());
        let written = entry.and_then(|entry| {
            let name = entry.key().ok()?;
            keys?.iter().find(|key| *key.name == *name)
        });

        let range = match entry {
            Some(entry) if self.is_in(&entry.key_node().span().range()) => self.range_of(entry.key_nodes()),
            Some(entry) => {
                let declaration = written.map(|key| &key.value);
                match entry.value().and_then(|value| self.argument(value.node(), 0, declaration)) {
                    Some(value) => return value,
                    None => None,
                }
            }
            None => Some(self.position..self.position),
        };
        let part = match (&range, keys) {
            (None, _) => ArgumentPart::Between,
            (Some(_), Some(_)) => {
                let others = entries.iter().filter(|other| held.is_none_or(|held| other.node().id() != held.id()));
                let others = others.filter_map(|other| other.key().ok().map(|name| name.to_string()));
                ArgumentPart::Key { declaration: written, others: others.collect() }
            }
            (Some(_), None) => ArgumentPart::Item,
        };
        (Argument { declaration, part }, range)
    }

    /// Returns the range of the text of `nodes`, when it holds the position. Without nodes, it is
    /// empty, at the position.
    fn range_of(&self, nodes: NodeSlice<'a, Flm>) -> Option<Range<usize>> {
        let range = match (nodes.first(), nodes.last()) {
            (Some(first), Some(last)) => first.span().start()..last.span().end(),
            _ => self.position..self.position,
        };
        self.is_in(&range).then_some(range)
    }
}

/// Returns the ranges of the name of the construct `node` in its text: two for an environment with
/// its `\end`, and one for any other construct.
fn names(node: NodeRef<'_, Flm>) -> Vec<Range<usize>> {
    let (Some(name), Some(syntax)) = (node.name(), node.invocation_syntax()) else { return Vec::new() };
    let span = node.span();
    let from = |start: usize| start..start + name.len();
    match syntax {
        InvocationSyntaxData::Macro { escape_char, .. } => vec![from(span.start() + escape_char.len_utf8())],
        InvocationSyntaxData::Environment(syntax) => {
            let begin = &syntax.begin;
            let written = |text: &TextContent| text.resolve(span.source()).len();
            let before = begin.escape_char.len_utf8() + written(&begin.command_word) + written(&begin.post_space);
            let mut names = vec![from(span.start() + before + begin.name_group_rule.open.len())];
            if let Some(end) = &syntax.end {
                names.push(from(span.end() - end.name_group_rule.close.len() - name.len()));
            }
            names
        }
        InvocationSyntaxData::Specials => vec![from(span.start())],
    }
}

/// Returns the range of the text of `node` that the argument with the index `index` can fill:
/// between the delimiters around its content, when it has some, and otherwise all of the argument,
/// after the syntax before its content, such as the `=` before the value of a key. Returns `None`
/// when the argument is not written.
fn inside(node: NodeRef<'_, Flm>, index: usize) -> Option<Range<usize>> {
    let region = node.arguments()?.get(index)?.region.as_ref()?;
    let tree = node.tree();
    let parent = tree.get(region.content_parent())?;
    if parent.id() != node.id() {
        let (open, close) = parent.group_delimiters().unwrap_or_default();
        return Some(parent.span().start() + open.len()..parent.span().end() - close.len());
    }
    let all = node.argument_nodes(index)?;
    let (content, children) = (region.content_range(), region.children());
    let is_syntax = |node: &NodeRef<'_, Flm>| {
        !node.is_comment() && !node.chars().is_some_and(|text| text.trim().is_empty())
    };
    let before = tree.nodes_in(children.start..content.start).filter(is_syntax).last();
    let after = tree.nodes_in(content.end..children.end).find(is_syntax);
    let start = before.map_or(all.first()?.span().start(), |node| node.span().end());
    let end = after.map_or(all.last()?.span().end(), |node| node.span().start());
    Some(start..end)
}

#[cfg(test)]
pub(super) mod tests {
    use flm_core::core::registry::{
        BuildError, FeatureBuilder, FeatureInfo, FlmFeature, PackageEntry, PackageFactory,
    };
    use flm_core::core::settings::PackageSettings;
    use flm_core::lang::mint::ArgStdKind;
    use flm_core::progress::Scope;
    use flm_host::files::MemoryFiles;
    use flm_host::session::{Built, GivenList, Input, Request, build, prepare};

    use super::*;

    /// Declares the command `\probe[KEYS]{ITEMS}` and the role of its items and of the value of its
    /// key `near`.
    struct Probe;

    const ROLE: &str = "probe.thing";

    impl FlmFeature for Probe {
        fn info(&self) -> FeatureInfo {
            FeatureInfo::new("probe", "Probe")
        }

        fn register(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
            b.argument_role(ROLE, "The name of a thing.")?;
            let list = |keys| ArgStdKind::KeyVals { plain_form: false, additional_keys: false, keys };
            let keys = vec![
                KeyValsKey::new("near").value(ArgDef::new(ArgStdKind::KeyValue).role(ROLE)),
                KeyValsKey::new("style").value(ArgDef::new(list(vec![KeyValsKey::new("color")]))),
            ];
            let items = ArgStdKind::CommaList { optional: false, chars: true };
            let args = vec![ArgDef::named("keys", list(keys)), ArgDef::named("items", items).role(ROLE)];
            let element = Arc::new(ElementSpec::new("probe.probe"));
            b.element(ElementDef::new("probe", ["probe"], SyntaxDef::Macro { args }, element))
        }
    }

    /// Returns the package `probe`, which declares the command `\probe` ([`Probe`]).
    pub(in crate::lsp) fn probe_package() -> PackageFactory {
        let entry = |_: &PackageSettings| Ok(PackageEntry::new("probe").feature(Arc::new(Probe)));
        PackageFactory::new("probe", entry).unwrap()
    }

    /// Builds `main.flm` with the text `text`, and with the package of the test.
    fn built(text: &str) -> Built {
        let mut request = Request::new(Input::File(String::from("main.flm")));
        request.profile = Some(String::from(flm_core::stdlib::CHECK_WORKFLOW));
        request.default_initial_use = GivenList::new(["std", "probe"], "the test");
        let files = Arc::new(MemoryFiles::new().with("main.flm", text));
        build(&prepare(request, files, &[probe_package()], &Scope::none()).unwrap(), &Scope::none()).unwrap()
    }

    /// Returns the place at the offset `offset` of `main.flm`, as `CONSTRUCT PART BEFORE|AFTER`:
    /// a construct without a declaration is marked, the part has the role of the argument or of the
    /// value, or the key written when it is declared, with the other keys, and the last is
    /// the text of the span. In no construct, the element of the node comes first.
    fn describe(built: &Built, offset: usize) -> Option<String> {
        let file = RealPath::of_library("main.flm").unwrap();
        let place = place_at(&built.run, &built.content_offsets, &file, offset)?;
        let mut words = Vec::new();
        if place.construct.is_none() {
            words.push(place.node.ext().element.name.to_string());
        }
        if let Some(construct) = &place.construct {
            let declarations = built.run.plan().registry().declarations();
            let kind = if declaration(declarations, construct.node).is_some() { "" } else { "(unknown)" };
            words.push(format!("{}{kind}", construct.node.name().unwrap()));
            match &construct.part {
                Part::Name => words.push("name".to_owned()),
                Part::Elsewhere => words.push("elsewhere".to_owned()),
                Part::Argument(Argument { declaration, part, .. }) => {
                    words.push(match part {
                        ArgumentPart::Content => "content".to_owned(),
                        ArgumentPart::Item => "item".to_owned(),
                        ArgumentPart::Between => "between".to_owned(),
                        ArgumentPart::Key { declaration, others } => {
                            format!("key({}/{})", declaration.map_or("", |key| &key.name), others.join(","))
                        }
                    });
                    let role = declaration.and_then(|declaration| declaration.role.as_ref());
                    words.extend(role.map(|role| role.to_string()));
                }
            }
        }
        words.push(format!("{}|{}", place.before, &place.span.content()[place.before.len()..]));
        Some(words.join(" "))
    }

    /// Checks that the place at the `|` of `text`, a document, is `expected` ([`describe`]).
    #[track_caller]
    fn assert_place(text: &str, expected: &str) {
        let offset = text.find('|').unwrap();
        let built = built(&text.replacen('|', "", 1));
        assert_eq!(describe(&built, offset).as_deref(), Some(expected), "{text}");
    }

    /// Checks the place in a text that is being typed, for each form that the parser gives it.
    #[test]
    fn the_place_in_a_text_being_typed() {
        assert_place(r"A \emp|", "emp(unknown) name emp|");
        assert_place("A \\|\nb", "\n(unknown) name |\n");
        assert_place(r"A \|", r"flm.text A \|");
        assert_place(r"\begin{enu|} x", "enu(unknown) name enu|");
        assert_place(r"\begin{enu|", "flm.text enu|");
        assert_place(r"\ref{sec:a,|sec:b}", "ref item flm.refs.target |sec:b");
        assert_place(r"\ref{sec:a|,sec:b}", "ref item flm.refs.target sec:a|");
        assert_place(r"\ref{sec:a, |}", "ref item flm.refs.target |");
        assert_place(r"\ref{sec:a,|}", "ref item flm.refs.target |");
        assert_place(r"\ref{|}", "ref item flm.refs.target |");
        assert_place("\\ref{sec:|\n\nNext \\emph{x}.", "ref item flm.refs.target sec:|\n\nNext \\emph{x}.");
        assert_place("\\begin{enumerate}[label=|]\n\\item a\n\\end{enumerate}", "enumerate content |");
        assert_place("\\begin{enumerate}[lab|el=]\n\\item a\n\\end{enumerate}", "enumerate key(label/) lab|el");
        assert_place("\\begin{enumerate}[la|]\n\\item a\n\\end{enumerate}", "enumerate content la|");
    }

    /// Checks the place in the arguments of a command that the server cannot know: a role on an
    /// argument and on the value of a key, and a list as the value of a key.
    #[test]
    fn the_place_in_a_command_of_another_package() {
        assert_place(r"\probe{a, b|c}", "probe item probe.thing b|c");
        assert_place(r"\probe{a|, b}", "probe item probe.thing a|");
        assert_place(r"\probe{a,|  b}", "probe between probe.thing \\probe{a,|  b}");
        assert_place(r"\probe[ne|]{a}", "probe key(/) ne|");
        assert_place(r"\probe[near=x,|]{a}", "probe key(/near) |");
        assert_place(r"\probe[near={x|y}]{a}", "probe content probe.thing x|y");
        assert_place(r"\probe[near = |]{a}", "probe content probe.thing |");
        assert_place(r"\probe[other=x|]{a}", "probe content x|");
        assert_place(r"\probe[style=[color|=red]]{a}", "probe key(color/) color|");
        assert_place(r"\probe[near=\emph{x|}]{a}", "emph content x|");
    }
}
