//! This module defines the contexts through which a stage reads the data of a
//! run during one call: [`StageCx`] for a stage that runs after the document's
//! trees are frozen, and [`RewriteCx`] for a rewrite stage
//! ([`RewriteStage`](crate::core::stage::RewriteStage)), which runs before. It
//! also provides value catch-up ([`StageCx::resolve_value`]), along with the
//! diagnostic conditions that a run reports about its plan and about
//! synthesized values.
//!
//! The runner creates one context for each call of a stage. The context is
//! valid only during that call.
//!
//! # What a stage reads through its context
//!
//! A [`StageCx`] gives a stage read access to the following data of the run:
//!
//! - the document, the registry and the plan;
//! - the *frozen trees*, which are the document's trees after the rewrite
//!   stages have run and are never changed again ([frozen trees and computed
//!   data](crate::guide::concepts_overview#frozen-trees-and-computed-data);
//!   [`StageCx::tree`], [`StageCx::trees`]);
//! - the run's document order, which is the order of the nodes of the frozen
//!   trees in the document ([`StageCx::walk`], [`StageCx::position`],
//!   [`StageCx::placement_of`]; see [`crate::core::run::order`]);
//! - the tables that you declare as reads in the needs of the stage
//!   ([`Stage::needs`](crate::core::stage::Stage::needs); [`StageCx::get`]);
//! - the values of the option types that you declare in the needs of the
//!   stage ([`StageCx::option`]);
//! - the services of the registry ([`StageCx::service`]);
//! - the address of a node, which is the key of the computed data about the
//!   node ([`StageCx::addr`]);
//! - value catch-up ([`StageCx::resolve_value`]), described below;
//! - the progress sheet of the build, on which the stage reports its slow work
//!   and checks whether the build was cancelled ([`StageCx::progress`]).
//!
//! A stage writes nothing through its context. It writes its results into the
//! [`StageOut`] that it receives together with the context.
//!
//! A [`RewriteCx`] gives a rewrite stage much less: the identifier and the
//! layout of the tree being rewritten, the registry, and the values of the
//! option types that you declare in the needs of the rewrite stage
//! ([`RewriteStage::needs`](crate::core::stage::RewriteStage::needs)). A
//! `RewriteCx` gives no access to the tables, so the type system ensures that
//! a rewrite stage reads no computed data.
//!
//! # Value catch-up
//!
//! A *synthesized value* is a small tree that a stage builds during a run,
//! outside the document's trees, such as the content that a reference displays
//! ([synthesized values](crate::guide::concepts_overview#synthesized-values)).
//! No rewrite stage has run over a synthesized value, and no stage has
//! computed any data about it. Before a stage processes the value as document
//! content, it brings the value up to date with [`StageCx::resolve_value`]
//! (*value catch-up*). This method runs the rewrite stages of the plan over
//! the value, and then runs over it the per-tree stages on which the calling
//! stage depends. It stores the data that these stages compute in a *catch-up
//! store* of its own, and returns this store in a [`CaughtUp`] together with
//! the diagnostics. It does not modify the run's store ([value
//! catch-up](crate::guide::concepts_overview#value-catch-up)).

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

use techy::core::node::{NodeRef, NodeTree};
use techy::error::{Diagnostic, DiagnosticInfo};

use crate::model::addr::{NodeAddr, TreeId};
use crate::model::doc::{Doc, Fragment, FragmentLayout};
use crate::model::names::{CapName, ElementName, StageName};
use crate::model::options::{OptionError, Options, ResolvedOptions};
use serde_json::Value;
use crate::core::plan::Plan;
use crate::core::plan::build::unchecked_output_message;
use crate::core::registry::StageKind;
use crate::core::registry::frozen::{FlmRegistry, StageIdx};
use crate::core::services::Services;
use crate::core::stage::{RewriteError, Scope};
use crate::core::data::store::{
    AccessError, Computed, ComputedView, FoldTarget, StageOut, StoreError, fold_outs,
};
use crate::core::data::table::{SingletonTable, TableKey};
use crate::core::run::order::{DocPosition, RunOrder};
use crate::lang::structural::StructuralElements;
use crate::lang::{Flm, FlmDiagnostic, FlmDiagnostics, FlmSpan};
use crate::progress;

/// The error that is reported when a table contains no entry for a node inside
/// a synthesized value (`flm.run.missing-entry`).
///
/// A [synthesized value](crate::guide::concepts_overview#synthesized-values) is
/// content that a stage generates during the run, such as the content of a
/// piece. A table contains an entry for a node only where the stage that
/// writes it saw the node: in a tree of the document, or in a synthesized
/// value that the code processing it brought up to date through value
/// catch-up ([`StageCx::resolve_value`]). For instance, a reference inside a
/// synthesized value that was not brought up to date has no entry in the
/// table of the resolved references.
///
/// Reported by the lowering rule or the stage that requires the entry. A
/// stage builds the diagnostic with [`StageCx::missing_entry`]. The rule or
/// the stage then writes the node without the missing data, or fails. A rule
/// for which a node inside a synthesized value has no entry by design reports
/// no such error: an item of a list inside a piece has no anchor, and nothing
/// is reported for it; an item of a numbered list there that copies no item
/// of the document has no number, and is reported as
/// [`OutsideDocument`](crate::stdlib::features::numbering::OutsideDocument).
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.run.missing-entry",
    message = "Missing entry in table ‘{table}’ for element ‘{element}’ inside content generated \
               during processing (table written by ‘{producer}’)"
)]
pub struct MissingEntry {
    /// The name of the table that contains no entry for the node.
    pub table: String,
    /// The name of the stage of the plan that writes the table, or `nobody`
    /// when no stage of the plan writes it, as for an external table.
    pub producer: String,
    /// The name of the element of the node.
    pub element: String,
}

