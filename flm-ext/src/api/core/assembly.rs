//! Mirrors [`flm_core::core::assembly`]: the assembly stage, which adds trees
//! to a document when the document is made, its declaration, its context,
//! the sites of its placing commands, and its output.
//!
//! An extension registers an assembly stage with
//! [`FeatureBuilder::assembly_stage`](crate::api::core::registry::FeatureBuilder::assembly_stage).
//! The library calls it once for each document made with the registry. The
//! stage reads the registry ([`AssemblyCx::registry`]), with whose language
//! it parses a text ([`parse_fragment`](crate::api::lang::parse_fragment))
//! and with which it composes a tree from parts
//! ([`copy_pieces_into_value`](crate::api::lang::copy::copy_pieces_into_value),
//! made a fragment with [`Fragment::new`](crate::api::model::doc::Fragment::new)),
//! and the sites of the placing commands that its declaration names
//! ([`AssemblyCx::sites`]); a feature declares a placing command with
//! [`placing_command`](crate::api::stdlib::placing::placing_command). The
//! stage adds each tree through its output ([`AssemblyOut`]): before the
//! author's trees or after them ([`AssemblyOut::add`]), or at a site
//! ([`AssemblyOut::place`]). It reports through its output too: an Error at
//! a site ([`AssemblyOut::error_at`]), and a diagnostic of a tree that it
//! made ([`AssemblyOut::report`]).
//!
//! [`make_doc`](flm_core::core::assembly::make_doc) is not mirrored: a
//! program makes a document, and an extension does not. The aspect
//! [`RecordUse`](flm_core::core::assembly::RecordUse) is not mirrored: the
//! record of a site of an extension's placing command is the text of each
//! argument ([`Site::record`]).

use std::fmt;

use serde_json::Value;

use crate::api::core::registry::FlmRegistry;
use crate::api::model::doc::Fragment;
use crate::api::techy::error::Diagnostic;
use crate::runtime::ExtError;
use crate::sealed::{DurableOwner, Sealed, SiteCore, Token};

pub use flm_core::core::assembly::Position;

/// Mirrors [`AssemblyDecl`](flm_core::core::assembly::AssemblyDecl): what an
/// assembly stage declares about itself, its name, its one-line description,
/// and the placing commands whose sites it receives. What differs: the names
/// are strings.
///
/// Across a binding `{ name, docs?, placing_commands?: [command, …] }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssemblyDecl {
    /// The assembly stage's name.
    pub name: String,
    /// A one-line description of the assembly stage.
    pub docs: String,
    /// The names of the placing commands whose sites the assembly stage
    /// receives ([`AssemblyCx::sites`]), without the backslash.
    pub placing_commands: Vec<String>,
}

impl AssemblyDecl {
    /// Mirrors [`AssemblyDecl::new`](flm_core::core::assembly::AssemblyDecl::new):
    /// the declaration of the assembly stage `name`, with no description and
    /// no placing command.
    pub fn new(name: impl Into<String>) -> AssemblyDecl {
        AssemblyDecl { name: name.into(), docs: String::new(), placing_commands: Vec::new() }
    }

    /// Mirrors [`AssemblyDecl::docs`](flm_core::core::assembly::AssemblyDecl::docs).
    pub fn docs(mut self, docs: impl Into<String>) -> AssemblyDecl {
        self.docs = docs.into();
        self
    }

    /// Mirrors [`AssemblyDecl::placing_command`](flm_core::core::assembly::AssemblyDecl::placing_command):
    /// adds the placing command `command`, written without the backslash. A
    /// command that the declaration already lists is not added again.
    pub fn placing_command(mut self, command: impl Into<String>) -> AssemblyDecl {
        let command = command.into();
        if !self.placing_commands.contains(&command) {
            self.placing_commands.push(command);
        }
        self
    }
}

