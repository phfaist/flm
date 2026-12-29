//! This module provides the two operations that process a document, [`prepare`] and
//! [`build`], along with the [`Request`] that describes the work.
//!
//! A [`Request`] specifies the input (a file or a text), the *profile*, with which the
//! caller selects the workflow to run, the packages and the settings that the caller adds
//! to those of the document, where the output goes, and the services that the program
//! provides to the extensions. A *workflow* is a named set of outputs and demands declared
//! in the registry ([`WorkflowDef`](flm_core::core::registry::WorkflowDef)); for instance,
//! the workflow `html` lists the output `html`.
//!
//! A document is processed in two steps:
//!
//! 1. [`prepare`] does the work that depends on the request and on the front matter of the
//!    document, but not on its content. It reads the front matter ([`crate::seed`]), finds
//!    the packages that the document uses ([`crate::packages`]), combines the settings
//!    ([`crate::settings`]), builds the [registry](flm_core::core::registry), selects the
//!    workflow and its outputs, and builds the [plan](flm_core::core::plan::Plan). It
//!    returns a [`Prepared`] value.
//! 2. [`build`] reads the input again, parses its content, creates the document and
//!    executes one [run](flm_core::core::run::Run) of the plan. When the request has a
//!    [`sink`](Request::sink), the run passes the files of all outputs to the sink in one
//!    call of [`Sink::receive`]. `build` prints nothing. It returns a [`Built`] value, which
//!    contains the diagnostics, the list of the files read, and the run, whose tables
//!    contain the artifact set of each output.
//!
//! One [`Prepared`] value can be used for any number of builds (see [Building
//! again](#building-again) below). To obtain the output files in memory, without a disk,
//! give a [`MemorySink`](crate::output::MemorySink) as the sink.
//!
//! A problem that prevents the document from being processed stops the step, and the step
//! returns a [`PrepareError`]. Examples of such problems are an input file that cannot be
//! read, a front matter that is not valid, an unknown package, and a setting whose key is
//! not declared. A problem in the content of the document is reported as a diagnostic of
//! the run, in [`Built::diagnostics`]. A `PrepareError` also contains the diagnostics found
//! before the step stopped ([`PrepareError::diagnostics`]); a program reports them together
//! with the problems.
//!
//! # The state the content is parsed from
//!
//! [`build`] parses the primary file of the input from the initial state of the built
//! language ([`BuiltLang::initial_state`]). A program can select another state with the
//! request's [`root_state`](Request::root_state) field. This field contains a function, which
//! `build` calls at each build with the language of the prepared registry. A function is
//! needed here because a parsing state belongs to one built language, and the language is
//! built only during [`prepare`].
//!
//! The other texts of the document are parsed as follows:
//!
//! - A file included with `\input` is parsed under the state at the `\input` command.
//! - An argument or a body for which the author of its element sets the event
//!   [`StandardState`](flm_core::lang::FlmEvent::StandardState)
//!   ([`ArgDef::event`](flm_core::lang::mint::ArgDef::event),
//!   [`BodyDef::event`](flm_core::lang::mint::BodyDef::event)) is parsed in the initial
//!   state of the language, and not in the root state. The parsing settings of the file that
//!   contains the argument or the body are kept.
//! - The texts that a feature parses itself, such as the title in the front matter or the
//!   texts of citations, are parsed from the initial state of the language.
//!
//! Only a program written in Rust can set the root state: no key of the front matter, no
//! setting of a package and no option of the `flm` program sets it.
//!
//! # Progress and cancellation
//!
//! [`prepare`] and [`build`] each take the [`Scope`] of a progress sheet
//! ([`flm_core::progress`]), and declare their rows under this scope. A [`Prepared`] value
//! stores no scope, so that each build can report on a sheet of its own.
//!
//! - [`prepare`] reports in one row of the kind [`PREPARE_KIND`], with one row for each of
//!   its three parts: [`PACKAGES_KIND`], [`REGISTRY_KIND`] and [`PLAN_KIND`].
//! - [`build`] reports in two rows: one of the kind [`PARSE_KIND`] for reading and parsing
//!   the input, and one of the kind [`RUN_KIND`], under which the run reports.
//!
//! A caller that reports both steps on one sheet declares a row of the kind [`BUILD_KIND`]
//! before it calls `prepare`. The caller starts this row when `prepare` returns, passes the
//! row's scope to `build`, and finishes the row when `build` returns. Because the row exists
//! from the start, the [estimate](fn@flm_core::progress::estimate) of the overall progress
//! includes the work of the build while the preparation runs.
//!
//! A caller can cancel the build through the sheet
//! ([`Sheet::cancel`](flm_core::progress::Sheet::cancel)). `prepare` and `build` then stop
//! at the next point where they check for cancellation, and return a [`PrepareError`] of
//! kind [`Cancelled`](PrepareErrorKind::Cancelled). This error contains no problem, but it
//! contains the diagnostics found so far and the paths read, as every `PrepareError` does.
//!
//! # Building again
//!
//! A [`Prepared`] value can be used for any number of builds, as long as it is valid for the
//! current files. It is valid as long as the front matter of the input is unchanged, and
//! every other file that `prepare` read, such as the manifest of an extension or a folder of
//! the search path, is unchanged. [`Prepared::is_current`] returns whether this is the case.
//! Therefore:
//!
//! - After a change to the content below the front matter, or to a file that only a build
//!   reads (an included file, an image, a bibliography file), call [`build`] again.
//! - After any other change, call [`prepare`] again, then [`build`].
//!
//! The results of costly work, such as converted images, are stored in the caches of the
//! request ([`Request::cache`]). A new preparation from the same request uses the same
//! caches.
//!
//! To know which files to watch for changes, a caller uses the lists of the files read:
//! [`Prepared::files_read`], [`Built::files_read`], or [`PrepareError::files_read`] when a
//! step stops. These lists contain every path that was looked for, including the paths
//! where nothing was found. For instance, the list contains the path of the manifest of an
//! extension that the front matter lists and that does not exist yet.
//!
//! # Which profile runs, and its workflow
//!
//! With a *profile*, the caller or the author of the document selects what a request
//! builds: with the profile `NAME`, the workflow `NAME` runs.
//! A profile can also come with packages of its own, in an extension named `profile-NAME`
//! ([`PROFILE_PACKAGE_PREFIX`]). The profile that runs is the request's
//! [`profile`](Request::profile), else the front matter's `default_profile`, else `html`
//! ([`DEFAULT_PROFILE`]). When the request gives a profile, the front matter's
//! `default_profile` is not used: the package of that profile is not looked for, and its
//! workflow need not exist.
//!
//! [`prepare`] looks for the package `profile-NAME` in the same way as for an entry of
//! `use`: among the compiled packages, then on the search path, then among the extensions
//! compiled into the program ([`Request::bundled`]). There are three possible results:
//!
//! - The package is found. It is used after all the other packages, as if it were listed
//!   last under `use`. A package that is listed twice is used once.
//! - No package of that name exists. Nothing is added, and no problem is reported.
//! - The lookup fails, for instance because the manifest of the extension is not valid YAML
//!   or the extension fails to load. The failure is reported as for an entry of `use`, and
//!   `prepare` stops.
//!
//! The paths where the extension `profile-NAME` would be found are among the files read
//! ([`Prepared::files_read`]), even when nothing is found there. A live preview therefore
//! prepares again when this extension is created.
//!
//! The registry that `prepare` builds must contain the workflow `NAME`. The declaration of
//! this workflow can come from any package; usually, the author of the extension
//! `profile-NAME` declares the workflow in this extension. When the registry contains no
//! workflow `NAME`, `prepare` stops with a [`PrepareError`] of kind
//! [`Workflow`](PrepareErrorKind::Workflow). When the name comes from the front matter's
//! `default_profile`, the problem is placed at the value of this key.
//!
//! With the request's [`format`](Request::format), the caller selects one of the outputs of
//! the workflow that runs. The caller cannot select the profile or the workflow with the
//! format: several workflows can provide the same output, so the name of an output does
//! not identify one workflow. When the workflow does not provide the requested output,
//! `prepare` stops with an error of kind [`Workflow`](PrepareErrorKind::Workflow). Without
//! a format, the request produces every output of the workflow.

use std::collections::BTreeMap;
use std::error::Error;
use std::sync::Arc;

use flm_core::core::assembly::make_doc;
use flm_core::core::plan::{Overrides, Plan, workflow_request};
use flm_core::core::region::RegionsOutput;
use flm_core::core::registry::{
    BuildError, FlmRegistry, PackageCatalog, PackageFactory, RegistryBuilder, RegistryInputs, Site,
};
use flm_core::core::run::{Externals, Run, RunOptions, RunOutcome};
use flm_core::lang::{BuiltLang, Flm, FlmDiagnostic, FlmOrigin, FlmSource, ParseOptions};
use flm_core::model::assemble::assemble_with_state;
use flm_core::techy::core::ParsingState;
use flm_core::model::doc::FragmentLayout;
use flm_core::core::settings::PackageSettings;
use flm_core::model::names::{CapName, Name};
use flm_core::model::options::{OptionKey, OptionValues};
use flm_core::progress::{Kind, LogSink, Pending, Scope};
use flm_core::stdlib::features::metadata::{DeclaredFields, DocMeta};

use crate::cache::ServiceCaches;
use crate::files::{BuildFiles, FileRead, Files, ServiceFiles};
use crate::host_cache::CacheService;
use crate::host_download::DownloadService;
use crate::host_files::FilesService;
use crate::inclusion::Inclusion;
use crate::place::{ContentOffsets, Place, Problem};
use crate::output::{Naming, OutputFolder, Sink};
use crate::extensions::{ExtensionFinder, ExtensionFolder};
use crate::packages::{EntrySource, LoaderParts, PackageProblem, catalog, loader, resolve, suggestions};
use crate::roots::Roots;
use crate::schema::JsonSchemaChecker;
use flm_ext::{ExtensionLoader, LoadedBlock, Manifest};
use flm_ext::host::HostService;
use flm_ext::paths::ExtensionsByName;
use crate::seed::{
    MathChoice, Seed, read_metadata, read_packages_seed, read_seed, reserved_field, split,
};
use crate::settings::{
    CommandLineSetting, FeatureInEffect, Origin, Reach, ReadSettings, SettingValue, Settings, SettingsProblem, Source,
    add_assignment, add_block, warning_diagnostic,
};
use crate::yaml::{self, Node, YamlError};
use flm_core::core::settings::cascade::{declaration_in_force, workflow_def};
use flm_core::stdlib::features::compose::{self, ComposeOptions, Template};
use crate::stdpkg::{self, StdParts};
use crate::write;
use flm_core::stdlib::backends::pieces::PiecesRenderOptions;

/// The profile that runs when neither the request nor the front matter gives one: `html`.
///
/// See [Which profile runs, and its workflow](self#which-profile-runs-and-its-workflow) in
/// the module documentation.
pub const DEFAULT_PROFILE: &str = "html";

/// The prefix, `profile-`, that is added to the name of a profile to form the name of the
/// profile's package. For instance, the package of the profile `pdf-latex` is the
/// extension `profile-pdf-latex`, which [`prepare`] uses when this extension exists
/// ([`Prepared::profile_package`]).
///
/// This prefix is equal to [`PROFILE_PREFIX`](flm_ext::adapter::names::PROFILE_PREFIX) of
/// the extension layer. Therefore, the author of an extension `profile-NAME` can begin the
/// names declared in this extension with `NAME`. For instance, the author of the extension
/// `profile-pdf-latex` declares in it the output `pdf-latex` and the stage
/// `pdf-latex.compile`.
pub const PROFILE_PACKAGE_PREFIX: &str = flm_ext::adapter::names::PROFILE_PREFIX;

/// The file name, `<input>`, that stands for an input given as text ([`Input::Text`]).
/// Messages and diagnostics print this name in the positions of such an input.
pub const TEXT_INPUT_NAME: &str = "<input>";

/// The kind of the progress row in which [`prepare`] reports: `flm.host.prepare`, titled
/// "Preparing". The three parts of `prepare` report in rows of the kinds [`PACKAGES_KIND`],
/// [`REGISTRY_KIND`] and [`PLAN_KIND`], which `prepare` declares under this row.
pub const PREPARE_KIND: Kind = Kind::titled("flm.host.prepare", "Preparing");

/// The kind of a progress row that represents one call of [`build`]: `flm.host.build`, with
/// no title.
///
/// `build` does not declare this row itself. A caller that reports [`prepare`] and `build`
/// on one sheet declares it, as described in [Progress and
/// cancellation](self#progress-and-cancellation) in the module documentation.
pub const BUILD_KIND: Kind = Kind::new("flm.host.build");

/// The kind of the progress row of the part of [`prepare`] that finds the packages and
/// loads the extensions: `flm.host.packages`, titled "Loading packages".
pub const PACKAGES_KIND: Kind = Kind::titled("flm.host.packages", "Loading packages");

/// The kind of the progress row of the part of [`prepare`] that combines the settings and
/// builds the registry: `flm.host.registry`, with no title.
pub const REGISTRY_KIND: Kind = Kind::new("flm.host.registry");

/// The kind of the progress row of the part of [`prepare`] that selects the workflow and
/// its outputs and builds the plan: `flm.host.plan`, with no title.
pub const PLAN_KIND: Kind = Kind::new("flm.host.plan");

/// The kind of the progress row in which [`build`] reads and parses the input:
/// `flm.host.parse`, titled "Reading document". The label of the row is the path of the
/// input file; an input given as text has no label.
pub const PARSE_KIND: Kind = Kind::titled("flm.host.parse", "Reading document");

/// The kind of the progress row under which the run of the plan reports during [`build`]
/// ([`Run::with_progress`]): `flm.host.run`, titled "Processing document".
pub const RUN_KIND: Kind = Kind::titled("flm.host.run", "Processing document");

/// The input of a request: a file or a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// The file at this path. The path is relative to the current folder or absolute, and
    /// uses `/` as the separator on every system (see [Paths](crate::files#paths)).
    File(String),
    /// A text given directly, for instance read from standard input or given on the command
    /// line. The text has no file name: messages print [`TEXT_INPUT_NAME`] in its place.
    /// Relative paths written in the text are resolved against the current folder.
    Text(String),
}

/// The description of the source of the program's default initial list
/// ([`Request::default_initial_use`]): `the program's default list of packages`.
///
/// This is the [`source`](GivenList::source) of the default value of
/// `default_initial_use`. A message about one of the packages of this list begins with "in
/// the program's default list of packages".
pub const DEFAULT_INITIAL_LIST: &str = "the program's default list of packages";

/// A list of packages that the request gives directly, together with a description of
/// where the list comes from ([`Request::default_initial_use`], [`Request::initial_use`],
/// [`Request::uses`]).
///
/// The packages of such a list are not written in any file, so a problem with one of them
/// cannot be placed in a file. Instead, the message of the problem begins with "in"
/// followed by the [`source`](GivenList::source) of the list, as in "in the option
/// ‘--use’, …".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GivenList {
    /// The packages, in order, each written as an entry of `use` (`LOCATOR` or
    /// `LOCATOR#PACKAGE`).
    pub packages: Vec<String>,
    /// The description of where the list comes from, worded to follow "in" in a message:
    /// for instance "the option ‘--use’", or [`DEFAULT_INITIAL_LIST`].
    pub source: String,
}

