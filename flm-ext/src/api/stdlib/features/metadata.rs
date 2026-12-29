//! Mirrors [`flm_core::stdlib::features::metadata`]: the service slot through
//! which a feature declares a field of the metadata, the table of the
//! parsed texts, from which a stage reads the document's metadata, and the
//! element of a value node, by which a command receives a list or a map of
//! the metadata.
//!
//! # Declaring a field
//!
//! A field is one root key of the metadata and the JSON Schema of its value
//! ([`FieldDecl`](flm_core::stdlib::features::metadata::FieldDecl)); a text at
//! a node of the schema marked `markup` is FLM, every other value data. An
//! extension declares a field in either of two ways:
//!
//! - its feature contributes the field as data `{ key, schema }` to
//!   [`FIELDS_SLOT`], with
//!   [`FeatureBuilder::peer_slot`](crate::api::core::registry::FeatureBuilder::peer_slot);
//!   the adapter gives the key and the schema to
//!   [`declare_field`](flm_core::stdlib::features::metadata::declare_field),
//!   on behalf of that feature;
//! - its package sets the setting `fields` of the `metadata` feature, a map
//!   from a key to its schema, under `flm: features: metadata:` of its
//!   description, as it sets any feature's settings.
//!
//! What differs from `flm-core`: a field is written as data, where `flm-core`
//! makes a `FieldDecl` in `declare_field` alone. The field's key holds no `.`
//! and is not checked under the extension's stem: it is a root key of the
//! metadata, which any feature may declare once. Whichever method contributes
//! it (`contribute_to`, `contribute_first_to` or `peer_slot`), the field is a
//! peer contribution, as `declare_field` makes it: it is dropped, with a
//! Note, in a registry without the `metadata` feature. A key that holds `.`
//! and a schema whose marks cannot be read are refused at the call
//! ([`ExtError::Core`](crate::ExtError::Core)); a key declared twice fails
//! the registry build.
//!
//! # Reading the metadata
//!
//! A stage that declares the read of [`PARSED`] gets the table as a
//! [`ParsedMetadata`]
//! ([`TableValue::Metadata`](crate::api::core::data::table::TableValue::Metadata)):
//! the value at a path, as data, and the parsed tree of a text that a
//! declared field marks as FLM. A path is its written form, as an author
//! writes it in `\metadata{…}` (`catalog.processing_log.0`), read as
//! [`DocMeta::lookup`](flm_core::stdlib::features::metadata::DocMeta::lookup)
//! reads it. The stage
//! copies the nodes it shows from a tree into a value of its own with
//! [`copy_pieces_into_value`](crate::api::lang::copy::copy_pieces_into_value).
//!
//! # A command given a list or a map
//!
//! In the content of a piece of the setting `pieces` of the `metadata`
//! feature, a placeholder is replaced by a value node where the declared
//! field admits a list or a map at its path (the schema there states the type
//! `array` or `object`), whatever the document writes there, and where the
//! value is a list or a map. A value node is a node of the element [`VALUE`]
//! with no content, whose payload
//! ([`Node::payload`](crate::api::techy::node::Node::payload)) is the data
//! `{ path, piece }`. The path is the written form of the value's path, and
//! the piece the name of the entry of `pieces`. A command that an extension
//! declares, called as `\mycommand{#{catalog}}` in that content, receives the
//! value this way: its rule declares the read of [`PARSED`], finds the value
//! node in the content of its argument by the element's name
//! ([`Node::element_name`](crate::api::techy::node::Node::element_name)), and
//! reads the value at the path from the table. For a field that also admits a
//! single text, that value may be a text.
//!
//! A command whose argument is itself a list, such as `\ref{#{keywords}}`,
//! receives no value node: a placeholder that stands alone as an entry of this
//! argument is replaced by the entries that the value gives.
//!
//! # Left out
//!
//! - `declare_field` itself, which takes `flm-core`'s builder (the slot takes
//!   its arguments as data); `FieldDecl` and `DeclaredFields`, which a
//!   feature reads the declared fields with, and `MetadataConfig`, the
//!   feature's configuration, which a package writes as settings.
//! - `DocMeta` and `MetaPath`: the table answers the values, and a path is
//!   its written form.
//! - `ParsedText`: the table answers a text's tree.
//! - `ValueRef`: a value node's payload crosses as data.
//! - The other items of the feature (its stages, elements, rules, pieces
//!   and conditions), which an extension does not declare again.

use serde_json::Value;

use flm_core::stdlib::features::metadata as core_metadata;

use crate::api::techy::node::Tree;
use crate::sealed::Sealed;

/// Mirrors [`FIELDS_SLOT`](flm_core::stdlib::features::metadata::FIELDS_SLOT):
/// the service slot of the declared fields, `flm.metadata.fields`, which
/// takes a field `{ key, schema }`. Nothing differs.
pub const FIELDS_SLOT: &str = core_metadata::FIELDS_SLOT;

/// Mirrors [`PARSED`](flm_core::stdlib::features::metadata::PARSED): the
/// table of the parsed texts of the metadata, `flm.metadata.parsed`, which
/// the stage `flm.metadata.parse` writes once per document. What differs:
/// the name alone.
pub const PARSED: &str = core_metadata::PARSED.name();

/// Mirrors [`VALUE`](flm_core::stdlib::features::metadata::VALUE): the name
/// of the element of a value node, `flm.metadata.value`, which stands for a
/// value of the metadata in the content of a piece of the setting `pieces`,
/// where the declared field admits a list or a map. Nothing differs.
pub const VALUE: &str = core_metadata::VALUE;

/// Mirrors [`ParsedMetadata`](flm_core::stdlib::features::metadata::ParsedMetadata):
/// the table of the parsed texts, as a stage's context or a rule's lowerer
/// answers it for [`PARSED`]
/// ([`TableValue::Metadata`](crate::api::core::data::table::TableValue::Metadata)).
///
/// What differs: a path is its written form (see the [module
/// documentation](self#reading-the-metadata)); [`value_at`](ParsedMetadata::value_at) and
/// [`text`](ParsedMetadata::text) alone. Left out: `meta`, since
/// `value_at` answers the value of each key; `content`, which is the
/// children of the root of the tree `text` answers; `texts`, since a stage
/// reads the paths that its own field declares.
///
/// The trait is sealed: the adapter alone implements it.
pub trait ParsedMetadata: Sealed {
    /// Mirrors [`ParsedMetadata::value_at`](flm_core::stdlib::features::metadata::ParsedMetadata::value_at):
    /// the value at `path`, as data, if the metadata holds one there. What
    /// differs: the value is owned, and a `null` value is `None`, as a guest
    /// reads it (a value of `null` counts as absent).
    fn value_at(&self, path: &str) -> Option<Value>;

    /// Mirrors [`ParsedMetadata::text`](flm_core::stdlib::features::metadata::ParsedMetadata::text):
    /// the parsed tree of the text at `path`; `None` where no declared field
    /// marks a text as FLM there, and for a text that could not be parsed or
    /// that shows itself. What differs: the tree of the text
    /// ([`ParsedText::tree`](flm_core::stdlib::features::metadata::ParsedText::tree)),
    /// shared; the root's children are the text's content nodes.
    fn text(&self, path: &str) -> Option<Box<dyn Tree>>;
}

fn _object_safe(_: &dyn ParsedMetadata) {}
