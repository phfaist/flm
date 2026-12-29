//! `ExtStage`, `flm-core`'s stage over the extension API's [`Stage`], and the
//! façades a run of it lends to the extension: [`StageCxFacade`] (what the
//! stage reads), [`StageOutFacade`] (what it writes), [`TreesTableFacade`] (a
//! rewrite's trees, read by name) and [`LoweredTreesFacade`] (a backend's
//! lowered trees, read by name). A table of any other type is answered as the
//! data that `flm-core`'s [`StageProjection`] writes for a stage.
//!
//! Every tree the façades answer is a [`TreeFacade`] over the tree's `Arc`,
//! and every node a [`NodeFacade::shared`] over it, so each owns what it
//! points at. Every table the façades answer borrows the store,
//! which lives for the whole call.

use std::borrow::Cow;
use std::sync::Arc;

use flm_core::core::data::store::StageOut as CoreStageOut;
use flm_core::core::artifact::{path_of, ArtifactNamer, ArtifactSet, NamingScope};
use flm_core::core::piece::Piece;
use flm_core::core::data::table::{TableHandle, TableRef, TableType};
use flm_core::core::plan::PlanCx;
use flm_core::core::registry::{DefinitionText, FlmRegistry};
use flm_core::core::run::StageCx as CoreStageCx;
use flm_core::core::stage::{
    Needs as CoreNeeds, Stage as CoreStage, StageDecl as CoreStageDecl, TreesTable as CoreTreesTable,
};
use flm_core::dump::json::to_json;
use flm_core::dump::project::StageProjection;
use flm_core::lang::{Flm, FlmDiagnostic, FlmOrigin, FlmSource, FlmSpan};
use flm_core::model::addr::{NodeAddr, TreeId};
use flm_core::model::names::CapName;
use flm_core::model::options::OptionRef;
use flm_core::stdlib::backends::pieces::pieces_of_tree;
use flm_core::stdlib::backends::lowering::{LoweredAddr, LoweredTree, LoweredTrees as CoreLoweredTrees, NAMER_SLOT};
use flm_core::techy::core::node::NodeTree;
use flm_core::techy::serialize::SerialValue;
use flm_core::techy::source::SourceSpan;
use serde_json::Value;

use crate::adapter::builder::RegistryFacade;
use crate::adapter::diag::ExtCondition;
use crate::adapter::names::Owner;
use crate::adapter::node::{NodeFacade, TreeFacade};
use crate::adapter::services::{self, DeclaredServices};
use crate::adapter::table::{ExtTable, LabelIdentitiesPiece, TargetIdentitiesPiece};
use crate::adapter::values::{artifact_set_to_value, check_data, diagnostic_to_core};
use crate::api::core::data::store::{StageOut, TablePiece};
use crate::adapter::tables::{AnchorsFacade, CountersFacade, FrozenTrees, Held, ParsedMetadataFacade, RefPointsFacade, RefResolutionsFacade};
use crate::api::core::data::table::{ExtTableRead, Rows, TableValue};
use flm_core::stdlib::features::numbering::Counters as CoreCounters;
use flm_core::stdlib::features::metadata::ParsedMetadata as CoreParsedMetadata;
use flm_core::stdlib::features::refpoints::RefPoints as CoreRefPoints;
use flm_core::stdlib::features::refs::{
    Anchors as CoreAnchors, LabelIdentities, RefResolutions as CoreRefResolutions, TargetIdentities,
};
use crate::api::core::registry::FlmRegistry as ExtFlmRegistry;
use crate::api::core::run::{StageCx, Trees, Walk, WalkEntry};
use crate::api::host::HostHandle;
use crate::adapter::progress::ScopeFacade;
use crate::api::progress::ProgressScope;
use crate::api::core::stage::{Needs, Scope, Stage, StageDecl, TreesTable};
use crate::api::stdlib::backends::lowering::LoweredTrees;
use crate::api::techy::error::Diagnostic;
use crate::api::techy::node::{Node, Tree};
use crate::runtime::ExtError;
use crate::adapter::durable::DurableTable;
use crate::sealed::{DurableOwner, LoweredTreesCore, Sealed, StageCxCore, Token};

