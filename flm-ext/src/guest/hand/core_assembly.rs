//! The handler trait of `flm:core/assembly`: [`AssemblyStage`].

use crate::api::core::assembly::AssemblyDecl;
use crate::guest::core::assembly::{AssemblyCx, AssemblyOut};
use crate::runtime::ExtError;

/// Mirrors [`AssemblyStage`](crate::api::core::assembly::AssemblyStage): an
/// assembly stage of an extension.
pub trait AssemblyStage: Send + Sync {
    /// Mirrors [`AssemblyStage::decl`](crate::api::core::assembly::AssemblyStage::decl):
    /// what the stage is.
    fn decl(&self) -> AssemblyDecl;

    /// Mirrors [`AssemblyStage::assemble`](crate::api::core::assembly::AssemblyStage::assemble):
    /// adds the stage's trees to the document being made.
    ///
    /// # Errors
    ///
    /// What the handler answers.
    fn assemble(&self, cx: &AssemblyCx, out: &mut AssemblyOut) -> Result<(), ExtError>;
}
