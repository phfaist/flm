//! A field of the metadata and a piece declared across the extension
//! interface: a field given as data `{ key, schema }` to
//! `flm.metadata.fields`, declared on behalf of the extension's feature; a
//! piece declaration given as data to `flm.pieces`; the table of the piece's
//! content declared as a `StandardTable::Piece`; and a stage writing a tree
//! into it (`StageOut::piece`), which a backend places. Through the Rust
//! façades and the dispatcher; `tests/quickjs_metadata_pieces.rs` writes the
//! piece from a script.

mod common;

use std::sync::{Arc, Mutex};

use flm_core::core::piece::{Piece, PiecePlace};
use flm_core::core::registry::PackageResolver;
use flm_core::stdlib::backends::pieces::declared_pieces;
use flm_core::stdlib::features::metadata::DeclaredFields;
use flm_ext::adapter::durable::DurableTemplateFacade;
use flm_ext::api::core::registry::{Contributed, FeatureBuilder, LateInit, StandardTable};
use flm_ext::api::core::stage::{Effect, Needs, Scope, StageDecl};
use flm_ext::api::lang::mint::Mode;
use flm_ext::api::lang::rewrites::userdefs::{
    compile_template_with, instantiate, PlaceholderVocabulary, TemplateLanguage, TemplateSpec, ValueBindings,
};
use flm_ext::api::lang::{BuiltLang, FlmDiagnostics};
use flm_ext::api::stdlib::backends::pieces::SLOT as PIECES_SLOT;
use flm_ext::api::stdlib::features::metadata::FIELDS_SLOT;
use flm_ext::block::FeatureBlock;
use flm_ext::{ExtError, MemoryFiles, MemorySource};
use serde_json::{json, Value};

use common::double::{stage, Double};
use common::json_double::JsonDouble;
use common::{feature_errors, memory_loader, registry_with, text_of, try_registry_with};

/// The schema of the field `catalog`: a map whose `location` is FLM.
fn catalog_schema() -> Value {
    json!({
        "description": "Where the document is kept.",
        "type": "object",
        "properties": {
            "location": { "type": "string", "x-flm-marks": ["markup"] },
            "shelf": { "type": "integer" },
        },
    })
}

/// The package `ex`, whose feature `catalog` runs `register`.
fn catalog(register: impl Fn(&mut dyn FeatureBuilder) -> Result<(), ExtError> + Send + Sync + 'static) -> Double {
    Double::new("ex").feature("catalog", register)
}

#[test]
fn a_field_given_as_data_is_declared_on_behalf_of_the_extension_s_feature() {
    let registry = registry_with([catalog(|b| {
        b.peer_slot(FIELDS_SLOT, Contributed::Data(json!({ "key": "catalog", "schema": catalog_schema() })))?;
        // Any method gives a field as `declare_field` does.
        b.contribute_to(FIELDS_SLOT, Contributed::Data(json!({ "key": "shelfmark", "schema": { "type": "string" } })))
    })
    .package()]);
    let fields = DeclaredFields::of(&registry).expect("the registry has the `metadata` feature");
    let field = fields.get("catalog").expect("declared");
    assert_eq!(field.feature().as_str(), "catalog");
    assert_eq!(field.description(), Some("Where the document is kept."));
    assert_eq!(field.schema(), &catalog_schema());
    let marked: Vec<&str> = field.marks().iter().map(|mark| mark.path.as_str()).collect();
    assert_eq!(marked, ["catalog.location"]);
    assert!(fields.get("shelfmark").is_some());
    assert!(fields.get("title").is_some(), "the default fields stay");
}

#[test]
fn a_key_with_a_dot_is_refused_at_the_call_and_a_key_declared_twice_fails_the_build() {
    static REFUSED: Mutex<Vec<ExtError>> = Mutex::new(Vec::new());
    let registry = registry_with([catalog(|b| {
        let error = b
            .peer_slot(FIELDS_SLOT, Contributed::Data(json!({ "key": "a.b", "schema": { "type": "string" } })))
            .expect_err("a key with a dot");
        REFUSED.lock().expect("the lock").push(error);
        Ok(())
    })
    .package()]);
    assert!(DeclaredFields::of(&registry).expect("declared").get("a.b").is_none());
    let refused = REFUSED.lock().expect("the lock");
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].kind(), "core", "{}", refused[0]);

    let error = try_registry_with([catalog(|b| {
        b.peer_slot(FIELDS_SLOT, Contributed::Data(json!({ "key": "title", "schema": { "type": "string" } })))
    })
    .package()])
    .expect_err("`title` is the `metadata` feature's");
    let errors = feature_errors(&error);
    assert!(errors.iter().any(|(_, detail)| detail.contains("title")), "{errors:?}");
}

