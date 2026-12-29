//! The heading kinds of the `headings` feature for the other features: the
//! kinds that it gives through its service slot
//! (`flm_core::stdlib::features::headings::heading_kinds`), read when the
//! registry is built, and the table `flm.headings.effective-settings` of their
//! levels; and a heading that a program builds with
//! `heading_node`, of a kind with a command (`section`) and of a kind without
//! one (`backmatter`), in a tree that an assembly stage adds after the author's
//! content: numbered and listed as its kind says, referred to by its label,
//! and stored with its kind, its title and its label.

mod common;

use std::sync::{Arc, Mutex};

use flm_core::core::assembly::{AssemblyCx, AssemblyDecl, AssemblyOut, AssemblyStage, Position, make_doc};
use flm_core::core::plan::Overrides;
use flm_core::core::registry::{
    BuildError, FeatureBuilder, Finalizer, FlmRegistry, PackageEntry, RegistryBuilder, RegistryInputs,
};
use flm_core::core::run::RunOptions;
use flm_core::lang::copy::{ValueContent, ValuePiece, copy_pieces_into_value};
use flm_core::lang::text::chars_text;
use flm_core::lang::{FlmDiagnostics, FlmOrigin, FlmSource, ParseOptions, guard, parse_fragment};
use flm_core::model::aspects::Label;
use flm_core::model::doc::{DocContent, Fragment, FragmentLayout};
use flm_core::model::element::element_value;
use flm_core::model::options::OptionValues;
use flm_core::stdlib::backends::pieces::PiecesRenderOptions;
use flm_core::stdlib::backends::text;
use flm_core::stdlib::features::headings::{
    BACKMATTER, EFFECTIVE_SETTINGS, HEADING, HeadingDecl, HeadingElement, HeadingNumbering,
    HeadingsConfig, TITLE_ARG, heading_kinds, heading_node,
};
use flm_core::stdlib::features::{refs, toc};
use flm_core::stdlib::{CHECK_WORKFLOW, StdlibConfig, add_features};

use common::pipeline::feature;
use common::stdlib::{diagnostic_lines, identifiers, projection, run_workflow};

/// A finalizer that records the name and the level of each heading kind that
/// it reads when the registry is built.
struct ReadKinds(Arc<Mutex<Vec<(String, u8)>>>);

impl Finalizer for ReadKinds {
    fn finalize(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        let kinds = b.services().and_then(heading_kinds).expect("the heading kinds");
        *self.0.lock().expect("the record") =
            kinds.kinds.iter().map(|kind| (kind.name.to_string(), kind.level)).collect();
        Ok(())
    }
}

#[test]
fn the_service_gives_the_kinds_of_the_configuration_with_their_levels() {
    // The default kinds, the level of `backmatter` changed.
    let mut config = HeadingsConfig::new();
    let backmatter = config.headings.iter_mut().find(|kind| kind.name.as_str() == BACKMATTER);
    backmatter.expect("a default kind").level = 2;
    let read = Arc::new(Mutex::new(Vec::new()));
    let finalizer = Arc::new(ReadKinds(Arc::clone(&read)));
    let mut builder = RegistryBuilder::new();
    builder.use_package(add_features(PackageEntry::new("std"), StdlibConfig::new().headings(config)));
    builder.use_package(flm_core::math_passthrough::package());
    builder.feature(feature("t", move |b| b.finalizer(Arc::clone(&finalizer) as Arc<dyn Finalizer>)));
    builder.build(&RegistryInputs::new()).unwrap_or_else(|error| panic!("{}", error.render()));
    let read = read.lock().expect("the record").clone();
    let expected = [
        ("section", 1),
        ("subsection", 2),
        ("subsubsection", 3),
        ("paragraph", 4),
        ("subparagraph", 5),
        (BACKMATTER, 2),
    ];
    assert_eq!(read, expected.map(|(name, level)| (name.to_string(), level)));
}

#[test]
fn the_table_of_the_effective_settings_holds_the_kinds_with_their_levels() {
    let mut config = HeadingsConfig::new();
    config.headings.insert(0, HeadingDecl::new("chapter", 0));
    let registry = common::stdlib::registry(StdlibConfig::new().headings(config));
    let overrides = Overrides { demands: vec![EFFECTIVE_SETTINGS.name().into()], ..Overrides::none() };
    let run = run_workflow(&registry, CHECK_WORKFLOW, &["Text."], &overrides);
    let expected = serde_json::json!({ "flm.headings.effective-settings": { "headings": {
        "chapter": { "level": 0 },
        "section": { "level": 1 },
        "subsection": { "level": 2 },
        "subsubsection": { "level": 3 },
        "paragraph": { "level": 4 },
        "subparagraph": { "level": 5 },
        "backmatter": { "level": 1 },
    } } });
    let expected = flm_core::dump::from_serde(&expected).expect("a table as data");
    assert_eq!(projection(&run, EFFECTIVE_SETTINGS), expected);
}