/// The error that is reported when a synthesized value is nested too deeply to
/// be processed (`flm.synth.nesting-too-deep`).
///
/// A [synthesized value](crate::guide::concepts_overview#synthesized-values) is
/// content that a stage generates during the run, such as the content that a
/// reference displays. [`StageCx::resolve_value`] runs the rewrite stages of
/// the plan over a synthesized value to bring it up to date (value catch-up).
/// When the recursion guard stops a rewrite stage because the value is nested
/// too deeply ([the recursion guard and worker
/// threads](crate::guide::concepts_overview#the-recursion-guard-and-worker-threads)),
/// `resolve_value` returns [`CatchUpError::NestingTooDeep`], which contains
/// this error.
///
/// `resolve_value` does not report this error itself. It returns the error to
/// the stage that called it, and the stage may report it.
/// [`Lowerer::splice`](crate::core::lowering::Lowerer::splice) reports it, and
/// the lowering rule that called `splice` then fails with
/// [`LowerError::CatchUp`](crate::core::lowering::LowerError::CatchUp).
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.synth.nesting-too-deep",
    message = "{detail} [in dynamically generated content]"
)]
pub struct SynthNestingTooDeep {
    /// The message of the error that the rewrite stage returned. It describes
    /// the limit that was reached.
    pub detail: String,
}

/// The warning that is reported when a stage that the plan request prefers
/// cannot be scheduled (`flm.run.ignored-preference`).
///
/// Several stages may provide one capability, and a plan contains exactly one
/// of them. A plan request may contain a list of preferred stages for such a
/// case. When [`Plan::build`](crate::core::plan::Plan::build) selects a stage
/// for the plan, it rules out every other stage that provides one of the same
/// capabilities. A preferred stage that is ruled out cannot be scheduled
/// ([provider selection](crate::core::plan::selection)).
///
/// A document cannot cause this warning: it is caused by the preferences of
/// the plan request, which you set in the workflow or in the program that
/// builds the plan. [`Plan::build`](crate::core::plan::Plan::build) builds the
/// plan without the preference and records the problem as
/// [`PlanWarning::IgnoredPreference`](crate::core::plan::PlanWarning::IgnoredPreference)
/// in [`Plan::warnings`](crate::core::plan::Plan::warnings).
/// [`Run::step`](crate::core::run::Run::step) reports this warning in the
/// first step of every run of the plan, once for each preferred stage that was
/// ruled out, and the run goes ahead. The warning has no position in the
/// document.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(id = "flm.run.ignored-preference")]
pub struct IgnoredPreference {
    /// The name of the stage that the plan request preferred.
    pub stage: String,
    /// The name of the scheduled stage whose selection ruled out the preferred
    /// stage.
    pub excluded_by: String,
    /// A capability that both stages provide.
    pub over: String,
    /// The name of the workflow the plan request was made from, or `None` for
    /// a request built by hand
    /// ([`PlanRequest::workflow`](crate::core::plan::PlanRequest::workflow)).
    pub workflow: Option<String>,
}

impl fmt::Display for IgnoredPreference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Preferred stage ‘{}’ cannot be scheduled{}: the scheduled stage ‘{}’ also provides \
             the capability ‘{}’ (only one scheduled stage may provide each capability)",
            self.stage,
            in_plan_for(self.workflow.as_deref()),
            self.excluded_by,
            self.over
        )
    }
}

/// Returns the phrase that the messages of the preference warnings use to
/// identify the workflow of the plan: ` in the plan for workflow ‘w’` for a
/// plan request made from the workflow `w`, and an empty string for a plan
/// request built by hand.
fn in_plan_for(workflow: Option<&str>) -> String {
    match workflow {
        Some(workflow) => format!(" in the plan for workflow ‘{workflow}’"),
        None => String::new(),
    }
}

/// The warning that is reported when a lowering rule that the plan request
/// prefers is set aside (`flm.run.preferred-rule-set-aside`).
///
/// A lowering rule may depend on a backend, an element or a table that is
/// defined in another feature. Each of these is declared in the feature of the
/// rule as a *peer declaration* ([`PeerName`](crate::core::registry::PeerName)).
/// When the backend, the element or the table of a peer declaration is not
/// declared in any registered feature, the lowering rule is *set aside*: it is
/// excluded from rule selection, and it is never part of a plan.
///
/// A document cannot cause this warning: it is caused by the preferences of
/// the plan request, which you set in the workflow or in the program that
/// builds the plan. [`Plan::build`](crate::core::plan::Plan::build) skips the
/// preference when it selects the lowering rules ([lowering rule
/// selection](crate::core::plan::selection)) and records the problem as
/// [`PlanWarning::PreferredRuleSetAside`](crate::core::plan::PlanWarning::PreferredRuleSetAside)
/// in [`Plan::warnings`](crate::core::plan::Plan::warnings).
/// [`Run::step`](crate::core::run::Run::step) reports this warning in the
/// first step of every run of the plan, once for each preferred lowering rule
/// that is set aside, and the run goes ahead. The warning has no position in
/// the document.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(id = "flm.run.preferred-rule-set-aside")]
pub struct PreferredRuleSetAside {
    /// The name of the lowering rule that the plan request preferred.
    pub rule: String,
    /// The name of the backend that the preference was stated for.
    pub backend: String,
    /// The unresolved peer declarations on which the rule depends, each
    /// written as its kind followed by its name, as in ``element `t.box` ``.
    pub unresolved: Vec<String>,
    /// The name of the workflow the plan request was made from, or `None` for
    /// a request built by hand
    /// ([`PlanRequest::workflow`](crate::core::plan::PlanRequest::workflow)).
    pub workflow: Option<String>,
}

impl fmt::Display for PreferredRuleSetAside {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Preferred lowering rule ‘{}’ cannot be used on backend ‘{}’{}: the rule depends \
             on {} (not declared in any registered feature)",
            self.rule,
            self.backend,
            in_plan_for(self.workflow.as_deref()),
            self.unresolved.join(", ")
        )
    }
}

/// The warning that is reported when a lowering rule that the plan request
/// prefers on a backend may not be used on that backend
/// (`flm.run.preferred-rule-not-candidate`).
///
/// A lowering rule that is marked as the default on some backends
/// ([`DefaultMark::OnBackends`](crate::core::lowering::DefaultMark::OnBackends))
/// may be used on these backends only. This restriction exists because such a
/// rule builds elements that only these backends write natively.
///
/// A document cannot cause this warning: it is caused by the preferences of
/// the plan request, which you set in the workflow or in the program that
/// builds the plan. [`Plan::build`](crate::core::plan::Plan::build) skips the
/// preference when it selects the lowering rules ([lowering rule
/// selection](crate::core::plan::selection)) and records the problem as
/// [`PlanWarning::PreferredRuleNotCandidate`](crate::core::plan::PlanWarning::PreferredRuleNotCandidate)
/// in [`Plan::warnings`](crate::core::plan::Plan::warnings).
/// [`Run::step`](crate::core::run::Run::step) reports this warning in the
/// first step of every run of the plan, once for each such preference, and the
/// run goes ahead. The warning has no position in the document.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(id = "flm.run.preferred-rule-not-candidate")]
pub struct PreferredRuleNotCandidate {
    /// The name of the lowering rule that the plan request preferred.
    pub rule: String,
    /// The name of the backend that the preference was stated for.
    pub backend: String,
    /// The name of the workflow the plan request was made from, or `None` for
    /// a request built by hand
    /// ([`PlanRequest::workflow`](crate::core::plan::PlanRequest::workflow)).
    pub workflow: Option<String>,
}

