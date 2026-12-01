//! A parse from a root state of the program's own: the scoped packages of the
//! built language ([`BuiltLang::scoped_package`]), and a document assembled
//! from a state that pushes one ([`assemble_with_state`]); the state events
//! ([`FlmEvent`]), as the parse driver resolves them and as the declaration
//! of an argument or of a body asks for them; the events in the registry
//! digest.

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use flm_core::core::registry::{FlmFeature, FlmRegistry};
use flm_core::lang::mint::{ArgDef, BodyDef, ScopedPackageDef};
use flm_core::lang::rewrites::userdefs::Definition;
use flm_core::lang::{
    parse_fragment_with_state, FlmDiagnostics, BuiltLang, FlmOrigin, FlmParsing, FlmSource, IncludedFile, InputError, InputHeading,
    InputResolver, ParseOptions,
};
use flm_core::model::assemble::{assemble, assemble_with_state};
use flm_core::model::doc::{DocContent, Fragment, FragmentLayout};
use flm_core::model::names::Name;
use flm_core::stdlib::features::lists;
use flm_core::stdlib::StdlibConfig;
use flm_core::techy::core::node::NodeTree;
use flm_core::techy::core::specs::ScopeOp;
use flm_core::techy::core::token::{CommentOverrides, TokenRulesOverrides};
use flm_core::techy::core::{ParseDriver, ParsingState, ParsingStateDelta, ParsingStateStack};
use flm_core::techy::latexlike::Mode;

use flm_core::lang::{Flm, FlmEvent};

const UNKNOWN: &str = "core.specs.unresolvable-command";
const UNKNOWN_ENVIRONMENT: &str = "latexlike.environments.unknown-environment";

fn std() -> Arc<FlmRegistry> {
    common::stdlib::registry(StdlibConfig::new())
}

/// The state of `lang` with the scoped package of the list items pushed on top
/// of the standard stack: `\item` resolves at the root.
fn items_at_root(lang: &BuiltLang) -> Arc<ParsingState<Flm>> {
    let package = lang.scoped_package(lists::PACKAGE).expect("the lists feature declares the package of the items");
    lang.derive_state(&ParsingStateDelta::new().push_provider(package)).expect("a push applies outside a parse")
}

/// The number of commands reported as unknown in every tree of `content`.
fn unknown(content: &DocContent) -> usize {
    content.trees().map(|(_, fragment)| fragment.diags().with_identifier(UNKNOWN).count()).sum()
}

// --- the accessors -----------------------------------------------------------------------

#[test]
fn a_scoped_package_is_found_by_its_name_and_a_feature_or_an_undeclared_name_is_not() {
    let registry = std();
    let lang = registry.lang();
    let package = lang.scoped_package(lists::PACKAGE).expect("the lists feature declares the package of the items");
    assert_eq!(package.name(), lists::PACKAGE);
    // The feature `lists` has a package of its own name, which is not a scoped package.
    assert!(lang.providers().iter().any(|provider| provider.name() == lists::FEATURE));
    assert!(lang.scoped_package(lists::FEATURE).is_none());
    assert!(lang.scoped_package("no.such.package").is_none());
}

// --- included files ----------------------------------------------------------------------

/// Files held in memory, each answered by its name.
#[derive(Default)]
struct Memory {
    files: BTreeMap<String, IncludedFile>,
}

impl Memory {
    fn with(mut self, file: IncludedFile) -> Memory {
        self.files.insert(file.name.clone(), file);
        self
    }
}

impl InputResolver for Memory {
    fn resolve(&self, reference: &str, _including: Option<&str>, _parsing: &FlmParsing) -> Result<IncludedFile, InputError> {
        self.files.get(reference).cloned().ok_or_else(|| InputError::new(format!("there is no file `{reference}`")))
    }
}

/// A content input `part.flm` and a heading input `chapter.flm`, each writing
/// `\item` at its top level.
fn files() -> Arc<dyn InputResolver> {
    let heading = InputHeading {
        command: String::from("section"),
        title: String::from("Chapter"),
        title_at: None,
        label: None,
        numbered: true,
    };
    Arc::new(
        Memory::default()
            .with(IncludedFile {
                name: String::from("part.flm"),
                text: String::from("\\item part"),
                first_line: 1,
                ..IncludedFile::default()
            })
            .with(IncludedFile {
                name: String::from("chapter.flm"),
                text: String::from("\\item chapter"),
                first_line: 1,
                heading: Some(heading),
                ..IncludedFile::default()
            }),
    )
}

