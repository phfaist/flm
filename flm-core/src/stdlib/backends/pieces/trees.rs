//! This module defines what the `pieces` feature does for the pieces that are
//! trees of the document ([`PieceForm::Tree`]): the assembly stage that adds
//! their trees to every document ([`ADD_TREES`]), the commands with which an
//! author places them ([`piece_command`]), and the table that tells which
//! trees hold which pieces ([`TREES`], [`PieceTrees`]).
//!
//! # The trees of the pieces
//!
//! The content of a piece that is a tree of the document is a node of the
//! piece's *piece element*, built by the function that the feature offering
//! the piece gives ([`BuildPieceNode`]). When a document is made, the assembly
//! stage [`ADD_TREES`] (`flm.pieces.add-trees`) adds these nodes to it:
//!
//! - For each use of a command declared with [`piece_command`], one tree
//!   placed at the use, which holds the nodes of the pieces that the use
//!   shows, in the order in which the use shows them. A piece is shown once: a
//!   later use that shows it again shows its other pieces, and the stage
//!   reports the piece shown again ([`PieceShownTwice`]). A use that shows no
//!   piece places no tree.
//! - For each piece that no use shows, one tree of its own, which holds the
//!   piece's node: before the author's trees for a piece placed before the
//!   content, after them for a piece placed after it, in the order of the
//!   service slot [`SLOT`](super::SLOT).
//!
//! The trees are trees of the document in every respect: the rewrite stages
//! run over them, and a heading in a piece is numbered in the document's order
//! and listed in the table of contents.
//!
//! # Placing a piece with a command
//!
//! A feature declares a command that places pieces with [`piece_command`]: the
//! command, its arguments, the function that reads a use, and the function
//! that says which pieces a use shows, in order, from what was read. The
//! function makes two peer contributions, so that the feature also builds in a
//! registry without the `pieces` feature: the command's entry in the service
//! slot [`COMMANDS_SLOT`], and the placing command itself
//! ([`crate::stdlib::placing`]), declared where that slot exists. The assembly
//! stage [`ADD_TREES`] lists every command of the slot among the commands whose
//! sites it receives
//! ([`AssemblyDecl::placing_command`](crate::core::assembly::AssemblyDecl::placing_command)).
//!
//! The stage calls the function of the command once for each use, with the
//! registry and a [`PieceUse`]. The function gives the pieces that the use
//! shows, each with the text by which the author names it in the command
//! ([`PieceUse::show`]), and reports the faults of the arguments of the use
//! with conditions of its own feature ([`PieceUse::error`]): the rules of the
//! arguments of a command belong to the feature that declares it. The stage
//! reports a piece that a use shows again ([`PieceShownTwice`]), which only it
//! can detect, across the uses of every command.
//!
//! A piece that an author places with a command is part of the content: each
//! backend writes it at the command, and it has no output region and is not
//! among the pieces that a template places. The selection of the pieces of a
//! render ([`PiecesRenderOptions`](super::PiecesRenderOptions)) does not apply
//! to it. A command whose node is lowered inside the own tree of another
//! piece, such as a command in a note that a list of notes shows, places the
//! piece inside that piece's output ([`trees_placed_in_pieces`]): it is
//! written where the other piece is written, and nowhere when the render
//! leaves the other piece out.
//!
//! # Which trees hold which pieces
//!
//! The document records nothing about pieces: which pieces a tree holds is
//! read from the tree. The function [`pieces_of_tree`] holds the rule: the
//! pieces of the nodes of piece elements at the top level of a tree, its root
//! and the root's children, in the order of the nodes. The stage
//! [`FIND_TREES`] (`flm.pieces.find-trees`) writes the table [`TREES`] with
//! it: for each tree of the run whose top level holds nodes of piece elements,
//! the pieces of those nodes.
//! A tree in this table that the document lists in its own right, rather than
//! placing it at a use, is the *own tree* of its piece ([`own_trees`]). The
//! *content* of a document, which a backend writes as its content, is the
//! trees of the run without the own trees of the pieces ([`content_trees`]).
//!
//! A tree that a node places is written where that node is written. The
//! content of a document can be lowered inside the own tree of a piece, as
//! the content of a note is lowered inside the list that shows it; a tree
//! placed there belongs to the output of that piece. The function
//! [`trees_placed_in_pieces`] gives these trees, read from the backend's
//! lowered trees: the trees that the lowered own trees of the pieces place,
//! directly or through other placed trees. A backend writes them inside their
//! piece, and does not write them at the top level of the content: the trees
//! that it writes there are those of [`content_trees_outside_pieces`].
//!
//! A piece element is a synthesized element, which no author writes: only the
//! function of its piece makes its nodes.
//!
//! [`BuildPieceNode`]: crate::core::piece::BuildPieceNode

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use techy::core::node::{NodeRef, NodeTree};
use techy::error::{Diagnostic, DiagnosticInfo};
use techy::serialize::SerialValue;

