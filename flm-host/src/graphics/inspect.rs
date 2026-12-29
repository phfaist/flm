//! The host's inspector: what an image file states about its size, read from the content
//! that the graphics resolver read.

use std::io::Cursor;
use std::num::NonZeroU32;

use flm_core::stdlib::backends::pres::{I48F16, Length, LengthUnit};
use flm_core::stdlib::features::graphics::{
    Dimensions, GraphicsInspectError, GraphicsInspectRequest, GraphicsInspectedInformation, GraphicsInspector,
    ImageFormat, PixelSize,
};

/// The number of pixels in an inch under the web's standards (CSS), 96: the default number
/// of SVG pixels in an inch.
pub(crate) const CSS_PIXELS_PER_INCH: NonZeroU32 = NonZeroU32::new(96).unwrap();

/// The host's inspector: it reads the size of a PNG, JPEG, GIF or WebP image, of an SVG
/// drawing and of a PDF file's first page, from the content that the graphics resolver
/// read. See the [module
/// documentation](super#what-the-inspector-reads-from-an-image-file).
///
/// It needs that content: where no graphics resolver is registered, it reports for every
/// image that the content cannot be read.
///
/// # Examples
///
/// ```
/// use std::num::NonZeroU32;
///
/// use flm_host::graphics::FileInspector;
///
/// // For drawings made by a program that counts 72 pixels to the inch.
/// let inspector = FileInspector::new(NonZeroU32::new(72).unwrap());
/// // The default counts 96, as the web's standards do.
/// assert_eq!(FileInspector::default(), FileInspector::new(NonZeroU32::new(96).unwrap()));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileInspector {
    svg_pixels_per_inch: NonZeroU32,
}

impl FileInspector {
    /// Returns the inspector that reads an SVG drawing with `svg_pixels_per_inch` SVG pixels
    /// in an inch: the size of the unit `px`, of a number written with no unit and of the
    /// numbers of a `viewBox`
    /// ([`GraphicsFilesConfig::svg_pixels_per_inch`](crate::graphics::graphics_files::GraphicsFilesConfig::svg_pixels_per_inch)).
    pub fn new(svg_pixels_per_inch: NonZeroU32) -> FileInspector {
        FileInspector { svg_pixels_per_inch }
    }
}

impl Default for FileInspector {
    /// Returns the inspector that reads an SVG drawing with 96 SVG pixels in an inch, the
    /// pixel of the web's standards (CSS).
    fn default() -> FileInspector {
        FileInspector::new(CSS_PIXELS_PER_INCH)
    }
}

impl GraphicsInspector for FileInspector {
    fn inspect(&self, request: &GraphicsInspectRequest) -> Result<GraphicsInspectedInformation, GraphicsInspectError> {
        let Some(resolved) = &request.resolved else {
            return Err(GraphicsInspectError::new(
                "its content must be read to measure it, and the program provides no way to read image files",
            ));
        };
        let content = &resolved.content[..];
        match resolved.file.format() {
            Some(format @ (ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif | ImageFormat::Webp)) => {
                raster(content, format)
            }
            Some(ImageFormat::Svg) => svg(content, self.svg_pixels_per_inch),
            Some(ImageFormat::Pdf) => pdf(content),
            None => Err(GraphicsInspectError::new(
                "it must be a PNG, JPEG, GIF or WebP image, an SVG drawing or a PDF file",
            )),
        }
    }
}

/// Returns what a raster image states: its size in pixels, read by the crate `image`, and
/// the resolution that its file states, in dots per inch.
fn raster(content: &[u8], format: ImageFormat) -> Result<GraphicsInspectedInformation, GraphicsInspectError> {
    let kind = match format {
        ImageFormat::Png => image::ImageFormat::Png,
        ImageFormat::Jpeg => image::ImageFormat::Jpeg,
        ImageFormat::Gif => image::ImageFormat::Gif,
        _ => image::ImageFormat::WebP,
    };
    let reader = image::ImageReader::with_format(Cursor::new(content), kind);
    let (width, height) = reader.into_dimensions().map_err(|error| GraphicsInspectError::new(error.to_string()))?;
    let dpi = match format {
        ImageFormat::Png => png_resolution(content)?,
        ImageFormat::Jpeg => jpeg_resolution(content)?,
        // A GIF file cannot state a resolution; a WebP file states none the host reads.
        _ => None,
    };
    Ok(GraphicsInspectedInformation::Raster { dpi, size: PixelSize { width, height }, physical_dimensions: None })
}