impl fmt::Display for PreferredRuleNotCandidate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Preferred lowering rule ‘{}’ cannot be used on backend ‘{}’{}: the rule may be \
             used only on the backends for which it is marked as the default",
            self.rule,
            self.backend,
            in_plan_for(self.workflow.as_deref())
        )
    }
}

/// The warning that is reported when the lowering rules of a feature write
/// output that nothing checks before the program that reads the output
/// (`flm.run.unchecked-output`).
///
/// For instance, on the HTML backend, the lowering rules of the
/// `math-passthrough` feature write the LaTeX source of each formula as is.
/// Nothing checks this source before the formula renderer in the reader's
/// browser reads it. You declare such output for a lowering rule with
/// [`LoweringDecl::unchecked_output`](crate::core::lowering::LoweringDecl::unchecked_output),
/// for one backend, together with a description of what the rule writes and of
/// the program that reads it.
///
/// The warning does not depend on the document. When a plan uses such lowering
/// rules, [`Plan::build`](crate::core::plan::Plan::build) records the warning as
/// [`PlanWarning::UncheckedOutput`](crate::core::plan::PlanWarning::UncheckedOutput)
/// in [`Plan::warnings`](crate::core::plan::Plan::warnings), once for each
/// backend and feature. [`Run::step`](crate::core::run::Run::step) reports
/// this warning in the first step of every run of the plan. The warning has no
/// position in the document. The lowering rules write their output as usual.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(id = "flm.run.unchecked-output")]
pub struct UncheckedOutput {
    /// The name of the feature that contains the lowering rules.
    pub feature: String,
    /// The name of the backend on which the rules write the unchecked output.
    pub backend: String,
    /// The description of what the rules write, such as "each formula's LaTeX
    /// source"
    /// ([`UncheckedOutputDecl::written`](crate::core::lowering::UncheckedOutputDecl::written)).
    pub written: String,
    /// The description of the program that reads the output, such as
    /// "LuaLaTeX"
    /// ([`UncheckedOutputDecl::reader`](crate::core::lowering::UncheckedOutputDecl::reader)).
    pub reader: String,
    /// The name of the workflow the plan request was made from, or `None` for
    /// a request built by hand
    /// ([`PlanRequest::workflow`](crate::core::plan::PlanRequest::workflow)).
    pub workflow: Option<String>,
}

impl fmt::Display for UncheckedOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&unchecked_output_message(
            &self.feature,
            &self.backend,
            &self.written,
            &self.reader,
        ))
    }
}

/// The error that [`StageCx::resolve_value`] and [`StageCx::resolve_value_with`]
/// return when value catch-up fails.
///
/// `resolve_value` records nothing in the run: handle the error in your stage,
/// for instance by reporting the diagnostic that [`CatchUpError::diagnostic`]
/// returns. [`Lowerer::splice`](crate::core::lowering::Lowerer::splice), for
/// instance, reports this diagnostic and fails with
/// [`LowerError::CatchUp`](crate::core::lowering::LowerError::CatchUp). When a
/// stage produced a table piece that states a fact about the document,
/// `splice` fails with
/// [`LowerError::DocumentFactInValue`](crate::core::lowering::LowerError::DocumentFactInValue)
/// instead.
#[derive(Debug)]
pub enum CatchUpError {
    /// The recursion guard stopped a rewrite stage because the synthesized
    /// value is nested too deeply. The diagnostic is an error of the condition
    /// [`SynthNestingTooDeep`].
    NestingTooDeep(FlmDiagnostic),
    /// A rewrite stage failed over the synthesized value for another reason.
    Rewrite {
        /// The name of the rewrite stage that failed.
        stage: StageName,
        /// The diagnostic that describes the failure, as the rewrite stage
        /// returned it.
        diagnostic: FlmDiagnostic,
    },
    /// The catch-up store refused a table piece that a stage produced during
    /// value catch-up.
    ///
    /// [`StoreError::DocumentFactInValue`] means that the table piece states a
    /// fact about the document as a whole, which a synthesized value may not
    /// do. [`StoreError::SecondWriter`] means that two stages wrote the same
    /// table, which only a defect of the runner can cause.
    Store(StoreError),
}

impl CatchUpError {
    /// Returns the diagnostic that describes the failure, or `None` for
    /// [`CatchUpError::Store`], whose `Display` text describes the failure.
    pub fn diagnostic(&self) -> Option<&FlmDiagnostic> {
        match self {
            CatchUpError::NestingTooDeep(d) => Some(d),
            CatchUpError::Rewrite { diagnostic, .. } => Some(diagnostic),
            CatchUpError::Store(_) => None,
        }
    }
}

impl fmt::Display for CatchUpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CatchUpError::NestingTooDeep(d) => write!(f, "{}", d.message()),
            CatchUpError::Rewrite { stage, diagnostic } => {
                write!(
                    f,
                    "{} [in rewrite stage ‘{stage}’ on dynamically generated content]",
                    diagnostic.message()
                )
            }
            CatchUpError::Store(error) => fmt::Display::fmt(error, f),
        }
    }
}

impl std::error::Error for CatchUpError {}

impl From<StoreError> for CatchUpError {
    fn from(error: StoreError) -> CatchUpError {
        CatchUpError::Store(error)
    }
}

