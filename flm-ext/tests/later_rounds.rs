//! What a lowering rule of an extension gets from the tables it asks by the
//! address of a node, in the first round of the lowering and in a later one.
//!
//! The extension `wc` is written twice, in Rust over the typed interface
//! ([`rust`]) and in JavaScript over the data one (`script::MAIN`), with the
//! same elements and rules, and each test runs over both. A rule on the
//! numbered construct `\wcbox{…}\label{…}` and one on `\ref` report what they
//! find as the Note `wc.first`, and stage the presentation element
//! `wc.pres.again`; the rule of that element, which the next round applies,
//! reports what it finds as the Note `wc.later`. Its node comes from the node,
//! of the document or of a synthesized value, that the first rule lowered, so
//! both rules must find the same.

mod common;

use std::sync::Arc;

use flm_core::core::registry::{FlmRegistry, PackageEntry};
use flm_core::model::addr::NodeAddr;
use flm_core::stdlib::backends::text;
use flm_ext::api::core::data::table::TableValue;
use flm_ext::api::core::lowering::{DefaultMark, Lower, LowerCx, Lowerer, Lowering, LoweringDecl, LoweringRule};
use flm_ext::api::core::registry::Contributed;
use flm_ext::api::lang::mint::{ArgDef, ElementDef, SyntaxDef};
use flm_ext::api::model::aspects::{
    AcceptedRefTypes, AnchorPolicy, ContentRef, NumberSource, PointId, RefPoint, Referenceable,
};
use flm_ext::api::model::element::{Aspect, ElementSpec};
use flm_ext::api::stdlib::features::numbering::{COUNTERS, COUNTERS_SLOT, STYLES_SLOT};
use flm_ext::api::stdlib::features::refpoints::{RefPointRecord, REFPOINTS};
use flm_ext::api::stdlib::features::refs::{self, Resolution, SiteId, ANCHORS, REF_RESOLUTIONS};
use flm_ext::api::techy::error::Diagnostic;
use flm_ext::api::techy::node::Node;
use flm_ext::ExtError;
use serde_json::{json, Value};

use common::double::Double;
use common::{registry_with, run_trees, run_with_toc};

const BOX: &str = "wc.box";
const AGAIN: &str = "wc.pres.again";
const COUNTER: &str = "wc.counter";
const STYLE: &str = "wc.style";
/// A table the rules read as its projection, which writes nodes.
const ENTRIES: &str = "flm.toc.entries";

// --- the extension in Rust -----------------------------------------------------------------------

/// The reference point of a `\wcbox`: numbered within the node that holds it,
/// with a node as its content.
struct Points;

impl Referenceable for Points {
    fn points<'c>(&self, node: &'c dyn Node<'c>) -> Result<Vec<RefPoint<'c>>, ExtError> {
        let (labels, malformed) = refs::point_labels(&refs::label_uses(node));
        let content = node.argument_content_nodes(0).and_then(|nodes| nodes.into_iter().next());
        Ok(vec![RefPoint {
            kind: "box".into(),
            labels,
            computed: 0,
            malformed,
            anchor: AnchorPolicy::FromFirstLabel,
            number: Some(NumberSource {
                counter: COUNTER.into(),
                instances: node.parent().into_iter().collect(),
                style: STYLE.into(),
                advance: vec![0],
                number_format: None,
            }),
            content: content.map(ContentRef::Node),
            accepts: AcceptedRefTypes::Any,
        }])
    }
}

/// `node` as data: its element, its span and its number of children, which
/// tell a node of the document from a node of a later round's tree, and the
/// address that the lowerer answers for it.
fn seen(lw: &dyn Lowerer, node: &dyn Node<'_>) -> Value {
    let (span, addr) = (node.span(), lw.addr_of(node).expect("a node of an answer has an address"));
    json!([node.element_name(), span.start, span.end, node.child_count(), addr_data(addr)])
}

/// `addr` as data.
fn addr_data(addr: NodeAddr) -> Value {
    json!([addr.tree.to_string(), addr.node.index()])
}

fn number_data(lw: &dyn Lowerer, number: &Option<NumberSource<'_>>) -> Value {
    number.as_ref().map_or(Value::Null, |source| source.instances.iter().map(|node| seen(lw, &**node)).collect())
}

fn record_data(lw: &dyn Lowerer, record: Option<RefPointRecord<'_>>) -> Value {
    record.map_or(Value::Null, |record| {
        let content = match &record.point.content {
            Some(ContentRef::Node(node)) => seen(lw, &**node),
            _ => Value::Null,
        };
        json!({ "addr": addr_data(record.id.addr), "instances": number_data(lw, &record.point.number), "content": content })
    })
}

