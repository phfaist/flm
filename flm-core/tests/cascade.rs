//! The settings cascade (`flm_core::core::settings::cascade`): the rule of the ranks,
//! peers and reach, the entry-by-entry merge, the switch-off rule, workflow fields and
//! workflow settings, path resolution, the parsing settings and the settings in effect,
//! over a test origin and the standard features' declarations. Moved from
//! `flm-host/src/settings.rs` with the cascade; an integration test because the module
//! layering keeps `core` from naming `stdlib`.

use std::fmt;
use std::sync::Arc;

use flm_core::core::registry::{
    BuildError, FeatureBuilder, FeatureInfo, FlmFeature, PackageEntry, PackageError, PackageFactory,
};
use flm_core::core::settings::{Entries, Mark, PackageSettings, ReadError, SettingsDecl};
use flm_core::core::settings::cascade::{Cascade, CascadeOrigin, KeyInEffect, Problem, Reach, SettingValue, Warning};
use flm_core::model::names::Name;
use flm_core::model::options::DataValue;
use flm_core::stdlib::backends::html::HtmlRenderOptions;
use flm_core::stdlib::backends::pieces::PiecesRenderOptions;
use flm_core::stdlib::backends::text::TextRenderOptions;
use flm_core::stdlib::features::compose::{ComposeFeature, ComposeOptions, declare_template_settings};
use flm_core::stdlib::features::numbering::NumberingOptions;
use flm_core::stdlib::features::xnotes::{XnoteKind, XnotesConfig};
use flm_core::stdlib;
use serde_json::{Map, Value};

/// The origin of the tests: five sources, from the lowest rank to the highest, each
/// with the line it is written at where it is a file. The packages and the
/// workflow's settings are peers; a document's front matter is the higher source a
/// person writes in; a file with a folder resolves a path against that folder.
#[derive(Debug, Clone, PartialEq)]
enum TestOrigin {
    Defaults,
    Package(&'static str, u32),
    Document(u32),
    Workflow(&'static str, &'static str, u32),
    CommandLine(usize),
}

use TestOrigin::{CommandLine, Defaults, Document, Package, Workflow};

impl fmt::Display for TestOrigin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Defaults => f.write_str("the program's defaults"),
            Package(file, line) | Workflow(_, file, line) => write!(f, "{file}:{line}:1"),
            Document(line) => write!(f, "d.flm:{line}:1"),
            CommandLine(index) => write!(f, "the option {index}"),
        }
    }
}

impl CascadeOrigin for TestOrigin {
    fn rank(&self) -> u32 {
        match self {
            Defaults => 0,
            Package(..) => 1,
            Document(_) => 2,
            Workflow(..) => 3,
            CommandLine(_) => 4,
        }
    }

    fn peer(&self) -> Option<&str> {
        match self {
            Package(file, _) | Workflow(_, file, _) => Some(file),
            _ => None,
        }
    }

    fn workflow(&self) -> Option<&str> {
        match self {
            Workflow(workflow, ..) => Some(workflow),
            _ => None,
        }
    }

    fn higher_source(&self) -> Option<&str> {
        match self {
            Package(..) => Some("the document's front matter"),
            _ => None,
        }
    }

    fn resolve_path(&self, path: &str) -> Result<Option<String>, String> {
        let file = match self {
            Package(file, _) | Workflow(_, file, _) => *file,
            _ => return Ok(None),
        };
        let Some((folder, _)) = file.rsplit_once('/') else { return Ok(None) };
        Ok(if path.starts_with('/') { None } else { Some(format!("{folder}/{path}")) })
    }
}

type Settings = Cascade<TestOrigin>;

/// The factory of a package `std` that holds the standard features.
fn factory() -> Result<PackageFactory, PackageError> {
    PackageFactory::new("std", |settings: &PackageSettings| {
        Ok(stdlib::add_features_from_settings(PackageEntry::new("std"), settings))
    })
}

#[test]
fn a_higher_rank_replaces_a_value_whole_and_a_lower_one_does_not() {
    let mut settings = Settings::new();
    settings.set("text", "width", Value::from(60), Defaults);
    settings.set("text", "width", Value::from(70), Document(1));
    settings.set("text", "width", Value::from(80), CommandLine(1));
    settings.set("text", "width", Value::from(90), Document(1));
    let value = settings.value("text", "width").unwrap();
    assert_eq!(value.value, Value::from(80));
    assert_eq!(value.origin.rank(), 4);
    settings.set("html", "heading_tags", serde_json::json!({"section": "h2"}), Defaults);
    settings.set("html", "heading_tags", serde_json::json!({"subsection": "h3"}), Document(1));
    assert_eq!(settings.value("html", "heading_tags").unwrap().value, serde_json::json!({"subsection": "h3"}));
}

#[test]
fn keys_of_each_binding_are_read_into_their_places() {
    let mut settings = Settings::new();
    settings.set("text", "width", Value::from(50), CommandLine(1));
    let counters = serde_json::json!({ "flm.headings.section": { "initial": 0 } });
    settings.set("numbering", "counters", counters, CommandLine(2));
    settings.set("xnotes", "kinds", serde_json::json!({ "footnote": false }), CommandLine(3));
    let factory = factory().unwrap();
    let read = settings.read(&[&factory]).unwrap();
    assert_eq!(read.render.get::<TextRenderOptions>().unwrap().width, Some(50));
    let package = &read.packages[factory.name()];
    assert!(package.config::<XnotesConfig>("xnotes").unwrap().kinds.is_empty());
    let counters = &read.document.get::<NumberingOptions>().unwrap().counters;
    assert_eq!(counters.values().next().unwrap().initial, Some(0));
}

#[test]
fn a_problem_is_placed_at_the_value_at_fault() {
    let mut settings = Settings::new();
    settings.set("text", "wdth", Value::from(1), Document(4));
    let factory = factory().unwrap();
    let problems = settings.read(&[&factory]).unwrap_err().errors;
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].origin, Some(Document(4)));
}

/// A feature `dotted` whose key `entries` combines maps key by key at two levels, and whose
/// reader refuses the text `faulty`, at the place where it stands, and a map with a key
/// `faulty`, at the map.
struct Dotted;

impl FlmFeature for Dotted {
    fn info(&self) -> FeatureInfo {
        FeatureInfo::new("dotted", "Dotted")
    }

    fn register(&self, _b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        Ok(())
    }

    fn settings(&self) -> Option<SettingsDecl> {
        fn faulty(value: &Value, path: &str) -> Option<String> {
            match value {
                Value::Object(map) if map.contains_key("faulty") => Some(path.to_string()),
                Value::Object(map) => map.iter().find_map(|(name, value)| faulty(value, &format!("{path}.{name}"))),
                _ => (value == "faulty").then(|| path.to_string()),
            }
        }
        let marks = ["merge-object-key-values"];
        let entry = serde_json::json!({ "type": "object", "x-flm-marks": marks });
        let entries = serde_json::json!({ "type": "object", "x-flm-marks": marks, "additionalProperties": entry });
        let schema = serde_json::json!({ "type": "object", "properties": { "entries": entries } });
        let read = |data: Value| match faulty(&data["entries"], "entries") {
            Some(path) => Err(ReadError { path, detail: String::from("refused") }),
            None => Ok(data),
        };
        Some(SettingsDecl::new("dotted").config_data_read(schema, "Entries.", Arc::new(read)).unwrap())
    }
}

