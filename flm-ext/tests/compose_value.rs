//! A value composed across the extension interface
//! (`copy_pieces_into_value` of `api::lang::copy`): a stage builds the
//! content of a piece from nodes of the document, characters, a node of a
//! synthesized element the extension declares and a node of a command, and
//! writes it into the piece's table; an equation shown again in the value
//! shows the number of the equation it copies. Through the Rust façades and
//! the dispatcher; `tests/quickjs_compose_value.rs` composes a value from a
//! script.

mod common;

use std::sync::{Arc, Mutex};

use flm_ext::api::core::lowering::{DefaultMark, Lower, LowerCx, Lowerer, Lowering, LoweringDecl, LoweringRule};
use flm_ext::api::core::registry::{Contributed, FeatureBuilder, StandardTable};
use flm_ext::api::core::run::StageCx;
use flm_ext::api::core::stage::{Effect, Needs, Scope, StageDecl};
use flm_ext::api::lang::copy::{copy_pieces_into_value, CommandPiece, SynthesizedPiece, ValueContent, ValuePiece};
use flm_ext::api::lang::mint::{ElementDef, SyntaxDef};
use flm_ext::api::model::element::ElementSpec;
use flm_ext::api::stdlib::backends::pieces::SLOT as PIECES_SLOT;
use flm_ext::api::techy::node::{Node, Tree};
use flm_ext::ExtError;
use serde_json::json;

use common::double::{stage, Double};
use common::json_double::{module, JsonDouble};
use common::{registry_with, text_of};

/// The body of the rule of `ex.entry`: the text of the node's payload
/// `mark`, then the content of its slot `body`, lowered.
struct Entry;

impl Lower for Entry {
    fn lower<'c>(&self, node: &'c dyn Node<'c>, cx: &'c mut dyn LowerCx, lw: &'c mut dyn Lowerer) -> Result<Lowering, ExtError> {
        let payload = node.payload()?.unwrap_or_default();
        let mark = payload.get("mark").and_then(|mark| mark.as_str()).unwrap_or_default().to_string();
        let mut staged = vec![lw.text(cx, &mark)?];
        let body = node.slot_content_nodes_named("body")?;
        staged.extend(lw.lower_nodes(cx, &body)?);
        Ok(Lowering::Emit(staged))
    }
}

/// Declares the synthesized element `ex.entry` and its rule, the piece
/// `ex.catalog` placed after the content, and its table.
fn declare(b: &mut dyn FeatureBuilder) -> Result<(), ExtError> {
    let feature = b.feature();
    b.element(ElementDef::new(feature, Vec::<String>::new(), SyntaxDef::Synthesized, ElementSpec::new("ex.entry")))?;
    b.lowering_rule(LoweringRule::new("ex.entry.lower", "ex.entry", LoweringDecl::new(), Arc::new(Entry), DefaultMark::Everywhere))?;
    b.peer_slot(PIECES_SLOT, Contributed::Data(json!({ "name": "ex.catalog", "place": "after-content" })))?;
    b.table_named("ex.catalog", StandardTable::Piece, "The content of the catalog piece.")
}

/// The package `ex`, whose feature `catalog` declares what [`declare`]
/// declares and the stage `ex.catalog.build`, which writes into the piece
/// the value `compose` composes from the author's first tree.
fn package(compose: impl Fn(&dyn StageCx, &dyn Tree) -> Result<Box<dyn Tree>, ExtError> + Send + Sync + Clone + 'static) -> Double {
    Double::new("ex").feature("catalog", move |b| {
        declare(b)?;
        let compose = compose.clone();
        b.stage(stage(
            StageDecl::new("ex.catalog.build", Effect::Compute, Scope::Document).writes("ex.catalog"),
            Needs::new(),
            move |cx, out| {
                let tree = cx.tree("tree#0").expect("the author's first tree");
                let value = compose(cx, &*tree)?;
                out.piece("ex.catalog", &*value)
            },
        ))
    })
}

/// The pieces of the catalog entry: `ex.entry` with the mark `> `, holding
/// `Kept: `, the document's content shown again, and `\emph{12}`.
fn entry<'t>(content: Vec<Box<dyn Node<'t> + 't>>) -> Vec<ValuePiece<'t>> {
    let mut body = vec![ValuePiece::Text("Kept: ".to_string())];
    body.extend(content.into_iter().map(ValuePiece::Node));
    body.push(ValuePiece::Text(" ".to_string()));
    body.push(ValuePiece::Command(CommandPiece {
        name: "emph".to_string(),
        at: None,
        arguments: vec![Some(vec![ValuePiece::Text("12".to_string())])],
    }));
    vec![ValuePiece::Synthesized(SynthesizedPiece {
        element: "ex.entry".to_string(),
        slot: "body".to_string(),
        at: None,
        body,
        payload: Some(json!({ "mark": "> " })),
    })]
}

