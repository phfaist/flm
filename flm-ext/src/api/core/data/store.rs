//! Mirrors [`flm_core::core::data::store`]: what a stage writes through.

use serde_json::Value;

use crate::api::techy::error::Diagnostic;
use crate::api::techy::node::Tree;
use crate::runtime::ExtError;
use crate::sealed::Sealed;

/// Mirrors [`StageOut`](flm_core::core::data::store::StageOut): what a running
/// stage writes — table pieces and diagnostics.
///
/// What differs: [`table`](StageOut::table) takes the table's name and
/// answers a piece that takes data; the content of a piece is written with
/// [`piece`](StageOut::piece); [`diags`](StageOut::diags) is a method pushing
/// one diagnostic, where `flm-core` has a public field.
///
/// The trait is sealed: the adapter alone implements it.
pub trait StageOut: Sealed {
    /// Mirrors [`StageOut::table`](flm_core::core::data::store::StageOut::table):
    /// the piece of the table named `name` this stage writes. What differs: by
    /// name, answered as a [`TablePiece`] by the table's type. The table is one
    /// of the extension's own, or one of the two tables that hold the identities
    /// of labels, which the stages of a rule write
    /// ([`LABEL_IDENTITIES`](crate::api::stdlib::features::refs::LABEL_IDENTITIES),
    /// [`TARGET_IDENTITIES`](crate::api::stdlib::features::refs::TARGET_IDENTITIES)).
    ///
    /// # Errors
    ///
    /// The stage did not declare that it writes the table ([`ExtError::Core`]);
    /// the table holds the content of a piece, which
    /// [`piece`](StageOut::piece) writes ([`ExtError::Argument`]).
    fn table(&mut self, name: &str) -> Result<Box<dyn TablePiece + '_>, ExtError>;

    /// Mirrors [`StageOut::table`](flm_core::core::data::store::StageOut::table)
    /// for a table of value type [`Piece`](flm_core::core::piece::Piece)
    /// ([`StandardTable::Piece`](crate::api::core::registry::StandardTable::Piece)):
    /// writes `content` as the content of the piece whose table is `name`.
    /// What differs: a method of its own, by name, which sets the piece's
    /// content to the tree, shared, not copied. The tree is a synthesized
    /// value built by the stage: a value composed with
    /// [`copy_pieces_into_value`](crate::api::lang::copy::copy_pieces_into_value),
    /// or an instantiated template
    /// ([`instantiate`](crate::api::lang::rewrites::userdefs::instantiate)),
    /// whose template is compiled with the language of the registry
    /// ([`StageCx::registry`](crate::api::core::run::StageCx::registry)) or
    /// in a late-initialization hook of the feature
    /// ([`FeatureBuilder::late_init`](crate::api::core::registry::FeatureBuilder::late_init)),
    /// which keeps it for the stage. A stage that writes no tree leaves the piece
    /// holding nothing, and a backend places nothing for it; a second write in
    /// the same call replaces the first, as the table's pieces are combined.
    ///
    /// # Errors
    ///
    /// The stage did not declare that it writes the table, or the table does
    /// not hold the content of a piece ([`ExtError::Core`] of kind `access`).
    fn piece(&mut self, name: &str, content: &dyn Tree) -> Result<(), ExtError>;

    /// Mirrors a push on the field
    /// [`StageOut::diags`](flm_core::core::data::store::StageOut::diags):
    /// reports `diagnostic`. What differs: a method. A diagnostic with no
    /// place stands at the stage's tree.
    ///
    /// # Errors
    ///
    /// The diagnostic's data cannot cross ([`ExtError::Value`]).
    fn diags(&mut self, diagnostic: Diagnostic) -> Result<(), ExtError>;
}

/// No flm-core counterpart: the piece of a table a stage writes, one item of
/// data at a time.
///
/// A table of the extension's own takes any data. A table of a type of
/// `flm-core` takes items of one form, from which the adapter makes the rows of
/// the table: a text for a part of a definition, an
/// [artifact](crate::api::core::artifact#the-data-form-of-an-artifact) for the
/// files of an output, and the [identities of the labels of a point or of the
/// target of a site](crate::api::stdlib::features::refs#a-rule-for-the-identities-of-labels)
/// for the two tables of a rule.
///
/// The trait is sealed: the adapter alone implements it.
pub trait TablePiece: Sealed {
    /// Appends `item` to the table.
    ///
    /// # Errors
    ///
    /// The item cannot cross (a floating-point number, a reserved key), or is
    /// not of the form that the table takes ([`ExtError::Value`]); it names a
    /// node that the stage does not reach ([`ExtError::Argument`]).
    fn push(&mut self, item: Value) -> Result<(), ExtError>;
}

fn _object_safe(_: &dyn StageOut, _: &dyn TablePiece) {}
