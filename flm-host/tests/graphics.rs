//! Image files on the host (cargo feature `graphics`): where an image's file is looked for
//! and that the reads are listed, what the inspector reads of each format, the in-process
//! converter, the converters `svg2pdf` and `resvg` (cargo features of the same names), and
//! the settings of the feature `graphics-files` and of the program's defaults for images.
//! No test touches the disk: the files are held in memory, the images made by the tests.

use std::io::Cursor;
use std::num::NonZeroU32;
use std::sync::Arc;

use flm_core::lang::FlmOrigin;
use flm_core::progress::Scope;
use flm_core::stdlib::features::graphics::inspect::ResolveFailed;
use flm_core::stdlib::backends::pres::{I48F16, Length, LengthUnit};
use flm_core::stdlib::features::graphics::{
    ConversionOptions, ConversionRequest, Dimensions, GraphicsConverter, GraphicsInspectRequest,
    GraphicsInspectedInformation, GraphicsInspector, INFO, ImageFile, ImageFormat, PixelSize, ResolvedImage,
};
use flm_host::files::{FileRead, MemoryFiles};
use flm_host::graphics::{FileInspector, RasterConverter};
use flm_host::output::{MemorySink, Naming, Sink};
use flm_host::session::{Built, Input, Prepared, Request, build, prepare};
use flm_host::settings::CommandLineSetting;
use flm_host::stdpkg::{self, StdParts};

// --- images made by the tests --------------------------------------------------------------

/// A PNG image of `width` × `height` gray pixels, stating `per_meter` dots per meter in each
/// direction where given.
fn png(width: u32, height: u32, per_meter: Option<(u32, u32)>) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_pixel_dims(
        per_meter.map(|(xppu, yppu)| png::PixelDimensions { xppu, yppu, unit: png::Unit::Meter }),
    );
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&vec![128; (width * height) as usize]).unwrap();
    writer.finish().unwrap();
    bytes
}

/// `width` × `height` gray pixels, for the crate's encoders.
fn gray(width: u32, height: u32) -> image::DynamicImage {
    image::DynamicImage::ImageLuma8(image::GrayImage::from_pixel(width, height, image::Luma([128])))
}

/// A JPEG image whose JFIF header states `dpi` dots per inch.
fn jpeg(width: u32, height: u32, dpi: u16) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new(&mut bytes);
    encoder.set_pixel_density(image::codecs::jpeg::PixelDensity::dpi(dpi));
    encoder.encode_image(&gray(width, height)).unwrap();
    bytes
}

/// A JPEG image with no JFIF header, whose EXIF data states `dpi` dots per inch.
fn jpeg_with_exif(width: u32, height: u32, dpi: u32) -> Vec<u8> {
    let plain = jpeg(width, height, 1);
    // The JFIF segment, which follows the start-of-image marker, is left out.
    let jfif_length = usize::from(u16::from_be_bytes([plain[4], plain[5]]));
    let rest = &plain[4 + jfif_length..];
    // A little-endian TIFF structure with one directory of two entries: the horizontal
    // resolution (a fraction stored after the directory) and its unit, inches.
    let mut tiff = b"II*\0".to_vec();
    tiff.extend(8u32.to_le_bytes());
    tiff.extend(2u16.to_le_bytes());
    tiff.extend(0x011Au16.to_le_bytes());
    tiff.extend(5u16.to_le_bytes());
    tiff.extend(1u32.to_le_bytes());
    tiff.extend(38u32.to_le_bytes());
    tiff.extend(0x0128u16.to_le_bytes());
    tiff.extend(3u16.to_le_bytes());
    tiff.extend(1u32.to_le_bytes());
    tiff.extend(2u32.to_le_bytes());
    tiff.extend(0u32.to_le_bytes());
    tiff.extend(dpi.to_le_bytes());
    tiff.extend(1u32.to_le_bytes());
    let mut segment = b"Exif\0\0".to_vec();
    segment.extend(tiff);
    let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE1];
    bytes.extend(u16::try_from(segment.len() + 2).unwrap().to_be_bytes());
    bytes.extend(segment);
    bytes.extend(rest);
    bytes
}

