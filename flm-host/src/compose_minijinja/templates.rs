//! The built-in compose templates, all written for the template engine `minijinja` and read
//! as an extension's are ([`flm_ext::templates`]). A host gives them to the feature
//! `compose-minijinja` ([`ComposeMinijinjaFeature::new`](super::ComposeMinijinjaFeature::new)),
//! all of them or those it chooses.
//!
//! The built-in compose templates are kept under `templates/OUTPUT/` in this crate's sources,
//! in the two layouts of an extension's: the file `NAME.yaml`, a description alone, for a
//! compose template with no text, or the folder `NAME/` holding the description
//! `flmtemplate.yaml`, whose key `main` gives the template's text, a file of the folder. A
//! description is a map of the keys that [`Template::from_data`] lists; its keys `name` and
//! `output` give the compose template's name and output, which in this crate are always the
//! names of its place: `NAME`, the name of its file without `.yaml` or of its folder, and
//! `OUTPUT`.
//!
//! The build script of this crate (`build.rs`) compiles every file of the folder into the
//! program, as a static table of paths and bytes, each path `templates/` followed by the
//! file's path in the folder (`templates/html/simple/flmtemplate.yaml`). [`std_templates`]
//! reads them from that table ([`StaticFiles`]) with the reader of an extension's compose
//! templates ([`flm_ext::templates::read_folder`]), each description through the YAML step
//! of an extension's data files, under the root `std`: the place of each text is
//! `std:templates/…` ([`Template::source`]), and a compose template reads the files of the
//! folder by a path relative to its own file, or by `self:` and a path from `templates/`,
//! as an extension's reads its own.
//!
//! The compose template `article` of the output `html` writes the Latin Modern fonts into its
//! page. The fonts have a license of their own, the GUST Font License. Its text is the file
//! `templates/html/article/latin-modern/GUST-FONT-LICENSE.txt` of [`std_files`], beside the
//! stylesheet that contains the fonts.
//!
//! Adding a built-in compose template is writing its file or its folder. The outputs are
//! independent: a compose template may exist for one output only.

use flm_core::stdlib::features::compose::Template;
use flm_ext::engine::ExtensionIdentity;
use flm_ext::paths::Root;

use crate::static_files::StaticFiles;

include!(concat!(env!("OUT_DIR"), "/std_templates.rs"));

/// Returns the built-in compose templates in the order of the table: by the folder
/// `OUTPUT`, then by the name of each one's file or folder, in name order. See the [module
/// documentation](self).
///
/// `package` is the name of the package that contributes the templates: it is the field
/// [`package`](Template::package) of each, and the messages about their files name it. The
/// place of each text is under the root `std` whatever the package's name, so the host's
/// reader of qualified paths serves that root from [`std_files`].
///
/// The compose templates `none` are those of the library's feature `compose`, and this
/// function does not return them
/// ([`none_templates`](flm_core::stdlib::features::compose::none_templates)).
///
/// # Errors
///
/// Returns a text, for a person to read, that says why one of these compose
/// templates cannot be read, the problems the reader finds separated by `; `. That would
/// be a fault in this crate's files; its tests check that it does not happen.
pub fn std_templates(package: &str) -> Result<Vec<Template>, String> {
    let identity = ExtensionIdentity { identity: String::from(package), stem: String::from(package), name: String::from(package) };
    flm_ext::templates::read_folder(&std_files(package), &Root::Std, package, &identity).map_err(|errors| {
        errors.iter().map(|error| error.detail()).collect::<Vec<_>>().join("; ")
    })
}

/// Returns the files of the built-in compose templates, each path beginning with
/// `templates/`. A host that offers the templates serves the root `std` from these files, in
/// the reader that it gives to the engine
/// ([`MinijinjaEngine::new`](super::MinijinjaEngine::new)), because a compose template reads
/// its stylesheets and its partials when it is applied.
///
/// `package` is the name of the package that contributes the templates, which the messages
/// about a file show.
pub fn std_files(package: &str) -> StaticFiles {
    StaticFiles::new(FILES.iter().copied(), package, package)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flm_ext::templates::TEMPLATE_FILE;

    /// The name of the package that contributes the templates in the tests.
    const PACKAGE: &str = "test";

    /// The output and the name that the place of the description at `path` gives,
    /// `templates/OUTPUT/NAME.yaml` or `templates/OUTPUT/NAME/flmtemplate.yaml`.
    fn described(path: &str) -> Option<(&str, &str)> {
        let rest = path.strip_prefix("templates/")?;
        match rest.split('/').collect::<Vec<_>>().as_slice() {
            [output, file] => Some((*output, file.strip_suffix(".yaml")?)),
            [output, name, file] if *file == TEMPLATE_FILE => Some((*output, *name)),
            _ => None,
        }
    }

    /// The entries of `folder` with their names, leaving out the names that begin with `.`,
    /// as the build script does.
    fn entries(folder: &std::path::Path) -> Vec<(String, std::path::PathBuf)> {
        std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap())
            .map(|entry| (entry.file_name().into_string().unwrap(), entry.path()))
            .filter(|(name, _)| !name.starts_with('.'))
            .collect()
    }

    #[test]
    fn the_table_holds_every_description_of_the_folder() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/src/compose_minijinja/templates");
        let mut descriptions = Vec::new();
        for (output, output_path) in entries(std::path::Path::new(folder)) {
            for (name, entry_path) in entries(&output_path) {
                let path = format!("templates/{output}/{name}");
                if entry_path.join(TEMPLATE_FILE).is_file() {
                    descriptions.push(format!("{path}/{TEMPLATE_FILE}"));
                } else if name.ends_with(".yaml") {
                    descriptions.push(path);
                }
            }
        }
        assert!(!descriptions.is_empty());
        for description in &descriptions {
            assert!(FILES.iter().any(|(path, _)| path == description), "{description}");
        }
    }

    #[test]
    fn every_description_reads_and_gives_the_output_and_the_name_of_its_place() {
        let templates = std_templates(PACKAGE).unwrap();
        let descriptions: Vec<(&str, &str)> = FILES.iter().filter_map(|(path, _)| described(path)).collect();
        assert_eq!(templates.len(), descriptions.len());
        for ((output, name), template) in descriptions.iter().zip(&templates) {
            assert_eq!((template.output.as_str(), template.name.as_str()), (*output, *name));
            assert_eq!(template.package, PACKAGE);
        }
    }

    #[test]
    fn no_two_templates_share_an_output_and_a_name() {
        let templates = std_templates(PACKAGE).unwrap();
        for (i, template) in templates.iter().enumerate() {
            let (output, name) = (&template.output, &template.name);
            assert!(!templates[..i].iter().any(|other| (&other.output, &other.name) == (output, name)), "{output} {name}");
        }
    }
}
