//! The identities of labels (`flm_core::stdlib::features::refs::identities`)
//! under a rule other than the standard one: a feature whose two stages make
//! the labels of some types local to the source in which they are written, over
//! documents of several sources, and one whose two stages make them local to an
//! enclosing environment.

mod common;

use std::sync::Arc;

use flm_core::core::registry::FlmRegistry;
use flm_core::core::run::{Externals, Run, RunOptions};
use flm_core::dump::diag::expect;
use flm_core::lang::mint::ArgDef;
use flm_core::lang::rewrites::userdefs::Definition;
use flm_core::model::addr::TreeId;
use flm_core::model::aspects::{Label, PointId};
use flm_core::stdlib::StdlibConfig;
use flm_core::stdlib::backends::text;
use flm_core::stdlib::features::refs::{
    self, ANCHORS, DuplicateLabelCondition, EXTERNAL_INDEX, ExternalIndex, ExternalTarget,
    LABELS, LabelIdentity, REF_RESOLUTIONS, Resolution, Unresolved,
};
use flm_core::stdlib::features::userdefs::UserdefsConfig;

use common::label_rules::{self, ByEnvironment, BySource, by_environment, by_source};
use common::pipeline::run_with;
use common::stdlib::{identifiers, plan};

/// An equation labeled `eq:x`, and a reference to it.
const LABELED: &str = "\\begin{equation}a\\label{eq:x}\\end{equation}\n\nSee \\ref{eq:x}.\n";

/// The standard features and the rule by source.
fn registry() -> Arc<FlmRegistry> {
    label_rules::registry(StdlibConfig::new(), Arc::new(BySource))
}

/// Runs the `text` workflow over `sources` under the rule by source.
fn run(registry: &Arc<FlmRegistry>, sources: &[(&str, &str)], externals: Externals) -> Run {
    let doc = label_rules::doc(registry, sources);
    run_with(&doc, &plan(registry, text::WORKFLOW, &by_source()), externals, &RunOptions::sequential())
}

/// The reference point that keeps the label `eq:x` of the source `path`.
fn point_of(run: &Run, path: &str) -> PointId {
    let labels = run.table(LABELS).expect("declared").expect("written");
    labels.by_label[&LabelIdentity::scoped(path, Label::new("eq", "x"))]
}

/// The resolutions of the references of the tree at `index`, in tree order.
fn resolutions(run: &Run, index: u32) -> Vec<&Resolution> {
    let table = run.table(REF_RESOLUTIONS).expect("declared").expect("written");
    let sites = table.sites.iter();
    sites.filter(|(site, _)| site.addr.tree == TreeId::tree(index)).map(|(_, resolution)| resolution).collect()
}

/// Asserts that the one reference of the tree at `index` leads to `point`.
fn assert_resolves_to(run: &Run, index: u32, point: PointId) {
    match resolutions(run, index)[..] {
        [Resolution::Resolved { point: Some(found), .. }] => assert_eq!(*found, point),
        ref other => panic!("tree {index}: {other:?}"),
    }
}

#[test]
fn a_label_of_a_local_type_belongs_to_its_source() {
    let run = run(&registry(), &[("a.flm", LABELED), ("b.flm", LABELED)], Externals::none());
    assert_eq!(identifiers(&run), Vec::<String>::new());
    let (first, second) = (point_of(&run, "a.flm"), point_of(&run, "b.flm"));
    assert_resolves_to(&run, 0, first);
    assert_resolves_to(&run, 1, second);
    let anchors = run.table(ANCHORS).expect("declared").expect("written");
    let (first, second) = (anchors.id(first).expect("an anchor"), anchors.id(second).expect("an anchor"));
    assert_ne!(first, second);
}

#[test]
fn a_duplicate_and_an_unresolved_reference_are_reported_with_the_written_label() {
    let twice = "\\begin{equation}a\\label{eq:x}\\end{equation}\n\n\
                 \\begin{equation}b\\label{eq:x}\\end{equation}\n";
    let sources = [("a.flm", twice), ("b.flm", "A paragraph.\n"), ("c.flm", "See \\ref{eq:x}.\n")];
    let run = run(&registry(), &sources, Externals::none());
    let duplicate = expect(run.diagnostics().iter(), "flm.refs.duplicate-label").once();
    let condition = duplicate.data().downcast_ref::<DuplicateLabelCondition>().expect("typed");
    assert_eq!(condition.label, "eq:x");
    let unresolved = expect(run.diagnostics().iter(), "flm.refs.unresolved").once();
    assert_eq!(unresolved.data().downcast_ref::<Unresolved>().expect("typed").label, "eq:x");
    assert!(matches!(resolutions(&run, 2)[..], [Resolution::Unresolved { .. }]));
}