/// The name of an entry can hold a dot, as the name of a placeholder function does by
/// convention (`myext.fullname`): the problem of the entry `m.f` is placed where this entry is
/// written, beside an entry `m` of another source, and so is the problem of a key below it.
#[test]
fn a_problem_of_an_entry_whose_name_holds_a_dot_is_placed_at_this_entry() {
    let factory =
        PackageFactory::new("dotted", |_| Ok(PackageEntry::new("dotted").feature(Arc::new(Dotted)))).unwrap();
    let placed = |package: Value, document: Value| {
        let mut settings = Settings::new();
        settings.set("dotted", "entries", package, Package("a.yaml", 2));
        settings.set("dotted", "entries", document, Document(4));
        let problems = settings.read(&[&factory]).unwrap_err().errors;
        assert_eq!(problems.len(), 1, "{problems:?}");
        problems[0].origin.clone()
    };
    let beside = serde_json::json!({ "m": { "f": "x" } });
    assert_eq!(placed(serde_json::json!({ "m.f": { "k": "faulty" } }), beside.clone()), Some(Package("a.yaml", 2)));
    assert_eq!(placed(serde_json::json!({ "m.f": { "k.l": "faulty" } }), beside), Some(Package("a.yaml", 2)));
    // The entry `m.f` of the package, two keys of which the document writes.
    let document = serde_json::json!({ "m.f": { "k": "x", "l": "x" } });
    assert_eq!(placed(serde_json::json!({ "m.f": { "k.l": "faulty" } }), document), Some(Package("a.yaml", 2)));
    // A problem of the map `m` (`entries.m`) is not one of its entry with the empty name (`entries.m.`).
    let of_the_map = placed(serde_json::json!({ "m": { "": "x" } }), serde_json::json!({ "m": { "faulty": "x" } }));
    let of_the_entry = placed(serde_json::json!({ "m": { "": "faulty" } }), serde_json::json!({ "m": { "k": "x" } }));
    assert_eq!([of_the_map, of_the_entry], [Some(Document(4)), Some(Package("a.yaml", 2))]);
}

#[test]
fn what_a_source_writes_for_a_feature_no_package_has_is_one_warning_and_read_by_nothing() {
    let factory = factory().unwrap();
    let origins = |warnings: &[Warning<TestOrigin>]| -> Vec<Option<TestOrigin>> {
        warnings.iter().map(|warning| warning.problem.origin.clone()).collect()
    };
    // A switch either way or any key: accepted, one warning for each source that writes the
    // feature, at the first origin of that source.
    let mut settings = Settings::new();
    settings.set("nosuch", "x", Value::from(1), Package("a.yaml", 2));
    settings.switch_off("nosuch", Package("a.yaml", 3));
    settings.switch_on("nosuch", Package("b.yaml", 5));
    settings.switch_off("nosuch", Document(3));
    settings.set("nosuch", "x", Value::from(2), Document(4));
    settings.set("nosuch", "y", Value::from(2), Workflow("text", "a.yaml", 8));
    settings.set("nosuch", "x", Value::from(3), CommandLine(1));
    settings.set("nosuch", "y", Value::from(3), CommandLine(2));
    let read = settings.read(&[&factory]).unwrap();
    assert_eq!(
        origins(&read.warnings),
        [
            Some(Package("a.yaml", 2)),
            Some(Package("b.yaml", 5)),
            Some(Document(3)),
            Some(Workflow("text", "a.yaml", 8)),
            Some(CommandLine(1)),
        ]
    );
    // Such a feature has no entry among the settings in effect.
    assert!(settings.in_effect(&[&factory]).is_empty());
    // A feature that a package has gives no warning when switched off.
    let mut known = Settings::new();
    known.switch_off("text", Document(1));
    assert!(known.read(&[&factory]).unwrap().warnings.is_empty());
    // A problem with another feature's settings: the warning comes with it.
    let mut beside = Settings::new();
    beside.set("nosuch", "x", Value::from(1), Document(3));
    beside.set("text", "wdth", Value::from(1), Document(4));
    let failure = beside.read(&[&factory]).unwrap_err();
    assert_eq!(failure.errors.len(), 1, "{:?}", failure.errors);
    assert_eq!(failure.errors[0].origin, Some(Document(4)));
    assert_eq!(origins(&failure.warnings), [Some(Document(3))], "{:?}", failure.warnings);
}

#[test]
fn a_workflow_outranks_the_front_matter_and_the_command_line_outranks_it() {
    let width = |settings: &Settings| {
        let factory = factory().unwrap();
        settings.read(&[&factory]).unwrap().render.get::<TextRenderOptions>().unwrap().width
    };
    let mut settings = Settings::new();
    settings.set("text", "width", Value::from(70), Document(1));
    settings.set("text", "width", Value::from(60), Workflow("w", "p.yaml", 1));
    assert_eq!(width(&settings), Some(60));
    settings.set("text", "width", Value::from(50), CommandLine(1));
    assert_eq!(width(&settings), Some(50));
}

#[test]
fn a_workflow_sets_only_keys_bound_per_render() {
    let mut settings = Settings::new();
    settings.set("xnotes", "kinds", serde_json::json!({}), Workflow("w", "p.yaml", 2));
    let factory = factory().unwrap();
    let problems = settings.read(&[&factory]).unwrap_err().errors;
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].origin, Some(Workflow("w", "p.yaml", 2)));
}

#[test]
fn the_keys_of_a_feature_switched_off_are_not_read() {
    let mut settings = Settings::new();
    settings.switch_off("text", Document(1));
    settings.set("text", "width", Value::from(30), CommandLine(1));
    settings.set("text", "wdth", Value::from(1), Defaults);
    let factory = factory().unwrap();
    let read = settings.read(&[&factory]).unwrap();
    assert!(read.render.get::<TextRenderOptions>().is_none());
    assert!(read.packages[factory.name()].is_off("text"));
}

#[test]
fn a_package_replaces_a_default_and_the_front_matter_replaces_a_package() {
    let mut settings = Settings::new();
    settings.set("text", "width", Value::from(60), Defaults);
    settings.set("text", "width", Value::from(70), Package("a.yaml", 2));
    assert_eq!(settings.value("text", "width").unwrap().value, Value::from(70));
    settings.set("text", "width", Value::from(80), Document(3));
    settings.set("text", "width", Value::from(90), Package("b.yaml", 2));
    let value = settings.value("text", "width").unwrap();
    assert_eq!((value.value, value.origin), (Value::from(80), Document(3)));
}

#[test]
fn peers_combine_agree_or_disagree_and_a_higher_source_settles_them() {
    let factory = factory().unwrap();
    let mut settings = Settings::new();
    settings.set("text", "width", Value::from(70), Package("a.yaml", 2));
    settings.set("text", "width", Value::from(70), Package("b.yaml", 5));
    settings.set("numbering", "counters", serde_json::json!({}), Package("b.yaml", 6));
    assert!(settings.read(&[&factory]).is_ok());
    settings.set("text", "width", Value::from(71), Package("b.yaml", 7));
    let problems = settings.read(&[&factory]).unwrap_err().errors;
    assert_eq!(problems.len(), 1);
    settings.set("text", "width", Value::from(50), Document(3));
    assert!(settings.read(&[&factory]).is_ok());
}

#[test]
fn the_source_of_the_highest_rank_switches_a_feature_on_or_off() {
    let factory = factory().unwrap();
    let mut settings = Settings::new();
    settings.switch_off("text", Package("a.yaml", 2));
    assert!(settings.switched_off("text").is_some());
    settings.switch_on("text", Document(2));
    assert!(settings.switched_off("text").is_none());
    assert!(!settings.read(&[&factory]).unwrap().packages[factory.name()].is_off("text"));
    let mut peers = Settings::new();
    peers.switch_off("text", Package("a.yaml", 2));
    peers.switch_on("text", Package("b.yaml", 4));
    assert_eq!(peers.read(&[&factory]).unwrap_err().errors.len(), 1);
}

#[test]
fn the_fields_packages_write_for_a_workflow_are_peers() {
    let factory = factory().unwrap();
    let docs = |text: &str, origin: TestOrigin| vec![(String::from("docs"), Value::from(text), origin)];
    let mut settings = Settings::new();
    settings.add_workflow_fields("text", docs("A", Package("a.yaml", 2)));
    settings.add_workflow_fields("text", docs("A", Package("b.yaml", 3)));
    assert!(settings.read(&[&factory]).is_ok());
    assert_eq!(settings.workflow_field("text", "docs").unwrap().origin, Package("a.yaml", 2));
    settings.add_workflow_fields("text", docs("B", Package("c.yaml", 4)));
    let problems = settings.read(&[&factory]).unwrap_err().errors;
    assert_eq!(problems.len(), 1);
}

#[test]
fn the_parsing_settings_combine_key_by_key() {
    let mut settings = Settings::new();
    settings.set_parsing("dollar_math", Value::Bool(false), Package("a.yaml", 1));
    settings.set_parsing("comments", Value::Bool(false), Package("a.yaml", 2));
    settings.set_parsing("comments", Value::Bool(true), Document(1));
    let parsing = settings.parsing().unwrap();
    assert!(!parsing.dollar_math && parsing.comments);
}

