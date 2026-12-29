//! The catalog extension: an extension written in JavaScript that declares
//! the field `catalog` of the metadata and the piece `wc.catalog-tag`, reads
//! the parsed texts of the field from the table `flm.metadata.parsed`, and
//! composes the piece's content from them: a heading, the location, the
//! department and the shelf, and the items of the processing log as a list.
//! The heading is the language's `\section*`, composed as a command piece:
//! inside the value it has no anchor and no number, and nothing is reported
//! (each output holds the piece, the recomposed LaTeX as the region of a
//! piece its render lists). A rule reads the same table through its lowerer,
//! and the rule of a command called in the content of a piece of the setting
//! `pieces` reads the path of the value it is given.

#![cfg(feature = "quickjs")]

mod common;

use std::sync::Arc;

use flm_core::core::plan::Overrides;
use flm_core::core::region::Region;
use flm_core::core::registry::{FlmRegistry, PackageEntry, RegistryBuilder, RegistryInputs};
use flm_core::core::run::Run;
use flm_core::core::settings::PackageSettings;
use flm_core::model::names::Name;
use flm_core::model::options::OptionValues;
use flm_core::stdlib::backends::pieces::PiecesRenderOptions;
use flm_core::stdlib::backends::{html, latex_recomposed, latex_rendered, text};
use flm_core::stdlib::features::metadata::{DeclaredFields, MetadataConfig, PieceConfig};
use flm_core::stdlib::{add_features, StdlibConfig};
use flm_ext::quickjs::{JsHost, JsSettings};
use serde_json::{json, Value};

use common::{js_factory, registry_with, run_with_metadata};

/// The extension `wc`. Its feature `catalog` declares the field `catalog`
/// (the location and the department FLM, the shelf a plain value, the
/// processing log a list of FLM texts), the piece `wc.catalog-tag` placed
/// before the content with its table, the synthesized elements of the
/// piece's content and their rules (on every backend, and on the recomposed
/// LaTeX), and the stage `wc.catalog-tag.build`, which writes nothing for a
/// document without the field. The command `\shelfmark` shows the shelf,
/// which its rule reads from the table of the parsed texts. The command
/// `\whereis{#{path}}` shows the shelf of the map that a placeholder gives it,
/// and the path of the map.
const MAIN: &str = r#"
import { StandardTable } from "flm:core/registry";
import { StageDecl, Effect, Scope, Needs } from "flm:core/stage";
import { LoweringRule, LoweringDecl, DefaultMark, Lowering } from "flm:core/lowering";
import { ArgDef, ElementDef, SyntaxDef } from "flm:lang/mint";
import { ElementSpec, Aspect } from "flm:model/element";
import { BlockRole } from "flm:model/aspects";
import { copy_pieces_into_value, ValueContent } from "flm:lang/copy";
import { SLOT } from "flm:stdlib/backends/pieces";
import { BLOCK, LIST, BODY_SLOT, LABEL_SLOT, ITEM_SLOT } from "flm:stdlib/backends/pres";
import * as latex from "flm:stdlib/backends/latex";
import { FIELDS_SLOT, PARSED, VALUE } from "flm:stdlib/features/metadata";

const MARKUP = { type: "string", "x-flm-marks": ["markup"] };

const CATALOG = {
  type: "object",
  description: "Where the document is kept.",
  properties: {
    location: MARKUP,
    department: MARKUP,
    shelf: { type: ["string", "integer"] },
    processing_log: { type: "array", items: MARKUP },
  },
};

const PIECE = "wc.catalog-tag";

function body(node) {
  return [...node.slot_content_nodes_named("body")];
}

function rule(b, element, lower, decl = new LoweringDecl()) {
  b.lowering_rule(new LoweringRule(`${element}.lower.default`, element, decl, { lower }, DefaultMark.Everywhere));
}

function latex_rule(b, element, lower) {
  b.lowering_rule(new LoweringRule(`${element}.lower.latex-recomposed`, element,
    new LoweringDecl().produces(latex.RAW).produces(latex.ENVIRONMENT), { lower },
    DefaultMark.OnBackends([latex.RECOMPOSED_BACKEND])));
}

function raw(cx, lw, text) {
  return lw.pres(cx, latex.RAW, new latex.LatexRawPayload(text), []);
}

// The pieces of the text at `path` of the metadata: its content nodes.
function text_pieces(metadata, path) {
  const tree = metadata.text(path);
  return tree === null ? [] : [...tree.root().children()].map(node => ({ node }));
}

function synthesized(element, pieces) {
  return { synthesized: { element, slot: "body", body: pieces } };
}

