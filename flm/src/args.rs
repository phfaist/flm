//! This module defines the command line of the `flm` program for the parser `clap`, and
//! converts the arguments of the commands that build a document into a [`Request`] of the
//! host library.
//!
//! The documentation comments of the argument fields, of the variants of [`Command`] and of
//! [`Layout`] are also the help texts that `flm --help` and `flm COMMAND --help` print.
//! They are therefore written for the user of the program, and contain no rustdoc links.
//! When such a comment has several paragraphs, `-h` prints only the first one. The
//! documentation comments of the structures are not printed. [`Cli::command`] adds the list
//! of the compose templates of the package `std` to the help of the option `-t`
//! ([`template_help`]). The guide chapter "The flm command-line tool", in the documentation
//! of `flm_core`, explains the same options with examples.
//!
//! [`BuildArgs::request`] makes the [`Request`] from the arguments and from the environment
//! of the process: the search path of extensions ([`search_path`]), the ImageMagick program
//! ([`MAGICK_VARIABLE`]), network access for fetching cited works and downloading files, and
//! the program's cache ([`crate::cache`]). The arguments of `flm dump` are not defined here:
//! [`crate::dump`] parses them.
//!
//! A path given on the command line or in an environment variable is converted by
//! [`flm_path`] into the form used by the host library, with `/` as the separator on every
//! system. A path that is not valid Unicode is reported as an error.

use std::ffi::OsString;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use clap::{ArgAction, Args, Parser, Subcommand, ValueEnum};
use flm_core::model::doc::FragmentLayout;
use flm_core::progress::{LogLevel, LogRecord, LogSink};
use flm_host::bundled::Bundled;
use flm_host::cache::CacheHost;
use flm_host::citations::{CitationsHost, GithubAccess, network_fetcher};
use flm_host::download::{Downloads, network_downloader};
use flm_host::extensions::ExtensionFolder;
use flm_host::files::BuildFiles;
use flm_host::files::system::{from_system, home_folder};
use flm_host::seed::{MathChoice, read_initial_use, read_math};
use flm_host::session::{GivenList, GivenMath, Input, Request};
use flm_host::settings::CommandLineSetting;
use flm_host::yaml;

/// The command line of the `flm` program, parsed with `clap`: one of the commands of
/// [`Command`] with its arguments, and the option `--json-messages`, which every command
/// accepts. A command line whose first
/// argument is not a command name is the short form `flm INPUT`, which [`run`](crate::run)
/// parses apart (see [Commands](crate#commands)); the help of this type states its rules.
/// The command `flm dump` is not
/// part of this type: [`run`](crate::run) passes the arguments that follow `dump` to the
/// parser of [`crate::dump`].
#[derive(Debug, Parser)]
#[command(
    name = "flm",
    version,
    about = "Preview, render and check documents written in FLM, a LaTeX-like markup language.",
    after_help = SHORT_FORM_HELP,
    disable_version_flag = true,
    arg_required_else_help = true
)]
pub struct Cli {
    /// Print the program's name and version, then exit.
    #[arg(long = "version", action = ArgAction::Version)]
    pub version: (),
    /// Print the messages on standard error as JSON objects, one per line, in place of text.
    ///
    /// The first object is a header. It is followed by one object for each problem, for
    /// each count of problems and for each log line, and, every half second while a build
    /// runs, for the progress of the build. This option can be given before or after the
    /// command name.
    #[arg(long = "json-messages", global = true)]
    pub json_messages: bool,
    /// The command to run, with its arguments.
    #[command(subcommand)]
    pub command: Command,
}

impl Cli {
    /// Returns the `clap` command that parses the command line of `flm`.
    ///
    /// This is the command derived from [`Cli`], with one addition: the long help of the
    /// option `-t` of `flm watch`, `flm render` and `flm check` lists the compose templates
    /// of the package `std`.
    pub fn command() -> clap::Command {
        let listing = template_help();
        let mut command = <Cli as clap::CommandFactory>::command();
        for name in ["watch", "render", "check"] {
            command = command.mut_subcommand(name, |subcommand| {
                subcommand.mut_arg("template", |arg| {
                    let help = arg.get_help().map(ToString::to_string).unwrap_or_default();
                    arg.long_help(format!("{help}\n\n{listing}"))
                })
            });
        }
        command
    }

    /// Parses the command line `line` with the command of [`Cli::command`]. The first item of
    /// `line` is the program name.
    ///
    /// # Errors
    ///
    /// Returns the `clap` error for an invalid command line. `clap` also returns an error for
    /// `--help` and `--version`; printing this error prints the help or the version.
    pub fn parse_line<I, T>(line: I) -> Result<Cli, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
    {
        let matches = Cli::command().try_get_matches_from(line)?;
        <Cli as clap::FromArgMatches>::from_arg_matches(&matches)
    }
}

/// The help of the short form `flm INPUT`, which `flm --help` prints after the commands, and
/// which states its three rules.
const SHORT_FORM_HELP: &str = "Short form: flm [--json-messages] INPUT [-p PROFILE] [-O FEATURE.KEY=VALUE]... [-o OUTPUT]\n  \
     1. With -o, render the document, as `flm render INPUT -o OUTPUT` does.\n  \
     2. Without -o, open the document as the key `open_in` of ~/.flm/settings.json asks: \
     with \"app\", in the desktop app, as `flm app INPUT` does; with \"watch\", in the live \
     preview, as `flm watch INPUT` does; without the key, in the desktop app when it can be \
     used, else in the live preview, with a warning that says why.\n  \
     3. No other option is accepted: use `flm watch` or `flm render`.";

/// Returns the text that lists the compose templates of the package `std` in the long help of
/// the option `-t`.
///
/// These are the program's own compose templates
/// ([`std_templates`](flm_host::compose_minijinja::templates::std_templates)) and
/// those of the library's feature `compose`
/// ([`none_templates`](flm_core::stdlib::features::compose::none_templates)). They are
/// grouped by output, and the outputs and the names of each output are in name order. The
/// compose template that the program's defaults give an output
/// ([`default_templates`](flm_host::stdpkg::default_templates)) is marked with `(default)`.
pub(crate) fn template_help() -> String {
    use flm_core::stdlib::features::compose::none_templates;
    use flm_host::compose_minijinja::templates::std_templates;
    use flm_host::stdpkg::{PACKAGE, default_templates};
    let mut templates = std_templates(PACKAGE).unwrap_or_default();
    templates.extend(none_templates(PACKAGE));
    templates.sort_by(|a, b| (&a.output, &a.name).cmp(&(&b.output, &b.name)));
    let defaults = default_templates();
    // Each output with the names of its compose templates, in the order of their first one.
    let mut outputs: Vec<(String, Vec<String>)> = Vec::new();
    for template in templates {
        let default = template.name == defaults.for_output(&template.output);
        let name = if default { format!("{} (default)", template.name) } else { template.name };
        match outputs.iter_mut().find(|(output, _)| *output == template.output) {
            Some((_, names)) => names.push(name),
            None => outputs.push((template.output, vec![name])),
        }
    }
    let mut text = String::from("The compose templates of `std`, by output:");
    for (output, names) in outputs {
        text.push_str(&format!("\n  {output}: {}", names.join(", ")));
    }
    text
}