/// `flm-core`'s stage over an extension's [`Stage`]: what
/// [`FeatureBuilder::stage`](crate::api::core::registry::FeatureBuilder::stage)
/// registers. The declaration and the needs were read once, when the stage
/// was registered, and are answered from that copy.
pub struct ExtStage {
    /// The extension's stage.
    pub(crate) stage: Arc<dyn Stage>,
    /// Its declaration, read at registration.
    pub(crate) decl: StageDecl,
    /// Its needs, read at registration.
    pub(crate) needs: Needs,
    /// The extension and the package that registered the stage.
    pub(crate) owner: Owner,
    /// Every table the stage writes, with the type it holds, as the
    /// registry declared it when the stage was registered.
    pub(crate) writes: Arc<[(String, WriteType)]>,
    /// The host services the package declared, which the stage's context
    /// lends ([`StageCx::host`]).
    pub(crate) services: Arc<DeclaredServices>,
}

/// The type of a table a scripted stage writes: the six a stage of an
/// extension can write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WriteType {
    /// An extension's own table ([`ExtTable`]), and a table no feature
    /// declares, which the registry then reports.
    Ext,
    /// The text of a definition's part ([`DefinitionText`]).
    DefinitionText,
    /// The files of an output ([`ArtifactSet`]).
    ArtifactSet,
    /// The content of a piece ([`Piece`]).
    Piece,
    /// The identities of the labels ([`LabelIdentities`]).
    LabelIdentities,
    /// The identities of the targets ([`TargetIdentities`]).
    TargetIdentities,
}

impl WriteType {
    /// The type `ty` a feature declared a table with, as a stage's write;
    /// `None` for a type a scripted stage cannot write.
    pub(crate) fn of(ty: Option<TableType>) -> Option<WriteType> {
        match ty {
            None => Some(WriteType::Ext),
            Some(ty) if ty == TableType::of::<ExtTable>() => Some(WriteType::Ext),
            Some(ty) if ty == TableType::of::<DefinitionText>() => Some(WriteType::DefinitionText),
            Some(ty) if ty == TableType::of::<ArtifactSet>() => Some(WriteType::ArtifactSet),
            Some(ty) if ty == TableType::of::<Piece>() => Some(WriteType::Piece),
            Some(ty) if ty == TableType::of::<LabelIdentities>() => Some(WriteType::LabelIdentities),
            Some(ty) if ty == TableType::of::<TargetIdentities>() => Some(WriteType::TargetIdentities),
            Some(_) => None,
        }
    }

    /// The type a write of `table` declared with `writes` has: [`WriteType::Ext`]
    /// for a table the list does not hold.
    fn among(writes: &[(String, WriteType)], table: &str) -> WriteType {
        writes.iter().find(|(name, _)| name == table).map_or(WriteType::Ext, |(_, ty)| *ty)
    }
}

impl CoreStage for ExtStage {
    /// The declaration read at registration. Every table the stage writes is
    /// written with the type the registry declared it with: an [`ExtTable`],
    /// a [`DefinitionText`], an [`ArtifactSet`], a [`Piece`], a
    /// [`LabelIdentities`] or a [`TargetIdentities`] (the finalizer refused any
    /// other).
    fn decl(&self) -> CoreStageDecl {
        let decl = &self.decl;
        let mut core = CoreStageDecl::new(decl.name.as_str(), decl.effect, decl.scope).docs(decl.docs.as_str());
        for capability in &decl.provides {
            core = core.provides(capability.as_str());
        }
        for table in &decl.writes {
            let name = table.as_str();
            core = match WriteType::among(&self.writes, name) {
                WriteType::Ext => core.writes(TableHandle::<ExtTable>::new(name)),
                WriteType::DefinitionText => core.writes(TableHandle::<DefinitionText>::new(name)),
                WriteType::ArtifactSet => core.writes(TableHandle::<ArtifactSet>::new(name)),
                WriteType::Piece => core.writes(TableHandle::<Piece>::new(name)),
                WriteType::LabelIdentities => core.writes(TableHandle::<LabelIdentities>::new(name)),
                WriteType::TargetIdentities => core.writes(TableHandle::<TargetIdentities>::new(name)),
            };
        }
        core
    }