/// A package of one feature, `feature`, whose settings are declared from data with the
/// one key `key`, a collection over the default entries `std` gives it, with the marks
/// `std` sets on its entries: read through it, the combined value of the key is kept as
/// written.
fn mirror(feature: &'static str, key: &'static str) -> PackageFactory {
    struct Mirror(&'static str, &'static str, Map<String, Value>, Value);
    impl FlmFeature for Mirror {
        fn info(&self) -> FeatureInfo {
            FeatureInfo::new(self.0, "Mirror")
        }
        fn register(&self, _b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
            Ok(())
        }
        fn settings(&self) -> Option<SettingsDecl> {
            let marks = ["merge-object-key-values", "remove-key-when-value-is-false"];
            let schema = serde_json::json!({
                "type": "object",
                "properties": {
                    self.1: { "x-flm-marks": marks, "default": self.2, "additionalProperties": self.3 },
                },
            });
            Some(SettingsDecl::new(self.0).config_data(schema, "Mirror.").unwrap())
        }
    }
    let decl = factory().unwrap().settings(feature).unwrap().clone();
    let defaults = decl.default_entries(key).unwrap().clone();
    let entry_marks: Vec<&str> =
        decl.marks_at(&format!("{key}.*")).flat_map(|marked| marked.marks.iter().map(|mark| mark.name())).collect();
    let entries = serde_json::json!({ "x-flm-marks": entry_marks });
    let feature = Arc::new(Mirror(feature, key, defaults, entries));
    PackageFactory::new("mirror", move |_| Ok(PackageEntry::new("mirror").feature(feature.clone()))).unwrap()
}

/// The value `settings` give the key `key` of the feature `feature` of `std`, which is
/// merged entry by entry, combined as [`Cascade::read`] combines it; or the problems that
/// reading the settings through `std` finds.
fn entries_of(
    settings: &Settings,
    feature: &'static str,
    key: &'static str,
) -> Result<Vec<(String, Value)>, Vec<Problem<TestOrigin>>> {
    settings.read(&[&factory().unwrap()]).map_err(|failure| failure.errors)?;
    let mirror = mirror(feature, key);
    let read = settings.read(&[&mirror]).map_err(|failure| failure.errors)?;
    let config = read.packages[mirror.name()].config::<DataValue>(feature).unwrap();
    Ok(config.0[key].as_object().unwrap().clone().into_iter().collect())
}

/// For each collection of named entries: its feature, its name, the form of its entries,
/// and an entry it accepts.
fn merged_keys() -> Vec<(&'static str, &'static str, Entries, Value)> {
    let words = serde_json::json!({ "base": { "one": "aside", "other": "asides" } });
    vec![
        ("userdefs", "macros", Entries::Whole, serde_json::json!({ "content": "x" })),
        ("userdefs", "environments", Entries::Whole, serde_json::json!({ "content": "x" })),
        ("userdefs", "specials", Entries::Whole, serde_json::json!({ "content": "x" })),
        ("xnotes", "kinds", Entries::Records, serde_json::json!({ "words": words.clone() })),
        ("theorems", "classes", Entries::Records, serde_json::json!({ "numbered": true, "shared_counter": false, "heading": "bold", "closing_mark": null, "relation_ref": false })),
        ("theorems", "kinds", Entries::Records, serde_json::json!({ "class": "theoremlike", "words": words, "expects_proof": false })),
        ("floats", "types", Entries::Records, serde_json::json!({ "handlers": ["includegraphics"] })),
        ("quote", "environments", Entries::Records, serde_json::json!({ "sections": ["lines"], "bare": "lines" })),
        ("lists", "environments", Entries::Records, serde_json::json!({ "numbered": false, "labels": ["-"], "ref_labels": ["-"], "nesting": "bare" })),
        ("headings", "headings", Entries::Records, serde_json::json!({ "level": 1 })),
        ("headings", "commands", Entries::Records, serde_json::json!({ "heading": "section" })),
        ("annotations", "annotators", Entries::Records, serde_json::json!({})),
        ("numbering", "styles", Entries::Records, serde_json::json!({ "ranges": false })),
        ("graphics", "strategy", Entries::Whole, serde_json::json!("copy")),
        ("graphics", "convert", Entries::Whole, serde_json::json!([{ "from": "pdf", "to": "png" }])),
        ("graphics", "magnification", Entries::Whole, serde_json::json!({ "raster": 1.5 })),
        ("metadata", "fields", Entries::Whole, serde_json::json!({ "type": "string" })),
        ("metadata", "pieces", Entries::Records, serde_json::json!({ "content": "#{title}" })),
    ]
}

#[test]
fn a_key_merged_entry_by_entry_is_combined_one_entry_at_a_time() {
    let factory = factory().unwrap();
    let marked: usize = factory
        .features()
        .iter()
        .filter_map(|feature| feature.settings.as_ref())
        .map(|decl| decl.marks().iter().filter(|mark| mark.has(Mark::MergeObjectKeyValues)).count())
        .sum();
    // A collection of records has the mark on the collection and on its entries.
    let expected: usize = merged_keys().iter().map(|(.., form, _)| if *form == Entries::Records { 2 } else { 1 }).sum();
    assert_eq!(marked, expected, "every key merged entry by entry is tested");
    for (feature, key, form, entry) in merged_keys() {
        let defaults: Vec<String> =
            factory.settings(feature).unwrap().default_entries(key).unwrap().keys().cloned().collect();
        let map = |pairs: &[(&str, Value)]| {
            Value::Object(pairs.iter().map(|(name, value)| (name.to_string(), value.clone())).collect())
        };
        let mut settings = Settings::new();
        // The front matter, written first, still stands after the packages it outranks.
        let replaced = defaults.first().cloned().unwrap_or_else(|| "new-a".into());
        let removed = defaults.get(1).cloned().unwrap_or_else(|| "new-b".into());
        settings.set(feature, key, map(&[(&replaced, entry.clone()), (&removed, Value::Bool(false))]), Document(3));
        settings.set(feature, key, map(&[("new-a", entry.clone())]), Package("a.yaml", 2));
        settings.set(feature, key, map(&[("new-b", entry.clone())]), Package("b.yaml", 2));
        let combined = entries_of(&settings, feature, key).unwrap_or_else(|problems| panic!("{feature}.{key}: {problems:?}"));
        let names: Vec<&str> = combined.iter().map(|(name, _)| name.as_str()).collect();
        let mut expected: Vec<String> = defaults.clone();
        expected.extend(["new-a".to_string(), "new-b".to_string()]);
        expected.retain(|name| *name != removed);
        assert_eq!(names, expected, "{feature}.{key}: the defaults first, then the packages' in order");
        // The entry the front matter replaced is its data, whole, or for a record its data
        // over the default entry of its name.
        let value = &combined.iter().find(|(name, _)| *name == replaced).unwrap().1;
        let default = factory.settings(feature).unwrap().default_entries(key).unwrap().get(&replaced);
        let expected = match (form, default, &entry) {
            (Entries::Records, Some(Value::Object(lower)), Value::Object(written)) => {
                let mut fields = lower.clone();
                fields.extend(written.clone());
                Value::Object(fields)
            }
            _ => entry.clone(),
        };
        assert_eq!(value, &expected, "{feature}.{key}");
        // Two peers, one giving an entry and the other removing it: one problem, for that
        // entry.
        let mut peers = Settings::new();
        peers.set(feature, key, map(&[("new-a", entry.clone())]), Package("a.yaml", 2));
        peers.set(feature, key, map(&[("new-a", Value::Bool(false))]), Package("c.yaml", 4));
        let problems = entries_of(&peers, feature, key).unwrap_err();
        assert_eq!(problems.len(), 1, "{feature}.{key}: {problems:?}");
    }
}

