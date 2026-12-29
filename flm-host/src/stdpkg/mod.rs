//! The host's package `std`: the features that the `flm` program loads into every document
//! by default, and the program's defaults for the library's features.
//!
//! A package is a named bundle of features together with the packages it builds on
//! ([`PackageEntry`]); a feature
//! ([`FlmFeature`](flm_core::core::registry::FlmFeature)) is a Rust value that contributes a
//! related bundle of things to a registry (elements, stages, tables, lowering rules,
//! backends, services, settings). The host declares one package, `std` ([`PACKAGE`],
//! [`factory`]), which holds, in this order:
//!
//! - the library's standard features ([`flm_core::stdlib`]), added by the library's
//!   function [`add_features_from_settings`]: the standard commands and environments of FLM
//!   and the four output formats `text`, `html`, `latex-rendered` and `latex-recomposed`;
//! - the features that depend on the program around the library: assembling an output
//!   through a compose template, writing the output's files, the page of the live preview,
//!   and, under cargo features, reading image files and fetching citation entries.
//!
//! A document uses the packages of the *initial list* before those its front matter lists
//! under `use`; a request's initial list is `std` unless the host gives another
//! ([`Request::default_initial_use`](crate::session::Request::default_initial_use);
//! [`crate::packages`]). A document takes the whole package `std` or leaves it out of its
//! initial list; it leaves out a single feature by switching it off in the settings (see
//! below). The compiled packages of a command are `std`, the library's `math-passthrough`
//! and the program's own ([`crate::packages::carried`]); a name that no package has is
//! reported at the entry that writes it, as [`crate::packages`] describes.
//!
//! The package `std` does not process mathematics: the package that does, the math
//! processor, is chosen apart from the initial list, by the host
//! ([`Request::default_math`](crate::session::Request::default_math), for example the
//! library's `math-passthrough`) or by the document's front matter (`math`).
//!
//! The host builds `std` for one command with [`factory`], from the parts that the command
//! gives ([`StdParts`]): how the artifacts of an output are named, where the output's files
//! go, how the package's services read files, the folder the output is written in, and, for
//! two of the features, values that depend on the machine the program runs on: the program
//! that the converter `magick` runs, and what the citations provider needs (its access to
//! the network, the folder of its cache file).
//! [`crate::session::prepare`] does this for every command of the `flm` program that
//! processes a document.
//!
//! # The features of `std`
//!
//! After the library's thirty-three standard features, which the [library's
//! documentation](flm_core::stdlib#the-standard-features-and-where-each-is-documented)
//! lists in order, `std` holds these features:
//!
//! | Feature | What it registers | Module |
//! |---|---|---|
//! | `compose` | the library's feature ([`flm_core::stdlib::features::compose`], which [`add_features_from_settings`] does not add): the service slots of the template engines and of the compose templates, the template engine `content-only`, a compose template `none` for each of the outputs `html`, `text`, `latex-recomposed` and `latex-rendered`, and one stage per output made of output regions, which assembles the output's entry artifact through the chosen compose template and which the host prefers in every plan of an output it serves ([`crate::session`]) | [`flm_core::stdlib::features::compose`] |
//! | `compose-minijinja` | the template engine `minijinja`, which reads files through the host's reader of qualified paths ([`StdParts::reader`]), and the built-in compose templates, contributed to the service slots of `compose` | [`crate::compose_minijinja`] |
//! | `write` | the stage `flm.write.files`, which hands the files of every output the plan demands to the sink (the destination the host gives: the disk, memory, the standard output), and the host's naming scheme for the output's files | [`crate::write`] |
//! | `preview` | the script and the stylesheet of the live preview's page | [`crate::preview`] |
//! | `graphics-files` (cargo feature `graphics`) | the host's services for image files, contributed to the library's `graphics` feature | [`crate::graphics::graphics_files`] |
//! | `citations-standard` (cargo feature `citations`) | the host's provider of citation entries, contributed to the library's `citations` feature, and the two exports `bibtex` and `csl-json` | [`crate::citations::citations_standard`] |
//!
//! Each feature of `std` can be switched off in the settings, as any feature can: a
//! package of an extension ([`crate::packages`]) or the front matter writes `false` for it
//! (`flm: {features: {preview: false}}`; see [`crate::settings`]), and the factory then
//! leaves it out of the package. A command that writes an output refuses to start when
//! `write` is switched off, since no stage would then write the output. Where
//! `compose-minijinja` alone is switched off, no built-in compose template is registered. The
//! compose template `simple`, which the program's defaults give each output
//! ([`default_templates`]), then does not exist, and the preparation of the document stops
//! with an error, unless another package ships a compose template of that name or the
//! settings select another one, such as `none`.
//!
//! # The program's defaults
//!
//! Where the defaults of the `flm` program differ from the library's, [`defaults`] gives
//! the program's values. Those of footnotes, figures, tables and image files make `flm`
//! write what the earlier Python implementation of the program wrote. The host enters the
//! program's defaults as the lowest-ranked source of settings, for the features that a
//! package in use has: above each feature's own defaults, and below every value that a
//! package of an extension, the front matter, the workflow or the command line writes
//! ([`crate::settings`]). A document whose packages lack a feature gets none of its
//! defaults. A program that embeds the library without this host keeps the library's
//! defaults. The program's defaults are:
//!
//! - footnotes are marked a, b, c, and a reference to a footnote writes its letter (the
//!   library: 1, 2, 3);
//! - a figure is captioned `Fig.` and numbered I, II, III (the library: `Figure`,
//!   numbered 1, 2, 3);
//! - a table is captioned `Tab.` and numbered I, II, III (the library: `Table`, numbered
//!   1, 2, 3);
//! - under the cargo feature `graphics`, which provides the services that read image
//!   files: the `html` output writes the content of each image into the page itself (the
//!   strategy `data-uri`; the library: `reference`) and converts a PDF drawing into a PNG
//!   image at 192 dots per inch; the `latex-recomposed` and `latex-rendered` outputs,
//!   under the strategy `copy`, convert an SVG drawing into a PDF file and a GIF image
//!   into a PNG image (the library: no conversion rule). Of the converters of
//!   [`graphics_files`], `raster` makes the PNG image of a GIF image and `svg2pdf` the PDF
//!   file of an SVG drawing, both in the program's own code (`svg2pdf` under the cargo
//!   feature `svg2pdf`, `magick` without it), and `magick` (cargo feature `magick`), by
//!   running ImageMagick, the PNG image of a PDF drawing. An image whose conversion no
//!   converter of the program performs is reported as an error. These two settings of the
//!   `graphics` feature, `strategy` and `convert`, are maps by output, combined entry by
//!   entry, so a source that writes the entry of one output keeps the program's entries for
//!   the others;
//! - each of the outputs `html`, `text`, `latex-recomposed` and `latex-rendered` is assembled
//!   by the compose template `simple` of the feature `compose-minijinja` (the library: `none`,
//!   the content and the pieces around it; [`default_templates`]). The setting,
//!   `compose.template`, is a map by output here, over which a source writes either a map or
//!   one name for every output. A map is combined with the program's output by output, so
//!   `template: {html: article}` in the front matter keeps `simple` for the three other
//!   outputs. One name replaces the program's map; a map in a source above that name starts
//!   from no entry, and an output that it does not list uses `none`
//!   ([`Mark::MergeObjectKeyValues`](flm_core::core::settings::Mark::MergeObjectKeyValues)).
//!
//! The headings of the list of footnotes and of the list of cited works are at level 1, as
//! the earlier Python implementation wrote them, with no default of the program: the
//! library's heading kind of both, `backmatter`, has the level 1
//! ([`BACKMATTER`](flm_core::stdlib::features::headings::BACKMATTER)).
//!
//! The program's defaults are written as data, as a package of an extension writes its
//! settings. The xnote kinds and the float types are collections of records: maps from a
//! name to an entry, which the sources of settings combine entry by entry, and each entry
//! field by field, over the library's entry of the same name ([`crate::settings`]). An
//! xnote is a piece of text set apart from the running text, marked where it belongs and
//! shown elsewhere or in place (a footnote, an endnote, a side note); the configuration of
//! the library's `xnotes` feature declares each kind of xnote
//! ([`flm_core::stdlib::features::xnotes`]). So the program writes, for each entry it
//! changes, only the fields above, where they differ from the library's entry
//! ([`XnoteKind::footnote`](flm_core::stdlib::features::xnotes::XnoteKind::footnote),
//! [`FloatType::figure`](flm_core::stdlib::features::floats::FloatType::figure),
//! [`FloatType::table`](flm_core::stdlib::features::floats::FloatType::table)): the other
//! fields of these entries, and the library's other entries, stay the library's. A source
//! that writes one field of such an entry, a front matter that writes the title of the
//! list of footnotes (`heading_title`) for example, keeps the program's other fields.
//!
//! # Map of the items
//!
//! - [`PACKAGE`], [`factory`], [`StdParts`]: the package `std` and how the host builds it.
//! - [`defaults`], [`default_templates`]: the program's defaults, and among them the compose
//!   template of each output.
//!
//! The features themselves are in other modules, which [the table
//! above](self#the-features-of-std) lists.