/// Mirrors [`AssemblyStage`](flm_core::core::assembly::AssemblyStage): a
/// stage that adds trees to a document when the document is made, which an
/// extension implements and registers with
/// [`FeatureBuilder::assembly_stage`](crate::api::core::registry::FeatureBuilder::assembly_stage).
///
/// What differs: [`assemble`](AssemblyStage::assemble) returns a `Result`.
/// An `Err` is the handler's failure: the adapter reports the Error
/// `flm.ext.handler-failed`, whose message names the stage, as an Error of
/// the document, and the stage adds no tree, neither those it added before
/// failing nor those it placed at a site. The diagnostics it reported before
/// failing ([`AssemblyOut::error_at`], [`AssemblyOut::report`]) stay
/// reported.
pub trait AssemblyStage: Send + Sync {
    /// Mirrors [`AssemblyStage::decl`](flm_core::core::assembly::AssemblyStage::decl):
    /// the stage's name, its description and its placing commands, read once,
    /// when the stage is registered.
    fn decl(&self) -> AssemblyDecl;

    /// Mirrors [`AssemblyStage::assemble`](flm_core::core::assembly::AssemblyStage::assemble):
    /// runs the stage for one document, reading through `cx` and adding its
    /// trees through `out`. What differs: both borrows share one lifetime,
    /// the call's `'c`, so that a binding can lend them into one
    /// [`CallTable<'c>`](crate::adapter::handles::CallTable).
    ///
    /// # Errors
    ///
    /// The handler's failure; see the trait's documentation for what follows.
    fn assemble<'c>(&self, cx: &'c dyn AssemblyCx, out: &'c mut dyn AssemblyOut) -> Result<(), ExtError>;
}

/// Mirrors [`AssemblyCx`](flm_core::core::assembly::AssemblyCx): the context
/// of one call of an assembly stage, the registry with which the document is
/// made and the sites of the placing commands that the stage's declaration
/// names.
///
/// What differs: the registry is a façade ([`FlmRegistry`]). The
/// configuration of the stage's feature is the one that its `register`
/// received.
///
/// The trait is sealed: the adapter alone implements it.
pub trait AssemblyCx: Sealed + DurableOwner {
    /// Mirrors [`AssemblyCx::sites`](flm_core::core::assembly::AssemblyCx::sites):
    /// the sites of the placing commands that the stage's declaration names,
    /// in the order in which the walk of the author's trees, as parsed,
    /// reaches them. What differs: a sequence of site façades; across a
    /// binding, a [sequence](crate::api#the-mapping-rules).
    fn sites(&self) -> Sites;

    /// Mirrors [`AssemblyCx::registry`](flm_core::core::assembly::AssemblyCx::registry):
    /// the registry with which the document is made, through whose language
    /// the stage parses a text
    /// ([`parse_fragment`](crate::api::lang::parse_fragment)) and with which
    /// it composes a tree from parts
    /// ([`copy_pieces_into_value`](crate::api::lang::copy::copy_pieces_into_value)).
    /// What differs: a façade borrowing the context ([`FlmRegistry`]); it
    /// carries the durable table of the stage's feature.
    fn registry(&self) -> Box<dyn FlmRegistry + '_>;
}

/// Mirrors [`Site`](flm_core::core::assembly::Site): one use of a placing
/// command in one of the author's trees.
///
/// What differs: the record of the use is the text of each argument
/// ([`record`](Site::record)), where `flm-core`'s is what the command's
/// element read; the address of the node is not offered, since an assembly
/// stage reads no tree.
///
/// The trait is sealed: the adapter alone implements it.
pub trait Site: SiteCore {
    /// Mirrors [`Site::command`](flm_core::core::assembly::Site::command):
    /// the name of the command, as written, without the backslash.
    fn command(&self) -> String;

    /// Mirrors [`Site::record`](flm_core::core::assembly::Site::record): what
    /// the command's element read from the arguments of the use. What
    /// differs: the record of an extension's placing command is the plain
    /// text of each argument ([`plain_text_of`](flm_core::lang::text::plain_text_of)),
    /// in the order in which the command declares its arguments; `None` for
    /// an optional argument that the use does not give.
    fn record(&self) -> Vec<Option<String>>;
}

/// No flm-core counterpart: the sites that [`AssemblyCx::sites`] answers,
/// where `flm-core` answers a slice. Across a binding, the sites are a
/// [sequence](crate::api#the-mapping-rules): one handle with its length,
/// which a binding reads by index or iterates, as often as it needs; each
/// site is lent when it is read.
pub struct Sites {
    sites: Vec<Box<dyn Site>>,
}

impl Sites {
    /// The sequence of `sites`, in order.
    pub(crate) fn new(sites: Vec<Box<dyn Site>>) -> Sites {
        Sites { sites }
    }

