//! Which module of the crate names which, checked against the source files.
//!
//! The modules of `flm-host` are the parts from which a host is built, and their assembly for
//! documents stored in files. So that a host can take one part without the others, each
//! module names only the modules that the table [`ALLOWED`] gives for it. This test reads the
//! files under `flm-host/src` and fails on every other `crate::NAME` path in them.
//!
//! - The file `src/NAME.rs`, or every file under `src/NAME/`, is the module `NAME`. The crate
//!   root, `lib.rs`, belongs to no module.
//! - A name inside a group, as in `use crate::{files, output::Sink}`, counts.
//! - Comments, string and character literals, and the unit tests (`#[cfg(test)] mod NAME`) are
//!   left out: the test concerns what the code of the library depends on. A documentation
//!   link to another module is no dependency.
//!
//! A change that adds, renames or removes a module updates `ALLOWED`. The tests fail
//! otherwise.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// For each module of the crate, the other modules that it may name.
const ALLOWED: &[(&str, &[&str])] = &[
    // The parts that name no other module.
    ("place", &[]),
    ("path_reader", &[]),
    ("files", &[]),
    ("cache", &[]),
    ("schema", &[]),
    ("author_settings", &[]),
    ("preview", &[]),
    ("host_content", &[]),
    // The parts that name lower parts.
    ("yaml", &["place"]),
    ("download", &["cache"]),
    ("output", &["files"]),
    ("seed", &["place", "yaml"]),
    ("static_files", &["files", "yaml"]),
    ("write", &["output"]),
    // `cache` for the converter `magick` alone.
    ("graphics", &["files", "output", "cache"]),
    ("citations", &["path_reader", "files", "cache", "yaml", "download"]),
    ("compose_minijinja", &["path_reader", "static_files"]),
    ("roots", &["path_reader", "files", "cache", "download"]),
    ("host_files", &["path_reader"]),
    ("host_download", &["path_reader", "host_content"]),
    ("host_cache", &["cache", "host_content"]),
    ("host_programs", &["cache", "files", "host_content"]),
    ("extensions", &["static_files", "files", "yaml", "place"]),
    ("bundled", &["extensions", "static_files", "yaml"]),
    ("packages", &["bundled", "extensions", "seed", "yaml", "place"]),
    ("settings", &["place", "yaml"]),
    ("inclusion", &["place", "files", "seed", "yaml"]),
    ("report", &["place"]),
    // The assembly.
    (
        "stdpkg",
        &[
            "path_reader", "files", "cache", "output", "roots", "write", "preview", "compose_minijinja", "graphics",
            "citations",
        ],
    ),
    // Every module above but `report` and `author_settings`, and but `preview`.
    (
        "session",
        &[
            "place", "path_reader", "files", "cache", "schema", "host_content", "yaml", "download", "output", "seed",
            "static_files", "write", "graphics", "citations", "compose_minijinja", "roots", "host_files",
            "host_download", "host_cache", "host_programs", "extensions", "bundled", "packages", "settings",
            "inclusion", "stdpkg",
        ],
    ),
    (
        "watch",
        &[
            "place", "author_settings", "files", "output", "report", "seed", "yaml", "session", "settings", "preview",
        ],
    ),
];

/// The path of the crate's source directory.
fn src_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// Every `.rs` file under `dir`, in a deterministic order.
fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .expect("the crate's source directory is readable")
        .map(|entry| entry.expect("a directory entry of the source tree is readable").path())
        .collect();
    entries.sort();
    let mut files = Vec::new();
    for entry in entries {
        if entry.is_dir() {
            files.extend(rust_files(&entry));
        } else if entry.extension().is_some_and(|ext| ext == "rs") {
            files.push(entry);
        }
    }
    files
}

/// The module that a source file belongs to: the first component of its path under `src`,
/// without the extension `.rs`; `None` for the crate root.
fn module_of(file: &Path, src: &Path) -> Option<String> {
    let relative = file.strip_prefix(src).expect("every file walked lies under src");
    let first = relative.components().next()?.as_os_str().to_string_lossy().to_string();
    let name = first.strip_suffix(".rs").unwrap_or(&first);
    (name != "lib").then(|| name.to_string())
}

/// Whether `c` can stand in an identifier.
fn in_identifier(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The number of bytes of the comment, or of the string or character literal, with which
/// `rest` starts; `None` when it starts with something else. `after_identifier` says whether
/// the character before `rest` belongs to an identifier, in which case an `r` or a `b` opens
/// no literal.
fn comment_or_literal(rest: &str, after_identifier: bool) -> Option<usize> {
    if rest.starts_with("//") {
        return Some(rest.find('\n').unwrap_or(rest.len()));
    }
    if rest.starts_with("/*") {
        let mut depth = 0;
        let mut at = 0;
        loop {
            if rest[at..].starts_with("/*") {
                depth += 1;
                at += 2;
            } else if rest[at..].starts_with("*/") {
                depth -= 1;
                at += 2;
                if depth == 0 {
                    return Some(at);
                }
            } else {
                at += rest[at..].chars().next().expect("a block comment is closed").len_utf8();
            }
        }
    }
    if !after_identifier {
        // A raw string: `r`, `br` or `cr`, any number of `#`, then `"`.
        let raw = rest.strip_prefix(['b', 'c']).unwrap_or(rest);
        if let Some(opened) = raw.strip_prefix('r') {
            let text = opened.trim_start_matches('#');
            let hashes = opened.len() - text.len();
            if let Some(text) = text.strip_prefix('"') {
                let end = format!("\"{}", "#".repeat(hashes));
                let length = text.find(&end).expect("a raw string is closed");
                return Some(rest.len() - text.len() + length + end.len());
            }
        }
    }
    let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let mut chars = rest.char_indices().skip(1);
    if quote == '\'' {
        // A quote that no other quote closes after one character starts a lifetime.
        let mut ahead = rest.chars().skip(1);
        if ahead.next() != Some('\\') && ahead.next() != Some('\'') {
            return None;
        }
    }
    while let Some((at, c)) = chars.next() {
        if c == '\\' {
            chars.next();
        } else if c == quote {
            return Some(at + 1);
        }
    }
    panic!("a literal is not closed: {}", rest.lines().next().unwrap_or_default());
}

/// The source text `text` with each comment and each string or character literal replaced by
/// its line breaks alone, so that the lines keep their numbers.
fn without_comments_and_literals(text: &str) -> String {
    let mut code = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let length = match comment_or_literal(rest, code.ends_with(in_identifier)) {
            Some(length) => {
                code.push(' ');
                code.extend(rest[..length].chars().filter(|c| *c == '\n'));
                length
            }
            None => {
                code.push(c);
                c.len_utf8()
            }
        };
        rest = &rest[length..];
    }
    code
}

