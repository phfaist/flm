//! This module finds the values that an author can write in an argument with a role, such as the
//! labels of the document in `\ref{…}`.
//!
//! The *role* of an argument ([`ArgDef::role`](flm_core::lang::mint::ArgDef::role)) is a registered
//! name for the kind of value that the argument contains. The function [`values`] calls the *value
//! provider* of the role, which is a function that returns the valid values at a place. The table
//! [`PROVIDERS`] contains the roles that have a value provider of their own. For every other role,
//! including the roles of extensions, [`written_values_of_role`] returns the values already written
//! in the document.
//!
//! The code of the server refers to the standard features only through the roles in this table, with
//! one exception. The value provider for the paths of images also reads the setting `search_path` of
//! the feature `graphics-files`, since images are looked for only in the folders of this setting.
//!
//! A [`ValueProvider`] receives all its input as arguments and returns owned data, so that a function
//! that is not defined in this module can also be used as a value provider.

use std::collections::{BTreeMap, HashSet};

use flm_core::core::run::Run;
use flm_core::core::settings::PackageSettings;
use flm_core::model::addr::NodeAddr;
use flm_core::model::names::Name;
use flm_core::stdlib::features::refpoints::REFPOINTS;
use flm_core::stdlib::features::refs::{LABEL_IDENTITIES, REF_RESOLUTIONS, Resolution};
use flm_core::stdlib::features::{defterm, graphics, input, refs};
use flm_host::files::{BuildFiles, FileErrorKind, Files};
use flm_host::graphics::graphics_files::{self, GraphicsFilesConfig};
use flm_host::watch::snapshot::Processed;

use super::place::{Argument, Part, Place, argument_declarations, has_role, written_values};
use super::texts::RealPath;

/// What a value provider computes its values from.
pub(super) struct ValueContext<'a> {
    /// The document, as the build processed it.
    pub(super) run: &'a Run,
    /// The summary of the same build.
    pub(super) summary: &'a Processed,
    /// The settings in effect for the document, by the name of the package.
    pub(super) settings: &'a BTreeMap<Name, PackageSettings>,
    /// The files that the builds of the document read.
    pub(super) files: &'a dyn Files,
    /// The place: an item of an argument, or the content of an argument or of the value of a key.
    pub(super) place: &'a Place<'a>,
}

