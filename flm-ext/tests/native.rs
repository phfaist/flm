//! The engine `native`: extensions written against the guest client
//! `flm_ext::guest` and compiled into this test program, run through the
//! bindings' shared host side in the same process. The stub of
//! `tests/native/stub/` (a standalone crate whose `src/lib.rs` is included here
//! as a module) and the second extension of `tests/native/second.rs`: a stage
//! reading an option, calling a host service and pushing items; two extensions
//! in one registry run on several threads; a rule of one extension lowering an
//! element of the other (a nested entry); a request sent by a `define` run
//! inside another extension's request, which is answered; a request sent from a thread an extension
//! started; a panicking rule; a request sent by the
//! `Drop` of a rule's body, its instance discarded inside another extension's
//! request, and at the thread's end; the loader's rules: a stem the engine does
//! not hold, the identity, the digest, one load for two `use` entries; the
//! writer of a formula's TeX called through the guest client, its parts and
//! holes the library's; the stub's assembly stage, which adds before the author's
//! trees a tree that holds a node of an element that no document writes, the node's
//! argument holding the nodes parsed from a text, and places a note at each use of
//! its placing command, the note holding the text of the use's argument, and fails
//! at a use whose argument is `fail`; the stub's piece, a tree of the document in a
//! region of its own, its heading labeled `sec:placed-notes`, placed by the author's
//! command with its heading at that place in the table of contents, and shown once.
//! The stub's rule for the identities of labels makes the labels of some types local to
//! the source in which they are written.
//! Gated on `FLM_TESTS_WASM_GUEST=1` (`common::guest`), the stub built for
//! `wasm32-unknown-unknown` and loaded by the engine `wasm` gives the same items
//! as the native run, and its assembly stage and its piece the same document, and its
//! rule for the identities the same labels.
//!
//! Run also under `--features flm-core/parallel`, where a run's per-tree stages
//! go to the runner's pool.

#![cfg(feature = "native")]

mod common;

#[path = "native/second.rs"]
mod second;
#[path = "native/stub/src/lib.rs"]
mod stub;

use std::sync::{Arc, Mutex};

use flm_core::core::assembly::make_doc;
use flm_core::core::lowering::DefaultMark;
use flm_core::core::plan::{Overrides, Plan, PlanRequest};
use flm_core::core::region::CONTENT;
use flm_core::core::registry::{FlmRegistry, PackageFactory};
use flm_core::core::run::{Externals, Run, RunOptions};
use flm_core::core::settings::PackageSettings;
use flm_core::lang::{parse_fragment, FlmOrigin, FlmSource, ParseOptions};
use flm_core::model::doc::{Doc, DocContent, FragmentLayout};
use flm_core::model::options::OptionValues;
use flm_core::model::element::element_of;
use flm_core::stdlib::backends::{html, text};
use flm_core::stdlib::features::math::{lines as core_lines, tex as core_tex, ENVIRONMENT};
use flm_ext::guest::{CompiledExtension, NamedExtension};
use flm_ext::host::{HostAnswer, HostCaller, HostService, HostServiceError};
use flm_ext::native::NativeEngine;
use flm_ext::{Engine, ExtensionIdentity, ExtensionLoader, Manifest, MemoryFiles, MemorySource};
use serde_json::{json, Value};

use common::{ext_items, registry_with};

// --- helpers -----------------------------------------------------------------------------------

/// The table of the stub's stage.
const TALLY: &str = "stub.tally";

/// The table of the stub's TeX of the formulas.
const TEX: &str = "stub.tex";

/// Formulas holding text commands, at the top and inside a group, a comment, and an
/// environment of three lines, one labeled, one tagged, whose line ends the newline
/// rule reduces.
const FORMULAS: [&str; 2] = [
    "Let \\(x + \\text{if } y\\) and \\(\\alpha%%c\nb\\), \\[{\\mbox{all} z}\\].",
    "\\begin{align}\n  a \\textbf{b} \\label{eq:a}\n  \\\\\n  c \\tag{T}\n  \\\\ d\n\\end{align}",
];

/// The table of code of the extensions this test program compiles in.
static EXTENSIONS: &[NamedExtension] = &[
    NamedExtension { stem: "stub", compiled: &stub::FLM_EXTENSION },
    NamedExtension { stem: "second", compiled: &second::FLM_EXTENSION },
];

/// A source answering each of `stems` with the manifest `engine: native` and no file.
fn source(stems: &[&str]) -> MemorySource {
    let manifest = json!({ "extension": { "engine": "native" } });
    stems.iter().fold(MemorySource::new(), |source, stem| source.with(stem, stem, manifest.clone(), MemoryFiles::new()))
}

/// The host service `probe`: records each call (the caller, the method, the arguments) and
/// answers twice the `words` it is given.
#[derive(Default)]
struct Probe {
    calls: Mutex<Vec<Value>>,
}

impl Probe {
    /// The calls received, sorted by their text (the per-tree stages run in any order).
    fn calls(&self) -> Vec<Value> {
        let mut calls = self.calls.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        calls.sort_by_key(Value::to_string);
        calls
    }
}

impl HostService for Probe {
    fn name(&self) -> &str {
        "probe"
    }

    fn call(&self, caller: &HostCaller, method: &str, args: &Value, _: &flm_core::progress::Scope) -> Result<HostAnswer, HostServiceError> {
        let call = json!({ "extension": caller.extension.stem, "package": caller.package, "method": method, "args": args });
        self.calls.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(call);
        Ok(HostAnswer::Data(json!({ "twice": args["words"].as_u64().unwrap_or(0) * 2 })))
    }
}

