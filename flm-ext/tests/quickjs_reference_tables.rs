//! The two tables of the references that a script asks by the address of a
//! node: the reference points (`flm.refpoints`) and the resolved references
//! (`flm.refs.resolutions`), read by a stage and by a lowering rule of an
//! extension.

#![cfg(feature = "quickjs")]

mod common;

use std::sync::Arc;

use flm_core::core::registry::FlmRegistry;
use flm_core::core::settings::PackageSettings;
use flm_ext::quickjs::{JsHost, JsSettings};
use serde_json::{json, Value};

use common::{ext_items, registry_with, run_demanding, text_with_toc};

/// The extension `wc`. Its stage `wc.look` writes into the table `wc.found`
/// what it asks of the two tables: the resolution of each target of each
/// `\ref`, the record of the point of each heading and list item, the answer
/// of each table for a node that is none of its keys, the rows of each table
/// in order, and the kinds of the errors of the identifiers it may not ask.
/// Its rule `wc.ref` writes for a `\ref` in the text output the address that
/// the reference links to, the trees of the counter instances of its number
/// (each address answered by the lowerer), the labels of the record of its
/// point, and the kinds of the errors of what a rule may not ask.
const MAIN: &str = r#"
import { StageDecl, Effect, Scope, Needs } from "flm:core/stage";
import { LoweringRule, LoweringDecl, DefaultMark, Lowering } from "flm:core/lowering";
import { chars_text } from "flm:lang/text";
import { REFPOINTS } from "flm:stdlib/features/refpoints";
import { REF_RESOLUTIONS } from "flm:stdlib/features/refs";

function kind(f) {
  try { f(); return "none"; } catch (error) { return error.kind; }
}

// A number source as data: its counter, and its instances by `addr_of`.
function number_of(source, addr_of) {
  return source && { counter: source.counter, instances: [...source.instances].map(addr_of) };
}

// A resolution as data.
function resolution_of(resolution, addr_of) {
  if (!resolution?.resolved) return resolution;
  const { point, href, display: { number, content } } = resolution.resolved;
  return { point, href, number: number_of(number, addr_of), content: content && chars_text(content.root().children()) };
}

// The record of a point as data.
function record_of(record, addr_of) {
  if (!record) return record;
  const { id, point, span, construct } = record;
  return { id, span, construct, point: { ...point, number: number_of(point.number, addr_of) } };
}

// The kind of the error `ask` throws for each of the identifiers a reader of
// a table may not ask.
function refused(ask) {
  const at = (tree, node) => ({ addr: { tree, node }, index: 0 });
  return [{}, { addr: { tree: "tree#0" }, index: 0 }, at("tree#99", 0), at("tree#0", 100000)].map((key) => kind(() => ask(key)));
}

function look(cx, out) {
  const addr_of = (node) => cx.addr_of(node);
  const { refpoints } = cx.get(REFPOINTS);
  const { resolutions } = cx.get(REF_RESOLUTIONS);
  const walked = (...names) => [...cx.walk().elements(names)].map(({ addr }) => addr);
  const first = (addr) => ({ addr, index: 0 });
  const resolution = (site) => resolution_of(resolutions.site(site), addr_of);
  const record = (point) => record_of(refpoints.point(point), addr_of);
  const sites = resolutions.sites();
  const records = refpoints.records();
  const ids = (records) => [...records].map(({ id }) => id);
  out.table("wc.found").push({
    lists: walked("flm.lists.list"),
    resolutions: walked("flm.ref").flatMap((addr) => [0, 1].map((index) => resolution({ addr, index }))),
    records: walked("flm.heading", "flm.lists.item").map((addr) => record(first(addr))),
    not_a_key: [resolution(first(walked("flm.heading")[0])), record(first(walked("flm.ref")[0]))],
    rows: {
      sites: [...sites].map(([site, resolution]) => [site, resolution_of(resolution, addr_of)]),
      records: [...records].map((row) => [row.id, record_of(row, addr_of)]),
    },
    looked_up: { sites: [...sites].map(([site]) => resolution(site)), records: ids(records).map(record) },
    ends: {
      sites: [sites.len(), sites.get(0)[0], sites.get(sites.len())],
      records: [records.len(), records.get(0).id, records.get(records.len())],
    },
    orders: [records, refpoints.in_document_order(), refpoints.of_tree("tree#1"), refpoints.of_tree("tree#99")].map(ids),
    refused: [(site) => resolutions.site(site), (point) => refpoints.point(point)].map(refused),
    not_a_tree: kind(() => refpoints.of_tree("one")),
  });
}

