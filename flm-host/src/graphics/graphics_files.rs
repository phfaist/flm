//! The feature `graphics-files` of the package `std` (cargo feature `graphics`): it
//! contributes the host's services for image files ([`crate::graphics`]) to the library's
//! `graphics` feature ([`flm_core::stdlib::features::graphics`]).
//!
//! The library's `graphics` feature handles `\includegraphics` and publishes each image
//! on each output, but opens no file itself: it declares three service slots for the work
//! that needs files or programs of the machine. A service slot is the declaration, by the
//! feature that owns an interaction, of a dotted name, the type of the values the slot
//! takes and its arity ([`flm_core::core::services`]). The feature `graphics-files`
//! contributes:
//!
//! - the host's graphics resolver, [`FileResolver`], to the service slot
//!   `flm.graphics.resolver`;
//! - the host's inspector, [`FileInspector`], to the service slot `flm.graphics.inspector`;
//! - the converters, to the service slot `flm.graphics.converters`, in this order:
//!   [`RasterConverter`], which converts a raster image in the program's own code;
//!   [`Svg2PdfConverter`](crate::graphics::Svg2PdfConverter) (cargo feature `svg2pdf`),
//!   which converts an SVG drawing into a PDF file in the program's own code;
//!   [`ResvgConverter`](crate::graphics::ResvgConverter) (cargo feature `resvg`), which
//!   converts an SVG drawing into a PNG image in the program's own code; and
//!   [`MagickConverter`] (cargo feature `magick`), which runs ImageMagick's program `magick`
//!   and so converts every pair of formats that the converters before it do not offer. The
//!   feature contributes [`MagickConverter`] only when the host adds it with
//!   [`GraphicsFilesFeature::with_magick`], as the package `std` does
//!   ([`crate::stdpkg::factory`]).
//!
//! The three service slots belong to the `graphics` feature, so these are peer
//! contributions ([`FeatureBuilder::peer_slot`]): where the `graphics` feature is switched
//! off, the registry build drops them and records one note
//! ([`UnresolvedPeer`](flm_core::core::registry::UnresolvedPeer)) per service slot among
//! its build diagnostics.
//!
//! # Settings
//!
//! The feature's configuration is [`GraphicsFilesConfig`]: `search_path`, the folders in
//! which an image file is looked for, and `svg_pixels_per_inch`, the number of SVG pixels
//! in an inch with which the inspector and the converters `svg2pdf` and `resvg` read an SVG
//! drawing. A feature's configuration is the plain Rust value the feature is constructed
//! from; it is fixed when the registry is built and cannot vary per document or per render
//! ([`flm_core::core::settings`]).
//!
//! How each output publishes its images and which conversions it applies are settings of
//! the library's `graphics` feature (`strategy` and `convert`,
//! [`GraphicsRenderOptions`](flm_core::stdlib::features::graphics::GraphicsRenderOptions)),
//! for which the `flm` program sets defaults of its own ([`crate::stdpkg::defaults`]). The
//! program that the converter `magick` runs is not a setting: the program embedding the
//! host gives it ([`GraphicsFilesFeature::with_magick`]).

use std::num::NonZeroU32;
use std::sync::Arc;

use flm_core::core::registry::{BuildError, FeatureBuilder, FeatureInfo, FlmFeature};
use flm_core::core::settings::SettingsDecl;
use flm_core::stdlib::features::graphics::{
    CONVERTERS_SLOT, GraphicsConverter, GraphicsInspector, GraphicsResolver, INSPECTOR_SLOT, RESOLVER_SLOT,
};

use crate::files::ServiceFiles;
#[cfg(feature = "magick")]
use crate::graphics::MagickConverter;
use crate::graphics::{CSS_PIXELS_PER_INCH, FileInspector, FileResolver, RasterConverter};
use crate::output::OutputFolder;

/// The name under which the feature is registered, `graphics-files`.
pub const FEATURE: &str = "graphics-files";

/// The configuration of the feature `graphics-files`: where image files are looked for,
/// and the number of SVG pixels in an inch. It is fixed when the registry is built and
/// cannot vary per document or per render that one registry serves. The `flm` program
/// builds the registry of each document from that document's settings, so a document
/// writes it under the feature's name, for instance
/// `flm: {features: {graphics-files: {search_path: [figures, .]}}}` in the front matter.
/// The program that the converter `magick` runs is not part of it: it is a fact of the
/// machine, which the program embedding the host gives ([`GraphicsFilesFeature::with_magick`]),
/// so that no document can choose a program that the host starts.
///
/// # Examples
///
/// ```
/// use flm_host::graphics::graphics_files::GraphicsFilesConfig;
///
/// let config = GraphicsFilesConfig::default();
/// assert_eq!(config.search_path, ["."]);
/// assert_eq!(config.svg_pixels_per_inch.get(), 96);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct GraphicsFilesConfig {
    /// The folders in which the file of an image is looked for, in order: the first
    /// folder that holds a file at the image's path gives the file. Each folder is
    /// relative to the folder of the file in which the image is written, or absolute. The
    /// default is that folder alone, `.`.
    pub search_path: Vec<String>,
    /// The number of SVG pixels in an inch, a whole number greater than zero: the size of
    /// the unit `px` of an SVG drawing, of a number written in it with no unit and of the
    /// numbers of its `viewBox`, wherever the host reads an SVG drawing: in the inspector
    /// and in the converters `svg2pdf` and `resvg`; the converter `magick` does not read it.
    /// The default, 96, is the pixel of the web's standards (CSS); 72 suits a drawing made by
    /// a program that counts 72 pixels to the inch.
    pub svg_pixels_per_inch: NonZeroU32,
}

