//! Assembly stages and the function that makes a document
//! (`flm_core::core::assembly`): the two positions of a tree that a stage
//! adds, the order of the stages, the identifiers of the author's trees, and
//! a heading in a tree added before the author's trees, numbered and listed
//! first; and the trees placed at the uses of a placing command, the sites.
//!
//! The stages of the first tests are [`Adding`]: each parses its texts under
//! the registry's language and adds each one at its position. The tests of
//! the sites use the feature [`place`]: the placing command
//! `\placehere[label]` and the stage [`PlaceAt`], which places a tree at each
//! use.

mod common;

use std::sync::{Arc, Mutex};

use flm_core::core::assembly::{AssemblyCx, AssemblyDecl, AssemblyOut, AssemblyStage, Position, make_doc};
use flm_core::core::plan::Overrides;
use flm_core::core::registry::{FlmFeature, FlmRegistry, PackageEntry, RegistryBuilder, RegistryInputs};
use flm_core::core::run::{Run, RunOptions};
use flm_core::lang::mint::ArgDef;
use flm_core::lang::rewrites::userdefs::Definition;
use flm_core::lang::text::chars_text;
use flm_core::lang::{
    Flm, FlmOrigin, FlmParsing, FlmSource, IncludedFile, InputError, InputHeading, InputResolver, ParseOptions,
};
use flm_core::model::assemble::assemble;
use flm_core::model::doc::{Doc, DocContent, FragmentLayout};
use flm_core::model::options::OptionValues;
use flm_core::stdlib::backends::pieces::PiecesRenderOptions;
use flm_core::stdlib::backends::text;
use flm_core::stdlib::features::headings::{HeadingNumbering, HeadingsConfig};
use flm_core::stdlib::features::metadata::{DeclaredFields, DocMeta, MetadataConfig};
use flm_core::stdlib::features::toc;
use flm_core::stdlib::features::userdefs::UserdefsConfig;
use flm_core::stdlib::placing::{PlacingCommand, placing_command};
use flm_core::stdlib::{StdlibConfig, add_features};
use flm_core::techy::core::node::NodeRef;
use serde_json::json;

use common::pipeline::{feature, registry};
use common::stdlib::{diagnostic_lines, identifier_and_data, identifiers};

/// An assembly stage named `name` that adds a tree for each of its texts, at
/// the text's position, in order.
struct Adding {
    name: &'static str,
    trees: Vec<(Position, &'static str)>,
}

impl AssemblyStage for Adding {
    fn decl(&self) -> AssemblyDecl {
        AssemblyDecl::new(self.name).docs("Adds the trees of its texts.")
    }