/// A loader over `source` with the engine `native` holding [`EXTENSIONS`], offering `probe`.
fn loader(probe: &Arc<Probe>, source: MemorySource) -> Arc<ExtensionLoader> {
    let engine = NativeEngine::new(EXTENSIONS.iter().copied());
    Arc::new(
        ExtensionLoader::new(vec![Arc::new(source)])
            .with_engine(Arc::new(engine))
            .with_host_service(Arc::clone(probe) as Arc<dyn HostService>),
    )
}

/// The registry of the standard package and the packages `_` of `stems`, loaded by `loader`.
fn registry(loader: &Arc<ExtensionLoader>, stems: &[&str]) -> Arc<FlmRegistry> {
    registry_with(stems.iter().map(|stem| {
        common::factory_of(loader, stem).build(&PackageSettings::new()).expect("the package builds")
    }))
}

/// The render options setting the stub's tag to `tag`, read with the feature's declaration.
fn tagged(factory: &PackageFactory, tag: &str) -> OptionValues {
    let decl = factory.settings("stub").expect("the feature declares settings");
    let Value::Object(map) = json!({ "tag": tag }) else { unreachable!() };
    decl.read(&map).expect("the settings read").render_options().clone()
}

/// The document of one tree per text of `texts`.
fn doc(registry: &Arc<FlmRegistry>, texts: &[&str]) -> Arc<Doc> {
    let mut content = DocContent::new();
    for text in texts {
        let source = Arc::new(FlmSource::new(*text).with_origin(FlmOrigin::none()));
        let fragment = parse_fragment(registry.lang(), source, FragmentLayout::default(), &ParseOptions::default())
            .expect("the tree parses");
        content.place(Arc::new(fragment));
    }
    Arc::new(make_doc(content, OptionValues::new(), registry))
}

/// The run of the plan `request` asks for, over a document of one tree per text of `texts`,
/// with `options`.
fn run(registry: &Arc<FlmRegistry>, request: PlanRequest, texts: &[&str], options: &RunOptions) -> Run {
    let plan = Arc::new(Plan::build(registry, &request).expect("the plan builds"));
    let mut run = Run::new(doc(registry, texts), plan, Externals::none()).expect("a run");
    run.execute(options).expect("the run executes");
    run
}

/// The items of the table `name` after `run`, sorted by tree.
fn sorted_items(run: &Run, name: &str) -> Vec<Value> {
    sorted_by_tree(ext_items(run, name))
}

/// The items `items`, sorted by the text of their tree's identifier.
fn sorted_by_tree(mut items: Vec<Value>) -> Vec<Value> {
    items.sort_by_key(|item| item["tree"].as_str().map(str::to_string));
    items
}

/// The plain text of `source` and the run's diagnostics, the run sequential on a worker
/// thread of `flm-core` (so that every handler call runs on that one thread), with `then`
/// called on that thread afterwards.
fn text_on_one_thread<T: Send>(registry: &Arc<FlmRegistry>, source: &str, then: impl FnOnce() -> T + Send) -> (String, Vec<String>, T) {
    flm_core::lang::guard::run_with_worker_stack(|| {
        let plan = Arc::new(Plan::for_workflow(registry, text::WORKFLOW, &Overrides::none()).expect("a plan"));
        let mut run = Run::new(doc(registry, &[source]), plan, Externals::none()).expect("a run");
        run.execute(&RunOptions::sequential()).expect("the run executes");
        let out = run.table(text::TEXT_OUTPUT).expect("declared").map(|o| o.text.clone()).unwrap_or_default();
        (out, common::diagnostics(&run), then())
    })
    .expect("the worker thread starts")
}

// --- one extension compiled in ------------------------------------------------------------------

#[test]
fn the_stub_s_stage_reads_its_option_calls_the_host_service_and_pushes_items() {
    let probe = Arc::new(Probe::default());
    let loader = loader(&probe, source(&["stub"]));
    let factory = common::factory_of(&loader, "stub");
    let registry = registry(&loader, &["stub"]);
    let request = PlanRequest::new().demand(TALLY).render_options(tagged(&factory, "blue"));
    let run = run(&registry, request, &["One two three.", "Four five."], &RunOptions::new());
    assert!(common::diagnostics(&run).is_empty(), "{:?}", common::diagnostics(&run));
    assert_eq!(
        sorted_items(&run, TALLY),
        [
            json!({ "tree": "tree#0", "words": 3, "tag": "blue", "probe": { "twice": 6 } }),
            json!({ "tree": "tree#1", "words": 2, "tag": "blue", "probe": { "twice": 4 } }),
            // The trees of the table of contents and of the two lists, which every document
            // has, hold no words.
            json!({ "tree": "tree#2", "words": 0, "tag": "blue", "probe": { "twice": 0 } }),
            json!({ "tree": "tree#3", "words": 0, "tag": "blue", "probe": { "twice": 0 } }),
            json!({ "tree": "tree#4", "words": 0, "tag": "blue", "probe": { "twice": 0 } }),
        ]
    );
    let call = |tree: &str, words: u64| {
        json!({ "extension": "stub", "package": "_", "method": "tally", "args": { "tree": tree, "words": words, "tag": "blue" } })
    };
    let calls = [call("tree#0", 3), call("tree#1", 2), call("tree#2", 0), call("tree#3", 0), call("tree#4", 0)];
    assert_eq!(probe.calls(), calls);
}

