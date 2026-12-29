//! Placing commands: the function through which a feature declares one.
//!
//! A *placing command* is a command of the language whose node places a tree
//! of the document ([`crate::lang::placing`]). A *site* is one use of it in one
//! of the author's trees: when a document is made, the assembly stage that
//! lists the command receives its sites, and may return a tree for each
//! ([`crate::core::assembly`]).
//!
//! A feature declares a placing command with [`placing_command`], from a
//! [`PlacingCommand`]: the name of the command, its arguments, and a function
//! that reads from the arguments of a use what the assembly stage needs. The
//! function declares:
//!
//! - the element of the command, a block ([`FixedBlockRole`]), with the
//!   [`RecordUse`] aspect that calls the feature's function;
//! - the command, with the syntax [`SyntaxDef::Placing`] and the arguments the
//!   feature gives;
//! - the lowering rule of the element on every backend: a use at which a tree
//!   is placed writes the tree there (a [`SUBTREE`](pres::SUBTREE) node), as the
//!   `\input` command of a heading input does, with the same code; any other
//!   use writes nothing.
//!
//! The feature registers the assembly stage that lists the command
//! ([`AssemblyDecl::placing_command`](crate::core::assembly::AssemblyDecl::placing_command))
//! itself; the registry refuses a placing command that no assembly stage
//! lists.
//!
//! # A use outside the author's trees
//!
//! A use in a synthesized value, such as a text of the document's metadata
//! that `\metadata` shows, places nothing: the lowering rule reports
//! [`PlacingOutsideDocument`] at the command, and writes nothing. A use in a
//! tree that an assembly stage adds is reported when the document is made
//! ([`make_doc`](crate::core::assembly::make_doc)).
//!
//! The text of a citation entry holds inline content only: the `citations`
//! feature refuses an entry that holds the command, as it refuses an entry
//! that holds any block
//! ([`EntryNotInline`](crate::stdlib::features::citations::EntryNotInline)).

use std::any::Any;
use std::sync::Arc;

use techy::core::node::{BuildId, NodeRef};

use crate::core::assembly::RecordUse;
use crate::core::lowering::{
    DefaultMark, Lower, LowerCx, LowerError, Lowerer, Lowering, LoweringDecl, LoweringRule,
};
use crate::core::registry::{BuildError, FeatureBuilder};
use crate::lang::mint::{ArgDef, ElementDef, SyntaxDef};
use crate::lang::placing::PlacingOutsideDocument;
use crate::lang::Flm;
use crate::model::aspects::{BlockRoleAspect, BlockRole, FixedBlockRole};
use crate::model::element::ElementSpec;
use crate::model::names::{ElementName, Name, RuleName};
use crate::stdlib::backends::pres::{self, SubtreePayload};

/// What a feature gives to declare a placing command with
/// [`placing_command`]: the name of the command's element, the name of the
/// command, its arguments, the function that reads a use, and a description.
#[derive(Clone)]
pub struct PlacingCommand {
    element: ElementName,
    command: Name,
    args: Vec<ArgDef>,
    record: Arc<dyn RecordUse>,
    docs: String,
}