impl GivenList {
    /// Returns the list `packages`, which comes from `source`.
    pub fn new<S: Into<String>>(packages: impl IntoIterator<Item = S>, source: impl Into<String>) -> GivenList {
        GivenList { packages: packages.into_iter().map(Into::into).collect(), source: source.into() }
    }
}

/// The description of the source of the program's default math processor
/// ([`Request::default_math`]): `the program's default choice of math processor`.
///
/// A message about the package of this processor begins with "in the program's default
/// choice of math processor".
pub const DEFAULT_MATH_PROCESSOR: &str = "the program's default choice of math processor";

/// A choice of math processor that the request gives directly ([`Request::math`]),
/// together with a description of where the choice comes from.
///
/// As for a [`GivenList`], the choice is not written in any file. A problem with the
/// package of the processor therefore begins with "in" followed by the
/// [`source`](GivenMath::source) of the choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GivenMath {
    /// The math processor, or no processor.
    pub choice: MathChoice,
    /// The description of where the choice comes from, worded to follow "in" in a message:
    /// for instance "the option ‘--math’".
    pub source: String,
}

impl GivenMath {
    /// Returns the choice `choice`, which comes from `source`.
    pub fn new(choice: MathChoice, source: impl Into<String>) -> GivenMath {
        GivenMath { choice, source: source.into() }
    }
}

/// The origin of the value in effect of one of the keys that [`FlmInEffect`] describes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyOrigin {
    /// A settings source ([`Origin`]), as for the settings of the features. The source is
    /// either the program's defaults ([`Source::Defaults`]) or the front matter of the input
    /// ([`Source::FrontMatter`]).
    ///
    /// The program's defaults are the origin of [`DEFAULT_PROFILE`] and of the values of
    /// [`Request::default_initial_use`] and [`Request::default_math`]. For a value of the
    /// front matter, the origin also contains the place of the value. For a list, this is
    /// the place of its first entry, and an empty list has no place.
    Source(Origin),
    /// The request, apart from its defaults. The text is the description of where the value
    /// comes from ([`GivenList::source`], [`GivenMath::source`]); for the `flm` program, it
    /// describes an option of the command line, as in "the option ‘--use’".
    Given(String),
}

/// The value in effect of one of the keys that [`FlmInEffect`] describes, with its origin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlmValue<T> {
    /// The value.
    pub value: T,
    /// The origin of the value.
    pub origin: KeyOrigin,
}

/// The values in effect of the keys under `flm` in the front matter with which the author
/// of the document selects the packages and the profile: `initial_use`, `use`, `math` and
/// `default_profile` ([`Prepared::flm_in_effect`]).
///
/// [`prepare`] determines each value from the request, the front matter and the program's
/// defaults, and records the origin of the value. A program uses these values to show which
/// packages are in effect and why, as the live preview does. The values in effect of the
/// parsing keys under `flm` are returned by [`Prepared::parsing_in_effect`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlmInEffect {
    /// The initial list (`initial_use`): the request's
    /// [`initial_use`](Request::initial_use), else the front matter's `initial_use`, else
    /// the request's [`default_initial_use`](Request::default_initial_use).
    pub initial_use: FlmValue<Vec<String>>,
    /// The entries of `use`: those of the front matter's `use`, followed by the packages of
    /// the request's [`uses`](Request::uses), each with its own origin.
    pub uses: Vec<FlmValue<String>>,
    /// The math processor (`math`): the request's [`math`](Request::math), else the front
    /// matter's `math`, else the request's [`default_math`](Request::default_math).
    pub math: FlmValue<MathChoice>,
    /// The default profile (`default_profile`): the front matter's `default_profile`, else
    /// [`DEFAULT_PROFILE`]. When the request gives a [`profile`](Request::profile), this
    /// profile runs instead ([`Prepared::profile`]).
    pub default_profile: FlmValue<String>,
}

/// The type of the function that returns the parsing state from which [`build`] parses the
/// primary file of the input ([`Request::root_state`]).
///
/// [`build`] calls the function at each build, with the built language of the prepared
/// registry. The state that the function returns must be derived from the initial state of
/// this language with [`BuiltLang::derive_state`], as for [`assemble_with_state`]. For
/// instance, the function can reduce the scope stack to the language's [base
/// scope](BuiltLang::base_scope), or add one of the language's [scoped
/// packages](BuiltLang::scoped_package).
///
/// The function returns a boxed error, so that it can fail for a reason of the program's
/// own as well as for a failed derivation. When the function fails, `build` stops with a
/// [`PrepareError`] of kind [`Input`](PrepareErrorKind::Input) that contains one problem.
///
/// See [The state the content is parsed from](self#the-state-the-content-is-parsed-from)
/// in the module documentation.
///
/// ```
/// use std::sync::Arc;
///
/// use flm_core::techy::core::ParsingStateDelta;
/// use flm_core::techy::core::specs::ScopeOp;
/// use flm_host::session::{Input, Request, RootState};
///
/// // Parse the primary file with the base scope only. The macros and environments of the
/// // features are then available only in an argument or a body that restores the
/// // standard state.
/// let root_state: RootState = Arc::new(|lang| {
///     let delta = ParsingStateDelta::new().scope_op(ScopeOp::ReplaceStack(lang.base_scope().to_vec()));
///     Ok(lang.derive_state(&delta)?)
/// });
/// let mut request = Request::new(Input::Text(String::from("Hello.")));
/// request.root_state = Some(root_state);
/// ```
pub type RootState = Arc<
    dyn Fn(&BuiltLang) -> Result<Arc<ParsingState<Flm>>, Box<dyn Error + Send + Sync>> + Send + Sync,
>;

/// A session request: the description of the work that [`prepare`] and [`build`] do.
///
/// A request specifies the input, the profile and the output format, the packages and the
/// settings that the caller adds to those of the document, where the output goes, and the
/// services that the program provides to the extensions. [`Request::new`] returns a
/// request for an input, with every other field at its default value; the caller then sets
/// the fields that it needs. See the [module documentation](self) for an overview of the
/// two steps.
#[derive(Clone)]
pub struct Request {
    /// The document to process.
    pub input: Input,
    /// The output to produce: the name of one output of the workflow that runs, such as
    /// `html`, `text`, `latex-rendered` or `latex-recomposed`. `None`, the default, produces
    /// every output of the workflow.
    ///
    /// The caller cannot select the profile or the workflow with the format. When the
    /// workflow does not provide this output, [`prepare`] stops with a [`PrepareError`] of
    /// kind [`Workflow`](PrepareErrorKind::Workflow).
    pub format: Option<String>,
    /// The profile to run. With the profile `NAME`, the workflow `NAME` runs, and the
    /// extension `profile-NAME` is used after the other packages of the document when this
    /// extension exists. `None`, the default, runs the front matter's `default_profile`,
    /// else [`DEFAULT_PROFILE`]. See [Which profile runs, and its
    /// workflow](self#which-profile-runs-and-its-workflow) in the module documentation.
    pub profile: Option<String>,
    /// The program's default initial list: the packages used before those that the
    /// document lists under `use`, when neither the caller, with
    /// [`initial_use`](Request::initial_use), nor the author of the document, with the front
    /// matter's `initial_use`, gives an initial list.
    ///
    /// The default list contains only the package `std` ([`stdpkg::PACKAGE`]), which
    /// contains the standard features of the library and the features of the host; its
    /// source is [`DEFAULT_INITIAL_LIST`]. A program sets the list that its documents start
    /// from. The list is used exactly as given: a package that is not in the list is used
    /// only when the document lists it ([`crate::packages`]). A program selects the math
    /// processor separately, with [`default_math`](Request::default_math).
    pub default_initial_use: GivenList,
    /// The initial list given by the caller, for instance with the option `--initial-use`
    /// of the `flm` program. When given, it replaces both the front matter's `initial_use`
    /// and [`default_initial_use`](Request::default_initial_use). `None` by default.
    pub initial_use: Option<GivenList>,
    /// The program's default math processor ([`MathChoice`]), used when neither the caller,
    /// with [`math`](Request::math), nor the author of the document, with the front matter's
    /// `math`, selects a processor. A math processor is the package that processes the
    /// mathematics of the document.
    ///
    /// The package of the processor `NAME` is `math-NAME`. This package is used after the
    /// packages of the initial list and before those of `use`, whatever the source of the
    /// initial list. The default is [`MathChoice::NoProcessor`]. A program sets the
    /// processor that its documents use, for instance `MathChoice::processor("passthrough")`
    /// for the library's package `math-passthrough`.
    pub default_math: MathChoice,
    /// The math processor selected by the caller, for instance with the option `--math` of
    /// the `flm` program, together with the description of where the choice comes from.
    /// When given, it takes precedence over the front matter's `math` and over
    /// [`default_math`](Request::default_math). `None` by default.
    pub math: Option<GivenMath>,
    /// Packages that the caller adds to the document, for instance with the option `--use`
    /// of the `flm` program, together with the description of where they come from. These
    /// packages are used after the packages that the front matter lists under `use`, as if
    /// they were listed last there, and before the profile's package. `None` by default.
    pub uses: Option<GivenList>,
    /// The settings given by the caller, for instance on the command line, in the order
    /// written. Each setting is an assignment `FEATURE.KEY=VALUE`, together with the text
    /// that the user typed, which a message about the setting quotes
    /// ([`CommandLineSetting`]). These settings have the highest rank among the settings
    /// sources ([`crate::settings`]). For one key, the value written last takes effect.
    /// Empty by default.
    pub options: Vec<CommandLineSetting>,
    /// The layout of the content at its top level ([`FragmentLayout`]). When given, it
    /// replaces the front matter's `layout`. Without either, the library's default
    /// ([`FragmentLayout::InlineOrBlocks`]) applies. `None` by default.
    pub layout: Option<FragmentLayout>,
    /// The function that returns the parsing state from which [`build`] parses the primary
    /// file of the input ([`RootState`]). `None`, the default, parses the primary file from
    /// the initial state of the built language. See [The state the content is parsed
    /// from](self#the-state-the-content-is-parsed-from) in the module documentation for
    /// the state of the other texts of the document.
    pub root_state: Option<RootState>,
    /// How the output files are named ([`Naming`]). The default,
    /// [`Naming::Folder`], names the files `index.EXT` and `index-NAME.EXT`. See the
    /// [`output`](crate::output) module.
    pub naming: Naming,
    /// The folder in which the output is written ([`OutputFolder`]); by default the current
    /// folder.
    ///
    /// The host uses this folder to compute the address at which the output refers to a
    /// file that it does not contain, such as an image under the graphics strategy
    /// `reference`. The output files are written by the [`sink`](Request::sink).
    pub output_folder: OutputFolder,
    /// The sink that receives the output files ([`Sink`]). `None`, the default,
    /// writes nothing; the caller then reads the output from the tables of the run
    /// ([`Built::run`]).
    ///
    /// With a sink, the feature `write` must not be switched off in the settings. Otherwise,
    /// [`prepare`] stops with a [`PrepareError`] of kind [`Plan`](PrepareErrorKind::Plan).
    pub sink: Option<Arc<dyn Sink>>,
    /// Whether the output is written even when the document has errors
    /// ([`RunOptions::continue_with_errors`](flm_core::core::run::RunOptions::continue_with_errors)).
    /// `false` by default: when the document has errors, the run stops before the stages
    /// that write the output.
    pub continue_with_errors: bool,
    /// The search path: the folders in which an extension is looked for by its locator, in
    /// order ([`crate::extensions`]); empty by default.
    pub extension_folders: Vec<ExtensionFolder>,
    /// The extensions that the program offers, compiled into it
    /// ([`Bundled`](crate::bundled::Bundled)). They are looked for by their stems after
    /// every folder of the search path ([`crate::bundled`]). Empty by default.
    pub bundled: crate::bundled::Bundled,
    /// The collections of extensions that the program loaded (cargo feature `wasm`). A
    /// collection ([`Collection`](flm_ext::wasm::Collection)) is a WebAssembly module that
    /// contains several extensions.
    ///
    /// The extensions of the collections are looked for by their stems after every folder of
    /// the search path and before the extensions of [`bundled`](Request::bundled), with the
    /// collections searched in the order given ([`crate::bundled`]). Empty by default; the
    /// `flm` program loads no collection.
    #[cfg(feature = "wasm")]
    pub collections: Vec<flm_ext::wasm::Collection>,
    /// The sink that receives the `console` output of the extensions ([`LogSink`]).
    ///
    /// The function [`loader`] passes this sink to each extension engine: the JavaScript
    /// engine, the WebAssembly engine, and the engine of the extensions compiled into the
    /// program. Each line of output is a log record whose source is the name of the
    /// extension.
    ///
    /// This sink is separate from the log sink of the progress sheet of a build, because an
    /// extension can also write output while it is loaded, outside any build. A program can
    /// give the same sink to both. With `None`, the default, the engine of the extensions
    /// compiled into the program discards the output, and the JavaScript and WebAssembly
    /// engines use the log sinks set in the fields `js_host` and `wasm_host`, if any. The
    /// default values of these two fields have no log sink.
    pub log_sink: Option<Arc<dyn LogSink>>,
    /// The host of the JavaScript extensions (cargo feature `js`;
    /// [`JsHost`](flm_ext::quickjs::JsHost)): the settings of their engine instances, and the
    /// modules that the program offers to them. By default, the default settings and no
    /// module.
    ///
    /// A limit that the author of an extension sets in its manifest (`extension.js.limits`)
    /// replaces the matching setting for the instances of this extension. On
    /// `wasm32-unknown-unknown`, the default host has no clock to measure the time budgets of
    /// the extensions; the program gives one with
    /// [`JsHost::with_clock`](flm_ext::quickjs::JsHost::with_clock).
    #[cfg(feature = "js")]
    pub js_host: flm_ext::quickjs::JsHost,
    /// The host of the extensions compiled to WebAssembly (cargo feature `wasm`;
    /// [`WasmHost`](flm_ext::wasm::WasmHost)): the settings of their instances, such as the
    /// memory and the fuel of a handler call. By default, the default settings. A limit
    /// that the author of an extension sets in its manifest (`extension.wasm.limits`)
    /// replaces the matching setting for the instances of this extension.
    #[cfg(feature = "wasm")]
    pub wasm_host: flm_ext::wasm::WasmHost,
    /// Whether the extensions may run programs installed on the machine (cargo feature
    /// `host-programs`). `false` by default; the `flm` program sets it to `true`.
    ///
    /// When `true`, the extension loader offers the host service `programs`
    /// ([`ProgramsService`](crate::host_programs::ProgramsService)), and a package whose
    /// `host` list contains this service can use it. When `false`, the loader refuses to load
    /// a package whose `host` list contains this service. The loader always offers the host
    /// services `files` and `cache`.
    ///
    /// Offering the service `programs` lets every extension that a document uses run any
    /// program with the rights of the user, including the extensions in the folder
    /// `_flmextensions` of the document; see the module
    /// [`host_programs`](crate::host_programs). No setting of a document can change this
    /// field.
    ///
    /// The host process must ignore the signal `SIGPIPE`, as Rust programs do by default.
    /// Otherwise, a program that exits without reading the standard input that it is given
    /// terminates the host process.
    #[cfg(feature = "host-programs")]
    pub offer_programs: bool,
    /// The program that the converter `magick` runs to convert images (cargo feature
    /// `magick`; [`MagickConverter`](crate::graphics::MagickConverter)). This is either
    /// the name of a program, which the operating system looks for in its folders of
    /// programs, or a path written as the host writes paths ([Paths](crate::files#paths)).
    /// The default is
    /// [`MagickConverter::DEFAULT_PROGRAM`](crate::graphics::MagickConverter::DEFAULT_PROGRAM).
    /// The `flm` program takes the value of the environment variable `MAGICK` when this
    /// variable is set.
    ///
    /// The program is a property of the machine, and no setting of a document can change
    /// it, so that the author of a document cannot select a program for the host to start.
    #[cfg(feature = "magick")]
    pub magick_program: String,
    /// The access to the machine that the host's citation provider receives (cargo feature
    /// `citations`; [`CitationsHost`](crate::citations::CitationsHost)): the network fetcher
    /// and the folder of the cache file. By default, neither is given. The `flm` program
    /// gives network access and the folder of the document. No setting of a document can
    /// change this field.
    #[cfg(feature = "citations")]
    pub citations: crate::citations::CitationsHost,
    /// The downloader of the files at `https` addresses
    /// ([`Downloads`](crate::download::Downloads)). By default, there is no downloader, and
    /// every download is refused. The `flm` program gives a downloader that connects to the
    /// internet (`download::network_downloader`, cargo feature `download-ureq`).
    ///
    /// With a downloader, the extension loader offers the host service `download`
    /// ([`crate::host_download`]), and the [qualified paths](crate::roots) with the root
    /// `https` are read through the downloader. The downloaded files are stored in the
    /// [`cache`](Request::cache), and documents share them. The citations do not use this
    /// field: the host's citation provider fetches only through the field `citations`. No
    /// setting of a document can change this field.
    pub downloads: crate::download::Downloads,
    /// Whether the preparation and the builds made from this request run in offline mode, in
    /// which the host sends no request to the network. `false` by default. No setting of a
    /// document can change this field.
    ///
    /// In [offline mode](crate::download#the-offline-mode), downloaded files and the records
    /// of cited works are read from the caches, however old they are. A download that is not
    /// in the cache fails with the reason [`download::OFFLINE`](crate::download::OFFLINE),
    /// and so does a citation whose record would have to be fetched from the network.
    /// Citations from bibliography files and `manual` citation keys need no network, and work
    /// as when this field is `false`. The host also offers the same services, so the same
    /// packages load.
    ///
    /// Without a downloader in the field [`downloads`](Request::downloads), every download
    /// fails with the reason [`download::NO_NETWORK`](crate::download::NO_NETWORK), in both
    /// modes. The same reason is given for a citation whose record would have to be fetched
    /// from the network when the field `citations` contains no fetcher.
    ///
    /// This field has no effect on programs and extensions that access the network without
    /// the services of the host.
    pub offline: bool,
    /// The caches of the host ([`CacheHost`](crate::cache::CacheHost)): the manager that
    /// stores the results of costly work, and the text that identifies the document among
    /// the documents that use the manager's root. By default, a manager that stores nothing,
    /// and no document. No setting of a document can change this field.
    ///
    /// The host stores these results in the caches of the manager:
    ///
    /// - the images converted by the converter `magick`
    ///   ([`MagickConverter::CACHE`](crate::graphics::MagickConverter::CACHE), cargo feature
    ///   `magick`);
    /// - the citation records of all documents
    ///   ([`StandardProvider::CACHE`](crate::citations::StandardProvider::CACHE), cargo
    ///   feature `citations`);
    /// - the files downloaded from `https` addresses
    ///   ([`download::CACHE`](crate::download::CACHE));
    /// - the caches listed under the key `caches` of the packages of extensions, which the
    ///   handlers of these packages use through the host services `cache`
    ///   ([`crate::host_cache`]) and `programs` ([`crate::host_programs`]).
    ///
    /// The manager is part of the request, so every preparation and every build made from
    /// the request uses the same caches.
    pub cache: crate::cache::CacheHost,
}

