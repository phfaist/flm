//! The `graphics` feature on the recomposed LaTeX
//! (`flm_core::stdlib::features::graphics::latex`): the hook
//! `\flmIncludeGraphics[<keys>]{<path>}` with its lengths through the family's
//! length writer, its definition piece and the two packages it requests
//! (test 8); a path's characters escaped, and a user definition whose
//! template holds a placeholder in a path expanded at its use sites (the
//! LaTeX half of test 3). With the render option `image_hook` off, the
//! command `\includegraphics` over the package `graphicx` alone. The content
//! properties that the content handler `includegraphics` gives a float on
//! this backend: the shown width of its image. The goldens
//! `graphics.tex` and `graphics-no-hook.tex` are compiled under both engines
//! by `tests/latex_compile.rs`, with an image written beside them.

mod common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use flm_core::core::lowering::{LowerError, Lowerer};
use flm_core::core::plan::Overrides;
use flm_core::core::registry::{FlmRegistry, PackageEntry, RegistryBuilder, RegistryInputs};
use flm_core::core::run::Run;
use flm_core::lang::Flm;
use flm_core::lang::mint::ArgDef;
use flm_core::lang::rewrites::userdefs::Definition;
use flm_core::model::options::OptionValues;
use flm_core::stdlib::backends::latex_recomposed::{self, LatexRecomposedRenderOptions};
use flm_core::stdlib::backends::pres::{I48F16, Length};
use flm_core::stdlib::features::floats::{
    CONTENT_SLOT, ContentProperties, ContentPropertiesReads, FloatContentHandler, FloatType,
    FloatsConfig,
};
use flm_core::stdlib::features::graphics::{
    Dimensions, Factor, GraphicsConfig, GraphicsInspectError, GraphicsInspectRequest,
    GraphicsInspectedInformation, GraphicsInspector, GraphicsRenderOptions,
    INSPECTOR_SLOT, IncludeGraphicsContent, Magnification,
};
use flm_core::stdlib::features::userdefs::UserdefsConfig;
use flm_core::stdlib::{StdlibConfig, add_features};
use techy::core::node::NodeRef;

use common::stdlib::{UNCHECKED_OUTPUT, identifiers};

/// The configuration under which `\includegraphics` is an ordinary command,
/// with `definitions` as the user definitions.
fn config(definitions: Vec<Definition>) -> StdlibConfig {
    StdlibConfig::new()
        .graphics(GraphicsConfig::new().global(true))
        .userdefs(UserdefsConfig::new().definitions(definitions))
}

/// A vector picture of the size its path names, `<w>x<h>` in points, for
/// every path of that form; any other path is no file.
struct SizedByName;

impl GraphicsInspector for SizedByName {
    fn inspect(
        &self,
        request: &GraphicsInspectRequest,
    ) -> Result<GraphicsInspectedInformation, GraphicsInspectError> {
        let stem = request.path.trim_end_matches(".pdf");
        let (width, height) =
            stem.split_once('x').ok_or_else(|| GraphicsInspectError::new("no such file"))?;
        let points = |amount: &str| {
            Length::parse(&format!("{amount}pt")).map_err(|error| GraphicsInspectError::new(error.to_string()))
        };
        Ok(GraphicsInspectedInformation::Vector {
            physical_dimensions: Dimensions { width: points(width)?, height: points(height)? },
        })
    }
}

/// The registry under `config`, with the inspector of `SizedByName` where
/// `inspector` says so.
fn registry(config: StdlibConfig, inspector: bool) -> Arc<FlmRegistry> {
    let mut builder = RegistryBuilder::new();
    builder.use_package(add_features(PackageEntry::new("std"), config));
    builder.use_package(flm_core::math_passthrough::package());
    if inspector {
        builder.contribute_to(INSPECTOR_SLOT, Arc::new(SizedByName) as Arc<dyn GraphicsInspector>);
    }
    builder.build(&RegistryInputs::new()).expect("the registry builds")
}

/// The run of the recomposed LaTeX over `document`.
fn run(registry: &Arc<FlmRegistry>, document: &str) -> Run {
    run_with(registry, document, &Overrides::none())
}

/// The run of the recomposed LaTeX over `document`, under `overrides`.
fn run_with(registry: &Arc<FlmRegistry>, document: &str, overrides: &Overrides) -> Run {
    common::stdlib::run_workflow(registry, latex_recomposed::WORKFLOW, &[document], overrides)
}

/// A render request with the backend's option `image_hook` off.
fn without_hook() -> Overrides {
    let render = LatexRecomposedRenderOptions { image_hook: false, ..LatexRecomposedRenderOptions::default() };
    Overrides { render_options: OptionValues::new().with(render), ..Overrides::none() }
}