    /// The needs read at registration. A table the stage reads is named by
    /// its name alone, so its type is the one the registry declared it with;
    /// a table the registry does not declare is named as an [`ExtTable`], and
    /// the plan reports it as undeclared. An option type is read by its name
    /// ([`OptionRef::named`]).
    fn needs(&self, cx: &PlanCx<'_>) -> CoreNeeds {
        let registry = cx.registry();
        let needs = &self.needs;
        let mut core = CoreNeeds::new();
        core.requires = needs.requires.iter().map(|name| CapName::from(name.as_str())).collect();
        core.reads = needs.reads.iter().map(|name| read_ref(registry, name)).collect();
        core.reads_opt = needs.reads_opt.iter().map(|name| read_ref(registry, name)).collect();
        core.after = needs.after.iter().map(|name| CapName::from(name.as_str())).collect();
        core.before = needs.before.iter().map(|name| CapName::from(name.as_str())).collect();
        core.options = needs.options.iter().map(|name| OptionRef::named(name.as_str())).collect();
        core
    }

    /// Lends the extension's stage a [`StageCxFacade`] over `cx` and a
    /// [`StageOutFacade`] over `out`, and calls it. A failure of the handler is
    /// an Error diagnostic, `flm.ext.handler-failed`, at the root of the
    /// stage's tree (for a document-scope stage, of the first tree in document
    /// order; with no tree, at an empty source of no origin); what the handler
    /// pushed before failing stays pushed.
    fn run(&self, cx: &CoreStageCx<'_>, out: &mut CoreStageOut<'_>) {
        let span = default_span(cx);
        let cx_facade = StageCxFacade::new(cx, &self.services, Arc::clone(&self.owner.durable));
        let result = {
            let mut out_facade = StageOutFacade::new(&mut *out, span.clone(), &self.writes, cx);
            self.stage.run(&cx_facade, &mut out_facade)
        };
        if let Err(error) = result {
            let handler = format!("Stage ‘{}’", self.decl.name);
            out.diags.push(FlmDiagnostic::error(ExtCondition::handler_failed(&error, &handler), span));
        }
    }
}

/// The reference a read of the table `name` declares: typed with the type the
/// registry holds for the name, or as an [`ExtTable`] when no table carries
/// it.
pub(crate) fn read_ref(registry: &FlmRegistry, name: &str) -> TableRef {
    match registry.table_named(name) {
        Some(entry) => entry.def.table_ref(),
        None => TableRef::of::<ExtTable>(name),
    }
}

/// Where a diagnostic of a stage's run stands when it names no node: the
/// root of the stage's tree for a per-tree stage; for a
/// document-scope stage, the root of the first tree of the document's content
/// in document order ([`first_content_tree`]); with no such tree, an empty
/// span over an empty source of no origin ([`nowhere`]).
pub(crate) fn default_span(cx: &CoreStageCx<'_>) -> FlmSpan {
    let tree = cx.my_tree().or_else(|| first_content_tree(cx).map(Arc::clone));
    match tree {
        Some(tree) => tree.root().span().clone(),
        None => nowhere(),
    }
}