#[test]
fn a_stage_composes_a_piece_from_nodes_text_a_synthesized_node_and_a_command() {
    let registry = registry_with([package(|cx, tree| {
        let root = tree.root();
        copy_pieces_into_value(&*cx.registry(), &entry(root.children()), &*root, ValueContent::Shown)
    })
    .package()]);
    let (text, diagnostics) = text_of(&registry, "Rare books.");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(text, "Rare books.\n\n> Kept: Rare books. 12\n");
}

#[test]
fn an_equation_shown_again_in_the_value_shows_its_number() {
    let registry = registry_with([package(|cx, tree| {
        let root = tree.root();
        let pieces: Vec<ValuePiece<'_>> = root.children().into_iter().map(ValuePiece::Node).collect();
        copy_pieces_into_value(&*cx.registry(), &pieces, &*root, ValueContent::Shown)
    })
    .package()]);
    let (text, diagnostics) = text_of(&registry, "\\begin{equation}\\label{eq:a} x \\end{equation}");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(text.matches("(1)").count(), 2, "{text}");
}

#[test]
fn an_element_or_a_command_that_is_not_defined_or_a_payload_that_is_not_data_is_refused() {
    static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let registry = registry_with([package(|cx, tree| {
        let root = tree.root();
        let unknown_element = ValuePiece::Synthesized(SynthesizedPiece {
            element: "ex.missing".to_string(),
            slot: "body".to_string(),
            at: None,
            body: Vec::new(),
            payload: None,
        });
        let unknown_command = ValuePiece::Command(CommandPiece { name: "exmissing".to_string(), at: None, arguments: Vec::new() });
        let too_many = ValuePiece::Command(CommandPiece { name: "emph".to_string(), at: None, arguments: vec![None, None, None] });
        let float_payload = ValuePiece::Synthesized(SynthesizedPiece {
            element: "ex.entry".to_string(),
            slot: "body".to_string(),
            at: None,
            body: Vec::new(),
            payload: Some(json!({ "mark": "> ", "width": 1.5 })),
        });
        let mut seen = SEEN.lock().expect("the lock");
        for piece in [unknown_element, unknown_command, too_many, float_payload] {
            let error = copy_pieces_into_value(&*cx.registry(), &[piece], &*root, ValueContent::Own).err().expect("refused");
            seen.push(error.kind().to_string());
        }
        copy_pieces_into_value(&*cx.registry(), &[], &*root, ValueContent::Own)
    })
    .package()]);
    let (text, diagnostics) = text_of(&registry, "Rare books.");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(text, "Rare books.\n");
    assert_eq!(*SEEN.lock().expect("the lock"), ["argument", "argument", "core", "value"]);
}

#[test]
fn a_stage_composes_a_piece_through_the_dispatcher() {
    let double = JsonDouble::new("ex").feature("catalog", |js, b| {
        js.call(b, "element", json!([{ "names": [], "syntax": "synthesized", "element": { "name": "ex.entry" } }]))?;
        let body = js.lend_lower(|js, node, cx, lw| {
            let mark = js.call(lw, "text", json!([cx, "> "]))?;
            let content = js.call(node, "slot_content_nodes_named", json!(["body"]))?;
            let content = js.call(lw, "lower_nodes", json!([cx, content]))?;
            Ok(json!({ "emit": [mark, content] }))
        });
        let rule = js.call(&module("core/lowering"), "LoweringRule::new", json!(["ex.entry.lower", "ex.entry", {}, body, "everywhere"]))?;
        js.call(b, "lowering_rule", json!([rule]))?;
        js.call(b, "peer_slot", json!([PIECES_SLOT, { "name": "ex.catalog", "place": "after-content" }]))?;
        js.call(b, "table_named", json!(["ex.catalog", "piece", "The content of the catalog piece."]))?;
        let decl = json!({ "name": "ex.catalog.build", "effect": "compute", "scope": "document", "writes": ["ex.catalog"] });
        let stage = js.lend_stage(&decl, &json!({}), |js, cx, out| {
            let tree = js.call(cx, "tree", json!(["tree#0"]))?;
            let root = js.call(&tree, "root", json!([]))?;
            let children = js.sequence(&root, "children", json!([]))?;
            let mut body = vec![json!({ "text": "Kept: " })];
            body.extend(children.as_array().expect("a list").iter().map(|node| json!({ "node": node })));
            body.push(json!({ "text": " " }));
            body.push(json!({ "command": { "name": "emph", "arguments": [[{ "text": "12" }]] } }));
            let pieces = json!([{ "synthesized": { "element": "ex.entry", "slot": "body", "body": body } }]);
            let registry = js.call(cx, "registry", json!([]))?;
            let value = js.call(&module("lang/copy"), "copy_pieces_into_value", json!([registry, pieces, root, "shown"]))?;
            js.call(out, "piece", json!(["ex.catalog", value]))?;
            Ok(())
        })?;
        js.call(b, "stage", json!([stage]))?;
        Ok(())
    });
    let registry = registry_with([double.package()]);
    let (text, diagnostics) = text_of(&registry, "Rare books.");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(text, "Rare books.\n\n> Kept: Rare books. 12\n");
}
