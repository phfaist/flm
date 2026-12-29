//! A custom host: a program that renders documents with `flm-core` and its own services, and
//! takes from this crate the template engine `minijinja` and the built-in compose templates
//! alone. The test uses no other item of this crate: it shows that the interface of the
//! engine suffices.

use std::collections::BTreeMap;
use std::sync::Arc;

use flm_core::core::assembly::make_doc;
use flm_core::core::plan::{Overrides, Plan};
use flm_core::core::registry::{FlmRegistry, PackageEntry, RegistryBuilder, RegistryInputs};
use flm_core::core::run::{Externals, Run, RunOptions};
use flm_core::lang::{FlmOrigin, FlmSource, ParseOptions, parse_fragment};
use flm_core::model::doc::{DocContent, FragmentLayout};
use flm_core::model::options::OptionValues;
use flm_core::stdlib::backends::html;
use flm_core::stdlib::features::compose::{ComposeFeature, ComposeOptions, TemplateChoice, stage_name};
use flm_core::stdlib::{self, StdlibConfig};
use flm_ext::paths::{QualifiedPath, Root};
use flm_ext::source::ExtensionFiles;
use flm_host::compose_minijinja::templates::{std_files, std_templates};
use flm_host::compose_minijinja::{ComposeMinijinjaFeature, MinijinjaEngine};
use flm_host::path_reader::{PathReadError, QualifiedPathReader, ReadFile};
use flm_host::static_files::StaticFiles;

/// The name of the host's package.
const PACKAGE: &str = "my-host";

/// The host's reader of qualified paths: the files of the built-in compose templates under
/// the root `std`, and documents held in memory under the root `doc`.
#[derive(Debug)]
struct HostReader {
    templates: StaticFiles,
    documents: BTreeMap<String, Vec<u8>>,
}

impl QualifiedPathReader for HostReader {
    fn read(&self, path: &QualifiedPath) -> Result<Option<ReadFile>, PathReadError> {
        let bytes = match path.root() {
            Root::Std => {
                self.templates.read_bytes("", path.path()).map_err(|error| PathReadError::new(error.to_string()))?
            }
            Root::Doc => self.documents.get(path.path()).cloned(),
            root => return Err(PathReadError::new(format!("Unsupported root ‘{root}’ in the path ‘{path}’"))),
        };
        Ok(bytes.map(ReadFile::new))
    }
}

/// The registry of the host: the standard features, the feature `compose`, and the template
/// engine `minijinja` with the built-in compose templates, which reads files through
/// `reader`.
fn registry(reader: Arc<dyn QualifiedPathReader>) -> Arc<FlmRegistry> {
    let templates = std_templates(PACKAGE).unwrap();
    let engine = MinijinjaEngine::new(reader);
    let package = stdlib::add_features(PackageEntry::new(PACKAGE), StdlibConfig::new())
        .feature(Arc::new(ComposeFeature::new(PACKAGE)))
        .feature(Arc::new(ComposeMinijinjaFeature::new(templates, engine).unwrap()));
    let mut builder = RegistryBuilder::new();
    builder.use_package(package);
    builder.build(&RegistryInputs::new()).unwrap()
}

#[test]
fn a_host_with_its_own_reader_renders_a_document_with_the_template_article() {
    let reader: Arc<dyn QualifiedPathReader> = Arc::new(HostReader {
        templates: std_files(PACKAGE),
        documents: BTreeMap::from([(String::from("note.flm"), b"Hello \\emph{world}.\n".to_vec())]),
    });
    let read = |root: Root, path: &str| {
        let file = reader.read(&QualifiedPath::new(root, path).unwrap()).unwrap().unwrap();
        String::from_utf8(file.bytes).unwrap()
    };
    let registry = registry(Arc::clone(&reader));

    let source = Arc::new(FlmSource::new(read(Root::Doc, "note.flm")).with_origin(FlmOrigin::new("note.flm")));
    let fragment = parse_fragment(registry.lang(), source, FragmentLayout::default(), &ParseOptions::default()).unwrap();
    let mut content = DocContent::new();
    content.place(Arc::new(fragment));
    let doc = Arc::new(make_doc(content, OptionValues::new(), &registry));

    // The template `article` accepts every piece and prefers no lowering rule, so the plan
    // needs the composer and the name of the template only.
    let article = ComposeOptions { template: TemplateChoice::Name(String::from("article")), ..ComposeOptions::default() };
    let overrides = Overrides {
        prefer: vec![stage_name("html").into()],
        render_options: OptionValues::new().with(article),
        ..Overrides::none()
    };
    let plan = Arc::new(Plan::for_workflow(&registry, html::WORKFLOW, &overrides).unwrap());
    let mut run = Run::new(doc, plan, Externals::none()).unwrap();
    run.execute(&RunOptions::new()).unwrap();

    let diagnostics = run.diagnostics();
    assert!(diagnostics.iter().all(|d| !d.identifier().starts_with("flm.compose")), "{}", diagnostics.render_all());
    let artifacts = run.table(html::DOCUMENT).unwrap().unwrap();
    let page = std::str::from_utf8(artifacts.entry().unwrap().as_bytes().unwrap()).unwrap();
    assert!(page.starts_with("<!DOCTYPE html>"), "{page}");
    assert!(page.contains("<em"), "{page}");
    // The files that the template reads when it is applied came through the host's reader.
    for file in ["style.css", "latin-modern/latin-modern.css"] {
        assert!(page.contains(&read(Root::Std, &format!("templates/html/article/{file}"))), "{file}");
    }
}
