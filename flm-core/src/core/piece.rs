//! Pieces: the parts of the output that a backend places before or after the
//! document's content. This module holds the declaration of a piece
//! ([`PieceDecl`], [`PieceForm`], [`PiecePlace`]), the function that builds
//! the node of a piece that is a tree of the document ([`BuildPieceNode`]),
//! and the type of the content of a piece that is a value ([`Piece`]).
//!
//! A piece is a part of the output that a feature declares by a name, and
//! that a backend places before or after the document's content (the title,
//! the table of contents, the list of footnotes), or that the template of a
//! host places ([pieces](crate::guide::concepts_overview#pieces)). Its content
//! comes from one of two places, the two forms of its declaration
//! ([`PieceForm`]):
//!
//! - **A value.** A stage of the feature, the piece's **builder**, builds the
//!   content once, over the whole document, into a table named for the piece.
//!   The content is a [`Piece`], a synthesized value: a small tree that a
//!   stage builds while a run is under way, held outside the document's trees
//!   ([synthesized
//!   values](crate::guide::concepts_overview#synthesized-values)). A consumer
//!   brings it up to date before reading it as document content ([value
//!   catch-up](crate::guide::concepts_overview#value-catch-up)). Because the
//!   content is a table, another stage that writes the same table replaces
//!   the builder when a plan request prefers that stage.
//! - **A tree of the document.** The content is a node of a tree of the
//!   document: a node of the piece's **piece element**, which holds the
//!   piece's content. The `pieces` feature adds the tree when the document is
//!   made ([`crate::stdlib::backends::pieces`]): a tree of the piece's own,
//!   whose top level holds the piece's node, before or after the author's
//!   trees as the piece's place says; or, where the author places the piece
//!   with a command, the tree placed at that command. The feature that offers
//!   the piece gives the function that builds its node ([`BuildPieceNode`]).
//!   The content is then a part of the document in every respect: the rewrite
//!   stages run over it, and a heading in it is numbered in the document's
//!   order and listed in the table of contents.
//!
//! A feature that offers a piece contributes its declaration to the service
//! slot `flm.pieces` that the `pieces` feature owns
//! ([`stdlib::backends::pieces::SLOT`](crate::stdlib::backends::pieces::SLOT)).
//! The rendering belongs to each backend: the content of a value is lowered
//! by a stage of the backend with the lowering rules the plan selected for
//! that backend, and the tree of a piece by the backend's lowering stage, as
//! every tree is. The backend writes each piece that the render places into
//! its output, as an [output region](crate::core::region) of its own on HTML
//! and on the two LaTeX backends, inside the printed text on the text backend.
//! That machinery is in [`crate::stdlib::backends::pieces`].
//!
//! Because the content is built from document elements, and never a string or
//! a tree of one backend's own elements, one builder serves every backend, and
//! a stage that replaces the builder changes the piece on every output at
//! once.
//!
//! A piece in this sense is unrelated to a table piece, the part of one table
//! that one stage invocation produced ([`Table::absorb`], [`PieceClass`]).
//!
//! This module depends on no backend and no feature: it holds only the values
//! a feature declares a piece with.

use std::fmt;
use std::sync::Arc;

use techy::core::node::NodeTree;
use techy::serialize::SerialValue;

use crate::core::data::table::{PieceClass, ProjectCx, Table, TableHandle};
use crate::core::registry::{BuildError, FlmRegistry};
use crate::core::services::Services;
use crate::lang::{Flm, FlmDiagnostic};
use crate::model::doc::Fragment;
use crate::model::names::{ElementName, Name};

/// Where a backend places a piece: before or after the document's content.
/// Written in settings as `before-content` or `after-content`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum PiecePlace {
    /// Before the document's content.
    BeforeContent,
    /// After the document's content.
    AfterContent,
}

impl PiecePlace {
    /// Returns the place's name as a serialized table or a message writes
    /// it: `before-content` or `after-content`.
    pub fn as_str(self) -> &'static str {
        match self {
            PiecePlace::BeforeContent => "before-content",
            PiecePlace::AfterContent => "after-content",
        }
    }
}

