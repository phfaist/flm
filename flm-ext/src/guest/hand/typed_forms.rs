//! The typed conversions of the guest's own types that no test of an
//! extension reaches, each checked against the dispatcher's conversion of the
//! same value's JSON form (the twins of `tests/guest_forms.rs`'s rows, which
//! cannot reach the crate's conversion traits). A conversion from the API's
//! value ([`FromApi`]) writes what the dispatcher's reply writes
//! ([`IntoReply`]); a conversion into the API's value ([`IntoApi`]) gives
//! what the dispatcher reads from the guest's JSON form ([`FromArg`]), or the
//! host's reader of that form. Where a conversion lends objects, the value is
//! built the same way in two tables of one call, so that the objects each
//! side lends have the same handles.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{json, Value};

use flm_core::core::registry::{PackageEntry, RegistryBuilder, RegistryInputs};
use flm_core::lang::{parse_fragment, Flm, FlmOrigin, FlmSource, ParseOptions};
use flm_core::model::addr::{NodeAddr as CoreNodeAddr, TreeId};
use flm_core::model::aspects::PointId as CorePointId;
use flm_core::model::doc::FragmentLayout;
use flm_core::stdlib::features::refs::{
    Anchors as CoreAnchors, RefResolutions as CoreRefResolutions, Resolution as CoreResolution, SiteId,
};
use flm_core::stdlib::{self, StdlibConfig};
use flm_core::techy::core::node::NodeTree;

use crate::adapter::aspects::{ref_point_from_value, ref_point_to_core};
use crate::adapter::dispatch::extra::{anchors_id, resolutions_site, KeyArg, LowererTable};
use crate::adapter::handles::{CallTable, Entry, Handle, HandleKind, TableEntry};
use crate::adapter::node::{NodeFacade, TreeFacade};
use crate::adapter::tables::{AnchorsFacade, FrozenTrees, Held, RefResolutionsFacade};
use crate::adapter::typed::{FromApi, IntoApi};
use crate::adapter::values::{citation_results_from_value, handle_to_value, line_frame_to_value, Args, FromArg, IntoReply, JsonForm};
use crate::api;
use crate::api::stdlib::features::math as api_math;
use crate::guest;

/// A parsed tree of `text`.
fn tree(text: &str) -> Arc<NodeTree<Flm>> {
    let mut builder = RegistryBuilder::new();
    builder.use_package(stdlib::add_features(PackageEntry::new("std"), StdlibConfig::new()));
    builder.use_package(flm_core::math_passthrough::package());
    let registry = builder.build(&RegistryInputs::new()).expect("the registry builds");
    let source = Arc::new(FlmSource::new(text).with_origin(FlmOrigin::none()));
    let fragment = parse_fragment(registry.lang(), source, FragmentLayout::default(), &ParseOptions::default()).expect("the text parses");
    Arc::clone(fragment.tree())
}

/// The root of `tree`, as the host's node.
fn root(tree: &Arc<NodeTree<Flm>>) -> Box<dyn api::techy::node::Node<'static>> {
    Box::new(NodeFacade::shared(Arc::clone(tree), tree.root().id()))
}

/// `tree`, as the host's tree.
fn shared(tree: &Arc<NodeTree<Flm>>) -> Box<dyn api::techy::node::Tree> {
    Box::new(TreeFacade::new(Arc::clone(tree)))
}

/// The address of the root of `tree`, the first tree of a document.
fn root_addr(tree: &Arc<NodeTree<Flm>>) -> CoreNodeAddr {
    CoreNodeAddr { tree: TreeId::tree(0), node: tree.root().id() }
}

/// The guest's node of the root of `tree`, lent into `table`.
fn guest_root(table: &mut CallTable<'static>, tree: &Arc<NodeTree<Flm>>) -> guest::techy::node::Node {
    let handle = table.lend(Entry::Node(root(tree)));
    JsonForm::from_value(&handle_to_value(handle)).expect("the guest reads a node's handle")
}