/// Returns the resolution `dpi` as the inspector reports it: rounded to the nearest 1/128
/// dot per inch, so that a resolution stated per meter (3780 dots per meter, 96.012 dots
/// per inch) gives the size an author expects.
fn rounded_dpi(dpi: f64) -> I48F16 {
    // 1/128 is 2^-7; the answer's sixteen fractional bits hold it exactly.
    I48F16::from_bits(((dpi * 128.0).round() as i64) << 9)
}

/// Returns one resolution from the two that a file states for its two directions, which
/// must be equal to a hundredth of a dot per inch.
fn one_resolution(x: f64, y: f64) -> Result<Option<I48F16>, GraphicsInspectError> {
    if (x - y).abs() > 1e-2 {
        return Err(GraphicsInspectError::new(format!(
            "its horizontal and vertical resolutions must be equal, and are {x} and {y} dots per inch"
        )));
    }
    Ok(Some(rounded_dpi(x)))
}

/// Returns the resolution that a PNG file states in its `pHYs` chunk, where the chunk
/// states one in dots per meter; a chunk that states only the aspect of a pixel gives
/// none.
fn png_resolution(content: &[u8]) -> Result<Option<I48F16>, GraphicsInspectError> {
    let reader = png::Decoder::new(Cursor::new(content))
        .read_info()
        .map_err(|error| GraphicsInspectError::new(error.to_string()))?;
    match reader.info().pixel_dims {
        Some(png::PixelDimensions { xppu, yppu, unit: png::Unit::Meter }) => {
            one_resolution(f64::from(xppu) * 0.0254, f64::from(yppu) * 0.0254)
        }
        _ => Ok(None),
    }
}

/// Returns the resolution that a JPEG file states: in its JFIF header, in dots per inch or
/// per centimeter; else in its EXIF data, where both the resolution and its unit are
/// given.
fn jpeg_resolution(content: &[u8]) -> Result<Option<I48F16>, GraphicsInspectError> {
    if let Some((unit, x, y)) = jfif_density(content) {
        let per_inch = match unit {
            1 => Some(1.0),
            2 => Some(2.54),
            // 0: the numbers give the aspect of a pixel only.
            _ => None,
        };
        if let Some(factor) = per_inch {
            return one_resolution(f64::from(x) * factor, f64::from(y) * factor);
        }
    }
    Ok(exif_resolution(content).map(rounded_dpi))
}

/// Returns the density that a JPEG file's JFIF segment (`APP0`, `JFIF\0`) states: its
/// unit, and the horizontal and vertical densities. None of the crates that the host uses
/// gives this density to the host, and it is a fixed header at the start of the file.
fn jfif_density(content: &[u8]) -> Option<(u8, u16, u16)> {
    // The start-of-image marker, then segments: a marker `FF xx` and a length in two
    // bytes that counts itself. The JFIF segment comes first when there is one.
    let rest = content.strip_prefix(&[0xFF, 0xD8])?;
    let (marker, rest) = rest.split_at_checked(2)?;
    if marker != [0xFF, 0xE0] {
        return None;
    }
    let length = usize::from(u16::from_be_bytes([*rest.first()?, *rest.get(1)?]));
    let segment = rest.get(2..length)?;
    let fields = segment.strip_prefix(b"JFIF\0")?;
    // Version (two bytes), unit, horizontal density, vertical density.
    let unit = *fields.get(2)?;
    let x = u16::from_be_bytes([*fields.get(3)?, *fields.get(4)?]);
    let y = u16::from_be_bytes([*fields.get(5)?, *fields.get(6)?]);
    Some((unit, x, y))
}

/// Returns the horizontal resolution that a JPEG file's EXIF data states, in dots per
/// inch, where the data gives both the resolution and its unit (inches, or centimeters).
fn exif_resolution(content: &[u8]) -> Option<f64> {
    let exif = exif::Reader::new().read_from_container(&mut Cursor::new(content)).ok()?;
    let unit = exif.get_field(exif::Tag::ResolutionUnit, exif::In::PRIMARY)?.value.get_uint(0)?;
    let exif::Value::Rational(ref resolution) = exif.get_field(exif::Tag::XResolution, exif::In::PRIMARY)?.value
    else {
        return None;
    };
    let resolution = resolution.first()?;
    if resolution.denom == 0 {
        return None;
    }
    let dpi = resolution.to_f64();
    Some(if unit == 3 { dpi * 2.54 } else { dpi })
}

