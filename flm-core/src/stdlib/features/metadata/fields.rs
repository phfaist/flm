//! The declared fields of the metadata: a root key of the metadata together with the JSON
//! Schema of its value ([`FieldDecl`]), the function a feature declares one with
//! ([`declare_field`]), the fields of a registry ([`DeclaredFields`]), and the feature's
//! configuration, which declares fields from the settings ([`MetadataConfig`]).
//!
//! # A field
//!
//! A field is one root key of the metadata and the JSON Schema of its value. The schema
//! carries marks as a feature's settings do ([`crate::core::settings`]): a text at a node
//! marked `markup` is FLM, and every other value is data. The description of the field is
//! the `description` of its schema. A key that no field declares is *undeclared*: its
//! value is kept as written, and nothing checks it.
//!
//! # Who declares a field
//!
//! The declared fields are the values of the service slot [`FIELDS_SLOT`]
//! (`flm.metadata.fields`), which the `metadata` feature declares:
//!
//! - the feature declares each field of its configuration, [`MetadataConfig::fields`], in
//!   order. A program reads them from the setting `fields`: a map from a key to its schema,
//!   merged entry by entry over the sources of settings. The default entries are
//!   [`TITLE_KEY`] (`title`), [`AUTHOR_KEY`] (`author`), [`DATE_KEY`] (`date`) and
//!   [`ABSTRACT_KEY`] (`abstract`), in the form the [`data`](super::data) module states. A
//!   source replaces a field by writing another schema for its key, and removes it by writing
//!   `false`;
//! - any other feature declares a field with [`declare_field`], as a peer contribution:
//!   that feature still builds in a registry without the `metadata` feature, where the
//!   field is dropped.
//!
//! # What the registry build checks
//!
//! Each of these fails the registry build, with the key and the declaring features: a key
//! that holds `.` (a path of the metadata joins its steps with `.`), a schema whose marks
//! cannot be read, and a key declared twice. Whether a schema is a valid JSON Schema is
//! found when the metadata is read ([`DocMeta::read`](super::DocMeta::read)).
//!
//! # Examples
//!
//! A feature declares the field `catalog`, a map whose `location` is FLM:
//!
//! ```
//! use std::sync::Arc;
//!
//! use flm_core::core::registry::{
//!     BuildError, FeatureBuilder, FeatureInfo, FlmFeature, PackageEntry, RegistryBuilder,
//!     RegistryInputs,
//! };
//! use flm_core::stdlib::features::metadata::{self, DeclaredFields};
//! use flm_core::stdlib::{add_features, StdlibConfig};
//!
//! struct Catalog;
//!
//! impl FlmFeature for Catalog {
//!     fn info(&self) -> FeatureInfo {
//!         FeatureInfo::new("catalog", "Catalog")
//!     }
//!     fn register(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
//!         metadata::declare_field(
//!             b,
//!             "catalog",
//!             serde_json::json!({
//!                 "description": "Where the document is kept.",
//!                 "type": "object",
//!                 "properties": {
//!                     "location": {"type": "string", "x-flm-marks": ["markup"]},
//!                     "shelf": {"type": "integer"},
//!                 },
//!             }),
//!         )
//!     }
//! }
//!
//! let mut entry = add_features(PackageEntry::new("std"), StdlibConfig::new());
//! entry.features.push(Arc::new(Catalog));
//! let mut builder = RegistryBuilder::new();
//! builder.use_package(entry);
//! let registry = builder.build(&RegistryInputs::new())?;
//! let fields = DeclaredFields::of(&registry).expect("the registry has the `metadata` feature");
//! let catalog = fields.get("catalog").expect("declared above");
//! assert_eq!(catalog.feature().as_str(), "catalog");
//! assert_eq!(catalog.description(), Some("Where the document is kept."));
//! assert!(fields.get("title").is_some());
//! # Ok::<(), flm_core::core::registry::RegistryBuildError>(())
//! ```

use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use serde_json::{Map, Value};

use crate::core::registry::{BuildError, FeatureBuilder, Finalizer, FlmRegistry};
use crate::core::services::Services;
use crate::core::settings::named::{self, NamedEntry};
use crate::core::settings::{schema_marks, KeyMark, Mark, MARKS_KEYWORD, MARKUP_KEYWORD};
use crate::model::names::FeatureName;