#[test]
fn a_field_that_does_not_read_is_a_value_error() {
    static REFUSED: Mutex<Vec<ExtError>> = Mutex::new(Vec::new());
    registry_with([catalog(|b| {
        for bad in [json!({ "key": "catalog" }), json!({ "key": 3, "schema": {} }), json!({ "key": "x", "schema": {}, "docs": "" })] {
            let error = b.peer_slot(FIELDS_SLOT, Contributed::Data(bad)).expect_err("does not read");
            REFUSED.lock().expect("the lock").push(error);
        }
        Ok(())
    })
    .package()]);
    let kinds: Vec<&str> = REFUSED.lock().expect("the lock").iter().map(ExtError::kind).collect();
    assert_eq!(kinds, ["value"; 3]);
}

/// The text-mode template `text`, with no placeholder.
fn spec(text: &str) -> TemplateSpec {
    TemplateSpec {
        text: text.to_string(),
        mode: Mode::Text,
        vocabulary: PlaceholderVocabulary::new(0),
        definition: "the catalog piece".to_string(),
        label: "catalog piece".to_string(),
        origin_label: "the catalog piece of ex".to_string(),
        user_definition: false,
        offset: 0,
    }
}

/// The late-initialization hook that compiles the piece's template once
/// the language is built, keeping it for the stage.
struct CompileThePiece(Arc<Mutex<Option<DurableTemplateFacade>>>);

impl LateInit for CompileThePiece {
    fn late_init<'c>(&self, lang: &'c dyn BuiltLang, _: &'c mut dyn FlmDiagnostics) -> Result<(), ExtError> {
        let language = TemplateLanguage::new(lang)?;
        *self.0.lock().expect("the lock") = Some(compile_template_with(&spec("Kept on shelf \\emph{12}."), lang, &language)?);
        Ok(())
    }
}

/// The package `ex`, whose feature `catalog` declares the piece `ex.catalog`
/// with `declaration`, its table, and the stage `ex.catalog.build`, which
/// instantiates the template at the root of the author's first tree and
/// writes the tree into the table when `write` is true.
fn piece_package(declaration: Value, write: bool) -> Double {
    let kept: Arc<Mutex<Option<DurableTemplateFacade>>> = Arc::new(Mutex::new(None));
    catalog(move |b| {
        b.peer_slot(PIECES_SLOT, Contributed::Data(declaration.clone()))?;
        b.table_named("ex.catalog", StandardTable::Piece, "The content of the catalog piece.")?;
        b.late_init(Arc::new(CompileThePiece(Arc::clone(&kept))))?;
        let kept = Arc::clone(&kept);
        b.stage(stage(
            StageDecl::new("ex.catalog.build", Effect::Compute, Scope::Document).writes("ex.catalog"),
            Needs::new(),
            move |cx, out| {
                if !write {
                    return Ok(());
                }
                let template = kept.lock().expect("the lock").clone().expect("compiled in the late-initialization hook");
                let tree = cx.tree("tree#0").expect("the author's first tree");
                let content = instantiate(&*tree.root(), &template, &ValueBindings::new())?;
                out.piece("ex.catalog", &*content)
            },
        ))
    })
}

#[test]
fn a_piece_declared_as_data_is_written_by_a_stage_and_placed_after_the_content() {
    let declaration = json!({ "name": "ex.catalog", "place": "after-content", "docs": "Where the document is kept." });
    let registry = registry_with([piece_package(declaration, true).package()]);
    let decl = declared_pieces(&registry).find(|decl| decl.name.as_str() == "ex.catalog").expect("declared");
    assert_eq!(
        (decl.table().map(|table| table.name().as_str()), decl.place, decl.default_on, decl.docs.as_str()),
        (Some("ex.catalog"), PiecePlace::AfterContent, true, "Where the document is kept.")
    );
    let (text, diagnostics) = text_of(&registry, "Rare books.");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(text, "Rare books.\n\nKept on shelf 12.\n");
}