    fn assemble(&self, cx: &AssemblyCx<'_>, out: &mut AssemblyOut) {
        for (position, text) in &self.trees {
            out.add(*position, Arc::new(common::parse(cx.registry().lang(), text)));
        }
    }
}

/// A feature `name` that registers one [`Adding`] stage for each entry of
/// `stages`, in order.
fn adding(name: &str, stages: Vec<Adding>) -> Arc<dyn FlmFeature> {
    let stages: Vec<Arc<Adding>> = stages.into_iter().map(Arc::new).collect();
    feature(name, move |b| {
        for stage in &stages {
            b.assembly_stage(Arc::clone(stage) as Arc<dyn AssemblyStage>)?;
        }
        Ok(())
    })
}

/// The content of one listed tree per text, parsed under the registry's
/// language.
fn content(registry: &FlmRegistry, texts: &[&str]) -> DocContent {
    let mut content = DocContent::new();
    for text in texts {
        content.place(Arc::new(common::parse(registry.lang(), text)));
    }
    content
}

/// The text of each tree of the walk of `doc`, in document order.
fn walked(doc: &Doc) -> Vec<String> {
    let content = doc.content();
    content
        .walk_trees()
        .map(|tree| content.fragment(tree).expect("a tree of the document").source().content().to_string())
        .collect()
}

#[test]
fn a_tree_added_before_comes_before_the_author_s_trees_and_one_added_after_comes_after_them() {
    let registry = registry(vec![adding(
        "t",
        vec![Adding { name: "t.add", trees: vec![(Position::After, "after"), (Position::Before, "before")] }],
    )]);
    let doc = make_doc(content(&registry, &["one", "two"]), OptionValues::new(), &registry);
    assert_eq!(walked(&doc), ["before", "one", "two", "after"]);
}

#[test]
fn the_trees_of_the_stages_follow_the_order_of_the_features_and_of_their_registrations() {
    let registry = registry(vec![
        adding(
            "a",
            vec![
                Adding {
                    name: "a.first",
                    trees: vec![
                        (Position::Before, "a.first before 1"),
                        (Position::After, "a.first after"),
                        (Position::Before, "a.first before 2"),
                    ],
                },
                Adding {
                    name: "a.second",
                    trees: vec![(Position::Before, "a.second before"), (Position::After, "a.second after")],
                },
            ],
        ),
        adding(
            "b",
            vec![Adding { name: "b.only", trees: vec![(Position::Before, "b before"), (Position::After, "b after")] }],
        ),
    ]);
    let doc = make_doc(content(&registry, &["author"]), OptionValues::new(), &registry);
    assert_eq!(
        walked(&doc),
        [
            "a.first before 1",
            "a.first before 2",
            "a.second before",
            "b before",
            "author",
            "a.first after",
            "a.second after",
            "b after",
        ]
    );
}

#[test]
fn the_author_s_trees_keep_their_identifiers() {
    let registry = registry(vec![adding(
        "t",
        vec![Adding { name: "t.add", trees: vec![(Position::Before, "before"), (Position::After, "after")] }],
    )]);
    let first = Arc::new(common::parse(registry.lang(), "one"));
    let second = Arc::new(common::parse(registry.lang(), "two"));
    let mut content = DocContent::new();
    let one = content.place(Arc::clone(&first));
    let two = content.place(Arc::clone(&second));
    let doc = make_doc(content, OptionValues::new(), &registry);
    let content = doc.content();
    assert!(Arc::ptr_eq(content.fragment(one).expect("the first tree"), &first));
    assert!(Arc::ptr_eq(content.fragment(two).expect("the second tree"), &second));
    // The added trees take the identifiers after the author's trees.
    let added: Vec<u32> =
        content.walk_trees().filter(|tree| ![one, two].contains(tree)).map(|tree| tree.index()).collect();
    assert_eq!(added.len(), 2);
    assert!(added.iter().all(|index| *index > two.index()), "{added:?}");
}

#[test]
fn a_heading_in_a_tree_added_before_is_numbered_and_listed_first() {
    let config = StdlibConfig::new().headings(HeadingsConfig::new().numbering(HeadingNumbering::AllNumbered));
    let mut builder = RegistryBuilder::new();
    builder.use_package(add_features(PackageEntry::new("std"), config));
    builder.use_package(flm_core::math_passthrough::package());
    builder.feature(adding(
        "t",
        vec![Adding { name: "t.add", trees: vec![(Position::Before, "\\section{Added}\nText.")] }],
    ));
    let registry = builder.build(&RegistryInputs::new()).unwrap_or_else(|error| panic!("{}", error.render()));
    let doc = Arc::new(make_doc(content(&registry, &["\\section{Author}\nA."]), OptionValues::new(), &registry));
    let overrides = Overrides {
        render_options: OptionValues::new().with(PiecesRenderOptions::default().include(toc::PIECE)),
        ..Overrides::none()
    };
    let plan = common::stdlib::plan(&registry, text::WORKFLOW, &overrides);
    let run = common::pipeline::run(&doc, &plan, &RunOptions::sequential());
    assert_eq!(identifiers(&run), Vec::<String>::new(), "{}", diagnostic_lines(&run));
    let out = common::lowering::text(&run);
    // The table of contents comes first, then the content.
    let content_at = out.find("1. Added").unwrap_or_else(|| panic!("the added heading, numbered 1, in {out}"));
    let toc = &out[..content_at];
    let at = |needle: &str| toc.find(needle).unwrap_or_else(|| panic!("{needle} in {out}"));
    assert!(at("1 Added") < at("2 Author"), "{out}");
    assert!(out[content_at..].contains("2. Author"), "{out}");
}

// --- the sites of a placing command ------------------------------------------------------

/// The assembly stage `place.at`, which lists the command `\placehere`: it
/// records the label of each site it receives, and places at each a tree
/// parsed from its text, with `{label}` replaced by the label (`-` when there
/// is none), except at a site labelled `none`.
struct PlaceAt {
    text: &'static str,
    seen: Mutex<Vec<Option<String>>>,
}

impl PlaceAt {
    fn new(text: &'static str) -> Arc<PlaceAt> {
        Arc::new(PlaceAt { text, seen: Mutex::new(Vec::new()) })
    }

    /// The labels of the sites received so far, in order.
    fn seen(&self) -> Vec<Option<String>> {
        self.seen.lock().expect("not poisoned").clone()
    }
}

impl AssemblyStage for PlaceAt {
    fn decl(&self) -> AssemblyDecl {
        AssemblyDecl::new("place.at").docs("Places a tree at each use of `\\placehere`.").placing_command("placehere")
    }