/// The first tree of the run that is not the own tree of a piece (a tree that
/// the document lists in its own right and whose top level holds a node of
/// a piece, [`pieces_of_tree`]): the first tree of `content_trees`, found
/// without the table `flm.pieces.trees`, which the stage may not read.
fn first_content_tree<'a>(cx: &CoreStageCx<'a>) -> Option<&'a Arc<NodeTree<Flm>>> {
    let registry = cx.registry();
    let content = cx.doc().content();
    let own = |id: TreeId, tree: &NodeTree<Flm>| content.placed_at(id).is_none() && !pieces_of_tree(registry, tree).is_empty();
    cx.trees().find(|(id, tree)| !own(*id, tree)).map(|(_, tree)| tree)
}

/// An empty span over an empty source of no origin, for a report that has no
/// tree to stand at.
pub(crate) fn nowhere() -> FlmSpan {
    let source = Arc::new(FlmSource::new("").with_origin(FlmOrigin::none()));
    SourceSpan::new(&source, 0..0)
}

/// The tree id whose display text ([`TreeId`]'s `Display`) is `text`:
/// `tree#<n>` or `value#<n>`. `None` for any other text.
pub(crate) fn tree_id_of(text: &str) -> Option<TreeId> {
    let (make, index): (fn(u32) -> TreeId, &str) = match text.strip_prefix("tree#") {
        Some(index) => (TreeId::tree, index),
        None => (TreeId::value, text.strip_prefix("value#")?),
    };
    let index: u32 = index.parse().ok()?;
    // `TreeId::tree` and `TreeId::value` panic on an index with the top bit set.
    if index >= 1 << 31 {
        return None;
    }
    let id = make(index);
    // Only the display text itself names the tree (not `tree#+1`, `tree#01`).
    (id.to_string() == text).then_some(id)
}

/// The address in a lowered tree whose display text ([`LoweredAddr`]'s `Display`) is
/// `text`: `lowered:tree#<n>/<index>` or `lowered:value#<n>/<index>`. `None` for any other
/// text, and so for the text of an address in a tree of the document (`tree#<n>/<index>`).
fn lowered_addr_of(text: &str) -> Option<LoweredAddr> {
    let (tree, index) = text.strip_prefix("lowered:")?.rsplit_once('/')?;
    let addr = LoweredAddr::at(tree_id_of(tree)?, index.parse().ok()?);
    // Only the display text itself names the address (not `lowered:tree#0/+5`,
    // `lowered:tree#0/05`).
    (addr.to_string() == text).then_some(addr)
}

/// `tree`, as a tree of the extension API, sharing it.
pub(crate) fn tree_of(tree: &Arc<NodeTree<Flm>>) -> Box<dyn Tree> {
    Box::new(TreeFacade::new(Arc::clone(tree)))
}

/// An `AccessError` of the store as the extension API reports it.
fn access(error: impl std::fmt::Display) -> ExtError {
    ExtError::Core { kind: "access".to_string(), detail: error.to_string(), data: Value::Null }
}

// --- what a stage reads ------------------------------------------------------------------------

/// The extension API's [`StageCx`] over `flm-core`'s context of one stage
/// call: what [`ExtStage`] lends the extension's `run` handler.
pub struct StageCxFacade<'r, 'x> {
    cx: &'r CoreStageCx<'x>,
    services: &'r Arc<DeclaredServices>,
    /// The durable table of the stage's feature.
    durable: Arc<DurableTable>,
}

impl<'r, 'x> StageCxFacade<'r, 'x> {
    /// The façade over `cx`, lending the host services `services` and the
    /// durable table `durable`.
    pub(crate) fn new(
        cx: &'r CoreStageCx<'x>,
        services: &'r Arc<DeclaredServices>,
        durable: Arc<DurableTable>,
    ) -> StageCxFacade<'r, 'x> {
        StageCxFacade { cx, services, durable }
    }
}

impl Sealed for StageCxFacade<'_, '_> {}

impl DurableOwner for StageCxFacade<'_, '_> {
    fn durable_table(&self, _: Token) -> Arc<DurableTable> {
        Arc::clone(&self.durable)
    }
}