/// The declaration of one piece: its name, where its content comes from (its
/// [form](PieceForm)), where a backend places it, and whether a render places
/// it by default.
///
/// A feature that offers a piece contributes this declaration to the service
/// slot [`flm.pieces`](crate::stdlib::backends::pieces::SLOT) as a peer
/// contribution
/// ([`FeatureBuilder::peer_slot`](crate::core::registry::FeatureBuilder::peer_slot)),
/// so that the feature also builds in a registry without the `pieces`
/// feature. What else it does follows the form of the declaration:
///
/// - for a piece that is a value ([`PieceDecl::new`]), it declares the table
///   [`PieceDecl::table`], of value type [`Piece`]
///   ([`FeatureBuilder::table`](crate::core::registry::FeatureBuilder::table)),
///   and registers the builder stage that writes that table;
/// - for a piece that is a tree of the document ([`PieceDecl::tree`]), it
///   declares the piece element, with its lowering rules; the declaration
///   holds the function that builds the piece's node. The `pieces` feature
///   adds the piece's tree to every document
///   ([`crate::stdlib::backends::pieces`]).
///
/// When two pieces have the same place, a backend places them in the order of
/// their contributions to the slot. Which pieces a render places is decided
/// by [`selected_pieces`](crate::stdlib::backends::pieces::selected_pieces).
///
/// # Examples
///
/// ```
/// use flm_core::core::piece::{PieceDecl, PiecePlace};
///
/// let decl = PieceDecl::new("my.notes", PiecePlace::AfterContent, "the notes");
/// assert_eq!(decl.table().map(|table| table.name().as_str()), Some("my.notes"));
/// assert!(decl.default_on);
/// assert!(!decl.default_on(false).default_on);
/// ```
#[derive(Debug, Clone)]
pub struct PieceDecl {
    /// The piece's name: a dotted name the contributing feature owns, such as
    /// `mypkg.notes`. The render options
    /// ([`PiecesRenderOptions`](crate::stdlib::backends::pieces::PiecesRenderOptions))
    /// refer to the piece by this name.
    pub name: Name,
    /// Where the piece's content comes from: a table that a builder stage
    /// writes, or a tree of the document.
    pub form: PieceForm,
    /// Where a backend places the piece.
    pub place: PiecePlace,
    /// Whether every render places the piece unless the render options leave
    /// it out. A piece declared `false` is placed only when the render options
    /// include it.
    pub default_on: bool,
    /// A description of the piece, written by the feature that offers it.
    pub docs: String,
}

/// Where the content of a piece comes from: the two forms of a piece's
/// declaration ([`PieceDecl::form`]).
///
/// One declaration has one form: a piece is either a value or a tree of the
/// document. See the [module documentation](self).
#[derive(Clone)]
pub enum PieceForm {
    /// The piece is a value: its content is held in a table that the piece's
    /// builder stage writes.
    Value {
        /// The table holding the piece's content, whose value type is always
        /// [`Piece`]. The builder stage declares it as a table it writes
        /// ([`StageDecl::writes`](crate::core::stage::StageDecl::writes)).
        table: TableHandle<Piece>,
    },
    /// The piece is a tree of the document: its content is a node of the
    /// piece element, in a tree that the `pieces` feature adds to the
    /// document ([`crate::stdlib::backends::pieces`]).
    Tree {
        /// The piece element: the element of the node that holds the piece's
        /// content. The piece of a node is read through its element, so two
        /// pieces of a registry never name one piece element
        /// ([`BuildError::PieceElementTwice`]).
        element: ElementName,
        /// The function that builds the piece's node.
        node: Arc<dyn BuildPieceNode>,
    },
}

impl fmt::Debug for PieceForm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PieceForm::Value { table } => f.debug_struct("Value").field("table", table).finish(),
            PieceForm::Tree { element, .. } => {
                f.debug_struct("Tree").field("element", element).finish_non_exhaustive()
            }
        }
    }
}