function lower_ref(node, cx, lw) {
  const { refpoints } = lw.get(REFPOINTS);
  const { resolutions } = lw.get(REF_RESOLUTIONS);
  const { resolved } = resolutions.site({ addr: lw.addr(), index: 0 });
  const instances = number_of(resolved.display.number, (node) => lw.addr_of(node)).instances;
  const labels = refpoints.point(resolved.point)?.point.labels.map((label) => label.ref_label) ?? "none";
  const kinds = [
    () => resolutions.site({ addr: { tree: "tree#99", node: 0 }, index: 0 }),
    () => resolutions.site({ addr: { tree: "tree#0", node: 100000 }, index: 0 }),
    () => resolutions.sites(),
    () => refpoints.records(),
    () => refpoints.in_document_order(),
    () => refpoints.of_tree(lw.addr().tree),
  ].map(kind);
  return Lowering.Emit([lw.text(cx, `<${resolved.href}|${instances.map((addr) => addr.tree)}|${labels}|${[...new Set(kinds)]}>`)]);
}

export default function (ext) {
  ext.package("_", { features: { look: { register(b) {
    b.table("wc.found", "what the stage asked");
    b.stage({
      decl: () => new StageDecl("wc.look", Effect.Compute, Scope.Document).writes("wc.found"),
      needs: () => new Needs().reads(REFPOINTS).reads(REF_RESOLUTIONS),
      run: look,
    });
    b.lowering_rule(new LoweringRule("wc.ref", "flm.ref", new LoweringDecl().reads(REFPOINTS).reads(REF_RESOLUTIONS), { lower: lower_ref }, DefaultMark.Never));
    b.workflow_lowering("text", { text: { prefer: ["wc.ref"] } });
  } } } });
}
"#;

/// The registry of the standard package and the extension.
fn registry() -> Arc<FlmRegistry> {
    let factory = common::js_factory(&JsHost::new(JsSettings::default()), MAIN);
    registry_with([factory.build(&PackageSettings::new()).expect("the package builds")])
}

/// What the stage `wc.look` found on a document of the trees `texts`, whose
/// unresolved references are reported and nothing else.
fn found(texts: &[&str]) -> Value {
    let run = run_demanding(&registry(), &["wc.found"], texts);
    for identifier in common::identifiers(&run) {
        assert_eq!(identifier, "flm.refs.unresolved", "{:?}", common::diagnostics(&run));
    }
    let items = ext_items(&run, "wc.found");
    let [item] = items.as_slice() else { panic!("one item: {items:?}") };
    item.clone()
}

/// A document of two trees: a heading, a `\ref` to the heading and to no
/// point, and a `\ref` to a list item, whose number counts in its list.
const TEXTS: [&str; 2] = [
    "\\section{One}\\label{sec:one}\n\nSee \\ref{sec:one,sec:none}.",
    "See \\ref{item:a}.\n\n\\begin{enumerate}\\item\\label{item:a} x\\end{enumerate}",
];