/// The recomposed LaTeX and the style file of `document`; the run must
/// report the Warning of the unchecked formulas of `math-passthrough`, and
/// may report besides only the Warnings every `width=` and `height=` draws,
/// and the Warning of an image whose size is not known. The recomposed LaTeX is given
/// without the backend's closing line, `%%`.
fn written(registry: &Arc<FlmRegistry>, document: &str) -> (String, String, Run) {
    written_with(registry, document, &Overrides::none())
}

/// What [`written`] returns, under `overrides`.
fn written_with(registry: &Arc<FlmRegistry>, document: &str, overrides: &Overrides) -> (String, String, Run) {
    let run = run_with(registry, document, overrides);
    let unexpected: Vec<String> = identifiers(&run)
        .into_iter()
        .filter(|id| id != "flm.graphics.resized" && id != "flm.graphics.unknown-size")
        .collect();
    assert_eq!(unexpected, [UNCHECKED_OUTPUT], "{}", run.diagnostics().render_all());
    // The output ends with the backend's closing comment line.
    let output = common::latex::output(&run);
    let output = output.strip_suffix("%%\n").expect("the closing line").to_string();
    let style = common::latex::style(&run).0;
    (output, style, run)
}

/// The document of the golden: the three forms test 8 names, and a
/// dimension scaled from an inspected size.
const DOCUMENT: &str = "\\includegraphics[width=5cm]{figures/plot.png}\n\n\
                        \\includegraphics[width=10pt]{figures/plot.png}\n\n\
                        \\includegraphics{figures/plot.png}\n\n\
                        \\includegraphics[height=1in]{figures/plot.png}\n";

#[test]
fn an_image_is_written_as_its_hook_with_its_lengths_through_the_family_writer() {
    let (output, style, run) = written(&registry(config(Vec::new()), false), DOCUMENT);
    assert_eq!(
        output,
        "\\flmIncludeGraphics[width=5cm]{figures/plot.png}\n\n\
         \\flmIncludeGraphics[width=10bp]{figures/plot.png}\n\n\
         \\flmIncludeGraphics{figures/plot.png}\n\n\
         \\flmIncludeGraphics[height=1in]{figures/plot.png}\n"
    );
    assert!(style.contains("\\RequirePackage{graphicx}\n"), "{style}");
    assert!(style.contains("\\RequirePackage[export]{adjustbox}\n"), "{style}");
    assert!(
        style.contains(
            "\\ProvideDocumentCommand\\flmIncludeGraphics{O{} m}{\\includegraphics[max \
             width=\\linewidth,#1]{#2}}"
        ),
        "{style}"
    );
    common::latex::assert_golden("graphics.tex", &run);
}

#[test]
fn without_the_hook_an_image_is_written_as_includegraphics_over_graphicx_alone() {
    let (output, style, run) = written_with(&registry(config(Vec::new()), false), DOCUMENT, &without_hook());
    assert_eq!(
        output,
        "\\includegraphics[width=5cm]{figures/plot.png}\n\n\
         \\includegraphics[width=10bp]{figures/plot.png}\n\n\
         \\includegraphics{figures/plot.png}\n\n\
         \\includegraphics[height=1in]{figures/plot.png}\n"
    );
    assert!(style.contains("\\RequirePackage{graphicx}\n"), "{style}");
    assert!(!style.contains("adjustbox"), "{style}");
    assert!(!style.contains("flm.latex.def.graphics"), "{style}");
    common::latex::assert_golden("graphics-no-hook.tex", &run);
}

#[test]
fn a_scaled_dimension_and_an_inspected_size_are_written_too() {
    let registry = registry(config(Vec::new()), true);
    let (output, _, _) = written(
        &registry,
        "\\includegraphics[width=5cm]{340x170.pdf}\n\n\\includegraphics{72x36.pdf}",
    );
    assert_eq!(
        output,
        "\\flmIncludeGraphics[width=5cm,height=2.5cm]{340x170.pdf}\n\n\
         \\flmIncludeGraphics[width=72bp,height=36bp]{72x36.pdf}"
    );
}

#[test]
fn a_path_is_written_through_the_address_escaping() {
    let (output, _, _) =
        written(&registry(config(Vec::new()), false), "\\includegraphics{a%b#c~d_e{f}.png}");
    assert_eq!(output, "\\flmIncludeGraphics{a\\%b\\#c~d_e{f}.png}");
}

#[test]
fn a_placeholder_in_a_path_expands_the_definitions_use_sites() {
    let fig = Definition::macro_("fig", vec![ArgDef::mandatory("name")])
        .text("\\includegraphics[width=2cm]{figs/#1.png}");
    let (output, _, _) = written(&registry(config(vec![fig]), false), "\\fig{plot} and \\fig{map}");
    assert_eq!(
        output,
        "\\flmIncludeGraphics[width=2cm]{figs/plot.png} and \\flmIncludeGraphics[width=2cm]{figs/map.png}"
    );
    assert!(!output.contains("\\flmUD"), "{output}");
}

