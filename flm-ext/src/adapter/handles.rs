//! Handles: what a handler in a scripting language holds in place of a Rust
//! reference.
//!
//! A handler runs inside an `flm-core` call that lends it objects with
//! lifetimes: the use site and the expander during an expansion, the context
//! and the output during a stage's run, the builder during `register`. Rust
//! code against the extension API receives them as `&dyn Node`, `&mut dyn
//! Expander` and so on. A script object cannot carry a lifetime, so a binding
//! lends each object as a [`Handle`]: an index into a [`CallTable`] that lives
//! for one call.
//!
//! A handle is valid in the call that lent it, while that call is the
//! innermost running one: a binding keeps a stack of tables and hands the
//! innermost one to [`dispatch::call`](crate::adapter::dispatch::call), so a
//! handle of a finished or of an outer call is
//! [`ExtError::StaleHandle`].
//!
//! The free functions of the extension API are dispatched on *module handles*
//! ([`module_handle`]), which are valid in every call.
//!
//! # Traversals and sequences
//!
//! A method that returns many items lends them as one entry, so that the
//! number of handles a call creates does not grow with the document:
//!
//! - A *traversal* (the entries [`Entry::Walk`], [`Entry::Descendants`] and
//!   [`Entry::Trees`]) is a [`TraversalEntry`]: the iterator the typed API
//!   returned, at the position of its last pull. A binding pulls the items in
//!   groups, and each item of a group is lent as an entry of its own.
//! - A *sequence* (the entries [`Entry::Rows`], [`Entry::Sites`],
//!   [`Entry::RefPointRecords`], [`Entry::SiteResolutions`], [`Entry::Nodes`]
//!   and [`Entry::StagedNodes`]) is the list the typed API returned, kept
//!   whole ([`SequenceEntry`] for nodes and staged nodes). A binding reads an
//!   item by its index or pulls the items in groups from an index; each site,
//!   node or staged node read is lent as an entry of its own, a row is copied
//!   as data, and the record of a reference point or a resolution is answered
//!   as data whose nodes and trees are lent. A sequence passed back as an
//!   argument is read from its entry.
//!
//! An item stays in the table, as every entry does, until the call ends.

use std::sync::Arc;

use flm_core::model::addr::NodeAddr;
use flm_core::techy::core::node::NodeId;

use crate::adapter::durable::DurableTable;
use crate::api;
use crate::runtime::ExtError;
use crate::sealed::Token;

/// A handle: which table lent it (`call`), what it is (`kind`), where
/// (`index`). Its serde form is the map `{"kind", "call", "index"}`; across a
/// JSON binding a handle is written `{"@handle": {"kind", "call", "index"}}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Handle {
    /// What the handle stands for.
    pub kind: HandleKind,
    /// The number of the call whose table lent it; 0 for a module handle.
    pub call: u64,
    /// Its position in that table, or in [`MODULE_PATHS`] for a module handle.
    pub index: u32,
}