const MAIN: &str = "\\item main\n\n\\input{part.flm}\n\n\\input{chapter.flm}";

#[test]
fn included_files_written_at_the_root_are_parsed_under_the_root_state() {
    let registry = std();
    let lang = registry.lang();
    let options = ParseOptions { input_resolver: Some(files()), ..ParseOptions::default() };
    let source = || Arc::new(FlmSource::new(MAIN).with_origin(FlmOrigin::new("main.flm")));

    // From the initial state, `\item` is unknown in the primary file and in each included file.
    let standard = assemble(lang, source(), FragmentLayout::default(), &options).expect("the input is shallow enough to parse");
    assert_eq!(standard.len(), 2, "the primary file's tree and the heading input's");
    assert_eq!(unknown(&standard), 3);

    // From the root state, it resolves in all three.
    let rooted = assemble_with_state(lang, source(), FragmentLayout::default(), &options, items_at_root(lang))
        .expect("the input is shallow enough to parse");
    assert_eq!(rooted.len(), 2, "the primary file's tree and the heading input's");
    assert_eq!(unknown(&rooted), 0);
}

// --- the resolution of the events by the driver ------------------------------------------

/// A root state of a program's own: the base scope alone, comments
/// disabled by a rule override, in math mode.
fn root_state(lang: &BuiltLang, from: &ParsingState<Flm>) -> Arc<ParsingState<Flm>> {
    let delta = ParsingStateDelta::new()
        .rules(TokenRulesOverrides {
            comments: CommentOverrides::disable(),
            ..TokenRulesOverrides::default()
        })
        .mode(Mode::Math)
        .scope_op(ScopeOp::ReplaceStack(lang.base_scope().to_vec()));
    Arc::new(from.derived(&delta).expect("the root state derives"))
}

/// Resolves `event` with the driver of `lang` at the current state
/// `current`, and derives the state that the answer gives.
fn resolved(lang: &BuiltLang, event: FlmEvent, current: &Arc<ParsingState<Flm>>) -> ParsingState<Flm> {
    let stack = ParsingStateStack::from_states(vec![Arc::clone(current)]);
    let delta = lang
        .driver()
        .resolve_state_event(&event, &stack)
        .expect("the driver never fails")
        .expect("the driver resolves every event of FLM");
    assert!(delta.events.is_empty());
    current.derived(&delta).expect("the answer derives")
}

/// The names of the providers of the scope stack of `state`, outermost first.
fn names(state: &ParsingState<Flm>) -> Vec<String> {
    state.scopes().provider_names().map(String::from).collect()
}

#[test]
fn the_standard_scope_replaces_the_scope_stack_and_keeps_the_rest() {
    let registry = std();
    let lang = registry.lang();
    let standard = lang.initial_state();
    let root = root_state(lang, standard);
    assert_ne!(names(&root), names(standard));

    let state = resolved(lang, FlmEvent::StandardScope, &root);
    assert_eq!(names(&state), names(standard));
    assert_eq!(state.rules(), root.rules());
    assert_eq!(state.mode(), Mode::Math);
}

#[test]
fn the_standard_state_restores_the_standard_state() {
    let registry = std();
    let lang = registry.lang();
    let standard = lang.initial_state();
    let root = root_state(lang, standard);
    assert_ne!(root.rules(), standard.rules());

    let state = resolved(lang, FlmEvent::StandardState, &root);
    assert_eq!(names(&state), names(standard));
    assert_eq!(state.rules(), standard.rules());
    assert_eq!(state.mode(), standard.mode());
    assert_eq!(state.ext().parsing, standard.ext().parsing);
    assert!(Arc::ptr_eq(&state.ext().structural, &standard.ext().structural));
}