/// The data of a run that the stage contexts of one batch read. The runner
/// creates one `RunView` for each batch of stages.
pub(crate) struct RunView<'r> {
    /// The document being processed.
    pub doc: &'r Doc,
    /// The registry that the plan was built from.
    pub registry: &'r FlmRegistry,
    /// The plan being run.
    pub plan: &'r Plan,
    /// The frozen trees of the run's trees, by identifier.
    pub frozen: &'r BTreeMap<TreeId, Arc<NodeTree<Flm>>>,
    /// The run's document order: the trees, their nodes, the placements.
    pub order: &'r RunOrder,
    /// The identifier of each frozen tree, by the tree's address in memory.
    /// [`StageCx::addr`] uses it to find the address of a node.
    pub tree_index: &'r BTreeMap<usize, TreeId>,
    /// The store as it was when the current batch began; every stage of a
    /// batch reads the same version.
    pub computed: &'r Computed,
    /// The resolved option values of every scheduled stage.
    pub options: &'r BTreeMap<StageIdx, Arc<ResolvedOptions>>,
}

/// The synthesized values that one stage call brought up to date, each with
/// its address in memory and the identifier it was given.
type ValueTrees = Vec<(usize, TreeId, Arc<NodeTree<Flm>>)>;

/// The synthesized values brought up to date during one stage call, and the
/// counter that numbers them. The contexts that [`StageCx::resolve_value_with`]
/// creates within the call share it, so that [`StageCx::tree`] and
/// [`StageCx::addr`] find every synthesized value of the call.
///
/// Each identifier names a tree object that the call made for that identifier
/// alone, so the tree object of a node determines the node's address.
struct ValueSpace {
    next: Cell<u32>,
    trees: RefCell<ValueTrees>,
}

/// A `CaughtUp` is the result of value catch-up: a synthesized value brought up
/// to date, the data that the stages computed about it, and the diagnostics
/// that they reported.
///
/// [`StageCx::resolve_value`] returns it. Read the computed data through
/// [`CaughtUp::view`]. `resolve_value` records nothing in the run, so report
/// the diagnostics of [`CaughtUp::diags`] yourself, for instance by appending
/// them to [`StageOut::diags`](crate::core::data::store::StageOut::diags).
pub struct CaughtUp {
    /// The identifier that `resolve_value` gave to the synthesized value.
    ///
    /// Synthesized values are numbered per stage call, so this identifier
    /// identifies the value only within the stage call in which
    /// `resolve_value` was called. See [`StageCx::resolve_value`] for what this
    /// means for the tables that a stage writes.
    pub id: TreeId,
    /// The synthesized value after the rewrite stages.
    ///
    /// `resolve_value` makes this tree object for [`CaughtUp::id`] alone. The
    /// address of a node ([`StageCx::addr`]) follows from the tree object that
    /// the node refers to: a node of this tree has an address in the value,
    /// and a node of the tree that you passed to `resolve_value` has none
    /// there, even when no rewrite stage changed the content.
    pub tree: Arc<NodeTree<Flm>>,
    /// The catch-up store: the tables that the stages computed during value
    /// catch-up.
    pub scratch: Computed,
    /// The diagnostics that the stages reported during value catch-up.
    pub diags: FlmDiagnostics,
}

impl CaughtUp {
    /// Returns a view that reads the tables that you declared as reads of the
    /// stage of `cx`, first in this catch-up store and then in the run's store.
    ///
    /// The view reads a table that the catch-up store contains from the
    /// catch-up store alone, with none of the entries of the run's store
    /// ([`ComputedView::with_overlay`]). It does this for every read, whatever
    /// node the data is for.
    pub fn view<'a>(&'a self, cx: &StageCx<'a>) -> ComputedView<'a> {
        cx.view.with_overlay(&self.scratch)
    }
}

impl fmt::Debug for CaughtUp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CaughtUp").field("id", &self.id).field("scratch", &self.scratch).finish()
    }
}

/// A `StageCx` is the context of one call of a stage: it gives the stage read
/// access to the document, the frozen trees and the computed tables of the
/// run. The [module documentation](self) lists what a stage reads through it.
///
/// The runner creates one `StageCx` for each call of
/// [`Stage::run`](crate::core::stage::Stage::run), and passes it together with
/// a [`StageOut`], into which the stage writes its results. A stage of
/// [`Scope::PerTree`] is called once for each tree of the run, and its context
/// gives the identifier of that tree ([`StageCx::tree_id`]). A stage of
/// [`Scope::Document`] is called once for the whole document. During value
/// catch-up ([`StageCx::resolve_value`]), a per-tree stage is also called for
/// the synthesized value, with a context whose tree is that value.
pub struct StageCx<'a> {
    run: &'a RunView<'a>,
    stage: StageIdx,
    /// For a per-tree call, which tree it is for: a document tree, or a
    /// synthesized one being brought up to date. `None` for a document-scope
    /// call.
    tree: Option<TreeId>,
    /// The tree itself, when this call is over a synthesized one. A document
    /// tree is reached through `run.frozen` instead.
    value_tree: Option<Arc<NodeTree<Flm>>>,
    view: ComputedView<'a>,
    values: Rc<ValueSpace>,
    /// The scope of the stage's row on the progress sheet, with a depth limit
    /// of 0 during value catch-up.
    progress: progress::Scope,
}