use super::template_pieces::PieceConfig;
use super::data::{ABSTRACT_KEY, AFFILIATION_KEY, AUTHOR_KEY, DATE_KEY, EMAIL_KEY, NAME_KEY, NOTE_KEY, TITLE_KEY};
use super::FEATURE;

/// The name of the service slot of the declared fields, `flm.metadata.fields`: it holds
/// every field of the registry, each a [`FieldDecl`], in the order contributed.
///
/// The `metadata` feature declares the slot and contributes the fields of its configuration;
/// [`declare_field`] contributes any other.
pub const FIELDS_SLOT: &str = "flm.metadata.fields";

/// The declaration of one field of the metadata: the key, the JSON Schema of the key's
/// value, the marks the schema writes, and the feature that declares it (see the [module
/// documentation](self)).
///
/// [`declare_field`] makes one, and the registry's fields are read with
/// [`DeclaredFields::of`].
#[derive(Debug, Clone, PartialEq)]
pub struct FieldDecl {
    key: String,
    schema: Value,
    marks: Vec<KeyMark>,
    feature: FeatureName,
}

impl FieldDecl {
    /// Returns the declaration of the field `key` with the schema `schema`, by the feature
    /// `feature`.
    ///
    /// # Errors
    ///
    /// A message when `key` holds `.`, and when the marks of `schema` cannot be read.
    fn new(feature: FeatureName, key: String, schema: Value) -> Result<FieldDecl, String> {
        if key.contains('.') {
            return Err(format!(
                "Invalid metadata field ‘{key}’ declared by feature ‘{feature}’: a key may not hold ‘.’"
            ));
        }
        // The marks are read with the key as the first step of each path, as the
        // metadata's paths have it; the definitions of the schema move to the root, where
        // its local references lead.
        let mut field = schema.clone();
        let defs = field.as_object_mut().and_then(|object| object.remove("$defs"));
        let mut root = Map::new();
        root.insert(String::from("type"), Value::from("object"));
        root.insert(String::from("properties"), Value::Object(Map::from_iter([(key.clone(), field)])));
        if let Some(defs) = defs {
            root.insert(String::from("$defs"), defs);
        }
        let holder = format!("the metadata field ‘{key}’ declared by feature ‘{feature}’");
        let marks = schema_marks(&Value::Object(root), &feature, &holder)?;
        Ok(FieldDecl { key, schema, marks, feature })
    }

    /// The key: a root key of the metadata, which holds no `.`.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The JSON Schema of the key's value, as declared, marks included.
    pub fn schema(&self) -> &Value {
        &self.schema
    }

    /// The marks the schema writes, each at its path from the root of the metadata: the
    /// key, then the steps below it (`*` for every item of a list and every entry of a
    /// map), joined by `.` (`author.*.name`).
    pub fn marks(&self) -> &[KeyMark] {
        &self.marks
    }

    /// The feature that declares the field.
    pub fn feature(&self) -> &FeatureName {
        &self.feature
    }

    /// The description of the field: the `description` of its schema, if it has one.
    pub fn description(&self) -> Option<&str> {
        self.schema.get("description").and_then(Value::as_str)
    }
}

/// Declares the field `key`, whose value has the JSON Schema `schema`, on behalf of the
/// feature that `b` registers: a peer contribution to the service slot [`FIELDS_SLOT`].
///
/// The schema carries marks as a feature's settings do ([`crate::core::settings`]); a
/// text at a node marked `markup` is FLM. The calling feature builds in a registry
/// without the `metadata` feature too, where the field is dropped.
///
/// # Errors
///
/// [`BuildError::Feature`], naming the key and the feature, when `key` holds `.` and when
/// the marks of `schema` cannot be read; the [`BuildError`] of the registry builder when
/// the declaration is made in a [registration
/// round](crate::core::registry::builder#the-two-registration-rounds) that does not accept
/// it. A key that two declarations name fails the registry build once every feature has
/// registered.
pub fn declare_field(b: &mut FeatureBuilder<'_>, key: impl Into<String>, schema: Value) -> Result<(), BuildError> {
    let feature = b.feature().clone();
    let decl = FieldDecl::new(feature.clone(), key.into(), schema)
        .map_err(|detail| BuildError::Feature { feature, detail })?;
    b.peer_slot::<FieldDecl>(FIELDS_SLOT, Arc::new(decl))
}