/// The xnote kind `footnote` that `settings` give, read through `std`, if they keep it.
fn footnote_of(settings: &Settings) -> Option<XnoteKind> {
    let factory = factory().unwrap();
    let read = settings.read(&[&factory]).unwrap_or_else(|failure| panic!("{:?}", failure.errors));
    let config = read.packages[factory.name()].config::<XnotesConfig>("xnotes").unwrap();
    config.kinds.iter().find(|kind| kind.name.as_str() == "footnote").cloned()
}

#[test]
fn a_source_that_writes_one_field_of_a_record_keeps_the_others() {
    let mut settings = Settings::new();
    settings.set("xnotes", "kinds", serde_json::json!({ "footnote": { "commands": ["fn"] } }), Package("a.yaml", 2));
    settings.set("xnotes", "kinds", serde_json::json!({ "footnote": { "heading_title": "Notes" } }), Document(3));
    // The front matter's field, the package's, and every other field of the feature's
    // default entry.
    let mut expected = XnotesConfig::default().kinds[0].clone();
    assert_eq!(expected.name.as_str(), "footnote");
    expected.commands = vec![String::from("fn")];
    expected.heading_title = Some(String::from("Notes"));
    assert_eq!(footnote_of(&settings), Some(expected));
}

#[test]
fn false_removes_a_record_where_the_highest_source_writes_it() {
    let mut settings = Settings::new();
    settings.set("xnotes", "kinds", serde_json::json!({ "footnote": { "commands": ["fn"] } }), Package("a.yaml", 2));
    settings.set("xnotes", "kinds", serde_json::json!({ "footnote": false }), Document(3));
    assert_eq!(footnote_of(&settings), None);
    // A field written over a lower `false`: the entry is the default entry with that field.
    let mut settings = Settings::new();
    settings.set("xnotes", "kinds", serde_json::json!({ "footnote": false }), Package("a.yaml", 2));
    settings.set("xnotes", "kinds", serde_json::json!({ "footnote": { "heading_title": "Notes" } }), Document(3));
    let mut expected = XnotesConfig::default().kinds[0].clone();
    expected.heading_title = Some(String::from("Notes"));
    assert_eq!(footnote_of(&settings), Some(expected));
}

#[test]
fn an_entry_of_a_collection_of_whole_entries_is_replaced_whole() {
    let mut settings = Settings::new();
    let lower = serde_json::json!({ "hi": { "content": "x", "args": ["m"] } });
    settings.set("userdefs", "macros", lower, Package("a.yaml", 2));
    settings.set("userdefs", "macros", serde_json::json!({ "hi": { "content": "y" } }), Document(3));
    let combined = entries_of(&settings, "userdefs", "macros").unwrap();
    assert_eq!(combined, [(String::from("hi"), serde_json::json!({ "content": "y" }))]);
}

#[test]
fn a_key_not_merged_entry_by_entry_is_replaced_whole_a_list_included() {
    let factory = factory().unwrap();
    let mut settings = Settings::new();
    settings.set("html", "heading_tags", serde_json::json!({"section": "h2"}), Package("a.yaml", 2));
    settings.set("html", "heading_tags", serde_json::json!({"subsection": "h3"}), Document(3));
    settings.set("pieces", "include", serde_json::json!(["flm.a"]), Package("a.yaml", 3));
    settings.set("pieces", "include", serde_json::json!(["flm.b"]), Document(4));
    let read = settings.read(&[&factory]).unwrap();
    let html = read.render.get::<HtmlRenderOptions>().unwrap();
    let tags: Vec<(&str, &str)> = html.heading_tags.iter().map(|(name, tag)| (name.as_str(), tag.as_str())).collect();
    assert_eq!(tags, [("subsection", "h3")]);
    let pieces = read.render.get::<PiecesRenderOptions>().unwrap();
    let include: Vec<&str> = pieces.include.iter().map(Name::as_str).collect();
    assert_eq!(include, ["flm.b"]);
}

#[test]
fn a_marked_key_whose_value_is_no_map_is_a_problem() {
    let mut settings = Settings::new();
    settings.set("floats", "types", serde_json::json!(["figure"]), Document(3));
    let factory = factory().unwrap();
    let problems = settings.read(&[&factory]).unwrap_err().errors;
    assert_eq!(problems[0].origin, Some(Document(3)), "{problems:?}");
}

/// A feature `sorted` whose settings are declared from data, each key's map taken in the
/// order of the names of its keys: `merged`, combined key by key over its default entries
/// `d` and `b`, and `whole`, decided whole.
struct Sorted;

impl FlmFeature for Sorted {
    fn info(&self) -> FeatureInfo {
        FeatureInfo::new("sorted", "Sorted")
    }

    fn register(&self, _b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        Ok(())
    }

    fn settings(&self) -> Option<SettingsDecl> {
        let schema = serde_json::json!({
            "type": "object",
            "properties": {
                "merged": {
                    "x-flm-marks": ["merge-object-key-values", "sort-object-keys"],
                    "default": { "d": 1, "b": 2 },
                },
                "whole": { "x-flm-marks": ["sort-object-keys"] },
            },
        });
        Some(SettingsDecl::new("sorted").config_data(schema, "Sorted.").unwrap())
    }
}

/// The names of the keys of the key `key` of the feature `sorted`, as `settings` give it,
/// and its value.
fn sorted_keys(settings: &Settings, key: &str) -> (Vec<String>, Value) {
    let factory = PackageFactory::new("sorted", |_| Ok(PackageEntry::new("sorted").feature(Arc::new(Sorted)))).unwrap();
    let read = settings.read(&[&factory]).unwrap_or_else(|failure| panic!("{:?}", failure.errors));
    let config = read.packages[factory.name()].config::<DataValue>("sorted").unwrap();
    let value = config.0[key].clone();
    (value.as_object().unwrap().keys().cloned().collect(), value)
}

#[test]
fn a_key_combined_key_by_key_and_sorted_takes_each_source_s_keys_in_the_order_of_their_names() {
    let mut settings = Settings::new();
    // The front matter, written first, still comes after the package it outranks.
    let document = serde_json::json!({ "y": 3, "d": 6, "c": 4, "a": 5 });
    settings.set("sorted", "merged", document, Document(3));
    settings.set("sorted", "merged", serde_json::json!({ "z": 1, "c": 2 }), Package("a.yaml", 2));
    let (names, value) = sorted_keys(&settings, "merged");
    // The default entries, then the package's, then the front matter's, each in the order
    // of their names; a key replaced keeps its place.
    assert_eq!(names, ["b", "d", "c", "z", "a", "y"]);
    assert_eq!(value, serde_json::json!({ "b": 2, "d": 6, "c": 4, "z": 1, "a": 5, "y": 3 }));
}

#[test]
fn a_key_decided_whole_and_sorted_has_its_keys_in_the_order_of_their_names() {
    let mut settings = Settings::new();
    settings.set("sorted", "whole", serde_json::json!({ "b": 1, "a": 2 }), Package("a.yaml", 2));
    let document = serde_json::json!({ "z": 1, "m": 2, "Z": 3, "9": 4, "10": 5 });
    settings.set("sorted", "whole", document, Document(3));
    assert_eq!(sorted_keys(&settings, "whole").0, ["10", "9", "Z", "m", "z"]);
}

/// The relation of packages each reaching the ones listed: `("a.yaml", &["b.yaml"])`.
fn reach(pairs: &[(&str, &[&str])]) -> Reach {
    pairs.iter().map(|(from, to)| (Name::from(*from), to.iter().map(|to| Name::from(*to)).collect())).collect()
}