/// The rules of `math-passthrough` the stub registers through the guest client under
/// its own names, each with the library's element, declaration and description, and
/// the mark the stub gives.
#[test]
fn the_stub_registers_math_passthrough_s_rules_under_its_own_names() {
    let registry = registry(&loader(&Arc::new(Probe::default()), source(&["stub"])), &["stub"]);
    let rule = |name: &str| registry.rules().iter().find(|entry| entry.rule.name.as_str() == name).expect("registered");
    for (ours, library) in [
        (stub::MATH_RULE, flm_core::math_passthrough::MATH_RULE),
        (stub::ENVIRONMENT_RULE, flm_core::math_passthrough::ENVIRONMENT_RULE),
    ] {
        let (ours, library) = (rule(ours), rule(library));
        assert_eq!(ours.owner.as_str(), "stub");
        assert_eq!(ours.rule.default, DefaultMark::Never);
        assert_eq!((&ours.rule.element, &ours.rule.docs), (&library.rule.element, &library.rule.docs));
        assert_eq!(format!("{:?}", ours.rule.decl), format!("{:?}", library.rule.decl));
    }
}

#[test]
fn the_stub_s_option_left_unset_reads_as_the_stage_s_default() {
    let probe = Arc::new(Probe::default());
    let loader = loader(&probe, source(&["stub"]));
    let registry = registry(&loader, &["stub"]);
    let run = run(&registry, PlanRequest::new().demand(TALLY), &["Just one tree here."], &RunOptions::new());
    assert!(common::diagnostics(&run).is_empty(), "{:?}", common::diagnostics(&run));
    // The trees of the table of contents and of the two lists, which every document has,
    // hold no words.
    assert_eq!(
        sorted_items(&run, TALLY),
        [
            json!({ "tree": "tree#0", "words": 4, "tag": "untagged", "probe": { "twice": 8 } }),
            json!({ "tree": "tree#1", "words": 0, "tag": "untagged", "probe": { "twice": 0 } }),
            json!({ "tree": "tree#2", "words": 0, "tag": "untagged", "probe": { "twice": 0 } }),
            json!({ "tree": "tree#3", "words": 0, "tag": "untagged", "probe": { "twice": 0 } }),
        ]
    );
}

#[test]
fn a_stem_the_engine_does_not_hold_is_refused() {
    let probe = Arc::new(Probe::default());
    let loader = loader(&probe, source(&["absent"]));
    assert_eq!(common::load_problems(&loader, "absent").len(), 1);
}

/// The engine finds an extension by its stem; the identity is the source's, as for every
/// engine.
#[test]
fn the_engine_finds_the_extension_by_its_stem_under_the_source_s_identity() {
    let probe = Arc::new(Probe::default());
    let manifest = json!({ "extension": { "engine": "native" } });
    let source = MemorySource::new().with("stub", "compiled-in:stub", manifest, MemoryFiles::new());
    let loader = loader(&probe, source);
    let factory = common::factory_of(&loader, "stub");
    assert_eq!(factory.name().as_str(), "compiled-in:stub#_");
    let registry = registry_with([factory.build(&PackageSettings::new()).expect("the package builds")]);
    let run = run(&registry, PlanRequest::new().demand(TALLY), &["Two words."], &RunOptions::new());
    assert!(common::diagnostics(&run).is_empty(), "{:?}", common::diagnostics(&run));
    // The author's tree, and the trees of the table of contents and of the two lists, which
    // every document has.
    assert_eq!(sorted_items(&run, TALLY).len(), 4);
}

/// The engine's part of the digest is the engine's name, the version of `flm-ext`, and the
/// extension crate's name and version (here the stub's code under another crate's name and
/// version: an extension included in this test program reports the crate `flm-ext`).
#[test]
fn the_engine_s_digest_input_is_its_name_and_the_versions_of_flm_ext_and_of_the_crate() {
    let digest = |compiled: &'static CompiledExtension| {
        let engine = NativeEngine::new([NamedExtension { stem: "stub", compiled }]);
        let identity = ExtensionIdentity { identity: "stub".to_string(), stem: "stub".to_string(), name: "stub".to_string() };
        let manifest = Manifest::read("stub", &json!({ "extension": { "engine": "native" } })).expect("the manifest reads");
        let Ok(loaded) = engine.load(&identity, &manifest, Box::new(MemoryFiles::new())) else { panic!("the extension loads") };
        loaded.runtime.digest_input()
    };
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(digest(&stub::FLM_EXTENSION), format!("flm-ext native {version}\0flm-ext\0{version}\0").into_bytes());
    let other: &'static CompiledExtension =
        Box::leak(Box::new(CompiledExtension::new(stub::FLM_EXTENSION.define(), "other-crate", "9.9.9")));
    assert_eq!(digest(other), format!("flm-ext native {version}\0other-crate\09.9.9\0").into_bytes());
}

/// Two `use` entries reaching one native extension load it once: one instance is created
/// on the loading thread (its `define` runs once), and the registry build there uses it.
#[test]
fn two_use_entries_of_one_native_extension_load_it_once() {
    let before = second::defines_on_this_thread();
    let probe = Arc::new(Probe::default());
    let loader = loader(&probe, source(&["second"]));
    let first = common::factory_of(&loader, "second");
    let again = common::factory_of(&loader, "second#_");
    assert_eq!(first.name(), again.name());
    let registry = registry_with([again.build(&PackageSettings::new()).expect("the package builds")]);
    assert!(registry.build_diagnostics().is_empty());
    assert_eq!(second::defines_on_this_thread(), before + 1);
}