/// Returns the values that can be written at the place of the context. The other arguments are the part
/// of the value before the cursor, and the largest number of values to return. A provider returns the
/// values that do not match this part too, since the client chooses among them. When there are more than
/// it may return, it returns those that match first, and says so ([`Values::has_more`]). A provider of
/// paths lists one folder, the one that this part names.
pub(super) type ValueProvider = fn(&ValueContext<'_>, &str, usize) -> Values;

/// The values that a provider returns.
#[derive(Debug, Default)]
pub(super) struct Values {
    /// The values, each text once.
    pub(super) values: Vec<Value>,
    /// Whether there are more values than those returned.
    pub(super) has_more: bool,
}

/// A value that can be written.
#[derive(Debug)]
pub(super) struct Value {
    /// The text to write.
    pub(super) text: String,
    /// A few words about it, such as what a label refers to.
    pub(super) detail: Option<String>,
}

impl Values {
    /// Returns the first `limit` of `values`, a text that is there several times being counted once.
    /// When there are more than `limit`, those that contain `prefix`, in any case, come first.
    fn select(values: impl IntoIterator<Item = Value>, prefix: &str, limit: usize) -> Values {
        let mut texts = HashSet::new();
        let mut values: Vec<Value> = values.into_iter().filter(|value| texts.insert(value.text.clone())).collect();
        let has_more = values.len() > limit;
        if has_more {
            let prefix = prefix.to_lowercase();
            values.sort_by_key(|value| !value.text.to_lowercase().contains(&prefix));
            values.truncate(limit);
        }
        Values { values, has_more }
    }
}

/// The value provider of each role that has one of its own.
const PROVIDERS: &[(&str, ValueProvider)] = &[
    (refs::TARGET_ARG_ROLE, defined_labels),
    (refs::DEFINED_LABEL_ARG_ROLE, undefined_labels),
    (defterm::TARGET_ARG_ROLE, defined_terms),
    // The author gives the term its name.
    (defterm::DEFINED_TERM_ARG_ROLE, |_, _, _| Values::default()),
    (graphics::PATH_ARG_ROLE, image_paths),
    (input::PATH_ARG_ROLE, input_paths),
];

/// Returns what the provider of the role at the place of `context` returns ([`ValueProvider`]), or no
/// value when the argument there has no role.
pub(super) fn values(context: &ValueContext<'_>, prefix: &str, limit: usize) -> Values {
    let Some(role) = role_at(context.place) else { return Values::default() };
    let own = PROVIDERS.iter().find(|(name, _)| *name == role).map(|(_, provider)| *provider);
    own.unwrap_or(written_values_of_role)(context, prefix, limit)
}

/// The labels that are defined in the document, as written, each with what a reference to it shows.
fn defined_labels(context: &ValueContext<'_>, prefix: &str, limit: usize) -> Values {
    let (Ok(Some(points)), Ok(Some(identities))) =
        (context.run.table(REFPOINTS), context.run.table(LABEL_IDENTITIES))
    else {
        return Values::default();
    };
    let values = context.summary.labels().iter().filter_map(|entry| {
        // The summary gives the identity of the label, which can differ from the label as written.
        let index = identities.point(entry.point).iter().position(|identity| identity.to_string() == entry.label)?;
        let point = &points.point(entry.point)?.point;
        let label = point.labels.get(index).filter(|_| index >= point.computed)?;
        Some(Value { text: label.to_string(), detail: Some(entry.designation.clone()) })
    });
    Values::select(values, prefix, limit)
}

/// The labels that the document refers to and does not define.
fn undefined_labels(context: &ValueContext<'_>, prefix: &str, limit: usize) -> Values {
    let Ok(Some(resolutions)) = context.run.table(REF_RESOLUTIONS) else { return Values::default() };
    // A link to a term refers to a label computed from the term, which no author writes.
    let is_to_a_term = |addr| has_argument_of_role(context.run, addr, defterm::TARGET_ARG_ROLE);
    let values = resolutions.sites.iter().filter_map(|(site, resolution)| match resolution {
        Resolution::Unresolved { target } if !is_to_a_term(site.addr) => {
            Some(Value { text: target.to_string(), detail: None })
        }
        _ => None,
    });
    Values::select(values, prefix, limit)
}

/// The terms that the document defines, with their aliases. A term is given as a link to it is
/// resolved: on one line, whatever its whitespace in the definition, and without comments.
fn defined_terms(context: &ValueContext<'_>, prefix: &str, limit: usize) -> Values {
    let Ok(Some(points)) = context.run.table(REFPOINTS) else { return Values::default() };
    let definitions = points
        .records()
        .iter()
        .filter(|record| has_argument_of_role(context.run, record.id.addr, defterm::DEFINED_TERM_ARG_ROLE));
    // The labels that a definition computes are its term and its aliases.
    let terms = definitions.flat_map(|record| &record.point.labels[..record.point.computed]);
    Values::select(terms.map(|term| Value { text: term.ref_label.clone(), detail: None }), prefix, limit)
}

/// Whether the construct at `addr` has an argument with the role `role`.
fn has_argument_of_role(run: &Run, addr: NodeAddr, role: &str) -> bool {
    let node = run.frozen_tree(addr.tree).and_then(|tree| tree.get(addr.node));
    let declarations = run.plan().registry().declarations();
    node.is_some_and(|node| argument_declarations(declarations, node).iter().any(|arg| has_role(arg, role)))
}

/// The files and folders at the path being written, in the folders in which the document looks for an
/// image: those of the setting `search_path` of the feature `graphics-files`, each relative to the
/// folder of the file. When no package in use has the settings of this feature, it is the folder of the
/// file alone. The folders in which a graphics resolver of another feature looks are not known here.
fn image_paths(context: &ValueContext<'_>, prefix: &str, limit: usize) -> Values {
    let config = |settings: &PackageSettings| settings.config::<GraphicsFilesConfig>(graphics_files::FEATURE).cloned();
    let GraphicsFilesConfig { search_path, .. } = context.settings.values().find_map(config).unwrap_or_default();
    paths(context, &search_path, prefix, limit)
}

/// The files and folders at the path being written, relative to the folder of the file.
fn input_paths(context: &ValueContext<'_>, prefix: &str, limit: usize) -> Values {
    paths(context, &[String::from(".")], prefix, limit)
}

/// The default provider: the values written in the document under the role of the place, except the one
/// at the cursor. One that a user definition passes on to an argument with this role is included. A
/// value on several lines is left out: an argument whose closing delimiter is missing holds the text
/// after it, and a client shows a candidate on one line.
fn written_values_of_role(context: &ValueContext<'_>, prefix: &str, limit: usize) -> Values {
    let place = context.place;
    let Some(role) = role_at(place) else { return Values::default() };
    let declarations = context.run.plan().registry().declarations();
    let cursor = place.span.start() + place.before.len();
    // Each inclusion of a file is a source of its own, and the value at the cursor is in all of them.
    let file = RealPath::of_source(place.span.source());
    let written = context.run.walk().flat_map(|(_, node)| written_values(declarations, node));
    let values = written.filter_map(|value| {
        value.declaration.filter(|declaration| has_role(declaration, role))?;
        let is_in = value.text.start() <= cursor && cursor <= value.text.end();
        let is_at_cursor = is_in && RealPath::of_source(value.text.source()) == file;
        let text = value.text.content().trim();
        (!is_at_cursor && !text.is_empty() && !text.contains('\n'))
            .then(|| Value { text: text.to_owned(), detail: None })
    });
    Values::select(values, prefix, limit)
}

/// Returns the role of the argument, or of the value of a key, that holds `place`.
fn role_at<'a>(place: &Place<'a>) -> Option<&'a str> {
    let Part::Argument(Argument { declaration, .. }) = &place.construct.as_ref()?.part else { return None };
    declaration.as_ref()?.role.as_deref()
}