impl Request {
    /// Returns a request for `input`, with every other field at its default value.
    ///
    /// With these defaults, the request gives no output format and no profile. The initial
    /// list contains only `std`, the request contains no math processor, and the request adds
    /// no package and no setting. The request has no sink, so a build writes no files. The
    /// search path is empty, no extension compiled into the program is offered, the
    /// extensions can neither run programs nor download files, and the caches store
    /// nothing. The documentation of each field states its default.
    pub fn new(input: Input) -> Request {
        Request {
            input,
            format: None,
            profile: None,
            default_initial_use: GivenList::new([stdpkg::PACKAGE], DEFAULT_INITIAL_LIST),
            initial_use: None,
            default_math: MathChoice::NoProcessor,
            math: None,
            uses: None,
            options: Vec::new(),
            layout: None,
            root_state: None,
            naming: Naming::Folder,
            output_folder: OutputFolder::default(),
            sink: None,
            continue_with_errors: false,
            extension_folders: Vec::new(),
            bundled: crate::bundled::Bundled::default(),
            #[cfg(feature = "wasm")]
            collections: Vec::new(),
            log_sink: None,
            #[cfg(feature = "js")]
            js_host: flm_ext::quickjs::JsHost::new(flm_ext::quickjs::JsSettings::default()),
            #[cfg(feature = "wasm")]
            wasm_host: flm_ext::wasm::WasmHost::new(flm_ext::wasm::WasmSettings::default()),
            #[cfg(feature = "host-programs")]
            offer_programs: false,
            #[cfg(feature = "magick")]
            magick_program: crate::graphics::MagickConverter::DEFAULT_PROGRAM.into(),
            #[cfg(feature = "citations")]
            citations: crate::citations::CitationsHost::default(),
            downloads: crate::download::Downloads::default(),
            offline: false,
            cache: crate::cache::CacheHost::default(),
        }
    }
}

/// Returns the problem with the message `detail`, in no file.
fn unplaced_problem(detail: impl Into<String>) -> Problem {
    Problem { file: None, place: None, detail: detail.into() }
}

/// Returns the problem with the message `detail` about a setting written at `origin`.
/// When the origin is in a file, the problem is placed in this file. Otherwise, the
/// message ends with the origin in parentheses, as in "… (in the program's defaults)".
fn problem_at_origin(origin: Option<&Origin>, detail: String) -> Problem {
    match origin {
        Some(Origin { source, place }) if source.file().is_some() => {
            Problem { file: source.file().map(str::to_string), place: *place, detail }
        }
        Some(origin) => unplaced_problem(format!("{detail} (in {origin})")),
        None => unplaced_problem(detail),
    }
}

/// The step of [`prepare`] or [`build`] at which a [`PrepareError`] occurred.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PrepareErrorKind {
    /// The input cannot be read, its content cannot be assembled into a document, or the
    /// request's [`root_state`](Request::root_state) function fails.
    Input,
    /// The front matter is not valid: it is not closed, it is not valid YAML, or it contains
    /// a key or a value that is not valid, in the settings or in the metadata.
    FrontMatter,
    /// A package cannot be found or loaded, or a folder of the search path that must exist
    /// does not exist.
    Packages,
    /// A setting is not valid. For instance, a setting given by the caller cannot be read,
    /// a key is not declared in the settings of its feature, a value has the wrong type, or
    /// two packages that do not use each other set different values for one key.
    Settings,
    /// A package cannot be built with its settings, or the registry cannot be built from
    /// the packages.
    Registry,
    /// The workflow of the profile that runs is not registered, it lists an output that is
    /// not registered, or it does not provide the requested [`format`](Request::format).
    Workflow,
    /// No compose template of the name selected for an output exists for this output, or
    /// several do, or the selected compose template requires a piece or prefers a lowering
    /// rule that no package in use declares.
    Template,
    /// The plan cannot be built, or the request has a [`sink`](Request::sink) while the
    /// feature `write` is switched off.
    Plan,
    /// The run of the plan cannot be created, or it fails. This is a failure of the
    /// program, not a problem in the document.
    Run,
    /// The build was cancelled through the progress sheet
    /// ([`Sheet::cancel`](flm_core::progress::Sheet::cancel)). An error of this kind
    /// contains no problem.
    Cancelled,
}

/// The error returned by [`prepare`] or [`build`] when the work cannot be done.
///
/// The error contains the step that failed, every problem found at this step, the
/// diagnostics found before the step stopped, and the paths read before the step stopped.
/// A program reports each diagnostic with [`crate::report::diagnostic`], then each problem
/// with [`crate::report::problem`].
#[derive(Debug, Clone)]
pub struct PrepareError {
    /// The step that failed.
    pub kind: PrepareErrorKind,
    /// The problems found at this step, each placed in its file when this is known. Empty
    /// for the kind [`Cancelled`](PrepareErrorKind::Cancelled).
    pub problems: Vec<Problem>,
    /// The diagnostics found before the step stopped, in the order found, such as warnings
    /// about the settings. These diagnostics did not stop the work themselves.
    pub diagnostics: Vec<FlmDiagnostic>,
    /// Every path read before the step stopped, in the order read, including the paths
    /// where nothing was found. For [`build`], the paths read by [`prepare`]
    /// ([`Prepared::files_read`]) come first.
    ///
    /// A caller that watches the files for changes uses this list. Because it contains the
    /// paths where nothing was found, the caller also notices a file that is created later,
    /// such as the manifest of an extension that the front matter lists and that does not
    /// exist yet.
    pub files_read: Vec<FileRead>,
}

impl PrepareError {
    /// Returns the error of the step `kind` with the problems `problems`. The diagnostics
    /// and the paths read are empty; the public functions of this module add them before
    /// they return the error.
    fn new(kind: PrepareErrorKind, problems: Vec<Problem>) -> PrepareError {
        PrepareError { kind, problems, diagnostics: Vec::new(), files_read: Vec::new() }
    }

    fn one(kind: PrepareErrorKind, problem: Problem) -> PrepareError {
        PrepareError::new(kind, vec![problem])
    }
}

/// The input of a request after reading: the path of its file and its text.
#[derive(Debug, Clone)]
struct ReadInput {
    /// The path of the input file as given in [`Input::File`], or `None` for an input given
    /// as text.
    name: Option<String>,
    text: String,
}

/// Reads `input` through `files`. Returns an error of kind
/// [`Input`](PrepareErrorKind::Input) when the input file cannot be read.
fn read_input(input: &Input, files: &BuildFiles) -> Result<ReadInput, PrepareError> {
    match input {
        Input::Text(text) => Ok(ReadInput { name: None, text: text.clone() }),
        Input::File(path) => {
            let text = files.read_text("", path).map_err(|error| {
                PrepareError::one(
                    PrepareErrorKind::Input,
                    Problem { file: Some(path.clone()), place: None, detail: error.to_string() },
                )
            })?;
            Ok(ReadInput { name: Some(path.clone()), text })
        }
    }
}

/// The result of [`prepare`]: the registry, the plan, and everything else that [`build`]
/// needs.
///
/// A `Prepared` value can be used for any number of builds, as long as
/// [`is_current`](Prepared::is_current) returns `true`. Its methods also return what
/// `prepare` determined, such as the profile, the outputs, the packages in use, the
/// settings in effect and the files read. A program uses them to show this information to
/// the user, as the live preview and `flm info` do.
#[derive(Clone)]
pub struct Prepared {
    request: Request,
    files: Arc<dyn Files>,
    service_files: ServiceFiles,
    service_caches: ServiceCaches,
    /// The reader of qualified paths of the preparation, stored for the tests only.
    #[cfg(test)]
    roots: Roots,
    seed: Seed,
    registry: Arc<FlmRegistry>,
    plan: Arc<Plan>,
    profile: Profile,
    workflow: String,
    outputs: Vec<String>,
    packages: Vec<String>,
    factories: Vec<PackageFactory>,
    suggestions: Vec<String>,
    /// The profiles that extensions provide ([`Prepared::extension_profiles`]).
    extension_profiles: Vec<String>,
    /// The manifest of each extension whose packages are in use, by the extension's identity.
    manifests: BTreeMap<String, Manifest>,
    /// The description of the manifest of each extension in use that has one, by each
    /// locator that found the extension.
    descriptions: BTreeMap<String, String>,
    /// The names of the packages in use, in the form of entries of `use`
    /// ([`names_in_use`]).
    names_in_use: Vec<String>,
    /// The values in effect of the keys under `flm` with which the author of the document
    /// selects the packages and the profile.
    flm: FlmInEffect,
    /// The settings combined from every source, including the settings that packages give
    /// the workflow that runs.
    settings: Settings,
    /// The settings each package was built from, by the name of its factory.
    package_settings: BTreeMap<Name, PackageSettings>,
    document_options: OptionValues,
    layout: FragmentLayout,
    /// The file reader of the preparation, which records the paths that [`prepare`] read.
    reading: BuildFiles,
    front_matter: Option<String>,
    diagnostics: Vec<FlmDiagnostic>,
}

impl std::fmt::Debug for Prepared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Prepared")
            .field("input", &self.request.input)
            .field("profile", &self.profile.name)
            .field("outputs", &self.outputs)
            .field("packages", &self.packages)
            .finish_non_exhaustive()
    }
}

impl Prepared {
    /// Returns whether this preparation is still valid for the files as they are now.
    ///
    /// The preparation is valid when the front matter of the input is the text that
    /// [`prepare`] read, and every other path that `prepare` looked for gives the same
    /// result as then: the same bytes for a file, the same entries for a folder, and nothing
    /// where nothing was found. A change to the content below the front matter does not
    /// make the preparation invalid. See [Building again](self#building-again) in the module
    /// documentation.
    ///
    /// This method reads each of these paths again, and does not add them to any list of
    /// files read.
    pub fn is_current(&self) -> bool {
        let primary = match &self.request.input {
            Input::File(path) => Some(BuildFiles::resolve("", path)),
            Input::Text(_) => None,
        };
        for path in self.reading.changed() {
            if Some(&path) != primary.as_ref() {
                return false;
            }
            let Ok(bytes) = self.files.read(&path) else { return false };
            let Ok(text) = String::from_utf8(bytes) else { return false };
            let Ok(split) = split(&text) else { return false };
            if split.front_matter != self.front_matter.as_deref() {
                return false;
            }
        }
        true
    }

    /// Returns the registry *prepare* built.
    pub fn registry(&self) -> &Arc<FlmRegistry> {
        &self.registry
    }

    /// Returns the plan *prepare* built.
    pub fn plan(&self) -> &Arc<Plan> {
        &self.plan
    }

    /// Sets [`Request::continue_with_errors`] for the builds made from this preparation after
    /// this call.
    ///
    /// The value has no effect on the preparation itself. A program can therefore build the
    /// same document once with each value, without preparing it again. For instance, the live
    /// preview sets it for each export.
    pub fn set_continue_with_errors(&mut self, continue_with_errors: bool) {
        self.request.continue_with_errors = continue_with_errors;
    }

    /// Returns the name of the profile that runs: the request's, else the front matter's
    /// `default_profile`, else [`DEFAULT_PROFILE`].
    pub fn profile(&self) -> &str {
        &self.profile.name
    }

    /// Returns the name of the profile's package, `profile-NAME`, when this package exists;
    /// the package is then among the [packages in use](Prepared::packages). Returns `None`
    /// when no package of that name exists.
    pub fn profile_package(&self) -> Option<&str> {
        self.profile.package.as_deref()
    }

