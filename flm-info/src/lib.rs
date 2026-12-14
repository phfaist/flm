//! This crate provides introspection of an FLM *environment*: its functions return
//! descriptions of the packages, features, commands, settings and workflows that are
//! available to a document. The command `flm info` of the `flm` program is built on this
//! crate. A program that embeds FLM can use it, for instance, to list the commands that a
//! document may contain, to show the arguments of a command, to list the settings of a
//! feature, or to show the stages that run for a workflow.
//!
//! An environment consists of three parts:
//!
//! - A [registry](flm_core::core::registry), which contains every definition that a
//!   document processed by [`flm_core`] can use: commands and environments, the stages of
//!   the processing, tables, settings, workflows and outputs. Each definition is declared
//!   in a *feature*, and features are grouped in *packages*.
//! - Optionally, a [plan](flm_core::core::plan::Plan): the list of the stages that run for
//!   one workflow, in order.
//! - The [package factories](flm_core::core::registry::PackageFactory) from which the
//!   registry was built. A package factory contains the list of the features of its
//!   package, with the settings declared for each feature.
//!
//! # Modules
//!
//! The crate is built in three layers, each of which uses the one before it:
//!
//! 1. The module [`env`](mod@env) contains the queries. [`Environment::new`] creates an
//!    [`Environment`] from a registry, an optional plan and the package factories. The
//!    methods of [`Environment`] return *views*: plain values that each describe one part
//!    of the environment, such as [`env::FeatureView`], [`env::CommandView`] and
//!    [`env::WorkflowView`]. The views are the main interface of this crate.
//! 2. The module [`describe`] defines the JSON form of the views. Every view implements
//!    `serde::Serialize` and `schemars::JsonSchema`, and [`describe::schema`] returns a
//!    JSON Schema that accepts every view.
//! 3. The module [`pages`] arranges the views in a tree of documentation pages
//!    ([`pages::Tree`]). Each [`pages::Page`] has a path, such as
//!    `features/headings/macros/section`, and shows one view. [`pages::source`] writes a
//!    page as an FLM document in the documentation markup of the extension `flmdoc`, so
//!    that a program can render the page like any other FLM document.
//!
//! The module [`dump`] is the engine of the command `flm dump`. It processes the text of a
//! single document with `flm_core` alone, and passes one view of the result to the caller
//! as JSON: the document tree at a chosen point of the processing, a computed table, or the
//! artifacts of an output. The engine reads no front matter and no settings: it builds the
//! registry from the standard features of `flm_core` in their default configuration.
//!
//! # Environments of documents prepared by the host library (cargo feature `flm-host`)
//!
//! The host library `flm-host` prepares a document stored in files: it reads the front
//! matter of the document, finds the packages that the document uses, and combines the
//! settings from all their sources. With the cargo feature `flm-host`, this crate also
//! describes the environment of such a document:
//!
//! - `Environment::of_prepared` creates the environment of a document prepared by
//!   `flm_host::session::prepare`.
//! - `Environment::of_request` creates the environment of a request of the host library
//!   that has no document.
//! - The module `host` defines `host::HostInfo`, which contains the information that only
//!   the host library provides, such as the profile, the math processor and the search
//!   path for extensions.
//!
//! In such an environment, the views contain additional fields: where each package comes
//! from, with the description, the author and the engine given in the manifest of an
//! extension, and the value in effect of each settings key, with the place where the value
//! was written. With the feature `flm-host`, the tree of pages also contains the page
//! `settings/front-matter`, which lists the keys allowed in a front matter.
//!
//! Without the feature `flm-host`, the only crate of FLM that this crate depends on is
//! `flm-core`, and this crate compiles for WebAssembly.
//!
//! # Documentation texts
//!
//! The views contain the documentation text of each declaration, and its first paragraph
//! as a summary ([`summary_of`]). The declarations in the registry contain their
//! documentation texts only when the cargo feature `docs` of `flm-core` is turned on;
//! otherwise, the texts and the summaries are empty. The feature `docs` is a default
//! feature of `flm-core`. However, this crate depends on `flm-core` without its default
//! features, so that the features of `flm-core` are selected in the program that uses this
//! crate. To show the documentation texts in a program, turn on the feature `docs` in the
//! dependency of the program on `flm-core`, for instance by keeping the default features,
//! or through the feature `docs` of `flm-host`.
//!
//! # Example
//!
//! ```
//! use std::sync::Arc;
//! use flm_core::core::plan::{Overrides, Plan};
//! use flm_core::core::registry::{PackageEntry, PackageFactory, RegistryBuilder, RegistryInputs};
//! use flm_core::core::settings::PackageSettings;
//! use flm_core::lang::mint::CallableKind;
//! use flm_core::stdlib::{self, StdlibConfig};
//! use flm_info::Environment;
//! use flm_info::pages::{SourceOptions, Tree, source};
//!
//! let mut builder = RegistryBuilder::new();
//! builder.use_package(stdlib::add_features(PackageEntry::new("std"), StdlibConfig::new()));
//! builder.use_package(flm_core::math_passthrough::package());
//! let registry = builder.build(&RegistryInputs::new())?;
//! let plan = Plan::for_workflow(&registry, "text", &Overrides::none())?;
//! let std = PackageFactory::new("std", |settings: &PackageSettings| {
//!     Ok(stdlib::add_features_from_settings(PackageEntry::new("std"), settings))
//! })?;
//! let factories = vec![std, flm_core::math_passthrough::factory()?];
//!
//! let env = Environment::new(registry, Some(Arc::new(plan)), factories);
//!
//! // Every declaration of the macro `\section`, with the feature in which it is declared.
//! let section = env.command(CallableKind::Macro, "section");
//! assert_eq!(section.last().map(|view| view.feature.as_str()), Some("headings"));
//! assert!(env.workflow("text").and_then(|view| view.plan).is_some());
//! // Every view serializes to JSON.
//! let json = serde_json::to_value(&section)?;
//! assert!(json.is_array());
//!
//! // The page of `\section`, written as JSON and as FLM source.
//! let tree = Tree::new(&env, None);
//! let page = tree.page("features/headings/macros/section").expect("the page of `\\section`");
//! assert_eq!(page.to_json(false)["path"], "features/headings/macros/section");
//! let flm = source(&page, &SourceOptions::default());
//! assert!(flm.contains("\\docsignature"));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

// A crate of its own, above the host library, whose core needs flm-core alone: inside flm-core
// or flm-host, the introspection would weigh on every user of those crates, and an embedder
// of flm-core alone, WebAssembly included, can still query its own registry.

pub mod describe;
pub mod dump;
pub mod env;
#[cfg(feature = "flm-host")]
pub mod host;
pub mod pages;

pub use env::{Environment, summary_of};