/// The dispatcher's reading of `value` as its first argument.
fn from_arg<'c, T: FromArg<'c>>(table: &mut CallTable<'c>, value: Value) -> T {
    let args = json!([value]);
    T::from_arg(table, &Args::new(&args).expect("a list"), 0).expect("the dispatcher reads the guest's form")
}

/// The guest's value of `api` in one table and the dispatcher's reply of
/// `twin` (the same value, built again) in another of the same call, both
/// written as JSON.
fn from_api_and_reply<A: IntoReply<'static>, G: FromApi<'static, A> + JsonForm>(api: A, twin: A) -> (Value, Value) {
    let (mut typed, mut replied) = (CallTable::new(1), CallTable::new(1));
    let guest = G::from_api(api, &mut typed).expect("the typed conversion");
    (guest.to_value(), twin.into_reply(&mut replied).expect("the dispatcher's reply"))
}

#[test]
fn a_walk_entry_and_its_address_built_from_the_api_are_the_dispatcher_s_reply() {
    let parsed = tree("abc");
    let entry = || api::core::run::WalkEntry { addr: root_addr(&parsed), node: root(&parsed) };
    let (typed, replied) = from_api_and_reply::<_, guest::core::run::WalkEntry>(entry(), entry());
    assert_eq!(typed, replied);
    let (typed, replied) = from_api_and_reply::<_, guest::core::lowering::NodeAddr>(root_addr(&parsed), root_addr(&parsed));
    assert_eq!(typed, replied);
}

#[test]
fn the_content_of_a_key_value_argument_built_from_the_api_is_the_dispatcher_s_reply() {
    let parsed = tree("\\begin{itemize}\\item[Tag] a\\item[tag=x] b\\end{itemize}");
    let items: Vec<_> = root(&parsed).descendants().filter(|node| node.name().as_deref() == Some("item")).collect();
    assert_eq!(items.len(), 2);
    for (item, form) in items.iter().zip(["plain", "list"]) {
        let read = || api::lang::mint::key_vals_argument(&**item, "options").expect("a key-value argument").expect("written");
        let (typed, replied) = from_api_and_reply::<_, guest::techy::extract::KeyValsArgument>(read(), read());
        assert_eq!(typed, replied);
        assert!(typed.get(form).is_some(), "{typed}");
        // The guest's form, as a guest without the feature `native` reads it from the reply.
        let again = guest::techy::extract::KeyValsArgument::from_value(&replied).expect("the guest reads the reply");
        assert_eq!(again.to_value(), replied);
    }
}

#[test]
fn a_table_a_lowerer_answers_is_the_dispatcher_s_reply() {
    let tables: [fn() -> LowererTable<'static>; 6] = [
        || LowererTable::Projection(json!({ "k": [1] })),
        || LowererTable::Counters(Handle { kind: HandleKind::Counters, call: 1, index: 0 }),
        || LowererTable::RefPoints(Handle { kind: HandleKind::RefPoints, call: 1, index: 0 }),
        || LowererTable::Anchors(Handle { kind: HandleKind::Anchors, call: 1, index: 0 }),
        || LowererTable::Resolutions(Handle { kind: HandleKind::RefResolutions, call: 1, index: 0 }),
        || LowererTable::Owned(api::core::data::table::TableValue::Projection(json!("p"))),
    ];
    for table in tables {
        let (typed, replied) = from_api_and_reply::<_, guest::core::data::table::TableValue>(table(), table());
        assert_eq!(typed, replied);
    }
}

#[test]
fn a_counter_record_and_a_number_segment_built_from_the_api_are_the_dispatcher_s_reply() {
    let parsed = tree("abc");
    let record = api::stdlib::features::numbering::CounterRecord {
        counter: "equation".to_string(),
        value: vec![1, -2],
        style: "arabic".to_string(),
        instance: Some(root_addr(&parsed)),
    };
    let (typed, replied) = from_api_and_reply::<_, guest::stdlib::features::numbering::CounterRecord>(record.clone(), record);
    assert_eq!(typed, replied);
    for link in [Some(CorePointId { addr: root_addr(&parsed), index: 2 }), None] {
        let segment = || api::stdlib::features::numbering::NumberSegment { content: shared(&parsed), link };
        let (typed, replied) = from_api_and_reply::<_, guest::stdlib::features::numbering::NumberSegment>(segment(), segment());
        assert_eq!(typed, replied);
    }
}