impl StageCxCore for StageCxFacade<'_, '_> {
    fn with_core(&self, _: Token, f: &mut dyn FnMut(&CoreStageCx<'_>)) {
        f(self.cx);
    }
}

impl StageCx for StageCxFacade<'_, '_> {
    fn scope(&self) -> Scope {
        self.cx.scope()
    }

    fn tree_id(&self) -> Option<String> {
        self.cx.tree_id().map(|id| id.to_string())
    }

    fn tree(&self, id: &str) -> Option<Box<dyn Tree>> {
        let tree = self.cx.tree(tree_id_of(id)?)?;
        Some(tree_of(&tree))
    }

    fn frozen_tree(&self, id: &str) -> Option<Box<dyn Tree>> {
        self.cx.frozen_tree(tree_id_of(id)?).map(tree_of)
    }

    fn my_tree(&self) -> Option<Box<dyn Tree>> {
        self.cx.my_tree().map(|tree| tree_of(&tree))
    }

    fn trees(&self) -> Trees {
        Trees::new(self.cx.trees().map(|(id, tree)| (id.to_string(), tree_of(tree))).collect())
    }

    fn walk(&self) -> Walk<'_> {
        let cx = self.cx;
        Walk::new(cx.walk().filter_map(move |(addr, node)| {
            // The walk answers nodes of frozen trees alone, so the tree is
            // there; a node of none would be left out rather than read.
            let tree = cx.frozen_tree(addr.tree)?;
            let node: Box<dyn Node<'_> + '_> = Box::new(NodeFacade::shared(Arc::clone(tree), node.id()));
            Some(WalkEntry { addr, node })
        }))
    }

    fn addr_of(&self, node: &dyn Node<'_>) -> Option<NodeAddr> {
        self.cx.addr(&node.core_node_ref(Token::new()))
    }

    fn get(&self, name: &str) -> Result<Option<TableValue<'_>>, ExtError> {
        let cx = self.cx;
        let Some(table) = cx.view().get_erased(name).map_err(access)? else {
            return Ok(None);
        };
        if let Ok(table) = Arc::clone(table).downcast::<CoreRefPoints>() {
            return Ok(Some(TableValue::RefPoints(Box::new(RefPointsFacade(Held::Stage { table, trees: cx })))));
        }
        if let Ok(table) = Arc::clone(table).downcast::<CoreRefResolutions>() {
            return Ok(Some(TableValue::Resolutions(Box::new(RefResolutionsFacade(Held::Stage { table, trees: cx })))));
        }
        let table: &(dyn std::any::Any + Send + Sync) = &**table;
        if let Some(table) = table.downcast_ref::<ExtTable>() {
            return Ok(Some(TableValue::Ext(Box::new(table))));
        }
        if let Some(table) = table.downcast_ref::<CoreTreesTable>() {
            return Ok(Some(TableValue::Trees(Box::new(TreesTableFacade::new(table)))));
        }
        if let Some(table) = table.downcast_ref::<CoreLoweredTrees>() {
            return Ok(Some(TableValue::Lowered(Box::new(LoweredTreesFacade::new(table)))));
        }
        if let Some(table) = table.downcast_ref::<CoreCounters>() {
            return Ok(Some(TableValue::Counters(Box::new(CountersFacade::new(table, cx, None)))));
        }
        if let Some(table) = table.downcast_ref::<CoreAnchors>() {
            return Ok(Some(TableValue::Anchors(Box::new(AnchorsFacade::new(table, cx)))));
        }
        if let Some(table) = table.downcast_ref::<CoreParsedMetadata>() {
            return Ok(Some(TableValue::Metadata(Box::new(ParsedMetadataFacade::new(Cow::Borrowed(table))))));
        }
        if let Some(set) = table.downcast_ref::<ArtifactSet>() {
            return Ok(Some(TableValue::Projection(artifact_set_read(cx, name, set)?)));
        }
        let Some(entry) = cx.registry().table_named(name) else {
            return Err(access(format_args!("the table `{name}` must be declared by a feature of the registry")));
        };
        let projection = entry.def.ty.project(table, &StageProjection::new(cx));
        Ok(Some(TableValue::Projection(projection_value(&projection)?)))
    }

    /// `cx.option_named(name)`, cloned; an [`OptionError`](flm_core::model::options::OptionError)
    /// is an [`ExtError::Core`] of kind `option`.
    fn option(&self, name: &str) -> Result<Value, ExtError> {
        self.cx.option_named(name).cloned().map_err(|error| ExtError::Core {
            kind: "option".to_string(),
            detail: error.to_string(),
            data: Value::Null,
        })
    }

    /// Over [`Services::services_by_precedence_named`](flm_core::core::services::Services::services_by_precedence_named)
    /// for a slot a script declared, its first value, as
    /// [`Services::service_named`](flm_core::core::services::Services::service_named)
    /// reads it.
    fn service(&self, name: &str) -> Result<Option<Value>, ExtError> {
        services::read_first(self.cx.services_all(), name)
    }

    /// Over [`Services::services_named`](flm_core::core::services::Services::services_named)
    /// for a slot a script declared.
    fn services(&self, name: &str) -> Result<Vec<Value>, ExtError> {
        services::read_all(self.cx.services_all(), name)
    }

    /// Over [`Services::services_by_precedence_named`](flm_core::core::services::Services::services_by_precedence_named)
    /// for a slot a script declared.
    fn services_by_precedence(&self, name: &str) -> Result<Vec<Value>, ExtError> {
        services::read_by_precedence(self.cx.services_all(), name)
    }

    fn host(&self, name: &str) -> Result<HostHandle, ExtError> {
        self.services.handle(name, self.cx.progress())
    }

    fn progress(&self) -> Box<dyn ProgressScope> {
        ScopeFacade::boxed(self.cx.progress().clone())
    }

    fn registry(&self) -> Box<dyn ExtFlmRegistry + '_> {
        Box::new(RegistryFacade { registry: self.cx.registry(), durable: Arc::clone(&self.durable) })
    }
}

