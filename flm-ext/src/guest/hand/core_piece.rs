//! The handler trait of `flm:core/piece` ([`BuildPieceNode`]) and the
//! record-and-lend constructor `PieceDecl::tree`, the twin of the prelude's
//! fragment `core-piece.js`: it records the object that builds the piece's
//! node under the piece's name and lends it, in every run of `register`.

use std::sync::Arc;

#[cfg(feature = "native")]
use crate::adapter::typed::FromApi;
#[cfg(not(feature = "native"))]
use crate::adapter::values::{handle_to_value, JsonForm};
#[cfg(feature = "native")]
use crate::api;
use crate::api::core::piece::PiecePlace;
#[cfg(feature = "native")]
use crate::binding::natives::{self, Act};
use crate::guest::abi;
#[cfg(not(feature = "native"))]
use crate::guest::abi::ToArg;
use crate::guest::core::piece::PieceDecl;
use crate::guest::core::registry::FlmRegistry;
use crate::guest::model::doc::Fragment;
use crate::guest::registry;
use crate::runtime::ExtError;

/// Mirrors [`BuildPieceNode`](crate::api::core::piece::BuildPieceNode): the
/// object that builds the node of a piece that is a tree of the document.
pub trait BuildPieceNode: Send + Sync {
    /// Mirrors [`BuildPieceNode::build`](crate::api::core::piece::BuildPieceNode::build):
    /// builds the piece's node, a fragment whose top level holds one node of
    /// the piece element.
    ///
    /// # Errors
    ///
    /// What the handler answers.
    fn build(&self, registry: &FlmRegistry) -> Result<Fragment, ExtError>;
}

impl PieceDecl {
    /// Mirrors [`PieceDecl::tree`](crate::api::core::piece::PieceDecl::tree):
    /// the declaration of the piece `name`, a tree of the document, placed at
    /// `place` and placed by default, with the description `docs`; its
    /// content is the node of the piece element `element` that `node` builds.
    /// The object is recorded under `name`, so that the instance of the
    /// thread that makes the document finds it again, and lent; the
    /// declaration is made while a feature's `register` runs.
    ///
    /// # Errors
    ///
    /// No `register` runs ([`ExtError::Handler`]), or the host's refusal.
    pub fn tree(
        name: impl Into<String>,
        element: impl Into<String>,
        place: PiecePlace,
        node: Arc<dyn BuildPieceNode>,
        docs: impl Into<String>,
    ) -> Result<PieceDecl, ExtError> {
        const METHOD: &str = "PieceDecl::tree";
        let name = name.into();
        let element = element.into();
        let docs = docs.into();
        registry::record_piece_node(&name, node)?;
        #[cfg(not(feature = "native"))]
        {
            let lent = registry::lend_piece_node(&name)?;
            let args = vec![ToArg::arg(name.as_str()), ToArg::arg(element.as_str()), ToArg::arg(&place), handle_to_value(lent), ToArg::arg(docs.as_str())];
            JsonForm::from_value(&abi::call_module("core/piece", METHOD, args)?)
        }
        #[cfg(feature = "native")]
        {
            abi::in_frame(Act::PieceNode(&name), METHOD, |view| {
                let node = natives::lend_piece_node(view, name.clone());
                let decl = api::core::piece::PieceDecl::tree(name.clone(), element, place, node, docs);
                FromApi::from_api(decl, view.table)
            })
        }
    }
}