use crate::core::assembly::{AssemblyCx, AssemblyDecl, AssemblyOut, AssemblyStage, Position, Site};
use crate::core::data::store::StageOut;
use crate::core::data::table::{PieceClass, ProjectCx, Table, TableName};
use crate::core::piece::{PieceDecl, PieceForm, PiecePlace};
use crate::core::plan::PlanCx;
use crate::core::registry::{BuildError, FeatureBuilder, Finalizer, FlmRegistry};
use crate::core::run::StageCx;
use crate::core::stage::{Effect, Needs, Scope, Stage, StageDecl};
use crate::lang::copy::{ValueContent, ValuePiece, copy_pieces_into_value};
use crate::lang::mint::ArgDef;
use crate::lang::{Flm, FlmDiagnostics, guard};
use crate::model::addr::TreeId;
use crate::model::doc::{Fragment, FragmentLayout};
use crate::model::element::element_of;
use crate::model::names::{ElementName, Name};
use crate::stdlib::backends::lowering::LoweredTrees;
use crate::stdlib::backends::pres::{SubtreePayload, payload_of};
use crate::stdlib::placing::{PlacingCommand, placing_command};

use super::error::{InvalidPiece, PieceNodeMissing, PiecePlacingFailed, PieceShownTwice};
use super::feature::declared_pieces;

/// The name of the service slot `flm.pieces.commands`, to which a feature
/// contributes, through [`piece_command`], the entry of each command that
/// places pieces ([`PieceCommandEntry`]).
pub const COMMANDS_SLOT: &str = "flm.pieces.commands";

/// The name of the assembly stage `flm.pieces.add-trees`, which adds the trees
/// of the pieces that are trees of the document to every document (see the
/// [module documentation](self)).
pub const ADD_TREES: &str = "flm.pieces.add-trees";

/// The name of the stage `flm.pieces.find-trees`, which writes the table
/// [`TREES`] from the top level of each tree of the run
/// ([`pieces_of_tree`]).
pub const FIND_TREES: &str = "flm.pieces.find-trees";

/// The table `flm.pieces.trees` ([`PieceTrees`]): for each tree of the run
/// whose top level holds nodes of piece elements, the pieces of those nodes
/// ([`pieces_of_tree`]). The stage [`FIND_TREES`] writes it.
pub const TREES: TableName<PieceTrees> = TableName::new("flm.pieces.trees");

/// What a feature gives to declare a command that places pieces with
/// [`piece_command`]: the command's placing declaration, and the function
/// that says which pieces a use shows.
#[derive(Clone)]
pub struct PieceCommand {
    command: Name,
    placing: PlacingCommand,
    shows: Arc<ShowsPieces>,
}