#[test]
fn a_placeholder_scaled_from_an_inspected_size_in_an_expanded_use_site() {
    // The use site is expanded into a value; the inspect and publish stages,
    // which run once per tree, record and publish the image there too.
    let fig = Definition::macro_("fig", vec![ArgDef::mandatory("name")])
        .text("\\includegraphics[width=5cm]{#1.pdf}");
    let registry = registry(config(vec![fig]), true);
    let (output, _, _) = written(&registry, "\\fig{340x170}");
    assert_eq!(output, "\\flmIncludeGraphics[width=5cm,height=2.5cm]{340x170.pdf}");
}

#[test]
fn an_empty_path_is_an_error_and_writes_no_hook() {
    let run = run(&registry(config(Vec::new()), true), "A\n\n\\includegraphics{}\n\nB");
    assert_eq!(identifiers(&run), [UNCHECKED_OUTPUT, "flm.graphics.empty-path"]);
    let output = common::latex::output(&run);
    assert!(!output.contains("\\flmIncludeGraphics"), "{output}");
}

/// The content handler `recorded-image`: it accepts what `includegraphics`
/// accepts, gives the content properties that `includegraphics` gives, and
/// records them in `seen`.
struct RecordedImage {
    seen: Arc<Mutex<Vec<ContentProperties>>>,
}

impl FloatContentHandler for RecordedImage {
    fn name(&self) -> &str {
        "recorded-image"
    }

    fn admit(&self, content: &[NodeRef<'_, Flm>]) -> Result<(), String> {
        IncludeGraphicsContent.admit(content)
    }

    fn content_properties(
        &self,
        content: &[NodeRef<'_, Flm>],
        lw: &dyn Lowerer,
    ) -> Result<ContentProperties, LowerError> {
        let properties = IncludeGraphicsContent.content_properties(content, lw)?;
        self.seen.lock().expect("the record").push(properties.clone());
        Ok(properties)
    }

    fn content_properties_reads(&self) -> ContentPropertiesReads {
        IncludeGraphicsContent.content_properties_reads()
    }
}

#[test]
fn the_image_handler_gives_a_float_the_shown_width_of_its_image_magnified_for_the_backend() {
    // The reads of `includegraphics` reach the float's rule through the
    // handler that delegates to it: the table of records and the
    // magnification, which a rule could not read without declaring them.
    let seen = Arc::new(Mutex::new(Vec::new()));
    let floats = FloatsConfig::new().float_type(FloatType::figure().handlers(["recorded-image"]));
    let mut builder = RegistryBuilder::new();
    builder.use_package(add_features(PackageEntry::new("std"), config(Vec::new()).floats(floats)));
    builder.use_package(flm_core::math_passthrough::package());
    builder.contribute_to(INSPECTOR_SLOT, Arc::new(SizedByName) as Arc<dyn GraphicsInspector>);
    let handler = RecordedImage { seen: Arc::clone(&seen) };
    builder.contribute_to(CONTENT_SLOT, Arc::new(handler) as Arc<dyn FloatContentHandler>);
    let registry = builder.build(&RegistryInputs::new()).expect("the registry builds");
    let factor = |value: i32| Factor::new(I48F16::from_num(value)).expect("a factor");
    let magnification = Magnification { raster: factor(3), vector: factor(2) };
    let graphics = GraphicsRenderOptions {
        magnification: BTreeMap::from([(latex_recomposed::BACKEND.to_string(), magnification)]),
        ..GraphicsRenderOptions::default()
    };
    let overrides = Overrides {
        render_options: OptionValues::new().with(LatexRecomposedRenderOptions::default()).with(graphics),
        ..Overrides::none()
    };
    let (output, _, _) = written_with(
        &registry,
        "\\begin{figure}\\includegraphics[width=5cm]{340x170.pdf}\\end{figure}\n\n\
         \\begin{figure}\\includegraphics{72x36.pdf}\\end{figure}\n\n\
         \\begin{figure}\\includegraphics[height=1in]{https://example.org/a.svg}\\end{figure}\n",
        &overrides,
    );
    // The properties change nothing that is written: the image is written
    // at its magnified size, through its own rule.
    assert!(output.contains("\\begin{flmFloat}{figure}{Bare}\\flmIncludeGraphics[width=10cm,height=5cm]{340x170.pdf}"), "{output}");
    let widths: Vec<Option<String>> = seen
        .lock()
        .expect("the record")
        .iter()
        .map(|properties| properties.shown_width.map(|width| width.to_string()))
        .collect();
    assert_eq!(widths, [Some(String::from("10cm")), Some(String::from("144pt")), None]);
}
