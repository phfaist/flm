//! The packages that a document uses (`flm_host::packages`), found among `std`,
//! `math-passthrough` and the program's own: their order, each once, and the problem of a name
//! that matches none.

use std::sync::Arc;

use flm_core::core::registry::{PackageCatalog, PackageEntry, PackageFactory};
use flm_ext::ExtensionLoader;
use flm_host::extensions::{ExtensionFinder, ExtensionFolder};
use flm_host::files::{BuildFiles, MemoryFiles};
use flm_host::output::{MemorySink, Naming};
use flm_host::packages::{EntrySource, LoaderParts, carried, catalog, loader, resolve};
use flm_host::place::Place;
use flm_host::stdpkg::{self, StdParts};

fn std_factory() -> PackageFactory {
    stdpkg::factory(StdParts {
        sink: Some(Arc::new(MemorySink::new())),
        ..StdParts::new(Arc::new(Naming::Folder))
    })
    .unwrap()
}

fn parts(
    files: MemoryFiles,
    compiled: &[PackageFactory],
) -> (Arc<ExtensionFinder>, Arc<ExtensionLoader>, PackageCatalog) {
    let folder = ExtensionFolder { path: String::from("defs"), required: false };
    let files: Arc<dyn flm_host::files::Files> = Arc::new(files);
    let service = flm_host::files::ServiceFiles::new(Arc::clone(&files));
    let finder =
        Arc::new(ExtensionFinder::new(BuildFiles::new(Arc::clone(&files)), service, vec![folder]));
    let loader = loader(&finder, LoaderParts::new());
    let catalog = catalog(std_factory(), compiled, Arc::clone(&loader)).unwrap();
    (finder, loader, catalog)
}

fn names(factories: &[PackageFactory]) -> Vec<String> {
    factories.iter().map(|factory| factory.name().to_string()).collect()
}

#[test]
fn the_compiled_packages_are_std_math_passthrough_then_the_program_s() {
    let host = PackageFactory::new("hostpkg", |_| Ok(PackageEntry::new("hostpkg"))).unwrap();
    assert_eq!(names(&carried(std_factory(), &[host]).unwrap()), ["std", "math-passthrough", "hostpkg"]);
}

#[test]
fn each_package_comes_after_those_it_uses_and_once() {
    let host = PackageFactory::new("hostpkg", |_| Ok(PackageEntry::new("hostpkg")))
        .unwrap()
        .uses(stdpkg::PACKAGE);
    let (finder, loader, catalog) = parts(MemoryFiles::new(), &[host]);
    let given = || EntrySource::Given(String::from("the host's list"));
    let found = resolve(&catalog, &loader, &finder, &[(String::from("hostpkg"), given())], None).unwrap();
    assert_eq!(names(&found), ["std", "hostpkg"]);
    // The initial list `std`, then the document's `hostpkg`: `std` once.
    let place = Place { line: 3, column: 9 };
    let named = [(String::from("std"), given()), (String::from("hostpkg"), EntrySource::File(place))];
    assert_eq!(names(&resolve(&catalog, &loader, &finder, &named, None).unwrap()), ["std", "hostpkg"]);
    assert!(resolve(&catalog, &loader, &finder, &[], None).unwrap().is_empty());
}

#[test]
fn a_name_that_matches_no_package_is_placed() {
    let (finder, loader, catalog) = parts(MemoryFiles::new(), &[]);
    let place = Place { line: 3, column: 9 };
    let named = [(String::from("nosuch"), EntrySource::File(place))];
    let problems = resolve(&catalog, &loader, &finder, &named, Some("d.flm")).unwrap_err();
    assert_eq!((problems[0].file.as_deref(), problems[0].place), (Some("d.flm"), Some(place)));
    assert_eq!(problems[0].name, "nosuch");
    // An entry the request gives is in no file.
    let named = [(String::from("nosuch"), EntrySource::Given(String::from("the option `--initial-use`")))];
    let problems = resolve(&catalog, &loader, &finder, &named, Some("d.flm")).unwrap_err();
    assert_eq!((problems[0].file.as_deref(), problems[0].place), (None, None));
    assert_eq!(problems[0].name, "nosuch");
    // Its message carries the label of where its list comes from.
    assert!(problems[0].detail.contains("the option `--initial-use`"), "{problems:?}");
}