/// An image in `format`, by the crate's encoder.
fn encoded(width: u32, height: u32, format: image::ImageFormat) -> Vec<u8> {
    let mut bytes = Vec::new();
    let picture = match format {
        // The WebP and GIF encoders take colors.
        image::ImageFormat::WebP | image::ImageFormat::Gif => {
            image::DynamicImage::ImageRgba8(gray(width, height).to_rgba8())
        }
        _ => gray(width, height),
    };
    picture.write_to(&mut Cursor::new(&mut bytes), format).unwrap();
    bytes
}

/// A PDF file of one page whose media box, `[0 0 200 100]`, is inherited from the page
/// tree, and whose user unit is 2.
fn pdf() -> Vec<u8> {
    pdf_of(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 100] >>",
        "<< /Type /Page /Parent 2 0 R /UserUnit 2 >>",
    ])
}

/// A PDF file holding `objects`, numbered from 1, the first one its catalog.
fn pdf_of(objects: &[&str]) -> Vec<u8> {
    let mut text = String::from("%PDF-1.6\n");
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(text.len());
        text.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 1));
    }
    let xref = text.len();
    text.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1));
    for offset in offsets {
        text.push_str(&format!("{offset:010} 00000 n \n"));
    }
    text.push_str(&format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1));
    text.into_bytes()
}

// --- the host, over files in memory ---------------------------------------------------------

/// A request for `doc/paper.flm`, producing `format`.
fn request(format: &str) -> Request {
    let mut request = Request::new(Input::File(String::from("doc/paper.flm")));
    request.default_math = flm_host::seed::MathChoice::processor("passthrough");
    request.profile = Some(String::from(format));
    request
}

fn prepared(files: MemoryFiles, request: Request) -> Prepared {
    prepare(request, Arc::new(files), &[], &Scope::none()).unwrap_or_else(|error| panic!("{error:?}"))
}

fn built(files: MemoryFiles, request: Request) -> Built {
    build(&prepared(files, request), &Scope::none()).unwrap_or_else(|error| panic!("{error:?}"))
}

/// The identities of the files the resolver found, in the document's order.
fn identities(built: &Built) -> Vec<String> {
    let info = built.run.table(INFO).unwrap().expect("the record table");
    info.iter().filter_map(|(_, record)| record.file.as_ref().map(|file| file.identity.clone())).collect()
}

/// The reads of `built` at `path`.
fn reads_of<'b>(built: &'b Built, path: &str) -> Vec<&'b FileRead> {
    built.files_read.iter().filter(|read| read.path == path).collect()
}

/// A document whose images may stand anywhere, with the lines `front` added to the settings
/// of its front matter: at the level of a feature's name, or, indented by two more spaces,
/// among the keys of the feature `graphics`.
fn document(front: &str, content: &str) -> String {
    format!("---\nflm:\n  features:\n    graphics:\n      global: true\n{front}---\n{content}\n")
}

// --- where a file is looked for, and the list of files read -----------------------------------

#[test]
fn a_path_is_found_in_the_first_folder_of_the_search_path_that_holds_it() {
    let front = "    graphics-files:\n      search_path: [figures, art, .]\n";
    let files = MemoryFiles::new()
        .with("doc/paper.flm", &document(front, "A \\includegraphics{plot.png}."))
        .with("doc/art/plot.png", "")
        .with("doc/plot.png", "");
    let built = built(files, request("text"));
    assert_eq!(identities(&built), ["doc/art/plot.png"]);
    // The folder searched first and holding no such file is listed as not found.
    assert!(reads_of(&built, "doc/figures/plot.png").iter().all(|read| !read.found));
    assert!(!reads_of(&built, "doc/figures/plot.png").is_empty());
    assert!(reads_of(&built, "doc/art/plot.png").iter().all(|read| read.found));
    assert!(reads_of(&built, "doc/plot.png").is_empty());
}

#[test]
fn with_no_search_path_set_a_path_is_found_in_the_folder_of_the_file_naming_it() {
    let mut files = MemoryFiles::new().with("doc/paper.flm", &document("", "A \\includegraphics{figures/plot.png}."));
    files.insert("doc/figures/plot.png", png(1, 1, Some((3780, 3780))));
    let built = built(files, request("text"));
    assert_eq!(identities(&built), ["doc/figures/plot.png"]);
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
}