#[test]
fn the_standard_state_keeps_the_parsing_settings_of_the_file_being_read() {
    let registry = std();
    let lang = registry.lang();
    let standard = lang.initial_state();
    // A file with settings of its own, read as `\input` reads it.
    let parsing = FlmParsing { comment_prefix: String::from("%"), ..FlmParsing::default() };
    let ext = standard.ext().clone().with_parsing(parsing.clone());
    let file = Arc::new(standard.derived(&parsing.state_delta().ext(ext)).unwrap());
    let root = root_state(lang, &file);

    let state = resolved(lang, FlmEvent::StandardState, &root);
    assert_eq!(*state.ext().parsing, parsing);
    assert_eq!(state.rules(), file.rules());
    assert_ne!(state.rules(), standard.rules());
    assert_eq!(names(&state), names(standard));
    assert_eq!(state.mode(), standard.mode());
}

#[test]
fn the_driver_restores_the_standard_state_that_it_carries() {
    let registry = std();
    let lang = registry.lang();
    let standard = root_state(lang, lang.initial_state());
    let driver = lang.driver().clone().with_standard_state(Arc::clone(&standard));
    let current = Arc::clone(lang.initial_state());
    let stack = ParsingStateStack::from_states(vec![Arc::clone(&current)]);
    let delta = driver.resolve_state_event(&FlmEvent::StandardState, &stack).unwrap().unwrap();
    let state = current.derived(&delta).unwrap();
    assert_eq!(names(&state), names(&standard));
    assert_eq!(state.rules(), standard.rules());
    assert_eq!(state.mode(), Mode::Math);
}

// --- events in the declarations of arguments and bodies ----------------------------------

const FIELDS: &str = "fields";

/// A feature of a program's own. At the feature level: `\note{…}`, whose
/// argument declares `StandardState`. In the scoped package `fields`: the
/// environments `field`, whose body declares `StandardState`, and
/// `scopefield`, whose body declares `StandardScope`, and the macro
/// `\fieldnote{…}`, whose argument declares `StandardState`.
fn fields_feature() -> Arc<dyn FlmFeature> {
    common::pipeline::feature("t.fields", |b| {
        b.element(common::macro_with(
            "t.fields",
            "note",
            vec![ArgDef::mandatory("text").event(FlmEvent::StandardState)],
        ))?;
        b.scoped_package(ScopedPackageDef {
            owner: "t.fields".into(),
            name: Name::from(FIELDS),
            elements: vec![
                common::env_def("t.fields", "field", BodyDef::new().event(FlmEvent::StandardState)),
                common::env_def("t.fields", "scopefield", BodyDef::new().event(FlmEvent::StandardScope)),
                common::macro_with(
                    "t.fields",
                    "fieldnote",
                    vec![ArgDef::mandatory("text").event(FlmEvent::StandardState)],
                ),
            ],
            docs: String::new(),
        })
    })
}

/// The standard features, then [`fields_feature`].
fn fields_registry() -> Arc<FlmRegistry> {
    let mut features = common::stdlib::package_features_but(StdlibConfig::new(), "");
    features.push(fields_feature());
    common::pipeline::registry(features)
}

/// The guiding example's root state: the base scope with the scoped package
/// `fields` on top, comments disabled by a rule override.
fn fields_root(lang: &BuiltLang) -> Arc<ParsingState<Flm>> {
    let fields = lang.scoped_package(FIELDS).expect("the feature declares the package `fields`");
    let mut stack = lang.base_scope().to_vec();
    stack.push(fields);
    let delta = ParsingStateDelta::new()
        .rules(TokenRulesOverrides { comments: CommentOverrides::disable(), ..TokenRulesOverrides::default() })
        .scope_op(ScopeOp::ReplaceStack(stack));
    lang.derive_state(&delta).expect("the root state derives outside a parse")
}

/// The fragment parsed from `state`, with `options`.
fn parsed_from(lang: &BuiltLang, text: &str, options: &ParseOptions, state: Arc<ParsingState<Flm>>) -> Fragment {
    parse_fragment_with_state(lang, common::source(text), FragmentLayout::default(), options, state)
        .expect("the input is shallow enough to parse")
}