#[test]
fn a_reference_in_a_template_resolves_in_the_source_of_the_use() {
    let see = Definition::macro_("see", Vec::<ArgDef>::new()).text("See \\ref{eq:x}.");
    let config = StdlibConfig::new().userdefs(UserdefsConfig::new().definitions(vec![see]));
    let registry = label_rules::registry(config, Arc::new(BySource));
    let source = "\\begin{equation}a\\label{eq:x}\\end{equation}\n\n\\see\n";
    let run = run(&registry, &[("a.flm", source), ("b.flm", source)], Externals::none());
    assert_eq!(identifiers(&run), Vec::<String>::new());
    assert_resolves_to(&run, 0, point_of(&run, "a.flm"));
    assert_resolves_to(&run, 1, point_of(&run, "b.flm"));
}

#[test]
fn an_external_target_is_found_by_an_identity_with_a_scope() {
    let registry = registry();
    let display = common::parse(registry.lang(), "Elsewhere");
    let root = display.tree().root();
    let nodes: Vec<_> = root.children().iter().collect();
    let display = refs::value_of(&nodes, &root, registry.lang().guard()).expect("copied");
    let index = ExternalIndex::new().with(
        LabelIdentity::scoped("a.flm", Label::new("eq", "x")),
        ExternalTarget { href: "other.html#x".to_string(), display },
    );
    let externals = Externals::none().install_unstamped(EXTERNAL_INDEX, index);
    let run = run(&registry, &[("a.flm", "See \\ref{eq:x}.\n")], externals);
    assert_eq!(identifiers(&run), Vec::<String>::new());
    assert!(matches!(
        resolutions(&run, 0)[..],
        [Resolution::Resolved { point: None, href, .. }] if href == "other.html#x"
    ));
}

/// The text that the `text` workflow prints for `source` under the rule by
/// enclosing environment, with ordinary spaces, once asserted that the run
/// reports nothing. A reference to an equation shows the equation's number,
/// which tells the equations of one source apart.
fn printed_by_environment(source: &str) -> String {
    let registry = label_rules::registry(StdlibConfig::new(), Arc::new(ByEnvironment));
    let doc = label_rules::doc(&registry, &[("a.flm", source)]);
    let plan = plan(&registry, text::WORKFLOW, &by_environment());
    let run = run_with(&doc, &plan, Externals::none(), &RunOptions::sequential());
    assert_eq!(identifiers(&run), Vec::<String>::new());
    common::lowering::text(&run).replace('\u{a0}', " ")
}

#[test]
fn a_reference_reaches_the_label_of_the_nearest_enclosing_environment() {
    let printed = printed_by_environment(
        "\\begin{remark}\n\\begin{equation}a\\label{eq:x}\\end{equation}\n\n\
         Inside, \\ref{eq:x} and \\ref{eq:y}.\n\\end{remark}\n\n\
         \\begin{equation}b\\label{eq:x}\\end{equation}\n\n\
         \\begin{equation}c\\label{eq:y}\\end{equation}\n\n\
         Outside, \\ref{eq:x}.\n",
    );
    assert!(printed.contains("Inside, Eq. (1) and Eq. (3)."), "{printed}");
    assert!(printed.contains("Outside, Eq. (2)."), "{printed}");
}

#[test]
fn a_reference_in_a_title_shown_again_reaches_the_label_it_reaches_where_it_is_written() {
    // The title is shown again outside the environment, where `eq:x` is the
    // label of the other equation.
    let printed = printed_by_environment(
        "\\begin{remark}\n\\section*{On \\ref{eq:x}}\\label{sec:h}\n\n\
         \\begin{equation}a\\label{eq:x}\\end{equation}\n\\end{remark}\n\n\
         \\begin{equation}b\\label{eq:x}\\end{equation}\n\nSee \\ref{sec:h}.\n",
    );
    assert!(printed.contains("See On Eq. (1)."), "{printed}");
}