#[test]
fn a_file_not_found_is_reported_and_listed() {
    let files = MemoryFiles::new().with("doc/paper.flm", &document("", "A \\includegraphics{missing.png}."));
    let built = built(files, request("text"));
    let error = built.diagnostics.iter().find(|d| d.severity() == flm_core::techy::error::Severity::Error);
    let failed = error.expect("an error").data().downcast_ref::<ResolveFailed>().expect("an image file not read");
    assert_eq!(failed.path, "missing.png", "{failed:?}");
    assert_eq!(reads_of(&built, "doc/missing.png").len(), 1);
    assert!(!reads_of(&built, "doc/missing.png")[0].found);
}

#[test]
fn an_image_in_an_included_file_is_looked_for_from_that_file_s_folder() {
    let files = MemoryFiles::new()
        .with("doc/paper.flm", &document("", "Intro.\n\n\\input{parts/one.flm}"))
        .with("doc/parts/one.flm", "See \\includegraphics{pic.png}.\n")
        .with("doc/parts/pic.png", "");
    let built = built(files, request("text"));
    assert_eq!(identities(&built), ["doc/parts/pic.png"]);
}

#[test]
fn each_build_of_one_prepared_work_lists_its_own_reads() {
    let files = MemoryFiles::new()
        .with("doc/paper.flm", &document("", "A \\includegraphics{plot.png}."))
        .with("doc/plot.png", "");
    let prepared = prepared(files, request("text"));
    let first = build(&prepared, &Scope::none()).unwrap();
    let second = build(&prepared, &Scope::none()).unwrap();
    assert_eq!(reads_of(&first, "doc/plot.png").len(), reads_of(&second, "doc/plot.png").len());
    assert!(!reads_of(&second, "doc/plot.png").is_empty());
    // What prepare read is the same snapshot at the head of both lists.
    let snapshot = prepared.files_read();
    assert_eq!(&first.files_read[..snapshot.len()], snapshot);
    assert_eq!(&second.files_read[..snapshot.len()], snapshot);
}

// --- what the inspector reads of each format -------------------------------------------------

/// What `inspector` answers about `content`, a file of the media type `media_type`.
fn inspect_with(
    inspector: FileInspector,
    content: Vec<u8>,
    media_type: &str,
) -> Result<GraphicsInspectedInformation, String> {
    let file = ImageFile::new("the-file", media_type, "the-file");
    let resolved = ResolvedImage { file, content: content.into() };
    let request = GraphicsInspectRequest::new("the-file", FlmOrigin::new("paper.flm")).resolved(resolved);
    inspector.inspect(&request).map_err(|error| error.detail)
}

/// What the default inspector answers about `content`, a file of the media type
/// `media_type`.
fn inspect(content: Vec<u8>, media_type: &str) -> Result<GraphicsInspectedInformation, String> {
    inspect_with(FileInspector::default(), content, media_type)
}

fn raster(width: u32, height: u32, dpi: Option<f64>) -> GraphicsInspectedInformation {
    GraphicsInspectedInformation::Raster {
        dpi: dpi.map(I48F16::from_num),
        size: PixelSize { width, height },
        physical_dimensions: None,
    }
}

#[test]
fn the_inspector_reads_the_size_and_the_resolution_of_each_raster_format() {
    // 5000 dots per meter are 127 dots per inch.
    assert_eq!(inspect(png(3, 2, Some((5000, 5000))), "image/png"), Ok(raster(3, 2, Some(127.0))));
    assert_eq!(inspect(png(3, 2, None), "image/png"), Ok(raster(3, 2, None)));
    assert_eq!(inspect(jpeg(4, 5, 150), "image/jpeg"), Ok(raster(4, 5, Some(150.0))));
    assert_eq!(inspect(jpeg_with_exif(4, 5, 300), "image/jpeg"), Ok(raster(4, 5, Some(300.0))));
    assert_eq!(inspect(encoded(6, 7, image::ImageFormat::Gif), "image/gif"), Ok(raster(6, 7, None)));
    assert_eq!(inspect(encoded(8, 9, image::ImageFormat::WebP), "image/webp"), Ok(raster(8, 9, None)));
}

