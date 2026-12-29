//! This crate is the host library of FLM. It contains the parts from which a host is built,
//! and their assembly for documents stored in files.
//!
//! FLM is a LaTeX-like markup language. The library [`flm_core`] transforms the text of a
//! document into outputs, such as an HTML page, plain text or a LaTeX document, and
//! reports the problems that it finds in the document. `flm_core` reads no file and writes
//! none: a *host*, which is the program that embeds `flm_core`, provides the files and the
//! settings. A program can use this crate in two ways:
//!
//! - **For documents stored in files**, a program uses the assembly (cargo feature
//!   `session`, on by default). The crate then does the work of the host: it finds and reads
//!   a document, reads the settings of the document, finds the packages that the document
//!   uses and the workflow of the requested profile, builds the registry and the plan, runs
//!   `flm_core`, and writes the outputs.
//! - **In a host of its own**, a program that calls `flm_core` directly uses single parts of
//!   this crate, each compiled under its own cargo feature. For instance, the program can use
//!   the template engine `minijinja` with the built-in compose templates (module
//!   [`compose_minijinja`]), the formatter of diagnostics (module [`report`]), or the loader
//!   of extensions (module [`packages`]). The program writes the rest of the host itself.
//!
//! This crate leaves the interaction with the user to the program: it parses no
//! command-line argument, prints nothing and sets no exit status. For instance, the
//! `flm` program turns its command line into a [`session::Request`], calls this crate,
//! and prints the results. The guide chapter "The flm command-line tool", in the
//! documentation of `flm_core`, describes the `flm` program for its users. In the guide
//! chapter "Embedding flm-core", the section "The host library, for a program that reads
//! files" describes what this crate adds to `flm_core`, and the section "The parts of the
//! host library, for a host of your own" shows the second way of using this crate.
//!
//! # Preparing and building a document
//!
//! A program processes a document with two calls:
//!
//! 1. [`session::prepare`] does the work that depends on the request and on the *front
//!    matter* of the document, but not on its content. The front matter is a block of
//!    YAML at the top of the file of the document, which contains the metadata and the
//!    settings of the document. `prepare` reads the front matter ([`seed`]), finds the
//!    packages that the document uses ([`packages`]), combines the settings
//!    ([`settings`]), and builds the [registry](flm_core::core::registry) and the
//!    [plan](flm_core::core::plan::Plan). The registry contains every definition that the
//!    document can use, and the plan lists the stages that produce the requested outputs.
//!    `prepare` returns a [`session::Prepared`] value.
//! 2. [`session::build`] reads the file again, parses its content, and executes one
//!    [run](flm_core::core::run::Run) of the plan. It returns a [`session::Built`] value,
//!    which contains the diagnostics, the list of the files that were read, and the run.
//!
//! ```
//! # #[cfg(feature = "session")] {
//! use std::sync::Arc;
//!
//! use flm_core::progress::Scope;
//! use flm_host::files::MemoryFiles;
//! use flm_host::output::{MemorySink, Naming, Sink};
//! use flm_host::seed::MathChoice;
//! use flm_host::session::{Input, Request, build, prepare};
//!
//! let files = MemoryFiles::new().with("paper.flm", "---\ntitle: Notes\n---\nHello \\emph{world}.\n");
//! let sink = Arc::new(MemorySink::new());
//! let mut request = Request::new(Input::File(String::from("paper.flm")));
//! // Use the package `math-passthrough` of `flm_core` as the math processor.
//! request.default_math = MathChoice::processor("passthrough");
//! request.profile = Some(String::from("text"));
//! request.naming = Naming::File { name: String::from("paper.txt") };
//! request.sink = Some(Arc::clone(&sink) as Arc<dyn Sink>);
//!
//! // `Scope::none()` reports no progress.
//! let prepared = prepare(request, Arc::new(files), &[], &Scope::none()).map_err(|error| format!("{error:?}"))?;
//! let built = build(&prepared, &Scope::none()).map_err(|error| format!("{error:?}"))?;
//! assert!(!built.has_errors());
//! assert_eq!(sink.files()["paper.txt"].bytes, b"=====\nNotes\n=====\n\nHello world.\n");
//! # }
//! # Ok::<(), String>(())
//! ```
//!
//! The workflow that runs is selected with the *profile* of the request: with the profile
//! `NAME`, the workflow `NAME` runs. In the example above, the profile `text` is set, and
//! the workflow `text` produces plain text. When the request contains no profile, the
//! profile is given by the key `default_profile` of the front matter, or else it is
//! `html`.
//!
//! When the request contains a *sink* ([`output::Sink`]), the last stage of the run
//! assigns a name to each output file ([`output::Naming`]) and passes the files to the
//! sink. [`output::DiskSink`] writes the files to the disk, and
//! [`output::MemorySink`] stores them in memory, as in the example. Without a sink, each
//! output is available only as an [artifact set](flm_core::core::artifact::ArtifactSet) in
//! the tables of the run ([`session::Built::run`]). When the document has errors, the run
//! stops before the files are passed to the sink, unless
//! [`continue_with_errors`](session::Request::continue_with_errors) is set in the request.
//!
//! An error that prevents the processing of the document, such as an input file that
//! cannot be read, a front matter that is not valid or an unknown package, is returned by
//! `prepare` or `build` as a [`session::PrepareError`]. A problem in the content of the
//! document is reported as a diagnostic in [`session::Built::diagnostics`].
//!
//! One [`session::Prepared`] value can be used for any number of builds.
//! [`session::Prepared::is_current`] returns whether the value is still valid for the
//! files in their current state. For instance, a change to the content below the front
//! matter needs only a new build, and a change to the front matter needs a new
//! [`session::prepare`]. The documentation of the module [`session`] describes which
//! changes need a new `prepare`.
//!
//! # Modules
//!
//! The modules of this crate are of two kinds. A *part* does one task of a host, such as
//! reading a front matter or finding an extension. The *assembly* combines the parts to
//! process documents stored in files. It consists of the modules [`stdpkg`], [`session`] and
//! [`watch`]. A host of your own can also use [`stdpkg`], and the piece of [`watch`] that is
//! compiled under the cargo feature `watch-update`: both compile without [`session`].
//!
//! The modules are ordered: a module uses only modules that are listed before it in the
//! tables below, and no part uses the assembly. Therefore, a program can compile a part with
//! the few modules that this part uses, and without all others. The column "May use" lists
//! the public modules that the code of a module is allowed to use. The code does not
//! necessarily use all of them.
//!
//! The modules [`place`] and [`path_reader`] are always compiled. Every other module is
//! compiled under the cargo feature of its name, written with `-` in place of `_`, with three
//! exceptions:
//!
//! - [`bundled`] is compiled under `extensions`;
//! - [`static_files`] is compiled under `extensions` and under `compose-minijinja-templates`;
//! - [`watch`] is compiled in two pieces, under `watch-update` and under `watch`.
//!
//! The cargo feature of a module turns on the features of the modules that it uses. The
//! default features compile every module except [`graphics`], [`citations`] and the piece of
//! [`watch`] that is compiled under `watch`.
//!
//! The parts:
//!
//! | Module | Contents | May use |
//! |---|---|---|
//! | [`place`] | a position in a file, a problem at such a position, and where the content of each file starts | |
//! | [`path_reader`] | the interface of a reader of paths with a root, such as `doc:figures/a.png`, through which the template engine `minijinja`, the citation provider and the host services `files` and `download` read files | |
//! | [`files`] | reads files for the other modules, and records the list of the files that one build read | |
//! | [`cache`] | the caches, which store the results of costly work, such as converted images and downloaded files | |
//! | [`schema`] | checks a value against its JSON Schema, as the interface [`SchemaChecker`](flm_core::core::schema::SchemaChecker) of `flm_core` states | |
//! | [`author_settings`] | reads and writes the author's settings file, `.flm/settings.json` in the home folder, which holds the viewer settings of the live preview and the keys that a program reads itself | |
//! | [`preview`] | the feature `preview`, which contains the script and the stylesheet of the page of the live preview | |
//! | [`yaml`] | reads a YAML text, such as a front matter or the manifest of an extension, into values that keep the place at which each is written | [`place`] |
//! | [`download`] | downloads the file at an `https` address through a downloader that the program gives | [`cache`] |
//! | [`output`] | turns the artifacts of an output into named files, and passes them to a sink, which writes them to the disk or stores them in memory | [`files`] |
//! | [`seed`] | splits a file into its front matter and its content, and reads the front matter: a block of YAML at the top of the file, which contains the metadata of the document and, under the key `flm`, its settings | [`place`], [`yaml`] |
//! | [`static_files`] | the files of an extension, or of the package `std`, held in the program | [`files`], [`yaml`] |
//! | [`write`](mod@write) | the feature `write`, which passes the files of the outputs to the sink | [`output`] |
//! | [`graphics`] | finds image files, measures images, and converts them to other formats; contains the feature `graphics-files` | [`files`], [`output`], and [`cache`] under the cargo feature `magick` |
//! | [`citations`] | obtains the details of cited works from the arXiv, doi.org, Hexagon, GitHub or bibliography files, and formats the citation entries; contains the feature `citations-standard` | [`path_reader`], [`files`], [`cache`], [`yaml`], [`download`] |
//! | [`compose_minijinja`] | the template engine `minijinja`, the feature that contributes it to a registry, and the built-in compose templates | [`path_reader`], and [`static_files`] under the cargo feature `compose-minijinja-templates` |
//! | [`roots`] | the reader of this crate, which implements the interface of [`path_reader`]: the document's folder, the extensions, the program's own files and the downloads | [`path_reader`], [`files`], [`cache`], [`download`] |
//! | [`host_files`] | the host service `files`, with which an extension reads files | [`path_reader`] |
//! | [`host_download`] | the host service `download`, with which an extension reads the file at an `https` address | [`path_reader`] |
//! | [`host_cache`] | the host service `cache`, with which an extension stores values in its caches | [`cache`] |
//! | [`host_programs`] | the host service `programs`, with which an extension runs programs installed on the machine | [`cache`], [`files`] |
//! | [`extensions`] | finds an extension in the folders of the search path, and reads its files | [`place`], [`files`], [`yaml`], [`static_files`] |
//! | [`bundled`] | finds an extension among the extensions compiled into the program and the collections of extensions that the program loaded | [`yaml`], [`static_files`], [`extensions`] |
//! | [`packages`] | finds the packages that a document uses, among the compiled packages and the packages of extensions, and creates the loader of extensions | [`place`], [`yaml`], [`seed`], [`extensions`], [`bundled`] |
//! | [`settings`] | combines the settings of a document from all their sources (the program's defaults, the packages of extensions, the front matter, the workflow, the command line), and records where each value was written | [`place`], [`yaml`] |
//! | [`inclusion`] | finds and reads the file that an `\input` command refers to | [`place`], [`files`], [`yaml`], [`seed`] |
//! | [`report`] | formats a diagnostic as text for a person, or as data for a program | [`place`] |
//!
//! The assembly:
//!
//! | Module | Contents | May use |
//! |---|---|---|
//! | [`stdpkg`] | the package `std` and the default settings of the program | [`path_reader`], [`files`], [`cache`], [`preview`], [`output`], [`write`](mod@write), [`graphics`], [`citations`], [`compose_minijinja`], [`roots`] |
//! | [`session`] | the two operations *prepare* and *build*, and the request, which describes what to build | [`stdpkg`], and every part except [`author_settings`], [`preview`] and [`report`] |
//! | [`watch`] | the live preview: builds the document again when a file that it read changes, and serves the output to a browser on the same machine | [`place`], [`files`], [`author_settings`], [`preview`], [`yaml`], [`output`], [`seed`], [`settings`], [`report`], [`session`] |
//!
//! The module [`stdpkg`] uses [`graphics`] and [`citations`], and [`session`] uses
//! [`graphics`], [`citations`] and [`host_programs`], only when the cargo features of these
//! modules are on. The features `stdpkg` and `session` do not turn them on.
//!
//! # The packages that a document uses
//!
//! A [package](flm_core::core::registry::PackageEntry) is a named group of features. The
//! settings of a document, under the key `flm` of its front matter, include the packages
//! that the document uses. The registry of a document is built from the following
//! packages, in this order:
//!
//! 1. The packages of the *initial list*: the list given in the request
//!    ([`session::Request::initial_use`]), or else the list `initial_use` of the front
//!    matter, or else the default list of the host
//!    ([`session::Request::default_initial_use`]), which is `std` unless another list is
//!    set in the request.
//! 2. The package of the *math processor*, which processes the mathematics of the document
//!    ([`seed::MathChoice`]): the processor chosen in the request
//!    ([`session::Request::math`]), or else the processor given by the key `math` of the
//!    front matter, or else the default processor of the host
//!    ([`session::Request::default_math`]). By default, a request contains no default
//!    processor. Without a math processor, each formula of a document is reported as the
//!    error `flm.math.unprocessed`.
//! 3. The packages in the list `use` of the front matter.
//! 4. The packages given in the list [`uses`](session::Request::uses) of the request.
//! 5. The package `profile-NAME` of the profile `NAME`, when such a package exists.
//!
//! The package `std` ([`stdpkg`]) contains the standard features of `flm_core`
//! ([`flm_core::stdlib`]), followed by these features:
//!
//! - `compose`, a feature of `flm_core` that assembles an output through a compose
//!   template, and `compose-minijinja`, which provides the template engine `minijinja` and
//!   the compose templates of the host;
//! - `write`, which passes the output files to the sink;
//! - `preview`, which contains the script and the stylesheet of the page of the live
//!   preview;
//! - under the cargo feature `graphics`, `graphics-files`, which finds, measures and
//!   converts image files;
//! - under the cargo feature `citations`, `citations-standard`, which provides the
//!   citation entries of cited works.
//!
//! The package `std` can only be used as a whole, or left out of the initial list. To
//! leave out a single feature of `std`, switch the feature off in the settings of the
//! document, as in `flm: {features: {preview: false}}`.
//!
//! # Where extensions are found
//!
//! An extension provides packages that are not compiled into the program. The host looks
//! for an extension in three places, in this order:
//!
//! 1. the folders of the *search path*, which is a list of folders given in the request
//!    ([`session::Request::extension_folders`]; module [`extensions`]);
//! 2. the collections of extensions that the program loaded
//!    (`session::Request::collections`, cargo feature `wasm`). A collection is one
//!    WebAssembly module that contains several extensions. The program reads a
//!    collection with `flm_ext::wasm::Collection::read`;
//! 3. the extensions compiled into the program ([`session::Request::bundled`]), given as a
//!    table of files and, under the cargo feature `native`, a table of code
//!    ([`bundled::Bundled`]). The crate `flm-extensions` provides these tables for the
//!    extensions shipped with FLM.
//!
//! The whole extension, that is, its manifest, its files and its code, is taken from the
//! first place that contains an extension of the requested name. All three places are
//! empty in a new [`session::Request`]: the program adds the folders, the collections and
//! the tables of the extensions that it offers.
//!
//! # The front matter and the settings
//!
//! The settings of a document are written as data: for each feature, a map from a
//! settings key to its value ([`flm_core::core::settings`]). The documentation of the
//! following modules describes where settings are written:
//!
//! - [`seed`]: the keys allowed under `flm` in a front matter;
//! - [`extensions`]: the keys of the manifest of an extension, and the folders in which an
//!   extension is looked for;
//! - [`settings`]: the sources of settings and their precedence;
//! - [`stdpkg`]: the default settings of the program, where they differ from the defaults
//!   of `flm_core`.
//!
//! [`seed::front_matter_schema`] and [`packages::extension_schema`] return the JSON
//! Schemas of a front matter and of the manifest of an extension. Both schemas are
//! assembled from the settings declarations of the features. The section "Configuration
//! files and document front matter" of the guide chapter "The flm command-line tool"
//! describes these files for the users of the `flm` program.
//!
//! # Programs for WebAssembly and programs with one thread
//!
//! Only the module [`files`] reads the files of a document from the disk
//! ([`files::DiskFiles`]), and only the module [`output`] writes outputs to the disk
//! ([`output::DiskSink`]). Both types are compiled under the cargo feature `fs`, which is
//! on by default. Without `fs`, this crate reads and writes no file of a document, and
//! compiles for WebAssembly (`wasm32-unknown-unknown`). A program for WebAssembly reads
//! the files of a document from a [`files::MemoryFiles`] value, and receives the outputs
//! in an [`output::MemorySink`]. Two components can still access the disk without `fs`:
//! the citation provider (cargo feature `citations`) stores its cache file in the folder
//! given in the request, and a cache manager over a folder on disk, which the program
//! creates and gives in [`session::Request::cache`], stores the caches in that folder.
//!
//! The standard library of `wasm32-unknown-unknown` has no clock. In a program for this
//! target, therefore, give a clock to the downloads of the request
//! ([`download::Downloads::with_clock`]) and to the host of the engine `js`
//! (`flm_ext::quickjs::JsHost::with_clock`, cargo feature `js`). Without a clock, an
//! address whose download failed is requested again at each use, and the engine `js`
//! fails to load an extension that has a time budget, as every extension has with the
//! default settings.
//!
//! A program with one thread, such as a WebAssembly module, cannot create a thread. For
//! such a program, use this crate without its default features, and turn on `session` and
//! the features that the program needs, for instance `docs` and the engines that it runs.
//! Before the first call into `flm_core`, mark the thread of the program as a worker thread
//! with [`mark_worker_thread`](flm_core::lang::guard::mark_worker_thread); the argument of
//! this function contains the size of the stack of the thread. Each step of a build then
//! runs on that thread. The section "Threads, the `parallel` feature, and WebAssembly" of
//! the guide chapter "Embedding flm-core" describes such a program.
//!
//! # Cargo features
//!
//! The first table lists the features that compile modules, and the second table lists the
//! features that add items to modules compiled under other features. The column "Optional
//! crates" lists the dependencies of this crate that are compiled only under some of its
//! features. A feature also brings the optional crates of the features that it turns on. Only
//! the features `default` and `watch` turn on `session`.
//!
//! | Feature | What it compiles | Turns on | Optional crates |
//! |---|---|---|---|
//! | `files` | [`files`], without the disk | | |
//! | `cache` | [`cache`] | | `cachette` |
//! | `schema` | [`schema`] | | `jsonschema` |
//! | `author-settings` (default) | [`author_settings`] | `fs` | |
//! | `preview` | [`preview`] | | |
//! | `yaml` | [`yaml`] | | `saphyr` |
//! | `download` | [`download`], without a downloader | `cache` | `sha2` |
//! | `output` | [`output`], without the sink that writes to the disk | `files` | |
//! | `seed` | [`seed`] | `yaml` | `percent-encoding` |
//! | `write` | [`write`](mod@write) | `output` | |
//! | `graphics` | [`graphics`]; with it, the package `std` contains the feature `graphics-files` | `files`, `output` | `image`, `png`, `kamadak-exif`, `lopdf`, `roxmltree` |
//! | `citations` | [`citations`]; with it, the package `std` contains the feature `citations-standard` | `cache`, `files`, `yaml`, `download` | `autocitefetch`, `autocitefetch-std`, `hayagriva`, `percent-encoding` |
//! | `compose-minijinja` | [`compose_minijinja`], without the built-in compose templates | | `minijinja` |
//! | `compose-minijinja-templates` | the built-in compose templates ([`compose_minijinja::templates`]), whose files are compiled into the program, and [`static_files`] | `compose-minijinja`, `files`, `yaml` | |
//! | `roots` | [`roots`] | `files`, `cache`, `download` | |
//! | `host-files` | [`host_files`] | | |
//! | `host-download` | [`host_download`] | | |
//! | `host-cache` | [`host_cache`] | `cache` | `sha2` |
//! | `host-programs` (default) | [`host_programs`] | `fs`, `cache`, `files` | `nix` (Unix), `junction` (Windows) |
//! | `extensions` | [`extensions`], [`bundled`] and [`static_files`] | `files`, `yaml` | |
//! | `packages` | [`packages`] | `extensions`, `seed` | |
//! | `settings` | [`settings`] | `yaml` | |
//! | `inclusion` | [`inclusion`] | `files`, `seed` | |
//! | `report` (default) | [`report`] | | |
//! | `stdpkg` | [`stdpkg`] | `write`, `preview`, `compose-minijinja-templates`, `roots`, `cache`, `files`, `output` | |
//! | `session` (default) | [`session`] | `stdpkg`, `packages`, `roots`, `host-files`, `host-cache`, `host-download`, `inclusion`, `settings`, `seed`, `schema`, `download` | |
//! | `watch-update` (default) | the piece of [`watch`] that needs neither the disk nor a server: the comparison of two builds ([`watch::update`]), the snapshot of a document ([`watch::snapshot`]) and the settings of a build for the preview ([`watch::build_settings`]) | `output`, `report`, `settings`, `preview` | |
//! | `watch` | the rest of [`watch`]: the loop, the file watcher and the server of the live preview | `watch-update`, `session`, `fs`, `author-settings` | `notify`, `notify-debouncer-full`, `tiny_http`, `percent-encoding`, `which`, `yaml-edit`, `flate2`, `zip` |
//!
//! | Feature | What it adds | Turns on | Optional crates |
//! |---|---|---|---|
//! | `fs` (default) | reading files from the disk ([`files::DiskFiles`], with the feature `files`) and writing outputs to the disk ([`output::DiskSink`], with the feature `output`) | | |
//! | `parallel` (default) | the feature `parallel` of `flm-core`: with it, parts of a build run in parallel on a thread pool | | |
//! | `docs` (default) | the feature `docs` of `flm-core`: with it, the declarations in the registry contain their documentation texts, which `flm info` shows | | |
//! | `sqlite` | the SQLite storage of the caches, for a cache manager over a folder on disk (the feature `sqlite` of `cachette`) | `cache` | |
//! | `download-ureq` | the downloader that connects to the internet ([`download::network_downloader`]) | `download` | `ureq` |
//! | `magick` | the converter `magick` ([`graphics::MagickConverter`]), which converts an image of any format into any other by running ImageMagick | `graphics`, `cache` | `sha2` |
//! | `svg2pdf` | the converter `svg2pdf` ([`graphics::Svg2PdfConverter`]), which converts an SVG drawing into a PDF file within the program | `graphics` | `svg2pdf`, `usvg` |
//! | `resvg` | the converter `resvg` ([`graphics::ResvgConverter`]), which converts an SVG drawing into a PNG image within the program | `graphics` | `resvg`, `usvg` |
//! | `citations-ureq` | the fetcher of citation records that connects to the internet ([`citations::network_fetcher`]) | `citations` | `ureq`, through `autocitefetch-std` |
//! | `js` | the engine `js`, which runs extensions written in JavaScript (the feature `quickjs` of `flm-ext`) | `packages` | |
//! | `wasm` | the engine `wasm`, which runs extensions compiled to WebAssembly, and the collections of extensions (the feature `wasm` of `flm-ext`) | `packages` | |
//! | `native` | the engine `native`, which runs extensions written in Rust and compiled into the program, and the table of code of [`bundled::Bundled`] (the feature `native` of `flm-ext`) | `packages` | |
//!
//! The content of the package `std` depends on the features `graphics`, `magick`, `svg2pdf`,
//! `resvg` and `citations`. Cargo compiles this crate once for a program, with the features
//! that all the crates of the program ask for. If your host needs a package with a fixed list
//! of registry features, create your own package from the parts. In every package, the
//! registry feature `graphics-files` contains the converters `svg2pdf` and `resvg` when their
//! cargo features are on.
//!
//! The engines `js`, `wasm` and `native` are off by default: turn on the engines that your
//! program runs. Each engine compiles for WebAssembly. The build of the engine `js`
//! compiles the C sources of QuickJS, and therefore needs a C compiler for the target: for
//! WebAssembly, a `clang` that supports the target `wasm32`, together with `llvm-ar`. The
//! default features of the `flm` program turn on every feature of this crate.