/// The width in force when the packages write it in the order `writes`, each a file, a
/// width and a line; or the problems.
fn width_of(
    reach: &Reach,
    writes: &[(&'static str, u32, u32)],
) -> Result<SettingValue<TestOrigin>, Vec<Problem<TestOrigin>>> {
    let mut settings = Settings::with_reach(reach.clone());
    for (file, width, line) in writes {
        settings.set("text", "width", Value::from(*width), Package(file, *line));
    }
    settings.read(&[&factory().unwrap()]).map_err(|failure| failure.errors)?;
    Ok(settings.value("text", "width").unwrap())
}

#[test]
fn a_package_wins_over_the_packages_it_reaches_whatever_the_order_written() {
    // `a` uses `b`, which uses `c`; `d` uses none of them.
    let reach = reach(&[("a.yaml", &["b.yaml", "c.yaml"]), ("b.yaml", &["c.yaml"]), ("d.yaml", &[])]);
    let orders: [[(&str, u32, u32); 3]; 3] = [
        [("a.yaml", 30, 2), ("b.yaml", 40, 3), ("c.yaml", 50, 4)],
        [("c.yaml", 50, 4), ("b.yaml", 40, 3), ("a.yaml", 30, 2)],
        [("b.yaml", 40, 3), ("a.yaml", 30, 2), ("c.yaml", 50, 4)],
    ];
    for order in orders {
        let value = width_of(&reach, &order).unwrap();
        assert_eq!((value.value, value.origin), (Value::from(30), Package("a.yaml", 2)));
    }
    let value = width_of(&reach, &[("c.yaml", 50, 4), ("b.yaml", 40, 3)]).unwrap();
    assert_eq!((value.value, value.origin), (Value::from(40), Package("b.yaml", 3)));
    // `b`, then its peer `d`, then `a` which uses `b`: `a` wins over `b` and is a peer of
    // `d`, with which it agrees or disagrees.
    let value = width_of(&reach, &[("b.yaml", 40, 3), ("d.yaml", 30, 5), ("a.yaml", 30, 2)]).unwrap();
    assert_eq!(value.value, Value::from(30));
    let problems = width_of(&reach, &[("b.yaml", 40, 3), ("d.yaml", 60, 5), ("a.yaml", 30, 2)]).unwrap_err();
    assert_eq!(problems.len(), 1, "{problems:?}");
}

#[test]
fn packages_that_reach_each_other_are_peers() {
    let direct = reach(&[("a.yaml", &["a.yaml", "b.yaml"]), ("b.yaml", &["a.yaml", "b.yaml"])]);
    let through = reach(&[
        ("a.yaml", &["a.yaml", "b.yaml", "c.yaml"]),
        ("b.yaml", &["a.yaml", "b.yaml", "c.yaml"]),
        ("c.yaml", &["a.yaml", "b.yaml", "c.yaml"]),
    ]);
    for reach in [direct, through] {
        let problems = width_of(&reach, &[("a.yaml", 30, 2), ("b.yaml", 40, 3)]).unwrap_err();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(width_of(&reach, &[("a.yaml", 30, 2), ("b.yaml", 30, 3)]).is_ok());
    }
}

#[test]
fn a_package_wins_over_the_packages_it_reaches_for_every_kind_of_setting() {
    let factory = factory().unwrap();
    // `a` uses `b`; `a`'s values are written first, so that the order written is not
    // what decides.
    let reach = reach(&[("a.yaml", &["b.yaml"])]);
    // One entry of a key merged entry by entry: `a` replaces `footnote`; `b`'s `aside`
    // stays.
    let words = serde_json::json!({ "base": { "one": "x", "other": "xs" } });
    let entry = |command: &str| serde_json::json!({ "commands": [command], "words": words });
    let mut settings = Settings::with_reach(reach.clone());
    settings.set("xnotes", "kinds", serde_json::json!({ "footnote": entry("fn") }), Package("a.yaml", 2));
    settings.set("xnotes", "kinds", serde_json::json!({ "footnote": entry("note"), "aside": entry("aside") }), Package("b.yaml", 3));
    let combined = entries_of(&settings, "xnotes", "kinds").unwrap();
    let commands: Vec<(&str, &Value)> = combined.iter().map(|(name, value)| (name.as_str(), &value["commands"][0])).collect();
    assert_eq!(commands, [("footnote", &Value::from("fn")), ("aside", &Value::from("aside"))]);
    // A feature's switch, both ways.
    let switch = |a_off: bool| {
        let mut settings = Settings::with_reach(reach.clone());
        let record = |settings: &mut Settings, off: bool, origin: TestOrigin| {
            if off { settings.switch_off("text", origin) } else { settings.switch_on("text", origin) }
        };
        record(&mut settings, a_off, Package("a.yaml", 2));
        record(&mut settings, !a_off, Package("b.yaml", 2));
        assert!(settings.read(&[&factory]).is_ok());
        settings.switched_off("text").is_some()
    };
    assert!(switch(true) && !switch(false));
    // A workflow's render settings, and one field of a workflow.
    let mut settings = Settings::with_reach(reach.clone());
    settings.set("text", "width", Value::from(30), Workflow("text", "a.yaml", 2));
    settings.set("text", "width", Value::from(40), Workflow("text", "b.yaml", 2));
    let outputs = |names: &[&str], origin: TestOrigin| vec![(String::from("outputs"), serde_json::json!(names), origin)];
    settings.add_workflow_fields("text", outputs(&["text"], Package("a.yaml", 4)));
    settings.add_workflow_fields("text", outputs(&["html"], Package("b.yaml", 5)));
    let read = settings.read(&[&factory]).unwrap();
    assert_eq!(read.render.get::<TextRenderOptions>().unwrap().width, Some(30));
    let field = settings.workflow_field("text", "outputs").unwrap();
    assert_eq!((field.value, field.origin), (serde_json::json!(["text"]), Package("a.yaml", 4)));
    // What the workflows run with: the field in force, and a workflow written with
    // settings alone, which has no field.
    settings.add_workflow_fields("quiet", []);
    let workflows = settings.workflows();
    let fields = |name: &str| -> Vec<(String, Value)> {
        workflows[name].iter().map(|(field, written)| (field.clone(), written.value.clone())).collect()
    };
    assert_eq!(fields("text"), [(String::from("outputs"), serde_json::json!(["text"]))]);
    assert_eq!(fields("quiet"), []);
    // The parsing settings.
    let mut settings = Settings::with_reach(reach);
    settings.set_parsing("comments", Value::Bool(false), Package("a.yaml", 1));
    settings.set_parsing("comments", Value::Bool(true), Package("b.yaml", 1));
    assert!(!settings.parsing().unwrap().comments);
}

#[test]
fn an_origin_without_a_peer_takes_the_value_written_last() {
    // A reach among packages changes nothing in a rank without peers.
    let mut settings = Settings::with_reach(reach(&[("a.yaml", &["b.yaml"])]));
    settings.set("text", "width", Value::from(30), Document(2));
    settings.set("text", "width", Value::from(40), Document(5));
    assert_eq!(settings.value("text", "width").unwrap().origin, Document(5));
    settings.set("text", "width", Value::from(50), CommandLine(2));
    settings.set("text", "width", Value::from(60), CommandLine(1));
    let value = settings.value("text", "width").unwrap();
    assert_eq!((value.value, value.origin), (Value::from(60), CommandLine(1)));
    // Values that differ within such a rank are no problem.
    assert!(settings.read(&[&factory().unwrap()]).is_ok());
    settings.switch_off("text", Document(6));
    settings.switch_on("text", Document(7));
    assert!(settings.switched_off("text").is_none());
}

#[test]
fn packages_that_disagree_are_one_problem_on_a_key_a_workflow_field_or_a_workflow_s_setting() {
    let factory = factory().unwrap();
    let one = |problems: Vec<Problem<TestOrigin>>| assert_eq!(problems.len(), 1, "{problems:?}");
    // Packages that disagree on a key.
    let mut settings = Settings::new();
    settings.set("text", "width", Value::from(30), Package("a.yaml", 2));
    settings.set("text", "width", Value::from(40), Package("b.yaml", 3));
    one(settings.read(&[&factory]).unwrap_err().errors);
    // On a field of a workflow, which no document writes.
    let mut settings = Settings::new();
    settings.add_workflow_fields("text", [(String::from("docs"), Value::from("A"), Package("a.yaml", 2))]);
    settings.add_workflow_fields("text", [(String::from("docs"), Value::from("B"), Package("b.yaml", 3))]);
    one(settings.read(&[&factory]).unwrap_err().errors);
    // Between the settings packages give a workflow, an origin with no higher source.
    let mut settings = Settings::new();
    settings.set("text", "width", Value::from(30), Workflow("w", "a.yaml", 2));
    settings.set("text", "width", Value::from(40), Workflow("w", "b.yaml", 3));
    one(settings.read(&[&factory]).unwrap_err().errors);
}

/// A feature `files` whose settings are declared from data: `bib` and `list` paths, and
/// `entries` merged entry by entry, each entry's `file` a path.
struct Files;

impl FlmFeature for Files {
    fn info(&self) -> FeatureInfo {
        FeatureInfo::new("files", "Files")
    }

    fn register(&self, _b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        Ok(())
    }

    fn settings(&self) -> Option<SettingsDecl> {
        let schema = serde_json::json!({
            "type": "object",
            "properties": {
                "bib": { "x-flm-marks": ["path"] },
                "list": { "x-flm-marks": ["path"] },
                "entries": {
                    "x-flm-marks": ["merge-object-key-values", "remove-key-when-value-is-false"],
                    "additionalProperties": { "properties": { "file": { "x-flm-marks": ["path"] } } },
                },
            },
        });
        Some(SettingsDecl::new("files").config_data(schema, "Files.").unwrap())
    }
}

/// A feature `nosettings` that takes no settings.
struct NoSettings;

impl FlmFeature for NoSettings {
    fn info(&self) -> FeatureInfo {
        FeatureInfo::new("nosettings", "No settings")
    }

    fn register(&self, _b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        Ok(())
    }
}

#[test]
fn a_path_is_resolved_by_the_origin_s_own_rule() {
    let factory = PackageFactory::new("files", |_| Ok(PackageEntry::new("files").feature(Arc::new(Files)))).unwrap();
    let mut settings = Settings::new();
    settings.set("files", "bib", Value::from("refs.bib"), Package("pkg/a.yaml", 2));
    settings.set("files", "list", serde_json::json!(["x.bib", "/abs/y.bib"]), Package("flows/w.yaml", 3));
    settings.set("files", "entries", serde_json::json!({ "one": { "file": "one.txt" } }), Package("p/a.yaml", 4));
    settings.set("files", "entries", serde_json::json!({ "two": { "file": "two.txt" } }), Package("q/b.yaml", 5));
    settings.set("files", "entries", serde_json::json!({ "three": { "file": "three.txt" } }), CommandLine(1));
    let read = settings.read(&[&factory]).unwrap();
    let config = read.packages[factory.name()].config::<DataValue>("files").unwrap();
    assert_eq!(config.0["bib"], "pkg/refs.bib");
    assert_eq!(config.0["list"], serde_json::json!(["flows/x.bib", "/abs/y.bib"]));
    // Each entry by its own origin; the command line's is left as written.
    let files: Vec<&Value> = ["one", "two", "three"].iter().map(|name| &config.0["entries"][name]["file"]).collect();
    assert_eq!(files, ["p/one.txt", "q/two.txt", "three.txt"]);
}

/// A feature `sources` whose key `source` is the path of a file, or a map
/// whose `file` alone is one.
struct Sources;

impl FlmFeature for Sources {
    fn info(&self) -> FeatureInfo {
        FeatureInfo::new("sources", "Sources")
    }

    fn register(&self, _b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        Ok(())
    }

    fn settings(&self) -> Option<SettingsDecl> {
        let schema = serde_json::json!({
            "type": "object",
            "properties": {
                "source": {
                    "anyOf": [
                        { "type": "string", "x-flm-marks": ["path"] },
                        {
                            "type": "object",
                            "properties": { "file": { "type": "string", "x-flm-marks": ["path"] }, "title": {} },
                        },
                    ],
                },
            },
        });
        Some(SettingsDecl::new("sources").config_data(schema, "Sources.").unwrap())
    }
}

#[test]
fn a_path_mark_of_one_alternative_does_not_reach_a_value_of_another_type() {
    let factory =
        PackageFactory::new("sources", |_| Ok(PackageEntry::new("sources").feature(Arc::new(Sources)))).unwrap();
    let source = |value: Value| {
        let mut settings = Settings::new();
        settings.set("sources", "source", value, Package("pkg/a.yaml", 2));
        let read = settings.read(&[&factory]).unwrap();
        read.packages[factory.name()].config::<DataValue>("sources").unwrap().0["source"].clone()
    };
    assert_eq!(source(Value::from("a.txt")), "pkg/a.txt");
    assert_eq!(
        source(serde_json::json!({ "file": "a.txt", "title": "b.txt" })),
        serde_json::json!({ "file": "pkg/a.txt", "title": "b.txt" })
    );
}

/// The schema of a map of files or the path of one file: the map is combined key by key
/// over the default entry `d`, and every text is a path.
fn choice() -> Value {
    serde_json::json!({
        "anyOf": [
            { "type": "string", "x-flm-marks": ["path"] },
            {
                "type": "object",
                "x-flm-marks": ["merge-object-key-values"],
                "default": { "d": "default" },
                "additionalProperties": { "type": "string", "x-flm-marks": ["path"] },
            },
        ],
    })
}

/// A feature `choices` whose key `choice` has the schema [`choice`], through a definition.
struct Choices;

impl FlmFeature for Choices {
    fn info(&self) -> FeatureInfo {
        FeatureInfo::new("choices", "Choices")
    }

    fn register(&self, _b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        Ok(())
    }

    fn settings(&self) -> Option<SettingsDecl> {
        let schema = serde_json::json!({
            "type": "object",
            "properties": { "choice": { "$ref": "#/$defs/Choice" } },
            "$defs": { "Choice": choice() },
        });
        Some(SettingsDecl::new("choices").config_data(schema, "Choices.").unwrap())
    }
}

fn choices_factory() -> PackageFactory {
    PackageFactory::new("choices", |_| Ok(PackageEntry::new("choices").feature(Arc::new(Choices)))).unwrap()
}

/// The settings that write each value of `writes` for `choices.choice`, with the packages
/// that each package reaches.
fn choices(reaches: &[(&str, &[&str])], writes: &[(Value, TestOrigin)]) -> Settings {
    let mut settings = Settings::with_reach(reach(reaches));
    for (value, origin) in writes {
        settings.set("choices", "choice", value.clone(), origin.clone());
    }
    settings
}

/// The value in effect of `choices.choice`, which reading the settings accepts.
fn chosen(settings: &Settings) -> KeyInEffect<TestOrigin> {
    let factory = choices_factory();
    settings.read(&[&factory]).unwrap_or_else(|failure| panic!("{:?}", failure.errors));
    settings.in_effect(&[&factory])["choices"].keys["choice"].clone()
}

/// The place decided whole that contains `path` below `choices.choice`: its depth and the
/// origin of its value.
fn choice_decided_at(settings: &Settings, path: &[&str]) -> Option<(usize, Option<TestOrigin>)> {
    let factory = choices_factory();
    settings.decided_at(factory.settings("choices"), "choices", "choice", path).map(|at| (at.depth, at.origin))
}

#[test]
fn maps_at_a_place_that_admits_a_text_too_are_combined_over_the_default_entries() {
    let settings = choices(&[], &[
        (serde_json::json!({ "a": "a", "b": "b" }), Package("p/a.yaml", 1)),
        (serde_json::json!({ "b": "c" }), Document(2)),
    ]);
    assert_eq!(chosen(&settings).value, serde_json::json!({ "d": "default", "a": "p/a", "b": "c" }));
    assert_eq!(choice_decided_at(&settings, &[]), None);
    assert_eq!(choice_decided_at(&settings, &["a"]), Some((1, Some(Package("p/a.yaml", 1)))));
}

#[test]
fn a_text_of_the_highest_source_replaces_every_map_below_it() {
    let settings = choices(&[], &[
        (serde_json::json!({ "a": "a" }), Defaults),
        (Value::from("one"), Package("p/a.yaml", 1)),
    ]);
    let in_effect = chosen(&settings);
    // The path of the text is resolved by its own origin.
    assert_eq!((in_effect.value, in_effect.origin), (Value::from("p/one"), Package("p/a.yaml", 1)));
    assert!(in_effect.entry_origins.is_empty());
    for path in [&[] as &[&str], &["a"]] {
        assert_eq!(choice_decided_at(&settings, path), Some((0, Some(Package("p/a.yaml", 1)))));
    }
}

#[test]
fn maps_above_a_text_are_combined_from_no_entry() {
    let settings = choices(&[], &[
        (serde_json::json!({ "a": "a" }), Defaults),
        (Value::from("one"), Package("p/a.yaml", 1)),
        (serde_json::json!({ "b": "b" }), Document(2)),
        (serde_json::json!({ "c": "c" }), CommandLine(1)),
    ]);
    assert_eq!(chosen(&settings).value, serde_json::json!({ "b": "b", "c": "c" }));
    assert_eq!(choice_decided_at(&settings, &["b"]), Some((1, Some(Document(2)))));
    // What the text replaces is not in effect below the place either.
    assert_eq!(choice_decided_at(&settings, &["a"]), Some((1, None)));
    // In a rank whose sources are not packages, the order written decides.
    let written = |values: [Value; 2]| chosen(&choices(&[], &values.map(|value| (value, CommandLine(1))))).value;
    let map = serde_json::json!({ "a": "a" });
    assert_eq!(written([Value::from("one"), map.clone()]), map);
    assert_eq!(written([map, Value::from("one")]), "one");
}

#[test]
fn peers_at_a_place_that_admits_a_text_or_a_map_must_agree_on_the_form() {
    let (a, b, c) = (Package("a.yaml", 1), Package("b.yaml", 2), Package("c.yaml", 3));
    let map = |name: &str, value: &str| Value::Object(Map::from_iter([(name.to_string(), Value::from(value))]));
    let problems = |settings: &Settings| {
        settings.read(&[&choices_factory()]).map_or_else(|failure| failure.errors, |_| Vec::new())
    };
    // Two maps are compared key by key.
    let settings = choices(&[], &[(map("a", "x"), a.clone()), (map("b", "y"), b.clone())]);
    assert_eq!(chosen(&settings).value, serde_json::json!({ "d": "default", "a": "x", "b": "y" }));
    assert_eq!(problems(&choices(&[], &[(map("a", "x"), a.clone()), (map("a", "y"), b.clone())])).len(), 1);
    // Two texts must be equal.
    let settings = choices(&[], &[(Value::from("x"), a.clone()), (Value::from("x"), b.clone())]);
    assert_eq!(chosen(&settings).value, "x");
    assert_eq!(problems(&choices(&[], &[(Value::from("x"), a.clone()), (Value::from("y"), b.clone())])).len(), 1);
    // A map and a text disagree, in either order, and the problem gives both origins.
    let (text, entry) = ((Value::from("x"), a.clone()), (map("b", "y"), b.clone()));
    for writes in [[text.clone(), entry.clone()], [entry.clone(), text.clone()]] {
        let found = problems(&choices(&[], &writes));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!([&a, &b].iter().all(|origin| found[0].detail.contains(&origin.to_string())), "{}", found[0].detail);
        // A higher source settles the disagreement, and replaces both values.
        let [first, second] = writes;
        let above = choices(&[], &[first.clone(), second.clone(), (map("c", "z"), Document(4))]);
        assert_eq!(chosen(&above).value, map("c", "z"));
        // So does a package that reaches both; one that reaches the text's package alone
        // stays a peer of the map's.
        let third = (map("c", "z"), c.clone());
        let writes = [first, second, third];
        assert_eq!(chosen(&choices(&[("c.yaml", &["a.yaml", "b.yaml"])], &writes)).value, map("c", "z"));
        let beside = chosen(&choices(&[("c.yaml", &["a.yaml"])], &writes)).value;
        assert_eq!(beside, serde_json::json!({ "b": "y", "c": "z" }));
    }
    // Between two packages of which one reaches the other, the text and the map replace
    // each other.
    let writes = [text, entry];
    assert_eq!(chosen(&choices(&[("a.yaml", &["b.yaml"])], &writes)).value, "x");
    assert_eq!(chosen(&choices(&[("b.yaml", &["a.yaml"])], &writes)).value, map("b", "y"));
}

#[test]
fn a_value_of_a_type_that_a_place_admits_beside_a_map_does_not_open_it_to_others() {
    let writes = [(Value::from("one"), Defaults), (Value::from(3), Document(3))];
    let settings = choices(&[], &writes);
    let factory = choices_factory();
    let problems = settings.read(&[&factory]).unwrap_err().errors;
    assert_eq!(problems.iter().map(|problem| &problem.origin).collect::<Vec<_>>(), [&Some(Document(3))]);
}

#[test]
fn the_settings_in_effect_hold_a_merged_key_s_combined_value_with_each_entry_s_origin() {
    let factory = factory().unwrap();
    let defaults: Vec<String> =
        factory.settings("xnotes").unwrap().default_entries("kinds").unwrap().keys().cloned().collect();
    let removed = defaults.first().cloned().expect("a default entry");
    let entry = serde_json::json!({ "words": { "base": { "one": "aside", "other": "asides" } } });
    let mut settings = Settings::new();
    settings.set("xnotes", "kinds", serde_json::json!({ "aside": entry.clone() }), Package("a.yaml", 2));
    settings.set("xnotes", "kinds", serde_json::json!({ removed.clone(): false }), Document(3));
    let in_effect = settings.in_effect(&[&factory]);
    let kinds = &in_effect["xnotes"].keys["kinds"];
    // The feature's own entries first, less the one the front matter removed, then the
    // package's; the value is the one `read` reads.
    let names: Vec<&str> = kinds.value.as_object().unwrap().keys().map(String::as_str).collect();
    let mut expected: Vec<&str> = defaults.iter().map(String::as_str).filter(|name| *name != removed).collect();
    expected.push("aside");
    assert_eq!(names, expected);
    assert_eq!(kinds.value["aside"], entry);
    let read: Map<String, Value> = entries_of(&settings, "xnotes", "kinds").unwrap().into_iter().collect();
    assert_eq!(kinds.value, Value::Object(read));
    // Each entry a source wrote has its origin, the removed one included; the key's origin
    // is the highest source's.
    let origins: Vec<(&str, &TestOrigin)> =
        kinds.entry_origins.iter().map(|(name, origin)| (name.as_str(), origin)).collect();
    let mut expected = vec![("aside", &Package("a.yaml", 2)), (removed.as_str(), &Document(3))];
    expected.sort_by_key(|(name, _)| *name);
    assert_eq!(origins, expected);
    assert_eq!(kinds.origin, Document(3));
}

#[test]
fn the_settings_in_effect_hold_each_key_s_resulting_value_and_origin_paths_resolved() {
    let factory = factory().unwrap();
    let mut settings = Settings::new();
    settings.set("text", "width", Value::from(60), Defaults);
    settings.set("text", "width", Value::from(70), Package("a.yaml", 2));
    settings.set("text", "width", Value::from(80), Document(3));
    settings.set("nosuch", "x", Value::from(1), Document(4));
    settings.set("text", "nosuchkey", Value::from(1), Document(5));
    let in_effect = settings.in_effect(&[&factory]);
    let width = &in_effect["text"].keys["width"];
    assert_eq!((&width.value, &width.origin), (&Value::from(80), &Document(3)));
    assert!(width.entry_origins.is_empty());
    assert_eq!(in_effect["text"].switched_off, None);
    // A key the feature does not declare is listed like the others.
    let undeclared = &in_effect["text"].keys["nosuchkey"];
    assert_eq!((&undeclared.value, &undeclared.origin), (&Value::from(1), &Document(5)));
    // A feature that no factory holds is left out.
    assert!(!in_effect.contains_key("nosuch"));
    // A path is resolved by its origin, each entry of a merged key by its own.
    let files = PackageFactory::new("files", |_| {
        Ok(PackageEntry::new("files").feature(Arc::new(Files)).feature(Arc::new(NoSettings)))
    })
    .unwrap();
    let mut settings = Settings::new();
    settings.set("files", "bib", Value::from("refs.bib"), Package("pkg/a.yaml", 2));
    settings.set("files", "entries", serde_json::json!({ "one": { "file": "one.txt" } }), Package("p/a.yaml", 4));
    settings.set("files", "entries", serde_json::json!({ "two": { "file": "two.txt" } }), CommandLine(1));
    settings.set("nosettings", "x", Value::from(1), Document(5));
    let in_effect = settings.in_effect(&[&files]);
    // The keys of a feature that takes no settings are left out.
    assert!(in_effect["nosettings"].keys.is_empty());
    let keys = &in_effect["files"].keys;
    assert_eq!((&keys["bib"].value, &keys["bib"].origin), (&Value::from("pkg/refs.bib"), &Package("pkg/a.yaml", 2)));
    assert_eq!(keys["entries"].value, serde_json::json!({ "one": { "file": "p/one.txt" }, "two": { "file": "two.txt" } }));
    assert_eq!(keys["entries"].entry_origins["one"], Package("p/a.yaml", 4));
    assert_eq!(keys["entries"].entry_origins["two"], CommandLine(1));
}

#[test]
fn the_settings_in_effect_say_where_a_feature_was_switched_off() {
    let factory = factory().unwrap();
    let mut settings = Settings::new();
    settings.switch_off("text", Document(1));
    settings.set("text", "width", Value::from(30), CommandLine(1));
    let in_effect = settings.in_effect(&[&factory]);
    assert_eq!(in_effect["text"].switched_off, Some(Document(1)));
    assert!(in_effect["text"].keys.is_empty(), "no key of a feature switched off is in effect");
    // A higher source switches it on again, and its keys are in effect.
    settings.switch_on("text", CommandLine(2));
    let in_effect = settings.in_effect(&[&factory]);
    assert_eq!(in_effect["text"].switched_off, None);
    assert_eq!(in_effect["text"].keys["width"].value, Value::from(30));
}

// --- the settings of compose templates, combined key by key ----------------------------------

/// The factory of a package `std` that holds the feature `compose`, whose declaration
/// `decl` makes from the feature's own.
fn compose_factory(decl: fn(SettingsDecl) -> SettingsDecl) -> PackageFactory {
    struct Compose(fn(SettingsDecl) -> SettingsDecl);
    impl FlmFeature for Compose {
        fn info(&self) -> FeatureInfo {
            ComposeFeature::new("std").info()
        }
        fn register(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
            ComposeFeature::new("std").register(b)
        }
        fn settings(&self) -> Option<SettingsDecl> {
            ComposeFeature::new("std").settings().map(self.0)
        }
    }
    let feature = Arc::new(Compose(decl));
    PackageFactory::new("std", move |_| Ok(PackageEntry::new("std").feature(feature.clone()))).unwrap()
}

/// The settings that the combined settings `settings` give the compose template `name` of
/// HTML, as the composer receives them, read through `factory`.
fn template_settings(settings: &Settings, factory: &PackageFactory, name: &str) -> Map<String, Value> {
    let read = settings.read(&[factory]).unwrap_or_else(|failure| panic!("{:?}", failure.errors));
    read.render.get::<ComposeOptions>().unwrap().config_for("html", name).cloned().unwrap_or_default()
}

#[test]
fn a_setting_of_a_compose_template_written_in_the_front_matter_leaves_the_package_s_others() {
    let factory = compose_factory(|decl| decl);
    let mut settings = Settings::new();
    let package = serde_json::json!({ "html": { "base": { "accent": "navy", "logo": "a.svg" }, "other": { "width": 3 } } });
    settings.set("compose", "template_config", package, Package("a.yaml", 2));
    settings.set("compose", "template_config", serde_json::json!({ "html": { "base": { "accent": "red" } } }), Document(4));
    let base = template_settings(&settings, &factory, "base");
    assert_eq!(Value::Object(base), serde_json::json!({ "accent": "red", "logo": "a.svg" }));
    assert_eq!(Value::Object(template_settings(&settings, &factory, "other")), serde_json::json!({ "width": 3 }));
    let in_effect = settings.in_effect(&[&factory]);
    let config = &in_effect["compose"].keys["template_config"];
    assert_eq!(config.origin_at(&["html", "base", "accent"]), &Document(4));
    assert_eq!(config.origin_at(&["html", "base", "logo"]), &Package("a.yaml", 2));
    assert_eq!(config.origin_at(&["html", "other", "width"]), &Package("a.yaml", 2));
}

#[test]
fn a_setting_of_a_compose_template_written_false_is_false() {
    let factory = compose_factory(|decl| decl);
    let mut settings = Settings::new();
    settings.set("compose", "template_config", serde_json::json!({ "html": { "base": { "logo": "a.svg" } } }), Package("a.yaml", 2));
    settings.set("compose", "template_config", serde_json::json!({ "html": { "base": { "logo": false } } }), Document(4));
    assert_eq!(template_settings(&settings, &factory, "base").get("logo"), Some(&Value::Bool(false)));
}

#[test]
fn a_setting_whose_null_gives_its_default_is_left_out_of_the_combined_settings() {
    let factory = compose_factory(|decl| decl.default_on_null("template_config.*.*.*"));
    let mut settings = Settings::new();
    let package = serde_json::json!({ "html": { "base": { "accent": "navy", "logo": "a.svg" } } });
    settings.set("compose", "template_config", package, Package("a.yaml", 2));
    settings.set("compose", "template_config", serde_json::json!({ "html": { "base": { "logo": null } } }), Document(4));
    // The composer writes these settings over the compose template's defaults key by key,
    // so that the template reads its own default of `logo`.
    let base = template_settings(&settings, &factory, "base");
    assert_eq!(Value::Object(base), serde_json::json!({ "accent": "navy" }));
}

#[test]
fn peers_that_disagree_on_a_setting_of_a_compose_template_are_a_problem_for_that_setting() {
    let factory = compose_factory(|decl| decl);
    let mut settings = Settings::new();
    let a = serde_json::json!({ "html": { "base": { "accent": "navy", "logo": "a.svg" } } });
    settings.set("compose", "template_config", a, Package("a.yaml", 2));
    settings.set("compose", "template_config", serde_json::json!({ "html": { "base": { "accent": "red" } } }), Package("b.yaml", 3));
    let problems = settings.read(&[&factory]).unwrap_err().errors;
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].detail.contains("‘compose.template_config.html.base.accent’"), "{}", problems[0].detail);
    let in_effect = settings.in_effect(&[&factory]);
    let base = &in_effect["compose"].keys["template_config"].value["html"]["base"];
    assert_eq!(base["logo"], Value::from("a.svg"));
}