impl PlacingCommand {
    /// Returns the declaration of the placing command `command`, written
    /// without the backslash, of the element `element`, with the arguments
    /// `args`, in the order in which they are written, and no description.
    ///
    /// `record` reads from the node of a use, as parsed, what the assembly
    /// stage that receives the sites of the command needs
    /// ([`Site::record`](crate::core::assembly::Site::record)); it is called
    /// once for each site when a document is made. It reads the arguments of
    /// the use and nothing else of the tree: its value is all that the
    /// assembly stage receives of the author's trees, which are, when it is
    /// called, as parsed, before any rewrite.
    pub fn new<T, F>(
        element: impl Into<ElementName>,
        command: impl Into<Name>,
        args: Vec<ArgDef>,
        record: F,
    ) -> PlacingCommand
    where
        T: Any + Send + Sync,
        F: Fn(&NodeRef<'_, Flm>) -> T + Send + Sync + 'static,
    {
        PlacingCommand {
            element: element.into(),
            command: command.into(),
            args,
            record: Arc::new(RecordWith(record)),
            docs: String::new(),
        }
    }

    /// Sets the description of the command and of its element, and returns
    /// the declaration.
    pub fn docs(mut self, docs: impl Into<String>) -> PlacingCommand {
        self.docs = crate::kept_docs(docs);
        self
    }
}

/// The [`RecordUse`] aspect that calls a feature's function.
struct RecordWith<F>(F);

impl<T, F> RecordUse for RecordWith<F>
where
    T: Any + Send + Sync,
    F: Fn(&NodeRef<'_, Flm>) -> T + Send + Sync,
{
    fn record(&self, node: &NodeRef<'_, Flm>) -> Box<dyn Any + Send + Sync> {
        Box::new((self.0)(node))
    }
}

/// Declares, for the feature that `b` builds, the placing command `command`:
/// its element, the command, and the lowering rule of the element on every
/// backend, named `<element>.lower.default`. See the [module
/// documentation](self).
///
/// # Errors
///
/// Returns the error of a declaration that the builder refuses. Most
/// problems, such as a command that another feature declares, or a placing
/// command that no assembly stage lists
/// ([`BuildError::PlacingCommandWithoutStage`]), are reported when the
/// registry is built.
pub fn placing_command(b: &mut FeatureBuilder<'_>, command: PlacingCommand) -> Result<(), BuildError> {
    let PlacingCommand { element, command, args, record, docs } = command;
    let spec = ElementSpec::new(element.clone())
        .docs(docs.clone())
        .with::<dyn BlockRoleAspect>(Arc::new(FixedBlockRole(BlockRole::Block)))
        .with::<dyn RecordUse>(record);
    b.element(
        ElementDef::new(b.feature().clone(), [command], SyntaxDef::Placing { args }, Arc::new(spec))
            .docs(docs),
    )?;
    b.peer_element::<SubtreePayload>(pres::SUBTREE, "the tree placed at a use of a placing command")?;
    let rule = LoweringRule::new(
        RuleName::from(format!("{element}.lower.default")),
        element,
        LoweringDecl::new().produces(pres::SUBTREE),
        Arc::new(PlacingRule),
        DefaultMark::Everywhere,
    )
    .docs(
        "a use at which a tree is placed lowers to a `flm.pres.subtree` node that gives the \
         tree; any other use lowers to nothing",
    );
    b.lowering_rule(rule)
}

/// The lowering rule of a placing command: the placed tree, or nothing.
struct PlacingRule;

impl Lower for PlacingRule {
    fn lower(
        &self,
        node: NodeRef<'_, Flm>,
        cx: &mut LowerCx<'_>,
        lw: &mut dyn Lowerer,
    ) -> Result<Lowering, LowerError> {
        if let Some(subtree) = placed_tree(cx, lw)? {
            return Ok(Lowering::Emit(vec![subtree]));
        }
        if lw.tree_id().is_value() {
            let command = node.name().unwrap_or_default().to_string();
            lw.error(PlacingOutsideDocument { command }, node.span().clone());
        }
        Ok(Lowering::Emit(Vec::new()))
    }
}

/// Returns the node that writes the tree that the node being lowered places,
/// a [`SUBTREE`](pres::SUBTREE) node, or `None` when the node places no tree
/// ([`Lowerer::placement`]).
///
/// The rules of the placing nodes share it: the rule of a placing command and
/// the rule of `\input` ([`InputRule`](crate::stdlib::features::input::InputRule)).
/// A rule that calls it declares that it produces
/// [`SUBTREE`](pres::SUBTREE).
///
/// # Errors
///
/// Returns the error of building the node.
pub(crate) fn placed_tree(
    cx: &mut LowerCx<'_>,
    lw: &mut dyn Lowerer,
) -> Result<Option<BuildId>, LowerError> {
    let Some(tree) = lw.placement() else { return Ok(None) };
    let subtree = lw.pres_with(cx, &ElementName::from(pres::SUBTREE), SubtreePayload { tree }, Vec::new())?;
    Ok(Some(subtree))
}