impl PieceDecl {
    /// Returns the declaration of the piece `name`, a value, placed at `place`
    /// and placed by default, whose content is held in the table of the same
    /// name as the piece, with the description `docs`.
    pub fn new(name: impl Into<Name>, place: PiecePlace, docs: impl Into<String>) -> PieceDecl {
        let name = name.into();
        let table = TableHandle::new(name.clone());
        PieceDecl { name, form: PieceForm::Value { table }, place, default_on: true, docs: crate::kept_docs(docs) }
    }

    /// Returns the declaration of the piece `name`, a tree of the document,
    /// placed at `place` and placed by default, with the description `docs`.
    /// Its content is the node of the piece element `element` that `node`
    /// builds.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::sync::Arc;
    ///
    /// use flm_core::core::piece::{PieceDecl, PiecePlace};
    /// use flm_core::core::registry::FlmRegistry;
    /// use flm_core::lang::FlmDiagnostic;
    /// use flm_core::model::doc::Fragment;
    ///
    /// // The function that builds the node of the piece element `my.notes`,
    /// // whose body is left out here.
    /// fn notes(_registry: &FlmRegistry) -> Result<Arc<Fragment>, FlmDiagnostic> {
    ///     unimplemented!()
    /// }
    ///
    /// let decl = PieceDecl::tree("my.notes", "my.notes", PiecePlace::AfterContent, Arc::new(notes), "the notes");
    /// assert_eq!(decl.element().map(|element| element.as_str()), Some("my.notes"));
    /// assert!(decl.table().is_none());
    /// ```
    pub fn tree(
        name: impl Into<Name>,
        element: impl Into<ElementName>,
        place: PiecePlace,
        node: Arc<dyn BuildPieceNode>,
        docs: impl Into<String>,
    ) -> PieceDecl {
        PieceDecl {
            name: name.into(),
            form: PieceForm::Tree { element: element.into(), node },
            place,
            default_on: true,
            docs: crate::kept_docs(docs),
        }
    }

    /// Sets whether every render places the piece unless the render options
    /// leave it out (see [`default_on`](PieceDecl#structfield.default_on)),
    /// and returns the declaration.
    pub fn default_on(mut self, on: bool) -> PieceDecl {
        self.default_on = on;
        self
    }

    /// Returns the table holding the content of a piece that is a value, or
    /// `None` for a piece that is a tree of the document.
    pub fn table(&self) -> Option<&TableHandle<Piece>> {
        match &self.form {
            PieceForm::Value { table } => Some(table),
            PieceForm::Tree { .. } => None,
        }
    }

    /// Returns the piece element of a piece that is a tree of the document,
    /// or `None` for a piece that is a value.
    pub fn element(&self) -> Option<&ElementName> {
        match &self.form {
            PieceForm::Value { .. } => None,
            PieceForm::Tree { element, .. } => Some(element),
        }
    }
}

/// The function that builds the node of a piece that is a tree of the
/// document ([`PieceForm::Tree`]): one node of the piece element, with the
/// piece's content.
///
/// The `pieces` feature calls it once for each document, when the document is
/// made, for each piece of this form that the registry declares
/// ([`crate::stdlib::backends::pieces`]). It reads the registry, and through
/// it the language and the configuration, and nothing of the document. A
/// closure `Fn(&FlmRegistry) -> Result<Arc<Fragment>, FlmDiagnostic>`
/// implements it.
pub trait BuildPieceNode: Send + Sync {
    /// Builds the piece's node: returns a finished tree ([`Fragment`]) whose
    /// top level holds one node, of the piece element, with the piece's
    /// content. The layout of the fragment is
    /// [`FragmentLayout::Blocks`](crate::model::doc::FragmentLayout::Blocks).
    ///
    /// The same fragment may be returned for every document: each document
    /// that holds it has a tree of its own.
    ///
    /// # Errors
    ///
    /// Returns the diagnostic that says why the node could not be built. The
    /// document keeps it ([`Doc::assembly_diags`](crate::model::doc::Doc::assembly_diags)),
    /// and holds no node of the piece.
    fn build(&self, registry: &FlmRegistry) -> Result<Arc<Fragment>, FlmDiagnostic>;
}