/// The declared fields of a registry, in the order declared: by the features in the order
/// they registered, the `metadata` feature declaring the fields of its configuration.
///
/// # Examples
///
/// ```
/// use flm_core::stdlib::features::metadata::DeclaredFields;
///
/// let fields = DeclaredFields::defaults();
/// let keys: Vec<&str> = fields.iter().map(|field| field.key()).collect();
/// assert_eq!(keys, ["title", "author", "date", "abstract"]);
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeclaredFields {
    fields: Vec<Arc<FieldDecl>>,
}

impl DeclaredFields {
    /// Returns the declared fields of `registry`; `None` when the registry has no
    /// `metadata` feature, whose service slot [`FIELDS_SLOT`] holds them.
    pub fn of(registry: &FlmRegistry) -> Option<DeclaredFields> {
        let services = registry.services();
        services.slot(FIELDS_SLOT)?;
        Some(DeclaredFields::from_services(services))
    }

    /// Returns the fields that the assembled `services` hold in the slot [`FIELDS_SLOT`].
    pub(super) fn from_services(services: &Services) -> DeclaredFields {
        DeclaredFields { fields: services.shared_named::<FieldDecl>(FIELDS_SLOT).cloned().collect() }
    }

    /// Returns the fields that the `metadata` feature declares by default, those of
    /// [`MetadataConfig::default`]: `title`, `author`, `date` and `abstract`, in the form the
    /// [`data`](super::data) module states. A program that describes the metadata without a
    /// registry, such as the schema of a front matter written for no document, uses them.
    pub fn defaults() -> DeclaredFields {
        let feature = FeatureName::from(FEATURE);
        let fields = default_fields()
            .into_iter()
            .map(|NamedField { key, schema }| {
                let decl = FieldDecl::new(feature.clone(), key, schema);
                Arc::new(decl.expect("the schemas of the default fields are well formed"))
            })
            .collect();
        DeclaredFields { fields }
    }

    /// Returns the field of `key`, if it is declared.
    pub fn get(&self, key: &str) -> Option<&FieldDecl> {
        self.fields.iter().map(|field| &**field).find(|field| field.key == key)
    }

    /// Returns every field, in the order declared.
    pub fn iter(&self) -> impl Iterator<Item = &FieldDecl> + '_ {
        self.fields.iter().map(|field| &**field)
    }
}

/// The schema of a text in FLM of the default fields: a text, a number or a truth
/// value, the two last read as the text they are written as, described by `description`.
fn flm_text(description: &str) -> Value {
    serde_json::json!({
        "description": description,
        "type": ["string", "number", "boolean"],
        MARKS_KEYWORD: [Mark::Markup.to_string()],
    })
}

/// The schema of one text in FLM, or a list of texts, described by `description`.
fn flm_texts(description: &str) -> Value {
    serde_json::json!({
        "description": description,
        "anyOf": [flm_text("A text in FLM."), {"type": "array", "items": flm_text("A text in FLM.")}],
    })
}

/// The default entries of the setting `fields`, in the order declared.
fn default_fields() -> Vec<NamedField> {
    let author = serde_json::json!({
        "anyOf": [
            flm_text("The author's name, a text in FLM."),
            {
                "type": "object",
                "properties": {
                    NAME_KEY: flm_text("The author's name, a text in FLM."),
                    AFFILIATION_KEY: flm_texts("The author's affiliations: one text in FLM, or a list of texts."),
                    EMAIL_KEY: {
                        "description": "The author's email address, a plain text, not FLM.",
                        "type": ["string", "number", "boolean"],
                    },
                    NOTE_KEY: flm_texts("The notes about the author: one text in FLM, or a list of texts."),
                },
                "required": [NAME_KEY],
            },
        ],
    });
    vec![
        NamedField::new(TITLE_KEY, flm_text("The title of the document, a text in FLM.")),
        NamedField::new(
            AUTHOR_KEY,
            serde_json::json!({
                "description": "The authors of the document: one author, or a list of authors. An author is \
                    a text in FLM, the author's name, or a map with the author's `name` and, as the author \
                    wishes, `affiliation`, `email` and `note`.",
                "anyOf": [author.clone(), {"type": "array", "items": author}],
            }),
        ),
        NamedField::new(DATE_KEY, flm_text("The date of the document, a text in FLM, as the author writes it.")),
        NamedField::new(
            ABSTRACT_KEY,
            serde_json::json!({
                "description": "The abstract of the document, a text in FLM laid out as blocks.",
                "type": "string",
                MARKS_KEYWORD: [Mark::Markup.to_string()],
                MARKUP_KEYWORD: {"layout": "blocks"},
            }),
        ),
    ]
}

