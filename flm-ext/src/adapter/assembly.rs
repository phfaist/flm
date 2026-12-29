//! `ExtAssemblyStage`, `flm-core`'s assembly stage over the extension API's
//! [`AssemblyStage`], the façades a call of it lends to the extension
//! ([`AssemblyCxFacade`], [`SiteFacade`], [`AssemblyOutFacade`]), and the
//! declaration of an extension's placing command
//! (`declare_placing_command`), whose record of a use is the plain text of
//! each argument.

use std::sync::Arc;

use flm_core::core::assembly::{
    AssemblyCx as CoreAssemblyCx, AssemblyDecl as CoreAssemblyDecl, AssemblyOut as CoreAssemblyOut,
    AssemblyStage as CoreAssemblyStage, Position, Site as CoreSite,
};
use flm_core::core::registry::FeatureBuilder as CoreFeatureBuilder;
use flm_core::lang::text::plain_text_of;
use flm_core::lang::{Flm, FlmDiagnostic};
use flm_core::model::doc::Fragment as CoreFragment;
use flm_core::stdlib::placing::{placing_command, PlacingCommand as CorePlacingCommand};
use flm_core::techy::core::node::NodeRef;
use serde_json::Value;

use crate::adapter::builder::{core_error, RegistryFacade};
use crate::adapter::diag::ExtCondition;
use crate::adapter::durable::DurableTable;
use crate::adapter::names::Owner;
use crate::adapter::stage::nowhere;
use crate::adapter::values::diagnostic_to_core;
use crate::api::core::assembly::{AssemblyCx, AssemblyDecl, AssemblyOut, AssemblyStage, Site, Sites};
use crate::api::core::registry::FlmRegistry;
use crate::api::model::doc::Fragment;
use crate::api::stdlib::placing::PlacingCommand;
use crate::api::techy::error::Diagnostic;
use crate::runtime::ExtError;
use crate::sealed::{DurableOwner, Sealed, SiteCore, Token};

/// `flm-core`'s assembly stage over an extension's [`AssemblyStage`]: what
/// [`FeatureBuilder::assembly_stage`](crate::api::core::registry::FeatureBuilder::assembly_stage)
/// registers. The declaration was read once, when the stage was registered,
/// and is answered from that copy.
pub struct ExtAssemblyStage {
    /// The extension's stage.
    stage: Arc<dyn AssemblyStage>,
    /// Its declaration, read at registration.
    decl: AssemblyDecl,
    /// The durable table of the stage's feature, which the language that
    /// the context lends carries.
    durable: Arc<DurableTable>,
}

impl ExtAssemblyStage {
    /// The assembly stage over `stage`, whose declaration `decl` was read at
    /// registration, of the feature whose durable table is `durable`.
    pub(crate) fn new(stage: Arc<dyn AssemblyStage>, decl: AssemblyDecl, durable: Arc<DurableTable>) -> ExtAssemblyStage {
        ExtAssemblyStage { stage, decl, durable }
    }
}

impl CoreAssemblyStage for ExtAssemblyStage {
    fn decl(&self) -> CoreAssemblyDecl {
        let decl = &self.decl;
        let core = CoreAssemblyDecl::new(decl.name.as_str()).docs(decl.docs.as_str());
        decl.placing_commands.iter().fold(core, |core, command| core.placing_command(command.as_str()))
    }

    /// Lends the extension's stage an [`AssemblyCxFacade`] over `cx` and an
    /// [`AssemblyOutFacade`], and calls it. The trees the stage adds or
    /// places are kept aside and given to `out` when the handler returns
    /// `Ok`; a failure of the handler is an Error, `flm.ext.handler-failed`,
    /// that the document keeps, at an empty source of no origin, and the
    /// stage adds no tree. The diagnostics the stage reported before failing
    /// stay reported.
    fn assemble(&self, cx: &CoreAssemblyCx<'_>, out: &mut CoreAssemblyOut) {
        let cx_facade = AssemblyCxFacade { cx, durable: Arc::clone(&self.durable) };
        let mut out_facade = AssemblyOutFacade { out: &mut *out, added: Vec::new() };
        let result = self.stage.assemble(&cx_facade, &mut out_facade);
        let added = out_facade.added;
        match result {
            Ok(()) => {
                for tree in added {
                    match tree {
                        Added::At(position, fragment) => out.add(position, fragment),
                        Added::Placed(site, fragment) => out.place(&site, fragment),
                    }
                }
            }
            Err(error) => {
                let handler = format!("Assembly stage ‘{}’", self.decl.name);
                out.report(FlmDiagnostic::error(ExtCondition::handler_failed(&error, &handler), nowhere()));
            }
        }
    }
}

// --- what an assembly stage reads ---------------------------------------------------------------

/// The extension API's [`AssemblyCx`] over `flm-core`'s context of one call
/// of an assembly stage: what [`ExtAssemblyStage`] lends the extension's
/// `assemble` handler.
pub struct AssemblyCxFacade<'r, 'x> {
    cx: &'r CoreAssemblyCx<'x>,
    /// The durable table of the stage's feature.
    durable: Arc<DurableTable>,
}