    /// Returns the profiles that this document can run, in name order, each once.
    ///
    /// The list contains the name of each workflow of the registry
    /// ([`FlmRegistry::workflows`]), and `NAME` for each package `profile-NAME` among the
    /// [suggestions](Prepared::suggestions): the compiled packages, the extensions on the
    /// search path and the extensions compiled into the program. A profile of the second
    /// kind is listed before its package is loaded. A request for this profile can therefore
    /// still fail in [`prepare`], for instance when its extension does not load, or when the
    /// author of the extension did not declare the workflow `NAME` in it. The profile that
    /// runs ([`profile`](Prepared::profile)) is always listed.
    ///
    /// The live preview offers these profiles to the user as the build types of the
    /// document.
    pub fn profiles(&self) -> Vec<String> {
        profiles(&self.registry, &self.suggestions)
    }

    /// Returns the profiles among [`profiles`](Prepared::profiles) that extensions provide,
    /// in name order: every profile listed except those the program provides itself.
    ///
    /// The program provides a profile when a feature of a package compiled into it declares
    /// the profile's workflow, or when one of these packages is the profile's package
    /// (`profile-NAME`). The other profiles are those whose workflow a package of an
    /// extension in use declares, in its code or in its block, and those of the extensions
    /// `profile-NAME` on the search path or compiled into the program, loaded or not.
    ///
    /// The live preview lists these build types in a group of their own.
    pub fn extension_profiles(&self) -> &[String] {
        &self.extension_profiles
    }

    /// Returns the name of the workflow that runs: the profile's name.
    pub fn workflow(&self) -> &str {
        &self.workflow
    }

    /// Returns the names of the outputs that the request produces, in the order of the
    /// workflow: every output of the workflow, or only the output that the caller selected
    /// with the request's [`format`](Request::format). The first name is the *leading
    /// output*, which is the output that a caller shows or opens. The list is empty for a
    /// workflow that delivers no output, such as `check`.
    pub fn outputs(&self) -> &[String] {
        &self.outputs
    }

    /// Returns the names of the packages in use, each after the packages that it uses.
    ///
    /// Apart from this rule, the packages are in this order: those of the initial list, the
    /// package of the math processor, those that the front matter lists under `use`, those
    /// of the request's [`uses`](Request::uses), and the profile's package when it exists.
    /// The name of a package of an extension has the form `IDENTITY#PACKAGE`. The identity
    /// of an extension on the search path is the path of its manifest; the identity of an
    /// extension compiled into the program has a form such as `bundled:js/math-mathjax`.
    pub fn packages(&self) -> &[String] {
        &self.packages
    }

    /// Returns the factories of the packages in use, in the order of
    /// [`packages`](Prepared::packages). The live preview builds the JSON Schema of the
    /// settings of the document from them.
    pub fn factories(&self) -> &[PackageFactory] {
        &self.factories
    }

    /// Returns the values that the JSON Schema of the front matter
    /// ([`crate::seed::front_matter_schema`]) suggests for an entry of `use` and of
    /// `initial_use`: the names of the compiled packages, the locators of the extensions on
    /// the request's search path, and the stems of the extensions compiled into the program
    /// ([`crate::packages::suggestions`]).
    pub fn suggestions(&self) -> &[String] {
        &self.suggestions
    }

    /// Returns the JSON Schema of the front matter of the document
    /// ([`crate::seed::front_matter_schema`]): the metadata fields that the registry declares
    /// ([`DeclaredFields::of`], no field when the registry has no `metadata` feature), the
    /// settings of the packages in use ([`factories`](Prepared::factories)), and the values
    /// suggested for an entry of `use` ([`suggestions`](Prepared::suggestions)). The live
    /// preview and `flm schema` give this schema for a document that is prepared.
    pub fn front_matter_schema(&self) -> serde_json::Value {
        let factories: Vec<&PackageFactory> = self.factories.iter().collect();
        let fields = DeclaredFields::of(&self.registry).unwrap_or_default();
        crate::seed::front_matter_schema(&fields, &factories, &self.suggestions)
    }

    /// Returns the manifest of the extension `identity`, as the extension loader read it
    /// ([`ExtensionLoader::manifest`]), when one of the packages of this extension is in
    /// use. Returns `None` for any other identity. The identity of an extension is the part
    /// before `#` in the names of its packages, as [`packages`](Prepared::packages) returns
    /// them.
    ///
    /// The engine that the returned manifest specifies is the engine that runs the
    /// extension. For an extension written in Rust and compiled into the program
    /// (`bundled:rust/STEM`), this engine is `native`, although the manifest file, which
    /// describes the WebAssembly form of the extension, specifies `wasm`.
    pub fn manifest(&self, identity: &str) -> Option<&Manifest> {
        self.manifests.get(identity)
    }

    /// Returns the description from the manifest of each extension in use that has one, by
    /// each locator through which the extension was found, as written in the entry of `use`
    /// (for instance `notes` or `@acme/notes`). Only the extensions in use are included.
    pub fn extension_descriptions(&self) -> &BTreeMap<String, String> {
        &self.descriptions
    }

    /// Returns the names of the packages in use ([`packages`](Prepared::packages)) in the
    /// form of entries of `use`, in the order of the packages, each name once.
    ///
    /// A package compiled into the program appears under its name. A package of an extension
    /// appears under each locator through which the extension was found, such as `notes`,
    /// `@acme/notes` or a path. The list includes the packages that other packages use.
    pub fn names_in_use(&self) -> &[String] {
        &self.names_in_use
    }

    /// Returns the values in effect of the keys under `flm` with which the author of the
    /// document selects the packages and the profile, each with its origin ([`FlmInEffect`]).
    pub fn flm_in_effect(&self) -> &FlmInEffect {
        &self.flm
    }

    /// Returns the value in effect of each parsing setting (the keys under `parsing`, such as
    /// `dollar_math`) that is written in a settings source, by key, with the origin of the
    /// value.
    ///
    /// These are the values with which [`prepare`] built the registry, combined by the ranks
    /// of the settings sources
    /// ([`Cascade::parsing_in_effect`](flm_core::core::settings::cascade::Cascade::parsing_in_effect)).
    /// A key that is written in no source is absent, and its default applies.
    pub fn parsing_in_effect(&self) -> BTreeMap<String, SettingValue> {
        self.settings.parsing_in_effect()
    }

    /// Returns the input's front matter as read ([`Seed`]).
    pub fn seed(&self) -> &Seed {
        &self.seed
    }

    /// Returns the text of the input's front matter as *prepare* read it, without its two
    /// `---` lines; `None` when the input has no front matter.
    pub fn front_matter_text(&self) -> Option<&str> {
        self.front_matter.as_deref()
    }

    /// Returns the settings that [`prepare`] combined from every settings source
    /// ([`Settings`]).
    ///
    /// The settings contain every value written in a source, with its origin ([`Origin`]).
    /// The sources are the program's defaults, the packages of the extensions, the front
    /// matter, the settings that a package gives the workflow that runs, and the request's
    /// [`options`](Request::options). See [`crate::settings`] for the sources and the rule
    /// that combines them. [`settings_in_effect`](Prepared::settings_in_effect) returns the
    /// resulting value of each key.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Returns the settings in effect for the features of the packages in use, by the name
    /// of the feature ([`FeatureInEffect`]).
    ///
    /// The result contains each feature for which a value is written in a settings source.
    /// For such a feature, the result records whether the feature is switched off and where,
    /// and contains the value in effect of each key that is written, with the [`Origin`] of
    /// the value. For a key whose entries are merged one by one, the result also contains
    /// the origin of each entry. A key that is written in no source is absent, and the
    /// default of the feature applies to it.
    ///
    /// The values are computed from the combined [`settings`](Prepared::settings), including
    /// the settings that a package gives the workflow that runs, with
    /// [`Cascade::in_effect`](flm_core::core::settings::cascade::Cascade::in_effect) for the
    /// [`factories`](Prepared::factories). Each call computes the values again.
    pub fn settings_in_effect(&self) -> BTreeMap<String, FeatureInEffect> {
        let factories: Vec<&PackageFactory> = self.factories.iter().collect();
        self.settings.in_effect(&factories)
    }

    /// Returns the settings that each package in use was built from, by the name of the
    /// package's factory ([`ReadSettings::packages`]).
    ///
    /// These settings do not include the settings that a package gives the workflow that
    /// runs, because those settings only set option values of the render request.
    pub fn package_settings(&self) -> &BTreeMap<Name, PackageSettings> {
        &self.package_settings
    }

    /// Returns the option values that [`build`] sets on the document
    /// ([`make_doc`]).
    ///
    /// These values contain the value of each option type that can be set on the document
    /// and for which the settings set at least one key. They also contain the metadata of
    /// the document from the front matter, when the metadata option is declared in the
    /// registry.
    pub fn document_options(&self) -> &OptionValues {
        &self.document_options
    }

    /// Returns how [`build`] reads the content at its top level: the request's
    /// [`layout`](Request::layout), else the front matter's `layout`, else the library's
    /// default.
    pub fn layout(&self) -> FragmentLayout {
        self.layout
    }

    /// Returns the request's search path: the folders in which an extension is looked for
    /// by its locator, in the order searched, as the request gives them
    /// ([`Request::extension_folders`]). The values found there are among the
    /// [`suggestions`](Prepared::suggestions).
    pub fn search_path(&self) -> &[ExtensionFolder] {
        &self.request.extension_folders
    }

    /// Returns the paths that [`prepare`] looked for, in the order read, including the paths
    /// where nothing was found.
    pub fn files_read(&self) -> Vec<FileRead> {
        self.reading.list()
    }

    /// Returns the diagnostics that [`prepare`] found without stopping: the warnings about
    /// the settings, such as [`UnknownFeature`](crate::settings::UnknownFeature), and the
    /// diagnostics of the registry build.
    pub fn diagnostics(&self) -> &[FlmDiagnostic] {
        &self.diagnostics
    }
}

/// Prepares the processing of a document: reads the input and its front matter, finds the
/// packages that the document uses, combines the settings, builds the registry, selects the
/// workflow and its outputs, and builds the plan. Returns a [`Prepared`] value, with which
/// [`build`] then processes the content of the document. See the [module
/// documentation](self) for an overview of the two steps.
///
/// The parameters are the following:
///
/// - `request` describes the input and the work to do.
/// - `files` is the file reader through which `prepare` and every later call of [`build`]
///   read all files: the input, the manifests of the extensions, the included files, the
///   images, and so on.
/// - `compiled` contains the packages compiled into the program, which a document uses by
///   their names, as entries of `use` or `initial_use`. In addition to these packages,
///   `prepare` always provides `std`, which contains the standard features of the library
///   and the features of the host ([`stdpkg::PACKAGE`]), and `math-passthrough` of the
///   library. Pass `&[]` when the program has no packages of its own.
/// - `progress` is the scope of a progress sheet. `prepare` declares under this scope one
///   row of the kind [`PREPARE_KIND`], with one row for each of its three parts:
///   [`PACKAGES_KIND`], [`REGISTRY_KIND`] and [`PLAN_KIND`]. `prepare` checks for
///   cancellation between two parts. Pass [`Scope::none()`] to report no progress. See
///   [Progress and cancellation](self#progress-and-cancellation) in the module
///   documentation.
///
/// # Errors
///
/// Returns a [`PrepareError`] when a problem prevents the document from being processed,
/// for instance an input file that cannot be read or an unknown package. The kind of the
/// error is the step at which `prepare` stopped ([`PrepareErrorKind`]). When the build is
/// cancelled through the progress sheet, the error is of the kind
/// [`Cancelled`](PrepareErrorKind::Cancelled) and contains no problem.
pub fn prepare(
    request: Request,
    files: Arc<dyn Files>,
    compiled: &[PackageFactory],
    progress: &Scope,
) -> Result<Prepared, PrepareError> {
    let reads = BuildFiles::new(Arc::clone(&files));
    let mut diagnostics = Vec::new();
    let row = progress.child(&PREPARE_KIND, None).start();
    let scope = row.scope();
    let parts = Parts {
        scope: &scope,
        packages: scope.child(&PACKAGES_KIND, None),
        registry: scope.child(&REGISTRY_KIND, None),
        plan: scope.child(&PLAN_KIND, None),
    };
    let prepared = prepare_reading(request, files, compiled, reads.clone(), &mut diagnostics, parts)
        .map_err(|error| PrepareError { diagnostics, files_read: reads.list(), ..error })?;
    row.finish();
    Ok(prepared)
}

/// The progress rows of the three parts of [`prepare`], declared when `prepare` starts, and
/// the scope of the row of `prepare`. [`prepare_reading`] checks for cancellation through
/// this scope between two parts.
struct Parts<'a> {
    scope: &'a Scope,
    packages: Pending,
    registry: Pending,
    plan: Pending,
}

/// Returns the error of a step that stops because the build was cancelled: a
/// [`PrepareError`] of the kind [`Cancelled`](PrepareErrorKind::Cancelled), with no problem.
fn cancelled() -> PrepareError {
    PrepareError::new(PrepareErrorKind::Cancelled, Vec::new())
}

/// The packages that a document uses, as [`document_packages`] finds them, together with the
/// values suggested for an entry of `use` and the descriptions of the extensions in use. Each
/// field contains the value that the corresponding method of [`Prepared`] returns for the
/// same document.
#[derive(Debug, Clone)]
pub struct DocumentPackages {
    /// The factories of the packages in use, as [`Prepared::factories`] returns them.
    pub factories: Vec<PackageFactory>,
    /// The values that the JSON Schema of the front matter suggests for an entry of `use`
    /// and of `initial_use`, as [`Prepared::suggestions`] returns them.
    pub suggestions: Vec<String>,
    /// The description from the manifest of each extension in use that has one, by each
    /// locator through which the extension was found, as
    /// [`Prepared::extension_descriptions`] returns them.
    pub descriptions: BTreeMap<String, String>,
    /// The names of the packages in use in the form of entries of `use`, as
    /// [`Prepared::names_in_use`] returns them.
    pub names_in_use: Vec<String>,
}

impl DocumentPackages {
    /// Returns the JSON Schema of the front matter of the document
    /// ([`crate::seed::front_matter_schema`]) over these packages: their settings, the values
    /// suggested for an entry of `use`, and the `metadata` feature's default fields
    /// ([`DeclaredFields::defaults`]). The fields that a package or a setting
    /// declares are known only from a preparation ([`Prepared::front_matter_schema`]), since
    /// [`document_packages`] builds no registry.
    pub fn front_matter_schema(&self) -> serde_json::Value {
        let factories: Vec<&PackageFactory> = self.factories.iter().collect();
        crate::seed::front_matter_schema(&DeclaredFields::defaults(), &factories, &self.suggestions)
    }
}

