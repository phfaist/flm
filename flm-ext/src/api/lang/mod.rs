//! Mirrors [`flm_core::lang`]: declarations, the reader of a key-value
//! argument, the text readers, the composition of a value from pieces, the
//! check of movable content, the rewrites, the names of the structural
//! elements, the built language and its diagnostics, which a
//! late-initialization hook is lent, the parse of a text into a fragment, and
//! the origin of the source in which a node is written.

pub mod copy;
pub mod mint;
pub mod movable;
pub mod rewrites;
pub mod structural;
pub mod text;

use std::sync::Arc;

use flm_core::lang::{FlmSource, ParseOptions};
use serde_json::Value;

use crate::api::model::doc::{Fragment, FragmentLayout};
use crate::api::techy::error::Diagnostic;
use crate::api::techy::node::Node;
use crate::runtime::ExtError;
use crate::sealed::{BuiltLangCore, Sealed, Token};

/// Mirrors [`BuiltLang`](flm_core::lang::BuiltLang): the finished language
/// of a registry, lent to a late-initialization hook
/// ([`LateInit`](crate::api::core::registry::LateInit)) and answered by
/// [`Lowerer::lang`](crate::api::core::lowering::Lowerer::lang),
/// [`Expander::lang`](crate::api::lang::rewrites::userdefs::Expander::lang)
/// and [`FlmRegistry::lang`](crate::api::core::registry::FlmRegistry::lang).
///
/// What differs: the façade has no method of its own; it is what the
/// extension API's functions over the built language take
/// ([`TemplateLanguage::new`](crate::api::lang::rewrites::userdefs::TemplateLanguage::new),
/// [`compile_template_with`](crate::api::lang::rewrites::userdefs::compile_template_with),
/// [`parse_fragment`]),
/// and it carries the durable table of the running handler's feature, which
/// those functions fill. It is lent for one call: the registry owns the
/// language. The trait is sealed: the adapter alone implements it.
pub trait BuiltLang: BuiltLangCore {}

/// Mirrors [`FlmDiagnostics`](flm_core::lang::FlmDiagnostics): the
/// collection a late-initialization hook writes its problems to
/// ([`LateInit`](crate::api::core::registry::LateInit)).
///
/// What differs: one method, [`push`](FlmDiagnostics::push), which takes the
/// extension API's [`Diagnostic`]. The trait is sealed: the adapter alone
/// implements it.
pub trait FlmDiagnostics: Sealed {
    /// Mirrors [`FlmDiagnostics::push`](flm_core::lang::FlmDiagnostics::push):
    /// adds `diagnostic` to the registry's build diagnostics. What differs:
    /// the diagnostic is the extension API's, and one that names no node
    /// stands nowhere in the document (an empty span over an empty source).
    ///
    /// # Errors
    ///
    /// The diagnostic's data cannot cross ([`ExtError::Value`]).
    fn push(&mut self, diagnostic: Diagnostic) -> Result<(), ExtError>;
}

/// Mirrors [`parse_fragment`](flm_core::lang::parse_fragment): parses the
/// text `source` with the built language `lang`, starting from its initial
/// parsing state, and answers the resulting fragment, its top level laid out
/// as `layout` says. The parse is tolerant: each problem in the text is a
/// diagnostic of the fragment, which every run of a document that holds its
/// tree reports.
///
/// What differs: the source is its text and `origin`, the label that a
/// diagnostic of the parse shows. The source is one that the library creates
/// ([`FlmOrigin::synthetic`](flm_core::lang::FlmOrigin::synthetic)): it has
/// no canonical path, so no check keyed by source applies to it. The parse
/// takes the options of the language
/// ([`ParseOptions::default`](flm_core::lang::ParseOptions)), since an input
/// resolver and a parsing state have no form across the boundary. An
/// assembly stage parses the text of a tree that it adds with the language of
/// the registry of its context
/// ([`AssemblyCx::registry`](crate::api::core::assembly::AssemblyCx::registry)).
///
/// # Errors
///
/// The parse produces no tree (the content is nested too deeply, a fault
/// aborts the parse, no worker thread can be made): [`ExtError::Core`] of
/// kind `parse`, whose text is the message of
/// [`FragmentError::diagnostic`](flm_core::lang::FragmentError::diagnostic).
/// An assembly stage that catches this error and goes on reports it with
/// [`AssemblyOut::report`](crate::api::core::assembly::AssemblyOut::report).
pub fn parse_fragment(lang: &dyn BuiltLang, source: &str, origin: &str, layout: FragmentLayout) -> Result<Fragment, ExtError> {
    let source = Arc::new(FlmSource::new(source).with_origin(flm_core::lang::FlmOrigin::synthetic(origin)));
    match flm_core::lang::parse_fragment(lang.core_lang(Token::new()), source, layout, &ParseOptions::default()) {
        Ok(fragment) => Ok(Fragment(Arc::new(fragment))),
        Err(error) => Err(ExtError::Core { kind: "parse".to_string(), detail: error.to_string(), data: Value::Null }),
    }
}

/// Mirrors [`FlmOrigin`](flm_core::lang::FlmOrigin): where a source comes
/// from. What differs: a struct of the answers of
/// [`canonical_path`](flm_core::lang::FlmOrigin::canonical_path) and
/// [`is_definition`](flm_core::lang::FlmOrigin::is_definition), without the
/// label that a diagnostic shows; an extension makes none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlmOrigin {
    /// The canonical path of the source, the key that the host chose for a
    /// file, or `None` for a source without one.
    pub canonical_path: Option<String>,
    /// Whether the source holds the text of a user definition itself (its
    /// template or the default value of an argument).
    pub is_definition: bool,
}

/// Mirrors [`written_origin`](flm_core::lang::written_origin): the origin of
/// the source in which `node` is written. For a node that a user definition
/// expanded to, this is the source in which the definition is used. A node of
/// the text of a definition that is not expanded at a use has the origin of
/// that text, whose [`is_definition`](FlmOrigin::is_definition) is `true`.
///
/// What differs: the node in place of its span, since a [`Span`] of the
/// extension API holds no source; the origin is the mirror's [`FlmOrigin`].
///
/// [`Span`]: crate::api::techy::node::Span
pub fn written_origin(node: &dyn Node<'_>) -> FlmOrigin {
    let origin = flm_core::lang::written_origin(node.core_node_ref(Token::new()).span());
    FlmOrigin { canonical_path: origin.canonical_path().map(str::to_string), is_definition: origin.is_definition() }
}

fn _object_safe(_: &dyn BuiltLang, _: &dyn FlmDiagnostics) {}