/// A command of the `flm` program, with its arguments. The documentation comment of each
/// variant is the description of the command that `flm --help` prints.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Preview a document in the web browser, and rebuild the preview whenever one of the
    /// files of the document changes; with
    /// `--no-server`, rebuild the document after each change without serving a preview;
    /// with `-o OUTPUT`, also write the files of each build at OUTPUT, as `flm render -o`
    /// writes them; with `--final`, build final files, as `flm render` builds them.
    #[command(after_help = "Environment variables:\n  \
                            BROWSER: the program that opens the preview, in place of the \
                            default browser\n  \
                            FLMPATH: folders in which extensions are looked for, separated as \
                            in PATH\n  \
                            MAGICK, FLM_CACHE_DIR, XDG_CACHE_HOME: as for `flm render`")]
    Watch(WatchArgs),
    /// Render a document and write its outputs to standard output, a file or a folder.
    #[command(after_help = "Environment variables:\n  \
                            FLMPATH: folders in which extensions are looked for, separated as \
                            in PATH\n  \
                            MAGICK: the ImageMagick program that converts images (default: \
                            magick); flm converts raster images into PNG, and SVG drawings into \
                            PDF or PNG, without ImageMagick\n  \
                            FLM_CACHE_DIR: the cache folder, when `--cache-dir` is not given\n  \
                            XDG_CACHE_HOME: when it contains an absolute path, the cache folder \
                            is its subfolder `flm`, unless `--cache-dir` or FLM_CACHE_DIR is \
                            given")]
    Render(RenderArgs),
    /// Check a document and report its problems, without writing any output.
    Check(BuildArgs),
    /// Open documents in the desktop app of FLM, and end once the app is started; with no
    /// document, open the app.
    #[command(after_help = "Environment variables:\n  \
                            FLM_APP: the program of the desktop app, in place of the app \
                            installed on this system")]
    App(AppArgs),
    /// Run a language server, which provides a text editor or an AI agent with the problems,
    /// the documentation and the completions of the FLM documents that are open; the editor
    /// starts this command, and communicates with it over standard input and output with the
    /// Language Server Protocol.
    #[cfg(feature = "lsp")]
    #[command(after_help = "Environment variables:\n  \
                            FLMPATH, MAGICK, FLM_CACHE_DIR, XDG_CACHE_HOME: as for `flm render`")]
    Lsp(crate::lsp::LspArgs),
    /// Print the JSON Schema of a settings file, with which a text editor can check the file.
    Schema(crate::schema::SchemaArgs),
    /// Print pages that describe the environment in which a document is processed: the
    /// packages, the features and their commands, the settings, the workflows, and the
    /// program itself.
    #[command(after_help = "On a terminal, the pages are formatted with colors, bold headings, \
                            framed tables and hyperlinks. Written to a file or a pipe, they are \
                            plain text.\n\n\
                            Environment variables:\n  \
                            FLMPATH: folders in which extensions are looked for, separated as \
                            in PATH\n  \
                            COLUMNS: the width of the pages on a terminal, in columns \
                            (default: the width of the terminal)\n  \
                            NO_COLOR: when set to a non-empty value, the pages are formatted \
                            for a terminal without colors")]
    Info(InfoArgs),
    /// List or remove the data in the cache, in which `flm render`, `flm check`, `flm
    /// watch` and `flm lsp` store the results of expensive work from one run to the next.
    #[command(after_help = "Environment variables:\n  \
                            FLM_CACHE_DIR, XDG_CACHE_HOME: as for `flm render`")]
    Cache(crate::cache_command::CacheArgs),
}

/// The values of the option `--layout`, which selects how the top level of the document's
/// content is read: as paragraphs and blocks, or as inline content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Layout {
    /// Paragraphs and blocks.
    Blocks,
    /// Inline content, without paragraphs.
    Inline,
    /// Paragraphs and blocks if the content contains a paragraph break or a block, else
    /// inline content.
    Auto,
}

/// The arguments that the commands `flm watch`, `flm render` and `flm check` accept: the
/// document, and the options that control how it is built. `flm lsp` accepts those that describe
/// the machine, and builds each document with them
/// ([`LspArgs::build_args`](crate::LspArgs::build_args)). [`BuildArgs::request`] converts these
/// arguments into a request to the host library.
///
/// A program of your own makes a value without the command-line parser from the default
/// value, which has no document and no option: for instance, `BuildArgs { input:
/// Some(path), ..Default::default() }` for the document `path`, built as `flm watch PATH`
/// builds it ([`crate::preview`]).
#[derive(Debug, Clone, Default, Args)]
pub struct BuildArgs {
    /// The document's file, or `-` to read the document from standard input (`render` and
    /// `check` only).
    #[arg(value_name = "INPUT", conflicts_with = "content")]
    pub input: Option<PathBuf>,
    /// The document's text, given on the command line in place of a file (`render` and
    /// `check` only).
    #[arg(short = 'c', long = "content", value_name = "TEXT")]
    pub content: Option<String>,
    /// The profile to build with, which determines the kind of output: `html`, `text`,
    /// `latex-rendered`, `latex-recomposed`, `bibtex`, `csl-json`, `pdf-latex`, `tty` (text
    /// for a terminal), `check` (no output), or a profile provided by an extension.
    ///
    /// The profile PROFILE runs the workflow PROFILE. If an extension named
    /// `profile-PROFILE` is found on the search path or bundled with the program, this
    /// extension is used after the document's packages, and can define the workflow. Every
    /// format that the workflow provides is produced, unless `-f` selects one of them.
    /// Default: for `flm render` and `flm watch`, `default_profile` in the front matter,
    /// else `html`; for `flm check`, `check`.
    #[arg(short = 'p', long = "profile", value_name = "PROFILE")]
    pub profile: Option<String>,
    /// Produce only the format FORMAT, one of the formats that the workflow of the profile
    /// provides.
    ///
    /// The workflows `html`, `text`, `latex-rendered`, `latex-recomposed`, `bibtex` and
    /// `csl-json` each provide one format, of the same name. A workflow defined in an
    /// extension can provide several formats. `-f` does not select the profile: select the
    /// kind of output with `-p`. Default: every format that the workflow provides.
    #[arg(short = 'f', long = "format", value_name = "FORMAT")]
    pub format: Option<String>,
    /// Use the package PACKAGE in addition to the packages listed under `use` in the front
    /// matter, as if PACKAGE were written at the end of that list. Can be repeated.
    ///
    /// PACKAGE is a package compiled into the program, or an extension found on the search
    /// path or bundled with the program. For instance, `--use syntax-highlight` highlights
    /// the code listings. The packages are used in the order given.
    #[arg(long = "use", value_name = "PACKAGE")]
    pub uses: Vec<String>,
    /// Replace the initial list of packages, which are used before the packages listed
    /// under `use` in the front matter.
    ///
    /// PACKAGES is one package name, or a list of package names in YAML's one-line form, as
    /// in `--initial-use '[std, myext]'`. This option takes precedence over `initial_use`
    /// in the front matter. It is rarely needed: to add a package, use `--use`. Default:
    /// `initial_use` in the front matter, else `std`.
    #[arg(long = "initial-use", value_name = "PACKAGES")]
    pub initial_use: Option<String>,
    /// The math processor, which is the package that processes the document's mathematics:
    /// a processor name, or `false` for no processor.
    ///
    /// The processor NAME is the package `math-NAME`: for instance, `--math passthrough`
    /// uses the package `math-passthrough`. This option takes precedence over `math` in the
    /// front matter. Default: `math` in the front matter, else `mathjax` (`passthrough` in a
    /// program built without JavaScript extensions or without the bundled extensions). This
    /// default may change in later versions of `flm`.
    #[arg(long = "math", value_name = "PROCESSOR")]
    pub math: Option<String>,
    /// The compose template, which assembles the main file of the output: a template of the
    /// package `std`, or a template provided by an extension that the document uses. `-t
    /// TEMPLATE` is the same as `-O compose.template=TEMPLATE` given before every other
    /// `-O`. Default: the setting `compose.template` of the document, else the
    /// template that `flm render --help` marks with `(default)` for the output.
    #[arg(short = 't', long = "template", value_name = "TEMPLATE")]
    pub template: Option<String>,
    /// Set the setting KEY of the feature FEATURE to VALUE, written in YAML's one-line form.
    /// Can be repeated.
    ///
    /// For instance, `-O text.width=60` sets the key `width` of the feature `text`. The form
    /// `FEATURE.KEY.NAME=VALUE` sets the entry NAME of a collection of named entries, as in
    /// `-O floats.types.table=false`. A setting given with `-O` takes precedence over the
    /// same setting in the front matter, in an extension or in a workflow.
    #[arg(short = 'O', long = "option", value_name = "FEATURE.KEY=VALUE")]
    pub options: Vec<String>,
    /// How the top level of the document's content is read. Default: `layout` in the front
    /// matter, else `auto`.
    #[arg(long = "layout", value_enum, conflicts_with = "blocks")]
    pub layout: Option<Layout>,
    /// Read the document's content as paragraphs and blocks (the same as `--layout blocks`).
    #[arg(short = 'B', long = "blocks")]
    pub blocks: bool,
    /// A folder in which extensions are looked for, before the folders listed in `FLMPATH`
    /// and the folder `~/.flm/extensions`. Can be repeated.
    ///
    /// The extension NAME is the file `NAME.yaml` or `NAME/flmextension.yaml` in one of
    /// these folders. Each folder given must exist. Default: the folder `_flmextensions` in
    /// the folder of the document.
    #[arg(long = "extensions-dir", value_name = "DIR")]
    pub extensions_dirs: Vec<PathBuf>,
    /// Print on standard error what the program does: the files it reads, the profile, the
    /// packages and the workflow it uses, and the files it writes.
    ///
    /// Also print the network requests sent to fetch the details of cited works, and the
    /// informational log lines of extensions. The warnings and errors of extensions are
    /// printed without `-v`.
    #[arg(short = 'v', long = "verbose")]
    pub verbose: bool,
    /// The cache folder, in which the program stores the results of expensive work from one
    /// run to the next.
    ///
    /// Default: the folder given by the environment variable `FLM_CACHE_DIR`; else the
    /// subfolder `flm` of the folder given by `XDG_CACHE_HOME`, if this variable contains an
    /// absolute path; else the cache folder of the system: `~/.cache/flm` on Linux and other
    /// Unix systems, `~/Library/Caches/flm` on macOS, and `flm\cache` in the local
    /// application data folder on Windows.
    #[arg(long = "cache-dir", value_name = "DIR", conflicts_with = "no_cache")]
    pub cache_dir: Option<PathBuf>,
    /// Do not use a cache on disk: the results are kept in memory until the program ends.
    #[arg(long = "no-cache")]
    pub no_cache: bool,
    /// The size limit of the cache: a number of bytes, or a number followed by `K`, `M` or
    /// `G` for KiB, MiB or GiB, as in `--cache-max-size 500M`.
    ///
    /// Default: 2% of the size of the drive that contains the cache, at least 256 MiB and
    /// at most 2 GiB.
    #[arg(long = "cache-max-size", value_name = "SIZE", value_parser = crate::cache::parse_size, conflicts_with = "no_cache")]
    pub cache_max_size: Option<NonZeroU64>,
}