/// The text that each macro and each environment reported as unknown spans, in
/// the order reported: a macro's name, an environment's name, without the
/// whitespace that follows.
fn reported(diags: &FlmDiagnostics) -> Vec<String> {
    diags
        .iter()
        .filter(|diagnostic| [UNKNOWN, UNKNOWN_ENVIRONMENT].contains(&diagnostic.identifier()))
        .map(|diagnostic| diagnostic.span().content().trim_end().to_string())
        .collect()
}

/// [`reported`] over every tree of `content`.
fn reported_in(content: &DocContent) -> Vec<String> {
    content.trees().flat_map(|(_, fragment)| reported(fragment.diags())).collect()
}

/// The text of every comment of `tree`, in document order.
fn comments(tree: &NodeTree<Flm>) -> Vec<String> {
    tree.root().descendants().filter(|node| node.is_comment()).map(|node| node.span_content().to_string()).collect()
}

#[test]
fn a_body_that_declares_the_standard_state_holds_standard_content_in_a_restricted_root() {
    let registry = fields_registry();
    let lang = registry.lang();
    let text = "\\emph{a} %%root\n\
                \\begin{field}\\emph{b} %%body\n\\begin{field}x\\end{field}\\end{field}\n\
                \\emph{c} %%after";
    let fragment = parsed_from(lang, text, &ParseOptions::default(), fields_root(lang));
    // At the root, the standard macro is reported and `field` resolves; in the body, the
    // standard macro resolves, a comment is a comment and a nested `field` is reported;
    // after the body, the root state applies again.
    assert_eq!(reported(fragment.diags()), ["\\emph", "field", "\\emph"]);
    assert_eq!(comments(fragment.tree()), ["%%body\n"]);
}

#[test]
fn a_body_that_declares_the_standard_scope_keeps_the_rules_of_the_state_at_the_command() {
    let registry = fields_registry();
    let lang = registry.lang();
    let text = "\\emph{a}\\begin{scopefield}\\emph{b} %%body\n\\begin{field}x\\end{field}\\end{scopefield}\\emph{c}";
    let fragment = parsed_from(lang, text, &ParseOptions::default(), fields_root(lang));
    // The body takes the standard scope: the standard macro resolves and `field` is
    // reported. It keeps the root's rules: comments stay disabled.
    assert_eq!(reported(fragment.diags()), ["\\emph", "field", "\\emph"]);
    assert!(comments(fragment.tree()).is_empty());
}

#[test]
fn an_argument_that_declares_an_event_is_read_as_a_body_is() {
    let registry = fields_registry();
    let lang = registry.lang();
    let text = "\\emph{a}\\fieldnote{\\emph{b} %%arg\n\\fieldnote{x}}\\emph{c} %%after";
    let fragment = parsed_from(lang, text, &ParseOptions::default(), fields_root(lang));
    assert_eq!(reported(fragment.diags()), ["\\emph", "\\fieldnote", "\\emph"]);
    assert_eq!(comments(fragment.tree()), ["%%arg\n"]);
}

#[test]
fn a_content_input_written_in_a_body_is_read_under_the_standard_state() {
    let registry = fields_registry();
    let lang = registry.lang();
    let files: Arc<dyn InputResolver> = Arc::new(Memory::default().with(IncludedFile {
        name: String::from("inner.flm"),
        text: String::from("\\emph{p}\\begin{field}y\\end{field}"),
        first_line: 1,
        ..IncludedFile::default()
    }));
    let options = ParseOptions { input_resolver: Some(files), ..ParseOptions::default() };
    let source = Arc::new(
        FlmSource::new("\\begin{field}\\input{inner.flm}\\end{field}").with_origin(FlmOrigin::new("main.flm")),
    );
    let content = assemble_with_state(lang, source, FragmentLayout::default(), &options, fields_root(lang))
        .expect("the input is shallow enough to parse");
    // The included file follows the standard state of the body around its `\\input`.
    assert_eq!(reported_in(&content), ["field"]);
}

