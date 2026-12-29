//! Assembly: making a document from its trees, and the assembly stages
//! through which the features add trees to it.
//!
//! A document's trees and their order are fixed when the document is made,
//! before any run. The program gives the author's trees, as a
//! [`DocContent`]: the trees of the files ([`assemble`]), or of the fragments
//! that it parsed. [`make_doc`] makes the document ([`Doc`]) from that
//! content, the option values set on the document and a registry; it runs the
//! registry's assembly stages and adds the trees they return.
//!
//! An **assembly stage** ([`AssemblyStage`]) is a stage that a feature
//! registers with
//! [`FeatureBuilder::assembly_stage`](crate::core::registry::FeatureBuilder::assembly_stage)
//! and that adds trees to a document when the document is made. It is the
//! only way in which a tree that no program placed enters a document: after
//! assembly, the trees of a document are fixed, and the rewrites change
//! trees but add none.
//!
//! # What an assembly stage reads and returns
//!
//! A stage reads its context ([`AssemblyCx`]): the registry, and through it the
//! language and what the features declared and contributed; and the sites of
//! the placing commands that its declaration names (below). The context gives
//! nothing else of the document: no tree, no option value and no table.
//!
//! A stage returns each tree it adds through its output ([`AssemblyOut`]), as a
//! finished [`Fragment`] (a source made for it, the tree, the diagnostics of
//! its parse and its layout) with one of three positions: before the author's
//! trees or after them ([`Position`]), or at a site ([`AssemblyOut::place`]).
//! It reports its diagnostics through its output as well: an Error at a site
//! with [`AssemblyOut::error_at`], and a diagnostic in a source that it made
//! with [`AssemblyOut::report`].
//!
//! # Placing commands and sites
//!
//! A *placing command* is a command of the language whose node places a tree
//! of the document ([`crate::lang::placing`]); a feature declares one with
//! [`crate::stdlib::placing`]. A *site* ([`Site`]) is one use of a placing
//! command in one of the author's trees.
//!
//! An assembly stage names in its declaration the placing commands whose
//! sites it receives ([`AssemblyDecl::placing_command`]). Each placing
//! command of a registry is named by exactly one assembly stage: the registry
//! refuses a placing command that no stage names, and one that two stages
//! name.
//!
//! [`make_doc`] collects the sites from the author's trees: the nodes of the
//! placing commands that have the mark of a placing node ([`is_placing`]), in
//! the order in which the walk of these trees, as parsed, reaches them. It
//! reads no tree when the registry declares no placing command. Each site
//! gives the address of its node and what the command's element read from the
//! arguments of the use ([`RecordUse`]). A stage places at most one tree at a
//! site; a site at which the stage places no tree places nothing, and its
//! command writes nothing there.
//!
//! A placing command written outside the author's trees places nothing: in a
//! tree that an assembly stage adds, and in a synthesized value. Such a use is
//! reported ([`PlacingOutsideDocument`]).
//!
//! # The diagnostics of an assembly
//!
//! A site gives no span: a stage reports a fault that it finds at a site as an
//! Error at the use of the command ([`AssemblyOut::error_at`]). A diagnostic
//! whose span the stage has, a span in a source that the stage made for a tree
//! that it adds, it reports with [`AssemblyOut::report`].
//!
//! The document keeps the diagnostics of its assembly
//! ([`Doc::assembly_diags`]): those that the stages report, and those that
//! [`make_doc`] reports itself ([`TwoTreesAtSite`],
//! [`PlacingOutsideDocument`]). Every run of the document reports them with
//! the diagnostics of the parse
//! ([`Run::diagnostics`](crate::core::run::Run::diagnostics)).
//!
//! # The order of the trees
//!
//! The registry keeps its assembly stages in the order of their features, and
//! the stages of one feature in the order in which the feature registers them
//! ([`FlmRegistry::assembly_stages`]); a stage states no order against
//! another. [`make_doc`] runs them in that order, and the walk of the document
//! ([`DocContent::walk`]) visits:
//!
//! 1. the trees added before the author's trees, in the order of their
//!    stages;
//! 2. the author's trees, each tree placed at a site right after the node of
//!    its site, as the tree of an included file that opens with a heading is
//!    visited right after its `\input` command;
//! 3. the trees added after the author's trees, in the order of their stages.
//!
//! Two trees of one stage keep the order in which the stage returned them.
//!
//! # A tree that a stage adds is a tree of the document
//!
//! An added tree is a tree of the document in every respect: it has a
//! document tree identifier ([`TreeId`]), the rewrite stages run over it, its
//! nodes are reference points, and its headings are numbered in the
//! document's order and listed in the table of contents. The diagnostics of
//! its parse are reported by every run of the document, as those of the
//! author's trees are.
//!
//! The identifiers of the author's trees do not depend on the assembly
//! stages: an added tree takes an identifier after the author's trees,
//! whatever its position. No code may assume that the first tree of the walk
//! is a tree of the author: in a document made with the standard features, it
//! is the tree of the table of contents ([`toc`](crate::stdlib::features::toc)).
//!
//! An assembly stage runs only when a document is made: it does not run over
//! a synthesized value, which is not a tree of the document.
//!
//! [`assemble`]: crate::model::assemble::assemble
//! [`TreeId`]: crate::model::addr::TreeId

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use techy::core::node::NodeRef;
use techy::error::{Diagnostic, DiagnosticInfo};

