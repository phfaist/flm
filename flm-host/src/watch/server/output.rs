//! The output of the last build, served by path, and the waiting page served at `/` before
//! any build has given an output.

use std::borrow::Cow;
use std::sync::Arc;

use flm_core::stdlib::backends::html::escape::escape_text_into;
use flm_core::stdlib::backends::html::page::DEF_ATTRIBUTE;
use flm_core::stdlib::backends::html::stages::MEDIA_TYPE as HTML_MEDIA_TYPE;
use tiny_http::{Method, Request};

use super::Shared;
use super::http::reply;
use crate::output::NamedFile;
use crate::preview::{SCRIPT, SCRIPT_TEXT, STYLE_TEXT};

/// Answers a request outside the server's own addresses, at the address path `path`: a file
/// of the output the server holds (with the header `Server-Timing` identifying the server
/// and the build: [`served_by`]), the entry file with the page script added when it is a
/// page that lacks it ([`entry_bytes`]), the waiting page at `/` before any output, or
/// "not found".
pub(super) fn serve(shared: &Shared, request: Request, path: &str) {
    if !matches!(request.method(), Method::Get | Method::Head) {
        reply(request, 405, None, None, b"");
        return;
    }
    let output = shared.state().output.as_ref().map(|(build, output)| (*build, Arc::clone(output)));
    let Some(name) = file_name(path) else {
        reply(request, 404, None, None, b"");
        return;
    };
    match (&output, name.as_str()) {
        (Some((build, output)), name) => {
            let entry = output.entry();
            let file = if name.is_empty() { entry } else { output.files.get(name) };
            match file {
                Some(file) => {
                    let served_by = served_by(&shared.server, *build);
                    let bytes = if entry.is_some_and(|entry| entry.path == file.path) {
                        entry_bytes(file)
                    } else {
                        Cow::Borrowed(file.bytes.as_slice())
                    };
                    reply(request, 200, Some(&file.media_type), Some(&served_by), &bytes)
                }
                None => reply(request, 404, None, None, b""),
            }
        }
        (None, "") => reply(request, 200, Some("text/html"), None, waiting_page(&shared.document).as_bytes()),
        (None, _) => reply(request, 404, None, None, b""),
    }
}

/// The value of the header `Server-Timing` on an answer that carries a file of the output
/// of the build `build`: the metrics `flm-server` and `flm-build`, whose descriptions are
/// the server's identifier and the build's number. A page reads it from the answer that
/// carried it (the navigation entry's `serverTiming` in the browser), and so learns which
/// server and which build it shows without inferring them from the stream's first
/// `hello`. The bytes of the answer stay the build's, save those of the output's entry file
/// when it is a page that lacks the page script: the server adds the page script and its
/// stylesheet after them ([`entry_bytes`]).
pub(super) fn served_by(server: &str, build: u64) -> String {
    format!("flm-server;desc=\"{server}\", flm-build;desc=\"{build}\"")
}

/// The bytes with which the server answers a request of the output's entry file `entry`:
/// the build's bytes, followed by a `<style>` holding the page script's stylesheet
/// ([`STYLE_TEXT`]) and a `<script>` holding the page script ([`SCRIPT_TEXT`]) when the
/// entry file is a page (`text/html`) that does not carry the page script
/// ([`carries_page_script`]); the build's bytes alone otherwise.
///
/// A page built by the preview carries the page script when its compose template writes
/// the page's scripts. One whose compose template writes none, such as the template `none`,
/// would otherwise stay as it is through every later build, since the page script is what
/// brings the page up to date or loads it anew; with it, the page also gets the marks of
/// problems, Inspect and the click to the source. A browser places the two elements,
/// written after the end of the page, at the end of the page's `body`; the page script
/// does not depend on its place in the page. The files written beside the page, and those
/// written to disk, stay as built.
fn entry_bytes(entry: &NamedFile) -> Cow<'_, [u8]> {
    if entry.media_type != HTML_MEDIA_TYPE || carries_page_script(&entry.bytes) {
        return Cow::Borrowed(entry.bytes.as_slice());
    }
    let mut bytes = entry.bytes.clone();
    bytes.extend_from_slice(format!("<style>\n{STYLE_TEXT}</style>\n<script>\n{SCRIPT_TEXT}</script>\n").as_bytes());
    Cow::Owned(bytes)
}

/// Whether the page `page` carries the page script: whether it holds the attribute that the
/// HTML backend writes on the element of each style or script definition
/// ([`DEF_ATTRIBUTE`]) with the page script's identifier ([`SCRIPT`]) as its value,
/// `data-flm-def="flm.preview.script"`.
fn carries_page_script(page: &[u8]) -> bool {
    let marker = format!("{DEF_ATTRIBUTE}=\"{SCRIPT}\"");
    page.windows(marker.len()).any(|window| window == marker.as_bytes())
}

/// The path, relative to the output, of the file that the address path `path` designates:
/// `path` without its leading `/`, its percent-encoded bytes decoded; `None` when they do
/// not make UTF-8 text. The empty path designates the entry file.
fn file_name(path: &str) -> Option<String> {
    decoded(path.strip_prefix('/').unwrap_or(path))
}

/// `path` with its percent-encoded bytes decoded; `None` when they do not make UTF-8 text.
pub(super) fn decoded(path: &str) -> Option<String> {
    percent_encoding::percent_decode_str(path).decode_utf8().ok().map(|name| name.into_owned())
}

/// The page the server serves at `/` before a build has given an output, for the document
/// `document`: it says, in a few words and with the document's name, that the preview waits
/// for the document, and carries the page script and its stylesheet, written into it (the
/// page is the server's own, not a build's). The script loads the document's page once a
/// build gives one.
fn waiting_page(document: &str) -> String {
    let mut escaped = String::new();
    escape_text_into(&mut escaped, document);
    let document = escaped;
    format!(
        "<!DOCTYPE html>\n<html data-flm-preview-waiting>\n<head>\n<meta charset=\"utf-8\">\n\
         <title>FLM preview: {document}</title>\n<style>\n{STYLE_TEXT}</style>\n</head>\n<body>\n\
         <div class=\"flm-preview-waiting\">\n<h1>FLM preview</h1>\n\
         <p>Waiting for <code>{document}</code></p>\n</div>\n\
         <script>\n{SCRIPT_TEXT}</script>\n</body>\n</html>\n"
    )
}
