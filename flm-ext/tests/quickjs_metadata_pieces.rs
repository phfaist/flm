//! A field of the metadata and a piece declared and written from
//! JavaScript: the field given as data to `FIELDS_SLOT`, the piece's
//! declaration to `SLOT` of `flm:stdlib/backends/pieces`, the table declared
//! with `StandardTable.Piece`, and a stage that writes a tree into it with
//! `out.piece`; and the refusals of a piece's table and of a tree written into
//! another table.

#![cfg(feature = "quickjs")]

mod common;

use flm_core::core::piece::PiecePlace;
use flm_core::core::settings::PackageSettings;
use flm_core::stdlib::backends::pieces::declared_pieces;
use flm_core::stdlib::features::metadata::DeclaredFields;
use flm_ext::quickjs::{JsHost, JsSettings};

use common::{js_factory, registry_with, text_of};

/// The extension `wc`: the feature `catalog` declares the field `catalog`
/// and the piece `wc.catalog`, placed before the content, with its table;
/// the stage `wc.catalog.build` writes the author's first tree into the
/// piece, and reports as the warning `wc.note` the kinds of the errors of a
/// push into the piece's table and of a tree written into the table
/// `wc.rows`.
const MAIN: &str = r#"
import { StandardTable } from "flm:core/registry";
import { StageDecl, Effect, Scope } from "flm:core/stage";
import { FIELDS_SLOT } from "flm:stdlib/features/metadata";
import { SLOT } from "flm:stdlib/backends/pieces";

function kind(f) {
  try { f(); return "none"; } catch (error) { return error.kind; }
}

function register(b) {
  b.peer_slot(FIELDS_SLOT, { key: "catalog", schema: { type: "object", description: "Where the document is kept." } });
  b.peer_slot(SLOT, { name: "wc.catalog", place: "before-content", docs: "The catalog." });
  b.table_named("wc.catalog", StandardTable.Piece, "The content of the catalog piece.");
  b.table("wc.rows", "Rows.");
  b.stage({
    decl: () => new StageDecl("wc.catalog.build", Effect.Compute, Scope.Document).writes("wc.catalog").writes("wc.rows"),
    run(cx, out) {
      const tree = cx.tree("tree#0");
      const kinds = [kind(() => out.table("wc.catalog").push(1)), kind(() => out.piece("wc.rows", tree))];
      out.diags({ id: "wc.note", severity: "warning", message: kinds.join(" ") });
      out.piece("wc.catalog", tree);
    },
  });
}

export default function (ext) {
  ext.package("_", { features: { catalog: { register } } });
}
"#;

#[test]
fn a_script_declares_a_field_and_a_piece_and_writes_the_piece() {
    let factory = js_factory(&JsHost::new(JsSettings::default()), MAIN);
    let registry = registry_with([factory.build(&PackageSettings::new()).expect("the package builds")]);
    let fields = DeclaredFields::of(&registry).expect("the registry has the `metadata` feature");
    assert_eq!(fields.get("catalog").and_then(|field| field.description()), Some("Where the document is kept."));
    let decl = declared_pieces(&registry).find(|decl| decl.name.as_str() == "wc.catalog").expect("declared");
    assert_eq!((decl.place, decl.default_on, decl.docs.as_str()), (PiecePlace::BeforeContent, true, "The catalog."));
    let (text, diagnostics) = text_of(&registry, "Rare books.");
    assert_eq!(diagnostics, ["wc.note: argument core"]);
    assert_eq!(text, "Rare books.\n\nRare books.\n");
}