    /// The number of sites.
    pub fn len(&self) -> usize {
        self.sites.len()
    }

    /// Whether there is no site.
    pub fn is_empty(&self) -> bool {
        self.sites.is_empty()
    }

    /// The site at the index `i`, or `None` past the last site.
    pub fn get(&self, i: usize) -> Option<Box<dyn Site>> {
        self.sites.get(i).map(|site| site.clone_box(Token::new()))
    }

    /// The sites, in order.
    pub fn iter(&self) -> impl Iterator<Item = Box<dyn Site>> + '_ {
        self.sites.iter().map(|site| site.clone_box(Token::new()))
    }

    /// The sites from the index `from` that a binding's pull answers, at
    /// most `max` of them; none from the end on. A site is a handle, whose
    /// size is fixed, so the bound `_bytes` on the JSON text of a group of
    /// data does not limit a group of sites.
    pub(crate) fn group(&self, from: usize, max: usize, _bytes: usize) -> Vec<Box<dyn Site>> {
        self.sites.iter().skip(from).take(max).map(|site| site.clone_box(Token::new())).collect()
    }
}

impl fmt::Debug for Sites {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sites").field("len", &self.sites.len()).finish()
    }
}

/// Mirrors [`AssemblyOut`](flm_core::core::assembly::AssemblyOut): the output
/// of one call of an assembly stage, the trees that the stage adds and the
/// diagnostics that it reports.
///
/// The trait is sealed: the adapter alone implements it.
pub trait AssemblyOut: Sealed {
    /// Mirrors [`AssemblyOut::add`](flm_core::core::assembly::AssemblyOut::add):
    /// adds a tree for `fragment` to the document, at `position`. The trees
    /// that one stage adds at one position keep the order of the calls; the
    /// same fragment added twice gives two trees of the document.
    fn add(&mut self, position: Position, fragment: &Fragment);

    /// Mirrors [`AssemblyOut::place`](flm_core::core::assembly::AssemblyOut::place):
    /// adds a tree for `fragment` to the document, placed at `site`, a site
    /// that the stage received ([`AssemblyCx::sites`]). A site takes one tree
    /// at most: a second tree placed at one site is not added, and the
    /// library reports the Error `flm.assembly.two-trees-at-site` at the
    /// site.
    fn place(&mut self, site: &dyn Site, fragment: &Fragment);

    /// Mirrors [`AssemblyOut::error_at`](flm_core::core::assembly::AssemblyOut::error_at):
    /// reports an Error at the use of the command of `site`, a site that the
    /// stage received; the document keeps it, and every run of the document
    /// reports it. What differs: the condition is data, its identifier
    /// `id` (one of the extension's own, such as
    /// `wordcount.place.unknown-name`), its message `message` and its data
    /// `data`, where `flm-core` takes a typed condition.
    ///
    /// # Errors
    ///
    /// The data cannot cross ([`ExtError::Value`]); nothing is reported
    /// then.
    fn error_at(&mut self, site: &dyn Site, id: &str, message: &str, data: Value) -> Result<(), ExtError>;

    /// Mirrors [`AssemblyOut::report`](flm_core::core::assembly::AssemblyOut::report):
    /// reports `diagnostic`; the document keeps it, and every run of the
    /// document reports it. The diagnostics that the stage reports with
    /// [`error_at`](AssemblyOut::error_at) and with `report` keep the order
    /// of the calls.
    ///
    /// What differs: the diagnostic is the extension API's, whose condition
    /// is data, at any severity. It stands at the span of the node given to
    /// [`Diagnostic::at`], a node of a tree that the stage made (the tree of
    /// a parsed fragment, or a composed tree). With no node, it stands at an
    /// empty span over an empty source of no origin, as the Error
    /// `flm.ext.handler-failed` of a failing stage does.
    ///
    /// # Errors
    ///
    /// The diagnostic's data cannot cross ([`ExtError::Value`]); nothing is
    /// reported then.
    fn report(&mut self, diagnostic: Diagnostic) -> Result<(), ExtError>;
}

fn _object_safe(_: &dyn AssemblyStage, _: &dyn AssemblyCx, _: &dyn Site, _: &dyn AssemblyOut) {}