#[test]
fn the_paths_a_package_writes_in_a_map_of_a_compose_template_s_settings_are_resolved_against_it() {
    // A map of files merged entry by entry, its node marked `path` and typed `object`: the
    // mark applies to the map by its type, and covers every text of each entry.
    let factory = compose_factory(|decl| {
        let schema = serde_json::json!({
            "type": "object",
            "properties": {
                "files": {
                    "type": "object",
                    "additionalProperties": { "type": ["string", "boolean"] },
                    "x-flm-marks": ["merge-object-key-values", "remove-key-when-value-is-false", "path"],
                },
            },
        });
        declare_template_settings(decl, "html", "base", schema).unwrap()
    });
    let mut settings = Settings::new();
    let written = |files: Value| serde_json::json!({ "html": { "base": { "files": files } } });
    settings.set("compose", "template_config", written(serde_json::json!({ "one": "one.tex" })), Package("p/a.yaml", 2));
    settings.set("compose", "template_config", written(serde_json::json!({ "two": "two.tex" })), Package("q/b.yaml", 3));
    settings.set("compose", "template_config", written(serde_json::json!({ "three": "three.tex" })), Document(4));
    let base = template_settings(&settings, &factory, "base");
    // Each entry by its own origin; the front matter's is left as written.
    assert_eq!(base["files"], serde_json::json!({ "one": "p/one.tex", "two": "q/two.tex", "three": "three.tex" }));
}

#[test]
fn a_setting_of_a_compose_template_written_as_a_text_or_a_map_combines_by_the_schema_of_the_template() {
    let factory = compose_factory(|decl| {
        let schema = serde_json::json!({ "type": "object", "properties": { "files": choice() } });
        declare_template_settings(decl, "html", "base", schema).unwrap()
    });
    let written = |files: Value| serde_json::json!({ "html": { "base": { "files": files } } });
    let mut settings = Settings::new();
    settings.set("compose", "template_config", written(Value::from("one.tex")), Package("p/a.yaml", 2));
    assert_eq!(template_settings(&settings, &factory, "base")["files"], "p/one.tex");
    settings.set("compose", "template_config", written(serde_json::json!({ "two": "two.tex" })), Document(4));
    assert_eq!(template_settings(&settings, &factory, "base")["files"], serde_json::json!({ "two": "two.tex" }));
}