    fn assemble(&self, cx: &AssemblyCx<'_>, out: &mut AssemblyOut) {
        for site in cx.sites() {
            let label = site.record::<Option<String>>().expect("the record of `\\placehere`").clone();
            self.seen.lock().expect("not poisoned").push(label.clone());
            if label.as_deref() == Some("none") {
                continue;
            }
            let text = self.text.replace("{label}", label.as_deref().unwrap_or("-"));
            out.place(site, Arc::new(common::parse(cx.registry().lang(), &text)));
        }
    }
}

/// The feature `place`: the placing command `\placehere[label]`, whose record
/// is the text of its optional argument, and the stage `stage`.
fn place(stage: &Arc<PlaceAt>) -> Arc<dyn FlmFeature> {
    let stage = Arc::clone(stage);
    feature("place", move |b| {
        let command = PlacingCommand::new(
            "place.here",
            "placehere",
            vec![ArgDef::optional("label")],
            |node: &NodeRef<'_, Flm>| {
                node.argument_content_nodes_named("label").ok().flatten().and_then(|nodes| chars_text(nodes.iter()))
            },
        )
        .docs("Shows the tree that the stage `place.at` places here.");
        placing_command(b, command)?;
        b.assembly_stage(Arc::clone(&stage) as Arc<dyn AssemblyStage>)
    })
}

/// The standard package under `config`, and the feature `place` over
/// `stage`.
fn placing_registry(config: StdlibConfig, stage: &Arc<PlaceAt>) -> Arc<FlmRegistry> {
    let mut builder = RegistryBuilder::new();
    builder.use_package(add_features(PackageEntry::new("std"), config));
    builder.use_package(flm_core::math_passthrough::package());
    builder.feature(place(stage));
    builder.build(&RegistryInputs::new()).unwrap_or_else(|error| panic!("{}", error.render()))
}

/// Files held in memory, found by their names.
struct Files(Vec<IncludedFile>);

impl InputResolver for Files {
    fn resolve(&self, reference: &str, _including: Option<&str>, _parsing: &FlmParsing) -> Result<IncludedFile, InputError> {
        self.0
            .iter()
            .find(|file| file.name == reference)
            .cloned()
            .ok_or_else(|| InputError::new(format!("there is no file `{reference}`")))
    }
}

/// The document of the primary file `main.flm`, holding `text`, its
/// inclusions answered from `files`, made under `registry`.
fn assembled(registry: &FlmRegistry, text: &str, files: Vec<IncludedFile>) -> Arc<Doc> {
    assembled_with(registry, text, files, OptionValues::new())
}

/// [`assembled`], with the option values `options` set on the document.
fn assembled_with(registry: &FlmRegistry, text: &str, files: Vec<IncludedFile>, options: OptionValues) -> Arc<Doc> {
    let source = Arc::new(FlmSource::new(text).with_origin(FlmOrigin::new("main.flm")));
    let parse = ParseOptions { input_resolver: Some(Arc::new(Files(files))), ..ParseOptions::default() };
    let content =
        assemble(registry.lang(), source, FragmentLayout::default(), &parse).expect("the input is shallow enough");
    Arc::new(make_doc(content, options, registry))
}

/// The run of the text workflow over `doc`.
fn text_run(registry: &Arc<FlmRegistry>, doc: &Arc<Doc>) -> Run {
    let plan = common::stdlib::plan(registry, text::WORKFLOW, &Overrides::none());
    common::pipeline::run(doc, &plan, &RunOptions::sequential())
}

/// Asserts that every text of `marks` is found in `out`, in this order.
#[track_caller]
fn in_order(out: &str, marks: &[&str]) {
    let found: Vec<usize> = marks.iter().map(|m| out.find(m).unwrap_or_else(|| panic!("{m} in {out}"))).collect();
    assert!(found.windows(2).all(|pair| pair[0] < pair[1]), "{marks:?} in {out}");
}

#[test]
fn a_tree_is_placed_at_each_use_of_the_command_in_a_document_of_one_file() {
    let stage = PlaceAt::new("Placed {label}.");
    let registry = placing_registry(StdlibConfig::new(), &stage);
    let doc = assembled(&registry, "Before.\n\n\\placehere[a]\n\nBetween.\n\n\\placehere\n\nAfter.", Vec::new());
    let run = text_run(&registry, &doc);
    assert_eq!(identifiers(&run), Vec::<String>::new(), "{}", diagnostic_lines(&run));
    let out = common::lowering::text(&run);
    in_order(&out, &["Before.", "Placed a.", "Between.", "Placed -.", "After."]);
}