impl Sealed for AssemblyCxFacade<'_, '_> {}

impl DurableOwner for AssemblyCxFacade<'_, '_> {
    fn durable_table(&self, _: Token) -> Arc<DurableTable> {
        Arc::clone(&self.durable)
    }
}

impl AssemblyCx for AssemblyCxFacade<'_, '_> {
    fn sites(&self) -> Sites {
        Sites::new(self.cx.sites().iter().map(|site| Box::new(SiteFacade(site.clone())) as Box<dyn Site>).collect())
    }

    fn registry(&self) -> Box<dyn FlmRegistry + '_> {
        Box::new(RegistryFacade { registry: self.cx.registry(), durable: Arc::clone(&self.durable) })
    }
}

/// The extension API's [`Site`] over a copy of `flm-core`'s site, whose
/// record is shared.
pub struct SiteFacade(CoreSite);

impl SiteCore for SiteFacade {
    fn core_site(&self, _: Token) -> &CoreSite {
        &self.0
    }

    fn clone_box(&self, _: Token) -> Box<dyn Site> {
        Box::new(SiteFacade(self.0.clone()))
    }
}

impl Site for SiteFacade {
    fn command(&self) -> String {
        self.0.command().to_string()
    }

    /// The texts that `declare_placing_command`'s reader recorded; none
    /// for a site of a command that a feature of the library declares, whose
    /// record is of another type.
    fn record(&self) -> Vec<Option<String>> {
        self.0.record::<ArgumentTexts>().map(|texts| texts.0.clone()).unwrap_or_default()
    }
}

// --- what an assembly stage writes --------------------------------------------------------------

/// A tree an extension's assembly stage added, kept until its handler
/// returns.
enum Added {
    /// A tree added before or after the author's trees.
    At(Position, Arc<CoreFragment>),
    /// A tree placed at a site.
    Placed(CoreSite, Arc<CoreFragment>),
}

/// The extension API's [`AssemblyOut`] over `flm-core`'s output of one call
/// of an assembly stage: the diagnostics are reported at once, and the trees
/// are kept aside for [`ExtAssemblyStage`] to add.
pub struct AssemblyOutFacade<'o> {
    out: &'o mut CoreAssemblyOut,
    added: Vec<Added>,
}

impl Sealed for AssemblyOutFacade<'_> {}

impl AssemblyOut for AssemblyOutFacade<'_> {
    fn add(&mut self, position: Position, fragment: &Fragment) {
        self.added.push(Added::At(position, Arc::clone(&fragment.0)));
    }

    fn place(&mut self, site: &dyn Site, fragment: &Fragment) {
        self.added.push(Added::Placed(site.core_site(Token::new()).clone(), Arc::clone(&fragment.0)));
    }

    fn error_at(&mut self, site: &dyn Site, id: &str, message: &str, data: Value) -> Result<(), ExtError> {
        let condition = ExtCondition::new(id, message, data)?;
        self.out.error_at(site.core_site(Token::new()), condition);
        Ok(())
    }

    fn report(&mut self, diagnostic: Diagnostic) -> Result<(), ExtError> {
        self.out.report(diagnostic_to_core(diagnostic, nowhere())?);
        Ok(())
    }
}

// --- placing commands ---------------------------------------------------------------------------

/// The record of a use of an extension's placing command: the plain text of
/// each argument, in the order in which the command declares its arguments;
/// `None` for an optional argument that the use does not give.
pub(crate) struct ArgumentTexts(pub(crate) Vec<Option<String>>);

/// The record of the use `node` of a placing command of `count` arguments.
pub(crate) fn argument_texts(node: &NodeRef<'_, Flm>, count: usize) -> ArgumentTexts {
    ArgumentTexts((0..count).map(|i| node.argument_content_nodes(i).map(|nodes| plain_text_of(nodes.iter()))).collect())
}

/// Declares, for the feature that `b` builds, the extension's placing command
/// `command` with `flm-core`'s
/// [`placing_command`](flm_core::stdlib::placing::placing_command), the
/// record of a use being the plain text of each argument
/// ([`Site::record`]).
///
/// # Errors
///
/// The name of the element does not begin with the extension's stem and a
/// dot ([`ExtError::NameOutsideExtension`]), or the builder refuses a
/// declaration ([`ExtError::Core`]).
pub(crate) fn declare_placing_command(b: &mut CoreFeatureBuilder<'_>, owner: &Owner, command: PlacingCommand) -> Result<(), ExtError> {
    let PlacingCommand { element, command, args, docs } = command;
    owner.check("element", &element)?;
    let count = args.len();
    let core = CorePlacingCommand::new(element, command, args, move |node: &NodeRef<'_, Flm>| argument_texts(node, count)).docs(docs);
    placing_command(b, core).map_err(core_error)
}