/// Every kind of object a handle may stand for: one variant per façade trait
/// of the extension API, the objects a binding lends *into* the table (a
/// [`Stage`](api::core::stage::Stage) or an
/// [`Expand`](api::lang::rewrites::userdefs::Expand) or a
/// [`Lower`](api::core::lowering::Lower) of its own, a
/// [`LoweringRule`](api::core::lowering::LoweringRule) or an
/// [`ElementDef`](api::lang::mint::ElementDef) a constructor or a helper
/// produced), and the module handles the free functions dispatch on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandleKind {
    /// A [`FeatureBuilder`](api::core::registry::FeatureBuilder).
    FeatureBuilder,
    /// A [`StageCx`](api::core::run::StageCx).
    StageCx,
    /// A [`StageOut`](api::core::data::store::StageOut).
    StageOut,
    /// A [`TablePiece`](api::core::data::store::TablePiece).
    TablePiece,
    /// An [`ExtTableRead`](api::core::data::table::ExtTableRead).
    ExtTableRead,
    /// A [`TreesTable`](api::core::stage::TreesTable).
    TreesTable,
    /// A [`Node`](api::techy::node::Node).
    Node,
    /// A [`KeyVals`](api::techy::extract::KeyVals).
    KeyVals,
    /// A [`KeyValEntry`](api::techy::extract::KeyValEntry).
    KeyValEntry,
    /// A [`ParsedKeyVals`](api::techy::extract::ParsedKeyVals).
    ParsedKeyVals,
    /// A [`ParsedKeyValEntry`](api::techy::extract::ParsedKeyValEntry).
    ParsedKeyValEntry,
    /// A [`ParsedKeyValValue`](api::techy::extract::ParsedKeyValValue).
    ParsedKeyValValue,
    /// An [`ExpandCx`](api::lang::rewrites::userdefs::ExpandCx).
    ExpandCx,
    /// An [`Expander`](api::lang::rewrites::userdefs::Expander).
    Expander,
    /// A [`UserDefinition`](api::lang::rewrites::userdefs::UserDefinition).
    UserDefinition,
    /// A [`DefinitionData`](api::stdlib::features::userdefs::DefinitionData).
    DefinitionData,
    /// A [`ModeVariant`](api::lang::rewrites::userdefs::ModeVariant).
    ModeVariant,
    /// A [`CompiledTemplate`](api::lang::rewrites::userdefs::CompiledTemplate).
    CompiledTemplate,
    /// A [`PlaceholderBindings`](api::lang::rewrites::userdefs::PlaceholderBindings).
    PlaceholderBindings,
    /// A [`Staged`](api::lang::rewrites::userdefs::Staged) node.
    Staged,
    /// A [`Stage`](api::core::stage::Stage) the binding lent in.
    Stage,
    /// An [`Expand`](api::lang::rewrites::userdefs::Expand) the binding lent in.
    Expand,
    /// A [`LoweringRule`](api::core::lowering::LoweringRule) a constructor
    /// or a helper made.
    LoweringRule,
    /// A [`LowerCx`](api::core::lowering::LowerCx).
    LowerCx,
    /// A [`Lowerer`](api::core::lowering::Lowerer).
    Lowerer,
    /// A [`Lower`](api::core::lowering::Lower) the binding lent in.
    Lower,
    /// An [`ElementDef`](api::lang::mint::ElementDef) a helper made.
    ElementDef,
    /// A [`RewriteStage`](api::core::stage::RewriteStage) the binding lent in.
    RewriteStage,
    /// A [`RewriteCx`](api::core::run::RewriteCx).
    RewriteCx,
    /// A [`Restager`](api::techy::transform::Restager).
    Restager,
    /// A [`RestagedArgument`](api::techy::transform::RestagedArgument) bundle.
    RestagedArgument,
    /// A [`RestagedSlot`](api::techy::transform::RestagedSlot) bundle.
    RestagedSlot,
    /// A [`LoweredTrees`](api::stdlib::backends::lowering::LoweredTrees)
    /// table, read.
    LoweredTrees,
    /// A [`LibraryStage`](api::core::registry::LibraryStage) a constructor
    /// made ([`LoweringStage::new`](api::stdlib::backends::lowering::LoweringStage::new)).
    LibraryStage,
    /// A [`HostService`](api::host::HostService).
    HostService,
    /// A [`Files`](api::host::Files) service.
    Files,
    /// A [`CitationProvider`](api::stdlib::features::citations::CitationProvider)
    /// the binding lent in.
    CitationProvider,
    /// A [`CitationEntry`](api::stdlib::features::citations::CitationEntry).
    CitationEntry,
    /// A [`ProviderCx`](api::stdlib::features::citations::ProviderCx).
    ProviderCx,
    /// A [`TemplateModule`](api::stdlib::features::compose::TemplateModule)
    /// the binding lent in.
    TemplateModule,
    /// A [`TemplateCx`](api::stdlib::features::compose::TemplateCx).
    TemplateCx,
    /// The module `api::<path>`, on which its free functions are dispatched
    /// (one of [`MODULE_PATHS`]). Module handles are not lent:
    /// `Handle { kind: Module, call: 0, index: <position in MODULE_PATHS> }` is
    /// valid in every call.
    Module,
    /// A [`Referenceable`](api::model::aspects::Referenceable) the binding
    /// lent in.
    Referenceable,
    /// A [`Sectioning`](api::model::aspects::Sectioning) the binding lent in.
    Sectioning,
    /// A [`BuiltLang`](api::lang::BuiltLang).
    BuiltLang,
    /// An [`FlmDiagnostics`](api::lang::FlmDiagnostics).
    FlmDiagnostics,
    /// A [`PlaceholderFunction`](api::lang::rewrites::userdefs::PlaceholderFunction)
    /// the binding lent in.
    PlaceholderFunction,
    /// A [`LateInit`](api::core::registry::LateInit) the binding lent in.
    LateInit,
    /// A [`Finalizer`](api::core::registry::Finalizer) the binding lent in.
    Finalizer,
    /// An [`AssemblyStage`](api::core::assembly::AssemblyStage) the binding
    /// lent in.
    AssemblyStage,
    /// An [`AssemblyCx`](api::core::assembly::AssemblyCx).
    AssemblyCx,
    /// An [`AssemblyOut`](api::core::assembly::AssemblyOut).
    AssemblyOut,
    /// A [`Site`](api::core::assembly::Site).
    Site,
    /// A [`Fragment`](api::model::doc::Fragment).
    Fragment,
    /// An [`FlmRegistry`](api::core::registry::FlmRegistry).
    FlmRegistry,
    /// A [`PieceDecl`](api::core::piece::PieceDecl).
    PieceDecl,
    /// A [`BuildPieceNode`](api::core::piece::BuildPieceNode) the binding
    /// lent in.
    BuildPieceNode,
    /// A [`PieceCommand`](api::stdlib::backends::pieces::PieceCommand).
    PieceCommand,
    /// A [`ShowsPieces`](api::stdlib::backends::pieces::ShowsPieces) the
    /// binding lent in.
    ShowsPieces,
    /// A [`PieceUse`](api::stdlib::backends::pieces::PieceUse).
    PieceUse,
    /// A [`Counters`](api::stdlib::features::numbering::Counters) table.
    Counters,
    /// A [`RefPoints`](api::stdlib::features::refpoints::RefPoints) table.
    RefPoints,
    /// An [`Anchors`](api::stdlib::features::refs::Anchors) table.
    Anchors,
    /// A [`RefResolutions`](api::stdlib::features::refs::RefResolutions)
    /// table.
    RefResolutions,
    /// A [`ParsedMetadata`](api::stdlib::features::metadata::ParsedMetadata)
    /// table.
    ParsedMetadata,
    /// A [`TemplateLanguage`](api::lang::rewrites::userdefs::TemplateLanguage),
    /// resolved for the call from its durable token.
    TemplateLanguage,
    /// A [`ValueBindings`](api::lang::rewrites::userdefs::ValueBindings).
    ValueBindings,
    /// A [`Tree`](api::techy::node::Tree).
    Tree,
    /// A [`ProgressScope`](api::progress::ProgressScope).
    ProgressScope,
    /// A [`Pending`](api::progress::Pending) row.
    Pending,
    /// A [`Task`](api::progress::Task).
    Task,
    /// A [`Counted`](api::progress::Counted) row.
    Counted,
    /// A [`Walk`](api::core::run::Walk), a traversal.
    Walk,
    /// A [`Descendants`](api::techy::node::Descendants), a traversal.
    Descendants,
    /// A [`Trees`](api::core::run::Trees), a traversal.
    Trees,
    /// The [`Rows`](api::core::data::table::Rows) of an extension's table, a
    /// sequence.
    Rows,
    /// The [`Sites`](api::core::assembly::Sites) of an assembly stage, a
    /// sequence.
    Sites,
    /// The [`RefPointRecords`](api::stdlib::features::refpoints::RefPointRecords)
    /// of a table of reference points, a sequence.
    RefPointRecords,
    /// The [`SiteResolutions`](api::stdlib::features::refs::SiteResolutions)
    /// of a document, a sequence.
    SiteResolutions,
    /// A list of nodes that a method answered (a node's children, an
    /// argument's nodes, a body, …), a sequence.
    Nodes,
    /// A list of staged nodes that a method answered (what a lowerer, a
    /// restager or an expander staged), a sequence.
    StagedNodes,
}