#[test]
fn a_tree_is_placed_at_a_use_in_an_included_file_of_each_kind() {
    let stage = PlaceAt::new("Placed {label}.");
    let registry = placing_registry(StdlibConfig::new(), &stage);
    let content_input = IncludedFile {
        name: "inc.flm".to_string(),
        text: "Inc.\n\n\\placehere[c]".to_string(),
        first_line: 1,
        ..IncludedFile::default()
    };
    let heading = InputHeading {
        command: "section".to_string(),
        title: "Part".to_string(),
        title_at: None,
        label: None,
        numbered: true,
    };
    let heading_input = IncludedFile {
        name: "part.flm".to_string(),
        text: "Text.\n\n\\placehere[h]".to_string(),
        first_line: 1,
        heading: Some(heading),
        ..IncludedFile::default()
    };
    let doc = assembled(
        &registry,
        "Main.\n\n\\input{inc.flm}\n\n\\input{part.flm}",
        vec![content_input, heading_input],
    );
    assert_eq!(stage.seen(), [Some("c".to_string()), Some("h".to_string())]);
    let run = text_run(&registry, &doc);
    assert_eq!(identifiers(&run), Vec::<String>::new(), "{}", diagnostic_lines(&run));
    let out = common::lowering::text(&run);
    in_order(&out, &["Main.", "Inc.", "Placed c.", "Part", "Text.", "Placed h."]);
}

#[test]
fn a_tree_is_placed_at_a_use_in_a_content_built_tree_by_tree() {
    let stage = PlaceAt::new("Placed {label}.");
    let registry = placing_registry(StdlibConfig::new(), &stage);
    let doc = Arc::new(make_doc(
        content(&registry, &["First.", "\\placehere[b]\n\nSecond."]),
        OptionValues::new(),
        &registry,
    ));
    let run = text_run(&registry, &doc);
    assert_eq!(identifiers(&run), Vec::<String>::new(), "{}", diagnostic_lines(&run));
    let out = common::lowering::text(&run);
    in_order(&out, &["First.", "Placed b.", "Second."]);
}

#[test]
fn the_record_of_a_use_keeps_what_the_command_s_function_read_from_its_argument() {
    let stage = PlaceAt::new("Placed.");
    let registry = placing_registry(StdlibConfig::new(), &stage);
    assembled(&registry, "\\placehere[first]\n\n\\placehere\n\n\\placehere[two words]", Vec::new());
    assert_eq!(stage.seen(), [Some("first".to_string()), None, Some("two words".to_string())]);
}

#[test]
fn a_heading_in_a_placed_tree_is_numbered_at_the_use() {
    let stage = PlaceAt::new("\\section{Placed {label}}\nAt {label}.");
    let config = StdlibConfig::new().headings(HeadingsConfig::new().numbering(HeadingNumbering::AllNumbered));
    let registry = placing_registry(config, &stage);
    let doc = assembled(&registry, "\\section{One}\nA.\n\n\\placehere[x]\n\n\\section{Three}\nC.", Vec::new());
    let run = text_run(&registry, &doc);
    assert_eq!(identifiers(&run), Vec::<String>::new(), "{}", diagnostic_lines(&run));
    let out = common::lowering::text(&run);
    in_order(&out, &["1. One", "A.", "2. Placed x", "At x.", "3. Three", "C."]);
}

#[test]
fn a_use_at_which_the_stage_places_no_tree_writes_nothing() {
    let stage = PlaceAt::new("Placed {label}.");
    let registry = placing_registry(StdlibConfig::new(), &stage);
    let doc = assembled(&registry, "Before.\n\n\\placehere[none]\n\nAfter.", Vec::new());
    let run = text_run(&registry, &doc);
    assert_eq!(identifiers(&run), Vec::<String>::new(), "{}", diagnostic_lines(&run));
    let out = common::lowering::text(&run);
    assert!(!out.contains("Placed"), "{out}");
    in_order(&out, &["Before.", "After."]);
}