use std::sync::Arc;

use flm_core::core::artifact::ArtifactNamer;
use flm_core::core::registry::{PackageEntry, PackageError, PackageFactory};
use flm_core::core::settings::PackageSettings;
use flm_core::stdlib::add_features_from_settings;
use flm_core::stdlib::features::compose::{self, ComposeFeature, TemplateChoice};
use flm_ext::paths::ExtensionsByName;
use serde_json::Value;

use crate::cache::ServiceCaches;
#[cfg(feature = "citations")]
use crate::citations::citations_standard;
use crate::compose_minijinja::{self, ComposeMinijinjaFeature, MinijinjaEngine};
use crate::files::{MemoryFiles, ServiceFiles};
#[cfg(feature = "graphics")]
use crate::graphics::graphics_files;
use crate::output::{OutputFolder, Sink};
use crate::path_reader::QualifiedPathReader;
use crate::preview::{self, PreviewFeature};
use crate::roots::Roots;
use crate::write::{self, WriteFeature};

/// The name of the host's package `std`, which holds the library's standard features and
/// then the features listed in the [module documentation](self#the-features-of-std)
/// ([`factory`]).
pub const PACKAGE: &str = "std";

/// Returns the program's defaults (see the [module
/// documentation](self#the-programs-defaults)), each as a feature's name, one of the
/// feature's settings keys, and the value written as data. In a collection of records, the
/// value holds, for each entry that the program changes, only the fields that differ from
/// the library's entry.
///
/// The host enters each as a setting of the lowest-ranked source, the program's defaults
/// ([`Source::Defaults`](crate::settings::Source::Defaults)), when a package in use has
/// the feature; a document whose packages lack the feature gets none of its defaults.
pub fn defaults() -> Vec<(&'static str, &'static str, Value)> {
    // Number templates, as a source of settings writes them.
    let letters = serde_json::json!({ "formats": "#{alph}" });
    let roman = serde_json::json!({ "formats": "#{Roman}" });
    #[allow(unused_mut, reason = "the rows of image files are added under the cargo feature `graphics` alone")]
    let mut rows = vec![
        (
            "xnotes",
            "kinds",
            serde_json::json!({ "footnote": { "number_format": letters, "mark": letters } }),
        ),
        (
            "floats",
            "types",
            serde_json::json!({
                "figure": { "caption_name": "Fig.", "number_format": roman },
                "table": { "caption_name": "Tab.", "number_format": roman },
            }),
        ),
        (compose::FEATURE, "template", serde_json::json!(default_templates())),
    ];
    // The rows of image files need the host's services for images: the page's strategy
    // `data-uri` reads every image, so without them every image of every page would be an
    // Error, and a host built without them keeps the library's defaults (every image by
    // reference).
    #[cfg(feature = "graphics")]
    rows.extend(graphics_defaults());
    rows
}