use crate::core::registry::FlmRegistry;
use crate::lang::mint::SyntaxDef;
use crate::lang::placing::{is_placing, is_placing_command, PlacingOutsideDocument};
use crate::lang::{Flm, FlmDiagnostic, FlmDiagnostics, FlmSpan};
use crate::model::addr::{NodeAddr, TreeId};
use crate::model::doc::{Doc, DocContent, Fragment};
use crate::model::element::element_of;
use crate::model::names::{Name, StageName};
use crate::model::options::OptionValues;

/// What an assembly stage declares about itself when a feature registers it:
/// its name, its one-line description, and the placing commands whose sites
/// it receives.
///
/// [`AssemblyStage::decl`] returns it. The name is unique among the stages of
/// a registry, of every kind. A placing command is named by one assembly
/// stage of a registry, and by one only; see the [module
/// documentation](self#placing-commands-and-sites).
///
/// It is written to data with `Serialize`; see [serialized
/// forms](crate::core::registry#serialized-forms).
#[derive(Debug, Clone)]
#[derive(serde::Serialize, schemars::JsonSchema)]
pub struct AssemblyDecl {
    /// The assembly stage's name: `flm.<feature>.<verb>` for an assembly
    /// stage of the standard features.
    pub name: StageName,
    /// A one-line description of the assembly stage.
    pub docs: String,
    /// The names of the placing commands whose sites the assembly stage
    /// receives ([`AssemblyCx::sites`]), without the backslash.
    pub placing_commands: Vec<Name>,
}

impl AssemblyDecl {
    /// Returns the declaration of the assembly stage `name`, with no
    /// description and no placing command.
    pub fn new(name: impl Into<StageName>) -> AssemblyDecl {
        AssemblyDecl { name: name.into(), docs: String::new(), placing_commands: Vec::new() }
    }

    /// Sets the assembly stage's one-line description, and returns the
    /// declaration.
    pub fn docs(mut self, docs: impl Into<String>) -> AssemblyDecl {
        self.docs = crate::kept_docs(docs);
        self
    }

    /// Adds the placing command `command`, written without the backslash, to
    /// the commands whose sites the assembly stage receives, and returns the
    /// declaration. A command that the declaration already lists is not added
    /// again.
    pub fn placing_command(mut self, command: impl Into<Name>) -> AssemblyDecl {
        let command = command.into();
        if !self.placing_commands.contains(&command) {
            self.placing_commands.push(command);
        }
        self
    }
}