/// The artifact set `set`, the table `name`, as a stage reads it
/// ([`artifact_set_to_value`]): each artifact with the path at which the host
/// writes it ([`path_of`]), computed with the naming of files the host
/// contributes to the service slot [`NAMER_SLOT`] and the scope of the run
/// ([`NamingScope::of`] over the registry and the plan's demands), as the
/// library's own stages compute the paths they write into the files. The
/// output the artifacts belong to is the first output, in the order of their
/// names, whose table is `name`; none for a table no output keeps its files
/// in. Without a naming of files, an artifact's path is its fixed path, the
/// only path known, or `null`.
///
/// # Errors
///
/// An artifact of the set refers to a file instead of holding its bytes
/// ([`ExtError::Value`]).
fn artifact_set_read(cx: &CoreStageCx<'_>, name: &str, set: &ArtifactSet) -> Result<Value, ExtError> {
    // Each artifact carries its path, so that a stage handing the files to
    // another program writes each where the links inside the files expect it;
    // `path_of` is the rule the host follows when it writes the files.
    let registry = cx.registry();
    let output = registry.outputs().find(|output| output.def.table.as_str() == name).map(|output| &output.def);
    let namer = cx.services_all().service_named::<dyn ArtifactNamer>(NAMER_SLOT);
    let scope = NamingScope::of(registry, cx.plan().demands());
    artifact_set_to_value(set, &|artifact| match namer {
        Some(namer) => Some(path_of(artifact, output, namer, &scope)),
        None => artifact.fixed_path.clone(),
    })
}

/// A table's projection as a value that crosses the boundary.
///
/// # Errors
///
/// The projection holds something that cannot cross: a number that is not a
/// 64-bit signed integer, bytes, a reserved map key ([`ExtError::Value`]).
pub(crate) fn projection_value(projection: &SerialValue) -> Result<Value, ExtError> {
    let text = to_json(projection).map_err(|error| ExtError::Value { detail: error.to_string() })?;
    let value: Value = serde_json::from_str(&text).map_err(|error| ExtError::Value { detail: error.to_string() })?;
    check_data(&value)?;
    Ok(value)
}

