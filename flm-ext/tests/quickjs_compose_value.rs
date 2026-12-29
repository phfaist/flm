//! A value composed from JavaScript with `copy_pieces_into_value` of
//! `flm:lang/copy`: a stage builds the content of a piece from a node of a
//! synthesized element the script declares, characters, the document's
//! nodes and a node of `\emph`, and writes it into the piece; and the
//! refusal of an element that no feature registers.

#![cfg(feature = "quickjs")]

mod common;

use flm_core::core::settings::PackageSettings;
use flm_ext::quickjs::{JsHost, JsSettings};

use common::{js_factory, registry_with, text_of};

/// The extension `wc`: the feature `catalog` declares the synthesized
/// element `wc.entry`, lowered to its payload's `mark` and its slot `body`,
/// and the piece `wc.catalog` placed after the content; the stage
/// `wc.catalog.build` writes into the piece the entry composed from the
/// author's first tree, and reports as the warning `wc.note` the kind of
/// the error of a piece naming the element `wc.missing`.
const MAIN: &str = r#"
import { StandardTable } from "flm:core/registry";
import { StageDecl, Effect, Scope } from "flm:core/stage";
import { LoweringRule, LoweringDecl, DefaultMark, Lowering } from "flm:core/lowering";
import { ElementDef, SyntaxDef } from "flm:lang/mint";
import { ElementSpec } from "flm:model/element";
import { copy_pieces_into_value, ValueContent } from "flm:lang/copy";
import { SLOT } from "flm:stdlib/backends/pieces";

function register(b) {
  b.element(new ElementDef(b.feature(), [], SyntaxDef.Synthesized, new ElementSpec("wc.entry")));
  b.lowering_rule(new LoweringRule("wc.entry.lower", "wc.entry", new LoweringDecl(), {
    lower(node, cx, lw) {
      const mark = lw.text(cx, node.payload().mark);
      return Lowering.Emit([mark, lw.lower_nodes(cx, node.slot_content_nodes_named("body"))]);
    },
  }, DefaultMark.Everywhere));
  b.peer_slot(SLOT, { name: "wc.catalog", place: "after-content" });
  b.table_named("wc.catalog", StandardTable.Piece, "The content of the catalog piece.");
  b.stage({
    decl: () => new StageDecl("wc.catalog.build", Effect.Compute, Scope.Document).writes("wc.catalog"),
    run(cx, out) {
      const root = cx.tree("tree#0").root();
      const body = [{ text: "Kept: " }];
      for (const node of root.children()) body.push({ node });
      body.push({ text: " " });
      body.push({ command: { name: "emph", arguments: [[{ text: "12" }]] } });
      const entry = { synthesized: { element: "wc.entry", slot: "body", body, payload: { mark: "> " } } };
      let kind = "none";
      try {
        copy_pieces_into_value(cx.registry(), [{ synthesized: { element: "wc.missing", slot: "body" } }], root, ValueContent.Own);
      } catch (error) {
        kind = error.kind;
      }
      out.diags({ id: "wc.note", severity: "warning", message: kind });
      out.piece("wc.catalog", copy_pieces_into_value(cx.registry(), [entry], root, ValueContent.Shown));
    },
  });
}

export default function (ext) {
  ext.package("_", { features: { catalog: { register } } });
}
"#;

#[test]
fn a_script_composes_a_value_and_writes_it_into_its_piece() {
    let factory = js_factory(&JsHost::new(JsSettings::default()), MAIN);
    let registry = registry_with([factory.build(&PackageSettings::new()).expect("the package builds")]);
    let (text, diagnostics) = text_of(&registry, "Rare books.");
    assert_eq!(diagnostics, ["wc.note: argument"]);
    assert_eq!(text, "Rare books.\n\n> Kept: Rare books. 12\n");
}