/// Finds the packages that the document of `request` uses, in the same way as [`prepare`].
/// The parameters `request`, `files` and `compiled` are those of [`prepare`].
///
/// Of the front matter, `document_packages` reads only the four keys under `flm` with which
/// the author of the document selects the packages: `initial_use`, `use`, `math` and
/// `default_profile` ([`read_packages_seed`]). It reads no settings and builds no registry.
/// Therefore, a problem elsewhere in the front matter, for instance in the metadata or in a
/// setting, does not stop it. A program uses this function to show the packages of a
/// document for which [`prepare`] fails, as the live preview does.
///
/// # Errors
///
/// Returns a [`PrepareError`] when the input cannot be read
/// ([`Input`](PrepareErrorKind::Input)), when the front matter or one of the four keys is
/// not valid ([`FrontMatter`](PrepareErrorKind::FrontMatter)), or when a package cannot be
/// found or loaded ([`Packages`](PrepareErrorKind::Packages)). Each problem is reported as
/// [`prepare`] reports it. The error contains the paths read, and no diagnostics.
pub fn document_packages(
    request: Request,
    files: Arc<dyn Files>,
    compiled: &[PackageFactory],
) -> Result<DocumentPackages, PrepareError> {
    let reads = BuildFiles::new(Arc::clone(&files));
    find_packages(&request, &files, compiled, &reads, Reading::Packages)
        .map(|found| {
            let blocks = blocks_in_use(&found.factories, &found.loader);
            let manifests = manifests(&blocks, &found.loader);
            let descriptions = descriptions(&found.finder, &manifests);
            let names_in_use = names_in_use(&found.factories, &blocks, &found.finder);
            DocumentPackages { factories: found.factories, suggestions: found.suggestions, descriptions, names_in_use }
        })
        .map_err(|error| PrepareError { files_read: reads.list(), ..error })
}

/// The result of [`find_packages`]: the input and its front matter, the profile that runs,
/// the packages in use, and the other values that [`prepare`] needs from the first part of
/// its work.
struct Found {
    input: ReadInput,
    seed: Seed,
    profile: Profile,
    service_files: ServiceFiles,
    service_caches: ServiceCaches,
    /// The reader of qualified paths, passed on to [`Prepared`] for the tests only.
    #[cfg(test)]
    roots: Roots,
    finder: Arc<ExtensionFinder>,
    loader: Arc<ExtensionLoader>,
    catalog: PackageCatalog,
    factories: Vec<PackageFactory>,
    suggestions: Vec<String>,
    flm: FlmInEffect,
}

/// With a `Reading` value, the caller of [`find_packages`] selects how much of the front
/// matter of the input is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reading {
    /// The whole front matter, as [`prepare`] reads it; the metadata is kept as written,
    /// for [`prepare`] to read once the registry is built. Every problem in the front
    /// matter stops the work.
    Whole,
    /// Only the four keys with which the author of the document selects the packages
    /// ([`read_packages_seed`]), as [`document_packages`] reads the front matter. The
    /// metadata is not read.
    Packages,
}

/// Finds the packages that the document of `request` uses. This is the first part of
/// [`prepare`], and the whole work of [`document_packages`]. The caller selects with
/// `reading` how much of the front matter is read.
///
/// The function reads the input and its front matter, creates the package `std` and the
/// package catalog, and determines the profile that runs ([`profile_name`]). It then
/// resolves the entries of the packages in this order: the initial list
/// ([`initial_list`]), the package of the math processor ([`math_entry`]), the entries of
/// the front matter's `use`, the request's [`uses`](Request::uses), and the profile's
/// package. The profile's package is added only when the catalog finds a package of this
/// name or fails to look it up; in the second case, [`resolve`] reports the failure.
/// Finally, the function lists the values that the JSON Schema of the front matter suggests
/// for an entry of `use` ([`suggestions`]).
///
/// # Errors
///
/// Returns a [`PrepareError`] of the kind [`Input`](PrepareErrorKind::Input),
/// [`FrontMatter`](PrepareErrorKind::FrontMatter) or [`Packages`](PrepareErrorKind::Packages).
/// A required folder of the search path that does not exist is a problem of the kind
/// `Packages`. The callers add the paths read to the error.
fn find_packages(
    request: &Request,
    files: &Arc<dyn Files>,
    compiled: &[PackageFactory],
    reads: &BuildFiles,
    reading: Reading,
) -> Result<Found, PrepareError> {
    let input = read_input(&request.input, reads)?;
    let seed = read_input_seed(&input, reading)?;
    let file = input.name.clone().unwrap_or_else(|| String::from(TEXT_INPUT_NAME));
    let service_files = ServiceFiles::new(Arc::clone(files));
    let service_caches = ServiceCaches::new(request.cache.clone());
    // The document's folder, for the root `doc` of the reader of qualified paths: the folder
    // of the input file, the current folder (the empty path) for a text.
    let document = match &request.input {
        Input::File(path) => BuildFiles::folder_of(path),
        Input::Text(_) => "",
    };
    // The reader of qualified paths, made before the loader, which fills its table of the
    // extensions by use name as it loads them.
    let std_files = Arc::new(crate::compose_minijinja::templates::std_files(crate::stdpkg::PACKAGE));
    let downloads = if request.offline { request.downloads.clone().offline() } else { request.downloads.clone() };
    let roots = Roots::new(ExtensionsByName::new(), std_files, service_files.clone(), document.to_string())
        .with_downloads(downloads, service_caches.clone());
    #[cfg(feature = "citations")]
    let citations = if request.offline { request.citations.clone().offline() } else { request.citations.clone() };
    let parts = StdParts {
        namer: Arc::new(request.naming.clone()),
        sink: request.sink.clone(),
        files: service_files.clone(),
        reader: Arc::new(roots.clone()),
        output_folder: request.output_folder.clone(),
        #[cfg(feature = "magick")]
        magick_program: request.magick_program.clone(),
        #[cfg(feature = "citations")]
        citations,
        cache: service_caches.clone(),
    };
    let std = stdpkg::factory(parts).map_err(|error| {
        PrepareError::one(PrepareErrorKind::Packages, unplaced_problem(error.to_string()))
    })?;
    let finder = Arc::new(ExtensionFinder::new(reads.clone(), service_files.clone(), request.extension_folders.clone()));
    let missing = finder.missing_folders();
    if !missing.is_empty() {
        let problems = missing.iter().map(|folder| unplaced_problem(folder.to_string())).collect();
        return Err(PrepareError::new(PrepareErrorKind::Packages, problems));
    }
    let loader = loader(
        &finder,
        LoaderParts {
            extensions_by_name: roots.extensions().clone(),
            host_services: host_services(request, &service_caches, &roots),
            bundled: request.bundled,
            #[cfg(feature = "wasm")]
            collections: request.collections.clone(),
            log_sink: request.log_sink.clone(),
            #[cfg(feature = "js")]
            js_host: request.js_host.clone(),
            #[cfg(feature = "wasm")]
            wasm_host: request.wasm_host.clone(),
        },
    );
    let catalog = catalog(std, compiled, Arc::clone(&loader))
        .map_err(|error| PrepareError::one(PrepareErrorKind::Packages, unplaced_problem(error.to_string())))?;
    // The profile's package comes last, unless no compiled package, no folder of the search
    // path and no bundled extension holds its name: that absence adds nothing and is no
    // problem, since the packages already listed may declare the profile's workflow. A lookup
    // that fails adds the entry, whose resolution below reports the failure as an entry's of
    // `use` is reported, so that an extension that exists but is broken is never skipped.
    let (name, place) = profile_name(request, &seed);
    let package = format!("{PROFILE_PACKAGE_PREFIX}{name}");
    let known = !matches!(catalog.resolve(&package), Ok(None));
    let profile_entry = known.then(|| (package.clone(), EntrySource::Given(format!("the profile ‘{name}’"))));
    let profile = Profile { name, place, package: known.then_some(package) };
    // The keys of `flm` are merged here, each value with its origin, which the entries below
    // are made from.
    let written = |place: Option<Place>| KeyOrigin::Source(Origin { source: Source::FrontMatter(file.clone()), place });
    let (initial_entries, initial_use) = initial_list(request, &seed, &written);
    let (math_entry, math) = math_entry(request, &seed, &written);
    let uses: Vec<FlmValue<String>> = seed
        .uses
        .iter()
        .map(|(name, place)| FlmValue { value: name.clone(), origin: written(Some(*place)) })
        .chain(request.uses.iter().flat_map(|list| {
            list.packages.iter().map(|name| FlmValue { value: name.clone(), origin: KeyOrigin::Given(list.source.clone()) })
        }))
        .collect();
    let default_profile = match &seed.default_profile {
        Some(written_profile) => FlmValue { value: written_profile.name.clone(), origin: written(Some(written_profile.place)) },
        None => FlmValue { value: String::from(DEFAULT_PROFILE), origin: program_default() },
    };
    // The request's packages follow those of `use`, as if written last there, and come
    // before the profile's package: the request adds an optional package to a document as
    // one more entry of its front matter's `use` would.
    let named: Vec<(String, EntrySource)> = initial_entries
        .into_iter()
        .chain(math_entry)
        .chain(seed.uses.iter().map(|(name, place)| (name.clone(), EntrySource::File(*place))))
        .chain(request.uses.iter().flat_map(given_entries))
        .chain(profile_entry)
        .collect();
    let packages_problem = |problems: Vec<PackageProblem>| {
        PrepareError::new(
            PrepareErrorKind::Packages,
            problems
                .into_iter()
                .map(|problem| Problem { file: problem.file, place: problem.place, detail: problem.detail })
                .collect(),
        )
    };
    let factories = resolve(&catalog, &loader, &finder, &named, input.name.as_deref()).map_err(packages_problem)?;
    let suggestions = suggestions(catalog.compiled_names().map(|name| name.as_str()), &finder, &request.bundled);
    let flm = FlmInEffect { initial_use, uses, math, default_profile };
    Ok(Found {
        input,
        seed,
        profile,
        service_files,
        service_caches,
        #[cfg(test)]
        roots,
        finder,
        loader,
        catalog,
        factories,
        suggestions,
        flm,
    })
}

/// Returns the host services that `request` offers to the extensions:
///
/// - `files`, always, over the reader of qualified paths `roots`, which reads the document's
///   folder through the file reader of the build under way, so that each file read is
///   recorded among the files of that build;
/// - `cache`, always, over `caches`, so that one session of a cache serves every call of the
///   build under way;
/// - `download`, when the request gives a downloader ([`Request::downloads`]), over `roots`
///   too, which reads the root `https` through the same downloader;
/// - `programs`, when the request offers it ([`Request::offer_programs`], cargo feature
///   `host-programs`), over `caches`, which gives the cache folders of a run.
fn host_services(request: &Request, caches: &ServiceCaches, roots: &Roots) -> Vec<Arc<dyn HostService>> {
    let reader = Arc::new(roots.clone());
    let mut services: Vec<Arc<dyn HostService>> =
        vec![Arc::new(FilesService::new(reader.clone())), Arc::new(CacheService::new(caches.clone()))];
    if request.downloads.is_given() {
        services.push(Arc::new(DownloadService::new(reader)));
    }
    #[cfg(feature = "host-programs")]
    if request.offer_programs {
        services.push(Arc::new(crate::host_programs::ProgramsService::new(caches.clone())));
    }
    services
}

/// Returns the origin of a value of [`FlmInEffect`] that comes from the program's defaults.
fn program_default() -> KeyOrigin {
    KeyOrigin::Source(Origin { source: Source::Defaults, place: None })
}

/// The profile that runs, as [`find_packages`] determines it. See [Which profile runs, and
/// its workflow](self#which-profile-runs-and-its-workflow) in the module documentation.
#[derive(Debug, Clone)]
struct Profile {
    /// The name of the profile, which is also the name of the workflow that runs.
    name: String,
    /// The place of the value of the front matter's `default_profile`, when the name comes
    /// from this key.
    place: Option<Place>,
    /// The name of the package `profile-NAME`, when this package is among the packages in
    /// use.
    package: Option<String>,
}

/// Returns the name of the profile that `request` runs for the document whose front matter
/// is `seed`, with the place of the name when it comes from the front matter.
///
/// The name is the request's [`profile`](Request::profile), else the front matter's
/// `default_profile`, else [`DEFAULT_PROFILE`].
fn profile_name(request: &Request, seed: &Seed) -> (String, Option<Place>) {
    match (&request.profile, &seed.default_profile) {
        (Some(name), _) => (name.clone(), None),
        (None, Some(written)) => (written.name.clone(), Some(written.place)),
        (None, None) => (String::from(DEFAULT_PROFILE), None),
    }
}

/// Returns the entries of the initial list of the document whose front matter is `seed`,
/// and the value in effect of `initial_use` with its origin.
///
/// The initial list is the request's [`initial_use`](Request::initial_use), else the front
/// matter's `initial_use`, else the request's
/// [`default_initial_use`](Request::default_initial_use). An entry of the front matter has
/// its place in the input file. An entry of a list of the request has the description of
/// the source of the list ([`GivenList::source`]). `written` returns the origin of a value
/// at a place in the front matter.
fn initial_list(
    request: &Request,
    seed: &Seed,
    written: &dyn Fn(Option<Place>) -> KeyOrigin,
) -> (Vec<(String, EntrySource)>, FlmValue<Vec<String>>) {
    let in_effect = |list: &GivenList, origin: KeyOrigin| FlmValue { value: list.packages.clone(), origin };
    match (&request.initial_use, &seed.initial_use) {
        (Some(list), _) => (given_entries(list).collect(), in_effect(list, KeyOrigin::Given(list.source.clone()))),
        (None, Some(entries)) => (
            entries.iter().map(|(name, place)| (name.clone(), EntrySource::File(*place))).collect(),
            FlmValue {
                value: entries.iter().map(|(name, _)| name.clone()).collect(),
                origin: written(entries.first().map(|(_, place)| *place)),
            },
        ),
        (None, None) => {
            let list = &request.default_initial_use;
            (given_entries(list).collect(), in_effect(list, program_default()))
        }
    }
}

/// Returns the entries of `list`, a list of packages that the caller gives in the request,
/// each with the description of the source of the list ([`GivenList::source`]).
fn given_entries(list: &GivenList) -> impl Iterator<Item = (String, EntrySource)> + '_ {
    list.packages.iter().map(|name| (name.clone(), EntrySource::Given(list.source.clone())))
}

/// Returns the entry of the package of the math processor of the document whose front
/// matter is `seed`, and the value in effect of `math` with its origin. The entry is `None`
/// when the choice is no processor.
///
/// The math processor is the request's [`math`](Request::math), else the front matter's
/// `math`, else the request's [`default_math`](Request::default_math). The entry has its
/// place in the input file when the author of the document chooses the processor in the
/// front matter. Otherwise, it has the description of the source of the choice:
/// [`GivenMath::source`], or [`DEFAULT_MATH_PROCESSOR`] for the request's `default_math`.
/// `written` returns the origin of a value at a place in the front matter.
fn math_entry(
    request: &Request,
    seed: &Seed,
    written: &dyn Fn(Option<Place>) -> KeyOrigin,
) -> (Option<(String, EntrySource)>, FlmValue<MathChoice>) {
    // The processor is chosen apart from the initial list, so that two settings that read as
    // independent do not act on each other: a list that the front matter or the request
    // writes does not change it, and the processor's package follows that list whatever its
    // source.
    let (choice, source, origin) = match (&request.math, &seed.math) {
        (Some(given), _) => {
            (&given.choice, EntrySource::Given(given.source.clone()), KeyOrigin::Given(given.source.clone()))
        }
        (None, Some((chosen, place))) => (chosen, EntrySource::File(*place), written(Some(*place))),
        (None, None) => {
            (&request.default_math, EntrySource::Given(String::from(DEFAULT_MATH_PROCESSOR)), program_default())
        }
    };
    (choice.package().map(|package| (package, source)), FlmValue { value: choice.clone(), origin })
}

