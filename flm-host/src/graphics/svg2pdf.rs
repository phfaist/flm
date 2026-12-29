//! The host's converter of an SVG drawing into a PDF file with the crate `svg2pdf` (cargo
//! feature `svg2pdf`).

use std::num::NonZeroU32;

use flm_core::progress::Scope;
use flm_core::stdlib::features::graphics::{ConversionRequest, GraphicsConvertError, GraphicsConverter, ImageFormat};

use super::inspect::CSS_PIXELS_PER_INCH;
use super::svg::{SvgReader, pixel_size};

/// The converter's name, `svg2pdf`, by which the `via` list of a conversion rule refers to
/// it.
pub const SVG2PDF_CONVERTER: &str = "svg2pdf";

/// The converter named [`SVG2PDF_CONVERTER`] (cargo feature `svg2pdf`): it turns an SVG
/// drawing into a PDF file of one page in the program's own code, with the crate `svg2pdf`.
///
/// **What it makes.** The drawing stays vector graphics and its text stays text, the fonts
/// it uses embedded; only the effects that PDF cannot express, such as a blur, are drawn
/// into pixels. The page has the size that the inspector reads from the drawing
/// ([`FileInspector`](super::FileInspector)), where it reads one, both reading it with the
/// same number of SVG pixels in an inch
/// ([`GraphicsFilesConfig::svg_pixels_per_inch`](crate::graphics::graphics_files::GraphicsFilesConfig::svg_pixels_per_inch)),
/// so that the LaTeX outputs, which write the size read, show the page unstretched.
///
/// **How it reads the drawing.** A text is laid out with the machine's fonts, loaded at the
/// first drawing that has a text and kept for the rest of the process: the result of a
/// drawing with text depends on the fonts installed. The converter is given the drawing's
/// content, not its file, so an image that the drawing refers to by a path or an address is
/// not read, and the conversion fails with an error that names it; an image embedded in the
/// drawing as a `data:` address is drawn. The drawing is read with the crate `usvg`, the
/// reader of `svg2pdf`: content that `usvg` cannot read is an error with `usvg`'s reason.
///
/// **Options.** Of the conversion rule's options
/// ([`ConversionOptions`](flm_core::stdlib::features::graphics::ConversionOptions)), `dpi`
/// is the resolution at which the effects drawn into pixels are drawn; where it is not
/// given, they are drawn at 1.5 times the SVG pixels per inch (144 dots per inch with 96
/// pixels per inch). Where it is given, a drawing that would have more than 100 million
/// pixels drawn whole at that resolution is not converted, as by the converter `resvg`: the
/// conversion fails. The crate `svg2pdf` puts no bound on the memory that the effects drawn
/// into pixels take. `transparent_bg` changes nothing: the drawing is not drawn on a
/// background.
///
/// **What it keeps.** Nothing: the conversion takes milliseconds.
///
/// # Examples
///
/// ```
/// use std::num::NonZeroU32;
///
/// use flm_core::stdlib::features::graphics::{GraphicsConverter, ImageFormat};
/// use flm_host::graphics::Svg2PdfConverter;
///
/// // For drawings made by a program that counts 72 pixels to the inch.
/// let svg2pdf = Svg2PdfConverter::new(NonZeroU32::new(72).unwrap());
/// assert_eq!(svg2pdf.name(), "svg2pdf");
/// assert!(svg2pdf.offers(ImageFormat::Svg, ImageFormat::Pdf));
/// assert!(!svg2pdf.offers(ImageFormat::Svg, ImageFormat::Png));
/// // The default counts 96, as the web's standards do.
/// assert_eq!(Svg2PdfConverter::default(), Svg2PdfConverter::new(NonZeroU32::new(96).unwrap()));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Svg2PdfConverter {
    svg: SvgReader,
}

impl Svg2PdfConverter {
    /// Returns the converter that reads an SVG drawing with `svg_pixels_per_inch` SVG pixels
    /// in an inch: the size of the unit `px`, of a number written with no unit and of the
    /// numbers of a `viewBox`
    /// ([`GraphicsFilesConfig::svg_pixels_per_inch`](crate::graphics::graphics_files::GraphicsFilesConfig::svg_pixels_per_inch)).
    pub fn new(svg_pixels_per_inch: NonZeroU32) -> Svg2PdfConverter {
        Svg2PdfConverter { svg: SvgReader::new(svg_pixels_per_inch) }
    }
}

impl Default for Svg2PdfConverter {
    /// Returns the converter that reads an SVG drawing with 96 SVG pixels in an inch, the
    /// pixel of the web's standards (CSS).
    fn default() -> Svg2PdfConverter {
        Svg2PdfConverter::new(CSS_PIXELS_PER_INCH)
    }
}

impl GraphicsConverter for Svg2PdfConverter {
    fn name(&self) -> &str {
        SVG2PDF_CONVERTER
    }

    fn offers(&self, from: ImageFormat, to: ImageFormat) -> bool {
        (from, to) == (ImageFormat::Svg, ImageFormat::Pdf)
    }

    fn convert(&self, request: &ConversionRequest<'_>, _progress: &Scope) -> Result<Vec<u8>, GraphicsConvertError> {
        if !self.offers(request.from, request.to) {
            return Err(GraphicsConvertError::new(format!(
                "this converter turns only an SVG drawing into a PDF file, not {} into {}",
                request.from, request.to
            )));
        }
        let tree = self.svg.read(request.content)?;
        let pixels_per_inch = self.svg.pixels_per_inch();
        let mut conversion = svg2pdf::ConversionOptions::default();
        if let Some(dpi) = request.options.dpi {
            let scale = f64::from(dpi) / f64::from(pixels_per_inch);
            // `svg2pdf` puts no bound on the memory of the effects it draws into pixels: the
            // whole drawing drawn at `dpi` is held to the converters' bound on pixels.
            pixel_size(&tree, scale)?;
            conversion.raster_scale = scale as f32;
        }
        let page = svg2pdf::PageOptions { dpi: pixels_per_inch };
        svg2pdf::to_pdf(&tree, conversion, page).map_err(|error| GraphicsConvertError::new(error.to_string()))
    }
}