/// Returns the compose template that the program's defaults give each output, the value of
/// the setting `compose.template` in [`defaults`]: `simple` for each of the outputs `html`,
/// `text`, `latex-recomposed` and `latex-rendered`.
///
/// A program can call this function to show the default compose template of an output, for
/// instance in its help ([`TemplateChoice::for_output`]).
pub fn default_templates() -> TemplateChoice {
    use flm_core::stdlib::backends::{html, latex_recomposed, latex_rendered, text};
    let outputs = [html::OUTPUT, text::BACKEND, latex_recomposed::BACKEND, latex_rendered::OUTPUT];
    TemplateChoice::ByOutput(outputs.map(|output| (output.to_string(), String::from("simple"))).into())
}

/// Returns the program's defaults for the library's `graphics` feature, which take effect
/// with the host's services for image files: the `html` output writes the content of each
/// image into the page and converts a PDF drawing into a PNG image at 192 dots per inch;
/// the `latex-recomposed` and `latex-rendered` outputs, under the strategy `copy`, convert
/// an SVG drawing into a PDF file and a GIF image into a PNG image. Both keys, `strategy`
/// and `convert`, are maps by output, combined entry by entry.
#[cfg(feature = "graphics")]
fn graphics_defaults() -> [(&'static str, &'static str, Value); 2] {
    use flm_core::stdlib::backends::{html, latex_recomposed, latex_rendered};
    use flm_core::stdlib::features::graphics::{FEATURE, Strategy};
    [
        (FEATURE, "strategy", serde_json::json!({ html::BACKEND: Strategy::DataUri.name() })),
        (
            FEATURE,
            "convert",
            serde_json::json!({
                html::BACKEND: [{ "from": "pdf", "to": "png", "options": { "dpi": 192 } }],
                latex_recomposed::BACKEND: [{ "from": "svg", "to": "pdf" }, { "from": "gif", "to": "png" }],
                latex_rendered::BACKEND: [{ "from": "svg", "to": "pdf" }, { "from": "gif", "to": "png" }],
            }),
        ),
    ]
}

