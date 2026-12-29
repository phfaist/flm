//! Movable content (`flm_core::lang::movable`): content shown only away from
//! where it is written. The check `tied_nodes` over parsed content: what it
//! returns, with which reason, and that it looks inside every node it does not
//! return and inside none it returns. The two values that must be movable, the
//! key `alt` of a heading and of a `\caption`: a render reports the Error
//! `flm.movable.tied-to-place` for a node tied to its place, and nothing for
//! movable content. An argument declared movable (`ArgDef::movable`): the
//! block-structure pass reports the same Error for a node tied to its place in
//! its content.

mod common;

use std::sync::Arc;

use flm_core::core::plan::Overrides;
use flm_core::core::registry::{
    BuildError, FeatureBuilder, FeatureInfo, FlmFeature, FlmRegistry, PackageEntry, RegistryBuilder,
    RegistryInputs,
};
use flm_core::lang::mint::{ArgDef, ArgStdKind, KeyValsKey};
use flm_core::lang::movable::{TiedReason, tied_nodes};
use flm_core::lang::rewrites::userdefs::Definition;
use flm_core::stdlib::backends::text;
use flm_core::stdlib::features::floats::{FloatType, FloatsConfig};
use flm_core::stdlib::features::userdefs::UserdefsConfig;
use flm_core::stdlib::{CHECK_WORKFLOW, StdlibConfig, add_features};
use techy::error::Severity;

use common::stdlib::{identifier_and_data, registry, run_workflow};

/// The standard package, its `figure` admitting any content, so that a float
/// of a test holds a paragraph.
fn std() -> Arc<FlmRegistry> {
    let floats = FloatsConfig::new().float_type(FloatType::figure().handlers(["any"]));
    registry(StdlibConfig::new().floats(floats))
}

/// The diagnostics of a run of `document` under the `text` workflow, as
/// `(identifier and data, severity)`.
fn reported(document: &str) -> Vec<(String, Severity)> {
    let run = run_workflow(&std(), text::WORKFLOW, &[document], &Overrides::none());
    run.diagnostics().iter().map(|d| (identifier_and_data(d), d.severity())).collect()
}

#[test]
fn the_check_returns_the_nodes_tied_to_their_place_with_their_reasons_in_document_order() {
    let registry = std();
    let document = "\\footnote{a} \\begin{equation}b\\end{equation} \
                    \\begin{equation}c\\tag{T}\\label{eq:c}\\end{equation} \
                    \\emph{d\\footnote{e}} \\ref{eq:c} \\[f\\] \\begin{equation*}g\\end{equation*} \
                    \\footnote{h\\begin{equation}i\\end{equation}}";
    let fragment = common::parse(registry.lang(), document);
    let tied: Vec<(String, TiedReason)> = tied_nodes(fragment.tree().root().children().iter())
        .iter()
        .map(|tied| (tied.node.span_content().to_string(), tied.reason))
        .collect();
    // `\emph`, `\ref`, `\[…\]` and `equation*` are movable; the footnote
    // inside `\emph` is returned; the equation inside the last footnote is
    // not, since nothing inside a returned node is tested.
    assert_eq!(
        tied,
        [
            (String::from("\\footnote{a}"), TiedReason::Replaced),
            (String::from("\\begin{equation}b\\end{equation}"), TiedReason::Numbered),
            (String::from("\\begin{equation}c\\tag{T}\\label{eq:c}\\end{equation}"), TiedReason::Labeled),
            (String::from("\\footnote{e}"), TiedReason::Replaced),
            (String::from("\\footnote{h\\begin{equation}i\\end{equation}}"), TiedReason::Replaced),
        ]
    );
}

#[test]
fn a_render_reports_a_node_tied_to_its_place_in_alt_of_a_heading_or_a_caption() {
    let heading = r#"flm.movable.tied-to-place {"name":"\\footnote","reason":"replaced","command":"\\section","part":{"kind":"key","key":"alt"}}"#;
    assert_eq!(
        reported("\\section[alt={A note\\footnote{N}}]{A title}\n"),
        [(heading.to_string(), Severity::Error)]
    );
    let caption = r#"flm.movable.tied-to-place {"name":"equation","reason":"numbered","command":"\\caption","part":{"kind":"key","key":"alt"}}"#;
    assert_eq!(
        reported("\\begin{figure}X.\\caption[alt={\\begin{equation}x\\end{equation}}]{Long}\\end{figure}\n"),
        [(caption.to_string(), Severity::Error)]
    );
    // The same keys holding movable content.
    assert_eq!(reported("\\section[alt={A \\emph{short} title}]{A title}\n"), []);
    assert_eq!(
        reported("\\begin{figure}X.\\caption[alt={\\begin{equation*}x\\end{equation*}}]{Long}\\end{figure}\n"),
        []
    );
}

/// A feature of the test declaring `\aside{short}`, whose one argument is
/// declared movable, and `\keyed[alt=…]`, whose key `alt` has a value declared
/// movable.
struct Aside;

impl FlmFeature for Aside {
    fn info(&self) -> FeatureInfo {
        FeatureInfo::new("t.movable", "Commands with movable arguments")
    }

    fn register(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        b.element(common::macro_with("t.movable", "aside", vec![ArgDef::mandatory("short").movable()]))?;
        let alt = KeyValsKey::new("alt").value(ArgDef::new(ArgStdKind::KeyValue).movable());
        let options = ArgStdKind::KeyVals { plain_form: false, keys: vec![alt, KeyValsKey::new("x")], additional_keys: false };
        b.element(common::macro_with("t.movable", "keyed", vec![ArgDef::named("options", options)]))
    }
}

#[test]
fn the_block_structure_pass_reports_a_node_tied_to_its_place_in_an_argument_declared_movable() {
    let definitions = vec![Definition::macro_("tiednote", Vec::new()).text("\\footnote{N}")];
    let mut builder = RegistryBuilder::new();
    let config = StdlibConfig::new().userdefs(UserdefsConfig::new().definitions(definitions));
    builder.use_package(add_features(PackageEntry::new("std"), config));
    builder.feature(Arc::new(Aside));
    let registry = builder.build(&RegistryInputs::new()).expect("the registry builds");
    let reported = |document: &str| -> Vec<(String, Severity)> {
        let run = run_workflow(&registry, CHECK_WORKFLOW, &[document], &Overrides::none());
        run.diagnostics().iter().map(|d| (identifier_and_data(d), d.severity())).collect()
    };
    let footnote = r#"flm.movable.tied-to-place {"name":"\\footnote","reason":"replaced","command":"\\aside","part":{"kind":"argument","name":"short"}}"#;
    assert_eq!(reported("\\aside{A \\emph{short}\\footnote{N} text}\n"), [(footnote.to_string(), Severity::Error)]);
    // The use of a definition is expanded before the pass runs.
    assert_eq!(reported("\\aside{A short\\tiednote}\n"), [(footnote.to_string(), Severity::Error)]);
    assert_eq!(reported("\\aside{A \\emph{short} text \\[x\\]}\n"), []);
    // The value of a key declared movable is checked in the same way.
    let keyed = r#"flm.movable.tied-to-place {"name":"\\footnote","reason":"replaced","command":"\\keyed","part":{"kind":"key","key":"alt"}}"#;
    assert_eq!(reported("\\keyed[alt={A\\footnote{N}}, x]\n"), [(keyed.to_string(), Severity::Error)]);
}