/// Does the work of [`prepare`], reading every file through `reads`. `parts` contains the
/// progress rows of the three parts of the work.
///
/// `diagnostics` receives the diagnostics that do not stop the work, as they are found: the
/// warnings about the settings, then the build diagnostics of the registry. When a later
/// step stops, [`prepare`] adds these diagnostics to the error.
fn prepare_reading(
    request: Request,
    files: Arc<dyn Files>,
    compiled: &[PackageFactory],
    reads: BuildFiles,
    diagnostics: &mut Vec<FlmDiagnostic>,
    parts: Parts<'_>,
) -> Result<Prepared, PrepareError> {
    let Parts { scope, packages, registry: registry_row, plan: plan_row } = parts;
    let part = packages.start();
    let Found {
        input,
        seed,
        profile,
        service_files,
        service_caches,
        #[cfg(test)]
        roots,
        finder,
        loader,
        catalog,
        factories,
        suggestions,
        flm,
    } = find_packages(&request, &files, compiled, &reads, Reading::Whole)?;
    part.finish();
    if scope.cancelled() {
        return Err(cancelled());
    }
    let part = registry_row.start();
    let front_matter = split(&input.text).ok().and_then(|split| split.front_matter.map(str::to_string));
    let blocks = blocks_in_use(&factories, &loader);
    let manifests = manifests(&blocks, &loader);
    let descriptions = descriptions(&finder, &manifests);
    let names_in_use = names_in_use(&factories, &blocks, &finder);
    let mut settings = combine(&request, &input, &seed, &factories, &blocks, &finder, catalog.reach(&factories))?;
    let refs: Vec<&PackageFactory> = factories.iter().collect();
    let read = read_settings(&settings, &refs, diagnostics)?;
    let settings_warnings = diagnostics.len();
    let mut builder = RegistryBuilder::new();
    for factory in &factories {
        let settings = read.packages.get(factory.name()).cloned().unwrap_or_default();
        let entry = factory.build(&settings).map_err(|error| {
            PrepareError::one(PrepareErrorKind::Registry, unplaced_problem(error.to_string()))
        })?;
        builder.use_package(entry);
    }
    // The chains of the front matter's `feature_order`, each naming the file and the line
    // where it is written; the packages' chains came with their entries.
    let file = input.name.clone().unwrap_or_else(|| String::from(TEXT_INPUT_NAME));
    for (written, place) in &seed.feature_order {
        builder.feature_order(written.chain_with_origin(format!("front matter of ‘{file}’, line {}", place.line)));
    }
    // The fields of the workflows the packages of extensions write, as the rule between
    // packages decides them: one set of fields per workflow.
    for (name, fields) in settings.workflows() {
        builder.workflow_fields(workflow_def(&name, fields.iter().map(|(field, written)| (field.as_str(), &written.value))));
    }
    let mut inputs = RegistryInputs::new();
    inputs.parsing = settings.parsing().map_err(settings_error)?;
    let registry = builder.build(&inputs).map_err(|error| {
        PrepareError::new(
            PrepareErrorKind::Registry,
            error.errors.iter().map(|error| registry_problem(error, &settings)).collect(),
        )
    })?;
    diagnostics.extend(registry.build_diagnostics().iter().cloned());
    let meta = read_document_metadata(&registry, &seed, &input, &file)?;
    let extension_profiles = extension_profiles(&registry, &suggestions, &factories, &blocks, &catalog);
    part.finish();
    if scope.cancelled() {
        return Err(cancelled());
    }
    let part = plan_row.start();
    let (workflow, outputs) = choose_workflow(&registry, &request, &profile, input.name.as_deref())?;
    // The workflow's settings, given by the packages of extensions, are known once the
    // workflow is chosen; they are render settings, read anew with the others. The
    // settings' warnings are those of the last read, which covers every source: they
    // replace the first read's, ahead of the registry's build diagnostics.
    let render = if add_workflow_settings(&mut settings, &registry, &workflow, &blocks, &finder) {
        let mut warnings = Vec::new();
        let read = read_settings(&settings, &refs, &mut warnings);
        diagnostics.splice(..settings_warnings, warnings);
        read?.render
    } else {
        read.render.clone()
    };
    let mut overrides = Overrides::none();
    overrides.render_options = render;
    // The outputs are set up before the run's stages are scheduled, so only an output's
    // declaration (`made_from`) can say which outputs it is made from; each of those gets its
    // compose template too.
    let mut composed = Vec::new();
    for output in with_sources(&registry, &outputs) {
        composed.extend(compose(&registry, &settings, &refs, &output, &mut overrides)?);
    }
    let mut plan_request = workflow_request(&registry, &workflow, &overrides)
        .map_err(|error| PrepareError::one(PrepareErrorKind::Workflow, unplaced_problem(error.to_string())))?;
    // The request holds the lowering rules that the workflow prefers; those of the compose
    // templates follow them.
    for (served, template) in composed {
        compose::check_and_prefer_rules(&registry, template, served, &mut plan_request)
            .map_err(|error| template_error(&settings, &refs, served.output.as_str(), error.to_string()))?;
    }
    // With `format`, the demands of the workflow's other outputs are dropped.
    let others: Vec<CapName> = outputs_of(&registry, &workflow)
        .iter()
        .filter(|name| !outputs.contains(name))
        .filter_map(|name| registry.output(name.as_str()).map(|entry| entry.def.capability.clone()))
        .collect();
    plan_request.demands.retain(|demand| !others.contains(demand));
    if request.sink.is_some() {
        if let Some(origin) = settings.switched_off(write::FEATURE) {
            let detail = format!(
                "Feature ‘{}’ must be switched on to write the output of workflow ‘{workflow}’",
                write::FEATURE
            );
            return Err(PrepareError::one(PrepareErrorKind::Plan, problem_at_origin(Some(&origin), detail)));
        }
        plan_request.demands.push(CapName::from(write::WRITTEN));
    }
    let plan = Plan::build(&registry, &plan_request)
        .map_err(|error| PrepareError::one(PrepareErrorKind::Plan, unplaced_problem(error.to_string())))?;
    let layout = request.layout.or(seed.layout.map(|(layout, _)| layout)).unwrap_or_default();
    let ReadSettings { packages: package_settings, document: mut document_options, .. } = read;
    // The metadata is set only where a feature of the registry declares it: a value set for
    // an option type that no feature declares is refused when the run is made, so a document
    // that switches the `metadata` feature off is processed with its metadata unshown.
    if !meta.is_empty() && registry.option_decl(&OptionKey::of::<DocMeta>()).is_some() {
        document_options.set(meta);
    }
    part.finish();
    Ok(Prepared {
        settings,
        package_settings,
        document_options,
        layout,
        reading: reads,
        front_matter,
        request,
        files,
        service_files,
        service_caches,
        #[cfg(test)]
        roots,
        seed,
        registry,
        plan: Arc::new(plan),
        profile,
        workflow,
        outputs,
        packages: factories.iter().map(|factory| factory.name().to_string()).collect(),
        factories,
        suggestions,
        extension_profiles,
        manifests,
        descriptions,
        names_in_use,
        flm,
        diagnostics: std::mem::take(diagnostics),
    })
}

/// Reads `settings` for the packages of `factories`
/// ([`Settings::read`](flm_core::core::settings::cascade::Cascade::read)), and replaces the
/// content of `warnings` with the warnings of this reading, as diagnostics
/// ([`warning_diagnostic`]). The warnings are set also when the reading fails.
///
/// # Errors
///
/// Returns a [`PrepareError`] of the kind [`Settings`](PrepareErrorKind::Settings) with the
/// problems of the reading ([`settings_error`]).
fn read_settings(
    settings: &Settings,
    factories: &[&PackageFactory],
    warnings: &mut Vec<FlmDiagnostic>,
) -> Result<ReadSettings<Origin>, PrepareError> {
    let (read, found) = match settings.read(factories) {
        Ok(read) => {
            let found = read.warnings.iter().map(warning_diagnostic).collect();
            (Ok(read), found)
        }
        Err(failure) => (Err(settings_error(failure.errors)), failure.warnings.iter().map(warning_diagnostic).collect()),
    };
    *warnings = found;
    read
}

/// Returns a [`PrepareError`] of the kind [`Settings`](PrepareErrorKind::Settings) with one
/// problem for each of `problems`. Each problem is placed at the origin of the setting
/// concerned, when this origin is known ([`problem_at_origin`]).
fn settings_error(problems: Vec<SettingsProblem>) -> PrepareError {
    PrepareError::new(
        PrepareErrorKind::Settings,
        problems.into_iter().map(|problem| problem_at_origin(problem.origin.as_ref(), problem.detail)).collect(),
    )
}

/// Sets up in `overrides` the compose template of the output `output`, when the feature
/// `compose` assembles this output, and returns the output made of regions together with
/// this compose template.
///
/// The function looks up the compose template of the output in the registry
/// ([`chosen_template`](flm_core::stdlib::features::compose::chosen_template)). The name of
/// this template is the value of the setting `compose.template` for the output, which the
/// render options of `overrides` contain. The program's defaults give each output its
/// compose template ([`stdpkg::default_templates`](crate::stdpkg::default_templates)); an
/// output that no source of settings lists uses the library's default,
/// [`DEFAULT_TEMPLATE`](flm_core::stdlib::features::compose::DEFAULT_TEMPLATE). The
/// function then sets the [pieces](flm_core::core::piece) of the backend of the output (the
/// parts of the output placed before or after the content, such as the title) to the pieces
/// that this template accepts. Finally, it adds the stage of the feature `compose` for this
/// output to the preferred stages. The function does nothing and returns `None` when the feature
/// `compose` does not assemble the output, or when this feature is switched off.
///
/// [`prepare`] calls this function for each output that the request produces, in the order
/// of the workflow, then for each output that these outputs are made from
/// ([`with_sources`]). When two outputs have the same backend, the pieces set for the later
/// output apply. Once the plan request of the workflow is made from `overrides`, [`prepare`]
/// checks the names that each returned compose template lists, and adds to the plan request
/// the lowering rules that this compose template prefers
/// ([`check_and_prefer_rules`](flm_core::stdlib::features::compose::check_and_prefer_rules)),
/// in the same order.
///
/// # Errors
///
/// Returns a [`PrepareError`] of the kind [`Template`](PrepareErrorKind::Template) when no
/// compose template of this name exists for the output, or when several exist
/// ([`template_error`], which reads `settings` with the declarations of `factories`, the
/// packages in use).
fn compose<'r>(
    registry: &'r FlmRegistry,
    settings: &Settings,
    factories: &[&PackageFactory],
    output: &str,
    overrides: &mut Overrides,
) -> Result<Option<(&'r RegionsOutput, &'r Template)>, PrepareError> {
    let Some(served) = compose::served_output(registry, output) else { return Ok(None) };
    let stage = compose::stage_name(served.output.as_str());
    // A registry in which the feature is switched off assembles the output in the
    // library's fixed skeleton.
    if registry.stage_named(&stage).is_none() {
        return Ok(None);
    }
    let options = overrides.render_options.get::<ComposeOptions>().cloned().unwrap_or_default();
    let template = compose::chosen_template(registry, &options, served.output.as_str())
        .map_err(|detail| template_error(settings, factories, served.output.as_str(), detail))?;
    let mut pieces = overrides.render_options.get::<PiecesRenderOptions>().cloned().unwrap_or_default();
    compose::select_pieces(registry, template, served, &mut pieces);
    overrides.render_options.set(pieces);
    overrides.prefer.push(stage.into());
    Ok(Some((served, template)))
}

/// Returns a [`PrepareError`] of the kind [`Template`](PrepareErrorKind::Template) with the
/// message `detail` about the compose template selected for the output `output`.
///
/// The problem is placed where the source of `settings` that gives the output its compose
/// template writes it: the entry of the output in the setting `compose.template`, or the one
/// name that this setting gives to every output
/// ([`Cascade::decided_at`](flm_core::core::settings::cascade::Cascade::decided_at), with the
/// declaration of the feature `compose` among `factories`, the packages in use). The problem
/// has no place when no source gives the output a compose template.
fn template_error(settings: &Settings, factories: &[&PackageFactory], output: &str, detail: String) -> PrepareError {
    let off = |feature: &str| settings.switched_off(feature).is_some();
    let decl = declaration_in_force(factories, compose::FEATURE, off);
    let decided = settings.decided_at(decl.as_deref(), compose::FEATURE, "template", &[output]);
    let origin = decided.and_then(|decided| decided.origin);
    PrepareError::one(PrepareErrorKind::Template, problem_at_origin(origin.as_ref(), detail))
}

/// Returns the problem to report for the registry build error `error`.
///
/// When `error` concerns a name that is not declared in the registry, and the author of an
/// extension wrote this name in the field `extends`, `outputs`, `demands` or `prefer` of a
/// workflow in the manifest of the extension, the problem is placed at this field in the
/// manifest. `settings` contains the origin of the field. The message of the problem then
/// contains the name of the field and the list of the declared names. Otherwise, the
/// problem contains the message of the library and no place.
fn registry_problem(error: &BuildError, settings: &Settings) -> Problem {
    if let BuildError::Undeclared { kind, site, name, roster, .. } = error {
        let field = match site {
            Site::WorkflowExtends { workflow } => Some((workflow, "extends")),
            Site::WorkflowOutputs { workflow } => Some((workflow, "outputs")),
            Site::WorkflowDemands { workflow } => Some((workflow, "demands")),
            Site::WorkflowPrefers { workflow } => Some((workflow, "prefer")),
            _ => None,
        };
        let names = |value: &serde_json::Value| {
            value.as_str() == Some(name.as_str())
                || value.as_array().is_some_and(|items| items.iter().any(|item| item.as_str() == Some(name.as_str())))
        };
        if let Some((workflow, field)) = field {
            let written = settings.workflow_field(workflow.as_ref(), field).filter(|written| names(&written.value));
            if let Some(written) = written {
                let plural = match *kind {
                    "capability" => String::from("capabilities"),
                    other => format!("{other}s"),
                };
                let known: Vec<&str> = roster.iter().map(|name| name.as_str()).collect();
                let unknown = format!("Unknown {kind} ‘{name}’ in field ‘{field}’ of workflow ‘{workflow}’");
                let detail = if known.is_empty() {
                    format!("{unknown} (no {plural} declared)")
                } else {
                    format!("{unknown} ({plural}: ‘{}’)", known.join("’, ‘"))
                };
                return problem_at_origin(Some(&written.origin), detail);
            }
        }
    }
    unplaced_problem(error.to_string())
}