/// What the host gives the package `std` for one command: how the artifacts of an output
/// are named, where the output's files go, how the services read files, the document's
/// folder, the folder the output is written in, what the features `graphics-files` and
/// `citations-standard` need of the machine the program runs on (a program to run, the
/// network, a folder), and the caches.
///
/// Build one with [`StdParts::new`] and set the fields that the command needs;
/// [`factory`] builds the package from it.
#[derive(Clone)]
pub struct StdParts {
    /// The naming scheme of the output's files ([`ArtifactNamer`]), which the feature
    /// `write` contributes to the library's service slot `flm.artifacts.namer`. Every
    /// command gives one, whether or not it writes an output: a stage of the library may
    /// ask for the path of an artifact either way (the `graphics` feature does, for an image
    /// it copies beside the output).
    pub namer: Arc<dyn ArtifactNamer>,
    /// Where the files of an output go ([`Sink`]), for a command that writes an output;
    /// `None` for a command that writes nothing (`flm check`).
    pub sink: Option<Arc<dyn Sink>>,
    /// How the services of the package's features read files ([`ServiceFiles`]): every
    /// file they read is listed among the files that the build under way read.
    pub files: ServiceFiles,
    /// The host's reader of qualified paths ([`QualifiedPathReader`]), through which the
    /// template engine `minijinja` reads the files a compose template includes and ships
    /// ([`MinijinjaEngine`]) and the citation provider of the feature `citations-standard`
    /// reads the files that its settings give by a path. [`prepare`](crate::session::prepare)
    /// gives the [`Roots`] of the preparation.
    pub reader: Arc<dyn QualifiedPathReader>,
    /// The folder the output is written in. The host's graphics resolver computes from it
    /// the address at which an output reaches an image file in its own folder (the
    /// strategy `reference`).
    pub output_folder: OutputFolder,
    /// The program that the converter `magick` of the feature `graphics-files` runs (cargo
    /// feature `magick`; [`MagickConverter`](crate::graphics::MagickConverter)): a name that
    /// the operating system looks for in its folders of programs, or a path, converted to the
    /// system's form when the program is started. It depends on the machine the program runs
    /// on, so the program embedding the host gives it, as it gives the output's folder. It is
    /// never a setting, so that no document can choose a program that the host starts.
    // A converter added later that runs a program takes its program the same way, from a
    // field of its own here.
    #[cfg(feature = "magick")]
    pub magick_program: String,
    /// What the feature `citations-standard` is given of the machine (cargo feature
    /// `citations`): the access to the network and the folder of the cache file
    /// ([`CitationsHost`](crate::citations::CitationsHost)). Like the program that the
    /// converter `magick` runs, these depend on the machine the program runs on: the
    /// program embedding the host gives them, and they are never settings.
    #[cfg(feature = "citations")]
    pub citations: crate::citations::CitationsHost,
    /// The caches of the package's features ([`ServiceCaches`]): the handle through which
    /// they open their sessions, which [`prepare`](crate::session::prepare) makes from the
    /// request's [`cache`](crate::session::Request::cache) and to which each build attaches.
    /// The converter `magick` of the feature `graphics-files` keeps the images it converts
    /// there, and the citation provider of the feature `citations-standard` keeps the
    /// citation records of all documents there.
    pub cache: ServiceCaches,
}