impl<'a> StageCx<'a> {
    pub(crate) fn new(
        run: &'a RunView<'a>,
        stage: StageIdx,
        tree: Option<TreeId>,
        view: ComputedView<'a>,
        progress: progress::Scope,
    ) -> StageCx<'a> {
        StageCx {
            run,
            stage,
            tree,
            value_tree: None,
            view,
            values: Rc::new(ValueSpace { next: Cell::new(0), trees: RefCell::new(Vec::new()) }),
            progress,
        }
    }

    /// Returns the document being processed.
    pub fn doc(&self) -> &'a Doc {
        self.run.doc
    }

    /// Returns the registry that the plan was built from.
    pub fn registry(&self) -> &'a FlmRegistry {
        self.run.registry
    }

    /// Returns the plan being run.
    pub fn plan(&self) -> &'a Plan {
        self.run.plan
    }

    /// Returns the name of the stage that receives this context.
    pub fn stage_name(&self) -> &'a StageName {
        &self.run.registry.stage(self.stage).name
    }

    /// Returns the scope of the stage: [`Scope::PerTree`] for a stage that is
    /// called once for each tree, or [`Scope::Document`] for a stage that is
    /// called once for the whole document.
    pub fn scope(&self) -> Scope {
        self.run.registry.stage(self.stage).decl.scope
    }

    /// Returns the progress scope of the stage's row on the progress sheet of
    /// the build.
    ///
    /// During a run, the progress sheet contains one row for each scheduled
    /// stage, and the per-tree calls of a stage share that row. If the work of
    /// your stage is slow, declare rows of your own under this scope with
    /// [`Scope::child`](progress::Scope::child), as described in [reporting
    /// progress from a stage or a
    /// service](crate::guide::extending#reporting-progress-from-a-stage-or-a-service).
    ///
    /// If your stage works in units, such as trees, images or formulas, call
    /// [`cancelled`](progress::Scope::cancelled) once for each unit, and return
    /// as soon as you can when the build was cancelled.
    /// [`Run::step`](crate::core::run::Run::step) discards everything that the
    /// stages of a cancelled step produced, so the results of your stage need
    /// not be meaningful in this case.
    ///
    /// When the run has no progress sheet
    /// ([`Run::with_progress`](crate::core::run::Run::with_progress)), this
    /// method returns [`Scope::none`](progress::Scope::none), whose methods do
    /// nothing; call them all the same. During value catch-up, the scope has a
    /// depth limit of 0
    /// ([`Scope::with_depth_limit`](progress::Scope::with_depth_limit)): a row
    /// that you declare under it is not added to the progress sheet, but
    /// [`cancelled`](progress::Scope::cancelled) and the log lines work as
    /// usual.
    pub fn progress(&self) -> &progress::Scope {
        &self.progress
    }

    /// Returns the identifier of the tree that this call is for: a tree of the
    /// run, or a synthesized value during value catch-up. Returns `None` for a
    /// stage of [`Scope::Document`].
    pub fn tree_id(&self) -> Option<TreeId> {
        self.tree
    }

    /// Returns the tree with the identifier `id`.
    ///
    /// For a tree of the document, this method returns its frozen tree. For a
    /// synthesized value, it returns the value as [`StageCx::resolve_value`]
    /// brought it up to date during this stage call. It returns `None` when
    /// `id` is unknown, when the rewrite of the tree failed so that the tree
    /// has no frozen tree, or when the tree is not a tree of the run
    /// ([`Run::tree_order`](crate::core::run::Run::tree_order)).
    pub fn tree(&self, id: TreeId) -> Option<Arc<NodeTree<Flm>>> {
        if id.is_value() {
            if self.tree == Some(id) {
                return self.value_tree.clone();
            }
            return self
                .values
                .trees
                .borrow()
                .iter()
                .find(|(_, tree_id, _)| *tree_id == id)
                .map(|(_, _, tree)| Arc::clone(tree));
        }
        self.run.frozen.get(&id).cloned()
    }

    /// Returns the frozen tree of the tree `id` of the run, borrowed for the
    /// lifetime `'a`, or `None` when `id` is not a tree of the run.
    ///
    /// A synthesized value has no frozen tree; [`StageCx::tree`] returns it.
    pub fn frozen_tree(&self, id: TreeId) -> Option<&'a Arc<NodeTree<Flm>>> {
        self.run.frozen.get(&id)
    }

    /// Returns the tree that this call is for: the frozen tree of a tree of
    /// the run, or a synthesized value during value catch-up. Returns `None`
    /// for a stage of [`Scope::Document`].
    pub fn my_tree(&self) -> Option<Arc<NodeTree<Flm>>> {
        self.tree.and_then(|id| self.tree(id))
    }

    /// Returns the fragment that the document tree `id` was parsed from, or
    /// `None` when `id` is not a tree of the document.
    ///
    /// The [`Fragment`] contains the tree as the parser delivered it, before
    /// the rewrite stages.
    pub fn fragment(&self, id: TreeId) -> Option<&'a Arc<Fragment>> {
        self.run.doc.content().fragment(id)
    }

    /// Returns the layout of the top-level content of the document tree `id`
    /// ([`FragmentLayout`]), or `None` when `id` is not a tree of the
    /// document.
    pub fn layout(&self, id: TreeId) -> Option<FragmentLayout> {
        self.fragment(id).map(|fragment| fragment.layout())
    }

    /// Returns the trees of the run, each with its identifier and its frozen
    /// tree, in the order in which the walk ([`StageCx::walk`]) enters them.
    ///
    /// The trees of the run are the trees that the walk reaches
    /// ([`Run::tree_order`]). The walk enters a placed tree, such as the tree
    /// of an included file that opens with a heading, at the node that places
    /// it, in the middle of another tree. Reading the trees one after
    /// the other therefore does not read the document in order. A
    /// document-scope stage that needs document order across trees uses
    /// [`StageCx::walk`], or sorts what it gathers from several trees by
    /// [`StageCx::position`].
    ///
    /// [`Run::tree_order`]: crate::core::run::Run::tree_order
    pub fn trees(&self) -> impl Iterator<Item = (TreeId, &'a Arc<NodeTree<Flm>>)> + 'a {
        let run = self.run;
        run.order.trees().iter().filter_map(move |id| run.frozen.get(id).map(|tree| (*id, tree)))
    }

    /// Returns an iterator over every node of the trees of the run, with its
    /// address, in document order.
    ///
    /// Document order is the order of the document's walk
    /// ([`DocContent::walk`]), applied to the frozen trees. The walk enters a
    /// placed tree at the node that places it: the nodes of the placed tree
    /// follow that node immediately. The [`order`](crate::core::run::order)
    /// module describes the order in detail. A document-scope stage reads the
    /// whole document in this way.
    ///
    /// During value catch-up, the walk still visits the trees of the document,
    /// not the synthesized value.
    ///
    /// [`DocContent::walk`]: crate::model::doc::DocContent::walk
    pub fn walk(&self) -> FrozenWalk<'a> {
        FrozenWalk::new(self.run)
    }

    /// Returns the position of the node at `addr` in the run's document order,
    /// which is the order of [`StageCx::walk`]. Of two nodes, the one with the
    /// smaller position comes first in the document.
    ///
    /// Returns `None` when the node is not in a tree of the run, for instance
    /// when it is a node of a synthesized value. A document-scope stage that
    /// gathers nodes, or data keyed by nodes, from several trees sorts them by
    /// position.
    pub fn position(&self, addr: NodeAddr) -> Option<DocPosition> {
        self.run.order.position(addr)
    }

    /// Returns the identifier of the tree that the node at `addr` places, or
    /// `None` when the node places no tree. `addr` is the address of a node of
    /// a frozen tree.
    ///
    /// When a rewrite stage copied a node that places a tree, only the first
    /// copy in document order places the tree
    /// ([`PlacedTwice`](crate::core::run::PlacedTwice)).
    pub fn placement_of(&self, addr: NodeAddr) -> Option<TreeId> {
        self.run.order.placement_of(addr)
    }

    /// Returns the view of the store through which this call reads tables.
    ///
    /// Reading a table through the view returns
    /// [`AccessError::UndeclaredRead`] when you did not declare the table as a
    /// read of the stage. During value catch-up, the view reads the catch-up
    /// store before the run's store ([`ComputedView::with_overlay`]).
    pub fn view(&self) -> &ComputedView<'a> {
        &self.view
    }

    /// Reads the table of `key`, which you must declare as a read of the stage
    /// ([`Needs::reads`](crate::core::stage::Needs::reads)).
    ///
    /// Returns `Ok(None)` when no stage of the plan provides the table. This
    /// happens only for a table that you declared as an optional read
    /// ([`Needs::reads_opt`](crate::core::stage::Needs::reads_opt)). You cannot
    /// declare a read of a table that the stage itself writes: building the plan
    /// then fails with
    /// [`PlanError::ReadsOwnTable`](crate::core::plan::PlanError::ReadsOwnTable).
    ///
    /// # Errors
    ///
    /// Returns [`AccessError::UndeclaredRead`] when you did not declare the
    /// table as a read of the stage, and [`AccessError::TypeMismatch`] when the
    /// value type of `key` differs from the value type in your declaration.
    pub fn get<K: TableKey>(&self, key: K) -> Result<Option<&'a K::Table>, AccessError> {
        self.view.get(key)
    }

    /// Reads the table whose value type is `T`, for a value type that exactly
    /// one table uses ([`SingletonTable`]).
    ///
    /// The same as [`StageCx::get`] with the table name `T::NAME`.
    ///
    /// # Errors
    ///
    /// As for [`StageCx::get`].
    pub fn get_singleton<T: SingletonTable>(&self) -> Result<Option<&'a T>, AccessError> {
        self.view.get_singleton::<T>()
    }

    /// Returns the value of the option type `T`, which you must declare as a
    /// read of the stage ([`Needs::option`](crate::core::stage::Needs::option);
    /// [option types and values](crate::model::options)).
    ///
    /// The value is the value set on the plan request if there is one,
    /// otherwise the value set on the document, otherwise the default of `T`.
    /// [`Run::new`](crate::core::run::Run::new) resolves the value once, so
    /// every call during the run returns the same value.
    ///
    /// # Errors
    ///
    /// Returns [`OptionError::UndeclaredRead`] when you did not declare a read
    /// of `T` for the stage.
    pub fn option<T: Options>(&self) -> Result<&'a T, OptionError> {
        self.run.options[&self.stage].get::<T>()
    }

    /// Returns the value of the option type declared from data under the name
    /// `name`, which you must declare as a read of the stage
    /// ([`Needs::option_named`](crate::core::stage::Needs::option_named)).
    ///
    /// The value is the data set on the plan request if there is one,
    /// otherwise the data set on the document, otherwise an empty map.
    ///
    /// # Errors
    ///
    /// Returns [`OptionError::UndeclaredRead`] when you did not declare a read
    /// of `name` for the stage.
    pub fn option_named(&self, name: &str) -> Result<&'a Value, OptionError> {
        self.run.options[&self.stage].get_named(name)
    }

    /// Returns the values of all option types that you declared as reads of
    /// the stage.
    ///
    /// A stage that reads option values for other code passes this set on.
    /// For instance, a lowering stage passes it to its lowering rules.
    pub fn options(&self) -> &'a ResolvedOptions {
        &self.run.options[&self.stage]
    }

    /// Returns all services of the registry ([`Services`]; see
    /// [services](crate::core::services) for what a service is).
    pub fn services_all(&self) -> &'a Services {
        self.run.registry.services()
    }

    /// Returns the service of type `S` that takes precedence, or `None` when
    /// no service slot of type `S` contains a value.
    ///
    /// [`Services::service`] describes which value takes precedence.
    pub fn service<S: ?Sized + Any + Send + Sync>(&self) -> Option<&'a S> {
        self.run.registry.services().service::<S>()
    }

    /// Returns all services of type `S`, in the order described at
    /// [`Services::services`].
    pub fn services<S: ?Sized + Any + Send + Sync>(&self) -> impl Iterator<Item = &'a S> + 'a {
        self.run.registry.services().services::<S>()
    }

    /// Returns the address of `node`, which is the key of the computed data
    /// about the node.
    ///
    /// The address follows from the tree object that `node` refers to. Each
    /// tree of the run and each synthesized value has a tree object of its own,
    /// which [`StageCx::tree`] returns. Two trees that hold the same nodes, such
    /// as those of a fragment placed twice
    /// ([`DocContent::place`](crate::model::doc::DocContent::place)), therefore
    /// give different addresses.
    ///
    /// Returns `None` when `node` belongs neither to a frozen tree of the run
    /// nor to a synthesized value that [`StageCx::resolve_value`] brought up to
    /// date during this stage call. A node of a fragment's tree as parsed
    /// ([`Fragment::tree`](crate::model::doc::Fragment::tree),
    /// [`StageCx::fragment`]), or of a tree in a rewrite stage's table
    /// ([`TreesTable`](crate::core::stage::TreesTable)), has no address, even
    /// when no rewrite stage changed the content.
    pub fn addr(&self, node: &NodeRef<'_, Flm>) -> Option<NodeAddr> {
        let key = node.tree() as *const NodeTree<Flm> as usize;
        if let Some(id) = self.run.tree_index.get(&key) {
            return Some(NodeAddr::new(*id, node.id()));
        }
        if let (Some(id), Some(tree)) = (self.tree, &self.value_tree) {
            if Arc::as_ptr(tree) as usize == key {
                return Some(NodeAddr::new(id, node.id()));
            }
        }
        self.values
            .trees
            .borrow()
            .iter()
            .find(|(ptr, _, _)| *ptr == key)
            .map(|(_, id, _)| NodeAddr::new(*id, node.id()))
    }

    /// Returns the error [`MissingEntry`] (`flm.run.missing-entry`) for a node
    /// of the element `element` inside a synthesized value, for which the
    /// table `table` contains no entry. The diagnostic has the position
    /// `span`.
    ///
    /// The diagnostic also contains the name of the stage of the plan that
    /// writes `table`. This method does not report the diagnostic:
    /// report it yourself, for instance by appending it to
    /// [`StageOut::diags`](crate::core::data::store::StageOut::diags).
    pub fn missing_entry(
        &self,
        table: &CapName,
        element: &ElementName,
        span: FlmSpan,
    ) -> FlmDiagnostic {
        let producer = self
            .view
            .producer_of(table)
            .map(|s| s.to_string())
            .unwrap_or_else(|| "nobody".to_string());
        Diagnostic::error(
            MissingEntry { table: table.to_string(), producer, element: element.to_string() },
            span,
        )
    }

    /// Brings the synthesized value `value` up to date through value catch-up,
    /// so that it can be processed like a tree of the document.
    ///
    /// A synthesized value is a small tree that a stage builds during a run
    /// ([synthesized
    /// values](crate::guide::concepts_overview#synthesized-values)). This
    /// method gives the value an identifier and runs the rewrite stages of the
    /// plan over it. It then runs over the result the per-tree stages on which
    /// this stage depends
    /// ([`Plan::per_tree_closure`](crate::core::plan::Plan::per_tree_closure)).
    /// It returns a [`CaughtUp`] that contains the value after the rewrite
    /// stages, the data that the stages computed, and the diagnostics that they
    /// reported. This method modifies neither the run's store nor the run's
    /// diagnostics ([value
    /// catch-up](crate::guide::concepts_overview#value-catch-up)).
    ///
    /// The top-level content of the value is laid out with the default layout,
    /// [`FragmentLayout::InlineOrBlocks`]. Use [`StageCx::resolve_value_with`]
    /// to choose another layout.
    ///
    /// The stages report diagnostics over the value as they do over a tree of
    /// the document. They therefore report a problem in content that the value
    /// copies from the document again each time this method brings the value
    /// up to date. Each such diagnostic points at the place in the document
    /// where the content is written.
    ///
    /// # Tables read during value catch-up
    ///
    /// A stage that runs over the value reads a table that the stages write
    /// during value catch-up from the catch-up store alone. The stage therefore
    /// finds in such a table the entries of the value, and none of the entries
    /// of the document. A stage that also needs data about the whole document
    /// must read a table that no per-tree stage writes during value catch-up;
    /// in practice, a table that a document-scope stage writes
    /// ([`ComputedView::with_overlay`]).
    ///
    /// # Identifiers of synthesized values
    ///
    /// Synthesized values are numbered per stage call. The identifier of this
    /// value, and the address of every node inside it, therefore identify the
    /// value only within this stage call. Another stage call gives the same
    /// identifiers to a different tree. If you bring one tree up to date twice
    /// in a stage call, you get two values, each with its own identifier and
    /// its own tree. Two rules follow:
    ///
    /// - **Never store the identifier of a synthesized value, or the address
    ///   of a node inside one, in a table that ends up in the run's store**,
    ///   such as a table that this stage writes to its [`StageOut`]. The
    ///   entries of two different values would collide in that table, and no
    ///   error would be reported.
    /// - **When a table is serialized
    ///   ([`Table::project`](crate::core::data::table::Table::project)), write a
    ///   synthesized value that the table contains in full
    ///   ([`ProjectCx::tree`](crate::core::data::table::ProjectCx::tree)), never
    ///   as its identifier.** A reader of the serialized table cannot resolve
    ///   the identifier.
    ///
    /// # Errors
    ///
    /// Returns [`CatchUpError::NestingTooDeep`] when the recursion guard stops
    /// a rewrite stage because the value is nested too deeply,
    /// [`CatchUpError::Rewrite`] when a rewrite stage fails over the value for
    /// another reason, and [`CatchUpError::Store`] when the catch-up store
    /// refuses a table piece, for instance a table piece that states a fact
    /// about the document as a whole.
    ///
    /// # Panics
    ///
    /// Propagates a panic of a rewrite stage or of another stage that runs
    /// over the value, as [`Run::step`](crate::core::run::Run::step) does. A
    /// panic indicates a defect of that stage; the stages report a problem of
    /// the document as a diagnostic.
    pub fn resolve_value(&self, value: &Arc<NodeTree<Flm>>) -> Result<CaughtUp, CatchUpError> {
        self.resolve_value_with(value, FragmentLayout::default())
    }

    /// Brings the synthesized value `value` up to date through value catch-up,
    /// and lays out its top-level content with `layout`.
    ///
    /// The same as [`StageCx::resolve_value`], which uses the default layout
    /// [`FragmentLayout::InlineOrBlocks`].
    ///
    /// # Errors
    ///
    /// As for [`StageCx::resolve_value`].
    ///
    /// # Panics
    ///
    /// As for [`StageCx::resolve_value`]: propagates a panic of a rewrite
    /// stage or of another stage that runs over the value.
    pub fn resolve_value_with(
        &self,
        value: &Arc<NodeTree<Flm>>,
        layout: FragmentLayout,
    ) -> Result<CaughtUp, CatchUpError> {
        let run = self.run;
        let index = self.values.next.get();
        self.values.next.set(index + 1);
        let id = TreeId::value(index);
        let mut diags = FlmDiagnostics::new();
        let mut current = Arc::clone(value);
        for rewrite in run.plan.rewrites() {
            let entry = run.registry.stage(*rewrite);
            let StageKind::Rewrite(stage) = &entry.kind else { continue };
            let cx = RewriteCx::new(run.registry, id, layout, &run.options[rewrite]);
            match stage.rewrite(id, &current, &cx, &mut diags) {
                Ok(next) => current = next,
                Err(RewriteError::NestingTooDeep(diagnostic)) => {
                    let detail = diagnostic.message();
                    return Err(CatchUpError::NestingTooDeep(Diagnostic::error(
                        SynthNestingTooDeep { detail },
                        diagnostic.span().clone(),
                    )));
                }
                Err(error) => {
                    return Err(CatchUpError::Rewrite {
                        stage: entry.name.clone(),
                        diagnostic: error.diagnostic().clone(),
                    });
                }
            }
        }
        // The tree object of a node determines the node's address, so each
        // identifier names a tree object made for it alone. `value`, and a tree
        // that a rewrite returned, can be in use elsewhere, for instance under
        // another identifier. The clone shares the nodes.
        let current = Arc::new(NodeTree::clone(&current));
        self.values.trees.borrow_mut().push((
            Arc::as_ptr(&current) as usize,
            id,
            Arc::clone(&current),
        ));
        let mut scratch = Computed::new();
        // The stages run over the value add no row to the sheet.
        let progress = self.progress.with_depth_limit(0);
        for idx in run.plan.per_tree_closure(self.stage) {
            let entry = run.registry.stage(idx);
            let StageKind::Pipeline(stage) = &entry.kind else { continue };
            let plan = run.plan.manifest(idx).expect("a scheduled stage has a manifest");
            let mut out = StageOut::new(&entry.name, &plan.writes);
            {
                let view = ComputedView::new(&entry.name, &plan.reads, run.computed)
                    .with_overlay(&scratch);
                let cx = StageCx {
                    run,
                    stage: idx,
                    tree: Some(id),
                    value_tree: Some(Arc::clone(&current)),
                    view,
                    values: Rc::clone(&self.values),
                    progress: progress.clone(),
                };
                stage.run(&cx, &mut out);
            }
            fold_outs(
                &entry.name,
                &plan.writes,
                vec![out],
                FoldTarget::Scratch,
                &mut scratch,
                &mut diags,
            )?;
        }
        Ok(CaughtUp { id, tree: current, scratch, diags })
    }
}

