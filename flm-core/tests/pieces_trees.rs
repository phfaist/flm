//! Pieces that are trees of the document (`flm_core::stdlib::backends::pieces::trees`):
//! the tree of a piece placed before the content, the pieces that one use of a
//! command shows, the regions of the HTML backend, the selection of the pieces
//! of a render, a piece shown twice, and two pieces naming one piece element.
//!
//! The test feature `tp` offers two pieces, `tp.a` and `tp.b`, each the node of
//! a synthesized piece element of the same name holding a parsed text, and the
//! command `\showpieces{names}`, which shows the pieces named in its argument,
//! separated by commas, in that order.

mod common;

use std::sync::Arc;

use flm_core::core::lowering::{DefaultMark, Lower, LowerCx, LowerError, Lowerer, Lowering, LoweringDecl, LoweringRule};
use flm_core::core::piece::{BuildPieceNode, PieceDecl, PiecePlace};
use flm_core::core::plan::Overrides;
use flm_core::core::region::{CONTENT, Regions};
use flm_core::core::registry::{
    BuildError, FlmFeature, FlmRegistry, PackageEntry, RegistryBuilder, RegistryInputs,
};
use flm_core::core::run::{Run, RunOptions};
use flm_core::lang::copy::{SynthesizedPiece, ValueContent, ValuePiece, copy_pieces_into_value};
use flm_core::lang::guard;
use flm_core::lang::mint::{ArgDef, ElementDef, FlmSynthesizedSpec, SyntaxDef};
use flm_core::lang::text::chars_text;
use flm_core::lang::{Flm, FlmDiagnostic, FlmOrigin, FlmSource, ParseOptions};
use flm_core::model::aspects::{BlockRole, BlockRoleAspect, FixedBlockRole};
use flm_core::model::assemble::assemble;
use flm_core::model::doc::{Doc, Fragment, FragmentLayout};
use flm_core::model::element::ElementSpec;
use flm_core::model::names::{ElementName, Name, RuleName};
use flm_core::model::options::OptionValues;
use flm_core::stdlib::backends::lowering::lower_blocks_with_edges;
use flm_core::stdlib::backends::pieces::{self, PieceCommand, PieceUse, PiecesRenderOptions, piece_command};
use flm_core::stdlib::backends::pres::{self, BlockPayload};
use flm_core::stdlib::backends::{html, text};
use flm_core::stdlib::features::headings::{HeadingNumbering, HeadingsConfig};
use flm_core::stdlib::{StdlibConfig, add_features};
use flm_core::core::assembly::make_doc;
use flm_core::techy::core::node::NodeRef;

use common::pipeline::feature;
use common::stdlib::{assert_only_unchecked_output, diagnostic_lines, identifier_and_data, identifiers};

/// The piece `tp.a`, whose piece element has the same name.
const A: &str = "tp.a";
/// The piece `tp.b`, whose piece element has the same name.
const B: &str = "tp.b";

/// One piece of the test feature: its name, its piece element, its place and
/// the text its node holds.
#[derive(Clone, Copy)]
struct TestPiece {
    name: &'static str,
    element: &'static str,
    place: PiecePlace,
    text: &'static str,
}

/// The two pieces of the test feature, `tp.a` placed at `a` and `tp.b` placed
/// at `b`, in this order.
fn two_pieces(a: PiecePlace, b: PiecePlace) -> Vec<TestPiece> {
    vec![
        TestPiece { name: A, element: A, place: a, text: "\\section{Notes A}\nText A." },
        TestPiece { name: B, element: B, place: b, text: "Text B." },
    ]
}