/// Returns what an SVG drawing states: the size that its root element's `width`,
/// `height` and `viewBox` give, `pixels_per_inch` SVG pixels making an inch (see the
/// [module documentation](super#what-the-inspector-reads-from-an-image-file)).
fn svg(content: &[u8], pixels_per_inch: NonZeroU32) -> Result<GraphicsInspectedInformation, GraphicsInspectError> {
    let text = std::str::from_utf8(content)
        .map_err(|_| GraphicsInspectError::new("the SVG drawing must be text encoded as UTF-8"))?;
    let document = roxmltree::Document::parse(text).map_err(|error| GraphicsInspectError::new(error.to_string()))?;
    let root = document.root_element();
    let pixels_per_inch = f64::from(pixels_per_inch.get());
    let length = |name: &str, view_box_side: fn((f64, f64)) -> f64| {
        let written = root.attribute(name);
        let share = match written {
            // A dimension not given is the whole of the `viewBox`'s.
            None => 1.0,
            Some(written) => match svg_dimension(written, pixels_per_inch) {
                Some(SvgDimension::Length(amount, unit)) => return svg_length(amount, unit),
                Some(SvgDimension::ShareOfViewBox(share)) => share,
                None => {
                    return Err(GraphicsInspectError::new(format!(
                        "invalid ‘{name}’ ‘{written}’ of the SVG drawing (accepted: a positive number followed \
                         by ‘px’, ‘pt’, ‘pc’, ‘in’, ‘cm’, ‘mm’ or no unit; a positive percentage; ‘auto’)"
                    )));
                }
            },
        };
        let view_box = root.attribute("viewBox").ok_or_else(|| {
            GraphicsInspectError::new(match written {
                Some(written) => format!("missing ‘viewBox’ in the SVG drawing (required by ‘{name}’ ‘{written}’)"),
                None => format!("missing ‘viewBox’ and ‘{name}’ in the SVG drawing"),
            })
        })?;
        let view_box = svg_view_box(view_box).ok_or_else(|| {
            GraphicsInspectError::new(format!(
                "invalid ‘viewBox’ ‘{view_box}’ of the SVG drawing (accepted: four numbers, the last two positive)"
            ))
        })?;
        svg_length(share * view_box_side(view_box) * 72.0 / pixels_per_inch, LengthUnit::Points)
    };
    let physical_dimensions =
        Dimensions { width: length("width", |(width, _)| width)?, height: length("height", |(_, height)| height)? };
    Ok(GraphicsInspectedInformation::Vector { physical_dimensions })
}

/// One dimension of an SVG drawing, as its root element's `width` or `height` states it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum SvgDimension {
    /// An amount of one of the library's units.
    Length(f64, LengthUnit),
    /// A share of the `viewBox`'s dimension: a percentage, or the whole for `auto`.
    ShareOfViewBox(f64),
}

/// Returns the dimension that `written`, an SVG root element's `width` or `height`, states,
/// `pixels_per_inch` SVG pixels making an inch: a positive number followed by `px`, `pt`,
/// `pc`, `in`, `cm`, `mm` or by no unit (pixels), a positive percentage, or `auto`; spaces
/// before it are skipped, and nothing may follow it. Each length is in the unit that it is
/// written in where the library has that unit: pixels and picas are given in points.
fn svg_dimension(written: &str, pixels_per_inch: f64) -> Option<SvgDimension> {
    let written = written.trim_ascii_start();
    if written.eq_ignore_ascii_case("auto") {
        return Some(SvgDimension::ShareOfViewBox(1.0));
    }
    let split = written.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-')));
    let (number, unit) = written.split_at(split.unwrap_or(written.len()));
    let number = number.parse::<f64>().ok().filter(|number| number.is_finite() && *number > 0.0)?;
    let (amount, unit) = match unit {
        "%" => return Some(SvgDimension::ShareOfViewBox(number / 100.0)),
        "" | "px" => (number * 72.0 / pixels_per_inch, LengthUnit::Points),
        "pt" => (number, LengthUnit::Points),
        "pc" => (number * 12.0, LengthUnit::Points),
        "in" => (number, LengthUnit::Inches),
        "cm" => (number, LengthUnit::Centimeters),
        "mm" => (number, LengthUnit::Millimeters),
        _ => return None,
    };
    Some(SvgDimension::Length(amount, unit))
}