/// What a rule finds in each table by the address of the node it lowers, and
/// by the point that its resolution names, with the root of the tree that the
/// address names.
fn ask(lw: &dyn Lowerer) -> Result<Value, ExtError> {
    let addr = lw.addr();
    let point = PointId { addr, index: 0 };
    let Some(TableValue::Anchors(anchors)) = lw.get(ANCHORS)? else { panic!("the anchors") };
    let Some(TableValue::Counters(counters)) = lw.get(COUNTERS)? else { panic!("the counters") };
    let Some(TableValue::RefPoints(points)) = lw.get(REFPOINTS)? else { panic!("the reference points") };
    let Some(TableValue::Resolutions(resolutions)) = lw.get(REF_RESOLUTIONS)? else { panic!("the resolutions") };
    let Some(TableValue::Projection(entries)) = lw.get(ENTRIES)? else { panic!("the entries") };
    let of = |point: PointId| {
        json!({
            "anchor": anchors.id(point),
            "number": counters.record(point).map(|record| record.value),
            "record": record_data(lw, points.point(point)),
        })
    };
    let to = match resolutions.site(SiteId { addr, index: 0 }) {
        Some(Resolution::Resolved { point: Some(point), display, .. }) => {
            json!({ "instances": number_data(lw, &display.number), "point": of(point) })
        }
        _ => Value::Null,
    };
    let root = seen(lw, &*lw.tree(&addr.tree.to_string()).expect("the tree of an address").root());
    Ok(json!({ "tree": lw.tree_id(), "addr": addr_data(addr), "root": root, "point": of(point), "to": to, "entries": entries }))
}

/// The body of the rules: reports what [`ask`] finds, and stages
/// [`AGAIN`], unless it lowers that element.
struct Report {
    again: bool,
}

impl Lower for Report {
    fn lower<'c>(&self, _: &'c dyn Node<'c>, cx: &'c mut dyn LowerCx, lw: &'c mut dyn Lowerer) -> Result<Lowering, ExtError> {
        let found = ask(lw)?.to_string();
        lw.diagnose(Diagnostic::note(if self.again { "wc.first" } else { "wc.later" }, found))?;
        let mut staged = vec![lw.text(cx, "x")?];
        if self.again {
            staged.push(lw.pres(cx, AGAIN, &json!({}), Vec::new())?);
        }
        Ok(Lowering::Emit(staged))
    }
}

/// The extension `wc` in Rust.
fn rust() -> PackageEntry {
    Double::new("wc")
        .feature("look", |b| {
            b.peer_slot(STYLES_SLOT, Contributed::Data(json!({ "name": STYLE })))?;
            b.peer_slot(COUNTERS_SLOT, Contributed::Data(json!({ "name": COUNTER, "default_style": STYLE })))?;
            let args = vec![ArgDef::mandatory("content"), refs::label_fields_arg()];
            let spec = ElementSpec::new(BOX).with(Aspect::Referenceable(Arc::new(Points)))?;
            b.element(ElementDef::new(b.feature(), ["wcbox"], SyntaxDef::Macro { args }, spec))?;
            b.presentation_element(AGAIN, "What the next round lowers.")?;
            let reads = [ANCHORS, COUNTERS, REFPOINTS, REF_RESOLUTIONS, ENTRIES];
            let decl = || reads.iter().fold(LoweringDecl::new(), |decl, table| decl.reads(*table));
            let first = Arc::new(Report { again: true });
            b.lowering_rule(LoweringRule::new("wc.box.report", BOX, decl().produces(AGAIN), first.clone(), DefaultMark::Everywhere))?;
            b.lowering_rule(LoweringRule::new("wc.ref.report", "flm.ref", decl().produces(AGAIN), first, DefaultMark::Never))?;
            let later = Arc::new(Report { again: false });
            b.lowering_rule(LoweringRule::new("wc.again.report", AGAIN, decl(), later, DefaultMark::Everywhere))?;
            b.workflow_lowering("text", &json!({ "text": { "prefer": ["wc.ref.report"] } }))
        })
        .package()
}

// --- the extension in JavaScript -----------------------------------------------------------------

#[cfg(feature = "quickjs")]
mod script {
    use flm_core::core::registry::PackageEntry;
    use flm_core::core::settings::PackageSettings;
    use flm_ext::quickjs::{JsHost, JsSettings};

