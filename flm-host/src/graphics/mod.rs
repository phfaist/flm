//! The host's services for image files (cargo feature `graphics`): finding the file of an
//! image, measuring the image, and converting it into another format.
//!
//! The library's `graphics` feature ([`flm_core::stdlib::features::graphics`]) handles
//! `\includegraphics` and publishes each image on each output, but opens no file itself.
//! It declares three service slots for the services that do this work; a service is a
//! value that can be shared across threads which one feature supplies for another
//! feature, or for the embedding program, to use ([`flm_core::core::services`]):
//!
//! - a **graphics resolver** ([`GraphicsResolver`]), which finds the file that an image's
//!   path refers to and reads it;
//! - an **inspector** ([`GraphicsInspector`]), which reports what an image file states
//!   about its size, from the content it is given;
//! - **converters** ([`GraphicsConverter`]), each of which turns the content of an image
//!   of one format into another format.
//!
//! This module holds the host's implementation of each service. The feature
//! `graphics-files` of the package `std` contributes them to the library's service slots
//! ([`graphics_files`]).
//!
//! # Where an image file is looked for
//!
//! [`FileResolver`] looks for the image's path, as written, in each folder of a *search
//! path*, in order; the first folder that holds a file at that path gives the file. Each
//! folder is relative to the folder of the file in which the image is written (the
//! document, or a file that the document includes with `\input`), or absolute. A document
//! given as text, on the command line or on the standard input, has the current folder as
//! its folder. The default search path is that folder alone
//! ([`GraphicsFilesConfig`](graphics_files::GraphicsFilesConfig)). No
//! extension is added to a path that has none. Every file is read through
//! [`crate::files`], by the build under way
//! ([`ServiceFiles`](crate::files::ServiceFiles)), so every path looked for, found or
//! not, is on that build's list of files read.
//!
//! The file's **format** is determined from its first bytes, else from the extension of
//! its name ([`media_type_of`]). Its **identity** is its path, the folder of the search path
//! joined with the image's path as text, with its `.` names removed
//! ([`BuildFiles::resolve`](crate::files::BuildFiles::resolve)). Under the strategy
//! `reference`, where an output reaches the file in its own folder, the **address** that
//! the output writes is the file's path as seen from the folder the output is written in
//! ([`OutputFolder`](crate::output::OutputFolder)).
//!
//! The library never asks the graphics resolver about a path that begins with a scheme
//! (`https://…`; [`names_scheme`](flm_core::stdlib::features::graphics::names_scheme)):
//! such a path is not a file.
//!
//! # What the inspector reads from an image file
//!
//! [`FileInspector`] reads the size that the file's content states:
//!
//! - of a PNG, JPEG, GIF or WebP image: its size in pixels, and its resolution in dots per
//!   inch where the file states one, a PNG file in its `pHYs` chunk, a JPEG file in its
//!   JFIF header or else in its EXIF data. A GIF file cannot state a resolution, and the
//!   inspector reads none from a WebP file. The resolution is rounded to the nearest 1/128
//!   dot per inch, and the horizontal and vertical resolutions must be equal (to a
//!   hundredth of a dot per inch). Where no resolution is stated, the library assumes 96
//!   dots per inch and reports a Warning;
//! - of an SVG drawing: its size under the web's rules (CSS), read from its root element's
//!   `width`, `height` and `viewBox` (see below);
//! - of a PDF file: the media box of its first page, scaled by the page's user unit, in
//!   points.
//!
//! The size of an SVG drawing is its physical size, read by the rules of the web's
//! standards (CSS). An SVG **pixel** is 1/96 inch, the pixel of those standards, unless
//! the setting
//! [`svg_pixels_per_inch`](graphics_files::GraphicsFilesConfig::svg_pixels_per_inch)
//! gives another number of pixels in an inch. Each of `width` and `height` is read as
//! follows:
//!
//! - a positive number followed by `px` (one pixel), `pt` (1/72 inch), `pc` (12 points),
//!   `in`, `cm` or `mm`, or by no unit, which is read as pixels; spaces are allowed before
//!   the number, not after. The size is given in the unit written where the
//!   library has that unit (`pt`, `in`, `cm`, `mm`), and in points for pixels and picas;
//! - a positive percentage is that share of the same dimension of the `viewBox`, whose
//!   numbers are pixels; a dimension that is not given, or is `auto`, is the whole of it.
//!   With only one dimension given, the other is thus the `viewBox`'s, as `usvg`, the SVG
//!   reader of the crates `svg2pdf` and `resvg`, sizes a drawing (a browser gives it from
//!   the drawing's proportions).
//!
//! The `viewBox` is four numbers separated by spaces, commas or both, the last two, its
//! width and height, positive. No size is read, and the inspector reports an error, where
//! a dimension is none of these forms (a number that is not positive, a size that `usvg`
//! also refuses, or a number followed by a unit with no fixed size, such as `em`, among
//! them), or where it needs the `viewBox` and the drawing has none, or none of this form.
//!
//! # Converting an image
//!
//! The feature `graphics-files` contributes these converters, in this order:
//!
//! - [`RasterConverter`], named `raster`, turns a PNG, JPEG, GIF or WebP image into a PNG
//!   image in the program's own code; of an animated image, it converts the first frame;
//! - [`Svg2PdfConverter`], named `svg2pdf` (cargo feature `svg2pdf`), turns an SVG drawing
//!   into a PDF file in the program's own code, with the crate `svg2pdf`: the drawing stays
//!   vector graphics, its text stays text, and the page has the size that the inspector
//!   reads from the drawing, where it reads one;
//! - [`ResvgConverter`], named `resvg` (cargo feature `resvg`), turns an SVG drawing into a
//!   PNG image in the program's own code, with the crate `resvg`: one pixel per SVG pixel,
//!   or the conversion rule's `dpi` pixels per inch;
//! - [`MagickConverter`], named `magick` (cargo feature `magick`), turns an image of any
//!   format into any other by running ImageMagick's program `magick`, which must be installed
//!   on the machine. The feature `graphics-files` contributes this converter only when the
//!   host adds it with
//!   [`GraphicsFilesFeature::with_magick`](graphics_files::GraphicsFilesFeature::with_magick),
//!   as the package `std` does ([`crate::stdpkg::factory`]). Contributed last, it converts
//!   every pair of formats that the converters before it do not offer, such as a PDF drawing
//!   into a PNG image, an SVG drawing into a PDF file where the host is built without the
//!   cargo feature `svg2pdf`, and an SVG drawing into a PNG image where it is built without
//!   the cargo feature `resvg`.
//!
//! The conversion rules of each output, a setting of the library's `graphics` feature,
//! say which image is converted into which format. The library also chooses the converter
//! for a rule: the first converter that the rule's `via` list allows (every converter,
//! where the list is empty) and that offers the rule's pair of formats, the converters
//! taken with those of the feature placed last in the feature order first, each feature's
//! in the order it contributed them, and the host's last
//! ([`Services::services_by_precedence_named`](flm_core::core::services::Services::services_by_precedence_named),
//! [`choose_converter`](flm_core::stdlib::features::graphics::choose_converter)). A
//! rule selects one of these converters by writing its name, `raster`, `svg2pdf`, `resvg`
//! or `magick`, in `via`.
//!
//! # Map of the items
//!
//! - [`FileResolver`], [`media_type_of`], [`UNKNOWN_MEDIA_TYPE`]: the graphics resolver.
//! - [`FileInspector`]: the inspector.
//! - [`RasterConverter`], [`RASTER_CONVERTER`], [`Svg2PdfConverter`],
//!   [`SVG2PDF_CONVERTER`], [`ResvgConverter`], [`RESVG_CONVERTER`], [`MagickConverter`],
//!   [`MAGICK_CONVERTER`]: the converters.
//! - [`graphics_files`]: the feature `graphics-files`, which contributes these services to a
//!   registry.
//!
//! [`GraphicsResolver`]: flm_core::stdlib::features::graphics::GraphicsResolver
//! [`GraphicsInspector`]: flm_core::stdlib::features::graphics::GraphicsInspector
//! [`GraphicsConverter`]: flm_core::stdlib::features::graphics::GraphicsConverter

pub mod graphics_files;
mod inspect;
#[cfg(feature = "magick")]
mod magick;
mod raster;
mod resolve;
#[cfg(feature = "resvg")]
mod resvg;
#[cfg(any(feature = "svg2pdf", feature = "resvg"))]
mod svg;
#[cfg(feature = "svg2pdf")]
mod svg2pdf;

pub(crate) use inspect::CSS_PIXELS_PER_INCH;
pub use inspect::FileInspector;
#[cfg(feature = "magick")]
pub use magick::{MAGICK_CONVERTER, MagickConverter};
pub use raster::{RASTER_CONVERTER, RasterConverter};
pub use resolve::{FileResolver, UNKNOWN_MEDIA_TYPE, media_type_of};
#[cfg(feature = "resvg")]
pub use self::resvg::{RESVG_CONVERTER, ResvgConverter};
#[cfg(feature = "svg2pdf")]
pub use self::svg2pdf::{SVG2PDF_CONVERTER, Svg2PdfConverter};