/// An extension's own table as the extension API reads it, borrowed from the
/// store for the call.
impl Sealed for &ExtTable {}

impl ExtTableRead for &ExtTable {
    fn items(&self) -> Rows {
        ExtTableRead::items(*self)
    }

    fn items_at(&self, addr: &NodeAddr) -> Vec<Value> {
        ExtTable::items_at(self, addr)
    }
}

/// The extension API's [`TreesTable`] over `flm-core`'s
/// [`TreesTable`](CoreTreesTable), borrowed from the store for the call: each
/// tree is answered shared with the table.
pub struct TreesTableFacade<'x> {
    table: &'x CoreTreesTable,
}

impl<'x> TreesTableFacade<'x> {
    /// The façade over `table`.
    pub(crate) fn new(table: &'x CoreTreesTable) -> TreesTableFacade<'x> {
        TreesTableFacade { table }
    }
}

impl Sealed for TreesTableFacade<'_> {}

impl TreesTable for TreesTableFacade<'_> {
    fn trees(&self) -> Trees {
        Trees::new(self.table.trees.iter().map(|(id, tree)| (id.to_string(), tree_of(tree))).collect())
    }

    fn tree(&self, id: &str) -> Option<Box<dyn Tree>> {
        self.table.trees.get(&tree_id_of(id)?).map(tree_of)
    }
}

/// The extension API's [`LoweredTrees`] over `flm-core`'s
/// [`LoweredTrees`](CoreLoweredTrees): a copy of the table, each lowered tree
/// shared with the table through its `Arc`. A copy, so that a rule's lowerer
/// can answer it as the owned read the dispatcher asks for as well.
pub struct LoweredTreesFacade {
    table: CoreLoweredTrees,
}

impl LoweredTreesFacade {
    /// The façade over a copy of `table`.
    pub(crate) fn new(table: &CoreLoweredTrees) -> LoweredTreesFacade {
        LoweredTreesFacade { table: table.clone() }
    }

    /// The lowered form of the document tree whose id's display text is `id`.
    fn get(&self, id: &str) -> Option<&LoweredTree> {
        self.lowered(tree_id_of(id)?)
    }

    /// The lowered form of the document tree `id`.
    fn lowered(&self, id: TreeId) -> Option<&LoweredTree> {
        self.table.get(id)
    }
}

impl Sealed for LoweredTreesFacade {}

impl LoweredTreesCore for LoweredTreesFacade {
    fn core_lowered(&self, _: Token) -> &CoreLoweredTrees {
        &self.table
    }
}

impl LoweredTrees for LoweredTreesFacade {
    fn trees(&self) -> Trees {
        Trees::new(self.table.trees.iter().map(|(id, lowered)| (id.to_string(), tree_of(&lowered.tree))).collect())
    }

    fn tree(&self, id: &str) -> Option<Box<dyn Tree>> {
        self.get(id).map(|lowered| tree_of(&lowered.tree))
    }

    fn requires(&self, id: &str) -> Option<Vec<String>> {
        self.get(id).map(|lowered| lowered.requires.iter().map(ToString::to_string).collect())
    }

    fn rounds(&self, id: &str) -> Option<u32> {
        self.get(id).map(|lowered| lowered.rounds)
    }

    fn node_at<'s>(&self, addr: &str) -> Option<Box<dyn Node<'s> + 's>> {
        let addr = lowered_addr_of(addr)?;
        let lowered = self.lowered(addr.tree)?;
        // As `LoweredAddr::resolve` finds it, in the façade's copy of the entries.
        let node = lowered.tree.iter_storage_order().nth(addr.index as usize)?;
        Some(Box::new(NodeFacade::shared(Arc::clone(&lowered.tree), node.id())))
    }
}