    /// The extension `wc` in JavaScript.
    const MAIN: &str = r#"
import { LoweringRule, LoweringDecl, DefaultMark, Lowering } from "flm:core/lowering";
import { ArgDef, ElementDef, SyntaxDef } from "flm:lang/mint";
import { read_chars } from "flm:lang/text";
import { ElementSpec, Aspect } from "flm:model/element";
import { RefPoint, NumberSource, AnchorPolicy, ContentRef } from "flm:model/aspects";
import * as refs from "flm:stdlib/features/refs";
import { REFPOINTS } from "flm:stdlib/features/refpoints";
import { COUNTERS, COUNTERS_SLOT, STYLES_SLOT, CounterDecl, CounterStyleDecl } from "flm:stdlib/features/numbering";

const BOX = "wc.box", AGAIN = "wc.pres.again", COUNTER = "wc.counter", STYLE = "wc.style", ENTRIES = "flm.toc.entries";

function points(node) {
  const [labels, malformed] = refs.point_labels(refs.label_uses(node));
  return [new RefPoint({
    kind: "box", labels, malformed, anchor: AnchorPolicy.FromFirstLabel,
    number: new NumberSource({ counter: COUNTER, style: STYLE, advance: [0], instances: [node.parent()] }),
    content: ContentRef.Node(node.argument_content_nodes(0).get(0)),
  })];
}

const addr_data = ({ tree, node }) => [tree, node];

function ask(node, lw) {
  const seen = (node) => {
    const { start, end } = node.span();
    return [node.element_name(), start, end, node.child_count(), addr_data(lw.addr_of(node))];
  };
  const number_data = (number) => number && [...number.instances].map(seen);
  const record_data = (record) => record && {
    addr: addr_data(record.id.addr),
    instances: number_data(record.point.number),
    content: record.point.content?.node ? seen(record.point.content.node) : null,
  };
  const addr = lw.addr();
  const point = { addr, index: 0 };
  // The error of a reader of characters names the node by its address.
  let named;
  try { read_chars([node]); } catch (error) { named = error.data.data.addr; }
  if (named?.tree !== addr.tree || named?.node !== addr.node) throw new Error(`the error names ${JSON.stringify(named)}`);
  const { anchors } = lw.get(refs.ANCHORS), { counters } = lw.get(COUNTERS), { refpoints } = lw.get(REFPOINTS);
  const of = (point) => ({
    anchor: anchors.id(point),
    number: counters.record(point)?.value ?? null,
    record: record_data(refpoints.point(point)),
  });
  const resolved = lw.get(refs.REF_RESOLUTIONS).resolutions.site(point)?.resolved;
  return {
    tree: lw.tree_id(),
    addr: addr_data(addr),
    root: seen(lw.tree(addr.tree).root()),
    point: of(point),
    to: resolved ? { instances: number_data(resolved.display.number), point: of(resolved.point) } : null,
    entries: lw.get(ENTRIES).projection,
  };
}

const report = (id, again) => ({ lower(node, cx, lw) {
  lw.diagnose({ id, severity: "note", message: JSON.stringify(ask(node, lw)) });
  const staged = [lw.text(cx, "x")];
  if (again) staged.push(lw.pres(cx, AGAIN, {}, []));
  return Lowering.Emit(staged);
} });

export default function (ext) {
  ext.package("_", { features: { look: { register(b) {
    b.peer_slot(STYLES_SLOT, new CounterStyleDecl(STYLE));
    b.peer_slot(COUNTERS_SLOT, new CounterDecl(COUNTER, STYLE));
    b.element(new ElementDef(b.feature(), ["wcbox"], SyntaxDef.Macro([ArgDef.mandatory("content"), refs.label_fields_arg()]),
      new ElementSpec(BOX).with(Aspect.Referenceable({ points }))));
    b.presentation_element(AGAIN, "What the next round lowers.");
    const decl = () => [refs.ANCHORS, COUNTERS, REFPOINTS, refs.REF_RESOLUTIONS, ENTRIES].reduce((decl, table) => decl.reads(table), new LoweringDecl());
    const first = report("wc.first", true);
    b.lowering_rule(new LoweringRule("wc.box.report", BOX, decl().produces(AGAIN), first, DefaultMark.Everywhere));
    b.lowering_rule(new LoweringRule("wc.ref.report", "flm.ref", decl().produces(AGAIN), first, DefaultMark.Never));
    b.lowering_rule(new LoweringRule("wc.again.report", AGAIN, decl(), report("wc.later", false), DefaultMark.Everywhere));
    b.workflow_lowering("text", { text: { prefer: ["wc.ref.report"] } });
  } } } });
}
"#;