/// A number source with an instance of `parsed` and every other field set.
fn number_source(parsed: &Arc<NodeTree<Flm>>) -> api::model::aspects::NumberSource<'static> {
    api::model::aspects::NumberSource {
        counter: "enumerate".into(),
        instances: vec![root(parsed)],
        style: "arabic".into(),
        advance: vec![0],
        number_format: Some("(#)".to_string()),
    }
}

#[test]
fn a_record_of_a_reference_point_built_from_the_api_is_the_dispatcher_s_reply() {
    use api::model::aspects::{AcceptedRefTypes, AnchorPolicy, ContentRef, Label, MalformedLabel, RefPoint};
    use api::stdlib::features::refpoints::RefPointRecord;
    let parsed = tree("abc");
    let span = || api::techy::node::Span { start: 0, end: 3 };
    let prefix = || "eq-".to_string();
    let points: [&dyn Fn() -> (AnchorPolicy<'static>, Option<ContentRef<'static>>, AcceptedRefTypes); 5] = [
        &|| (AnchorPolicy::FromFirstLabel, None, AcceptedRefTypes::Any),
        &|| (AnchorPolicy::Explicit("a".to_string()), Some(ContentRef::Argument(1)), AcceptedRefTypes::these(["eq"])),
        &|| (AnchorPolicy::Slug { prefix: prefix(), content: ContentRef::Node(root(&parsed)) }, Some(ContentRef::Body), AcceptedRefTypes::Any),
        &|| (AnchorPolicy::FromValue { prefix: prefix() }, Some(ContentRef::ArgumentNamed("title".to_string())), AcceptedRefTypes::Any),
        &|| (AnchorPolicy::Auto { prefix: prefix() }, Some(ContentRef::Synthesized(shared(&parsed))), AcceptedRefTypes::Any),
    ];
    for point in points {
        let record = || {
            let (anchor, content, accepts) = point();
            let point = RefPoint {
                kind: "equation".into(),
                labels: vec![Label::new("eq", "one")],
                computed: 1,
                malformed: vec![MalformedLabel { text: "two".to_string(), span: span(), position: 1 }],
                anchor,
                number: Some(number_source(&parsed)),
                content,
                accepts,
            };
            RefPointRecord { id: CorePointId { addr: root_addr(&parsed), index: 1 }, point, span: span(), construct: Some("equation".to_string()) }
        };
        let (typed, replied) = from_api_and_reply::<_, guest::stdlib::features::refpoints::RefPointRecord>(record(), record());
        assert_eq!(typed, replied);
    }
}

#[test]
fn a_site_with_its_resolution_built_from_the_api_is_the_dispatcher_s_reply() {
    use api::stdlib::features::refs::{PointDisplay, Resolution, SiteId};
    let parsed = tree("abc");
    let resolved = |point: Option<CorePointId>, display: PointDisplay<'static>| Resolution::Resolved { point, href: "#a".to_string(), display };
    let number = || number_source(&parsed);
    let resolutions: [&dyn Fn() -> Resolution<'static>; 3] = [
        &|| resolved(Some(CorePointId { addr: root_addr(&parsed), index: 1 }), PointDisplay { number: Some(number()), content: Some(shared(&parsed)) }),
        &|| resolved(None, PointDisplay { number: None, content: None }),
        &|| Resolution::Unresolved { target: api::model::aspects::Label::new("sec", "none") },
    ];
    for resolution in resolutions {
        let site = SiteId { addr: root_addr(&parsed), index: 2 };
        type Guest = (guest::stdlib::features::refs::SiteId, guest::stdlib::features::refs::Resolution);
        let (typed, replied) = from_api_and_reply::<_, Guest>((site, resolution()), (site, resolution()));
        assert_eq!(typed, replied);
    }
}