impl<F> BuildPieceNode for F
where
    F: Fn(&FlmRegistry) -> Result<Arc<Fragment>, FlmDiagnostic> + Send + Sync,
{
    fn build(&self, registry: &FlmRegistry) -> Result<Arc<Fragment>, FlmDiagnostic> {
        self(registry)
    }
}

/// Returns [`BuildError::PieceElementTwice`] for each piece that is a tree of
/// the document and names a piece element that an earlier piece names, among
/// the pieces contributed to the service slots of `services` whose value type
/// is [`PieceDecl`], in the order of the slots and of their contributions.
pub(crate) fn pieces_naming_one_element(services: &Services) -> Vec<BuildError> {
    let mut errors = Vec::new();
    let mut named: Vec<(&ElementName, &Name)> = Vec::new();
    for slot in services.slots_of::<PieceDecl>() {
        for decl in services.services_named::<PieceDecl>(slot) {
            let Some(element) = decl.element() else { continue };
            match named.iter().find(|(seen, _)| *seen == element) {
                Some((_, first)) => errors.push(BuildError::PieceElementTwice {
                    element: element.clone(),
                    first: (*first).clone(),
                    second: decl.name.clone(),
                }),
                None => named.push((element, &decl.name)),
            }
        }
    }
    errors
}

/// The content of one piece that is a value ([`PieceForm::Value`]): a
/// synthesized value built from document elements, or nothing to place.
///
/// This is the value type of every table that holds a piece's content, so
/// that a backend's pieces stage (the stage that lowers the pieces for that
/// backend, [`PiecesStage`](crate::stdlib::backends::pieces::PiecesStage))
/// reads any piece by its name alone. A content of `None` places nothing and
/// reports nothing: a list of notes in a document without notes is not an
/// error.
///
/// The content is a [synthesized
/// value](crate::guide::concepts_overview#synthesized-values), which a backend
/// brings up to date before lowering it
/// ([`StageCx::resolve_value`](crate::core::run::StageCx::resolve_value)). A
/// synthesized value must not state a fact about the document as a whole: a
/// labeled reference point inside it is refused when it is brought up to date,
/// the backend's pieces stage reports `flm.pieces.lowering-failed`
/// ([`PieceLoweringFailed`](crate::stdlib::backends::pieces::PieceLoweringFailed)),
/// and the piece is left out of that backend's output.
///
/// The piece's builder stage (the stage that builds its content) writes the
/// table once; a second value combined into the table replaces the first
/// ([`Table::absorb`]). The serialized form of the table
/// ([`Table::project`]) is a map whose key `content` holds the tree
/// ([`ProjectCx::tree`]), or an empty map when the piece holds nothing.
#[derive(Debug, Clone, Default)]
pub struct Piece {
    /// The piece's content, or `None` when there is nothing to place.
    pub content: Option<Arc<NodeTree<Flm>>>,
}

impl Piece {
    /// Returns a piece holding `content`.
    pub fn new(content: Arc<NodeTree<Flm>>) -> Piece {
        Piece { content: Some(content) }
    }
}

impl Table for Piece {
    fn absorb(&mut self, piece: Piece) {
        *self = piece;
    }

    /// `{content: <the content's tree>}` when the piece holds content
    /// ([`ProjectCx::tree`]), an empty map otherwise.
    fn project(&self, cx: &dyn ProjectCx) -> SerialValue {
        match &self.content {
            Some(content) => SerialValue::Map(vec![(String::from("content"), cx.tree(content))]),
            None => SerialValue::Map(Vec::new()),
        }
    }

    fn piece_class(&self) -> PieceClass {
        if self.content.is_some() { PieceClass::DocumentFact } else { PieceClass::Empty }
    }
}
