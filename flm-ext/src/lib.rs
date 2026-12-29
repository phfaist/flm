//! This crate is the extension layer of FLM. It loads packages from
//! *extensions*: sets of files that a host finds by name while it processes
//! a document, and that are not compiled into the host program. An extension
//! is written as data, in JavaScript, or in Rust (compiled to WebAssembly, or
//! compiled into the program that loads it). The packages of an extension
//! contribute to the [registry](flm_core::core::registry) of [`flm_core`] in
//! the same way as packages written in Rust and compiled into the program.
//!
//! This documentation uses the following terms:
//!
//! - An *extension* is the unit that a host finds and reads: a manifest
//!   ([`Manifest`]), and for an extension written as a folder, the other
//!   files of the folder.
//! - A *package* is a named group of features. A document uses a package by
//!   listing it in the `use` list of its front matter. For a package of an
//!   extension, the entry consists of the *locator* of the extension and,
//!   optionally, the name of the package, as in `myext` or `myext#svg`
//!   ([`UseEntry`]). One extension provides one or more packages.
//! - An *engine* turns the files of an extension into packages ([`Engine`]).
//!   The engine of an extension is given in its manifest.
//!
//! There are four engines:
//!
//! | Engine | Extensions that it runs | Cargo feature |
//! |---|---|---|
//! | `data` | extensions written as data: settings of features, workflows and compose templates, without code ([`data`]) | none |
//! | `js` | extensions written in JavaScript, run by the JavaScript interpreter QuickJS (module `quickjs`) | `quickjs` |
//! | `wasm` | extensions compiled to a WebAssembly module, run by the interpreter wasmi (module `wasm`) | `wasm` |
//! | `native` | extensions written in Rust and compiled into the program (module `native`) | `native` |
//!
//! An extension of the engine `js`, `wasm` or `native` contains features. In
//! these features, elements, tables, stages, rewrite stages, assembly stages,
//! lowering rules, presentation elements, backends, outputs and settings are
//! declared through the same feature builder as in a feature written in Rust.
//!
//! # Loading extensions
//!
//! This crate reads no file itself. The host passes *sources* to it
//! ([`ExtensionSource`]). A source finds an extension by its locator, and
//! returns the manifest of the extension together with an [`ExtensionFiles`]
//! value, which reads the files of the extension. [`MemorySource`] and
//! [`MemoryFiles`] store extensions in memory.
//!
//! An [`ExtensionLoader`] loads the packages of extensions. It is a
//! [`PackageResolver`](flm_core::core::registry::PackageResolver), which a
//! host adds to its
//! [`PackageCatalog`](flm_core::core::registry::PackageCatalog) so that the
//! `use` list of a document can refer to the packages of extensions.
//! [`ExtensionLoader::new`] creates a loader that searches the given sources
//! in order and has the engine `data`. The other engines are added with
//! `ExtensionLoader::with_js` (cargo feature `quickjs`),
//! `ExtensionLoader::with_wasm` (cargo feature `wasm`) and
//! [`ExtensionLoader::with_engine`]. The loader loads each extension once,
//! and returns a [package factory](flm_core::core::registry::PackageFactory)
//! for each of its packages. [`ExtensionLoader::blocks`] returns the `flm`
//! block of each loaded package, which contains the settings written in the
//! package. The host combines these settings with the settings from its other
//! sources.
//!
//! # Host services
//!
//! The code of an extension accesses the resources of the host, such as the
//! files of the document's folder, through *host services*
//! ([`host::HostService`]). A host service is a named service that the host
//! offers on the loader ([`ExtensionLoader::with_host_service`]). The host
//! services that the code of a package calls are declared in the `host` list
//! of the package. The loader fails to load a package whose `host` list
//! contains a service that the host does not offer.
//!
//! This crate defines the protocols of two host services: `files`, which
//! reads the file at a path with a root, such as `doc:figures/a.png`
//! ([`paths`]), and `download`, which downloads the file at an `https`
//! address. A host can offer other services under names of its own. For
//! instance, the `flm` program also offers `cache`, which stores and reads
//! the values of the caches declared in a package, and `programs`, which
//! finds and runs a program installed on the machine.
//!
//! # Modules
//!
//! The following modules load extensions:
//!
//! - [`source`]: the sources of extensions and the files of an extension.
//! - [`manifest`]: the manifest of an extension.
//! - [`entry`]: the syntax of a `use` entry, `LOCATOR` or `LOCATOR#PACKAGE`.
//! - [`loader`]: the loader, [`ExtensionLoader`].
//! - [`engine`]: the interface of an engine, and what an engine reports about
//!   a loaded extension ([`Loaded`], [`PackageReport`], [`FeatureReport`]).
//! - [`data`]: the engine `data`.
//! - [`block`]: reads an `flm` block into the contributions of a package. An
//!   `flm` block contains the `use` list, the settings and the workflows of a
//!   package. It is written, for instance, under the key `flm` of the
//!   manifest of a data extension or of the front matter of a document.
//! - [`templates`]: reads compose templates (the templates that assemble the
//!   parts of an output, such as an HTML page) from the files of an
//!   extension, for every engine.
//! - [`host`]: the interface of a host service.
//! - [`paths`]: the syntax of a path with a root, through which the code of
//!   an extension refers to a file.
//! - [`collection`]: the format of a *collection*, which is one WebAssembly
//!   module that contains several extensions.
//!
//! The following modules define the interface between FLM and the code of an
//! extension:
//!
//! - [`api`]: the *extension API*, which is the part of the public interface
//!   of `flm-core` that the code of an extension can use. The extension API
//!   mirrors `flm-core` item for item, with the same module paths and the
//!   same names.
//! - [`runtime`]: the interface that a *binding* implements ([`ExtRuntime`],
//!   [`ExtError`]). A binding connects FLM to the code of the extensions
//!   written in one programming language. For instance, the module `quickjs`
//!   is the binding for JavaScript.
//! - [`adapter`]: implements the traits of `flm-core`, such as a feature, a
//!   stage or a lowering rule, by calling the code of an extension.
//! - `quickjs`, `wasm`, `guest` and `native`, each under the cargo feature of
//!   the same name: see the sections below.
//!
//! # Extensions written in JavaScript
//!
//! The module `quickjs` (cargo feature `quickjs`) provides the engine `js`,
//! which runs extensions written in JavaScript on the JavaScript interpreter
//! QuickJS. The main module of such an extension declares the packages of the
//! extension in its default export. `ExtensionLoader::with_js` adds the
//! engine to a loader. The module documentation describes how the extension
//! API appears in JavaScript, the sandbox in which the code runs, and the
//! limits on time and memory.
//!
//! # Extensions compiled to WebAssembly
//!
//! The module `wasm` (cargo feature `wasm`) provides the engine `wasm`, which
//! runs extensions compiled to one WebAssembly module on the interpreter
//! wasmi. The module and FLM exchange requests and replies as JSON text.
//! `ExtensionLoader::with_wasm` adds the engine to a loader. The module
//! documentation describes the interface between the host and the
//! WebAssembly module, and the limits on the computation time of each call
//! into the module (*fuel*) and on the memory of each instance.
//!
//! # Extensions written in Rust
//!
//! An extension written in Rust is a crate that depends on `flm-ext` with the
//! cargo feature `guest`. The module `guest` is the *guest client*: the
//! library against which such an extension is compiled. It provides the
//! extension API as Rust types. In a crate that contains one extension,
//! invoke the macro `extension!` at the root of the crate. In a crate that
//! contains several extensions, list the extensions in a *table of code*,
//! which is a static slice of `guest::NamedExtension` rows, and invoke the
//! macro `extensions!` on this table.
//!
//! The same crate runs in one of two ways:
//!
//! - Compiled to a WebAssembly module (target `wasm32-unknown-unknown`), it
//!   is run by the engine `wasm`.
//! - Compiled into a program, it is run by the engine `native` (module
//!   `native`, cargo feature `native`) in the same process as the program,
//!   with no sandbox and no limit. The engine is created from the table of
//!   code of the program, and added to a loader with
//!   [`ExtensionLoader::with_engine`].
//!
//! Which of the two ways applies depends on the cargo feature `native` of
//! `flm-ext`, and not on the target. In a cargo build in which `native` is
//! turned on, the macros `extension!` and `extensions!` generate no
//! WebAssembly exports, on every target. Therefore, build the WebAssembly
//! module of an extension in a cargo run in which `native` is not turned on.
//! The module documentation of `flm_ext::native` explains this in detail.
//!
//! # Extensions compiled into a program
//!
//! A program can contain extensions, so that the extensions are found by name
//! without any installed file. These extensions are described with two
//! tables:
//!
//! - The *table of files* is a static slice of [`source::BundledExtension`]
//!   rows. Each row contains the stem of an extension, which is the name of
//!   its folder or of its manifest file without `.yaml`, and the files of the
//!   extension, including the manifest. A `use` entry refers to the
//!   extension by its stem.
//! - The table of code described above (cargo feature `guest`) contains the
//!   code of the extensions written in Rust, which the engine `native` runs.
//!
//! The crate `flm-extensions` provides both tables for the extensions shipped
//! with FLM, and the host library `flm-host` creates a source and an engine
//! from them.
//!
//! A program can also offer the extensions of a *collection*: one WebAssembly
//! module that contains several extensions, with the code of the extensions
//! written in Rust and all the files of each extension ([`collection`]). The
//! program reads a collection with `wasm::Collection::read` (cargo feature
//! `wasm`) and gives it to the engine `wasm`.
//!
//! The manifest, the files and the code of one extension always come from the
//! same place: a folder, a collection, or the tables compiled into the
//! program.
//!
//! # Trust
//!
//! An extension runs code. The protection of the machine against this code
//! depends on the engine:
//!
//! - The engine `js` runs the code in a sandbox, which has no access to
//!   files, to the network or to other programs.
//! - A module of the engine `wasm` can call only the functions that the host
//!   provides to it as imports.
//! - An extension of the engine `native` is part of the program, and has the
//!   rights of the program.
//!
//! However, the host services give the code of an extension access to
//! resources outside the engine. For instance, through the service `programs`
//! of the `flm` program, an extension can run any program on the machine with
//! the rights of the user. Install extensions from trusted sources only. The
//! `flm` program also loads the extensions in the folder `_flmextensions`
//! next to a document: building a document that you received from someone
//! else runs the extensions in its folder.