#[test]
fn a_stage_that_writes_no_tree_leaves_the_piece_empty() {
    let declaration = json!({ "name": "ex.catalog", "place": "before-content" });
    let registry = registry_with([piece_package(declaration, false).package()]);
    let (text, diagnostics) = text_of(&registry, "Rare books.");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(text, "Rare books.\n");
}

#[test]
fn a_piece_not_placed_by_default_is_left_out_of_a_default_render() {
    let declaration = json!({ "name": "ex.catalog", "place": "before-content", "default_on": false });
    let registry = registry_with([piece_package(declaration, true).package()]);
    let (text, diagnostics) = text_of(&registry, "Rare books.");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(text, "Rare books.\n");
}

#[test]
fn a_piece_named_outside_the_stem_is_refused() {
    static REFUSED: Mutex<Vec<ExtError>> = Mutex::new(Vec::new());
    registry_with([catalog(|b| {
        let error = b
            .peer_slot(PIECES_SLOT, Contributed::Data(json!({ "name": "other.catalog", "place": "after-content" })))
            .expect_err("outside the stem");
        REFUSED.lock().expect("the lock").push(error);
        Ok(())
    })
    .package()]);
    let refused = REFUSED.lock().expect("the lock");
    assert_eq!(refused[0].kind(), "name_outside_extension", "{}", refused[0]);
}

#[test]
fn the_table_of_a_piece_takes_no_data_and_another_table_takes_no_tree() {
    static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let registry = registry_with([catalog(|b| {
        b.peer_slot(PIECES_SLOT, Contributed::Data(json!({ "name": "ex.catalog", "place": "after-content" })))?;
        b.table_named("ex.catalog", StandardTable::Piece, "The content of the catalog piece.")?;
        b.table("ex.rows", "Rows.")?;
        b.stage(stage(
            StageDecl::new("ex.catalog.build", Effect::Compute, Scope::Document).writes("ex.catalog").writes("ex.rows"),
            Needs::new(),
            |cx, out| {
                let mut seen = SEEN.lock().expect("the lock");
                seen.push(out.table("ex.catalog").err().map(|error| error.kind().to_string()).unwrap_or_default());
                let tree = cx.tree("tree#0").expect("the author's first tree");
                seen.push(out.piece("ex.rows", &*tree).err().map(|error| error.kind().to_string()).unwrap_or_default());
                seen.push(out.piece("ex.other", &*tree).err().map(|error| error.kind().to_string()).unwrap_or_default());
                Ok(())
            },
        ))
    })
    .package()]);
    let (_, diagnostics) = text_of(&registry, "Rare books.");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(*SEEN.lock().expect("the lock"), ["argument", "core", "core"]);
}

#[test]
fn a_field_a_piece_and_its_table_through_the_dispatcher() {
    // The arms `peer_slot` and `table_named`, driven through the JSON double.
    let double = JsonDouble::new("ex").feature("catalog", |js, b| {
        js.call(b, "peer_slot", json!([FIELDS_SLOT, { "key": "catalog", "schema": catalog_schema() }]))?;
        js.call(b, "peer_slot", json!([PIECES_SLOT, { "name": "ex.catalog", "place": "before-content" }]))?;
        js.call(b, "table_named", json!(["ex.catalog", "piece", "The content of the catalog piece."]))?;
        Ok(())
    });
    let registry = registry_with([double.package()]);
    assert!(DeclaredFields::of(&registry).expect("declared").get("catalog").is_some());
    let decl = declared_pieces(&registry).find(|decl| decl.name.as_str() == "ex.catalog").expect("declared");
    assert_eq!(decl.place, PiecePlace::BeforeContent);
    let table = registry.table_named("ex.catalog").expect("declared");
    assert!(table.def.ty.is::<Piece>());
}

#[test]
fn an_extension_s_package_carries_the_setting_fields_of_the_metadata_feature() {
    // The block reaches the `metadata` feature through the host's settings,
    // as any package's settings of a feature do.
    let fields = json!({ "catalog": catalog_schema() });
    let manifest = json!({ "flm": { "features": { "metadata": { "fields": fields } } } });
    let loader = memory_loader(MemorySource::new().with("myext", "myext.yaml", manifest, MemoryFiles::new()));
    loader.resolve("myext").expect("resolves").expect("found");
    let blocks = loader.blocks();
    let settings = serde_json::Map::from_iter([("fields".to_string(), fields)]);
    assert_eq!(blocks[0].block.features, [("metadata".to_string(), FeatureBlock::on(settings))]);
}