/// The function of a command that places pieces, which gives, with the
/// registry, the pieces that a use shows, and reports the faults of its
/// arguments, through the [`PieceUse`] of the use.
type ShowsPieces = dyn Fn(&FlmRegistry, &mut PieceUse<'_>) + Send + Sync;

impl PieceCommand {
    /// Returns the declaration of the command `command`, written without the
    /// backslash, of the element `element`, with the arguments `args`, in the
    /// order in which they are written, and no description.
    ///
    /// `record` reads from the node of a use, as parsed, what `shows` needs,
    /// as for [`PlacingCommand::new`]. The assembly stage [`ADD_TREES`] calls
    /// `shows` once for each use, with what `record` read, the registry with
    /// which the document is made, and the [`PieceUse`] of the use. `shows`
    /// gives the pieces that the use shows, in the order in which the use
    /// shows them ([`PieceUse::show`]); each is a piece that is a tree of the
    /// document ([`PieceForm::Tree`]). It reports each fault of the arguments
    /// of the use, such as a name that is not one that the command accepts,
    /// with a condition of its own feature ([`PieceUse::error`]). The stage
    /// reports a piece that a use shows again ([`PieceShownTwice`]).
    ///
    /// `shows` reads what it needs of the registry when it is called, such as
    /// the values of a service slot, which are not all contributed when
    /// `shows` is made.
    pub fn new<T, F, S>(
        element: impl Into<ElementName>,
        command: impl Into<Name>,
        args: Vec<ArgDef>,
        record: F,
        shows: S,
    ) -> PieceCommand
    where
        T: Any + Send + Sync,
        F: Fn(&NodeRef<'_, Flm>) -> T + Send + Sync + 'static,
        S: Fn(&T, &FlmRegistry, &mut PieceUse<'_>) + Send + Sync + 'static,
    {
        let command = command.into();
        let placing = PlacingCommand::new(element, command.clone(), args, record);
        let shows = Arc::new(move |registry: &FlmRegistry, piece_use: &mut PieceUse<'_>| {
            let site = piece_use.site;
            if let Some(record) = site.record::<T>() {
                shows(record, registry, piece_use);
            }
        });
        PieceCommand { command, placing, shows }
    }

    /// Sets the description of the command and of its element, and returns
    /// the declaration.
    pub fn docs(mut self, docs: impl Into<String>) -> PieceCommand {
        self.placing = self.placing.docs(docs);
        self
    }
}

/// The entry of one command that places pieces, a value of the service slot
/// [`COMMANDS_SLOT`]: the command's name and the function that gives the
/// pieces that a use shows and reports the faults of its arguments (see
/// [`PieceCommand::new`]). [`piece_command`] contributes it.
pub struct PieceCommandEntry {
    command: Name,
    shows: Arc<ShowsPieces>,
}

impl PieceCommandEntry {
    /// Returns the name of the command, without the backslash.
    pub fn command(&self) -> &Name {
        &self.command
    }

    /// Calls the function of the command for the use of `piece_use`, with the
    /// registry `registry`: the function gives, through `piece_use`, the
    /// pieces that the use shows, in order, and reports the faults of the
    /// arguments of the use. Nothing is given for a use whose record is not
    /// the one that the command's element reads.
    pub fn shows(&self, registry: &FlmRegistry, piece_use: &mut PieceUse<'_>) {
        (self.shows)(registry, piece_use)
    }
}

impl fmt::Debug for PieceCommandEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PieceCommandEntry").field("command", &self.command).finish_non_exhaustive()
    }
}

/// One use of a command that places pieces, as the function of the command
/// ([`PieceCommand::new`]) receives it: the function gives the pieces that the
/// use shows ([`PieceUse::show`]) and reports the faults of the arguments of
/// the use ([`PieceUse::error`]).
///
/// The assembly stage [`ADD_TREES`] makes it for each use, and places at the
/// use the pieces given. The function adds and places no tree itself.
pub struct PieceUse<'a> {
    site: &'a Site,
    out: &'a mut AssemblyOut,
    shown: Vec<(Name, Option<String>)>,
}

impl<'a> PieceUse<'a> {
    /// Returns the use of the command of `site`, which reports into `out`.
    fn new(site: &'a Site, out: &'a mut AssemblyOut) -> PieceUse<'a> {
        PieceUse { site, out, shown: Vec::new() }
    }

    /// Shows the piece `piece` at the use, after the pieces of the earlier
    /// calls; `piece` is the name of a piece that is a tree of the document
    /// ([`PieceForm::Tree`]).
    ///
    /// `written` is the text by which the author names the piece in this
    /// command: the text written in its argument or, for a use with no
    /// argument that names a piece, the name that the author would write
    /// there. It is `None` for a command that has no argument that names a
    /// piece. The stage quotes it when it reports the piece shown again
    /// ([`PieceShownTwice`]).
    pub fn show(&mut self, piece: impl Into<Name>, written: Option<String>) {
        self.shown.push((piece.into(), written));
    }

    /// Reports an Error of `condition` at the use, a fault of its arguments
    /// that the feature of the command finds
    /// ([`AssemblyOut::error_at`]).
    pub fn error(&mut self, condition: impl DiagnosticInfo) {
        self.out.error_at(self.site, condition);
    }
}