// The documentation is written for a build with every feature, and links items that
// exist only under some of them. A build that leaves one of these features off keeps
// those links unresolved, and is not refused for them; the build with every feature
// checks them.
#![cfg_attr(not(all(feature = "quickjs", feature = "guest")), allow(rustdoc::broken_intra_doc_links))]

pub mod adapter;
pub mod api;
#[cfg(any(feature = "quickjs", feature = "wasm", feature = "native"))]
pub(crate) mod binding;
pub mod block;
pub mod collection;
pub mod data;
pub mod engine;
pub mod entry;
#[cfg(feature = "guest")]
pub mod guest;
pub mod host;
pub mod loader;
pub mod manifest;
#[cfg(feature = "native")]
pub mod native;
pub mod paths;
#[cfg(feature = "quickjs")]
pub mod quickjs;
pub mod runtime;
mod sealed;
pub mod source;
pub mod templates;
#[cfg(feature = "wasm")]
pub mod wasm;

pub use engine::{Engine, ExtensionIdentity, FeatureReport, LoadError, Loaded, PackageReport};
pub use entry::{Locator, UseEntry};
pub use loader::{ExtensionLoader, LoadedBlock};
pub use manifest::Manifest;
pub use runtime::{ExtError, ExtRuntime};
pub use source::{ExtensionFiles, ExtensionSource, FoundExtension, MemoryFiles, MemorySource};
