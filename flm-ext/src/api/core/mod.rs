//! Mirrors [`flm_core::core`]: the registry builder, stages, assembly stages,
//! the run context, the data store, the lowering helpers, the declaration of a
//! piece that is a tree of the document, the arity of a service slot and the
//! fault of a configuration reader.

pub mod artifact;
pub mod assembly;
pub mod data;
pub mod lowering;
pub mod piece;
pub mod registry;
pub mod run;
pub mod services;
pub mod settings;
pub mod stage;