/// The lowering rule of a piece element: a `flm.pres.block` of the element's
/// role, holding the content as blocks.
struct PieceRule(&'static str);

impl Lower for PieceRule {
    fn lower(&self, node: NodeRef<'_, Flm>, cx: &mut LowerCx<'_>, lw: &mut dyn Lowerer) -> Result<Lowering, LowerError> {
        let content: Vec<NodeRef<'_, Flm>> = node.children().iter().collect();
        let body = lower_blocks_with_edges(cx, lw, &content, Vec::new(), Vec::new())?;
        let payload = BlockPayload { role: Some(Name::from(self.0)), kinds: Vec::new(), anchor: None, doc_role: None };
        Ok(Lowering::Emit(vec![lw.pres_with(cx, &ElementName::from(pres::BLOCK), payload, body)?]))
    }
}

/// The function that builds the node of a piece: one node of `element`
/// holding the parse of `text`.
fn node(element: &'static str, text: &'static str) -> Arc<dyn BuildPieceNode> {
    Arc::new(move |registry: &FlmRegistry| -> Result<Arc<Fragment>, FlmDiagnostic> {
        let parsed = common::parse(registry.lang(), text);
        let value = registry.element_value(element).expect("one value").expect("the piece element");
        let spec = Arc::new(FlmSynthesizedSpec::new(Arc::clone(value)));
        let tree = guard::on_worker_thread(|| {
            let root = parsed.tree().root();
            let nodes: Vec<NodeRef<'_, Flm>> = root.children().iter().collect();
            let piece = SynthesizedPiece {
                spec,
                slot: pres::BODY_SLOT,
                span: root.span().clone(),
                state: Arc::clone(registry.lang().initial_state()),
                body: nodes.iter().copied().map(ValuePiece::Node).collect(),
                payload: None,
            };
            copy_pieces_into_value(&[ValuePiece::Synthesized(&piece)], &root, ValueContent::Own, registry.lang().guard())
        })
        .expect("a worker thread")
        .expect("the node of the piece");
        Ok(Arc::new(Fragment::new(Arc::clone(parsed.source()), tree, parsed.diags().clone(), FragmentLayout::Blocks)))
    })
}

/// The test feature `tp`: the pieces `pieces`, each a tree of the document,
/// contributed in this order, and the command `\showpieces{names}`.
fn tp(pieces: Vec<TestPiece>) -> Arc<dyn FlmFeature> {
    feature("tp", move |b| {
        b.peer_element::<BlockPayload>(pres::BLOCK, "a test piece")?;
        b.peer_element::<pres::ParPayload>(pres::PAR, "a paragraph of a test piece")?;
        let mut declared: Vec<&str> = Vec::new();
        for piece in &pieces {
            if !declared.contains(&piece.element) {
                declared.push(piece.element);
                b.element_type_text(piece.element, "A test piece.")?;
                let role = Arc::new(FixedBlockRole(BlockRole::Block)) as Arc<dyn BlockRoleAspect>;
                b.element(ElementDef::new(
                    b.feature().clone(),
                    Vec::<&str>::new(),
                    SyntaxDef::Synthesized,
                    Arc::new(ElementSpec::new(piece.element).docs("A test piece.").with(role)),
                ))?;
                b.lowering_rule(LoweringRule::new(
                    RuleName::from(format!("{}.lower.default", piece.element)),
                    piece.element,
                    LoweringDecl::new().produces(pres::BLOCK).produces(pres::PAR),
                    Arc::new(PieceRule(piece.element)),
                    DefaultMark::Everywhere,
                ))?;
            }
            let decl = PieceDecl::tree(piece.name, piece.element, piece.place, node(piece.element, piece.text), "a test piece");
            b.peer_slot(pieces::SLOT, Arc::new(decl))?;
        }
        let command = PieceCommand::new(
            "tp.show",
            "showpieces",
            vec![ArgDef::mandatory("names")],
            |node: &NodeRef<'_, Flm>| {
                node.argument_content_nodes_named("names")
                    .ok()
                    .flatten()
                    .and_then(|nodes| chars_text(nodes.iter()))
                    .unwrap_or_default()
            },
            |names: &String, _: &FlmRegistry, piece_use: &mut PieceUse<'_>| {
                for name in names.split(',').map(str::trim).filter(|name| !name.is_empty()) {
                    piece_use.show(name, Some(name.to_string()));
                }
            },
        )
        .docs("Shows the pieces named in its argument.");
        piece_command(b, command)
    })
}

/// The standard package, its headings all numbered, and the test feature over
/// `pieces`.
fn build(pieces: Vec<TestPiece>) -> Result<Arc<FlmRegistry>, Vec<BuildError>> {
    let config = StdlibConfig::new().headings(HeadingsConfig::new().numbering(HeadingNumbering::AllNumbered));
    let mut builder = RegistryBuilder::new();
    builder.use_package(add_features(PackageEntry::new("std"), config));
    builder.use_package(flm_core::math_passthrough::package());
    builder.feature(tp(pieces));
    builder.build(&RegistryInputs::new()).map_err(|error| error.errors)
}