/// The number of bytes of the block in braces with which `rest` starts, the braces included.
fn block_length(rest: &str) -> usize {
    let mut depth = 0;
    for (at, c) in rest.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return at + 1;
                }
            }
            _ => {}
        }
    }
    panic!("a block is not closed");
}

/// The code `code`, as [`without_comments_and_literals`] gives it, with each unit test module
/// (`#[cfg(test)] mod NAME { … }`) replaced by its line breaks.
fn without_unit_tests(code: &str) -> String {
    const ATTRIBUTE: &str = "#[cfg(test)]";
    let mut kept = String::with_capacity(code.len());
    let mut rest = code;
    while let Some(start) = rest.find(ATTRIBUTE) {
        let after = start + ATTRIBUTE.len();
        let item = rest[after..].trim_start();
        let end = if item.starts_with("mod ") {
            let open = rest.len() - item.len() + item.find('{').expect("a unit test module is written in its file");
            open + block_length(&rest[open..])
        } else {
            after
        };
        kept.push_str(&rest[..start]);
        kept.extend(rest[start..end].chars().filter(|c| *c == '\n'));
        rest = &rest[end..];
    }
    kept.push_str(rest);
    kept
}

/// The identifier with which `text` starts; empty when it starts with something else.
fn leading_identifier(text: &str) -> &str {
    &text[..text.find(|c| !in_identifier(c)).unwrap_or(text.len())]
}

/// The first name of each `crate::…` path of `code`, with the number of the line on which
/// the path starts. A path that ends with a group (`crate::{a, b::{c, d}}`) gives the first
/// name of each entry of the group: `a` and `b`.
fn crate_names(code: &str) -> Vec<(usize, String)> {
    let mut names = Vec::new();
    for (at, matched) in code.match_indices("crate::") {
        if code[..at].ends_with(in_identifier) {
            continue;
        }
        let line = code[..at].matches('\n').count() + 1;
        let rest = code[at + matched.len()..].trim_start();
        if !rest.starts_with('{') {
            names.push((line, leading_identifier(rest).to_string()));
            continue;
        }
        let mut depth = 0;
        for (at, c) in rest[..block_length(rest)].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            if depth == 1 && matches!(c, '{' | ',') {
                names.push((line, leading_identifier(rest[at + 1..].trim_start()).to_string()));
            }
        }
    }
    names
}

/// The modules of the source tree.
fn modules() -> BTreeSet<String> {
    let src = src_dir();
    rust_files(&src).iter().filter_map(|file| module_of(file, &src)).collect()
}

/// Every import of the code: each pair of a module and another module that it names, with the
/// places (`FILE:LINE`) at which it names it.
fn imports() -> BTreeMap<(String, String), Vec<String>> {
    let src = src_dir();
    let modules = modules();
    let mut imports: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for file in rust_files(&src) {
        let Some(module) = module_of(&file, &src) else { continue };
        let text = fs::read_to_string(&file).expect("a source file of the crate is readable");
        let shown = file.strip_prefix(&src).unwrap_or(&file).display();
        for (line, named) in crate_names(&without_unit_tests(&without_comments_and_literals(&text))) {
            if named != module && modules.contains(&named) {
                imports.entry((module.clone(), named)).or_default().push(format!("{shown}:{line}"));
            }
        }
    }
    imports
}

/// Whether `ALLOWED` lets `module` name the module `named`.
fn allows(module: &str, named: &str) -> bool {
    ALLOWED.iter().any(|(row, names)| *row == module && names.contains(&named))
}

#[test]
fn each_module_names_only_the_modules_that_its_row_allows() {
    let violations: Vec<String> = imports()
        .iter()
        .filter(|((module, named), _)| !allows(module, named))
        .map(|((module, named), places)| format!("`{module}` names `crate::{named}` ({})", places.join(", ")))
        .collect();
    assert!(violations.is_empty(), "the order of the modules is broken by:\n{}", violations.join("\n"));
}

#[test]
fn the_allowed_table_lists_exactly_the_modules_of_the_crate() {
    let listed: Vec<String> = ALLOWED.iter().map(|(module, _)| module.to_string()).collect();
    let rows: BTreeSet<String> = listed.iter().cloned().collect();
    assert_eq!(rows.len(), listed.len(), "a module has two rows in the ALLOWED table");
    assert_eq!(modules(), rows, "the ALLOWED table and the modules under src/ have drifted apart");
}
