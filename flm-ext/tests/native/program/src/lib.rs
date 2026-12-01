//! A program that carries the extensions `one` and `two` compiled in, through the engine
//! `native`, and that is built for `wasm32-unknown-unknown` by the gated test
//! `flm-ext/tests/native_wasm32.rs`. Its two exports, which the test calls:
//!
//! - `load_two_extensions` loads both extensions: each one's `define` and `packages` run
//!   through the guest client;
//! - `build_registry` builds a registry of the standard features and both extensions'
//!   packages: each feature's `register` runs, and its request (the declaration of a table)
//!   is answered in the same process.
//!
//! The test also checks that the module links (the extension crates write no export when
//! `flm-ext`'s feature `native` is on) and that it imports neither `flm.call` nor `flm.take`
//! (the requests are answered in the same process).
//!
//! The module is linked with a stack of 8 MiB, and `build_registry` marks its thread with
//! the same number, [`STACK_SIZE`], which `build.rs` writes for both: a host with one thread
//! declares the stack it links, and flm-core's recursion guard reads its budget from it.

use std::sync::Arc;

use flm_core::core::registry::{PackageEntry, PackageResolver, RegistryBuilder, RegistryInputs};
use flm_core::core::settings::PackageSettings;
use flm_core::stdlib::{self, StdlibConfig};
use flm_ext::guest::NamedExtension;
use flm_ext::native::NativeEngine;
use flm_ext::{ExtensionLoader, MemoryFiles, MemorySource};
use serde_json::json;

include!(concat!(env!("OUT_DIR"), "/stack_size.rs"));

/// The table of code of the extensions compiled into the program.
static EXTENSIONS: &[NamedExtension] = &[
    NamedExtension { stem: "one", compiled: &one::FLM_EXTENSION },
    NamedExtension { stem: "two", compiled: &two::FLM_EXTENSION },
];

/// A loader that finds the extensions `one` and `two` and runs them through the engine
/// `native`.
fn loader() -> ExtensionLoader {
    let engine = NativeEngine::new(EXTENSIONS.iter().copied());
    let manifest = json!({ "extension": { "engine": "native" } });
    let source = MemorySource::new()
        .with("one", "compiled-in:one", manifest.clone(), MemoryFiles::new())
        .with("two", "compiled-in:two", manifest, MemoryFiles::new());
    ExtensionLoader::new(vec![Arc::new(source)]).with_engine(Arc::new(engine))
}

/// Loads the extensions `one` and `two` through the engine `native`; answers how many
/// loaded (2).
#[unsafe(no_mangle)]
pub extern "C" fn load_two_extensions() -> u32 {
    let loader = loader();
    ["one", "two"].into_iter().filter(|stem| matches!(loader.resolve(stem), Ok(Some(_)))).count() as u32
}

/// Builds a registry of the standard features and the packages of the extensions `one` and
/// `two`; answers how many of their tables `one.notes` and `two.notes` the registry holds
/// (2), or 0 when an extension does not load or the registry does not build.
///
/// The thread is marked as a worker thread with the stack the module is linked with
/// ([`STACK_SIZE`], 8 MiB, `build.rs`) and the default reserved share, since this target
/// cannot start a thread: flm-core's recursion guard reads its budget from that declaration.
#[unsafe(no_mangle)]
pub extern "C" fn build_registry() -> u32 {
    flm_core::lang::guard::mark_worker_thread(flm_core::lang::guard::WorkerStack::new(STACK_SIZE));
    let loader = loader();
    let mut builder = RegistryBuilder::new();
    builder.use_package(stdlib::add_features(PackageEntry::new("std"), StdlibConfig::new()));
    for stem in ["one", "two"] {
        let Ok(Some(factory)) = loader.resolve(stem) else { return 0 };
        let Ok(package) = factory.build(&PackageSettings::new()) else { return 0 };
        builder.use_package(package);
    }
    let Ok(registry) = builder.build(&RegistryInputs::new()) else { return 0 };
    ["one.notes", "two.notes"].into_iter().filter(|table| registry.table_named(table).is_some()).count() as u32
}
