//! The settings (`flm_host::settings`) read by the package `std`: a path below a key on the
//! command line, and the defaults of the program.

use std::sync::Arc;

use flm_core::stdlib::backends::html::HtmlRenderOptions;
use flm_core::stdlib::features::citations::CitationsConfig;
use flm_core::stdlib::features::floats::{FloatType, FloatsConfig};
use flm_core::stdlib::features::numbering::NumberTemplate;
use flm_core::stdlib::features::xnotes::{XnoteKind, XnotesConfig};
use flm_host::output::Naming;
use flm_host::settings::{CommandLineSetting, Origin, Settings, Source, add_assignment};
use flm_host::stdpkg::{self, StdParts};

fn assign(text: &str) -> CommandLineSetting {
    CommandLineSetting::new(text, format!("-O {text}"))
}

#[test]
fn a_path_below_a_key_on_the_command_line_writes_that_place() {
    let factory = stdpkg::factory(StdParts::new(Arc::new(Naming::Folder))).unwrap();
    let mut settings = Settings::new();
    add_assignment(&mut settings, &assign("floats.types.algorithm={handlers: [includegraphics]}"), 1).unwrap();
    add_assignment(&mut settings, &assign("floats.types.table=false"), 2).unwrap();
    add_assignment(&mut settings, &assign("html.heading_tags.section=h2"), 3).unwrap();
    let read = settings.read(&[&factory]).unwrap();
    let floats = read.packages[factory.name()].config::<FloatsConfig>("floats").unwrap();
    let names: Vec<&str> = floats.types.iter().map(|float| float.name.as_str()).collect();
    assert_eq!(names, ["figure", "algorithm"]);
    assert_eq!(settings.value("html", "heading_tags").unwrap().value, serde_json::json!({"section": "h2"}));
    assert!(add_assignment(&mut settings, &assign("floats.types..x=1"), 4).is_err());
    // Below a key that is not merged entry by entry, a path writes the key whole: a
    // second path below it replaces the first.
    add_assignment(&mut settings, &assign("html.heading_tags.subsection=h3"), 5).unwrap();
    let read = settings.read(&[&factory]).unwrap();
    let tags = &read.render.get::<HtmlRenderOptions>().unwrap().heading_tags;
    assert_eq!(tags.iter().map(|(name, tag)| (name.as_str(), tag.as_str())).collect::<Vec<_>>(), [("subsection", "h3")]);
}

#[test]
fn each_default_is_the_library_s_value_with_the_program_s_differences() {
    let mut settings = Settings::new();
    for (feature, key, value) in stdpkg::defaults() {
        settings.set(feature, key, value, Origin { source: Source::Defaults, place: None });
    }
    let factory = stdpkg::factory(StdParts::new(Arc::new(Naming::Folder))).unwrap();
    let read = settings.read(&[&factory]).unwrap();
    let package = &read.packages[factory.name()];
    let footnote = XnoteKind::footnote();
    let expected = XnoteKind {
        number_format: NumberTemplate::formats("#{alph}"),
        mark: NumberTemplate::formats("#{alph}"),
        ..footnote
    };
    assert_eq!(package.config::<XnotesConfig>("xnotes").unwrap().kinds, [expected]);
    let roman = NumberTemplate::formats("#{Roman}");
    let figure = FloatType { caption_name: "Fig.".into(), number_format: roman.clone(), ..FloatType::figure() };
    let table = FloatType { caption_name: "Tab.".into(), number_format: roman, ..FloatType::table() };
    assert_eq!(package.config::<FloatsConfig>("floats").unwrap().types, [figure, table]);
    assert_eq!(*package.config::<CitationsConfig>("citations").unwrap(), CitationsConfig::new());
}