#[test]
fn a_stage_asks_the_resolution_of_a_reference_node() {
    let found = found(&TEXTS);
    let [heading, none, item, past] = [0, 1, 2, 3].map(|i| &found["resolutions"][i]);
    assert_eq!((&heading["href"], &heading["number"], &heading["content"]), (&json!("#sec-one"), &Value::Null, &json!("One")), "{found}");
    assert_eq!(*none, json!({ "unresolved": { "target": { "ref_type": "sec", "ref_label": "none" } } }));
    // The instances are nodes, whose addresses the stage's context answers.
    assert_eq!(item["number"]["instances"], found["lists"], "{found}");
    // The point is the identifier of the record of the point.
    assert_eq!((&heading["point"], &item["point"]), (&found["records"][0]["id"], &found["records"][1]["id"]), "{found}");
    assert_eq!((past, &found["not_a_key"][0]), (&Value::Null, &Value::Null), "a node that has fewer targets, or that is no reference");
}

#[test]
fn a_stage_asks_the_record_of_a_point_by_the_address_of_its_node() {
    let found = found(&TEXTS);
    let [heading, item] = [0, 1].map(|i| &found["records"][i]);
    assert_eq!((&heading["id"]["addr"]["tree"], &heading["construct"]), (&json!("tree#0"), &json!("\\section")), "{found}");
    assert_eq!(heading["span"], json!({ "start": 0, "end": "\\section{One}\\label{sec:one}".len() }), "{found}");
    let point = &heading["point"];
    assert_eq!(point["labels"], json!([{ "ref_type": "sec", "ref_label": "one" }]));
    assert_eq!((&point["number"], &point["malformed"], &point["computed"]), (&Value::Null, &json!([]), &json!(0)), "every field is present");
    assert!(point["content"]["argument_named"].is_string() && point["accepts"]["these"].is_array(), "{found}");
    assert_eq!((&item["id"]["addr"]["tree"], &item["point"]["number"]["instances"]), (&json!("tree#1"), &found["lists"]), "{found}");
    assert_eq!(found["not_a_key"][1], Value::Null, "a node that has no point");
}

#[test]
fn a_stage_reads_the_rows_of_a_table_in_order() {
    let found = found(&TEXTS);
    for (table, asked) in [("sites", "resolutions"), ("records", "records")] {
        let rows = found["rows"][table].as_array().expect("a list");
        let answers: Vec<&Value> = rows.iter().map(|row| &row[1]).collect();
        let asked: Vec<&Value> = found[asked].as_array().expect("a list").iter().filter(|answer| !answer.is_null()).collect();
        assert_eq!(answers, asked, "{table}");
        assert_eq!(answers, found["looked_up"][table].as_array().expect("a list").iter().collect::<Vec<_>>(), "{table}");
        assert_eq!(found["ends"][table], json!([rows.len(), rows[0][0], null]), "{table}");
    }
    let [heading, item] = [0, 1].map(|i| &found["records"][i]["id"]);
    assert_eq!(found["orders"], json!([[heading, item], [heading, item], [item], []]));
}

#[test]
fn an_identifier_of_a_wrong_shape_or_outside_the_document_is_refused() {
    let found = found(&TEXTS);
    let kinds = json!(["value", "value", "argument", "argument"]);
    assert_eq!(found["refused"], json!([kinds, kinds]));
    assert_eq!(found["not_a_tree"], "argument");
}

#[test]
fn a_rule_asks_the_resolution_of_the_reference_it_lowers() {
    // The rule receives the instances of the number of the item, nodes of the
    // document whose addresses the lowerer answers, in the document and in the
    // table of contents alike, which is a value that copies the title. In the
    // document it receives the record of the point too; in the value, the
    // table of the reference points is the value's own, which holds no point
    // of the document.
    let source = "\\section{On \\ref{item:a}}\n\n\\begin{enumerate}\\item\\label{item:a} x\\end{enumerate}";
    let (text, diagnostics) = text_with_toc(&registry(), source);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(text.matches("On <#item-a|tree#0|a|argument>").count(), 1, "{text}");
    assert_eq!(text.matches("On <#item-a|tree#0|none|argument>").count(), 1, "{text}");
}
