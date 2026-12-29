//! The engine `native` ([`NativeEngine`], cargo feature `native`): extensions
//! written in Rust against the guest client ([`crate::guest`]) and compiled
//! into the program that loads them, run in the same process.
//!
//! # One crate, two forms
//!
//! An extension written against [`crate::guest`] is one crate. Built as a
//! WebAssembly module, it is run by the engine `wasm` (module
//! `flm_ext::wasm`, cargo feature `wasm`); compiled into a program, it is a
//! Rust library the program links, which this engine runs. The crate's source
//! is the same: it depends on `flm-ext` with the feature `guest` alone, and
//! its root invokes the macro [`extension!`](crate::guest::extension), which
//! writes, on every target, the static `FLM_EXTENSION`
//! ([`CompiledExtension`]) through which a program reaches the crate. A crate
//! that holds several extensions declares one such static per extension and
//! invokes [`extensions!`](crate::guest::extensions) over its table of code
//! ([`NamedExtension`] rows) in its place.
//!
//! The program turns on `flm-ext`'s feature `native`, and that feature, not
//! the target, decides the form: with it, on every target, the extension's
//! requests are answered in the same process, and the macros write no export.
//! So a program built for `wasm32` (a program running the library in a web
//! browser, for instance) carries extensions compiled in as a program built
//! for any other target does. Without the feature, a crate compiled for
//! `wasm32` is a WebAssembly module of its own: the macros write the module's
//! four exports (`flm_alloc`, `flm_free`, `flm_entry`, `flm_last_panic`) and
//! the guest client imports the functions `flm.call` and `flm.take`.
//!
//! Within one build, cargo compiles `flm-ext` once, with one set of features,
//! for every crate of the build. An extension's WebAssembly module is
//! therefore built in a cargo run where no crate turns on `native`, with the
//! extension's package selected alone (`cargo rustc -p NAME --target
//! wasm32-unknown-unknown …`). A module built in a run where some crate turns
//! on `native` lacks the four exports, and the engine `wasm` refuses it when it
//! loads, with a message saying which export the module lacks.
//!
//! # What the program gives the engine
//!
//! The program lists the extensions it compiles in as rows of a table of code
//! ([`NamedExtension`]): each one's stem and its `FLM_EXTENSION`. The engine
//! keeps the list. The program's [source](crate::source) answers the
//! extension's stem with its manifest, `extension.engine` being `native`; the
//! loader then gives the extension to this engine, which finds it by its stem
//! ([`Engine::load`]). The identity is the source's, as for every engine. A
//! manifest that specifies the engine `native` for a stem the engine does not
//! hold is refused, with the stems it holds.
//!
//! ```
//! use std::sync::Arc;
//!
//! use flm_core::core::registry::PackageResolver;
//! use flm_ext::guest::core::registry::FeatureBuilder;
//! use flm_ext::guest::{Extension, Feature, NamedExtension, Package};
//! use flm_ext::native::NativeEngine;
//! use flm_ext::{ExtError, ExtensionLoader, MemoryFiles, MemorySource};
//! use serde_json::{json, Value};
//!
//! // The extension crate's root (here in the same crate): the macro writes the static
//! // `FLM_EXTENSION`.
//! flm_ext::guest::extension!(extension);
//!
//! fn extension(ext: &mut Extension) {
//!     ext.package("_", Package::new().feature("myext", Feature::new().register(register)));
//! }
//!
//! fn register(b: &mut FeatureBuilder, _settings: &Value) -> Result<(), ExtError> {
//!     b.table("myext.notes", "notes of the extension")
//! }
//!
//! // The program: the engine holding the extension, and a source answering its stem.
//! let engine = NativeEngine::new([NamedExtension { stem: "myext", compiled: &FLM_EXTENSION }]);
//! let manifest = json!({ "extension": { "engine": "native" } });
//! let source = MemorySource::new().with("myext", "compiled-in:myext", manifest, MemoryFiles::new());
//! let loader = ExtensionLoader::new(vec![Arc::new(source)]).with_engine(Arc::new(engine));
//! let factory = loader.resolve("myext").expect("the extension loads").expect("found");
//! assert_eq!(factory.name().as_str(), "compiled-in:myext#_");
//! ```
//!
//! # How an extension runs
//!
//! The guest client runs in the program as it runs in a WebAssembly module,
//! and its source is the same; what differs is how it crosses to FLM. In a
//! module, every request and every entry crosses as JSON text through the
//! module's import and exports (`flm_ext::wasm`). Compiled into a program
//! (the guest client built with this feature), each crossing is a direct,
//! typed call in the same process:
//!
//! - **Requests.** A request of the extension runs inside the frame of the
//!   call it was sent from (a handler call, or one of the load's entries
//!   `define` and `packages`): the innermost call of the
//!   extension on the thread, whose handle table the engine recorded when it
//!   entered the instance. A call of an API method resolves the handles of
//!   its receiver and arguments in that table, converts the guest's values
//!   into the API's, calls the method of [`crate::api`], and converts its
//!   answer back, lending the objects the answer holds into the same table.
//!   The lending of a handler object builds the host's object over the
//!   frame's registration, with the body every binding's lending native
//!   shares, and hands it to the API method that takes it. A line of
//!   `console` output goes to the log sink the engine gave the instance.
//!   No JSON value is built or read.
//! - **A request outside a call.** A request sent while no call of the
//!   extension is the innermost one on the thread (from the `Drop` of an
//!   object the instance recorded) is refused in the words a text binding
//!   uses for the same request. So is a lending sent while the extension
//!   loads, since a handler object belongs to a feature's registration. A
//!   request sent while no
//!   instance's state is current (below) answers
//!   [`ExtError::Unsupported`](crate::ExtError::Unsupported).
//! - **Entries.** The engine calls the guest's entry points (`define`,
//!   `packages`, `register`, `rehearse`, and the handlers' entries) directly:
//!   their arguments are passed as they are (names, the configuration as a
//!   value, positions, the handles of the objects the call lent, a citation
//!   provider's requests and a template's data), and their replies are the
//!   guest's values, which the handler converts into the API's as a request's
//!   answer is converted, the handles it holds resolved in the call's table.
//!   The configuration and the reports of `packages` are JSON values by their
//!   nature, as the extension API states them.
//!
//! The text bindings (the engines `js` and `wasm`) carry the same
//! requests and entries as JSON text: their requests reach the API through
//! the by-name dispatcher of [`crate::adapter`] and the lending natives' JSON
//! front door, and their entries' replies are read from their JSON forms.
//! Both routes reach the same code of the host (the handle tables, the
//! objects that call an extension's handlers, the bodies of the lending
//! natives).
//!
//! Each thread has one instance of each extension the engine loaded, as each
//! thread has one WebAssembly instance of a module: the guest runtime's state
//! (what `define` declared, what each feature's `register` recorded) belongs
//! to the instance, and is installed as the thread's current state while one
//! of its entries runs. Two extensions never see each other's state, and a
//! nested entry (a handler of one extension run while a request of another,
//! or of the same one, runs) restores each instance's state on its way out.
//! A request is answered only while an instance's state is current: one sent
//! from a thread the extension started answers
//! [`ExtError::Unsupported`](crate::ExtError::Unsupported).
//!
//! The objects an instance holds (what `define` declared, the stages, rule
//! bodies and hooks each feature's `register` recorded) are Rust values of the
//! extension's crate, so their `Drop` runs when the engine drops the
//! instance: after a panic (below); when no one holds the loaded extension any
//! more (at the next handler call on the thread); when the instance's entry
//! `define` fails, or the load's `packages`; and when the thread ends. That
//! code runs with the instance's own state current and outside any call of the
//! extension: a request it sends that needs a running call (an API method,
//! the lending of a handler object) is refused, and when the thread ends every request it sends answers
//! [`ExtError::Unsupported`](crate::ExtError::Unsupported). A panic in such a
//! `Drop` is caught and fails no handler call, since none is running: Rust's
//! panic hook alone reports it (the default hook prints it to standard error).
//! (In a WebAssembly module the objects are never dropped one by one: the
//! engine `wasm` discards the instance's memory whole.)
//!
//! # Limits and failures
//!
//! The engine sets no limit: no fuel, no time budget, no memory budget. An
//! extension compiled into a program is trusted code with the program's
//! rights. Nor does the engine stop a handler when its build is cancelled: a
//! stage or a citation provider that works in units asks its context's
//! `progress().cancelled()` between two and returns early. Nor is the depth
//! of the values a request carries bounded: the engines `js` and `wasm`
//! refuse a value nested deeper than 127 levels when they read JSON text, a
//! bound of their text reader, and this engine reads no
//! text. Nor does it check a JSON value (a `serde_json::Value`): it passes
//! each as it is, in a request's arguments, in its answer and in a template
//! module's data, where the engines `js` and `wasm` refuse, in each of them,
//! a number that is not an integer and a reserved map key (one beginning
//! with `$`, for instance), but in a value of a template
//! ([`TemplateValue`](crate::api::lang::rewrites::userdefs::TemplateValue)), which holds
//! both on every engine, and in the JSON Schema that
//! [`DefinitionData::entry_schema`](crate::api::stdlib::features::userdefs::DefinitionData::entry_schema)
//! answers, which has the keys `$ref` and `$defs`. On every engine, the
//! extension API itself refuses a value with such a number or such a key
//! where it keeps the value as data: an item of an extension's table, a
//! presentation node's data payload, a diagnostic's data, the data
//! contributed to a service slot.
//!
//! A panic during an entry fails the handler call with an
//! [`ExtError::Handler`](crate::ExtError::Handler) carrying the panic's
//! message ("… must run without a panic: MESSAGE"), and the thread's instance
//! of the extension is discarded (on its way out of the outermost entry into
//! it): the next handler call on the thread creates a fresh one, which runs
//! `define` and rehearses the feature. This holds for a panic raised inside
//! the library while it answers one of the extension's requests, too: the
//! panic unwinds to the extension's entry, the one place the engine catches
//! it. The engine installs no panic hook; a program built with
//! `panic = "abort"` (the strategy of the target `wasm32-unknown-unknown`)
//! stops at the panic.
//!
//! # The digest
//!
//! The engine's part of the registry digest is the engine's name, the
//! version of `flm-ext`, and the extension's name and version, those of its
//! [`CompiledExtension`] (where the engine `wasm` takes the module's bytes),
//! not the extension's code. A change
//! to the extension that keeps the crate's version leaves the digest
//! unchanged, as a change to a feature written in Rust does when the feature
//! keeps its version string, unless the program's build identity
//! ([`RegistryInputs::build_identity`](flm_core::core::registry::RegistryInputs::build_identity),
//! such as a hash of the program's binary) changes with it.