/// The arguments of `flm render`: the arguments shared with `flm watch` and `flm check`
/// ([`BuildArgs`]), and the options that control where and how the output is written.
///
/// The default value has the build arguments' default value and none of the options, as `flm
/// render INPUT` with no option has once its input is set.
#[derive(Debug, Clone, Default, Args)]
pub struct RenderArgs {
    /// The arguments shared with `flm watch` and `flm check`.
    #[command(flatten)]
    pub build: BuildArgs,
    /// Where to write the output: a file, a folder, or `-` for standard output (the
    /// default).
    ///
    /// By default, every file written is named after the file given: for instance, for a
    /// workflow with the outputs `html` and `text`, `-o paper.html` writes `paper.html` and
    /// `paper.txt`. A folder is a path that ends with `/`, or an existing folder; the files
    /// written in it are named `index.html`, `index.txt`, and so on. The setting
    /// `write.output_names` gives the main file of an output a name of its own, as in
    /// `-O write.output_names.text=notes.txt`. Standard output can receive only one file.
    #[arg(short = 'o', long = "output", value_name = "OUTPUT")]
    pub output: Option<PathBuf>,
    /// Print the output on standard output without a final newline (by default, the output
    /// printed there ends with exactly one newline).
    #[arg(short = 'n', long = "no-newline")]
    pub no_newline: bool,
    /// Write each element's place in the document's source into the HTML pages, as
    /// attributes. The same as `-O html.source_spans=true` given before every other `-O`.
    /// Default: the setting `html.source_spans` of the document, else no places.
    #[arg(long = "source-spans", overrides_with = "no_source_spans")]
    pub source_spans: bool,
    /// Write no place in the document's source into the HTML pages. The same as `-O
    /// html.source_spans=false` given before every other `-O`.
    ///
    /// Of `--source-spans` and `--no-source-spans`, the one written last counts.
    #[arg(long = "no-source-spans", overrides_with = "source_spans")]
    pub no_source_spans: bool,
    /// Write the output even when the document has errors; the command still exits with
    /// status 1.
    #[arg(long = "continue-with-errors", overrides_with = "no_continue_with_errors")]
    pub continue_with_errors: bool,
    /// Write no output when the document has errors (the default).
    ///
    /// Of `--continue-with-errors` and `--no-continue-with-errors`, the one written last
    /// counts.
    #[arg(long = "no-continue-with-errors", overrides_with = "continue_with_errors")]
    pub no_continue_with_errors: bool,
    /// Once the output is written, open its main file with the system's default application
    /// for this type of file. Requires `-o`.
    ///
    /// When the workflow produces several outputs, the main file of its first output is
    /// opened.
    #[arg(short = 'V', long = "view")]
    pub view: bool,
}

impl RenderArgs {
    /// Returns the command-line setting of `--source-spans` (`html.source_spans=true`) or
    /// of `--no-source-spans` (`html.source_spans=false`), whichever was written last, with
    /// the option as its label; `None` when neither was given.
    pub(crate) fn source_spans_setting(&self) -> Option<CommandLineSetting> {
        let on = match (self.source_spans, self.no_source_spans) {
            (true, _) => true,
            (_, true) => false,
            (false, false) => return None,
        };
        let option = if on { "--source-spans" } else { "--no-source-spans" };
        Some(CommandLineSetting::new(format!("html.source_spans={on}"), String::from(option)))
    }
}

/// The arguments of `flm watch`: the arguments shared with `flm render` and `flm check`
/// ([`BuildArgs`]), the options of the live preview, and the options that choose what each
/// build writes (`-o`), whether a preview server runs (`--no-server`) and whether the builds
/// give final files (`--final`). The document must be a file.
///
/// The default value has the build arguments' default value and none of the options, as `flm
/// watch INPUT` with no option has once its input is set.
#[derive(Debug, Clone, Default, Args)]
pub struct WatchArgs {
    /// The arguments shared with `flm render` and `flm check`.
    #[command(flatten)]
    pub build: BuildArgs,
    /// Serve no preview: build the document whenever one of its files changes, and print
    /// the outcome of each build, until Ctrl+C.
    ///
    /// The pages then hold neither the page script of the preview nor its stylesheet, and
    /// the viewer settings are not read. The options `--port`, `--editor`,
    /// `--editor-command` and `--no-browser` have no effect.
    #[arg(long = "no-server")]
    pub no_server: bool,
    /// Build final files, as `flm render` builds them, rather than preview files: serve no
    /// preview (as `--no-server`), write no place in the document's source into the pages
    /// unless the document's own settings ask for it (`html.source_spans`), and stop each
    /// build at the document's errors.
    ///
    /// `--source-spans` and `--continue-with-errors` take effect with `--final`. With `-o
    /// OUTPUT`, the files written are those that `flm render -o OUTPUT` writes with the same
    /// other options; without `-o`, each build is reported and nothing is written. The
    /// options `--port`, `--editor`, `--editor-command` and `--no-browser` have no effect.
    #[arg(long = "final")]
    pub final_files: bool,
    /// The port on which the preview is served on this machine; `0` lets the system choose a
    /// free port. Default: 18910, or else the first free port among the 64 ports that
    /// follow it.
    #[arg(long = "port", value_name = "PORT")]
    pub port: Option<u16>,
    /// The editor in which the preview opens a place of the document's source: `code`,
    /// `cursor`, `codium`, `zed`, `emacsclient`, `subl`, `gvim`, `mvim`, `vim`, `nvim`, or
    /// `custom` for the editor command of `--editor-command` or of the viewer settings.
    ///
    /// This option takes precedence over the editor of the viewer settings
    /// (`~/.flm/settings.json`) during this run, until another editor is chosen on the page of
    /// the preview. Default, and when the editor NAME is not available: the editor of the
    /// viewer settings; else the editor command; else the first of the editors above that is
    /// found in the folders of `PATH` or, on macOS, installed as an application in
    /// `/Applications` or `~/Applications`.
    #[arg(long = "editor", value_name = "NAME")]
    pub editor: Option<String>,
    /// The command that opens a place of the document's source in an editor of your own, as
    /// in `--editor-command "myeditor --goto {file}:{line}"`.
    ///
    /// This option takes precedence over `editor_command` in the viewer settings during
    /// this run. The command is split into words at spaces; a part between quotation marks
    /// keeps its spaces. The first word is the program, which is run without a shell. In
    /// each word, `{file}`, `{line}` and `{column}` are replaced by the place to open. If no
    /// word contains `{file}`, the file is added as the last word.
    #[arg(long = "editor-command", value_name = "COMMAND")]
    pub editor_command: Option<String>,
    /// Do not open the preview in the browser; its address is still printed.
    #[arg(long = "no-browser")]
    pub no_browser: bool,
    /// Write each element's place in the document's source into the pages, so that the
    /// preview leads from an element of the page to its source (the default, except under
    /// `--final`). The same as `-O html.source_spans=true` given before every other `-O`.
    #[arg(long = "source-spans", overrides_with = "no_source_spans")]
    pub source_spans: bool,
    /// Write no place in the document's source into the pages. The same as `-O
    /// html.source_spans=false` given before every other `-O`.
    ///
    /// Of `--source-spans` and `--no-source-spans`, the one written last counts.
    #[arg(long = "no-source-spans", overrides_with = "source_spans")]
    pub no_source_spans: bool,
    /// Show the output of each build even when the document has errors, with marks where
    /// something could not be rendered (the default, except under `--final`).
    #[arg(long = "continue-with-errors", overrides_with = "no_continue_with_errors")]
    pub continue_with_errors: bool,
    /// Stop each build at the document's errors, as `flm render` does: a build of a
    /// document with errors gives no output, the preview keeps showing the last output,
    /// and its page lists the problems.
    ///
    /// Of `--continue-with-errors` and `--no-continue-with-errors`, the one written last
    /// counts.
    #[arg(long = "no-continue-with-errors", overrides_with = "continue_with_errors")]
    pub no_continue_with_errors: bool,
    /// Write the files of each build at OUTPUT, a file or a folder, named as `flm render -o
    /// OUTPUT` names them; by default, nothing is written.
    ///
    /// The files are written once a build has ended; a build that stops at the document's
    /// errors (`--no-continue-with-errors`, `--final`) writes nothing. A file that the
    /// build reads is not written over: the build's files are then not written, and an
    /// error says so. With a server, the preview serves the same files. After a change of
    /// the build type on the preview's page, the builds that follow are written at the same
    /// place: after `-o paper.html`, a PDF build type writes `paper.pdf`. Standard output
    /// (`-o -`) may not be used.
    #[arg(short = 'o', long = "output", value_name = "OUTPUT")]
    pub output: Option<PathBuf>,
    /// An option that is hidden from the help, and accepted only so that `flm watch -V`
    /// reports an error that points to `flm render -V`. The preview opens the browser
    /// itself.
    #[arg(short = 'V', long = "view", hide = true)]
    pub view: bool,
}

