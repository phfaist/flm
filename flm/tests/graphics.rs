//! Images through the program: a document showing a PNG image, rendered to the standard
//! output, and to a file in another folder than the document's under the strategies `copy`
//! and `reference`; the images read and looked for, listed by `-v`; a PDF figure made into a
//! PNG image by the converter `magick`, whose program is a stand-in of the test's own, named
//! by the environment variable `MAGICK`; an SVG drawing made into a PDF file for LaTeX by the
//! converter `svg2pdf`, with no ImageMagick. Every file is written under the build folder,
//! and no test starts ImageMagick's real program.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A fresh folder `name` under the build folder, holding `doc/paper.flm`, which shows
/// `figures/plot.png`, and that image.
fn folder(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("flm-graphics-{name}"));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(path.join("doc/figures")).unwrap();
    std::fs::write(
        path.join("doc/paper.flm"),
        "---\nflm:\n  features:\n    graphics: {global: true}\n---\nA plot: \\includegraphics{figures/plot.png}.\n",
    )
    .unwrap();
    let image = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/documents/figures/plot.png");
    std::fs::copy(image, path.join("doc/figures/plot.png")).unwrap();
    path
}

/// Runs `flm` with `args` in `cwd`, and asserts that it succeeded and reported nothing.
fn flm(cwd: &Path, args: &[&str]) -> Output {
    flm_run(Command::new(env!("CARGO_BIN_EXE_flm")).args(args).current_dir(cwd), args)
}

/// Runs `command`, the program `flm` with `args`, and asserts that it succeeded and
/// reported nothing.
fn flm_run(command: &mut Command, args: &[&str]) -> Output {
    let output = command.output().unwrap();
    let reported = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{args:?}: {reported}");
    assert!(reported.is_empty(), "{args:?}: {reported}");
    output
}

/// The address the page `page` writes for its one image.
fn source(page: &str) -> String {
    let image = &page[page.find("<img").expect("an image")..];
    let address = &image[image.find("src=\"").expect("an address") + 5..];
    address[..address.find('"').unwrap()].to_string()
}

#[test]
fn a_page_on_the_standard_output_holds_its_image() {
    let dir = folder("stdout");
    let output = flm(&dir, &["render", "doc/paper.flm"]);
    let page = String::from_utf8(output.stdout).unwrap();
    assert!(source(&page).starts_with("data:image/png;base64,iVBORw0KGgo"), "{page}");
}

#[test]
fn under_copy_the_page_in_another_folder_leads_to_the_copy_written() {
    let dir = folder("copy");
    flm(&dir, &["render", "doc/paper.flm", "-O", "graphics.strategy.html=copy", "-o", "site/page.html"]);
    let page = std::fs::read_to_string(dir.join("site/page.html")).unwrap();
    let address = source(&page);
    assert!(address.starts_with("page-plot-") && address.ends_with(".png"), "{address}");
    let original = std::fs::read(dir.join("doc/figures/plot.png")).unwrap();
    assert_eq!(std::fs::read(dir.join("site").join(&address)).unwrap(), original);
}

#[test]
fn under_reference_the_page_in_another_folder_leads_to_the_image_where_it_stands() {
    let dir = folder("reference");
    flm(&dir, &["render", "doc/paper.flm", "-O", "graphics.strategy.html=reference", "-o", "site/page.html"]);
    let page = std::fs::read_to_string(dir.join("site/page.html")).unwrap();
    assert_eq!(source(&page), "../doc/figures/plot.png");
    // From a folder above the current one, the address climbs back through its name.
    let doc = dir.join("doc");
    flm(&doc, &["render", "paper.flm", "-O", "graphics.strategy.html=reference", "-o", "../out/page.html"]);
    let page = std::fs::read_to_string(dir.join("out/page.html")).unwrap();
    assert_eq!(source(&page), "../doc/figures/plot.png");
    assert!(dir.join("out").join(source(&page)).is_file());
}

#[test]
fn verbose_lists_the_images_read_and_looked_for() {
    let dir = folder("verbose");
    std::fs::write(
        dir.join("doc/paper.flm"),
        "---\nflm:\n  features:\n    graphics: {global: true}\n---\n\\includegraphics{figures/plot.png} \\includegraphics{figures/absent.png}\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_flm")).args(["render", "doc/paper.flm", "-v"]).current_dir(&dir).output().unwrap();
    let reported = String::from_utf8_lossy(&output.stderr);
    let lines: Vec<&str> = reported.lines().collect();
    assert!(lines.contains(&"flm: read doc/figures/plot.png"), "{reported}");
    assert!(lines.contains(&"flm: read doc/figures/absent.png (not found)"), "{reported}");
}

#[cfg(unix)]
#[test]
fn a_page_holds_a_pdf_figure_as_the_png_image_the_converter_program_wrote() {
    use std::os::unix::fs::PermissionsExt;

    let dir = folder("magick");
    std::fs::write(
        dir.join("doc/paper.flm"),
        "---\nflm:\n  features:\n    graphics: {global: true}\n---\nA figure: \\includegraphics{figures/figure.pdf}.\n",
    )
    .unwrap();
    std::fs::write(dir.join("doc/figures/figure.pdf"), common::pdf()).unwrap();
    // The stand-in for `magick` writes the PNG image kept with the tests, whatever it is given.
    let png = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/documents/figures/plot.png");
    let program = dir.join("magick");
    std::fs::write(&program, format!("#!/bin/sh\ncat > /dev/null\ncat '{}'\n", png.display())).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let args = ["render", "doc/paper.flm"];
    let output = flm_run(
        Command::new(env!("CARGO_BIN_EXE_flm")).args(args).current_dir(&dir).env("MAGICK", &program),
        &args,
    );
    let page = String::from_utf8(output.stdout).unwrap();
    let expected = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, std::fs::read(png).unwrap());
    assert_eq!(source(&page), format!("data:image/png;base64,{expected}"));
}

/// An SVG drawing of 200 × 100 pixels with no text: one rectangle.
const DRAWING: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="0 0 200 100"><rect x="10" y="10" width="180" height="80" fill="teal"/></svg>"#;

#[test]
fn for_latex_an_svg_drawing_becomes_a_pdf_file_in_the_program_itself() {
    let dir = folder("svg2pdf");
    std::fs::write(
        dir.join("doc/paper.flm"),
        "---\nflm:\n  features:\n    graphics: {global: true}\n---\nA drawing: \\includegraphics{figures/drawing.svg}.\n",
    )
    .unwrap();
    std::fs::write(dir.join("doc/figures/drawing.svg"), DRAWING).unwrap();
    // `MAGICK` names a program that does not exist: a conversion by ImageMagick would fail.
    let args = ["render", "-p", "latex-rendered", "doc/paper.flm", "-O", "graphics.strategy.latex-rendered=copy", "-o", "out/"];
    flm_run(
        Command::new(env!("CARGO_BIN_EXE_flm")).args(args).current_dir(&dir).env("MAGICK", dir.join("no-magick")),
        &args,
    );
    let out = dir.join("out");
    let copies: Vec<String> = std::fs::read_dir(&out)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".pdf"))
        .collect();
    let [copy] = &copies[..] else { panic!("one PDF file in the output's folder: {copies:?}") };
    assert!(std::fs::read(out.join(copy)).unwrap().starts_with(b"%PDF-"));
    let document = std::fs::read_to_string(out.join("index.tex")).unwrap();
    assert!(document.contains(&format!("{{{copy}}}")), "{document}");
}
