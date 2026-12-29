//! The check of an extension that decides the identities of labels: its two
//! stages, `STEM.identify-labels` and `STEM.identify-targets`, make the labels
//! of the types `eq`, `sec` and `item` local to the source in which they are
//! written. `tests/quickjs_label_rules.rs` runs it on the rule written in
//! JavaScript; `tests/native.rs` on the package `labels` of the stub, compiled
//! into the test program and built for WebAssembly.

use std::sync::Arc;

use flm_core::core::assembly::make_doc;
use flm_core::core::plan::{workflow_request, Overrides, Plan};
use flm_core::core::registry::PackageEntry;
use flm_core::core::run::{Externals, Run, RunOptions};
use flm_core::lang::{parse_fragment, FlmOrigin, FlmSource, ParseOptions};
use flm_core::model::addr::TreeId;
use flm_core::model::aspects::Label;
use flm_core::model::doc::{DocContent, FragmentLayout};
use flm_core::model::options::OptionValues;
use flm_core::stdlib::backends::text;
use flm_core::stdlib::features::refs::{LabelIdentity, Resolution, ANCHORS, LABELS, REF_RESOLUTIONS};

/// An equation labeled `eq:x`, and a reference to it.
const LABELED: &str = "\\begin{equation}a\\label{eq:x}\\end{equation}\n\nSee \\ref{eq:x}.\n";

/// The two sources of the document, each of the text [`LABELED`].
const SOURCES: [&str; 2] = ["a.flm", "b.flm"];

/// The run of the workflow `text` over the document of [`SOURCES`], under the
/// rule of `package`, a package of the extension `stem`.
fn run(package: PackageEntry, stem: &str) -> Run {
    let registry = super::registry_with([package]);
    let mut content = DocContent::new();
    for path in SOURCES {
        let source = Arc::new(FlmSource::new(LABELED).with_origin(FlmOrigin::new(path)));
        let fragment = parse_fragment(registry.lang(), source, FragmentLayout::default(), &ParseOptions::default());
        content.place(Arc::new(fragment.expect("the source parses")));
    }
    let prefer = ["identify-labels", "identify-targets"].map(|stage| format!("{stem}.{stage}").as_str().into());
    let overrides = Overrides { prefer: prefer.to_vec(), ..Overrides::none() };
    let request = workflow_request(&registry, text::WORKFLOW, &overrides).expect("the workflow");
    let plan = Arc::new(Plan::build(&registry, &request).expect("the plan builds"));
    let mut run = Run::new(Arc::new(make_doc(content, OptionValues::new(), &registry)), plan, Externals::none()).expect("a run");
    run.execute(&RunOptions::new()).expect("the run executes");
    run
}

/// Two sources hold the same label, each with a reference to it: no duplicate
/// is reported, each reference resolves to the point of its own source, and the
/// two points have different anchors.
pub fn a_label_of_a_local_type_belongs_to_its_source(package: PackageEntry, stem: &str) {
    let run = run(package, stem);
    assert_eq!(super::identifiers(&run), Vec::<String>::new(), "{:?}", super::diagnostics(&run));
    let labels = run.table(LABELS).expect("declared").expect("written");
    let resolutions = run.table(REF_RESOLUTIONS).expect("declared").expect("written");
    let anchors = run.table(ANCHORS).expect("declared").expect("written");
    let mut found = Vec::new();
    for (tree, path) in (0..).zip(SOURCES) {
        let own = labels.by_label[&LabelIdentity::scoped(path, Label::new("eq", "x"))];
        let sites = resolutions.sites.iter().filter(|(site, _)| site.addr.tree == TreeId::tree(tree));
        match sites.map(|(_, resolution)| resolution).collect::<Vec<_>>()[..] {
            [Resolution::Resolved { point: Some(point), .. }] => assert_eq!(*point, own, "{path}"),
            ref other => panic!("{path}: {other:?}"),
        }
        found.push(anchors.id(own).expect("an anchor"));
    }
    assert_ne!(found[0], found[1]);
}