/// Returns a tree that holds two headings built with `heading_node`: a
/// `section` titled `Added`, with the label `sec:added`, and a `backmatter`
/// heading titled `Notes`, without a label.
fn built_headings(registry: &FlmRegistry) -> Arc<Fragment> {
    let lang = registry.lang();
    let source = Arc::new(FlmSource::new("").with_origin(FlmOrigin::synthetic("the built headings")));
    let parsed = parse_fragment(lang, source, FragmentLayout::Blocks, &ParseOptions::default()).expect("a parse");
    let tree = guard::on_worker_thread(|| {
        let anchor = parsed.tree().root();
        let heading = |kind: &str, title: &'static str, labels: &[Label]| {
            let title = vec![ValuePiece::Text(title)];
            let state = Arc::clone(lang.initial_state());
            heading_node(registry, kind, title, labels, anchor.span().clone(), state).expect("a heading")
        };
        let section = heading("section", "Added", &[Label::new("sec", "added")]);
        let notes = heading(BACKMATTER, "Notes", &[]);
        let pieces = [ValuePiece::Unwritten(&section), ValuePiece::Unwritten(&notes)];
        copy_pieces_into_value(&pieces, &anchor, ValueContent::Own, lang.guard()).expect("a copy")
    })
    .expect("a worker thread");
    Arc::new(Fragment::new(Arc::clone(parsed.source()), tree, FlmDiagnostics::new(), FragmentLayout::Blocks))
}

/// The assembly stage `t.headings`, which adds the tree of [`built_headings`]
/// after the author's content.
struct AddHeadings;

impl AssemblyStage for AddHeadings {
    fn decl(&self) -> AssemblyDecl {
        AssemblyDecl::new("t.headings").docs("Adds two headings built by a program.")
    }

    fn assemble(&self, cx: &AssemblyCx<'_>, out: &mut AssemblyOut) {
        out.add(Position::After, built_headings(cx.registry()));
    }
}

#[test]
fn a_heading_built_by_a_program_is_numbered_listed_referred_to_and_stored() {
    let config = StdlibConfig::new().headings(HeadingsConfig::new().numbering(HeadingNumbering::AllNumbered));
    let mut builder = RegistryBuilder::new();
    builder.use_package(add_features(PackageEntry::new("std"), config));
    builder.use_package(flm_core::math_passthrough::package());
    builder.feature(feature("t", |b| b.assembly_stage(Arc::new(AddHeadings) as Arc<dyn AssemblyStage>)));
    let registry = builder.build(&RegistryInputs::new()).unwrap_or_else(|error| panic!("{}", error.render()));
    let mut content = DocContent::new();
    content.place(Arc::new(common::parse(registry.lang(), "\\section{Author}\nSee \\ref{sec:added}.")));
    let doc = Arc::new(make_doc(content, OptionValues::new(), &registry));
    let overrides = Overrides {
        render_options: OptionValues::new().with(PiecesRenderOptions::default().include(toc::PIECE)),
        ..Overrides::none()
    };
    let plan = common::stdlib::plan(&registry, text::WORKFLOW, &overrides);
    let run = common::pipeline::run(&doc, &plan, &RunOptions::sequential());
    assert_eq!(identifiers(&run), Vec::<String>::new(), "{}", diagnostic_lines(&run));
    let out = common::lowering::text(&run);
    // The section takes the number after the author's section, and the
    // reference to its label shows that number; the `backmatter` heading has
    // none. The table of contents comes first and lists the three headings in
    // document order.
    let content_at = out.find("1. Author").unwrap_or_else(|| panic!("the author's section in {out}"));
    let (toc, body) = out.split_at(content_at);
    let reference = body.lines().find(|line| line.starts_with("See"));
    assert!(reference.is_some_and(|line| line.ends_with("2.")), "{out}");
    let at = |needle: &str| body.find(needle).unwrap_or_else(|| panic!("{needle} in {out}"));
    assert!(at("2. Added") < at("Notes"), "{out}");
    assert!(!body.contains("3. Notes"), "{out}");
    let listed = |needle: &str| toc.find(needle).unwrap_or_else(|| panic!("{needle} in {out}"));
    assert!(listed("1 Author") < listed("2 Added") && listed("2 Added") < listed("Notes"), "{out}");
    assert!(!toc.contains("3 Notes"), "{out}");

    // Stored and read back, each heading keeps its kind, its title and its
    // label.
    let read = common::dump::round_trip(registry.lang(), &built_headings(&registry), Vec::new());
    let headings: Vec<(String, Option<String>, Vec<String>)> = read
        .tree()
        .root()
        .descendants()
        .filter(|node| node.ext().element.name == HEADING)
        .map(|node| {
            let kind = element_value::<HeadingElement>(&node).expect("a heading kind").decl.name.to_string();
            let title = node.argument_content_nodes_named(TITLE_ARG).ok().flatten();
            let title = title.and_then(|title| chars_text(title.iter()));
            let labels = refs::label_uses(&node).into_iter().map(|label| label.text).collect();
            (kind, title, labels)
        })
        .collect();
    assert_eq!(
        headings,
        vec![
            (String::from("section"), Some(String::from("Added")), vec![String::from("sec:added")]),
            (String::from(BACKMATTER), Some(String::from("Notes")), Vec::new()),
        ]
    );
}