/// An equation line of `parsed`, with a tag and a line break.
fn line(parsed: &Arc<NodeTree<Flm>>) -> api_math::EquationLine<'static> {
    api_math::EquationLine {
        content: vec![root(parsed)],
        labels: vec![],
        tag: Some(api_math::Tag { starred: true, content: vec![root(parsed)] }),
        nonumber: false,
        linebreak: Some(api_math::LineBreak { spacing: Some("2pt".to_string()), span: api::techy::node::Span { start: 0, end: 1 } }),
    }
}

/// A line's frame of `parsed`, showing the `shows`-th of nothing, a number
/// or a tag.
fn frame(parsed: &Arc<NodeTree<Flm>>, shows: usize) -> api_math::LineFrame<'static> {
    let shows = match shows {
        0 => api_math::LineShows::Nothing,
        1 => api_math::LineShows::Number { segments: vec![shared(parsed)], text: "1".to_string() },
        _ => api_math::LineShows::Tag { starred: false, content: vec![root(parsed)] },
    };
    api_math::LineFrame { environment: root(parsed), index: 0, line: line(parsed), anchor: Some("eq-1".to_string()), shows }
}

#[test]
fn an_equation_line_and_a_line_frame_built_from_the_api_are_the_dispatcher_s_reply() {
    let parsed = tree("x");
    let (typed, replied) = from_api_and_reply::<_, guest::stdlib::features::math::EquationLine>(line(&parsed), line(&parsed));
    assert_eq!(typed, replied);
    for shows in 0..3 {
        let (typed, replied) = from_api_and_reply::<_, guest::stdlib::features::math::LineFrame>(frame(&parsed, shows), frame(&parsed, shows));
        assert_eq!(typed, replied);
    }
}

#[test]
fn a_line_frame_given_to_the_api_is_what_the_dispatcher_reads() {
    use guest::stdlib::features::math::LineFrame;
    let parsed = tree("x");
    for shows in 0..3 {
        // The guest's frame, read from what the host wrote, in each table.
        let (mut typed, mut read) = (CallTable::new(1), CallTable::new(1));
        let frame_in = |table: &mut CallTable<'static>| {
            LineFrame::from_value(&line_frame_to_value(table, frame(&parsed, shows))).expect("the guest reads the host's frame")
        };
        let (guest, twin) = (frame_in(&mut typed), frame_in(&mut read));
        let converted = (&guest).into_api(&mut typed).expect("the typed conversion");
        let host: api_math::LineFrame<'static> = from_arg(&mut read, twin.to_value());
        assert_eq!(converted.into_reply(&mut typed).expect("a reply"), host.into_reply(&mut read).expect("a reply"));
        let converted = [guest].as_slice().into_api(&mut typed).expect("the typed conversion");
        let host: Vec<api_math::LineFrame<'static>> = from_arg(&mut read, json!([twin.to_value()]));
        assert_eq!(converted.into_reply(&mut typed).expect("a reply"), host.into_reply(&mut read).expect("a reply"));
    }
}