/// The default entries of the setting `pieces`, in the order declared: each shows the field of
/// its name.
fn default_pieces() -> Vec<NamedPiece> {
    [
        (TITLE_KEY, "#{title}"),
        (AUTHOR_KEY, r"\authorbylines{#{author}}"),
        (DATE_KEY, "#{date}"),
        (ABSTRACT_KEY, "#{abstract}"),
    ]
    .map(|(name, content)| NamedPiece::new(name, PieceConfig::new(content)))
    .into()
}

/// One entry of the setting `fields` ([`MetadataConfig::fields`]): the key it is written
/// under, and the JSON Schema written there.
#[derive(Debug, Clone, PartialEq)]
pub struct NamedField {
    /// The key of the field, a root key of the metadata.
    pub key: String,
    /// The JSON Schema of the key's value, with marks.
    pub schema: Value,
}

impl NamedField {
    /// The field `key` with the JSON Schema `schema`.
    pub fn new(key: impl Into<String>, schema: Value) -> NamedField {
        NamedField { key: key.into(), schema }
    }
}

impl NamedEntry for NamedField {
    fn read_entry(name: &str, data: Value) -> Result<NamedField, String> {
        Ok(NamedField::new(name, data))
    }
}

/// One entry of the setting `pieces` ([`MetadataConfig::pieces`]): the name it is written
/// under, and the piece written there.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize)]
pub struct NamedPiece {
    /// The name of the entry; the piece is `flm.metadata.<name>`.
    pub name: String,
    /// The piece.
    #[serde(flatten)]
    pub piece: PieceConfig,
}

impl NamedPiece {
    /// The entry `name` holding `piece`.
    pub fn new(name: impl Into<String>, piece: PieceConfig) -> NamedPiece {
        NamedPiece { name: name.into(), piece }
    }
}

impl NamedEntry for NamedPiece {
    fn read_entry(name: &str, data: Value) -> Result<NamedPiece, String> {
        Ok(NamedPiece::new(name, named::read_unnamed(name, data)?))
    }
}

/// The configuration of the `metadata` feature: the declared fields of the metadata, and the
/// pieces that show it. It is fixed when the registry is built and cannot vary per document or
/// per render.
///
/// The default configuration declares the four fields `title`, `author`, `date` and
/// `abstract`, and one piece of the same name for each.
///
/// # Examples
///
/// ```
/// use flm_core::stdlib::features::metadata::MetadataConfig;
///
/// let config = MetadataConfig::new().field(
///     "keywords",
///     serde_json::json!({"type": "array", "items": {"type": "string"}}),
/// );
/// let keys: Vec<&str> = config.fields.iter().map(|field| field.key.as_str()).collect();
/// assert_eq!(keys, ["title", "author", "date", "abstract", "keywords"]);
/// let pieces: Vec<&str> = config.pieces.iter().map(|entry| entry.name.as_str()).collect();
/// assert_eq!(pieces, ["title", "author", "date", "abstract"]);
/// ```
#[derive(Debug, Clone, PartialEq, serde::Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct MetadataConfig {
    /// The declared fields of the metadata: from each key to the JSON Schema of its value,
    /// with marks (a text at a node marked `markup` is FLM). Merged entry by entry over the
    /// sources of settings, where another schema for a key replaces the one an earlier source
    /// declares, and `false` in place of a schema removes the field. The order written is
    /// kept, a key that several sources write standing where the first writes it. By default:
    /// `title`, `author`, `date` and `abstract`. A field that a piece shows can be removed only
    /// with the piece.
    #[serde(deserialize_with = "named::deserialize")]
    #[schemars(transform = named::map_schema, with = "BTreeMap<String, Value>")]
    pub fields: Vec<NamedField>,
    /// The pieces that show the metadata: from each name (ASCII letters, digits and hyphens)
    /// to the piece `flm.metadata.<name>`, whose content is an FLM text with placeholders
    /// `#{path}` referring to the values of the metadata. Merged entry by entry over the
    /// sources of settings, and within a piece field by field: a source that writes one field
    /// of a piece keeps its other fields. `false` in place of a piece removes the piece an
    /// earlier source declares. The pieces of one place are placed in the order written, a
    /// name that several sources write standing where the first writes it. By default:
    /// `title`, `author`, `date` and `abstract`, each showing the field of its name.
    #[serde(deserialize_with = "named::deserialize")]
    #[schemars(transform = named::map_schema, with = "BTreeMap<String, PieceConfig>")]
    pub pieces: Vec<NamedPiece>,
}