/// The aspect of the element of a placing command that reads, from the
/// arguments of a use, what the assembly stage that receives its sites needs.
///
/// [`make_doc`] calls it once for each site, on the node of the use as
/// parsed, and keeps the value in the site ([`Site::record`]). A placing
/// command declared with [`crate::stdlib::placing`] has it: the feature gives
/// the function that it calls. The record of a site whose element has no such
/// aspect is `()`.
///
/// [`RecordUse::record`] reads the arguments of the use and nothing else of
/// the tree. The record is all that the assembly stage receives of the
/// author's trees, which are, when it is called, as parsed, before any
/// rewrite.
pub trait RecordUse: Send + Sync {
    /// Reads from the arguments of the node `node`, a use of the placing
    /// command, what the assembly stage needs.
    fn record(&self, node: &NodeRef<'_, Flm>) -> Box<dyn Any + Send + Sync>;
}

/// A site: one use of a placing command in one of the author's trees.
///
/// [`make_doc`] collects the sites and gives each to the assembly stage that
/// names the command ([`AssemblyCx::sites`]); the stage may place a tree there
/// ([`AssemblyOut::place`]). A site gives the address of the node, the name of
/// the command, and what the command's element read from the arguments of the
/// use ([`RecordUse`]), and nothing else of the author's trees; the stage
/// reports a fault at the site with [`AssemblyOut::error_at`]. See the [module
/// documentation](self#placing-commands-and-sites).
///
/// A clone shares the record with the site it copies.
#[derive(Clone)]
pub struct Site {
    node: NodeAddr,
    command: Name,
    span: FlmSpan,
    record: Arc<dyn Any + Send + Sync>,
}

impl Site {
    /// Returns the site of the node `node`, at the address `addr` of a tree as
    /// parsed, with the record that the element of the node reads.
    fn of(addr: NodeAddr, node: &NodeRef<'_, Flm>, command: &str) -> Site {
        let record: Arc<dyn Any + Send + Sync> = match element_of(node).aspect::<dyn RecordUse>() {
            Some(reader) => Arc::from(reader.record(node)),
            None => Arc::new(()),
        };
        Site { node: addr, command: Name::from(command), span: node.span().clone(), record }
    }

    /// Returns the address of the node of the use, in a tree as parsed.
    pub fn node(&self) -> NodeAddr {
        self.node
    }

    /// Returns the name of the command, as written, without the backslash.
    pub fn command(&self) -> &Name {
        &self.command
    }

    /// Returns what the element of the command read from the arguments of the
    /// use ([`RecordUse`]), as a `T`, or `None` when the record is not of type
    /// `T`.
    pub fn record<T: Any>(&self) -> Option<&T> {
        self.record.downcast_ref::<T>()
    }
}

impl fmt::Debug for Site {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Site")
            .field("node", &self.node)
            .field("command", &self.command)
            .field("span", &self.span)
            .finish_non_exhaustive()
    }
}

/// Where a tree that an assembly stage adds stands in the document: before
/// the author's trees or after them.
///
/// The walk of the document visits the trees added before the author's
/// trees, then the author's trees, then the trees added after them; see the
/// [module documentation](self#the-order-of-the-trees).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    /// Before the author's trees.
    Before,
    /// After the author's trees.
    After,
}

/// The context of one call of an assembly stage
/// ([`AssemblyStage::assemble`]): the registry, and through it the language
/// and what the features declared and contributed; and the sites of the
/// placing commands that the stage's declaration names.
///
/// The context gives nothing else of the document: no tree, no option value
/// and no table. The type therefore ensures that an assembly stage reads the
/// configuration and its sites alone.
pub struct AssemblyCx<'a> {
    registry: &'a FlmRegistry,
    sites: &'a [Site],
}

impl<'a> AssemblyCx<'a> {
    pub(crate) fn new(registry: &'a FlmRegistry, sites: &'a [Site]) -> AssemblyCx<'a> {
        AssemblyCx { registry, sites }
    }

    /// Returns the sites of the placing commands that the stage's declaration
    /// names ([`AssemblyDecl::placing_commands`]), in the order in which the
    /// walk of the author's trees, as parsed, reaches them.
    pub fn sites(&self) -> &'a [Site] {
        self.sites
    }

    /// Returns the registry with which the document is made: its language
    /// ([`FlmRegistry::lang`]), with which a stage parses a text, and its
    /// services ([`FlmRegistry::services`]).
    pub fn registry(&self) -> &'a FlmRegistry {
        self.registry
    }
}