/// Returns the paths of the files and folders in the folder that `prefix` names up to its last `/`, that
/// of a folder with a `/` at its end. A path is looked for in each of `folders`, in order, each relative
/// to the folder of the file of the place.
fn paths(context: &ValueContext<'_>, folders: &[String], prefix: &str, limit: usize) -> Values {
    let of_file = context.place.span.source().origin().canonical_path().map_or("", BuildFiles::folder_of);
    let folders: Vec<String> = folders.iter().map(|folder| BuildFiles::resolve(of_file, folder)).collect();
    let listed = &prefix[..prefix.rfind('/').map_or(0, |slash| slash + 1)];
    let entries = |path: &str, folder: &String| context.files.entries(&BuildFiles::resolve(folder, path));

    let names = folders.iter().flat_map(|folder| entries(listed, folder).unwrap_or_default());
    let paths = names.map(|name| Value { text: format!("{listed}{name}"), detail: None });
    let mut selected = Values::select(paths, prefix, limit);
    // Only a listing tells a folder from a file. What is neither, such as a broken link, is left out.
    selected.values.retain_mut(|Value { text, .. }| {
        let is_folder = folders.iter().find_map(|folder| match entries(text, folder) {
            Ok(_) => Some(true),
            Err(error) if error.kind == FileErrorKind::NotAFolder => Some(false),
            Err(_) => None,
        });
        if is_folder == Some(true) {
            text.push('/');
        }
        is_folder.is_some()
    });
    selected
}