impl HandleKind {
    /// The kind's name, as its serde form writes it (`feature_builder`,
    /// `key_val_entry`, …).
    pub fn name(self) -> &'static str {
        match self {
            HandleKind::FeatureBuilder => "feature_builder",
            HandleKind::StageCx => "stage_cx",
            HandleKind::StageOut => "stage_out",
            HandleKind::TablePiece => "table_piece",
            HandleKind::ExtTableRead => "ext_table_read",
            HandleKind::TreesTable => "trees_table",
            HandleKind::Node => "node",
            HandleKind::KeyVals => "key_vals",
            HandleKind::KeyValEntry => "key_val_entry",
            HandleKind::ParsedKeyVals => "parsed_key_vals",
            HandleKind::ParsedKeyValEntry => "parsed_key_val_entry",
            HandleKind::ParsedKeyValValue => "parsed_key_val_value",
            HandleKind::ExpandCx => "expand_cx",
            HandleKind::Expander => "expander",
            HandleKind::UserDefinition => "user_definition",
            HandleKind::DefinitionData => "definition_data",
            HandleKind::ModeVariant => "mode_variant",
            HandleKind::CompiledTemplate => "compiled_template",
            HandleKind::PlaceholderBindings => "placeholder_bindings",
            HandleKind::Staged => "staged",
            HandleKind::Stage => "stage",
            HandleKind::Expand => "expand",
            HandleKind::LoweringRule => "lowering_rule",
            HandleKind::LowerCx => "lower_cx",
            HandleKind::Lowerer => "lowerer",
            HandleKind::Lower => "lower",
            HandleKind::ElementDef => "element_def",
            HandleKind::RewriteStage => "rewrite_stage",
            HandleKind::RewriteCx => "rewrite_cx",
            HandleKind::Restager => "restager",
            HandleKind::RestagedArgument => "restaged_argument",
            HandleKind::RestagedSlot => "restaged_slot",
            HandleKind::LoweredTrees => "lowered_trees",
            HandleKind::LibraryStage => "library_stage",
            HandleKind::HostService => "host_service",
            HandleKind::Files => "files",
            HandleKind::CitationProvider => "citation_provider",
            HandleKind::CitationEntry => "citation_entry",
            HandleKind::ProviderCx => "provider_cx",
            HandleKind::TemplateModule => "template_module",
            HandleKind::TemplateCx => "template_cx",
            HandleKind::Module => "module",
            HandleKind::Referenceable => "referenceable",
            HandleKind::Sectioning => "sectioning",
            HandleKind::BuiltLang => "built_lang",
            HandleKind::FlmDiagnostics => "flm_diagnostics",
            HandleKind::PlaceholderFunction => "placeholder_function",
            HandleKind::LateInit => "late_init",
            HandleKind::Finalizer => "finalizer",
            HandleKind::AssemblyStage => "assembly_stage",
            HandleKind::AssemblyCx => "assembly_cx",
            HandleKind::AssemblyOut => "assembly_out",
            HandleKind::Site => "site",
            HandleKind::Fragment => "fragment",
            HandleKind::FlmRegistry => "flm_registry",
            HandleKind::PieceDecl => "piece_decl",
            HandleKind::BuildPieceNode => "build_piece_node",
            HandleKind::PieceCommand => "piece_command",
            HandleKind::ShowsPieces => "shows_pieces",
            HandleKind::PieceUse => "piece_use",
            HandleKind::Counters => "counters",
            HandleKind::RefPoints => "ref_points",
            HandleKind::Anchors => "anchors",
            HandleKind::RefResolutions => "ref_resolutions",
            HandleKind::ParsedMetadata => "parsed_metadata",
            HandleKind::TemplateLanguage => "template_language",
            HandleKind::ValueBindings => "value_bindings",
            HandleKind::Tree => "tree",
            HandleKind::ProgressScope => "progress_scope",
            HandleKind::Pending => "pending",
            HandleKind::Task => "task",
            HandleKind::Counted => "counted",
            HandleKind::Walk => "walk",
            HandleKind::Descendants => "descendants",
            HandleKind::Trees => "trees",
            HandleKind::Rows => "rows",
            HandleKind::Sites => "sites",
            HandleKind::RefPointRecords => "ref_point_records",
            HandleKind::SiteResolutions => "site_resolutions",
            HandleKind::Nodes => "nodes",
            HandleKind::StagedNodes => "staged_nodes",
        }
    }
}

/// The list is generated from the sources under `src/api/`.
pub use crate::adapter::generated::MODULE_PATHS;

/// The handle of the module at `path` (one of [`MODULE_PATHS`]), or `None` for
/// another path.
pub fn module_handle(path: &str) -> Option<Handle> {
    let index = MODULE_PATHS.iter().position(|candidate| *candidate == path)?;
    Some(Handle { kind: HandleKind::Module, call: 0, index: u32::try_from(index).ok()? })
}

/// The table of one call. It is created on the stack of the binding's
/// [`ExtRuntime::register`](crate::ExtRuntime::register),
/// [`Stage::run`](api::core::stage::Stage::run),
/// [`Expand::expand`](api::lang::rewrites::userdefs::Expand::expand) or
/// [`Lower::lower`](api::core::lowering::Lower::lower) or
/// [`RewriteStage::restage`](api::core::stage::RewriteStage::restage) or
/// [`AssemblyStage::assemble`](api::core::assembly::AssemblyStage::assemble)
/// implementation (and of a citation provider's or a template module's calls),
/// filled with the objects that call lends, extended by the dispatcher when a
/// method answers a new object, and dropped when the handler returns, which
/// ends every handle of the call. `'c` is the call's lifetime: nothing in the
/// table outlives the Rust frame that owns the table.
///
/// The table also holds the durable table of the running handler's feature
/// ([`durable`](CallTable::durable)), taken from the first façade lent that
/// carries one (the builder, a stage's or an assembly stage's context, the
/// expander, the lowerer, a late-initialization hook's language): a durable
/// token passed to the dispatcher is resolved against it.
pub struct CallTable<'c> {
    call: u64,
    entries: Vec<Entry<'c>>,
    durable: Option<Arc<DurableTable>>,
}

