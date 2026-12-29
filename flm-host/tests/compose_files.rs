//! The template engine `minijinja` over the reader of qualified paths of the host
//! ([`Roots`]): the record of the files that a build read, and the files at an address,
//! downloaded and kept in the caches. The unit tests of the engine use a reader of their own.

use std::sync::{Arc, Mutex};

use flm_core::stdlib::features::compose::{
    Accepts, ShippedFile, Template, TemplateContext, TemplateEngine, TemplateShipper,
};
use flm_ext::paths::ExtensionsByName;
use flm_host::cache::ServiceCaches;
use flm_host::compose_minijinja::{MINIJINJA, MinijinjaEngine};
use flm_host::download::{Downloader, Downloads, Response};
use flm_host::files::{BuildFiles, MemoryFiles, ServiceFiles};
use flm_host::roots::Roots;
use serde_json::{Map, json};

/// A stand-in for the network: it answers `https://example.org/fonts.css` with a
/// stylesheet and `https://example.org/a/font.woff2?v=2` with the bytes of a font, as
/// the server states them.
struct Network;

impl Downloader for Network {
    fn get(&self, url: &str) -> Result<Response, String> {
        let (bytes, media_type): (&[u8], &str) = match url {
            "https://example.org/fonts.css" => (b"@font-face { font-family: X; }", "text/css"),
            "https://example.org/a/font.woff2?v=2" => (b"wOF2\x00\xff", "font/woff2"),
            _ => return Err(String::from("the server answered the status 404 (Not Found)")),
        };
        Ok(Response { bytes: bytes.to_vec(), media_type: Some(String::from(media_type)) })
    }
}

/// The reader of the document's folder `doc` through `files`, with no extension and no file
/// of the program's own.
fn roots(files: ServiceFiles) -> Roots {
    Roots::new(ExtensionsByName::new(), Arc::new(flm_ext::MemoryFiles::new()), files, String::from("doc"))
}

/// The engine whose downloads go to [`Network`].
fn engine_downloading() -> MinijinjaEngine {
    let roots = roots(ServiceFiles::new(Arc::new(MemoryFiles::new())));
    MinijinjaEngine::new(Arc::new(roots.with_downloads(Downloads::new(Arc::new(Network)), ServiceCaches::default())))
}

/// A handle that keeps the files shipped through it, each once, as the composer's does,
/// and gives each the path `<stem>-<number>.<extension>`.
#[derive(Default)]
struct Shelf(Mutex<Vec<ShippedFile>>);

impl TemplateShipper for Shelf {
    fn warn(&self, detail: String) {
        panic!("the tests report no warning: {detail}");
    }

    fn ship(&self, file: ShippedFile) -> Result<String, String> {
        let mut shipped = self.0.lock().unwrap();
        let number = match shipped.iter().position(|kept| *kept == file) {
            Some(number) => number,
            None => {
                shipped.push(file.clone());
                shipped.len() - 1
            }
        };
        Ok(format!("{}-{number}.{}", file.stem, file.extension))
    }
}

/// The place of the text of a compose template, a file of the program's own files.
const PLACE: &str = "std:templates/html/t/t.html";

/// Applies the compose template of the text `text` at the place `place` with `engine`, on
/// HTML where `html` says so, and returns the result with the files shipped.
fn applied(engine: &MinijinjaEngine, text: &str, place: Option<&str>, html: bool) -> (Result<String, String>, Vec<ShippedFile>) {
    let mut config = Map::new();
    config.insert(String::from("title"), json!("A <b>&</b> B"));
    let template = Template {
        name: String::from("t"),
        package: String::from("test"),
        output: String::from("html"),
        engine: String::from(MINIJINJA),
        text: String::from(text),
        source: place.map(String::from),
        accepts: Accepts::All,
        requires: Vec::new(),
        lowering: Vec::new(),
        reads: Vec::new(),
        config: config.clone(),
        settings: None,
        delimiters: None,
        artifacts: Vec::new(),
    };
    let context = TemplateContext {
        html,
        regions: Vec::new(),
        pieces: Vec::new(),
        tables: Map::new(),
        metadata: json!({}),
        config,
        artifacts: Vec::new(),
    };
    let shelf = Arc::new(Shelf::default());
    let shipper: Arc<dyn TemplateShipper> = shelf.clone();
    let result = engine.render(&template, &context, &shipper);
    let shipped = shelf.0.lock().unwrap().clone();
    (result, shipped)
}

#[test]
fn a_file_of_the_document_folder_is_included_raw_and_as_a_template_and_its_read_is_recorded() {
    let files = MemoryFiles::new().with("doc/notes.css", ":root { --t: {{ config.title }}; }");
    let reader = ServiceFiles::new(Arc::new(files.clone()));
    let engine = MinijinjaEngine::new(Arc::new(roots(reader.clone())));
    let reads = BuildFiles::new(Arc::new(files));
    let _attached = reader.attach(reads.clone());
    let text = "{{ include_raw(\"doc:notes.css\") }}\n{{ include(\"doc:./notes.css\") }}";
    let (result, _) = applied(&engine, text, None, false);
    assert_eq!(result.unwrap(), ":root { --t: {{ config.title }}; }\n:root { --t: A <b>&</b> B; }");
    let read: Vec<String> = reads.list().into_iter().map(|read| read.path).collect();
    assert_eq!(read, ["doc/notes.css", "doc/notes.css"]);
}

#[test]
fn include_raw_of_an_address_writes_the_downloaded_text() {
    let text = "<style>{{ include_raw(\"https://example.org/fonts.css\") }}</style>";
    let (result, _) = applied(&engine_downloading(), text, Some(PLACE), true);
    assert_eq!(result.unwrap(), "<style>@font-face { font-family: X; }</style>");
}

#[test]
fn include_artifact_url_of_an_address_called_twice_ships_one_file_under_one_path() {
    let address = "https://example.org/a/font.woff2?v=2";
    let text = format!("{{{{ include_artifact_url(\"{address}\") }}}}|{{{{ include_artifact_url(\"{address}\") }}}}");
    let (result, shipped) = applied(&engine_downloading(), &text, Some(PLACE), true);
    assert_eq!(result.unwrap(), "font-0.woff2|font-0.woff2");
    let font = ShippedFile {
        stem: String::from("font"),
        extension: String::from("woff2"),
        media_type: String::from("font/woff2"),
        bytes: b"wOF2\x00\xff".to_vec(),
    };
    assert_eq!(shipped, [font]);
}