mod instance;

use std::fmt;
use std::sync::Arc;

use flm_core::progress::LogSink;
use instance::{NativeInstance, NativeLoaded};

use crate::binding::packages::read_packages;
use crate::binding::{self, BindingRuntime};
use crate::engine::{Engine, ExtensionIdentity, LoadError, Loaded};
use crate::guest::entry::EntryReply;
use crate::guest::{CompiledExtension, NamedExtension};
use crate::host::Console;
use crate::manifest::Manifest;
use crate::source::ExtensionFiles;

/// The name of the engine, as a manifest's `extension.engine` gives it.
pub const NATIVE: &str = "native";

/// The engine `native`: the extensions compiled into the program, rows of a
/// table of code ([`NamedExtension`]), run through the guest client in the same process
/// (the [module documentation](self)). Created with the program's list of
/// extensions; their `console` output goes nowhere unless
/// [`with_log_sink`](NativeEngine::with_log_sink) gives it a log sink.
#[derive(Clone)]
pub struct NativeEngine {
    /// The extensions the engine holds, in the order given.
    extensions: Vec<NamedExtension>,
    /// Where `console` output goes.
    console: Console,
}

impl NativeEngine {
    /// The engine holding `extensions`, with no log sink: their `console`
    /// output goes nowhere.
    pub fn new(extensions: impl IntoIterator<Item = NamedExtension>) -> NativeEngine {
        NativeEngine {
            extensions: extensions.into_iter().collect(),
            console: Console::default(),
        }
    }