// --- two extensions compiled in ------------------------------------------------------------------

/// The texts of eight trees, of 1 to 8 words.
fn eight_trees() -> Vec<String> {
    (1..=8).map(|words| vec!["word"; words].join(" ")).collect()
}

/// What the two stages write for [`eight_trees`]: the stub's tally and the second's count,
/// also for the trees of the table of contents and of the two lists, `tree#8` to `tree#10`,
/// which every document has and which hold no words. Both are in the order of
/// [`sorted_items`].
fn expected_for_eight_trees() -> (Vec<Value>, Vec<Value>) {
    let tally = (1..=8_u64)
        .map(|words| json!({ "tree": format!("tree#{}", words - 1), "words": words, "tag": "untagged", "probe": { "twice": words * 2 } }))
        .chain((8..=10).map(|tree| json!({ "tree": format!("tree#{tree}"), "words": 0, "tag": "untagged", "probe": { "twice": 0 } })))
        .collect();
    let count = (1..=8_u64)
        .map(|words| json!({ "tree": format!("tree#{}", words - 1), "characters": words * 5 - 1 }))
        .chain((8..=10).map(|tree| json!({ "tree": format!("tree#{tree}"), "characters": 0 })))
        .collect();
    (sorted_by_tree(tally), sorted_by_tree(count))
}

/// Both extensions in one registry, their per-tree stages run on several threads. The loader
/// loads both before the registry build, so on the loading thread the stub's `register` runs
/// after the second's `define`: with one state shared by the two, it would find the second's
/// packages and fail.
#[test]
fn two_extensions_keep_their_own_state_on_several_threads() {
    let probe = Arc::new(Probe::default());
    let loader = loader(&probe, source(&["stub", "second"]));
    let registry = registry(&loader, &["stub", "second"]);
    let texts = eight_trees();
    let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
    let expected = expected_for_eight_trees();
    let tables = |run: &Run| {
        assert!(common::diagnostics(run).is_empty(), "{:?}", common::diagnostics(run));
        (sorted_items(run, TALLY), sorted_items(run, second::COUNT))
    };
    let request = || PlanRequest::new().demand(TALLY).demand(second::COUNT);
    // One run, its per-tree stages on the runner's pool under `flm-core/parallel`.
    assert_eq!(tables(&run(&registry, request(), &texts, &RunOptions::new())), expected);
    // Four runs at once, each on a thread of its own.
    std::thread::scope(|scope| {
        let runs: Vec<_> = (0..4).map(|_| scope.spawn(|| tables(&run(&registry, request(), &texts, &RunOptions::new())))).collect();
        for handle in runs {
            assert_eq!(handle.join().expect("the run's thread ends"), expected);
        }
    });
}

#[test]
fn a_rule_of_one_extension_lowers_an_element_of_the_other_in_a_nested_entry() {
    let probe = Arc::new(Probe::default());
    let loader = loader(&probe, source(&["stub", "second"]));
    let registry = registry(&loader, &["stub", "second"]);
    // The stub's rule lowers the second's element, whose rule lowers the stub's again.
    let (text, diagnostics, ()) =
        text_on_one_thread(&registry, "\\stubbox{a \\secondmark{b \\stubbox{c} d} e} f", || ());
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(text, "<a [second:b <c> d] e> f\n");
}

/// The kind of the refusal of the second's request (the media type of `pdf`) sent while no
/// call of the second runs.
const SECOND_REFUSED: &str = "handler";

/// The kind of the answer to a request of the guest client that no host answers.
const UNANSWERED: &str = "unsupported";

/// The second's instance on the worker thread is created inside the stub's request
/// `lower_nodes` (the stub's rule runs first there), so the second's `define` runs while the
/// stub's table is in use. The load of the second is a call with a table of its own: the
/// request that `define` sends is answered on it.
#[test]
fn a_request_of_a_define_run_inside_another_extension_s_request_is_answered() {
    let probe = Arc::new(Probe::default());
    let loader = loader(&probe, source(&["stub", "second"]));
    let registry = registry(&loader, &["stub", "second"]);
    let (text, diagnostics, answers) =
        text_on_one_thread(&registry, "\\stubbox{a \\secondmark{b} c}", second::define_answers_on_this_thread);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(text, "<a [second:b] c>\n");
    // `define` ran inside the stub's request, and its request was answered.
    assert_eq!(answers, [(true, "found Some(\"application/pdf\")".to_string())]);
}

/// The second's rule panics inside the stub's request `lower_nodes`; its instance on the
/// worker thread is discarded there, while the stub's state is the thread's current one and
/// the stub's table is in use. The rule's body sends a request when it is dropped with the
/// instance: the request is the second's, refused as a request sent outside a call of
/// the second, and the stub's table is not touched (the frames' invariant 2).
#[test]
fn a_request_of_a_drop_run_inside_another_extension_s_request_is_refused() {
    let probe = Arc::new(Probe::default());
    let loader = loader(&probe, source(&["stub", "second"]));
    let registry = registry(&loader, &["stub", "second"]);
    let (text, diagnostics, answers) =
        text_on_one_thread(&registry, "\\stubbox{a \\secondpanic{now} c}", second::drop_answers_on_this_thread);
    assert_eq!(common::ids(&diagnostics), ["flm.ext.handler-failed"]);
    assert!(diagnostics[0].ends_with(second::PANIC), "{diagnostics:?}");
    assert!(text.starts_with("<a ") && text.ends_with(" c>\n"), "{text:?}");
    // The rule's body was dropped inside the stub's request, and its request was refused.
    assert_eq!(answers, [(true, SECOND_REFUSED.to_string())]);
}