/// Reads the metadata of the input (the root keys of `seed`, its front matter, other than
/// `flm`) with the declared fields of `registry` and the host's checker
/// ([`JsonSchemaChecker`]); `file` is the input's name, which each text's place names.
/// Without the `metadata` feature in the registry, the metadata is not read, and the
/// document has none.
///
/// # Errors
///
/// A [`PrepareError`] of the kind [`Packages`](PrepareErrorKind::Packages) when a declared
/// field's key is the reserved key `flm` ([`reserved_field`]) or a declared field's schema
/// is not valid, and of the kind [`FrontMatter`](PrepareErrorKind::FrontMatter) when a
/// value breaks the schema of its field, each problem at the place of the value.
fn read_document_metadata(
    registry: &FlmRegistry,
    seed: &Seed,
    input: &ReadInput,
    file: &str,
) -> Result<DocMeta, PrepareError> {
    let Some(fields) = DeclaredFields::of(registry) else { return Ok(DocMeta::default()) };
    if let Some(detail) = reserved_field(&fields) {
        return Err(PrepareError::one(PrepareErrorKind::Packages, unplaced_problem(detail)));
    }
    read_metadata(&seed.metadata, file, &fields, &JsonSchemaChecker).map_err(|errors| {
        let values = errors
            .values
            .into_iter()
            .map(|error| Problem { file: input.name.clone(), place: error.place, detail: error.detail });
        if errors.schemas.is_empty() {
            PrepareError::new(PrepareErrorKind::FrontMatter, values.collect())
        } else {
            let schemas = errors.schemas.into_iter().map(unplaced_problem);
            PrepareError::new(PrepareErrorKind::Packages, schemas.chain(values).collect())
        }
    })
}

/// Reads the front matter of `input`. The caller selects with `reading` how much of the
/// front matter is read. Returns an empty [`Seed`] when the input has no front matter.
///
/// # Errors
///
/// Returns a [`PrepareError`] of the kind [`FrontMatter`](PrepareErrorKind::FrontMatter)
/// when the front matter is not closed, is not valid YAML, or contains a key or a value that
/// is not valid. Each problem is placed in the input file.
fn read_input_seed(input: &ReadInput, reading: Reading) -> Result<Seed, PrepareError> {
    let front_matter = |error: YamlError| Problem {
        file: input.name.clone(),
        place: error.place,
        detail: error.detail,
    };
    let split = split(&input.text)
        .map_err(|error| PrepareError::one(PrepareErrorKind::FrontMatter, front_matter(error)))?;
    let Some(text) = split.front_matter else { return Ok(Seed::default()) };
    let root: Node = yaml::read(text, split.front_matter_line)
        .map_err(|error| PrepareError::one(PrepareErrorKind::FrontMatter, front_matter(error)))?;
    let read = match reading {
        Reading::Whole => read_seed(&root),
        Reading::Packages => read_packages_seed(&root),
    };
    read.map_err(|errors| {
        PrepareError::new(PrepareErrorKind::FrontMatter, errors.into_iter().map(front_matter).collect())
    })
}

/// Returns the settings source ([`Source`]) of `block`, the block of a package of an
/// extension. Without `workflow`, the source is the package itself ([`Source::Package`]).
/// With `workflow`, the source is the settings for this workflow in the block of the
/// package ([`Source::Workflow`]).
fn package_source(block: &LoadedBlock, workflow: Option<&str>) -> Source {
    let factory = block.package.to_string();
    let file = block.extension.identity.clone();
    let stem = block.extension.stem.clone();
    let name = block.extension.name.clone();
    let package = factory.strip_prefix(&format!("{file}#")).unwrap_or(&factory).to_string();
    match workflow {
        None => Source::Package { factory, file, stem, name, package },
        Some(workflow) => Source::Workflow { workflow: workflow.to_string(), factory, file, stem, name, package },
    }
}

/// Returns the profiles that a document whose registry is `registry` can run
/// ([`Prepared::profiles`]): the name of each workflow of `registry`, and `NAME` for each
/// package `profile-NAME` among `suggestions`, in name order, each once.
fn profiles(registry: &FlmRegistry, suggestions: &[String]) -> Vec<String> {
    let workflows = registry.workflows().map(|entry| entry.def.name.to_string());
    let packages = suggestions
        .iter()
        .filter_map(|name| name.strip_prefix(PROFILE_PACKAGE_PREFIX))
        .filter(|name| !name.is_empty())
        .map(str::to_string);
    let mut profiles: Vec<String> = workflows.chain(packages).collect();
    profiles.sort();
    profiles.dedup();
    profiles
}

/// Returns the profiles among those of `registry` and `suggestions` ([`profiles`]) that
/// extensions provide ([`Prepared::extension_profiles`]), in name order. The packages in use
/// are `factories`, of which those of extensions have a block in `blocks`; `catalog` knows
/// the packages compiled into the program.
fn extension_profiles(
    registry: &FlmRegistry,
    suggestions: &[String],
    factories: &[PackageFactory],
    blocks: &[LoadedBlock],
    catalog: &PackageCatalog,
) -> Vec<String> {
    // The features of the packages in use that are compiled into the program.
    let compiled_features: Vec<&str> = factories
        .iter()
        .filter(|factory| !blocks.iter().any(|block| block.package == *factory.name()))
        .flat_map(|factory| factory.features().iter().map(|feature| feature.name.as_str()))
        .collect();
    let from_program = |profile: &str| {
        let declared = registry.workflow(profile).is_some_and(|entry| compiled_features.contains(&entry.owner.as_str()));
        let package = format!("{PROFILE_PACKAGE_PREFIX}{profile}");
        declared || catalog.compiled_names().any(|name| name.as_str() == package)
    };
    profiles(registry, suggestions).into_iter().filter(|profile| !from_program(profile)).collect()
}

/// Returns the blocks ([`LoadedBlock`]) that `loader` loaded for the packages of
/// `factories`, in the order of the factories. A package compiled into the program has no
/// block.
fn blocks_in_use(factories: &[PackageFactory], loader: &ExtensionLoader) -> Vec<LoadedBlock> {
    let loaded = loader.blocks();
    factories
        .iter()
        .filter_map(|factory| loaded.iter().find(|block| block.package == *factory.name()).cloned())
        .collect()
}

/// Returns the description from each manifest of `manifests` that has one, by each locator
/// through which `finder` found the extension of the manifest.
fn descriptions(finder: &ExtensionFinder, manifests: &BTreeMap<String, Manifest>) -> BTreeMap<String, String> {
    finder
        .parsed_manifests()
        .found()
        .into_iter()
        .filter_map(|(locator, identity)| Some((locator, manifests.get(&identity)?.description.clone()?)))
        .collect()
}