    /// Writes the `console` output of the extensions this engine loads from
    /// now on to `sink`, each line with the extension's stem as its source
    /// (the [table of levels](crate::host#console-output)).
    pub fn with_log_sink(mut self, sink: Arc<dyn LogSink>) -> NativeEngine {
        self.console = Console::to_sink(sink);
        self
    }

    /// The extensions the engine holds, in the order given.
    pub fn extensions(&self) -> &[NamedExtension] {
        &self.extensions
    }
}

impl fmt::Debug for NativeEngine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let stems: Vec<&str> = self.extensions.iter().map(|extension| extension.stem).collect();
        f.debug_struct("NativeEngine").field("extensions", &stems).finish_non_exhaustive()
    }
}

/// The engine's part of the digest: the bytes `flm-ext native `, the version
/// of `flm-ext`, a NUL byte, the extension's name, a NUL byte, its version,
/// a NUL byte.
fn digest(compiled: &CompiledExtension) -> Vec<u8> {
    let mut digest = format!("flm-ext {NATIVE} {}", env!("CARGO_PKG_VERSION")).into_bytes();
    for part in [compiled.name(), compiled.version()] {
        digest.push(0);
        digest.extend_from_slice(part.as_bytes());
    }
    digest.push(0);
    digest
}

impl Engine for NativeEngine {
    /// `native`.
    fn name(&self) -> &str {
        NATIVE
    }

