//! The starter documents, which File > New copies: the ones shipped with the app (the
//! table [`SHIPPED`] of the module `shipped`, whose texts are files of the folder
//! `starters/` of the crate, embedded in the program), then the author's own, the files
//! `NAME.flm` of the folder `.flm/starters/` of the home folder
//! ([`flm::preview::home_folder`]), each named by its `NAME`.
//!
//! A starter is copied to the place that the author chooses, with four variables replaced
//! ([`replaced`]): `@@NAME@@`, the new file's name without `.flm`; `@@DATE@@`, the day of
//! the copy in the author's time zone, written `YYYY-MM-DD`; and `@@NAME_YAML_SQ_ESCAPED@@`
//! and `@@DATE_YAML_SQ_ESCAPED@@`, the same two values escaped for a string of the front
//! matter between single quotation marks, which the starter writes around the variable
//! (`title: '@@NAME_YAML_SQ_ESCAPED@@'`).
//!
//! The app does not create the author's folder. It reads the folder each time it lists the
//! starters ([`starters`]).

mod shipped;

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use chrono::{Local, NaiveDate};
use flm::DocumentOptions;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

use self::shipped::{SHIPPED, Shipped};
use crate::documents::documents;
use crate::report;

/// The suggested name of a new document without `.flm` made from a starter of the author, of
/// which the dialog for saving makes the file name that it suggests. A shipped starter has
/// its own ([`Shipped::file_name`]).
const SUGGESTED_NAME: &str = "Untitled";

/// The extension of a starter's file, and of the documents.
const EXTENSION: &str = "flm";

/// The beginning of the identifier of a shipped starter, which its key follows.
const SHIPPED_ID: &str = "starter:";

/// The beginning of the identifier of a starter of the author, which the path of the
/// starter's file follows.
const OWN_ID: &str = "starter-file:";

/// A starter document: one shipped with the app, or a file of the author's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Starter {
    /// An entry of the table of the shipped starters.
    Shipped(&'static Shipped),
    /// The file `NAME.flm` of the author's folder, by its path, which is a Unicode text.
    Own(PathBuf),
}

impl Starter {
    /// The starters shipped with the app, in the order of the list.
    pub fn shipped() -> impl Iterator<Item = Starter> {
        SHIPPED.iter().map(Starter::Shipped)
    }

    /// The starter's name, as the menu shows it.
    pub fn name(&self) -> Cow<'_, str> {
        match self {
            Starter::Shipped(shipped) => Cow::Borrowed(shipped.name),
            Starter::Own(file) => file.file_stem().map(|stem| stem.to_string_lossy()).unwrap_or_default(),
        }
    }

    /// The suggested name of a new document made from the starter, without `.flm`.
    fn suggested_name(&self) -> &'static str {
        match self {
            Starter::Shipped(shipped) => shipped.file_name,
            Starter::Own(_) => SUGGESTED_NAME,
        }
    }

    /// The address of the picture of the starter's rendered document, relative to the welcome
    /// page ([`Shipped::thumbnail`]); `None` for a starter of the author, which has none.
    pub fn thumbnail(&self) -> Option<String> {
        match self {
            Starter::Shipped(shipped) => Some(shipped.thumbnail()),
            Starter::Own(_) => None,
        }
    }

    /// Whether the starter is shipped with the app.
    pub fn is_shipped(&self) -> bool {
        matches!(self, Starter::Shipped(_))
    }

    /// Whether the starter is the first of the table of the shipped starters, the one that
    /// Cmd/Ctrl+N makes.
    pub fn is_first_shipped(&self) -> bool {
        SHIPPED.first().is_some_and(|first| *self == Starter::Shipped(first))
    }

    /// The starter's identifier, which [`Starter::from_id`] reads back: the identifier of its
    /// item in *File > New*, and of its card in the welcome window.
    pub fn id(&self) -> String {
        match self {
            Starter::Shipped(shipped) => format!("{SHIPPED_ID}{}", shipped.key),
            // The list holds only starters whose path is Unicode text.
            Starter::Own(file) => format!("{OWN_ID}{}", file.to_string_lossy()),
        }
    }

    /// The starter of the identifier `id`, made by [`Starter::id`]; `None` for another text.
    pub fn from_id(id: &str) -> Option<Starter> {
        if let Some(key) = id.strip_prefix(SHIPPED_ID) {
            return SHIPPED.iter().find(|shipped| shipped.key == key).map(Starter::Shipped);
        }
        id.strip_prefix(OWN_ID).map(|file| Starter::Own(PathBuf::from(file)))
    }

    /// The starter's text, before its variables are replaced.
    ///
    /// # Errors
    ///
    /// The error of the system when the author's file cannot be read, or holds no UTF-8 text.
    fn text(&self) -> std::io::Result<Cow<'static, str>> {
        match self {
            Starter::Shipped(shipped) => Ok(Cow::Borrowed(shipped.text)),
            Starter::Own(file) => std::fs::read_to_string(file).map(Cow::Owned),
        }
    }
}