impl fmt::Debug for PieceUse<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PieceUse").field("site", self.site).field("shown", &self.shown).finish_non_exhaustive()
    }
}

/// Declares, for the feature that `b` builds, the command `command`, which
/// places at each use the pieces that the use shows (see the [module
/// documentation](self#placing-a-piece-with-a-command)).
///
/// The function makes two peer contributions: the command's entry
/// ([`PieceCommandEntry`]) in the service slot [`COMMANDS_SLOT`], and the
/// placing command, with its element and its lowering rule
/// ([`placing_command`]). A registry without the `pieces` feature drops the
/// first and does not declare the command.
///
/// At each use, the function that `command` holds gives the pieces that the
/// use shows and reports the faults of the arguments of the use
/// ([`PieceCommand::new`]); the assembly stage [`ADD_TREES`] places the pieces
/// and reports a piece that a use shows again.
///
/// # Errors
///
/// Returns the error of a contribution that the builder refuses.
pub fn piece_command(b: &mut FeatureBuilder<'_>, command: PieceCommand) -> Result<(), BuildError> {
    let PieceCommand { command, placing, shows } = command;
    b.peer_slot(COMMANDS_SLOT, Arc::new(PieceCommandEntry { command, shows }))?;
    b.finalizer(Arc::new(DeclareCommand { placing }))
}

/// The build hook (a [`Finalizer`]) of a feature that calls
/// [`piece_command`]: it declares the placing command where the service slot
/// [`COMMANDS_SLOT`] exists, the slot whose commands the assembly stage
/// [`ADD_TREES`] receives.
struct DeclareCommand {
    placing: PlacingCommand,
}

impl Finalizer for DeclareCommand {
    fn finalize(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        let slot = b.services().is_some_and(|services| services.slot(COMMANDS_SLOT).is_some());
        if !slot {
            return Ok(());
        }
        placing_command(b, self.placing.clone())
    }
}

/// The build hook (a [`Finalizer`]) of the `pieces` feature that registers
/// the assembly stage [`ADD_TREES`], with the commands of the service slot
/// [`COMMANDS_SLOT`].
pub(super) struct RegisterAddTrees;

impl Finalizer for RegisterAddTrees {
    fn finalize(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        let commands: Vec<Arc<PieceCommandEntry>> = b
            .services()
            .map(|services| services.shared_named::<PieceCommandEntry>(COMMANDS_SLOT).cloned().collect())
            .unwrap_or_default();
        b.assembly_stage(Arc::new(AddPieceTrees { commands }))
    }
}

/// The assembly stage [`ADD_TREES`] (see the [module documentation](self)).
struct AddPieceTrees {
    commands: Vec<Arc<PieceCommandEntry>>,
}

impl AssemblyStage for AddPieceTrees {
    fn decl(&self) -> AssemblyDecl {
        let decl = AssemblyDecl::new(ADD_TREES).docs(
            "adds the nodes of the pieces that are trees of the document: at each use of a \
             command that shows them, or else in a tree of their own before or after the \
             author's trees",
        );
        self.commands.iter().fold(decl, |decl, entry| decl.placing_command(entry.command.clone()))
    }