/// When a thread ends, the engine drops the native instances left on it, while the thread's
/// thread-locals are being destroyed: here the stub's and the second's, which the load keeps
/// on the loading thread for the registry build. The `Drop` of the second's rule body sends a
/// request then, which must reach no destroyed thread-local (the request would panic) and no
/// host: it answers that the guest client has no host to send it to.
#[test]
fn the_instances_left_on_a_thread_are_dropped_when_it_ends() {
    /// The key under which the drops on the loading thread record their answers.
    const KEY: u64 = 1;
    let ended = std::thread::spawn(|| {
        second::record_drops_under(KEY);
        let probe = Arc::new(Probe::default());
        let loader = loader(&probe, source(&["stub", "second"]));
        let registry = registry(&loader, &["stub", "second"]);
        let (text, diagnostics, ()) = text_on_one_thread(&registry, "\\secondmark{x}", || ());
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        text
    })
    .join();
    assert_eq!(ended.expect("the thread ends"), "[second:x]\n");
    let answers = second::drop_answers_under(KEY);
    assert_eq!(answers, [(false, UNANSWERED.to_string())]);
}

/// A request sent from a thread the extension started finds no instance's state there:
/// no host answers it.
#[test]
fn a_request_from_a_thread_the_extension_started_is_not_answered() {
    let probe = Arc::new(Probe::default());
    let loader = loader(&probe, source(&["second"]));
    let registry = registry(&loader, &["second"]);
    let (text, diagnostics, ()) = text_on_one_thread(&registry, "\\secondthread{spawned}", || ());
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(text, "spawned\n");
    assert_eq!(second::thread_answers_for("spawned"), [UNANSWERED]);
}

#[test]
fn a_panic_fails_its_handler_call_and_the_next_call_runs_on_a_fresh_instance() {
    let probe = Arc::new(Probe::default());
    let loader = loader(&probe, source(&["stub", "second"]));
    let registry = registry(&loader, &["stub", "second"]);
    let (text, diagnostics, (defines, dropped)) =
        text_on_one_thread(&registry, "\\secondpanic{now} then \\secondpanic{fine}.", || {
            (second::defines_on_this_thread(), second::drop_answers_on_this_thread())
        });
    assert_eq!(common::ids(&diagnostics), ["flm.ext.handler-failed"]);
    assert!(diagnostics[0].ends_with(second::PANIC), "{diagnostics:?}");
    assert!(text.ends_with(" then fine.\n"), "{text:?}");
    // The panic discarded the thread's instance: `\secondpanic{fine}` ran on a fresh one,
    // which ran `define` again. The discarded instance's rule body sent a request when it was
    // dropped, outside any handler call: refused.
    assert_eq!(defines, 2);
    assert_eq!(dropped, [(false, SECOND_REFUSED.to_string())]);
    // The next document runs.
    let (text, diagnostics, ()) = text_on_one_thread(&registry, "\\secondmark{x}", || ());
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(text, "[second:x]\n");
}

// --- the writer of a formula's TeX through the guest client --------------------------------