impl Default for GraphicsFilesConfig {
    fn default() -> GraphicsFilesConfig {
        GraphicsFilesConfig { search_path: vec![String::from(".")], svg_pixels_per_inch: CSS_PIXELS_PER_INCH }
    }
}

/// Returns the declaration of the feature's settings: the fields of
/// [`GraphicsFilesConfig`] are its keys.
fn settings() -> SettingsDecl {
    SettingsDecl::new(FEATURE).config::<GraphicsFilesConfig>(
        "The folders in which image files are looked for, in order (`search_path`), each \
         relative to the folder of the file in which the image is written, or absolute; and \
         the number of SVG pixels in an inch with which an SVG drawing is read \
         (`svg_pixels_per_inch`, 96 by default). Fixed when the registry is built: it cannot \
         vary per document or per render.",
    )
}

/// The feature `graphics-files`, which contributes the host's services for image files to
/// the library's `graphics` feature: see the [module documentation](self).
///
/// [`factory`](crate::stdpkg::factory) makes it from the settings and from the parts of the
/// command ([`StdParts`](crate::stdpkg::StdParts)).
#[derive(Debug, Clone)]
pub struct GraphicsFilesFeature {
    config: GraphicsFilesConfig,
    files: ServiceFiles,
    output: OutputFolder,
    #[cfg(feature = "magick")]
    magick: Option<Arc<MagickConverter>>,
}

impl GraphicsFilesFeature {
    /// Returns the feature with the configuration `config`. Its services read files
    /// through `files`; the graphics resolver computes the address of an image file from
    /// the output's folder `output`. Its converters are those that work in the program's own
    /// code; [`with_magick`](GraphicsFilesFeature::with_magick) adds the converter `magick`.
    pub fn new(config: GraphicsFilesConfig, files: ServiceFiles, output: OutputFolder) -> GraphicsFilesFeature {
        GraphicsFilesFeature {
            config,
            files,
            output,
            #[cfg(feature = "magick")]
            magick: None,
        }
    }

    /// Adds the converter `converter`, which the feature contributes after every other one
    /// (cargo feature `magick`). Returns `self`, for chaining.
    ///
    /// The converter holds the program that it runs and the caches that keep its results
    /// ([`MagickConverter::new`]). Like the output's folder, the program depends on the machine,
    /// and the program embedding the host gives it
    /// ([`StdParts::magick_program`](crate::stdpkg::StdParts::magick_program)); it is never a
    /// setting, so that no document can choose a program that the host starts.
    #[cfg(feature = "magick")]
    pub fn with_magick(mut self, converter: MagickConverter) -> GraphicsFilesFeature {
        self.magick = Some(Arc::new(converter));
        self
    }
}

impl FlmFeature for GraphicsFilesFeature {
    fn info(&self) -> FeatureInfo {
        let mut services = vec![
            "finding the file of an image in the folders of a search path and reading it",
            "reading the image's size from its content",
            "converting a raster image into a PNG image, an SVG drawing into a PDF file where \
             the program is built with the converter `svg2pdf`, and an SVG drawing into a PNG \
             image where it is built with the converter `resvg`, in the program itself",
        ];
        #[cfg(feature = "magick")]
        if self.magick.is_some() {
            services.push("converting between any two formats by running ImageMagick's program `magick`");
        }
        let last = services.pop().expect("a list with three entries at least");
        let docs = format!("the host's services for image files: {}; and {last}", services.join("; "));
        FeatureInfo::new(FEATURE, "Image files").docs(docs)
    }

    fn settings(&self) -> Option<SettingsDecl> {
        Some(settings())
    }

    fn register(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        let resolver = FileResolver::new(self.files.clone(), self.config.search_path.clone(), self.output.clone());
        b.peer_slot::<dyn GraphicsResolver>(RESOLVER_SLOT, Arc::new(resolver))?;
        let inspector = FileInspector::new(self.config.svg_pixels_per_inch);
        b.peer_slot::<dyn GraphicsInspector>(INSPECTOR_SLOT, Arc::new(inspector))?;
        b.peer_slot::<dyn GraphicsConverter>(CONVERTERS_SLOT, Arc::new(RasterConverter))?;
        #[cfg(feature = "svg2pdf")]
        {
            let svg2pdf = crate::graphics::Svg2PdfConverter::new(self.config.svg_pixels_per_inch);
            b.peer_slot::<dyn GraphicsConverter>(CONVERTERS_SLOT, Arc::new(svg2pdf))?;
        }
        #[cfg(feature = "resvg")]
        {
            let resvg = crate::graphics::ResvgConverter::new(self.config.svg_pixels_per_inch);
            b.peer_slot::<dyn GraphicsConverter>(CONVERTERS_SLOT, Arc::new(resvg))?;
        }
        #[cfg(feature = "magick")]
        if let Some(magick) = &self.magick {
            b.peer_slot::<dyn GraphicsConverter>(CONVERTERS_SLOT, magick.clone())?;
        }
        Ok(())
    }
}
