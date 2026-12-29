//! The host's converter of an SVG drawing into a PNG image with the crate `resvg` (cargo
//! feature `resvg`).

use std::num::NonZeroU32;

use flm_core::progress::Scope;
use flm_core::stdlib::features::graphics::{ConversionRequest, GraphicsConvertError, GraphicsConverter, ImageFormat};
use resvg::tiny_skia::{Color, Pixmap, Transform};

use super::inspect::CSS_PIXELS_PER_INCH;
use super::svg::{SvgReader, pixel_size};

/// The converter's name, `resvg`, by which the `via` list of a conversion rule refers to
/// it.
pub const RESVG_CONVERTER: &str = "resvg";

/// The converter named [`RESVG_CONVERTER`] (cargo feature `resvg`): it turns an SVG drawing
/// into a PNG image in the program's own code, with the crate `resvg`.
///
/// **What it makes.** The drawing drawn into pixels: one pixel per SVG pixel where the
/// conversion rule gives no `dpi`, and the rule's `dpi` pixels per inch where it gives one,
/// an inch being as many SVG pixels as
/// [`GraphicsFilesConfig::svg_pixels_per_inch`](crate::graphics::graphics_files::GraphicsFilesConfig::svg_pixels_per_inch)
/// says. The image's size in pixels is the drawing's size times that resolution, rounded
/// up, and at least one pixel each way; the drawing's size is the size that the inspector
/// reads ([`FileInspector`](super::FileInspector)), where it reads one. A drawing whose
/// image would have more than 100 million pixels is not converted: the conversion fails.
/// The PNG image states no resolution.
///
/// **Background.** The drawing's background stays transparent, unless the rule's
/// `transparent_bg` is `false`, which fills it in white.
///
/// **How it reads the drawing.** A text is laid out with the machine's fonts, loaded at the
/// first drawing that has a text and kept for the rest of the process: the result of a
/// drawing with text depends on the fonts installed. The converter is given the drawing's
/// content, not its file, so an image that the drawing refers to by a path or an address is
/// not read, and the conversion fails with an error that names it; an image embedded in the
/// drawing as a `data:` address is drawn. The drawing is read with the crate `usvg`, the
/// reader of `resvg`: content that `usvg` cannot read is an error with `usvg`'s reason.
///
/// **What it keeps.** Nothing.
///
/// # Examples
///
/// ```
/// use std::num::NonZeroU32;
///
/// use flm_core::stdlib::features::graphics::{GraphicsConverter, ImageFormat};
/// use flm_host::graphics::ResvgConverter;
///
/// // For drawings made by a program that counts 72 pixels to the inch.
/// let resvg = ResvgConverter::new(NonZeroU32::new(72).unwrap());
/// assert_eq!(resvg.name(), "resvg");
/// assert!(resvg.offers(ImageFormat::Svg, ImageFormat::Png));
/// assert!(!resvg.offers(ImageFormat::Svg, ImageFormat::Pdf));
/// // The default counts 96, as the web's standards do.
/// assert_eq!(ResvgConverter::default(), ResvgConverter::new(NonZeroU32::new(96).unwrap()));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResvgConverter {
    svg: SvgReader,
}

impl ResvgConverter {
    /// Returns the converter that reads an SVG drawing with `svg_pixels_per_inch` SVG pixels
    /// in an inch: the size of the unit `px`, of a number written with no unit and of the
    /// numbers of a `viewBox`
    /// ([`GraphicsFilesConfig::svg_pixels_per_inch`](crate::graphics::graphics_files::GraphicsFilesConfig::svg_pixels_per_inch)).
    pub fn new(svg_pixels_per_inch: NonZeroU32) -> ResvgConverter {
        ResvgConverter { svg: SvgReader::new(svg_pixels_per_inch) }
    }
}

impl Default for ResvgConverter {
    /// Returns the converter that reads an SVG drawing with 96 SVG pixels in an inch, the
    /// pixel of the web's standards (CSS).
    fn default() -> ResvgConverter {
        ResvgConverter::new(CSS_PIXELS_PER_INCH)
    }
}

impl GraphicsConverter for ResvgConverter {
    fn name(&self) -> &str {
        RESVG_CONVERTER
    }

    fn offers(&self, from: ImageFormat, to: ImageFormat) -> bool {
        (from, to) == (ImageFormat::Svg, ImageFormat::Png)
    }

    fn convert(&self, request: &ConversionRequest<'_>, _progress: &Scope) -> Result<Vec<u8>, GraphicsConvertError> {
        if !self.offers(request.from, request.to) {
            return Err(GraphicsConvertError::new(format!(
                "this converter turns only an SVG drawing into a PNG image, not {} into {}",
                request.from, request.to
            )));
        }
        let tree = self.svg.read(request.content)?;
        // The image's pixels per SVG pixel.
        let scale = match request.options.dpi {
            Some(dpi) => f64::from(dpi) / f64::from(self.svg.pixels_per_inch()),
            None => 1.0,
        };
        let (width, height) = pixel_size(&tree, scale)?;
        // `Pixmap::new` refuses only a side of zero pixels or a row of more than `i32::MAX`
        // bytes; each side here is from 1 to 100 million pixels.
        let mut pixmap = Pixmap::new(width, height).expect("each side from 1 to 100 million pixels");
        if request.options.transparent_bg == Some(false) {
            pixmap.fill(Color::WHITE);
        }
        resvg::render(&tree, Transform::from_scale(scale as f32, scale as f32), &mut pixmap.as_mut());
        pixmap.encode_png().map_err(|error| GraphicsConvertError::new(error.to_string()))
    }
}