    pub fn package() -> PackageEntry {
        let factory = super::common::js_factory(&JsHost::new(JsSettings::default()), MAIN);
        factory.build(&PackageSettings::new()).expect("the package builds")
    }
}

/// The registry of the standard package with the extension, once for each
/// language it is written in.
fn registries() -> Vec<(&'static str, Arc<FlmRegistry>)> {
    vec![
        ("in Rust", registry_with([rust()])),
        #[cfg(feature = "quickjs")]
        ("in JavaScript", registry_with([script::package()])),
    ]
}

/// What the rules of the first round and those of a later round found, each
/// in the order they ran, from the lines `diagnostics` of a run that reports
/// nothing else.
#[track_caller]
fn found(diagnostics: &[String]) -> [Vec<Value>; 2] {
    let mut found = [Vec::new(), Vec::new()];
    for line in diagnostics {
        let (round, data) = match line.split_once(": ") {
            Some(("wc.first", data)) => (0, data),
            Some(("wc.later", data)) => (1, data),
            _ => panic!("{line}"),
        };
        found[round].push(serde_json::from_str(data).expect("data"));
    }
    found
}

/// Where `text` stands in `source`: its start and its end.
#[track_caller]
fn at(source: &str, text: &str) -> (usize, usize) {
    let start = source.find(text).expect("the text stands in the source");
    (start, start + text.len())
}

#[test]
fn a_rule_of_a_later_round_finds_what_the_rule_of_the_first_round_found() {
    // Two boxes, so that the second one's nodes have other indices in the
    // tree of the later round, a reference to each, and a heading.
    let source = "\\section{S}\n\n\\wcbox{A \\emph{a}}\\label{b:a} \\wcbox{\\emph{b} B}\\label{b:b} \\ref{b:b} \\ref{b:a}";
    for (written, registry) in registries() {
        let [first, later] = found(&common::diagnostics(&run_trees(&registry, text::WORKFLOW, &[source])));
        assert_eq!(first.len(), 4, "{written}: {first:?}");
        assert_eq!(later, first, "{written}");
        let [a, b, to_b, to_a] = [0, 1, 2, 3].map(|i| &first[i]);
        assert_eq!((&a["point"]["anchor"], &b["point"]["anchor"]), (&json!("b-a"), &json!("b-b")), "{written}: {first:?}");
        assert_eq!((&a["point"]["number"], &b["point"]["number"]), (&json!([1]), &json!([2])), "{written}: {first:?}");
        assert_eq!((&to_a["to"]["point"], &to_b["to"]["point"]), (&a["point"], &b["point"]), "{written}: {first:?}");
        assert_eq!(b["entries"][0]["node"], "flm.heading@1:1 tree#0/1", "{written}: {first:?}");
        // The nodes of an answer are nodes of the document.
        let record = &b["point"]["record"];
        let (start, end) = at(source, "\\emph{b}");
        assert_eq!((&record["content"][1], &record["content"][2]), (&json!(start), &json!(end)), "{written}: {record}");
        let paragraph = at(source, &source["\\section{S}\n\n".len()..]);
        for instances in [&record["instances"], &to_b["to"]["instances"]] {
            assert_eq!((&instances[0][1], &instances[0][2]), (&json!(paragraph.0), &json!(paragraph.1)), "{written}: {instances}");
        }
    }
}

#[test]
fn a_rule_of_a_later_round_finds_the_rows_of_a_node_that_a_pointer_shows() {
    // The list of notes, a tree of its own, shows the note through a pointer
    // to its content. The first round lowers that content in the tree that
    // holds it; the later round lowers it in the tree of the list, at the
    // addresses of the tree that holds it.
    let source = "Text.\\footnote{\\emph{a} \\wcbox{A}\\label{b:a}}";
    for (written, registry) in registries() {
        let [first, later] = found(&common::diagnostics(&run_trees(&registry, text::WORKFLOW, &[source])));
        let ([first], [later]) = (first.as_slice(), later.as_slice()) else { panic!("{written}: one box: {first:?} {later:?}") };
        assert_eq!((&first["tree"], &later["tree"]), (&json!("tree#0"), &json!("tree#2")), "{written}");
        assert_eq!((&later["addr"][0], &later["point"]["record"]["addr"]), (&json!("tree#0"), &later["addr"]), "{written}: {later}");
        assert_eq!((&later["point"]["anchor"], &later["point"]["number"]), (&json!("b-a"), &json!([1])), "{written}: {later}");
        assert_eq!((&later["addr"], &later["point"]), (&first["addr"], &first["point"]), "{written}");
    }
}