function build(cx, out) {
  const metadata = cx.get(PARSED).metadata;
  if (metadata.value_at("catalog") === null) return;
  const anchor = cx.tree("tree#0").root(); // the author's first tree
  const heading = { command: { name: "section", arguments: [[], null, [{ text: "Catalog" }]] } };
  const place = synthesized("wc.place", [
    { text: "Location: " }, ...text_pieces(metadata, "catalog.location"),
    { text: "; department: " }, ...text_pieces(metadata, "catalog.department"),
    { text: `; shelf: ${metadata.value_at("catalog.shelf")}` },
  ]);
  const log = metadata.value_at("catalog.processing_log") ?? [];
  const items = log.map((_, index) => synthesized("wc.log-item", text_pieces(metadata, `catalog.processing_log.${index}`)));
  const catalog = synthesized("wc.catalog", [heading, place, synthesized("wc.log", items)]);
  out.piece(PIECE, copy_pieces_into_value(cx.registry(), [catalog], anchor, ValueContent.Own));
}

function register(b) {
  b.peer_slot(FIELDS_SLOT, { key: "catalog", schema: CATALOG });
  b.peer_slot(SLOT, { name: PIECE, place: "before-content", docs: "The catalog tag." });
  b.table_named(PIECE, StandardTable.Piece, "The content of the catalog tag.");
  // Each is a block, so that the blocks around it are not gathered into paragraphs.
  for (const element of ["wc.catalog", "wc.place", "wc.log", "wc.log-item"]) {
    const spec = new ElementSpec(element).with(Aspect.BlockRoleAspect(BlockRole.Block));
    b.element(new ElementDef(b.feature(), [], SyntaxDef.Synthesized, spec));
  }
  b.element(new ElementDef(b.feature(), ["shelfmark"], SyntaxDef.Macro([]), new ElementSpec("wc.shelfmark")));
  // On every backend: a block of role `wc.catalog`, a paragraph, a list.
  rule(b, "wc.catalog", (node, cx, lw) =>
    Lowering.Emit([lw.pres(cx, BLOCK, { role: "wc.catalog" }, lw.lower_nodes(cx, body(node)))]),
    new LoweringDecl().produces(BLOCK));
  // The content of a block is gathered into paragraphs: the place is one.
  rule(b, "wc.place", (node, cx, lw) => Lowering.Emit(lw.lower_nodes(cx, body(node))));
  rule(b, "wc.log", (node, cx, lw) => {
    const slots = body(node).flatMap(item => [[LABEL_SLOT, [lw.text(cx, "•")]], [ITEM_SLOT, lw.lower_nodes(cx, body(item))]]);
    return Lowering.Emit([lw.pres_slots(cx, LIST, { kinds: ["unnumbered"] }, slots)]);
  }, new LoweringDecl().produces(LIST));
  rule(b, "wc.log-item", (node, cx, lw) => Lowering.Emit(lw.lower_nodes(cx, body(node))));
  rule(b, "wc.shelfmark", (node, cx, lw) =>
    Lowering.Emit([lw.text(cx, String(lw.get(PARSED)?.metadata.value_at("catalog.shelf") ?? "?"))]),
    new LoweringDecl().reads(PARSED));
  // The map that a placeholder of a piece's content gives the command, by its path.
  b.element(new ElementDef(b.feature(), ["whereis"], SyntaxDef.Macro([ArgDef.named("place", "{")]), new ElementSpec("wc.whereis")));
  rule(b, "wc.whereis", (node, cx, lw) => {
    const value = [...node.argument_content_nodes_named("place")].find(one => one.element_name() === VALUE);
    if (value === undefined) return Lowering.Emit([lw.text(cx, "nowhere")]);
    const { path } = value.payload();
    const shelf = lw.get(PARSED).metadata.value_at(`${path}.shelf`);
    return Lowering.Emit([lw.text(cx, `${path} on shelf ${shelf}`)]);
  }, new LoweringDecl().reads(PARSED));
  // On the recomposed LaTeX: the parts apart, and a list `itemize`.
  latex_rule(b, "wc.catalog", (node, cx, lw) =>
    Lowering.Emit(body(node).flatMap((part, index) => [...(index > 0 ? [raw(cx, lw, "\n\n")] : []), ...lw.lower_nodes(cx, [part])])));
  latex_rule(b, "wc.log", (node, cx, lw) => {
    const items = [...body(node).flatMap(item => [raw(cx, lw, "\n\\item "), ...lw.lower_nodes(cx, body(item))]), raw(cx, lw, "\n")];
    return Lowering.Emit([lw.pres_slots(cx, latex.ENVIRONMENT, new latex.LatexEnvironmentPayload("itemize", []), [[BODY_SLOT, items]])]);
  });
  b.stage({
    decl: () => new StageDecl(`${PIECE}.build`, Effect.Compute, Scope.Document).writes(PIECE),
    needs: () => new Needs().reads(PARSED),
    run: build,
  });
}