/// What `piece` holds, written out: each node by its span.
fn piece_shape(piece: &api::lang::copy::ValuePiece<'_>) -> String {
    use api::lang::copy::ValuePiece as Api;
    let at = |node: &Option<Box<dyn api::techy::node::Node<'_> + '_>>| format!("{:?}", node.as_ref().map(|node| node.span()));
    let list = |pieces: &[Api<'_>]| pieces.iter().map(piece_shape).collect::<Vec<_>>().join(", ");
    match piece {
        Api::Node(node) => format!("node {:?}", node.span()),
        Api::Text(text) => format!("text {text}"),
        Api::Synthesized(piece) => {
            format!("{} {} at {} [{}] {:?}", piece.element, piece.slot, at(&piece.at), list(&piece.body), piece.payload)
        }
        Api::Command(piece) => {
            let arguments: Vec<String> = piece.arguments.iter().map(|argument| format!("{:?}", argument.as_deref().map(list))).collect();
            format!("\\{} at {} {}", piece.name, at(&piece.at), arguments.join(" "))
        }
        Api::Unwritten(piece) => {
            use api::lang::copy::ArgumentPieces;
            let arguments: Vec<String> = piece
                .arguments
                .iter()
                .map(|argument| match argument {
                    None => "None".to_string(),
                    Some(ArgumentPieces::Content(pieces)) => format!("[{}]", list(pieces)),
                    Some(ArgumentPieces::Fields(fields)) => {
                        format!("fields {}", fields.iter().map(|field| field.name.as_str()).collect::<Vec<_>>().join(", "))
                    }
                })
                .collect();
            format!("{} {} {} at {} {}", piece.owner, piece.element, piece.key, at(&piece.at), arguments.join(" "))
        }
    }
}

#[test]
fn value_pieces_given_to_the_api_are_what_the_dispatcher_reads() {
    use guest::lang::copy::{CommandPiece, SynthesizedPiece, ValuePiece};
    let mut table = CallTable::new(1);
    let node = guest_root(&mut table, &tree("abc"));
    let pieces = vec![
        ValuePiece::Text("x".to_string()),
        ValuePiece::Synthesized(SynthesizedPiece {
            element: "ex.entry".to_string(),
            slot: "body".to_string(),
            at: Some(node),
            body: vec![ValuePiece::Node(node)],
            payload: Some(json!({ "k": 1 })),
        }),
        ValuePiece::Command(CommandPiece { name: "emph".to_string(), at: None, arguments: vec![None, Some(vec![ValuePiece::Node(node)])] }),
    ];
    let converted = pieces.as_slice().into_api(&mut table).expect("the typed conversion");
    let host: Vec<api::lang::copy::ValuePiece<'static>> = from_arg(&mut table, pieces.to_value());
    assert_eq!(converted.iter().map(piece_shape).collect::<Vec<_>>(), host.iter().map(piece_shape).collect::<Vec<_>>());
}

#[test]
fn a_presentation_tree_given_to_the_api_is_what_the_dispatcher_reads() {
    use guest::core::lowering::PresTree;
    let mut table = CallTable::new(1);
    let pres = PresTree::Node {
        element: "par".to_string(),
        payload: json!({ "k": 1 }),
        children: vec![PresTree::Text("x".to_string()), PresTree::Node { element: "span".to_string(), payload: Value::Null, children: vec![] }],
    };
    let converted = (&pres).into_api(&mut table).expect("the typed conversion");
    let host: api::core::lowering::PresTree = from_arg(&mut table, pres.to_value());
    assert_eq!(converted, host);
}

/// A reader that reaches one tree, the first one of a document.
struct OneTree(Arc<NodeTree<Flm>>);

impl FrozenTrees for OneTree {
    fn tree(&self, id: TreeId) -> Option<Arc<NodeTree<Flm>>> {
        (id == TreeId::tree(0)).then(|| Arc::clone(&self.0))
    }
}

#[test]
fn a_point_and_a_site_given_to_the_api_read_back_as_the_dispatcher_reads_their_data() {
    let parsed = tree("abc");
    let point = CorePointId { addr: root_addr(&parsed), index: 0 };
    let anchors = CoreAnchors { ids: BTreeMap::from([(point, Some("eq-1".to_string()))]) };
    let trees = OneTree(Arc::clone(&parsed));
    let mut table = CallTable::new(1);
    let handle = table.lend(Entry::Anchors(TableEntry::Lent(Box::new(AnchorsFacade::new(&anchors, &trees)))));
    let guest = guest::model::aspects::PointId {
        addr: guest::core::lowering::NodeAddr { tree: TreeId::tree(0).to_string(), node: parsed.root().id().index() },
        index: 0,
    };
    let data = guest.to_value();
    let parts = guest.into_api(&mut table).expect("the typed conversion");
    let typed = anchors_id(&mut table, handle, &parts).expect("the point reads back");
    let read = anchors_id(&mut table, handle, &KeyArg::Data(&data)).expect("the point reads back");
    assert_eq!((typed.as_deref(), read.as_deref()), (Some("eq-1"), Some("eq-1")));

    let site = SiteId { addr: root_addr(&parsed), index: 0 };
    let target = api::model::aspects::Label::new("sec", "none");
    let resolutions = CoreRefResolutions { sites: BTreeMap::from([(site, CoreResolution::Unresolved { target })]) };
    let mut table = CallTable::new(1);
    let held = Held::Rule { table: &resolutions, trees: &trees };
    let handle = table.lend(Entry::RefResolutions(TableEntry::Lent(Box::new(RefResolutionsFacade(held)))));
    let guest = guest::stdlib::features::refs::SiteId {
        addr: guest::core::lowering::NodeAddr { tree: TreeId::tree(0).to_string(), node: parsed.root().id().index() },
        index: 0,
    };
    let data = guest.to_value();
    let parts = guest.into_api(&mut table).expect("the typed conversion");
    for site in [&parts, &KeyArg::Data(&data)] {
        let resolution = resolutions_site(&mut table, handle, site).expect("the site reads back");
        assert!(matches!(resolution, Some(api::stdlib::features::refs::Resolution::Unresolved { .. })));
    }
}

#[test]
fn a_reference_point_s_number_given_to_the_api_is_what_the_host_reads() {
    use guest::model::aspects::{AnchorPolicy, NumberSource, RefPoint};
    let parsed = tree("abc");
    let mut table = CallTable::new(1);
    let node = guest_root(&mut table, &parsed);
    let point = RefPoint {
        kind: "equation".to_string(),
        labels: vec![],
        computed: 1,
        malformed: vec![],
        anchor: AnchorPolicy::Auto { prefix: "a-".to_string() },
        number: Some(NumberSource {
            counter: "equation".to_string(),
            instances: vec![node].into(),
            style: "arabic".to_string(),
            advance: vec![1],
            number_format: Some("(#)".to_string()),
        }),
        content: None,
        accepts: api::model::aspects::AcceptedRefTypes::Any,
    };
    let data = point.to_value();
    let converted = point.into_api(&mut table).expect("the typed conversion");
    let read = ref_point_from_value(&mut table, &data).expect("the host reads the guest's point");
    let at = parsed.root();
    assert_eq!(ref_point_to_core(converted, &at).expect("a point"), ref_point_to_core(read, &at).expect("a point"));
}

#[test]
fn a_citation_answer_given_to_the_api_is_what_the_host_reads() {
    use guest::stdlib::features::citations::{CitationAnswer, CitationEntry, CitationResult};
    let parsed = tree("Ann, 2001");
    let mut table = CallTable::new(1);
    let core_entry = flm_core::stdlib::features::citations::CitationEntry::new(Arc::clone(&parsed));
    let lent = table.lend(Entry::CitationEntry(Box::new(crate::adapter::citations::CitationEntryFacade(core_entry))));
    let entry = CitationEntry::from_value(&handle_to_value(lent)).expect("the guest reads the entry");
    let answer = CitationAnswer::new(entry).with_identity("ann2001").with_warning("a warning");
    let results: Vec<CitationResult> = vec![Ok(Some(answer)), Ok(None)];
    let data = results.to_value();
    let converted = results.into_api(&mut table).expect("the typed conversion");
    let read = citation_results_from_value(&mut table, &data).expect("the host reads the guest's results");
    let shape = |results: &[api::stdlib::features::citations::CitationResult]| -> Vec<Option<(Option<String>, Vec<String>)>> {
        results
            .iter()
            .map(|result| match result {
                Ok(answer) => answer.as_ref().map(|answer| (answer.identity.clone(), answer.warnings.clone())),
                Err(error) => panic!("an answer, not `{error}`"),
            })
            .collect()
    };
    assert_eq!(shape(&converted), shape(&read));
    assert_eq!(shape(&converted)[0], Some((Some("ann2001".to_string()), vec!["a warning".to_string()])));
}