impl Default for MetadataConfig {
    fn default() -> MetadataConfig {
        MetadataConfig { fields: default_fields(), pieces: default_pieces() }
    }
}

impl MetadataConfig {
    /// The default configuration: the fields `title`, `author`, `date` and `abstract`, and
    /// the piece of each.
    pub fn new() -> MetadataConfig {
        MetadataConfig::default()
    }

    /// Builder: declares the field `key` with the JSON Schema `schema`, in the place of the
    /// field of that key if the configuration has one, else after the others.
    pub fn field(mut self, key: impl Into<String>, schema: Value) -> MetadataConfig {
        let field = NamedField::new(key, schema);
        match self.fields.iter_mut().find(|known| known.key == field.key) {
            Some(known) => *known = field,
            None => self.fields.push(field),
        }
        self
    }

    /// Builder: declares the piece `name` from `piece`, in the place of the piece of that name
    /// if the configuration has one, else after the others.
    pub fn piece(mut self, name: impl Into<String>, piece: PieceConfig) -> MetadataConfig {
        let entry = NamedPiece::new(name, piece);
        match self.pieces.iter_mut().find(|known| known.name == entry.name) {
            Some(known) => *known = entry,
            None => self.pieces.push(entry),
        }
        self
    }

    /// The bytes the feature feeds into the registry digest: each key and the written
    /// form of its schema, then each piece's name and configuration.
    pub fn digest_bytes(&self) -> Vec<u8> {
        // Taken apart by name, so a field added and not written here fails to compile.
        let MetadataConfig { fields, pieces } = self;
        let mut bytes = Vec::new();
        for NamedField { key, schema } in fields {
            bytes.extend_from_slice(key.as_bytes());
            bytes.push(0);
            bytes.extend_from_slice(schema.to_string().as_bytes());
            bytes.push(0);
        }
        bytes.push(1);
        for NamedPiece { name, piece } in pieces {
            bytes.extend_from_slice(name.as_bytes());
            bytes.push(0);
            bytes.extend_from_slice(&piece.digest_bytes());
        }
        bytes
    }
}

// A schema has no hash of its own; its written form stands for it, one written form per
// schema.
impl Hash for MetadataConfig {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.digest_bytes().hash(state);
    }
}

/// The finalizer of the `metadata` feature, which runs once every feature has
/// registered: it refuses a key that two declarations name.
pub(super) struct CheckFields;

impl Finalizer for CheckFields {
    fn finalize(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        let services = b.services().expect("a finalizer runs after the slots are assembled");
        let mut seen: Vec<&FieldDecl> = Vec::new();
        for field in services.services_named::<FieldDecl>(FIELDS_SLOT) {
            if let Some(first) = seen.iter().find(|known| known.key == field.key) {
                return Err(BuildError::Feature {
                    feature: b.feature().clone(),
                    detail: format!(
                        "Duplicate declaration of metadata field ‘{}’ (features ‘{}’ and ‘{}’)",
                        field.key, first.feature, field.feature
                    ),
                });
            }
            seen.push(field);
        }
        Ok(())
    }
}