export default function (ext) {
  ext.package("_", { features: { catalog: { register } } });
}
"#;

/// The name of the catalog's piece.
const PIECE: &str = "wc.catalog-tag";

/// The registry of the standard package and the catalog extension.
fn registry() -> Arc<FlmRegistry> {
    let factory = js_factory(&JsHost::new(JsSettings::default()), MAIN);
    registry_with([factory.build(&PackageSettings::new()).expect("the package builds")])
}

/// The diagnostics of a run other than the Warnings of the outputs its plan
/// keeps unchecked, as `identifier: message`.
fn diagnostics(run: &Run) -> Vec<String> {
    common::diagnostics(run).into_iter().filter(|line| !line.starts_with(common::UNCHECKED_OUTPUT)).collect()
}

/// The entry file of an output's set of files.
fn entry_of(set: Option<&flm_core::core::artifact::ArtifactSet>) -> String {
    set.and_then(|set| set.entry().and_then(|entry| entry.as_bytes().map(|b| String::from_utf8_lossy(b).into_owned())))
        .unwrap_or_default()
}

/// The output of each backend for the document `source` whose metadata is
/// `data`: `(backend, output, diagnostics)`.
fn outputs(registry: &Arc<FlmRegistry>, data: &Value, source: &str) -> Vec<(&'static str, String, Vec<String>)> {
    let text_run = run_with_metadata(registry, text::WORKFLOW, &Overrides::none(), data, source);
    let text_out = text_run.table(text::TEXT_OUTPUT).expect("declared").map(|o| o.text.clone()).unwrap_or_default();
    let html_run = run_with_metadata(registry, html::WORKFLOW, &Overrides::none(), data, source);
    let html_out = entry_of(html_run.table(html::DOCUMENT).expect("declared"));
    let rendered_run = run_with_metadata(registry, latex_rendered::WORKFLOW, &Overrides::none(), data, source);
    let rendered_out = entry_of(rendered_run.table(latex_rendered::DOCUMENT).expect("declared"));
    // The recomposed LaTeX places the pieces that the render lists for it, each as an output
    // region of its own, which a compose template places.
    let mut pieces = PiecesRenderOptions::default();
    pieces.backends.insert(latex_recomposed::BACKEND.into(), [Name::from(PIECE)].into_iter().collect());
    let overrides = Overrides { render_options: OptionValues::new().with(pieces), ..Overrides::none() };
    let recomposed_run = run_with_metadata(registry, latex_recomposed::WORKFLOW, &overrides, data, source);
    let regions = recomposed_run.table(latex_recomposed::REGIONS).expect("declared");
    let recomposed_out = regions.map(|regions| regions.pieces().map(Region::text).collect::<Vec<_>>().join("\n")).unwrap_or_default();
    vec![
        ("text", text_out, diagnostics(&text_run)),
        ("html", html_out, diagnostics(&html_run)),
        ("latex-rendered", rendered_out, diagnostics(&rendered_run)),
        ("latex-recomposed", recomposed_out, diagnostics(&recomposed_run)),
    ]
}

/// The metadata of the catalog's document.
fn catalog_data() -> Value {
    json!({
        "catalog": {
            "location": "Annex \\emph{B}",
            "department": "Rare books",
            "shelf": 12,
            "processing_log": ["Received", "Bound in \\textbf{calf}"],
        },
    })
}

#[test]
fn the_catalog_declares_its_field_and_its_piece() {
    let registry = registry();
    let fields = DeclaredFields::of(&registry).expect("the registry has the `metadata` feature");
    assert_eq!(fields.get("catalog").and_then(|field| field.description()), Some("Where the document is kept."));
    let declared = flm_core::stdlib::backends::pieces::declared_pieces(&registry)
        .any(|decl| decl.name.as_str() == "wc.catalog-tag");
    assert!(declared);
}