/// The output of one call of an assembly stage: the trees that the stage
/// adds to the document, each with its position or at its site, and the
/// diagnostics that the stage reports.
///
/// [`make_doc`] gives each stage an output of its own, and reads it when the
/// stage returns.
#[derive(Debug)]
pub struct AssemblyOut {
    trees: Vec<(Position, Arc<Fragment>)>,
    at_sites: Vec<AtSite>,
    diags: Vec<FlmDiagnostic>,
}

/// A tree that a stage places at a site, with what [`make_doc`] reports
/// about the site.
#[derive(Debug)]
struct AtSite {
    node: NodeAddr,
    command: Name,
    span: FlmSpan,
    fragment: Arc<Fragment>,
}

impl AssemblyOut {
    pub(crate) fn new() -> AssemblyOut {
        AssemblyOut { trees: Vec::new(), at_sites: Vec::new(), diags: Vec::new() }
    }

    /// Adds a tree for `fragment` to the document, at `position`.
    ///
    /// The trees that one stage adds at one position keep the order of the
    /// calls. The same `Arc<Fragment>` added twice gives two trees of the
    /// document, as for [`DocContent::place`]; a stage may therefore parse its
    /// text once and add the same fragment to every document.
    pub fn add(&mut self, position: Position, fragment: Arc<Fragment>) {
        self.trees.push((position, fragment));
    }

    /// Adds a tree for `fragment` to the document, placed at `site`, a site
    /// that the stage received ([`AssemblyCx::sites`]): the walk of the
    /// document visits the tree right after the node of the site.
    ///
    /// A site takes one tree at most. A second tree placed at one site is not
    /// added, and [`make_doc`] reports [`TwoTreesAtSite`] at the site.
    pub fn place(&mut self, site: &Site, fragment: Arc<Fragment>) {
        self.at_sites.push(AtSite {
            node: site.node,
            command: site.command.clone(),
            span: site.span.clone(),
            fragment,
        });
    }

    /// Reports an Error of `condition` at the use of the command of `site`, a
    /// site that the stage received ([`AssemblyCx::sites`]): the document
    /// keeps it ([`Doc::assembly_diags`]), and every run of the document
    /// reports it.
    ///
    /// A stage reports with it a fault that it finds at a site. Whether a site
    /// at which the stage places no tree is a fault is the stage's to say. The
    /// diagnostics that a stage reports with `error_at` and with
    /// [`AssemblyOut::report`] keep the order of the calls.
    pub fn error_at(&mut self, site: &Site, condition: impl DiagnosticInfo) {
        self.diags.push(Diagnostic::error(condition, site.span.clone()));
    }

    /// Reports `diagnostic`: the document keeps it
    /// ([`Doc::assembly_diags`]), and every run of the document reports it.
    ///
    /// It is for a diagnostic whose span the stage has: a span in a source
    /// that the stage made for a tree that it adds. A fault at a site is
    /// reported with [`AssemblyOut::error_at`].
    pub fn report(&mut self, diagnostic: FlmDiagnostic) {
        self.diags.push(diagnostic);
    }
}

/// The error that is reported when an assembly stage places more than one
/// tree at one site (`flm.assembly.two-trees-at-site`).
///
/// A use of a placing command places one tree at most. Only a faulty
/// assembly stage places a second one.
///
/// Reported by [`make_doc`] at the use of the command, once for each tree
/// after the first. The first tree is placed at the site, and the others are
/// not added to the document.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.assembly.two-trees-at-site",
    message = "Misconfigured assembly stage ‘{stage}’: more than one tree placed at ‘\\{command}’"
)]
pub struct TwoTreesAtSite {
    /// The name of the assembly stage.
    pub stage: String,
    /// The name of the placing command, as written, without the backslash.
    pub command: String,
}

/// A stage that adds trees to a document when the document is made
/// ([`make_doc`]).
///
/// A feature registers an implementation of this trait with
/// [`FeatureBuilder::assembly_stage`](crate::core::registry::FeatureBuilder::assembly_stage).
/// The implementation is registered once and runs once for each document made
/// with the registry, so it holds only its own configuration and does not
/// modify its own state when it runs. The [module documentation](self) says
/// what a stage reads, what it returns, and where the trees it adds stand.
///
/// See also [`Stage`](crate::core::stage::Stage) and
/// [`RewriteStage`](crate::core::stage::RewriteStage), the stages that a plan
/// schedules over a document once it is made.
pub trait AssemblyStage: Send + Sync {
    /// Returns what the assembly stage declares about itself. The registry
    /// calls it once, when the feature registers the stage, and keeps the
    /// result for the life of the registry.
    fn decl(&self) -> AssemblyDecl;