/// The template of a user definition is parsed when the registry is built,
/// where the command is refused; the definition is refused with it, and each
/// use says so.
#[test]
fn a_use_in_a_user_definition_is_refused() {
    let stage = PlaceAt::new("Placed {label}.");
    let definitions = vec![Definition::macro_("here", Vec::new()).text("\\placehere[d]")];
    let config = StdlibConfig::new().userdefs(UserdefsConfig::new().definitions(definitions));
    let registry = placing_registry(config, &stage);
    let built: Vec<String> = registry.build_diagnostics().iter().map(identifier_and_data).collect();
    assert!(built.contains(&r#"flm.placing.in-definition {"command":"placehere"}"#.to_string()), "{built:?}");
    let doc = assembled(&registry, "A.\n\n\\here\n\nB.", Vec::new());
    assert_eq!(stage.seen(), Vec::<Option<String>>::new());
    let run = text_run(&registry, &doc);
    assert_eq!(identifiers(&run), ["flm.userdefs.bad-definition"], "{}", diagnostic_lines(&run));
}

#[test]
fn a_copy_of_a_use_that_an_expansion_makes_places_nothing_and_is_reported() {
    let stage = PlaceAt::new("Placed {label}.");
    let definitions = vec![Definition::environment("twice", Vec::new()).text("#{body}\n\n#{body}")];
    let config = StdlibConfig::new().userdefs(UserdefsConfig::new().definitions(definitions));
    let registry = placing_registry(config, &stage);
    let doc = assembled(&registry, "\\begin{twice}\n\\placehere[t]\n\\end{twice}", Vec::new());
    let run = text_run(&registry, &doc);
    let reported: Vec<String> = run.diagnostics().iter().map(identifier_and_data).collect();
    assert_eq!(reported, [r#"flm.run.placed-twice {"command":"placehere"}"#], "{}", diagnostic_lines(&run));
    let out = common::lowering::text(&run);
    assert_eq!(out.matches("Placed t.").count(), 1, "{out}");
    // The copy is reported whether or not a tree is placed at the use.
    let doc = assembled(&registry, "\\begin{twice}\\placehere[none]\\end{twice}", Vec::new());
    let run = text_run(&registry, &doc);
    let reported: Vec<String> = run.diagnostics().iter().map(identifier_and_data).collect();
    assert_eq!(reported, [r#"flm.run.placed-twice {"command":"placehere"}"#], "{}", diagnostic_lines(&run));
    let out = common::lowering::text(&run);
    assert!(!out.contains("Placed"), "{out}");
}

#[test]
fn a_use_that_a_rewrite_removes_leaves_its_tree_out_of_the_run() {
    let stage = PlaceAt::new("Placed {label}.");
    let definitions = vec![Definition::environment("drop", Vec::new()).text("Kept.")];
    let config = StdlibConfig::new().userdefs(UserdefsConfig::new().definitions(definitions));
    let registry = placing_registry(config, &stage);
    let doc = assembled(&registry, "One.\n\n\\begin{drop}\n\\placehere[r]\n\\end{drop}\n\nTwo.", Vec::new());
    assert_eq!(stage.seen(), [Some("r".to_string())]);
    // The author's tree, the placed tree, and the trees of the table of
    // contents, of the list of the footnotes and of the list of cited works;
    // the run walks all but the placed tree.
    assert_eq!(doc.content().len(), 5);
    let run = text_run(&registry, &doc);
    assert_eq!(identifiers(&run), Vec::<String>::new(), "{}", diagnostic_lines(&run));
    assert_eq!(run.tree_order().len(), 4, "{:?}", run.tree_order());
    let out = common::lowering::text(&run);
    assert!(!out.contains("Placed"), "{out}");
    in_order(&out, &["One.", "Kept.", "Two."]);
}

/// A block text of the metadata, shown by `\metadata`, is a synthesized
/// value, not a tree of the document: the command there places nothing, and
/// is reported.
#[test]
fn a_use_in_a_value_places_nothing_and_is_reported() {
    let stage = PlaceAt::new("Placed {label}.");
    let field = json!({"type": "string", "x-flm-marks": ["markup"], "x-flm-markup": {"layout": "blocks"}});
    let config = StdlibConfig::new().metadata(MetadataConfig::new().field("remark", field));
    let registry = placing_registry(config, &stage);
    let fields = DeclaredFields::of(&registry).expect("the `metadata` feature is registered");
    let data = json!({"remark": "A remark.\n\n\\placehere[v]"});
    let meta = DocMeta::read(&fields, data.as_object().expect("a map"), |_| None, &common::metadata::AcceptAll)
        .expect("the metadata");
    let doc = assembled_with(&registry, "Before.\n\n\\metadata{remark}\n\nAfter.", Vec::new(), OptionValues::new().with(meta));
    assert_eq!(stage.seen(), Vec::<Option<String>>::new());
    let run = text_run(&registry, &doc);
    let reported: Vec<String> = run.diagnostics().iter().map(identifier_and_data).collect();
    assert_eq!(reported, [r#"flm.placing.outside-document {"command":"placehere"}"#], "{}", diagnostic_lines(&run));
    let out = common::lowering::text(&run);
    assert!(!out.contains("Placed"), "{out}");
    in_order(&out, &["Before.", "A remark.", "After."]);
}