impl StdParts {
    /// Returns the parts of a command whose naming scheme is `namer` and which writes
    /// nothing: no sink, services that read from an empty set of files held in memory
    /// ([`MemoryFiles`]), a reader of qualified paths ([`Roots`]) over the program's own
    /// files, no extension, and the current folder as the document's folder, the current
    /// folder as the output's folder, the program
    /// [`MagickConverter::DEFAULT_PROGRAM`](crate::graphics::MagickConverter::DEFAULT_PROGRAM)
    /// for the converter `magick` (cargo feature `magick`), a citations host with no
    /// network and no cache file (cargo feature `citations`), and caches over a manager that
    /// keeps nothing.
    ///
    /// `flm schema` and a test that runs no build use these parts as they are; a command
    /// that builds a document sets the fields it needs.
    pub fn new(namer: Arc<dyn ArtifactNamer>) -> StdParts {
        let files = ServiceFiles::new(Arc::new(MemoryFiles::new()));
        let std_files = Arc::new(compose_minijinja::templates::std_files(PACKAGE));
        let roots = Roots::new(ExtensionsByName::new(), std_files, files.clone(), String::new());
        StdParts {
            namer,
            sink: None,
            files,
            reader: Arc::new(roots),
            output_folder: OutputFolder::default(),
            #[cfg(feature = "magick")]
            magick_program: crate::graphics::MagickConverter::DEFAULT_PROGRAM.into(),
            #[cfg(feature = "citations")]
            citations: crate::citations::CitationsHost::default(),
            cache: ServiceCaches::default(),
        }
    }
}