#[test]
fn a_file_with_parsing_settings_of_its_own_keeps_them_inside_a_body_that_declares_the_standard_state() {
    let registry = fields_registry();
    let lang = registry.lang();
    let fields = lang.scoped_package(FIELDS).expect("the feature declares the package `fields`");
    let root = lang.derive_state(&ParsingStateDelta::new().push_provider(fields)).expect("a push applies outside a parse");
    let own = FlmParsing { comment_prefix: String::from(";;"), ..FlmParsing::default() };
    let files: Arc<dyn InputResolver> = Arc::new(Memory::default().with(IncludedFile {
        name: String::from("own.flm"),
        text: String::from("\\begin{field}x ;;inside\n\\end{field}"),
        first_line: 1,
        parsing: Some(own),
        ..IncludedFile::default()
    }));
    let options = ParseOptions { input_resolver: Some(files), ..ParseOptions::default() };
    let source = Arc::new(FlmSource::new("\\input{own.flm} ;;main\n").with_origin(FlmOrigin::new("main.flm")));
    let content = assemble_with_state(lang, source, FragmentLayout::default(), &options, root)
        .expect("the input is shallow enough to parse");
    let comments: Vec<String> = content.trees().flat_map(|(_, fragment)| comments(fragment.tree())).collect();
    assert_eq!(comments, [";;inside\n"], "the file's comment prefix holds in the body, and not in the primary file");
    assert!(reported_in(&content).is_empty());
}

#[test]
fn a_placeholder_in_an_argument_that_declares_the_standard_state_expands_with_the_content_at_the_use() {
    let note = common::macro_with("t", "note", vec![ArgDef::mandatory("text").event(FlmEvent::StandardState)]);
    let setup = common::userdefs::setup(
        vec![Definition::macro_("wrap", vec![ArgDef::mandatory("x")]).text("\\note{#1}")],
        vec![note],
    );
    assert!(setup.build_diagnostics.is_empty(), "{:?}", setup.build_diagnostics);
    let (tree, diagnostics, fragment) = common::userdefs::expanded(&setup, "\\wrap{hello}", 8);
    assert!(diagnostics.is_empty() && fragment.diags().is_empty());
    assert_eq!(common::userdefs::recomposed(&tree), "\\note{hello}");
}

#[test]
fn the_standard_state_of_the_parse_options_is_the_one_a_body_restores() {
    let registry = fields_registry();
    let lang = registry.lang();
    let fields = lang.scoped_package(FIELDS).expect("the feature declares the package `fields`");
    let items = lang.scoped_package(lists::PACKAGE).expect("the lists feature declares the package of the items");
    let state = lang
        .derive_state(&ParsingStateDelta::new().push_provider(fields).push_provider(items))
        .expect("a push applies outside a parse");
    let text = "\\begin{field}\\item x\\end{field}";

    // With the standard state of the language, the body leaves the items behind.
    let fragment = parsed_from(lang, text, &ParseOptions::default(), Arc::clone(&state));
    assert_eq!(reported(fragment.diags()), ["\\item"]);

    // With the state of the parse as its standard state, the body keeps them.
    let options = ParseOptions { standard_state: Some(Arc::clone(&state)), ..ParseOptions::default() };
    let fragment = parsed_from(lang, text, &options, state);
    assert!(reported(fragment.diags()).is_empty());
}

// --- the registry digest -----------------------------------------------------------------

#[test]
fn an_event_of_an_argument_or_a_body_enters_the_registry_digest() {
    fn digest(arg: ArgDef, body: BodyDef) -> String {
        let feature = common::pipeline::feature("t.d", move |b| {
            b.element(common::macro_with("t.d", "x", vec![arg.clone()]))?;
            b.element(common::env_def("t.d", "y", body.clone()))
        });
        common::pipeline::registry(vec![feature]).digest().to_string()
    }
    let plain = digest(ArgDef::mandatory("a"), BodyDef::new());
    assert_eq!(plain, digest(ArgDef::mandatory("a"), BodyDef::new()));
    assert_ne!(plain, digest(ArgDef::mandatory("a").event(FlmEvent::StandardState), BodyDef::new()));
    assert_ne!(plain, digest(ArgDef::mandatory("a"), BodyDef::new().event(FlmEvent::StandardState)));
    assert_ne!(
        digest(ArgDef::mandatory("a").event(FlmEvent::StandardState), BodyDef::new()),
        digest(ArgDef::mandatory("a").event(FlmEvent::StandardScope), BodyDef::new()),
    );
}
