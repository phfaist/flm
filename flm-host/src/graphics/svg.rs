//! Reading an SVG drawing for conversion (cargo features `svg2pdf` and `resvg`): the one
//! place that makes the tree of the crate `usvg` from a drawing's content, for the
//! converters that read SVG drawings in the program's own code, and the bound on the pixels
//! that they draw a drawing into.

use std::num::NonZeroU32;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use flm_core::stdlib::features::graphics::GraphicsConvertError;
use usvg::fontdb::Database;

/// The most pixels that a converter draws a drawing into: 100 million, 400 MB of pixels in
/// memory.
const MAX_PIXELS: f64 = 100_000_000.0;

/// Returns the size in pixels, width and height, of the drawing `tree` drawn at `scale`
/// pixels per SVG pixel: its size in SVG pixels times `scale`, each side rounded up and at
/// least one pixel.
///
/// # Errors
///
/// Returns an error where that size has more than [`MAX_PIXELS`] pixels; a converter
/// calls this before it allocates pixels.
pub(crate) fn pixel_size(tree: &usvg::Tree, scale: f64) -> Result<(u32, u32), GraphicsConvertError> {
    let size = tree.size();
    let width = (f64::from(size.width()) * scale).ceil().max(1.0);
    let height = (f64::from(size.height()) * scale).ceil().max(1.0);
    if width * height > MAX_PIXELS {
        return Err(GraphicsConvertError::new(format!(
            "image too large ({width} × {height} pixels, at most {MAX_PIXELS})"
        )));
    }
    // Both sides are at most `MAX_PIXELS`, so they fit in a `u32`.
    Ok((width as u32, height as u32))
}

/// How a converter reads an SVG drawing: with a number of SVG pixels in an inch
/// ([`GraphicsFilesConfig::svg_pixels_per_inch`](crate::graphics::graphics_files::GraphicsFilesConfig::svg_pixels_per_inch)).
///
/// - The pixels per inch size the unit `px`, a number written with no unit and the numbers
///   of the `viewBox`, as the inspector reads them ([`super::FileInspector`]), so that the
///   drawing read has the size that the inspector reads.
/// - A text is laid out with the machine's fonts, loaded at the first drawing that has a
///   text and shared by every later one, in every converter, for the rest of the process.
///   The result of a drawing with text thus depends on the fonts installed.
/// - An image that the drawing refers to by a path or an address is not read: the
///   converter is given the drawing's content, not its file. Such a drawing is an error
///   that names each reference. An image embedded in the drawing as a `data:` address is
///   read; a `data:` address that `usvg` cannot read is an error that does not quote the
///   address, which may be a long encoded image.
/// - Content that `usvg` cannot read is an error with `usvg`'s reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SvgReader {
    pixels_per_inch: NonZeroU32,
}

impl SvgReader {
    /// Returns the reader of drawings with `pixels_per_inch` SVG pixels in an inch.
    pub(crate) fn new(pixels_per_inch: NonZeroU32) -> SvgReader {
        SvgReader { pixels_per_inch }
    }

    /// Returns the number of SVG pixels in an inch, as `usvg` and the crates drawing its
    /// trees take it.
    pub(crate) fn pixels_per_inch(self) -> f32 {
        self.pixels_per_inch.get() as f32
    }

    /// Returns the tree of the drawing `content`.
    ///
    /// # Errors
    ///
    /// Returns the reason that `usvg` gives where it cannot read the content. Returns an
    /// error where the drawing refers to images by a path or an address, naming each
    /// reference, or where it has `data:` addresses of images that `usvg` cannot read,
    /// quoting none of them; one error states both.
    pub(crate) fn read(self, content: &[u8]) -> Result<usvg::Tree, GraphicsConvertError> {
        let references = Mutex::new(Vec::new());
        let tree = usvg::Tree::from_data(content, &self.options(&references))
            .map_err(|error| GraphicsConvertError::new(error.to_string()))?;
        let references = references.into_inner().unwrap_or_else(PoisonError::into_inner);
        let (invalid, files): (Vec<String>, Vec<String>) =
            references.into_iter().partition(|reference| is_data_address(reference));
        let files = match &files[..] {
            [] => None,
            [file] => Some(format!("image ‘{file}’ must be embedded in the drawing as a ‘data:’ address")),
            _ => Some(format!(
                "images ‘{}’ must be embedded in the drawing as ‘data:’ addresses",
                files.join("’, ‘")
            )),
        };
        let invalid = match invalid.len() {
            0 => None,
            1 => Some("invalid ‘data:’ address of an image in the drawing"),
            _ => Some("invalid ‘data:’ addresses of images in the drawing"),
        };
        match (files, invalid) {
            (None, None) => Ok(tree),
            (Some(files), None) => Err(GraphicsConvertError::new(files)),
            (None, Some(invalid)) => Err(GraphicsConvertError::new(invalid)),
            (Some(files), Some(invalid)) => Err(GraphicsConvertError::new(format!("{files}; {invalid}"))),
        }
    }

    /// Returns the options of `usvg` with which a drawing is read: the pixels per inch, the
    /// machine's fonts, and the references to images that `usvg` does not read added to
    /// `references`: the paths, the addresses, and the `data:` addresses that it cannot
    /// read.
    fn options(self, references: &Mutex<Vec<String>>) -> usvg::Options<'_> {
        usvg::Options {
            dpi: self.pixels_per_inch(),
            image_href_resolver: usvg::ImageHrefResolver {
                resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
                resolve_string: Box::new(|reference, _| {
                    references.lock().unwrap_or_else(PoisonError::into_inner).push(reference.to_string());
                    None
                }),
            },
            font_resolver: font_resolver(),
            ..usvg::Options::default()
        }
    }
}

/// Returns whether `reference`, a reference to an image that `usvg` does not read, is a
/// `data:` address: whether it begins with `data:`, letter case ignored, after any spaces
/// and control characters, as `usvg` reads an address.
fn is_data_address(reference: &str) -> bool {
    reference
        .trim_start_matches(|character: char| character <= ' ')
        .get(..5)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("data:"))
}

/// Returns the font resolver of `usvg`'s default choices, over the machine's fonts
/// (`with_machine_fonts`).
fn font_resolver() -> usvg::FontResolver<'static> {
    let select_font = usvg::FontResolver::default_font_selector();
    let select_fallback = usvg::FontResolver::default_fallback_selector();
    usvg::FontResolver {
        select_font: Box::new(move |font, fonts| {
            with_machine_fonts(fonts);
            select_font(font, fonts)
        }),
        select_fallback: Box::new(move |character, used, fonts| {
            with_machine_fonts(fonts);
            select_fallback(character, used, fonts)
        }),
    }
}

/// Gives `fonts`, the fonts of the drawing being read, the machine's fonts where it has
/// none. The machine's fonts are loaded at the first call, once per process, and shared by
/// every drawing read after it.
fn with_machine_fonts(fonts: &mut Arc<Database>) {
    static MACHINE_FONTS: OnceLock<Arc<Database>> = OnceLock::new();
    if fonts.is_empty() {
        let machine = MACHINE_FONTS.get_or_init(|| {
            let mut machine = Database::new();
            machine.load_system_fonts();
            Arc::new(machine)
        });
        *fonts = Arc::clone(machine);
    }
}