/// The parts `parts` of the library as the stub writes them.
fn core_parts(parts: &[core_tex::TexPart<'_>]) -> Value {
    Value::Array(
        parts
            .iter()
            .map(|part| match part {
                core_tex::TexPart::Tex(text) => json!({ "tex": text }),
                core_tex::TexPart::Hole(hole) => {
                    json!({ "hole": { "command": hole.command, "source": hole.node.span_content() } })
                }
            })
            .collect(),
    )
}

/// The items of `stub.tex` the library answers for the trees of `run`, in tree order.
fn library_tex(run: &Run) -> Vec<Value> {
    let mut items = Vec::new();
    for (_, tree) in run.frozen_trees() {
        for node in tree.root().descendants() {
            let element = element_of(&node).name.as_str().to_string();
            if element == flm_core::lang::structural::MATH {
                items.push(json!({ "group": core_parts(&core_tex::group_tex(&node)) }));
            } else if element == ENVIRONMENT {
                let mut lines = Vec::new();
                let mut after_line_end = false;
                for line in core_lines::equation_lines(&node) {
                    let tex = core_tex::line_tex(&line, after_line_end);
                    after_line_end = tex.ends_line();
                    lines.push(json!({ "parts": core_parts(&tex.parts), "trailing": tex.trailing }));
                }
                items.push(json!({ "lines": lines }));
            }
        }
    }
    items
}

/// The items of `stub.tex` the stub's stage pushes for [`FORMULAS`] through `loader`,
/// sorted by their text (the per-tree stages run in any order), and the library's items
/// for the same trees, sorted alike.
fn tex_items(loader: &Arc<ExtensionLoader>) -> (Vec<Value>, Vec<Value>) {
    let registry = registry(loader, &["stub"]);
    let run = run(&registry, PlanRequest::new().demand(TEX), &FORMULAS, &RunOptions::new());
    assert!(common::diagnostics(&run).is_empty(), "{:?}", common::diagnostics(&run));
    let mut items = ext_items(&run, TEX);
    let mut expected = library_tex(&run);
    items.sort_by_key(Value::to_string);
    expected.sort_by_key(Value::to_string);
    (items, expected)
}

#[test]
fn the_stub_s_tex_of_each_formula_through_the_guest_client_is_the_library_s() {
    let probe = Arc::new(Probe::default());
    let (items, expected) = tex_items(&loader(&probe, source(&["stub"])));
    assert_eq!(items, expected);
    let hole = |command: &str, source: &str| json!({ "hole": { "command": command, "source": source } });
    let first = json!({ "group": [{ "tex": "x + " }, hole("text", "\\text{if }"), { "tex": " y" }] });
    let comment = json!({ "group": [{ "tex": "\\alpha b" }] });
    let nested = json!({ "group": [{ "tex": "{" }, hole("mbox", "\\mbox{all}"), { "tex": " z}" }] });
    for item in [&first, &comment, &nested] {
        assert!(items.contains(item), "{item} in {items:?}");
    }
    let lines = items.iter().find(|item| item.get("lines").is_some()).expect("the environment");
    assert_eq!(lines["lines"].as_array().map(Vec::len), Some(3), "{lines}");
    assert_eq!(lines["lines"][0]["parts"][1], hole("textbf", "\\textbf{b}"), "{lines}");
}

// --- the stub's assembly stage, placing command and piece --------------------------------------

/// The text of the stub's piece `stub.endnotes`.
const ENDNOTES_TEXT: &str = "Notes of the extension.";

/// The title of the heading of the stub's piece `stub.endnotes`.
const ENDNOTES_HEADING: &str = "Placed notes";

/// The line under the heading of the stub's piece in the text output.
const ENDNOTES_UNDERLINE: &str = "============";

/// The registry of the standard package and the stub's package `assembly`, loaded by `loader`.
fn notes_registry(loader: &Arc<ExtensionLoader>) -> Arc<FlmRegistry> {
    let package = common::factory_of(loader, "stub#assembly").build(&PackageSettings::new()).expect("the package builds");
    registry_with([package])
}

/// The lines of the text output of `source` that hold text, and the diagnostics, through the
/// registry of the standard package and the stub's package `assembly`, loaded by `loader`.
fn notes_lines(loader: &Arc<ExtensionLoader>, source: &str) -> (Vec<String>, Vec<String>) {
    let (text, diagnostics) = common::text_of(&notes_registry(loader), source);
    (text.lines().filter(|line| !line.is_empty()).map(str::to_string).collect(), diagnostics)
}

/// The stage adds a tree parsed from a text before the author's trees.
fn check_a_tree_added_before(loader: &Arc<ExtensionLoader>) {
    let (lines, diagnostics) = notes_lines(loader, "The author writes.");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(lines, ["Added before the document.", "The author writes.", ENDNOTES_HEADING, ENDNOTES_UNDERLINE, ENDNOTES_TEXT]);
}

/// The stage places a tree at a use of `\placenote` that gives no argument.
fn check_a_tree_placed_at_a_use(loader: &Arc<ExtensionLoader>) {
    let (lines, diagnostics) = notes_lines(loader, "First.\n\n\\placenote\n\nSecond.");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(lines, ["Added before the document.", "First.", "Note: none.", "Second.", ENDNOTES_HEADING, ENDNOTES_UNDERLINE, ENDNOTES_TEXT]);
}

/// The record of a use gives the plain text of its argument.
fn check_the_text_of_the_argument(loader: &Arc<ExtensionLoader>) {
    let (lines, diagnostics) = notes_lines(loader, "\\placenote[the \\emph{first} one]");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(lines, ["Added before the document.", "Note: the first one.", ENDNOTES_HEADING, ENDNOTES_UNDERLINE, ENDNOTES_TEXT]);
}

/// A handler that fails is an Error of the document, and the stage adds no tree.
fn check_a_failing_handler(loader: &Arc<ExtensionLoader>) {
    let (lines, diagnostics) = notes_lines(loader, "First.\n\n\\placenote[one]\n\n\\placenote[fail]");
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert!(diagnostics[0].starts_with("flm.ext.handler-failed: "), "{diagnostics:?}");
    assert_eq!(lines, ["First.", ENDNOTES_HEADING, ENDNOTES_UNDERLINE, ENDNOTES_TEXT]);
}

/// The piece is a region of its own of the page, outside the content.
fn check_the_piece_s_region(loader: &Arc<ExtensionLoader>) {
    let run = common::run(&notes_registry(loader), html::WORKFLOW, "The author writes.");
    assert!(common::identifiers(&run).iter().all(|id| id == common::UNCHECKED_OUTPUT), "{:?}", common::diagnostics(&run));
    let regions = run.table(html::REGIONS).expect("the table is declared").expect("the table is written");
    let piece = regions.get("stub.endnotes").expect("the region of the piece").text();
    assert!(piece.contains(ENDNOTES_TEXT), "{piece}");
    let content = regions.get(CONTENT).expect("the content").text();
    assert!(content.contains("The author writes.") && !content.contains(ENDNOTES_TEXT), "{content}");
}

/// A use of `\showendnotes` places the piece in the content, where the command stands.
fn check_the_piece_placed_at_the_command(loader: &Arc<ExtensionLoader>) {
    let (lines, diagnostics) = notes_lines(loader, "First.\n\n\\showendnotes\n\nSecond.");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(lines, ["Added before the document.", "First.", ENDNOTES_HEADING, ENDNOTES_UNDERLINE, ENDNOTES_TEXT, "Second."]);
}

/// A later use of `\showendnotes`, which shows the piece again, is an Error.
fn check_the_piece_shown_twice(loader: &Arc<ExtensionLoader>) {
    let run = common::run(&notes_registry(loader), text::WORKFLOW, "\\showendnotes\n\nBetween.\n\n\\showendnotes");
    assert_eq!(common::identifiers(&run), ["flm.pieces.shown-twice"]);
    let data = common::data_json(&run, "flm.pieces.shown-twice");
    assert_eq!((&data[0]["command"], &data[0]["piece"]), (&json!("showendnotes"), &json!("stub.endnotes")));
}

/// A use of `\showendnotes` places the piece's heading at that place in the table of
/// contents, and a reference to the heading's label resolves.
fn check_the_piece_s_heading_in_the_table_of_contents(loader: &Arc<ExtensionLoader>) {
    let source = "\\section{Alpha}\n\nFirst.\n\n\\showendnotes\n\n\\section{Beta}\n\nSecond, see \\ref{sec:placed-notes}.";
    let (text, diagnostics) = common::text_with_toc(&notes_registry(loader), source);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let (toc, content) = text.split_at(text.find("Added before the document.").expect("the content"));
    let at = |text: &str, needle: &str| text.find(needle).unwrap_or_else(|| panic!("{needle} in {text}"));
    assert!(at(toc, "Alpha") < at(toc, ENDNOTES_HEADING) && at(toc, ENDNOTES_HEADING) < at(toc, "Beta"), "{toc}");
    assert!(at(content, "First.") < at(content, ENDNOTES_HEADING) && at(content, ENDNOTES_TEXT) < at(content, "Beta"), "{content}");
}

/// The rule of `stub.aside`, an element that no document writes, writes the node's
/// argument where the node stands.
fn check_the_unwritten_element_s_rule(loader: &Arc<ExtensionLoader>) {
    let (html, diagnostics) = common::html_of(&notes_registry(loader), "The author writes.");
    assert!(diagnostics.iter().all(|line| line.starts_with(common::UNCHECKED_OUTPUT)), "{diagnostics:?}");
    assert!(html.contains("<div class=\"flm-pres-block stub-aside\">Added before the document.</div>"), "{html}");
}

/// The loader of the stub compiled in.
fn native_stub() -> Arc<ExtensionLoader> {
    loader(&Arc::new(Probe::default()), source(&["stub"]))
}

#[test]
fn the_stub_s_assembly_stage_adds_a_tree_before_the_content() {
    check_a_tree_added_before(&native_stub());
}

#[test]
fn the_stub_s_assembly_stage_places_a_tree_at_a_use_of_its_command() {
    check_a_tree_placed_at_a_use(&native_stub());
}

#[test]
fn the_record_of_a_use_of_the_stub_s_command_gives_the_text_of_its_argument() {
    check_the_text_of_the_argument(&native_stub());
}

#[test]
fn a_failing_handler_of_the_stub_s_assembly_stage_adds_no_tree() {
    check_a_failing_handler(&native_stub());
}

#[test]
fn the_stub_s_piece_is_a_region_of_its_own() {
    check_the_piece_s_region(&native_stub());
}

#[test]
fn the_stub_s_command_places_its_piece_where_it_stands() {
    check_the_piece_placed_at_the_command(&native_stub());
}

#[test]
fn a_second_use_of_the_stub_s_command_is_an_error() {
    check_the_piece_shown_twice(&native_stub());
}

#[test]
fn the_stub_s_command_places_its_piece_s_heading_at_its_place_in_the_table_of_contents() {
    check_the_piece_s_heading_in_the_table_of_contents(&native_stub());
}

#[test]
fn the_rule_of_the_stub_s_unwritten_element_writes_its_argument_where_the_node_stands() {
    check_the_unwritten_element_s_rule(&native_stub());
}

// --- the stub's rule for the identities of labels -------------------------------------------------

/// The check of `common::label_rules` on the package `labels` of the stub loaded by `loader`.
fn check_the_labels_of_each_source(loader: &Arc<ExtensionLoader>) {
    let package = common::factory_of(loader, "stub#labels").build(&PackageSettings::new()).expect("the package builds");
    common::label_rules::a_label_of_a_local_type_belongs_to_its_source(package, "stub");
}

#[test]
fn the_stub_s_rule_makes_a_label_of_a_local_type_belong_to_its_source() {
    check_the_labels_of_each_source(&native_stub());
}

// --- the same stub, built for WebAssembly ------------------------------------------------------

/// The loader of the stub built for `wasm32-unknown-unknown` (once, `FLM_TESTS_WASM_GUEST=1`)
/// and loaded by the engine `wasm`, with the host service `probe` given; `None` when the gated
/// tests cannot run here.
#[cfg(feature = "wasm")]
fn wasm_stub(probe: &Arc<Probe>) -> Option<Arc<ExtensionLoader>> {
    use std::path::Path;

    use flm_ext::wasm::{WasmHost, WasmSettings};

    let flm_ext = Path::new(env!("CARGO_MANIFEST_DIR"));
    let bytes = common::guest::module_in(flm_ext, &flm_ext.join("tests/native/stub"), "stub")?;
    let files = MemoryFiles::new().with_bytes("stub.wasm", &bytes);
    let wasm_source = MemorySource::new().with("stub", "stub", common::wasm_manifest("./stub.wasm"), files);
    Some(Arc::new(
        ExtensionLoader::new(vec![Arc::new(wasm_source)])
            .with_wasm(WasmHost::new(WasmSettings::default()))
            .with_host_service(Arc::clone(probe) as Arc<dyn HostService>),
    ))
}

/// The stub built for `wasm32-unknown-unknown` (once, `FLM_TESTS_WASM_GUEST=1`) and loaded by
/// the engine `wasm` gives the items and the service calls of the native run, and the items
/// of the formulas' TeX.
#[cfg(feature = "wasm")]
#[test]
fn the_stub_built_for_webassembly_gives_the_items_of_the_native_run() {
    let wasm_probe = Arc::new(Probe::default());
    let Some(wasm_loader) = wasm_stub(&wasm_probe) else { return };
    let texts = ["One two three.", "Four five.", "Six."];
    let items_and_calls = |loader: &Arc<ExtensionLoader>, probe: &Probe| {
        let factory = common::factory_of(loader, "stub");
        let registry = registry(loader, &["stub"]);
        let request = PlanRequest::new().demand(TALLY).render_options(tagged(&factory, "green"));
        let run = run(&registry, request, &texts, &RunOptions::new());
        assert!(common::diagnostics(&run).is_empty(), "{:?}", common::diagnostics(&run));
        (sorted_items(&run, TALLY), probe.calls())
    };
    let native_probe = Arc::new(Probe::default());
    let native = items_and_calls(&loader(&native_probe, source(&["stub"])), &native_probe);
    let wasm = items_and_calls(&wasm_loader, &wasm_probe);
    // The three trees, and the trees of the table of contents and of the two lists, which
    // every document has.
    assert_eq!(native.0.len(), 6);
    assert_eq!(native, wasm);
    // The writer of a formula's TeX, its parts and holes across the binding.
    let (native_tex, expected) = tex_items(&loader(&Arc::new(Probe::default()), source(&["stub"])));
    let (wasm_tex, _) = tex_items(&wasm_loader);
    assert_eq!(native_tex, expected);
    assert_eq!(wasm_tex, native_tex);
}

#[cfg(feature = "wasm")]
#[test]
fn the_stub_s_assembly_stage_built_for_webassembly_adds_a_tree_before_the_content() {
    let Some(loader) = wasm_stub(&Arc::new(Probe::default())) else { return };
    check_a_tree_added_before(&loader);
}

#[cfg(feature = "wasm")]
#[test]
fn the_stub_s_assembly_stage_built_for_webassembly_places_a_tree_at_a_use_of_its_command() {
    let Some(loader) = wasm_stub(&Arc::new(Probe::default())) else { return };
    check_a_tree_placed_at_a_use(&loader);
}

#[cfg(feature = "wasm")]
#[test]
fn the_record_of_a_use_of_the_stub_s_command_built_for_webassembly_gives_the_text_of_its_argument() {
    let Some(loader) = wasm_stub(&Arc::new(Probe::default())) else { return };
    check_the_text_of_the_argument(&loader);
}

#[cfg(feature = "wasm")]
#[test]
fn a_failing_handler_of_the_stub_s_assembly_stage_built_for_webassembly_adds_no_tree() {
    let Some(loader) = wasm_stub(&Arc::new(Probe::default())) else { return };
    check_a_failing_handler(&loader);
}

#[cfg(feature = "wasm")]
#[test]
fn the_stub_s_piece_built_for_webassembly_is_a_region_of_its_own() {
    let Some(loader) = wasm_stub(&Arc::new(Probe::default())) else { return };
    check_the_piece_s_region(&loader);
}

#[cfg(feature = "wasm")]
#[test]
fn the_stub_s_command_built_for_webassembly_places_its_piece_where_it_stands() {
    let Some(loader) = wasm_stub(&Arc::new(Probe::default())) else { return };
    check_the_piece_placed_at_the_command(&loader);
}

#[cfg(feature = "wasm")]
#[test]
fn a_second_use_of_the_stub_s_command_built_for_webassembly_is_an_error() {
    let Some(loader) = wasm_stub(&Arc::new(Probe::default())) else { return };
    check_the_piece_shown_twice(&loader);
}

#[cfg(feature = "wasm")]
#[test]
fn the_stub_s_command_built_for_webassembly_places_its_piece_s_heading_at_its_place_in_the_table_of_contents() {
    let Some(loader) = wasm_stub(&Arc::new(Probe::default())) else { return };
    check_the_piece_s_heading_in_the_table_of_contents(&loader);
}

#[cfg(feature = "wasm")]
#[test]
fn the_rule_of_the_stub_s_unwritten_element_built_for_webassembly_writes_its_argument_where_the_node_stands() {
    let Some(loader) = wasm_stub(&Arc::new(Probe::default())) else { return };
    check_the_unwritten_element_s_rule(&loader);
}

#[cfg(feature = "wasm")]
#[test]
fn the_stub_s_rule_built_for_webassembly_makes_a_label_of_a_local_type_belong_to_its_source() {
    let Some(loader) = wasm_stub(&Arc::new(Probe::default())) else { return };
    check_the_labels_of_each_source(&loader);
}