/// Returns the factory of the package `std`, which uses no other package.
///
/// From the settings of a document, the factory builds a package entry holding the
/// library's standard features ([`add_features_from_settings`]), then the features
/// `compose` (the library's, [`ComposeFeature`]), `compose-minijinja` (with the built-in
/// compose templates), `write` and `preview`; under the cargo feature `graphics`, the
/// feature `graphics-files`; and under the cargo feature `citations`, the feature
/// `citations-standard`. A feature that the settings switch off is left out. The features
/// `compose-minijinja`, `write`, `graphics-files` and `citations-standard` are made from `parts`;
/// `graphics-files` and `citations-standard` also take their configuration from the
/// settings, or the default configuration where the settings write none.
///
/// # Errors
///
/// Returns a [`PackageError`] when the built-in compose templates cannot be read
/// ([`compose_minijinja::templates::std_templates`]), or when [`PackageFactory::new`] fails
/// because the build of the package fails for empty settings, among them when the settings
/// of those templates cannot be declared ([`compose::declare_settings`]: two compose
/// templates of one output and one name, a schema whose marks are faulty). Neither happens with the
/// files this crate ships, as its tests check.
pub fn factory(parts: StdParts) -> Result<PackageFactory, PackageError> {
    let templates = compose_minijinja::templates::std_templates(PACKAGE).map_err(PackageError::new)?;
    PackageFactory::new(PACKAGE, move |settings: &PackageSettings| {
        let mut entry = add_features_from_settings(PackageEntry::new(PACKAGE), settings);
        if !settings.is_off(compose::FEATURE) {
            entry = entry.feature(Arc::new(ComposeFeature::new(PACKAGE)));
        }
        if !settings.is_off(compose_minijinja::FEATURE) {
            let feature = ComposeMinijinjaFeature::new(
                templates.clone(),
                MinijinjaEngine::new(Arc::clone(&parts.reader)),
            )
            .map_err(|error| PackageError::new(error.detail))?;
            entry = entry.feature(Arc::new(feature));
        }
        if !settings.is_off(write::FEATURE) {
            let feature = WriteFeature::new(Arc::clone(&parts.namer), parts.sink.clone());
            entry = entry.feature(Arc::new(feature));
        }
        if !settings.is_off(preview::FEATURE) {
            entry = entry.feature(Arc::new(PreviewFeature));
        }
        #[cfg(feature = "graphics")]
        if !settings.is_off(graphics_files::FEATURE) {
            let config = settings.config::<graphics_files::GraphicsFilesConfig>(graphics_files::FEATURE);
            let feature = graphics_files::GraphicsFilesFeature::new(
                config.cloned().unwrap_or_default(),
                parts.files.clone(),
                parts.output_folder.clone(),
            );
            #[cfg(feature = "magick")]
            let feature = feature.with_magick(crate::graphics::MagickConverter::new(
                parts.magick_program.clone(),
                parts.cache.clone(),
            ));
            entry = entry.feature(Arc::new(feature));
        }
        #[cfg(feature = "citations")]
        if !settings.is_off(citations_standard::FEATURE) {
            let config = settings.config::<crate::citations::ProviderConfig>(citations_standard::FEATURE);
            let feature = citations_standard::CitationsStandardFeature::new(
                config.cloned().unwrap_or_default(),
                Arc::clone(&parts.reader),
                parts.citations.clone(),
                parts.cache.clone(),
            );
            entry = entry.feature(Arc::new(feature));
        }
        Ok(entry)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::Naming;
    use flm_core::core::assembly::make_doc;
    use flm_core::core::plan::{Overrides, Plan, workflow_request};
    use flm_core::core::registry::{RegistryBuilder, RegistryInputs};
    use flm_core::core::run::{Externals, Run, RunOptions};
    use flm_core::model::doc::DocContent;
    use flm_core::model::names::CapName;
    use flm_core::model::options::OptionValues;
    use flm_core::stdlib::StdlibConfig;
    use flm_core::techy::error::{DiagnosticInfo, Severity};

    #[test]
    fn std_holds_the_standard_features_then_the_host_s_own() {
        let std = factory(StdParts::new(Arc::new(Naming::Folder))).unwrap();
        assert_eq!(std.name(), PACKAGE);
        assert!(std.used().is_empty());
        let features: Vec<String> = std.features().iter().map(|feature| feature.name.to_string()).collect();
        let standard = flm_core::stdlib::add_features(PackageEntry::new(PACKAGE), StdlibConfig::new());
        let mut expected: Vec<String> =
            standard.features.iter().map(|feature| feature.info().name.to_string()).collect();
        #[allow(unused_mut, reason = "the features of the cargo features `graphics` and `citations` are added under them")]
        let mut own = vec![compose::FEATURE, compose_minijinja::FEATURE, write::FEATURE, preview::FEATURE];
        #[cfg(feature = "graphics")]
        own.push(graphics_files::FEATURE);
        #[cfg(feature = "citations")]
        own.push(citations_standard::FEATURE);
        expected.extend(own.into_iter().map(String::from));
        assert_eq!(features, expected);
    }

    #[test]
    fn each_output_of_the_program_s_defaults_has_the_template_they_name() {
        let templates = compose_minijinja::templates::std_templates(PACKAGE).unwrap();
        let (_, _, row) = defaults()
            .into_iter()
            .find(|(feature, key, _)| (*feature, *key) == ("compose", "template"))
            .unwrap();
        let TemplateChoice::ByOutput(chosen) = serde_json::from_value(row).unwrap() else { panic!("one name") };
        let outputs: Vec<&str> = chosen.keys().map(String::as_str).collect();
        assert_eq!(outputs, ["html", "latex-recomposed", "latex-rendered", "text"]);
        for (output, name) in &chosen {
            assert!(templates.iter().any(|other| other.output == *output && other.name == *name), "{output}");
        }
    }

    #[test]
    fn a_demanded_output_with_no_sink_to_receive_it_is_an_error() {
        let parts = StdParts::new(Arc::new(Naming::Folder));
        let std = factory(parts).unwrap();
        let mut builder = RegistryBuilder::new();
        let processor = flm_core::math_passthrough::factory().unwrap();
        for factory in [&std, &processor] {
            builder.use_package(factory.build(&Default::default()).unwrap());
        }
        let registry = builder.build(&RegistryInputs::new()).unwrap();
        let mut request = workflow_request(&registry, "text", &Overrides::none()).unwrap();
        request.demands.push(CapName::from(write::WRITTEN));
        // Two stages assemble the text: the library's fixed skeleton and the composer.
        request.prefer.push(flm_core::stdlib::features::compose::stage_name("text").into());
        let plan = Arc::new(Plan::build(&registry, &request).unwrap());
        let doc = Arc::new(make_doc(DocContent::new(), OptionValues::new(), &registry));
        let mut run = Run::new(doc, plan, Externals::none()).unwrap();
        run.execute(&RunOptions::new()).unwrap();
        let failed: Vec<_> = run
            .diagnostics()
            .iter()
            .filter(|diagnostic| diagnostic.identifier() == write::WriteFailed::IDENTIFIER)
            .collect();
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].severity(), Severity::Error);
    }
}