// The documentation is written for a build with every feature, and links items that
// exist only under some of them. A build that leaves one of these features off keeps
// those links unresolved, and is not refused for them; the build with every feature
// checks them.
#![cfg_attr(
    not(all(
        feature = "magick",
        feature = "svg2pdf",
        feature = "resvg",
        feature = "citations",
        feature = "citations-ureq",
        feature = "download-ureq",
        feature = "host-programs",
        feature = "watch",
        feature = "js",
        feature = "wasm"
    )),
    allow(rustdoc::broken_intra_doc_links)
)]

#[cfg(feature = "author-settings")]
pub mod author_settings;
#[cfg(feature = "cache")]
pub mod cache;
#[cfg(feature = "citations")]
pub mod citations;
#[cfg(feature = "compose-minijinja")]
pub mod compose_minijinja;
#[cfg(feature = "download")]
pub mod download;
#[cfg(feature = "files")]
pub mod files;
#[cfg(feature = "graphics")]
pub mod graphics;
#[cfg(feature = "extensions")]
pub mod bundled;
#[cfg(feature = "extensions")]
pub mod extensions;
#[cfg(feature = "host-cache")]
pub mod host_cache;
#[cfg(any(feature = "host-cache", feature = "host-download", feature = "host-programs"))]
mod host_content;
#[cfg(feature = "host-download")]
pub mod host_download;
#[cfg(feature = "host-files")]
pub mod host_files;
#[cfg(feature = "host-programs")]
pub mod host_programs;
#[cfg(feature = "inclusion")]
pub mod inclusion;
#[cfg(feature = "output")]
pub mod output;
#[cfg(feature = "packages")]
pub mod packages;
pub mod path_reader;
pub mod place;
#[cfg(feature = "preview")]
pub mod preview;
#[cfg(feature = "report")]
pub mod report;
#[cfg(feature = "roots")]
pub mod roots;
#[cfg(feature = "schema")]
pub mod schema;
#[cfg(feature = "seed")]
pub mod seed;
#[cfg(feature = "session")]
pub mod session;
#[cfg(feature = "settings")]
pub mod settings;
#[cfg(any(feature = "compose-minijinja-templates", feature = "extensions"))]
pub mod static_files;
#[cfg(feature = "stdpkg")]
pub mod stdpkg;
#[cfg(feature = "watch-update")]
pub mod watch;
#[cfg(feature = "write")]
pub mod write;
#[cfg(feature = "yaml")]
pub mod yaml;