impl fmt::Debug for StageCx<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StageCx")
            .field("stage", self.stage_name())
            .field("tree", &self.tree)
            .finish()
    }
}

/// `FrozenWalk` is the iterator that [`StageCx::walk`] returns. It yields every
/// node of the trees of the run, with its address, in document order.
pub struct FrozenWalk<'a> {
    run: &'a RunView<'a>,
    position: usize,
}

impl<'a> FrozenWalk<'a> {
    fn new(run: &'a RunView<'a>) -> FrozenWalk<'a> {
        FrozenWalk { run, position: 0 }
    }
}

impl<'a> Iterator for FrozenWalk<'a> {
    type Item = (NodeAddr, NodeRef<'a, Flm>);

    fn next(&mut self) -> Option<(NodeAddr, NodeRef<'a, Flm>)> {
        let run = self.run;
        loop {
            let addr = *run.order.walk().get(self.position)?;
            self.position += 1;
            if let Some(node) = run.frozen.get(&addr.tree).and_then(|tree| tree.get(addr.node)) {
                return Some((addr, node));
            }
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(self.run.order.walk().len().saturating_sub(self.position)))
    }
}

/// A `RewriteCx` is the context of one call of a rewrite stage
/// ([`RewriteStage::rewrite`](crate::core::stage::RewriteStage::rewrite)). It
/// gives the rewrite stage the identifier and the layout of the tree being
/// rewritten, the registry, and the values of the option types that you
/// declared in the needs of the rewrite stage
/// ([`RewriteStage::needs`](crate::core::stage::RewriteStage::needs)).
///
/// A rewrite stage runs before the document's trees are frozen and turns one
/// tree into another ([`RewriteStage`](crate::core::stage::RewriteStage)). The
/// runner creates one `RewriteCx` for each call. [`StageCx::resolve_value`]
/// also creates one for each rewrite stage that it runs over a synthesized
/// value.
///
/// A `RewriteCx` gives no access to the tables. Rewrite stages run before
/// anything is computed, so the type ensures that a rewrite stage reads no
/// computed data.
pub struct RewriteCx<'a> {
    registry: &'a FlmRegistry,
    tree: TreeId,
    layout: FragmentLayout,
    options: &'a ResolvedOptions,
}

