//! The table of the parsed texts of the metadata, read through the Rust
//! façades: a stage's context and a rule's lowerer answer
//! `flm.metadata.parsed` as a `ParsedMetadata`, which gives the value at a
//! path as data and the tree of a text a declared field marks as FLM.
//! `tests/quickjs_catalog.rs` reads it from a script.

mod common;

use std::sync::{Arc, Mutex};

use flm_core::core::plan::{Overrides, Plan, PlanRequest};
use flm_core::stdlib::backends::text;
use flm_ext::api::core::data::table::TableValue;
use flm_ext::api::core::lowering::{DefaultMark, Lower, LowerCx, Lowerer, Lowering, LoweringDecl, LoweringRule};
use flm_ext::api::core::registry::Contributed;
use flm_ext::api::core::run::StageCx;
use flm_ext::api::core::stage::{Effect, Needs, Scope, StageDecl};
use flm_ext::api::lang::mint::{ElementDef, SyntaxDef};
use flm_ext::api::model::element::ElementSpec;
use flm_ext::api::stdlib::features::metadata::{ParsedMetadata, FIELDS_SLOT, PARSED};
use flm_ext::api::techy::node::Node;
use flm_ext::ExtError;
use serde_json::{json, Value};

use common::double::{stage, Double};
use common::{registry_with, run_plan_with_metadata, run_with_metadata};

/// The schema of the field `catalog`: a map whose `location` and the items
/// of whose `log` are FLM, and whose `shelf` is data.
fn catalog_schema() -> Value {
    let markup = json!({ "type": "string", "x-flm-marks": ["markup"] });
    json!({
        "type": "object",
        "properties": { "location": markup, "shelf": { "type": "integer" }, "log": { "type": "array", "items": markup } },
    })
}

/// The metadata of the documents of these tests.
fn data() -> Value {
    json!({ "catalog": { "location": "Annex \\emph{B}", "shelf": 12, "log": ["Received", "Bound"] } })
}

/// A path, the value there, and the source of the text's tree there.
type Reading = (String, Option<Value>, Option<String>);

/// A rule's body.
type BodyFn = dyn Fn(&dyn Node<'_>, &mut dyn LowerCx, &mut dyn Lowerer) -> Result<Lowering, ExtError> + Send + Sync;

/// What `metadata` answers at each path these tests read: the value as
/// data, and the source of the text's tree.
fn readings(metadata: &dyn ParsedMetadata) -> Vec<Reading> {
    ["catalog.location", "catalog.shelf", "catalog.log.1", "catalog.log.2", "catalog", "other"]
        .into_iter()
        .map(|path| (path.to_string(), metadata.value_at(path), metadata.text(path).map(|tree| tree.root().span_content())))
        .collect()
}

/// The readings of [`data`].
fn expected() -> Vec<Reading> {
    vec![
        ("catalog.location".to_string(), Some(json!("Annex \\emph{B}")), Some("Annex \\emph{B}".to_string())),
        ("catalog.shelf".to_string(), Some(json!(12)), None),
        ("catalog.log.1".to_string(), Some(json!("Bound")), Some("Bound".to_string())),
        ("catalog.log.2".to_string(), None, None),
        ("catalog".to_string(), Some(data()["catalog"].clone()), None),
        ("other".to_string(), None, None),
    ]
}

#[test]
fn a_stage_reads_the_values_and_the_trees_of_the_metadata() {
    static SEEN: Mutex<Vec<Reading>> = Mutex::new(Vec::new());
    let registry = registry_with([Double::new("ex")
        .feature("catalog", |b| {
            b.peer_slot(FIELDS_SLOT, Contributed::Data(json!({ "key": "catalog", "schema": catalog_schema() })))?;
            b.table("ex.seen", "What the stage read.")?;
            b.stage(stage(
                StageDecl::new("ex.read", Effect::Compute, Scope::Document).writes("ex.seen"),
                Needs::new().reads(PARSED),
                |cx: &dyn StageCx, _| {
                    let Some(TableValue::Metadata(metadata)) = cx.get(PARSED)? else {
                        return Err(ExtError::Argument { method: "get".to_string(), detail: "not the metadata".to_string() });
                    };
                    *SEEN.lock().expect("the lock") = readings(&*metadata);
                    Ok(())
                },
            ))
        })
        .package()]);
    let plan = Plan::build(&registry, &PlanRequest::new().demand("ex.seen")).expect("a plan");
    let run = run_plan_with_metadata(&registry, plan, &data(), "The text.");
    assert!(common::diagnostics(&run).is_empty(), "{:?}", common::diagnostics(&run));
    assert_eq!(*SEEN.lock().expect("the lock"), expected());
}

/// A rule's body as a closure.
struct LowerFn(Box<BodyFn>);

impl Lower for LowerFn {
    fn lower<'c>(&self, node: &'c dyn Node<'c>, cx: &'c mut dyn LowerCx, lw: &'c mut dyn Lowerer) -> Result<Lowering, ExtError> {
        (self.0)(node, cx, lw)
    }
}

#[test]
fn a_rule_reads_the_values_and_the_trees_of_the_metadata() {
    static SEEN: Mutex<Vec<Reading>> = Mutex::new(Vec::new());
    let body = LowerFn(Box::new(|_, cx, lw| {
        let readings = match lw.get(PARSED)? {
            Some(TableValue::Metadata(metadata)) => readings(&*metadata),
            _ => Vec::new(),
        };
        *SEEN.lock().expect("the lock") = readings;
        Ok(Lowering::Emit(vec![lw.text(cx, "*")?]))
    }));
    let body: Arc<dyn Lower> = Arc::new(body);
    let registry = registry_with([Double::new("ex")
        .feature("catalog", move |b| {
            b.peer_slot(FIELDS_SLOT, Contributed::Data(json!({ "key": "catalog", "schema": catalog_schema() })))?;
            b.element(ElementDef::new(b.feature(), ["shelfmark"], SyntaxDef::Macro { args: vec![] }, ElementSpec::new("ex.shelfmark")))?;
            let decl = LoweringDecl::new().reads(PARSED);
            b.lowering_rule(LoweringRule::new("ex.shelfmark.lower.default", "ex.shelfmark", decl, Arc::clone(&body), DefaultMark::Everywhere))
        })
        .package()]);
    let run = run_with_metadata(&registry, text::WORKFLOW, &Overrides::none(), &data(), "Shelf \\shelfmark.");
    assert!(common::diagnostics(&run).is_empty(), "{:?}", common::diagnostics(&run));
    assert_eq!(*SEEN.lock().expect("the lock"), expected());
}