impl WatchArgs {
    /// Whether a preview server runs: unless `--no-server` or `--final` is given.
    pub(crate) fn served(&self) -> bool {
        !self.no_server && !self.final_files
    }

    /// Whether each build continues through the document's errors: as `--continue-with-errors`
    /// or `--no-continue-with-errors` says, whichever was written last; when neither was
    /// given, unless `--final` is given.
    pub(crate) fn continues_with_errors(&self) -> bool {
        match (self.continue_with_errors, self.no_continue_with_errors) {
            (true, _) => true,
            (_, true) => false,
            (false, false) => !self.final_files,
        }
    }

    /// Whether the pages carry each element's place in the document's source: `Some(true)`
    /// or `Some(false)` as `--source-spans` or `--no-source-spans` says, whichever was
    /// written last; when neither was given, `Some(true)`, or, under `--final`, `None`, no
    /// setting at all, as for `flm render`, so that the files are those of `flm render`.
    pub(crate) fn source_spans_choice(&self) -> Option<bool> {
        match (self.source_spans, self.no_source_spans) {
            (true, _) => Some(true),
            (_, true) => Some(false),
            (false, false) => (!self.final_files).then_some(true),
        }
    }
}

/// The options `-p` and `-O` with which a document is opened in the desktop app: the
/// options of `flm app` ([`AppArgs`]), of the short form `flm INPUT`, and of the command
/// line of the app itself, which this one type defines for all three.
///
/// [`DocumentOptions::parse_line`] parses a command line of the app;
/// [`DocumentOptions::to_args`] writes the options back as command-line arguments, which
/// `flm` gives the app. It is a type apart from [`BuildArgs`] because it holds the options
/// that a document carries to the app, a narrower set than the options of a build;
/// [`DocumentOptions::build_args`] gives the build arguments.
#[derive(Debug, Clone, Default, PartialEq, Eq, Args)]
pub struct DocumentOptions {
    /// The profile to build with, which determines the kind of output: `html`, `text`,
    /// `latex-rendered`, `latex-recomposed`, `bibtex`, `csl-json`, `pdf-latex`, `tty` (text
    /// for a terminal), `check` (no output), or a profile provided by an extension.
    ///
    /// The profile PROFILE runs the workflow PROFILE. If an extension named
    /// `profile-PROFILE` is found on the search path or bundled with the program, this
    /// extension is used after the document's packages, and can define the workflow.
    /// Default: `default_profile` in the front matter, else `html`.
    #[arg(short = 'p', long = "profile", value_name = "PROFILE")]
    pub profile: Option<String>,
    /// Set the setting KEY of the feature FEATURE to VALUE, written in YAML's one-line form.
    /// Can be repeated.
    ///
    /// For instance, `-O text.width=60` sets the key `width` of the feature `text`. The form
    /// `FEATURE.KEY.NAME=VALUE` sets the entry NAME of a collection of named entries, as in
    /// `-O floats.types.table=false`. A setting given with `-O` takes precedence over the
    /// same setting in the front matter, in an extension or in a workflow.
    #[arg(short = 'O', long = "option", value_name = "FEATURE.KEY=VALUE")]
    pub options: Vec<String>,
}

impl DocumentOptions {
    /// Returns the build arguments of the document `input` opened with these options: the
    /// profile and the settings given, and every other build argument at its default.
    /// [`BuildArgs::request`] then reads the profile and the settings as it does for `flm
    /// render`.
    pub fn build_args(&self, input: PathBuf) -> BuildArgs {
        let DocumentOptions { profile, options } = self;
        BuildArgs { input: Some(input), profile: profile.clone(), options: options.clone(), ..Default::default() }
    }

    /// Parses `line`, a command line of the desktop app: `PROGRAM [-p PROFILE] [-O
    /// FEATURE.KEY=VALUE]… [DOCUMENT…]`, whose first item is the program's name. Returns the
    /// options and the documents, in the order given.
    ///
    /// # Errors
    ///
    /// Returns the `clap` error for an invalid command line. `clap` also returns an error for
    /// `--help`; printing this error prints the help.
    pub fn parse_line<I, T>(line: I) -> Result<(DocumentOptions, Vec<PathBuf>), clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString> + Clone,
    {
        let command = AppArgs::augment_args(clap::Command::new("flm-app"));
        let matches = command.try_get_matches_from(line)?;
        let AppArgs { options, inputs } = <AppArgs as clap::FromArgMatches>::from_arg_matches(&matches)?;
        Ok((options, inputs))
    }

    /// Returns the options as command-line arguments, `--profile=PROFILE` and then each
    /// `--option=FEATURE.KEY=VALUE` in order, which [`DocumentOptions::parse_line`] parses
    /// back into the same options. The form with `=` keeps a value that begins with `-` a
    /// value.
    pub fn to_args(&self) -> Vec<String> {
        let profile = self.profile.iter().map(|profile| format!("--profile={profile}"));
        profile.chain(self.options.iter().map(|setting| format!("--option={setting}"))).collect()
    }
}

/// The arguments of `flm app`: the documents to open in the desktop app, and the options
/// with which they are opened ([`DocumentOptions`]).
#[derive(Debug, Clone, Args)]
pub struct AppArgs {
    /// The options with which the documents are opened.
    #[command(flatten)]
    pub options: DocumentOptions,
    /// The documents' files. With no document, the app opens its welcome window.
    #[arg(value_name = "INPUT")]
    pub inputs: Vec<PathBuf>,
}

/// The arguments of the short form `flm [--json-messages] INPUT [-p PROFILE] [-O
/// FEATURE.KEY=VALUE]… [-o OUTPUT]`, which [`run`](crate::run) parses apart from [`Cli`],
/// with a command of its own: a command line whose first argument is not a command name.
/// The short form accepts these options alone (`crate::short_form` refuses the others).
#[derive(Debug, Parser)]
#[command(
    name = "flm",
    about = "Open a document as the key `open_in` of ~/.flm/settings.json asks, or render it \
             with -o.",
    after_help = SHORT_FORM_HELP
)]
pub(crate) struct ShortArgs {
    /// Print the messages on standard error as JSON objects, one per line, in place of text.
    #[arg(long = "json-messages")]
    pub(crate) json_messages: bool,
    /// The document's file; with `-o`, also `-` to read the document from standard input.
    #[arg(value_name = "INPUT")]
    pub(crate) input: PathBuf,
    /// The options with which the document is opened or rendered.
    #[command(flatten)]
    pub(crate) options: DocumentOptions,
    /// Render the document and write its outputs at OUTPUT, a file, a folder or `-` for
    /// standard output, as `flm render INPUT -o OUTPUT` does.
    #[arg(short = 'o', long = "output", value_name = "OUTPUT")]
    pub(crate) output: Option<PathBuf>,
}