/// Returns the starters: the shipped ones, then the author's in the order of their names.
pub fn starters() -> Vec<Starter> {
    starters_in(folder().as_deref())
}

/// Returns the folder of the author's starters, `.flm/starters/` of the home folder; `None`
/// when the home folder is unknown.
fn folder() -> Option<PathBuf> {
    flm::preview::home_folder().map(|home| home.join(".flm").join("starters"))
}

/// Returns the shipped starters, then the author's of `folder`: each file `NAME.flm` whose
/// path is a Unicode text, in the order of the names. Without a folder, or when it cannot
/// be read, the shipped starters alone.
fn starters_in(folder: Option<&Path>) -> Vec<Starter> {
    let mut starters: Vec<Starter> = Starter::shipped().collect();
    let Some(entries) = folder.and_then(|folder| std::fs::read_dir(folder).ok()) else { return starters };
    let mut files: Vec<(String, PathBuf)> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|file| file.extension().is_some_and(|extension| extension == EXTENSION) && file.is_file())
        .filter_map(|file| {
            file.to_str()?;
            Some((file.file_stem()?.to_str()?.to_owned(), file))
        })
        .collect();
    files.sort();
    starters.extend(files.into_iter().map(|(_, file)| Starter::Own(file)));
    starters
}

/// Returns `text`, the text of a starter, with its variables replaced in one pass: a value
/// is never read again for a variable, and every other text is copied as written.
///
/// - `@@NAME@@` is `name`, the new file's name without `.flm`, and `@@DATE@@` is `date`,
///   written `YYYY-MM-DD`; each as plain text, with nothing escaped.
/// - `@@NAME_YAML_SQ_ESCAPED@@` and `@@DATE_YAML_SQ_ESCAPED@@` are the same two values, each
///   escaped for a string of YAML between single quotation marks, with no quotation mark
///   added ([`yaml_sq_escaped`]): the starter writes the marks, as in
///   `title: '@@NAME_YAML_SQ_ESCAPED@@'` or `title: 'Notes on @@NAME_YAML_SQ_ESCAPED@@'`.
fn replaced(text: &str, name: &str, date: NaiveDate) -> String {
    let date = date.format("%Y-%m-%d").to_string();
    let variables = [
        ("@@NAME@@", Cow::Borrowed(name)),
        ("@@DATE@@", Cow::Borrowed(date.as_str())),
        ("@@NAME_YAML_SQ_ESCAPED@@", Cow::Owned(yaml_sq_escaped(name))),
        ("@@DATE_YAML_SQ_ESCAPED@@", Cow::Owned(yaml_sq_escaped(&date))),
    ];
    let mut written = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("@@") {
        written.push_str(&rest[..at]);
        rest = &rest[at..];
        match variables.iter().find(|(variable, _)| rest.starts_with(variable)) {
            Some((variable, value)) => {
                written.push_str(value);
                rest = &rest[variable.len()..];
            }
            // The second `@` may begin a variable.
            None => {
                written.push('@');
                rest = &rest[1..];
            }
        }
    }
    written.push_str(rest);
    written
}