/// [`build`]; a build error is a test failure.
fn registry(pieces: Vec<TestPiece>) -> Arc<FlmRegistry> {
    build(pieces).unwrap_or_else(|errors| panic!("{errors:?}"))
}

/// The document of the one file `main.flm`, holding `text`.
fn doc(registry: &FlmRegistry, text: &str) -> Arc<Doc> {
    let source = Arc::new(FlmSource::new(text).with_origin(FlmOrigin::new("main.flm")));
    let content = assemble(registry.lang(), source, FragmentLayout::default(), &ParseOptions::default())
        .expect("the input is shallow enough");
    Arc::new(make_doc(content, OptionValues::new(), registry))
}

/// The run of `workflow` over the document of `text`, with the render options
/// `pieces`.
fn run(registry: &Arc<FlmRegistry>, workflow: &str, text: &str, pieces: PiecesRenderOptions) -> Run {
    let overrides = Overrides { render_options: OptionValues::new().with(pieces), ..Overrides::none() };
    let plan = common::stdlib::plan(registry, workflow, &overrides);
    common::pipeline::run(&doc(registry, text), &plan, &RunOptions::sequential())
}

/// The regions of the HTML page of `run`.
fn regions(run: &Run) -> &Regions {
    run.table(html::REGIONS).expect("the table is declared").expect("the table is written")
}

/// The text of the region `name` of `regions`.
fn region(regions: &Regions, name: &str) -> String {
    regions.get(name).unwrap_or_else(|| panic!("the region {name}")).text()
}

/// The names of the regions of `regions` that are pieces, in order.
fn piece_regions(regions: &Regions) -> Vec<String> {
    regions.pieces().map(|region| region.name.to_string()).collect()
}

/// Asserts that every text of `marks` is found in `out`, in this order.
#[track_caller]
fn in_order(out: &str, marks: &[&str]) {
    let found: Vec<usize> = marks.iter().map(|m| out.find(m).unwrap_or_else(|| panic!("{m} in {out}"))).collect();
    assert!(found.windows(2).all(|pair| pair[0] < pair[1]), "{marks:?} in {out}");
}

#[test]
fn a_piece_placed_before_the_content_comes_first_with_its_heading_numbered_first() {
    let registry = registry(two_pieces(PiecePlace::BeforeContent, PiecePlace::AfterContent));
    let run = run(&registry, text::WORKFLOW, "\\section{Author}\nWritten.", PiecesRenderOptions::default());
    assert_eq!(identifiers(&run), Vec::<String>::new(), "{}", diagnostic_lines(&run));
    let out = common::lowering::text(&run);
    in_order(&out, &["1. Notes A", "Text A.", "2. Author", "Written.", "Text B."]);
}

#[test]
fn a_use_shows_its_pieces_at_the_command_in_the_order_it_asks() {
    let registry = registry(two_pieces(PiecePlace::BeforeContent, PiecePlace::AfterContent));
    let text = "Before.\n\n\\showpieces{tp.b, tp.a}\n\nAfter.";
    let run = run(&registry, text::WORKFLOW, text, PiecesRenderOptions::default());
    assert_eq!(identifiers(&run), Vec::<String>::new(), "{}", diagnostic_lines(&run));
    let out = common::lowering::text(&run);
    in_order(&out, &["Before.", "Text B.", "1. Notes A", "Text A.", "After."]);
    assert_eq!(out.matches("Text A.").count(), 1, "{out}");
    assert_eq!(out.matches("Text B.").count(), 1, "{out}");
}

#[test]
fn the_region_of_a_piece_holds_its_tree_and_the_content_does_not() {
    let registry = registry(two_pieces(PiecePlace::BeforeContent, PiecePlace::AfterContent));
    let run = run(&registry, html::WORKFLOW, "Written.", PiecesRenderOptions::default());
    assert_only_unchecked_output(&run);
    let regions = regions(&run);
    let piece = region(regions, A);
    assert!(piece.contains("Notes A") && piece.contains("Text A."), "{piece}");
    let content = region(regions, CONTENT);
    assert!(content.contains("Written.") && !content.contains("Text A."), "{content}");
}

