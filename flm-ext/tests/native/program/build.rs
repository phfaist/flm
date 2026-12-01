//! Links the program's WebAssembly module with a stack of 8 MiB, and gives the program the
//! same number: the export `build_registry` marks its thread with it
//! (`flm_core::lang::guard::mark_worker_thread`), since a program built for
//! `wasm32-unknown-unknown` cannot start a thread, and flm-core's recursion guard then reads
//! its budget from the module's own stack. The one number below is written both as the
//! linker's argument and as the constant `STACK_SIZE` of `stack_size.rs` under `OUT_DIR`,
//! which `src/lib.rs` includes. It differs from flm-core's `WORKER_STACK_SIZE` (64 MiB), so
//! that the program exercises a size the host declares.

/// The stack the module is linked with, in bytes: 8 MiB.
const STACK_SIZE: usize = 8 << 20;

fn main() {
    let out_dir = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let constant = format!(
        "/// The stack the module is linked with, in bytes (`build.rs`).\n\
         pub const STACK_SIZE: usize = {STACK_SIZE};\n"
    );
    let path = std::path::Path::new(&out_dir).join("stack_size.rs");
    std::fs::write(path, constant).expect("OUT_DIR is writable");
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        println!("cargo:rustc-link-arg-cdylib=-zstack-size={STACK_SIZE}");
    }
    println!("cargo:rerun-if-changed=build.rs");
}