/// The arguments of `flm info`. They select the pages to print, the format of the pages
/// (text, JSON, or an FLM document), and the environment that the pages describe. This
/// environment is that of the document given with `-d`, or else that of an empty document,
/// modified by the options that `flm render` also accepts ([`InfoArgs::build_args`]).
#[derive(Debug, Clone, Args)]
pub struct InfoArgs {
    /// The pages to print, each given by its path or by a name.
    ///
    /// A path is, for instance, `features/headings`, `features/headings/macros/section` or
    /// `settings/text`. A name is a command, as in `\section` or `section`, or the name of a
    /// package, a feature, a settings key, a workflow or another item defined in the
    /// environment, such as the stage `flm.refs.resolve`. When a name matches several
    /// pages, all of them are printed. Default: `/`, the overview of the environment, which
    /// lists the other sections.
    #[arg(value_name = "PATH")]
    pub paths: Vec<String>,
    /// Print the pages as JSON: an object with a header (`meta`) and the list of the pages
    /// (`pages`), each with its path, kind, title, summary, content and the pages directly
    /// below it.
    #[arg(long = "json")]
    pub json: bool,
    /// Also print, in full, every page below each page given.
    ///
    /// As text, the pages below a page follow it. As JSON, the children of each page are
    /// complete pages.
    #[arg(short = 'r', long = "recursive")]
    pub recursive: bool,
    // Hidden from the help. The crate documentation (`lib.rs`) described the option, in the
    // list of the commands:
    //   It prints the pages as text, or as JSON with `--json`; with `--write-flm FILE`, it
    //   writes one page as an FLM document, which `flm render` renders ([`InfoArgs`]).
    // and in the exit statuses:
    //   `flm info` exits with 0 when every page asked for was shown, or written with
    //   `--write-flm`, with or without warnings (a documentation text that does not parse,
    //   shown as plain text, is one); 1 when the file of `--write-flm` cannot be written; 2
    //   when the arguments are wrong, the document given with `-d` cannot be read or
    //   prepared, the environment cannot be prepared, a path is no page's path and no name it
    //   looks up, or the paths given with `--write-flm` do not choose exactly one page; and 3
    //   on a failure of the program itself, such as a page that does not render.
    /// Write the page as an FLM document to the file FILE, in place of printing it; `flm
    /// render FILE` then renders the page. With `-`, the FLM document is printed on standard
    /// output. The paths given must select exactly one page.
    #[arg(long = "write-flm", value_name = "FILE", conflicts_with_all = ["json", "recursive"], hide = true)]
    pub write_flm: Option<PathBuf>,
    /// The document whose environment is described: the packages and the settings in
    /// effect are those that its front matter selects. Default: the environment of an empty
    /// document.
    #[arg(short = 'd', long = "document", value_name = "DOCUMENT")]
    pub document: Option<PathBuf>,
    /// The profile for which the environment is described.
    ///
    /// The workflow pages show the workflow of this profile. If an extension named
    /// `profile-PROFILE` is found on the search path or bundled with the program, its
    /// package is among the packages described. Default: `default_profile` in the front
    /// matter of the document given with `-d`, else `html`.
    #[arg(short = 'p', long = "profile", value_name = "PROFILE")]
    pub profile: Option<String>,
    /// Use the package PACKAGE in addition to the packages listed under `use` in the front
    /// matter, as if PACKAGE were written at the end of that list. Can be repeated.
    ///
    /// PACKAGE is a package compiled into the program, or an extension found on the search
    /// path or bundled with the program. The packages are used in the order given.
    #[arg(long = "use", value_name = "PACKAGE")]
    pub uses: Vec<String>,
    /// Replace the initial list of packages, which are used before the packages listed
    /// under `use` in the front matter.
    ///
    /// PACKAGES is one package name, or a list of package names in YAML's one-line form, as
    /// in `--initial-use '[std, myext]'`. This option takes precedence over `initial_use`
    /// in the front matter. It is rarely needed: to add a package, use `--use`. Default:
    /// `initial_use` in the front matter, else `std`.
    #[arg(long = "initial-use", value_name = "PACKAGES")]
    pub initial_use: Option<String>,
    /// The math processor, which is the package that processes the document's mathematics:
    /// a processor name, or `false` for no processor.
    ///
    /// The processor NAME is the package `math-NAME`: for instance, `--math passthrough`
    /// uses the package `math-passthrough`. This option takes precedence over `math` in the
    /// front matter. Default: `math` in the front matter, else `mathjax` (`passthrough` in a
    /// program built without JavaScript extensions or without the bundled extensions). This
    /// default may change in later versions of `flm`.
    #[arg(long = "math", value_name = "PROCESSOR")]
    pub math: Option<String>,
    /// A folder in which extensions are looked for, before the folders listed in `FLMPATH`
    /// and the folder `~/.flm/extensions`. Can be repeated.
    ///
    /// The extension NAME is the file `NAME.yaml` or `NAME/flmextension.yaml` in one of
    /// these folders. Each folder given must exist. Default: the folder `_flmextensions` in
    /// the folder of the document given with `-d`, else in the current folder.
    #[arg(long = "extensions-dir", value_name = "DIR")]
    pub extensions_dirs: Vec<PathBuf>,
    /// Set the setting KEY of the feature FEATURE to VALUE, written in YAML's one-line form.
    /// Can be repeated.
    ///
    /// For instance, `-O text.width=60` sets the key `width` of the feature `text`, and the
    /// page `settings/text` then shows this value. The setting changes the environment that
    /// is described, not the format of the pages. The form `FEATURE.KEY.NAME=VALUE` sets the
    /// entry NAME of a collection of named entries, as in `-O floats.types.table=false`. A
    /// setting given with `-O` takes precedence over the same setting in the front matter,
    /// in an extension or in a workflow.
    #[arg(short = 'O', long = "option", value_name = "FEATURE.KEY=VALUE")]
    pub options: Vec<String>,
}

impl InfoArgs {
    /// Returns the [`BuildArgs`] that set up the environment described by these arguments,
    /// so that `flm info` interprets its build options as `flm render` does
    /// ([`BuildArgs::request`]).
    ///
    /// The document is the file given with `-d`, or else an empty text, as with `-c ''`;
    /// for an empty text, extensions are looked for in the current folder. The profile, the
    /// packages, the math processor, the extension folders and the settings are taken from
    /// these arguments. No cache is used on disk, as with `--no-cache`.
    pub fn build_args(&self) -> BuildArgs {
        BuildArgs {
            input: self.document.clone(),
            content: self.document.is_none().then(String::new),
            format: None,
            profile: self.profile.clone(),
            uses: self.uses.clone(),
            initial_use: self.initial_use.clone(),
            math: self.math.clone(),
            template: None,
            options: self.options.clone(),
            layout: None,
            blocks: false,
            extensions_dirs: self.extensions_dirs.clone(),
            verbose: false,
            // The command builds nothing, so it keeps nothing on disk.
            cache_dir: None,
            no_cache: true,
            cache_max_size: None,
        }
    }

    /// Returns the command-line words of the `flm info` command that shows a page of the
    /// environment described by these arguments, with the word `PATH` in place of the page's
    /// path. The text output of `flm info` ends with this command ([`crate::info`]).
    ///
    /// The words come in this order: `flm`, `info`, `-d` and the document as typed, `-p` and
    /// the profile, the other options that shape the environment
    /// ([`BuildArgs::build_options`]), and `PATH`. An option that is not given is left out.
    /// The options that select the pages or their format (the paths, `-r`, `--json`,
    /// `--write-flm`) are left out as well.
    pub(crate) fn page_command(&self) -> Vec<String> {
        let mut words = vec![String::from("flm"), String::from("info")];
        if let Some(document) = &self.document {
            words.extend([String::from("-d"), document.display().to_string()]);
        }
        if let Some(profile) = &self.profile {
            words.extend([String::from("-p"), profile.clone()]);
        }
        words.extend(self.build_args().build_options());
        words.push(String::from("PATH"));
        words
    }
}

impl BuildArgs {
    /// Returns the command-line words of the options that affect the build, each option
    /// followed by its value as typed.
    ///
    /// The options come in this order: each `--use`, `--initial-use`, `--math`, `-t`, each
    /// `-O`, `-B` or `--layout`, and each `--extensions-dir`. The preview of `flm watch`
    /// uses these words to compose the `flm render` command line that exports the document,
    /// and `flm info` to compose the command that shows a page. The document, `-c`, `-p`,
    /// `-f` and `-v` are left out: an export selects its own profile and writes every output
    /// of it, and `flm info` writes its document and its profile itself.
    pub fn build_options(&self) -> Vec<String> {
        let mut words: Vec<String> = Vec::new();
        for package in &self.uses {
            words.extend([String::from("--use"), package.clone()]);
        }
        if let Some(packages) = &self.initial_use {
            words.extend([String::from("--initial-use"), packages.clone()]);
        }
        if let Some(processor) = &self.math {
            words.extend([String::from("--math"), processor.clone()]);
        }
        if let Some(template) = &self.template {
            words.extend([String::from("-t"), template.clone()]);
        }
        for setting in &self.options {
            words.extend([String::from("-O"), setting.clone()]);
        }
        if self.blocks {
            words.push(String::from("-B"));
        } else if let Some(layout) = self.layout {
            let name = match layout {
                Layout::Blocks => "blocks",
                Layout::Inline => "inline",
                Layout::Auto => "auto",
            };
            words.extend([String::from("--layout"), String::from(name)]);
        }
        for folder in &self.extensions_dirs {
            words.extend([String::from("--extensions-dir"), folder.display().to_string()]);
        }
        words
    }