/// `value` escaped for a string of YAML between single quotation marks on one line, the
/// marks not included: each single quotation mark of `value` doubled. A character that such
/// a string cannot hold on one line (a control character other than the tab, among them the
/// line ends, and U+FFFE and U+FFFF) is written as the replacement character U+FFFD.
fn yaml_sq_escaped(value: &str) -> String {
    let mut written = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\'' => written.push_str("''"),
            '\t' => written.push('\t'),
            '\u{FFFE}' | '\u{FFFF}' => written.push(char::REPLACEMENT_CHARACTER),
            character if character.is_control() => written.push(char::REPLACEMENT_CHARACTER),
            _ => written.push(character),
        }
    }
    written
}

/// Copies `starter` to a place that the author chooses in the system's dialog for saving a
/// file, its variables replaced ([`replaced`]), then opens the document's window
/// ([`Documents::open`](crate::documents::Documents::open)). The dialog asks the
/// author before it chooses a file that exists, which the copy then replaces. A starter that
/// cannot be read is reported in a message dialog, before the dialog for saving, and a file
/// that cannot be written is reported too.
pub fn new_document(app: &AppHandle, starter: &Starter) {
    let text = match starter.text() {
        Ok(text) => text,
        Err(error) => return report(app, format!("Failed to read starter document ‘{}’: {error}", starter.name())),
    };
    let app = app.clone();
    app.dialog().file().set_file_name(format!("{}.{EXTENSION}", starter.suggested_name())).add_filter("FLM documents", &[EXTENSION]).save_file({
        let app = app.clone();
        move |chosen| {
            let Some(chosen) = chosen else { return };
            let name = chosen.to_string();
            let document = match chosen.into_path() {
                Ok(document) => document,
                Err(error) => return report(&app, format!("Failed to create ‘{name}’: {error}")),
            };
            let name = document.file_stem().map(|stem| stem.to_string_lossy()).unwrap_or_default();
            let copy = replaced(&text, &name, Local::now().date_naive());
            if let Err(error) = std::fs::write(&document, copy) {
                return report(&app, format!("Failed to create ‘{}’: {error}", document.display()));
            }
            documents(&app).open(&app, document, &DocumentOptions::default());
        }
    });
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use flm_core::progress::Scope;
    use flm_core::stdlib::features::graphics::UnknownSize;
    use flm_host::files::DiskFiles;

    use super::*;

    /// The day that the tests give as the day of the copy.
    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 12).expect("the day exists")
    }

    /// The problems of a build of the document `text`, each as its text. The document is the
    /// file `document.flm` of the folder of the test `name` ([`folder`]), so that the files
    /// the build writes beside the document, such as its citations cache, are written there.
    /// The warning on an image of unknown size is accepted for now, and left out: the tour's
    /// figure is an image in a `data:` address, whose size is not read.
    fn problems(name: &str, text: &str) -> Vec<String> {
        let input = folder(name).join("document.flm");
        std::fs::write(&input, text).expect("the document is written");
        let build = flm::BuildArgs { input: Some(input), ..Default::default() };
        let request = build.request(flm::shipped_extensions()).expect("the request is valid");
        let prepared = flm_host::session::prepare(request, Arc::new(DiskFiles), &[], &Scope::none()).expect("the document is prepared");
        let built = flm_host::session::build(&prepared, &Scope::none()).expect("the document is built");
        let problems = built.diagnostics.iter().filter(|diagnostic| diagnostic.data().downcast_ref::<UnknownSize>().is_none());
        problems.map(|diagnostic| format!("{diagnostic:?}")).collect()
    }

    /// A new empty folder of the crate's build folder, for the test `name`.
    fn folder(name: &str) -> PathBuf {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tests/starter").join(name);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("the folder is created");
        folder
    }

    #[test]
    fn each_variable_is_replaced() {
        let text = "@@NAME@@ @@DATE@@\ntitle: '@@NAME_YAML_SQ_ESCAPED@@'\ndate: '@@DATE_YAML_SQ_ESCAPED@@'\n";
        assert_eq!(replaced(text, "Notes", day()), "Notes 2026-12-12\ntitle: 'Notes'\ndate: '2026-12-12'\n");
    }

    #[test]
    fn a_variable_written_several_times_is_replaced_each_time() {
        assert_eq!(replaced("@@NAME@@, @@NAME@@ and @@NAME@@", "A", day()), "A, A and A");
    }

    #[test]
    fn a_text_between_at_signs_that_is_no_variable_is_kept() {
        let text = "@@TITLE@@ @@ a@@b @@@NAME@@ @@NAME@ @@NAME_YAML_VALUE@@ @@DATE_YAML_VALUE@@";
        assert_eq!(replaced(text, "N", day()), "@@TITLE@@ @@ a@@b @N @@NAME@ @@NAME_YAML_VALUE@@ @@DATE_YAML_VALUE@@");
    }

    #[test]
    fn a_value_is_not_read_again_for_a_variable() {
        assert_eq!(replaced("@@NAME@@ @@NAME_YAML_SQ_ESCAPED@@", "x@@DATE@@", day()), "x@@DATE@@ x@@DATE@@");
    }

    #[test]
    fn a_single_quotation_mark_of_an_escaped_value_is_doubled_with_no_mark_added() {
        assert_eq!(replaced("@@NAME_YAML_SQ_ESCAPED@@", "John's notes", day()), "John''s notes");
    }

    #[test]
    fn a_composed_value_of_the_front_matter_is_read_back_with_the_name() {
        let name = r#"John's "draft": #2"#;
        let copy = replaced("---\ntitle: 'Notes on @@NAME_YAML_SQ_ESCAPED@@'\n---\n", name, day());
        let split = flm_host::seed::split(&copy).expect("the front matter ends");
        let front_matter = split.front_matter.expect("the copy has a front matter");
        let root = flm_host::seed::read_front_matter(front_matter, split.front_matter_line).expect("the front matter is read");
        assert_eq!(root.get("title").and_then(|title| title.as_text()), Some(format!("Notes on {name}").as_str()));
    }

    #[test]
    fn each_shipped_starter_builds_without_a_problem() {
        for shipped in SHIPPED {
            let name = format!("builds-without-a-problem-{}", shipped.name);
            assert_eq!(problems(&name, &replaced(shipped.text, "Notes", day())), Vec::<String>::new(), "{}", shipped.name);
        }
    }

    #[test]
    fn the_front_matter_of_a_shipped_starter_is_read_whatever_the_name() {
        let name = r#"John's "draft": #2"#;
        for shipped in SHIPPED {
            let copy = replaced(shipped.text, name, day());
            let split = flm_host::seed::split(&copy).expect("the front matter ends");
            let front_matter = split.front_matter.expect("the starter has a front matter");
            let read = flm_host::seed::read_front_matter(front_matter, split.front_matter_line);
            assert!(read.is_ok(), "{}: {:?}", shipped.name, read.err());
        }
    }

    #[test]
    fn the_list_holds_the_shipped_starters_then_the_authors_by_name() {
        let folder = folder("list");
        for file in ["b.flm", "a.flm", "notes.txt", "c.flm.bak"] {
            std::fs::write(folder.join(file), "").expect("the file is written");
        }
        std::fs::create_dir(folder.join("d.flm")).expect("the folder is created");
        let names: Vec<_> = starters_in(Some(&folder))
            .iter().map(|starter| (starter.name().into_owned(), starter.is_shipped())).collect();
        let expected: Vec<_> = SHIPPED.iter().map(|shipped| (shipped.name.to_owned(), true))
            .chain([("a".to_owned(), false), ("b".to_owned(), false)]).collect();
        assert_eq!(names, expected);
    }

    #[test]
    fn a_folder_that_does_not_exist_gives_the_shipped_starters() {
        let folder = folder("missing").join("starters");
        assert_eq!(starters_in(Some(&folder)), Starter::shipped().collect::<Vec<_>>());
    }

    #[test]
    fn each_shipped_starter_has_its_thumbnail_in_the_folder_of_the_app_s_pages() {
        let pages = Path::new(env!("CARGO_MANIFEST_DIR")).join("pages");
        for shipped in SHIPPED {
            assert!(pages.join(shipped.thumbnail()).is_file(), "{}", shipped.key);
        }
    }

    #[test]
    fn the_keys_of_the_shipped_starters_are_distinct() {
        for (index, shipped) in SHIPPED.iter().enumerate() {
            assert!(SHIPPED[..index].iter().all(|earlier| earlier.key != shipped.key), "{}", shipped.key);
        }
    }
}