#[test]
fn a_resolution_differing_between_the_two_directions_is_refused() {
    assert!(inspect(png(3, 2, Some((5000, 2500))), "image/png").is_err());
}

/// An SVG drawing with no content whose root element has the attributes `attributes`.
fn svg(attributes: &str) -> Vec<u8> {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" {attributes}/>"#).into_bytes()
}

/// An SVG drawing and its size: the attributes of the root element, the number of SVG
/// pixels in an inch, and the width and the height that the inspector reads, `None` where
/// it reads no size.
type SvgSize = (&'static str, u32, Option<(Length, Length)>);

/// The sizes of SVG drawings. With 96 pixels in an inch, a pixel is 3/4 point.
fn svg_sizes() -> Vec<SvgSize> {
    let length = |amount: f64, unit| Length::new(I48F16::from_num(amount), unit);
    let pt = |amount| length(amount, LengthUnit::Points);
    let mm = |amount| length(amount, LengthUnit::Millimeters);
    vec![
        // Units, each kept where the library has it; a number with no unit is pixels.
        (r#"width="4in" height="96px""#, 96, Some((length(4.0, LengthUnit::Inches), pt(72.0)))),
        (r#"width="200" height="100""#, 96, Some((pt(150.0), pt(75.0)))),
        (r#"width="1.5cm" height="2pc""#, 96, Some((length(1.5, LengthUnit::Centimeters), pt(24.0)))),
        // The `viewBox` alone, in pixels.
        (r#"viewBox="0 0 200 100""#, 96, Some((pt(150.0), pt(75.0)))),
        // One dimension: the other is the `viewBox`'s.
        (r#"width="80mm" viewBox="0,0,80,40""#, 96, Some((mm(80.0), pt(30.0)))),
        // A percentage of the `viewBox`, and `auto`, all of it.
        (r#"width="50%" height="auto" viewBox="0 0 200 100""#, 96, Some((pt(75.0), pt(75.0)))),
        // 72 pixels in an inch: a pixel is a point, in a length and in the `viewBox`.
        (r#"width="144px" viewBox="0 0 50 72""#, 72, Some((pt(144.0), pt(72.0)))),
        // No size: a `viewBox` needed and absent; a unit that is not read (`em`, `Q`), even
        // where a `viewBox` is given.
        (r#"width="100%" height="100%""#, 96, None),
        (r#"width="10em" height="5em" viewBox="0 0 80 40""#, 96, None),
        (r#"width="40Q" height="10mm" viewBox="0 0 80 40""#, 96, None),
    ]
}

#[test]
fn the_inspector_reads_the_size_of_an_svg_drawing_by_the_web_s_rules() {
    for (attributes, pixels_per_inch, expected) in svg_sizes() {
        let inspector = FileInspector::new(NonZeroU32::new(pixels_per_inch).unwrap());
        let read = inspect_with(inspector, svg(attributes), "image/svg+xml");
        let expected = expected.map(|(width, height)| GraphicsInspectedInformation::Vector {
            physical_dimensions: Dimensions { width, height },
        });
        assert_eq!(read.ok(), expected, "{attributes} at {pixels_per_inch} pixels per inch");
    }
}

#[test]
fn the_inspector_reads_the_first_page_of_a_pdf_file() {
    let expected = GraphicsInspectedInformation::Vector {
        physical_dimensions: Dimensions {
            width: Length::new(I48F16::from_num(400), LengthUnit::Points),
            height: Length::new(I48F16::from_num(200), LengthUnit::Points),
        },
    };
    assert_eq!(inspect(pdf(), "application/pdf"), Ok(expected));
}

#[test]
fn a_pdf_page_tree_whose_parents_loop_is_refused() {
    // The first page states no media box, and the page tree above it names itself as its
    // parent: the climb looking for an inherited media box must end, with an error.
    let looping = pdf_of(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /Parent 2 0 R >>",
        "<< /Type /Page /Parent 2 0 R >>",
    ]);
    assert!(inspect(looping, "application/pdf").is_err());
}

#[test]
fn a_file_of_no_known_format_is_refused() {
    assert!(inspect(b"hello".to_vec(), "application/octet-stream").is_err());
}

// --- the in-process converter --------------------------------------------------------------

#[test]
fn a_gif_made_a_png_has_the_same_size_in_pixels() {
    let gif = encoded(5, 3, image::ImageFormat::Gif);
    assert!(RasterConverter.offers(ImageFormat::Gif, ImageFormat::Png));
    assert!(!RasterConverter.offers(ImageFormat::Pdf, ImageFormat::Png));
    let options = ConversionOptions::new();
    let converted =
        RasterConverter
            .convert(&ConversionRequest::new(&gif, ImageFormat::Gif, ImageFormat::Png, &options), &Scope::none())
            .unwrap();
    assert_eq!(image::guess_format(&converted).unwrap(), image::ImageFormat::Png);
    let picture = image::load_from_memory(&converted).unwrap();
    assert_eq!((picture.width(), picture.height()), (5, 3));
}

// --- the converter `svg2pdf` ---------------------------------------------------------------

/// The width and the height of `information`, the size of a drawing, in points.
#[cfg(feature = "svg2pdf")]
fn in_points(information: GraphicsInspectedInformation) -> (f64, f64) {
    let GraphicsInspectedInformation::Vector { physical_dimensions } = information else {
        panic!("not the size of a drawing: {information:?}");
    };
    let points = |length: Length| length.convert_to(LengthUnit::Points).unwrap().amount.to_num::<f64>();
    (points(physical_dimensions.width), points(physical_dimensions.height))
}

/// The page of the PDF file that `svg2pdf` makes of each drawing of the table that has a
/// size is the size that the inspector reads, both with 96 and with 72 SVG pixels in an
/// inch: the LaTeX outputs write the size read, and so show the page unstretched.
#[cfg(feature = "svg2pdf")]
#[test]
fn the_page_that_svg2pdf_makes_has_the_size_the_inspector_reads() {
    use flm_host::graphics::Svg2PdfConverter;

    let options = ConversionOptions::new();
    for (attributes, _, expected) in svg_sizes() {
        if expected.is_none() {
            continue;
        }
        for pixels_per_inch in [96, 72] {
            let pixels_per_inch = NonZeroU32::new(pixels_per_inch).unwrap();
            let drawing = svg(attributes);
            let read = inspect_with(FileInspector::new(pixels_per_inch), drawing.clone(), "image/svg+xml").unwrap();
            let request = ConversionRequest::new(&drawing, ImageFormat::Svg, ImageFormat::Pdf, &options);
            let pdf = Svg2PdfConverter::new(pixels_per_inch).convert(&request, &Scope::none()).unwrap();
            let page = inspect(pdf, "application/pdf").unwrap();
            let ((read_width, read_height), (page_width, page_height)) = (in_points(read), in_points(page));
            assert!(
                (read_width - page_width).abs() < 0.01 && (read_height - page_height).abs() < 0.01,
                "{attributes} at {pixels_per_inch} pixels per inch: read {read_width} × {read_height} pt, \
                 page {page_width} × {page_height} pt"
            );
        }
    }
}

/// A drawing that refers to an image file is not converted: the converter reads no file.
#[cfg(feature = "svg2pdf")]
#[test]
fn a_drawing_that_refers_to_an_image_file_is_not_converted() {
    use flm_host::graphics::Svg2PdfConverter;

    let drawing = br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
        <image href="plot.png" width="20" height="10"/></svg>"#;
    let options = ConversionOptions::new();
    let request = ConversionRequest::new(drawing, ImageFormat::Svg, ImageFormat::Pdf, &options);
    assert!(Svg2PdfConverter::default().convert(&request, &Scope::none()).is_err());
}

// --- the converter `resvg` -----------------------------------------------------------------

/// The PNG image that `resvg` makes of a drawing of 200 by 100.5 SVG pixels, black on its
/// left half: one pixel per SVG pixel where the rule gives no `dpi`, the rule's `dpi`
/// pixels per inch where it gives one, the size rounded up; a transparent background, white
/// where the rule's `transparent_bg` is `false`.
#[cfg(feature = "resvg")]
#[test]
fn the_png_image_that_resvg_makes_has_the_rule_s_resolution_and_background() {
    use flm_host::graphics::ResvgConverter;

    let drawing = br#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100.5">
        <rect width="100" height="100.5" fill="black"/></svg>"#;
    let png = |options: &ConversionOptions| {
        let request = ConversionRequest::new(drawing, ImageFormat::Svg, ImageFormat::Png, options);
        let converted = ResvgConverter::default().convert(&request, &Scope::none()).unwrap();
        assert_eq!(image::guess_format(&converted).unwrap(), image::ImageFormat::Png);
        image::load_from_memory(&converted).unwrap().to_rgba8()
    };
    let (black, transparent, white) = (image::Rgba([0, 0, 0, 255]), image::Rgba([0, 0, 0, 0]), image::Rgba([255; 4]));

    let plain = png(&ConversionOptions::new());
    assert_eq!(plain.dimensions(), (200, 101));
    assert_eq!((*plain.get_pixel(50, 50), *plain.get_pixel(150, 50)), (black, transparent));

    // 144 dots per inch, with 96 SVG pixels in an inch: 1.5 pixels per SVG pixel.
    let fine = png(&ConversionOptions::new().dpi(144));
    assert_eq!(fine.dimensions(), (300, 151));
    assert_eq!((*fine.get_pixel(75, 75), *fine.get_pixel(225, 75)), (black, transparent));

    let filled = png(&ConversionOptions::new().transparent_bg(false));
    assert_eq!((*filled.get_pixel(50, 50), *filled.get_pixel(150, 50)), (black, white));
}

// --- the settings ----------------------------------------------------------------------------

/// Builds `request` over `files` into a `MemorySink`, and gives the files it received and
/// the text of the entry.
fn rendered(files: MemoryFiles, mut request: Request) -> (Vec<String>, String) {
    let sink = Arc::new(MemorySink::new());
    request.sink = Some(Arc::clone(&sink) as Arc<dyn Sink>);
    request.naming = Naming::File { name: String::from("paper.html") };
    let built = built(files, request);
    assert!(!built.has_errors(), "{:?}", built.diagnostics);
    let received = sink.files();
    let entry = received.values().find(|file| file.entry).expect("an output");
    (received.keys().cloned().collect(), String::from_utf8(entry.bytes.clone()).unwrap())
}

fn with_image(front: &str) -> MemoryFiles {
    let mut files = MemoryFiles::new().with("doc/paper.flm", &document(front, "A \\includegraphics{plot.png}."));
    files.insert("doc/plot.png", png(1, 1, Some((3780, 3780))));
    files
}

#[test]
fn the_search_path_is_a_setting_the_schema_lists() {
    let std = stdpkg::factory(StdParts::new(Arc::new(Naming::Folder))).unwrap();
    let schema = flm_host::seed::front_matter_schema(
        &flm_core::stdlib::features::metadata::DeclaredFields::defaults(),
        &[&std],
        &[],
    );
    let text = schema.to_string();
    assert!(text.contains("search_path"), "{text}");
}

#[test]
fn a_strategy_written_for_one_output_leaves_the_program_s_default_for_the_page() {
    let (files, page) = rendered(with_image("      strategy:\n        latex-recomposed: copy\n"), request("html"));
    assert_eq!(files, ["paper.html"]);
    assert!(page.contains("src=\"data:image/png;base64,"), "{page}");
}

#[test]
fn a_strategy_given_on_the_command_line_sets_one_output_s() {
    let mut request = request("html");
    request.options.push(CommandLineSetting::new("graphics.strategy.html=copy", "-O graphics.strategy.html=copy"));
    let (files, page) = rendered(with_image(""), request);
    assert_eq!(files.len(), 2, "{files:?}");
    let copy = files.iter().find(|name| name.ends_with(".png")).expect("the copy");
    assert!(copy.starts_with("paper-plot-"), "{copy}");
    assert!(page.contains(&format!("src=\"{copy}\"")), "{page}");
}