#[test]
fn each_output_holds_the_catalog_piece() {
    let registry = registry();
    let outputs = outputs(&registry, &catalog_data(), "The text.");
    for (backend, _, diagnostics) in &outputs {
        // The heading inside the piece is not numbered, and its missing anchor is not reported.
        assert!(diagnostics.is_empty(), "{backend}: {diagnostics:?}");
    }
    let output = |backend: &str| outputs.iter().find(|(name, _, _)| *name == backend).map(|(_, output, _)| output.as_str()).unwrap_or_default();
    assert_eq!(
        output("text"),
        "Catalog\n=======\n\nLocation: Annex B; department: Rare books; shelf: 12\n\n• Received\n\n• Bound in calf\n\nThe text.\n"
    );
    let page = output("html");
    let block = &page[page.find("<div class=\"flm-pres-block wc-catalog\">").expect("the catalog's block")..];
    let block = &block[..block.find("</div>").expect("the block's end")];
    // The heading has no anchor: no identifier.
    assert!(block.contains(
        "<h1 class=\"flm-pres-block--heading\" data-flm-heading=\"section\" data-flm-level=\"1\" data-flm-toc=\"true\"><span class=\"flm-pres-span flm-heading-title\">Catalog</span></h1>"
    ), "{block}");
    assert!(block.contains("Location: Annex <em class=\"flm-pres-span\" data-flm-style=\"emph\">B</em>; department: Rare books; shelf: 12"), "{block}");
    assert!(block.contains("<ul class=\"flm-pres-list\" data-flm-kind=\"unnumbered\">"), "{block}");
    assert_eq!(block.matches("<li>").count(), 2, "{block}");
    assert!(block.contains("Bound in <strong class=\"flm-pres-span\" data-flm-style=\"bold\">calf</strong>"), "{block}");
    assert!(page.find("wc-catalog") < page.find("The text."), "placed before the content");
    let rendered = output("latex-rendered");
    assert!(rendered.contains(
        "\\begin{flmxBlock}[role=wc.catalog]\n\\flmxHeading[kind=section, level=1, toc=true, plain={Catalog}, \
         alternate={\\flmxSpan[role=flm.heading.title]{Catalog}}]{\\flmxSpan[role=flm.heading.title]{Catalog}}\n"
    ), "{rendered}");
    assert!(rendered.contains("\\flmxItem[label={•}]\nBound in \\flmxSpan[style=bold]{calf}\n\\end{flmxList}\n\\end{flmxBlock}"), "{rendered}");
    assert_eq!(
        output("latex-recomposed"),
        "\\flmHeading[toc=true]\n\\section*{Catalog}{\\flmLabels{}}\n\nLocation: Annex \\emph{B}; department: Rare books; shelf: 12\n\n\
         \\begin{itemize}\n\\item Received\n\\item Bound in \\textbf{calf}\n\\end{itemize}"
    );
}

#[test]
fn a_document_without_the_field_places_no_catalog() {
    let registry = registry();
    let outputs = outputs(&registry, &json!({ "title": "A title" }), "The text.");
    let (_, text, diagnostics) = &outputs[0];
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(text, "=======\nA title\n=======\n\nThe text.\n");
    assert_eq!(outputs[3].1, "", "no region of the piece in the recomposed LaTeX");
}

#[test]
fn a_rule_reads_a_value_from_the_parsed_texts() {
    let registry = registry();
    let run = run_with_metadata(&registry, text::WORKFLOW, &Overrides::none(), &json!({ "catalog": { "shelf": "Q7" } }), "Shelf \\shelfmark.");
    let text = run.table(text::TEXT_OUTPUT).expect("declared").map(|o| o.text.clone()).unwrap_or_default();
    assert!(diagnostics(&run).is_empty(), "{:?}", diagnostics(&run));
    assert!(text.ends_with("Shelf Q7.\n"), "{text}");
}

#[test]
fn a_command_reads_the_path_of_the_map_that_a_placeholder_gives_it() {
    let factory = js_factory(&JsHost::new(JsSettings::default()), MAIN);
    let catalog = factory.build(&PackageSettings::new()).expect("the package builds");
    let config = MetadataConfig::new().piece("place", PieceConfig::new(r"Kept in \whereis{#{catalog}}."));
    let mut builder = RegistryBuilder::new();
    builder.use_package(add_features(PackageEntry::new("std"), StdlibConfig::new().metadata(config)));
    builder.use_package(flm_core::math_passthrough::package());
    builder.use_package(catalog);
    let registry = builder.build(&RegistryInputs::new()).expect("the registry builds");
    let run = run_with_metadata(&registry, text::WORKFLOW, &Overrides::none(), &json!({ "catalog": { "shelf": "Q7" } }), "The text.");
    let text = run.table(text::TEXT_OUTPUT).expect("declared").map(|o| o.text.clone()).unwrap_or_default();
    assert!(diagnostics(&run).is_empty(), "{:?}", diagnostics(&run));
    assert!(text.contains("Kept in catalog on shelf Q7."), "{text}");
}