    fn assemble(&self, cx: &AssemblyCx<'_>, out: &mut AssemblyOut) {
        let registry = cx.registry();
        let pieces: Vec<&PieceDecl> = declared_pieces(registry).filter(|decl| decl.element().is_some()).collect();
        let mut nodes: Vec<Option<Arc<Fragment>>> =
            pieces.iter().map(|decl| piece_node(registry, decl, out)).collect();
        let mut shown = vec![false; pieces.len()];
        for site in cx.sites() {
            let Some(entry) = self.commands.iter().find(|entry| &entry.command == site.command()) else {
                continue;
            };
            let mut piece_use = PieceUse::new(site, out);
            entry.shows(registry, &mut piece_use);
            let shows = piece_use.shown;
            let mut fragments: Vec<Arc<Fragment>> = Vec::new();
            for (name, written) in shows {
                let Some(at) = pieces.iter().position(|decl| decl.name == name) else {
                    let valid: Vec<&str> = pieces.iter().map(|decl| decl.name.as_str()).collect();
                    out.error_at(
                        site,
                        InvalidPiece {
                            command: site.command().to_string(),
                            piece: name.to_string(),
                            valid: valid.join("’, ‘"),
                        },
                    );
                    continue;
                };
                if shown[at] {
                    out.error_at(
                        site,
                        PieceShownTwice { command: site.command().to_string(), piece: name.to_string(), written },
                    );
                    continue;
                }
                shown[at] = true;
                if let Some(fragment) = nodes[at].take() {
                    fragments.push(fragment);
                }
            }
            match joined(registry, fragments) {
                Ok(Some(fragment)) => out.place(site, fragment),
                Ok(None) => {}
                Err(detail) => {
                    out.error_at(site, PiecePlacingFailed { command: site.command().to_string(), detail })
                }
            }
        }
        for (decl, node) in pieces.iter().zip(nodes) {
            let Some(fragment) = node else { continue };
            let position = match decl.place {
                PiecePlace::BeforeContent => Position::Before,
                PiecePlace::AfterContent => Position::After,
            };
            out.add(position, fragment);
        }
    }
}

/// Returns the node of the piece `decl`, a piece that is a tree of the
/// document, built for a document made with `registry`; or `None`, with the
/// diagnostic in `out`, when it cannot be built or holds no node of the piece
/// element at its top level.
fn piece_node(registry: &FlmRegistry, decl: &PieceDecl, out: &mut AssemblyOut) -> Option<Arc<Fragment>> {
    let PieceForm::Tree { element, node } = &decl.form else { return None };
    let fragment = match node.build(registry) {
        Ok(fragment) => fragment,
        Err(diagnostic) => {
            out.report(diagnostic);
            return None;
        }
    };
    if !pieces_of_tree(registry, fragment.tree()).contains(&decl.name) {
        out.report(Diagnostic::error(
            PieceNodeMissing { piece: decl.name.to_string(), element: element.to_string() },
            fragment.tree().root().span().clone(),
        ));
        return None;
    }
    Some(fragment)
}

/// Returns one fragment holding the top-level nodes of every fragment of
/// `fragments`, in order: the one fragment itself when there is one, a copy
/// of their nodes in a new tree when there are several, and `None` when there
/// is none.
///
/// # Errors
///
/// Returns the description of the failure of the copy.
fn joined(registry: &FlmRegistry, fragments: Vec<Arc<Fragment>>) -> Result<Option<Arc<Fragment>>, String> {
    let Some(first) = fragments.first() else { return Ok(None) };
    if fragments.len() == 1 {
        return Ok(Some(Arc::clone(first)));
    }
    let guard = registry.lang().guard();
    let tree = guard::on_worker_thread(|| {
        let roots: Vec<NodeRef<'_, Flm>> = fragments.iter().map(|fragment| fragment.tree().root()).collect();
        let pieces: Vec<ValuePiece<'_, '_>> = roots
            .iter()
            .flat_map(|root| {
                let nodes: Vec<NodeRef<'_, Flm>> =
                    if root.is_list() { root.children().iter().collect() } else { vec![*root] };
                nodes.into_iter().map(ValuePiece::Node)
            })
            .collect();
        copy_pieces_into_value(&pieces, &roots[0], ValueContent::Own, guard).map_err(|error| error.to_string())
    })
    .map_err(|error| error.to_string())??;
    let mut diags = FlmDiagnostics::new();
    for diagnostic in fragments.iter().flat_map(|fragment| fragment.diags().iter()) {
        diags.push(diagnostic.clone());
    }
    Ok(Some(Arc::new(Fragment::new(Arc::clone(first.source()), tree, diags, FragmentLayout::Blocks))))
}