impl<'a> RewriteCx<'a> {
    pub(crate) fn new(
        registry: &'a FlmRegistry,
        tree: TreeId,
        layout: FragmentLayout,
        options: &'a ResolvedOptions,
    ) -> RewriteCx<'a> {
        RewriteCx { registry, tree, layout, options }
    }

    /// Returns the registry that the plan was built from.
    pub fn registry(&self) -> &'a FlmRegistry {
        self.registry
    }

    /// Returns the structural elements of the registry
    /// ([`StructuralElements`]). These are the elements of the node shapes
    /// that are not declared in any feature, such as text, groups and
    /// paragraph breaks.
    pub fn structural(&self) -> &'a Arc<StructuralElements> {
        self.registry.structural()
    }

    /// Returns the identifier of the tree being rewritten: a tree of the
    /// document, or a synthesized value during value catch-up.
    pub fn tree_id(&self) -> TreeId {
        self.tree
    }

    /// Returns the layout of the top-level content of the tree being
    /// rewritten ([`FragmentLayout`]).
    pub fn layout(&self) -> FragmentLayout {
        self.layout
    }

    /// Returns the value of the option type `T`, which you must declare as a
    /// read of the rewrite stage
    /// ([`Needs::option`](crate::core::stage::Needs::option)).
    ///
    /// The value is the value set on the plan request if there is one,
    /// otherwise the value set on the document, otherwise the default of `T`.
    ///
    /// # Errors
    ///
    /// Returns [`OptionError::UndeclaredRead`] when you did not declare a read
    /// of `T` for the rewrite stage.
    pub fn option<T: Options>(&self) -> Result<&'a T, OptionError> {
        self.options.get::<T>()
    }

    /// Returns the value of the option type declared from data under the name
    /// `name`, which you must declare as a read of the rewrite stage
    /// ([`Needs::option_named`](crate::core::stage::Needs::option_named)).
    ///
    /// The value is the data set on the plan request if there is one,
    /// otherwise the data set on the document, otherwise an empty map.
    ///
    /// # Errors
    ///
    /// Returns [`OptionError::UndeclaredRead`] when you did not declare a read
    /// of `name` for the rewrite stage.
    pub fn option_named(&self, name: &str) -> Result<&'a Value, OptionError> {
        self.options.get_named(name)
    }
}

impl fmt::Debug for RewriteCx<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RewriteCx").field("tree", &self.tree).field("layout", &self.layout).finish()
    }
}