/// Returns the names of the packages of `factories` in the form of entries of `use`, in the
/// order of the factories, each name once ([`Prepared::names_in_use`]).
///
/// A package compiled into the program, which has no block in `blocks`, appears under its
/// name. A package of an extension appears under each locator through which `finder` found
/// the extension.
fn names_in_use(factories: &[PackageFactory], blocks: &[LoadedBlock], finder: &ExtensionFinder) -> Vec<String> {
    let found = finder.parsed_manifests().found();
    let mut names: Vec<String> = Vec::new();
    for factory in factories {
        let of_factory: Vec<String> = match blocks.iter().find(|block| block.package == *factory.name()) {
            Some(block) => found
                .iter()
                .filter(|(_, identity)| **identity == block.extension.identity)
                .map(|(locator, _)| locator.clone())
                .collect(),
            None => vec![factory.name().to_string()],
        };
        for name in of_factory {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

/// Returns the manifest of the extension of each of `blocks`, by the identity of the
/// extension, as `loader` read it ([`ExtensionLoader::manifest`]).
fn manifests(blocks: &[LoadedBlock], loader: &ExtensionLoader) -> BTreeMap<String, Manifest> {
    blocks
        .iter()
        .filter_map(|block| {
            let identity = &block.extension.identity;
            Some((identity.clone(), loader.manifest(identity)?))
        })
        .collect()
}

/// Returns the node of the key `flm` in the manifest of the extension of `block`, when
/// `finder` parsed this manifest. The node contains the places of the values of the block,
/// which become the places of the origins of the settings.
fn block_node(block: &LoadedBlock, finder: &ExtensionFinder) -> Option<Node> {
    finder.manifest(&block.extension.identity).and_then(|root| root.get(crate::seed::RESERVED_KEY).cloned())
}

/// Adds to `settings` the settings for the workflow `workflow` of `registry` that the
/// package blocks `blocks` contain. Returns whether any settings were added.
///
/// When the blocks contain no settings for `workflow`, the function adds the settings for
/// the nearest workflow that `workflow` extends and for which the blocks contain settings
/// ([`FlmRegistry::workflow_chain`]). The settings of a workflow are one of its fields.
/// Settings that the author of an extension writes for a workflow therefore replace the
/// inherited settings as a whole.
fn add_workflow_settings(
    settings: &mut Settings,
    registry: &FlmRegistry,
    workflow: &str,
    blocks: &[LoadedBlock],
    finder: &ExtensionFinder,
) -> bool {
    let chain = registry.workflow_chain(workflow).unwrap_or_default();
    for def in chain.into_iter().rev() {
        let name = def.name.to_string();
        let given: Vec<(&LoadedBlock, &flm_ext::block::WorkflowBlock)> = blocks
            .iter()
            .flat_map(|block| block.block.workflows.iter().map(move |written| (block, written)))
            .filter(|(_, written)| written.name == name && !written.settings.is_empty())
            .collect();
        if !given.is_empty() {
            for (block, written) in given {
                let source = package_source(block, Some(&name));
                crate::settings::add_workflow_settings(settings, written, &source, block_node(block, finder).as_ref());
            }
            return true;
        }
    }
    false
}

/// Returns the settings of the request, combined from the program's defaults, the blocks of
/// the packages of extensions (`blocks`), the front matter of the input, and the settings
/// of the request ([`Request::options`]). `reach` contains, for each package, the packages
/// that it uses, directly or not. When the blocks of two packages contain the same setting,
/// the value of the package that uses the other one applies.
///
/// The program's defaults are set only for the features of the packages in use
/// (`factories`). Otherwise, the author of a document whose packages lack such a feature
/// would receive a warning about a setting that the author did not write.
///
/// # Errors
///
/// Returns a [`PrepareError`] of the kind [`Settings`](PrepareErrorKind::Settings) when
/// settings of the request cannot be read.
fn combine(
    request: &Request,
    input: &ReadInput,
    seed: &Seed,
    factories: &[PackageFactory],
    blocks: &[LoadedBlock],
    finder: &ExtensionFinder,
    reach: Reach,
) -> Result<Settings, PrepareError> {
    let mut settings = Settings::with_reach(reach);
    let in_use = |feature: &str| {
        factories.iter().any(|factory| factory.features().iter().any(|entry| entry.name == feature))
    };
    for (feature, key, value) in stdpkg::defaults().into_iter().filter(|(feature, ..)| in_use(feature)) {
        settings.set(feature, key, value, Origin { source: Source::Defaults, place: None });
    }
    for block in blocks {
        add_block(&mut settings, &block.block, &package_source(block, None), block_node(block, finder).as_ref());
    }
    let file = input.name.clone().unwrap_or_else(|| String::from(TEXT_INPUT_NAME));
    add_block(&mut settings, &seed.block, &Source::FrontMatter(file), seed.flm.as_ref());
    let mut problems = Vec::new();
    for (index, setting) in request.options.iter().enumerate() {
        if let Err(problem) = add_assignment(&mut settings, setting, index + 1) {
            problems.push(unplaced_problem(problem.detail));
        }
    }
    if problems.is_empty() { Ok(settings) } else { Err(PrepareError::new(PrepareErrorKind::Settings, problems)) }
}

/// Returns the outputs of the workflow `workflow` of `registry`: the outputs that the
/// workflow lists, else those that it inherits ([`FlmRegistry::combined_workflow`]). The
/// list is empty when `registry` has no workflow of this name.
fn outputs_of(registry: &FlmRegistry, workflow: &str) -> Vec<String> {
    let combined = registry.combined_workflow(workflow);
    combined.map(|def| def.outputs.iter().map(|name| name.to_string()).collect()).unwrap_or_default()
}

/// Returns `outputs`, followed by the outputs that they are made from
/// ([`OutputDef::made_from`](flm_core::core::registry::OutputDef::made_from)), then by the
/// outputs that those are made from, and so on. Each output appears once, in the order in
/// which it is first reached, breadth first.
///
/// [`prepare`] sets up the compose template of each output of this list. Therefore, the
/// compose template of `latex-rendered`, whose name is the value of the setting
/// `compose.template` for this output, assembles the LaTeX that the output `pdf-latex`
/// compiles, even when the output `latex-rendered` itself is not requested.
pub(crate) fn with_sources(registry: &FlmRegistry, outputs: &[String]) -> Vec<String> {
    let mut reached: Vec<String> = Vec::new();
    for output in outputs {
        if !reached.contains(output) {
            reached.push(output.clone());
        }
    }
    let mut next = 0;
    while next < reached.len() {
        let sources = registry.output(&reached[next]).map(|entry| entry.def.made_from.clone()).unwrap_or_default();
        for source in sources {
            if !reached.iter().any(|output| output == source.as_str()) {
                reached.push(source.to_string());
            }
        }
        next += 1;
    }
    reached
}

/// Returns the workflow of `profile` and the outputs that the request produces, in the
/// order of the workflow: every output of the workflow, or only the output that the caller
/// selects with the request's [`format`](Request::format). See [Which profile runs, and its
/// workflow](self#which-profile-runs-and-its-workflow) in the module documentation.
///
/// # Errors
///
/// Returns a [`PrepareError`] of the kind [`Workflow`](PrepareErrorKind::Workflow) when
/// `registry` has no workflow named after the profile, or when the workflow does not
/// provide the requested format. When the name of the profile comes from the front
/// matter's `default_profile`, the problem is placed at this value in `file`, the input
/// file.
fn choose_workflow(
    registry: &FlmRegistry,
    request: &Request,
    profile: &Profile,
    file: Option<&str>,
) -> Result<(String, Vec<String>), PrepareError> {
    // The workflow may come from any package, not only from `profile-NAME`: the registry does
    // not say which package declared a workflow, whose fields may come from several.
    let workflow = profile.name.clone();
    if registry.workflow(&workflow).is_none() {
        let detail = match &profile.package {
            Some(package) => format!("Missing workflow ‘{workflow}’ in package ‘{package}’"),
            None => profile_not_found(registry, &workflow),
        };
        let problem = Problem { file: profile.place.and(file).map(str::to_string), place: profile.place, detail };
        return Err(PrepareError::one(PrepareErrorKind::Workflow, problem));
    }
    // A format selects one of the outputs of the workflow that runs and never chooses the
    // workflow: the profile says what kind of output to produce, and several workflows may
    // provide one format, with nothing to say which should run.
    let provided = outputs_of(registry, &workflow);
    let outputs = match &request.format {
        None => provided,
        Some(format) if provided.contains(format) => vec![format.clone()],
        Some(format) => {
            let detail = unprovided_format(format, &workflow, &provided);
            return Err(PrepareError::one(PrepareErrorKind::Workflow, unplaced_problem(detail)));
        }
    };
    Ok((workflow, outputs))
}

/// Returns the message for the profile `name` when no package `profile-NAME` exists and
/// `registry` has no workflow `name`. The message lists the workflows of `registry` in name
/// order, when there are any.
fn profile_not_found(registry: &FlmRegistry, name: &str) -> String {
    let known = registry.workflows().map(|entry| format!("‘{}’", entry.def.name)).collect::<Vec<_>>();
    let found = format!(
        "Unknown profile ‘{name}’: missing workflow ‘{name}’ or extension ‘{PROFILE_PACKAGE_PREFIX}{name}’"
    );
    if known.is_empty() { found } else { format!("{found} (workflows: {})", known.join(", ")) }
}

/// Returns the message for the format `format` that the workflow `workflow` does not
/// provide. `provided` contains the formats that the workflow provides, which are the names
/// of its outputs.
fn unprovided_format(format: &str, workflow: &str, provided: &[String]) -> String {
    let provided = match provided {
        [] => String::from("none"),
        _ => format!("‘{}’", provided.join("’, ‘")),
    };
    format!("Unsupported format ‘{format}’ for workflow ‘{workflow}’ (formats: {provided})")
}

/// The result of [`build`]: the run of the plan, the diagnostics, and the list of the files
/// read.
///
/// The output is in the tables of the run, as one
/// [artifact set](flm_core::core::artifact::ArtifactSet) for each output. When the request
/// has a [`sink`](Request::sink), the run has also passed the output files to the sink,
/// unless the document has errors and the request's
/// [`continue_with_errors`](Request::continue_with_errors) is `false`.
pub struct Built {
    /// The run of the plan that [`build`] executed. Its tables contain the artifact set of
    /// each output.
    pub run: Run,
    /// The diagnostics, in the order reported: those of [`prepare`]
    /// ([`Prepared::diagnostics`]), then those of the run. The problems in the content of
    /// the document are among the diagnostics of the run.
    pub diagnostics: Vec<FlmDiagnostic>,
    /// The paths read, in the order read: those that [`prepare`] read
    /// ([`Prepared::files_read`]), then those that `build` read. The list includes the files
    /// that the run read, such as images and bibliography files, and the paths where nothing
    /// was found.
    pub files_read: Vec<FileRead>,
    /// The content of the input and of each file included with `\input`, by the name of the
    /// file, with the byte offset at which the content starts in the file.
    /// [`Record::of_diagnostic`](crate::report::Record::of_diagnostic) uses these offsets to
    /// count the byte offsets of the [`diagnostics`](Built::diagnostics) from the start of
    /// each file.
    pub content_offsets: ContentOffsets,
}

impl Built {
    /// Returns whether the document has errors: any diagnostic of Error severity.
    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(|diagnostic| diagnostic.severity() == flm_core::techy::error::Severity::Error)
    }
}

/// Processes the content of the document once, with the registry and the plan of
/// `prepared`. Returns a [`Built`] value, which contains the run, the diagnostics and the
/// list of the files read.
///
/// `build` reads the input again and parses its content from the root state of the request
/// ([`Request::root_state`]; by default, the initial state of the language of the
/// registry). It then makes the document ([`make_doc`], which adds the trees of the assembly
/// stages of the registry) and executes one run of the plan. When the request has a
/// [`sink`](Request::sink), the run passes the output files to the sink, unless the document
/// has errors ([`continue_with_errors`](Request::continue_with_errors)). A problem in the
/// content of the document does not make `build` fail: it is reported as a diagnostic in
/// [`Built::diagnostics`].
///
/// During the run, the services of the registry, such as those that convert images or read
/// bibliography files, read their files through the file reader of this build. These files
/// are therefore listed in [`Built::files_read`]. The services are shared by all builds of
/// one [`Prepared`] value and its clones. Therefore, the runs of these builds execute one at
/// a time, also when the builds are called from several threads.
///
/// `progress` is the scope of a progress sheet. `build` declares under this scope two rows:
/// one of the kind [`PARSE_KIND`] for reading and parsing the input, and one of the kind
/// [`RUN_KIND`], under which the run reports. `build` checks for cancellation once the
/// content is parsed, and the run checks at its own points. Pass [`Scope::none()`] to report
/// no progress.
///
/// # Errors
///
/// Returns a [`PrepareError`] of one of the following kinds:
///
/// - [`Input`](PrepareErrorKind::Input), when the input file cannot be read, when the
///   function of the request's [`root_state`](Request::root_state) fails, or when the
///   content cannot be assembled into a document.
/// - [`FrontMatter`](PrepareErrorKind::FrontMatter), when the front matter of the input is
///   not closed.
/// - [`Run`](PrepareErrorKind::Run), when the run cannot be created or fails. This is a
///   failure of the program, not a problem in the document.
/// - [`Cancelled`](PrepareErrorKind::Cancelled), when the build is cancelled through the
///   progress sheet. The error contains no problem. When the run was cancelled, the error
///   contains the diagnostics that the run reported before it stopped.
///
/// In every error, the diagnostics of [`prepare`] ([`Prepared::diagnostics`]) come before
/// those of `build`, and the paths read by `prepare` come before those read by `build`.
pub fn build(prepared: &Prepared, progress: &Scope) -> Result<Built, PrepareError> {
    let reads = BuildFiles::new(Arc::clone(&prepared.files));
    build_reading(prepared, reads.clone(), progress).map_err(|error| {
        let mut files_read = prepared.files_read();
        files_read.extend(reads.list());
        let mut diagnostics = prepared.diagnostics.clone();
        diagnostics.extend(error.diagnostics);
        PrepareError { diagnostics, files_read, ..error }
    })
}

/// Does the work of [`build`], reading every file through `reads`. [`build`] adds the
/// diagnostics of [`prepare`] and the paths that `prepare` read to an error of this
/// function.
fn build_reading(prepared: &Prepared, reads: BuildFiles, progress: &Scope) -> Result<Built, PrepareError> {
    let file = match &prepared.request.input {
        Input::File(path) => Some(path.as_str()),
        Input::Text(_) => None,
    };
    let parse = progress.child(&PARSE_KIND, file).start();
    let run_row = progress.child(&RUN_KIND, None);
    let input = read_input(&prepared.request.input, &reads)?;
    let split = split(&input.text).map_err(|error| {
        PrepareError::one(
            PrepareErrorKind::FrontMatter,
            Problem { file: input.name.clone(), place: error.place, detail: error.detail },
        )
    })?;
    let name = input.name.clone().unwrap_or_else(|| String::from(TEXT_INPUT_NAME));
    let mut content_offsets = ContentOffsets::new();
    content_offsets.insert(name.clone(), split.content, split.content_offset(), split.content_line);
    let source = FlmSource::new(split.content.to_string())
        .with_origin(FlmOrigin::new(name))
        .with_line_column_number_offsets(split.content_line as usize, 1);
    let lang = prepared.registry.lang();
    // The metadata of an included file is read with the fields of the registry, or with
    // the `metadata` feature's default ones where the registry has none: the title of a
    // heading input is then read in the form of the default field `title`.
    let fields = DeclaredFields::of(&prepared.registry).unwrap_or_else(DeclaredFields::defaults);
    let answerer = Arc::new(Inclusion::new(reads.clone(), fields, Arc::new(JsonSchemaChecker)));
    let options = ParseOptions { input_resolver: Some(Arc::clone(&answerer) as _), ..ParseOptions::default() };
    let state = match &prepared.request.root_state {
        Some(root_state) => root_state(lang).map_err(|error| {
            let detail = format!("Failed to obtain the root parsing state: {error}");
            PrepareError::one(PrepareErrorKind::Input, unplaced_problem(detail))
        })?,
        None => Arc::clone(lang.initial_state()),
    };
    let content = assemble_with_state(lang, Arc::new(source), prepared.layout, &options, state)
        .map_err(|error| PrepareError::one(PrepareErrorKind::Input, unplaced_problem(error.to_string())))?;
    let doc = Arc::new(make_doc(content, prepared.document_options.clone(), &prepared.registry));
    parse.finish();
    if progress.cancelled() {
        return Err(cancelled());
    }
    let running = run_row.start();
    let mut run = Run::new(doc, Arc::clone(&prepared.plan), Externals::none())
        .map_err(|error| PrepareError::one(PrepareErrorKind::Run, unplaced_problem(error.to_string())))?
        .with_progress(running.scope());
    let mut options = RunOptions::new();
    options.continue_with_errors = prepared.request.continue_with_errors;
    // The services of the registry read through this build's reading while it runs: the
    // library hands a service no context of the run, so the reading reaches a service only
    // through the handle it already holds, and builds take turns so that their lists of
    // files read stay apart. The sessions of the caches that the services open meanwhile
    // last the run, and are closed when it ends, whatever its outcome.
    let attached = prepared.service_files.attach(reads.clone());
    let attached_caches = prepared.service_caches.attach();
    let executed = run.execute(&options);
    drop(attached_caches);
    drop(attached);
    let outcome =
        executed.map_err(|error| PrepareError::one(PrepareErrorKind::Run, unplaced_problem(error.to_string())))?;
    if outcome == RunOutcome::Cancelled {
        return Err(PrepareError { diagnostics: run.diagnostics().iter().cloned().collect(), ..cancelled() });
    }
    running.finish();
    let mut diagnostics = prepared.diagnostics.clone();
    diagnostics.extend(run.diagnostics().iter().cloned());
    let mut files_read = prepared.files_read();
    files_read.extend(reads.list());
    content_offsets.extend(answerer.content_offsets());
    Ok(Built { run, diagnostics, files_read, content_offsets })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_format_the_workflow_does_not_provide_lists_the_formats_it_provides() {
        let none = unprovided_format("text", DEFAULT_PROFILE, &[]);
        assert!(none.contains("‘text’") && none.contains("‘html’"), "{none}");
        assert!(none.contains("none"), "{none}");
        let provided = [String::from("html"), String::from("latex-rendered")];
        let listed = unprovided_format("text", "pagepaper", &provided);
        assert!(listed.contains("‘text’") && listed.contains("‘pagepaper’"), "{listed}");
        assert!(listed.contains("‘html’, ‘latex-rendered’"), "{listed}");
    }

    /// The outputs `a` (made from `b`), `b` (made from `c`) and `c`, and `x` and `y`, each
    /// made from the other.
    struct Chained;

    impl flm_core::core::registry::FlmFeature for Chained {
        fn info(&self) -> flm_core::core::registry::FeatureInfo {
            flm_core::core::registry::FeatureInfo::new("chained", "outputs made from other outputs")
        }

        fn register(&self, b: &mut flm_core::core::registry::FeatureBuilder<'_>) -> Result<(), BuildError> {
            use flm_core::core::artifact::ArtifactSet;
            use flm_core::core::data::table::TableName;
            use flm_core::core::registry::OutputDef;
            const TABLES: [(&str, TableName<ArtifactSet>, &[&str]); 5] = [
                ("a", TableName::new("chained.a"), &["b"]),
                ("b", TableName::new("chained.b"), &["c"]),
                ("c", TableName::new("chained.c"), &[]),
                ("x", TableName::new("chained.x"), &["y"]),
                ("y", TableName::new("chained.y"), &["x"]),
            ];
            for (output, table, sources) in TABLES {
                b.table(table, "an output's files")?;
                let def = OutputDef::new(output, table.name(), table.name(), "text/plain", "txt");
                b.output(sources.iter().fold(def, |def, source| def.made_from(*source)))?;
            }
            Ok(())
        }
    }

    /// The outputs reached from the requested ones through `made_from`: each once, in the
    /// order first reached, breadth first, also through a cycle.
    #[test]
    fn the_outputs_made_from_are_reached_transitively_each_once() {
        let mut builder = RegistryBuilder::new();
        builder.use_package(flm_core::core::registry::PackageEntry::new("chained").feature(Arc::new(Chained)));
        let registry = builder.build(&RegistryInputs::new()).expect("the registry builds");
        let reached = |outputs: &[&str]| {
            let outputs: Vec<String> = outputs.iter().map(|output| output.to_string()).collect();
            with_sources(&registry, &outputs)
        };
        assert_eq!(reached(&["a"]), ["a", "b", "c"]);
        // An output both requested and reached, and an output requested twice, appear once.
        assert_eq!(reached(&["a", "c"]), ["a", "c", "b"]);
        assert_eq!(reached(&["c", "a", "a"]), ["c", "a", "b"]);
        assert_eq!(reached(&["x"]), ["x", "y"]);
        // An output no feature registers is kept, and reaches nothing.
        assert_eq!(reached(&["unknown", "b"]), ["unknown", "b", "c"]);
    }

    /// The preparation of `doc/paper.flm`, which uses `outer`, which uses `inner`, both
    /// extensions written as folders in `defs`; `inner` holds `data/note.txt`.
    fn prepared_with_two_extensions() -> Prepared {
        let files = crate::files::MemoryFiles::new()
            .with("doc/paper.flm", "---\nflm:\n  use: [outer]\n---\nHello.\n")
            .with("defs/outer/flmextension.yaml", "flm:\n  use: [inner]\n")
            .with("defs/inner/flmextension.yaml", "extension: {description: Inner.}\n")
            .with("defs/inner/data/note.txt", "A note.");
        let mut request = Request::new(Input::File(String::from("doc/paper.flm")));
        request.default_math = MathChoice::processor("passthrough");
        request.profile = Some(String::from("text"));
        request.extension_folders = vec![ExtensionFolder { path: String::from("defs"), required: false }];
        prepare(request, Arc::new(files), &[], &Scope::none()).expect("prepared")
    }

    /// The qualified path `text`.
    fn qualified(text: &str) -> flm_ext::paths::QualifiedPath {
        match flm_ext::paths::WrittenPath::parse(text) {
            Ok(flm_ext::paths::WrittenPath::Qualified(path)) => path,
            other => panic!("{text}: {other:?}"),
        }
    }

    #[test]
    fn a_path_of_an_extension_a_package_uses_is_read_among_the_files_the_build_read() {
        let prepared = prepared_with_two_extensions();
        let reads = BuildFiles::new(Arc::clone(&prepared.files));
        let attached = prepared.service_files.attach(reads.clone());
        let read = prepared.roots.read(&qualified("ext+inner:data/note.txt"));
        drop(attached);
        let expected = crate::roots::RootsFile { bytes: b"A note.".to_vec(), media_type: None, warning: None };
        assert_eq!(read, Ok(Some(expected)));
        let found = reads.list().into_iter().any(|read| read.path == "defs/inner/data/note.txt" && read.found);
        assert!(found, "{:?}", reads.list());
    }

    #[test]
    fn a_use_name_no_entry_writes_and_a_path_above_an_extension_s_folder_are_refused() {
        let prepared = prepared_with_two_extensions();
        let unknown = prepared.roots.read(&qualified("ext+other:data/note.txt")).unwrap_err();
        let expected = flm_ext::paths::PathError {
            path: String::from("ext+other:data/note.txt"),
            kind: flm_ext::paths::PathErrorKind::UnknownExtension(String::from("other")),
        };
        assert_eq!(unknown.kind, crate::roots::RootsErrorKind::Path(expected));
        let above = flm_ext::paths::WrittenPath::parse("ext+inner:../outer/flmextension.yaml").unwrap_err();
        assert_eq!(above.kind, flm_ext::paths::PathErrorKind::Above(String::from("ext+inner")));
    }

    #[cfg(feature = "host-programs")]
    #[test]
    fn the_service_programs_is_offered_only_when_the_embedding_program_asks() {
        let service = ServiceFiles::new(Arc::new(crate::files::MemoryFiles::new()));
        let caches = ServiceCaches::default();
        let roots = Roots::new(Default::default(), Arc::new(flm_ext::MemoryFiles::new()), service, String::new());
        let mut request = Request::new(Input::Text(String::new()));
        let offered = |request: &Request| {
            let mut names: Vec<String> =
                host_services(request, &caches, &roots).iter().map(|service| service.name().to_string()).collect();
            names.sort();
            names
        };
        assert!(!request.offer_programs);
        assert_eq!(offered(&request), ["cache", "files"]);
        request.offer_programs = true;
        assert_eq!(offered(&request), ["cache", "files", "programs"]);
    }
}