/// The value of the table [`TREES`] (`flm.pieces.trees`): for each tree of the
/// run whose top level holds nodes of piece elements, the names of the pieces
/// of those nodes, in the order of the nodes.
///
/// The stage [`FIND_TREES`] writes it, the entry of each tree being what
/// [`pieces_of_tree`] returns for the tree. A tree without such a node has no
/// entry. See the [module documentation](self#which-trees-hold-which-pieces).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PieceTrees {
    /// The names of the pieces of each tree, keyed by the tree's identifier.
    pub trees: BTreeMap<TreeId, Vec<Name>>,
}

impl PieceTrees {
    /// Returns the names of the pieces whose nodes the top level of the tree
    /// `tree` holds, in order; an empty slice for a tree without such a node.
    pub fn pieces_of(&self, tree: TreeId) -> &[Name] {
        self.trees.get(&tree).map(Vec::as_slice).unwrap_or(&[])
    }
}

impl Table for PieceTrees {
    fn absorb(&mut self, piece: PieceTrees) {
        self.trees.extend(piece.trees);
    }

    /// Serializes the table as a map from each tree identifier, such as
    /// `tree#2`, to the list of the names of its pieces.
    fn project(&self, _cx: &dyn ProjectCx) -> SerialValue {
        SerialValue::Map(
            self.trees
                .iter()
                .map(|(tree, names)| {
                    let names = names.iter().map(|name| SerialValue::Str(name.to_string())).collect();
                    (tree.to_string(), SerialValue::List(names))
                })
                .collect(),
        )
    }

    fn piece_class(&self) -> PieceClass {
        if self.trees.is_empty() { PieceClass::Empty } else { PieceClass::DocumentFact }
    }
}

/// Returns the own trees of the pieces in the run of `cx`: the trees of
/// `trees` that the document lists in its own right, rather than placing them
/// at a use of a command (see the [module
/// documentation](self#which-trees-hold-which-pieces)).
pub fn own_trees(cx: &StageCx<'_>, trees: &PieceTrees) -> BTreeSet<TreeId> {
    let content = cx.doc().content();
    trees.trees.keys().copied().filter(|id| content.placed_at(*id).is_none()).collect()
}

/// Returns the trees of the run of `cx` that make the document's content, in
/// the order of [`StageCx::trees`]: every tree of the run but the own trees of
/// the pieces ([`own_trees`]).
///
/// A backend writes these trees as the document's content, except the trees
/// that the own tree of a piece places ([`trees_placed_in_pieces`]): it
/// writes those inside that piece. [`content_trees_outside_pieces`] returns
/// the trees of the content without them. A backend writes the own tree of a
/// piece as the piece when the render places the piece, and nowhere otherwise.
pub fn content_trees(cx: &StageCx<'_>, trees: &PieceTrees) -> Vec<TreeId> {
    let own = own_trees(cx, trees);
    cx.trees().map(|(id, _)| id).filter(|id| !own.contains(id)).collect()
}

/// Returns the trees of the run of `cx` that belong to the output of a piece:
/// the trees that the lowered own trees of the pieces ([`own_trees`]) place,
/// directly or through other placed trees. `lowered` is the backend's lowered
/// trees (`flm.lowered.<backend>`), in which a tree places another at a
/// `flm.pres.subtree` node ([`SubtreePayload`]).
///
/// A backend writes such a tree inside the piece whose own tree places it, at
/// the node that places it, and not at the top level of the content: when
/// the render places the piece, the tree is written there, and nowhere
/// otherwise. A tree of this set whose lowered form is absent places no other
/// tree. See the [module
/// documentation](self#which-trees-hold-which-pieces).
pub fn trees_placed_in_pieces(cx: &StageCx<'_>, trees: &PieceTrees, lowered: &LoweredTrees) -> BTreeSet<TreeId> {
    let mut placed = BTreeSet::new();
    let mut pending: Vec<TreeId> = own_trees(cx, trees).into_iter().collect();
    while let Some(id) = pending.pop() {
        let Some(tree) = lowered.get(id) else { continue };
        for node in tree.tree.iter_storage_order() {
            if let Some(payload) = payload_of::<SubtreePayload>(&node) {
                if placed.insert(payload.tree) {
                    pending.push(payload.tree);
                }
            }
        }
    }
    placed
}