#[test]
fn a_piece_that_the_render_leaves_out_is_written_nowhere() {
    let registry = registry(two_pieces(PiecePlace::BeforeContent, PiecePlace::AfterContent));
    let run = run(&registry, html::WORKFLOW, "Written.", PiecesRenderOptions::default().exclude(A));
    assert_only_unchecked_output(&run);
    let regions = regions(&run);
    assert_eq!(piece_regions(regions), [B]);
    assert!(regions.regions.iter().all(|region| !region.text().contains("Text A.")), "{regions:?}");
    let run = self::run(&registry, text::WORKFLOW, "Written.", PiecesRenderOptions::default().exclude(A));
    let out = common::lowering::text(&run);
    assert!(!out.contains("Text A.") && out.contains("Text B."), "{out}");
}

#[test]
fn the_regions_of_the_pieces_follow_the_order_of_the_slot() {
    // `tp.a` comes first in the slot, and its tree comes last in the document.
    let registry = registry(two_pieces(PiecePlace::AfterContent, PiecePlace::BeforeContent));
    let run = run(&registry, html::WORKFLOW, "Written.", PiecesRenderOptions::default());
    assert_only_unchecked_output(&run);
    assert_eq!(piece_regions(regions(&run)), [A, B]);
}

#[test]
fn a_piece_that_the_author_places_is_content_and_has_no_region() {
    let registry = registry(two_pieces(PiecePlace::BeforeContent, PiecePlace::AfterContent));
    let run = run(&registry, html::WORKFLOW, "Before.\n\n\\showpieces{tp.a}\n\nAfter.", PiecesRenderOptions::default());
    assert_only_unchecked_output(&run);
    let regions = regions(&run);
    in_order(&region(regions, CONTENT), &["Before.", "Text A.", "After."]);
    assert!(regions.get(A).is_none(), "{regions:?}");
    assert_eq!(piece_regions(regions), [B]);
}

#[test]
fn a_piece_that_the_author_places_is_written_whatever_the_selection() {
    let registry = registry(two_pieces(PiecePlace::BeforeContent, PiecePlace::AfterContent));
    let text = "Before.\n\n\\showpieces{tp.a}\n\nAfter.";
    let excluded = PiecesRenderOptions::default().exclude(A);
    let mut not_accepted = PiecesRenderOptions::default();
    not_accepted.backends.insert(html::BACKEND.into(), Default::default());
    for options in [excluded, not_accepted] {
        let run = run(&registry, html::WORKFLOW, text, options);
        assert_only_unchecked_output(&run);
        in_order(&region(regions(&run), CONTENT), &["Before.", "Text A.", "After."]);
    }
}

#[test]
fn a_piece_shown_twice_is_an_error_at_the_second_use() {
    let registry = registry(two_pieces(PiecePlace::BeforeContent, PiecePlace::AfterContent));
    let text = "\\showpieces{tp.a}\n\nBetween.\n\n\\showpieces{tp.a, tp.b}";
    let run = run(&registry, text::WORKFLOW, text, PiecesRenderOptions::default());
    let reported: Vec<String> = run.diagnostics().iter().map(identifier_and_data).collect();
    assert_eq!(reported, [r#"flm.pieces.shown-twice {"command":"showpieces","piece":"tp.a","written":"tp.a"}"#]);
    let out = common::lowering::text(&run);
    assert_eq!(out.matches("Text A.").count(), 1, "{out}");
    in_order(&out, &["Text A.", "Between.", "Text B."]);
}

#[test]
fn two_pieces_naming_one_piece_element_fail_the_registry_build() {
    let mut pieces = two_pieces(PiecePlace::BeforeContent, PiecePlace::AfterContent);
    pieces[1].element = A;
    let Err(errors) = build(pieces) else { panic!("the build fails") };
    let named = |error: &BuildError| {
        matches!(
            error,
            BuildError::PieceElementTwice { element, first, second }
                if element.as_str() == A && first.as_str() == A && second.as_str() == B
        )
    };
    assert!(errors.iter().any(named), "{errors:?}");
}