    /// Returns the [`Request`] to the host library that builds the document as these
    /// arguments specify. `bundled` contains the extensions bundled with the program.
    ///
    /// The request contains the following values from the arguments:
    ///
    /// - the document: the file given, the text of `-c`, or the text read from standard
    ///   input for `-`, which this method reads to its end;
    /// - the profile of `-p` and the format of `-f`;
    /// - the packages of `--initial-use` ([`Request::initial_use`]), of `--use`
    ///   ([`Request::uses`]) and the math processor of `--math` ([`Request::math`]);
    /// - the settings of `-t` and `-O`, as command-line settings in the order given, with
    ///   `-t` first, so that a later `-O compose.template=…` takes precedence over `-t`;
    /// - the layout of `--layout` or `-B`.
    ///
    /// The request also contains values from the environment of the process:
    ///
    /// - the search path of extensions: the folders of `--extensions-dir`, or else the
    ///   folder `_flmextensions` in the folder of the document; the folders listed in the
    ///   environment variable `FLMPATH`; and the folder `.flm/extensions` in the user's home
    ///   folder;
    /// - the extensions of `bundled` ([`Request::bundled`]), and the default math processor
    ///   for them ([`default_math`]);
    /// - the ImageMagick program, when the environment variable `MAGICK` is set;
    /// - network access for fetching the details of cited works ([`network_fetcher`]) and
    ///   for downloading files from `https` addresses ([`network_downloader`]);
    /// - the folder of the cache file of cited works: the folder of the document, or the
    ///   current folder for a document given as text;
    /// - the GitHub token with which the details of cited repositories are fetched, when the
    ///   author's settings file, `.flm/settings.json` in the user's home folder, holds one
    ///   under the key `citations_github_token`. When the file cannot be read, or the key
    ///   holds a value that is neither a token nor `null`, the log sink of the request
    ///   receives one warning and there is no token;
    /// - the program's cache ([`Request::cache`]), in the folder given by `--cache-dir`,
    ///   `FLM_CACHE_DIR` or `XDG_CACHE_HOME`, or in the cache folder of the system, with the
    ///   size limit of `--cache-max-size`. With `--no-cache`, or when no cache folder is
    ///   found, the cache is kept in memory.
    ///
    /// The request does not specify where the output is written: the caller sets
    /// [`Request::naming`] and [`Request::sink`].
    ///
    /// # Errors
    ///
    /// Returns an error message in the following cases:
    ///
    /// - neither a file nor `-c` is given;
    /// - the value of `--initial-use` is not valid YAML, or is neither a package name nor a
    ///   list of package names;
    /// - the value of `--math` is not valid YAML, or is neither a processor name nor `false`;
    /// - standard input cannot be read;
    /// - a path given on the command line or in an environment variable is not valid
    ///   Unicode ([`from_system`](flm_host::files::system::from_system)).
    pub fn request(&self, bundled: Bundled) -> Result<Request, String> {
        let initial_use = self.initial_use.as_deref().map(initial_use).transpose()?;
        let math = self.math.as_deref().map(math_processor).transpose()?;
        let input = match (&self.input, &self.content) {
            (_, Some(text)) => Input::Text(text.clone()),
            (Some(path), None) if path.as_os_str() == "-" => {
                let text = std::io::read_to_string(std::io::stdin())
                    .map_err(|error| format!("Failed to read standard input: {error}"))?;
                Input::Text(text)
            }
            (Some(path), None) => Input::File(flm_path(path)?),
            (None, None) => {
                return Err(String::from(
                    "Missing document: give a file, ‘-’ for standard input, or ‘-c TEXT’",
                ));
            }
        };
        let folders = environment_search_path(&self.extensions_dirs, &input)?;
        let cache_folder = cache_folder(&input);
        let document = crate::cache::document_text(&input);
        let mut request = Request::new(input);
        request.default_math = default_math(&bundled);
        request.bundled = bundled;
        request.extension_folders = folders;
        // The program offers the extensions the host service `programs`, always.
        request.offer_programs = true;
        // What the extensions write on their console goes through the reporter, as text or
        // as `log` records, the lines at the level `Info` under `-v` only; so do the
        // reports of the cache, and the reason why the author's settings give no GitHub token.
        let log: Arc<dyn LogSink> = Arc::new(crate::ProgramLog { verbose: self.verbose });
        let github = crate::settings::github().unwrap_or_else(|reason| {
            log.log(&LogRecord::new(LogLevel::Warn, crate::settings::SOURCE, &reason));
            GithubAccess::Anonymous
        });
        request.citations = CitationsHost::new(Some(network_fetcher()), Some(cache_folder));
        request.citations.github = github;
        request.downloads = Downloads::new(network_downloader());
        if let Some(program) = std::env::var_os(MAGICK_VARIABLE) {
            request.magick_program = flm_path(Path::new(&program))?;
        }
        request.format = self.format.clone();
        request.profile = self.profile.clone();
        request.initial_use = initial_use.map(|names| GivenList::new(names, "the option ‘--initial-use’"));
        request.math = math.map(|choice| GivenMath::new(choice, "the option ‘--math’"));
        request.uses = (!self.uses.is_empty()).then(|| GivenList::new(self.uses.clone(), "the option ‘--use’"));
        // `-t` is the assignment of one `-O`, written first, so that an `-O` of the same
        // key, written after it, wins as the later of two values of one source does; it
        // keeps its own words as its label. The name is written in YAML's single quotes,
        // which read it as a text whatever it is.
        request.options = self
            .template
            .iter()
            .map(|name| {
                CommandLineSetting::new(
                    format!("compose.template='{}'", name.replace('\'', "''")),
                    format!("-t {name}"),
                )
            })
            .chain(self.options.iter().map(|text| CommandLineSetting::new(text.clone(), format!("-O {text}"))))
            .collect();
        request.layout = match (self.blocks, self.layout) {
            (true, _) | (false, Some(Layout::Blocks)) => Some(FragmentLayout::Blocks),
            (false, Some(Layout::Inline)) => Some(FragmentLayout::Inline),
            (false, Some(Layout::Auto)) => Some(FragmentLayout::InlineOrBlocks),
            (false, None) => None,
        };
        let root = if self.no_cache { None } else { crate::cache::environment_root(self.cache_dir.as_deref()) };
        request.cache = CacheHost {
            manager: crate::cache::manager(root.as_deref(), self.cache_max_size, Arc::clone(&log)),
            document,
        };
        request.log_sink = Some(log);
        Ok(request)
    }
}

/// Returns the command line made of `words`, each written as a POSIX shell reads it back
/// ([`shell_word`]), joined by one space.
pub(crate) fn shell_line(words: &[String]) -> String {
    words.iter().map(|word| shell_word(word)).collect::<Vec<_>>().join(" ")
}