// --- what a stage writes -----------------------------------------------------------------------

/// The extension API's [`StageOut`] over `flm-core`'s collector of one stage
/// call: what [`ExtStage`] lends the extension's `run` handler.
pub struct StageOutFacade<'r, 'o> {
    out: &'r mut CoreStageOut<'o>,
    /// Where a diagnostic that names no node stands.
    span: FlmSpan,
    /// Every table the stage writes, with its type.
    writes: &'r [(String, WriteType)],
    /// The frozen trees that the stage reaches, whose nodes the items of a
    /// table name.
    trees: &'r (dyn FrozenTrees + 'r),
}

impl<'r, 'o> StageOutFacade<'r, 'o> {
    /// The façade over `out`, placing a diagnostic that names no node at
    /// `span`; the stage writes each table of `writes` with the type given
    /// beside it. An item that names a node names one of `trees`.
    pub(crate) fn new(
        out: &'r mut CoreStageOut<'o>,
        span: FlmSpan,
        writes: &'r [(String, WriteType)],
        trees: &'r (dyn FrozenTrees + 'r),
    ) -> StageOutFacade<'r, 'o> {
        StageOutFacade { out, span, writes, trees }
    }
}

impl Sealed for StageOutFacade<'_, '_> {}

impl StageOut for StageOutFacade<'_, '_> {
    fn table(&mut self, name: &str) -> Result<Box<dyn TablePiece + '_>, ExtError> {
        let trees = self.trees;
        Ok(match WriteType::among(self.writes, name) {
            WriteType::Ext => Box::new(self.out.table(TableHandle::<ExtTable>::new(name)).map_err(access)?),
            WriteType::DefinitionText => Box::new(self.out.table(TableHandle::<DefinitionText>::new(name)).map_err(access)?),
            WriteType::ArtifactSet => Box::new(self.out.table(TableHandle::<ArtifactSet>::new(name)).map_err(access)?),
            WriteType::Piece => {
                return Err(ExtError::Argument {
                    method: "table".to_string(),
                    detail: format!("Invalid table ‘{name}’: the content of a piece must be written with ‘piece’"),
                });
            }
            WriteType::LabelIdentities => {
                let table = self.out.table(TableHandle::<LabelIdentities>::new(name)).map_err(access)?;
                Box::new(LabelIdentitiesPiece { table, trees })
            }
            WriteType::TargetIdentities => {
                let table = self.out.table(TableHandle::<TargetIdentities>::new(name)).map_err(access)?;
                Box::new(TargetIdentitiesPiece { table, trees })
            }
        })
    }

    /// The tree's `Arc`, shared, as the content of the piece `name`; a
    /// write the stage did not declare, or of another type, is `flm-core`'s
    /// own refusal.
    fn piece(&mut self, name: &str, content: &dyn Tree) -> Result<(), ExtError> {
        let piece = self.out.table(TableHandle::<Piece>::new(name)).map_err(access)?;
        piece.content = Some(content.shared(Token::new()));
        Ok(())
    }

    fn diags(&mut self, diagnostic: Diagnostic) -> Result<(), ExtError> {
        let diagnostic = diagnostic_to_core(diagnostic, self.span.clone())?;
        self.out.diags.push(diagnostic);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tree_id_is_read_from_its_display_text_alone() {
        assert_eq!(tree_id_of("tree#0"), Some(TreeId::tree(0)));
        assert_eq!(tree_id_of("value#12"), Some(TreeId::value(12)));
        for text in ["tree#", "tree#+1", "tree#01", "tree#-1", "tree#2147483648", "value#4294967296", "tree 1", ""] {
            assert_eq!(tree_id_of(text), None, "{text}");
        }
    }

    #[test]
    fn a_report_with_no_tree_stands_at_an_empty_source_of_no_origin() {
        let span = nowhere();
        assert_eq!(span.range(), 0..0);
        assert_eq!(span.source().origin(), &FlmOrigin::none());
    }
}