    /// Loads the extension: finds it by its stem among the extensions the
    /// engine holds, creates its instance on this thread (its entry `define`
    /// called), reads the packages from its entry `packages`, the templates
    /// from `files`; the instance is then kept on this thread for the
    /// registry build.
    fn load(
        &self,
        extension: &ExtensionIdentity,
        _manifest: &Manifest,
        files: Box<dyn ExtensionFiles>,
    ) -> Result<Loaded, Vec<LoadError>> {
        let stem = &extension.stem;
        let Some(found) = self.extensions.iter().find(|held| held.stem == stem.as_str()) else {
            return Err(vec![LoadError::Manifest { path: "extension.engine".to_string(), detail: self.not_held(stem) }]);
        };
        let loaded = Arc::new(NativeLoaded {
            id: binding::next_extension_id(),
            extension: extension.clone(),
            code: *found,
            console: self.console.clone(),
        });
        let created = NativeInstance::create(&loaded).map_err(|error| vec![LoadError::Load { detail: error.to_string() }])?;
        let defined =
            created.call_load_entry(&loaded, "packages", &[]).map_err(|error| vec![LoadError::Load { detail: error.to_string() }])?;
        let EntryReply::Packages(reports) = defined else {
            unreachable!("the guest's routing answers `packages` with the packages' reports")
        };
        let packages = read_packages(extension, &reports, &*files)?;
        drop(files);
        instance::keep(&loaded, created);
        Ok(Loaded { packages, runtime: Arc::new(BindingRuntime { binding: loaded, digest: digest(found.compiled) }) })
    }
}

impl NativeEngine {
    /// The refusal of the stem `stem`, which no extension the engine holds
    /// has.
    fn not_held(&self, stem: &str) -> String {
        let held: Vec<String> = self.extensions.iter().map(|extension| format!("`{}`", extension.stem)).collect();
        let holds = if held.is_empty() {
            "no extension is compiled into it".to_string()
        } else {
            format!("the extensions compiled into it are {}", held.join(", "))
        };
        format!(
            "the extension `{stem}` specifies the engine `{NATIVE}` (`extension.engine`), and no extension `{stem}` is \
             compiled into this program; {holds}"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guest::Extension;

    fn nothing(_: &mut Extension) {}

    static NOTHING: CompiledExtension = CompiledExtension::new(nothing, "nothing", "1.2.3");

    #[test]
    fn the_digest_holds_the_engine_flm_ext_and_the_crate() {
        let expected = format!("flm-ext native {}\0nothing\x001.2.3\0", env!("CARGO_PKG_VERSION"));
        assert_eq!(digest(&NOTHING), expected.into_bytes());
    }

    #[test]
    fn a_stem_the_engine_does_not_hold_is_refused_with_the_stems_it_holds() {
        let held = |stem| NamedExtension { stem, compiled: &NOTHING };
        assert_eq!(
            NativeEngine::new([held("pdf-latex"), held("other")]).not_held("pdf"),
            "the extension `pdf` specifies the engine `native` (`extension.engine`), and no extension `pdf` is compiled \
             into this program; the extensions compiled into it are `pdf-latex`, `other`"
        );
        assert_eq!(
            NativeEngine::new([]).not_held("pdf"),
            "the extension `pdf` specifies the engine `native` (`extension.engine`), and no extension `pdf` is compiled \
             into this program; no extension is compiled into it"
        );
    }
}