/// Returns `word` as a POSIX shell reads it back: as it is when it holds only letters,
/// digits and `_ - . / , : = + @ %`, else between single quotation marks, each one inside
/// written `'\''`.
fn shell_word(word: &str) -> String {
    let plain = |character: char| character.is_ascii_alphanumeric() || "_-./,:=+@%".contains(character);
    if !word.is_empty() && word.chars().all(plain) {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

/// Returns the folder of the cache file of cited works for the document `input`
/// ([`CitationsHost::cache_folder`]).
///
/// This folder is the folder of the document's file, or `.`, the current folder, for a
/// document given as text. A file name without a folder, such as `paper.flm`, also gives
/// `.`: its folder is the empty path, which the host library would read as the root
/// folder.
pub(crate) fn cache_folder(input: &Input) -> String {
    let beside = match input {
        Input::File(path) => BuildFiles::folder_of(path),
        Input::Text(_) => "",
    };
    String::from(if beside.is_empty() { "." } else { beside })
}

/// Converts `path`, a path given on the command line or in an environment variable, into the
/// form used by the host library, with `/` as the separator on every system
/// ([`from_system`](flm_host::files::system::from_system)).
///
/// # Errors
///
/// Returns an error message that contains the path when the path is not valid Unicode, or,
/// on Windows, when a path relative to a drive, such as `C:x`, cannot be made absolute.
pub(crate) fn flm_path(path: &Path) -> Result<String, String> {
    from_system(path).map_err(|error| error.to_string())
}

/// Returns the default math processor of the program, which is used when neither `--math`
/// nor the key `math` of the front matter selects a processor ([`Request::default_math`]).
/// `bundled` contains the extensions bundled with the program.
///
/// The default math processor is `mathjax`, the extension `math-mathjax` that typesets
/// mathematics with MathJax, if the program runs JavaScript extensions (cargo feature `js`)
/// and `bundled` contains `math-mathjax`. Otherwise it is `passthrough`, the package
/// `math-passthrough` of the library. This default may change in later versions; a document
/// that needs a stable result selects its processor with the key `math` of its front
/// matter.
pub fn default_math(bundled: &Bundled) -> MathChoice {
    if cfg!(feature = "js") && bundled.stems().contains(&"math-mathjax") {
        MathChoice::processor("mathjax")
    } else {
        MathChoice::processor("passthrough")
    }
}

/// Parses `text`, the value of `--initial-use`, into a list of package names. The value is
/// one package name, or a list of names in YAML's one-line form ([`read_initial_use`]).
///
/// # Errors
///
/// Returns an error message when `text` is not valid YAML, or is neither a package name nor
/// a list of package names. In the second case, the message contains one part for each
/// error, separated by semicolons.
fn initial_use(text: &str) -> Result<Vec<String>, String> {
    let node = yaml::read(text, 1)
        .map_err(|error| format!("Invalid value of ‘--initial-use’: {}", error.detail))?;
    let names = read_initial_use(&node, "--initial-use").map_err(|errors| {
        errors.iter().map(|error| error.detail.as_str()).collect::<Vec<_>>().join("; ")
    })?;
    Ok(names.into_iter().map(|(name, _)| name).collect())
}

/// Parses `text`, the value of `--math`, into a math processor. The value is a processor
/// name, or `false` for no processor, in YAML's one-line form ([`read_math`]).
///
/// # Errors
///
/// Returns an error message when `text` is not valid YAML, or is neither a processor name
/// nor `false`.
fn math_processor(text: &str) -> Result<MathChoice, String> {
    let node = yaml::read(text, 1)
        .map_err(|error| format!("Invalid value of ‘--math’: {}", error.detail))?;
    read_math(&node, "--math")
        .map_err(|errors| errors.iter().map(|error| error.detail.as_str()).collect::<Vec<_>>().join("; "))
}

/// The name of the extension folder that is searched when no `--extensions-dir` is given:
/// `_flmextensions`. This folder is looked for in the folder of the document's file, or in
/// the current folder for a document given as text.
pub const DEFAULT_FOLDER: &str = "_flmextensions";

/// The name of the environment variable `FLMPATH`, which lists folders in which extensions
/// are looked for. The folders are separated as in `PATH`: by `:` on Unix systems and by
/// `;` on Windows.
pub const FLMPATH_VARIABLE: &str = "FLMPATH";

/// The name of the environment variable `MAGICK`, which gives the ImageMagick program that
/// converts images from one format into another.
///
/// The value is a program name, which is looked for in the folders of `PATH`, or the path of
/// the program. If the variable is not set, the program is `magick`. `flm` converts raster
/// images into PNG, and SVG drawings into PDF or PNG, without ImageMagick.
pub const MAGICK_VARIABLE: &str = "MAGICK";

/// The user's folder of extensions, relative to the user's home folder:
/// `.flm/extensions`.
pub const USER_FOLDER: &str = ".flm/extensions";

/// Returns the search path of extensions for the document `input` and the folders `named`
/// given with `--extensions-dir`, taking the other folders from the environment of the
/// process.
///
/// This function calls [`search_path`] with the value of the environment variable
/// [`FLMPATH_VARIABLE`] and with the user's home folder. The home folder is given by the
/// environment variable `HOME`, or by `USERPROFILE` if `HOME` is not set or empty
/// ([`home_folder`](flm_host::files::system::home_folder)).
///
/// # Errors
///
/// Returns an error message that contains the path when a folder of `named` or of
/// `FLMPATH`, or the home folder, is not valid Unicode.
pub(crate) fn environment_search_path(named: &[PathBuf], input: &Input) -> Result<Vec<ExtensionFolder>, String> {
    let home = home_folder().map_err(|error| error.to_string())?;
    search_path(named, input, std::env::var_os(FLMPATH_VARIABLE), home)
}

/// Same as [`environment_search_path`], but returns each folder together with its origin.
///
/// # Errors
///
/// Returns the same errors as [`environment_search_path`].
pub(crate) fn environment_search_path_with_origins(
    named: &[PathBuf],
    input: &Input,
) -> Result<Vec<(ExtensionFolder, FolderOrigin)>, String> {
    let home = home_folder().map_err(|error| error.to_string())?;
    search_path_with_origins(named, input, std::env::var_os(FLMPATH_VARIABLE), home)
}

/// The origin of a folder of the search path of extensions, which the page `program/paths`
/// of `flm info` prints next to the folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FolderOrigin {
    /// A folder given with `--extensions-dir`.
    Option,
    /// The folder [`DEFAULT_FOLDER`] in the folder of the document's file.
    BesideDocument,
    /// The folder [`DEFAULT_FOLDER`] in the current folder, for a document given as text.
    CurrentFolder,
    /// A folder listed in the environment variable [`FLMPATH_VARIABLE`].
    Flmpath,
    /// The folder [`USER_FOLDER`] in the user's home folder.
    User,
}

/// Returns the search path of extensions, which is the list of the folders in which an
/// extension is looked for by name. The folders come in this order:
///
/// 1. the folders `named`, given with `--extensions-dir`, each of which must exist; or, if
///    `named` is empty, the folder [`DEFAULT_FOLDER`] in the folder of the document `input`
///    (in the current folder for a document given as text), which need not exist;
/// 2. the folders listed in `flmpath`, the value of the environment variable
///    [`FLMPATH_VARIABLE`], separated as in `PATH`; empty entries are skipped;
/// 3. the folder [`USER_FOLDER`] in `home`, the user's home folder, if `home` is given.
///
/// The folders of `named` and of `flmpath` are converted with [`flm_path`]. `home` must
/// already be in the form that [`flm_path`] returns.
///
/// # Errors
///
/// Returns an error message that contains the path when a folder of `named` or of `flmpath`
/// is not valid Unicode.
pub fn search_path(
    named: &[PathBuf],
    input: &Input,
    flmpath: Option<OsString>,
    home: Option<String>,
) -> Result<Vec<ExtensionFolder>, String> {
    let folders = search_path_with_origins(named, input, flmpath, home)?;
    Ok(folders.into_iter().map(|(folder, _)| folder).collect())
}

/// Same as [`search_path`], but returns each folder together with its origin, for the page
/// `program/paths` of `flm info`.
fn search_path_with_origins(
    named: &[PathBuf],
    input: &Input,
    flmpath: Option<OsString>,
    home: Option<String>,
) -> Result<Vec<(ExtensionFolder, FolderOrigin)>, String> {
    let mut folders: Vec<(ExtensionFolder, FolderOrigin)> = Vec::new();
    for path in named {
        folders.push((ExtensionFolder { path: flm_path(path)?, required: true }, FolderOrigin::Option));
    }
    if folders.is_empty() {
        let beside = match input {
            Input::File(path) => Some(BuildFiles::resolve(BuildFiles::folder_of(path), DEFAULT_FOLDER)),
            Input::Text(_) => None,
        };
        let origin = if beside.is_some() { FolderOrigin::BesideDocument } else { FolderOrigin::CurrentFolder };
        folders.push((
            ExtensionFolder { path: beside.unwrap_or_else(|| String::from(DEFAULT_FOLDER)), required: false },
            origin,
        ));
    }
    let listed = flmpath.map(|value| std::env::split_paths(&value).collect::<Vec<_>>()).unwrap_or_default();
    for path in listed.iter().filter(|path| !path.as_os_str().is_empty()) {
        folders.push((ExtensionFolder { path: flm_path(path)?, required: false }, FolderOrigin::Flmpath));
    }
    if let Some(home) = home {
        let path = BuildFiles::resolve(&home, USER_FOLDER);
        folders.push((ExtensionFolder { path, required: false }, FolderOrigin::User));
    }
    Ok(folders)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flm_host::bundled::BundledExtension;

    #[test]
    fn the_program_s_math_processor_is_mathjax_with_the_bundled_extensions_else_passthrough() {
        static MATHJAX: [BundledExtension; 1] = [BundledExtension { folder: "js", stem: "math-mathjax", files: &[] }];
        let offered = Bundled::new(&MATHJAX);
        let expected = if cfg!(feature = "js") { "mathjax" } else { "passthrough" };
        assert_eq!(default_math(&offered), MathChoice::processor(expected));
        assert_eq!(default_math(&Bundled::default()), MathChoice::processor("passthrough"));
    }

    #[test]
    fn math_is_a_processor_s_name_or_false_in_yaml_s_one_line_form() {
        assert_eq!(math_processor("passthrough"), Ok(MathChoice::processor("passthrough")));
        assert_eq!(math_processor("false"), Ok(MathChoice::NoProcessor));
        for refused in ["true", "", "[mathjax]", "a/b", "[a"] {
            assert!(math_processor(refused).is_err(), "{refused:?}");
        }
    }

    #[test]
    fn initial_use_is_one_name_or_a_list_in_yaml_s_one_line_form() {
        assert_eq!(initial_use("std"), Ok(vec![String::from("std")]));
        assert_eq!(initial_use("[std, myext#svg]"), Ok(vec![String::from("std"), String::from("myext#svg")]));
        assert_eq!(initial_use("[]"), Ok(Vec::new()));
        for refused in ["{a: 1}", "", "[std, 3]", "[std"] {
            assert!(initial_use(refused).is_err(), "{refused:?}");
        }
    }

    #[test]
    fn the_initial_list_of_the_command_line_reaches_the_request() {
        let build = |line: &[&str]| match Cli::parse_line(line).unwrap().command {
            Command::Check(build) => build,
            _ => panic!("check"),
        };
        let request = build(&["flm", "check", "--initial-use", "[std, mystyle]", "-c", "Hello."]).request(Bundled::default()).unwrap();
        let given = request.initial_use.expect("the command line's list");
        assert_eq!(given.packages, [String::from("std"), String::from("mystyle")]);
        assert_eq!(given.source, "the option ‘--initial-use’");
        assert_eq!(request.default_initial_use.packages, [String::from("std")]);
        let request = build(&["flm", "check", "-c", "Hello."]).request(Bundled::default()).unwrap();
        assert_eq!(request.initial_use, None);
        assert!(build(&["flm", "check", "--initial-use", "{a: 1}", "-c", "Hello."]).request(Bundled::default()).is_err());
    }

    #[test]
    fn the_packages_of_use_reach_the_request_in_order() {
        let build = |line: &[&str]| match Cli::parse_line(line).unwrap().command {
            Command::Render(render) => render.build,
            _ => panic!("render"),
        };
        let request = build(&["flm", "render", "--use", "two", "--use", "one", "-c", "Hello."]).request(Bundled::default()).unwrap();
        let given = request.uses.expect("the command line's packages");
        assert_eq!(given.packages, [String::from("two"), String::from("one")]);
        assert_eq!(given.source, "the option ‘--use’");
        assert_eq!(build(&["flm", "render", "-c", "Hello."]).request(Bundled::default()).unwrap().uses, None);
    }

    #[test]
    fn the_math_processor_of_the_command_line_reaches_the_request() {
        let build = |line: &[&str]| match Cli::parse_line(line).unwrap().command {
            Command::Render(render) => render.build,
            _ => panic!("render"),
        };
        let request = build(&["flm", "render", "--math", "passthrough", "-c", "Hello."]).request(Bundled::default()).unwrap();
        assert_eq!(request.math, Some(GivenMath::new(MathChoice::processor("passthrough"), "the option ‘--math’")));
        assert_eq!(request.default_math, default_math(&Bundled::default()));
        let request = build(&["flm", "render", "--math", "false", "-c", "Hello."]).request(Bundled::default()).unwrap();
        assert_eq!(request.math.map(|given| given.choice), Some(MathChoice::NoProcessor));
        let request = build(&["flm", "render", "-c", "Hello."]).request(Bundled::default()).unwrap();
        assert_eq!(request.math, None);
        assert_eq!(request.default_math, default_math(&Bundled::default()));
        assert!(build(&["flm", "render", "--math", "a/b", "-c", "Hello."]).request(Bundled::default()).is_err());
    }

    #[test]
    fn the_profile_of_the_command_line_reaches_the_request() {
        let build = |line: &[&str]| match Cli::parse_line(line).unwrap().command {
            Command::Render(render) => render.build,
            _ => panic!("render"),
        };
        let request = build(&["flm", "render", "-p", "pdf-latex", "-c", "Hello."]).request(Bundled::default()).unwrap();
        assert_eq!(request.profile.as_deref(), Some("pdf-latex"));
        let request = build(&["flm", "render", "--profile", "text", "-c", "Hello."]).request(Bundled::default()).unwrap();
        assert_eq!(request.profile.as_deref(), Some("text"));
        assert_eq!(build(&["flm", "render", "-c", "Hello."]).request(Bundled::default()).unwrap().profile, None);
    }

    #[test]
    fn the_command_that_shows_a_page_keeps_the_options_of_the_environment() {
        let command = |line: &[&str]| match Cli::parse_line(line).unwrap().command {
            Command::Info(info) => shell_line(&info.page_command()),
            _ => panic!("info"),
        };
        assert_eq!(command(&["flm", "info", "-r", "settings/text"]), "flm info PATH");
        assert_eq!(
            command(&["flm", "info", "-O", "text.width=60", "--use", "one", "-p", "text", "-d", "doc/paper.flm", "/"]),
            "flm info -d doc/paper.flm -p text --use one -O text.width=60 PATH"
        );
        assert_eq!(
            command(&["flm", "info", "-d", "my paper.flm", "-O", "a.b={c: 'd'}"]),
            r"flm info -d 'my paper.flm' -O 'a.b={c: '\''d'\''}' PATH"
        );
    }

    #[test]
    fn the_search_path_lists_the_named_folders_then_flmpath_then_the_user_s() {
        let input = Input::File(String::from("doc/paper.flm"));
        let paths = |folders: Result<Vec<ExtensionFolder>, String>| -> Vec<(String, bool)> {
            folders.unwrap().into_iter().map(|folder| (folder.path, folder.required)).collect()
        };
        let flmpath = std::env::join_paths(["a", "b"]).ok();
        assert_eq!(
            paths(search_path(&[], &input, flmpath.clone(), Some(String::from("/home/u")))),
            [
                (String::from("doc/_flmextensions"), false),
                (String::from("a"), false),
                (String::from("b"), false),
                (String::from("/home/u/.flm/extensions"), false),
            ]
        );
        assert_eq!(paths(search_path(&[PathBuf::from("d")], &Input::Text(String::new()), None, None)), [(String::from("d"), true)]);
        assert_eq!(paths(search_path(&[], &Input::Text(String::new()), None, None)), [(String::from("_flmextensions"), false)]);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_is_not_unicode_text_is_refused_with_a_message_naming_it() {
        use std::os::unix::ffi::OsStrExt;
        let named = PathBuf::from(std::ffi::OsStr::from_bytes(b"ext\xff"));
        let error = search_path(&[named], &Input::Text(String::new()), None, None).unwrap_err();
        assert!(error.contains("ext\u{fffd}"), "{error}");
        let flmpath = Some(OsString::from(std::ffi::OsStr::from_bytes(b"listed\xff")));
        let error = search_path(&[], &Input::Text(String::new()), flmpath, None).unwrap_err();
        assert!(error.contains("listed\u{fffd}"), "{error}");
    }
}
#[cfg(test)]
mod template_help_tests {
    use super::*;
    use flm_core::stdlib::features::compose::none_templates;

    #[test]
    fn the_long_help_of_t_lists_every_compose_template_of_std_by_output() {
        let mut templates = flm_host::compose_minijinja::templates::std_templates(flm_host::stdpkg::PACKAGE).unwrap();
        templates.extend(none_templates(flm_host::stdpkg::PACKAGE));
        let mut command = Cli::command();
        for name in ["watch", "render", "check"] {
            let subcommand = command.find_subcommand_mut(name).unwrap();
            let arg = subcommand.get_arguments().find(|arg| arg.get_id() == "template").unwrap();
            let help = arg.get_long_help().unwrap().to_string();
            for template in &templates {
                // The line of the template's output, which names it.
                let start = help.find(&format!("\n  {}: ", template.output)).unwrap() + 1;
                let line = help[start..].lines().next().unwrap();
                let names: Vec<&str> = line.split_once(": ").unwrap().1.split(", ").collect();
                // `simple` is the default of each of the four outputs.
                let listed = if template.name == "simple" {
                    String::from("simple (default)")
                } else {
                    template.name.clone()
                };
                assert!(names.contains(&listed.as_str()), "{name}: {help}");
            }
        }
    }
}