/// Returns the trees of the run of `cx` that a backend writes as the
/// document's content, in the order of [`StageCx::trees`]: the trees of
/// [`content_trees`] but those that belong to the output of a piece
/// ([`trees_placed_in_pieces`]). `lowered` is the backend's lowered trees
/// (`flm.lowered.<backend>`).
///
/// A backend whose lowered trees hold the own trees of the pieces takes the
/// trees of its content from this function, whether it writes the pieces or
/// not: a tree that the own tree of a piece places is written inside that
/// piece, and nowhere when the piece is not written. For a backend that
/// lowers no own tree of a piece, the list is that of [`content_trees`]. A
/// tree of the list that another tree of the list places is written where it
/// is placed. See the [module
/// documentation](self#which-trees-hold-which-pieces).
pub fn content_trees_outside_pieces(cx: &StageCx<'_>, trees: &PieceTrees, lowered: &LoweredTrees) -> Vec<TreeId> {
    let in_pieces = trees_placed_in_pieces(cx, trees, lowered);
    content_trees(cx, trees).into_iter().filter(|id| !in_pieces.contains(id)).collect()
}

/// Returns the names of the pieces whose nodes the top level of the tree
/// `tree` holds, in the order of the nodes; empty for a tree without such a
/// node.
///
/// The top level is the root of `tree` and the root's children. A node there
/// holds a piece when the name of its element is the piece element of a
/// piece that `registry` declares as a tree of the document
/// ([`PieceForm::Tree`]). The registry refuses two such pieces that name one
/// piece element ([`BuildError::PieceElementTwice`]), so a node holds at most
/// one piece.
///
/// The function reads the tree and the registry, and nothing of a run, so it
/// serves for any tree: the stage [`FIND_TREES`] calls it for each tree of the
/// run to write the table [`TREES`], and the assembly stage [`ADD_TREES`]
/// calls it to check the node of each piece that it builds. See the [module
/// documentation](self#which-trees-hold-which-pieces).
pub fn pieces_of_tree(registry: &FlmRegistry, tree: &NodeTree<Flm>) -> Vec<Name> {
    let elements: Vec<(&ElementName, &Name)> =
        declared_pieces(registry).filter_map(|decl| Some((decl.element()?, &decl.name))).collect();
    if elements.is_empty() {
        return Vec::new();
    }
    let root = tree.root();
    std::iter::once(root)
        .chain(root.children().iter())
        .filter_map(|node| {
            let name = &element_of(&node).name;
            elements.iter().find(|(element, _)| *element == name).map(|(_, piece)| (*piece).clone())
        })
        .collect()
}

/// The stage [`FIND_TREES`] (`flm.pieces.find-trees`), which writes the table
/// [`TREES`] from the top level of each tree of the run ([`pieces_of_tree`]).
///
/// It declares no read: it reads the trees of the run and the registry.
pub(super) struct FindPieceTrees;

impl Stage for FindPieceTrees {
    fn decl(&self) -> StageDecl {
        StageDecl::new(FIND_TREES, Effect::Compute, Scope::Document).writes(TREES).docs(
            "records in `flm.pieces.trees` the trees whose top level holds the nodes of pieces, \
             with the pieces of those nodes",
        )
    }

    fn needs(&self, _cx: &PlanCx<'_>) -> Needs {
        Needs::new()
    }

    fn run(&self, cx: &StageCx<'_>, out: &mut StageOut<'_>) {
        let registry = cx.registry();
        let mut found = PieceTrees::default();
        for (id, tree) in cx.trees() {
            let names = pieces_of_tree(registry, tree);
            if !names.is_empty() {
                found.trees.insert(id, names);
            }
        }
        // The write is declared above, so the table is always obtainable.
        if let Ok(table) = out.table(TREES) {
            *table = found;
        }
    }
}