#[test]
fn a_rule_of_a_later_round_finds_the_rows_of_a_node_of_a_spliced_value() {
    // The rule of a heading splices a copy of the title, the alternate text of
    // the heading. The first round lowers the copy as a value; the later round
    // lowers what it became in the tree of the document, at the addresses of
    // the value, whose own tables hold the rows of its box and its reference.
    // The rule of the marker of the table of contents splices another copy, in
    // the tree `tree#1` of that marker, which is lowered also where a render
    // does not place it.
    let source = "\\section{On \\wcbox{\\emph{a}} and \\ref{b:b}}\n\n\\wcbox{B}\\label{b:b}";
    for (written, registry) in registries() {
        let mut rounds = found(&common::diagnostics(&run_trees(&registry, text::WORKFLOW, &[source])));
        let [first, later] = &mut rounds;
        let trees = |found: &[Value]| -> Vec<Value> { found.iter().map(|found| found["tree"].clone()).collect() };
        assert_eq!(
            trees(first),
            ["value#0", "value#0", "tree#0", "tree#0", "value#0", "value#0", "tree#0"],
            "{written}: {first:?}"
        );
        assert_eq!(trees(later), ["tree#1", "tree#1", "tree#0", "tree#0", "tree#0", "tree#0", "tree#0"], "{written}: {later:?}");
        let [boxed, reference] = [4, 5].map(|i| &later[i]);
        assert_eq!(boxed["addr"][0], "value#0", "{written}: {boxed}");
        assert_eq!((&boxed["point"]["record"]["addr"], &boxed["point"]["number"]), (&boxed["addr"], &json!([1])), "{written}: {boxed}");
        assert_eq!((&reference["addr"][0], &reference["to"]["point"]["anchor"]), (&json!("value#0"), &json!("b-b")), "{written}: {reference}");
        for found in first.iter_mut().chain(later.iter_mut()) {
            found.as_object_mut().expect("a map").remove("tree");
        }
        assert_eq!(later, first, "{written}");
    }
}

#[test]
fn a_rule_asks_the_tables_for_a_point_of_another_tree() {
    let texts = ["\\ref{b:a}", "\\section{S}\n\n\\wcbox{\\emph{a}}\\label{b:a}"];
    for (written, registry) in registries() {
        let [first, later] = found(&common::diagnostics(&run_trees(&registry, text::WORKFLOW, &texts)));
        let [reference, target] = first.as_slice() else { panic!("{written}: a reference and a box: {first:?}") };
        assert_eq!((&reference["tree"], &target["tree"]), (&json!("tree#0"), &json!("tree#1")), "{written}");
        let point = &target["point"];
        assert_eq!((&point["anchor"], &point["number"], &point["record"]["addr"]), (&json!("b-a"), &json!([1]), &target["addr"]), "{written}: {target}");
        assert_eq!(reference["to"], json!({ "instances": point["record"]["instances"], "point": point }), "{written}: {reference}");
        // A projection describes the nodes of the other trees too.
        assert_eq!(reference["entries"][0]["node"], "flm.heading@1:1 tree#1/1", "{written}: {reference}");
        assert_eq!(later, first, "{written}");
    }
}

#[test]
fn a_rule_of_a_later_round_finds_the_number_of_a_box_in_a_value_that_copies_it() {
    // The entries of the table of contents are a value, whose nodes copy the
    // titles and which the rule of the marker splices into a tree of its own.
    // Each copied box has the number of the box that it copies (they count
    // within the title), and nothing is reported.
    let source = "\\section{On \\wcbox{A}}\n\n\\section{And \\emph{on} \\wcbox{B} \\wcbox{C}}\n\nText.";
    for (written, registry) in registries() {
        let [first, later] = found(&common::diagnostics(&run_with_toc(&registry, source)));
        let copies: Vec<&Value> = later.iter().filter(|found| found["tree"] == "tree#1").collect();
        let numbers: Vec<&Value> = copies.iter().map(|copy| &copy["point"]["number"]).collect();
        assert_eq!(numbers, [&json!([1]), &json!([1]), &json!([2])], "{written}: {later:?}");
        for copy in copies {
            // The address of a node of the value, in both rounds.
            assert_eq!((&copy["addr"][0], &copy["point"]["record"]["addr"]), (&json!("value#0"), &copy["addr"]), "{written}: {copy}");
            let mut of_first = copy.clone();
            of_first["tree"] = json!("value#0");
            assert!(first.contains(&of_first), "{written}: {copy}");
        }
    }
}