/// Returns the width and the height that `written`, an SVG root element's `viewBox`,
/// states: four numbers separated by spaces, commas or both, the last two positive.
fn svg_view_box(written: &str) -> Option<(f64, f64)> {
    let numbers: Vec<f64> = written
        .split(|c: char| c == ',' || c.is_ascii_whitespace())
        .filter(|number| !number.is_empty())
        .map(|number| number.parse::<f64>().ok().filter(|number| number.is_finite()))
        .collect::<Option<_>>()?;
    match numbers[..] {
        [_, _, width, height] if width > 0.0 && height > 0.0 => Some((width, height)),
        _ => None,
    }
}

/// Returns the length of `amount` of `unit`, an SVG drawing's dimension.
fn svg_length(amount: f64, unit: LengthUnit) -> Result<Length, GraphicsInspectError> {
    I48F16::checked_from_num(amount)
        .map(|amount| Length::new(amount, unit))
        .ok_or_else(|| GraphicsInspectError::new("the SVG drawing's size is too large"))
}

/// Returns what a PDF file states: the size of its first page, the page's media box
/// scaled by its user unit, in points.
fn pdf(content: &[u8]) -> Result<GraphicsInspectedInformation, GraphicsInspectError> {
    let document = lopdf::Document::load_mem(content).map_err(|error| GraphicsInspectError::new(error.to_string()))?;
    let page = *document
        .get_pages()
        .values()
        .next()
        .ok_or_else(|| GraphicsInspectError::new("the PDF file must have a page"))?;
    let unreadable = |error: lopdf::Error| GraphicsInspectError::new(format!("its first page cannot be read: {error}"));
    let page_dictionary = document.get_dictionary(page).map_err(unreadable)?;
    let user_unit = match page_dictionary.get(b"UserUnit") {
        Ok(unit) => number(unit).ok_or_else(|| GraphicsInspectError::new("the first page's user unit must be a number"))?,
        Err(_) => 1.0,
    };
    // The media box may be stated by the page, or inherited from the page tree above it. The
    // climb stops at a dictionary already visited, so that a page tree whose parents loop is
    // answered like a page with no media box rather than climbed forever.
    let no_media_box = || GraphicsInspectError::new("the PDF file's first page must state its media box");
    let mut visited = std::collections::HashSet::from([page]);
    let mut dictionary = page_dictionary;
    let media_box = loop {
        if let Ok(object) = dictionary.get(b"MediaBox") {
            break document.dereference(object).map_err(unreadable)?.1.as_array().map_err(unreadable)?;
        }
        let parent = dictionary.get(b"Parent").and_then(lopdf::Object::as_reference).map_err(|_| no_media_box())?;
        if !visited.insert(parent) {
            return Err(no_media_box());
        }
        dictionary = document.get_dictionary(parent).map_err(unreadable)?;
    };
    let corners: Vec<f64> = media_box.iter().filter_map(number).collect();
    let [left, bottom, right, top] = corners[..] else {
        return Err(GraphicsInspectError::new("the first page's media box must be four numbers"));
    };
    let points = |amount: f64| {
        I48F16::checked_from_num(amount * user_unit)
            .map(|amount| Length::new(amount, LengthUnit::Points))
            .ok_or_else(|| GraphicsInspectError::new("the first page's size is too large"))
    };
    let physical_dimensions = Dimensions { width: points((right - left).abs())?, height: points((top - bottom).abs())? };
    Ok(GraphicsInspectedInformation::Vector { physical_dimensions })
}

/// Returns the value of a PDF number, whole or real.
fn number(object: &lopdf::Object) -> Option<f64> {
    match object {
        lopdf::Object::Integer(value) => Some(*value as f64),
        lopdf::Object::Real(value) => Some(f64::from(*value)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resolution_is_rounded_to_a_128th() {
        assert_eq!(rounded_dpi(3780.0 * 0.0254), I48F16::from_num(96.015625));
        assert!(one_resolution(72.0, 96.0).is_err());
    }
}