    /// Runs the assembly stage for one document: reads through `cx`, and adds
    /// its trees through `out`.
    ///
    /// There is no error return. A panic is a bug in the stage, and it
    /// propagates out of [`make_doc`].
    fn assemble(&self, cx: &AssemblyCx<'_>, out: &mut AssemblyOut);
}

/// Makes a document from the author's trees `content`, the option values
/// `options` set on the document, and the registry `registry`: collects the
/// sites of the author's trees, runs the registry's assembly stages, adds the
/// trees they return, and keeps the diagnostics of the assembly.
///
/// The sites are the uses of the placing commands that the registry declares,
/// in the trees that `content` walks, in the order of that walk; no tree is
/// read when the registry declares no placing command. Each stage receives the
/// sites of the placing commands that its declaration names
/// ([`AssemblyCx::sites`]).
///
/// The stages run in the order in which the registry keeps them
/// ([`FlmRegistry::assembly_stages`]). The trees added before the author's
/// trees are listed before every tree that `content` lists, in the order of
/// their stages; the trees added after them are listed after every such tree,
/// in the order of their stages; a tree placed at a site is placed at the node
/// of the site ([`DocContent::resolve`]). Every added tree takes an identifier
/// after the trees of `content`, so the identifiers of the author's trees are
/// those that `content` gave them. See the [module documentation](self).
///
/// The document keeps the diagnostics of the assembly
/// ([`Doc::assembly_diags`]): stage by stage, the diagnostics that the stage
/// reports, then [`TwoTreesAtSite`] for each tree that it places at a site
/// that already holds one; then [`PlacingOutsideDocument`] for each placing
/// command in an added tree.
///
/// The option values are not checked here. Constructing a run over the
/// document ([`Run::new`](crate::core::run::Run::new)) checks them against
/// the option types that the registry of its plan declares, and fails with
/// [`RunError::DocumentOption`](crate::core::run::RunError::DocumentOption)
/// when a value is set for an option type that no feature declares or that
/// cannot be set on a document. See [`crate::model::options`].
///
/// # Panics
///
/// Propagates a panic of an assembly stage ([`AssemblyStage::assemble`]) or
/// of the [`RecordUse`] aspect of a placing command; a panic indicates a
/// defect of that stage or aspect. Panics under the condition of
/// [`DocContent::add_tree`] when the trees of `content` and the trees that the
/// stages add are more than the document accepts.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
///
/// use flm_core::core::assembly::make_doc;
/// use flm_core::core::registry::{
///     BuildError, FeatureBuilder, FeatureInfo, FlmFeature, build_registry,
/// };
/// use flm_core::lang::{parse_fragment, FlmOrigin, ParseOptions};
/// use flm_core::model::doc::{DocContent, FragmentLayout};
/// use flm_core::model::options::OptionValues;
/// use flm_core::techy::source::Source;
///
/// struct Plain;
/// impl FlmFeature for Plain {
///     fn info(&self) -> FeatureInfo {
///         FeatureInfo::new("plain", "Plain")
///     }
///     fn register(&self, _: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
///         Ok(())
///     }
/// }
///
/// let registry = build_registry([Arc::new(Plain) as Arc<dyn FlmFeature>])?;
/// let source = Arc::new(Source::new("hello").with_origin(FlmOrigin::none()));
/// let fragment = parse_fragment(
///     registry.lang(),
///     source,
///     FragmentLayout::default(),
///     &ParseOptions::default(),
/// )?;
/// let mut content = DocContent::new();
/// let tree = content.place(Arc::new(fragment));
///
/// // The registry has no assembly stage: the document holds the one tree.
/// let doc = make_doc(content, OptionValues::new(), &registry);
/// assert_eq!(doc.content().walk_trees().collect::<Vec<_>>(), [tree]);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn make_doc(mut content: DocContent, options: OptionValues, registry: &FlmRegistry) -> Doc {
    let stages = registry.assembly_stages();
    // The stage that receives the sites of each placing command of the
    // registry, by the command's name. The registry ensures that one stage
    // names each such command; a name that is no placing command receives
    // nothing.
    let declared = placing_commands(registry);
    let receiving: BTreeMap<&str, usize> = stages
        .iter()
        .enumerate()
        .flat_map(|(index, entry)| {
            entry.decl.placing_commands.iter().map(move |command| (command.as_str(), index))
        })
        .filter(|(command, _)| declared.contains(command))
        .collect();
    let mut sites: Vec<Vec<Site>> = stages.iter().map(|_| Vec::new()).collect();
    if !receiving.is_empty() {
        for (addr, node) in content.walk_nodes() {
            let Some((command, &stage)) =
                node.name().and_then(|name| Some((name, receiving.get(name)?)))
            else {
                continue;
            };
            if is_placing(&node) && is_placing_command(&node) {
                sites[stage].push(Site::of(addr, &node, command));
            }
        }
    }