/// One lent object. Objects lent by the adapter are references; objects the
/// dispatcher creates while answering a method (a child node, a key-value list,
/// a template) or that the binding lends in (a stage object) are owned, or
/// record how to ask for the object again (a table piece).
///
/// The ownership principle: every object lent into the table is
/// owned, or borrows only something that lives for the whole call outside the
/// table (the objects the adapter lent at the start). An object answered by a
/// method owns what it points at, never a borrow of the entry it was asked on,
/// since such a borrow would borrow the table itself.
pub enum Entry<'c> {
    /// The builder lent to `register`.
    Builder(&'c mut dyn api::core::registry::FeatureBuilder),
    /// The context lent to a stage's `run`.
    StageCx(&'c dyn api::core::run::StageCx),
    /// The output lent to a stage's `run`.
    StageOut(&'c mut dyn api::core::data::store::StageOut),
    /// A piece of a table the stage writes, recorded as how to ask for it
    /// again: [`StageOut::table`](api::core::data::store::StageOut::table)
    /// answers a borrow of the output, which cannot be lent into the table
    /// that holds the output, so the dispatcher resolves
    /// `out.table(&name)?` anew on every call on the piece.
    TablePiece {
        /// The handle of the [`StageOut`](api::core::data::store::StageOut)
        /// entry the piece belongs to.
        out: Handle,
        /// The name of the table, as passed to `StageOut::table`.
        name: String,
    },
    /// A table of an extension's own, read.
    ExtTableRead(Box<dyn api::core::data::table::ExtTableRead + 'c>),
    /// A table of a rewrite's trees, read.
    TreesTable(Box<dyn api::core::stage::TreesTable + 'c>),
    /// A node.
    Node(Box<dyn api::techy::node::Node<'c> + 'c>),
    /// A key-value list read from content that the extension split itself.
    KeyVals(Box<dyn api::techy::extract::KeyVals<'c> + 'c>),
    /// An entry of such a list.
    KeyValEntry(Box<dyn api::techy::extract::KeyValEntry<'c> + 'c>),
    /// A key-value list of a parsed tree.
    ParsedKeyVals(Box<dyn api::techy::extract::ParsedKeyVals<'c> + 'c>),
    /// An entry of a key-value list of a parsed tree.
    ParsedKeyValEntry(Box<dyn api::techy::extract::ParsedKeyValEntry<'c> + 'c>),
    /// The value of an entry of a key-value list of a parsed tree.
    ParsedKeyValValue(Box<dyn api::techy::extract::ParsedKeyValValue<'c> + 'c>),
    /// The context lent to an expansion hook.
    ExpandCx(&'c mut dyn api::lang::rewrites::userdefs::ExpandCx),
    /// The expander lent to an expansion hook.
    Expander(&'c mut dyn api::lang::rewrites::userdefs::Expander),
    /// A user definition.
    UserDefinition(api::lang::rewrites::userdefs::UserDefinition),
    /// An entry of a map of definitions, read from data.
    DefinitionData(api::stdlib::features::userdefs::DefinitionData),
    /// A definition's variant for one mode.
    ModeVariant(Box<dyn api::lang::rewrites::userdefs::ModeVariant + 'c>),
    /// A compiled template.
    CompiledTemplate(Box<dyn api::lang::rewrites::userdefs::CompiledTemplate + 'c>),
    /// The bindings of a use site.
    PlaceholderBindings(Box<dyn api::lang::rewrites::userdefs::PlaceholderBindings + 'c>),
    /// A staged node.
    Staged(api::lang::rewrites::userdefs::Staged),
    /// A stage object the binding lent in.
    Stage(Arc<dyn api::core::stage::Stage>),
    /// An expansion hook the binding lent in.
    Expand(Arc<dyn api::lang::rewrites::userdefs::Expand>),
    /// A lowering rule a constructor or a helper made.
    LoweringRule(api::core::lowering::LoweringRule),
    /// The context lent to a rule's body.
    LowerCx(&'c mut dyn api::core::lowering::LowerCx),
    /// The lowerer lent to a rule's body.
    Lowerer(&'c mut dyn api::core::lowering::Lowerer),
    /// A rule's body the binding lent in.
    Lower(Arc<dyn api::core::lowering::Lower>),
    /// An element declaration a helper made.
    ElementDef(api::lang::mint::ElementDef),
    /// A rewrite stage's handler the binding lent in.
    RewriteStage(Arc<dyn api::core::stage::RewriteStage>),
    /// The context lent to a rewrite stage's handler.
    RewriteCx(&'c dyn api::core::run::RewriteCx),
    /// The restager lent to a rewrite stage's handler.
    Restager(&'c mut dyn api::techy::transform::Restager),
    /// A restaged argument a restager's method answered.
    RestagedArgument(Box<dyn api::techy::transform::RestagedArgument>),
    /// A restaged slot a restager's method answered.
    RestagedSlot(Box<dyn api::techy::transform::RestagedSlot>),
    /// A table of a backend's lowered trees, read.
    LoweredTrees(Box<dyn api::stdlib::backends::lowering::LoweredTrees + 'c>),
    /// A stage of the library a constructor made.
    LibraryStage(api::core::registry::LibraryStage),
    /// A host service the package declared, lent by
    /// [`StageCx::host`](api::core::run::StageCx::host).
    HostService(Box<dyn api::host::HostService>),
    /// The `files` host service, lent by
    /// [`StageCx::host`](api::core::run::StageCx::host).
    Files(Box<dyn api::host::Files>),
    /// A citation provider the binding lent in.
    CitationProvider(Arc<dyn api::stdlib::features::citations::CitationProvider>),
    /// A citation entry a provider's context made.
    CitationEntry(Box<dyn api::stdlib::features::citations::CitationEntry>),
    /// The context lent to a citation provider's call.
    ProviderCx(&'c dyn api::stdlib::features::citations::ProviderCx),
    /// A template module the binding lent in.
    TemplateModule(Arc<dyn api::stdlib::features::compose::TemplateModule>),
    /// The context lent to a template module's `files` or `render`.
    TemplateCx(&'c dyn api::stdlib::features::compose::TemplateCx),
    /// A reference-points aspect the binding lent in.
    Referenceable(Arc<dyn api::model::aspects::Referenceable>),
    /// A sectioning aspect the binding lent in.
    Sectioning(Arc<dyn api::model::aspects::Sectioning>),
    /// The built language: lent to a late-initialization hook, or answered
    /// by a lowerer's or an expander's `lang()`.
    BuiltLang(LangEntry<'c>),
    /// The diagnostics lent to a late-initialization hook.
    FlmDiagnostics(&'c mut dyn api::lang::FlmDiagnostics),
    /// A placeholder function the binding lent in.
    PlaceholderFunction(Arc<dyn api::lang::rewrites::userdefs::PlaceholderFunction>),
    /// A late-initialization hook the binding lent in.
    LateInit(Arc<dyn api::core::registry::LateInit>),
    /// A finalizer the binding lent in.
    Finalizer(Arc<dyn api::core::registry::Finalizer>),
    /// An assembly stage the binding lent in.
    AssemblyStage(Arc<dyn api::core::assembly::AssemblyStage>),
    /// The context lent to an assembly stage's `assemble`.
    AssemblyCx(&'c dyn api::core::assembly::AssemblyCx),
    /// The output lent to an assembly stage's `assemble`.
    AssemblyOut(&'c mut dyn api::core::assembly::AssemblyOut),
    /// A site that an assembly stage's sites answered.
    Site(Box<dyn api::core::assembly::Site>),
    /// A fragment that a parse or a constructor answered.
    Fragment(api::model::doc::Fragment),
    /// A registry that a context answered, or that the binding lent to a
    /// handler.
    FlmRegistry(Box<dyn api::core::registry::FlmRegistry + 'c>),
    /// The declaration of a piece that a constructor answered.
    PieceDecl(api::core::piece::PieceDecl),
    /// The object that builds a piece's node, which the binding lent in.
    BuildPieceNode(Arc<dyn api::core::piece::BuildPieceNode>),
    /// The declaration of a command that places pieces, which a constructor
    /// answered.
    PieceCommand(api::stdlib::backends::pieces::PieceCommand),
    /// The object of a command that places pieces, which the binding lent
    /// in.
    ShowsPieces(Arc<dyn api::stdlib::backends::pieces::ShowsPieces>),
    /// The use lent to the object of a command that places pieces.
    PieceUse(&'c mut dyn api::stdlib::backends::pieces::PieceUse),
    /// The counters table a stage's context or a rule's lowerer answered.
    Counters(TableEntry<Box<dyn api::stdlib::features::numbering::Counters + 'c>>),
    /// The table of the reference points a stage's context or a rule's
    /// lowerer answered.
    RefPoints(TableEntry<Box<dyn api::stdlib::features::refpoints::RefPoints + 'c>>),
    /// The anchors table a stage's context or a rule's lowerer answered.
    Anchors(TableEntry<Box<dyn api::stdlib::features::refs::Anchors + 'c>>),
    /// The resolutions table a stage's context or a rule's lowerer answered.
    RefResolutions(TableEntry<Box<dyn api::stdlib::features::refs::RefResolutions + 'c>>),
    /// The table of the parsed texts of the metadata, read.
    ParsedMetadata(Box<dyn api::stdlib::features::metadata::ParsedMetadata + 'c>),
    /// A template language, resolved from its durable token.
    TemplateLanguage(api::lang::rewrites::userdefs::TemplateLanguage),
    /// Value bindings.
    ValueBindings(api::lang::rewrites::userdefs::ValueBindings),
    /// A tree, shared.
    Tree(Box<dyn api::techy::node::Tree>),
    /// The scope of a row of the progress sheet, lent by a context's
    /// `progress()` or by a running row's `scope()`.
    ProgressScope(Box<dyn api::progress::ProgressScope>),
    /// A row the handler declared.
    Pending(Box<dyn api::progress::Pending>),
    /// A row the handler started, with nothing to count.
    Task(Box<dyn api::progress::Task>),
    /// A row the handler started with a count.
    Counted(Box<dyn api::progress::Counted>),
    /// The walk a stage's context answered, at the position of its last
    /// pull.
    Walk(TraversalEntry<api::core::run::Walk<'c>>),
    /// The descendants a node answered, at the position of their last pull.
    Descendants(TraversalEntry<api::techy::node::Descendants<'c>>),
    /// The trees a context or a table answered, at the position of their
    /// last pull.
    Trees(TraversalEntry<api::core::run::Trees>),
    /// The rows of an extension's table that a reader answered.
    Rows(api::core::data::table::Rows),
    /// The sites that an assembly stage's context answered.
    Sites(api::core::assembly::Sites),
    /// The records that a table of the reference points answered.
    RefPointRecords(api::stdlib::features::refpoints::RefPointRecords),
    /// The reference sites with their resolutions that a resolutions table
    /// answered.
    SiteResolutions(api::stdlib::features::refs::SiteResolutions),
    /// A list of nodes that a method answered.
    Nodes(SequenceEntry<Box<dyn api::techy::node::Node<'c> + 'c>>),
    /// A list of staged nodes that a method answered.
    StagedNodes(SequenceEntry<api::lang::rewrites::userdefs::Staged>),
}

/// The built language in the call's table: lent, as a late-initialization
/// hook is given it, or recorded as the lowerer or the expander that answered
/// it: the façade `lang()` answers borrows the lowerer or the expander, which
/// cannot be lent beside it, so the dispatcher asks for it again on every use
/// (as a table a rule's lowerer answered, [`TableEntry::Recorded`]).
pub enum LangEntry<'c> {
    /// The façade itself.
    Lent(&'c dyn api::lang::BuiltLang),
    /// The handle of the [`Lowerer`](api::core::lowering::Lowerer), the
    /// [`Expander`](api::lang::rewrites::userdefs::Expander) or the
    /// [`FlmRegistry`](api::core::registry::FlmRegistry) entry whose `lang()`
    /// answers it.
    Of(Handle),
}

/// A table façade in the call's table: lent, as a stage's context answers
/// it, or recorded as how to ask for it again, as a rule's lowerer answers
/// it: the façade borrows the lowerer, which cannot be lent beside it, so
/// the dispatcher resolves `lowerer.get(&name)` anew on every call on it.
pub enum TableEntry<T> {
    /// The façade itself.
    Lent(T),
    /// How to ask for the façade again.
    Recorded {
        /// The handle of the [`Lowerer`](api::core::lowering::Lowerer) entry
        /// that answered the table.
        lowerer: Handle,
        /// The table's name, as passed to `get`.
        name: String,
    },
}

/// A traversal in the call's table: the traversal at the position of its
/// last pull, and a copy of the items that pull answered, which a binding
/// may have pulled without handing them over to the extension. A
/// restriction of the traversal (its crate-internal `rest`) starts from
/// those the binding has not handed over, so that it filters every item the
/// extension has not been handed yet.
pub struct TraversalEntry<T: Iterator> {
    /// The traversal; `None` once a restriction took it.
    traversal: Option<T>,
    /// A copy of the items of the last pull, in order.
    kept: Vec<T::Item>,
}

/// A traversal that a [`TraversalEntry`] can hold: how to copy one of its
/// items, and how to make the traversal of given items followed by those of
/// a traversal.
pub(crate) trait Resumable: Iterator + Sized {
    /// A copy of `item`.
    fn copy(item: &Self::Item) -> Self::Item;

    /// The traversal of `items`, in order, then of the items of `rest`.
    fn resumed(items: Vec<Self::Item>, rest: Option<Self>) -> Self;
}

impl<'a> Resumable for api::core::run::Walk<'a> {
    fn copy(entry: &Self::Item) -> Self::Item {
        api::core::run::WalkEntry { addr: entry.addr, node: entry.node.clone_box(Token::new()) }
    }

    fn resumed(items: Vec<Self::Item>, rest: Option<Self>) -> Self {
        api::core::run::Walk::new(items.into_iter().chain(rest.into_iter().flatten()))
    }
}

impl<'t> Resumable for api::techy::node::Descendants<'t> {
    fn copy(node: &Self::Item) -> Self::Item {
        node.clone_box(Token::new())
    }

    fn resumed(items: Vec<Self::Item>, rest: Option<Self>) -> Self {
        api::techy::node::Descendants::new(items.into_iter().chain(rest.into_iter().flatten()))
    }
}

impl Resumable for api::core::run::Trees {
    fn copy((id, tree): &Self::Item) -> Self::Item {
        (id.clone(), tree.clone_box(Token::new()))
    }

    fn resumed(items: Vec<Self::Item>, rest: Option<Self>) -> Self {
        api::core::run::Trees::new(items.into_iter().chain(rest.into_iter().flatten()).collect())
    }
}

impl<T: Iterator> TraversalEntry<T> {
    /// The entry of `traversal`, nothing pulled yet.
    pub(crate) fn new(traversal: T) -> TraversalEntry<T>
    where
        T: Resumable,
    {
        TraversalEntry { traversal: Some(traversal), kept: Vec::new() }
    }

    /// The next items of the traversal, at most `max`, fewer only at the
    /// end; the entry keeps a copy of them in place of those of the pull
    /// before.
    pub(crate) fn pull(&mut self, max: usize) -> Vec<T::Item>
    where
        T: Resumable,
    {
        let group: Vec<T::Item> = match &mut self.traversal {
            Some(traversal) => traversal.take(max).collect(),
            None => Vec::new(),
        };
        self.kept = group.iter().map(T::copy).collect();
        group
    }

    /// The traversal of the last `unhanded` items of the last pull (all of
    /// them when it answered fewer than `unhanded`), in order, then of the
    /// items not pulled yet: what a restriction filters, when the binding
    /// has handed over all but `unhanded` items of its last group. The entry
    /// is left with no item and no copy.
    ///
    /// A kept item is lent a second time when the restricted traversal is
    /// pulled, if it matches: at most one group per restriction, and only
    /// when a traversal the extension started is restricted.
    pub(crate) fn rest(&mut self, unhanded: usize) -> T
    where
        T: Resumable,
    {
        let kept = std::mem::take(&mut self.kept);
        let handed = kept.len().saturating_sub(unhanded);
        T::resumed(kept.into_iter().skip(handed).collect(), self.traversal.take())
    }
}

/// A list that a method of the extension API answered, in the call's table
/// as a sequence: the binding reads an item by its index or pulls the items
/// in groups, and each item is lent only when it is read or pulled. The
/// entry owns the list; a sequence passed back to the interface is read from
/// it whole.
pub struct SequenceEntry<T> {
    /// The items, in the order the method answered them.
    items: Vec<T>,
}

/// An item that a [`SequenceEntry`] can hold: how to copy it, since an item
/// read or pulled is lent as an entry of its own while the sequence keeps
/// it.
pub(crate) trait SequenceItem {
    /// A copy of the item.
    fn copy(&self) -> Self;
}

impl<'t> SequenceItem for Box<dyn api::techy::node::Node<'t> + 't> {
    fn copy(&self) -> Self {
        self.clone_box(Token::new())
    }
}

impl SequenceItem for api::lang::rewrites::userdefs::Staged {
    fn copy(&self) -> Self {
        *self
    }
}

impl<T> SequenceEntry<T> {
    /// The entry of `items`.
    pub(crate) fn new(items: Vec<T>) -> SequenceEntry<T> {
        SequenceEntry { items }
    }

    /// A copy of the item at the index `i`, or `None` past the last item.
    pub(crate) fn get(&self, i: usize) -> Option<T>
    where
        T: SequenceItem,
    {
        self.items.get(i).map(T::copy)
    }

    /// Copies of the items from the index `from` that a binding's pull
    /// answers, at most `max` of them; none from the end on. An item is a
    /// handle, whose size is fixed, so the bound `_bytes` on the JSON text of
    /// a group of data does not limit a group of handles.
    pub(crate) fn group(&self, from: usize, max: usize, _bytes: usize) -> Vec<T>
    where
        T: SequenceItem,
    {
        self.items.iter().skip(from).take(max).map(T::copy).collect()
    }

    /// Copies of every item, in order.
    pub(crate) fn copies(&self) -> impl Iterator<Item = T> + '_
    where
        T: SequenceItem,
    {
        self.items.iter().map(T::copy)
    }
}

impl Entry<'_> {
    /// The kind of handle that stands for this entry.
    pub fn kind(&self) -> HandleKind {
        match self {
            Entry::Builder(_) => HandleKind::FeatureBuilder,
            Entry::StageCx(_) => HandleKind::StageCx,
            Entry::StageOut(_) => HandleKind::StageOut,
            Entry::TablePiece { .. } => HandleKind::TablePiece,
            Entry::ExtTableRead(_) => HandleKind::ExtTableRead,
            Entry::TreesTable(_) => HandleKind::TreesTable,
            Entry::Node(_) => HandleKind::Node,
            Entry::KeyVals(_) => HandleKind::KeyVals,
            Entry::KeyValEntry(_) => HandleKind::KeyValEntry,
            Entry::ParsedKeyVals(_) => HandleKind::ParsedKeyVals,
            Entry::ParsedKeyValEntry(_) => HandleKind::ParsedKeyValEntry,
            Entry::ParsedKeyValValue(_) => HandleKind::ParsedKeyValValue,
            Entry::ExpandCx(_) => HandleKind::ExpandCx,
            Entry::Expander(_) => HandleKind::Expander,
            Entry::UserDefinition(_) => HandleKind::UserDefinition,
            Entry::DefinitionData(_) => HandleKind::DefinitionData,
            Entry::ModeVariant(_) => HandleKind::ModeVariant,
            Entry::CompiledTemplate(_) => HandleKind::CompiledTemplate,
            Entry::PlaceholderBindings(_) => HandleKind::PlaceholderBindings,
            Entry::Staged(_) => HandleKind::Staged,
            Entry::Stage(_) => HandleKind::Stage,
            Entry::Expand(_) => HandleKind::Expand,
            Entry::LoweringRule(_) => HandleKind::LoweringRule,
            Entry::LowerCx(_) => HandleKind::LowerCx,
            Entry::Lowerer(_) => HandleKind::Lowerer,
            Entry::Lower(_) => HandleKind::Lower,
            Entry::ElementDef(_) => HandleKind::ElementDef,
            Entry::RewriteStage(_) => HandleKind::RewriteStage,
            Entry::RewriteCx(_) => HandleKind::RewriteCx,
            Entry::Restager(_) => HandleKind::Restager,
            Entry::RestagedArgument(_) => HandleKind::RestagedArgument,
            Entry::RestagedSlot(_) => HandleKind::RestagedSlot,
            Entry::LoweredTrees(_) => HandleKind::LoweredTrees,
            Entry::LibraryStage(_) => HandleKind::LibraryStage,
            Entry::HostService(_) => HandleKind::HostService,
            Entry::Files(_) => HandleKind::Files,
            Entry::CitationProvider(_) => HandleKind::CitationProvider,
            Entry::CitationEntry(_) => HandleKind::CitationEntry,
            Entry::ProviderCx(_) => HandleKind::ProviderCx,
            Entry::TemplateModule(_) => HandleKind::TemplateModule,
            Entry::TemplateCx(_) => HandleKind::TemplateCx,
            Entry::Referenceable(_) => HandleKind::Referenceable,
            Entry::Sectioning(_) => HandleKind::Sectioning,
            Entry::BuiltLang(_) => HandleKind::BuiltLang,
            Entry::FlmDiagnostics(_) => HandleKind::FlmDiagnostics,
            Entry::PlaceholderFunction(_) => HandleKind::PlaceholderFunction,
            Entry::LateInit(_) => HandleKind::LateInit,
            Entry::Finalizer(_) => HandleKind::Finalizer,
            Entry::AssemblyStage(_) => HandleKind::AssemblyStage,
            Entry::AssemblyCx(_) => HandleKind::AssemblyCx,
            Entry::AssemblyOut(_) => HandleKind::AssemblyOut,
            Entry::Site(_) => HandleKind::Site,
            Entry::Fragment(_) => HandleKind::Fragment,
            Entry::FlmRegistry(_) => HandleKind::FlmRegistry,
            Entry::PieceDecl(_) => HandleKind::PieceDecl,
            Entry::BuildPieceNode(_) => HandleKind::BuildPieceNode,
            Entry::PieceCommand(_) => HandleKind::PieceCommand,
            Entry::ShowsPieces(_) => HandleKind::ShowsPieces,
            Entry::PieceUse(_) => HandleKind::PieceUse,
            Entry::Counters(_) => HandleKind::Counters,
            Entry::RefPoints(_) => HandleKind::RefPoints,
            Entry::Anchors(_) => HandleKind::Anchors,
            Entry::RefResolutions(_) => HandleKind::RefResolutions,
            Entry::ParsedMetadata(_) => HandleKind::ParsedMetadata,
            Entry::TemplateLanguage(_) => HandleKind::TemplateLanguage,
            Entry::ValueBindings(_) => HandleKind::ValueBindings,
            Entry::Tree(_) => HandleKind::Tree,
            Entry::ProgressScope(_) => HandleKind::ProgressScope,
            Entry::Pending(_) => HandleKind::Pending,
            Entry::Task(_) => HandleKind::Task,
            Entry::Counted(_) => HandleKind::Counted,
            Entry::Walk(_) => HandleKind::Walk,
            Entry::Descendants(_) => HandleKind::Descendants,
            Entry::Trees(_) => HandleKind::Trees,
            Entry::Rows(_) => HandleKind::Rows,
            Entry::Sites(_) => HandleKind::Sites,
            Entry::RefPointRecords(_) => HandleKind::RefPointRecords,
            Entry::SiteResolutions(_) => HandleKind::SiteResolutions,
            Entry::Nodes(_) => HandleKind::Nodes,
            Entry::StagedNodes(_) => HandleKind::StagedNodes,
        }
    }

    /// The durable table the entry lends, for the façades that carry one.
    fn durable(&self) -> Option<Arc<DurableTable>> {
        let token = Token::new();
        match self {
            Entry::Builder(b) => Some(b.durable_table(token)),
            Entry::StageCx(cx) => Some(cx.durable_table(token)),
            Entry::AssemblyCx(cx) => Some(cx.durable_table(token)),
            Entry::FlmRegistry(registry) => Some(registry.durable_table(token)),
            Entry::Expander(xp) => Some(xp.durable_table(token)),
            Entry::Lowerer(lw) => Some(lw.durable_table(token)),
            Entry::BuiltLang(LangEntry::Lent(lang)) => Some(lang.durable_table(token)),
            _ => None,
        }
    }
}

impl<'c> CallTable<'c> {
    /// A fresh table for the call numbered `call`. The binding numbers its
    /// calls from a counter of its own, starting at 1 (0 is the module
    /// handles'); per thread suffices, since a handle never crosses threads.
    pub fn new(call: u64) -> CallTable<'c> {
        CallTable { call, entries: Vec::new(), durable: None }
    }

    /// Lends `entry`; answers its handle. Used by the binding for the objects
    /// the adapter passed to it, and by the dispatcher for the objects it
    /// creates.
    pub fn lend(&mut self, entry: Entry<'c>) -> Handle {
        let kind = entry.kind();
        if self.durable.is_none() {
            self.durable = entry.durable();
        }
        // The index saturates at `u32::MAX`: past 2^32 - 1 entries, every new
        // handle would stand for the entry at that index. One call never lends
        // that many objects (the entries alone would fill tens of gigabytes),
        // so the bound is stated here rather than refused.
        let index = u32::try_from(self.entries.len()).unwrap_or(u32::MAX);
        self.entries.push(entry);
        Handle { kind, call: self.call, index }
    }

    /// The entry of `handle`. The dispatcher then checks the entry's kind.
    ///
    /// # Errors
    ///
    /// The handle belongs to another call ([`ExtError::StaleHandle`]), or this
    /// call lent nothing at its index ([`ExtError::Argument`]).
    pub fn entry(&mut self, handle: Handle) -> Result<&mut Entry<'c>, ExtError> {
        if handle.call != self.call {
            return Err(ExtError::StaleHandle { handle });
        }
        let never_lent = || ExtError::Argument {
            method: String::new(),
            detail: format!(
                "the running call lent no `{}` object at index {}",
                handle.kind.name(),
                handle.index
            ),
        };
        let index = usize::try_from(handle.index).map_err(|_| never_lent())?;
        self.entries.get_mut(index).ok_or_else(never_lent)
    }

    /// The number of the call this table belongs to.
    pub fn call(&self) -> u64 {
        self.call
    }

    /// The durable table of the running handler's feature, taken from the
    /// first façade lent that carries one; `None` before any such façade is
    /// lent.
    pub fn durable(&self) -> Option<&Arc<DurableTable>> {
        self.durable.as_ref()
    }

    /// The address of the node `id` of the tree of a node that the call
    /// holds, as the stage's context or the lowerer lent to the call answers
    /// it: how an error that names a node by its identifier alone gives the
    /// address of that node. `None` in a call that is lent neither (that of an
    /// expansion hook, for example), whose nodes have no address, and for a
    /// node whose tree the context does not know.
    pub(crate) fn addr_of(&self, id: NodeId) -> Option<NodeAddr> {
        let beside = |near: &(dyn api::techy::node::Node<'c> + 'c)| {
            near.core_node_ref(Token::new()).tree().get(id)?;
            Some(near.relative(Token::new(), id))
        };
        let node = self.entries.iter().rev().find_map(|entry| match entry {
            Entry::Node(node) => beside(&**node),
            Entry::Nodes(nodes) => nodes.items.iter().find_map(|node| beside(&**node)),
            _ => None,
        })?;
        self.entries.iter().find_map(|entry| match entry {
            Entry::StageCx(cx) => cx.addr_of(&*node),
            Entry::Lowerer(lw) => lw.addr_of(&*node).ok(),
            _ => None,
        })
    }

    /// The entries of `handles`, all at once: what a method
    /// taking several lent objects needs (`instantiate` takes the expander,
    /// the context, the use site, the template and the bindings). Each handle
    /// is checked as [`entry`](CallTable::entry) checks it; the dispatcher
    /// then checks the kinds.
    ///
    /// # Errors
    ///
    /// As [`entry`](CallTable::entry); two of the handles stand for one
    /// object ([`ExtError::Argument`] naming `method`).
    pub(crate) fn entries_mut<const N: usize>(
        &mut self,
        method: &str,
        handles: [Handle; N],
    ) -> Result<[&mut Entry<'c>; N], ExtError> {
        let mut indices = [0usize; N];
        for (slot, handle) in indices.iter_mut().zip(handles) {
            // Checks the call and the index, and answers the position.
            self.entry(handle)?;
            *slot = usize::try_from(handle.index).unwrap_or(usize::MAX);
        }
        self.entries.get_disjoint_mut(indices).map_err(|_| ExtError::Argument {
            method: method.to_string(),
            detail: "each object must be passed once".to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::lang::rewrites::userdefs::{Definition, UserDefinition};

    fn definition() -> Entry<'static> {
        Entry::UserDefinition(UserDefinition::new(Definition::macro_("x", Vec::new())))
    }

    #[test]
    fn a_lent_entry_is_found_by_its_handle() {
        let mut table = CallTable::new(7);
        let handle = table.lend(definition());
        assert_eq!(handle, Handle { kind: HandleKind::UserDefinition, call: 7, index: 0 });
        assert_eq!(table.entry(handle).map(|entry| entry.kind()), Ok(HandleKind::UserDefinition));
    }

    #[test]
    fn a_handle_of_another_call_is_stale() {
        let mut table = CallTable::new(7);
        let handle = table.lend(definition());
        let mut later = CallTable::new(8);
        let _ = later.lend(definition());
        assert_eq!(later.entry(handle).map(|entry| entry.kind()), Err(ExtError::StaleHandle { handle }));
    }

    #[test]
    fn an_index_the_call_never_lent_is_a_bad_argument() {
        let mut table = CallTable::new(7);
        let handle = table.lend(definition());
        let beyond = Handle { index: 5, ..handle };
        let error = table.entry(beyond).map(|entry| entry.kind()).expect_err("nothing at index 5");
        assert_eq!(error.kind(), "argument");
    }

    #[test]
    fn module_handles_are_numbered_by_their_position() {
        assert_eq!(module_handle("core/artifact"), Some(Handle { kind: HandleKind::Module, call: 0, index: 0 }));
        assert_eq!(module_handle("core/lowering").map(|h| h.index), Some(1));
        assert_eq!(module_handle("host").map(|h| h.index), Some(3));
        assert_eq!(module_handle("lang").map(|h| h.index), Some(4));
        assert_eq!(module_handle("lang/mint").map(|h| h.index), Some(6));
        assert_eq!(module_handle("stdlib/features/math").map(|h| h.index), Some(26));
        assert_eq!(module_handle("lang/unknown"), None);
    }

    #[test]
    fn a_kind_s_name_is_its_serde_form() {
        // Every variant. The `match` below stops compiling when a variant is
        // added, a reminder to list the new one here as well.
        let every = [
            HandleKind::FeatureBuilder,
            HandleKind::StageCx,
            HandleKind::StageOut,
            HandleKind::TablePiece,
            HandleKind::ExtTableRead,
            HandleKind::TreesTable,
            HandleKind::Node,
            HandleKind::KeyVals,
            HandleKind::KeyValEntry,
            HandleKind::ParsedKeyVals,
            HandleKind::ParsedKeyValEntry,
            HandleKind::ParsedKeyValValue,
            HandleKind::ExpandCx,
            HandleKind::Expander,
            HandleKind::UserDefinition,
            HandleKind::DefinitionData,
            HandleKind::ModeVariant,
            HandleKind::CompiledTemplate,
            HandleKind::PlaceholderBindings,
            HandleKind::Staged,
            HandleKind::Stage,
            HandleKind::Expand,
            HandleKind::LoweringRule,
            HandleKind::LowerCx,
            HandleKind::Lowerer,
            HandleKind::Lower,
            HandleKind::ElementDef,
            HandleKind::RewriteStage,
            HandleKind::RewriteCx,
            HandleKind::Restager,
            HandleKind::RestagedArgument,
            HandleKind::RestagedSlot,
            HandleKind::LoweredTrees,
            HandleKind::LibraryStage,
            HandleKind::HostService,
            HandleKind::Files,
            HandleKind::CitationProvider,
            HandleKind::CitationEntry,
            HandleKind::ProviderCx,
            HandleKind::TemplateModule,
            HandleKind::TemplateCx,
            HandleKind::Module,
            HandleKind::Referenceable,
            HandleKind::Sectioning,
            HandleKind::BuiltLang,
            HandleKind::FlmDiagnostics,
            HandleKind::PlaceholderFunction,
            HandleKind::LateInit,
            HandleKind::Finalizer,
            HandleKind::AssemblyStage,
            HandleKind::AssemblyCx,
            HandleKind::AssemblyOut,
            HandleKind::Site,
            HandleKind::Fragment,
            HandleKind::FlmRegistry,
            HandleKind::PieceDecl,
            HandleKind::BuildPieceNode,
            HandleKind::PieceCommand,
            HandleKind::ShowsPieces,
            HandleKind::PieceUse,
            HandleKind::Counters,
            HandleKind::RefPoints,
            HandleKind::Anchors,
            HandleKind::RefResolutions,
            HandleKind::ParsedMetadata,
            HandleKind::TemplateLanguage,
            HandleKind::ValueBindings,
            HandleKind::Tree,
            HandleKind::ProgressScope,
            HandleKind::Pending,
            HandleKind::Task,
            HandleKind::Counted,
            HandleKind::Walk,
            HandleKind::Descendants,
            HandleKind::Trees,
            HandleKind::Rows,
            HandleKind::Sites,
            HandleKind::RefPointRecords,
            HandleKind::SiteResolutions,
            HandleKind::Nodes,
            HandleKind::StagedNodes,
        ];
        for kind in every {
            match kind {
                HandleKind::FeatureBuilder
                | HandleKind::StageCx
                | HandleKind::StageOut
                | HandleKind::TablePiece
                | HandleKind::ExtTableRead
                | HandleKind::TreesTable
                | HandleKind::Node
                | HandleKind::KeyVals
                | HandleKind::KeyValEntry
                | HandleKind::ParsedKeyVals
                | HandleKind::ParsedKeyValEntry
                | HandleKind::ParsedKeyValValue
                | HandleKind::ExpandCx
                | HandleKind::Expander
                | HandleKind::UserDefinition
                | HandleKind::DefinitionData
                | HandleKind::ModeVariant
                | HandleKind::CompiledTemplate
                | HandleKind::PlaceholderBindings
                | HandleKind::Staged
                | HandleKind::Stage
                | HandleKind::Expand
                | HandleKind::LoweringRule
                | HandleKind::LowerCx
                | HandleKind::Lowerer
                | HandleKind::Lower
                | HandleKind::ElementDef
                | HandleKind::RewriteStage
                | HandleKind::RewriteCx
                | HandleKind::Restager
                | HandleKind::RestagedArgument
                | HandleKind::RestagedSlot
                | HandleKind::LoweredTrees
                | HandleKind::LibraryStage
                | HandleKind::HostService
                | HandleKind::Files
                | HandleKind::CitationProvider
                | HandleKind::CitationEntry
                | HandleKind::ProviderCx
                | HandleKind::TemplateModule
                | HandleKind::TemplateCx
                | HandleKind::Module
                | HandleKind::Referenceable
                | HandleKind::Sectioning
                | HandleKind::BuiltLang
                | HandleKind::FlmDiagnostics
                | HandleKind::PlaceholderFunction
                | HandleKind::LateInit
                | HandleKind::Finalizer
                | HandleKind::AssemblyStage
                | HandleKind::AssemblyCx
                | HandleKind::AssemblyOut
                | HandleKind::Site
                | HandleKind::Fragment
                | HandleKind::FlmRegistry
                | HandleKind::PieceDecl
                | HandleKind::BuildPieceNode
                | HandleKind::PieceCommand
                | HandleKind::ShowsPieces
                | HandleKind::PieceUse
                | HandleKind::Counters
                | HandleKind::RefPoints
                | HandleKind::Anchors
                | HandleKind::RefResolutions
                | HandleKind::ParsedMetadata
                | HandleKind::TemplateLanguage
                | HandleKind::ValueBindings
                | HandleKind::Tree
                | HandleKind::ProgressScope
                | HandleKind::Pending
                | HandleKind::Task
                | HandleKind::Counted
                | HandleKind::Walk
                | HandleKind::Descendants
                | HandleKind::Trees
                | HandleKind::Rows
                | HandleKind::Sites
                | HandleKind::RefPointRecords
                | HandleKind::SiteResolutions
                | HandleKind::Nodes
                | HandleKind::StagedNodes => {}
            }
            let json = serde_json::to_value(kind).ok();
            assert_eq!(json, Some(serde_json::Value::String(kind.name().to_string())), "{kind:?}");
            assert_eq!(serde_json::from_value::<HandleKind>(serde_json::Value::String(kind.name().to_string())).ok(), Some(kind));
        }
        let mut names: Vec<&str> = every.iter().map(|kind| kind.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), every.len());
    }
}