    let mut diags = FlmDiagnostics::new();
    let mut placed_at_sites: Vec<TreeId> = Vec::new();
    let mut before: Vec<Arc<Fragment>> = Vec::new();
    let mut after: Vec<Arc<Fragment>> = Vec::new();
    for (entry, sites) in stages.iter().zip(&sites) {
        let cx = AssemblyCx::new(registry, sites);
        let mut out = AssemblyOut::new();
        entry.stage.assemble(&cx, &mut out);
        for diagnostic in out.diags {
            diags.push(diagnostic);
        }
        for at in out.at_sites {
            if content.placement_of(at.node).is_some() {
                let condition = TwoTreesAtSite {
                    stage: entry.decl.name.to_string(),
                    command: at.command.to_string(),
                };
                diags.push(Diagnostic::error(condition, at.span));
                continue;
            }
            let tree = content.add_tree(at.fragment);
            // The node of a site belongs to an author's tree and places no
            // tree yet, and the tree was just added: the placement is
            // recorded.
            let recorded = content.resolve(at.node, tree);
            debug_assert!(recorded.is_ok(), "{recorded:?}");
            placed_at_sites.push(tree);
        }
        for (position, fragment) in out.trees {
            match position {
                Position::Before => before.push(fragment),
                Position::After => after.push(fragment),
            }
        }
    }
    let mut added = placed_at_sites;
    added.extend(content.place_first(before));
    for fragment in after {
        added.push(content.place(fragment));
    }
    if !receiving.is_empty() {
        report_outside_document(&content, &added, &mut diags);
    }
    Doc::assembled(content, options, diags)
}

/// Returns the names of the placing commands that `registry` declares: the
/// commands of the elements declared with the syntax
/// [`SyntaxDef::Placing`](crate::lang::mint::SyntaxDef::Placing), in a scoped
/// package or not.
fn placing_commands(registry: &FlmRegistry) -> BTreeSet<&str> {
    let declarations = registry.declarations();
    declarations
        .elements()
        .iter()
        .chain(declarations.scoped_packages().iter().flat_map(|package| &package.elements))
        .filter(|def| matches!(def.syntax, SyntaxDef::Placing { .. }))
        .flat_map(|def| def.names.iter().map(Name::as_str))
        .collect()
}

/// Reports [`PlacingOutsideDocument`] at each node of a placing command in the
/// trees `added`, the trees that the assembly stages added to `content`: a
/// tree of the document that is not a tree of the author has no site.
fn report_outside_document(content: &DocContent, added: &[TreeId], diags: &mut FlmDiagnostics) {
    for tree in added.iter().filter_map(|&tree| content.tree(tree)) {
        let root = tree.root();
        for node in std::iter::once(root).chain(root.descendants()) {
            if !is_placing_command(&node) {
                continue;
            }
            let command = node.name().unwrap_or_default().to_string();
            diags.push(Diagnostic::error(PlacingOutsideDocument { command }, node.span().clone()));
        }
    }
}
